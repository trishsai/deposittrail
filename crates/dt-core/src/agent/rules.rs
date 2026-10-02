//! Deterministic investigations: pick a line of inquiry, gather evidence with the same
//! read-only tools the model has, weigh explanations and say what is missing. This is the
//! default and the fallback for every model failure.
//!
//! Every number written here goes through `Case::money`, `date`, `count` and friends, which
//! also record it as grounded, so model text can later be checked against it.

mod ask;
mod parse;
pub mod plan;
mod records;
mod totals;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use jiff::civil::{Date, Weekday};
use serde_json::{Value, json};

use super::tools;
use super::validate::Grounding;
use crate::api::types::{
    Alternative, BusinessIdReq, Confidence, InvestigationStartReq, ProposedAction, RecordRef,
    RefKind, StepKind,
};
use crate::context::Ctx;
use crate::dates::{add_days, days_between, iso, parse_iso, week_start};
use crate::error::{ApiError, ApiResult};
use crate::money::{Money, ratio_ppm};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    DepositShortfall,
    WhereIsMoney,
    WhichInvoices,
    FeeChange,
    BillsAhead,
    SupplierPrices,
    ChargebackDocs,
    SubscriptionsUp,
    PayoutMissing,
    /// Questions that are only about the record the owner has open.
    OnRecord,
    CanPay,
    WhatIf,
    ChaseFirst,
    DoubledBills,
    CashWhy,
    Spent,
    CashLeft,
    Stock,
    Overview,
    /// Nothing in the question was clear enough to act on.
    NotUnderstood,
}

impl Intent {
    fn title(self) -> &'static str {
        match self {
            Self::DepositShortfall => "Why the deposit is smaller than the sales",
            Self::WhereIsMoney => "Where the money from these sales is",
            Self::WhichInvoices => "Which invoices this transfer might pay",
            Self::FeeChange => "Which processor fees changed",
            Self::BillsAhead => "What could strain cash soon",
            Self::SupplierPrices => "Whether supplier prices are rising",
            Self::ChargebackDocs => "What a dispute still needs",
            Self::SubscriptionsUp => "Which subscriptions cost more",
            Self::PayoutMissing => "Which payouts have not arrived",
            Self::OnRecord => "Looking at this record",
            Self::CanPay => "Whether a payment can be made",
            Self::WhatIf => "What a change would do to cash",
            Self::ChaseFirst => "Which invoice to chase first",
            Self::DoubledBills => "What looks doubled or unused",
            Self::CashWhy => "Why cash is where it is",
            Self::Spent => "What was spent",
            Self::CashLeft => "How long the cash lasts",
            Self::Stock => "What needs ordering",
            Self::Overview => "What needs attention first",
            Self::NotUnderstood => "The question was not understood",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Cite {
    pub kind: RefKind,
    pub id: i64,
    pub source_row_id: Option<i64>,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct DraftFinding {
    pub statement: String,
    pub amount: Option<i64>,
    pub confidence: Confidence,
    pub cites: Vec<Cite>,
}

#[derive(Debug, Clone)]
pub struct DraftStep {
    pub kind: StepKind,
    pub title: String,
    pub detail: Option<String>,
    pub tool: Option<String>,
    pub args: Option<Value>,
    pub result_summary: Option<String>,
}

pub struct Draft {
    pub intent: Intent,
    pub currency: String,
    pub steps: Vec<DraftStep>,
    pub findings: Vec<DraftFinding>,
    pub headline: String,
    pub next_step: String,
    pub alternatives: Vec<Alternative>,
    pub uncertainty: Vec<String>,
    pub missing: Vec<String>,
    pub proposed: Option<ProposedAction>,
    pub grounding: Grounding,
}

impl Draft {
    pub fn answer(&self) -> String {
        format!("{} {}", self.headline, self.next_step).trim().to_string()
    }
}

// --- Reading rows ------------------------------------------------------------------------

fn int(row: &Value, key: &str) -> i64 {
    row[key].as_i64().unwrap_or(0)
}

fn opt(row: &Value, key: &str) -> Option<i64> {
    row[key].as_i64()
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or("")
}

fn day(row: &Value, key: &str) -> Option<Date> {
    row[key].as_str()?.get(..10)?.parse().ok()
}

fn f(column: &str, op: &str, value: Value) -> Value {
    json!({ "column": column, "op": op, "value": value })
}

/// Lower-case alphabetic words, used to compare payer and customer names.
fn name_words(name: &str) -> Vec<String> {
    const NOISE: [&str; 16] = [
        "the", "and", "inc", "llc", "ltd", "co", "company", "corp", "ach", "payment", "transfer",
        "deposit", "paypal", "from", "grp", "online",
    ];
    name.to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty() && !NOISE.contains(w))
        .map(str::to_string)
        .collect()
}

/// The word that identifies a merchant across bank spellings such as `PAYPAL *LOAFLY`.
fn merchant_key(description: &str) -> String {
    name_words(description).into_iter().find(|w| w.len() > 2).unwrap_or_default()
}

fn title_case(word: &str) -> String {
    let mut c = word.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn business_days_after(from: Date, to: Date) -> i64 {
    let mut d = from;
    let mut n = 0;
    while d < to && n < 60 {
        let Ok(next) = add_days(d, 1) else { break };
        d = next;
        if !matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday) {
            n += 1;
        }
    }
    n
}

fn join_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

// --- The case file -----------------------------------------------------------------------

struct Case<'a> {
    ctx: &'a Ctx,
    business_id: i64,
    as_of: Date,
    bank_through: Option<Date>,
    question: String,
    context: Option<RecordRef>,
    /// The question as words, with the owner's own names marked.
    read: plan::Read,
    names: plan::Names,
    cancel: &'a dyn Fn() -> bool,
    draft: Draft,
}

impl Case<'_> {
    fn tool(&mut self, title: &str, tool: &str, args: Value) -> ApiResult<Value> {
        if (self.cancel)() {
            return Err(ApiError::Conflict("the investigation was stopped".into()));
        }
        let out = tools::call(self.ctx, self.business_id, tool, &args, usize::MAX)?;
        let summary = match (&out["row_count"], &out["rows"]) {
            (Value::Number(n), _) => {
                let n = n.as_i64().unwrap_or(0);
                crate::dates::counted(n, "row", "rows")
            }
            _ => "Read".to_string(),
        };
        self.draft.grounding.absorb("", &out);
        self.draft.steps.push(DraftStep {
            kind: StepKind::Tool,
            title: title.into(),
            detail: None,
            tool: Some(tool.into()),
            args: Some(args),
            result_summary: Some(summary),
        });
        Ok(out)
    }

    /// Rows of an approved view, oldest first where `order` is a date.
    fn rows(
        &mut self,
        title: &str,
        view: &str,
        filters: Vec<Value>,
        order: Option<&str>,
    ) -> ApiResult<Vec<Value>> {
        let mut args = json!({ "view": view, "filters": filters });
        if let Some(o) = order {
            args["order_by"] = json!(o);
        }
        let mut out = self.tool(title, "query_view", args)?;
        match out["rows"].take() {
            Value::Array(rows) => Ok(rows),
            _ => Ok(Vec::new()),
        }
    }

    fn check(&mut self, title: &str, detail: String) {
        self.draft.steps.push(DraftStep {
            kind: StepKind::Check,
            title: title.into(),
            detail: Some(detail),
            tool: None,
            args: None,
            result_summary: None,
        });
    }

    fn money(&mut self, minor: i64) -> String {
        self.draft.grounding.money(minor);
        Money::new(minor, self.draft.currency.clone()).to_string()
    }

    fn date(&mut self, d: Date) -> String {
        self.draft.grounding.date(d);
        if d.year() == self.as_of.year() {
            d.strftime("%b %-d").to_string()
        } else {
            d.strftime("%b %-d, %Y").to_string()
        }
    }

    fn count(&mut self, n: usize, one: &str, many: &str) -> String {
        self.draft.grounding.number(&n.to_string());
        format!("{n} {}", if n == 1 { one } else { many })
    }

    fn percent(&mut self, ppm: i64) -> String {
        self.draft.grounding.ppm(ppm);
        let hundredths = (ppm.abs() + 50) / 100;
        format!("{}.{:02}%", hundredths / 100, hundredths % 100)
    }

    /// Millionths of a major unit, to four places.
    fn unit_price(&mut self, micro: i64) -> String {
        let t = (micro.abs() + 50) / 100;
        let plain = format!("{}.{:04}", t / 10_000, t % 10_000);
        self.draft.grounding.number(&plain);
        match self.draft.currency.as_str() {
            "USD" => format!("${plain}"),
            c => format!("{plain} {c}"),
        }
    }

    fn quantity(&mut self, micro: i64) -> String {
        let (whole, frac) = (micro / 1_000_000, (micro % 1_000_000).unsigned_abs());
        let mut s = format!("{whole}.{frac:06}");
        s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
        self.draft.grounding.number(&s);
        s
    }

    fn ident(&mut self, text_value: &str) -> String {
        let clean = tools::clean(text_value, 60);
        self.draft.grounding.identifier(&clean);
        clean
    }

    fn find(
        &mut self,
        statement: String,
        amount: Option<i64>,
        confidence: Confidence,
        cites: Vec<Cite>,
    ) {
        self.draft.findings.push(DraftFinding { statement, amount, confidence, cites });
    }

    /// The figure the answer is about goes first; the screen shows it large.
    fn lead(&mut self, statement: String, amount: i64, confidence: Confidence, cites: Vec<Cite>) {
        self.draft
            .findings
            .insert(0, DraftFinding { statement, amount: Some(amount), confidence, cites });
    }

    fn alternative(&mut self, explanation: &str, why: String) {
        self.draft.alternatives.push(Alternative { explanation: explanation.into(), why });
    }

    fn missing(&mut self, what: impl Into<String>) {
        let what = what.into();
        if !self.draft.missing.contains(&what) {
            self.draft.missing.push(what);
        }
    }

    fn unsure(&mut self, what: impl Into<String>) {
        self.draft.uncertainty.push(what.into());
    }

    fn propose(&mut self, label: &str, description: String, op: &str, mut args: Value) {
        args["business_id"] = json!(self.business_id);
        self.draft.proposed =
            Some(ProposedAction { label: label.into(), description, op: op.into(), args });
    }

    /// The open exception about a record, if the queue has one.
    fn exception_for(&mut self, kind: &str, id: i64) -> ApiResult<Option<i64>> {
        let rows = self.rows(
            "Check the review queue",
            "v_exceptions",
            vec![
                f("subject_kind", "eq", json!(kind)),
                f("subject_id", "eq", json!(id)),
                f("status", "eq", json!("open")),
            ],
            None,
        )?;
        Ok(rows.first().map(|r| int(r, "id")))
    }

    fn context_id(&self, kind: RefKind) -> Option<i64> {
        self.context.filter(|c| c.kind == kind).map(|c| c.id)
    }

