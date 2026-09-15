//! Home screen and morning brief.

use super::{
    Avail, CategorySpend, CategoryTag, DepositStatus, Drill, ExceptionKind, Figure, IsoDate, Money,
    Period, PeriodSelector, RecordRef, Route, Section, Severity,
};

dto! {
    #[ts(optional_fields = nullable)]
    pub struct DashboardReq {
        pub business_id: i64,
        /// Period for the gauge (default: the month of `as_of`).
        pub period: Option<PeriodSelector>,
        /// Which money route to select (default: the most relevant recent deposit).
        pub route_ref: Option<RecordRef>,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum Tone { Calm, Attention, Urgent }

    pub struct Headline {
        pub text: String,
        /// The same point in at most 34 characters.
        pub short: String,
        pub tone: Tone,
        pub drill: Drill,
        pub reason_codes: Vec<String>,
    }

    pub struct Freshness {
        pub last_import_at: Option<String>,
        pub bank_through: Option<IsoDate>,
        pub files_count: i64,
        /// Days from `bank_through` to `as_of`.
        pub stale_days: Option<i64>,
    }

    pub struct SparkPoint { pub date: IsoDate, pub value_minor: i64 }

    pub struct AccountBalance {
        pub r#ref: RecordRef,
        pub name: String,
        pub kind: super::AccountKind,
        pub amount: Money,
        pub as_of: IsoDate,
        pub drill: Drill,
    }

    pub struct CashAvailable {
        /// Which accounts `amount` adds up, such as "Checking and savings".
        pub accounts_label: String,
        pub r#ref: Option<RecordRef>,
        pub amount: Money,
        pub as_of: IsoDate,
        pub accounts: Vec<AccountBalance>,
        pub drill: Drill,
        pub sparkline: Vec<SparkPoint>,
        /// Accounts left out because no balance is known for them.
        pub missing: Vec<String>,
    }

    pub struct ComingIn {
        pub amount: Money,
        pub count: i64,
        pub next_date: Option<IsoDate>,
        /// The part that should have arrived by now: payouts the bank records pass over and
        /// invoices past their due date.
        pub late: Money,
        pub drill: Drill,
        pub sparkline: Vec<SparkPoint>,
    }

    pub struct DueSoon {
        pub amount: Money,
        pub count: i64,
        pub window_days: u32,
        pub drill: Drill,
        pub sparkline: Vec<SparkPoint>,
    }

    pub struct Unexplained {
        pub amount: Money,
        pub count: i64,
        pub drill: Drill,
        pub sparkline: Vec<SparkPoint>,
    }

    pub struct EffectiveFee {
        pub rate_ppm: i64,
        pub previous_rate_ppm: Option<i64>,
        pub period: Period,
        pub definition: String,
        pub drill: Drill,
    }

    pub struct ExplainedGauge {
        /// `total` less `explained`; what `drill` opens onto.
        pub open: Money,
        pub value_ppm: i64,
        pub explained: Money,
        pub total: Money,
        pub period: Period,
        pub definition: String,
        pub open_count: i64,
        pub previous_ppm: Option<i64>,
        /// The unresolved items.
        pub drill: Drill,
    }

    pub struct MoneyRoute {
        pub selected: Route,
        /// Up to six recent routes, newest first, including `selected`.
        pub candidates: Vec<Route>,
    }

    pub struct CashBucket {
        pub label: String,
        pub start: IsoDate,
        pub end: IsoDate,
        pub r#in: Money,
        pub out: Money,
        pub net: Money,
        pub drill: Drill,
        pub is_current: bool,
    }

    pub struct CashMovement {
        pub months3: Vec<CashBucket>,
        pub months6: Vec<CashBucket>,
        pub months12: Vec<CashBucket>,
    }

    pub struct PriorityItem {
        /// Usually the exception case.
        pub r#ref: RecordRef,
        pub kind: ExceptionKind,
        pub title: String,
        pub subtitle: String,
        /// At most two.
        pub figures: Vec<Figure>,
        pub amount: Option<Money>,
        pub due_date: Option<IsoDate>,
        pub severity: Severity,
        pub reason: String,
        pub score: i64,
        /// Why it ranks here, in words.
        pub score_explanation: String,
        /// The arithmetic behind the score.
        pub score_detail: String,
        pub category: Option<CategoryTag>,
        pub action_label: String,
        pub section: Section,
    }

    pub struct CollisionWeek {
        /// `expected_in` less `obligations`; what `drill` opens onto.
        pub net: Money,
        pub week_start: IsoDate,
        pub week_end: IsoDate,
        pub obligations: Money,
        pub expected_in: Money,
        pub lowest_balance: Option<Money>,
        pub summary: String,
        pub drill: Drill,
    }

    pub struct Dashboard {
        pub business_id: i64,
        pub as_of: IsoDate,
        pub currency: String,
        pub headline: Headline,
        pub freshness: Freshness,
        pub cash_available: Avail<CashAvailable>,
        pub coming_in: Avail<ComingIn>,
        pub due_soon: Avail<DueSoon>,
        pub unexplained: Avail<Unexplained>,
        pub effective_fee: Avail<EffectiveFee>,
        pub explained_gauge: Avail<ExplainedGauge>,
        pub money_route: Avail<MoneyRoute>,
        pub cash_movement: Avail<CashMovement>,
        pub money_out_by_category: Avail<Vec<CategorySpend>>,
        /// Ranked by effect on near-term cash, highest first.
        /// The first few open items; `open_exceptions_count` is how many there are in all.
        pub priority_items: Vec<PriorityItem>,
        /// Open items in the queue; equals `exceptions_list.total_count`.
        pub open_exceptions_count: i64,
        /// Every imported deposit by state. `null` until a bank statement is imported.
        pub deposit_status: Option<DepositStatus>,
        pub collision_week: Option<CollisionWeek>,
    }

    #[ts(optional_fields = nullable)]
    pub struct BriefReq { pub business_id: i64, pub use_model: Option<bool> }

    pub struct BriefFact {
        pub code: String,
        pub text: String,
        pub amount: Option<Money>,
        pub drill: Option<Drill>,
    }

    pub struct Brief {
        pub as_of: IsoDate,
        pub freshness: Freshness,
        pub facts: Vec<BriefFact>,
        pub rule_text: String,
        /// Present only when a local model was available and its wording passed validation.
        pub ai_text: Option<String>,
        pub ai_model: Option<String>,
        /// Why there is no `ai_text` although wording was asked for; null when nothing was.
        pub ai_note: Option<String>,
    }
}
