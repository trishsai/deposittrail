//! Why sales are up but cash is tight.
//!
//! Owner: package E.

use crate::api::types::{Avail, Bridge, BridgeReq};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `cash_bridge`. Why cash moved: start balance plus signed steps equals end balance.
pub fn bridge(_ctx: &Ctx, _req: BridgeReq) -> ApiResult<Avail<Bridge>> {
    Err(ApiError::NotImplemented("cash_bridge"))
}
