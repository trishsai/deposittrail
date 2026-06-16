//! Invoices, customers, reminders, promises.
//!
//! Owner: package D.

use crate::api::types::{
    Avail, BusinessIdReq, CustomerDetail, CustomerList, CustomersListReq, ExportResult, IdReq,
    InvoiceDetail, LatePaymentReq, Promise, PromiseRecordReq, PromiseUpdateReq,
    ReceivablesOverview, ReminderDraft, ReminderDraftReq, ReminderExportReq, ReminderSaveReq,
    ScenarioResult,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `receivables_overview`. Open, overdue, disputed and aging.
pub fn overview(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Avail<ReceivablesOverview>> {
    Err(ApiError::NotImplemented("receivables_overview"))
}

/// Op `customers_list`. Customers with balances.
pub fn customers_list(_ctx: &Ctx, _req: CustomersListReq) -> ApiResult<CustomerList> {
    Err(ApiError::NotImplemented("customers_list"))
}

/// Op `customer_get`. Invoices, payments, payment pattern and promises.
pub fn customer_get(_ctx: &Ctx, _req: IdReq) -> ApiResult<CustomerDetail> {
    Err(ApiError::NotImplemented("customer_get"))
}

/// Op `invoice_get`. One invoice with allocations and sources.
pub fn invoice_get(_ctx: &Ctx, _req: IdReq) -> ApiResult<InvoiceDetail> {
    Err(ApiError::NotImplemented("invoice_get"))
}

/// Op `reminder_draft`. Draft a polite reminder from invoice facts. Not saved, never sent.
pub fn reminder_draft(_ctx: &Ctx, _req: ReminderDraftReq) -> ApiResult<ReminderDraft> {
    Err(ApiError::NotImplemented("reminder_draft"))
}

/// Op `reminder_save`. Save the owner's edited draft.
pub fn reminder_save(_ctx: &Ctx, _req: ReminderSaveReq) -> ApiResult<ReminderDraft> {
    Err(ApiError::NotImplemented("reminder_save"))
}

/// Op `reminder_export`. Write the draft to a file.
pub fn reminder_export(_ctx: &Ctx, _req: ReminderExportReq) -> ApiResult<ExportResult> {
    Err(ApiError::NotImplemented("reminder_export"))
}

/// Op `promise_record`. Record a promise to pay.
pub fn promise_record(_ctx: &Ctx, _req: PromiseRecordReq) -> ApiResult<Promise> {
    Err(ApiError::NotImplemented("promise_record"))
}

/// Op `promise_update`. Change or close a promise.
pub fn promise_update(_ctx: &Ctx, _req: PromiseUpdateReq) -> ApiResult<Promise> {
    Err(ApiError::NotImplemented("promise_update"))
}

/// Op `late_payment_effect`. Effect of a late payment on the cash outlook.
pub fn late_payment_effect(_ctx: &Ctx, _req: LatePaymentReq) -> ApiResult<Avail<ScenarioResult>> {
    Err(ApiError::NotImplemented("late_payment_effect"))
}

/// Rows for the ReceivablesBucket and CustomerInvoices row sets, called by `transactions::rows_query`. Keeping this next to
/// the figure it explains keeps the two equal.
pub fn rows(
    _conn: &rusqlite::Connection,
    _req: &crate::api::types::RowsQueryReq,
) -> ApiResult<crate::api::types::RowPage> {
    Err(ApiError::NotImplemented("receivables.rows"))
}
