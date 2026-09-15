//! Cash calendar and collision weeks.

use jiff::civil::Date;
use rusqlite::{Connection, params};

use super::items::Item;
use super::{Biz, CASH_ACCOUNTS, INTERNAL_TRANSFER, Tags, balances, forecast};
use crate::api::types::{
    CalendarDay, CashCalendar, CashCalendarReq, CashItem, CashItemKind, Certainty, Drill,
    OutlookDay, RecordRef, RefKind, RowSet, WeekDay, WeekDetail, WeekGetReq, WeekSummary,
};
use crate::context::Ctx;
use crate::dates::{add_days, days_between, iso, parse_iso, short, week_start};
use crate::error::{ApiError, ApiResult};
use crate::shared::source_refs;

/// Past days with more bank rows than this are summarised as one line per direction.
const PAST_DAY_ITEMS: usize = 25;
const MAX_CALENDAR_DAYS: i64 = 200;

pub fn cash_items(conn: &Connection, biz: &Biz, items: &[Item]) -> ApiResult<Vec<CashItem>> {
    let ids: Vec<i64> = items.iter().filter_map(|i| i.source_row_id).collect();
    let sources = source_refs(conn, &ids)?;
    let mut tags = Tags::default();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(CashItem {
            r#ref: i.r#ref,
            label: i.label.clone(),
            date: iso(i.date),
            amount: biz.money(i.amount),
            kind: i.kind,
            certainty: i.certainty,
            basis: i.basis.clone(),
            category: tags.get(conn, i.category_id)?,
            sources: i.source_row_id.and_then(|id| sources.get(&id)).cloned().into_iter().collect(),
            drill: i.drill(biz.id),
        });
    }
    Ok(out)
}

/// What the bank actually recorded in `from..=to`, leaving out moves between own accounts.
pub fn actual_items(conn: &Connection, biz: &Biz, from: Date, to: Date) -> ApiResult<Vec<Item>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.id, t.posted_on, t.amount_minor, t.description_raw, t.category_id,
                t.source_row_id
         FROM bank_transactions t JOIN accounts a ON a.id = t.account_id
         WHERE t.business_id = ?1 AND t.currency = ?2 AND t.posted_on BETWEEN ?3 AND ?4
           AND a.kind IN {CASH_ACCOUNTS} AND NOT {INTERNAL_TRANSFER}
         ORDER BY t.posted_on, t.id"
    ))?;
    let mut out = Vec::new();
    let mut rows = stmt.query(params![biz.id, biz.currency, iso(from), iso(to)])?;
    while let Some(r) = rows.next()? {
        out.push(Item {
            kind: CashItemKind::BankTransaction,
            label: r.get(3)?,
            date: parse_iso(&r.get::<_, String>(1)?)?,
            amount: r.get(2)?,
            certainty: Certainty::Confirmed,
            basis: "In the bank records".into(),
            category_id: r.get(4)?,
            r#ref: Some(RecordRef { kind: RefKind::BankTransaction, id: r.get(0)? }),
            parts: Vec::new(),
            source_row_id: Some(r.get(5)?),
            customer_id: None,
            sales_estimate: false,
        });
    }
    Ok(out)
}

/// A projection shared by every week and day of one request.
pub struct Projection {
    pub opening: Option<i64>,
    pub items: Vec<Item>,
    pub days: Vec<OutlookDay>,
    pub missing: Vec<String>,
}

pub fn projection(conn: &Connection, biz: &Biz, scenario: Option<i64>) -> ApiResult<Projection> {
    let opening = balances::opening_for_forecast(conn, biz)?;
    let mut inputs = super::items::collect(conn, biz)?;
    if let Some(id) = scenario {
        for a in super::scenario::stored(conn, biz.id, id)? {
            super::scenario::adjust(conn, biz, &mut inputs.items, &a)?;
        }
    }
    let days = match opening {
        Some(o) => forecast::project(biz, o, &inputs.items, super::items::MAX_HORIZON_DAYS as u32)?,
        None => Vec::new(),
    };
    Ok(Projection { opening, items: inputs.items, days, missing: inputs.missing })
}

