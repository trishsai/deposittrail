//! Registry of every operation: name => handler(request) -> response.
//!
//! All ops are already listed, so packages implement handlers without editing this file.
//! Adding an op means one line here (and regenerating types.ts).

use std::collections::BTreeSet;

use serde_json::Value;
use ts_rs::{Config, TS, TypeVisitor};

use crate::api::types::*;
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

macro_rules! ops {
    ($($name:ident => $handler:path, $req:ty => $resp:ty;)*) => {
        pub const OP_NAMES: &[&str] = &[$(stringify!($name)),*];

        /// Run one operation. `args` must match the request type (`{}` or `null` if empty).
        pub fn dispatch(ctx: &Ctx, op: &str, args: Value) -> ApiResult<Value> {
            match op {
                $(stringify!($name) => {
                    let args = if args.is_null() { Value::Object(Default::default()) } else { args };
                    let req: $req = serde_json::from_value(args)
                        .map_err(|e| ApiError::invalid(format!("{op}: {e}")))?;
                    let resp: $resp = $handler(ctx, req)?;
                    Ok(serde_json::to_value(resp)?)
                })*
                _ => Err(ApiError::UnknownOp(op.to_string())),
            }
        }

        fn visit_ops(collect: &mut Collector, map: &mut String) {
            $(
                collect.visit::<$req>();
                collect.visit::<$resp>();
                map.push_str(&format!(
                    "  {}: {{ args: {}; result: {} }};\n",
                    stringify!($name),
                    <$req as TS>::name(&collect.cfg),
                    <$resp as TS>::name(&collect.cfg),
                ));
            )*
        }
    };
}

