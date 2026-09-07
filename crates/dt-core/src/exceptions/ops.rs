//! The exception queue operations.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};

use super::{explain, why, wire};
use crate::api::types::{
    CategoryTag, ExceptionDetail, ExceptionEvent, ExceptionKind, ExceptionList, ExceptionStatus,
    ExceptionSummary, ExceptionsListReq, Figure, FigureValue, IdReq, Money, NoteReq, RecordRef,
    RefKind, Severity, SnoozeReq, SuggestedAction,
};
use crate::audit::{self, NewAudit};
use crate::business;
use crate::context::Ctx;
use crate::dates::{iso, now_utc, parse_iso};
use crate::error::{ApiError, ApiResult};
use crate::matching;
use crate::shared::{decode_cursor, encode_cursor, page_limit};

/// A snooze that has run out reads as open. `?2` is the as-of date.
const STATUS: &str = "CASE WHEN e.status = 'snoozed' AND e.snooze_until <= ?2 THEN 'open'
                           ELSE e.status END";

const COLUMNS: &str = "e.id, e.kind, e.title, e.summary, e.severity, e.priority_score,
    e.cash_impact_minor, e.currency, e.due_on, e.snooze_until, e.note, c.id, c.name,
    c.colour_key, c.custom_colour";

fn parse<T: serde::de::DeserializeOwned>(text: String, fallback: T) -> T {
    serde_json::from_value(Value::String(text)).unwrap_or(fallback)
}

/// Columns are [`COLUMNS`] followed by the effective status.
fn summary(r: &Row<'_>) -> rusqlite::Result<ExceptionSummary> {
    let id = r.get(0)?;
    let currency: String = r.get(7)?;
    let impact: Option<i64> = r.get(6)?;
    let category: Option<i64> = r.get(11)?;
    let status: ExceptionStatus = parse(r.get(15)?, ExceptionStatus::Open);
    Ok(ExceptionSummary {
        id,
        r#ref: RecordRef { kind: RefKind::Exception, id },
        kind: parse(r.get(1)?, ExceptionKind::NeedsReview),
        title: r.get(2)?,
        summary: r.get(3)?,
        severity: parse(r.get(4)?, Severity::Watch),
        score: r.get(5)?,
        cash_impact: impact.map(|m| Money::new(m, currency)),
        due_date: r.get(8)?,
        status,
        snooze_until: if status == ExceptionStatus::Snoozed { r.get(9)? } else { None },
        note: r.get(10)?,
        category: match category {
            Some(id) => Some(CategoryTag {
                r#ref: RecordRef { kind: RefKind::Category, id },
                name: r.get(12)?,
                colour_key: r.get(13)?,
                custom_colour: r.get(14)?,
            }),
            None => None,
        },
    })
}

fn one(conn: &Connection, business_id: i64, id: i64) -> ApiResult<ExceptionSummary> {
    let as_of = iso(business::as_of(conn, business_id)?);
    conn.query_row(
        &format!(
            "SELECT {COLUMNS}, {STATUS} FROM exception_cases e
             LEFT JOIN categories c ON c.id = e.category_id
             WHERE e.business_id = ?1 AND e.id = ?3"
        ),
        params![business_id, as_of, id],
        summary,
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("that item"))
}

/// Open items in the queue, the same count `exceptions_list` reports.
pub fn open_count(conn: &Connection, business_id: i64) -> ApiResult<i64> {
    let as_of = iso(business::as_of(conn, business_id)?);
    Ok(conn.query_row(
        &format!(
            "SELECT count(*) FROM exception_cases e WHERE e.business_id = ?1 AND {STATUS} = 'open'"
        ),
        params![business_id, as_of],
        |r| r.get(0),
    )?)
}

