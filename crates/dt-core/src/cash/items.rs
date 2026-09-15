//! Everything expected to move cash from `as_of` onward, from stored records and stated
//! assumptions. Calendar, outlook, scenarios and the dashboard all read this one list.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use rusqlite::{Connection, params};

use super::{Biz, CONFIRMED, add_business_days, balances, business_days_between};
use crate::api::types::{
    Assumption, AssumptionKind, CashItemKind, Certainty, Drill, Provenance, RecordRef, RefKind,
    RowSet,
};
use crate::dates::{add_days, counted, days_between, iso, parse_iso, short};
use crate::error::{ApiError, ApiResult};
use crate::receivables::days_phrase;

/// Items are collected this far ahead; callers cut to their own horizon.
pub const MAX_HORIZON_DAYS: i64 = 200;
/// Payouts and processor entries older than this past due are left out of projections.
const STALE_BUSINESS_DAYS: i64 = 10;
/// A payout this many business days past its arrival date is missing, not on its way.
pub const MISSING_AFTER_BUSINESS_DAYS: i64 = 3;
/// Weeks of history behind the weekday sales baseline.
const BASELINE_DAYS: i64 = 56;

#[derive(Debug, Clone)]
pub struct Item {
    pub kind: CashItemKind,
    pub label: String,
    pub date: Date,
    /// Signed: positive is money in.
    pub amount: i64,
    pub certainty: Certainty,
    pub basis: String,
    pub category_id: Option<i64>,
    pub r#ref: Option<RecordRef>,
    /// The records behind an item that sums several of them.
    pub parts: Vec<RecordRef>,
    pub source_row_id: Option<i64>,
    pub customer_id: Option<i64>,
    /// A projection of sales that have not happened yet.
    pub sales_estimate: bool,
}

impl Item {
    fn new(kind: CashItemKind, label: String, date: Date, amount: i64) -> Self {
        Self {
            kind,
            label,
            date,
            amount,
            certainty: Certainty::Estimate,
            basis: String::new(),
            category_id: None,
            r#ref: None,
            parts: Vec::new(),
            source_row_id: None,
            customer_id: None,
            sales_estimate: false,
        }
    }

    pub fn drill(&self, business_id: i64) -> Option<Drill> {
        let refs = if self.parts.is_empty() {
            self.r#ref.into_iter().collect()
        } else {
            self.parts.clone()
        };
        (!refs.is_empty() && !self.sales_estimate)
            .then(|| Drill::rows(business_id, RowSet::Records { refs }))
    }
}

#[derive(Debug, Default)]
pub struct Inputs {
    pub items: Vec<Item>,
    pub assumptions: Vec<Assumption>,
    /// Plain statements of what the projection could not include.
    pub missing: Vec<String>,
}

fn record(kind: RefKind, id: i64) -> Option<RecordRef> {
    Some(RecordRef { kind, id })
}

// ---------------------------------------------------------------- payouts

#[derive(Debug, Clone)]
pub struct PayoutRow {
    pub id: i64,
    pub external_id: String,
    pub processor: String,
    pub amount: i64,
    pub created_on: Date,
    pub arrival_on: Date,
    pub source_row_id: i64,
}

/// Payouts not failed or canceled that have no confirmed bank deposit.
pub fn open_payouts(conn: &Connection, biz: &Biz) -> ApiResult<Vec<PayoutRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT p.id, p.external_id, pr.name, p.amount_minor, p.created_on, p.arrival_on,
                p.source_row_id, ifnull(pr.payout_lag_days, 2)
         FROM payouts p JOIN processors pr ON pr.id = p.processor_id
         WHERE p.business_id = ?1 AND p.currency = ?2 AND p.status NOT IN ('failed','canceled')
           AND p.created_on <= ?3
           AND NOT EXISTS (
               SELECT 1 FROM match_members pm JOIN match_groups g ON g.id = pm.match_group_id
               WHERE pm.record_kind = 'payout' AND pm.record_id = p.id
                 AND g.status IN {CONFIRMED}
                 AND (g.anchor_kind = 'bank_transaction' OR EXISTS (
                     SELECT 1 FROM match_members bm WHERE bm.match_group_id = g.id
                       AND bm.record_kind = 'bank_transaction')))
         ORDER BY p.created_on, p.id"
    ))?;
    let mut out = Vec::new();
    let mut rows = stmt.query(params![biz.id, biz.currency, iso(biz.as_of)])?;
    while let Some(r) = rows.next()? {
        let created_on = parse_iso(&r.get::<_, String>(4)?)?;
        let arrival_on = match r.get::<_, Option<String>>(5)? {
            Some(d) => parse_iso(&d)?,
            None => add_business_days(created_on, r.get(7)?)?,
        };
        out.push(PayoutRow {
            id: r.get(0)?,
            external_id: r.get(1)?,
            processor: r.get(2)?,
            amount: r.get(3)?,
            created_on,
            arrival_on,
            source_row_id: r.get(6)?,
        });
    }
    Ok(out)
}

/// An unconfirmed match to a bank row dated on or before `as_of`: the money is very likely
/// already in the balance, so projecting it again would count it twice.
fn probably_landed(conn: &Connection, payout: i64, as_of: Date) -> ApiResult<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (
             SELECT 1 FROM match_members pm
             JOIN match_groups g ON g.id = pm.match_group_id AND g.status = 'proposed'
             JOIN match_members bm ON bm.match_group_id = g.id
                  AND bm.record_kind = 'bank_transaction'
             JOIN bank_transactions t ON t.id = bm.record_id AND t.posted_on <= ?2
             WHERE pm.record_kind = 'payout' AND pm.record_id = ?1)",
        params![payout, iso(as_of)],
        |r| r.get(0),
    )?)
}

