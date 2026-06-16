//! Recurring-charge detection and renewals.
//!
//! Owner: package D.

use crate::api::types::{
    ContractDateReq, IdReq, RecurringClassifyReq, RecurringDetail, RecurringList, RecurringListReq,
    RecurringSummary, RenewalEntry, RenewalsReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `recurring_list`. Detected recurring charges.
pub fn list(_ctx: &Ctx, _req: RecurringListReq) -> ApiResult<RecurringList> {
    Err(ApiError::NotImplemented("recurring_list"))
}

/// Op `recurring_get`. Occurrences and why it was detected.
pub fn get(_ctx: &Ctx, _req: IdReq) -> ApiResult<RecurringDetail> {
    Err(ApiError::NotImplemented("recurring_get"))
}

/// Op `recurring_classify`. Mark known, needed, canceled or investigate.
pub fn classify(_ctx: &Ctx, _req: RecurringClassifyReq) -> ApiResult<RecurringSummary> {
    Err(ApiError::NotImplemented("recurring_classify"))
}

/// Op `renewals_calendar`. Expected charges and contract renewals in a range.
pub fn renewals(_ctx: &Ctx, _req: RenewalsReq) -> ApiResult<Vec<RenewalEntry>> {
    Err(ApiError::NotImplemented("renewals_calendar"))
}

/// Op `contract_date_add`. Record a contract renewal date.
pub fn contract_date_add(_ctx: &Ctx, _req: ContractDateReq) -> ApiResult<RecurringSummary> {
    Err(ApiError::NotImplemented("contract_date_add"))
}

/// Rebuild `recurring_series` and occurrences, keeping owner classifications.
/// Called by `pipeline::after_import`.
pub fn detect(_conn: &rusqlite::Connection, _business_id: i64) -> ApiResult<usize> {
    Err(ApiError::NotImplemented("recurring.detect"))
}

/// Rows for the Recurring row sets, called by `transactions::rows_query`. Keeping this next to
/// the figure it explains keeps the two equal.
pub fn rows(
    _conn: &rusqlite::Connection,
    _req: &crate::api::types::RowsQueryReq,
) -> ApiResult<crate::api::types::RowPage> {
    Err(ApiError::NotImplemented("recurring.rows"))
}