ops! {
    // business
    app_info => crate::business::app_info, Empty => AppInfo;
    data_size => crate::business::data_size, Empty => DataSize;
    licences_text => crate::business::licences_text, Empty => String;
    business_list => crate::business::list, Empty => Vec<Business>;
    business_create => crate::business::create, BusinessCreateReq => Business;
    business_update => crate::business::update, BusinessUpdateReq => Business;
    business_get => crate::business::detail, BusinessIdReq => BusinessDetail;
    // settings
    settings_get => crate::settings::get, SettingsGetReq => Settings;
    settings_set => crate::settings::set, SettingsSetReq => Settings;
    // jobs
    job_get => crate::jobs::get_op, JobIdReq => Job;
    job_cancel => crate::jobs::cancel_op, JobIdReq => Ok;
    job_list => crate::jobs::list_op, JobListReq => Vec<Job>;
    // audit
    audit_list => crate::audit::list, AuditListReq => AuditPage;
    // portability::delete
    delete_business_data => crate::portability::delete::delete_business, DeleteBusinessReq => Ok;
    // portability::export
    export_business => crate::portability::export::export_business, ExportBusinessReq => ExportResult;
    // portability::backup
    backup_create => crate::portability::backup::create, BackupCreateReq => ExportResult;
    backup_inspect => crate::portability::backup::inspect, BackupReadReq => BackupInfo;
    backup_restore => crate::portability::backup::restore, BackupReadReq => BackupInfo;
    // sample
    load_sample => crate::sample::load, LoadSampleReq => JobRef;
    sample_tour => crate::sample::tour, BusinessIdReq => Vec<TourScenario>;
    // ingest
    import_inspect => crate::ingest::inspect, ImportInspectReq => Inspection;
    import_preview => crate::ingest::preview, ImportPlanReq => ImportPreview;
    import_commit => crate::ingest::commit, ImportPlanReq => JobRef;
    import_list => crate::ingest::list, BusinessIdReq => Vec<ImportBatch>;
    import_get => crate::ingest::get, ImportGetReq => ImportDetail;
    import_row_get => crate::ingest::row_get, ImportRowReq => ImportRowDetail;
    import_undo => crate::ingest::undo, ImportUndoReq => ImportUndoResult;
    import_rows_resolve => crate::ingest::correct::resolve, RowResolveReq => RowResolveResult;
    import_rows_undo => crate::ingest::correct::undo, RowUndoReq => RowUndoResult;
    template_list => crate::ingest::template_list, BusinessIdReq => Vec<ImportTemplate>;
    template_save => crate::ingest::template_save, TemplateSaveReq => ImportTemplate;
    template_delete => crate::ingest::template_delete, IdReq => Ok;
    // ingest::pdf
    pdf_page => crate::ingest::pdf::page, PdfPageReq => PdfPage;
    pdf_fields => crate::ingest::pdf::fields, PdfFieldsReq => Vec<PdfField>;
    pdf_confirm_field => crate::ingest::pdf::confirm_field, PdfConfirmReq => PdfField;
    // dashboard
    dashboard_get => crate::dashboard::get, DashboardReq => Dashboard;
    // brief
    brief_get => crate::brief::get, BriefReq => Brief;
    // matching
    routes_list => crate::matching::routes_list, RoutesListReq => RouteList;
    route_get => crate::matching::route_get, RouteGetReq => RouteDetail;
    match_preview => crate::matching::preview, MatchPreviewReq => MatchPreview;
    match_approve => crate::matching::approve, MatchDecideReq => DecisionResult;
    match_reject => crate::matching::reject, MatchDecideReq => DecisionResult;
    match_correct => crate::matching::correct, MatchCorrectReq => DecisionResult;
    match_split => crate::matching::split, MatchSplitReq => DecisionResult;
    decision_undo => crate::matching::undo, DecisionUndoReq => DecisionResult;
    unmatched_list => crate::matching::unmatched, UnmatchedReq => RowPage;
    // rules
    match_rules_list => crate::rules::list, BusinessIdReq => Vec<MatchRule>;
    match_rules_update => crate::rules::update, MatchRuleUpdateReq => MatchRule;
    match_rules_disable => crate::rules::disable, MatchRuleDisableReq => MatchRule;
    // exceptions
    exceptions_list => crate::exceptions::list, ExceptionsListReq => ExceptionList;
    exception_get => crate::exceptions::get, IdReq => ExceptionDetail;
    exception_resolve => crate::exceptions::resolve, NoteReq => ExceptionSummary;
    exception_dismiss => crate::exceptions::dismiss, NoteReq => ExceptionSummary;
    exception_snooze => crate::exceptions::snooze, SnoozeReq => ExceptionSummary;
    exception_note => crate::exceptions::note, NoteReq => ExceptionSummary;
    exception_reopen => crate::exceptions::reopen, IdReq => ExceptionSummary;
    // fees
    fees_overview => crate::fees::overview, FeesReq => Avail<FeesOverview>;
    fees_components => crate::fees::components, FeesReq => Vec<FeeComponent>;
    fees_history => crate::fees::history, FeeHistoryReq => Vec<FeeHistoryMonth>;
    fees_line_items => crate::fees::line_items, FeeLineItemsReq => RowPage;
    fees_new_names => crate::fees::new_names, FeesReq => Vec<NewFeeName>;
    fees_unusual_increases => crate::fees::unusual_increases, FeesReq => Vec<FeeIncrease>;
    fees_contract_get => crate::fees::contract_get, ContractGetReq => Option<Contract>;
    fees_contract_set => crate::fees::contract_set, ContractSetReq => Contract;
    fees_contract_compare => crate::fees::contract_compare, FeesReq => Avail<ContractComparison>;
    fees_contract_pdf_fields => crate::fees::contract_pdf_fields, ContractPdfReq => Vec<PdfField>;
    fees_offers_list => crate::fees::offers_list, BusinessIdReq => Vec<Offer>;
    fees_offer_save => crate::fees::offer_save, OfferSaveReq => Offer;
    fees_offer_delete => crate::fees::offer_delete, IdReq => Ok;
    fees_offers_compare => crate::fees::offers_compare, OffersCompareReq => Avail<OfferComparison>;
    fees_review_export => crate::fees::review_export, FeeExportReq => ExportResult;
    // cash::calendar
    cash_calendar => crate::cash::calendar::calendar, CashCalendarReq => CashCalendar;
    cash_week_get => crate::cash::calendar::week_get, WeekGetReq => WeekDetail;
    // cash::forecast
    cash_outlook => crate::cash::forecast::outlook, OutlookReq => Avail<Outlook>;
    cash_assumptions_list => crate::cash::forecast::assumptions_list, BusinessIdReq => Vec<Assumption>;
    cash_assumption_save => crate::cash::forecast::assumption_save, AssumptionSaveReq => Assumption;
    cash_assumption_delete => crate::cash::forecast::assumption_delete, IdReq => Ok;
    // cash::scenario
    cash_scenario_apply => crate::cash::scenario::apply, ScenarioApplyReq => Avail<ScenarioResult>;
    cash_scenario_save => crate::cash::scenario::save, ScenarioSaveReq => Scenario;
    cash_scenarios_list => crate::cash::scenario::list, BusinessIdReq => Vec<Scenario>;
    cash_scenario_delete => crate::cash::scenario::delete, IdReq => ScenarioDeleted;
    cash_ask_can_pay => crate::cash::scenario::ask_can_pay, CanPayReq => CanPay;
    // cash::bridge
    cash_bridge => crate::cash::bridge::bridge, BridgeReq => Avail<Bridge>;
    // receivables
    receivables_overview => crate::receivables::overview, BusinessIdReq => Avail<ReceivablesOverview>;
    customers_list => crate::receivables::customers_list, CustomersListReq => CustomerList;
    customer_get => crate::receivables::customer_get, IdReq => CustomerDetail;
    invoice_get => crate::receivables::invoice_get, IdReq => InvoiceDetail;
    reminder_draft => crate::receivables::reminder_draft, ReminderDraftReq => ReminderDraft;
    reminder_save => crate::receivables::reminder_save, ReminderSaveReq => ReminderDraft;
    reminder_export => crate::receivables::reminder_export, ReminderExportReq => ExportResult;
    promise_record => crate::receivables::promise_record, PromiseRecordReq => Promise;
    promise_update => crate::receivables::promise_update, PromiseUpdateReq => Promise;
    late_payment_effect => crate::receivables::late_payment_effect, LatePaymentReq => Avail<ScenarioResult>;
    // payables
    bills_list => crate::payables::bills_list, BillsListReq => BillList;
    bill_get => crate::payables::bill_get, IdReq => BillDetail;
    bill_approve => crate::payables::bill_approve, BillDecideReq => BillDecision;
    bill_unapprove => crate::payables::bill_unapprove, BillDecideReq => BillDecision;
    bill_mark_duplicate => crate::payables::bill_mark_duplicate, BillDuplicateReq => BillDecision;
    bill_unmark_duplicate => crate::payables::bill_unmark_duplicate, BillDecideReq => BillDecision;
    bill_duplicates => crate::payables::duplicates, BusinessIdReq => Vec<DuplicateGroup>;
    credits_outstanding => crate::payables::credits_outstanding, BusinessIdReq => Vec<CreditRow>;
    bill_three_way => crate::payables::three_way, ThreeWayReq => Avail<ThreeWay>;
    price_changes => crate::payables::price_changes, BusinessIdReq => Vec<PriceChange>;
    surcharges => crate::payables::surcharges, BusinessIdReq => Vec<Surcharge>;
    product_impact => crate::payables::product_impact, ProductImpactReq => Avail<Vec<ProductImpact>>;
    reorder_view => crate::payables::reorder_view, BusinessIdReq => Avail<Vec<ReorderRow>>;
    // recurring
    recurring_list => crate::recurring::list, RecurringListReq => RecurringList;
    recurring_get => crate::recurring::get, IdReq => RecurringDetail;
    recurring_classify => crate::recurring::classify, RecurringClassifyReq => RecurringSummary;
    renewals_calendar => crate::recurring::renewals, RenewalsReq => Vec<RenewalEntry>;
    contract_date_add => crate::recurring::contract_date_add, ContractDateReq => RecurringSummary;
    // chargebacks
    chargebacks_list => crate::chargebacks::list, ChargebacksListReq => Vec<ChargebackSummary>;
    chargeback_get => crate::chargebacks::get, IdReq => ChargebackDetail;
    chargeback_evidence_attach => crate::chargebacks::evidence_attach, EvidenceAttachReq => ChargebackDetail;
    chargeback_evidence_detach => crate::chargebacks::evidence_detach, EvidenceDetachReq => ChargebackDetail;
    chargeback_packet_export => crate::chargebacks::packet_export, PacketExportReq => ExportResult;
    // categories
    categories_list => crate::categories::list, BusinessIdReq => Vec<Category>;
    category_create => crate::categories::create, CategoryCreateReq => Category;
    category_update => crate::categories::update, CategoryUpdateReq => Category;
    spending_get => crate::categories::spending, SpendingReq => Avail<Spending>;
    category_detail => crate::categories::detail, CategoryDetailReq => CategoryDetail;
    category_assign => crate::categories::assign, CategoryAssignReq => CategoryAssignResult;
    category_rules_list => crate::categories::rules_list, BusinessIdReq => Vec<CategoryRule>;
    category_rule_save => crate::categories::rule_save, CategoryRuleSaveReq => CategoryRule;
    category_rule_delete => crate::categories::rule_delete, IdReq => Ok;
    // transactions
    transactions_list => crate::transactions::list, TransactionsListReq => RowPage;
    rows_query => crate::transactions::rows_query, RowsQueryReq => RowPage;
    rows_export => crate::transactions::export, RowsExportReq => ExportResult;
    search => crate::transactions::search, SearchReq => SearchResults;
    // agent
    agent_status => crate::agent::status, Empty => AgentStatus;
    investigation_start => crate::agent::investigation_start, InvestigationStartReq => InvestigationStarted;
    investigation_get => crate::agent::investigation_get, InvestigationIdReq => Investigation;
    investigation_list => crate::agent::investigation_list, BusinessIdReq => Vec<InvestigationSummary>;
    suggested_questions => crate::agent::suggested_questions, SuggestedQuestionsReq => Vec<SuggestedQuestion>;
    action_propose => crate::agent::action_propose, ActionProposeReq => Proposal;
    action_decide => crate::agent::action_decide, ActionDecideReq => Proposal;
    agent_release => crate::agent::release, Empty => AgentReleased;
}