fn payout_items(conn: &Connection, biz: &Biz, out: &mut Inputs) -> ApiResult<()> {
    for p in open_payouts(conn, biz)? {
        if probably_landed(conn, p.id, biz.as_of)? {
            out.missing.push(format!(
                "The {} payout due {} may already be in the bank; confirm the match",
                p.processor,
                short(p.arrival_on, biz.as_of)
            ));
            continue;
        }
        let label = format!("{} payout, {}", p.processor, short(p.arrival_on, biz.as_of));
        let mut item = Item::new(CashItemKind::ProcessorPayout, label, p.arrival_on, p.amount);
        item.r#ref = record(RefKind::Payout, p.id);
        item.source_row_id = Some(p.source_row_id);
        if p.arrival_on >= biz.as_of {
            item.certainty = Certainty::Confirmed;
            item.basis = "Arrival date stated by the processor".into();
        } else if business_days_between(p.arrival_on, biz.as_of) < MISSING_AFTER_BUSINESS_DAYS {
            item.date = add_business_days(biz.as_of, 1)?;
            item.basis = format!(
                "Expected {} but not seen in the bank; assumed the next business day",
                short(p.arrival_on, biz.as_of)
            );
        } else {
            out.missing.push(format!(
                "The {} payout due {} has not arrived, so it is not counted",
                p.processor,
                short(p.arrival_on, biz.as_of)
            ));
            continue;
        }
        out.items.push(item);
    }
    Ok(())
}

// ---------------------------------------------------------------- processor activity

#[derive(Debug, Clone)]
pub struct UnpaidEntry {
    pub id: i64,
    pub processor_id: i64,
    pub processor: String,
    pub lag_days: i64,
    pub entry_type: String,
    pub occurred_on: Date,
    pub net: i64,
    pub description: Option<String>,
    pub source_row_id: i64,
}

/// Processor activity (charges net of fees and refunds) not yet in any payout.
pub fn unpaid_entries(conn: &Connection, biz: &Biz) -> ApiResult<Vec<UnpaidEntry>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.processor_id, pr.name, ifnull(pr.payout_lag_days, 2), e.entry_type,
                e.occurred_date, e.net_minor, e.description, e.source_row_id
         FROM processor_balance_entries e JOIN processors pr ON pr.id = e.processor_id
         WHERE e.business_id = ?1 AND e.currency = ?2 AND e.occurred_date <= ?3
           AND e.payout_id IS NULL AND e.payout_external_id IS NULL
           AND e.entry_type NOT IN ('payout','transfer')
           AND NOT EXISTS (SELECT 1 FROM payout_components c WHERE c.balance_entry_id = e.id)
         ORDER BY e.occurred_date, e.id",
    )?;
    let mut out = Vec::new();
    let mut rows = stmt.query(params![biz.id, biz.currency, iso(biz.as_of)])?;
    while let Some(r) = rows.next()? {
        out.push(UnpaidEntry {
            id: r.get(0)?,
            processor_id: r.get(1)?,
            processor: r.get(2)?,
            lag_days: r.get(3)?,
            entry_type: r.get(4)?,
            occurred_on: parse_iso(&r.get::<_, String>(5)?)?,
            net: r.get(6)?,
            description: r.get(7)?,
            source_row_id: r.get(8)?,
        });
    }
    Ok(out)
}

fn unpaid_items(conn: &Connection, biz: &Biz, out: &mut Inputs) -> ApiResult<()> {
    let tomorrow = add_business_days(biz.as_of, 1)?;
    // One line per processor and arrival day.
    let mut groups: BTreeMap<(i64, Date), (String, Vec<UnpaidEntry>)> = BTreeMap::new();
    let mut stale = 0;
    for e in unpaid_entries(conn, biz)? {
        let arrival = add_business_days(e.occurred_on, e.lag_days)?;
        if business_days_between(arrival, biz.as_of) > STALE_BUSINESS_DAYS {
            stale += 1;
            continue;
        }
        let group = groups.entry((e.processor_id, arrival.max(tomorrow))).or_default();
        group.0.clone_from(&e.processor);
        group.1.push(e);
    }
    if stale > 0 {
        out.missing.push(format!(
            "{stale} older processor entries were never matched to a payout and are left out"
        ));
    }
    for ((_, date), (processor, entries)) in groups {
        let amount = entries.iter().map(|e| e.net).sum();
        let label = format!("{processor} money not yet paid out");
        let mut item = Item::new(CashItemKind::ProcessorPayout, label, date, amount);
        item.basis = format!(
            "{} charges, fees and refunds not yet in a payout; arrival date estimated from the \
             usual payout delay",
            entries.len()
        );
        item.parts =
            entries.iter().map(|e| RecordRef { kind: RefKind::BalanceEntry, id: e.id }).collect();
        item.r#ref = item.parts.first().copied();
        item.source_row_id = entries.first().map(|e| e.source_row_id);
        out.items.push(item);
    }
    Ok(())
}

// ---------------------------------------------------------------- invoices

#[derive(Debug, Clone)]
pub struct OpenInvoice {
    pub id: i64,
    pub customer_id: i64,
    pub customer: String,
    pub number: String,
    pub due_on: Date,
    pub open: i64,
    pub source_row_id: i64,
    pub expected_on: Date,
    pub basis: String,
    /// False when it is overdue and nothing says when it will be paid.
    pub dated: bool,
}

