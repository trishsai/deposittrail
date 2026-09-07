//! What happens after records change. The one place packages call into each other on import.
//!
//! Each step is idempotent and owned by its module.

use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Run after an import commit or undo: categorise, detect recurring charges, match, then
/// rebuild exceptions. Steps not implemented yet are skipped.
pub fn after_import(ctx: &Ctx, business_id: i64) -> ApiResult<()> {
    let steps: [fn(&rusqlite::Connection, i64) -> ApiResult<usize>; 5] = [
        crate::categories::apply_rules,
        crate::payables::inherit_categories,
        crate::recurring::detect,
        crate::matching::run,
        crate::exceptions::regenerate,
    ];
    for step in steps {
        match ctx.db.write(|tx| step(tx, business_id)) {
            Ok(_) | Err(ApiError::NotImplemented(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
