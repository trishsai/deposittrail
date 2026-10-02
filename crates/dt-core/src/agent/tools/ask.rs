//! The tools behind the owner's plain questions. Each one calls the function a screen calls
//! and reports what it returned. None of them writes: a what-if is applied to a forecast in
//! memory and nothing is saved.

use std::collections::{BTreeMap, HashMap};

use jiff::ToSpan;
use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{args, clean};
use crate::agent::rules::plan;
use crate::api::types::{
    Adjustment, AssumptionKind, Avail, BridgeReq, BusinessIdReq, CanPay, CanPayReq,
    CustomersListReq, IdReq, InvoiceSummary, PageReq, PeriodKind, PeriodSelector, PromiseStatus,
    RefKind, ScenarioApplyReq,
};
use crate::cash::{Biz, items, scenario};
use crate::categories;
use crate::context::Ctx;
use crate::dates::{add_days, parse_iso};
use crate::error::{ApiError, ApiResult};
use crate::support::Row;

/// The horizon the cash screen uses, so a what-if shows the same figures as the screen.
const SCENARIO_DAYS: u32 = 42;
const MAX_LIST: usize = 8;

fn unavailable(reason: impl Into<String>) -> Value {
    json!({ "available": false, "reason": reason.into(), "needs": [] })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PayArgs {
    bill_id: Option<i64>,
    vendor_id: Option<i64>,
    amount_minor: Option<i64>,
    date: Option<String>,
}

fn bill_json(b: &items::Bill) -> Value {
    json!({
        "id": b.id,
        "vendor": clean(&b.vendor, 60),
        "number": b.number.as_deref().map(|n| clean(n, 40)),
        "unpaid_minor": b.unpaid,
        "due_on": b.due_on.to_string(),
        "copies": b.copies,
        "disputed": b.disputed,
        "source_row_id": b.source_row_id,
    })
}

/// The bill itself, or the copy that is counted when this one was imported twice.
fn counted<'a>(
    conn: &Connection,
    business_id: i64,
    bills: &'a [items::Bill],
    id: i64,
) -> ApiResult<Option<&'a items::Bill>> {
    if let Some(b) = bills.iter().find(|b| b.id == id) {
        return Ok(Some(b));
    }
    let original: Option<(i64, Option<String>, i64)> = conn
        .query_row(
            "SELECT vendor_id, number_norm, amount_minor FROM vendor_bills
             WHERE id = ?1 AND business_id = ?2",
            params![id, business_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((vendor, Some(number), amount)) = original else { return Ok(None) };
    let same = |s: &str| {
        s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase()
    };
    Ok(bills.iter().find(|b| {
        b.vendor_id == vendor
            && b.amount == amount
            && b.number.as_deref().is_some_and(|n| same(n) == same(&number))
    }))
}

/// `can_we_pay`: one bill, a vendor's open bills, or an amount, on a day. Without a day a
/// bill is paid when it is due and an amount today.
pub(super) fn can_we_pay(ctx: &Ctx, business_id: i64, input: &Value) -> ApiResult<Value> {
    let a: PayArgs = args("can_we_pay", input)?;
    let (biz, bills, all) = ctx.db.read(|c| {
        let biz = Biz::load(c, business_id)?;
        let all = items::bills(c, &biz)?;
        let chosen: Vec<items::Bill> = match (a.bill_id, a.vendor_id) {
            (Some(id), _) => match counted(c, business_id, &all, id)? {
                Some(b) => vec![b.clone()],
                None => return Err(ApiError::not_found("that bill")),
            },
            (None, Some(vendor)) => all.iter().filter(|b| b.vendor_id == vendor).cloned().collect(),
            (None, None) => Vec::new(),
        };
        Ok((biz, chosen, all))
    })?;
    drop(all);
    let given = a.date.as_deref().map(parse_iso).transpose()?;
    let by_amount = a.amount_minor.is_some() && a.bill_id.is_none();
    let open: Vec<&items::Bill> =
        bills.iter().filter(|b| b.unpaid > 0 && (a.bill_id.is_some() || !b.disputed)).collect();
    let disputed: Vec<Value> =
        bills.iter().filter(|b| b.unpaid > 0 && b.disputed).map(bill_json).collect();
    if !by_amount && open.is_empty() {
        let mut out = unavailable(match (a.bill_id, a.vendor_id) {
            (Some(_), _) => "That bill is already paid.",
            (None, Some(_)) if disputed.is_empty() => "There is no open bill for this vendor.",
            (None, Some(_)) => "The only open bills for this vendor are disputed.",
            (None, None) => "Name a vendor, a bill or an amount.",
        });
        out["disputed"] = json!(disputed);
        return Ok(out);
    }
    let date: Date = match given {
        Some(d) => d,
        None if by_amount => biz.as_of,
        None => open.iter().map(|b| b.due_on.max(biz.as_of)).min().unwrap_or(biz.as_of),
    };
    let last = add_days(biz.as_of, scenario::PAY_AHEAD_DAYS)?;
    if date < biz.as_of || date > last {
        return Ok(unavailable(
            "That day is outside the 13 weeks ahead that the cash estimate covers.",
        ));
    }
    let answer: CanPay = if by_amount || a.bill_id.is_some() {
        scenario::ask_can_pay(
            ctx,
            CanPayReq {
                business_id,
                bill_id: a.bill_id,
                vendor_id: a.vendor_id,
                amount: a.amount_minor.map(|m| biz.money(m)),
                date: date.to_string(),
            },
        )?
    } else {
        let ids: Vec<i64> = open.iter().map(|b| b.id).collect();
        ctx.db.read(|c| scenario::can_pay_bills(c, &biz, &ids, date))?
    };
    let shown: Vec<Value> =
        if by_amount { Vec::new() } else { open.iter().map(|b| bill_json(b)).collect() };
    let movements: Vec<Value> = answer
        .items
        .iter()
        .filter(|i| i.basis != "The payment you asked about")
        .map(|i| {
            json!({
                "label": clean(&i.label, 80),
                "amount_minor": i.amount.minor,
                "date": i.date,
                "certainty": i.certainty,
                "kind": i.r#ref.map(|r| r.kind),
                "id": i.r#ref.map(|r| r.id),
            })
        })
        .collect();
    Ok(json!({
        "available": true,
        "answer": answer.answer,
        "reason": answer.text,
        "amount_minor": answer.amount.minor,
        "date": answer.date,
        "day_given": given.is_some(),
        "balance_before_minor": answer.balance_before.map(|m| m.minor),
        "balance_after_minor": answer.balance_after.map(|m| m.minor),
        "lowest_after_minor": answer.lowest_after.map(|m| m.minor),
        "lowest_date": answer.lowest_date,
        "cushion_minor": biz.buffer,
        "bills": shown,
        "disputed": if by_amount { Vec::new() } else { disputed },
        "movements": movements,
        "assumption_count": answer.assumptions.len(),
        "caveat": answer.caveat,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WhatIfArgs {
    change: String,
    customer_id: Option<i64>,
    invoice_id: Option<i64>,
    category_id: Option<i64>,
    bill_ids: Option<Vec<i64>>,
    days: Option<i32>,
    rate_ppm: Option<i64>,
    date: Option<String>,
}

fn adjustments(ctx: &Ctx, business_id: i64, a: &WhatIfArgs) -> ApiResult<Vec<Adjustment>> {
    let need = |what: &str| ApiError::invalid(format!("what_if: give {what}"));
    Ok(match a.change.as_str() {
        "customer_late" => {
            let days = a.days.ok_or_else(|| need("days"))?;
            match (a.invoice_id, a.customer_id) {
                (Some(invoice_id), _) => vec![Adjustment::DelayInvoice { invoice_id, days }],
                (None, Some(customer_id)) => {
                    vec![Adjustment::DelayCustomer { customer_id, days }]
                }
                (None, None) => return Err(need("customer_id or invoice_id")),
            }
        }
        "cost_change" => vec![Adjustment::ChangeCategoryCost {
            category_id: a.category_id.ok_or_else(|| need("category_id"))?,
            rate_ppm: a.rate_ppm.ok_or_else(|| need("rate_ppm"))?,
        }],
        "sales_change" => {
            vec![Adjustment::ChangeSales { rate_ppm: a.rate_ppm.ok_or_else(|| need("rate_ppm"))? }]
        }
        "move_bill" => {
            let ids = a.bill_ids.as_deref().filter(|l| !l.is_empty() && l.len() <= 20);
            let ids = ids.ok_or_else(|| need("bill_ids"))?;
            ctx.db.read(|c| {
                let biz = Biz::load(c, business_id)?;
                let bills = items::bills(c, &biz)?;
                ids.iter()
                    .map(|id| {
                        let bill = counted(c, business_id, &bills, *id)?
                            .ok_or_else(|| ApiError::not_found("that bill"))?;
                        let date = match (&a.date, a.days) {
                            (Some(d), _) => parse_iso(d)?,
                            (None, Some(days)) => add_days(bill.due_on, i64::from(days))?,
                            (None, None) => return Err(need("date or days")),
                        };
                        Ok(Adjustment::MoveBill { bill_id: bill.id, date: date.to_string() })
                    })
                    .collect::<ApiResult<Vec<_>>>()
            })?
        }
        other => return Err(ApiError::invalid(format!("what_if: unknown change \"{other}\""))),
    })
}

/// `what_if`: the cash forecast with one change applied, beside the forecast without it.
pub(super) fn what_if(ctx: &Ctx, business_id: i64, input: &Value) -> ApiResult<Value> {
    let a: WhatIfArgs = args("what_if", input)?;
    let changes = adjustments(ctx, business_id, &a)?;
    let req = ScenarioApplyReq { business_id, horizon_days: SCENARIO_DAYS, adjustments: changes };
    let data = match scenario::apply(ctx, req)? {
        Avail::Ok { data } => data,
        Avail::NotAvailable { reason, needs } => {
            return Ok(json!({ "available": false, "reason": reason, "needs": needs }));
        }
    };
    let (before, after) = (&data.baseline, &data.scenario);
    let end = |o: &crate::api::types::Outlook| o.days.last().map_or(0, |d| d.expected.minor);
    Ok(json!({
        "available": true,
        "horizon_days": before.horizon_days,
        "baseline_lowest_minor": before.lowest_expected.expected.minor,
        "baseline_lowest_date": before.lowest_expected.date,
        "scenario_lowest_minor": after.lowest_expected.expected.minor,
        "scenario_lowest_date": after.lowest_expected.date,
        "baseline_confirmed_lowest_minor": before.lowest_low.low.minor,
        "scenario_confirmed_lowest_minor": after.lowest_low.low.minor,
        "baseline_last_minor": end(before),
        "scenario_last_minor": end(after),
        "last_date": before.days.last().map(|d| d.date.clone()),
        "days_changed": data.changed_dates.len(),
        "changes": data.drivers.iter().map(|d| json!({
            "label": d.label, "effect_minor": d.effect.minor, "how": d.assumption,
        })).collect::<Vec<_>>(),
        "uses_card_averages": before.assumptions.iter().any(|x| {
            x.enabled && x.label.contains(" card sales on ")
        }),
        "uses_payment_habits": before.assumptions.iter().any(|x| {
            x.enabled && x.kind == AssumptionKind::PaymentDelay
        }),
        "assumptions": before.assumptions.iter().filter(|x| x.enabled).take(MAX_LIST).map(|x| json!({
            "label": clean(&x.label, 100), "basis": clean(&x.basis, 160),
        })).collect::<Vec<_>>(),
        "disclaimer": before.disclaimer,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BridgeArgs {
    period: Option<String>,
}

/// `cash_bridge`: why cash moved in a period.
pub(super) fn cash_bridge(ctx: &Ctx, business_id: i64, input: &Value) -> ApiResult<Value> {
    let a: BridgeArgs = args("cash_bridge", input)?;
    let selector = |kind, anchor| PeriodSelector { kind, anchor, start: None, end: None };
    let period = match a.period.as_deref().unwrap_or("month") {
        "month" => selector(PeriodKind::Month, None),
        "quarter" => selector(PeriodKind::Quarter, None),
        "year" => selector(PeriodKind::Year, None),
        "last_month" => {
            let as_of = ctx.db.read(|c| crate::business::as_of(c, business_id))?;
            let before = add_days(as_of.first_of_month(), -1)?;
            selector(PeriodKind::Month, Some(before.to_string()))
        }
        other => return Err(ApiError::invalid(format!("cash_bridge: unknown period \"{other}\""))),
    };
    let req = BridgeReq { business_id, period: Some(period) };
    let data = match crate::cash::bridge::bridge(ctx, req)? {
        Avail::Ok { data } => data,
        Avail::NotAvailable { reason, needs } => {
            return Ok(json!({ "available": false, "reason": reason, "needs": needs }));
        }
    };
    Ok(json!({
        "available": true,
        "headline": data.headline,
        "start": data.period.start,
        "end": data.period.end,
        "period": data.period.label,
        "sales_minor": data.sales.minor,
        "previous_sales_minor": data.previous_sales.map(|m| m.minor),
        "start_cash_minor": data.start_cash.minor,
        "end_cash_minor": data.end_cash.minor,
        "steps": data.steps.iter().map(|s| json!({
            "key": s.key, "label": s.label, "amount_minor": s.amount.minor,
            "explanation": s.explanation,
        })).collect::<Vec<_>>(),
        "missing": data.missing_data,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpendingArgs {
    period: Option<String>,
    category_id: Option<i64>,
    vendor_id: Option<i64>,
    processor_id: Option<i64>,
    payee: Option<String>,
}

/// The first and last day of a named period, no later than today, and the first day of the one
/// before it.
fn span(name: &str, as_of: Date) -> ApiResult<(Date, Date, Date)> {
    let far = |_| ApiError::invalid("date is out of range");
    let month = as_of.first_of_month();
    let quarter = month.checked_sub(i64::from((as_of.month() - 1) % 3).months()).map_err(far)?;
    let year = as_of.first_of_year();
    let (start, months) = match name {
        "month" => (month, 1),
        "last_month" => (month.checked_sub(1.month()).map_err(far)?, 1),
        "quarter" => (quarter, 3),
        "last_quarter" => (quarter.checked_sub(3.months()).map_err(far)?, 3),
        "year" => (year, 12),
        "last_year" => (year.checked_sub(12.months()).map_err(far)?, 12),
        other => (
            parse_iso(&format!("{other}-01"))
                .map_err(|_| ApiError::invalid(format!("spending: unknown period \"{other}\"")))?,
            1,
        ),
    };
    let next = start.checked_add(months.months()).map_err(far)?;
    let before = start.checked_sub(months.months()).map_err(far)?;
    Ok((start, add_days(next, -1)?.min(as_of), before))
}

/// `spending`: money out in a period, from the same rows as the spending screen.
pub(super) fn spending(ctx: &Ctx, business_id: i64, input: &Value) -> ApiResult<Value> {
    let a: SpendingArgs = args("spending", input)?;
    ctx.db.read(|c| {
        let as_of = crate::business::as_of(c, business_id)?;
        let (start, end, before) = span(a.period.as_deref().unwrap_or("month"), as_of)?;
        let found = categories::lines(c, business_id, &before.to_string(), &end.to_string())?;
        let Some((rows, first)) = found else {
            return Ok(unavailable("No bank or card statement has been imported"));
        };
        let called = |sql: &str, id: i64| -> ApiResult<Vec<String>> {
            let mut stmt = c.prepare(sql)?;
            let names = stmt
                .query_map(params![business_id, id], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            // "Cascade Flour Co." is CASCADE FLOUR on a bank line.
            let names = names.iter().map(|n| plan::name_words(n).join(" "));
            Ok(names.filter(|n| n.len() > 2).collect())
        };
        let vendor = a.vendor_id.map(|id| {
            called(
                "SELECT name FROM vendors WHERE business_id = ?1 AND id = ?2
                 UNION SELECT alias FROM vendor_aliases WHERE business_id = ?1 AND vendor_id = ?2",
                id,
            )
        });
        let processor = a
            .processor_id
            .map(|id| called("SELECT name FROM processors WHERE business_id = ?1 AND id = ?2", id));
        let written = a.payee.as_deref().map(|name| Ok(vec![plan::words_of(name).join(" ")]));
        let names = vendor.or(processor).or(written).transpose()?;
        let wanted = |r: &Row| {
            a.category_id.is_none_or(|id| r.category_id == Some(id))
                && names.as_ref().is_none_or(|names| {
                    let line = [r.counterparty.as_deref().unwrap_or(""), &r.description]
                        .map(|t| format!(" {} ", plan::words_of(t).join(" ")));
                    names.iter().any(|n| line.iter().any(|l| l.contains(&format!(" {n} "))))
                })
        };
        let from = start.to_string();
        let now = |r: &Row| r.date.as_deref().is_some_and(|d| d >= from.as_str());
        let sum = |rows: &mut dyn Iterator<Item = &Row>| {
            rows.map(|r| r.amount).fold(0_i64, i64::saturating_add)
        };
        let mine: Vec<&Row> = rows.iter().filter(|r| now(r) && wanted(r)).collect();
        let whole = a.category_id.is_none() && names.is_none();
        let labels: HashMap<i64, String> = c
            .prepare("SELECT id, name FROM categories WHERE business_id = ?1")?
            .query_map([business_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut parts: BTreeMap<String, Vec<&Row>> = BTreeMap::new();
        for r in mine.iter().copied() {
            let name = match r.category_id {
                Some(id) if whole => labels.get(&id).cloned().unwrap_or_default(),
                None if whole => "No category".into(),
                _ => r.counterparty.clone().unwrap_or_else(|| r.description.clone()),
            };
            parts.entry(name).or_default().push(r);
        }
        let mut parts: Vec<(i64, String, Vec<&Row>)> = parts
            .into_iter()
            .map(|(name, rows)| (sum(&mut rows.iter().copied()), name, rows))
            .collect();
        parts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let json_of = |(amount, name, mut rows): (i64, String, Vec<&Row>)| {
            let count = rows.len();
            rows.sort_by_key(|r| std::cmp::Reverse(r.amount));
            json!({
                "name": clean(&name, 60), "amount_minor": amount, "count": count,
                "fees": rows.iter().any(|r| r.kind == RefKind::ProcessorFee),
                "records": rows.iter().take(3).map(|r| json!({
                    "kind": r.kind, "id": r.id, "source_row_id": r.source_row_ids.first(),
                })).collect::<Vec<_>>(),
            })
        };
        let list: Vec<Value> = parts.into_iter().take(MAX_LIST).map(json_of).collect();
        let loose = sum(&mut rows.iter().filter(|r| now(r) && r.category_id.is_none()));
        // A period the records reach only partly is not set beside this one.
        let earlier = (first <= before.to_string())
            .then(|| sum(&mut rows.iter().filter(|r| !now(r) && wanted(r))));
        let until = add_days(start, -1)?;
        Ok(json!({
            "available": true,
            "start": from,
            "end": end.to_string(),
            "total_minor": sum(&mut mine.iter().copied()),
            "uncategorized_minor": loose,
            if whole { "categories" } else { "payees" }: list,
            "before": earlier.map(|m| json!({
                "start": before.to_string(), "end": until.to_string(), "total_minor": m,
            })),
            "records_begin": (first > from).then_some(first),
        }))
    })
}

/// `stock`: the reorder table of the stock screen, what runs out first at the top.
pub(super) fn stock(ctx: &Ctx, business_id: i64, input: &Value) -> ApiResult<Value> {
    let _: NoArgs = args("stock", input)?;
    let rows = match crate::payables::reorder_view(ctx, BusinessIdReq { business_id })? {
        Avail::Ok { data } => data,
        Avail::NotAvailable { reason, needs } => {
            return Ok(json!({ "available": false, "reason": reason, "needs": needs }));
        }
    };
    let mut items = rows
        .iter()
        .map(|r| {
            let days = r.weekly_usage_micro.filter(|w| *w > 0).map(|w| {
                i64::try_from(i128::from(r.on_hand_micro) * 7 / i128::from(w)).unwrap_or(i64::MAX)
            });
            let until = days
                .map(|d| add_days(parse_iso(&r.counted_on)?, d.clamp(0, 3_650)))
                .transpose()?
                .map(|d| d.to_string());
            Ok(json!({
                "id": r.product.id,
                "name": clean(&r.name, 60),
                "unit": clean(&r.unit, 20),
                "on_hand_micro": r.on_hand_micro,
                "counted_on": r.counted_on,
                "weekly_micro": r.weekly_usage_micro,
                "lasts_until": until,
                "order_micro": r.suggested_quantity_micro,
                "cost_minor": r.estimated_cost.as_ref().map(|m| m.minor),
            }))
        })
        .collect::<ApiResult<Vec<_>>>()?;
    // Unknown use goes last.
    items.sort_by_key(|i| {
        let until = i["lasts_until"].as_str().map(str::to_string);
        (until.is_none(), until)
    });
    Ok(json!({ "available": true, "items": items }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

fn invoice_json(ctx: &Ctx, business_id: i64, i: &InvoiceSummary) -> ApiResult<Value> {
    let req = IdReq { business_id, id: i.r#ref.id };
    let detail = crate::receivables::invoice_get(ctx, req)?;
    let customer = crate::receivables::customer_get(ctx, IdReq { business_id, id: i.customer.id })?;
    let missed = detail
        .promises
        .iter()
        .filter(|p| p.status == PromiseStatus::Broken)
        .map(|p| p.promised_on.clone())
        .max();
    Ok(json!({
        "id": i.r#ref.id,
        "number": clean(&i.number, 40),
        "customer": clean(&i.customer_name, 60),
        "open_minor": i.open.minor,
        "days_late": i.days_overdue,
        "due_on": i.due_on,
        "missed_promise_on": missed,
        "usual_days_after_due": customer.pattern.map(|p| p.median_days_after_due),
        "awaiting_minor": i.awaiting_confirmation.as_ref().map(|m| m.minor),
        "source_row_id": detail.sources.first().map(|s| s.source_row_id),
    }))
}

/// `invoice_priority`: what to chase, in the order the money-in screen lists it.
pub(super) fn invoice_priority(ctx: &Ctx, business_id: i64, input: &Value) -> ApiResult<Value> {
    let _: NoArgs = args("invoice_priority", input)?;
    let data = match crate::receivables::overview(ctx, BusinessIdReq { business_id })? {
        Avail::Ok { data } => data,
        Avail::NotAvailable { reason, needs } => {
            return Ok(json!({ "available": false, "reason": reason, "needs": needs }));
        }
    };
    let invoices = data
        .attention
        .iter()
        .take(MAX_LIST)
        .map(|i| invoice_json(ctx, business_id, i))
        .collect::<ApiResult<Vec<_>>>()?;
    let req = CustomersListReq {
        business_id,
        search: None,
        page: Some(PageReq { limit: Some(200), cursor: None }),
    };
    let customers = crate::receivables::customers_list(ctx, req)?;
    let biggest = customers
        .rows
        .iter()
        .filter(|c| c.open.minor > 0)
        .max_by_key(|c| (c.open.minor, std::cmp::Reverse(c.r#ref.id)));
    Ok(json!({
        "available": true,
        "invoices": invoices,
        "open_total_minor": data.open_total.minor,
        "overdue_total_minor": data.overdue_total.minor,
        "disputed_total_minor": data.disputed_total.minor,
        "biggest_by_open": biggest.map(|c| json!({
            "id": c.r#ref.id, "customer": clean(&c.name, 60), "open_minor": c.open.minor,
        })),
    }))
}

/// `bill_duplicates`: probable copies and double payments, and credits not yet used.
pub(super) fn bill_duplicates(ctx: &Ctx, business_id: i64, input: &Value) -> ApiResult<Value> {
    let _: NoArgs = args("bill_duplicates", input)?;
    let groups = crate::payables::duplicates(ctx, BusinessIdReq { business_id })?;
    let credits = crate::payables::credits_outstanding(ctx, BusinessIdReq { business_id })?;
    Ok(json!({
        "group_count": groups.len(),
        "groups": groups.iter().take(MAX_LIST).map(|g| json!({
            "kind": g.kind,
            "reason": g.reasons.iter().map(|r| clean(r, 200)).collect::<Vec<_>>().join(" "),
            "exposure_minor": g.exposure.minor,
            "records": g.members.iter().take(6).map(|m| json!({
                "kind": m.r#ref.kind,
                "id": m.r#ref.id,
                "description": clean(&m.description, 80),
                "vendor": m.counterparty.as_deref().map(|v| clean(v, 60)),
                "amount_minor": m.amount.minor,
                "source_row_id": m.sources.first().map(|s| s.source_row_id),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "credit_count": credits.len(),
        "credits": credits.iter().take(MAX_LIST).map(|c| json!({
            "id": c.r#ref.id,
            "vendor": clean(&c.vendor_name, 60),
            "number": c.number.as_deref().map(|n| clean(n, 40)),
            "issued_on": c.issued_on,
            "outstanding_minor": c.outstanding.minor,
        })).collect::<Vec<_>>(),
    }))
}
