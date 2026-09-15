//! Morning brief: the home-screen facts as sentences, each linked to its rows.
//!
//! The wording is produced by rules. When asked, a local model words the same facts and
//! `brief/wording.rs` keeps only what they support.

use crate::api::types::{
    AccountBalance, Avail, Brief, BriefFact, BriefReq, CashAvailable, Dashboard, DashboardReq,
    Drill, Money, RowSet,
};
use crate::context::Ctx;
use crate::dates::parse_iso;
use crate::error::ApiResult;
use jiff::civil::Date;
use std::time::Duration;

mod wording;

/// The longest a brief waits for the local model, starting it included.
const MODEL_LIMIT: Duration = Duration::from_secs(60);

/// Lowercases a leading article, so "A bank statement" can follow "import".
fn decapital(need: &str) -> String {
    match need.split_once(' ') {
        Some((article @ ("A" | "An"), rest)) => format!("{} {rest}", article.to_lowercase()),
        _ => need.to_string(),
    }
}

fn fact(code: &str, text: String, amount: Option<Money>, drill: Option<Drill>) -> BriefFact {
    BriefFact { code: code.into(), text, amount, drill }
}

fn missing<T>(code: &str, value: &Avail<T>) -> Option<BriefFact> {
    match value {
        Avail::NotAvailable { reason, needs } => {
            let needs = if needs.is_empty() {
                String::new()
            } else {
                // "To see it, import a bank statement."
                let wanted: Vec<String> = needs.iter().map(|n| decapital(n)).collect();
                format!(". To see it, import {}", wanted.join(" and "))
            };
            Some(fact(code, format!("{reason}{needs}."), None, None))
        }
        Avail::Ok { .. } => None,
    }
}

/// A date as a person would say it: `Monday, December 14`.
fn spoken(date: Date) -> String {
    date.strftime("%A, %B %-d").to_string()
}

fn spoken_iso(date: &str) -> String {
    parse_iso(date).map_or_else(|_| date.to_string(), spoken)
}

/// How fresh the records are. It comes before anything that depends on them.
fn freshness_fact(d: &Dashboard) -> Option<BriefFact> {
    let through = spoken_iso(d.freshness.bank_through.as_deref()?);
    let old = d.freshness.stale_days.is_some_and(|n| n > 1);
    Some(if old {
        fact(
            "stale_data",
            format!("The bank records stop at {through}, so later money is not shown."),
            None,
            None,
        )
    } else {
        fact("freshness", format!("The bank records run through {through}."), None, None)
    })
}

