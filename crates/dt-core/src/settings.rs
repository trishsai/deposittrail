//! Key/value settings, global (`business_id` absent) or per business.
//!
//! Owner: architect (complete).

use std::collections::BTreeMap;

use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::api::types::{Settings, SettingsGetReq, SettingsSetReq};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Effective settings: global values, overridden by the business's own.
pub fn all(conn: &Connection, business_id: Option<i64>) -> ApiResult<BTreeMap<String, Value>> {
    let mut stmt = conn.prepare(
        "SELECT key, value_json FROM settings
         WHERE business_id IS NULL OR business_id = ?1
         ORDER BY business_id IS NOT NULL",
    )?;
    let rows =
        stmt.query_map([business_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (key, value) = row?;
        out.insert(key, serde_json::from_str(&value)?);
    }
    Ok(out)
}

/// Op `settings_get`.
pub fn get(ctx: &Ctx, req: SettingsGetReq) -> ApiResult<Settings> {
    ctx.db.read(|c| Ok(Settings { business_id: req.business_id, values: all(c, req.business_id)? }))
}

/// Op `settings_set`. A `null` value removes the key.
pub fn set(ctx: &Ctx, req: SettingsSetReq) -> ApiResult<Settings> {
    let value = req.value.to_string();
    if req.key.is_empty() || req.key.len() > 100 || value.len() > 64 * 1024 {
        return Err(ApiError::invalid("that setting is empty or too large"));
    }
    ctx.db.write(|tx| {
        tx.execute(
            "DELETE FROM settings WHERE key = ?1 AND business_id IS ?2",
            params![req.key, req.business_id],
        )?;
        if !req.value.is_null() {
            tx.execute(
                "INSERT INTO settings (business_id, key, value_json) VALUES (?1, ?2, ?3)",
                params![req.business_id, req.key, value],
            )?;
        }
        audit::append(
            tx,
            NewAudit {
                business_id: req.business_id,
                actor: "owner",
                action: "settings.set",
                entity: None,
                detail: json!({ "key": req.key }),
            },
        )?;
        Ok(Settings { business_id: req.business_id, values: all(tx, req.business_id)? })
    })
}
