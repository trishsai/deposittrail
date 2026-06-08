//! Short-term outlook and its assumptions. Takes `as_of`; never reads the clock.
//!
//! Owner: package E.

use crate::api::types::{
    Assumption, AssumptionSaveReq, Avail, BusinessIdReq, IdReq, Ok, Outlook, OutlookReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `cash_outlook`. Daily expected and low balance with assumptions.
pub fn outlook(_ctx: &Ctx, _req: OutlookReq) -> ApiResult<Avail<Outlook>> {
    Err(ApiError::NotImplemented("cash_outlook"))
}

/// Op `cash_assumptions_list`. Stored and history-derived assumptions with provenance.
pub fn assumptions_list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<Assumption>> {
    Err(ApiError::NotImplemented("cash_assumptions_list"))
}

/// Op `cash_assumption_save`. Create or update an assumption.
pub fn assumption_save(_ctx: &Ctx, _req: AssumptionSaveReq) -> ApiResult<Assumption> {
    Err(ApiError::NotImplemented("cash_assumption_save"))
}

/// Op `cash_assumption_delete`. Delete a stored assumption.
pub fn assumption_delete(_ctx: &Ctx, _req: IdReq) -> ApiResult<Ok> {
    Err(ApiError::NotImplemented("cash_assumption_delete"))
}
