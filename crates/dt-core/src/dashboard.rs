//! Home screen figures. Definitions are in docs/API.md. Each figure that is a sum is built
//! from a list of lines, and the same list answers its drill, so the two cannot differ.
//!
//! Effective fee rate, spending by category and money routes come from the modules that own
//! them.
//!
//! Owner: package E.

use std::collections::{BTreeMap, HashMap};

use jiff::ToSpan;
use jiff::civil::Date;
use rusqlite::{Connection, params};

use crate::api::types::{
    AccountBalance, Avail, CashAvailable, CashBucket, CashItemKind, CashMovement, CategorySpend,
    CollisionWeek, ComingIn, Dashboard, DashboardReq, Drill, DueSoon, EffectiveFee, ExceptionKind,
    ExplainedGauge, FeesReq, Figure, FigureValue, Freshness, Headline, MoneyRoute, PageReq, Period,
    PeriodKind, PeriodSelector, PriorityItem, RecordRef, RefKind, RouteGetReq, RoutesListReq,
    RowPage, RowSet, RowsQueryReq, Section, Severity, SparkPoint, SpendingReq, StageState, Tone,
    Unexplained,
};
use crate::cash::balances::{self, CashPosition};
use crate::cash::calendar::{self, Projection};
use crate::cash::items::{self, Inputs};
use crate::cash::{
    Biz, CASH_ACCOUNTS, CONFIRMED, INTERNAL_TRANSFER, add_business_days, business_days_between,
    category_tag, forecast,
};
use crate::context::Ctx;
use crate::dates::{add_days, days_between, iso, parse_iso, week_start};
use crate::error::{ApiError, ApiResult};
use crate::shared::resolve_period;
use crate::transactions::{Line, page_lines};

const DUE_SOON_DAYS: u32 = 14;
const UNEXPLAINED_DAYS: i64 = 90;
/// Business days past the arrival date before a payout counts as missing.
const MISSING_AFTER: i64 = 3;
/// Bank records older than this many days are called out as stale.
const STALE_AFTER_DAYS: i64 = 7;
const OUTLOOK_DAYS: u32 = 42;
const PRIORITY_LIMIT: i64 = 8;
const GAUGE_DEFINITION: &str = "Share of this period's deposited value that is matched to sales, \
                                payouts or invoices.";

fn unavailable<T>(reason: &str, needs: &[&str]) -> Avail<T> {
    Avail::NotAvailable {
        reason: reason.into(),
        needs: needs.iter().map(|n| (*n).to_string()).collect(),
    }
}

fn has_rows(conn: &Connection, biz: &Biz, table: &str) -> ApiResult<bool> {
    // `table` is always a literal in this module.
    Ok(conn.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE business_id = ?1)"),
        [biz.id],
        |r| r.get(0),
    )?)
}

// ---------------------------------------------------------------- deposits

/// Money into a cash account that is not a move between the business's own accounts.
struct Deposit {
    line: Line,
    amount: i64,
    confirmed: bool,
    /// Absolute difference on its confirmed matches.
    difference: i64,
}

impl Deposit {
    fn explained(&self) -> i64 {
        if self.confirmed { (self.amount - self.difference).max(0) } else { 0 }
    }
}

fn deposits(conn: &Connection, biz: &Biz, from: Date, to: Date) -> ApiResult<Vec<Deposit>> {
    // A match covering several deposits counts its difference once, on the first of them.
    let mut confirmed: HashMap<i64, i64> = HashMap::new();
    let mut counted = std::collections::HashSet::new();
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT t.id, g.id, abs(g.difference_minor)
         FROM bank_transactions t
         CROSS JOIN match_members m
           ON m.record_kind = 'bank_transaction' AND m.record_id = t.id
         CROSS JOIN match_groups g ON g.id = m.match_group_id AND g.status IN {CONFIRMED}
         WHERE t.business_id = ?1 AND t.posted_on BETWEEN ?2 AND ?3 AND t.amount_minor > 0
         ORDER BY t.id, g.id"
    ))?;
    let mut rows = stmt.query(params![biz.id, iso(from), iso(to)])?;
    while let Some(r) = rows.next()? {
        let entry = confirmed.entry(r.get(0)?).or_insert(0);
        if counted.insert(r.get::<_, i64>(1)?) {
            *entry += r.get::<_, i64>(2)?;
        }
    }
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT t.id, t.posted_on, t.amount_minor, t.description_raw, t.counterparty_raw,
                t.category_id, t.source_row_id
         FROM bank_transactions t
         WHERE t.business_id = ?1 AND t.currency = ?2 AND t.posted_on BETWEEN ?3 AND ?4
           AND t.amount_minor > 0
           AND t.account_id IN (SELECT id FROM accounts WHERE kind IN {CASH_ACCOUNTS}
                                AND is_active = 1)
           AND NOT {INTERNAL_TRANSFER}
         ORDER BY t.posted_on, t.id"
    ))?;
    let mut out = Vec::new();
    let mut rows = stmt.query(params![biz.id, biz.currency, iso(from), iso(to)])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let amount: i64 = r.get(2)?;
        let mut line = Line::new(RefKind::BankTransaction, id, r.get(3)?, amount);
        line.date = Some(r.get(1)?);
        line.counterparty = r.get(4)?;
        line.category_id = r.get(5)?;
        line.source_row_id = Some(r.get(6)?);
        out.push(Deposit {
            line,
            amount,
            confirmed: confirmed.contains_key(&id),
            difference: confirmed.get(&id).copied().unwrap_or(0),
        });
    }
    Ok(out)
}

