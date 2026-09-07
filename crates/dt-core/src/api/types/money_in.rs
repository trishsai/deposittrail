//! Money-in routes, matching decisions, rules and exceptions.

use serde_json::Value;

use super::{
    CategoryTag, Decision, DepositStatus, Drill, EvidenceRow, Figure, IsoDate, Money, PageReq,
    PeriodSelector, RecordRef, Severity, SourceRef, StageState, TimelineEvent,
};

dto! {
    #[derive(Copy, PartialEq, Eq)]
    pub enum StageKind { Sale, Processor, Payout, Bank }

    pub struct RouteStage {
        pub stage: StageKind,
        pub title: String,
        /// `null` when the stage has not happened or was never imported.
        pub amount: Option<Money>,
        pub date: Option<IsoDate>,
        pub source_label: String,
        pub r#ref: Option<RecordRef>,
        pub drill: Option<Drill>,
        pub state: StageState,
        pub note: Option<String>,
    }

    pub struct RouteLink { pub state: StageState, pub difference: Money, pub explanation: String }

    /// The stages that exist for this money, in order; `links[i]` joins `stages[i]` to the
    /// next. Card money has four (sale, processor, payout, bank), an invoice paid by
    /// transfer two (sale, bank), cash or interest only the bank.
    pub struct Route {
        pub r#ref: RecordRef,
        pub title: String,
        /// Short plain name with no processor ids, such as "Square payout". `title` keeps them.
        pub label: String,
        pub amount: Money,
        pub date: IsoDate,
        pub state: StageState,
        pub stages: Vec<RouteStage>,
        pub links: Vec<RouteLink>,
    }

    #[ts(optional_fields = nullable)]
    pub struct RoutesListReq {
        pub business_id: i64,
        pub state: Option<StageState>,
        pub processor_id: Option<i64>,
        pub period: Option<PeriodSelector>,
        pub search: Option<String>,
        pub page: Option<PageReq>,
    }

    pub struct RouteSummary {
        pub route: Route,
        pub processor_label: String,
        pub difference: Money,
        pub confidence_ppm: Option<i64>,
    }

    pub struct StateCount { pub state: StageState, pub count: i64 }

    pub struct RouteList {
        /// The deposit figures for the requested period, as Home and the brief state them.
        /// Route states use the same definitions: a suggested deposit is `uncertain`, an
        /// unexplained one `missing`, a confirmed one `matched` or `partial`.
        pub deposit_status: DepositStatus,
        pub rows: Vec<RouteSummary>,
        pub counts: Vec<StateCount>,
        pub total_count: i64,
        pub next_cursor: Option<String>,
    }

    /// `ref` may be a payout, bank transaction, sale or match group.
    pub struct RouteGetReq { pub business_id: i64, pub r#ref: RecordRef }

    #[derive(Copy, PartialEq, Eq)]
    pub enum LineKind {
        Sales, Tax, Tips, Discount, Refund, Fee, Chargeback, Adjustment, Reserve, Payout,
        Invoice, Unexplained,
    }

    /// The signed contribution is `sign * amount`; all lines sum exactly to `bank_amount`.
    pub struct ArithmeticLine {
        pub label: String,
        /// 1 or -1.
        pub sign: i8,
        pub amount: Money,
        pub kind: LineKind,
        pub r#ref: Option<RecordRef>,
        pub sources: Vec<SourceRef>,
        pub drill: Option<Drill>,
    }

    pub struct MissingLink {
        pub stage: StageKind,
        pub message: String,
        /// What to import to close the gap.
        pub needs_import: Option<String>,
    }

    pub struct MatchReason { pub code: String, pub text: String, pub weight_ppm: i64 }

    #[derive(Copy, PartialEq, Eq)]
    pub enum MemberRole { Target, Source, Component }

    #[derive(Copy, PartialEq, Eq)]
    pub enum MatchStatus { Unmatched, Proposed, AutoConfirmed, Approved, Rejected, Superseded }

    pub struct MatchMember {
        pub r#ref: RecordRef,
        pub role: MemberRole,
        pub amount: Money,
        pub label: String,
        pub date: Option<IsoDate>,
        pub sources: Vec<SourceRef>,
    }

    pub struct MatchCandidate {
        pub match_group_id: i64,
        pub rank: u32,
        pub confidence_ppm: i64,
        pub status: MatchStatus,
        pub members: Vec<MatchMember>,
        pub difference: Money,
        pub reasons: Vec<MatchReason>,
    }

    pub struct RouteDetail {
        pub r#ref: RecordRef,
        pub route: Route,
        /// `null` until a bank deposit exists; `lines` then sum to the payout amount.
        pub bank_amount: Option<Money>,
        pub lines: Vec<ArithmeticLine>,
        pub explained: Money,
        pub unexplained: Money,
        pub timeline: Vec<TimelineEvent>,
        pub missing_links: Vec<MissingLink>,
        pub status: MatchStatus,
        pub match_group_id: Option<i64>,
        pub confidence_ppm: Option<i64>,
        pub reasons: Vec<MatchReason>,
        /// Other plausible matches, best first.
        pub alternatives: Vec<MatchCandidate>,
        pub decisions: Vec<Decision>,
    }

    #[ts(optional_fields = nullable)]
    pub struct MatchDecideReq {
        pub business_id: i64,
        pub match_group_id: i64,
        pub note: Option<String>,
        /// Approve only: remember this as a rule (default false).
        pub learn: Option<bool>,
    }

    #[ts(optional_fields = nullable)]
    pub struct MemberInput { pub r#ref: RecordRef, pub role: MemberRole, pub amount: Option<Money> }

    /// With `anchor` and `members`, previews linking by hand; otherwise previews approving
    /// `match_group_id`. Nothing is saved.
    #[ts(optional_fields = nullable)]
    pub struct MatchPreviewReq {
        pub business_id: i64,
        pub match_group_id: Option<i64>,
        pub anchor: Option<RecordRef>,
        pub members: Option<Vec<MemberInput>>,
        pub note: Option<String>,
    }

    pub struct RulePreview {
        pub name: String,
        pub description: String,
        /// Bank lines with no confirmed match that the rule would read.
        pub affected_count: i64,
        /// Up to fifty of them, newest first.
        pub affected: Vec<EvidenceRow>,
    }

    pub struct MatchPreview {
        /// What would be left unaccounted for between the bank line and the records.
        pub difference: Money,
        /// The rule "remember this" would save; `null` when there is none.
        pub rule: Option<RulePreview>,
        pub no_rule_reason: Option<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct MatchCorrectReq {
        pub business_id: i64,
        pub anchor: RecordRef,
        /// The proposal being replaced, if any.
        pub match_group_id: Option<i64>,
        pub members: Vec<MemberInput>,
        pub note: Option<String>,
        pub learn: Option<bool>,
    }

    pub struct SplitPart { pub members: Vec<MemberInput> }

    #[ts(optional_fields = nullable)]
    pub struct MatchSplitReq {
        pub business_id: i64,
        pub match_group_id: i64,
        pub parts: Vec<SplitPart>,
        pub note: Option<String>,
    }

    pub struct DecisionUndoReq { pub business_id: i64, pub decision_id: i64 }

    pub struct DecisionResult {
        pub decision: Decision,
        pub match_group_ids: Vec<i64>,
        pub learned_rule_id: Option<i64>,
    }

    pub struct MatchRule {
        pub id: i64,
        pub name: String,
        pub kind: String,
        /// Plain-language statement of what the rule does.
        pub description: String,
        #[ts(type = "unknown")]
        pub criteria: Value,
        pub enabled: bool,
        pub learned_from: Option<Decision>,
        pub times_applied: i64,
        pub created_at: String,
        /// How many bank lines without a confirmed match this rule currently reads.
        pub preview_count: i64,
        /// Up to five of those lines: date, bank text and amount.
        pub preview: Vec<String>,
    }

    #[ts(optional_fields = nullable)]
    pub struct MatchRuleUpdateReq {
        pub business_id: i64,
        pub rule_id: i64,
        pub name: Option<String>,
        #[ts(type = "unknown")]
        pub criteria: Option<Value>,
    }

    pub struct MatchRuleDisableReq { pub business_id: i64, pub rule_id: i64, pub disabled: bool }

    #[derive(Copy, PartialEq, Eq)]
    pub enum UnmatchedSide { BankDeposits, Payouts, Invoices, Payments, Bills }

    #[ts(optional_fields = nullable)]
    pub struct UnmatchedReq {
        pub business_id: i64,
        pub side: UnmatchedSide,
        pub page: Option<PageReq>,
    }

    #[derive(Copy, PartialEq, Eq, Hash)]
    pub enum ExceptionKind {
        MissingDeposit, DelayedPayout, UnmatchedTransfer, UnexplainedDifference,
        DuplicateDeposit, UnaccountedRefund, UnusualChargeback, ProcessorBankMismatch,
        DuplicateBill, DuplicateCharge, MissingCredit, PriceIncrease, NewFee, FeeIncrease,
        OverdueInvoice, BrokenPromise, BillDue, SubscriptionIncrease, ChargebackDeadline,
        ThreeWayMismatch, CollisionWeek, NeedsReview,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum ExceptionStatus { Open, Snoozed, Dismissed, Resolved }

    #[ts(optional_fields = nullable)]
    pub struct ExceptionsListReq {
        pub business_id: i64,
        pub status: Option<ExceptionStatus>,
        pub kind: Option<ExceptionKind>,
        pub severity: Option<Severity>,
        pub page: Option<PageReq>,
    }

    pub struct ExceptionSummary {
        pub id: i64,
        pub r#ref: RecordRef,
        pub kind: ExceptionKind,
        pub title: String,
        pub summary: String,
        pub severity: Severity,
        pub score: i64,
        pub cash_impact: Option<Money>,
        pub due_date: Option<IsoDate>,
        pub status: ExceptionStatus,
        pub snooze_until: Option<IsoDate>,
        pub note: Option<String>,
        pub category: Option<CategoryTag>,
    }

    pub struct ExceptionList {
        pub rows: Vec<ExceptionSummary>,
        pub total_count: i64,
        pub next_cursor: Option<String>,
    }

    pub struct SuggestedAction {
        pub label: String,
        pub op: String,
        #[ts(type = "unknown")]
        pub args: Value,
    }

    pub struct ExceptionEvent { pub at: String, pub action: String, pub note: Option<String> }

    pub struct ExceptionDetail {
        pub summary: ExceptionSummary,
        pub explanation: String,
        /// Why it ranks here, in words.
        pub score_explanation: String,
        /// The arithmetic behind the score.
        pub score_detail: String,
        pub subject: RecordRef,
        pub figures: Vec<Figure>,
        pub evidence: Vec<EvidenceRow>,
        pub actions: Vec<SuggestedAction>,
        pub history: Vec<ExceptionEvent>,
    }

    pub struct SnoozeReq { pub business_id: i64, pub id: i64, pub until: IsoDate }
}