    /// A date or range named in the question.
    fn asked_dates(&self) -> Option<(Date, Date)> {
        let q = self.question.to_lowercase();
        let as_of = self.as_of;
        let back = |n: i64| add_days(as_of, -n).ok();
        let range = |a: Option<Date>, b: Option<Date>| Some((a?, b?));
        if q.contains("yesterday") {
            return range(back(1), back(1));
        }
        if q.contains("today") {
            return Some((as_of, as_of));
        }
        if q.contains("last week") {
            let start = add_days(week_start(as_of), -7).ok()?;
            return range(Some(start), add_days(start, 6).ok());
        }
        if q.contains("this week") {
            return Some((week_start(as_of), as_of));
        }
        if q.contains("last month") {
            let end = add_days(as_of.first_of_month(), -1).ok()?;
            return Some((end.first_of_month(), end));
        }
        if q.contains("this month") {
            return Some((as_of.first_of_month(), as_of));
        }
        let words: Vec<&str> = q
            .split(|c: char| !(c.is_alphanumeric() || c == '-'))
            .filter(|w| !w.is_empty())
            .collect();
        for (i, w) in words.iter().enumerate() {
            if let Ok(d) = w.parse::<Date>() {
                return Some((d, d));
            }
            const MONTHS: [&str; 12] = [
                "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
            ];
            let Some(m) = MONTHS.iter().position(|m| w.len() >= 3 && w.starts_with(m)) else {
                continue;
            };
            let day_at = |j: Option<usize>| {
                j.and_then(|j| words.get(j)).and_then(|x| {
                    x.trim_end_matches(|c: char| c.is_alphabetic()).parse::<i8>().ok()
                })
            };
            if let Some(dd) = day_at(Some(i + 1)).or_else(|| day_at(i.checked_sub(1))) {
                let month = i8::try_from(m + 1).ok()?;
                let mut d = Date::new(as_of.year(), month, dd).ok()?;
                if d > as_of {
                    d = Date::new(as_of.year() - 1, month, dd).ok()?;
                }
                return Some((d, d));
            }
        }
        None
    }
}

// --- Planning ----------------------------------------------------------------------------

/// Investigate with rules only. `cancel` is polled between tool calls.
pub fn investigate(
    ctx: &Ctx,
    request: &InvestigationStartReq,
    cancel: &dyn Fn() -> bool,
) -> ApiResult<Draft> {
    let business_id = request.business_id;
    let (currency, as_of) = ctx.db.read(|c| {
        Ok((
            crate::business::get(c, business_id)?.currency,
            crate::business::as_of(c, business_id)?,
        ))
    })?;
    let names = ctx.db.read(|c| plan::Names::load(c, business_id))?;
    let read = plan::read(&request.question, &names);
    let mut case = Case {
        ctx,
        business_id,
        as_of,
        bank_through: None,
        question: request.question.clone(),
        context: request.context,
        read,
        names,
        cancel,
        draft: Draft {
            intent: Intent::Overview,
            currency,
            steps: Vec::new(),
            findings: Vec::new(),
            headline: String::new(),
            next_step: String::new(),
            alternatives: Vec::new(),
            uncertainty: Vec::new(),
            missing: Vec::new(),
            proposed: None,
            grounding: Grounding::default(),
        },
    };
    case.draft.grounding.date(as_of);

    // "What happened here" is about the review item itself.
    let item = case.context_id(RefKind::Exception).filter(|_| {
        matches!(plan::choose(&case.read, None), Intent::Overview | Intent::NotUnderstood)
    });
    // A review item stands for the record it is about.
    if let Some(id) = case.context_id(RefKind::Exception) {
        let rows = case.rows(
            "Open the review item",
            "v_exceptions",
            vec![f("id", "eq", json!(id))],
            None,
        )?;
        if let Some(r) = rows.first() {
            let kind: Option<RefKind> = serde_json::from_value(r["subject_kind"].clone()).ok();
            case.context = kind.map(|kind| RecordRef { kind, id: int(r, "subject_id") });
        }
    }

    let asks_paid = request.question.to_lowercase().contains("paid");
    let intent = match case.context {
        _ if item.is_some() => Intent::OnRecord,
        Some(r) if r.kind == RefKind::VendorBill && asks_paid => Intent::OnRecord,
        context => plan::choose(&case.read, context.map(|c| c.kind)),
    };
    case.draft.intent = intent;
    let today = case.date(as_of);
    case.draft.steps.insert(
        0,
        DraftStep {
            kind: StepKind::Plan,
            title: intent.title().into(),
            detail: Some(format!("Using records up to {today}.")),
            tool: None,
            args: None,
            result_summary: None,
        },
    );

    let latest = tools::call(
        ctx,
        business_id,
        "query_view",
        &json!({ "view": "v_bank_transactions", "columns": ["posted_on"], "order_by": "posted_on", "descending": true, "limit": 1 }),
        1,
    )?;
    case.bank_through = latest["rows"].get(0).and_then(|r| day(r, "posted_on"));
    match case.bank_through {
        Some(d) if days_between(d, as_of) > 3 => {
            let d = case.date(d);
            case.unsure(format!("Bank records end on {d}. Anything after that is unknown."));
        }
        None => case.missing("A bank statement export"),
        _ => {}
    }

    if let Some(id) = item {
        records::review_item(&mut case, id)?;
    } else {
        follow(&mut case, intent)?;
    }

    let summary = format!(
        "{} and {}",
        case.count(case.draft.findings.len(), "finding", "findings"),
        case.count(case.draft.alternatives.len(), "other explanation", "other explanations"),
    );
    case.draft.steps.push(DraftStep {
        kind: StepKind::Conclusion,
        title: "Weighed the evidence".into(),
        detail: Some(summary),
        tool: None,
        args: None,
        result_summary: None,
    });
    Ok(case.draft)
}

/// What a trail of sales is narrowed to.
#[derive(Debug, Clone, Copy)]
enum Focus {
    Days,
    Sale(i64),
    Payout(i64),
}

/// Run one line of inquiry, about the open record alone when there is one.
fn follow(case: &mut Case<'_>, intent: Intent) -> ApiResult<()> {
    let record = case.context;
    let kind = record.map(|r| r.kind);
    let id = record.map_or(0, |r| r.id);
    match (intent, kind) {
        (Intent::WhichInvoices, Some(RefKind::Invoice | RefKind::Customer)) => {
            records::invoice_transfers(
                case,
                record.unwrap_or(RecordRef { kind: RefKind::Invoice, id }),
            )
        }
        (Intent::WhichInvoices, Some(RefKind::BankTransaction)) => {
            if open_deposit(case, id)? {
                which_invoices(case)
            } else {
                records::deposit(case, id)
            }
        }
        (Intent::DepositShortfall | Intent::WhereIsMoney, Some(RefKind::BankTransaction)) => {
            match records::payout_of(case, id)? {
                Some(payout) => sales_trail(case, false, Focus::Payout(payout)),
                None => records::deposit(case, id),
            }
        }
        (Intent::DepositShortfall | Intent::WhereIsMoney, Some(RefKind::Payout)) => {
            sales_trail(case, false, Focus::Payout(id))
        }
        (Intent::DepositShortfall | Intent::WhereIsMoney, Some(RefKind::Sale)) => {
            sales_trail(case, false, Focus::Sale(id))
        }
        (Intent::OnRecord, _) => records::bill(case, id),
        (Intent::SubscriptionsUp, Some(RefKind::RecurringSeries)) => records::series(case, id),
        (Intent::DepositShortfall, _) => sales_trail(case, true, Focus::Days),
        (Intent::WhereIsMoney, _) => sales_trail(case, false, Focus::Days),
        (Intent::WhichInvoices, _) => which_invoices(case),
        (Intent::FeeChange, _) => fee_change(case),
        (Intent::BillsAhead, _) => bills_ahead(case),
        (Intent::SupplierPrices, _) => supplier_prices(case),
        (Intent::ChargebackDocs, _) => chargeback_docs(case),
        (Intent::SubscriptionsUp, _) => subscriptions_up(case),
        (Intent::PayoutMissing, _) => payouts_missing(case),
        (Intent::CanPay, _) => ask::can_pay(case),
        (Intent::WhatIf, _) => ask::what_if(case),
        (Intent::ChaseFirst, _) => ask::chase_first(case),
        (Intent::DoubledBills, _) => ask::doubled_bills(case),
        (Intent::CashWhy, _) => ask::cash_why(case),
        (Intent::Spent, _) => totals::spent(case),
        (Intent::CashLeft, _) => totals::cash_left(case),
        (Intent::Stock, _) => totals::stock(case),
        (Intent::Overview, _) => overview(case),
        (Intent::NotUnderstood, _) => not_understood(case),
    }
}

/// A recent deposit that could still be paying an invoice.
fn open_deposit(case: &Case<'_>, id: i64) -> ApiResult<bool> {
    let since = iso(add_days(case.as_of, -120)?);
    if records::payout_of(case, id)?.is_some() {
        return Ok(false);
    }
    case.ctx.db.read(|c| {
        Ok(c.query_row(
            "SELECT EXISTS (SELECT 1 FROM v_deposit_status
                 WHERE business_id = ?1 AND id = ?2 AND state != 'confirmed' AND posted_on >= ?3)",
            rusqlite::params![case.business_id, id, since],
            |r| r.get(0),
        )?)
    })
}

// --- Payouts and deposits ----------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Landing {
    /// A confirmed match.
    Deposited,
    /// A deposit of the same amount that nobody has confirmed.
    Probably,
    InTransit,
    Late,
    Missing,
    /// The bank records stop before the payout was due.
    Unseen,
    Failed,
}

struct Payout {
    row: Value,
    landing: Landing,
    deposit: Option<Value>,
}

impl Payout {
    fn name(&self) -> String {
        format!("{} payout", text(&self.row, "processor_name"))
    }

    fn cite(&self, today: Date) -> Cite {
        Cite {
            kind: RefKind::Payout,
            id: int(&self.row, "id"),
            source_row_id: opt(&self.row, "source_row_id"),
            label: format!(
                "{}, {}",
                self.name(),
                crate::dates::short_iso(text(&self.row, "arrival_on"), today)
            ),
        }
    }
}

fn deposit_cite(d: &Value) -> Cite {
    Cite {
        kind: RefKind::BankTransaction,
        id: int(d, "id"),
        source_row_id: opt(d, "source_row_id"),
        label: format!("Bank: {}", tools::clean(text(d, "description_raw"), 60)),
    }
}

