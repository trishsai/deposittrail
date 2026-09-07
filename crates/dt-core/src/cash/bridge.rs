//! Why sales are up but cash is tight.
//!
//! Every bank row of the period lands in exactly one bank bucket, and sales, invoices,
//! processor fees and refunds are added once and taken away once, so the steps add up to the
//! change the rows explain. Whatever the stated balances show beyond that is its own step.

use jiff::civil::Date;
use rusqlite::Connection;
use rusqlite::types::Value as Sql;

use super::{Biz, CASH_ACCOUNTS, CONFIRMED, INTERNAL_TRANSFER, balances};
use crate::api::types::{
    Avail, Bridge, BridgeReq, BridgeStep, Drill, Period, PeriodKind, PeriodSelector, RowSet,
};
use crate::context::Ctx;
use crate::dates::{add_days, days_between, iso, parse_iso};
use crate::error::{ApiError, ApiResult};
use crate::shared::resolve_period;
use crate::transactions::SqlRows;

/// (key, label, explanation)
const STEPS: &[(&str, &str, &str)] = &[
    ("sales", "Card and invoiced sales", "What was sold on cards or billed to customers"),
    (
        "receivables",
        "Customers paying now or later",
        "Money collected from invoices less invoices issued; negative means customers owe more",
    ),
    (
        "payout_timing",
        "Card processor timing",
        "Payouts that reached the bank less card sales after fees and refunds; negative means \
         money is still with the processor",
    ),
    ("refunds", "Refunds", "Money returned to customers"),
    ("fees", "Processor and bank fees", "Fees kept by processors or charged by the bank"),
    ("inventory", "Inventory purchases", "Paid from the bank for stock"),
    ("bills", "Bills and regular costs", "Payroll, rent, vendors and other categorised spending"),
    ("other", "Other money in and out", "Deposits and payments with no other place"),
    (
        "transfers",
        "Transfers and card payments",
        "Moves to or from accounts that are not counted as cash, such as paying the card",
    ),
    (
        "remainder",
        "Not explained by imported rows",
        "The stated balances changed by more or less than the imported transactions show",
    ),
];

/// Which bucket a bank row falls in.
fn bucket_case() -> String {
    format!(
        "CASE
           WHEN {INTERNAL_TRANSFER} THEN 'transfers'
           WHEN t.amount_minor > 0 AND (EXISTS (
                  SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                  WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
                    AND g.kind = 'payout_deposit' AND g.status IN {CONFIRMED})
                OR EXISTS (SELECT 1 FROM processors p WHERE p.business_id = t.business_id
                    AND (instr(lower(t.description_raw), lower(p.name)) > 0
                         OR instr(lower(t.description_raw), lower(p.key)) > 0))) THEN 'payout'
           WHEN t.amount_minor > 0 AND (t.customer_id IS NOT NULL
                OR EXISTS (SELECT 1 FROM customer_payments cp WHERE cp.bank_transaction_id = t.id)
                OR EXISTS (SELECT 1 FROM invoice_allocations ia
                           WHERE ia.bank_transaction_id = t.id)
                OR EXISTS (
                  SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                  WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
                    AND g.kind = 'invoice_payment' AND g.status IN {CONFIRMED})) THEN 'receipt'
           WHEN (SELECT key FROM categories WHERE id = t.category_id) = 'inventory'
                THEN 'inventory'
           WHEN (SELECT key FROM categories WHERE id = t.category_id) = 'fees' THEN 'fees'
           WHEN t.amount_minor < 0 AND (t.category_id IS NOT NULL OR t.vendor_id IS NOT NULL)
                THEN 'bills'
           ELSE 'other'
         END"
    )
}