/// Deposits of a period up to `as_of`.
fn period_deposits(conn: &Connection, biz: &Biz, period: &Period) -> ApiResult<Vec<Deposit>> {
    deposits(conn, biz, parse_iso(&period.start)?, parse_iso(&period.end)?.min(biz.as_of))
}

fn explained_line(d: Deposit) -> Line {
    let (explained, amount) = (d.explained(), d.amount);
    let mut line = d.line;
    line.state = Some(match () {
        () if explained == amount => StageState::Matched,
        () if d.confirmed => StageState::Partial,
        () => StageState::Missing,
    });
    line.amount = explained;
    line
}

fn open_line(biz: &Biz, d: Deposit) -> Line {
    let open = d.amount - d.explained();
    let amount = d.amount;
    let mut line = explained_line(d);
    line.figures.push(Figure {
        label: "Deposit amount".into(),
        value: FigureValue::Money { money: biz.money(amount) },
    });
    line.amount = open;
    line
}

/// Payouts whose money should have been in the imported bank records by now.
fn missing_payouts(conn: &Connection, biz: &Biz) -> ApiResult<Vec<Line>> {
    let mut lines = Vec::new();
    let first: Option<String> = conn.query_row(
        "SELECT min(posted_on) FROM bank_transactions WHERE business_id = ?1",
        [biz.id],
        |r| r.get(0),
    )?;
    let (Some(first), Some(through)) = (first, balances::bank_through(conn, biz)?) else {
        return Ok(lines);
    };
    let first = parse_iso(&first)?;
    let mut proposed = conn.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM match_members pm
             JOIN match_groups g ON g.id = pm.match_group_id AND g.status = 'proposed'
             JOIN match_members bm ON bm.match_group_id = g.id
                  AND bm.record_kind = 'bank_transaction'
             WHERE pm.record_kind = 'payout' AND pm.record_id = ?1)",
    )?;
    for p in items::open_payouts(conn, biz)? {
        if p.arrival_on < first || business_days_between(p.arrival_on, through) < MISSING_AFTER {
            continue;
        }
        // A deposit awaiting a decision is already counted among the unmatched deposits.
        if proposed.query_row([p.id], |r| r.get(0))? {
            continue;
        }
        let mut line = Line::new(
            RefKind::Payout,
            p.id,
            format!("{} payout {} has not arrived", p.processor, p.external_id),
            p.amount,
        );
        line.date = Some(iso(p.arrival_on));
        line.counterparty = Some(p.processor);
        line.source_row_id = Some(p.source_row_id);
        line.state = Some(StageState::Missing);
        lines.push(line);
    }
    Ok(lines)
}

/// Everything unexplained: recent unmatched deposits, differences on confirmed matches and
/// missing payouts.
fn unexplained_lines(conn: &Connection, biz: &Biz) -> ApiResult<Vec<Line>> {
    let from = add_days(biz.as_of, 1 - UNEXPLAINED_DAYS)?;
    let mut lines: Vec<Line> = deposits(conn, biz, from, biz.as_of)?
        .into_iter()
        .filter(|d| !d.confirmed)
        .map(|d| open_line(biz, d))
        .collect();
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT g.id, g.kind, abs(g.difference_minor), substr(g.created_at, 1, 10),
                t.posted_on, t.description_raw, t.source_row_id
         FROM match_groups g
         LEFT JOIN bank_transactions t ON g.anchor_kind = 'bank_transaction' AND t.id = g.anchor_id
         WHERE g.business_id = ?1 AND g.difference_minor <> 0 AND g.status IN {CONFIRMED}
           AND g.currency = ?2
         ORDER BY g.id"
    ))?;
    let mut rows = stmt.query(params![biz.id, biz.currency])?;
    while let Some(r) = rows.next()? {
        let kind: String = r.get(1)?;
        let bank: Option<String> = r.get(5)?;
        let what = kind.replace('_', " ");
        let mut line = Line::new(
            RefKind::MatchGroup,
            r.get(0)?,
            match &bank {
                Some(d) => format!("Difference on a confirmed {what} match: {d}"),
                None => format!("Difference on a confirmed {what} match"),
            },
            r.get(2)?,
        );
        line.date = r.get::<_, Option<String>>(4)?.or(r.get(3)?);
        line.source_row_id = r.get(6)?;
        line.state = Some(StageState::Partial);
        line.basis = Some("The amounts in this match do not add up".into());
        lines.push(line);
    }
    lines.extend(missing_payouts(conn, biz)?);
    Ok(lines)
}

// ---------------------------------------------------------------- other figures

