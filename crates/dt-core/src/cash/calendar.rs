//! Cash calendar and collision weeks.
//!
//! Owner: package E.

use crate::api::types::{CashCalendar, CashCalendarReq, WeekDetail, WeekGetReq};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `cash_calendar`. Expected money in and out by day, with collision weeks.
pub fn calendar(_ctx: &Ctx, _req: CashCalendarReq) -> ApiResult<CashCalendar> {
    Err(ApiError::NotImplemented("cash_calendar"))
}

/// Op `cash_week_get`. Every item behind one week.
pub fn week_get(_ctx: &Ctx, _req: WeekGetReq) -> ApiResult<WeekDetail> {
    Err(ApiError::NotImplemented("cash_week_get"))
}
