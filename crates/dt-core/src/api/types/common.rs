//! Types shared by every screen.

use serde_json::Value;

use super::{IsoDate, Money};

dto! {
    pub struct Empty {}

    pub struct Ok { pub ok: bool }

    pub struct BusinessIdReq { pub business_id: i64 }

    /// A record addressed within a business.
    pub struct IdReq { pub business_id: i64, pub id: i64 }

    /// An id plus an optional owner note.
    #[ts(optional_fields = nullable)]
    pub struct NoteReq { pub business_id: i64, pub id: i64, pub note: Option<String> }

    #[derive(Copy, PartialEq, Eq, Hash)]
    pub enum RefKind {
        Business, Location, Account, SourceFile, SourceRow, ImportBatch, FinancialEvent, Sale,
        Customer, Invoice, CustomerPayment, Processor, BalanceEntry, ProcessorFee, Refund,
        Chargeback, Evidence, Payout, BankTransaction, Vendor, VendorBill, VendorPayment,
        VendorCredit, PurchaseOrder, ReceivingRecord, Product, RecurringSeries, Category,
        MatchGroup, MatchRule, Exception, Promise, Reminder, Assumption, Scenario, Contract,
        Offer, Investigation, Decision, Job,
    }

    /// Something that can be opened.
    #[derive(Copy, PartialEq, Eq, Hash)]
    pub struct RecordRef { pub kind: RefKind, pub id: i64 }

    /// A rectangle on a PDF page, in points from the top left.
    #[derive(Copy)]
    pub struct Region { pub x: f32, pub y: f32, pub width: f32, pub height: f32 }

    /// Where a row came from. `row_number` is 1-based in the original file.
    pub struct SourceRef {
        pub file_id: i64,
        pub file_name: String,
        pub row_number: i64,
        pub page: Option<u32>,
        pub region: Option<Region>,
        pub source_row_id: i64,
    }

    /// How to fetch exactly the rows behind a figure: call `op` with `args`.
    pub struct Drill {
        pub op: String,
        #[ts(type = "unknown")]
        pub args: Value,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum Severity { Urgent, Soon, Watch }

    /// State of a money stage or link. Always shown with text or an icon, never colour alone.
    #[derive(Copy, PartialEq, Eq)]
    pub enum StageState { Matched, InTransit, Missing, Uncertain, Partial }

    #[derive(Copy, PartialEq, Eq)]
    pub enum Certainty { Confirmed, Estimate }

    /// Where the UI should go to show something.
    #[derive(Copy, PartialEq, Eq)]
    pub enum Section {
        Home, MoneyIn, MoneyOut, Fees, Cash, Receivables, Recurring, Chargebacks, Categories,
        Transactions, Imports, Investigations, Settings,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum PeriodKind { Month, Quarter, Last30, Last90, Year, All, Custom }

    /// `anchor` picks the month or quarter (default `as_of`); `start`/`end` are for `custom`.
    #[ts(optional_fields = nullable)]
    pub struct PeriodSelector {
        pub kind: PeriodKind,
        pub anchor: Option<IsoDate>,
        pub start: Option<IsoDate>,
        pub end: Option<IsoDate>,
    }

    /// A resolved period, both ends inclusive.
    pub struct Period { pub start: IsoDate, pub end: IsoDate, pub label: String }

    /// Keyset paging. `cursor` is opaque; pass back `next_cursor`. Default limit 100, max 500.
    #[derive(Default)]
    #[ts(optional_fields = nullable)]
    pub struct PageReq { pub cursor: Option<String>, pub limit: Option<u32> }

    #[derive(Copy, PartialEq, Eq)]
    pub enum SortDir { Asc, Desc }

    pub struct CategoryTag {
        pub r#ref: RecordRef,
        pub name: String,
        pub colour_key: String,
        pub custom_colour: Option<String>,
    }

    #[serde(tag = "type")]
    pub enum FigureValue {
        Money { money: Money },
        Text { text: String },
        Ppm { ppm: i64 },
        Count { count: i64 },
        Date { date: IsoDate },
    }

    pub struct Figure { pub label: String, pub value: FigureValue }

    /// A value that may be impossible to compute because data was never imported.
    /// Never substitute zero for `not_available`.
    #[serde(tag = "state")]
    pub enum Avail<T> {
        Ok { data: T },
        NotAvailable { reason: String, needs: Vec<String> },
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum ExportFormat { Csv, Json, Html, Pdf, Zip }

    pub struct ExportResult {
        /// Absolute path of the written file.
        pub path: String,
        pub file_name: String,
        pub bytes: i64,
        pub rows: Option<i64>,
    }

    pub struct JobRef { pub job_id: i64 }

    /// One row of evidence: the unit every drill-down is made of.
    pub struct EvidenceRow {
        pub r#ref: RecordRef,
        pub date: Option<IsoDate>,
        pub description: String,
        pub counterparty: Option<String>,
        pub amount: Money,
        pub category: Option<CategoryTag>,
        pub state: Option<StageState>,
        pub state_label: Option<String>,
        /// Empty only for derived rows (estimates); then `basis` explains them.
        pub sources: Vec<SourceRef>,
        pub basis: Option<String>,
        pub figures: Vec<Figure>,
    }

    pub struct RowPage {
        pub title: String,
        pub definition: Option<String>,
        pub rows: Vec<EvidenceRow>,
        pub total_count: i64,
        /// Sum over all rows of the set, not only this page; equals the figure drilled from.
        pub total: Option<Money>,
        pub next_cursor: Option<String>,
        /// Set by `unmatched_list` for bank deposits: the same figures Home and the brief state.
        pub deposit_status: Option<DepositStatus>,
    }

    /// Where a deposit stands. A deposit is money in that is not a move between your accounts.
    #[derive(Copy, PartialEq, Eq)]
    pub enum DepositState {
        /// A confirmed match, or explained by its kind (cash, interest, loan advance).
        Confirmed,
        /// At least one suggested match waits for the owner.
        Suggested,
        /// Nothing found.
        Unexplained,
    }

    pub struct DepositTally {
        pub count: i64,
        pub amount: Money,
        pub drill: Drill,
    }

    /// Deposits counted as explained because of what they are.
    pub struct KindTally {
        /// `cash_deposit`, `interest` or `loan_advance`.
        pub kind: String,
        pub label: String,
        pub count: i64,
        pub amount: Money,
    }

    /// The three states of every deposit. `confirmed.amount + suggested.amount +
    /// unexplained.amount = total`. A difference left on a confirmed match counts in
    /// `unexplained` (as one item with the difference as its amount).
    pub struct DepositStatus {
        /// `null` means every imported deposit up to the as-of date.
        pub period: Option<Period>,
        pub total_count: i64,
        pub total: Money,
        pub confirmed: DepositTally,
        pub suggested: DepositTally,
        pub unexplained: DepositTally,
        pub explained_by_kind: Vec<KindTally>,
        pub definition: String,
    }

    pub struct TimelineEvent {
        pub date: IsoDate,
        pub at: Option<String>,
        pub label: String,
        pub amount: Option<Money>,
        pub r#ref: Option<RecordRef>,
        pub sources: Vec<SourceRef>,
        pub state: StageState,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum DecisionState { Pending, Approved, Rejected, Undone }

    pub struct Decision {
        pub id: i64,
        pub action: String,
        pub subject: RecordRef,
        pub state: DecisionState,
        pub proposed_by: String,
        pub note: Option<String>,
        pub created_at: String,
        pub decided_at: Option<String>,
        pub undone_at: Option<String>,
        #[ts(type = "unknown")]
        pub before: Value,
        #[ts(type = "unknown")]
        pub after: Value,
    }
}