/// Every payout with its state as of today and the deposit that carries it, if any.
fn payouts(case: &mut Case<'_>) -> ApiResult<Vec<Payout>> {
    let rows = case.rows("Read processor payouts", "v_payouts", vec![], Some("arrival_on"))?;
    let deposits = case.rows(
        "Read deposits",
        "v_bank_transactions",
        vec![f("amount_minor", "gt", json!(0))],
        Some("posted_on"),
    )?;
    let groups = case.rows(
        "Read confirmed matches",
        "v_match_groups",
        vec![
            f("kind", "eq", json!("payout_deposit")),
            f("status", "in", json!(["auto_confirmed", "approved"])),
        ],
        None,
    )?;
    let members = case.rows("Read match members", "v_match_members", vec![], None)?;
    let confirmed: HashSet<i64> = groups.iter().map(|g| int(g, "id")).collect();
    let mut by_group: BTreeMap<i64, (Vec<i64>, Vec<i64>)> = BTreeMap::new();
    for m in &members {
        let g = int(m, "match_group_id");
        if !confirmed.contains(&g) {
            continue;
        }
        let entry = by_group.entry(g).or_default();
        match text(m, "record_kind") {
            "payout" => entry.0.push(int(m, "record_id")),
            "bank_transaction" => entry.1.push(int(m, "record_id")),
            _ => {}
        }
    }
    let matched: HashMap<i64, i64> = by_group
        .values()
        .flat_map(|(p, b)| p.iter().filter_map(|p| b.first().map(|b| (*p, *b))))
        .collect();
    let mut used: HashSet<i64> = matched.values().copied().collect();
    let by_id: HashMap<i64, &Value> = deposits.iter().map(|d| (int(d, "id"), d)).collect();

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let id = int(&row, "id");
        let amount = int(&row, "amount_minor");
        let expected = day(&row, "arrival_on").or_else(|| day(&row, "created_on"));
        let (mut landing, mut deposit) = (Landing::InTransit, None);
        if let Some(bank) = matched.get(&id) {
            landing = Landing::Deposited;
            deposit = by_id.get(bank).map(|d| (*d).clone());
        } else if ["failed", "canceled", "cancelled"].contains(&text(&row, "status")) {
            landing = Landing::Failed;
        } else if let Some(expected) = expected {
            let best = deposits
                .iter()
                .filter(|d| int(d, "amount_minor") == amount && !used.contains(&int(d, "id")))
                .filter_map(|d| day(d, "posted_on").map(|on| (days_between(expected, on), d)))
                .filter(|(gap, _)| (-2..=7).contains(gap))
                .min_by_key(|(gap, _)| gap.abs());
            if let Some((_, d)) = best {
                used.insert(int(d, "id"));
                landing = Landing::Probably;
                deposit = Some(d.clone());
            } else if case.bank_through.is_none_or(|b| b < expected) {
                landing = if expected < case.as_of { Landing::Unseen } else { Landing::InTransit };
            } else {
                landing = match business_days_after(expected, case.as_of) {
                    0 => Landing::InTransit,
                    1 | 2 => Landing::Late,
                    _ => Landing::Missing,
                };
            }
        }
        out.push(Payout { row, landing, deposit });
    }
    Ok(out)
}

/// One finding that says where a payout stands.
fn payout_finding(case: &mut Case<'_>, p: &Payout, lead: &str) {
    let amount = int(&p.row, "amount_minor");
    let money = case.money(amount);
    let name = p.name();
    let sent =
        day(&p.row, "created_on").map(|d| format!(", sent {},", case.date(d))).unwrap_or_default();
    let due = day(&p.row, "arrival_on").map(|d| case.date(d));
    let due = due.unwrap_or_else(|| "an unknown date".into());
    let mut cites = vec![p.cite(case.as_of)];
    let (state, confidence) = match (p.landing, &p.deposit) {
        (Landing::Deposited | Landing::Probably, Some(d)) => {
            cites.push(deposit_cite(d));
            let on = day(d, "posted_on").map(|d| case.date(d)).unwrap_or_default();
            if p.landing == Landing::Deposited {
                (format!("arrived in {} on {on}", text(d, "account_name")), Confidence::High)
            } else {
                (
                    format!(
                        "matches a deposit of the same amount on {on} that you have not confirmed"
                    ),
                    Confidence::Medium,
                )
            }
        }
        (Landing::InTransit, _) => {
            (format!("is expected on {due} and is still on the way"), Confidence::High)
        }
        (Landing::Late, _) => {
            (format!("was expected on {due} and has not appeared yet"), Confidence::Medium)
        }
        (Landing::Missing, _) => {
            let through = case.bank_through.map(|d| case.date(d)).unwrap_or_default();
            (
                format!("was expected on {due} and is not in your bank records through {through}"),
                Confidence::High,
            )
        }
        (Landing::Failed, _) => {
            ("is marked failed or canceled by the processor".into(), Confidence::High)
        }
        _ => (
            format!("was expected on {due}, after your imported bank records end"),
            Confidence::Low,
        ),
    };
    case.find(format!("{lead}{name} of {money}{sent} {state}."), Some(amount), confidence, cites);
}

/// Possible reasons a payout is not in the bank, each with what would confirm it.
fn weigh_absent_payout(case: &mut Case<'_>, p: &Payout) -> ApiResult<()> {
    let processor = text(&p.row, "processor_name").to_string();
    let amount = int(&p.row, "amount_minor");
    let expected = day(&p.row, "arrival_on");
    case.alternative(
        "The processor is holding or delayed the transfer",
        format!(
            "Check the payout in your {processor} dashboard for a hold, review or bank rejection."
        ),
    );
    if case.bank_through.is_some_and(|b| expected.is_some_and(|e| days_between(e, b) < 5)) {
        let through = case.bank_through.map(|d| case.date(d)).unwrap_or_default();
        case.alternative(
            "It arrived after your last bank export",
            format!("The export ends on {through}. Import a newer one to rule this out."),
        );
    }
    case.alternative(
        "It went to a bank account that has not been imported",
        format!(
            "Compare the destination account shown by {processor} with the accounts you imported."
        ),
    );
    if let Some(e) = expected {
        let near = case.rows(
            "Look for deposits close to the payout amount",
            "v_bank_transactions",
            vec![
                f("amount_minor", "gt", json!(amount - amount / 50)),
                f("amount_minor", "lt", json!(amount + amount / 50)),
                f("posted_on", "gte", json!(iso(add_days(e, -2)?))),
            ],
            Some("posted_on"),
        )?;
        for d in near.iter().filter(|d| int(d, "amount_minor") != amount).take(2) {
            let got = case.money(int(d, "amount_minor"));
            let diff = case.money((int(d, "amount_minor") - amount).abs());
            let on = day(d, "posted_on").map(|d| case.date(d)).unwrap_or_default();
            case.alternative(
                "A deposit of a different amount is this payout",
                format!("{got} arrived on {on}, {diff} apart. Confirm only if the processor shows that figure."),
            );
        }
    }
    Ok(())
}

fn follow_up(case: &mut Case<'_>, p: &Payout) -> ApiResult<()> {
    let processor = text(&p.row, "processor_name").to_string();
    let id = text(&p.row, "external_id").to_string();
    let id = case.ident(&id);
    case.draft.next_step =
        format!("Ask {processor} to trace payout {id}, and import the newest bank export.");
    if let Some(exception) = case.exception_for("payout", int(&p.row, "id"))? {
        case.propose(
            "Note that you are following up",
            format!("Adds a note to the review item. Nothing is sent to {processor}."),
            "exception_note",
            json!({ "id": exception, "note": format!("Following up with {processor} about payout {id}.") }),
        );
    }
    Ok(())
}

fn payouts_missing(case: &mut Case<'_>) -> ApiResult<()> {
    let all = payouts(case)?;
    if all.is_empty() {
        case.missing("A payout export from your card processor");
        case.draft.headline = "No payouts have been imported, so none can be traced.".into();
        case.draft.next_step = "Import the payout export from your processor.".into();
        return Ok(());
    }
    let wanted = case.context_id(RefKind::Payout);
    let recent = add_days(case.as_of, -45)?;
    let open: Vec<&Payout> = all
        .iter()
        .filter(|p| match wanted {
            Some(id) => int(&p.row, "id") == id,
            None => {
                matches!(
                    p.landing,
                    Landing::Late | Landing::Missing | Landing::Unseen | Landing::Failed
                ) && day(&p.row, "arrival_on").is_none_or(|d| d >= recent)
            }
        })
        .collect();
    if open.is_empty() {
        let n = case.count(all.len(), "payout", "payouts");
        case.draft.headline = format!(
            "None of your {n} is overdue: each one due has a deposit or is still on the way."
        );
        case.draft.next_step = "No action is needed.".into();
        return Ok(());
    }
    let mut total = 0;
    for p in open.iter().take(6) {
        payout_finding(case, p, "");
        total += int(&p.row, "amount_minor");
    }
    let worst = open
        .iter()
        .find(|p| matches!(p.landing, Landing::Missing | Landing::Late))
        .unwrap_or(&open[0]);
    if matches!(worst.landing, Landing::Missing | Landing::Late | Landing::Unseen) {
        weigh_absent_payout(case, worst)?;
        follow_up(case, worst)?;
    } else {
        case.draft.next_step =
            "No action is needed beyond checking again after the expected date.".into();
    }
    let n = case.count(open.len(), "payout", "payouts");
    let total = case.money(total);
    case.draft.headline = if wanted.is_some() {
        case.draft.findings[0].statement.clone()
    } else {
        format!(
            "{n} {} {total} should have arrived and cannot be seen in the bank.",
            if open.len() == 1 { "of" } else { "totaling" }
        )
    };
    Ok(())
}

// --- Sales to bank -----------------------------------------------------------------------

/// The dates to trace: from the record being looked at, the question, or a sensible default.
fn trail_dates(case: &mut Case<'_>, shortfall: bool) -> ApiResult<(Date, Date)> {
    if let Some(id) = case.context_id(RefKind::Sale) {
        let rows = case.rows("Open the sale", "v_sales", vec![f("id", "eq", json!(id))], None)?;
        if let Some(d) = rows.first().and_then(|r| day(r, "sold_date")) {
            return Ok((d, d));
        }
    }
    let payout = match (case.context_id(RefKind::Payout), case.context_id(RefKind::BankTransaction))
    {
        (Some(id), _) => Some(id),
        (None, Some(bank)) => payouts(case)?
            .iter()
            .find(|p| p.deposit.as_ref().is_some_and(|d| int(d, "id") == bank))
            .map(|p| int(&p.row, "id")),
        _ => None,
    };
    if let Some(id) = payout {
        let rows =
            case.rows("Open the payout", "v_payouts", vec![f("id", "eq", json!(id))], None)?;
        if let Some(ext) = rows.first().map(|r| text(r, "external_id").to_string()) {
            let sales = case.rows(
                "Find the sales in the payout",
                "v_sales",
                vec![f("payout_external_id", "eq", json!(ext))],
                Some("sold_date"),
            )?;
            if let (Some(a), Some(b)) = (
                sales.first().and_then(|r| day(r, "sold_date")),
                sales.last().and_then(|r| day(r, "sold_date")),
            ) {
                return Ok((a, b));
            }
        }
    }
    if let Some(range) = case.asked_dates() {
        return Ok(range);
    }
    let yesterday = add_days(case.as_of, -1)?;
    Ok(if shortfall { (yesterday, yesterday) } else { (add_days(case.as_of, -7)?, yesterday) })
}

