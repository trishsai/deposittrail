//! Transaction tables, drill row sets and search. Owner: package E.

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

    /// Names the exact set of rows behind a figure. The page total equals the figure.
    #[serde(tag = "set")]
    pub enum RowSet {
        CashAvailable,
        ComingIn,
        DueSoon { window_days: u32 },
        Unexplained { period: Option<PeriodSelector> },
        Explained { period: PeriodSelector },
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
        Recurring { series_id: Option<i64> },
        Week { week_start: IsoDate },
        BridgeStep { key: String, period: PeriodSelector },
        Records { refs: Vec<RecordRef> },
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
