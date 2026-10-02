//! What was spent, when cash runs low and what stock needs ordering. Like [`super::ask`], each
//! reads through a tool that adds up the same rows a screen does.

use serde_json::{Value, json};

use super::ask::{category, list};
use super::parse;
use super::plan::NameKind;
use super::{Case, Cite, day, int, join_list, opt, text};
use crate::api::types::Confidence;
use crate::error::ApiResult;

/// The cash screen looks this far ahead, so the figures are the same.
const CASH_DAYS: u32 = 42;

/// The period asked about by the name the tool knows, or nothing when it is a span of days or
/// weeks that cannot be totaled.
fn period(case: &Case<'_>) -> Option<String> {
    let read = &case.read;
    let name = if read.has("last_month|previous_month") {
        "last_month"
    } else if read.has("last_quarter|previous_quarter") {
        "last_quarter"
    } else if read.has("last_year|previous_year") {
        "last_year"
    } else if read.has("quarter") {
        "quarter"
    } else if read.has("year|annually") {
        "year"
    } else if let Some(m) = parse::month_named(&case.question) {
        // The latest one that has begun.
        let year = case.as_of.year() - i16::from(m > case.as_of.month());
        return Some(format!("{year}-{m:02}"));
    } else if read.has("day|days|today|yesterday|week|weeks|weekend|tomorrow") {
        return None;
    } else {
        "month"
    };
    Some(name.into())
}

/// Who the money went to, in the owner's words, when no record goes by that name.
fn payee(case: &Case<'_>) -> Option<String> {
    const LEAD: [&str; 8] = ["on", "with", "at", "to", "paid", "pay", "for", "from"];
    const SKIP: [&str; 5] = ["the", "our", "my", "a", "an"];
    const STOP: [&str; 24] = [
        "in",
        "this",
        "last",
        "during",
        "since",
        "so",
        "per",
        "each",
        "every",
        "over",
        "and",
        "or",
        "total",
        "month",
        "quarter",
        "year",
        "previous",
        "far",
        "most",
        "everything",
        "anything",
        "all",
        "bills",
        "it",
    ];
    let words = &case.read.typed;
    words.iter().enumerate().filter(|(_, w)| LEAD.contains(&w.as_str())).find_map(|(at, _)| {
        let name: Vec<&str> = words[at + 1..]
            .iter()
            .map(String::as_str)
            .skip_while(|w| SKIP.contains(w))
            .take_while(|w| !STOP.contains(w) && !LEAD.contains(w) && !w.starts_with('@'))
            .filter(|w| parse::month_named(w).is_none())
            .take(3)
            .collect();
        (!name.is_empty()).then(|| name.join(" "))
    })
}