fn sales_trail(case: &mut Case<'_>, shortfall: bool, focus: Focus) -> ApiResult<()> {
    let (mut start, end) = trail_dates(case, shortfall)?;
    let (filters, when) = match focus {
        Focus::Days => (
            vec![f("sold_date", "gte", json!(iso(start))), f("sold_date", "lte", json!(iso(end)))],
            if start == end {
                format!("on {}", case.date(start))
            } else {
                format!("from {} to {}", case.date(start), case.date(end))
            },
        ),
        Focus::Sale(id) => (vec![f("id", "eq", json!(id))], "in this sale".to_string()),
        Focus::Payout(id) => {
            let payout =
                case.rows("Read this payout", "v_payouts", vec![f("id", "eq", json!(id))], None)?;
            let external = payout.first().map_or("", |p| text(p, "external_id")).to_string();
            (vec![f("payout_external_id", "eq", json!(external))], "in this payout".to_string())
        }
    };
    let mut sales = case.rows("Read sales", "v_sales", filters, Some("sold_date"))?;
    if !matches!(focus, Focus::Days) {
        start = sales.iter().filter_map(|s| day(s, "sold_date")).min().unwrap_or(start);
    }
    sales.retain(|s| {
        !["void", "voided", "canceled", "cancelled", "failed"].contains(&text(s, "status"))
    });
    if sales.is_empty() {
        case.missing(format!(
            "Sales {when}: import the sales export from your processor or register"
        ));
        case.draft.headline =
            format!("No sales {when} have been imported, so there is nothing to trace.");
        case.draft.next_step =
            "Import the sales export that covers those dates and ask again.".into();
        return Ok(());
    }
    // Named by what and when, not by the processor's identifier.
    let (currency, today) = (case.draft.currency.clone(), case.as_of);
    let cite_sale = |s: &Value| {
        let total = Money::new(int(s, "total_minor"), currency.clone());
        let on = day(s, "sold_date");
        Cite {
            kind: RefKind::Sale,
            id: int(s, "id"),
            source_row_id: opt(s, "source_row_id"),
            label: match on {
                Some(d) => format!("Sale of {total} on {}", crate::dates::short(d, today)),
                None => format!("Sale of {total}"),
            },
        }
    };
    let sum = |list: &[&Value], key: &str| list.iter().map(|s| int(s, key)).sum::<i64>();
    let all: Vec<&Value> = sales.iter().collect();
    let total = sum(&all, "total_minor");
    let n = case.count(all.len(), "sale", "sales");
    let verb = if all.len() == 1 { "totals" } else { "total" };
    let (total_text, tax, tips) =
        (case.money(total), sum(&all, "tax_minor"), sum(&all, "tip_minor"));
    let (tax, tips) = (case.money(tax), case.money(tips));
    let subject = if matches!(focus, Focus::Sale(_)) {
        "This sale".to_string()
    } else {
        format!("{n} {when}")
    };
    case.find(
        format!("{subject} {verb} {total_text}, including {tax} tax and {tips} tips."),
        Some(total),
        Confidence::High,
        all.iter().take(8).map(|s| cite_sale(s)).collect(),
    );

    let (cash, card): (Vec<&Value>, Vec<&Value>) = all.iter().partition(|s| {
        matches!(text(s, "tender").to_lowercase().as_str(), "cash" | "check" | "cheque")
    });
    let cash_total = sum(&cash, "total_minor");
    if cash_total != 0 {
        let m = case.money(cash_total);
        case.find(
            format!(
                "{m} was taken in cash or by check, so no processor will send it to your bank."
            ),
            Some(cash_total),
            Confidence::High,
            cash.iter().take(8).map(|s| cite_sale(s)).collect(),
        );
    }

    let fees = case.rows(
        "Read the fees on those sales",
        "v_processor_fees",
        vec![f("sale_id", "not_null", Value::Null), f("charged_on", "gte", json!(iso(start)))],
        None,
    )?;
    let ids: HashSet<i64> = card.iter().map(|s| int(s, "id")).collect();
    let mut fee_of: HashMap<i64, i64> = HashMap::new();
    let mut fee_cites = Vec::new();
    for fee in &fees {
        if let Some(sale) = opt(fee, "sale_id").filter(|s| ids.contains(s)) {
            *fee_of.entry(sale).or_default() += int(fee, "amount_minor");
            if fee_cites.len() < 8 {
                fee_cites.push(Cite {
                    kind: RefKind::ProcessorFee,
                    id: int(fee, "id"),
                    source_row_id: opt(fee, "source_row_id"),
                    label: tools::clean(text(fee, "original_name"), 60),
                });
            }
        }
    }

    let found = payouts(case)?;
    let by_external: HashMap<&str, &Payout> =
        found.iter().map(|p| (text(&p.row, "external_id"), p)).collect();
    // What these card sales became: arrived, on the way, absent, not yet sent.
    let (mut arrived, mut on_way, mut absent, mut unsent, mut fees_total) = (0, 0, 0, 0, 0);
    let mut used: BTreeMap<&str, i64> = BTreeMap::new();
    let mut unsent_sales = Vec::new();
    for s in &card {
        let net = int(s, "total_minor") - fee_of.get(&int(s, "id")).copied().unwrap_or(0);
        match by_external.get(text(s, "payout_external_id")) {
            Some(p) => {
                fees_total += int(s, "total_minor") - net;
                *used.entry(text(&p.row, "external_id")).or_default() += net;
                match p.landing {
                    Landing::Deposited | Landing::Probably => arrived += net,
                    Landing::InTransit | Landing::Unseen => on_way += net,
                    Landing::Late | Landing::Missing | Landing::Failed => absent += net,
                }
            }
            None => {
                unsent += int(s, "total_minor");
                unsent_sales.push(*s);
            }
        }
    }
    if fees_total != 0 {
        let m = case.money(fees_total);
        case.find(
            format!("{m} of processor fees was withheld from these sales before payout."),
            Some(fees_total),
            Confidence::High,
            fee_cites,
        );
    } else if !card.is_empty() && !used.is_empty() {
        case.unsure("The processor export does not list a fee for each of these sales, so fees are not separated out.");
    }

    let payout_ids: Vec<i64> =
        used.keys().filter_map(|k| by_external.get(k)).map(|p| int(&p.row, "id")).collect();
    let (mut components, mut refunds) = (Vec::new(), Vec::new());
    if !payout_ids.is_empty() {
        components = case.rows(
            "Break the payouts into their parts",
            "v_payout_components",
            vec![f("payout_id", "in", json!(payout_ids))],
            None,
        )?;
        refunds = case.rows(
            "Look for refunds taken out of those payouts",
            "v_refunds",
            vec![f("payout_id", "in", json!(payout_ids))],
            Some("refunded_date"),
        )?;
    }

    for (external, share) in used.iter().take(6) {
        let Some(p) = by_external.get(external) else { continue };
        payout_finding(case, p, "");
        let share_text = case.money(*share);
        let amount = int(&p.row, "amount_minor");
        if amount != *share {
            let other = case.money(amount - *share);
            case.find(
                format!("Of that {} payout, {share_text} comes from these sales; the other {other} is from other days or adjustments.", text(&p.row, "processor_name")),
                Some(*share),
                Confidence::High,
                vec![p.cite(case.as_of)],
            );
        }
        let parts: i64 = components
            .iter()
            .filter(|c| int(c, "payout_id") == int(&p.row, "id"))
            .map(|c| int(c, "amount_minor"))
            .sum();
        if parts != 0 && parts != amount {
            let gap = case.money((amount - parts).abs());
            case.unsure(format!("The listed parts of one payout differ from its amount by {gap}."));
        }
    }

    let mut netted = 0;
    for r in refunds.iter().take(4) {
        let amount = int(r, "amount_minor");
        netted += amount;
        let m = case.money(amount);
        let on = day(r, "refunded_date").map(|d| case.date(d)).unwrap_or_default();
        let mut cites = vec![Cite {
            kind: RefKind::Refund,
            id: int(r, "id"),
            source_row_id: opt(r, "source_row_id"),
            label: format!("Refund {}", text(r, "external_id")),
        }];
        let mut original = String::new();
        if let Some(sale) = opt(r, "sale_id") {
            let rows = case.rows(
                "Find the refunded sale",
                "v_sales",
                vec![f("id", "eq", json!(sale))],
                None,
            )?;
            if let Some(s) = rows.first() {
                if let Some(d) = day(s, "sold_date") {
                    original = format!(" for a sale made {}", case.date(d));
                }
                cites.push(cite_sale(s));
            }
        }
        case.find(
            format!("A refund of {m} on {on}{original} was taken out of one of these payouts."),
            Some(amount),
            Confidence::High,
            cites,
        );
    }
    let disputed: i64 = components
        .iter()
        .filter(|c| text(c, "kind") == "chargeback")
        .map(|c| int(c, "amount_minor"))
        .sum();
    if disputed != 0 {
        let m = case.money(disputed.abs());
        case.find(
            format!("A dispute took {m} out of one of these payouts."),
            Some(disputed.abs()),
            Confidence::High,
            Vec::new(),
        );
    }

    if unsent != 0 {
        let n = case.count(unsent_sales.len(), "card sale", "card sales");
        let m = case.money(unsent);
        case.find(
            format!("{n} worth {m} is not in any imported payout yet."),
            Some(unsent),
            Confidence::Medium,
            unsent_sales.iter().take(8).map(|s| cite_sale(s)).collect(),
        );
        case.alternative(
            "The processor has not sent these sales yet",
            "Card sales are usually paid out a business day or more later, and late sales join the next batch.".into(),
        );
        if found.is_empty() {
            case.missing("A payout export from your card processor");
        }
    }

    let mut parts = Vec::new();
    for (amount, label) in [
        (arrived, "has reached the bank"),
        (on_way, "is still on the way"),
        (absent, "was due and has not appeared"),
        (unsent, "has not been paid out yet"),
        (fees_total, "went to fees"),
        (cash_total, "stayed as cash or checks"),
    ] {
        if amount != 0 {
            let m = case.money(amount);
            parts.push(format!("{m} {label}"));
        }
    }
    let total_text = case.money(total);
    case.draft.headline = format!("Of {total_text} sold {when}, {}.", join_list(&parts));
    if netted != 0 {
        let m = case.money(netted);
        case.draft
            .headline
            .push_str(&format!(" The deposits were also reduced by {m} of refunds."));
    }

    let problem = used
        .keys()
        .filter_map(|k| by_external.get(k))
        .find(|p| matches!(p.landing, Landing::Late | Landing::Missing));
    if let Some(p) = problem {
        weigh_absent_payout(case, p)?;
        follow_up(case, p)?;
    } else if unsent != 0 || on_way != 0 {
        case.draft.next_step =
            "Wait for the next payout, then import the newest processor and bank exports.".into();
    } else {
        case.draft.next_step =
            "Nothing looks wrong. The gap is explained by the lines above.".into();
        if netted == 0 && cash_total == 0 && fees_total == 0 && arrived == total {
            case.draft.next_step = "All of it arrived.".into();
        }
    }
    if shortfall && start == end {
        case.alternative(
            "You are comparing one day of sales with a deposit that covers other days",
            "Processors batch by their own cut-off time, so a deposit rarely equals one day of sales.".into(),
        );
    }
    Ok(())
}

// --- Invoices ----------------------------------------------------------------------------

/// How strongly a bank payer name points at a customer: shared words, plus initials.
fn name_score(payer: &str, customer: &str) -> i64 {
    let p = name_words(payer);
    let c = name_words(customer);
    let shared = p.iter().filter(|w| w.len() > 2 && c.contains(w)).count() as i64;
    let initial = p
        .first()
        .filter(|w| w.len() == 1)
        .is_some_and(|w| c.first().is_some_and(|x| x.starts_with(w.as_str())));
    shared * 2 + i64::from(initial && shared > 0)
}

