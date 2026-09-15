//! The exception queue, shared by every package.
//!
//! # Raising an exception from another package
//!
//! Call [`raise`] inside your transaction with a [`Raise`]. The `fingerprint` identifies the
//! condition, not the run: build it from stable facts (external ids, numbers, dates), not row
//! ids, and give it your own prefix, for example `payables/duplicate_bill/cascade/cf20931`.
//! Raising the same fingerprint again updates the text and amounts and keeps the owner's
//! status, note and snooze. When a condition can go away, finish your pass with
//! [`clear_stale`] and your prefix: cases you did not raise again are marked resolved (and
//! reopen if raised later). Severity and score are computed here, the same way for everyone.
//!
//! This module's own checks use the prefixes `money_in/` and `money_in_search/`.
//!
//! # Priority
//!
//! score = severity (urgent 3000, soon 2000, watch 1000) + timing (`500 − 25 × days until
//! due`, not below 0) + size (`400 × cash impact / cash available`, at most 400). Urgent:
//! affects cash within 2 days, or takes cash below the buffer within 7. Soon: due within 14
//! days. Otherwise watch.

mod checks;
mod ops;

use std::collections::HashSet;

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::api::types::{ExceptionKind, RecordRef, Severity};
use crate::business;
use crate::dates::{counted, days_between, iso, now_utc, parse_iso};
use crate::error::{ApiError, ApiResult};
use crate::money::Money;

pub use ops::{dismiss, get, list, note, open_count, reopen, resolve, snooze};

/// One condition that needs the owner's attention.
pub struct Raise {
    pub kind: ExceptionKind,
    /// Stable identity of the condition; see the module header.
    pub fingerprint: String,
    pub title: String,
    /// What happened and what to do, in plain language.
    pub summary: String,
    /// The record to open.
    pub subject: RecordRef,
    /// Size of the effect on cash, in minor units of the business currency.
    pub cash_impact_minor: Option<i64>,
    pub due_on: Option<Date>,
    pub category_id: Option<i64>,
    /// Set when the caller's forecast shows this taking cash below the buffer.
    pub breaks_buffer: bool,
}

/// The serde name of a wire enum, as stored.
pub(crate) fn wire<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Latest stated balance of each checking, savings and cash account on or before `as_of`, or
/// the owner's opening balance plus later transactions. `None` when neither exists.
fn cash_available(conn: &Connection, business_id: i64, as_of: Date) -> ApiResult<Option<i64>> {
    let stated: Option<i64> = conn
        .prepare_cached(
            "SELECT SUM(b.balance_minor) FROM account_balances b
             JOIN accounts a ON a.id = b.account_id
             WHERE b.business_id = ?1 AND a.is_active = 1
               AND a.kind IN ('checking','savings','cash')
               AND b.as_of_date = (SELECT MAX(x.as_of_date) FROM account_balances x
                                   WHERE x.account_id = b.account_id AND x.as_of_date <= ?2)",
        )?
        .query_row(params![business_id, iso(as_of)], |r| r.get(0))?;
    if stated.is_some() {
        return Ok(stated);
    }
    Ok(conn
        .prepare_cached(
            "SELECT f.amount_minor + COALESCE((SELECT SUM(t.amount_minor)
                 FROM bank_transactions t JOIN accounts a ON a.id = t.account_id
                 WHERE t.business_id = ?1 AND a.kind IN ('checking','savings','cash')
                   AND t.posted_on > f.anchor_date AND t.posted_on <= ?2), 0)
             FROM forecast_assumptions f
             WHERE f.business_id = ?1 AND f.kind = 'opening_balance' AND f.enabled = 1
               AND f.scenario_id IS NULL AND f.amount_minor IS NOT NULL
               AND f.anchor_date IS NOT NULL
             ORDER BY f.anchor_date DESC, f.id DESC LIMIT 1",
        )?
        .query_row(params![business_id, iso(as_of)], |r| r.get(0))
        .optional()?)
}

/// What scoring needs, read once per batch.
struct Scale {
    as_of: Date,
    currency: String,
    cash: Option<i64>,
    buffer: i64,
}