/// Days late on each paid invoice, per customer, sorted.
pub fn days_late(conn: &Connection, biz: &Biz) -> ApiResult<HashMap<i64, Vec<i64>>> {
    let mut stmt = conn.prepare(
        "SELECT customer_id, due_on, paid_on FROM (
             SELECT i.customer_id, i.due_on,
                    (SELECT max(ifnull(p.received_on, t.posted_on)) FROM invoice_allocations a
                     LEFT JOIN customer_payments p ON p.id = a.payment_id
                     LEFT JOIN bank_transactions t ON t.id = a.bank_transaction_id
                     WHERE a.invoice_id = i.id) AS paid_on
             FROM customer_invoices i
             WHERE i.business_id = ?1 AND i.status = 'paid' AND i.due_on IS NOT NULL)
         WHERE paid_on IS NOT NULL AND paid_on <= ?2",
    )?;
    let mut out: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut rows = stmt.query(params![biz.id, iso(biz.as_of)])?;
    while let Some(r) = rows.next()? {
        let due = parse_iso(&r.get::<_, String>(1)?)?;
        let paid = parse_iso(&r.get::<_, String>(2)?)?;
        out.entry(r.get(0)?).or_default().push(days_between(due, paid));
    }
    for days in out.values_mut() {
        days.sort_unstable();
    }
    Ok(out)
}

/// Median (the two middle values averaged upward) and 80th percentile (nearest rank) of a
/// sorted list of at least three payments.
pub fn lateness(sorted: &[i64]) -> Option<(i64, i64)> {
    let n = sorted.len();
    if n < 3 {
        return None;
    }
    let median = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2] + 1).div_euclid(2)
    };
    let p80 = sorted[(n * 4).div_ceil(5) - 1];
    Some((median, p80))
}

/// "within 3 days of the due date", or "by the due date" when none of them ran late.
fn by_phrase(days: i64) -> String {
    if days <= 0 {
        "by the due date".into()
    } else {
        format!("within {} of the due date", counted(days, "day", "days"))
    }
}

fn undated(due_on: Date, today: Date) -> String {
    format!("Due {}; not enough payment history yet", short(due_on, today))
}

