//! What-if adjustments and can-we-pay.

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

use super::items::{self, Item, scale};
use super::{Biz, forecast};
use crate::api::types::{
    Adjustment, Assumption, AssumptionKind, Avail, BusinessIdReq, CanPay, CanPayAnswer, CanPayReq,
    CashItemKind, Certainty, IdReq, Outlook, RecordRef, RefKind, Scenario, ScenarioApplyReq,
    ScenarioDeleted, ScenarioDriver, ScenarioResult, ScenarioSaveReq,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::dates::{add_days, days_between, iso, now_utc, parse_iso, short, short_iso, spoken_iso};
use crate::error::{ApiError, ApiResult};

/// Days after a payment date over which can-we-pay watches the balance.
const PAY_WINDOW_DAYS: i64 = 14;

fn name_of(conn: &Connection, sql: &str, business: i64, id: i64) -> ApiResult<String> {
    conn.query_row(sql, params![id, business], |r| r.get(0))
        .optional()?
        .ok_or_else(|| ApiError::not_found("the record this scenario changes"))
}

fn percent(rate_ppm: i64) -> String {
    let sign = if rate_ppm < 0 { "down" } else { "up" };
    let abs = rate_ppm.unsigned_abs();
    match abs % 10_000 {
        0 => format!("{sign} {}%", abs / 10_000),
        rest => format!("{sign} {}.{}%", abs / 10_000, format!("{rest:04}").trim_end_matches('0')),
    }
}

/// Apply one change to a list of items. Returns what it did, in words.
pub fn adjust(
    conn: &Connection,
    biz: &Biz,
    items: &mut Vec<Item>,
    change: &Adjustment,
) -> ApiResult<(String, String)> {
    let shift = |d: Date, days: i32| -> ApiResult<Date> {
        Ok(add_days(d, i64::from(days))?.max(biz.as_of))
    };
    let check_days = |days: i32| {
        if (-366..=366).contains(&days) {
            Ok(())
        } else {
            Err(ApiError::invalid("choose a delay of at most one year"))
        }
    };
    Ok(match change {
        Adjustment::DelayCustomer { customer_id, days } => {
            check_days(*days)?;
            let name = name_of(
                conn,
                "SELECT name FROM customers WHERE id = ?1 AND business_id = ?2",
                biz.id,
                *customer_id,
            )?;
            let mut n = 0;
            for i in items.iter_mut().filter(|i| i.customer_id == Some(*customer_id)) {
                i.date = shift(i.date, *days)?;
                n += 1;
            }
            (
                format!("{name} pays {days} days later"),
                format!("{n} open invoices move {days} days from their expected date"),
            )
        }
        Adjustment::DelayInvoice { invoice_id, days } => {
            check_days(*days)?;
            let number = name_of(
                conn,
                "SELECT number FROM customer_invoices WHERE id = ?1 AND business_id = ?2",
                biz.id,
                *invoice_id,
            )?;
            let target = Some(RecordRef { kind: RefKind::Invoice, id: *invoice_id });
            for i in items.iter_mut().filter(|i| i.r#ref == target) {
                i.date = shift(i.date, *days)?;
            }
            (
                format!("Invoice {number} is paid {days} days later"),
                "Moved from its expected payment date".into(),
            )
        }
        Adjustment::ChangeCategoryCost { category_id, rate_ppm } => {
            if !(-1_000_000..=10_000_000).contains(rate_ppm) {
                return Err(ApiError::invalid("choose a change between -100% and +1000%"));
            }
            let name = name_of(
                conn,
                "SELECT name FROM categories WHERE id = ?1 AND business_id = ?2",
                biz.id,
                *category_id,
            )?;
            let mut n = 0;
            for i in items.iter_mut() {
                if i.category_id == Some(*category_id) && i.amount < 0 {
                    i.amount = scale(i.amount, *rate_ppm);
                    n += 1;
                }
            }
            (
                format!("{name} costs {}", percent(*rate_ppm)),
                format!("Applied to {n} known or repeating {name} payments"),
            )
        }
        Adjustment::ChangeSales { rate_ppm } => {
            if !(-1_000_000..=10_000_000).contains(rate_ppm) {
                return Err(ApiError::invalid("choose a change between -100% and +1000%"));
            }
            for i in items.iter_mut().filter(|i| i.sales_estimate) {
                i.amount = scale(i.amount, *rate_ppm);
            }
            (
                format!("Sales {}", percent(*rate_ppm)),
                "Applied to future sales only, not money already earned".into(),
            )
        }
        Adjustment::AddOneOff { label, date, amount } => {
            if amount.currency != biz.currency {
                return Err(ApiError::invalid("the amount must be in the business currency"));
            }
            let date = parse_iso(date)?;
            if date < biz.as_of {
                return Err(ApiError::invalid("choose today or a later date"));
            }
            items.push(Item {
                kind: CashItemKind::Assumption,
                label: label.clone(),
                date,
                amount: amount.minor,
                certainty: Certainty::Estimate,
                basis: "Added in this scenario".into(),
                category_id: None,
                r#ref: None,
                parts: Vec::new(),
                source_row_id: None,
                customer_id: None,
                sales_estimate: false,
            });
            (
                label.clone(),
                format!("One-off {amount} on {}", short_iso(&date.to_string(), biz.as_of)),
            )
        }
        Adjustment::MoveBill { bill_id, date } => {
            let date = parse_iso(date)?.max(biz.as_of);
            let number = name_of(
                conn,
                "SELECT ifnull(number, 'without a number') FROM vendor_bills
                 WHERE id = ?1 AND business_id = ?2",
                biz.id,
                *bill_id,
            )?;
            let target = Some(RecordRef { kind: RefKind::VendorBill, id: *bill_id });
            for i in items.iter_mut().filter(|i| i.r#ref == target) {
                i.date = date;
            }
            (
                format!("Bill {number} is paid on {}", short(date, biz.as_of)),
                "Moved from its due date".into(),
            )
        }
        Adjustment::RemoveItem { r#ref } => {
            let target = Some(*r#ref);
            let label = items
                .iter()
                .find(|i| i.r#ref == target)
                .map_or_else(|| "That item".to_string(), |i| i.label.clone());
            let before = items.len();
            items.retain(|i| i.r#ref != target);
            (
                format!("{label} is skipped"),
                format!("{} expected payments left out", before - items.len()),
            )
        }
    })
}

/// Adjustments of a saved scenario.
pub fn stored(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Vec<Adjustment>> {
    let json: String = conn
        .query_row(
            "SELECT adjustments_json FROM forecast_scenarios WHERE id = ?1 AND business_id = ?2",
            params![id, business_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("that scenario"))?;
    Ok(serde_json::from_str(&json)?)
}

/// Baseline against adjusted outlook. Each driver's effect is the change it makes to the
/// lowest expected balance when applied after the ones before it, so effects add up to the
/// total change.
pub fn compare(
    conn: &Connection,
    biz: &Biz,
    days: u32,
    adjustments: &[Adjustment],
) -> ApiResult<Avail<ScenarioResult>> {
    let Some((opening, inputs)) = forecast::baseline(conn, biz)? else {
        return Ok(forecast::no_balance());
    };
    let baseline: Outlook =
        forecast::build(biz, opening, &inputs.items, days, inputs.assumptions.clone())?;
    let mut items = inputs.items;
    let mut drivers = Vec::with_capacity(adjustments.len());
    let mut previous = baseline.clone();
    for change in adjustments {
        let (label, how) = adjust(conn, biz, &mut items, change)?;
        let next = forecast::build(biz, opening, &items, days, Vec::new())?;
        let effect = next.lowest_expected.expected.minor - previous.lowest_expected.expected.minor;
        let end = |o: &Outlook| o.days.last().map_or(0, |d| d.expected.minor);
        drivers.push(ScenarioDriver {
            label,
            effect: biz.money(effect),
            assumption: format!(
                "{how}. Balance on the last day changes by {}",
                biz.money(end(&next) - end(&previous))
            ),
        });
        previous = next;
    }
    let mut scenario = previous;
    scenario.assumptions.clone_from(&baseline.assumptions);
    let changed_dates = baseline
        .days
        .iter()
        .zip(&scenario.days)
        .filter(|(a, b)| a.expected != b.expected || a.low != b.low)
        .map(|(a, _)| a.date.clone())
        .collect();
    Ok(Avail::Ok { data: ScenarioResult { baseline, scenario, changed_dates, drivers } })
}

/// Op `cash_scenario_apply`. Baseline against adjusted outlook. Stores nothing.
pub fn apply(ctx: &Ctx, req: ScenarioApplyReq) -> ApiResult<Avail<ScenarioResult>> {
    if req.adjustments.len() > 50 {
        return Err(ApiError::invalid("use at most 50 changes"));
    }
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        compare(c, &biz, forecast::horizon(Some(req.horizon_days)), &req.adjustments)
    })
}

/// Op `cash_scenario_save`. Save named adjustments.
pub fn save(ctx: &Ctx, req: ScenarioSaveReq) -> ApiResult<Scenario> {
    let name = req.name.trim();
    if name.is_empty() || name.len() > 100 || req.adjustments.len() > 50 {
        return Err(ApiError::invalid("name the scenario and use at most 50 changes"));
    }
    let adjustments = serde_json::to_string(&req.adjustments)?;
    ctx.db.write(|tx| {
        let now = now_utc();
        let id = match req.id {
            Some(id) => {
                let n = tx.execute(
                    "UPDATE forecast_scenarios SET name = ?3, adjustments_json = ?4,
                         updated_at = ?5 WHERE id = ?1 AND business_id = ?2",
                    params![id, req.business_id, name, adjustments, now],
                )?;
                if n == 0 {
                    return Err(ApiError::not_found("that scenario"));
                }
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO forecast_scenarios (business_id, name, adjustments_json,
                         created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                    params![req.business_id, name, adjustments, now],
                )?;
                tx.last_insert_rowid()
            }
        };
        audit::append(
            tx,
            NewAudit {
                business_id: Some(req.business_id),
                actor: "owner",
                action: "scenario.save",
                entity: Some(("scenario", id)),
                detail: json!({ "changes": req.adjustments.len() }),
            },
        )?;
        Ok(Scenario {
            id,
            name: name.into(),
            adjustments: req.adjustments.clone(),
            updated_at: now,
        })
    })
}

/// Op `cash_scenarios_list`. Saved scenarios.
pub fn list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<Scenario>> {
    ctx.db.read(|c| {
        let mut stmt = c.prepare(
            "SELECT id, name, adjustments_json, updated_at FROM forecast_scenarios
             WHERE business_id = ?1 ORDER BY name, id",
        )?;
        let mut out = Vec::new();
        let mut rows = stmt.query([req.business_id])?;
        while let Some(r) = rows.next()? {
            out.push(Scenario {
                id: r.get(0)?,
                name: r.get(1)?,
                adjustments: serde_json::from_str(&r.get::<_, String>(2)?)?,
                updated_at: r.get(3)?,
            });
        }
        Ok(out)
    })
}

/// Op `cash_scenario_delete`. The reply holds what was removed; saving it again undoes this.
pub fn delete(ctx: &Ctx, req: IdReq) -> ApiResult<ScenarioDeleted> {
    ctx.db.write(|tx| {
        let (name, json, updated_at): (String, String, String) = tx
            .query_row(
                "SELECT name, adjustments_json, updated_at FROM forecast_scenarios
                 WHERE id = ?1 AND business_id = ?2",
                [req.id, req.business_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("that scenario"))?;
        let adjustments: Vec<Adjustment> = serde_json::from_str(&json)?;
        tx.execute("DELETE FROM forecast_scenarios WHERE id = ?1", [req.id])?;
        audit::append(
            tx,
            NewAudit {
                business_id: Some(req.business_id),
                actor: "owner",
                action: "scenario.delete",
                entity: Some(("scenario", req.id)),
                detail: json!({ "name": name, "adjustments": adjustments }),
            },
        )?;
        Ok(ScenarioDeleted { scenario: Scenario { id: req.id, name, adjustments, updated_at } })
    })
}

struct Payment {
    amount: i64,
    label: String,
    /// The bills it settles, which therefore leave the schedule.
    bills: Vec<i64>,
}

fn payment(conn: &Connection, biz: &Biz, req: &CanPayReq) -> ApiResult<Payment> {
    if let Some(id) = req.bill_id {
        // A duplicate copy of a bill is answered by the copy that is counted.
        let (vendor, number, amount): (i64, Option<String>, i64) = conn
            .query_row(
                "SELECT vendor_id, number_norm, amount_minor FROM vendor_bills
                 WHERE id = ?1 AND business_id = ?2",
                params![id, biz.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("that bill"))?;
        let bills = items::bills(conn, biz)?;
        let found = bills.iter().find(|b| b.id == id).or_else(|| {
            number.filter(|n| !n.is_empty()).and_then(|n| {
                bills.iter().find(|b| {
                    b.vendor_id == vendor
                        && b.amount == amount
                        && b.number.as_deref().is_some_and(|x| same_number(x, &n))
                })
            })
        });
        let bill = found.ok_or_else(|| ApiError::not_found("that bill"))?;
        if bill.unpaid == 0 {
            return Err(ApiError::invalid("that bill is already paid"));
        }
        return Ok(Payment { amount: bill.unpaid, label: bill.label(), bills: vec![bill.id] });
    }
    let Some(amount) = &req.amount else {
        return Err(ApiError::invalid("choose a bill or enter an amount"));
    };
    if amount.currency != biz.currency || amount.minor <= 0 {
        return Err(ApiError::invalid("enter a positive amount in the business currency"));
    }
    let label = match req.vendor_id {
        Some(id) => format!(
            "Payment to {}",
            name_of(
                conn,
                "SELECT name FROM vendors WHERE id = ?1 AND business_id = ?2",
                biz.id,
                id
            )?
        ),
        None => "This payment".into(),
    };
    Ok(Payment { amount: amount.minor, label, bills: Vec::new() })
}

fn same_number(number: &str, normalised: &str) -> bool {
    let strip = |s: &str| {
        s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase()
    };
    strip(number) == strip(normalised)
}

/// Op `cash_ask_can_pay`. Whether a payment on a date keeps the balance above zero and the
/// owner's buffer.
pub fn ask_can_pay(ctx: &Ctx, req: CanPayReq) -> ApiResult<CanPay> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let date = payable_date(&biz, &req.date)?;
        let pay = payment(c, &biz, &req)?;
        answer_for(c, &biz, pay, date)
    })
}

/// The furthest ahead a payment can be asked about.
pub const PAY_AHEAD_DAYS: i64 = 91;

fn payable_date(biz: &Biz, date: &str) -> ApiResult<Date> {
    let date = parse_iso(date)?;
    if !(0..=PAY_AHEAD_DAYS).contains(&days_between(biz.as_of, date)) {
        return Err(ApiError::invalid("choose a date from today to 13 weeks ahead"));
    }
    Ok(date)
}

/// [`ask_can_pay`] for several unpaid bills paid together on one date.
pub fn can_pay_bills(
    conn: &Connection,
    biz: &Biz,
    bill_ids: &[i64],
    date: Date,
) -> ApiResult<CanPay> {
    let date = payable_date(biz, &date.to_string())?;
    let all = items::bills(conn, biz)?;
    let chosen: Vec<&items::Bill> =
        all.iter().filter(|b| bill_ids.contains(&b.id) && b.unpaid > 0).collect();
    let pay = match chosen[..] {
        [] => return Err(ApiError::invalid("there is nothing left to pay on those bills")),
        [one] => Payment { amount: one.unpaid, label: one.label(), bills: vec![one.id] },
        [first, ..] => Payment {
            amount: chosen.iter().map(|b| b.unpaid).sum(),
            label: format!("{} {} bills", chosen.len(), first.vendor),
            bills: chosen.iter().map(|b| b.id).collect(),
        },
    };
    answer_for(conn, biz, pay, date)
}

fn answer_for(c: &Connection, biz: &Biz, pay: Payment, date: Date) -> ApiResult<CanPay> {
    let ahead = days_between(biz.as_of, date);
    let caveat = "A scenario from your records and assumptions, not a guarantee. Bank \
                      holidays and charges you have not imported are not included."
        .to_string();
    let Some((opening, mut inputs)) = forecast::baseline(c, biz)? else {
        return Ok(CanPay {
            answer: CanPayAnswer::Unknown,
            text: "This cannot be answered until a bank balance is known. Import a bank \
                       statement with balances or enter an opening balance."
                .into(),
            amount: biz.money(pay.amount),
            date: iso(date),
            balance_before: None,
            balance_after: None,
            lowest_after: None,
            lowest_date: None,
            items: Vec::new(),
            assumptions: Vec::new(),
            caveat,
        });
    };
    // The bill is paid on the chosen date instead of its due date.
    inputs.items.retain(|i| {
        i.r#ref.is_none_or(|r| r.kind != RefKind::VendorBill || !pay.bills.contains(&r.id))
    });
    let horizon = u32::try_from(ahead + PAY_WINDOW_DAYS + 1).unwrap_or(forecast::MAX_HORIZON);
    let without = forecast::project(biz, opening, &inputs.items, horizon)?;
    let at = usize::try_from(ahead).unwrap_or(0);
    let before = without.get(at).map(|d| d.expected.minor).unwrap_or(opening);
    let window = &without[at.min(without.len())..];
    let lowest = window
        .iter()
        .min_by_key(|d| d.expected.minor)
        .map(|d| (d.expected.minor - pay.amount, d.date.clone()))
        .ok_or_else(|| ApiError::internal("empty projection"))?;
    let lowest_low =
        window.iter().map(|d| d.low.minor - pay.amount).min().unwrap_or(before - pay.amount);
    let floor = biz.buffer.max(0);
    let answer = if lowest.0 < 0 {
        CanPayAnswer::No
    } else if lowest.0 < floor || lowest_low < floor {
        CanPayAnswer::Tight
    } else {
        CanPayAnswer::Yes
    };
    let said = |d: &str| spoken_iso(d, biz.as_of);
    let through = window.last().map(|d| said(&d.date)).unwrap_or_default();
    let text = match answer {
        CanPayAnswer::Yes => format!(
            "Yes. Paying {} on {} leaves at least {} through {through}, even if no \
                 estimated money arrives.",
            biz.money(pay.amount),
            said(&date.to_string()),
            biz.money(lowest_low),
        ),
        CanPayAnswer::Tight if lowest.0 < floor => format!(
            "Tight. After paying {} on {} the balance is expected to reach {} on {}, \
                 below your {} cushion.",
            biz.money(pay.amount),
            said(&date.to_string()),
            biz.money(lowest.0),
            said(&lowest.1),
            biz.money(floor),
        ),
        CanPayAnswer::Tight => format!(
            "Tight. Paying {} on {} leaves at least {} through {through}, but only if \
                 estimated income arrives. Without it the balance would reach {}.",
            biz.money(pay.amount),
            said(&date.to_string()),
            biz.money(lowest.0),
            biz.money(lowest_low),
        ),
        _ => format!(
            "No. Paying {} on {} is expected to take the balance to {} on {}.",
            biz.money(pay.amount),
            said(&date.to_string()),
            biz.money(lowest.0),
            said(&lowest.1),
        ),
    };

    // What drives the answer: the payment and the largest movements up to the low point.
    let low_day = parse_iso(&lowest.1)?;
    let mut drivers: Vec<Item> =
        inputs.items.iter().filter(|i| i.date <= low_day).cloned().collect();
    drivers.sort_by_key(|i| (std::cmp::Reverse(i.amount.unsigned_abs()), i.date));
    drivers.truncate(9);
    drivers.sort_by_key(|i| i.date);
    drivers.insert(
        0,
        Item {
            kind: CashItemKind::VendorBill,
            label: pay.label,
            date,
            amount: -pay.amount,
            certainty: Certainty::Confirmed,
            basis: "The payment you asked about".into(),
            category_id: None,
            r#ref: match pay.bills[..] {
                [id] => Some(RecordRef { kind: RefKind::VendorBill, id }),
                _ => None,
            },
            parts: Vec::new(),
            source_row_id: None,
            customer_id: None,
            sales_estimate: false,
        },
    );
    let assumptions: Vec<Assumption> = inputs
        .assumptions
        .into_iter()
        .filter(|a| a.enabled && a.kind != AssumptionKind::OpeningBalance)
        .collect();
    Ok(CanPay {
        answer,
        text,
        amount: biz.money(pay.amount),
        date: iso(date),
        balance_before: Some(biz.money(before)),
        balance_after: Some(biz.money(before - pay.amount)),
        lowest_after: Some(biz.money(lowest.0)),
        lowest_date: Some(lowest.1),
        items: super::calendar::cash_items(c, biz, &drivers)?,
        assumptions,
        caveat,
    })
}
