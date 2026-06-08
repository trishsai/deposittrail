//! Recurring-charge radar. Owner: package D.

use super::{CategoryTag, Certainty, Drill, EvidenceRow, IsoDate, Money, RecordRef};

dto! {
    #[derive(Copy, PartialEq, Eq)]
    pub enum Cadence { Weekly, Biweekly, Monthly, Quarterly, Annual, Irregular }

    #[derive(Copy, PartialEq, Eq)]
    pub enum Classification { Unreviewed, Known, Needed, Canceled, Investigate }

    #[derive(Copy, PartialEq, Eq)]
    pub enum RecurringFlag { PriceIncrease, TrialToPaid, NameVariants, ChargedAfterCancel }

    #[ts(optional_fields = nullable)]
    pub struct RecurringListReq {
        pub business_id: i64,
        pub classification: Option<Classification>,
        pub increased_only: Option<bool>,
    }

    pub struct RecurringSummary {
        pub r#ref: RecordRef,
        pub name: String,
        pub category: Option<CategoryTag>,
        pub cadence: Cadence,
        pub typical: Money,
        pub last: Money,
        pub previous: Option<Money>,
        pub change_ppm: Option<i64>,
        pub last_seen_on: IsoDate,
        pub next_expected_on: Option<IsoDate>,
        pub monthly_equivalent: Money,
        pub classification: Classification,
        pub flags: Vec<RecurringFlag>,
        pub confidence_ppm: i64,
        /// Recent charge amounts, oldest first.
        pub history_minor: Vec<i64>,
        pub drill: Drill,
    }

    pub struct RecurringList {
        pub rows: Vec<RecurringSummary>,
        pub monthly_total: Money,
        pub monthly_drill: Drill,
    }

    pub struct RecurringDetail {
        pub summary: RecurringSummary,
        pub occurrences: Vec<EvidenceRow>,
        pub merchant_names: Vec<String>,
        pub detection_reason: String,
        pub contract_renews_on: Option<IsoDate>,
        pub note: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct RecurringClassifyReq {
        pub business_id: i64,
        pub series_id: i64,
        pub classification: Classification,
        pub note: Option<String>,
    }

    pub struct RenewalsReq { pub business_id: i64, pub start: IsoDate, pub end: IsoDate }

    #[derive(Copy, PartialEq, Eq)]
    pub enum RenewalBasis { ObservedPattern, Contract }

    pub struct RenewalEntry {
        pub date: IsoDate,
        pub series: RecordRef,
        pub name: String,
        pub amount: Money,
        pub certainty: Certainty,
        pub basis: RenewalBasis,
    }

    #[ts(optional_fields = nullable)]
    pub struct ContractDateReq {
        pub business_id: i64,
        pub series_id: i64,
        pub renews_on: IsoDate,
        pub note: Option<String>,
    }
}
