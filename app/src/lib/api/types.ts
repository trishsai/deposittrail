// Generated from crates/dt-core. Do not edit.
// Regenerate: UPDATE_TYPES=1 cargo test -p dt-core --test contract

export type Account = { id: number, name: string, kind: AccountKind, institution: string | null, last4: string | null, currency: string, location_id: number | null, is_active: boolean, };

export type AccountBalance = { ref: RecordRef, name: string, kind: AccountKind, amount: Money, as_of: string, drill: Drill, };

export type AccountKind = "checking" | "savings" | "credit_card" | "processor" | "cash" | "loan";

export type ActionDecideReq = { business_id: number, decision_id: number, approve: boolean, note?: string | null, };

export type ActionProposeReq = { business_id: number, investigation_id?: number | null, 
/**
 * Must be on the allow-list in `agent::validate`.
 */
op: string, args: unknown, };

export type Adjustment = { "kind": "delay_customer", customer_id: number, days: number, } | { "kind": "delay_invoice", invoice_id: number, days: number, } | { "kind": "change_category_cost", category_id: number, rate_ppm: number, } | { "kind": "change_sales", rate_ppm: number, } | { "kind": "add_one_off", label: string, date: string, amount: Money, } | { "kind": "move_bill", bill_id: number, date: string, } | { "kind": "remove_item", ref: RecordRef, };

export type AgentReleased = { released: boolean, };

export type AgentStatus = { installed: boolean, running: boolean, models: Array<ModelInfo>, selected_model: string | null, engine: Engine, 
/**
 * Plain statement of the extra memory a running model uses.
 */
memory_note: string, };

export type AgingBucket = { key: string, label: string, min_days: number, max_days: number | null, amount: Money, count: number, drill: Drill, };

export type Alternative = { explanation: string, why: string, };

export type AppInfo = { version: string, schema_version: number, data_dir: string, platform: string, };

export type ArithmeticLine = { label: string, 
/**
 * 1 or -1.
 */
sign: number, amount: Money, kind: LineKind, ref: RecordRef | null, sources: Array<SourceRef>, drill: Drill | null, };

export type Assumption = { 
/**
 * `null` for assumptions derived on the fly from history.
 */
id?: number | null, kind: AssumptionKind, label: string, amount?: Money | null, rate_ppm?: number | null, cadence?: string | null, date?: string | null, end_date?: string | null, customer_id?: number | null, vendor_id?: number | null, category_id?: number | null, certainty: Certainty, provenance: Provenance, basis: string, enabled: boolean, drill?: Drill | null, 
/**
 * For `payment_delay`: days after the due date.
 */
delay_days?: number | null, };

export type AssumptionKind = "recurring_outflow" | "expected_inflow" | "one_off" | "payment_delay" | "cost_change" | "opening_balance" | "payroll" | "rent";

export type AssumptionSaveReq = { business_id: number, assumption: Assumption, };

export type AuditEntry = { id: number, at: string, actor: string, action: string, entity: RecordRef | null, detail: unknown, };

export type AuditListReq = { business_id: number, entity?: RecordRef | null, page?: PageReq | null, };

export type AuditPage = { rows: Array<AuditEntry>, next_cursor: string | null, };

export type Avail<T> = { "state": "ok", data: T, } | { "state": "not_available", reason: string, needs: Array<string>, };

export type BackupCreateReq = { passphrase: string, dest_path?: string | null, 
/**
 * Must be `true` to write a backup without a passphrase (`passphrase` empty).
 */
unencrypted?: boolean | null, };

export type BackupInfo = { created_at: string, app_version: string, schema_version: number, businesses: Array<string>, encrypted: boolean, 
/**
 * Where `backup_restore` saved the data it replaced.
 */
safety_copy: string | null, };

export type BackupReadReq = { path: string, passphrase: string, };

export type BatchStatus = "preview" | "committed" | "undone" | "failed";

export type BillDecideReq = { business_id: number, bill_id: number, note?: string | null, };

export type BillDecision = { decision: Decision, bill: BillSummary, };

export type BillDetail = { summary: BillSummary, lines: Array<BillLine>, payments: Array<EvidenceRow>, purchase_order: RecordRef | null, sources: Array<SourceRef>, pdf_fields: Array<PdfField>, decisions: Array<Decision>, 
/**
 * The same vendor's bill before this one.
 */
prior: PriorBill | null, };

export type BillDuplicateReq = { business_id: number, bill_id: number, duplicate_of: number, note: string | null, };

export type BillFlag = "possible_duplicate" | "paid_twice" | "price_increase" | "new_surcharge" | "quantity_mismatch" | "credit_outstanding" | "overdue" | "needs_confirmation";

export type BillLine = { line_no: number, kind: string, description: string, product: RecordRef | null, quantity_micro: number | null, unit: string | null, pack_size_micro: number | null, pack_unit: string | null, unit_price_micro: number | null, 
/**
 * Price per base unit after pack size.
 */
effective_unit_price_micro: number | null, total: Money, sources: Array<SourceRef>, };

export type BillList = { rows: Array<BillSummary>, total_count: number, open_total: Money, open_drill: Drill, next_cursor: string | null, };

export type BillStatus = "received" | "approved" | "scheduled" | "partial" | "paid" | "void" | "disputed";

export type BillSummary = { ref: RecordRef, vendor: RecordRef, vendor_name: string, number: string | null, issued_on: string | null, due_on: string | null, amount: Money, paid: Money, status: BillStatus, category: CategoryTag | null, flags: Array<BillFlag>, source_file_id: number, 
/**
 * Set when the owner marked this bill as a copy. A copy counts in no total.
 */
duplicate_of: RecordRef | null, };

export type BillsListReq = { business_id: number, status?: BillStatus | null, vendor_id?: number | null, search?: string | null, page?: PageReq | null, };

export type Bridge = { headline: string, period: Period, sales: Money, previous_sales: Money | null, start_cash: Money, end_cash: Money, steps: Array<BridgeStep>, missing_data: Array<string>, };

export type BridgeReq = { business_id: number, period?: PeriodSelector | null, };

export type BridgeStep = { key: string, label: string, 
/**
 * Signed effect on cash.
 */
amount: Money, explanation: string, drill: Drill, };

export type Brief = { as_of: string, freshness: Freshness, facts: Array<BriefFact>, rule_text: string, 
/**
 * Present only when a local model was available and its wording passed validation.
 */
ai_text: string | null, ai_model: string | null, 
/**
 * Why there is no `ai_text` although wording was asked for; null when nothing was.
 */
ai_note: string | null, };

export type BriefFact = { code: string, text: string, amount: Money | null, drill: Drill | null, };

export type BriefReq = { business_id: number, use_model?: boolean | null, };

export type Business = { id: number, name: string, currency: string, timezone: string, 
/**
 * Fixed "today" (sample data); `null` means the system date in `timezone`.
 */
as_of_date: string | null, is_sample: boolean, created_at: string, updated_at: string, };

export type BusinessCreateReq = { name: string, currency: string, timezone: string, as_of_date?: string | null, };

export type BusinessDetail = { business: Business, accounts: Array<Account>, locations: Array<Location>, processors: Array<ProcessorInfo>, counts: Array<RecordCount>, data: DataPresence, };

export type BusinessIdReq = { business_id: number, };

export type BusinessUpdateReq = { business_id: number, name?: string | null, timezone?: string | null, 
/**
 * Empty string clears the fixed date.
 */
as_of_date?: string | null, };

export type Cadence = "weekly" | "biweekly" | "monthly" | "quarterly" | "annual" | "irregular";

export type CalendarDay = { date: string, inflows: Money, outflows: Money, 
/**
 * Projected end-of-day balance; `null` for past days without bank data.
 */
balance: Money | null, items: Array<CashItem>, };

export type CanPay = { answer: CanPayAnswer, text: string, amount: Money, date: string, balance_before: Money | null, balance_after: Money | null, lowest_after: Money | null, lowest_date: string | null, items: Array<CashItem>, assumptions: Array<Assumption>, caveat: string, };

export type CanPayAnswer = "yes" | "tight" | "no" | "unknown";

export type CanPayReq = { business_id: number, bill_id?: number | null, vendor_id?: number | null, amount?: Money | null, date: string, };

export type CashAvailable = { 
/**
 * Which accounts `amount` adds up, such as "Checking and savings".
 */
accounts_label: string, ref: RecordRef | null, amount: Money, as_of: string, accounts: Array<AccountBalance>, drill: Drill, sparkline: Array<SparkPoint>, 
/**
 * Accounts left out because no balance is known for them.
 */
missing: Array<string>, };