/// Sets of one to four of a customer's open invoices that add up to exactly `target`.
fn exact_sets(open: &[&Value], target: i64) -> Vec<Vec<usize>> {
    fn walk(
        open: &[&Value],
        from: usize,
        left: i64,
        picked: &mut Vec<usize>,
        out: &mut Vec<Vec<usize>>,
    ) {
        for i in from..open.len() {
            let amount = int(open[i], "open_minor");
            if amount > left || out.len() >= 5 {
                continue;
            }
            picked.push(i);
            if amount == left {
                out.push(picked.clone());
            } else if picked.len() < 4 {
                walk(open, i + 1, left - amount, picked, out);
            }
            picked.pop();
        }
    }
    let mut out = Vec::new();
    walk(&open[..open.len().min(24)], 0, target, &mut Vec::new(), &mut out);
    out
}

fn invoice_cite(i: &Value) -> Cite {
    Cite {
        kind: RefKind::Invoice,
        id: int(i, "id"),
        source_row_id: opt(i, "source_row_id"),
        label: format!("{} {}", text(i, "number"), text(i, "customer_name")),
    }
}

fn which_invoices(case: &mut Case<'_>) -> ApiResult<()> {
    let deposits = case.rows(
        "Read deposits",
        "v_bank_transactions",
        vec![
            f("amount_minor", "gt", json!(0)),
            f("posted_on", "gte", json!(iso(add_days(case.as_of, -120)?))),
        ],
        Some("posted_on"),
    )?;
    let invoices = case.rows(
        "Read unpaid invoices",
        "v_invoices",
        vec![f("open_minor", "gt", json!(0))],
        Some("issued_on"),
    )?;
    if invoices.is_empty() {
        case.missing("A customer invoice list with unpaid invoices");
        case.draft.headline = "There are no unpaid invoices to match against.".into();
        case.draft.next_step = "Import your customer invoice list.".into();
        return Ok(());
    }
    let processors: Vec<String> = case
        .rows("Read payout amounts", "v_payouts", vec![], None)?
        .iter()
        .flat_map(|p| name_words(text(p, "processor_name")))
        .collect();
    let from_processor =
        |d: &Value| name_words(text(d, "description_raw")).iter().any(|w| processors.contains(w));

    let q = case.question.to_lowercase();
    let wanted = case.context_id(RefKind::BankTransaction);
    let target = deposits.iter().rev().find(|d| match wanted {
        Some(id) => int(d, "id") == id,
        None => {
            let amount =
                Money::new(int(d, "amount_minor"), case.draft.currency.clone()).format_plain();
            q.contains(&amount) || q.contains(&amount.replace(',', ""))
        }
    });
    let target = match target {
        Some(d) => Some(d),
        // Otherwise the newest transfer whose amount or payer fits something unpaid.
        None => deposits
            .iter()
            .rev()
            .filter(|d| {
                !from_processor(d)
                    && !text(d, "description_raw").to_lowercase().contains("transfer from")
            })
            .find(|d| {
                invoices.iter().any(|i| {
                    int(i, "open_minor") == int(d, "amount_minor")
                        || name_score(text(d, "counterparty_norm"), text(i, "customer_name")) > 0
                        || name_score(text(d, "description_raw"), text(i, "customer_name")) > 0
                })
            }),
    };
    let Some(deposit) = target else {
        case.draft.headline = "No recent transfer looks like a customer payment.".into();
        case.draft.next_step = "Open the deposit you mean and ask from there.".into();
        return Ok(());
    };
    let amount = int(deposit, "amount_minor");
    let posted = day(deposit, "posted_on").unwrap_or(case.as_of);
    let payer = tools::clean(text(deposit, "description_raw"), 60);
    let money = case.money(amount);
    let on = case.date(posted);
    case.find(
        format!("{money} arrived on {on} with the bank text \"{payer}\"."),
        Some(amount),
        Confidence::High,
        vec![deposit_cite(deposit)],
    );

    let mut by_customer: BTreeMap<i64, Vec<&Value>> = BTreeMap::new();
    for i in &invoices {
        let status = text(i, "status");
        if status != "void"
            && status != "disputed"
            && day(i, "issued_on").is_none_or(|d| d <= posted)
        {
            by_customer.entry(int(i, "customer_id")).or_default().push(i);
        }
    }
    // (name score, fewer invoices first) then the invoices themselves.
    let mut candidates: Vec<(i64, Vec<&Value>)> = Vec::new();
    for open in by_customer.values() {
        let score = name_score(&payer, text(open[0], "customer_name"));
        for set in exact_sets(open, amount) {
            candidates.push((score, set.iter().map(|&i| open[i]).collect()));
        }
    }
    candidates.sort_by_key(|(score, set)| (-score, set.len()));
    case.check(
        "Compare amounts and names",
        format!(
            "Checked every unpaid invoice of {} customers for sets that add up exactly.",
            by_customer.len()
        ),
    );

    if candidates.is_empty() {
        let near: Vec<&Value> = by_customer
            .values()
            .filter(|open| name_score(&payer, text(open[0], "customer_name")) > 0)
            .flatten()
            .copied()
            .collect();
        for i in near.iter().take(4) {
            let (open, number) = (int(i, "open_minor"), case.ident(text(i, "number")));
            let m = case.money(open);
            case.find(
                format!(
                    "{number} for {} has {m} unpaid, which does not equal this transfer.",
                    tools::clean(text(i, "customer_name"), 60)
                ),
                Some(open),
                Confidence::Low,
                vec![invoice_cite(i)],
            );
        }
        case.alternative(
            "It is a part payment",
            "A customer may be paying off part of one invoice or a running balance.".into(),
        );
        case.alternative(
            "It is not a customer payment",
            "Owner deposits, loans, refunds from suppliers and transfers also arrive this way."
                .into(),
        );
        case.draft.headline = format!("No unpaid invoices add up to {money}.");
        case.draft.next_step =
            "Ask the sender what the transfer covers before recording it against an invoice."
                .into();
        return Ok(());
    }

    let best = candidates[0].0;
    // Decided only if it is the sole exact fit, or the sole fit whose name matches at all. A
    // better-looking name among several (an initial, say) is not enough.
    let unique =
        candidates.len() == 1 || (best >= 2 && candidates.iter().skip(1).all(|c| c.0 == 0));
    let shown: Vec<(i64, Vec<&Value>)> = candidates.iter().take(4).cloned().collect();
    for (rank, (score, set)) in shown.iter().enumerate() {
        let numbers: Vec<String> = set
            .iter()
            .map(|i| {
                let part = int(i, "open_minor");
                let n = case.ident(text(i, "number"));
                format!("{n} ({})", case.money(part))
            })
            .collect();
        let customer = tools::clean(text(set[0], "customer_name"), 60);
        let verb = if set.len() == 1 { "equals" } else { "add up to" };
        let confidence = if rank == 0 && unique && *score >= 2 {
            Confidence::High
        } else if rank == 0 && unique {
            Confidence::Medium
        } else {
            Confidence::Low
        };
        let why =
            if *score > 0 { "the payer name resembles theirs" } else { "only the amount matches" };
        let lead = if unique && rank == 0 { "" } else { "Possible: " };
        let statement =
            format!("{lead}{} from {customer} {verb} exactly {money}; {why}.", join_list(&numbers));
        let cites = set.iter().map(|i| invoice_cite(i)).collect();
        case.find(statement, Some(amount), confidence, cites);
        if rank > 0 {
            let numbers: Vec<String> = set.iter().map(|i| case.ident(text(i, "number"))).collect();
            case.alternative(
                &format!("It pays {} from {customer}", join_list(&numbers)),
                "The amounts also add up exactly, so arithmetic alone cannot rule it out.".into(),
            );
        }
    }

    let customer = tools::clean(text(shown[0].1[0], "customer_name"), 60);
    let numbers: Vec<String> = shown[0].1.iter().map(|i| case.ident(text(i, "number"))).collect();
    let joined = join_list(&numbers);
    if !unique {
        case.unsure("More than one set of invoices fits, so this must stay a proposal until you know which.");
        case.draft.headline = format!(
            "{money} fits more than one set of unpaid invoices; it cannot be decided from the records."
        );
        case.draft.next_step = format!("Ask the payer which invoice the transfer of {on} covers.");
        return Ok(());
    }
    case.draft.headline = format!("This transfer most likely pays {joined} from {customer}.");
    case.draft.next_step = "Confirm the match if the customer's remittance agrees.".into();

    // Only an existing proposal for exactly this transfer can be approved.
    let proposals = case.rows(
        "Look for a proposed match",
        "v_match_groups",
        vec![f("status", "eq", json!("proposed")), f("kind", "eq", json!("invoice_payment"))],
        Some("rank"),
    )?;
    let want: BTreeSet<i64> = shown[0].1.iter().map(|i| int(i, "id")).collect();
    for p in proposals {
        let group = case.tool(
            "Open the proposed match",
            "get_match_group",
            json!({ "match_group_id": int(&p, "id") }),
        )?;
        let members = group["members"].as_array().cloned().unwrap_or_default();
        let ids = |kind: &str| -> BTreeSet<i64> {
            members
                .iter()
                .filter(|m| text(m, "record_kind") == kind)
                .map(|m| int(m, "record_id"))
                .collect()
        };
        if ids("invoice") == want && ids("bank_transaction") == BTreeSet::from([int(deposit, "id")])
        {
            case.propose(
                "Approve this match",
                format!("Records {money} as payment of {joined}. You can undo it."),
                "match_approve",
                json!({ "match_group_id": int(&p, "id") }),
            );
            break;
        }
    }
    Ok(())
}

// --- Fees --------------------------------------------------------------------------------

