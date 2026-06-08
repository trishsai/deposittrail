//! What-if adjustments and can-we-pay.
//!
//! Owner: package E.

use crate::api::types::{
    Avail, BusinessIdReq, CanPay, CanPayReq, Scenario, ScenarioApplyReq, ScenarioResult,
    ScenarioSaveReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `cash_scenario_apply`. Baseline against adjusted outlook. Stores nothing.
pub fn apply(_ctx: &Ctx, _req: ScenarioApplyReq) -> ApiResult<Avail<ScenarioResult>> {
    Err(ApiError::NotImplemented("cash_scenario_apply"))
}

/// Op `cash_scenario_save`. Save named adjustments.
pub fn save(_ctx: &Ctx, _req: ScenarioSaveReq) -> ApiResult<Scenario> {
    Err(ApiError::NotImplemented("cash_scenario_save"))
}

/// Op `cash_scenarios_list`. Saved scenarios.
pub fn list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<Scenario>> {
    Err(ApiError::NotImplemented("cash_scenarios_list"))
}

/// Op `cash_ask_can_pay`. Whether a payment on a date keeps the balance above zero and the owner's buffer.
pub fn ask_can_pay(_ctx: &Ctx, _req: CanPayReq) -> ApiResult<CanPay> {
    Err(ApiError::NotImplemented("cash_ask_can_pay"))
}