export type CashBucket = { label: string, start: string, end: string, in: Money, out: Money, net: Money, drill: Drill, is_current: boolean, };

export type CashCalendar = { as_of: string, days: Array<CalendarDay>, weeks: Array<WeekSummary>, missing_data: Array<string>, };

export type CashCalendarReq = { business_id: number, start: string, end: string, scenario_id?: number | null, };

export type CashItem = { ref: RecordRef | null, label: string, date: string, 
/**
 * Signed: positive is money in.
 */
amount: Money, kind: CashItemKind, certainty: Certainty, basis: string, category: CategoryTag | null, sources: Array<SourceRef>, drill: Drill | null, };

export type CashItemKind = "customer_payment" | "processor_payout" | "recurring" | "payroll" | "rent" | "vendor_bill" | "commitment" | "assumption" | "bank_transaction";

export type CashMovement = { months3: Array<CashBucket>, months6: Array<CashBucket>, months12: Array<CashBucket>, };

export type Category = { id: number, key: string | null, name: string, kind: CategoryKind, colour_key: string, 
/**
 * `#rrggbb` chosen by the owner; overrides `colour_key`.
 */
custom_colour: string | null, is_custom: boolean, };

export type CategoryAmount = { category_id: number, amount: Money, };

export type CategoryAssignReq = { business_id: number, refs: Array<RecordRef>, category_id: number, 
/**
 * Also categorise future rows from the same counterparty.
 */
create_rule?: boolean | null, };

export type CategoryAssignResult = { updated: number, rule_id: number | null, };

export type CategoryCreateReq = { business_id: number, name: string, kind: CategoryKind, colour_key: string, custom_colour?: string | null, };

export type CategoryDetail = { spend: CategorySpend, period: Period, previous: Money | null, series: Array<SpendingBucket>, merchants: Array<MerchantSpend>, recent: Array<EvidenceRow>, };

export type CategoryDetailReq = { business_id: number, category_id: number, period?: PeriodSelector | null, };

export type CategoryKind = "expense" | "income" | "transfer";

export type CategoryRule = { id?: number | null, category_id: number, field: RuleField, pattern: string, match_type: MatchType, priority: number, enabled: boolean, 
/**
 * `user`, `learned` or `builtin`.
 */
source?: string | null, };

export type CategoryRuleSaveReq = { business_id: number, rule: CategoryRule, };

export type CategorySpend = { category: CategoryTag, amount: Money, share_ppm: number, 
/**
 * Against the previous period of equal length.
 */
change_ppm: number | null, sparkline: Array<number>, drill: Drill, };

export type CategoryTag = { ref: RecordRef, name: string, colour_key: string, custom_colour: string | null, };

export type CategoryUpdateReq = { business_id: number, id: number, name?: string | null, colour_key?: string | null, 
/**
 * Empty string returns to the palette colour.
 */
custom_colour?: string | null, };

export type Certainty = "confirmed" | "estimate";

export type ChargebackDetail = { summary: ChargebackSummary, checklist: Array<EvidenceSlot>, related: Array<EvidenceRow>, sources: Array<SourceRef>, disclaimer: string, };

export type ChargebackStatus = "needs_response" | "under_review" | "won" | "lost" | "unknown";

export type ChargebackSummary = { ref: RecordRef, processor_name: string, amount: Money, fee: Money, opened_on: string, 
/**
 * Only when the imported records state a deadline.
 */
due_on: string | null, days_left: number | null, reason: string | null, status: ChargebackStatus, evidence_present: number, evidence_required: number, completion_ppm: number, };

export type ChargebacksListReq = { business_id: number, status?: ChargebackStatus | null, };

export type Citation = { ref: RecordRef, label: string, sources: Array<SourceRef>, };

export type Classification = "unreviewed" | "known" | "needed" | "canceled" | "investigate";

export type CollisionWeek = { 
/**
 * `expected_in` less `obligations`; what `drill` opens onto.
 */
net: Money, week_start: string, week_end: string, obligations: Money, expected_in: Money, lowest_balance: Money | null, summary: string, drill: Drill, };

export type ColumnAlternative = { column: string, confidence_ppm: number, };

export type ColumnAssignment = { field: string, column?: string | null, };

export type ComingIn = { amount: Money, count: number, next_date: string | null, 
/**
 * The part that should have arrived by now: payouts the bank records pass over and
 * invoices past their due date.
 */
late: Money, drill: Drill, sparkline: Array<SparkPoint>, };

export type CompareLine = { label: string, expected: Money, observed: Money, difference: Money, calculation: string, certainty: Certainty, drill: Drill, };

export type Confidence = "high" | "medium" | "low";

export type Contract = { id?: number | null, processor_id: number, label: string, effective_from?: string | null, effective_to?: string | null, rates: Array<ExpectedRate>, source_file_id?: number | null, };

export type ContractComparison = { processor: ProcessorInfo, period: Period, expected: Money, observed: Money, difference: Money, lines: Array<CompareLine>, uncertainties: Array<string>, };

export type ContractDateReq = { business_id: number, series_id: number, renews_on: string, note?: string | null, };

export type ContractGetReq = { business_id: number, processor_id: number, };

export type ContractPdfReq = { business_id: number, file_id: number, };

export type ContractSetReq = { business_id: number, contract: Contract, };

export type CreditRow = { ref: RecordRef, vendor_name: string, number: string | null, issued_on: string, amount: Money, applied: Money, outstanding: Money, reason: string | null, drill: Drill, };

export type CustomerDetail = { summary: CustomerSummary, aliases: Array<string>, notes: string | null, invoices: Array<InvoiceSummary>, payments: Array<EvidenceRow>, pattern: PaymentPattern | null, promises: Array<Promise>, next_action: string, };

export type CustomerList = { rows: Array<CustomerSummary>, total_count: number, next_cursor: string | null, };

export type CustomerSummary = { ref: RecordRef, name: string, open: Money, overdue: Money, open_count: number, typical_days_late: number | null, last_paid_on: string | null, drill: Drill, };

export type CustomersListReq = { business_id: number, search?: string | null, page?: PageReq | null, };

export type Dashboard = { business_id: number, as_of: string, currency: string, headline: Headline, freshness: Freshness, cash_available: Avail<CashAvailable>, coming_in: Avail<ComingIn>, due_soon: Avail<DueSoon>, unexplained: Avail<Unexplained>, effective_fee: Avail<EffectiveFee>, explained_gauge: Avail<ExplainedGauge>, money_route: Avail<MoneyRoute>, cash_movement: Avail<CashMovement>, money_out_by_category: Avail<Array<CategorySpend>>, 
/**
 * Ranked by effect on near-term cash, highest first.
 * The first few open items; `open_exceptions_count` is how many there are in all.
 */
priority_items: Array<PriorityItem>, 
/**
 * Open items in the queue; equals `exceptions_list.total_count`.
 */
open_exceptions_count: number, 
/**
 * Every imported deposit by state. `null` until a bank statement is imported.
 */
deposit_status: DepositStatus | null, collision_week: CollisionWeek | null, };

export type DashboardReq = { business_id: number, 
/**
 * Period for the gauge (default: the month of `as_of`).
 */
period?: PeriodSelector | null, 
/**
 * Which money route to select (default: the most relevant recent deposit).
 */
route_ref?: RecordRef | null, };

export type DataPresence = { bank: boolean, sales: boolean, processor: boolean, invoices: boolean, bills: boolean, inventory: boolean, };

export type DataSize = { database_bytes: number, 
/**
 * Copies of imported and attached files.
 */
files_bytes: number, files_count: number, 
/**
 * Backups this app wrote that are still where it wrote them.
 */
backups_bytes: number, backups_count: number, total_bytes: number, };

export type DateOrder = "mdy" | "dmy" | "ymd";

export type Decision = { id: number, action: string, subject: RecordRef, state: DecisionState, proposed_by: string, note: string | null, created_at: string, decided_at: string | null, undone_at: string | null, before: unknown, after: unknown, };

export type DecisionResult = { decision: Decision, match_group_ids: Array<number>, learned_rule_id: number | null, };

export type DecisionState = "pending" | "approved" | "rejected" | "undone";

export type DecisionUndoReq = { business_id: number, decision_id: number, };

export type DeleteBusinessReq = { business_id: number, 
/**
 * Must equal the business name exactly.
 */
confirm_name: string, };

