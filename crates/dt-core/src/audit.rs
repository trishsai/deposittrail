//! Append-only audit trail (deletion is blocked by trigger while the business exists).
//!
//! Owner: architect (append). `list` is owned by package F.

use rusqlite::{Connection, params};
use serde_json::Value;

use crate::api::types::{AuditListReq, AuditPage};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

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
            event.detail.to_string(),
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Op `audit_list`, newest first.
pub fn list(_ctx: &Ctx, _req: AuditListReq) -> ApiResult<AuditPage> {
    Err(ApiError::NotImplemented("audit_list"))
}