/// The rows of one step, amounts signed by their effect on cash. `None` for an unknown key.
/// The remainder has no rows of its own.
pub fn step_rows(biz: &Biz, key: &str, start: &str, end: &str) -> Option<SqlRows> {
    let mut parts: Vec<String> = Vec::new();
    let mut params: Vec<Sql> = Vec::new();
    let mut add = |sql: String, extra: &[&str]| {
        parts.push(sql);
        params.extend([Sql::from(biz.id), Sql::from(biz.currency.clone())]);
        params.extend([Sql::from(start.to_string()), Sql::from(end.to_string())]);
        params.extend(extra.iter().map(|s| Sql::from((*s).to_string())));
    };
    let bank = |bucket: &str| {
        format!(
            "SELECT 'bank_transaction' AS kind, t.id AS id, t.posted_on AS date,
                    t.description_raw AS description, t.counterparty_raw AS counterparty,
                    t.amount_minor AS amount, t.category_id AS category_id,
                    t.source_row_id AS source_row_id
             FROM bank_transactions t
             WHERE t.business_id = ? AND t.currency = ? AND t.posted_on BETWEEN ? AND ?
               AND t.account_id IN (SELECT id FROM accounts WHERE kind IN {CASH_ACCOUNTS}
                                    AND is_active = 1)
               AND ({}) = '{bucket}'",
            bucket_case()
        )
    };
    let sales = |sign: &str| {
        format!(
            "SELECT 'sale' AS kind, s.id AS id, s.sold_date AS date,
                    'Card sale ' || s.external_id AS description, NULL AS counterparty,
                    {sign} s.total_minor AS amount, NULL AS category_id,
                    s.source_row_id AS source_row_id
             FROM sales s
             WHERE s.business_id = ? AND s.currency = ? AND s.sold_date BETWEEN ? AND ?
               AND s.tender = 'card' AND s.status <> 'voided'"
        )
    };
    let invoices = |sign: &str| {
        format!(
            "SELECT 'invoice' AS kind, i.id AS id, i.issued_on AS date,
                    'Invoice ' || i.number AS description,
                    (SELECT name FROM customers WHERE id = i.customer_id) AS counterparty,
                    {sign} i.amount_minor AS amount, NULL AS category_id,
                    i.source_row_id AS source_row_id
             FROM customer_invoices i
             WHERE i.business_id = ? AND i.currency = ? AND i.issued_on BETWEEN ? AND ?
               AND i.status <> 'void'"
        )
    };
    let fees = |sign: &str| {
        format!(
            "SELECT 'processor_fee' AS kind, f.id AS id, f.charged_on AS date,
                    f.original_name AS description,
                    (SELECT name FROM processors WHERE id = f.processor_id) AS counterparty,
                    {sign} f.amount_minor AS amount, NULL AS category_id,
                    f.source_row_id AS source_row_id
             FROM processor_fees f
             WHERE f.business_id = ? AND f.currency = ? AND f.charged_on BETWEEN ? AND ?"
        )
    };
    let refunds = |sign: &str| {
        format!(
            "SELECT 'refund' AS kind, r.id AS id, r.refunded_date AS date,
                    'Refund ' || r.external_id AS description, NULL AS counterparty,
                    {sign} r.amount_minor AS amount, NULL AS category_id,
                    r.source_row_id AS source_row_id
             FROM refunds r
             WHERE r.business_id = ? AND r.currency = ? AND r.refunded_date BETWEEN ? AND ?"
        )
    };
    match key {
        "sales" => {
            add(sales(""), &[]);
            add(invoices(""), &[]);
        }
        "receivables" => {
            add(bank("receipt"), &[]);
            add(invoices("-"), &[]);
        }
        "payout_timing" => {
            add(bank("payout"), &[]);
            add(sales("-"), &[]);
            add(fees(""), &[]);
            add(refunds(""), &[]);
        }
        "refunds" => add(refunds("-"), &[]),
        "fees" => {
            add(fees("-"), &[]);
            add(bank("fees"), &[]);
        }
        "inventory" | "bills" | "other" | "transfers" => add(bank(key), &[]),
        _ => return None,
    }
    let union = parts.len() > 1;
    Some(SqlRows { sql: parts.join(" UNION ALL "), params, union })
}

fn previous(selector: &PeriodSelector, period: &Period, as_of: Date) -> ApiResult<(Date, Date)> {
    let (start, end) = (parse_iso(&period.start)?, parse_iso(&period.end)?);
    let before = add_days(start, -1)?;
    Ok(match selector.kind {
        PeriodKind::Month | PeriodKind::Quarter => {
            let s = PeriodSelector {
                kind: selector.kind,
                anchor: Some(iso(before)),
                start: None,
                end: None,
            };
            let p = resolve_period(Some(&s), as_of)?;
            (parse_iso(&p.start)?, parse_iso(&p.end)?)
        }
        _ => (add_days(before, -days_between(start, end))?, before),
    })
}

fn sales_total(conn: &Connection, biz: &Biz, start: &str, end: &str) -> ApiResult<Option<i64>> {
    let Some(q) = step_rows(biz, "sales", start, end) else { return Ok(None) };
    let (count, total) = q.totals(conn)?;
    Ok((count > 0).then_some(total))
}