export type DepositState = "confirmed" | "suggested" | "unexplained";

export type DepositStatus = { 
/**
 * `null` means every imported deposit up to the as-of date.
 */
period: Period | null, total_count: number, total: Money, confirmed: DepositTally, suggested: DepositTally, unexplained: DepositTally, explained_by_kind: Array<KindTally>, definition: string, };

export type DepositTally = { count: number, amount: Money, drill: Drill, };

export type Direction = "in" | "out";

export type Drill = { op: string, args: unknown, };

export type DueSoon = { amount: Money, count: number, window_days: number, drill: Drill, sparkline: Array<SparkPoint>, };

export type DuplicateFile = { file_id: number, file_name: string, imported_at: string, batch_id: number | null, };

export type DuplicateGroup = { kind: DuplicateKind, confidence_ppm: number, reasons: Array<string>, members: Array<EvidenceRow>, 
/**
 * Amount at risk of being paid twice.
 */
exposure: Money, };

export type DuplicateKind = "bill" | "card_charge" | "double_payment";

export type EffectiveFee = { rate_ppm: number, previous_rate_ppm: number | null, period: Period, definition: string, drill: Drill, };

export type Empty = Record<symbol, never>;

export type Engine = "model" | "rules";

export type ErrorBody = { code: ErrorCode, message: string, };

export type ErrorCode = "not_implemented" | "unknown_op" | "invalid_args" | "not_found" | "conflict" | "unavailable" | "internal";

export type EvidenceAttachReq = { business_id: number, chargeback_id: number, kind: EvidenceKind, title: string, ref?: RecordRef | null, source?: ImportSource | null, note?: string | null, };

export type EvidenceDetachReq = { business_id: number, evidence_id: number, };

export type EvidenceItem = { 
/**
 * `null` for evidence found automatically from imported records.
 */
id: number | null, title: string, ref: RecordRef | null, file_id: number | null, note: string | null, attached_at: string | null, sources: Array<SourceRef>, };

export type EvidenceKind = "order" | "invoice" | "receipt" | "delivery_proof" | "customer_message" | "payment_record" | "processor_notice" | "other";

export type EvidenceRow = { ref: RecordRef, date: string | null, description: string, counterparty: string | null, amount: Money, category: CategoryTag | null, state: StageState | null, state_label: string | null, 
/**
 * Empty only for derived rows (estimates); then `basis` explains them.
 */
sources: Array<SourceRef>, basis: string | null, figures: Array<Figure>, };

export type EvidenceSlot = { kind: EvidenceKind, label: string, required: boolean, present: boolean, items: Array<EvidenceItem>, };

export type ExceptionDetail = { summary: ExceptionSummary, explanation: string, 
/**
 * Why it ranks here, in words.
 */
score_explanation: string, 
/**
 * The arithmetic behind the score.
 */
score_detail: string, subject: RecordRef, figures: Array<Figure>, evidence: Array<EvidenceRow>, actions: Array<SuggestedAction>, history: Array<ExceptionEvent>, };

export type ExceptionEvent = { at: string, action: string, note: string | null, };

export type ExceptionKind = "missing_deposit" | "delayed_payout" | "unmatched_transfer" | "unexplained_difference" | "duplicate_deposit" | "unaccounted_refund" | "unusual_chargeback" | "processor_bank_mismatch" | "duplicate_bill" | "duplicate_charge" | "missing_credit" | "price_increase" | "new_fee" | "fee_increase" | "overdue_invoice" | "broken_promise" | "bill_due" | "subscription_increase" | "chargeback_deadline" | "three_way_mismatch" | "collision_week" | "needs_review";

export type ExceptionList = { rows: Array<ExceptionSummary>, total_count: number, next_cursor: string | null, };

export type ExceptionStatus = "open" | "snoozed" | "dismissed" | "resolved";

export type ExceptionSummary = { id: number, ref: RecordRef, kind: ExceptionKind, title: string, summary: string, severity: Severity, score: number, cash_impact: Money | null, due_date: string | null, status: ExceptionStatus, snooze_until: string | null, note: string | null, category: CategoryTag | null, };

export type ExceptionsListReq = { business_id: number, status?: ExceptionStatus | null, kind?: ExceptionKind | null, severity?: Severity | null, page?: PageReq | null, };

export type ExpectedRate = { fee_kind: FeeKind, rate_ppm?: number | null, fixed?: Money | null, monthly?: Money | null, channel?: string | null, notes?: string | null, };

export type ExplainedGauge = { 
/**
 * `total` less `explained`; what `drill` opens onto.
 */
open: Money, value_ppm: number, explained: Money, total: Money, period: Period, definition: string, open_count: number, previous_ppm: number | null, 
/**
 * The unresolved items.
 */
drill: Drill, };

export type ExportBusinessReq = { business_id: number, dest_path?: string | null, };

export type ExportFormat = "csv" | "json" | "html" | "pdf" | "zip";

export type ExportResult = { 
/**
 * Absolute path of the written file.
 */
path: string, file_name: string, bytes: number, rows: number | null, };

export type FeeComponent = { kind: FeeKind, label: string, amount: Money, share_ppm: number, rate_ppm: number | null, count: number, previous: Money | null, original_names: Array<string>, drill: Drill, };

export type FeeExportReq = { business_id: number, processor_id?: number | null, period?: PeriodSelector | null, format: ExportFormat, dest_path?: string | null, };

export type FeeHistoryMonth = { month: Period, 
/**
 * Today falls in this month, so it is not finished.
 */
is_current: boolean, fees: Money, volume: Money, rate_ppm: number | null, drill: Drill, kinds: Array<FeeKindAmount>, };

export type FeeHistoryReq = { business_id: number, processor_id?: number | null, 
/**
 * How many calendar months back from today, 1 to 36; 12 by default.
 */
months?: number | null, };

export type FeeIncrease = { processor: ProcessorInfo, name: string, kind: FeeKind, previous: Money, current: Money, change_ppm: number, 
/**
 * Why this counts as unusual.
 */
rule: string, drill: Drill, };

export type FeeKind = "transaction_percent" | "transaction_fixed" | "transaction" | "monthly" | "dispute" | "adjustment" | "instant_payout" | "refund_fee_returned" | "other";

export type FeeKindAmount = { kind: FeeKind, label: string, amount: Money, drill: Drill, };

export type FeeLineItemsReq = { business_id: number, processor_id?: number | null, period?: PeriodSelector | null, fee_kind?: FeeKind | null, name?: string | null, page?: PageReq | null, };

export type FeePoint = { label: string, start: string, end: string, fees: Money, volume: Money, rate_ppm: number | null, drill: Drill, is_current: boolean, };

export type FeesOverview = { definition: string, period: Period, total_fees: Money, card_volume: Money, rate_ppm: number | null, previous_rate_ppm: number | null, previous_total: Money | null, series: Array<FeePoint>, by_processor: Array<ProcessorFeeSummary>, new_fee_count: number, fees_drill: Drill, volume_drill: Drill, };

export type FeesReq = { business_id: number, processor_id?: number | null, 
/**
 * Default: the month of `as_of`.
 */
period?: PeriodSelector | null, };

export type FieldMapping = { field: string, label: string, help: string, required: boolean, column: string | null, confidence_ppm: number, alternatives: Array<ColumnAlternative>, };

export type FieldStatus = "unconfirmed" | "confirmed" | "corrected" | "rejected";

export type FieldValue = { field: string, value: string, };

export type Figure = { label: string, value: FigureValue, };

export type FigureValue = { "type": "money", money: Money, } | { "type": "text", text: string, } | { "type": "ppm", ppm: number, } | { "type": "count", count: number, } | { "type": "date", date: string, };

export type Finding = { seq: number, statement: string, amount: Money | null, confidence: Confidence, citations: Array<Citation>, };

export type Freshness = { last_import_at: string | null, bank_through: string | null, files_count: number, 
/**
 * Days from `bank_through` to `as_of`.
 */
stale_days: number | null, };

export type Headline = { text: string, 
/**
 * The same point in at most 34 characters.
 */
short: string, tone: Tone, drill: Drill, reason_codes: Array<string>, };

export type IdReq = { business_id: number, id: number, };

export type ImportBatch = { batch_id: number, file_id: number, file_name: string, source_kind: SourceKind, status: BatchStatus, counts: ImportCounts, committed_at: string | null, undone_at: string | null, };

export type ImportCounts = { total: number, accepted: number, rejected: number, needs_review: number, duplicate: number, skipped: number, };