impl Projection {
    pub fn day(&self, biz: &Biz, date: Date) -> Option<&OutlookDay> {
        usize::try_from(days_between(biz.as_of, date)).ok().and_then(|n| self.days.get(n))
    }
}

/// The items of the Monday-to-Sunday week starting `start`: what is still to come for the
/// current and later weeks, what happened for weeks entirely in the past.
pub fn week_items(
    conn: &Connection,
    biz: &Biz,
    p: &Projection,
    start: Date,
) -> ApiResult<Vec<Item>> {
    let end = add_days(start, 6)?;
    if end < biz.as_of {
        return actual_items(conn, biz, start, end);
    }
    Ok(p.items.iter().filter(|i| i.date >= start && i.date <= end).cloned().collect())
}

/// A week's totals and whether it is a collision week, with the lowest low-case balance.
pub fn summarise(
    biz: &Biz,
    p: &Projection,
    start: Date,
    items: &[Item],
) -> ApiResult<(WeekSummary, Option<i64>)> {
    let end = add_days(start, 6)?;
    let inflows: i64 = items.iter().filter(|i| i.amount > 0).map(|i| i.amount).sum();
    let outflows: i64 = -items.iter().filter(|i| i.amount < 0).map(|i| i.amount).sum::<i64>();
    let estimated: i64 = items
        .iter()
        .filter(|i| i.amount > 0 && i.certainty == Certainty::Estimate)
        .map(|i| i.amount)
        .sum();
    let mut lowest = None;
    if end >= biz.as_of {
        let mut d = start.max(biz.as_of);
        while d <= end {
            if let Some(day) = p.day(biz, d) {
                lowest = Some(lowest.map_or(day.low.minor, |l: i64| l.min(day.low.minor)));
            }
            d = add_days(d, 1)?;
        }
    }
    let mut obligations: Vec<&Item> = items.iter().filter(|i| i.amount < 0).collect();
    // A week that expects more in than it pays out is not a collision, whatever the low
    // case says about the weeks before it.
    let collision =
        obligations.len() >= 2 && outflows > inflows && lowest.is_some_and(|l| l < biz.buffer);
    let reason = lowest.filter(|_| collision).map(|low| {
        obligations.sort_by_key(|i| (i.amount, i.date));
        let causes: Vec<String> = obligations
            .iter()
            .take(3)
            .map(|i| {
                format!("{} {} on {}", i.label, biz.money(-i.amount), short(i.date, biz.as_of))
            })
            .collect();
        let cushion = if biz.buffer > 0 {
            format!(", below your {} cushion", biz.money(biz.buffer))
        } else {
            String::new()
        };
        let due = match obligations.len() {
            1 => format!("One payment of {} falls due.", biz.money(outflows)),
            n => format!("{n} payments totaling {} fall due.", biz.money(outflows)),
        };
        format!(
            "{due} Without estimated income the balance drops to {}{cushion}. Income expected \
             this week is {}, of which {} is an estimate. Largest: {}.",
            biz.money(low),
            biz.money(inflows),
            biz.money(estimated),
            causes.join("; "),
        )
    });
    Ok((
        WeekSummary {
            week_start: iso(start),
            week_end: iso(end),
            inflows: biz.money(inflows),
            outflows: biz.money(outflows),
            collision,
            reason,
            outflows_exceed_expected: outflows > inflows,
        },
        lowest,
    ))
}