/// Op `exceptions_list`. Exception queue, ranked by score. Open items unless asked otherwise.
pub fn list(ctx: &Ctx, req: ExceptionsListReq) -> ApiResult<ExceptionList> {
    ctx.db.read(|c| {
        let as_of = iso(business::as_of(c, req.business_id)?);
        let status = wire(&req.status.unwrap_or(ExceptionStatus::Open));
        let kind = req.kind.map(|k| wire(&k));
        let severity = req.severity.map(|s| wire(&s));
        let filter = format!(
            "e.business_id = ?1 AND {STATUS} = ?3 AND (?4 IS NULL OR e.kind = ?4)
             AND (?5 IS NULL OR e.severity = ?5)"
        );
        let total_count = c.query_row(
            &format!("SELECT count(*) FROM exception_cases e WHERE {filter}"),
            params![req.business_id, as_of, status, kind, severity],
            |r| r.get(0),
        )?;
        let after: Option<(i64, i64)> = decode_cursor(req.page.as_ref())?;
        let limit = page_limit(req.page.as_ref());
        let mut rows: Vec<ExceptionSummary> = c
            .prepare(&format!(
                "SELECT {COLUMNS}, {STATUS} FROM exception_cases e
                 LEFT JOIN categories c ON c.id = e.category_id
                 WHERE {filter}
                   AND (?6 IS NULL OR e.priority_score < ?6
                        OR (e.priority_score = ?6 AND e.id > ?7))
                 ORDER BY e.priority_score DESC, e.id LIMIT ?8"
            ))?
            .query_map(
                params![
                    req.business_id,
                    as_of,
                    status,
                    kind,
                    severity,
                    after.map(|a| a.0),
                    after.map(|a| a.1),
                    limit as i64 + 1
                ],
                summary,
            )?
            .collect::<Result<_, _>>()?;
        let more = rows.len() > limit;
        rows.truncate(limit);
        let next_cursor = rows.last().filter(|_| more).map(|r| encode_cursor(&(r.score, r.id)));
        Ok(ExceptionList { rows, total_count, next_cursor })
    })
}

fn action(label: &str, op: &str, args: Value) -> SuggestedAction {
    SuggestedAction { label: label.into(), op: op.into(), args }
}

