//! The lines of inquiry for an owner's plain questions: can we pay, what if, which invoice to
//! chase, what is doubled and why cash is tight. Each reads through the same tool the local
//! model has, so no money is worked out here.

use serde_json::{Value, json};

use super::parse::{self, Said};
use super::plan::NameKind;
use super::{Case, Cite, day, f, int, join_list, opt, text};
use crate::api::types::{Confidence, RefKind};
use crate::cash::{Biz, bridge, items};
use crate::dates::{add_days, iso, parse_iso};
use crate::error::ApiResult;
use crate::receivables::days_phrase;

pub(super) fn list(value: &Value) -> Vec<Value> {
    value.as_array().cloned().unwrap_or_default()
}

pub(super) fn kind_of(row: &Value) -> Option<RefKind> {
    serde_json::from_value(row["kind"].clone()).ok()
}

impl Case<'_> {
    /// A signed amount, as it stands: a negative one has its sign.
    fn signed(&mut self, minor: i64) -> String {
        let shown = self.money(minor);
        if minor > 0 { format!("+{shown}") } else { shown }
    }

    pub(super) fn date_of(&mut self, row: &Value, key: &str) -> String {
        day(row, key).map(|d| self.date(d)).unwrap_or_default()
    }

    /// Say why the question cannot be answered as asked, and what to ask instead.
    fn ask_back(&mut self, headline: String, next_step: &str) {
        self.draft.headline = headline;
        self.draft.next_step = next_step.into();
    }

    pub(super) fn unavailable(&mut self, out: &Value) {
        for need in list(&out["needs"]) {
            if let Some(n) = need.as_str() {
                self.missing(n);
            }
        }
        let reason = text(out, "reason").trim_end_matches('.').to_string();
        self.draft.headline = format!("Cannot tell. {reason}.");
    }

    fn open_bills(&self) -> ApiResult<Vec<items::Bill>> {
        self.ctx.db.read(|c| {
            let biz = Biz::load(c, self.business_id)?;
            let mut bills = items::bills(c, &biz)?;
            bills.retain(|b| b.unpaid > 0);
            Ok(bills)
        })
    }

    /// Bills whose own number is written in the question, or the bill that is open.
    fn asked_bill(&self) -> ApiResult<Option<i64>> {
        let numbers: Vec<(i64, String)> = self.ctx.db.read(|c| {
            let mut stmt = c.prepare(
                "SELECT id, number FROM vendor_bills
                 WHERE business_id = ?1 AND number IS NOT NULL ORDER BY id",
            )?;
            let rows = stmt
                .query_map([self.business_id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            Ok(rows)
        })?;
        Ok(parse::numbered(&self.question, &numbers)
            .first()
            .copied()
            .or_else(|| self.context_id(RefKind::VendorBill)))
    }
}

fn bill_cite(id: i64, source_row_id: Option<i64>, label: String) -> Cite {
    Cite { kind: RefKind::VendorBill, id, source_row_id, label }
}

/// A name after "pay" that no record of the business answers to.
fn unknown_payee(case: &Case<'_>) -> Option<String> {
    const SKIP: [&str; 14] = [
        "this", "the", "our", "a", "an", "that", "vendor", "supplier", "bill", "bills", "to",
        "off", "for", "my",
    ];
    const STOP: [&str; 24] = [
        "on",
        "by",
        "next",
        "tomorrow",
        "today",
        "tonight",
        "in",
        "it",
        "them",
        "him",
        "her",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
        "before",
        "after",
        "now",
        "early",
        "late",
        "and",
    ];
    let words = &case.read.words;
    let at = words.iter().position(|w| matches!(w.as_str(), "pay" | "afford" | "paying"))?;
    let name: Vec<&str> = words[at + 1..]
        .iter()
        .zip(&case.read.typed[at + 1..])
        .map(|(_, typed)| typed.as_str())
        .skip_while(|w| SKIP.contains(w))
        .take_while(|w| {
            !STOP.contains(w) && !w.starts_with('@') && w.chars().all(char::is_alphabetic)
        })
        .filter(|w| !matches!(*w, "dollars" | "bucks" | "usd"))
        .take(3)
        .collect();
    (!name.is_empty()).then(|| name.join(" "))
}

const PAY_HOW: &str = "Ask about one vendor, bill or amount, for example “Can we pay $500 on \
                       Friday?”.";

pub(super) fn can_pay(case: &mut Case<'_>) -> ApiResult<()> {
    let bill = case.asked_bill()?;
    let mut vendors: Vec<(i64, String)> = case
        .read
        .named
        .iter()
        .filter(|n| n.kind == NameKind::Vendor)
        .map(|n| (n.id, n.name.clone()))
        .collect();
    if vendors.is_empty()
        && let Some(id) = case.context_id(RefKind::Vendor)
    {
        vendors.push((id, String::new()));
    }
    let amount = match parse::amount(&case.question, &case.draft.currency) {
        // Part of a bill number that stands on its own is not an amount.
        Said::Unclear if bill.is_some() && !case.question.contains('$') => Said::Nothing,
        said => said,
    };
    if amount == Said::Unclear {
        case.ask_back(
            "Cannot tell. I could not read the amount.".into(),
            "Write it in figures with the currency sign, for example “Can we pay $500 on \
             Friday?”.",
        );
        return Ok(());
    }
    let asked = parse::day(&case.question, case.as_of).0;
    let last = add_days(case.as_of, crate::cash::scenario::PAY_AHEAD_DAYS)?;
    match asked {
        Said::Unclear => {
            case.ask_back(
                "Cannot tell. I could not tell which day you mean.".into(),
                "Say a weekday, tomorrow, or a date such as Dec 22.",
            );
            return Ok(());
        }
        Said::Is(d) if d < case.as_of || d > last => {
            let (on, from, to) = (case.date(d), case.date(case.as_of), case.date(last));
            case.ask_back(
                format!("Cannot tell. {on} is outside the days the cash estimate covers, {from} to {to}."),
                "Ask about a day in that range.",
            );
            return Ok(());
        }
        _ => {}
    }
    if vendors.len() > 1 && bill.is_none() {
        let names: Vec<String> = vendors.iter().map(|v| tools_clean(&v.1)).collect();
        case.ask_back(
            format!("Cannot tell yet. You named {}.", join_list(&names)),
            "Ask about one vendor at a time.",
        );
        return Ok(());
    }
    let vendor = vendors.first().map(|v| v.0);
    let unknown = (bill.is_none() && vendor.is_none()).then(|| unknown_payee(case)).flatten();
    let mut args = json!({});
    match (amount, bill, vendor) {
        (Said::Is(minor), bill, vendor) => {
            args["amount_minor"] = json!(minor);
            let of_bill = match bill {
                Some(id) => case.open_bills()?.iter().find(|b| b.id == id).map(|b| b.vendor_id),
                None => None,
            };
            if let Some(v) = vendor.or(of_bill) {
                args["vendor_id"] = json!(v);
            }
        }
        (_, Some(id), _) => args["bill_id"] = json!(id),
        (_, None, Some(id)) => args["vendor_id"] = json!(id),
        (_, None, None) => {
            let owed = case.open_bills()?;
            let mut names: Vec<String> = owed.iter().map(|b| tools_clean(&b.vendor)).collect();
            names.sort();
            names.dedup();
            names.truncate(5);
            let who = if names.is_empty() {
                " No bill is open.".to_string()
            } else {
                format!(" Vendors with an open bill: {}.", join_list(&names))
            };
            let headline = match &unknown {
                Some(name) => {
                    format!("Cannot tell. I have no vendor or bill called “{name}”.{who}")
                }
                None => format!("Cannot tell yet. Which vendor or bill do you mean?{who}"),
            };
            case.ask_back(headline, PAY_HOW);
            return Ok(());
        }
    }
    if let Said::Is(d) = asked {
        args["date"] = json!(iso(d));
    }
    let out = case.tool("Check whether the payment can be made", "can_we_pay", args)?;
    if out["available"] != json!(true) {
        case.unavailable(&out);
        for b in list(&out["disputed"]).iter().take(3) {
            let m = case.money(int(b, "unpaid_minor"));
            let label = format!("{} {}", text(b, "vendor"), text(b, "number"));
            case.find(
                format!("{label} for {m} is disputed."),
                Some(int(b, "unpaid_minor")),
                Confidence::High,
                vec![bill_cite(int(b, "id"), opt(b, "source_row_id"), label.clone())],
            );
        }
        case.draft.next_step = "Check the Bills section.".into();
        return Ok(());
    }
    report_payment(case, &out, unknown)
}

fn tools_clean(name: &str) -> String {
    crate::agent::tools::clean(name, 60)
}

fn report_payment(case: &mut Case<'_>, out: &Value, unknown: Option<String>) -> ApiResult<()> {
    let reason = text(out, "reason").to_string();
    case.draft.grounding.app_sentence(&reason, case.as_of);
    let verdict = text(out, "answer").to_string();
    // The engine's own sentence starts with the verdict, except when there is none.
    let mut headline = match verdict.as_str() {
        "unknown" => format!("Cannot tell. {reason}"),
        _ => reason,
    };
    let bills = list(&out["bills"]);
    let paid_on = case.date_of(out, "date");
    let amount = case.money(int(out, "amount_minor"));
    if out["day_given"] != json!(true) {
        headline.push_str(&match bills.len() {
            0 => format!(" No day was named, so this is for today, {paid_on}."),
            1 => format!(" No day was named, so this uses the bill's due date, {paid_on}."),
            _ => format!(" No day was named, so this uses the earliest due date, {paid_on}."),
        });
    }
    let mut labels = Vec::new();
    if bills.len() != 1 {
        let cite = |b: &Value| {
            let label = format!("{} {}", text(b, "vendor"), text(b, "number"));
            bill_cite(int(b, "id"), opt(b, "source_row_id"), label)
        };
        case.find(
            format!("The payment tried is {amount} on {paid_on}."),
            Some(int(out, "amount_minor")),
            Confidence::High,
            bills.iter().map(cite).collect(),
        );
    }
    for b in &bills {
        let unpaid = int(b, "unpaid_minor");
        let m = case.money(unpaid);
        let number = case.ident(text(b, "number"));
        let label = format!("{} {number}", text(b, "vendor")).trim().to_string();
        let due = case.date_of(b, "due_on");
        let twice = if int(b, "copies") > 1 {
            " It was imported more than once and is counted once."
        } else {
            ""
        };
        case.find(
            format!("{label}: {m} unpaid, due {due}.{twice}"),
            Some(unpaid),
            Confidence::High,
            vec![bill_cite(int(b, "id"), opt(b, "source_row_id"), label.clone())],
        );
        labels.push(if int(b, "copies") > 1 { format!("{number} (counted once)") } else { number });
    }
    match &bills[..] {
        [] => headline.push_str(&format!(
            " This treats {amount} as a payment on top of the bills already in the forecast."
        )),
        [one] => {
            let label = format!("{} {}", text(one, "vendor"), text(one, "number"));
            headline.push_str(&format!(" This is for {}", label.trim()));
            headline.push_str(if int(one, "copies") > 1 {
                ", imported more than once and counted once."
            } else {
                "."
            });
        }
        [first, ..] => {
            let n = case.count(bills.len(), "open bill", "open bills");
            headline.push_str(&format!(
                " This pays {n} from {} together: {}.",
                text(first, "vendor"),
                join_list(&labels)
            ));
        }
    }
    let disputed = list(&out["disputed"]).len();
    if disputed > 0 {
        let n = case.count(disputed, "disputed bill is", "disputed bills are");
        headline.push_str(&format!(" {n} left out."));
    }
    if let Some(name) = unknown {
        headline.push_str(&format!(" I have no vendor called “{name}”."));
    }
    case.draft.headline = headline;

    if let (Some(before), Some(after)) =
        (opt(out, "balance_before_minor"), opt(out, "balance_after_minor"))
    {
        let (a, b) = (case.money(before), case.money(after));
        case.find(
            format!(
                "On {paid_on} the expected balance is {a} without this payment and {b} after it."
            ),
            Some(after),
            Confidence::Medium,
            Vec::new(),
        );
    }
    if let Some(lowest) = opt(out, "lowest_after_minor") {
        let (l, on) = (case.money(lowest), case.date_of(out, "lowest_date"));
        case.find(
            format!("The lowest expected balance in the two weeks after it is {l} on {on}."),
            Some(lowest),
            Confidence::Medium,
            Vec::new(),
        );
    }
    let mut movements = list(&out["movements"]);
    movements.sort_by_key(|m| std::cmp::Reverse(int(m, "amount_minor").unsigned_abs()));
    for m in movements.iter().take(3) {
        let amount = int(m, "amount_minor");
        let shown = case.signed(amount);
        let on = case.date_of(m, "date");
        let label = text(m, "label").to_string();
        let sure = text(m, "certainty");
        let cites = match (kind_of(m), opt(m, "id")) {
            (Some(kind @ (RefKind::VendorBill | RefKind::Invoice)), Some(id)) => {
                vec![Cite { kind, id, source_row_id: None, label: label.clone() }]
            }
            _ => Vec::new(),
        };
        let sure = if sure == "confirmed" { "confirmed" } else { "an estimate" };
        case.find(
            format!("Also in the forecast: {label}, {shown} on {on}, {sure}."),
            Some(amount),
            Confidence::Medium,
            cites,
        );
    }
    case.alternative(
        "Money you are counting on arrives late",
        "Ask “What if our biggest client pays two weeks late?” to see the effect.".into(),
    );
    case.unsure(text(out, "caveat").to_string());
    case.draft.next_step = match verdict.as_str() {
        "yes" => "Check again if a large customer payment slips.",
        "tight" => "Consider paying after more money arrives, or ask the vendor for more time.",
        "no" => "Chase the largest overdue invoice first, or ask the vendor for a later date.",
        _ => {
            case.missing("A bank statement with balances, or an opening balance");
            "Import a bank statement with balances."
        }
    }
    .into();
    Ok(())
}

// --- What if -----------------------------------------------------------------------------

const WHAT_IF_HOW: &str = "Ask, for example, “What if our biggest client pays two weeks late?” \
                           or “What if inventory costs rise 15%?”.";

/// Words that mean a category without naming it.
const CATEGORY_WORDS: [(&str, &str); 10] = [
    ("inventory", "inventory|stock|ingredient|ingredients|flour"),
    ("payroll", "payroll|wages|wage|salaries|salary|staff"),
    ("rent", "rent|lease"),
    ("utilities", "utilities|utility|power|electricity|water"),
    ("software", "software|saas|subscription|subscriptions"),
    ("fees", "fee|fees"),
    ("marketing", "marketing|advertising|ads"),
    ("taxes", "tax|taxes"),
    ("insurance", "insurance"),
    ("equipment", "equipment|repair|repairs|maintenance"),
];

/// The spending category a question is about.
pub(super) fn category(case: &Case<'_>) -> ApiResult<Option<(i64, String)>> {
    let all: Vec<(i64, Option<String>, String)> = case.ctx.db.read(|c| {
        let mut stmt = c.prepare(
            "SELECT id, key, name FROM categories
             WHERE business_id = ?1 AND kind = 'expense' ORDER BY sort_order, id",
        )?;
        let rows = stmt
            .query_map([case.business_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    })?;
    let words = &case.read.words;
    let named = |name: &str| {
        let parts: Vec<String> = super::plan::words_of(name)
            .into_iter()
            .filter(|w| !matches!(w.as_str(), "and" | "costs" | "cost" | "other" | "spending"))
            .collect();
        !parts.is_empty() && parts.iter().all(|p| words.contains(p))
    };
    if let Some((id, _, name)) = all.iter().find(|c| named(&c.2)) {
        return Ok(Some((*id, name.clone())));
    }
    let key = CATEGORY_WORDS.iter().find(|k| case.read.has(k.1)).map(|k| k.0);
    Ok(all.iter().find(|c| c.1.as_deref() == key && key.is_some()).map(|c| (c.0, c.2.clone())))
}

pub(super) fn what_if(case: &mut Case<'_>) -> ApiResult<()> {
    let percent = parse::percent(&case.question);
    let delay = parse::delay(&case.question);
    let delay = delay.map(|d| if case.read.has("early|earlier|sooner") { -d } else { d });
    let bill = case.asked_bill()?;
    let invoices: Vec<(i64, String)> = case.ctx.db.read(|c| {
        let mut stmt =
            c.prepare("SELECT id, number FROM customer_invoices WHERE business_id = ?1")?;
        let rows = stmt
            .query_map([case.business_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    })?;
    let invoice = parse::numbered(&case.question, &invoices)
        .first()
        .copied()
        .or_else(|| case.context_id(RefKind::Invoice));
    let biggest = case.read.has("biggest|largest|top|main|best")
        && case.read.has("client|clients|customer|customers|account|payer");
    let customer = case
        .read
        .first_named(NameKind::Customer)
        .map(|n| (n.id, tools_clean(&n.name)))
        .or_else(|| case.context_id(RefKind::Customer).map(|id| (id, String::new())));
    let vendor = case
        .read
        .first_named(NameKind::Vendor)
        .map(|n| (n.id, tools_clean(&n.name)))
        .or_else(|| case.context_id(RefKind::Vendor).map(|id| (id, String::new())));
    let how_late = "Say how late, for example “two weeks late”.";
    let by_how_much = "Say by how much, in figures, such as 15%.";
    let sales = case.read.has("sales|revenue|takings");

    let mut intro = String::new();
    let mut cites = Vec::new();
    let (args, subject) = if biggest || customer.is_some() || invoice.is_some() {
        let Some(days) = delay else {
            case.ask_back("I need to know how late the payment would be.".into(), how_late);
            return Ok(());
        };
        let when = if days < 0 { "earlier" } else { "later" };
        let (n, days_word) = (days.unsigned_abs(), if days.abs() == 1 { "day" } else { "days" });
        case.draft.grounding.number(&n.to_string());
        if let Some(id) = invoice.filter(|_| !biggest) {
            let rows =
                case.rows("Open the invoice", "v_invoices", vec![f("id", "eq", json!(id))], None)?;
            let number = rows.first().map(|r| case.ident(text(r, "number"))).unwrap_or_default();
            cites.extend(rows.iter().map(super::invoice_cite));
            (
                json!({ "change": "customer_late", "invoice_id": id, "days": days }),
                format!("invoice {number} is paid {n} {days_word} {when}"),
            )
        } else {
            let (id, name) = if biggest {
                let out = case.tool("Find who owes the most", "invoice_priority", json!({}))?;
                let top = &out["biggest_by_open"];
                let Some(id) = opt(top, "id") else {
                    case.missing("A customer invoice list with unpaid invoices");
                    case.ask_back(
                        "No customer owes anything now, so there is no payment to delay.".into(),
                        "Import your customer invoice list.",
                    );
                    return Ok(());
                };
                let name = text(top, "customer").to_string();
                let m = case.money(int(top, "open_minor"));
                intro = format!("Your biggest customer by what they owe now is {name}, at {m}. ");
                (id, name)
            } else {
                customer.clone().unwrap_or_default()
            };
            let rows = case.rows(
                "Read what this customer owes",
                "v_invoices",
                vec![f("customer_id", "eq", json!(id)), f("open_minor", "gt", json!(0))],
                Some("due_on"),
            )?;
            let name = match rows.first() {
                Some(r) if name.is_empty() => text(r, "customer_name").to_string(),
                _ => name,
            };
            if rows.is_empty() {
                case.ask_back(
                    format!("{name} owes nothing on the imported invoices, so a late payment changes nothing."),
                    WHAT_IF_HOW,
                );
                return Ok(());
            }
            cites.extend(rows.iter().take(8).map(super::invoice_cite));
            (
                json!({ "change": "customer_late", "customer_id": id, "days": days }),
                format!("{name} pays {n} {days_word} {when}"),
            )
        }
    } else if let Some((_, name)) = vendor.as_ref().filter(|_| percent != Said::Nothing) {
        case.ask_back(
            format!("I can change the cost of a whole category, not of {name} alone."),
            "Ask, for example, “What if inventory costs rise 15%?”.",
        );
        return Ok(());
    } else if vendor.is_some() || bill.is_some() {
        let ids: Vec<i64> = match bill {
            Some(id) => vec![id],
            None => case
                .open_bills()?
                .iter()
                .filter(|b| Some(b.vendor_id) == vendor.as_ref().map(|v| v.0) && !b.disputed)
                .map(|b| b.id)
                .collect(),
        };
        if ids.is_empty() {
            case.ask_back(
                "There is no open bill to move for that vendor.".into(),
                "Check the Bills section.",
            );
            return Ok(());
        }
        let mut args = json!({ "change": "move_bill", "bill_ids": ids });
        let which = match (bill, &vendor) {
            (None, Some((_, name))) if !name.is_empty() => {
                format!("the open bills from {name}")
            }
            _ => "that bill".into(),
        };
        let verb = if ids.len() == 1 || bill.is_some() { "is" } else { "are" };
        match (parse::day(&case.question, case.as_of).0, delay) {
            (_, Some(days)) => {
                args["days"] = json!(days);
                let when = if days < 0 { "before" } else { "after" };
                let n =
                    case.count(usize::try_from(days.unsigned_abs()).unwrap_or(0), "day", "days");
                (args, format!("{which} {verb} paid {n} {when} the due date"))
            }
            (Said::Is(d), None) => {
                args["date"] = json!(iso(d));
                let on = case.date(d);
                (args, format!("{which} {verb} paid on {on}"))
            }
            _ => {
                case.ask_back(
                    "I need to know when the bill would be paid instead.".into(),
                    "Say a date, or how late, for example “two weeks late”.",
                );
                return Ok(());
            }
        }
    } else {
        let found = category(case)?;
        if found.is_none() && !sales {
            let headline = if delay.is_some() {
                "I could not tell whose payment you mean."
            } else {
                "I could not tell which cost or payment you mean to change."
            };
            case.ask_back(headline.into(), WHAT_IF_HOW);
            return Ok(());
        }
        let Said::Is(rate) = percent else {
            case.ask_back("I need to know by how much it would change.".into(), by_how_much);
            return Ok(());
        };
        if !(-1_000_000..=10_000_000).contains(&rate) {
            case.ask_back("That change is too large to try.".into(), by_how_much);
            return Ok(());
        }
        case.draft.grounding.ppm(rate);
        let shown = case.percent(rate).replace(".00%", "%");
        let direction = if rate < 0 { "fall" } else { "rise" };
        match found {
            Some((id, name)) => (
                json!({ "change": "cost_change", "category_id": id, "rate_ppm": rate }),
                format!(
                    "{name} costs {direction} {shown}{}",
                    if case.read.has("flour") { " (all of them, not flour alone)" } else { "" }
                ),
            ),
            None => (
                json!({ "change": "sales_change", "rate_ppm": rate }),
                format!("future sales {direction} {shown}"),
            ),
        }
    };
    if args["change"] == "move_bill" {
        for id in args["bill_ids"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
            let rows =
                case.rows("Open the bill", "v_bills", vec![f("id", "eq", json!(id))], None)?;
            cites.extend(rows.iter().map(|r| {
                let label = format!("{} {}", text(r, "vendor_name"), text(r, "number"));
                bill_cite(id, opt(r, "source_row_id"), label)
            }));
        }
    }
    let out = case.tool("Try the change on the cash forecast", "what_if", args)?;
    if out["available"] != json!(true) {
        case.unavailable(&out);
        case.draft.next_step = "Import a bank statement with balances.".into();
        return Ok(());
    }
    report_scenario(case, &out, &intro, &subject, cites);
    Ok(())
}

fn report_scenario(case: &mut Case<'_>, out: &Value, intro: &str, subject: &str, cites: Vec<Cite>) {
    let weeks =
        case.count(usize::try_from(int(out, "horizon_days") / 7).unwrap_or(0), "week", "weeks");
    let (before, after) = (int(out, "baseline_lowest_minor"), int(out, "scenario_lowest_minor"));
    let (before_text, after_text) = (case.money(before), case.money(after));
    let before_on = case.date_of(out, "baseline_lowest_date");
    let after_on = case.date_of(out, "scenario_lowest_date");
    let (end_before, end_after) =
        (int(out, "baseline_last_minor"), int(out, "scenario_last_minor"));
    let last_on = case.date_of(out, "last_date");
    let mut headline = format!("{intro}A scenario, not a promise: if {subject}, ");
    if int(out, "days_changed") == 0 {
        headline.push_str(&format!(
            "nothing in the next {weeks} of the forecast changes. The lowest expected balance \
             stays {before_text} on {before_on}."
        ));
        case.unsure(
            "Only payments the forecast has a date for can move. An overdue invoice with no \
             expected date is not in it.",
        );
    } else {
        if before == after && before_on == after_on {
            headline.push_str(&format!(
                "the lowest expected balance in the next {weeks} stays {before_text} on \
                 {before_on}."
            ));
        } else {
            headline.push_str(&format!(
                "the lowest expected balance in the next {weeks} goes from {before_text} on \
                 {before_on} to {after_text} on {after_on}."
            ));
        }
        if end_before != end_after {
            let (a, b) = (case.money(end_before), case.money(end_after));
            headline.push_str(&format!(" On {last_on} the balance would be {b} instead of {a}."));
        }
    }
    case.draft.headline = headline;
    case.find(
        format!("With the change, the lowest expected balance is {after_text} on {after_on}."),
        Some(after),
        Confidence::Medium,
        cites,
    );
    case.find(
        format!("Without it, it is {before_text} on {before_on}."),
        Some(before),
        Confidence::Medium,
        Vec::new(),
    );
    for change in list(&out["changes"]) {
        let (label, how) = (text(&change, "label"), text(&change, "how"));
        case.draft.grounding.app_sentence(how, case.as_of);
        case.find(format!("{label}. {how}."), None, Confidence::Medium, Vec::new());
    }
    let (a, b) =
        (int(out, "baseline_confirmed_lowest_minor"), int(out, "scenario_confirmed_lowest_minor"));
    let (a_text, b_text) = (case.money(a), case.money(b));
    let same =
        if a == b { format!("stays {a_text}") } else { format!("goes from {a_text} to {b_text}") };
    case.find(
        format!("If only confirmed money arrives, the lowest balance {same}."),
        Some(b),
        Confidence::Medium,
        Vec::new(),
    );
    let mut rests = Vec::new();
    if out["uses_card_averages"] == json!(true) {
        rests.push("card sales stay at their average for each day of the week".to_string());
    }
    if out["uses_payment_habits"] == json!(true) {
        rests.push("customers pay as late as they usually do".to_string());
    }
    if !rests.is_empty() {
        let rests = join_list(&rests);
        case.unsure(format!("This assumes {rests}. The cash section lists every assumption."));
    }
    case.unsure(text(out, "disclaimer").to_string());
    case.draft.next_step =
        "Nothing was saved. The cash section lets you try more changes and keep them.".into();
}

// --- Which invoice first -----------------------------------------------------------------

pub(super) fn chase_first(case: &mut Case<'_>) -> ApiResult<()> {
    let out = case.tool("Rank the unpaid invoices", "invoice_priority", json!({}))?;
    if out["available"] != json!(true) {
        case.unavailable(&out);
        case.draft.next_step = "Import your customer invoice list.".into();
        return Ok(());
    }
    let only = case.read.first_named(NameKind::Customer).map(|n| tools_clean(&n.name));
    let mut invoices = list(&out["invoices"]);
    if let Some(name) = &only {
        invoices.retain(|i| text(i, "customer") == name);
    }
    let (open, overdue) = (int(&out, "open_total_minor"), int(&out, "overdue_total_minor"));
    let (open_text, overdue_text) = (case.money(open), case.money(overdue));
    if invoices.is_empty() {
        let of = only.map_or_else(|| "No invoice".into(), |n| format!("No invoice from {n}"));
        case.ask_back(
            format!("{of} needs chasing now. Customers owe {open_text} in all, {overdue_text} of it past due."),
            "No action is needed.",
        );
        return Ok(());
    }
    let mut first_line = String::new();
    for (rank, i) in invoices.iter().take(5).enumerate() {
        let amount = int(i, "open_minor");
        let m = case.money(amount);
        let number = case.ident(text(i, "number"));
        let customer = text(i, "customer").to_string();
        let late = int(i, "days_late");
        let age = if late > 0 {
            let n = case.count(usize::try_from(late).unwrap_or(0), "day", "days");
            format!("{n} late")
        } else {
            format!("due {}", case.date_of(i, "due_on"))
        };
        let mut statement = format!("{number} from {customer}: {m} unpaid, {age}.");
        let mut why = age.clone();
        if day(i, "missed_promise_on").is_some() {
            let on = case.date_of(i, "missed_promise_on");
            statement.push_str(&format!(" A promise to pay on {on} was missed."));
            why.push_str(" and a promise was missed");
        }
        if let Some(usual) = opt(i, "usual_days_after_due") {
            case.draft.grounding.number(&usual.unsigned_abs().to_string());
            statement.push_str(&format!(" They usually pay {}.", days_phrase(usual)));
        }
        if let Some(waiting) = opt(i, "awaiting_minor") {
            let w = case.money(waiting);
            statement.push_str(&format!(
                " A deposit that may pay {w} of it is waiting for you to confirm."
            ));
        }
        if rank == 0 {
            first_line = format!("Chase {number} from {customer} first: {m}, {why}.");
        }
        let cite = Cite {
            kind: RefKind::Invoice,
            id: int(i, "id"),
            source_row_id: opt(i, "source_row_id"),
            label: format!("{number} {customer}"),
        };
        case.find(statement, Some(amount), Confidence::High, vec![cite]);
    }
    case.draft.headline = format!("{first_line} Customers owe {overdue_text} past due in all.");
    case.draft.next_step =
        "Open the invoice to write a reminder. The app never sends one itself.".into();
    case.alternative(
        "The money has arrived and is not matched yet",
        "Look at unexplained deposits before writing to the customer.".into(),
    );
    Ok(())
}

// --- Doubled bills and credits -----------------------------------------------------------

pub(super) fn doubled_bills(case: &mut Case<'_>) -> ApiResult<()> {
    let out =
        case.tool("Look for doubled bills and unused credits", "bill_duplicates", json!({}))?;
    let (groups, credits) = (list(&out["groups"]), list(&out["credits"]));
    let mut at_risk = 0;
    for g in &groups {
        let exposure = int(g, "exposure_minor");
        at_risk += exposure;
        let m = case.money(exposure);
        let records = list(&g["records"]);
        let cites: Vec<Cite> = records
            .iter()
            .filter_map(|r| {
                Some(Cite {
                    kind: kind_of(r)?,
                    id: int(r, "id"),
                    source_row_id: opt(r, "source_row_id"),
                    label: format!("{} {}", text(r, "vendor"), text(r, "description"))
                        .trim()
                        .to_string(),
                })
            })
            .collect();
        let statement = if text(g, "kind") == "bill" {
            let first = records.first().cloned().unwrap_or_default();
            let each = case.money(int(&first, "amount_minor"));
            let number = case.ident(text(&first, "description").trim_start_matches("Bill "));
            let times = case.count(records.len(), "time", "times");
            format!(
                "{} bill {number} of {each} is in your records {times}. Paying the copies too \
                 would cost {m} more than was billed.",
                text(&first, "vendor"),
            )
        } else {
            format!("{}.", text(g, "reason").trim_end_matches('.'))
        };
        case.find(statement, Some(exposure), Confidence::Medium, cites);
    }
    for c in &credits {
        let outstanding = int(c, "outstanding_minor");
        let m = case.money(outstanding);
        let number = case.ident(text(c, "number"));
        let on = case.date_of(c, "issued_on");
        let vendor = text(c, "vendor").to_string();
        let cite = Cite {
            kind: RefKind::VendorCredit,
            id: int(c, "id"),
            source_row_id: None,
            label: format!("{vendor} {number}").trim().to_string(),
        };
        case.find(
            format!("{vendor} credit {number} of {on}: {m} has not been used."),
            Some(outstanding),
            Confidence::High,
            vec![cite],
        );
    }
    let count = usize::try_from(int(&out, "group_count")).unwrap_or(0);
    let credit_count = usize::try_from(int(&out, "credit_count")).unwrap_or(0);
    let unused = case.count(credit_count, "vendor credit is", "vendor credits are");
    if count == 0 {
        case.draft.headline = match credit_count {
            0 => "No bill looks doubled and no vendor credit is waiting to be used.".into(),
            _ => format!("No bill looks doubled. {unused} waiting to be used."),
        };
        if case.rows("Check that there are bills", "v_bills", vec![], None)?.is_empty() {
            case.missing("A vendor bill list");
            case.draft.headline =
                "No vendor bills have been imported, so none can be compared.".into();
        }
    } else {
        let n = case.count(count, "thing looks", "things look");
        let mut headline = format!("{n} doubled or paid twice");
        if count == groups.len() {
            let m = case.money(at_risk);
            if groups.len() > 1 {
                case.lead(format!("At risk in all: {m}."), at_risk, Confidence::Medium, Vec::new());
            }
            headline.push_str(&format!(", with {m} at risk"));
        }
        case.draft.headline = format!("{headline}. {unused} not used yet.");
    }
    case.draft.next_step = if count == 0 && credit_count == 0 {
        "No action is needed.".into()
    } else {
        "Open the Bills section to mark a copy, or ask the vendor to credit or refund the extra."
            .into()
    };
    if count > 0 {
        case.alternative(
            "They are two real orders",
            "Two deliveries can cost the same. Check the delivery notes before marking one as a copy."
                .into(),
        );
    }
    Ok(())
}

// --- Why cash is tight -------------------------------------------------------------------

/// The largest rows behind one step of the bridge.
fn step_cites(case: &Case<'_>, key: &str, start: &str, end: &str) -> ApiResult<Vec<Cite>> {
    parse_iso(start)?;
    parse_iso(end)?;
    case.ctx.db.read(|c| {
        let biz = Biz::load(c, case.business_id)?;
        let Some(q) = bridge::step_rows(&biz, key, start, end) else { return Ok(Vec::new()) };
        let mut stmt = c.prepare(&format!(
            "SELECT kind, id, source_row_id, description, date FROM ({})
             ORDER BY abs(amount) DESC, date, kind, id LIMIT 4",
            q.sql
        ))?;
        let mut rows = stmt.query(rusqlite::params_from_iter(&q.params))?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let kind: String = r.get(0)?;
            if let Ok(kind) = serde_json::from_value(json!(kind)) {
                let label: Option<String> = r.get(3)?;
                out.push(Cite {
                    kind,
                    id: r.get(1)?,
                    source_row_id: r.get(2)?,
                    label: tools_clean(label.as_deref().unwrap_or("Record")),
                });
            }
        }
        Ok(out)
    })
}

pub(super) fn cash_why(case: &mut Case<'_>) -> ApiResult<()> {
    let period = if case.read.has("last_month") {
        "last_month"
    } else if case.read.has("quarter") {
        "quarter"
    } else if case.read.has("year") {
        "year"
    } else {
        "month"
    };
    let out = case.tool("Work out why cash moved", "cash_bridge", json!({ "period": period }))?;
    if out["available"] != json!(true) {
        case.unavailable(&out);
        case.draft.next_step = "Import bank statements with balances, and your sales.".into();
        return Ok(());
    }
    let (start, end) = (text(&out, "start").to_string(), text(&out, "end").to_string());
    let mut steps = list(&out["steps"]);
    // What took cash comes first, the largest first.
    steps.sort_by_key(|s| int(s, "amount_minor"));
    let drains: Vec<(String, i64)> = steps
        .iter()
        .filter(|s| int(s, "amount_minor") < 0)
        .take(3)
        .map(|s| (text(s, "label").to_string(), int(s, "amount_minor")))
        .collect();
    for s in steps.iter().filter(|s| int(s, "amount_minor") != 0) {
        let amount = int(s, "amount_minor");
        let m = case.signed(amount);
        let cites = step_cites(case, text(s, "key"), &start, &end)?;
        case.find(
            format!("{}: {m}. {}.", text(s, "label"), text(s, "explanation")),
            Some(amount),
            Confidence::High,
            cites,
        );
    }
    let headline = text(&out, "headline").to_string();
    case.draft.grounding.app_sentence(&headline, case.as_of);
    let (from, to) = (int(&out, "start_cash_minor"), int(&out, "end_cash_minor"));
    let change = to - from;
    let (from, to) = (case.money(from), case.money(to));
    let moved = case.signed(change);
    case.lead(
        format!("Cash went from {from} to {to}: {moved}."),
        change,
        Confidence::High,
        Vec::new(),
    );
    let mut said = format!("{headline} The balance went from {from} to {to}.");
    if !drains.is_empty() {
        let parts: Vec<String> = drains
            .iter()
            .map(|(label, amount)| {
                let m = case.money(-amount);
                format!("{} ({m})", label.to_lowercase())
            })
            .collect();
        said.push_str(&format!(" The biggest pulls on cash: {}.", join_list(&parts)));
    }
    case.draft.headline = said;
    for gap in list(&out["missing"]) {
        if let Some(gap) = gap.as_str() {
            case.missing(gap);
        }
    }
    if parse_iso(&end)? == case.as_of && period != "last_month" {
        case.unsure("This period is still running, so later money in and out is not counted yet.");
    }
    case.alternative(
        "The money is on its way rather than gone",
        "Card payouts and invoices raised late in the period reach the bank afterwards.".into(),
    );
    case.draft.next_step =
        "Chase overdue invoices, then look at the largest cost listed below.".into();
    Ok(())
}
