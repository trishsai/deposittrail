//! Customers, invoices, reminders and promises. Owner: package D.

use super::{Drill, EvidenceRow, IsoDate, Money, PageReq, RecordRef, SourceRef};

dto! {
    pub struct AgingBucket {
        pub key: String,
        pub label: String,
        pub min_days: i64,
        pub max_days: Option<i64>,
        pub amount: Money,
        pub count: i64,
        pub drill: Drill,
    }

    pub struct ReceivablesOverview {
        pub as_of: IsoDate,
        pub open_total: Money,
        pub overdue_total: Money,
        pub disputed_total: Money,
        pub open_drill: Drill,
        pub overdue_drill: Drill,
        pub disputed_drill: Drill,
        pub buckets: Vec<AgingBucket>,
        pub top_customers: Vec<CustomerSummary>,
        pub attention: Vec<InvoiceSummary>,
    }

    #[ts(optional_fields = nullable)]
    pub struct CustomersListReq {
        pub business_id: i64,
        pub search: Option<String>,
        pub page: Option<PageReq>,
    }

    pub struct CustomerSummary {
        pub r#ref: RecordRef,
        pub name: String,
        pub open: Money,
        pub overdue: Money,
        pub open_count: i64,
        pub typical_days_late: Option<i64>,
        pub last_paid_on: Option<IsoDate>,
        pub drill: Drill,
    }

    pub struct CustomerList {
        pub rows: Vec<CustomerSummary>,
        pub total_count: i64,
        pub next_cursor: Option<String>,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum InvoiceStatus { Open, Partial, Overdue, Disputed, Paid, Void }

    pub struct InvoiceSummary {
        pub r#ref: RecordRef,
        pub number: String,
        pub customer: RecordRef,
        pub customer_name: String,
        pub issued_on: IsoDate,
        pub due_on: Option<IsoDate>,
        pub amount: Money,
        pub paid: Money,
        pub open: Money,
        pub status: InvoiceStatus,
        pub days_overdue: i64,
        /// Part of `open` that a strong suggested match covers, waiting to be confirmed.
        /// Such money is not late: review the match before chasing it.
        pub awaiting_confirmation: Option<Money>,
    }

    pub struct PaymentPattern {
        pub sample_size: i64,
        pub median_days_after_due: i64,
        pub worst_days_after_due: i64,
        /// The other end of the spread.
        pub best_days_after_due: i64,
        pub description: String,
    }

    pub struct CustomerDetail {
        pub summary: CustomerSummary,
        pub aliases: Vec<String>,
        pub notes: Option<String>,
        pub invoices: Vec<InvoiceSummary>,
        pub payments: Vec<EvidenceRow>,
        pub pattern: Option<PaymentPattern>,
        pub promises: Vec<Promise>,
        pub next_action: String,
    }

    pub struct InvoiceDetail {
        pub summary: InvoiceSummary,
        pub sources: Vec<SourceRef>,
        pub allocations: Vec<EvidenceRow>,
        pub promises: Vec<Promise>,
        pub reminders: Vec<ReminderDraft>,
        pub notes: Option<String>,
        pub expected_payment_date: Option<IsoDate>,
        pub expected_basis: String,
        pub next_action: String,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum ReminderStage { First, Second, Later }

    pub struct ReminderDraftReq {
        pub business_id: i64,
        pub invoice_id: i64,
        pub stage: ReminderStage,
    }

    #[ts(optional_fields = nullable)]
    pub struct ReminderDraft {
        /// `null` until saved.
        pub id: Option<i64>,
        pub invoice_id: i64,
        pub stage: ReminderStage,
        pub to_email: Option<String>,
        pub subject: String,
        pub body: String,
        pub exported_at: Option<String>,
        /// Set when a suggested match already covers part of the invoice. Show it with the
        /// draft.
        pub warning: Option<String>,
    }

    pub struct ReminderSaveReq { pub business_id: i64, pub draft: ReminderDraft }

    /// Writes a file; the app never sends mail itself.
    #[ts(optional_fields = nullable)]
    pub struct ReminderExportReq {
        pub business_id: i64,
        pub draft_id: i64,
        pub dest_path: Option<String>,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum PromiseStatus { Open, Kept, Broken, Canceled }

    pub struct Promise {
        pub r#ref: RecordRef,
        pub invoice_id: Option<i64>,
        pub customer_id: i64,
        pub promised_on: IsoDate,
        pub amount: Option<Money>,
        pub recorded_at: String,
        pub status: PromiseStatus,
        pub resolved_on: Option<IsoDate>,
        pub note: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct PromiseRecordReq {
        pub business_id: i64,
        pub invoice_id: i64,
        pub promised_on: IsoDate,
        pub amount: Option<Money>,
        pub note: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct PromiseUpdateReq {
        pub business_id: i64,
        pub promise_id: i64,
        pub status: Option<PromiseStatus>,
        pub promised_on: Option<IsoDate>,
        pub note: Option<String>,
    }

    /// Give `invoice_id` or `customer_id`.
    #[ts(optional_fields = nullable)]
    pub struct LatePaymentReq {
        pub business_id: i64,
        pub invoice_id: Option<i64>,
        pub customer_id: Option<i64>,
        pub delay_days: i32,
    }
}