export type ImportDetail = { batch: ImportBatch, 
/**
 * The file's column names, in order. A short row lacks the last ones.
 */
columns: Array<string>, rows: Array<ImportRow>, total_count: number, next_cursor: string | null, };

export type ImportGetReq = { business_id: number, batch_id: number, outcome?: RowOutcome | null, search?: string | null, page?: PageReq | null, 
/**
 * Start a few rows before this source row, to open a file where a figure points.
 */
from_source_row?: number | null, };

export type ImportInspectReq = { business_id: number, source: ImportSource, 
/**
 * The type the owner chose, when detection was wrong.
 */
source_kind?: SourceKind | null, 
/**
 * Settings the owner corrected, such as the header row.
 */
options?: ParseOptions | null, };

export type ImportPlanReq = { business_id: number, inspection_id: string, source_kind: SourceKind, mapping: Array<ColumnAssignment>, options: ParseOptions, 
/**
 * Preview only: how many rows to return (default 100).
 */
limit?: number | null, 
/**
 * Commit only: save this mapping as a reusable template.
 */
save_template_name?: string | null, };

export type ImportPreview = { counts: ImportCounts, rows: Array<PreviewRow>, warnings: Array<ImportWarning>, };

export type ImportRow = { source: SourceRef, 
/**
 * Original cell text, in column order.
 */
raw: Array<FieldValue>, outcome: RowOutcome, reasons: Array<RowReason>, record: RecordRef | null, 
/**
 * The owner's decision about this row, if one is in force. `raw` stays the file's own.
 */
correction: RowCorrection | null, };

export type ImportRowDetail = { batch: ImportBatch, row: ImportRow, };

export type ImportRowReq = { business_id: number, source_row_id: number, };

export type ImportSource = { "kind": "path", path: string, } | { "kind": "bytes", name: string, data_base64: string, };

export type ImportTemplate = { id: number, name: string, source_kind: SourceKind, header_signature: string | null, mapping: Array<ColumnAssignment>, options: ParseOptions, builtin: boolean, };

export type ImportUndoReq = { business_id: number, batch_id: number, };

export type ImportUndoResult = { batch_id: number, removed_records: number, };

export type ImportWarning = { code: string, message: string, row_number: number | null, };

export type Inspection = { 
/**
 * Token for the staged file; pass to preview and commit.
 */
inspection_id: string, file_name: string, sha256: string, size_bytes: number, detected: SourceKind, confidence_ppm: number, reasons: Array<string>, encoding: string | null, delimiter: string | null, header_row: number | null, columns: Array<string>, preview_rows: Array<Array<string>>, total_rows: number, mapping: Array<FieldMapping>, options: ParseOptions, warnings: Array<ImportWarning>, duplicate_of: DuplicateFile | null, template_id: number | null, page_count: number | null, };

export type Investigation = { id: number, question: string, context: RecordRef | null, engine: Engine, model_name: string | null, status: InvestigationStatus, job_id: number | null, steps: Array<InvestigationStep>, answer: string | null, findings: Array<Finding>, uncertainty: Array<string>, alternatives: Array<Alternative>, missing_data: Array<string>, proposed_action: ProposedAction | null, started_at: string, finished_at: string | null, };

export type InvestigationIdReq = { business_id: number, investigation_id: number, };

export type InvestigationStartReq = { business_id: number, question: string, context?: RecordRef | null, 
/**
 * Default true; falls back to rules when no model is available.
 */
use_model?: boolean | null, };

export type InvestigationStarted = { investigation_id: number, job_id: number, };

export type InvestigationStatus = "running" | "completed" | "failed" | "canceled";

export type InvestigationStep = { seq: number, kind: StepKind, title: string, detail: string | null, tool: string | null, result_summary: string | null, at: string, };

export type InvestigationSummary = { id: number, question: string, context: RecordRef | null, status: InvestigationStatus, started_at: string, };

export type InvoiceDetail = { summary: InvoiceSummary, sources: Array<SourceRef>, allocations: Array<EvidenceRow>, promises: Array<Promise>, reminders: Array<ReminderDraft>, notes: string | null, expected_payment_date: string | null, expected_basis: string, next_action: string, };

export type InvoiceStatus = "open" | "partial" | "overdue" | "disputed" | "paid" | "void";

export type InvoiceSummary = { ref: RecordRef, number: string, customer: RecordRef, customer_name: string, issued_on: string, due_on: string | null, amount: Money, paid: Money, open: Money, status: InvoiceStatus, days_overdue: number, 
/**
 * Part of `open` that a strong suggested match covers, waiting to be confirmed.
 * Such money is not late: review the match before chasing it.
 */
awaiting_confirmation: Money | null, };

export type Job = { id: number, business_id: number | null, kind: string, status: JobStatus, current: number, total: number | null, message: string | null, 
/**
 * Shape depends on `kind` (`import_commit`: ImportSummary, `load_sample`:
 * LoadSampleResult).
 */
result: unknown, error: string | null, created_at: string, finished_at: string | null, };

export type JobIdReq = { job_id: number, };

export type JobListReq = { business_id?: number | null, };

export type JobRef = { job_id: number, };

export type JobStatus = "queued" | "running" | "succeeded" | "failed" | "canceled" | "interrupted";

export type KindTally = { 
/**
 * `cash_deposit`, `interest` or `loan_advance`.
 */
kind: string, label: string, count: number, amount: Money, };

export type LatePaymentReq = { business_id: number, invoice_id?: number | null, customer_id?: number | null, delay_days: number, };

export type LineDifference = { kind: string, text: string, amount: Money | null, };

export type LineKind = "sales" | "tax" | "tips" | "discount" | "refund" | "fee" | "chargeback" | "adjustment" | "reserve" | "payout" | "invoice" | "unexplained";

export type LoadSampleReq = { seed?: number | null, };

export type Location = { id: number, name: string, };

export type MatchCandidate = { match_group_id: number, rank: number, confidence_ppm: number, status: MatchStatus, members: Array<MatchMember>, difference: Money, reasons: Array<MatchReason>, };

export type MatchCorrectReq = { business_id: number, anchor: RecordRef, 
/**
 * The proposal being replaced, if any.
 */
match_group_id?: number | null, members: Array<MemberInput>, note?: string | null, learn?: boolean | null, };

export type MatchDecideReq = { business_id: number, match_group_id: number, note?: string | null, 
/**
 * Approve only: remember this as a rule (default false).
 */
learn?: boolean | null, };

export type MatchMember = { ref: RecordRef, role: MemberRole, amount: Money, label: string, date: string | null, sources: Array<SourceRef>, };

export type MatchPreview = { 
/**
 * What would be left unaccounted for between the bank line and the records.
 */
difference: Money, 
/**
 * The rule "remember this" would save; `null` when there is none.
 */
rule: RulePreview | null, no_rule_reason: string | null, };

export type MatchPreviewReq = { business_id: number, match_group_id?: number | null, anchor?: RecordRef | null, members?: Array<MemberInput> | null, note?: string | null, };

export type MatchReason = { code: string, text: string, weight_ppm: number, };

export type MatchRule = { id: number, name: string, kind: string, 
/**
 * Plain-language statement of what the rule does.
 */
description: string, criteria: unknown, enabled: boolean, learned_from: Decision | null, times_applied: number, created_at: string, 
/**
 * How many bank lines without a confirmed match this rule currently reads.
 */
preview_count: number, 
/**
 * Up to five of those lines: date, bank text and amount.
 */
preview: Array<string>, };

export type MatchRuleDisableReq = { business_id: number, rule_id: number, disabled: boolean, };

export type MatchRuleUpdateReq = { business_id: number, rule_id: number, name?: string | null, criteria: unknown, };

export type MatchSplitReq = { business_id: number, match_group_id: number, parts: Array<SplitPart>, note?: string | null, };

export type MatchStatus = "unmatched" | "proposed" | "auto_confirmed" | "approved" | "rejected" | "superseded";

export type MatchType = "contains" | "exact" | "prefix";

export type MemberInput = { ref: RecordRef, role: MemberRole, amount?: Money | null, };

export type MemberRole = "target" | "source" | "component";

export type MerchantSpend = { name: string, amount: Money, count: number, drill: Drill, };

export type MissingLink = { stage: StageKind, message: string, 
/**
 * What to import to close the gap.
 */
needs_import: string | null, };

export type ModelInfo = { name: string, size_bytes: number | null, };

export type Money = { minor: number, currency: string, };