fn cash_lines(conn: &Connection, biz: &Biz) -> ApiResult<Vec<Line>> {
    Ok(match balances::position(conn, biz)? {
        CashPosition::Stated { accounts, .. } => accounts
            .into_iter()
            .map(|a| {
                let mut line =
                    Line::new(RefKind::Account, a.id, format!("{} balance", a.name), a.amount);
                line.date = Some(iso(a.date));
                line.source_row_id = a.source_row_id;
                line
            })
            .collect(),
        CashPosition::Entered { assumption_id, opening, opening_date, .. } => {
            let mut line = Line::new(
                RefKind::Assumption,
                assumption_id,
                "Opening balance you entered".into(),
                opening,
            );
            line.date = Some(iso(opening_date));
            line.basis = Some("Entered by you; no statement states a balance".into());
            let mut lines = vec![line];
            let mut stmt = conn.prepare(&format!(
                "SELECT id, posted_on, amount_minor, description_raw, source_row_id
                 FROM bank_transactions
                 WHERE business_id = ?1 AND posted_on > ?2 AND posted_on <= ?3
                   AND currency = ?4
                   AND account_id IN (SELECT id FROM accounts WHERE kind IN {CASH_ACCOUNTS}
                                      AND is_active = 1)"
            ))?;
            let mut rows =
                stmt.query(params![biz.id, iso(opening_date), iso(biz.as_of), biz.currency])?;
            while let Some(r) = rows.next()? {
                let mut line = Line::new(RefKind::BankTransaction, r.get(0)?, r.get(3)?, r.get(2)?);
                line.date = Some(r.get(1)?);
                line.source_row_id = Some(r.get(4)?);
                lines.push(line);
            }
            lines
        }
        CashPosition::Unknown => Vec::new(),
    })
}

/// Money expected but not landed, with the earliest expected date from `as_of`.
fn coming_in_lines(conn: &Connection, biz: &Biz) -> ApiResult<(Vec<Line>, Option<Date>)> {
    let mut lines = Vec::new();
    let mut next: Option<Date> = None;
    let mut see = |d: Date| {
        if d >= biz.as_of {
            next = Some(next.map_or(d, |n| n.min(d)));
        }
    };
    for p in items::open_payouts(conn, biz)? {
        see(p.arrival_on);
        let mut line = Line::new(
            RefKind::Payout,
            p.id,
            format!("{} payout {}", p.processor, p.external_id),
            p.amount,
        );
        line.date = Some(iso(p.arrival_on));
        line.counterparty = Some(p.processor);
        line.source_row_id = Some(p.source_row_id);
        line.state = Some(StageState::InTransit);
        lines.push(line);
    }
    for e in items::unpaid_entries(conn, biz)? {
        see(add_business_days(e.occurred_on, e.lag_days)?);
        let description = e.description.unwrap_or_else(|| e.entry_type.clone());
        let mut line = Line::new(RefKind::BalanceEntry, e.id, description, e.net);
        line.date = Some(iso(e.occurred_on));
        line.counterparty = Some(e.processor);
        line.source_row_id = Some(e.source_row_id);
        line.basis = Some("Not yet in a payout".into());
        lines.push(line);
    }
    let delays = items::stored_assumptions(conn, biz)?
        .into_iter()
        .filter(|a| a.enabled)
        .filter_map(|a| Some((a.customer_id?, i64::from(a.delay_days?))))
        .collect();
    for i in items::open_invoices(conn, biz, &delays)? {
        see(i.expected_on);
        let mut line = Line::new(RefKind::Invoice, i.id, format!("Invoice {}", i.number), i.open);
        line.date = Some(iso(i.due_on));
        line.counterparty = Some(i.customer);
        line.source_row_id = Some(i.source_row_id);
        line.basis = Some(i.basis);
        lines.push(line);
    }
    Ok((lines, next))
}

/// Bills, commitments and repeating charges falling due within `window` days.
fn due_lines(conn: &Connection, biz: &Biz, window: u32, inputs: &Inputs) -> ApiResult<Vec<Line>> {
    let until = add_days(biz.as_of, i64::from(window))?;
    let mut lines = Vec::new();
    for b in items::bills(conn, biz)? {
        if b.unpaid == 0 || b.disputed || b.due_on > until {
            continue;
        }
        let mut line = Line::new(RefKind::VendorBill, b.id, b.label(), b.unpaid);
        line.date = Some(iso(b.due_on));
        line.counterparty = Some(b.vendor);
        line.category_id = b.category_id;
        line.source_row_id = Some(b.source_row_id);
        if b.due_on < biz.as_of {
            line.basis = Some("Overdue".into());
        }
        lines.push(line);
    }
    for i in &inputs.items {
        let scheduled = matches!(
            i.kind,
            CashItemKind::Payroll
                | CashItemKind::Rent
                | CashItemKind::Recurring
                | CashItemKind::Commitment
        );
        if !scheduled || i.amount >= 0 || i.date > until {
            continue;
        }
        let Some(r) = i.r#ref else { continue };
        let mut line = Line::new(r.kind, r.id, i.label.clone(), -i.amount);
        line.date = Some(iso(i.date));
        line.category_id = i.category_id;
        line.source_row_id = i.source_row_id;
        line.basis = Some(i.basis.clone());
        lines.push(line);
    }
    Ok(lines)
}

