//! Processor fee X-ray.

use super::{
    Certainty, Drill, ExportFormat, IsoDate, Money, PageReq, Period, PeriodSelector, ProcessorInfo,
};

dto! {
    #[derive(Copy, PartialEq, Eq, Hash)]
    pub enum FeeKind {
        TransactionPercent, TransactionFixed, Transaction, Monthly, Dispute, Adjustment,
        InstantPayout, RefundFeeReturned, Other,
    }

    #[ts(optional_fields = nullable)]
    pub struct FeesReq {
        pub business_id: i64,
        pub processor_id: Option<i64>,
        /// Default: the month of `as_of`.
        pub period: Option<PeriodSelector>,
    }

    pub struct FeePoint {
        pub label: String,
        pub start: IsoDate,
        pub end: IsoDate,
        pub fees: Money,
        pub volume: Money,
        pub rate_ppm: Option<i64>,
        pub drill: Drill,
        pub is_current: bool,
    }

    pub struct ProcessorFeeSummary {
        pub processor: ProcessorInfo,
        pub fees: Money,
        pub volume: Money,
        pub rate_ppm: Option<i64>,
        pub previous_rate_ppm: Option<i64>,
        pub drill: Drill,
    }

    #[ts(optional_fields = nullable)]
    pub struct FeeHistoryReq {
        pub business_id: i64,
        pub processor_id: Option<i64>,
        /// How many calendar months back from today, 1 to 36; 12 by default.
        pub months: Option<u32>,
    }

    pub struct FeeKindAmount { pub kind: FeeKind, pub label: String, pub amount: Money, pub drill: Drill }

    pub struct FeeHistoryMonth {
        pub month: Period,
        /// Today falls in this month, so it is not finished.
        pub is_current: bool,
        pub fees: Money,
        pub volume: Money,
        pub rate_ppm: Option<i64>,
        pub drill: Drill,
        pub kinds: Vec<FeeKindAmount>,
    }

    pub struct FeesOverview {
        pub definition: String,
        pub period: Period,
        pub total_fees: Money,
        pub card_volume: Money,
        pub rate_ppm: Option<i64>,
        pub previous_rate_ppm: Option<i64>,
        pub previous_total: Option<Money>,
        pub series: Vec<FeePoint>,
        pub by_processor: Vec<ProcessorFeeSummary>,
        pub new_fee_count: i64,
        pub fees_drill: Drill,
        pub volume_drill: Drill,
    }

    pub struct FeeComponent {
        pub kind: FeeKind,
        pub label: String,
        pub amount: Money,
        pub share_ppm: i64,
        pub rate_ppm: Option<i64>,
        pub count: i64,
        pub previous: Option<Money>,
        pub original_names: Vec<String>,
        pub drill: Drill,
    }

    #[ts(optional_fields = nullable)]
    pub struct FeeLineItemsReq {
        pub business_id: i64,
        pub processor_id: Option<i64>,
        pub period: Option<PeriodSelector>,
        pub fee_kind: Option<FeeKind>,
        pub name: Option<String>,
        pub page: Option<PageReq>,
    }

    pub struct NewFeeName {
        pub processor: ProcessorInfo,
        pub name: String,
        pub first_seen: IsoDate,
        pub amount_to_date: Money,
        pub occurrences: i64,
        pub drill: Drill,
    }

    pub struct FeeIncrease {
        pub processor: ProcessorInfo,
        pub name: String,
        pub kind: FeeKind,
        pub previous: Money,
        pub current: Money,
        pub change_ppm: i64,
        /// Why this counts as unusual.
        pub rule: String,
        pub drill: Drill,
    }

    #[ts(optional_fields = nullable)]
    pub struct ExpectedRate {
        pub fee_kind: FeeKind,
        pub rate_ppm: Option<i64>,
        pub fixed: Option<Money>,
        pub monthly: Option<Money>,
        pub channel: Option<String>,
        pub notes: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct Contract {
        pub id: Option<i64>,
        pub processor_id: i64,
        pub label: String,
        pub effective_from: Option<IsoDate>,
        pub effective_to: Option<IsoDate>,
        pub rates: Vec<ExpectedRate>,
        pub source_file_id: Option<i64>,
    }

    pub struct ContractGetReq { pub business_id: i64, pub processor_id: i64 }

    pub struct ContractSetReq { pub business_id: i64, pub contract: Contract }

    pub struct CompareLine {
        pub label: String,
        pub expected: Money,
        pub observed: Money,
        pub difference: Money,
        pub calculation: String,
        pub certainty: Certainty,
        pub drill: Drill,
    }

    pub struct ContractComparison {
        pub processor: ProcessorInfo,
        pub period: Period,
        pub expected: Money,
        pub observed: Money,
        pub difference: Money,
        pub lines: Vec<CompareLine>,
        pub uncertainties: Vec<String>,
    }

    pub struct ContractPdfReq { pub business_id: i64, pub file_id: i64 }

    #[ts(optional_fields = nullable)]
    pub struct Offer {
        pub id: Option<i64>,
        pub name: String,
        pub provider: Option<String>,
        pub percent_rate_ppm: i64,
        pub per_transaction: Money,
        pub monthly_fee: Money,
        pub dispute_fee: Option<Money>,
        pub notes: Option<String>,
    }

    pub struct OfferSaveReq { pub business_id: i64, pub offer: Offer }

    #[ts(optional_fields = nullable)]
    pub struct OffersCompareReq {
        pub business_id: i64,
        pub processor_id: Option<i64>,
        pub period: Option<PeriodSelector>,
        pub offer_ids: Vec<i64>,
    }

    pub struct TransactionMix {
        pub card_volume: Money,
        pub transaction_count: i64,
        pub dispute_count: i64,
        pub months: i64,
    }

    pub struct OfferLine { pub label: String, pub amount: Money, pub calculation: String }

    pub struct OfferEstimate {
        pub offer: Offer,
        pub estimated: Money,
        /// Estimated minus current; negative means the offer would cost less.
        pub difference: Money,
        pub lines: Vec<OfferLine>,
    }

    pub struct OfferComparison {
        pub period: Period,
        pub mix: TransactionMix,
        pub current: Money,
        pub offers: Vec<OfferEstimate>,
        pub assumptions: Vec<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct FeeExportReq {
        pub business_id: i64,
        pub processor_id: Option<i64>,
        pub period: Option<PeriodSelector>,
        pub format: ExportFormat,
        pub dest_path: Option<String>,
    }
}