export type MoneyRoute = { selected: Route, 
/**
 * Up to six recent routes, newest first, including `selected`.
 */
candidates: Array<Route>, };

export type NewFeeName = { processor: ProcessorInfo, name: string, first_seen: string, amount_to_date: Money, occurrences: number, drill: Drill, };

export type NoteReq = { business_id: number, id: number, note?: string | null, };

export type NumberStyle = "auto" | "dot_decimal" | "comma_decimal";

export type Offer = { id?: number | null, name: string, provider?: string | null, percent_rate_ppm: number, per_transaction: Money, monthly_fee: Money, dispute_fee?: Money | null, notes?: string | null, };

export type OfferComparison = { period: Period, mix: TransactionMix, current: Money, offers: Array<OfferEstimate>, assumptions: Array<string>, };

export type OfferEstimate = { offer: Offer, estimated: Money, 
/**
 * Estimated minus current; negative means the offer would cost less.
 */
difference: Money, lines: Array<OfferLine>, };

export type OfferLine = { label: string, amount: Money, calculation: string, };

export type OfferSaveReq = { business_id: number, offer: Offer, };

export type OffersCompareReq = { business_id: number, processor_id?: number | null, period?: PeriodSelector | null, offer_ids: Array<number>, };

export type Ok = { ok: boolean, };

export type Outlook = { 
/**
 * Which accounts `opening` adds up, such as "Checking".
 */
accounts_label: string, as_of: string, opening: Money, horizon_days: number, days: Array<OutlookDay>, lowest_expected: OutlookDay, lowest_low: OutlookDay, assumptions: Array<Assumption>, disclaimer: string, 
/**
 * Which accounts `opening` counts, when some are left out.
 */
opening_note: string | null, };

export type OutlookDay = { date: string, expected: Money, 
/**
 * Balance if only confirmed inflows arrive.
 */
low: Money, inflows: Money, outflows: Money, item_count: number, };

export type OutlookReq = { business_id: number, 
/**
 * Default 42.
 */
horizon_days?: number | null, scenario_id?: number | null, adjustments?: Array<Adjustment> | null, };

export type PacketExportReq = { business_id: number, chargeback_id: number, dest_path?: string | null, };

export type PageReq = { cursor?: string | null, limit?: number | null, };

export type ParseOptions = { delimiter?: string | null, encoding?: string | null, 
/**
 * 1-based; 0 means the file has no header row.
 */
header_row?: number | null, date_order?: DateOrder | null, number_style?: NumberStyle | null, timezone?: string | null, account_id?: number | null, processor_id?: number | null, 
/**
 * Name for a new account when `account_id` is absent.
 */
account_name?: string | null, negate_amounts?: boolean | null, sheet?: string | null, };

export type PaymentPattern = { sample_size: number, median_days_after_due: number, worst_days_after_due: number, 
/**
 * The other end of the spread.
 */
best_days_after_due: number, description: string, };

export type PdfConfirmReq = { business_id: number, field_id: number, 
/**
 * Absent confirms the extracted value; present corrects it.
 */
value?: string | null, 
/**
 * Mark the extraction as wrong and unused.
 */
reject?: boolean | null, };

export type PdfField = { id: number, file_id: number, field: string, label: string, raw_text: string, value: string, money: Money | null, date: string | null, page: number, region: Region | null, confidence_ppm: number, method: TextMethod, status: FieldStatus, 
/**
 * What depends on this value, for example "bill due date".
 */
affects: string | null, };

export type PdfFieldsReq = { business_id: number, file_id: number, };

export type PdfPage = { file_id: number, page: number, page_count: number, 
/**
 * Page size in points, the space `Region` uses.
 */
width: number, height: number, 
/**
 * Relative to the data directory; turn into a URL with `fileUrl()` in the client.
 */
image_path: string, method: TextMethod, };

export type PdfPageReq = { business_id: number, file_id: number, page: number, };

export type Period = { start: string, end: string, label: string, };

export type PeriodKind = "month" | "quarter" | "last30" | "last90" | "year" | "all" | "custom";

export type PeriodSelector = { kind: PeriodKind, anchor?: string | null, start?: string | null, end?: string | null, };

export type PreviewRow = { row_number: number, raw: Array<string>, normalized: Array<FieldValue>, outcome: RowOutcome, reasons: Array<RowReason>, };

export type PriceChange = { 
/**
 * What the bills behind the change add up to; what `drill` opens onto.
 */
bills_total: Money, vendor: RecordRef, vendor_name: string, product: RecordRef | null, description: string, base_unit: string, previous_unit_micro: number, current_unit_micro: number, change_ppm: number, previous_pack_micro: number | null, current_pack_micro: number | null, 
/**
 * Total or case price looked the same while the pack shrank.
 */
hidden_by_pack_change: boolean, 
/**
 * The last bill at the old price, and the first at the new one.
 */
before: PricePoint, after: PricePoint, 
/**
 * The last bill at the old price; `latest_bill` is always later.
 */
first_bill: RecordRef, latest_bill: RecordRef, monthly_impact: Money | null, 
/**
 * The two prices and the change in a sentence an owner can read.
 */
calculation: string, drill: Drill, };

export type PricePoint = { bill: RecordRef, date: string, 
/**
 * Price of one ordered unit (a bag, a case).
 */
price: Money, 
/**
 * What was ordered: "bag", "case"; `null` when the bill does not say.
 */
order_unit: string | null, 
/**
 * Base units in one ordered unit, in millionths.
 */
pack_micro: number | null, base_unit: string, 
/**
 * Price per base unit, in millionths of a major unit.
 */
unit_price_micro: number, };

export type PriorBill = { ref: RecordRef, number: string | null, issued_on: string, amount: Money, 
/**
 * This bill minus the prior one.
 */
difference: Money, 
/**
 * What changed, line by line.
 */
changes: Array<string>, };

export type PriorityItem = { 
/**
 * Usually the exception case.
 */
ref: RecordRef, kind: ExceptionKind, title: string, subtitle: string, 
/**
 * At most two.
 */
figures: Array<Figure>, amount: Money | null, due_date: string | null, severity: Severity, reason: string, score: number, 
/**
 * Why it ranks here, in words.
 */
score_explanation: string, 
/**
 * The arithmetic behind the score.
 */
score_detail: string, category: CategoryTag | null, action_label: string, section: Section, };

export type ProcessorFeeSummary = { processor: ProcessorInfo, fees: Money, volume: Money, rate_ppm: number | null, previous_rate_ppm: number | null, drill: Drill, };

export type ProcessorInfo = { id: number, key: string, name: string, };

export type ProductImpact = { product: RecordRef, name: string, base_unit: string, previous_unit_cost_micro: number, current_unit_cost_micro: number, change_ppm: number, monthly_quantity_micro: number | null, monthly_impact: Money | null, drill: Drill, 
/**
 * The sold items the recipe file says this goes into; empty without one.
 */
used_in: Array<UsedIn>, };

export type ProductImpactReq = { business_id: number, product_id?: number | null, };

export type Promise = { ref: RecordRef, invoice_id: number | null, customer_id: number, promised_on: string, amount: Money | null, recorded_at: string, status: PromiseStatus, resolved_on: string | null, note: string | null, };

export type PromiseRecordReq = { business_id: number, invoice_id: number, promised_on: string, amount?: Money | null, note?: string | null, };

export type PromiseStatus = "open" | "kept" | "broken" | "canceled";

export type PromiseUpdateReq = { business_id: number, promise_id: number, status?: PromiseStatus | null, promised_on?: string | null, note?: string | null, };

export type Proposal = { decision: Decision, summary: string, };

export type ProposedAction = { label: string, description: string, op: string, args: unknown, };

export type Provenance = "owner" | "history" | "import" | "contract";

export type ReceivablesOverview = { as_of: string, open_total: Money, overdue_total: Money, disputed_total: Money, open_drill: Drill, overdue_drill: Drill, disputed_drill: Drill, buckets: Array<AgingBucket>, top_customers: Array<CustomerSummary>, attention: Array<InvoiceSummary>, };

export type RecordCount = { label: string, count: number, };

export type RecordRef = { kind: RefKind, id: number, };

export type RecurringClassifyReq = { business_id: number, series_id: number, classification: Classification, note?: string | null, };

export type RecurringDetail = { summary: RecurringSummary, occurrences: Array<EvidenceRow>, merchant_names: Array<string>, detection_reason: string, contract_renews_on: string | null, note: string | null, };

export type RecurringFlag = "price_increase" | "trial_to_paid" | "name_variants" | "charged_after_cancel";