fn fee_change(case: &mut Case<'_>) -> ApiResult<()> {
    let q = case.question.to_lowercase();
    let monthly = q.contains("month");
    let (start, previous_start) = if monthly {
        let start = case.as_of.first_of_month();
        (start, add_days(start, -1)?.first_of_month())
    } else {
        let month = (case.as_of.month() - 1) / 3 * 3 + 1;
        let start = jiff::civil::date(case.as_of.year(), month, 1);
        let before = add_days(start, -1)?;
        (start, jiff::civil::date(before.year(), (before.month() - 1) / 3 * 3 + 1, 1))
    };
    let previous_end = add_days(start, -1)?;
    let mut history =
        case.rows("Read every processor fee", "v_processor_fees", vec![], Some("charged_on"))?;
    let only = match case.context {
        Some(r) if r.kind == RefKind::Processor => case
            .ctx
            .db
            .read(|c| {
                Ok(c.query_row(
                    "SELECT name FROM processors WHERE id = ?1 AND business_id = ?2",
                    rusqlite::params![r.id, case.business_id],
                    |row| row.get::<_, String>(0),
                )?)
            })
            .ok(),
        Some(r) if r.kind == RefKind::ProcessorFee => case
            .ctx
            .db
            .read(|c| {
                Ok(c.query_row(
                    "SELECT p.name FROM processor_fees f JOIN processors p ON p.id = f.processor_id
                 WHERE f.id = ?1 AND f.business_id = ?2",
                    rusqlite::params![r.id, case.business_id],
                    |row| row.get::<_, String>(0),
                )?)
            })
            .ok(),
        _ => None,
    };
    if let Some(only) = &only {
        history.retain(|row| text(row, "processor_name") == only);
    }
    if history.is_empty() {
        case.missing("Processor exports or statements that list fees");
        case.draft.headline = "No processor fees have been imported.".into();
        case.draft.next_step = "Import fee exports or statements from each processor.".into();
        return Ok(());
    }
    let compared = case.tool(
        "Compare the two periods",
        "compare_fee_periods",
        json!({
            "current_start": iso(start), "current_end": iso(case.as_of),
            "previous_start": iso(previous_start), "previous_end": iso(previous_end),
        }),
    )?;
    let lines = |side: &str| -> BTreeMap<(String, String), i64> {
        let mut out = BTreeMap::new();
        for r in compared[side]["fees"].as_array().into_iter().flatten() {
            if only.as_deref().is_some_and(|o| o != text(r, "processor_name")) {
                continue;
            }
            *out.entry((text(r, "processor_name").to_string(), text(r, "name").to_string()))
                .or_default() += int(r, "amount_minor");
        }
        out
    };
    let (now, before) = (lines("current"), lines("previous"));
    let span = if monthly { "month" } else { "quarter" };
    case.unsure(format!(
        "This {span} is still running, so its totals cover fewer days than the last one."
    ));

    let cites_for = |processor: &str, name: &str, from: Date| -> Vec<Cite> {
        history
            .iter()
            .filter(|r| text(r, "processor_name") == processor && text(r, "original_name") == name)
            .filter(|r| day(r, "charged_on").is_some_and(|d| d >= from))
            .take(5)
            .map(|r| Cite {
                kind: RefKind::ProcessorFee,
                id: int(r, "id"),
                source_row_id: opt(r, "source_row_id"),
                label: format!("{processor}: {name}"),
            })
            .collect()
    };

    let mut headlines = Vec::new();
    let mut new_names = 0;
    for ((processor, name), amount) in &now {
        let older = history.iter().any(|r| {
            text(r, "processor_name") == processor
                && text(r, "original_name") == name
                && day(r, "charged_on").is_some_and(|d| d < start)
        });
        // A processor with no earlier data at all has nothing to be "new" against.
        let had_data = history.iter().any(|r| {
            text(r, "processor_name") == processor
                && day(r, "charged_on").is_some_and(|d| d < start)
        });
        if !older && had_data {
            let first = history
                .iter()
                .find(|r| {
                    text(r, "processor_name") == processor && text(r, "original_name") == name
                })
                .and_then(|r| day(r, "charged_on"));
            let first = first.map(|d| case.date(d)).unwrap_or_default();
            let m = case.money(*amount);
            let name_text = case.ident(name);
            case.find(
                format!("{processor} added a fee called \"{name_text}\": first charged {first}, {m} so far this {span}."),
                Some(*amount),
                Confidence::High,
                cites_for(processor, name, start),
            );
            headlines.push(format!("{processor} added \"{name_text}\""));
            new_names += 1;
        }
    }

    // Percentage fees as a share of the amount they were charged on, month by month.
    let mut rates: BTreeMap<(String, i16, i8), (i64, i64)> = BTreeMap::new();
    for r in &history {
        let (Some(basis), Some(d)) =
            (opt(r, "basis_minor").filter(|b| *b > 0), day(r, "charged_on"))
        else {
            continue;
        };
        let entry =
            rates.entry((text(r, "processor_name").to_string(), d.year(), d.month())).or_default();
        entry.0 += int(r, "amount_minor");
        entry.1 += basis;
    }
    let mut latest: BTreeMap<String, Vec<(i16, i8, i64)>> = BTreeMap::new();
    for ((processor, y, m), (fees, basis)) in rates {
        if let Some(rate) = ratio_ppm(fees, basis) {
            latest.entry(processor).or_default().push((y, m, rate));
        }
    }
    for (processor, series) in &latest {
        let [.., a, b] = series[..] else { continue };
        // A tenth of a percentage point is more than transaction-size mix usually moves it.
        if b.2 - a.2 >= 1_000 {
            let month = |x: (i16, i8, i64)| jiff::civil::date(x.0, x.1, 1);
            let (ma, mb) =
                (month(a).strftime("%B").to_string(), month(b).strftime("%B").to_string());
            let (ra, rb) = (case.percent(a.2), case.percent(b.2));
            case.find(
                format!("{processor} charges as a share of the sales they apply to rose from {ra} in {ma} to {rb} in {mb}."),
                None,
                Confidence::Medium,
                history
                    .iter()
                    .filter(|r| text(r, "processor_name") == processor && day(r, "charged_on").is_some_and(|d| d >= month(b)) && opt(r, "basis_minor").is_some())
                    .take(5)
                    .map(|r| Cite { kind: RefKind::ProcessorFee, id: int(r, "id"), source_row_id: opt(r, "source_row_id"), label: format!("{processor}: {}", text(r, "original_name")) })
                    .collect(),
            );
            headlines.push(format!("{processor}'s rate went from {ra} to {rb}"));
            case.alternative(
                "The sales mix changed rather than the price",
                "More small sales, online sales or premium cards raise the average rate. Compare with your contract.".into(),
            );
        }
    }

    for ((processor, name), amount) in &now {
        let Some(old) = before.get(&(processor.clone(), name.clone())) else { continue };
        // Only compare like with like: a running period that already exceeds the full last one.
        if *amount > *old + *old / 5 && *amount - *old >= 100 {
            let (a, b) = (case.money(*old), case.money(*amount));
            let name_text = case.ident(name);
            case.find(
                format!("{processor} \"{name_text}\" is {b} this {span} so far, against {a} in all of the last one."),
                Some(*amount),
                Confidence::Medium,
                cites_for(processor, name, start),
            );
            case.alternative(
                "Sales volume rose",
                "Per-sale fees grow with sales even when the price is unchanged.".into(),
            );
        }
    }

    if let Some(rate) = compared["current"]["effective"]["rate_ppm"].as_i64() {
        let now_rate = case.percent(rate);
        if let Some(old) = compared["previous"]["effective"]["rate_ppm"].as_i64() {
            let old_rate = case.percent(old);
            case.find(
                format!("Across processors, fees are {now_rate} of card volume this {span}, against {old_rate} last {span}."),
                None,
                Confidence::High,
                Vec::new(),
            );
        }
    }

    // Say which processors have nothing recent: silence is not the same as no charge.
    let mut last_seen: BTreeMap<&str, Date> = BTreeMap::new();
    for r in &history {
        if let Some(d) = day(r, "charged_on") {
            let e = last_seen.entry(text(r, "processor_name")).or_insert(d);
            *e = (*e).max(d);
        }
    }
    for (processor, d) in last_seen {
        if days_between(d, case.as_of) > 14 {
            let on = case.date(d);
            case.missing(format!(
                "{processor} fees after {on} (a newer statement may not be issued yet)"
            ));
        }
    }

    let count = case.count(new_names, "new fee name", "new fee names");
    case.draft.headline = if headlines.is_empty() {
        format!("I found no new fee names or clear rate increases this {span}.")
    } else {
        format!("Changes this {span} ({count}): {}.", join_list(&headlines))
    };
    case.draft.next_step = if headlines.is_empty() {
        "No action is needed.".into()
    } else {
        "Ask the processor to explain the change in writing, and compare it with your contract in the fee section.".into()
    };
    // With nothing earlier, "no change" would be a claim the records cannot support.
    let earlier = history.iter().any(|r| day(r, "charged_on").is_some_and(|d| d < start));
    if headlines.is_empty() && !earlier && latest.values().all(|months| months.len() < 2) {
        let first = case.date(start);
        case.draft.headline = format!(
            "Every fee I have is from this {span}, so there is nothing earlier to compare it with."
        );
        case.draft.next_step = "Import fee statements from earlier months.".into();
        case.draft.uncertainty.clear();
        case.missing(format!("Processor fees from before {first}"));
    }
    Ok(())
}

// --- Cash --------------------------------------------------------------------------------

struct Obligation {
    due: Date,
    amount: i64,
    label: String,
    cite: Cite,
}