/// Rows for the CashAvailable, ComingIn, DueSoon, Unexplained and Explained row sets.
pub fn rows(conn: &Connection, req: &RowsQueryReq) -> ApiResult<RowPage> {
    let biz = Biz::load(conn, req.business_id)?;
    let (title, definition, lines) = match &req.query {
        RowSet::CashAvailable => (
            "Cash available".to_string(),
            "Latest stated balance of each checking, savings and cash account.".to_string(),
            cash_lines(conn, &biz)?,
        ),
        RowSet::ComingIn => (
            "Coming in".into(),
            "Payouts not yet in the bank, processor money not yet paid out, and unpaid invoices."
                .into(),
            coming_in_lines(conn, &biz)?.0,
        ),
        RowSet::DueSoon { window_days } => {
            let window = (*window_days).min(180);
            let inputs = items::collect(conn, &biz)?;
            (
                format!("Due in {window} days"),
                "Unpaid bills, overdue included, plus commitments and repeating charges.".into(),
                due_lines(conn, &biz, window, &inputs)?,
            )
        }
        RowSet::Unexplained { period: None } => (
            "Unexplained".into(),
            "Unmatched deposits of the last 90 days, differences on confirmed matches and \
             missing payouts."
                .into(),
            unexplained_lines(conn, &biz)?,
        ),
        RowSet::Unexplained { period: Some(selector) } => {
            let period = resolve_period(Some(selector), biz.as_of)?;
            let lines = period_deposits(conn, &biz, &period)?
                .into_iter()
                .filter(|d| d.explained() < d.amount)
                .map(|d| open_line(&biz, d))
                .collect();
            (
                format!("Not yet explained, {}", period.label),
                "The part of each deposit that no confirmed match accounts for.".into(),
                lines,
            )
        }
        RowSet::Explained { period } => {
            let period = resolve_period(Some(period), biz.as_of)?;
            let lines =
                period_deposits(conn, &biz, &period)?.into_iter().map(explained_line).collect();
            (format!("Explained value, {}", period.label), GAUGE_DEFINITION.into(), lines)
        }
        _ => return Err(ApiError::invalid("that row set is not a home-screen figure")),
    };
    page_lines(conn, &biz, &title, Some(definition), lines, req)
}

fn sum(lines: &[Line]) -> i64 {
    lines.iter().map(|l| l.amount).sum()
}