export type RecurringKind = "subscription" | "obligation";

export type RecurringList = { rows: Array<RecurringSummary>, 
/**
 * Active subscriptions and services per month. Obligations are totalled apart.
 */
monthly_total: Money, monthly_drill: Drill, 
/**
 * Active payroll, rent, taxes, loan and supplier payments per month.
 */
obligations_total: Money, obligations_drill: Drill, };

export type RecurringListReq = { business_id: number, classification?: Classification | null, increased_only?: boolean | null, };

export type RecurringSummary = { 
/**
 * Every charge of this series added up; what `drill` opens onto.
 */
charged_total: Money, ref: RecordRef, name: string, category: CategoryTag | null, kind: RecurringKind, cadence: Cadence, typical: Money, last: Money, previous: Money | null, change_ppm: number | null, last_seen_on: string, next_expected_on: string | null, monthly_equivalent: Money, classification: Classification, flags: Array<RecurringFlag>, confidence_ppm: number, 
/**
 * Recent charge amounts, oldest first.
 */
history_minor: Array<number>, drill: Drill, };

export type RefKind = "business" | "location" | "account" | "source_file" | "source_row" | "import_batch" | "financial_event" | "sale" | "customer" | "invoice" | "customer_payment" | "processor" | "balance_entry" | "processor_fee" | "refund" | "chargeback" | "evidence" | "payout" | "bank_transaction" | "vendor" | "vendor_bill" | "vendor_payment" | "vendor_credit" | "purchase_order" | "receiving_record" | "product" | "recurring_series" | "category" | "match_group" | "match_rule" | "exception" | "promise" | "reminder" | "assumption" | "scenario" | "contract" | "offer" | "investigation" | "decision" | "job";

export type Region = { x: number, y: number, width: number, height: number, };

export type ReminderDraft = { 
/**
 * `null` until saved.
 */
id?: number | null, invoice_id: number, stage: ReminderStage, to_email?: string | null, subject: string, body: string, exported_at?: string | null, 
/**
 * Set when a suggested match already covers part of the invoice. Show it with the
 * draft.
 */
warning?: string | null, };

export type ReminderDraftReq = { business_id: number, invoice_id: number, stage: ReminderStage, };

export type ReminderExportReq = { business_id: number, draft_id: number, dest_path?: string | null, };

export type ReminderSaveReq = { business_id: number, draft: ReminderDraft, };

export type ReminderStage = "first" | "second" | "later";

export type RenewalBasis = "observed_pattern" | "contract";

export type RenewalEntry = { date: string, series: RecordRef, name: string, amount: Money, certainty: Certainty, basis: RenewalBasis, };

export type RenewalsReq = { business_id: number, start: string, end: string, };

export type ReorderRow = { product: RecordRef, name: string, unit: string, on_hand_micro: number, counted_on: string, weekly_usage_micro: number | null, weeks_of_cover_ppm: number | null, suggested_quantity_micro: number | null, estimated_cost: Money | null, basis: string, };

export type Route = { ref: RecordRef, title: string, 
/**
 * Short plain name with no processor ids, such as "Square payout". `title` keeps them.
 */
label: string, amount: Money, date: string, state: StageState, stages: Array<RouteStage>, links: Array<RouteLink>, };

export type RouteDetail = { ref: RecordRef, route: Route, 
/**
 * `null` until a bank deposit exists; `lines` then sum to the payout amount.
 */
bank_amount: Money | null, lines: Array<ArithmeticLine>, explained: Money, unexplained: Money, timeline: Array<TimelineEvent>, missing_links: Array<MissingLink>, status: MatchStatus, match_group_id: number | null, confidence_ppm: number | null, reasons: Array<MatchReason>, 
/**
 * Other plausible matches, best first.
 */
alternatives: Array<MatchCandidate>, decisions: Array<Decision>, };

export type RouteGetReq = { business_id: number, ref: RecordRef, };

export type RouteLink = { state: StageState, difference: Money, explanation: string, };

export type RouteList = { 
/**
 * The deposit figures for the requested period, as Home and the brief state them.
 * Route states use the same definitions: a suggested deposit is `uncertain`, an
 * unexplained one `missing`, a confirmed one `matched` or `partial`.
 */
deposit_status: DepositStatus, rows: Array<RouteSummary>, counts: Array<StateCount>, total_count: number, next_cursor: string | null, };

export type RouteStage = { stage: StageKind, title: string, 
/**
 * `null` when the stage has not happened or was never imported.
 */
amount: Money | null, date: string | null, source_label: string, ref: RecordRef | null, drill: Drill | null, state: StageState, note: string | null, };

export type RouteSummary = { route: Route, processor_label: string, difference: Money, confidence_ppm: number | null, };

export type RoutesListReq = { business_id: number, state?: StageState | null, processor_id?: number | null, period?: PeriodSelector | null, search?: string | null, page?: PageReq | null, };

export type RowAction = "accept" | "skip" | "fix";

export type RowCorrection = { id: number, action: RowAction, 
/**
 * The corrected value of each column that was changed.
 */
values: Array<FieldValue>, actor: string, at: string, };

export type RowOutcome = "accepted" | "rejected" | "needs_review" | "duplicate" | "skipped";

export type RowPage = { title: string, definition: string | null, rows: Array<EvidenceRow>, total_count: number, 
/**
 * Sum over all rows of the set, not only this page; equals the figure drilled from.
 */
total: Money | null, next_cursor: string | null, 
/**
 * Set by `unmatched_list` for bank deposits: the same figures Home and the brief state.
 */
deposit_status: DepositStatus | null, };

export type RowReason = { code: string, message: string, field: string | null, };

export type RowResolution = { source_row_id: number, 
/**
 * False when the row could not take that decision; `reasons` says why and nothing
 * changed.
 */
applied: boolean, outcome: RowOutcome, reasons: Array<RowReason>, record: RecordRef | null, correction_id: number | null, };

export type RowResolveReq = { business_id: number, 
/**
 * Rows to decide on; `fix` takes exactly one.
 */
source_row_ids: Array<number>, action: RowAction, 
/**
 * For `fix`: column name and corrected text, for the columns that change. A column
 * the row lacks is named as the file's header names it.
 */
values?: Array<FieldValue> | null, };

export type RowResolveResult = { rows: Array<RowResolution>, applied: number, refused: number, };

export type RowSet = { "set": "cash_available" } | { "set": "coming_in" } | { "set": "due_soon", window_days: number, } | { "set": "unexplained", period: PeriodSelector | null, } | { "set": "explained", period: PeriodSelector, } | { "set": "deposits", state: DepositState, period: PeriodSelector | null, } | { "set": "open_deposits", period: PeriodSelector | null, } | { "set": "fees", processor_id: number | null, period: PeriodSelector, fee_name: string | null, fee_kind: FeeKind | null, } | { "set": "card_volume", processor_id: number | null, period: PeriodSelector, } | { "set": "cash_movement", start: string, end: string, direction: Direction | null, } | { "set": "category", category_id: number | null, period: PeriodSelector, } | { "set": "spending", period: PeriodSelector, } | { "set": "bank_transactions", filter: TxnFilter, } | { "set": "sales", period: PeriodSelector, } | { "set": "refunds", period: PeriodSelector, } | { "set": "payout", payout_id: number, } | { "set": "receivables_bucket", bucket: string, } | { "set": "customer_invoices", customer_id: number, } | { "set": "vendor_bills", vendor_id: number | null, open_only: boolean, } | { "set": "recurring", series_id: number | null, kind: RecurringKind | null, } | { "set": "week", week_start: string, } | { "set": "bridge_step", key: string, period: PeriodSelector, } | { "set": "records", refs: Array<RecordRef>, } | { "set": "route_invoices", anchor: RecordRef, } | { "set": "charges", vendor_id: number, name: string, } | { "set": "bills", ids: Array<number>, };

export type RowSort = { key: SortKey, dir: SortDir, };

export type RowUndoReq = { business_id: number, correction_ids: Array<number>, };

export type RowUndoResult = { undone: number, removed_records: number, };

export type RowsExportReq = { business_id: number, query: RowSet, sort?: RowSort | null, search?: string | null, 
/**
 * Absolute path; defaults to the exports folder.
 */
dest_path?: string | null, };

export type RowsQueryReq = { business_id: number, query: RowSet, sort?: RowSort | null, search?: string | null, page?: PageReq | null, };

export type RuleField = "counterparty" | "description";