fn bills_ahead(case: &mut Case<'_>) -> ApiResult<()> {
    let next_monday = add_days(week_start(case.as_of), 7)?;
    let next_sunday = add_days(next_monday, 6)?;
    let horizon = add_days(next_monday, 27)?;
    let bills = case.rows(
        "Read vendor bills",
        "v_bills",
        vec![f("status", "in", json!(["received", "approved", "scheduled", "partial"]))],
        Some("due_on"),
    )?;
    let recurring = case.rows(
        "Read expected recurring charges",
        "v_recurring",
        vec![
            f("next_expected_on", "gt", json!(iso(case.as_of))),
            f("next_expected_on", "lte", json!(iso(horizon))),
            f("classification", "ne", json!("canceled")),
        ],
        Some("next_expected_on"),
    )?;
    let outlook = case.tool(
        "Project the cash balance",
        "cash_outlook",
        json!({ "horizon_days": days_between(case.as_of, horizon) }),
    )?;
    let mut due: Vec<Obligation> = Vec::new();
    let mut seen: HashMap<(i64, i64, String), String> = HashMap::new();
    let mut doubles = Vec::new();
    for b in &bills {
        let open = int(b, "amount_minor") - int(b, "paid_minor");
        let Some(on) = day(b, "due_on") else { continue };
        if open <= 0 || on > horizon {
            continue;
        }
        let number = case.ident(text(b, "number"));
        let vendor = tools::clean(text(b, "vendor_name"), 60);
        let key: String =
            number.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
        if !key.is_empty()
            && seen.insert((int(b, "vendor_id"), open, key), number.clone()).is_some()
        {
            // Count a bill imported twice only once, and say so.
            doubles.push((vendor, number, open, int(b, "id"), opt(b, "source_row_id")));
            continue;
        }
        due.push(Obligation {
            due: on,
            amount: open,
            label: format!("{vendor} {number}").trim().to_string(),
            cite: Cite {
                kind: RefKind::VendorBill,
                id: int(b, "id"),
                source_row_id: opt(b, "source_row_id"),
                label: format!("{vendor} {number}"),
            },
        });
    }
    for r in &recurring {
        let Some(on) = day(r, "next_expected_on") else { continue };
        let label = tools::clean(text(r, "display_name"), 60);
        due.push(Obligation {
            due: on,
            amount: int(r, "last_minor").abs(),
            label: format!("{label} (recurring, expected)"),
            cite: Cite {
                kind: RefKind::RecurringSeries,
                id: int(r, "id"),
                source_row_id: None,
                label,
            },
        });
    }
    due.sort_by_key(|o| (o.due, -o.amount));

    // One line for each bill, however many copies of it there are.
    let mut copies: BTreeMap<(&str, i64), usize> = BTreeMap::new();
    for (vendor, _, amount, _, _) in &doubles {
        *copies.entry((vendor, *amount)).or_default() += 1;
    }
    for (vendor, number, amount, id, source) in &doubles {
        let Some(more) = copies.remove(&(vendor.as_str(), *amount)) else { continue };
        let m = case.money(*amount);
        let times = match more {
            1 => "twice".to_string(),
            n => case.count(n + 1, "time", "times"),
        };
        case.find(
            format!("{vendor} {number} for {m} appears {times}. It is counted once here; do not pay it twice."),
            Some(*amount),
            Confidence::Medium,
            vec![Cite { kind: RefKind::VendorBill, id: *id, source_row_id: *source, label: format!("Second copy of {number}") }],
        );
    }

    let soon: Vec<&Obligation> = due.iter().filter(|o| o.due <= next_sunday).collect();
    let soon_total: i64 = soon.iter().map(|o| o.amount).sum();
    let end_text = case.date(next_sunday);
    for o in soon.iter().take(6) {
        let (m, on) = (case.money(o.amount), case.date(o.due));
        let overdue = if o.due < case.as_of { ", already overdue" } else { "" };
        case.find(
            format!("{}: {m} due {on}{overdue}.", o.label),
            Some(o.amount),
            Confidence::High,
            vec![o.cite.clone()],
        );
    }

    // The heaviest later week, so a problem just beyond next week is not missed.
    let mut weeks: BTreeMap<Date, i64> = BTreeMap::new();
    for o in due.iter().filter(|o| o.due > next_sunday) {
        *weeks.entry(week_start(o.due)).or_default() += o.amount;
    }
    if let Some((week, amount)) = weeks.iter().max_by_key(|w| *w.1).filter(|w| *w.1 > soon_total) {
        let (m, on) = (case.money(*amount), case.date(*week));
        let cites = due
            .iter()
            .filter(|o| week_start(o.due) == *week)
            .take(5)
            .map(|o| o.cite.clone())
            .collect();
        case.find(format!("A heavier week follows: {m} of listed bills and charges falls due in the week of {on}."), Some(*amount), Confidence::High, cites);
    }

    let invoices = case.rows(
        "Read money customers owe",
        "v_invoices",
        vec![
            f("open_minor", "gt", json!(0)),
            f("status", "in", json!(["open", "partial"])),
            f("due_on", "lte", json!(iso(next_sunday))),
        ],
        Some("due_on"),
    )?;
    let owed: i64 = invoices.iter().map(|i| int(i, "open_minor")).sum();
    if owed > 0 {
        let m = case.money(owed);
        let late =
            invoices.iter().filter(|i| day(i, "due_on").is_some_and(|d| d < case.as_of)).count();
        let late = case.count(late, "is", "are");
        case.find(
            format!("Customers owe {m} on invoices due by {end_text}; {late} already past due, so do not count on all of it."),
            Some(owed),
            Confidence::Low,
            invoices.iter().take(5).map(invoice_cite).collect(),
        );
    }

    let mut low_note = None;
    if outlook["available"] == json!(true) {
        let low = outlook["days"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| Some((day(d, "date")?, int(d, "low_minor"), int(d, "expected_minor"))))
            .min_by_key(|d| d.1);
        if let Some((on, low, expected)) = low {
            let (l, e, on) = (case.money(low), case.money(expected), case.date(on));
            let below = if low < 0 { " That is below zero." } else { "" };
            case.find(format!("The lowest projected balance is {l} on {on} if only confirmed money arrives, or {e} with estimates.{below}"), Some(low), Confidence::Medium, Vec::new());
            low_note = Some((low, l, on));
        }
        case.unsure("The projection rests on the assumptions listed in the cash section; it is not a promise.");
    } else {
        case.missing("A projected balance (needs a stated bank balance), so payroll, rent and other commitments may be left out");
    }
    if bills.is_empty() {
        case.missing("A vendor bill list");
    }
    case.alternative("A customer pays late", "Money expected from invoices may arrive after the bills fall due. Try a late-payment scenario.".into());
    case.alternative("Something is due that was never imported", "Payroll, rent and taxes only appear if they are entered as commitments or detected as recurring.".into());

    let total = case.money(soon_total);
    let n = case.count(soon.len(), "payment", "payments");
    if soon.len() > 1 || !doubles.is_empty() && !soon.is_empty() {
        let cites = soon.iter().map(|o| o.cite.clone()).collect();
        case.lead(format!("Due by {end_text}: {total}."), soon_total, Confidence::High, cites);
    }
    case.draft.headline = if soon.len() == 1 {
        format!("{n} of {total} falls due by {end_text}.")
    } else {
        format!("{n} totaling {total} fall due by {end_text}.")
    };
    match &low_note {
        Some((low, l, on)) if *low < 0 => {
            case.draft.headline.push_str(&format!(
                " Cash could fall to {l} on {on} if only confirmed money arrives."
            ));
            case.draft.next_step = "Chase the largest unpaid invoice now, and decide which bill could move before that date.".into();
        }
        _ => {
            case.draft.next_step =
                "Check the largest amount against your balance, and chase overdue invoices first."
                    .into()
        }
    }
    if soon.is_empty() && due.is_empty() {
        case.draft.headline =
            format!("No listed bill or recurring charge falls due by {end_text}.");
    }
    Ok(())
}

// --- Supplier prices ---------------------------------------------------------------------

/// The same comparisons the Bills screen shows, so the two can never disagree.
fn supplier_prices(case: &mut Case<'_>) -> ApiResult<()> {
    let bills = case.rows(
        "Read vendor bills",
        "v_bills",
        vec![f("status", "ne", json!("void"))],
        Some("issued_on"),
    )?;
    let lines = case.rows("Read bill lines", "v_bill_lines", vec![], None)?;
    if lines.is_empty() {
        case.missing("Vendor bills with line items (quantity, pack size and price)");
        case.draft.headline =
            "No bill lines have been imported, so prices cannot be compared.".into();
        case.draft.next_step = "Import a bill list with line items, or the bill PDFs.".into();
        return Ok(());
    }
    let only = match case.context {
        Some(r) if r.kind == RefKind::Vendor => Some(r.id),
        Some(r) if r.kind == RefKind::VendorBill => {
            bills.iter().find(|b| int(b, "id") == r.id).map(|b| int(b, "vendor_id"))
        }
        _ => None,
    };
    let business = BusinessIdReq { business_id: case.business_id };
    let changes = crate::payables::price_changes(case.ctx, business)?;
    let business = BusinessIdReq { business_id: case.business_id };
    let surcharges = crate::payables::surcharges(case.ctx, business)?;

    let cite = |bill: i64, words: &str| -> Cite {
        let row = bills.iter().find(|b| int(b, "id") == bill);
        let line = lines
            .iter()
            .find(|l| int(l, "bill_id") == bill && text(l, "description") == words)
            .or_else(|| lines.iter().find(|l| int(l, "bill_id") == bill));
        Cite {
            kind: RefKind::VendorBill,
            id: bill,
            source_row_id: line.and_then(|l| opt(l, "source_row_id")),
            label: row.map_or_else(String::new, |b| {
                format!("{} {}", text(b, "vendor_name"), text(b, "number"))
            }),
        }
    };

    let recent = add_days(case.as_of, -120)?;
    let fresh = |date: &str| parse_iso(date).is_ok_and(|d| d >= recent);
    let mut rises: Vec<_> = changes
        .iter()
        .filter(|c| c.change_ppm > 0 && fresh(&c.after.date))
        .filter(|c| only.is_none_or(|v| c.vendor.id == v))
        .collect();
    rises.sort_by_key(|c| -c.change_ppm);
    let mut headline = Vec::new();
    for change in rises.iter().take(4) {
        let name = tools::clean(&change.description, 60);
        let vendor = tools::clean(&change.vendor_name, 60);
        let unit = tools::clean(&change.base_unit, 12);
        let (a, b, pct) = (
            case.unit_price(change.previous_unit_micro),
            case.unit_price(change.current_unit_micro),
            case.percent(change.change_ppm),
        );
        let since = case.date(parse_iso(&change.after.date)?);
        let mut statement = format!(
            "{name} from {vendor} went from {a} to {b} per {unit}, up {pct}, starting with the bill of {since}."
        );
        if change.hidden_by_pack_change
            && let (Some(old), Some(new)) = (change.previous_pack_micro, change.current_pack_micro)
        {
            let price = case.money(change.after.price.minor);
            let (pa, pb) = (case.quantity(old), case.quantity(new));
            statement.push_str(&format!(" The price per pack stayed at {price} while the pack shrank from {pa} to {pb} {unit}."));
        }
        if let Some(extra) = change.monthly_impact.as_ref().filter(|m| m.minor > 0) {
            let m = case.money(extra.minor);
            statement
                .push_str(&format!(" At your recent order size that is about {m} more a month."));
        }
        case.find(
            statement,
            change.monthly_impact.as_ref().map(|m| m.minor),
            Confidence::High,
            vec![
                cite(change.before.bill.id, &change.description),
                cite(change.after.bill.id, &change.description),
            ],
        );
        headline.push(format!("{name} up {pct}"));
    }

    for extra in surcharges.iter().filter(|x| x.is_new && fresh(&x.first_seen)) {
        if only.is_some_and(|v| extra.vendor.id != v) {
            continue;
        }
        let Some(bill) = bills.iter().find(|b| {
            int(b, "vendor_id") == extra.vendor.id && text(b, "issued_on") == extra.first_seen
        }) else {
            continue;
        };
        let name = tools::clean(&extra.name, 60);
        let vendor = tools::clean(&extra.vendor_name, 60);
        let (m, on) = (case.money(extra.amount.minor), case.date(parse_iso(&extra.first_seen)?));
        case.find(
            format!(
                "{vendor} began charging \"{name}\" of {m} on {on}; earlier bills did not have it."
            ),
            Some(extra.amount.minor),
            Confidence::High,
            vec![cite(int(bill, "id"), &extra.name)],
        );
        headline.push(format!("{vendor} added \"{name}\""));
    }

    let whose = only
        .and_then(|v| bills.iter().find(|b| int(b, "vendor_id") == v))
        .map(|b| tools::clean(text(b, "vendor_name"), 60));
    if headline.is_empty() {
        let of = whose.map_or_else(|| "No supplier price".into(), |v| format!("No price from {v}"));
        case.draft.headline =
            format!("{of} per unit has risen on the bills imported in the last 120 days.");
        case.draft.next_step = "No action is needed.".into();
        case.unsure(
            "Only products billed at least twice with a quantity and pack size can be compared.",
        );
    } else {
        case.draft.headline = format!("Yes: {}.", join_list(&headline));
        case.draft.next_step =
            "Ask the supplier about the change and get a second quote before the next order."
                .into();
        case.alternative(
            "It is a different product or grade",
            "A changed pack can also mean a changed item. Check the delivery note.".into(),
        );
    }
    Ok(())
}

// --- Disputes ----------------------------------------------------------------------------

