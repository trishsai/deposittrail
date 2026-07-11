//! Morning brief: the home-screen facts as sentences, each linked to its rows.
//!
//! The wording is produced by rules. `ai_text` stays empty: the local model's validated
//! wording belongs to the investigator, which does not expose it here yet.
//!
//! Owner: package E.

use crate::api::types::{
    Avail, Brief, BriefFact, BriefReq, Dashboard, DashboardReq, Drill, Money, RowSet,
};
use crate::context::Ctx;
use crate::error::ApiResult;

fn fact(code: &str, text: String, amount: Option<Money>, drill: Option<Drill>) -> BriefFact {
    BriefFact { code: code.into(), text, amount, drill }
}

fn missing<T>(code: &str, value: &Avail<T>) -> Option<BriefFact> {
    match value {
        Avail::NotAvailable { reason, needs } => {
            let needs = if needs.is_empty() {
                String::new()
            } else {
                format!(". Import: {}", needs.join(", "))
            };
            Some(fact(code, format!("{reason}{needs}."), None, None))
        }
        Avail::Ok { .. } => None,
    }
}

fn plural(n: i64, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn facts(d: &Dashboard) -> Vec<BriefFact> {
    let mut out = Vec::new();
    if let Some(days) = d.freshness.stale_days.filter(|&n| n > 1) {
        let through = d.freshness.bank_through.clone().unwrap_or_default();
        out.push(fact(
            "stale_data",
            format!("Bank records end on {through}, {days} days before today."),
            None,
            None,
        ));
    }
    if let Avail::Ok { data } = &d.cash_available {
        let left_out = if data.missing.is_empty() {
            String::new()
        } else {
            format!(" No balance is known for {}.", data.missing.join(", "))
        };
        out.push(fact(
            "cash_available",
            format!("{} was available as of {}.{left_out}", data.amount, data.as_of),
            Some(data.amount.clone()),
            Some(data.drill.clone()),
        ));
    }
    out.extend(missing("cash_unavailable", &d.cash_available));
    out.extend(missing("coming_in_unavailable", &d.coming_in));
    out.extend(missing("due_soon_unavailable", &d.due_soon));
    out.extend(missing("unexplained_unavailable", &d.unexplained));
    if let Avail::Ok { data } = &d.coming_in {
        let next = data
            .next_date
            .as_ref()
            .map_or_else(String::new, |n| format!(" The next is expected {n}."));
        out.push(fact(
            "coming_in",
            format!("{} is expected but not yet in the bank.{next}", data.amount),
            Some(data.amount.clone()),
            Some(data.drill.clone()),
        ));
    }
    if let Avail::Ok { data } = &d.due_soon {
        out.push(fact(
            "due_soon",
            format!(
                "{} across {} is due in the next {} days.",
                data.amount,
                plural(data.count, "payment"),
                data.window_days
            ),
            Some(data.amount.clone()),
            Some(data.drill.clone()),
        ));
    }
    if let Avail::Ok { data } = &d.unexplained
        && data.count > 0
    {
        out.push(fact(
            "unexplained",
            format!("{} in {} is unexplained.", data.amount, plural(data.count, "item")),
            Some(data.amount.clone()),
            Some(data.drill.clone()),
        ));
    }
    if let Some(week) = &d.collision_week {
        out.push(fact(
            "collision_week",
            format!("Week of {}: {}", week.week_start, week.summary),
            Some(week.obligations.clone()),
            Some(week.drill.clone()),
        ));
    }
    for item in d.priority_items.iter().take(3) {
        out.push(fact(
            "priority",
            format!("{}. {}", item.title.trim_end_matches('.'), item.reason),
            item.amount.clone(),
            Some(Drill::rows(d.business_id, RowSet::Records { refs: vec![item.r#ref] })),
        ));
    }
    out
}

/// Op `brief_get`. Morning brief facts and rule text; optional validated AI wording.
pub fn get(ctx: &Ctx, req: BriefReq) -> ApiResult<Brief> {
    let dashboard = crate::dashboard::get(
        ctx,
        DashboardReq { business_id: req.business_id, period: None, route_ref: None },
    )?;
    let facts = facts(&dashboard);
    let mut sentences = vec![format!("{}.", dashboard.headline.text)];
    sentences.extend(facts.iter().map(|f| f.text.clone()));
    Ok(Brief {
        as_of: dashboard.as_of,
        freshness: dashboard.freshness,
        rule_text: sentences.join(" "),
        facts,
        ai_text: None,
        ai_model: None,
    })
}