export type RulePreview = { name: string, description: string, 
/**
 * Bank lines with no confirmed match that the rule would read.
 */
affected_count: number, 
/**
 * Up to fifty of them, newest first.
 */
affected: Array<EvidenceRow>, };

export type Scenario = { id: number, name: string, adjustments: Array<Adjustment>, updated_at: string, };

export type ScenarioApplyReq = { business_id: number, horizon_days: number, adjustments: Array<Adjustment>, };

export type ScenarioDeleted = { scenario: Scenario, };

export type ScenarioDriver = { label: string, effect: Money, assumption: string, };

export type ScenarioResult = { baseline: Outlook, scenario: Outlook, changed_dates: Array<string>, drivers: Array<ScenarioDriver>, };

export type ScenarioSaveReq = { business_id: number, id?: number | null, name: string, adjustments: Array<Adjustment>, };

export type SearchGroup = { kind: RefKind, hits: Array<SearchHit>, };

export type SearchHit = { ref: RecordRef, title: string, subtitle: string, amount: Money | null, date: string | null, };

export type SearchReq = { business_id: number, query: string, limit?: number | null, };

export type SearchResults = { query: string, groups: Array<SearchGroup>, };

export type Section = "home" | "money_in" | "money_out" | "fees" | "cash" | "receivables" | "recurring" | "chargebacks" | "categories" | "transactions" | "imports" | "investigations" | "settings";

export type Settings = { business_id: number | null, values: Record<string, unknown>, };

export type SettingsGetReq = { business_id?: number | null, };

export type SettingsSetReq = { business_id?: number | null, key: string, 
/**
 * `null` removes the key.
 */
value: unknown, };

export type Severity = "urgent" | "soon" | "watch";

export type SnoozeReq = { business_id: number, id: number, until: string, };

export type SortDir = "asc" | "desc";

export type SortKey = "date" | "amount" | "description";

export type SourceKind = "bank_csv" | "card_csv" | "square_transactions" | "square_transfers" | "square_items" | "stripe_balance" | "stripe_payouts" | "stripe_refunds" | "stripe_disputes" | "stripe_payments" | "invoices" | "customer_payments" | "vendor_bills" | "vendor_bill_lines" | "vendor_credits" | "purchase_orders" | "receiving" | "products" | "inventory" | "recipes" | "pdf_invoice" | "pdf_statement" | "pdf_contract" | "generic" | "unknown";

export type SourceRef = { file_id: number, file_name: string, row_number: number, page: number | null, region: Region | null, source_row_id: number, };

export type SparkPoint = { date: string, value_minor: number, };

export type Spending = { period: Period, total: Money, total_drill: Drill, categories: Array<CategorySpend>, series: Array<SpendingBucket>, uncategorised: Money, uncategorised_drill: Drill, };

export type SpendingBucket = { label: string, start: string, end: string, total: Money, by_category: Array<CategoryAmount>, drill: Drill, };

export type SpendingReq = { business_id: number, period?: PeriodSelector | null, };

export type SplitPart = { members: Array<MemberInput>, };

export type StageKind = "sale" | "processor" | "payout" | "bank";

export type StageState = "matched" | "in_transit" | "missing" | "uncertain" | "partial";

export type StateCount = { state: StageState, count: number, };

export type StepKind = "plan" | "tool" | "check" | "conclusion";

export type SuggestedAction = { label: string, op: string, args: unknown, };

export type SuggestedQuestion = { question: string, context: RecordRef | null, };

export type SuggestedQuestionsReq = { business_id: number, context?: RecordRef | null, };

export type Surcharge = { 
/**
 * Every time it was charged, added up; what `drill` opens onto.
 */
charged_total: Money, vendor: RecordRef, vendor_name: string, name: string, amount: Money, first_seen: string, is_new: boolean, change_ppm: number | null, drill: Drill, };

export type TemplateInput = { id?: number | null, name: string, source_kind: SourceKind, header_signature?: string | null, mapping: Array<ColumnAssignment>, options: ParseOptions, };

export type TemplateSaveReq = { business_id: number, template: TemplateInput, };

export type TextMethod = "text" | "ocr";

export type ThreeWay = { bill: BillSummary, purchase_order: RecordRef | null, receiving: Array<RecordRef>, lines: Array<ThreeWayLine>, total_difference: Money, };

export type ThreeWayLine = { description: string, ordered_qty_micro: number | null, received_qty_micro: number | null, billed_qty_micro: number | null, po_unit_price_micro: number | null, bill_unit_price_micro: number | null, differences: Array<LineDifference>, sources: Array<SourceRef>, };

export type ThreeWayReq = { business_id: number, bill_id: number, };

export type TimelineEvent = { date: string, at: string | null, label: string, amount: Money | null, ref: RecordRef | null, sources: Array<SourceRef>, state: StageState, };

export type Tone = "calm" | "attention" | "urgent";

export type TourScenario = { id: string, title: string, look_for: string, section: Section, ref: RecordRef | null, };

export type TransactionMix = { card_volume: Money, transaction_count: number, dispute_count: number, months: number, };

export type TransactionsListReq = { business_id: number, filter?: TxnFilter | null, sort?: RowSort | null, page?: PageReq | null, };

export type TxnFilter = { account_id?: number | null, direction?: Direction | null, category_id?: number | null, match_state?: StageState | null, date_from?: string | null, date_to?: string | null, 
/**
 * Compared against the absolute amount.
 */
amount_min_minor?: number | null, amount_max_minor?: number | null, search?: string | null, };

export type Unexplained = { amount: Money, count: number, drill: Drill, sparkline: Array<SparkPoint>, };

export type UnmatchedReq = { business_id: number, side: UnmatchedSide, page?: PageReq | null, };

export type UnmatchedSide = "bank_deposits" | "payouts" | "invoices" | "payments" | "bills";

export type UsedIn = { item: RecordRef, name: string, 
/**
 * Millionths of `unit` in one item.
 */
quantity_micro: number, unit: string, 
/**
 * In millionths of a major unit, at the old and the new price. Absent when the bill
 * prices it in a unit that cannot be turned into `unit`.
 */
previous_cost_micro: number | null, current_cost_micro: number | null, difference_micro: number | null, };

export type WeekDay = { date: string, 
/**
 * Everything expected in and due out, confirmed or estimated.
 */
inflows: Money, outflows: Money, 
/**
 * The part of each that is only an estimate.
 */
estimated_inflows: Money, estimated_outflows: Money, };

export type WeekDetail = { 
/**
 * All seven days, Monday first.
 */
days: Array<WeekDay>, summary: WeekSummary, opening_balance: Money | null, lowest_balance: Money | null, items: Array<CashItem>, };

export type WeekGetReq = { business_id: number, week_start: string, scenario_id?: number | null, };

export type WeekSummary = { week_start: string, week_end: string, inflows: Money, outflows: Money, collision: boolean, reason: string | null, 
/**
 * More goes out in the week than is expected to come in.
 */
outflows_exceed_expected: boolean, };