fn cash_available(conn: &Connection, biz: &Biz) -> ApiResult<Avail<CashAvailable>> {
    let position = balances::position(conn, biz)?;
    let (Some(amount), Some(as_of)) = (position.amount(), position.date(biz.as_of)) else {
        return Ok(unavailable(
            "No bank balance is known",
            &["A bank statement with a balance column, or an opening balance"],
        ));
    };
    let (accounts, missing, record) = match position {
        CashPosition::Stated { accounts, missing } => (
            accounts
                .into_iter()
                .map(|a| {
                    let r#ref = RecordRef { kind: RefKind::Account, id: a.id };
                    AccountBalance {
                        r#ref,
                        name: a.name,
                        kind: a.kind,
                        amount: biz.money(a.amount),
                        as_of: iso(a.date),
                        drill: Drill::rows(biz.id, RowSet::Records { refs: vec![r#ref] }),
                    }
                })
                .collect(),
            missing,
            None,
        ),
        CashPosition::Entered { assumption_id, .. } => (
            Vec::new(),
            Vec::new(),
            Some(RecordRef { kind: RefKind::Assumption, id: assumption_id }),
        ),
        CashPosition::Unknown => (Vec::new(), Vec::new(), None),
    };
    let mut sparkline = Vec::new();
    for week in (0..8).rev() {
        let day = add_days(biz.as_of, -7 * week)?;
        if let Some(value) = balances::balance_on(conn, biz, day)? {
            sparkline.push(SparkPoint { date: iso(day), value_minor: value });
        }
    }
    Ok(Avail::Ok {
        data: CashAvailable {
            r#ref: record,
            amount: biz.money(amount),
            as_of: iso(as_of),
            accounts,
            drill: Drill::rows(biz.id, RowSet::CashAvailable),
            sparkline,
            missing,
        },
    })
}

fn coming_in(conn: &Connection, biz: &Biz) -> ApiResult<Avail<ComingIn>> {
    if !(has_rows(conn, biz, "payouts")?
        || has_rows(conn, biz, "processor_balance_entries")?
        || has_rows(conn, biz, "customer_invoices")?)
    {
        return Ok(unavailable(
            "Nothing that shows money on its way has been imported",
            &["Processor payout and balance exports", "Customer invoices"],
        ));
    }
    let (lines, next) = coming_in_lines(conn, biz)?;
    Ok(Avail::Ok {
        data: ComingIn {
            amount: biz.money(sum(&lines)),
            count: lines.len() as i64,
            next_date: next.map(iso),
            drill: Drill::rows(biz.id, RowSet::ComingIn),
            sparkline: Vec::new(),
        },
    })
}

fn due_soon(conn: &Connection, biz: &Biz, inputs: &Inputs) -> ApiResult<Avail<DueSoon>> {
    if !(has_rows(conn, biz, "vendor_bills")?
        || has_rows(conn, biz, "recurring_series")?
        || has_rows(conn, biz, "forecast_assumptions")?)
    {
        return Ok(unavailable(
            "No bills or regular payments are known",
            &["A vendor bill list, or enough bank history to find regular charges"],
        ));
    }
    let lines = due_lines(conn, biz, DUE_SOON_DAYS, inputs)?;
    Ok(Avail::Ok {
        data: DueSoon {
            amount: biz.money(sum(&lines)),
            count: lines.len() as i64,
            window_days: DUE_SOON_DAYS,
            drill: Drill::rows(biz.id, RowSet::DueSoon { window_days: DUE_SOON_DAYS }),
            sparkline: Vec::new(),
        },
    })
}

/// The gauge for the requested period, and the previous period's value.
fn gauge(
    conn: &Connection,
    biz: &Biz,
    requested: Option<&PeriodSelector>,
) -> ApiResult<Avail<ExplainedGauge>> {
    let mut selector = requested.cloned().unwrap_or(PeriodSelector {
        kind: PeriodKind::Month,
        anchor: None,
        start: None,
        end: None,
    });
    let period = resolve_period(Some(&selector), biz.as_of)?;
    if selector.kind != PeriodKind::Custom && selector.anchor.is_none() {
        selector.anchor = Some(iso(biz.as_of));
    }
    let measure = |p: &Period| -> ApiResult<Option<(i64, i64, i64)>> {
        let list = period_deposits(conn, biz, p)?;
        let total: i64 = list.iter().map(|d| d.amount).sum();
        let explained: i64 = list.iter().map(Deposit::explained).sum();
        let open = list.iter().filter(|d| d.explained() < d.amount).count() as i64;
        Ok((total > 0).then_some((explained, total, open)))
    };
    let Some((explained, total, open)) = measure(&period)? else {
        return Ok(unavailable("No deposits in this period", &["A bank statement"]));
    };
    let ppm = |explained: i64, total: i64| {
        i64::try_from(i128::from(explained) * 1_000_000 / i128::from(total)).unwrap_or(0)
    };
    let before = add_days(parse_iso(&period.start)?, -1)?;
    let previous = match selector.kind {
        PeriodKind::Month | PeriodKind::Quarter => {
            let s = PeriodSelector { anchor: Some(iso(before)), ..selector.clone() };
            resolve_period(Some(&s), biz.as_of)?
        }
        _ => {
            let length = days_between(parse_iso(&period.start)?, parse_iso(&period.end)?);
            Period {
                start: iso(add_days(before, -length)?),
                end: iso(before),
                label: String::new(),
            }
        }
    };
    let previous_ppm = measure(&previous)?.map(|(e, t, _)| ppm(e, t));
    let mut shown = period.clone();
    if parse_iso(&shown.end)? > biz.as_of {
        shown.label.push_str(" to date");
    }
    Ok(Avail::Ok {
        data: ExplainedGauge {
            value_ppm: ppm(explained, total),
            explained: biz.money(explained),
            total: biz.money(total),
            period: shown,
            definition: GAUGE_DEFINITION.into(),
            open_count: open,
            previous_ppm,
            drill: Drill::rows(biz.id, RowSet::Unexplained { period: Some(selector) }),
        },
    })
}

fn cash_movement(conn: &Connection, biz: &Biz) -> ApiResult<Avail<CashMovement>> {
    let first: Option<String> = conn.query_row(
        "SELECT min(posted_on) FROM bank_transactions WHERE business_id = ?1 AND posted_on <= ?2",
        params![biz.id, iso(biz.as_of)],
        |r| r.get(0),
    )?;
    let Some(first) = first else {
        return Ok(unavailable("No bank records yet", &["A bank statement"]));
    };
    let first_month = parse_iso(&first)?.first_of_month();
    let oldest = biz
        .as_of
        .first_of_month()
        .checked_sub(11.months())
        .map_err(|_| ApiError::invalid("date is out of range"))?
        .max(first_month);
    let mut totals: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT substr(t.posted_on, 1, 7),
                ifnull(sum(max(t.amount_minor, 0)), 0), ifnull(sum(max(-t.amount_minor, 0)), 0)
         FROM bank_transactions t
         WHERE t.business_id = ?1 AND t.currency = ?2 AND t.posted_on BETWEEN ?3 AND ?4
           AND t.account_id IN (SELECT id FROM accounts WHERE kind IN {CASH_ACCOUNTS}
                                AND is_active = 1)
           AND NOT {INTERNAL_TRANSFER}
         GROUP BY 1"
    ))?;
    let mut rows = stmt.query(params![biz.id, biz.currency, iso(oldest), iso(biz.as_of)])?;
    while let Some(r) = rows.next()? {
        totals.insert(r.get(0)?, (r.get(1)?, r.get(2)?));
    }
    let mut buckets = Vec::new();
    let mut month = oldest;
    while month <= biz.as_of {
        let end = month.last_of_month().min(biz.as_of);
        let (incoming, outgoing) =
            totals.get(&month.strftime("%Y-%m").to_string()).copied().unwrap_or_default();
        buckets.push(CashBucket {
            label: month.strftime("%b %Y").to_string(),
            start: iso(month),
            end: iso(end),
            r#in: biz.money(incoming),
            out: biz.money(outgoing),
            net: biz.money(incoming - outgoing),
            drill: Drill::rows(
                biz.id,
                RowSet::CashMovement { start: iso(month), end: iso(end), direction: None },
            ),
            is_current: month == biz.as_of.first_of_month(),
        });
        month =
            month.checked_add(1.month()).map_err(|_| ApiError::invalid("date is out of range"))?;
    }
    let last = |n: usize| buckets[buckets.len().saturating_sub(n)..].to_vec();
    Ok(Avail::Ok { data: CashMovement { months3: last(3), months6: last(6), months12: last(12) } })
}

fn kind_presentation(kind: ExceptionKind) -> (&'static str, Section) {
    use ExceptionKind as K;
    match kind {
        K::MissingDeposit | K::DelayedPayout => ("Trace the payout", Section::MoneyIn),
        K::UnmatchedTransfer => ("Choose what it pays", Section::MoneyIn),
        K::UnexplainedDifference | K::ProcessorBankMismatch => {
            ("Check the difference", Section::MoneyIn)
        }
        K::DuplicateDeposit => ("Check the deposits", Section::MoneyIn),
        K::UnaccountedRefund => ("Find the refund", Section::MoneyIn),
        K::UnusualChargeback | K::ChargebackDeadline => ("Open the case", Section::Chargebacks),
        K::DuplicateBill | K::DuplicateCharge => ("Compare the copies", Section::MoneyOut),
        K::MissingCredit => ("Find the credit", Section::MoneyOut),
        K::PriceIncrease | K::ThreeWayMismatch => ("Review the bill", Section::MoneyOut),
        K::NewFee | K::FeeIncrease => ("Review the fee", Section::Fees),
        K::OverdueInvoice | K::BrokenPromise => ("Write a reminder", Section::Receivables),
        K::BillDue => ("Review the bill", Section::MoneyOut),
        K::SubscriptionIncrease => ("Review the charge", Section::Recurring),
        K::CollisionWeek => ("Open the week", Section::Cash),
        K::NeedsReview => ("Review", Section::Home),
    }
}

/// The three parts of the score defined in docs/API.md, in words.
fn score_explanation(severity: Severity, due: Option<Date>, as_of: Date, score: i64) -> String {
    let (base, word) = match severity {
        Severity::Urgent => (3000, "urgent"),
        Severity::Soon => (2000, "soon"),
        Severity::Watch => (1000, "watch"),
    };
    let time = due.map_or(0, |d| (500 - 25 * days_between(as_of, d).max(0)).max(0));
    format!(
        "{base} because it is {word}, {time} for how close the date is, {} for the size of the \
         amount against cash available",
        (score - base - time).max(0)
    )
}

fn priority_items(conn: &Connection, biz: &Biz) -> ApiResult<Vec<PriorityItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, title, summary, severity, priority_score, cash_impact_minor, due_on,
                category_id
         FROM exception_cases
         WHERE business_id = ?1
           AND (status = 'open' OR (status = 'snoozed' AND snooze_until <= ?2))
         ORDER BY priority_score DESC, id LIMIT ?3",
    )?;
    let mut out = Vec::new();
    let mut rows = stmt.query(params![biz.id, iso(biz.as_of), PRIORITY_LIMIT])?;
    while let Some(r) = rows.next()? {
        let kind: ExceptionKind = serde_json::from_value(r.get::<_, String>(1)?.into())
            .unwrap_or(ExceptionKind::NeedsReview);
        let severity = match r.get::<_, String>(4)?.as_str() {
            "urgent" => Severity::Urgent,
            "soon" => Severity::Soon,
            _ => Severity::Watch,
        };
        let score: i64 = r.get(5)?;
        let amount = r.get::<_, Option<i64>>(6)?.map(|a| biz.money(a));
        let due: Option<String> = r.get(7)?;
        let due_date = due.as_deref().map(parse_iso).transpose()?;
        let summary: String = r.get(3)?;
        let mut figures = Vec::new();
        if let Some(money) = amount.clone() {
            figures.push(Figure { label: "Amount".into(), value: FigureValue::Money { money } });
        }
        if let Some(date) = due.clone() {
            figures.push(Figure { label: "Date".into(), value: FigureValue::Date { date } });
        }
        let category = match r.get::<_, Option<i64>>(8)? {
            Some(id) => category_tag(conn, id)?,
            None => None,
        };
        let (action, section) = kind_presentation(kind);
        out.push(PriorityItem {
            r#ref: RecordRef { kind: RefKind::Exception, id: r.get(0)? },
            kind,
            title: r.get(2)?,
            subtitle: summary.clone(),
            figures,
            amount,
            due_date: due,
            severity,
            reason: summary,
            score,
            score_explanation: score_explanation(severity, due_date, biz.as_of, score),
            category,
            action_label: action.into(),
            section,
        });
    }
    Ok(out)
}

