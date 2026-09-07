//! Transaction tables, drill row sets and search.

use super::{IsoDate, Money, PageReq, PeriodSelector, RecordRef, RefKind, SortDir, StageState};

dto! {
    #[derive(Copy, PartialEq, Eq)]
    pub enum Direction { In, Out }

    #[derive(Copy, PartialEq, Eq)]
    pub enum SortKey { Date, Amount, Description }

    #[derive(Copy)]
    pub struct RowSort { pub key: SortKey, pub dir: SortDir }

    #[derive(Default)]
    #[ts(optional_fields = nullable)]
    pub struct TxnFilter {
        pub account_id: Option<i64>,
        pub direction: Option<Direction>,
        pub category_id: Option<i64>,
        pub match_state: Option<StageState>,
        pub date_from: Option<IsoDate>,
        pub date_to: Option<IsoDate>,
        /// Compared against the absolute amount.
        pub amount_min_minor: Option<i64>,
        pub amount_max_minor: Option<i64>,
        pub search: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct TransactionsListReq {
        pub business_id: i64,
        pub filter: Option<TxnFilter>,
        pub sort: Option<RowSort>,
        pub page: Option<PageReq>,
    }

    /// Save any row set as CSV, with the filter, search and order shown on screen.
    #[ts(optional_fields = nullable)]
    pub struct RowsExportReq {
        pub business_id: i64,
        pub query: RowSet,
        pub sort: Option<RowSort>,
        pub search: Option<String>,
        /// Absolute path; defaults to the exports folder.
        pub dest_path: Option<String>,
    }

    /// Names the exact set of rows behind a figure. The page total equals the figure.
    #[serde(tag = "set")]
    pub enum RowSet {
        CashAvailable,
        ComingIn,
        DueSoon { window_days: u32 },
        Unexplained { period: Option<PeriodSelector> },
        Explained { period: PeriodSelector },
        /// The deposits in one state; `period` null means every imported deposit.
        Deposits { state: super::DepositState, period: Option<PeriodSelector> },
        /// Deposits not fully explained: suggested, unexplained, or left with a difference.
        OpenDeposits { period: Option<PeriodSelector> },
        Fees {
            processor_id: Option<i64>,
            period: PeriodSelector,
            fee_name: Option<String>,
            fee_kind: Option<super::FeeKind>,
        },
        CardVolume { processor_id: Option<i64>, period: PeriodSelector },
        CashMovement { start: IsoDate, end: IsoDate, direction: Option<Direction> },
        /// `category_id` null means uncategorised; absent category filter is `Spending`.
        Category { category_id: Option<i64>, period: PeriodSelector },
        Spending { period: PeriodSelector },
        BankTransactions { filter: TxnFilter },
        Sales { period: PeriodSelector },
        Refunds { period: PeriodSelector },
        Payout { payout_id: i64 },
        ReceivablesBucket { bucket: String },
        CustomerInvoices { customer_id: i64 },
        VendorBills { vendor_id: Option<i64>, open_only: bool },
        /// `kind` narrows the monthly list to subscriptions or to obligations.
        Recurring { series_id: Option<i64>, kind: Option<super::RecurringKind> },
        Week { week_start: IsoDate },
        BridgeStep { key: String, period: PeriodSelector },
        Records { refs: Vec<RecordRef> },
        /// The invoices on one money route, each at the amount this money paid of it.
        RouteInvoices { anchor: RecordRef },
        /// Every time one vendor charged one extra, such as a delivery surcharge.
        Charges { vendor_id: i64, name: String },
        /// Named vendor bills, each at what it was billed for.
        Bills { ids: Vec<i64> },
    }

    #[ts(optional_fields = nullable)]
    pub struct RowsQueryReq {
        pub business_id: i64,
        pub query: RowSet,
        pub sort: Option<RowSort>,
        pub search: Option<String>,
        pub page: Option<PageReq>,
    }

    #[ts(optional_fields = nullable)]
    pub struct SearchReq { pub business_id: i64, pub query: String, pub limit: Option<u32> }

    pub struct SearchHit {
        pub r#ref: RecordRef,
        pub title: String,
        pub subtitle: String,
        pub amount: Option<Money>,
        pub date: Option<IsoDate>,
    }

    pub struct SearchGroup { pub kind: RefKind, pub hits: Vec<SearchHit> }

    pub struct SearchResults { pub query: String, pub groups: Vec<SearchGroup> }
}