/// The bridge for a period, ending no later than `as_of`.
pub fn build(
    conn: &Connection,
    biz: &Biz,
    selector: Option<&PeriodSelector>,
) -> ApiResult<Avail<Bridge>> {
    let selector = selector.cloned().unwrap_or(PeriodSelector {
        kind: PeriodKind::Month,
        anchor: None,
        start: None,
        end: None,
    });
    let mut period = resolve_period(Some(&selector), biz.as_of)?;
    let missing_of = |what: &str, needs: &str| {
        Ok(Avail::NotAvailable { reason: what.to_string(), needs: vec![needs.to_string()] })
    };
    let (start, mut end) = (parse_iso(&period.start)?, parse_iso(&period.end)?);
    if start > biz.as_of {
        return missing_of("That period has not started", "Records for an earlier period");
    }
    let running = end > biz.as_of;
    if running {
        end = biz.as_of;
        period.end = iso(end);
        period.label.push_str(" to date");
    }
    if balances::bank_through(conn, biz)?.is_none() {
        return missing_of("No bank records yet", "A bank statement");
    }
    let start_cash = balances::balance_on(conn, biz, add_days(start, -1)?)?;
    let end_cash = balances::balance_on(conn, biz, end)?;
    let (Some(start_cash), Some(end_cash)) = (start_cash, end_cash) else {
        return missing_of(
            "The records do not give a balance at both ends of this period",
            "A bank statement that covers the whole period, with balances",
        );
    };
    let Some(sales) = sales_total(conn, biz, &period.start, &period.end)? else {
        return missing_of("No sales or invoices in this period", "Sales exports or invoices");
    };
    let (prev_start, prev_end) =
        previous(&selector, &resolve_period(Some(&selector), biz.as_of)?, biz.as_of)?;
    let previous_sales = sales_total(conn, biz, &iso(prev_start), &iso(prev_end))?;

    let mut steps = Vec::with_capacity(STEPS.len());
    let mut explained = 0;
    for (key, label, explanation) in STEPS {
        let amount = if *key == "remainder" {
            end_cash - start_cash - explained
        } else {
            let q = step_rows(biz, key, &period.start, &period.end)
                .ok_or_else(|| ApiError::internal("unknown bridge step"))?;
            q.totals(conn)?.1
        };
        explained += amount;
        if amount == 0 && matches!(*key, "remainder" | "transfers") {
            continue;
        }
        steps.push(BridgeStep {
            key: (*key).into(),
            label: (*label).into(),
            amount: biz.money(amount),
            explanation: (*explanation).into(),
            drill: Drill::rows(
                biz.id,
                RowSet::BridgeStep { key: (*key).into(), period: custom(&period) },
            ),
        });
    }

    let mut missing = Vec::new();
    let has = |table: &str| -> ApiResult<bool> {
        // `table` is a literal below.
        Ok(conn.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE business_id = ?1)"),
            [biz.id],
            |r| r.get(0),
        )?)
    };
    if !has("processor_balance_entries")? {
        missing.push("No processor activity, so processor timing and fees are incomplete".into());
    }
    if !has("customer_invoices")? {
        missing.push("No customer invoices".into());
    }

    let change = end_cash - start_cash;
    let cash = match change {
        0 => "cash did not change".to_string(),
        c if c > 0 => format!("cash went up {}", biz.money(c)),
        c => format!("cash went down {}", biz.money(-c)),
    };
    // An unfinished period is not held against a whole one: the earlier figure stands alone.
    let comparison = match previous_sales {
        Some(_) if running => String::new(),
        Some(p) if sales > p => format!(", up from {}", biz.money(p)),
        Some(p) if sales < p => format!(", down from {}", biz.money(p)),
        _ => String::new(),
    };
    let mut headline = if running {
        format!("{}: sales are {} so far, and {cash}.", period.label, biz.money(sales))
    } else {
        format!("{}: sales were {}{comparison}, and {cash}.", period.label, biz.money(sales))
    };
    if let (true, Some(p)) = (running, previous_sales) {
        headline.push_str(&format!(" The whole previous period had {}.", biz.money(p)));
    }
    Ok(Avail::Ok {
        data: Bridge {
            headline,
            period,
            sales: biz.money(sales),
            previous_sales: previous_sales.map(|p| biz.money(p)),
            start_cash: biz.money(start_cash),
            end_cash: biz.money(end_cash),
            steps,
            missing_data: missing,
        },
    })
}

fn custom(period: &Period) -> PeriodSelector {
    PeriodSelector {
        kind: PeriodKind::Custom,
        anchor: None,
        start: Some(period.start.clone()),
        end: Some(period.end.clone()),
    }
}

/// Op `cash_bridge`. Why cash moved: start balance plus signed steps equals end balance.
pub fn bridge(ctx: &Ctx, req: BridgeReq) -> ApiResult<Avail<Bridge>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        build(c, &biz, req.period.as_ref())
    })
}
