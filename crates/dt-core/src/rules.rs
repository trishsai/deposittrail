//! Editable matching rules, learned only from matches the owner approved.
//!
//! A rule never confirms anything by itself that is not exact and unique: `payer_alias` and
//! `vendor_alias` teach who a bank text means, `description_link` teaches which processor it
//! means, and `amount_tolerance` only ranks a near miss higher, with the owner's stated reason.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::api::types::{
    BusinessIdReq, MatchRule, MatchRuleDisableReq, MatchRuleUpdateReq, RecordRef, RefKind,
    RulePreview,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::dates::now_utc;
use crate::error::{ApiError, ApiResult};
use crate::matching::{decide, normalize};
use crate::money::Money;

struct NewRule {
    kind: &'static str,
    name: String,
    criteria: Value,
}

/// Learn from an approved group. Returns `None` when there is nothing reusable in it, or the
/// same rule already exists.
pub fn learn(
    conn: &Connection,
    business_id: i64,
    group_id: i64,
    note: Option<&str>,
) -> ApiResult<Option<i64>> {
    let (kind, difference): (String, i64) = conn.query_row(
        "SELECT kind, difference_minor FROM match_groups WHERE id = ?1 AND business_id = ?2",
        [group_id, business_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let description: Option<String> = conn
        .query_row(
            "SELECT t.description_raw FROM match_members m
             JOIN bank_transactions t ON t.id = m.record_id
             WHERE m.match_group_id = ?1 AND m.record_kind = 'bank_transaction'
               AND m.role = 'target' ORDER BY m.id LIMIT 1",
            [group_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(description) = description else { return Ok(None) };
    let text = decide::learnable_text(&description);

    let new = if difference != 0 && kind == "payout_deposit" {
        let processor: Option<i64> = conn
            .query_row(
                "SELECT p.processor_id FROM match_members m JOIN payouts p ON p.id = m.record_id
                 WHERE m.match_group_id = ?1 AND m.record_kind = 'payout' LIMIT 1",
                [group_id],
                |r| r.get(0),
            )
            .optional()?;
        let why = note.map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| {
            ApiError::invalid("add a note saying why a difference like this is acceptable")
        })?;
        NewRule {
            kind: "amount_tolerance",
            name: format!("Small differences: {why}"),
            criteria: json!({
                "processor_id": processor,
                "max_difference_minor": difference.saturating_abs(),
                "why": why,
            }),
        }
    } else {
        let Some(text) = text else { return Ok(None) };
        let (sql, rule_kind, field) = match kind.as_str() {
            "invoice_payment" => (
                "SELECT c.id, c.name FROM match_members m
                 JOIN customer_invoices i ON i.id = m.record_id
                 JOIN customers c ON c.id = i.customer_id
                 WHERE m.match_group_id = ?1 AND m.record_kind = 'invoice'",
                "payer_alias",
                "customer_id",
            ),
            "bill_payment" => (
                "SELECT v.id, v.name FROM match_members m
                 JOIN vendor_bills b ON b.id = m.record_id JOIN vendors v ON v.id = b.vendor_id
                 WHERE m.match_group_id = ?1 AND m.record_kind = 'vendor_bill'",
                "vendor_alias",
                "vendor_id",
            ),
            "payout_deposit" => (
                "SELECT c.id, c.name FROM match_members m
                 JOIN payouts p ON p.id = m.record_id JOIN processors c ON c.id = p.processor_id
                 WHERE m.match_group_id = ?1 AND m.record_kind = 'payout' ORDER BY c.id",
                "description_link",
                "processor_id",
            ),
            _ => return Ok(None),
        };
        let mut parties: Vec<(i64, String)> = conn
            .prepare(sql)?
            .query_map([group_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        parties.dedup();
        let [(party, name)] = parties.as_slice() else { return Ok(None) };
        // Text that already names them in full teaches nothing.
        if normalize(&text).contains(&normalize(name)) {
            return Ok(None);
        }
        NewRule {
            kind: rule_kind,
            name: format!("\"{text}\" means {name}"),
            criteria: json!({ "payer_text": text, field: party }),
        }
    };

    let criteria = new.criteria.to_string();
    let existing: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM match_rules WHERE business_id = ?1 AND kind = ?2
             AND criteria_json = ?3)",
        params![business_id, new.kind, criteria],
        |r| r.get(0),
    )?;
    if existing {
        return Ok(None);
    }
    let now = now_utc();
    conn.execute(
        "INSERT INTO match_rules (business_id, name, kind, criteria_json, action_json,
             created_at, updated_at) VALUES (?1, ?2, ?3, ?4, '{}', ?5, ?5)",
        params![business_id, new.name, new.kind, criteria, now],
    )?;
    let id = conn.last_insert_rowid();
    write_alias(conn, business_id, id, new.kind, &new.criteria)?;
    Ok(Some(id))
}

/// Customer and vendor aliases carry the rule so the rest of the app can show the name.
fn write_alias(
    conn: &Connection,
    business_id: i64,
    rule_id: i64,
    kind: &str,
    criteria: &Value,
) -> ApiResult<()> {
    let (table, column) = match kind {
        "payer_alias" => ("customer_aliases", "customer_id"),
        "vendor_alias" => ("vendor_aliases", "vendor_id"),
        _ => return Ok(()),
    };
    conn.execute(&format!("DELETE FROM {table} WHERE match_rule_id = ?1"), [rule_id])?;
    let text = criteria["payer_text"].as_str().unwrap_or_default();
    conn.execute(
        &format!(
            "INSERT OR IGNORE INTO {table} (business_id, {column}, alias, normalized_alias,
                 source, match_rule_id) VALUES (?1, ?2, ?3, ?4, 'learned', ?5)"
        ),
        params![business_id, criteria[column].as_i64(), text, normalize(text).trim(), rule_id],
    )?;
    Ok(())
}

fn name_of(conn: &Connection, table: &str, id: Option<i64>) -> ApiResult<String> {
    // `table` is a literal from `describe`.
    Ok(conn
        .query_row(&format!("SELECT name FROM {table} WHERE id = ?1"), [id], |r| r.get(0))
        .optional()?
        .unwrap_or_else(|| "a record that was removed".into()))
}

fn describe(conn: &Connection, kind: &str, criteria: &Value, currency: &str) -> ApiResult<String> {
    let text = criteria["payer_text"].as_str().unwrap_or_default();
    Ok(match kind {
        "payer_alias" => format!(
            "Reads bank text containing \"{text}\" as customer {}.",
            name_of(conn, "customers", criteria["customer_id"].as_i64())?
        ),
        "vendor_alias" => format!(
            "Reads bank text containing \"{text}\" as vendor {}.",
            name_of(conn, "vendors", criteria["vendor_id"].as_i64())?
        ),
        "description_link" => format!(
            "Reads bank text containing \"{text}\" as coming from {}.",
            name_of(conn, "processors", criteria["processor_id"].as_i64())?
        ),
        "amount_tolerance" => format!(
            "Suggests a payout that differs from a deposit by up to {}, because: {}. It never \
             confirms one on its own.",
            Money::new(criteria["max_difference_minor"].as_i64().unwrap_or(0), currency),
            criteria["why"].as_str().unwrap_or("no reason recorded")
        ),
        _ => "A rule from an earlier version.".into(),
    })
}

/// The bank lines without a confirmed match that the rule would read differently, newest
/// first.
fn reads(conn: &Connection, business_id: i64, criteria: &Value) -> ApiResult<Vec<i64>> {
    let text = criteria["payer_text"].as_str().unwrap_or_default();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let phrase = normalize(text);
    let mut stmt = conn.prepare(
        "SELECT t.id, t.description_raw FROM bank_transactions t
         WHERE t.business_id = ?1 AND NOT EXISTS (
             SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
             WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
               AND g.status IN ('auto_confirmed','approved'))
         ORDER BY t.posted_on DESC, t.id DESC",
    )?;
    let rows =
        stmt.query_map([business_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut ids = Vec::new();
    for row in rows {
        let (id, description) = row?;
        if normalize(&description).contains(&phrase) {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn preview(
    conn: &Connection,
    business_id: i64,
    criteria: &Value,
    currency: &str,
) -> ApiResult<(i64, Vec<String>)> {
    let ids = reads(conn, business_id, criteria)?;
    let mut lines = Vec::new();
    for id in ids.iter().take(5) {
        lines.push(conn.query_row(
            "SELECT posted_on, description_raw, amount_minor FROM bank_transactions WHERE id = ?1",
            [id],
            |r| {
                Ok(format!(
                    "{} {} {}",
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    Money::new(r.get(2)?, currency)
                ))
            },
        )?);
    }
    Ok((i64::try_from(ids.len()).unwrap_or(i64::MAX), lines))
}

/// A rule as it would be saved, with up to fifty of the lines it would read.
pub(crate) fn would_affect(
    conn: &Connection,
    business_id: i64,
    rule_id: i64,
) -> ApiResult<RulePreview> {
    let saved = rule(conn, business_id, rule_id)?;
    let ids = reads(conn, business_id, &saved.criteria)?;
    let affected = ids
        .iter()
        .take(50)
        .map(|&id| {
            let record = RecordRef { kind: RefKind::BankTransaction, id };
            crate::matching::figures_evidence(conn, business_id, record)
        })
        .collect::<ApiResult<Vec<_>>>()?;
    Ok(RulePreview {
        name: saved.name,
        description: saved.description,
        affected_count: saved.preview_count,
        affected,
    })
}

fn rule(conn: &Connection, business_id: i64, id: i64) -> ApiResult<MatchRule> {
    let currency = crate::business::get(conn, business_id)?.currency;
    let (name, kind, criteria, enabled, learned, times, created): (
        String,
        String,
        String,
        bool,
        Option<i64>,
        i64,
        String,
    ) = conn
        .query_row(
            "SELECT name, kind, criteria_json, enabled, learned_from_decision_id, times_applied,
                    created_at FROM match_rules WHERE id = ?1 AND business_id = ?2",
            [id, business_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("that rule"))?;
    let criteria: Value = serde_json::from_str(&criteria)?;
    let (preview_count, preview) = preview(conn, business_id, &criteria, &currency)?;
    Ok(MatchRule {
        id,
        name,
        description: describe(conn, &kind, &criteria, &currency)?,
        kind,
        criteria,
        enabled,
        learned_from: learned.map(|d| decide::decision(conn, business_id, d)).transpose()?,
        times_applied: times,
        created_at: created,
        preview_count,
        preview,
    })
}

/// Op `match_rules_list`. Learned and explicit matching rules.
pub fn list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<MatchRule>> {
    ctx.db.read(|c| {
        let ids: Vec<i64> = c
            .prepare("SELECT id FROM match_rules WHERE business_id = ?1 ORDER BY id")?
            .query_map([req.business_id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        ids.into_iter().map(|id| rule(c, req.business_id, id)).collect()
    })
}

/// Edited criteria keep the same fields; only their values may change.
fn check_criteria(kind: &str, old: &Value, new: &Value) -> ApiResult<()> {
    let same_fields = old
        .as_object()
        .zip(new.as_object())
        .is_some_and(|(a, b)| a.len() == b.len() && a.keys().all(|k| b.contains_key(k)));
    let text_ok = new["payer_text"].as_str().is_some_and(|t| normalize(t).trim().len() >= 4);
    let ok = same_fields
        && match kind {
            "payer_alias" => text_ok && new["customer_id"].as_i64().is_some(),
            "vendor_alias" => text_ok && new["vendor_id"].as_i64().is_some(),
            "description_link" => text_ok && new["processor_id"].as_i64().is_some(),
            "amount_tolerance" => {
                new["max_difference_minor"].as_i64().is_some_and(|n| n >= 0)
                    && new["why"].as_str().is_some_and(|w| !w.trim().is_empty())
            }
            _ => false,
        };
    if ok {
        Ok(())
    } else {
        Err(ApiError::invalid(
            "keep the same fields, with bank text of at least four letters or a stated reason",
        ))
    }
}

fn log(conn: &Connection, business_id: i64, rule_id: i64, action: &str) -> ApiResult<()> {
    audit::append(
        conn,
        NewAudit {
            business_id: Some(business_id),
            actor: "owner",
            action,
            entity: Some(("match_rule", rule_id)),
            detail: json!({}),
        },
    )?;
    Ok(())
}

/// Op `match_rules_update`. Edit a rule. Takes effect the next time matching runs.
pub fn update(ctx: &Ctx, req: MatchRuleUpdateReq) -> ApiResult<MatchRule> {
    ctx.db.write(|tx| {
        let old = rule(tx, req.business_id, req.rule_id)?;
        let name = req.name.clone().unwrap_or(old.name);
        if name.trim().is_empty() || name.len() > 200 {
            return Err(ApiError::invalid("enter a rule name"));
        }
        let criteria = match &req.criteria {
            Some(new) => {
                check_criteria(&old.kind, &old.criteria, new)?;
                new.clone()
            }
            None => old.criteria,
        };
        tx.execute(
            "UPDATE match_rules SET name = ?2, criteria_json = ?3, updated_at = ?4 WHERE id = ?1",
            params![req.rule_id, name.trim(), criteria.to_string(), now_utc()],
        )?;
        write_alias(tx, req.business_id, req.rule_id, &old.kind, &criteria)?;
        log(tx, req.business_id, req.rule_id, "rule.update")?;
        rule(tx, req.business_id, req.rule_id)
    })
}

/// Op `match_rules_disable`. Disable or re-enable a rule.
pub fn disable(ctx: &Ctx, req: MatchRuleDisableReq) -> ApiResult<MatchRule> {
    ctx.db.write(|tx| {
        rule(tx, req.business_id, req.rule_id)?;
        tx.execute(
            "UPDATE match_rules SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
            params![req.rule_id, !req.disabled, now_utc()],
        )?;
        let action = if req.disabled { "rule.disable" } else { "rule.enable" };
        log(tx, req.business_id, req.rule_id, action)?;
        rule(tx, req.business_id, req.rule_id)
    })
}