pub(super) fn spent(case: &mut Case<'_>) -> ApiResult<()> {
    let Some(period) = period(case) else {
        case.draft.headline = "I can add up a month, a quarter or a year, not those days.".into();
        case.draft.next_step =
            "Ask, for example, “How much did we spend on payroll last month?”.".into();
        return Ok(());
    };
    let mut args = json!({ "period": period });
    let vendor = case.read.first_named(NameKind::Vendor).map(|n| (n.id, n.name.clone()));
    let processor = case.read.first_named(NameKind::Processor).map(|n| (n.id, n.name.clone()));
    let clean = |name: &str| crate::agent::tools::clean(name, 60);
    let on = if let Some((id, name)) = &vendor {
        args["vendor_id"] = json!(id);
        format!(" with {}", clean(name))
    } else if let Some((id, name)) = &processor {
        args["processor_id"] = json!(id);
        format!(" with {}", clean(name))
    } else if let Some((id, name)) = category(case)? {
        args["category_id"] = json!(id);
        format!(" on {}", clean(&name))
    } else if let Some(name) = payee(case) {
        args["payee"] = json!(name);
        format!(" with “{name}”")
    } else {
        String::new()
    };
    let out = case.tool("Add up the payments", "spending", args)?;
    if out["available"] != json!(true) {
        case.unavailable(&out);
        case.missing("A bank or card statement");
        case.draft.next_step = "Import a bank or card statement.".into();
        return Ok(());
    }
    let begun = day(&out, "records_begin");
    if begun.zip(day(&out, "end")).is_some_and(|(first, end)| first > end) {
        let (first, end) = (case.date_of(&out, "records_begin"), case.date_of(&out, "end"));
        case.missing("A bank or card statement for those days");
        case.draft.headline =
            format!("Cannot tell. The imported records begin on {first}, after {end}.");
        case.draft.next_step = "Import an older statement.".into();
        return Ok(());
    }
    let from = case.date_of(&out, if begun.is_some() { "records_begin" } else { "start" });
    let to = case.date_of(&out, "end");
    let total = int(&out, "total_minor");
    let mut said = if total == 0 {
        format!("The imported records show nothing spent{on} from {from} to {to}.")
    } else {
        let m = case.money(total);
        format!("You spent {m}{on} from {from} to {to}.")
    };
    if case.read.has("flour") && on.ends_with("Inventory") {
        said.push_str(" That is all inventory, not flour alone.");
    } else if case.read.has("subscription|subscriptions") {
        said.push_str(" Subscriptions lists every charge that repeats.");
    }
    let whole = on.is_empty();
    let by_name = on.contains(" with ");
    let parts = list(&out[if whole { "categories" } else { "payees" }]);
    if whole && !parts.is_empty() {
        let most: Vec<String> = parts
            .iter()
            .take(3)
            .map(|p| {
                let m = case.money(int(p, "amount_minor"));
                format!("{} ({m})", text(p, "name"))
            })
            .collect();
        said.push_str(&format!(" The most went on {}.", join_list(&most)));
    }
    if let Some(before) = opt(&out["before"], "total_minor").filter(|b| *b != 0 || total != 0) {
        let (from, to) =
            (case.date_of(&out["before"], "start"), case.date_of(&out["before"], "end"));
        let m = case.money(before);
        said.push_str(&format!(" From {from} to {to} it was {m}."));
    }
    if parts.len() > 1 {
        let m = case.money(total);
        case.find(format!("In all: {m}."), Some(total), Confidence::High, Vec::new());
    }
    for p in &parts {
        let amount = int(p, "amount_minor");
        let m = case.money(amount);
        let n = usize::try_from(int(p, "count")).unwrap_or(0);
        let fees = p["fees"] == json!(true);
        let n = if fees {
            case.count(n, "charge", "charges")
        } else {
            case.count(n, "payment", "payments")
        };
        let name = text(p, "name").to_string();
        let cites: Vec<Cite> = list(&p["records"])
            .iter()
            .filter_map(|r| {
                Some(Cite {
                    kind: super::ask::kind_of(r)?,
                    id: int(r, "id"),
                    source_row_id: opt(r, "source_row_id"),
                    label: name.clone(),
                })
            })
            .collect();
        let shown = match cites.len() {
            few if few > 1 && int(p, "count") > i64::try_from(few).unwrap_or(0) => {
                format!(" The {few} largest are below.")
            }
            _ => String::new(),
        };
        case.find(format!("{name}: {m}, {n}.{shown}"), Some(amount), Confidence::High, cites);
    }
    let loose = int(&out, "uncategorized_minor");
    if whole && loose != 0 {
        let m = case.money(loose);
        case.unsure(format!("{m} of it has no category yet."));
    } else if !by_name && loose != 0 {
        let m = case.money(loose);
        case.unsure(format!(
            "{m} spent in these days has no category yet, so some may belong here."
        ));
    }
    if let Some(first) = day(&out, "records_begin") {
        let first = case.date(first);
        case.unsure(format!(
            "The imported records begin on {first}, so this is not the whole period."
        ));
    }
    if by_name {
        case.unsure("Payments are found by the name on the bank line. One written another way is not counted.");
    }
    case.alternative(
        "Bills not paid yet are not spending",
        "This adds up money that left your bank and cards, and fees taken out of payouts. \
         Transfers between your own accounts are left out."
            .into(),
    );
    case.draft.headline = said;
    case.draft.next_step = if whole {
        "Open Spending on the overview to see the payments in each category.".into()
    } else if parts.is_empty() && by_name {
        "Check how the name is written on your bank statement.".into()
    } else if parts.is_empty() {
        "Check that the statements for those days are imported.".into()
    } else {
        "Open a payment below to check it, or change its category if it is in the wrong one.".into()
    };
    Ok(())
}