impl Scale {
    fn read(conn: &Connection, business_id: i64) -> ApiResult<Self> {
        let as_of = business::as_of(conn, business_id)?;
        let buffer = crate::settings::all(conn, Some(business_id))?
            .get("cash.buffer_minor")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        Ok(Self {
            as_of,
            currency: business::get(conn, business_id)?.currency,
            cash: cash_available(conn, business_id, as_of)?,
            buffer,
        })
    }

    fn score(
        &self,
        impact: Option<i64>,
        due: Option<Date>,
        breaks_buffer: bool,
    ) -> (Severity, i64, Value) {
        let impact = impact.unwrap_or(0).saturating_abs();
        let days = due.map(|d| days_between(self.as_of, d));
        let below = breaks_buffer
            || (impact > 0 && self.cash.is_some_and(|c| c.saturating_sub(impact) < self.buffer));
        let severity = match days {
            Some(d) if impact > 0 && d <= 2 => Severity::Urgent,
            Some(d) if below && d <= 7 => Severity::Urgent,
            Some(d) if d <= 14 => Severity::Soon,
            _ => Severity::Watch,
        };
        let base = match severity {
            Severity::Urgent => 3000,
            Severity::Soon => 2000,
            Severity::Watch => 1000,
        };
        let time = days.map_or(0, |d| (500 - 25 * d.max(0)).max(0));
        let size = match self.cash {
            Some(cash) if cash > 0 => {
                i64::try_from(i128::from(impact) * 400 / i128::from(cash)).unwrap_or(400).min(400)
            }
            _ => 0,
        };
        let inputs = json!({
            "severity_points": base, "time_points": time, "size_points": size,
            "days_until_due": days, "cash_available_minor": self.cash,
            "breaks_buffer": breaks_buffer,
        });
        (severity, base + time + size, inputs)
    }
}

/// Why it ranks where it does, such as "Urgent: 27 days late, and about 9% of available cash".
pub(crate) fn why(
    severity: Severity,
    days_until_due: Option<i64>,
    impact: Option<i64>,
    cash: Option<i64>,
) -> String {
    let level = match severity {
        Severity::Urgent => "Urgent",
        Severity::Soon => "Soon",
        Severity::Watch => "To watch",
    };
    let timing = match days_until_due {
        Some(d) if d < 0 => format!("{} late", counted(-d, "day", "days")),
        Some(0) => "due today".into(),
        Some(d) => format!("due in {}", counted(d, "day", "days")),
        None => "no date attached".into(),
    };
    let impact = impact.unwrap_or(0).saturating_abs();
    let share = cash.filter(|c| *c > 0 && impact > 0).map(|cash| {
        match (i128::from(impact) * 100 + i128::from(cash) / 2) / i128::from(cash) {
            0 => "less than 1% of available cash".to_string(),
            p if p > 100 => "more than all available cash".to_string(),
            p => format!("about {p}% of available cash"),
        }
    });
    match share {
        Some(share) => format!("{level}: {timing}, and {share}"),
        None => format!("{level}: {timing}"),
    }
}

/// The score's arithmetic, from the stored inputs.
fn explain(severity: Severity, score: i64, inputs: &Value, currency: &str) -> String {
    let n = |key: &str| inputs[key].as_i64();
    let level = match severity {
        Severity::Urgent => "urgent",
        Severity::Soon => "soon",
        Severity::Watch => "watch",
    };
    let timing = match n("days_until_due") {
        Some(d) if d < 0 => format!("{} overdue", counted(-d, "day", "days")),
        Some(0) => "due today".into(),
        Some(d) => format!("due in {}", counted(d, "day", "days")),
        None => "no due date".into(),
    };
    let size = match n("cash_available_minor") {
        Some(cash) => format!("against {} available", Money::new(cash, currency)),
        None => "cash available is not known".into(),
    };
    format!(
        "Priority {score}: {} for {level}, {} for timing ({timing}) and {} for size ({size}).",
        n("severity_points").unwrap_or(0),
        n("time_points").unwrap_or(0),
        n("size_points").unwrap_or(0),
    )
}

/// Titles are one line in a queue: at most [`TITLE_CHARS`] characters, cut between words.
const TITLE_CHARS: usize = 59;