export interface Ops {
  app_info: { args: Empty; result: AppInfo };
  data_size: { args: Empty; result: DataSize };
  licences_text: { args: Empty; result: string };
  business_list: { args: Empty; result: Array<Business> };
  business_create: { args: BusinessCreateReq; result: Business };
  business_update: { args: BusinessUpdateReq; result: Business };
  business_get: { args: BusinessIdReq; result: BusinessDetail };
  settings_get: { args: SettingsGetReq; result: Settings };
  settings_set: { args: SettingsSetReq; result: Settings };
  job_get: { args: JobIdReq; result: Job };
  job_cancel: { args: JobIdReq; result: Ok };
  job_list: { args: JobListReq; result: Array<Job> };
  audit_list: { args: AuditListReq; result: AuditPage };
  delete_business_data: { args: DeleteBusinessReq; result: Ok };
  export_business: { args: ExportBusinessReq; result: ExportResult };
  backup_create: { args: BackupCreateReq; result: ExportResult };
  backup_inspect: { args: BackupReadReq; result: BackupInfo };
  backup_restore: { args: BackupReadReq; result: BackupInfo };
  load_sample: { args: LoadSampleReq; result: JobRef };
  sample_tour: { args: BusinessIdReq; result: Array<TourScenario> };
  import_inspect: { args: ImportInspectReq; result: Inspection };
  import_preview: { args: ImportPlanReq; result: ImportPreview };
  import_commit: { args: ImportPlanReq; result: JobRef };
  import_list: { args: BusinessIdReq; result: Array<ImportBatch> };
  import_get: { args: ImportGetReq; result: ImportDetail };
  import_row_get: { args: ImportRowReq; result: ImportRowDetail };
  import_undo: { args: ImportUndoReq; result: ImportUndoResult };
  import_rows_resolve: { args: RowResolveReq; result: RowResolveResult };
  import_rows_undo: { args: RowUndoReq; result: RowUndoResult };
  template_list: { args: BusinessIdReq; result: Array<ImportTemplate> };
  template_save: { args: TemplateSaveReq; result: ImportTemplate };
  template_delete: { args: IdReq; result: Ok };
  pdf_page: { args: PdfPageReq; result: PdfPage };
  pdf_fields: { args: PdfFieldsReq; result: Array<PdfField> };
  pdf_confirm_field: { args: PdfConfirmReq; result: PdfField };
  dashboard_get: { args: DashboardReq; result: Dashboard };
  brief_get: { args: BriefReq; result: Brief };
  routes_list: { args: RoutesListReq; result: RouteList };
  route_get: { args: RouteGetReq; result: RouteDetail };
  match_preview: { args: MatchPreviewReq; result: MatchPreview };
  match_approve: { args: MatchDecideReq; result: DecisionResult };
  match_reject: { args: MatchDecideReq; result: DecisionResult };
  match_correct: { args: MatchCorrectReq; result: DecisionResult };
  match_split: { args: MatchSplitReq; result: DecisionResult };
  decision_undo: { args: DecisionUndoReq; result: DecisionResult };
  unmatched_list: { args: UnmatchedReq; result: RowPage };
  match_rules_list: { args: BusinessIdReq; result: Array<MatchRule> };
  match_rules_update: { args: MatchRuleUpdateReq; result: MatchRule };
  match_rules_disable: { args: MatchRuleDisableReq; result: MatchRule };
  exceptions_list: { args: ExceptionsListReq; result: ExceptionList };
  exception_get: { args: IdReq; result: ExceptionDetail };
  exception_resolve: { args: NoteReq; result: ExceptionSummary };
  exception_dismiss: { args: NoteReq; result: ExceptionSummary };
  exception_snooze: { args: SnoozeReq; result: ExceptionSummary };
  exception_note: { args: NoteReq; result: ExceptionSummary };
  exception_reopen: { args: IdReq; result: ExceptionSummary };
  fees_overview: { args: FeesReq; result: Avail<FeesOverview> };
  fees_components: { args: FeesReq; result: Array<FeeComponent> };
  fees_history: { args: FeeHistoryReq; result: Array<FeeHistoryMonth> };
  fees_line_items: { args: FeeLineItemsReq; result: RowPage };
  fees_new_names: { args: FeesReq; result: Array<NewFeeName> };
  fees_unusual_increases: { args: FeesReq; result: Array<FeeIncrease> };
  fees_contract_get: { args: ContractGetReq; result: Contract | null };
  fees_contract_set: { args: ContractSetReq; result: Contract };
  fees_contract_compare: { args: FeesReq; result: Avail<ContractComparison> };
  fees_contract_pdf_fields: { args: ContractPdfReq; result: Array<PdfField> };
  fees_offers_list: { args: BusinessIdReq; result: Array<Offer> };
  fees_offer_save: { args: OfferSaveReq; result: Offer };
  fees_offer_delete: { args: IdReq; result: Ok };
  fees_offers_compare: { args: OffersCompareReq; result: Avail<OfferComparison> };
  fees_review_export: { args: FeeExportReq; result: ExportResult };
  cash_calendar: { args: CashCalendarReq; result: CashCalendar };
  cash_week_get: { args: WeekGetReq; result: WeekDetail };
  cash_outlook: { args: OutlookReq; result: Avail<Outlook> };
  cash_assumptions_list: { args: BusinessIdReq; result: Array<Assumption> };
  cash_assumption_save: { args: AssumptionSaveReq; result: Assumption };
  cash_assumption_delete: { args: IdReq; result: Ok };
  cash_scenario_apply: { args: ScenarioApplyReq; result: Avail<ScenarioResult> };
  cash_scenario_save: { args: ScenarioSaveReq; result: Scenario };
  cash_scenarios_list: { args: BusinessIdReq; result: Array<Scenario> };
  cash_scenario_delete: { args: IdReq; result: ScenarioDeleted };
  cash_ask_can_pay: { args: CanPayReq; result: CanPay };
  cash_bridge: { args: BridgeReq; result: Avail<Bridge> };
  receivables_overview: { args: BusinessIdReq; result: Avail<ReceivablesOverview> };
  customers_list: { args: CustomersListReq; result: CustomerList };
  customer_get: { args: IdReq; result: CustomerDetail };
  invoice_get: { args: IdReq; result: InvoiceDetail };
  reminder_draft: { args: ReminderDraftReq; result: ReminderDraft };
  reminder_save: { args: ReminderSaveReq; result: ReminderDraft };
  reminder_export: { args: ReminderExportReq; result: ExportResult };
  promise_record: { args: PromiseRecordReq; result: Promise };
  promise_update: { args: PromiseUpdateReq; result: Promise };
  late_payment_effect: { args: LatePaymentReq; result: Avail<ScenarioResult> };
  bills_list: { args: BillsListReq; result: BillList };
  bill_get: { args: IdReq; result: BillDetail };
  bill_approve: { args: BillDecideReq; result: BillDecision };
  bill_unapprove: { args: BillDecideReq; result: BillDecision };
  bill_mark_duplicate: { args: BillDuplicateReq; result: BillDecision };
  bill_unmark_duplicate: { args: BillDecideReq; result: BillDecision };
  bill_duplicates: { args: BusinessIdReq; result: Array<DuplicateGroup> };
  credits_outstanding: { args: BusinessIdReq; result: Array<CreditRow> };
  bill_three_way: { args: ThreeWayReq; result: Avail<ThreeWay> };
  price_changes: { args: BusinessIdReq; result: Array<PriceChange> };
  surcharges: { args: BusinessIdReq; result: Array<Surcharge> };
  product_impact: { args: ProductImpactReq; result: Avail<Array<ProductImpact>> };
  reorder_view: { args: BusinessIdReq; result: Avail<Array<ReorderRow>> };
  recurring_list: { args: RecurringListReq; result: RecurringList };
  recurring_get: { args: IdReq; result: RecurringDetail };
  recurring_classify: { args: RecurringClassifyReq; result: RecurringSummary };
  renewals_calendar: { args: RenewalsReq; result: Array<RenewalEntry> };
  contract_date_add: { args: ContractDateReq; result: RecurringSummary };
  chargebacks_list: { args: ChargebacksListReq; result: Array<ChargebackSummary> };
  chargeback_get: { args: IdReq; result: ChargebackDetail };
  chargeback_evidence_attach: { args: EvidenceAttachReq; result: ChargebackDetail };
  chargeback_evidence_detach: { args: EvidenceDetachReq; result: ChargebackDetail };
  chargeback_packet_export: { args: PacketExportReq; result: ExportResult };
  categories_list: { args: BusinessIdReq; result: Array<Category> };
  category_create: { args: CategoryCreateReq; result: Category };
  category_update: { args: CategoryUpdateReq; result: Category };
  spending_get: { args: SpendingReq; result: Avail<Spending> };
  category_detail: { args: CategoryDetailReq; result: CategoryDetail };
  category_assign: { args: CategoryAssignReq; result: CategoryAssignResult };
  category_rules_list: { args: BusinessIdReq; result: Array<CategoryRule> };
  category_rule_save: { args: CategoryRuleSaveReq; result: CategoryRule };
  category_rule_delete: { args: IdReq; result: Ok };
  transactions_list: { args: TransactionsListReq; result: RowPage };
  rows_query: { args: RowsQueryReq; result: RowPage };
  rows_export: { args: RowsExportReq; result: ExportResult };
  search: { args: SearchReq; result: SearchResults };
  agent_status: { args: Empty; result: AgentStatus };
  investigation_start: { args: InvestigationStartReq; result: InvestigationStarted };
  investigation_get: { args: InvestigationIdReq; result: Investigation };
  investigation_list: { args: BusinessIdReq; result: Array<InvestigationSummary> };
  suggested_questions: { args: SuggestedQuestionsReq; result: Array<SuggestedQuestion> };
  action_propose: { args: ActionProposeReq; result: Proposal };
  action_decide: { args: ActionDecideReq; result: Proposal };
  agent_release: { args: Empty; result: AgentReleased };
}

export type OpName = keyof Ops;