pub(super) fn cash_left(case: &mut Case<'_>) -> ApiResult<()> {
    let out = case.tool(
        "Project the cash balance",
        "cash_outlook",
        json!({ "horizon_days": CASH_DAYS }),
    )?;
    if out["available"] != json!(true) {
        case.unavailable(&out);
        case.draft.next_step = "Import a bank statement with balances.".into();
        return Ok(());
    }
    let days = list(&out["days"]);
    let lowest = |key: &str| {
        let day_of = days.iter().filter_map(|d| Some((day(d, "date")?, int(d, key))));
        day_of.min_by_key(|d| d.1)
    };
    let under = |key: &str| days.iter().find(|d| int(d, key) < 0).and_then(|d| day(d, "date"));
    let (Some((low_on, low)), Some((usual_on, usual))) =
        (lowest("low_minor"), lowest("expected_minor"))
    else {
        case.missing("A bank statement with balances");
        case.draft.headline = "Cannot tell. There is no forecast yet.".into();
        case.draft.next_step = "Import a bank statement with balances.".into();
        return Ok(());
    };
    let last = days.last().and_then(|d| day(d, "date")).unwrap_or(case.as_of);
    let last = case.date(last);
    let opening = int(&out, "opening_minor");
    let held = opt(&out, "held_minor").unwrap_or(opening);
    let (held_text, opening_text) = (case.money(held), case.money(opening));
    let now = if held == opening {
        format!("You have {held_text} available now.")
    } else {
        // A reserve such as savings is money, and the forecast does not spend it.
        let from = text(&out, "opening_accounts").to_lowercase();
        format!(
            "You have {held_text} in the bank. The forecast starts from the {opening_text} in \
             {from} and leaves savings alone."
        )
    };
    let (low_text, usual_text) = (case.money(low), case.money(usual));
    let (low_day, usual_day) = (case.date(low_on), case.date(usual_on));
    let ahead = match (under("expected_minor"), under("low_minor")) {
        (Some(on), _) => {
            let on = case.date(on);
            format!(
                "The balance is expected to go below zero on {on} and reach {usual_text} on {usual_day}."
            )
        }
        (None, Some(on)) => {
            let on = case.date(on);
            format!(
                "It is expected to stay at {usual_text} or more through {last}. If only confirmed \
                 money arrives, it goes below zero on {on} and reaches {low_text} on {low_day}."
            )
        }
        (None, None) => format!(
            "It stays at {low_text} or more through {last}, even if only confirmed money arrives."
        ),
    };
    case.draft.headline = format!("{now} {ahead}");
    case.find(
        format!(
            "With the income usually expected, the lowest balance is {usual_text} on {usual_day}."
        ),
        Some(usual),
        Confidence::Medium,
        Vec::new(),
    );
    case.find(
        format!("If only confirmed money arrives, the lowest balance is {low_text} on {low_day}."),
        Some(low),
        Confidence::Medium,
        Vec::new(),
    );
    case.unsure(
        "The projection rests on the assumptions listed in the cash section; it is not a promise.",
    );
    case.draft.next_step = if low < 0 {
        "Chase the largest unpaid invoice, and look at that week on the cash calendar.".into()
    } else {
        "No action is needed for cash now.".into()
    };
    Ok(())
}

/// A quantity as the stock screen writes it: 1,320 or 852.5.
fn amount(case: &mut Case<'_>, micro: i64) -> String {
    let plain = case.quantity(micro);
    let (whole, frac) = plain.split_once('.').map_or((plain.as_str(), None), |p| (p.0, Some(p.1)));
    let whole = whole.parse().map_or_else(|_| whole.to_string(), crate::money::grouped);
    frac.map_or(whole.clone(), |f| format!("{whole}.{f}"))
}