fn chargeback_docs(case: &mut Case<'_>) -> ApiResult<()> {
    let all = case.rows("Read disputes", "v_chargebacks", vec![], Some("due_on"))?;
    let wanted = case.context_id(RefKind::Chargeback);
    let open: Vec<Value> = all
        .iter()
        .filter(|c| match wanted {
            Some(id) => int(c, "id") == id,
            None => text(c, "status") == "needs_response",
        })
        .cloned()
        .collect();
    if open.is_empty() {
        if all.is_empty() {
            case.missing("A dispute export from your card processor");
            case.draft.headline = "No disputes have been imported.".into();
        } else {
            case.draft.headline = "No dispute is waiting for a response.".into();
        }
        case.draft.next_step = "No action is needed.".into();
        return Ok(());
    }
    let mut gaps_total = Vec::new();
    for c in open.iter().take(3) {
        let id = int(c, "id");
        let out =
            case.tool("Check the evidence", "get_chargeback", json!({ "chargeback_id": id }))?;
        let cite = Cite {
            kind: RefKind::Chargeback,
            id,
            source_row_id: opt(c, "source_row_id"),
            label: format!(
                "Dispute of {}",
                Money::new(int(c, "amount_minor"), case.draft.currency.clone())
            ),
        };
        let amount = int(c, "amount_minor");
        let m = case.money(amount);
        let fee = case.money(int(c, "fee_minor"));
        let external = case.ident(text(c, "external_id"));
        let deadline = match day(c, "due_on") {
            Some(d) => {
                let left = days_between(case.as_of, d);
                let on = case.date(d);
                if left < 0 {
                    format!("Evidence was due {on}; the deadline has passed.")
                } else {
                    let left = case.count(usize::try_from(left).unwrap_or(0), "day", "days");
                    format!("Evidence is due {on}, {left} from now.")
                }
            }
            None => {
                case.missing("The response deadline, which the imported records do not state");
                String::new()
            }
        };
        case.find(
            format!("Dispute {external} is for {m} plus a {fee} dispute fee. {deadline}")
                .trim()
                .to_string(),
            Some(amount),
            Confidence::High,
            vec![cite.clone()],
        );

        let attached: BTreeSet<String> = out["attached"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| text(a, "kind").to_string())
            .collect();
        let (mut have, mut lack) = (Vec::new(), Vec::new());
        if let Some(list) = out["checklist"].as_array() {
            for slot in list {
                let label = tools::clean(text(slot, "label"), 60).to_lowercase();
                if slot["present"] == json!(true) {
                    have.push(label);
                } else if slot["required"] == json!(true) {
                    lack.push(label);
                }
            }
        } else {
            for (kind, label, found) in [
                ("payment_record", "the payment record", opt(c, "sale_id").is_some()),
                ("invoice", "the invoice", opt(c, "invoice_id").is_some()),
                ("receipt", "a receipt", false),
                ("processor_notice", "the processor's notice", false),
                ("delivery_proof", "proof of delivery", false),
            ] {
                if found || attached.contains(kind) {
                    have.push(label.to_string());
                } else {
                    lack.push(label.to_string());
                }
            }
        }
        if !have.is_empty() {
            case.find(
                format!("On file for this dispute: {}.", join_list(&have)),
                None,
                Confidence::High,
                vec![cite.clone()],
            );
        }
        if lack.is_empty() {
            case.find(
                "Nothing on the required list is missing.".into(),
                None,
                Confidence::High,
                vec![cite.clone()],
            );
        } else {
            case.find(
                format!("Still missing: {}.", join_list(&lack)),
                None,
                Confidence::High,
                vec![cite.clone()],
            );
            for l in &lack {
                case.missing(format!("For dispute {external}: {l}"));
            }
            gaps_total.extend(lack);
        }
        let reason = text(c, "reason").to_lowercase().replace('_', " ");
        if reason.contains("not received") {
            case.alternative("The order was delivered and the customer does not recognize it", "Signed delivery notes, pickup records or a message from the customer would show this.".into());
            case.alternative("The order really did not arrive", "If there is no proof it was delivered, accepting the dispute may cost less than contesting it.".into());
        }
        if case.draft.proposed.is_none()
            && let Some(exception) = case.exception_for("chargeback", id)?
        {
            case.propose(
                "Note what is still needed",
                "Adds a note to the review item. Nothing is submitted to the processor.".into(),
                "exception_note",
                json!({ "id": exception, "note": format!("Still to collect: {}.", join_list(&gaps_total)) }),
            );
        }
    }
    let won = all.iter().filter(|c| text(c, "status") == "won").count();
    if won > 0 {
        let n = case.count(won, "earlier dispute was", "earlier disputes were");
        case.unsure(format!(
            "{n} won. That does not predict this one, and no evidence guarantees a win."
        ));
    }
    let gaps: BTreeSet<String> = gaps_total.into_iter().collect();
    case.draft.headline = if gaps.is_empty() {
        "The open dispute has everything on the required list.".into()
    } else {
        format!(
            "The open dispute is still missing {}.",
            join_list(&gaps.into_iter().collect::<Vec<_>>())
        )
    };
    case.draft.next_step = "Collect what is missing, attach it in the dispute section, export the packet and submit it yourself before the deadline.".into();
    Ok(())
}

// --- Subscriptions -----------------------------------------------------------------------

fn subscriptions_up(case: &mut Case<'_>) -> ApiResult<()> {
    let since = add_days(case.as_of, -400)?;
    let out = case.rows(
        "Read money going out",
        "v_bank_transactions",
        vec![
            f("amount_minor", "lt", json!(0)),
            f("posted_on", "gte", json!(iso(since))),
            f("vendor_id", "is_null", Value::Null),
        ],
        Some("posted_on"),
    )?;
    let series = case.rows("Read detected recurring charges", "v_recurring", vec![], None)?;
    let owed: Vec<i64> = case.ctx.db.read(|c| {
        let rows = c
            .prepare(
                "SELECT id FROM categories WHERE key IN ('payroll','rent','taxes','inventory')",
            )?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    })?;
    let mut merchants: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for t in &out {
        // Payroll, rent, taxes and loans are not subscriptions.
        if opt(t, "category_id").is_some_and(|c| owed.contains(&c))
            || crate::recurring::is_obligation(None, [text(t, "description_raw")])
        {
            continue;
        }
        let key = merchant_key(text(t, "description_raw"));
        if !key.is_empty() {
            merchants.entry(key).or_default().push(t);
        }
    }
    // (increase, merchant, previous charge, first charge at the new price, latest)
    let mut rises = Vec::new();
    let mut regular = 0;
    for (key, list) in &merchants {
        let dates: Vec<Date> = list.iter().filter_map(|t| day(t, "posted_on")).collect();
        let mut gaps: Vec<i64> = dates.windows(2).map(|w| days_between(w[0], w[1])).collect();
        if gaps.is_empty() {
            continue;
        }
        gaps.sort_unstable();
        let median = gaps[gaps.len() / 2];
        let distinct: BTreeSet<i64> = list.iter().map(|t| int(t, "amount_minor")).collect();
        // Monthly, or a short trial followed by monthly charges, with few price points.
        if !(12..=35).contains(&median) || distinct.len() > 3 {
            continue;
        }
        regular += 1;
        let Some(last) = list.last() else { continue };
        let now = -int(last, "amount_minor");
        let Some(at) = list.iter().rposition(|t| -int(t, "amount_minor") != now) else { continue };
        let before = -int(list[at], "amount_minor");
        if now > before && days_between(dates[dates.len() - 1], case.as_of) <= 45 {
            rises.push((now - before, key.clone(), list[at], list[at + 1], *last));
        }
    }
    rises.sort_by_key(|r| -r.0);
    if merchants.is_empty() {
        case.missing("Bank or card exports covering several months");
    }
    let mut names = Vec::new();
    for (increase, key, old, new, _) in rises.iter().take(5) {
        let known = series.iter().find(|s| merchant_key(text(s, "display_name")) == *key);
        let name =
            known.map_or_else(|| title_case(key), |s| tools::clean(text(s, "display_name"), 60));
        let (a, b) = (-int(old, "amount_minor"), -int(new, "amount_minor"));
        let (at, bt) = (case.money(a), case.money(b));
        let on = day(new, "posted_on").map(|d| case.date(d)).unwrap_or_default();
        let trial = a <= 200;
        let statement = if trial {
            format!("{name} moved from a {at} trial charge to {bt}, first on {on}.")
        } else {
            let more = case.money(*increase);
            format!("{name} rose from {at} to {bt} on {on}, {more} more each month.")
        };
        case.find(statement, Some(b), Confidence::High, vec![deposit_cite(old), deposit_cite(new)]);
        names.push(name.clone());
        let texts: BTreeSet<String> =
            merchants[key].iter().map(|t| tools::clean(text(t, "description_raw"), 40)).collect();
        if texts.len() > 1 {
            case.unsure(format!(
                "{name} appears under different bank texts ({}), treated here as one merchant.",
                texts.into_iter().take(3).collect::<Vec<_>>().join(", ")
            ));
        }
        if case.draft.proposed.is_none()
            && let Some(s) = known
        {
            case.propose(
                "Mark for review",
                format!("Marks {name} as something to look into. It does not cancel anything."),
                "recurring_classify",
                json!({ "series_id": int(s, "id"), "classification": "investigate" }),
            );
        }
    }
    let watched = case.count(regular, "regular charge", "regular charges");
    if names.is_empty() {
        case.draft.headline = format!("None of the {watched} I can see has gone up.");
        case.draft.next_step = "No action is needed.".into();
    } else {
        case.draft.headline = format!("{} cost more than before.", join_list(&names));
        case.draft.next_step =
            "Check whether each is still needed, then cancel or renegotiate with the provider."
                .into();
        case.alternative(
            "You changed plan or added users",
            "A higher charge can follow from your own change. The provider's invoice will say."
                .into(),
        );
        case.unsure("Bank records show what was charged, not whether anyone uses the service.");
    }
    Ok(())
}

// --- Anything else -----------------------------------------------------------------------

/// The review queue as findings, each marked as waiting rather than as an answer.
fn waiting(case: &mut Case<'_>, lead: &str, amounts: bool) -> ApiResult<usize> {
    let out =
        case.tool("Read what is waiting for you", "list_exceptions", json!({ "limit": 5 }))?;
    let items = out["rows"].as_array().cloned().unwrap_or_default();
    for r in &items {
        let title = tools::clean(text(r, "title"), 120);
        let kind: RefKind =
            serde_json::from_value(r["subject_kind"].clone()).unwrap_or(RefKind::Exception);
        case.find(
            format!("{lead}{title}."),
            opt(r, "cash_impact_minor").filter(|_| amounts),
            Confidence::High,
            vec![Cite {
                kind,
                id: int(r, "subject_id"),
                source_row_id: None,
                label: title.clone(),
            }],
        );
    }
    Ok(items.len())
}

fn overview(case: &mut Case<'_>) -> ApiResult<()> {
    let n = waiting(case, "", true)?;
    case.draft.headline = if n == 0 {
        "Nothing is waiting in the review queue.".into()
    } else {
        "Here is what needs attention first.".into()
    };
    case.draft.next_step = if n == 0 {
        "No action is needed.".into()
    } else {
        "Open an item to see the records behind it.".into()
    };
    Ok(())
}

/// Say so plainly and offer questions that work. The queue is shown as the queue, with no
/// figure that could pass for an answer.
fn not_understood(case: &mut Case<'_>) -> ApiResult<()> {
    let name = |kind: plan::NameKind, other: &str| {
        let found = case.names.0.iter().find(|n| n.kind == kind);
        found.map_or_else(|| other.to_string(), |n| tools::clean(&n.name, 60))
    };
    let vendor = name(plan::NameKind::Vendor, "a vendor");
    let n = waiting(case, "Waiting for you: ", false)?;
    case.draft.headline = format!(
        "I did not understand that question. I can answer ones like “Can we pay {vendor} on \
         Friday?”, “What if our biggest client pays two weeks late?”, “Which invoice should we \
         chase first?”, “Why is cash tight?” and “Is a payout missing?”."
    );
    case.draft.next_step = if n == 0 {
        "Nothing is waiting in the review queue.".into()
    } else {
        "What is listed below is your review queue, not an answer to your question.".into()
    };
    Ok(())
}
