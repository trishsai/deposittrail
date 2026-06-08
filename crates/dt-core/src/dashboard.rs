//! Home screen figures. Definitions are in docs/API.md; rows behind them come from `transactions::rows_query`.
//!
//! Owner: package E.

use crate::api::types::{Dashboard, DashboardReq};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `dashboard_get`. Everything on the home screen; see the computed-figure definitions.
pub fn get(_ctx: &Ctx, _req: DashboardReq) -> ApiResult<Dashboard> {
    Err(ApiError::NotImplemented("dashboard_get"))
}
