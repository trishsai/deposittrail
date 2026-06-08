//! Deterministic investigations with the same step/finding/citation shape as model ones.
//! Owner: package F.

use crate::api::types::{Investigation, InvestigationStartReq};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

pub fn investigate(_ctx: &Ctx, _request: &InvestigationStartReq) -> ApiResult<Investigation> {
    Err(ApiError::NotImplemented("agent.rules"))
}