struct Collector {
    cfg: Config,
    seen: BTreeSet<std::any::TypeId>,
    decls: BTreeSet<String>,
}

impl TypeVisitor for Collector {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if !self.seen.insert(std::any::TypeId::of::<T>()) {
            return;
        }
        if T::output_path().is_some() {
            self.decls.insert(T::decl(&self.cfg));
        }
        T::visit_dependencies(self);
        T::visit_generics(self);
    }
}

/// The whole of `app/src/lib/api/types.ts`.
pub fn typescript() -> String {
    let mut collect = Collector {
        cfg: Config::new().with_large_int("number"),
        seen: BTreeSet::new(),
        decls: BTreeSet::new(),
    };
    let mut map = String::new();
    visit_ops(&mut collect, &mut map);
    collect.visit::<ErrorBody>();
    let mut out = String::from(
        "// Generated from crates/dt-core. Do not edit.\n\
         // Regenerate: UPDATE_TYPES=1 cargo test -p dt-core --test contract\n\n",
    );
    for decl in &collect.decls {
        out.push_str("export ");
        out.push_str(decl);
        out.push_str("\n\n");
    }
    out.push_str("export interface Ops {\n");
    out.push_str(&map);
    out.push_str("}\n\nexport type OpName = keyof Ops;\n");
    out
}
