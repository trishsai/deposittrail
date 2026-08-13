//! Append-only audit trail (deletion is blocked by trigger while the business exists).
//!
//! Owner: architect (append). `list` is owned by package F.

use rusqlite::{Connection, params};
use serde_json::Value;

use crate::api::types::{AuditEntry, AuditListReq, AuditPage, RecordRef};
use crate::context::Ctx;
use crate::error::ApiResult;

pub struct NewAudit<'a> {
    pub business_id: Option<i64>,
    /// `owner`, `agent`, `rule` or `system`.
    pub actor: &'a str,
    /// Dotted verb such as `match.approve`.
    pub action: &'a str,
    pub entity: Option<(&'a str, i64)>,
    /// Never put passphrases, file contents or full account numbers here.
    pub detail: Value,
}

/// Append one event. Call inside the same transaction as the change it records.
pub fn append(conn: &Connection, event: NewAudit<'_>) -> ApiResult<i64> {
    conn.execute(
        "INSERT INTO audit_events (at, business_id, actor, action, entity_kind, entity_id,
             detail_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            crate::dates::now_utc(),
            event.business_id,
            event.actor,
            event.action,
            event.entity.map(|e| e.0),
            event.entity.map(|e| e.1),
            redact_value(&event.detail).to_string(),
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Mask what should never sit in a log: long digit runs (account and card numbers) keep
/// their last four, and email addresses are removed.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            // A run of digits, allowing single spaces or dashes between groups as on cards.
            let mut j = i;
            let mut groups = vec![0_usize];
            while j < chars.len() {
                if chars[j].is_ascii_digit() {
                    if let Some(g) = groups.last_mut() {
                        *g += 1;
                    }
                } else if matches!(chars[j], ' ' | '-')
                    && chars.get(j + 1).is_some_and(char::is_ascii_digit)
                {
                    groups.push(0);
                } else {
                    break;
                }
                j += 1;
            }
            let digits: String = chars[i..j].iter().filter(|c| c.is_ascii_digit()).collect();
            let card_like = digits.len() >= 13 && groups.iter().all(|&g| g >= 4);
            if card_like || groups.iter().any(|&g| g >= 7) {
                out.push_str("••••");
                out.push_str(&digits[digits.len() - 4..]);
            } else {
                out.extend(&chars[i..j]);
            }
            i = j;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out.split(' ')
        .map(|w| if w.contains('@') && w.contains('.') { "[email]" } else { w })
        .collect::<Vec<_>>()
        .join(" ")
}

fn redact_value(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(redact(s)),
        Value::Array(a) => Value::Array(a.iter().map(redact_value).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, v)| (k.clone(), redact_value(v))).collect())
        }
        other => other.clone(),
    }
}

/// Op `audit_list`, newest first.
pub fn list(ctx: &Ctx, req: AuditListReq) -> ApiResult<AuditPage> {
    let limit = crate::shared::page_limit(req.page.as_ref());
    let before: Option<i64> = crate::shared::decode_cursor(req.page.as_ref())?;
    let kind = req
        .entity
        .map(|e| serde_json::to_value(e.kind))
        .transpose()?
        .and_then(|v| v.as_str().map(str::to_string));
    ctx.db.read(|c| {
        let mut stmt = c.prepare(
            "SELECT id, at, actor, action, entity_kind, entity_id, detail_json FROM audit_events
             WHERE (business_id = ?1 OR (business_id IS NULL AND action LIKE 'backup.%'))
               AND (?2 IS NULL OR id < ?2)
               AND (?3 IS NULL OR (entity_kind = ?3 AND entity_id = ?4))
             ORDER BY id DESC LIMIT ?5",
        )?;
        let mut rows = stmt
            .query_map(
                params![req.business_id, before, kind, req.entity.map(|e| e.id), limit as i64 + 1],
                |r| {
                    let kind: Option<String> = r.get(4)?;
                    let id: Option<i64> = r.get(5)?;
                    let entity = kind
                        .and_then(|k| serde_json::from_value(Value::String(k)).ok())
                        .zip(id)
                        .map(|(kind, id)| RecordRef { kind, id });
                    let detail: String = r.get(6)?;
                    Ok(AuditEntry {
                        id: r.get(0)?,
                        at: r.get(1)?,
                        actor: r.get(2)?,
                        action: r.get(3)?,
                        entity,
                        detail: serde_json::from_str(&detail).unwrap_or(Value::Null),
                    })
                },
            )?
            .collect::<Result<Vec<_>, _>>()?;
        let next_cursor = (rows.len() > limit).then(|| {
            rows.truncate(limit);
            crate::shared::encode_cursor(&rows.last().map_or(0, |r| r.id))
        });
        Ok(AuditPage { rows, next_cursor })
    })
}