/// The first collision week in the outlook, if any.
fn collision_week(
    biz: &Biz,
    p: &Projection,
    conn: &Connection,
) -> ApiResult<Option<CollisionWeek>> {
    let mut start = week_start(biz.as_of);
    let last = forecast::last_day(biz, OUTLOOK_DAYS)?;
    while start <= last {
        let items = calendar::week_items(conn, biz, p, start)?;
        let (summary, lowest) = calendar::summarise(biz, p, start, &items)?;
        if summary.collision {
            return Ok(Some(CollisionWeek {
                week_start: summary.week_start,
                week_end: summary.week_end,
                obligations: summary.outflows,
                expected_in: summary.inflows,
                lowest_balance: lowest.map(|l| biz.money(l)),
                summary: summary.reason.unwrap_or_default(),
                drill: calendar::week_drill(biz, start),
            }));
        }
        start = add_days(start, 7)?;
    }
    Ok(None)
}

fn count_word(n: usize) -> String {
    const WORDS: [&str; 10] =
        ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
    WORDS.get(n).map_or_else(|| n.to_string(), |w| (*w).to_string())
}

/// Facts the headline rules read.
struct Facts {
    has_bank: bool,
    stale: bool,
    /// Sales, processor or invoice records exist to explain deposits with.
    has_income_records: bool,
    shortfall: Option<Date>,
    missing: Vec<Line>,
    unmatched_deposits: usize,
    due_amount: i64,
    unexplained_count: i64,
    gauge_ppm: Option<i64>,
}