/// Unpaid invoices (not void or disputed) with the date each is expected to be paid.
/// `delays` are owner-set days after due, per customer.
pub fn open_invoices(
    conn: &Connection,
    biz: &Biz,
    delays: &HashMap<i64, i64>,
) -> ApiResult<Vec<OpenInvoice>> {
    let history = days_late(conn, biz)?;
    let mut promises: HashMap<i64, Date> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT invoice_id, promised_on FROM promises_to_pay
         WHERE business_id = ?1 AND status = 'open' AND invoice_id IS NOT NULL ORDER BY id",
    )?;
    let mut rows = stmt.query([biz.id])?;
    while let Some(r) = rows.next()? {
        promises.insert(r.get(0)?, parse_iso(&r.get::<_, String>(1)?)?);
    }

    let mut stmt = conn.prepare(
        "SELECT i.id, i.customer_id, c.name, i.number, i.issued_on, i.due_on,
                i.amount_minor - ifnull((SELECT sum(a.amount_minor) FROM invoice_allocations a
                                         WHERE a.invoice_id = i.id), 0),
                i.source_row_id
         FROM customer_invoices i JOIN customers c ON c.id = i.customer_id
         WHERE i.business_id = ?1 AND i.currency = ?2 AND i.status IN ('open','partial')
           AND i.issued_on <= ?3
         ORDER BY i.due_on, i.id",
    )?;
    let mut out = Vec::new();
    let mut rows = stmt.query(params![biz.id, biz.currency, iso(biz.as_of)])?;
    while let Some(r) = rows.next()? {
        let (id, customer_id, open): (i64, i64, i64) = (r.get(0)?, r.get(1)?, r.get(6)?);
        if open <= 0 {
            continue;
        }
        let due_on = match r.get::<_, Option<String>>(5)? {
            Some(d) => parse_iso(&d)?,
            None => add_days(parse_iso(&r.get::<_, String>(4)?)?, 30)?,
        };
        let (delay, mut basis) = match (delays.get(&customer_id), history.get(&customer_id)) {
            (Some(&d), _) => {
                (d, format!("Due {}; you set payment {}", short(due_on, biz.as_of), days_phrase(d)))
            }
            (None, Some(h)) => match lateness(h) {
                Some((median, p80)) => (
                    median,
                    format!(
                        "Due {}; this customer usually pays {} (4 in 5 were paid {}, from {})",
                        short(due_on, biz.as_of),
                        days_phrase(median),
                        by_phrase(p80),
                        counted(h.len() as i64, "paid invoice", "paid invoices")
                    ),
                ),
                None => (0, undated(due_on, biz.as_of)),
            },
            (None, None) => (0, undated(due_on, biz.as_of)),
        };
        let mut expected_on = add_days(due_on, delay)?;
        let mut dated =
            due_on >= biz.as_of || (delays.contains_key(&customer_id) && expected_on > biz.as_of);
        match promises.get(&id) {
            Some(&p) if p >= biz.as_of => {
                dated = true;
                expected_on = p;
                basis = format!("The customer promised to pay on {}", short(p, biz.as_of));
            }
            _ if expected_on <= biz.as_of => {
                expected_on = add_days(biz.as_of, 7)?;
                basis = format!(
                    "Due {} and already later than usual; no date is known, so one week from \
                     today is assumed",
                    short(due_on, biz.as_of)
                );
            }
            _ => {}
        }
        out.push(OpenInvoice {
            id,
            customer_id,
            customer: r.get(2)?,
            number: r.get(3)?,
            due_on,
            open,
            source_row_id: r.get(7)?,
            expected_on,
            basis,
            dated,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------- bills

#[derive(Debug, Clone)]
pub struct Bill {
    pub id: i64,
    pub vendor_id: i64,
    pub vendor: String,
    pub number: Option<String>,
    pub due_on: Date,
    pub amount: i64,
    pub unpaid: i64,
    pub category_id: Option<i64>,
    pub source_row_id: i64,
    pub disputed: bool,
    /// Imported copies of this bill, counted once.
    pub copies: usize,
}

impl Bill {
    pub fn label(&self) -> String {
        match &self.number {
            Some(n) => format!("{} bill {n}", self.vendor),
            None => format!("{} bill", self.vendor),
        }
    }
}

/// Every bill that is not void, with copies of the same vendor, number and amount merged.
pub fn bills(conn: &Connection, biz: &Biz) -> ApiResult<Vec<Bill>> {
    let mut stmt = conn.prepare(
        "SELECT b.id, b.vendor_id, v.name, b.number, b.number_norm, b.amount_minor,
                ifnull((SELECT sum(p.amount_minor) FROM vendor_bill_payments p
                        WHERE p.bill_id = b.id AND p.paid_on <= ?3), 0),
                b.due_on, b.issued_on, v.terms_days, ifnull(b.category_id, v.category_id),
                b.source_row_id, b.status
         FROM vendor_bills b JOIN vendors v ON v.id = b.vendor_id
         WHERE b.business_id = ?1 AND b.currency = ?2 AND b.status <> 'void'
           AND b.issued_on <= ?3
           AND b.id NOT IN (SELECT bill_id FROM bill_duplicate_marks)
         ORDER BY b.id",
    )?;
    let mut out: Vec<Bill> = Vec::new();
    let mut seen: HashMap<(i64, String, i64), usize> = HashMap::new();
    let mut rows = stmt.query(params![biz.id, biz.currency, iso(biz.as_of)])?;
    while let Some(r) = rows.next()? {
        let vendor_id: i64 = r.get(1)?;
        let norm: Option<String> = r.get(4)?;
        let amount: i64 = r.get(5)?;
        let status: String = r.get(12)?;
        let paid: i64 = r.get(6)?;
        let unpaid = if status == "paid" { 0 } else { (amount - paid).max(0) };
        if let Some(n) = norm.filter(|n| !n.is_empty()) {
            if let Some(&at) = seen.get(&(vendor_id, n.clone(), amount)) {
                out[at].copies += 1;
                out[at].unpaid = out[at].unpaid.min(unpaid);
                continue;
            }
            seen.insert((vendor_id, n, amount), out.len());
        }
        let due_on = match r.get::<_, Option<String>>(7)? {
            Some(d) => parse_iso(&d)?,
            None => add_days(
                parse_iso(&r.get::<_, String>(8)?)?,
                r.get::<_, Option<i64>>(9)?.unwrap_or(30),
            )?,
        };
        out.push(Bill {
            id: r.get(0)?,
            vendor_id,
            vendor: r.get(2)?,
            number: r.get(3)?,
            due_on,
            amount,
            unpaid,
            category_id: r.get(10)?,
            source_row_id: r.get(11)?,
            disputed: status == "disputed",
            copies: 1,
        });
    }
    Ok(out)
}

fn bill_items(biz: &Biz, bills: &[Bill], out: &mut Inputs) {
    for b in bills.iter().filter(|b| b.unpaid > 0 && !b.disputed) {
        let mut item =
            Item::new(CashItemKind::VendorBill, b.label(), b.due_on.max(biz.as_of), -b.unpaid);
        item.certainty = Certainty::Confirmed;
        item.basis = if b.due_on < biz.as_of {
            format!("Overdue since {}", short(b.due_on, biz.as_of))
        } else {
            format!("Due {}", short(b.due_on, biz.as_of))
        };
        if b.copies > 1 {
            item.basis.push_str(&format!("; imported {} times, counted once", b.copies));
        }
        item.category_id = b.category_id;
        item.r#ref = record(RefKind::VendorBill, b.id);
        item.source_row_id = Some(b.source_row_id);
        out.items.push(item);
    }
}

// ---------------------------------------------------------------- stored assumptions

pub fn kind_name(kind: AssumptionKind) -> &'static str {
    match kind {
        AssumptionKind::RecurringOutflow => "recurring_outflow",
        AssumptionKind::ExpectedInflow => "expected_inflow",
        AssumptionKind::OneOff => "one_off",
        AssumptionKind::PaymentDelay => "payment_delay",
        AssumptionKind::CostChange => "cost_change",
        AssumptionKind::OpeningBalance => "opening_balance",
        AssumptionKind::Payroll => "payroll",
        AssumptionKind::Rent => "rent",
    }
}

fn kind_from(name: &str) -> AssumptionKind {
    match name {
        "expected_inflow" => AssumptionKind::ExpectedInflow,
        "one_off" => AssumptionKind::OneOff,
        "payment_delay" => AssumptionKind::PaymentDelay,
        "cost_change" => AssumptionKind::CostChange,
        "opening_balance" => AssumptionKind::OpeningBalance,
        "payroll" => AssumptionKind::Payroll,
        "rent" => AssumptionKind::Rent,
        _ => AssumptionKind::RecurringOutflow,
    }
}

/// Stored baseline assumptions (not tied to a saved scenario).
pub fn stored_assumptions(conn: &Connection, biz: &Biz) -> ApiResult<Vec<Assumption>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, label, amount_minor, rate_ppm, cadence, anchor_date, end_date,
                customer_id, vendor_id, category_id, certainty, provenance, basis, enabled,
                delay_days
         FROM forecast_assumptions WHERE business_id = ?1 AND scenario_id IS NULL ORDER BY id",
    )?;
    let rows = stmt
        .query_map([biz.id], |r| {
            let amount: Option<i64> = r.get(3)?;
            Ok(Assumption {
                id: r.get(0)?,
                kind: kind_from(&r.get::<_, String>(1)?),
                label: r.get(2)?,
                amount: amount.map(|a| biz.money(a)),
                rate_ppm: r.get(4)?,
                cadence: r.get(5)?,
                date: r.get(6)?,
                end_date: r.get(7)?,
                customer_id: r.get(8)?,
                vendor_id: r.get(9)?,
                category_id: r.get(10)?,
                certainty: if r.get::<_, String>(11)? == "confirmed" {
                    Certainty::Confirmed
                } else {
                    Certainty::Estimate
                },
                provenance: match r.get::<_, String>(12)?.as_str() {
                    "history" => Provenance::History,
                    "import" => Provenance::Import,
                    "contract" => Provenance::Contract,
                    _ => Provenance::Owner,
                },
                basis: r.get(13)?,
                enabled: r.get(14)?,
                drill: None,
                delay_days: r.get(15)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// The `k`th date of a cadence counted from `anchor`; month ends are clamped, not drifted.
pub fn nth_date(anchor: Date, cadence: &str, k: i64) -> Option<Date> {
    let months = |m: i64| anchor.checked_add((k * m).months()).ok();
    match cadence {
        "weekly" => add_days(anchor, 7 * k).ok(),
        "biweekly" => add_days(anchor, 14 * k).ok(),
        "monthly" => months(1),
        "quarterly" => months(3),
        "annual" => months(12),
        _ if k == 0 => Some(anchor),
        _ => None,
    }
}

/// Dates of a cadence from `anchor` that fall in `from..=to`.
pub fn occurrences(anchor: Date, cadence: &str, from: Date, to: Date) -> Vec<Date> {
    let mut out = Vec::new();
    for k in 0..2000 {
        match nth_date(anchor, cadence, k) {
            Some(d) if d > to => break,
            Some(d) if d >= from => out.push(d),
            Some(_) => {}
            None => break,
        }
    }
    out
}

/// True when a listed bill already stands for a charge of `amount` expected on `date`.
fn covered_by_bill(
    bills: &[Bill],
    vendor_id: Option<i64>,
    names: &[&str],
    amount: i64,
    date: Date,
    interval_days: i64,
) -> bool {
    let window = (interval_days / 2).clamp(3, 10);
    bills.iter().any(|b| {
        let gap = days_between(date, b.due_on).abs();
        let vendor = b.vendor.to_lowercase();
        let same_vendor = vendor_id == Some(b.vendor_id)
            || names.iter().any(|n| !n.is_empty() && n.to_lowercase().contains(&vendor));
        (same_vendor && gap <= window) || (b.amount == amount && gap <= 5)
    })
}

fn assumption_items(biz: &Biz, stored: &[Assumption], bills: &[Bill], out: &mut Inputs) {
    let end = add_days(biz.as_of, MAX_HORIZON_DAYS).unwrap_or(biz.as_of);
    for a in stored.iter().filter(|a| a.enabled) {
        let (kind, sign) = match a.kind {
            AssumptionKind::Payroll => (CashItemKind::Payroll, -1),
            AssumptionKind::Rent => (CashItemKind::Rent, -1),
            AssumptionKind::RecurringOutflow => (CashItemKind::Commitment, -1),
            AssumptionKind::OneOff => (CashItemKind::Commitment, 0),
            AssumptionKind::ExpectedInflow => (CashItemKind::Assumption, 1),
            _ => continue,
        };
        // Weekday sales overrides are applied with the sales baseline.
        if a.kind == AssumptionKind::ExpectedInflow && a.label.contains(" card sales on ") {
            continue;
        }
        let (Some(amount), Some(anchor)) =
            (&a.amount, a.date.as_deref().and_then(|d| parse_iso(d).ok()))
        else {
            continue;
        };
        let amount = match sign {
            -1 => -amount.minor.abs(),
            1 => amount.minor.abs(),
            _ => amount.minor,
        };
        let until = a.end_date.as_deref().and_then(|d| parse_iso(d).ok()).unwrap_or(end).min(end);
        let cadence = a.cadence.as_deref().unwrap_or("once");
        for date in occurrences(anchor, cadence, biz.as_of, until) {
            if amount < 0
                && a.vendor_id.is_some()
                && covered_by_bill(bills, a.vendor_id, &[], -amount, date, 30)
            {
                continue;
            }
            let mut item = Item::new(kind, a.label.clone(), date, amount);
            item.certainty = a.certainty;
            item.basis.clone_from(&a.basis);
            item.category_id = a.category_id;
            item.r#ref = a.id.and_then(|id| record(RefKind::Assumption, id));
            out.items.push(item);
        }
    }
}

// ---------------------------------------------------------------- recurring charges

fn category_keys(conn: &Connection, biz: &Biz) -> ApiResult<HashMap<i64, String>> {
    let mut stmt = conn.prepare(
        "SELECT id, key FROM categories WHERE business_id = ?1 AND key IS NOT NULL ORDER BY id",
    )?;
    let rows =
        stmt.query_map([biz.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    Ok(rows)
}

fn recurring_items(
    conn: &Connection,
    biz: &Biz,
    bills: &[Bill],
    stored: &[Assumption],
    out: &mut Inputs,
) -> ApiResult<()> {
    let end = add_days(biz.as_of, MAX_HORIZON_DAYS)?;
    let keys = category_keys(conn, biz)?;
    let entered: HashSet<&str> = stored
        .iter()
        .filter(|a| a.enabled)
        .filter_map(|a| match a.kind {
            AssumptionKind::Payroll => Some("payroll"),
            AssumptionKind::Rent => Some("rent"),
            _ => None,
        })
        .collect();
    let mut stmt = conn.prepare(
        "SELECT id, display_name, merchant_key, category_id, vendor_id, cadence, interval_days,
                last_minor, last_seen_on, next_expected_on
         FROM recurring_series
         WHERE business_id = ?1 AND currency = ?2 AND classification <> 'canceled' ORDER BY id",
    )?;
    let cards = card_cycles(conn, biz)?;
    let mut rows = stmt.query(params![biz.id, biz.currency])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let name: String = r.get(1)?;
        let merchant: String = r.get(2)?;
        let category: Option<i64> = r.get(3)?;
        let vendor: Option<i64> = r.get(4)?;
        let cadence: String = r.get(5)?;
        let interval: i64 = r.get::<_, i64>(6)?.max(1);
        let amount = r.get::<_, i64>(7)?.abs();
        let last_seen = parse_iso(&r.get::<_, String>(8)?)?;
        let key = category.and_then(|c| keys.get(&c)).map(String::as_str);
        if key.is_some_and(|k| entered.contains(k)) {
            continue;
        }
        let anchor = match r.get::<_, Option<String>>(9)? {
            Some(d) => parse_iso(&d)?,
            None => match nth_date(last_seen, &cadence, 1) {
                Some(d) => d,
                None => continue,
            },
        };
        if days_between(last_seen, biz.as_of) > 2 * interval + 5 {
            out.missing.push(format!(
                "{name} has not been charged since {last_seen} and is left out of the projection"
            ));
            continue;
        }
        let kind = match key {
            Some("payroll") => CashItemKind::Payroll,
            Some("rent") => CashItemKind::Rent,
            _ => CashItemKind::Recurring,
        };
        let card = cards.iter().find(|c| c.series.contains(&id));
        for k in 0..2000 {
            let Some(mut date) = nth_date(anchor, &cadence, k) else { break };
            if date > end {
                break;
            }
            let mut basis = format!("Repeats {cadence}; amount of the latest charge");
            if date < biz.as_of {
                // A few days late is still expected; anything older already passed.
                if days_between(date, biz.as_of) > 5 {
                    continue;
                }
                basis = format!(
                    "Expected {} and not seen yet; amount of the latest charge",
                    short(date, biz.as_of)
                );
                date = biz.as_of;
            }
            if covered_by_bill(bills, vendor, &[&name, &merchant], amount, date, interval) {
                continue;
            }
            if let Some(card) = card {
                let pays = next_bank_day(payment_after(date, card.day)?)?;
                basis = format!(
                    "Charged to {} about {}; leaves checking when the card is paid",
                    card.name,
                    short(date, biz.as_of)
                );
                date = pays;
            }
            let mut item = Item::new(kind, name.clone(), date, -amount);
            item.basis = basis;
            item.category_id = category;
            item.r#ref = record(RefKind::RecurringSeries, id);
            out.items.push(item);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- credit cards

/// A card that is paid from the bank once a month, learnt from its latest payment.
struct CardCycle {
    name: String,
    /// Usual day of the month it is paid.
    day: i8,
    /// Charges since the statement the latest payment settled.
    owed: i64,
    due: Date,
    owed_rows: Vec<RecordRef>,
    /// Repeating charges that go on this card.
    series: HashSet<i64>,
}

/// The card payment date for a charge made on `charged`: the usual day of the next month.
fn payment_after(charged: Date, day: i8) -> ApiResult<Date> {
    let next = charged
        .first_of_month()
        .checked_add(1.month())
        .map_err(|_| ApiError::internal("date out of range"))?;
    Date::new(next.year(), next.month(), day.min(next.days_in_month()))
        .map_err(|_| ApiError::internal("date out of range"))
}

fn next_bank_day(mut date: Date) -> ApiResult<Date> {
    while matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
        date = add_days(date, 1)?;
    }
    Ok(date)
}

/// Cards with a payment in the last 45 days. A card without one has no known timing, so its
/// charges are projected on their own dates.
fn card_cycles(conn: &Connection, biz: &Biz) -> ApiResult<Vec<CardCycle>> {
    let cards: Vec<(i64, String, String)> = conn
        .prepare(
            "SELECT a.id, a.name, max(t.posted_on) FROM accounts a
             JOIN bank_transactions t ON t.account_id = a.id
             WHERE a.business_id = ?1 AND a.currency = ?2 AND a.kind = 'credit_card'
               AND a.is_active = 1 AND t.amount_minor > 0 AND t.posted_on <= ?3
               AND upper(t.description_raw) LIKE '%PAYMENT%'
             GROUP BY a.id ORDER BY a.id",
        )?
        .query_map(params![biz.id, biz.currency, iso(biz.as_of)], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for (account, name, paid) in cards {
        let paid = parse_iso(&paid)?;
        if days_between(paid, biz.as_of) > 45 {
            continue;
        }
        let day = paid.day();
        let since = paid.first_of_month();
        let mut owed = 0;
        let mut owed_rows = Vec::new();
        let mut stmt = conn.prepare(
            "SELECT id, amount_minor FROM bank_transactions
             WHERE account_id = ?1 AND posted_on >= ?2 AND posted_on <= ?3
               AND NOT (amount_minor > 0 AND upper(description_raw) LIKE '%PAYMENT%')
             ORDER BY posted_on, id",
        )?;
        let mut rows = stmt.query(params![account, iso(since), iso(biz.as_of)])?;
        while let Some(r) = rows.next()? {
            owed -= r.get::<_, i64>(1)?;
            owed_rows.push(RecordRef { kind: RefKind::BankTransaction, id: r.get(0)? });
        }
        let series = conn
            .prepare(
                "SELECT DISTINCT o.series_id FROM recurring_occurrences o
                 JOIN bank_transactions t ON t.id = o.bank_transaction_id
                 WHERE t.account_id = ?1 ORDER BY o.series_id",
            )?
            .query_map([account], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        out.push(CardCycle {
            name,
            day,
            owed,
            // A payment falling on a weekend leaves the bank on Monday.
            due: next_bank_day(payment_after(since, day)?)?.max(biz.as_of),
            owed_rows,
            series,
        });
    }
    Ok(out)
}

fn card_items(conn: &Connection, biz: &Biz, out: &mut Inputs) -> ApiResult<()> {
    for card in card_cycles(conn, biz)? {
        if card.owed <= 0 {
            continue;
        }
        let label = format!("{} payment", card.name);
        let mut item = Item::new(CashItemKind::Recurring, label, card.due, -card.owed);
        item.certainty = Certainty::Confirmed;
        item.basis = "Charges already on the card, paid on its usual day".into();
        item.r#ref = card.owed_rows.first().copied();
        item.parts = card.owed_rows;
        out.items.push(item);
    }
    Ok(())
}

// ---------------------------------------------------------------- baseline sales

const WEEKDAYS: [(Weekday, &str); 7] = [
    (Weekday::Monday, "Mondays"),
    (Weekday::Tuesday, "Tuesdays"),
    (Weekday::Wednesday, "Wednesdays"),
    (Weekday::Thursday, "Thursdays"),
    (Weekday::Friday, "Fridays"),
    (Weekday::Saturday, "Saturdays"),
    (Weekday::Sunday, "Sundays"),
];

/// Average net card money per weekday over recent weeks, projected to its arrival day.
fn sales_items(
    conn: &Connection,
    biz: &Biz,
    stored: &[Assumption],
    out: &mut Inputs,
) -> ApiResult<()> {
    let overrides: HashMap<&str, &Assumption> = stored
        .iter()
        .filter(|a| a.kind == AssumptionKind::ExpectedInflow)
        .map(|a| (a.label.as_str(), a))
        .collect();
    let end = add_days(biz.as_of, MAX_HORIZON_DAYS)?;
    let processors: Vec<(i64, String, i64)> = conn
        .prepare(
            "SELECT id, name, ifnull(payout_lag_days, 2) FROM processors
             WHERE business_id = ?1 ORDER BY id",
        )?
        .query_map([biz.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let mut any = false;
    for (processor_id, processor, lag) in processors {
        let (first, last): (Option<String>, Option<String>) = conn.query_row(
            // Two lookups, so each end is read from the index without visiting the history.
            "SELECT (SELECT min(occurred_date) FROM processor_balance_entries
                     WHERE business_id = ?1 AND processor_id = ?2 AND entry_type = 'charge'
                       AND occurred_date <= ?3),
                    (SELECT max(occurred_date) FROM processor_balance_entries
                     WHERE business_id = ?1 AND processor_id = ?2 AND entry_type = 'charge'
                       AND occurred_date <= ?3)",
            params![biz.id, processor_id, iso(biz.as_of)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (Some(first), Some(last)) = (first, last) else { continue };
        let (first, last) = (parse_iso(&first)?, parse_iso(&last)?);
        let start = add_days(last, 1 - BASELINE_DAYS)?.max(first);
        if days_between(start, last) < 13 {
            out.missing.push(format!(
                "{processor} has less than two weeks of sales, so no future sales are assumed"
            ));
            continue;
        }
        any = true;
        let mut sums = [0_i64; 7];
        let mut counts = [0_i64; 7];
        let mut day = start;
        while day <= last {
            counts[day.weekday().to_monday_zero_offset() as usize] += 1;
            day = add_days(day, 1)?;
        }
        let mut stmt = conn.prepare_cached(
            "SELECT occurred_date, sum(net_minor) FROM processor_balance_entries
             WHERE business_id = ?1 AND processor_id = ?2 AND currency = ?3
               AND occurred_date BETWEEN ?4 AND ?5
               AND entry_type IN ('charge','refund','fee','adjustment','dispute',
                                  'dispute_reversal')
             GROUP BY occurred_date ORDER BY occurred_date",
        )?;
        let mut rows =
            stmt.query(params![biz.id, processor_id, biz.currency, iso(start), iso(last)])?;
        while let Some(r) = rows.next()? {
            let d = parse_iso(&r.get::<_, String>(0)?)?;
            sums[d.weekday().to_monday_zero_offset() as usize] += r.get::<_, i64>(1)?;
        }
        let mut daily = [0_i64; 7];
        for (i, (weekday, plural)) in WEEKDAYS.iter().enumerate() {
            let label = format!("{processor} card sales on {plural}");
            let history = if counts[i] > 0 { sums[i] / counts[i] } else { 0 };
            let assumption = match overrides.get(label.as_str()) {
                Some(a) => (**a).clone(),
                None => Assumption {
                    id: None,
                    kind: AssumptionKind::ExpectedInflow,
                    label: label.clone(),
                    amount: Some(biz.money(history)),
                    rate_ppm: None,
                    cadence: Some("weekly".into()),
                    date: (0..7)
                        .filter_map(|n| add_days(biz.as_of, n + 1).ok())
                        .find(|d| d.weekday() == *weekday)
                        .map(iso),
                    end_date: None,
                    customer_id: None,
                    vendor_id: None,
                    category_id: None,
                    certainty: Certainty::Estimate,
                    provenance: Provenance::History,
                    basis: format!(
                        "Average after fees and refunds of {} {plural} from {} to {}; arrives {} \
                         later",
                        counts[i],
                        short(start, biz.as_of),
                        short(last, biz.as_of),
                        counted(lag, "business day", "business days")
                    ),
                    enabled: true,
                    drill: None,
                    delay_days: None,
                },
            };
            daily[i] = if assumption.enabled {
                assumption.amount.as_ref().map_or(0, |m| m.minor)
            } else {
                0
            };
            if assumption.id.is_none() {
                out.assumptions.push(assumption);
            }
        }
        let mut arrivals: BTreeMap<Date, i64> = BTreeMap::new();
        let mut sale_day = add_days(biz.as_of, 1)?;
        while sale_day <= end {
            let amount = daily[sale_day.weekday().to_monday_zero_offset() as usize];
            if amount != 0 {
                *arrivals.entry(add_business_days(sale_day, lag)?).or_default() += amount;
            }
            sale_day = add_days(sale_day, 1)?;
        }
        for (date, amount) in arrivals.into_iter().filter(|(d, _)| *d <= end) {
            let label = format!("Expected {processor} sales");
            let mut item = Item::new(CashItemKind::ProcessorPayout, label, date, amount);
            item.basis = "Recent average for the weekdays being paid out".into();
            item.r#ref = record(RefKind::Processor, processor_id);
            item.sales_estimate = true;
            out.items.push(item);
        }
    }
    if !any {
        out.missing.push("No processor sales history, so no future card sales are assumed".into());
    }
    Ok(())
}

// ---------------------------------------------------------------- assembly

/// Every expected movement from `as_of` to [`MAX_HORIZON_DAYS`] ahead, with the assumptions
/// behind them.
pub fn collect(conn: &Connection, biz: &Biz) -> ApiResult<Inputs> {
    let mut out = Inputs::default();
    let stored = stored_assumptions(conn, biz)?;
    let delays: HashMap<i64, i64> = stored
        .iter()
        .filter(|a| a.enabled && a.kind == AssumptionKind::PaymentDelay)
        .filter_map(|a| Some((a.customer_id?, i64::from(a.delay_days?))))
        .collect();
    let bills = bills(conn, biz)?;

    payout_items(conn, biz, &mut out)?;
    unpaid_items(conn, biz, &mut out)?;
    let awaiting = crate::matching::awaiting_confirmation(conn, biz.id)?;
    let (mut undated, mut undated_total) = (0, 0);
    for inv in open_invoices(conn, biz, &delays)? {
        // Money a suggested match points at is already in the balance.
        let open = inv.open - awaiting.get(&inv.id).map_or(0, |a| a.amount);
        if open <= 0 {
            continue;
        }
        if !inv.dated {
            undated += 1;
            undated_total += open;
            continue;
        }
        let label = format!("{} invoice {}", inv.customer, inv.number);
        let mut item = Item::new(CashItemKind::CustomerPayment, label, inv.expected_on, open);
        item.basis = inv.basis;
        item.r#ref = record(RefKind::Invoice, inv.id);
        item.source_row_id = Some(inv.source_row_id);
        item.customer_id = Some(inv.customer_id);
        out.items.push(item);
    }
    if undated > 0 {
        let total = biz.money(undated_total);
        out.missing.push(if undated == 1 {
            format!("One overdue invoice of {total} is not counted until it has a date")
        } else {
            format!(
                "{undated} overdue invoices totaling {total} are not counted until they have a date"
            )
        });
    }
    bill_items(biz, &bills, &mut out);
    recurring_items(conn, biz, &bills, &stored, &mut out)?;
    card_items(conn, biz, &mut out)?;
    assumption_items(biz, &stored, &bills, &mut out);
    sales_items(conn, biz, &stored, &mut out)?;

    for a in stored.iter().filter(|a| a.enabled && a.kind == AssumptionKind::CostChange) {
        if let (Some(category), Some(rate)) = (a.category_id, a.rate_ppm) {
            for item in &mut out.items {
                if item.category_id == Some(category) && item.amount < 0 {
                    item.amount = scale(item.amount, rate);
                }
            }
        }
    }

    // Customer timing learnt from history, stated so the owner can change it.
    let mut names = conn.prepare("SELECT name FROM customers WHERE id = ?1")?;
    let mut customers: Vec<i64> = out
        .items
        .iter()
        .filter_map(|i| i.customer_id)
        .filter(|c| !delays.contains_key(c))
        .collect();
    customers.sort_unstable();
    customers.dedup();
    let history = days_late(conn, biz)?;
    for customer in customers {
        let Some(h) = history.get(&customer) else { continue };
        let Some((median, p80)) = lateness(h) else { continue };
        let name: String = names.query_row([customer], |r| r.get(0))?;
        out.assumptions.push(Assumption {
            id: None,
            kind: AssumptionKind::PaymentDelay,
            label: format!("{name} pays {}", days_phrase(median)),
            amount: None,
            rate_ppm: None,
            cadence: None,
            date: None,
            end_date: None,
            customer_id: Some(customer),
            vendor_id: None,
            category_id: None,
            certainty: Certainty::Estimate,
            provenance: Provenance::History,
            basis: format!(
                "Median of {}; 4 in 5 were paid {}",
                counted(h.len() as i64, "paid invoice", "paid invoices"),
                by_phrase(p80)
            ),
            enabled: true,
            drill: Some(Drill::rows(biz.id, RowSet::CustomerInvoices { customer_id: customer })),
            delay_days: i32::try_from(median).ok(),
        });
    }

    // Stored assumptions come first, then what was derived from history.
    let mut assumptions = stored;
    assumptions.append(&mut out.assumptions);
    out.assumptions = assumptions;

    if balances::position(conn, biz)?.amount().is_none() {
        out.missing.push("No bank balance is known".into());
    }
    out.items.sort_by(|a, b| (a.date, a.amount, &a.label).cmp(&(b.date, b.amount, &b.label)));
    Ok(out)
}

/// `amount × (1 + rate)`, rounded half away from zero.
pub fn scale(amount: i64, rate_ppm: i64) -> i64 {
    let product = i128::from(amount) * i128::from(1_000_000 + rate_ppm);
    let half = if product >= 0 { 500_000 } else { -500_000 };
    i64::try_from((product + half) / 1_000_000).unwrap_or(amount)
}