/// Op `cash_calendar`. Expected money in and out by day, with collision weeks.
pub fn calendar(ctx: &Ctx, req: CashCalendarReq) -> ApiResult<CashCalendar> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let (start, end) = (parse_iso(&req.start)?, parse_iso(&req.end)?);
        if start > end || days_between(start, end) >= MAX_CALENDAR_DAYS {
            return Err(ApiError::invalid("choose a range of at most 200 days"));
        }
        let p = projection(c, &biz, req.scenario_id)?;
        let mut missing = p.missing.clone();
        let through = balances::bank_through(c, &biz)?;

        let past = if start < biz.as_of {
            actual_items(c, &biz, start, add_days(biz.as_of, -1)?.min(end))?
        } else {
            Vec::new()
        };
        let mut days = Vec::new();
        let mut date = start;
        while date <= end {
            let (mut items, balance) = if date < biz.as_of {
                let items: Vec<Item> = past.iter().filter(|i| i.date == date).cloned().collect();
                let balance = match through {
                    Some(t) if date <= t => balances::forecast_balance_on(c, &biz, date)?,
                    _ => None,
                };
                (items, balance)
            } else {
                let items = p.items.iter().filter(|i| i.date == date).cloned().collect();
                (items, p.day(&biz, date).map(|d| d.expected.minor))
            };
            let inflows = items.iter().filter(|i| i.amount > 0).map(|i| i.amount).sum();
            let outflows = -items.iter().filter(|i| i.amount < 0).map(|i| i.amount).sum::<i64>();
            if date < biz.as_of && items.len() > PAST_DAY_ITEMS {
                items = summarised(&items);
            }
            days.push(CalendarDay {
                date: iso(date),
                inflows: biz.money(inflows),
                outflows: biz.money(outflows),
                balance: balance.map(|b| biz.money(b)),
                items: cash_items(c, &biz, &items)?,
            });
            date = add_days(date, 1)?;
        }

        let mut weeks = Vec::new();
        let mut monday = week_start(start);
        while monday <= end {
            let items = week_items(c, &biz, &p, monday)?;
            weeks.push(summarise(&biz, &p, monday, &items)?.0);
            monday = add_days(monday, 7)?;
        }
        if p.opening.is_none() {
            missing.push("Balances and collision weeks need a bank balance".into());
        }
        Ok(CashCalendar { as_of: iso(biz.as_of), days, weeks, missing_data: missing })
    })
}

/// Replace a long day of bank rows with one line for money in and one for money out.
fn summarised(items: &[Item]) -> Vec<Item> {
    [true, false]
        .into_iter()
        .filter_map(|incoming| {
            let side: Vec<&Item> =
                items.iter().filter(|i| (i.amount > 0) == incoming && i.amount != 0).collect();
            let mut line = (*side.first()?).clone();
            line.amount = side.iter().map(|i| i.amount).sum();
            line.label = format!(
                "{} bank rows of money {}",
                side.len(),
                if incoming { "in" } else { "out" }
            );
            line.parts = side.iter().filter_map(|i| i.r#ref).collect();
            line.category_id = None;
            line.source_row_id = None;
            Some(line)
        })
        .collect()
}

/// Op `cash_week_get`. Every item behind one week.
pub fn week_get(ctx: &Ctx, req: WeekGetReq) -> ApiResult<WeekDetail> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let start = week_start(parse_iso(&req.week_start)?);
        let p = projection(c, &biz, req.scenario_id)?;
        let items = week_items(c, &biz, &p, start)?;
        let (summary, lowest) = summarise(&biz, &p, start, &items)?;
        let opening = if add_days(start, 6)? < biz.as_of {
            balances::forecast_balance_on(c, &biz, add_days(start, -1)?)?
        } else if start <= biz.as_of {
            p.opening
        } else {
            p.day(&biz, add_days(start, -1)?).map(|d| d.expected.minor)
        };
        let mut days = Vec::new();
        for n in 0..7 {
            let date = add_days(start, n)?;
            let sum = |sign: i64, all: bool| -> i64 {
                items
                    .iter()
                    .filter(|i| i.date == date && (all || i.certainty == Certainty::Estimate))
                    .map(|i| i.amount)
                    .filter(|a| a.signum() == sign)
                    .sum()
            };
            days.push(WeekDay {
                date: iso(date),
                inflows: biz.money(sum(1, true)),
                outflows: biz.money(-sum(-1, true)),
                estimated_inflows: biz.money(sum(1, false)),
                estimated_outflows: biz.money(-sum(-1, false)),
            });
        }
        Ok(WeekDetail {
            days,
            summary,
            opening_balance: opening.map(|m| biz.money(m)),
            lowest_balance: lowest.map(|m| biz.money(m)),
            items: cash_items(c, &biz, &items)?,
        })
    })
}

/// The drill behind a week's figures.
pub fn week_drill(biz: &Biz, start: Date) -> Drill {
    Drill::rows(biz.id, RowSet::Week { week_start: iso(start) })
}