fn short_title(title: &str) -> String {
    if title.chars().count() <= TITLE_CHARS {
        return title.to_string();
    }
    let mut out = String::new();
    for word in title.split_whitespace() {
        let next = out.chars().count() + word.chars().count() + usize::from(!out.is_empty());
        if next >= TITLE_CHARS {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    format!("{out}\u{2026}")
}

fn upsert(conn: &Connection, business_id: i64, scale: &Scale, r: &Raise) -> ApiResult<i64> {
    let (severity, score, inputs) = scale.score(r.cash_impact_minor, r.due_on, r.breaks_buffer);
    let (severity, inputs) = (wire(&severity), inputs.to_string());
    let (kind, subject) = (wire(&r.kind), wire(&r.subject.kind));
    let due = r.due_on.map(iso);
    let title = short_title(&r.title);
    let existing: Option<(i64, bool, bool)> = conn
        .prepare_cached(
            "SELECT id,
                    kind = ?3 AND title = ?4 AND summary = ?5 AND severity = ?6
                        AND priority_score = ?7 AND priority_inputs_json = ?8
                        AND cash_impact_minor IS ?9 AND due_on IS ?10 AND subject_kind = ?11
                        AND subject_id = ?12 AND category_id IS ?13,
                    status = 'resolved' AND resolution = 'condition_cleared'
             FROM exception_cases WHERE business_id = ?1 AND fingerprint = ?2",
        )?
        .query_row(
            params![
                business_id,
                r.fingerprint,
                kind,
                title,
                r.summary,
                severity,
                score,
                inputs,
                r.cash_impact_minor,
                due,
                subject,
                r.subject.id,
                r.category_id
            ],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((id, same, reopen)) = existing else {
        conn.prepare_cached(
            "INSERT INTO exception_cases (business_id, kind, title, summary, severity,
                 priority_score, priority_inputs_json, cash_impact_minor, currency, due_on,
                 fingerprint, subject_kind, subject_id, category_id, first_seen_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
        )?
        .execute(params![
            business_id,
            kind,
            title,
            r.summary,
            severity,
            score,
            inputs,
            r.cash_impact_minor,
            scale.currency,
            due,
            r.fingerprint,
            subject,
            r.subject.id,
            r.category_id,
            now_utc()
        ])?;
        return Ok(conn.last_insert_rowid());
    };
    if !same {
        conn.prepare_cached(
            "UPDATE exception_cases SET kind = ?2, title = ?3, summary = ?4, severity = ?5,
                 priority_score = ?6, priority_inputs_json = ?7, cash_impact_minor = ?8,
                 due_on = ?9, subject_kind = ?10, subject_id = ?11, category_id = ?12,
                 last_seen_at = ?13 WHERE id = ?1",
        )?
        .execute(params![
            id,
            kind,
            title,
            r.summary,
            severity,
            score,
            inputs,
            r.cash_impact_minor,
            due,
            subject,
            r.subject.id,
            r.category_id,
            now_utc()
        ])?;
    }
    if reopen {
        conn.execute(
            "UPDATE exception_cases SET status = 'open', resolved_at = NULL, resolution = NULL
             WHERE id = ?1",
            [id],
        )?;
    }
    Ok(id)
}

/// Create or refresh the case for `raise.fingerprint` and return its id.
pub fn raise(conn: &Connection, business_id: i64, raise: Raise) -> ApiResult<i64> {
    let scale = Scale::read(conn, business_id)?;
    upsert(conn, business_id, &scale, &raise)
}

/// Resolve the open cases under `prefix` whose fingerprint is not in `keep`.
pub fn clear_stale(
    conn: &Connection,
    business_id: i64,
    prefix: &str,
    keep: &HashSet<String>,
) -> ApiResult<usize> {
    let stale: Vec<i64> = conn
        .prepare(
            "SELECT id, fingerprint FROM exception_cases
             WHERE business_id = ?1 AND status IN ('open','snoozed')
               AND substr(fingerprint, 1, length(?2)) = ?2 ORDER BY id",
        )?
        .query_map(params![business_id, prefix], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .filter_map(|row| match row {
            Ok((_, f)) if keep.contains(&f) => None,
            Ok((id, _)) => Some(Ok(id)),
            Err(e) => Some(Err(e)),
        })
        .collect::<Result<_, _>>()?;
    let mut resolve = conn.prepare(
        "UPDATE exception_cases SET status = 'resolved', resolved_at = ?2,
             resolution = 'condition_cleared' WHERE id = ?1",
    )?;
    for id in &stale {
        resolve.execute(params![id, now_utc()])?;
    }
    Ok(stale.len())
}

/// Dates move, so every unresolved case is scored again.
fn rescore(conn: &Connection, business_id: i64, scale: &Scale) -> ApiResult<()> {
    type Row = (i64, Option<i64>, Option<String>, String, i64);
    let rows: Vec<Row> = conn
        .prepare(
            "SELECT id, cash_impact_minor, due_on, priority_inputs_json, priority_score
             FROM exception_cases WHERE business_id = ?1 AND status != 'resolved' ORDER BY id",
        )?
        .query_map([business_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    let mut write = conn.prepare(
        "UPDATE exception_cases SET severity = ?2, priority_score = ?3, priority_inputs_json = ?4
         WHERE id = ?1",
    )?;
    for (id, impact, due, inputs, old) in rows {
        let due = due.as_deref().and_then(|d| parse_iso(d).ok());
        let breaks = serde_json::from_str::<Value>(&inputs)
            .is_ok_and(|v| v["breaks_buffer"].as_bool() == Some(true));
        let (severity, score, new_inputs) = scale.score(impact, due, breaks);
        let new_inputs = new_inputs.to_string();
        if score != old || new_inputs != inputs {
            write.execute(params![id, wire(&severity), score, new_inputs])?;
        }
    }
    Ok(())
}

/// Recompute the money-in cases, upserting on `fingerprint` so status, notes and snoozes
/// survive. Cases whose condition cleared become resolved. Called by `pipeline::after_import`.
pub fn regenerate(conn: &Connection, business_id: i64) -> ApiResult<usize> {
    let scale = Scale::read(conn, business_id)?;
    let found = checks::find(conn, business_id, &scale.currency, scale.as_of)?;
    let mut keep = HashSet::with_capacity(found.len());
    for r in &found {
        upsert(conn, business_id, &scale, r)?;
        keep.insert(r.fingerprint.clone());
    }
    clear_stale(conn, business_id, "money_in/", &keep)?;
    let raised = raise_findings(conn, business_id, &scale)?;
    rescore(conn, business_id, &scale)?;
    Ok(found.len() + raised)
}

/// Queue what the bill, fee, receivable, subscription and dispute checks found.
fn raise_findings(conn: &Connection, business_id: i64, scale: &Scale) -> ApiResult<usize> {
    const PREFIX: &str = "found/";
    let found = crate::support::findings(conn, business_id)?;
    let mut keep = HashSet::with_capacity(found.len());
    for f in found {
        let fingerprint = format!("{PREFIX}{}", f.fingerprint);
        let kind = finding_kind(f.kind)
            .ok_or_else(|| ApiError::internal(format!("unknown finding kind {}", f.kind)))?;
        let due_on = f.due_on.as_deref().map(parse_iso).transpose()?;
        upsert(
            conn,
            business_id,
            scale,
            &Raise {
                kind,
                fingerprint: fingerprint.clone(),
                title: f.title,
                summary: f.summary,
                subject: RecordRef { kind: f.subject_kind, id: f.subject_id },
                cash_impact_minor: f.cash_impact_minor,
                due_on,
                category_id: f.category_id,
                breaks_buffer: false,
            },
        )?;
        keep.insert(fingerprint);
    }
    clear_stale(conn, business_id, PREFIX, &keep)?;
    Ok(keep.len())
}

fn finding_kind(kind: &str) -> Option<ExceptionKind> {
    use ExceptionKind as K;
    Some(match kind {
        "duplicate_bill" => K::DuplicateBill,
        "paid_twice" | "duplicate_charge" => K::DuplicateCharge,
        "credit_missing" => K::MissingCredit,
        "price_rise" => K::PriceIncrease,
        "new_fee" => K::NewFee,
        "fee_increase" => K::FeeIncrease,
        "subscription_increase" | "trial_converted" => K::SubscriptionIncrease,
        "invoice_likely_late" => K::OverdueInvoice,
        "dispute_deadline" => K::ChargebackDeadline,
        _ => return None,
    })
}
