//! Short-term outlook and its assumptions. Takes `as_of`; never reads the clock.

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

use super::items::{self, Inputs, Item, kind_name};
use super::{Biz, balances};
use crate::api::types::{
    Adjustment, Assumption, AssumptionKind, AssumptionSaveReq, Avail, BusinessIdReq, Certainty,
    IdReq, Ok as Done, Outlook, OutlookDay, OutlookReq, Provenance,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::dates::{add_days, iso, parse_iso};
use crate::error::{ApiError, ApiResult};

pub const DEFAULT_HORIZON: u32 = 42;
pub const MAX_HORIZON: u32 = 182;
pub const DISCLAIMER: &str = "A scenario built from your records and the assumptions listed. It \
                              is not a guaranteed balance.";

pub fn horizon(days: Option<u32>) -> u32 {
    days.unwrap_or(DEFAULT_HORIZON).clamp(1, MAX_HORIZON)
}

pub fn no_balance<T>() -> Avail<T> {
    Avail::NotAvailable {
        reason: "No bank balance is known, so a projection has nowhere to start".into(),
        needs: vec!["A bank statement with a balance column, or an opening balance".into()],
    }
}

/// Daily balances. `expected` includes every item; `low` leaves out estimated money in.
pub fn project(biz: &Biz, opening: i64, items: &[Item], days: u32) -> ApiResult<Vec<OutlookDay>> {
    let mut out = Vec::with_capacity(days as usize);
    let (mut expected, mut low) = (opening, opening);
    let mut sorted: Vec<&Item> = items.iter().collect();
    sorted.sort_by_key(|i| i.date);
    let mut next = sorted.into_iter().peekable();
    for n in 0..i64::from(days) {
        let date = add_days(biz.as_of, n)?;
        let (mut inflows, mut outflows, mut count) = (0, 0, 0);
        while let Some(item) = next.next_if(|i| i.date <= date) {
            count += 1;
            expected += item.amount;
            if item.amount >= 0 {
                inflows += item.amount;
                if item.certainty == Certainty::Confirmed {
                    low += item.amount;
                }
            } else {
                outflows -= item.amount;
                low += item.amount;
            }
        }
        out.push(OutlookDay {
            date: iso(date),
            expected: biz.money(expected),
            low: biz.money(low),
            inflows: biz.money(inflows),
            outflows: biz.money(outflows),
            item_count: count,
        });
    }
    Ok(out)
}

pub fn build(
    biz: &Biz,
    opening: i64,
    items: &[Item],
    days: u32,
    assumptions: Vec<Assumption>,
) -> ApiResult<Outlook> {
    let series = project(biz, opening, items, days)?;
    // `days` is at least one, so both minima exist; the earliest day wins a tie.
    let lowest = |key: fn(&OutlookDay) -> i64| {
        series
            .iter()
            .min_by_key(|d| key(d))
            .cloned()
            .ok_or_else(|| ApiError::internal("empty projection"))
    };
    Ok(Outlook {
        as_of: iso(biz.as_of),
        opening: biz.money(opening),
        horizon_days: days,
        lowest_expected: lowest(|d| d.expected.minor)?,
        lowest_low: lowest(|d| d.low.minor)?,
        days: series,
        assumptions,
        disclaimer: DISCLAIMER.into(),
        opening_note: None,
        accounts_label: String::new(),
    })
}

/// Opening balance, items and assumptions, or `None` without a balance.
pub fn baseline(conn: &Connection, biz: &Biz) -> ApiResult<Option<(i64, Inputs)>> {
    let Some(opening) = balances::opening_for_forecast(conn, biz)? else { return Ok(None) };
    Ok(Some((opening, items::collect(conn, biz)?)))
}

/// Op `cash_outlook`. Daily expected and low balance with assumptions.
pub fn outlook(ctx: &Ctx, req: OutlookReq) -> ApiResult<Avail<Outlook>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let Some((opening, mut inputs)) = baseline(c, &biz)? else { return Ok(no_balance()) };
        let mut adjustments: Vec<Adjustment> = match req.scenario_id {
            Some(id) => super::scenario::stored(c, biz.id, id)?,
            None => Vec::new(),
        };
        adjustments.extend(req.adjustments.clone().unwrap_or_default());
        for a in &adjustments {
            super::scenario::adjust(c, &biz, &mut inputs.items, a)?;
        }
        let days = horizon(req.horizon_days);
        let mut data = build(&biz, opening, &inputs.items, days, inputs.assumptions)?;
        data.opening_note = balances::opening_note(c, &biz)?;
        data.accounts_label = balances::opening_label(c, &biz)?;
        Ok(Avail::Ok { data })
    })
}

/// Op `cash_assumptions_list`. Stored and history-derived assumptions with provenance.
pub fn assumptions_list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<Assumption>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        Ok(items::collect(c, &biz)?.assumptions)
    })
}

fn owned(conn: &Connection, table: &str, business_id: i64, id: Option<i64>) -> ApiResult<()> {
    let Some(id) = id else { return Ok(()) };
    // `table` is a literal from `check`.
    let found: bool = conn.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1 AND business_id = ?2)"),
        params![id, business_id],
        |r| r.get(0),
    )?;
    if found { Ok(()) } else { Err(ApiError::not_found("the record that assumption refers to")) }
}