/// The one thing to do first.
fn today_fact(d: &Dashboard) -> Option<BriefFact> {
    let item = d.priority_items.first()?;
    let action = item.action_label.as_str();
    let mut chars = action.chars();
    let action = chars.next().map(|c| c.to_lowercase().chain(chars).collect::<String>())?;
    Some(fact(
        "today",
        format!("Start today here: {action}."),
        None,
        Some(Drill::rows(d.business_id, RowSet::Records { refs: vec![item.r#ref] })),
    ))
}

/// Accounts are rarely exported on the same day, so a total of them has no single date.
fn available(cash: &CashAvailable) -> String {
    let on = |a: &AccountBalance| spoken_iso(&a.as_of);
    match cash.accounts.as_slice() {
        [a, rest @ ..] if rest.iter().any(|b| b.as_of != a.as_of) => {
            let each =
                cash.accounts.iter().map(|a| format!("{} in {} on {}", a.amount, a.name, on(a)));
            format!("{} is available: {}.", cash.amount, each.collect::<Vec<_>>().join("; "))
        }
        _ => format!("You had {} available on {}.", cash.amount, spoken_iso(&cash.as_of)),
    }
}

fn facts(d: &Dashboard) -> Vec<BriefFact> {
    let mut out: Vec<BriefFact> = freshness_fact(d).into_iter().collect();
    if let Avail::Ok { data } = &d.cash_available {
        out.push(fact(
            "cash_available",
            available(data),
            Some(data.amount.clone()),
            Some(data.drill.clone()),
        ));
        if !data.missing.is_empty() {
            out.push(fact(
                "balance_unknown",
                format!("No balance is known for {}.", data.missing.join(" or ")),
                None,
                None,
            ));
        }
    }
    out.extend(missing("cash_unavailable", &d.cash_available));
    out.extend(missing("coming_in_unavailable", &d.coming_in));
    out.extend(missing("due_soon_unavailable", &d.due_soon));
    out.extend(missing("unexplained_unavailable", &d.unexplained));
    if let Avail::Ok { data } = &d.coming_in {
        let next = data
            .next_date
            .as_deref()
            .map_or_else(String::new, |n| format!(" The next is expected {}.", spoken_iso(n)));
        let text = if data.late.minor == 0 {
            format!("{} is on its way to you.{next}", data.amount)
        } else if data.late == data.amount {
            format!("You are owed {}. It is late.{next}", data.amount)
        } else {
            format!(
                "{} is owed to you or on its way. {} of it is late.{next}",
                data.amount, data.late
            )
        };
        out.push(fact("coming_in", text, Some(data.amount.clone()), Some(data.drill.clone())));
    }
    if let Avail::Ok { data } = &d.due_soon {
        out.push(fact(
            "due_soon",
            format!("Bills due in the next two weeks come to {}.", data.amount),
            Some(data.amount.clone()),
            Some(data.drill.clone()),
        ));
    }
    if let Some(status) = &d.deposit_status
        && status.suggested.count > 0
    {
        let n = status.suggested.count;
        let text = if n == 1 {
            format!(
                "One deposit of {} has a suggested match waiting for you.",
                status.suggested.amount
            )
        } else {
            format!(
                "{n} deposits totaling {} have suggested matches waiting for you.",
                status.suggested.amount
            )
        };
        out.push(fact(
            "suggested",
            text,
            Some(status.suggested.amount.clone()),
            Some(status.suggested.drill.clone()),
        ));
    }
    if let Avail::Ok { data } = &d.unexplained
        && data.count > 0
    {
        out.push(fact(
            "unexplained",
            format!("Money in the bank still to be explained comes to {}.", data.amount),
            Some(data.amount.clone()),
            Some(data.drill.clone()),
        ));
    }
    if let Some(week) = &d.collision_week {
        out.push(fact(
            "collision_week",
            format!(
                "The week of {} is tight, with payments of {} falling due.",
                spoken_iso(&week.week_start),
                week.obligations
            ),
            Some(week.obligations.clone()),
            Some(week.drill.clone()),
        ));
    }
    for item in d.priority_items.iter().take(3) {
        out.push(fact(
            "priority",
            format!("{}.", item.title.trim_end_matches('.')),
            item.amount.clone(),
            Some(Drill::rows(d.business_id, RowSet::Records { refs: vec![item.r#ref] })),
        ));
    }
    out.extend(today_fact(d));
    out
}

/// Op `brief_get`. Morning brief facts and rule text; optional validated AI wording.
pub fn get(ctx: &Ctx, req: BriefReq) -> ApiResult<Brief> {
    get_within(ctx, req, MODEL_LIMIT)
}

/// [`get`] with another limit on the model, so tests need not wait a minute.
pub fn get_within(ctx: &Ctx, req: BriefReq, limit: Duration) -> ApiResult<Brief> {
    let dashboard = crate::dashboard::get(
        ctx,
        DashboardReq { business_id: req.business_id, period: None, route_ref: None },
    )?;
    let facts = facts(&dashboard);
    // Freshness first, then the headline, the facts, and what to do today.
    let lead = facts.iter().take_while(|f| matches!(f.code.as_str(), "freshness" | "stale_data"));
    let lead = lead.count();
    let mut sentences: Vec<String> = facts[..lead].iter().map(|f| f.text.clone()).collect();
    sentences.push(format!("{}.", dashboard.headline.text));
    sentences.extend(facts[lead..].iter().map(|f| f.text.clone()));
    let (mut ai_text, mut ai_model, mut ai_note) = (None, None, None);
    if req.use_model == Some(true) {
        match wording::word(ctx, &dashboard, &facts, limit)? {
            Ok((text, model)) => (ai_text, ai_model) = (Some(text), Some(model)),
            Err(why) => ai_note = Some(why),
        }
    }
    Ok(Brief {
        as_of: dashboard.as_of,
        freshness: dashboard.freshness,
        rule_text: sentences.join(" "),
        facts,
        ai_text,
        ai_model,
        ai_note,
    })
}
