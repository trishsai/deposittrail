//! Categories and spending. Owner: package D.

use super::{CategoryTag, Drill, EvidenceRow, IsoDate, Money, Period, PeriodSelector, RecordRef};

dto! {
    #[derive(Copy, PartialEq, Eq)]
    pub enum CategoryKind { Expense, Income, Transfer }

    pub struct Category {
        pub id: i64,
        pub key: Option<String>,
        pub name: String,
        pub kind: CategoryKind,
        pub colour_key: String,
        /// `#rrggbb` chosen by the owner; overrides `colour_key`.
        pub custom_colour: Option<String>,
        pub is_custom: bool,
    }

    #[ts(optional_fields = nullable)]
    pub struct CategoryCreateReq {
        pub business_id: i64,
        pub name: String,
        pub kind: CategoryKind,
        pub colour_key: String,
        pub custom_colour: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct CategoryUpdateReq {
        pub business_id: i64,
        pub id: i64,
        pub name: Option<String>,
        pub colour_key: Option<String>,
        /// Empty string returns to the palette colour.
        pub custom_colour: Option<String>,
    }

    pub struct CategorySpend {
        pub category: CategoryTag,
        pub amount: Money,
        pub share_ppm: i64,
        /// Against the previous period of equal length.
        pub change_ppm: Option<i64>,
        pub sparkline: Vec<i64>,
        pub drill: Drill,
    }

    #[ts(optional_fields = nullable)]
    pub struct SpendingReq { pub business_id: i64, pub period: Option<PeriodSelector> }

    pub struct CategoryAmount { pub category_id: i64, pub amount: Money }

    pub struct SpendingBucket {
        pub label: String,
        pub start: IsoDate,
        pub end: IsoDate,
        pub total: Money,
        pub by_category: Vec<CategoryAmount>,
        pub drill: Drill,
    }

    pub struct Spending {
        pub period: Period,
        pub total: Money,
        pub total_drill: Drill,
        pub categories: Vec<CategorySpend>,
        pub series: Vec<SpendingBucket>,
        pub uncategorised: Money,
        pub uncategorised_drill: Drill,
    }

    #[ts(optional_fields = nullable)]
    pub struct CategoryDetailReq {
        pub business_id: i64,
        pub category_id: i64,
        pub period: Option<PeriodSelector>,
    }

    pub struct MerchantSpend { pub name: String, pub amount: Money, pub count: i64, pub drill: Drill }

    pub struct CategoryDetail {
        pub spend: CategorySpend,
        pub period: Period,
        pub previous: Option<Money>,
        pub series: Vec<SpendingBucket>,
        pub merchants: Vec<MerchantSpend>,
        pub recent: Vec<EvidenceRow>,
    }

    #[ts(optional_fields = nullable)]
    pub struct CategoryAssignReq {
        pub business_id: i64,
        pub refs: Vec<RecordRef>,
        pub category_id: i64,
        /// Also categorise future rows from the same counterparty.
        pub create_rule: Option<bool>,
    }

    pub struct CategoryAssignResult { pub updated: i64, pub rule_id: Option<i64> }

    #[derive(Copy, PartialEq, Eq)]
    pub enum RuleField { Counterparty, Description }

    #[derive(Copy, PartialEq, Eq)]
    pub enum MatchType { Contains, Exact, Prefix }

    #[ts(optional_fields = nullable)]
    pub struct CategoryRule {
        pub id: Option<i64>,
        pub category_id: i64,
        pub field: RuleField,
        pub pattern: String,
        pub match_type: MatchType,
        pub priority: i64,
        pub enabled: bool,
        /// `user`, `learned` or `builtin`.
        pub source: Option<String>,
    }

    pub struct CategoryRuleSaveReq { pub business_id: i64, pub rule: CategoryRule }
}