/// Op `exception_get`. One exception with evidence, actions and history.
pub fn get(ctx: &Ctx, req: IdReq) -> ApiResult<ExceptionDetail> {
    ctx.db.read(|c| {
        let business_id = req.business_id;
        let found = one(c, business_id, req.id)?;
        let (subject_kind, subject_id, inputs, first_seen): (String, i64, String, String) = c
            .query_row(
                "SELECT subject_kind, subject_id, priority_inputs_json, first_seen_at
                 FROM exception_cases WHERE id = ?1",
                [req.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
        let subject = RecordRef { kind: parse(subject_kind, RefKind::Business), id: subject_id };

        // The subject, then the records its suggestions would link it to.
        let mut records = vec![subject];
        let fingerprint: String =
            c.query_row("SELECT fingerprint FROM exception_cases WHERE id = ?1", [req.id], |r| {
                r.get(0)
            })?;
        for id in super::checks::payer_members(c, business_id, &fingerprint)? {
            let record = RecordRef { kind: RefKind::BankTransaction, id };
            if !records.contains(&record) && records.len() < 50 {
                records.push(record);
            }
        }
        let kind = wire(&subject.kind);
        let groups: Vec<(i64, String, u32)> = c
            .prepare(
                "SELECT DISTINCT g.id, g.status, g.rank FROM match_groups g
                 JOIN match_members m ON m.match_group_id = g.id
                 WHERE g.business_id = ?1 AND m.record_kind = ?2 AND m.record_id = ?3
                   AND g.status IN ('proposed','auto_confirmed','approved')
                 ORDER BY g.rank, g.id LIMIT 5",
            )?
            .query_map(params![business_id, kind, subject_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<Result<_, _>>()?;
        let mut members = c.prepare(
            "SELECT record_kind, record_id FROM match_members WHERE match_group_id = ?1
             ORDER BY id",
        )?;
        for (group, _, _) in &groups {
            let rows = members
                .query_map([group], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            for row in rows {
                let (kind, id) = row?;
                let record = RecordRef { kind: parse(kind, RefKind::Business), id };
                if !records.contains(&record) && records.len() < 50 {
                    records.push(record);
                }
            }
        }
        let evidence = records
            .iter()
            .filter(|r| r.kind != RefKind::Business)
            .filter_map(|&r| match matching::figures_evidence(c, business_id, r) {
                Err(ApiError::NotFound(_) | ApiError::InvalidArgs(_)) => None,
                other => Some(other),
            })
            .collect::<ApiResult<Vec<_>>>()?;

        let route_kind = matches!(
            subject.kind,
            RefKind::Payout | RefKind::BankTransaction | RefKind::Sale | RefKind::MatchGroup
        );
        let mut actions = Vec::new();
        if route_kind {
            actions.push(action(
                "Open the money trail",
                "route_get",
                json!({ "business_id": business_id, "ref": subject }),
            ));
        }
        for (group, _, rank) in groups.iter().filter(|g| g.1 == "proposed") {
            let args = json!({ "business_id": business_id, "match_group_id": group });
            actions.push(action(&format!("Approve suggestion {rank}"), "match_approve", args));
        }
        let own = json!({ "business_id": business_id, "id": req.id });
        if found.status == ExceptionStatus::Open {
            actions.push(action("Mark resolved", "exception_resolve", own.clone()));
            actions.push(action("Dismiss", "exception_dismiss", own));
        } else {
            actions.push(action("Reopen", "exception_reopen", own));
        }

        let mut figures = Vec::new();
        if let Some(money) = &found.cash_impact {
            figures.push(Figure {
                label: "Cash effect".into(),
                value: FigureValue::Money { money: money.clone() },
            });
        }
        if let Some(date) = &found.due_date {
            figures.push(Figure {
                label: "Due".into(),
                value: FigureValue::Date { date: date.clone() },
            });
        }
        let mut history =
            vec![ExceptionEvent { at: first_seen, action: "found".into(), note: None }];
        let events = c
            .prepare(
                "SELECT at, action, note FROM exception_events WHERE exception_id = ?1 ORDER BY id",
            )?
            .query_map([req.id], |r| {
                Ok(ExceptionEvent { at: r.get(0)?, action: r.get(1)?, note: r.get(2)? })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        history.extend(events);
        let inputs: Value = serde_json::from_str(&inputs)?;
        let currency = business::get(c, business_id)?.currency;
        Ok(ExceptionDetail {
            explanation: found.summary.clone(),
            score_explanation: why(
                found.severity,
                inputs["days_until_due"].as_i64(),
                found.cash_impact.as_ref().map(|m| m.minor),
                inputs["cash_available_minor"].as_i64(),
            ),
            score_detail: explain(found.severity, found.score, &inputs, &currency),
            summary: found,
            subject,
            figures,
            evidence,
            actions,
            history,
        })
    })
}

struct Change<'a> {
    action: &'a str,
    /// `None` leaves the status alone.
    status: Option<&'a str>,
    note: Option<String>,
    until: Option<String>,
}

/// Apply one owner action: the case, its history and the audit trail together.
fn change(ctx: &Ctx, business_id: i64, id: i64, c: Change<'_>) -> ApiResult<ExceptionSummary> {
    ctx.db.write(|tx| {
        one(tx, business_id, id)?;
        let now = now_utc();
        if let Some(status) = c.status {
            let resolved = (status == "resolved").then(|| now.clone());
            let resolution = (status == "resolved").then_some("owner");
            tx.execute(
                "UPDATE exception_cases SET status = ?2, snooze_until = ?3, resolved_at = ?4,
                     resolution = ?5 WHERE id = ?1",
                params![id, status, c.until, resolved, resolution],
            )?;
        }
        if let Some(note) = &c.note {
            let note = note.trim();
            tx.execute(
                "UPDATE exception_cases SET note = ?2 WHERE id = ?1",
                params![id, (!note.is_empty()).then_some(note)],
            )?;
        }
        tx.execute(
            "INSERT INTO exception_events (business_id, exception_id, action, note, at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![business_id, id, c.action, c.note, now],
        )?;
        audit::append(
            tx,
            NewAudit {
                business_id: Some(business_id),
                actor: "owner",
                action: &format!("exception.{}", c.action),
                entity: Some(("exception", id)),
                detail: json!({ "until": c.until }),
            },
        )?;
        one(tx, business_id, id)
    })
}

/// Op `exception_resolve`. Mark resolved.
pub fn resolve(ctx: &Ctx, req: NoteReq) -> ApiResult<ExceptionSummary> {
    let c = Change { action: "resolve", status: Some("resolved"), note: req.note, until: None };
    change(ctx, req.business_id, req.id, c)
}

/// Op `exception_dismiss`. Dismiss; stays dismissed across regeneration.
pub fn dismiss(ctx: &Ctx, req: NoteReq) -> ApiResult<ExceptionSummary> {
    let c = Change { action: "dismiss", status: Some("dismissed"), note: req.note, until: None };
    change(ctx, req.business_id, req.id, c)
}

/// Op `exception_snooze`. Hide until a date.
pub fn snooze(ctx: &Ctx, req: SnoozeReq) -> ApiResult<ExceptionSummary> {
    let until = parse_iso(&req.until)?;
    let as_of = ctx.db.read(|c| business::as_of(c, req.business_id))?;
    if until <= as_of {
        return Err(ApiError::invalid("choose a date after today"));
    }
    let c =
        Change { action: "snooze", status: Some("snoozed"), note: None, until: Some(iso(until)) };
    change(ctx, req.business_id, req.id, c)
}

/// Op `exception_note`. Set the owner's note; an empty one clears it.
pub fn note(ctx: &Ctx, req: NoteReq) -> ApiResult<ExceptionSummary> {
    let note = Some(req.note.unwrap_or_default());
    let c = Change { action: "note", status: None, note, until: None };
    change(ctx, req.business_id, req.id, c)
}

/// Op `exception_reopen`. Return to open.
pub fn reopen(ctx: &Ctx, req: IdReq) -> ApiResult<ExceptionSummary> {
    let c = Change { action: "reopen", status: Some("open"), note: None, until: None };
    change(ctx, req.business_id, req.id, c)
}
