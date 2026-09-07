//! Cash calendar, outlook, scenarios and bridge.

use super::{
    CategoryTag, Certainty, Drill, IsoDate, Money, Period, PeriodSelector, RecordRef, SourceRef,
};

dto! {
    #[derive(Copy, PartialEq, Eq)]
    pub enum CashItemKind {
        CustomerPayment, ProcessorPayout, Recurring, Payroll, Rent, VendorBill, Commitment,
        Assumption,
        /// A bank row that has already happened (calendar past days).
        BankTransaction,
    }

    pub struct CashItem {
        pub r#ref: Option<RecordRef>,
        pub label: String,
        pub date: IsoDate,
        /// Signed: positive is money in.
        pub amount: Money,
        pub kind: CashItemKind,
        pub certainty: Certainty,
        pub basis: String,
        pub category: Option<CategoryTag>,
        pub sources: Vec<SourceRef>,
        pub drill: Option<Drill>,
    }

    #[ts(optional_fields = nullable)]
    pub struct CashCalendarReq {
        pub business_id: i64,
        pub start: IsoDate,
        pub end: IsoDate,
        pub scenario_id: Option<i64>,
    }

    pub struct CalendarDay {
        pub date: IsoDate,
        pub inflows: Money,
        pub outflows: Money,
        /// Projected end-of-day balance; `null` for past days without bank data.
        pub balance: Option<Money>,
        pub items: Vec<CashItem>,
    }

    pub struct WeekSummary {
        pub week_start: IsoDate,
        pub week_end: IsoDate,
        pub inflows: Money,
        pub outflows: Money,
        pub collision: bool,
        pub reason: Option<String>,
        /// More goes out in the week than is expected to come in.
        pub outflows_exceed_expected: bool,
    }

    pub struct CashCalendar {
        pub as_of: IsoDate,
        pub days: Vec<CalendarDay>,
        pub weeks: Vec<WeekSummary>,
        pub missing_data: Vec<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct WeekGetReq {
        pub business_id: i64,
        pub week_start: IsoDate,
        pub scenario_id: Option<i64>,
    }

    /// One day of a week. Every amount is a positive size.
    pub struct WeekDay {
        pub date: IsoDate,
        /// Everything expected in and due out, confirmed or estimated.
        pub inflows: Money,
        pub outflows: Money,
        /// The part of each that is only an estimate.
        pub estimated_inflows: Money,
        pub estimated_outflows: Money,
    }

    pub struct WeekDetail {
        /// All seven days, Monday first.
        pub days: Vec<WeekDay>,
        pub summary: WeekSummary,
        pub opening_balance: Option<Money>,
        pub lowest_balance: Option<Money>,
        pub items: Vec<CashItem>,
    }

    /// A what-if change applied on top of the baseline. Nothing is stored unless saved.
    #[serde(tag = "kind")]
    pub enum Adjustment {
        DelayCustomer { customer_id: i64, days: i32 },
        DelayInvoice { invoice_id: i64, days: i32 },
        ChangeCategoryCost { category_id: i64, rate_ppm: i64 },
        ChangeSales { rate_ppm: i64 },
        AddOneOff { label: String, date: IsoDate, amount: Money },
        MoveBill { bill_id: i64, date: IsoDate },
        RemoveItem { r#ref: RecordRef },
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum Provenance { Owner, History, Import, Contract }

    #[derive(Copy, PartialEq, Eq)]
    pub enum AssumptionKind {
        RecurringOutflow, ExpectedInflow, OneOff, PaymentDelay, CostChange, OpeningBalance,
        Payroll, Rent,
    }

    #[ts(optional_fields = nullable)]
    pub struct Assumption {
        /// `null` for assumptions derived on the fly from history.
        pub id: Option<i64>,
        pub kind: AssumptionKind,
        pub label: String,
        pub amount: Option<Money>,
        pub rate_ppm: Option<i64>,
        pub cadence: Option<String>,
        pub date: Option<IsoDate>,
        pub end_date: Option<IsoDate>,
        pub customer_id: Option<i64>,
        pub vendor_id: Option<i64>,
        pub category_id: Option<i64>,
        pub certainty: Certainty,
        pub provenance: Provenance,
        pub basis: String,
        pub enabled: bool,
        pub drill: Option<Drill>,
        /// For `payment_delay`: days after the due date.
        pub delay_days: Option<i32>,
    }

    pub struct AssumptionSaveReq { pub business_id: i64, pub assumption: Assumption }

    #[ts(optional_fields = nullable)]
    pub struct OutlookReq {
        pub business_id: i64,
        /// Default 42.
        pub horizon_days: Option<u32>,
        pub scenario_id: Option<i64>,
        pub adjustments: Option<Vec<Adjustment>>,
    }

    pub struct OutlookDay {
        pub date: IsoDate,
        pub expected: Money,
        /// Balance if only confirmed inflows arrive.
        pub low: Money,
        pub inflows: Money,
        pub outflows: Money,
        pub item_count: i64,
    }

    pub struct Outlook {
        /// Which accounts `opening` adds up, such as "Checking".
        pub accounts_label: String,
        pub as_of: IsoDate,
        pub opening: Money,
        pub horizon_days: u32,
        pub days: Vec<OutlookDay>,
        pub lowest_expected: OutlookDay,
        pub lowest_low: OutlookDay,
        pub assumptions: Vec<Assumption>,
        pub disclaimer: String,
        /// Which accounts `opening` counts, when some are left out.
        pub opening_note: Option<String>,
    }

    pub struct ScenarioApplyReq {
        pub business_id: i64,
        pub horizon_days: u32,
        pub adjustments: Vec<Adjustment>,
    }

    pub struct ScenarioDriver { pub label: String, pub effect: Money, pub assumption: String }

    pub struct ScenarioResult {
        pub baseline: Outlook,
        pub scenario: Outlook,
        pub changed_dates: Vec<IsoDate>,
        pub drivers: Vec<ScenarioDriver>,
    }

    #[ts(optional_fields = nullable)]
    pub struct ScenarioSaveReq {
        pub business_id: i64,
        pub id: Option<i64>,
        pub name: String,
        pub adjustments: Vec<Adjustment>,
    }

    /// What was removed, so it can be saved again to undo.
    pub struct ScenarioDeleted { pub scenario: Scenario }

    pub struct Scenario {
        pub id: i64,
        pub name: String,
        pub adjustments: Vec<Adjustment>,
        pub updated_at: String,
    }

    /// Give `bill_id`, or `amount` (optionally with `vendor_id`).
    #[ts(optional_fields = nullable)]
    pub struct CanPayReq {
        pub business_id: i64,
        pub bill_id: Option<i64>,
        pub vendor_id: Option<i64>,
        pub amount: Option<Money>,
        pub date: IsoDate,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum CanPayAnswer { Yes, Tight, No, Unknown }

    pub struct CanPay {
        pub answer: CanPayAnswer,
        pub text: String,
        pub amount: Money,
        pub date: IsoDate,
        pub balance_before: Option<Money>,
        pub balance_after: Option<Money>,
        pub lowest_after: Option<Money>,
        pub lowest_date: Option<IsoDate>,
        pub items: Vec<CashItem>,
        pub assumptions: Vec<Assumption>,
        pub caveat: String,
    }

    #[ts(optional_fields = nullable)]
    pub struct BridgeReq { pub business_id: i64, pub period: Option<PeriodSelector> }

    pub struct BridgeStep {
        pub key: String,
        pub label: String,
        /// Signed effect on cash.
        pub amount: Money,
        pub explanation: String,
        pub drill: Drill,
    }

    /// `start_cash` plus every step equals `end_cash`.
    pub struct Bridge {
        pub headline: String,
        pub period: Period,
        pub sales: Money,
        pub previous_sales: Option<Money>,
        pub start_cash: Money,
        pub end_cash: Money,
        pub steps: Vec<BridgeStep>,
        pub missing_data: Vec<String>,
    }
}