fn headline(biz: &Biz, f: &Facts) -> Headline {
    let mut codes = Vec::new();
    let mut first: Option<(String, Tone, Drill)> = None;
    let mut fire = |code: &str, text: String, tone: Tone, drill: Drill| {
        codes.push(code.to_string());
        first.get_or_insert((text, tone, drill));
    };
    let unexplained = Drill::rows(biz.id, RowSet::Unexplained { period: None });
    if !f.has_bank {
        fire(
            "no_data",
            "Import bank records to see where your money stands".into(),
            Tone::Attention,
            Drill::rows(biz.id, RowSet::CashAvailable),
        );
    }
    if let Some(day) = f.shortfall {
        fire(
            "projected_shortfall",
            format!("Cash is projected to run short on {}", day.strftime("%b %-d")),
            Tone::Urgent,
            calendar::week_drill(biz, week_start(day)),
        );
    }
    if !f.missing.is_empty() {
        let text = match f.missing.as_slice() {
            [one] => format!("A {} payout has not arrived in the bank", biz.money(one.amount)),
            many => format!("{} payouts have not arrived in the bank", count_word(many.len())),
        };
        let refs = f.missing.iter().map(|l| l.r#ref).collect();
        fire("missing_payout", text, Tone::Urgent, Drill::rows(biz.id, RowSet::Records { refs }));
    }
    if f.unmatched_deposits > 0 {
        let text = if f.unmatched_deposits == 1 {
            "One deposit needs a closer look".to_string()
        } else {
            format!("{} deposits need a closer look", count_word(f.unmatched_deposits))
        };
        fire("unexplained_deposits", text, Tone::Attention, unexplained.clone());
    }
    if f.due_amount > 0 {
        fire(
            "bills_due",
            format!("{} is due in the next {DUE_SOON_DAYS} days", biz.money(f.due_amount)),
            Tone::Attention,
            Drill::rows(biz.id, RowSet::DueSoon { window_days: DUE_SOON_DAYS }),
        );
    }
    if f.stale {
        codes.push("stale_data".into());
    }
    let complete = f.has_bank
        && !f.stale
        && f.has_income_records
        && f.unexplained_count == 0
        && f.gauge_ppm == Some(1_000_000);
    let (text, tone, drill) = first.unwrap_or_else(|| {
        if complete {
            codes.push("accounted_for".into());
            ("Your money is accounted for".into(), Tone::Calm, unexplained)
        } else {
            codes.push("missing_data".into());
            (
                "Nothing urgent in the records imported so far, but some are missing or old".into(),
                Tone::Attention,
                unexplained,
            )
        }
    });
    Headline { text, tone, drill, reason_codes: codes }
}

fn freshness(conn: &Connection, biz: &Biz) -> ApiResult<Freshness> {
    let (last_import_at, files_count): (Option<String>, i64) = conn.query_row(
        "SELECT max(committed_at), count(DISTINCT source_file_id) FROM import_batches
         WHERE business_id = ?1 AND status = 'committed'",
        [biz.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let through = balances::bank_through(conn, biz)?;
    Ok(Freshness {
        last_import_at,
        bank_through: through.map(iso),
        files_count,
        stale_days: through.map(|t| days_between(t, biz.as_of)),
    })
}

fn not_built<T>(what: &str) -> Avail<T> {
    unavailable(&format!("{what} is not built in this version yet"), &[])
}

fn effective_fee(ctx: &Ctx, business_id: i64) -> ApiResult<Avail<EffectiveFee>> {
    let req = FeesReq { business_id, processor_id: None, period: None };
    Ok(match crate::fees::overview(ctx, req) {
        Ok(Avail::Ok { data }) => match data.rate_ppm {
            Some(rate_ppm) => Avail::Ok {
                data: EffectiveFee {
                    rate_ppm,
                    previous_rate_ppm: data.previous_rate_ppm,
                    period: data.period,
                    definition: data.definition,
                    drill: data.fees_drill,
                },
            },
            None => unavailable("No card volume in this period", &["Processor exports"]),
        },
        Ok(Avail::NotAvailable { reason, needs }) => Avail::NotAvailable { reason, needs },
        Err(ApiError::NotImplemented(_)) => not_built("The fee rate"),
        Err(e) => return Err(e),
    })
}

fn spending(ctx: &Ctx, business_id: i64) -> ApiResult<Avail<Vec<CategorySpend>>> {
    Ok(match crate::categories::spending(ctx, SpendingReq { business_id, period: None }) {
        Ok(Avail::Ok { data }) => Avail::Ok { data: data.categories },
        Ok(Avail::NotAvailable { reason, needs }) => Avail::NotAvailable { reason, needs },
        Err(ApiError::NotImplemented(_)) => not_built("Spending by category"),
        Err(e) => return Err(e),
    })
}

/// The newest unresolved routes first, then the newest resolved ones, six at most.
fn money_route(
    ctx: &Ctx,
    business_id: i64,
    selected: Option<RecordRef>,
) -> ApiResult<Avail<MoneyRoute>> {
    let req = RoutesListReq {
        business_id,
        state: None,
        processor_id: None,
        period: None,
        search: None,
        page: Some(PageReq { cursor: None, limit: Some(100) }),
    };
    let list = match crate::matching::routes_list(ctx, req) {
        Ok(list) => list,
        Err(ApiError::NotImplemented(_)) => return Ok(not_built("The money route")),
        Err(e) => return Err(e),
    };
    let mut routes: Vec<_> = list.rows.into_iter().map(|r| r.route).collect();
    routes.sort_by(|a, b| {
        (a.state == StageState::Matched)
            .cmp(&(b.state == StageState::Matched))
            .then_with(|| b.date.cmp(&a.date))
    });
    routes.truncate(6);
    let selected = match selected {
        Some(wanted) => match routes.iter().find(|r| r.r#ref == wanted) {
            Some(r) => Some(r.clone()),
            None => {
                let req = RouteGetReq { business_id, r#ref: wanted };
                Some(crate::matching::route_get(ctx, req)?.route)
            }
        },
        None => routes.first().cloned(),
    };
    Ok(match selected {
        Some(selected) => {
            if !routes.iter().any(|r| r.r#ref == selected.r#ref) {
                routes.truncate(5);
                routes.insert(0, selected.clone());
            }
            Avail::Ok { data: MoneyRoute { selected, candidates: routes } }
        }
        None => unavailable(
            "No payouts or deposits to trace yet",
            &["Processor payout exports", "A bank statement"],
        ),
    })
}

/// Op `dashboard_get`. Everything on the home screen; see the computed-figure definitions.
pub fn get(ctx: &Ctx, req: DashboardReq) -> ApiResult<Dashboard> {
    let id = req.business_id;
    let effective_fee = effective_fee(ctx, id)?;
    let money_out_by_category = spending(ctx, id)?;
    let money_route = money_route(ctx, id, req.route_ref)?;
    ctx.db.read(|c| {
        let biz = Biz::load(c, id)?;
        let freshness = freshness(c, &biz)?;
        let has_bank = has_rows(c, &biz, "bank_transactions")?;
        let inputs = items::collect(c, &biz)?;
        let opening = balances::opening_for_forecast(c, &biz)?;
        let days = match opening {
            Some(o) => forecast::project(&biz, o, &inputs.items, OUTLOOK_DAYS + 7)?,
            None => Vec::new(),
        };
        let shortfall = days
            .iter()
            .take(OUTLOOK_DAYS as usize)
            .find(|d| d.expected.minor < biz.buffer.max(0))
            .map(|d| parse_iso(&d.date))
            .transpose()?;
        let due = due_soon(c, &biz, &inputs)?;
        let projection = Projection { opening, items: inputs.items, days, missing: inputs.missing };

        let has_data = has_bank || has_rows(c, &biz, "payouts")?;
        let unexplained_list = unexplained_lines(c, &biz)?;
        let unexplained = if has_data {
            Avail::Ok {
                data: Unexplained {
                    amount: biz.money(sum(&unexplained_list)),
                    count: unexplained_list.len() as i64,
                    drill: Drill::rows(id, RowSet::Unexplained { period: None }),
                    sparkline: Vec::new(),
                },
            }
        } else {
            unavailable("No bank records yet", &["A bank statement"])
        };
        let gauge = gauge(c, &biz, req.period.as_ref())?;
        let facts = Facts {
            has_bank,
            stale: freshness.stale_days.is_some_and(|d| d > STALE_AFTER_DAYS),
            has_income_records: has_rows(c, &biz, "payouts")?
                || has_rows(c, &biz, "sales")?
                || has_rows(c, &biz, "customer_invoices")?,
            shortfall,
            missing: missing_payouts(c, &biz)?,
            unmatched_deposits: unexplained_list
                .iter()
                .filter(|l| l.r#ref.kind == RefKind::BankTransaction)
                .count(),
            due_amount: match &due {
                Avail::Ok { data } => data.amount.minor,
                Avail::NotAvailable { .. } => 0,
            },
            unexplained_count: unexplained_list.len() as i64,
            gauge_ppm: match &gauge {
                Avail::Ok { data } => Some(data.value_ppm),
                Avail::NotAvailable { .. } => None,
            },
        };
        Ok(Dashboard {
            business_id: id,
            as_of: iso(biz.as_of),
            currency: biz.currency.clone(),
            headline: headline(&biz, &facts),
            freshness,
            cash_available: cash_available(c, &biz)?,
            coming_in: coming_in(c, &biz)?,
            due_soon: due,
            unexplained,
            effective_fee: effective_fee.clone(),
            explained_gauge: gauge,
            money_route: money_route.clone(),
            cash_movement: cash_movement(c, &biz)?,
            money_out_by_category: money_out_by_category.clone(),
            priority_items: priority_items(c, &biz)?,
            collision_week: collision_week(&biz, &projection, c)?,
        })
    })
}