pub(super) fn stock(case: &mut Case<'_>) -> ApiResult<()> {
    let out = case.tool("Read stock counts and use", "stock", json!({}))?;
    if out["available"] != json!(true) {
        case.unavailable(&out);
        case.draft.next_step = "Import a stock count and sales with the items sold.".into();
        return Ok(());
    }
    let all = list(&out["items"]);
    // Items the question names: "flour" is every flour.
    let named: Vec<Value> = all
        .iter()
        .filter(|i| {
            let words = super::plan::words_of(text(i, "name"));
            words.iter().any(|w| {
                w.len() > 3
                    && case
                        .read
                        .typed
                        .iter()
                        .any(|t| t == w || t.trim_end_matches('s') == w.trim_end_matches('s'))
            })
        })
        .cloned()
        .collect();
    let asked = !named.is_empty();
    let items = if asked { named } else { all };
    let costs: Vec<Option<i64>> = items
        .iter()
        .filter(|i| opt(i, "order_micro").is_some_and(|q| q > 0))
        .map(|i| opt(i, "cost_minor"))
        .collect();
    let cost: i64 = costs.iter().flatten().sum();
    let mut order = String::new();
    if items.len() > 1 && cost > 0 {
        let least = if costs.iter().any(Option::is_none) { "at least" } else { "about" };
        let m = case.money(cost);
        order = format!("Bringing all of it back to 4 weeks of use costs {least} {m}.");
        case.find(order.clone(), Some(cost), Confidence::Medium, Vec::new());
    }
    let mut lines = Vec::new();
    for i in items.iter().take(12) {
        let unit = match text(i, "unit") {
            "each" | "" => String::new(),
            u => format!(" {u}"),
        };
        let name = text(i, "name").to_string();
        let have = amount(case, int(i, "on_hand_micro"));
        let counted = case.date_of(i, "counted_on");
        let mut line = format!("{name}: {have}{unit} counted {counted}");
        let mut gone = false;
        let until = day(i, "lasts_until");
        if let (Some(weekly), Some(until)) = (opt(i, "weekly_micro"), until) {
            let (weekly, on) = (amount(case, weekly), case.date(until));
            gone = until <= case.as_of;
            line.push_str(&format!(", about {weekly}{unit} used a week"));
            line.push_str(&if gone {
                ", so it may be gone already".to_string()
            } else {
                format!(", so it lasts until about {on}")
            });
        } else {
            line.push_str(". Its use is not known");
        }
        line.push('.');
        if let Some(order) = opt(i, "order_micro").filter(|q| *q > 0) {
            let q = amount(case, order);
            line.push_str(&format!(" About {q}{unit} brings it back to 4 weeks"));
            if let Some(cost) = opt(i, "cost_minor") {
                let m = case.money(cost);
                line.push_str(&format!(", for about {m}"));
            }
            line.push('.');
        }
        case.find(line.clone(), opt(i, "cost_minor"), Confidence::Medium, Vec::new());
        lines.push((name, until, gone, line));
    }
    case.draft.headline = match &lines[..] {
        [] => "No stock count has been imported.".into(),
        [one] => one.3.clone(),
        _ => {
            let first: Vec<String> = lines
                .iter()
                .filter_map(|l| {
                    let on = case.date(l.1?);
                    let when =
                        if l.2 { "may be gone".to_string() } else { format!("until about {on}") };
                    Some(format!("{} ({when})", l.0))
                })
                .take(if asked { lines.len() } else { 3 })
                .collect();
            let lead = if asked { "Stock lasts" } else { "What runs out first" };
            let lead = if first.is_empty() {
                "Its use is not known.".to_string()
            } else {
                format!("{lead}: {}.", join_list(&first))
            };
            format!("{lead} {order}").trim().to_string()
        }
    };
    case.unsure("This assumes stock is used as fast as in the last 8 weeks. It leaves out deliveries since the count.");
    case.draft.next_step =
        "Check the shelf, then order. Money out has the list under Stock.".into();
    Ok(())
}