fn check(conn: &Connection, biz: &Biz, a: &Assumption) -> ApiResult<()> {
    let bad = |m: &str| Err(ApiError::invalid(m));
    if a.label.trim().is_empty() || a.label.len() > 200 {
        return bad("give the assumption a short name");
    }
    if let Some(m) = &a.amount
        && m.currency != biz.currency
    {
        return bad("the amount must be in the business currency");
    }
    for d in [&a.date, &a.end_date].into_iter().flatten() {
        parse_iso(d)?;
    }
    if let Some(c) = &a.cadence
        && !["once", "weekly", "biweekly", "monthly", "quarterly", "annual"].contains(&c.as_str())
    {
        return bad("repeat must be once, weekly, biweekly, monthly, quarterly or annual");
    }
    if a.cadence.as_deref() == Some("once")
        && let Some(date) = &a.date
        && parse_iso(date)? < biz.as_of
    {
        return Err(ApiError::invalid(format!(
            "a one-off cannot be dated before {}",
            crate::dates::spoken(biz.as_of, biz.as_of)
        )));
    }
    match a.kind {
        AssumptionKind::PaymentDelay => {
            if a.customer_id.is_none() || !matches!(a.delay_days, Some(-60..=365)) {
                return bad("choose a customer and a number of days");
            }
        }
        AssumptionKind::CostChange => {
            if a.category_id.is_none() || !matches!(a.rate_ppm, Some(-1_000_000..=10_000_000)) {
                return bad("choose a category and a percentage");
            }
        }
        _ => {
            if a.amount.is_none() || a.date.is_none() {
                return bad("enter an amount and a date");
            }
        }
    }
    owned(conn, "customers", biz.id, a.customer_id)?;
    owned(conn, "vendors", biz.id, a.vendor_id)?;
    owned(conn, "categories", biz.id, a.category_id)
}

/// Op `cash_assumption_save`. Create or update an assumption.
pub fn assumption_save(ctx: &Ctx, req: AssumptionSaveReq) -> ApiResult<Assumption> {
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        let mut a = req.assumption.clone();
        check(tx, &biz, &a)?;
        a.provenance = Provenance::Owner;
        if a.basis.trim().is_empty() || a.id.is_none() {
            a.basis = format!("Entered by you on {}", crate::dates::short(biz.as_of, biz.as_of));
        }
        let certainty = if a.certainty == Certainty::Confirmed { "confirmed" } else { "estimate" };
        // A second override of the same derived assumption replaces the first.
        if a.id.is_none() {
            a.id = match a.kind {
                AssumptionKind::ExpectedInflow => tx
                    .query_row(
                        "SELECT id FROM forecast_assumptions WHERE business_id = ?1
                         AND scenario_id IS NULL AND kind = 'expected_inflow' AND label = ?2",
                        params![biz.id, a.label],
                        |r| r.get(0),
                    )
                    .optional()?,
                AssumptionKind::PaymentDelay => tx
                    .query_row(
                        "SELECT id FROM forecast_assumptions WHERE business_id = ?1
                         AND scenario_id IS NULL AND kind = 'payment_delay' AND customer_id = ?2",
                        params![biz.id, a.customer_id],
                        |r| r.get(0),
                    )
                    .optional()?,
                _ => None,
            };
        }
        let values = params![
            biz.id,
            kind_name(a.kind),
            a.label.trim(),
            a.amount.as_ref().map(|m| m.minor),
            a.rate_ppm,
            a.cadence,
            a.date,
            a.end_date,
            a.customer_id,
            a.vendor_id,
            a.category_id,
            certainty,
            a.basis,
            a.enabled,
            a.delay_days,
            a.id,
        ];
        let id = match a.id {
            Some(id) => {
                let n = tx.execute(
                    "UPDATE forecast_assumptions SET kind = ?2, label = ?3, amount_minor = ?4,
                         rate_ppm = ?5, cadence = ?6, anchor_date = ?7, end_date = ?8,
                         customer_id = ?9, vendor_id = ?10, category_id = ?11, certainty = ?12,
                         provenance = 'owner', basis = ?13, enabled = ?14, delay_days = ?15
                     WHERE id = ?16 AND business_id = ?1 AND scenario_id IS NULL",
                    values,
                )?;
                if n == 0 {
                    return Err(ApiError::not_found("that assumption"));
                }
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO forecast_assumptions (business_id, kind, label, amount_minor,
                         rate_ppm, cadence, anchor_date, end_date, customer_id, vendor_id,
                         category_id, certainty, provenance, basis, enabled, delay_days, id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 'owner', ?13,
                         ?14, ?15, ?16)",
                    values,
                )?;
                tx.last_insert_rowid()
            }
        };
        audit::append(
            tx,
            NewAudit {
                business_id: Some(biz.id),
                actor: "owner",
                action: "assumption.save",
                entity: Some(("assumption", id)),
                detail: json!({ "kind": kind_name(a.kind) }),
            },
        )?;
        a.id = Some(id);
        Ok(a)
    })
}

/// Op `cash_assumption_delete`. Delete a stored assumption.
pub fn assumption_delete(ctx: &Ctx, req: IdReq) -> ApiResult<Done> {
    ctx.db.write(|tx| {
        let n = tx.execute(
            "DELETE FROM forecast_assumptions WHERE id = ?1 AND business_id = ?2",
            params![req.id, req.business_id],
        )?;
        if n == 0 {
            return Err(ApiError::not_found("that assumption"));
        }
        audit::append(
            tx,
            NewAudit {
                business_id: Some(req.business_id),
                actor: "owner",
                action: "assumption.delete",
                entity: Some(("assumption", req.id)),
                detail: json!({}),
            },
        )?;
        Ok(Done { ok: true })
    })
}

/// Last day of a projection of `days` days.
pub fn last_day(biz: &Biz, days: u32) -> ApiResult<Date> {
    add_days(biz.as_of, i64::from(days) - 1)
}
