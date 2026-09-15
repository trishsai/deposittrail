//! Invoices, customers, reminders, promises. Nothing here ever sends anything.
//!
//! What is paid on an invoice is the sum of its confirmed allocations (or all of it when the
//! imported list marks it paid). A payment pattern needs three paid invoices.

use std::collections::{BTreeMap, HashMap};

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::json;

use crate::api::types::{
    Adjustment, AgingBucket, Avail, BusinessIdReq, CustomerDetail, CustomerList, CustomerSummary,
    CustomersListReq, Drill, ExportResult, IdReq, InvoiceDetail, InvoiceStatus, InvoiceSummary,
    LatePaymentReq, PaymentPattern, Promise, PromiseRecordReq, PromiseStatus, PromiseUpdateReq,
    ReceivablesOverview, RecordRef, RefKind, ReminderDraft, ReminderDraftReq, ReminderExportReq,
    ReminderSaveReq, ReminderStage, RowPage, RowSet, RowsQueryReq, ScenarioApplyReq,
    ScenarioResult,
};
use crate::context::Ctx;
use crate::dates::{add_days, counted, days_between, iso, short, spoken, spoken_iso};
use crate::error::{ApiError, ApiResult};
use crate::shared::{decode_cursor, encode_cursor, page_limit, source_refs};
use crate::support::{self, Biz, Finding, Row};

/// Fewer paid invoices than this is not a pattern.
const MIN_HISTORY: usize = 3;

#[derive(Debug, Clone)]
struct Invoice {
    id: i64,
    customer: i64,
    customer_name: String,
    number: String,
    issued: String,
    due: Option<Date>,
    amount: i64,
    paid: i64,
    stored: String,
    notes: Option<String>,
    source_row_id: i64,
    /// Date of each confirmed allocation, and its amount.
    payments: Vec<(Date, i64)>,
    /// What a strong suggested match, not yet confirmed, would apply to it.
    awaiting: i64,
}

impl Invoice {
    fn open(&self) -> i64 {
        match self.stored.as_str() {
            "void" | "paid" => 0,
            _ => self.amount.saturating_sub(self.paid).max(0),
        }
    }

    /// What is left to chase once the suggested match is allowed for.
    fn unclaimed(&self) -> i64 {
        self.open().saturating_sub(self.awaiting).max(0)
    }

    fn days_overdue(&self, as_of: Date) -> i64 {
        match self.due {
            Some(due) if self.open() > 0 && due < as_of => days_between(due, as_of),
            _ => 0,
        }
    }

    fn status(&self, as_of: Date) -> InvoiceStatus {
        match self.stored.as_str() {
            "void" => InvoiceStatus::Void,
            _ if self.open() == 0 => InvoiceStatus::Paid,
            "disputed" => InvoiceStatus::Disputed,
            _ if self.days_overdue(as_of) > 0 => InvoiceStatus::Overdue,
            _ if self.paid > 0 => InvoiceStatus::Partial,
            _ => InvoiceStatus::Open,
        }
    }

    /// Money expected: unpaid, not void, not disputed.
    fn receivable(&self) -> i64 {
        if self.stored == "disputed" { 0 } else { self.open() }
    }

    fn paid_on(&self) -> Option<Date> {
        self.payments.iter().map(|p| p.0).max()
    }
}

fn load(conn: &Connection, biz: &Biz, customer: Option<i64>) -> ApiResult<Vec<Invoice>> {
    let mut allocations: HashMap<i64, Vec<(Date, i64)>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT a.invoice_id, COALESCE(p.received_on, t.posted_on), a.amount_minor
         FROM invoice_allocations a
         LEFT JOIN customer_payments p ON p.id = a.payment_id
         LEFT JOIN bank_transactions t ON t.id = a.bank_transaction_id
         LEFT JOIN match_groups g ON g.id = a.match_group_id
         WHERE a.business_id = ?1
           AND (a.match_group_id IS NULL OR g.status IN ('auto_confirmed','approved')) ORDER BY a.id",
    )?;
    let mut rows = stmt.query([biz.id])?;
    while let Some(r) = rows.next()? {
        let on: Option<String> = r.get(1)?;
        if let Some(on) = on {
            allocations.entry(r.get(0)?).or_default().push((support::date_of(&on)?, r.get(2)?));
        }
    }
    let mut stmt = conn.prepare(
        "SELECT i.id, i.customer_id, c.name, i.number, i.issued_on, i.due_on, i.amount_minor,
                i.status, i.notes, i.source_row_id
         FROM customer_invoices i JOIN customers c ON c.id = i.customer_id
         WHERE i.business_id = ?1 AND i.currency = ?2 AND (?3 IS NULL OR i.customer_id = ?3)
         ORDER BY i.due_on, i.number, i.id",
    )?;
    let mut rows = stmt.query(params![biz.id, biz.currency, customer])?;
    let waiting = crate::matching::awaiting_confirmation(conn, biz.id)?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let id = r.get(0)?;
        let amount: i64 = r.get(6)?;
        let stored: String = r.get(7)?;
        let payments = allocations.remove(&id).unwrap_or_default();
        let allocated = payments.iter().fold(0_i64, |a, p| a.saturating_add(p.1));
        let due: Option<String> = r.get(5)?;
        out.push(Invoice {
            id,
            customer: r.get(1)?,
            customer_name: r.get(2)?,
            number: r.get(3)?,
            issued: r.get(4)?,
            due: due.as_deref().map(support::date_of).transpose()?,
            amount,
            paid: if stored == "paid" { amount } else { allocated },
            stored,
            notes: r.get(8)?,
            source_row_id: r.get(9)?,
            payments,
            awaiting: waiting.get(&id).map_or(0, |a| a.amount),
        });
    }
    Ok(out)
}

fn summary(biz: &Biz, i: &Invoice) -> InvoiceSummary {
    InvoiceSummary {
        r#ref: RecordRef { kind: RefKind::Invoice, id: i.id },
        number: i.number.clone(),
        customer: RecordRef { kind: RefKind::Customer, id: i.customer },
        customer_name: i.customer_name.clone(),
        issued_on: i.issued.clone(),
        due_on: i.due.map(iso),
        amount: biz.money(i.amount),
        paid: biz.money(i.paid),
        open: biz.money(i.open()),
        status: i.status(biz.as_of),
        days_overdue: i.days_overdue(biz.as_of),
        awaiting_confirmation: (i.open() > 0 && i.awaiting > 0)
            .then(|| biz.money(i.awaiting.min(i.open()))),
    }
}

/// Days after the due date that each fully paid invoice was settled.
fn lateness<'a>(invoices: impl Iterator<Item = &'a Invoice>) -> Vec<i64> {
    invoices
        .filter(|i| i.stored != "void" && i.amount > 0 && i.paid >= i.amount)
        .filter_map(|i| Some(days_between(i.due?, i.paid_on()?)))
        .collect()
}

pub(crate) fn days_phrase(days: i64) -> String {
    let n = days.unsigned_abs();
    let unit = if n == 1 { "day" } else { "days" };
    match days.signum() {
        0 => "on the due date".into(),
        1 => format!("{n} {unit} after the due date"),
        _ => format!("{n} {unit} before the due date"),
    }
}

fn pattern(late: &[i64]) -> Option<PaymentPattern> {
    if late.len() < MIN_HISTORY {
        return None;
    }
    let median = support::median(late)?;
    let worst = *late.iter().max()?;
    let best = *late.iter().min()?;
    Some(PaymentPattern {
        sample_size: i64::try_from(late.len()).unwrap_or(i64::MAX),
        median_days_after_due: median,
        worst_days_after_due: worst,
        best_days_after_due: best,
        description: format!(
            "Across {} paid invoices, payment typically arrived {}; the earliest was {} and the \
             latest {}.",
            late.len(),
            days_phrase(median),
            days_phrase(best),
            days_phrase(worst)
        ),
    })
}

fn status_str(s: PromiseStatus) -> &'static str {
    match s {
        PromiseStatus::Open => "open",
        PromiseStatus::Kept => "kept",
        PromiseStatus::Broken => "broken",
        PromiseStatus::Canceled => "canceled",
    }
}

/// An open promise is judged against the payments once its date is reached.
fn judged(biz: &Biz, p: &mut Promise, invoices: &[Invoice]) -> ApiResult<()> {
    if p.status != PromiseStatus::Open {
        return Ok(());
    }
    let due = support::date_of(&p.promised_on)?;
    let mine: Vec<&Invoice> = invoices
        .iter()
        .filter(|i| p.invoice_id.map_or(i.customer == p.customer_id, |id| i.id == id))
        .collect();
    // Money that arrived in the two weeks up to the promised date.
    let from = add_days(due, -14)?;
    let paid_by_then: i64 = mine
        .iter()
        .flat_map(|i| i.payments.iter())
        .filter(|(on, _)| *on >= from && *on <= due)
        .fold(0, |a, x| a.saturating_add(x.1));
    let settled = !mine.is_empty()
        && mine.iter().all(|i| i.open() == 0 && i.paid_on().is_none_or(|on| on <= due));
    let enough = p.amount.as_ref().is_some_and(|m| paid_by_then >= m.minor);
    if settled || enough {
        p.status = PromiseStatus::Kept;
        p.resolved_on =
            mine.iter().filter_map(|i| i.paid_on()).filter(|on| *on <= due).max().map(iso);
    } else if due < biz.as_of {
        p.status = PromiseStatus::Broken;
        p.resolved_on = Some(p.promised_on.clone());
    }
    Ok(())
}

fn promises(
    conn: &Connection,
    biz: &Biz,
    customer: Option<i64>,
    invoices: &[Invoice],
) -> ApiResult<Vec<Promise>> {
    let mut list: Vec<Promise> = conn
        .prepare(
            "SELECT id, invoice_id, customer_id, promised_on, amount_minor, recorded_at, status,
                    resolved_on, note
             FROM promises_to_pay WHERE business_id = ?1 AND (?2 IS NULL OR customer_id = ?2)
             ORDER BY promised_on DESC, id DESC",
        )?
        .query_map(params![biz.id, customer], |r| {
            Ok(Promise {
                r#ref: RecordRef { kind: RefKind::Promise, id: r.get(0)? },
                invoice_id: r.get(1)?,
                customer_id: r.get(2)?,
                promised_on: r.get(3)?,
                amount: r.get::<_, Option<i64>>(4)?.map(|v| biz.money(v)),
                recorded_at: r.get(5)?,
                status: match r.get::<_, String>(6)?.as_str() {
                    "kept" => PromiseStatus::Kept,
                    "broken" => PromiseStatus::Broken,
                    "canceled" => PromiseStatus::Canceled,
                    _ => PromiseStatus::Open,
                },
                resolved_on: r.get(7)?,
                note: r.get(8)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    for p in &mut list {
        judged(biz, p, invoices)?;
    }
    Ok(list)
}

fn promise_for<'a>(promises: &'a [Promise], i: &Invoice) -> impl Iterator<Item = &'a Promise> {
    let (id, customer) = (i.id, i.customer);
    promises
        .iter()
        .filter(move |p| p.customer_id == customer && p.invoice_id.is_none_or(|x| x == id))
}

/// When the money is likely to arrive, and why. Never a date the records do not support.
fn expected(
    biz: &Biz,
    i: &Invoice,
    late: &[i64],
    promises: &[Promise],
) -> ApiResult<(Option<Date>, String)> {
    if i.open() == 0 {
        return Ok((None, "Nothing is outstanding.".into()));
    }
    if i.stored == "disputed" {
        return Ok((None, "The invoice is disputed, so no date is expected.".into()));
    }
    for p in promise_for(promises, i).filter(|p| p.status == PromiseStatus::Open) {
        let on = support::date_of(&p.promised_on)?;
        if on >= biz.as_of {
            return Ok((
                Some(on),
                format!("The customer promised to pay on {}.", spoken(on, biz.as_of)),
            ));
        }
    }
    let Some(due) = i.due else {
        return Ok((None, "The invoice has no due date on record.".into()));
    };
    let (date, basis) = match pattern(late) {
        Some(p) => (
            add_days(due, p.median_days_after_due)?,
            format!(
                "Due date plus this customer's typical timing: {} across {} paid invoices.",
                days_phrase(p.median_days_after_due),
                p.sample_size
            ),
        ),
        None => (
            due,
            format!(
                "The due date. There is not enough history for this customer ({}; {MIN_HISTORY} \
                 are needed).",
                counted(late.len() as i64, "paid invoice", "paid invoices")
            ),
        ),
    };
    if date < biz.as_of {
        Ok((None, format!("{basis} That date ({}) has passed.", spoken(date, biz.as_of))))
    } else {
        Ok((Some(date), basis))
    }
}

fn next_action(biz: &Biz, i: &Invoice, promises: &[Promise]) -> String {
    let said = |on: &str| spoken_iso(on, biz.as_of);
    if i.open() == 0 {
        return "No action needed.".into();
    }
    if i.stored == "disputed" {
        return "Resolve the dispute before asking for payment.".into();
    }
    if i.awaiting > 0 {
        return if i.unclaimed() == 0 {
            "Confirm the suggested match before chasing this invoice.".into()
        } else {
            format!(
                "Confirm the suggested {} match, then follow up the rest.",
                biz.show(i.awaiting)
            )
        };
    }
    let latest = promise_for(promises, i).find(|p| p.status != PromiseStatus::Canceled);
    if let Some(p) = latest {
        match p.status {
            PromiseStatus::Open => {
                return format!("Wait for the payment promised on {}.", said(&p.promised_on));
            }
            PromiseStatus::Broken => {
                return format!(
                    "The payment promised on {} has not arrived. Follow up.",
                    said(&p.promised_on)
                );
            }
            _ => {}
        }
    }
    match i.days_overdue(biz.as_of) {
        0 => "No action needed before the due date.".into(),
        1..=14 => "Send a first reminder.".into(),
        15..=30 => "Send a second reminder.".into(),
        _ => "Send a further reminder or call.".into(),
    }
}

const BUCKETS: [(&str, &str, i64, Option<i64>); 5] = [
    ("current", "Not yet due", 0, Some(0)),
    ("d1_30", "1 to 30 days overdue", 1, Some(30)),
    ("d31_60", "31 to 60 days overdue", 31, Some(60)),
    ("d61_90", "61 to 90 days overdue", 61, Some(90)),
    ("d90_plus", "Over 90 days overdue", 91, None),
];

/// The invoices in a named set and the amount each contributes.
fn in_bucket(biz: &Biz, i: &Invoice, key: &str) -> Option<i64> {
    let days = i.days_overdue(biz.as_of);
    let amount = match key {
        "open" => i.receivable(),
        "overdue" if days > 0 => i.receivable(),
        "disputed" if i.stored == "disputed" => i.open(),
        _ => {
            let (_, _, min, max) = *BUCKETS.iter().find(|b| b.0 == key)?;
            if days >= min && max.is_none_or(|m| days <= m) { i.receivable() } else { 0 }
        }
    };
    (amount > 0).then_some(amount)
}

fn bucket_total(biz: &Biz, invoices: &[Invoice], key: &str) -> (i64, i64) {
    invoices
        .iter()
        .filter_map(|i| in_bucket(biz, i, key))
        .fold((0, 0), |(sum, n), a| (sum + a, n + 1))
}

fn customer_summary(biz: &Biz, id: i64, name: &str, invoices: &[&Invoice]) -> CustomerSummary {
    let open: i64 = invoices.iter().map(|i| i.receivable()).sum();
    let overdue: i64 =
        invoices.iter().filter(|i| i.days_overdue(biz.as_of) > 0).map(|i| i.receivable()).sum();
    CustomerSummary {
        r#ref: RecordRef { kind: RefKind::Customer, id },
        name: name.into(),
        open: biz.money(open),
        overdue: biz.money(overdue),
        open_count: i64::try_from(invoices.iter().filter(|i| i.receivable() > 0).count())
            .unwrap_or(i64::MAX),
        typical_days_late: pattern(&lateness(invoices.iter().copied()))
            .map(|p| p.median_days_after_due),
        last_paid_on: invoices.iter().filter_map(|i| i.paid_on()).max().map(iso),
        drill: Drill::rows(biz.id, RowSet::CustomerInvoices { customer_id: id }),
    }
}

fn customer_summaries(
    conn: &Connection,
    biz: &Biz,
    invoices: &[Invoice],
) -> ApiResult<Vec<CustomerSummary>> {
    let mut by: BTreeMap<i64, Vec<&Invoice>> = BTreeMap::new();
    for i in invoices {
        by.entry(i.customer).or_default().push(i);
    }
    let names: Vec<(i64, String)> = conn
        .prepare("SELECT id, name FROM customers WHERE business_id = ?1 ORDER BY id")?
        .query_map([biz.id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut out: Vec<CustomerSummary> = names
        .into_iter()
        .map(|(id, name)| customer_summary(biz, id, &name, by.get(&id).map_or(&[], Vec::as_slice)))
        .collect();
    out.sort_by(|a, b| {
        b.overdue
            .minor
            .cmp(&a.overdue.minor)
            .then(b.open.minor.cmp(&a.open.minor))
            .then(a.name.cmp(&b.name))
    });
    Ok(out)
}

/// Unpaid invoices that are overdue, or due within two weeks from a customer who is usually
/// at least five days late.
fn likely_late<'a>(biz: &Biz, invoices: &'a [Invoice]) -> Vec<(&'a Invoice, String)> {
    let mut out = Vec::new();
    for i in invoices.iter().filter(|i| i.receivable() > 0 && i.unclaimed() > 0) {
        let Some(due) = i.due else { continue };
        let days = i.days_overdue(biz.as_of);
        let late = lateness(invoices.iter().filter(|x| x.customer == i.customer));
        let usual = pattern(&late);
        let history = usual.as_ref().map_or_else(String::new, |p| {
            format!(" They usually pay {}.", days_phrase(p.median_days_after_due))
        });
        if days > 0 {
            out.push((
                i,
                format!(
                    "{} from {} is {} past its due date of {}.{history}",
                    biz.show(i.unclaimed()),
                    i.customer_name,
                    counted(days, "day", "days"),
                    spoken(due, biz.as_of)
                ),
            ));
        } else if days_between(biz.as_of, due) <= 14
            && usual.is_some_and(|p| p.median_days_after_due >= 5)
        {
            out.push((
                i,
                format!(
                    "{} from {} is due {}.{history}",
                    biz.show(i.unclaimed()),
                    i.customer_name,
                    spoken(due, biz.as_of)
                ),
            ));
        }
    }
    out
}

/// Op `receivables_overview`. Open, overdue, disputed and aging.
pub fn overview(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Avail<ReceivablesOverview>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let invoices = load(c, &biz, None)?;
        if invoices.is_empty() {
            return Ok(Avail::NotAvailable {
                reason: "No customer invoices have been imported.".into(),
                needs: vec!["A customer invoice list".into()],
            });
        }
        let drill =
            |key: &str| Drill::rows(biz.id, RowSet::ReceivablesBucket { bucket: key.into() });
        let money = |key: &str| biz.money(bucket_total(&biz, &invoices, key).0);
        let buckets = BUCKETS
            .iter()
            .map(|(key, label, min, max)| {
                let (amount, count) = bucket_total(&biz, &invoices, key);
                AgingBucket {
                    key: (*key).into(),
                    label: (*label).into(),
                    min_days: *min,
                    max_days: *max,
                    amount: biz.money(amount),
                    count,
                    drill: drill(key),
                }
            })
            .collect();
        let mut attention: Vec<InvoiceSummary> =
            likely_late(&biz, &invoices).iter().map(|(i, _)| summary(&biz, i)).collect();
        attention.sort_by(|a, b| {
            b.days_overdue.cmp(&a.days_overdue).then(b.open.minor.cmp(&a.open.minor))
        });
        attention.truncate(10);
        let top_customers = customer_summaries(c, &biz, &invoices)?
            .into_iter()
            .filter(|s| s.open.minor > 0)
            .take(5)
            .collect();
        Ok(Avail::Ok {
            data: ReceivablesOverview {
                as_of: iso(biz.as_of),
                open_total: money("open"),
                overdue_total: money("overdue"),
                disputed_total: money("disputed"),
                open_drill: drill("open"),
                overdue_drill: drill("overdue"),
                disputed_drill: drill("disputed"),
                buckets,
                top_customers,
                attention,
            },
        })
    })
}

/// Op `customers_list`. Customers with balances.
pub fn customers_list(ctx: &Ctx, req: CustomersListReq) -> ApiResult<CustomerList> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let invoices = load(c, &biz, None)?;
        let mut all = customer_summaries(c, &biz, &invoices)?;
        if let Some(q) = req.search.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            let q = q.to_lowercase();
            all.retain(|s| s.name.to_lowercase().contains(&q));
        }
        let total_count = i64::try_from(all.len()).unwrap_or(i64::MAX);
        let offset: usize = decode_cursor(req.page.as_ref())?.unwrap_or(0);
        let rows: Vec<CustomerSummary> =
            all.iter().skip(offset).take(page_limit(req.page.as_ref())).cloned().collect();
        let next = offset + rows.len();
        Ok(CustomerList {
            next_cursor: (next < all.len()).then(|| encode_cursor(&next)),
            total_count,
            rows,
        })
    })
}

fn invoice_row(i: &Invoice, amount: i64) -> Row {
    Row::new(
        RefKind::Invoice,
        i.id,
        Some(i.due.map_or_else(|| i.issued.clone(), iso)),
        format!("Invoice {}", i.number),
        amount,
    )
    .party(i.customer_name.clone())
    .source(i.source_row_id)
}

fn allocation_rows(
    conn: &Connection,
    biz: &Biz,
    customer: i64,
    invoice: Option<i64>,
) -> ApiResult<Vec<Row>> {
    let rows = conn
        .prepare(
            "SELECT p.id, t.id, COALESCE(p.received_on, t.posted_on),
                    COALESCE(t.description_raw, p.payer_name_raw, p.method, 'Payment'),
                    a.amount_minor, i.number, COALESCE(p.source_row_id, t.source_row_id),
                    c.name
             FROM invoice_allocations a
             JOIN customer_invoices i ON i.id = a.invoice_id
             JOIN customers c ON c.id = i.customer_id
             LEFT JOIN customer_payments p ON p.id = a.payment_id
             LEFT JOIN bank_transactions t ON t.id = a.bank_transaction_id
             LEFT JOIN match_groups g ON g.id = a.match_group_id
             WHERE a.business_id = ?1 AND i.customer_id = ?2 AND (?3 IS NULL OR i.id = ?3)
               AND (a.match_group_id IS NULL OR g.status IN ('auto_confirmed','approved'))
             ORDER BY 3 DESC, a.id DESC",
        )?
        .query_map(params![biz.id, customer, invoice], |r| {
            let payment: Option<i64> = r.get(0)?;
            let txn: Option<i64> = r.get(1)?;
            let (kind, id) = match (payment, txn) {
                (Some(p), _) => (RefKind::CustomerPayment, p),
                (None, t) => (RefKind::BankTransaction, t.unwrap_or_default()),
            };
            let number: String = r.get(5)?;
            let text: String = r.get(3)?;
            let mut row =
                Row::new(kind, id, r.get(2)?, format!("{text} (toward {number})"), r.get(4)?)
                    .party(r.get::<_, String>(7)?);
            row.source_row_ids.extend(r.get::<_, Option<i64>>(6)?);
            Ok(row)
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Payments recorded for the customer that are not yet set against an invoice.
fn unallocated_rows(conn: &Connection, biz: &Biz, customer: i64) -> ApiResult<Vec<Row>> {
    let rows = conn
        .prepare(
            "SELECT p.id, p.received_on, COALESCE(p.payer_name_raw, p.method, 'Payment'),
                    p.amount_minor, p.source_row_id
             FROM customer_payments p
             WHERE p.business_id = ?1 AND p.customer_id = ?2
               AND NOT EXISTS (SELECT 1 FROM invoice_allocations a WHERE a.payment_id = p.id)
             ORDER BY p.received_on DESC, p.id DESC",
        )?
        .query_map([biz.id, customer], |r| {
            let text: String = r.get(2)?;
            Ok(Row::new(
                RefKind::CustomerPayment,
                r.get(0)?,
                Some(r.get(1)?),
                format!("{text} (not yet matched to an invoice)"),
                r.get(3)?,
            )
            .source(r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Op `customer_get`. Invoices, payments, payment pattern and promises.
pub fn customer_get(ctx: &Ctx, req: IdReq) -> ApiResult<CustomerDetail> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let (name, notes): (String, Option<String>) = c
            .query_row(
                "SELECT name, notes FROM customers WHERE business_id = ?1 AND id = ?2",
                [biz.id, req.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("that customer"))?;
        let invoices = load(c, &biz, Some(req.id))?;
        let refs: Vec<&Invoice> = invoices.iter().collect();
        let late = lateness(invoices.iter());
        let promises = promises(c, &biz, Some(req.id), &invoices)?;
        let aliases = c
            .prepare("SELECT alias FROM customer_aliases WHERE customer_id = ?1 ORDER BY alias")?
            .query_map([req.id], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        // The most overdue unpaid invoice sets the next step.
        let next = invoices
            .iter()
            .filter(|i| i.receivable() > 0)
            .max_by_key(|i| (i.days_overdue(biz.as_of), i.open()))
            .map_or_else(
                || "No action needed.".into(),
                |i| format!("{}: {}", i.number, next_action(&biz, i, &promises)),
            );
        let mut payments = allocation_rows(c, &biz, req.id, None)?;
        payments.extend(unallocated_rows(c, &biz, req.id)?);
        payments.sort_by(|a, b| b.date.cmp(&a.date));
        let mut list: Vec<InvoiceSummary> = invoices.iter().map(|i| summary(&biz, i)).collect();
        list.sort_by(|a, b| b.issued_on.cmp(&a.issued_on).then(b.number.cmp(&a.number)));
        Ok(CustomerDetail {
            summary: customer_summary(&biz, req.id, &name, &refs),
            aliases,
            notes,
            invoices: list,
            payments: support::evidence(c, &biz, &payments)?,
            pattern: pattern(&late),
            promises,
            next_action: next,
        })
    })
}

struct Loaded {
    biz: Biz,
    invoice: Invoice,
    all: Vec<Invoice>,
}

fn load_one(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Loaded> {
    let biz = Biz::load(conn, business_id)?;
    let customer: i64 = conn
        .query_row(
            "SELECT customer_id FROM customer_invoices WHERE business_id = ?1 AND id = ?2",
            [business_id, id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("that invoice"))?;
    let all = load(conn, &biz, Some(customer))?;
    let invoice = all
        .iter()
        .find(|i| i.id == id)
        .cloned()
        .ok_or_else(|| ApiError::not_found("that invoice"))?;
    Ok(Loaded { biz, invoice, all })
}

fn stage_str(s: ReminderStage) -> &'static str {
    match s {
        ReminderStage::First => "first",
        ReminderStage::Second => "second",
        ReminderStage::Later => "later",
    }
}

fn read_draft(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReminderDraft> {
    let stage: String = r.get(2)?;
    Ok(ReminderDraft {
        id: Some(r.get(0)?),
        invoice_id: r.get(1)?,
        stage: match stage.as_str() {
            "second" => ReminderStage::Second,
            "later" => ReminderStage::Later,
            _ => ReminderStage::First,
        },
        to_email: r.get(3)?,
        subject: r.get(4)?,
        body: r.get(5)?,
        exported_at: r.get(6)?,
        warning: None,
    })
}

const DRAFTS: &str = "SELECT d.id, d.invoice_id, d.stage, c.email, d.subject, d.body, \
d.exported_at FROM reminder_drafts d JOIN customers c ON c.id = d.customer_id";

/// Op `invoice_get`. One invoice with allocations and sources.
pub fn invoice_get(ctx: &Ctx, req: IdReq) -> ApiResult<InvoiceDetail> {
    ctx.db.read(|c| {
        let Loaded { biz, invoice: i, all } = load_one(c, req.business_id, req.id)?;
        let promises = promises(c, &biz, Some(i.customer), &all)?;
        let (date, basis) = expected(&biz, &i, &lateness(all.iter()), &promises)?;
        let reminders = c
            .prepare(&format!("{DRAFTS} WHERE d.invoice_id = ?1 ORDER BY d.id"))?
            .query_map([i.id], read_draft)?
            .collect::<Result<_, _>>()?;
        Ok(InvoiceDetail {
            summary: summary(&biz, &i),
            sources: source_refs(c, &[i.source_row_id])?.into_values().collect(),
            allocations: support::evidence(
                c,
                &biz,
                &allocation_rows(c, &biz, i.customer, Some(i.id))?,
            )?,
            reminders,
            notes: i.notes.clone(),
            expected_payment_date: date.map(iso),
            expected_basis: basis,
            next_action: next_action(&biz, &i, &promises),
            promises: promise_for(&promises, &i).cloned().collect(),
        })
    })
}

fn draft_text(biz: &Biz, i: &Invoice, stage: ReminderStage) -> (String, String) {
    let due = i.due.map(|d| d.strftime("%B %-d, %Y").to_string());
    let issued = support::date_of(&i.issued)
        .map_or_else(|_| i.issued.clone(), |d| d.strftime("%B %-d, %Y").to_string());
    let open = biz.show(i.open());
    let days = i.days_overdue(biz.as_of);
    let when = match (&due, days) {
        (Some(due), d) if d > 0 => {
            format!("was due on {due}, {} ago", counted(d, "day", "days"))
        }
        (Some(due), _) => format!("is due on {due}"),
        (None, _) => format!("was issued on {issued}"),
    };
    let part = if i.paid > 0 {
        format!(
            " We have received {} of the {} total, leaving {open}.",
            biz.show(i.paid),
            biz.show(i.amount)
        )
    } else {
        format!(" The amount outstanding is {open}.")
    };
    let number = &i.number;
    let (subject, opening, close) = match stage {
        ReminderStage::First => (
            format!("Invoice {number}: a friendly reminder"),
            format!("A quick reminder that invoice {number} dated {issued} {when}."),
            "If it is already on its way, please disregard this note.",
        ),
        ReminderStage::Second => (
            format!("Invoice {number}: second reminder"),
            format!(
                "I am following up on invoice {number} dated {issued}, which {when}. I have not \
                 seen the payment in our records."
            ),
            "Could you let me know the date we can expect it?",
        ),
        ReminderStage::Later => (
            format!("Invoice {number}: payment still outstanding"),
            format!(
                "Invoice {number} dated {issued} {when}, and it is still unpaid in our records."
            ),
            "Please arrange payment or reply within a week so we can agree a plan. If you think \
             this is a mistake, tell me and we will check it together.",
        ),
    };
    let body = format!(
        "Hello {},\n\n{opening}{part}\n\n{close}\n\nThank you,\n{}",
        i.customer_name, biz.name
    );
    (subject, body)
}

/// Said alongside any reminder for an invoice a suggested match already covers.
fn reminder_warning(biz: &Biz, i: &Invoice) -> Option<String> {
    (i.awaiting > 0).then(|| {
        format!(
            "A deposit that looks like {} of this invoice is waiting for you to confirm it. \
             Check that before sending a reminder.",
            biz.show(i.awaiting.min(i.open()))
        )
    })
}

/// Op `reminder_draft`. Draft a polite reminder from invoice facts. Not saved, never sent.
pub fn reminder_draft(ctx: &Ctx, req: ReminderDraftReq) -> ApiResult<ReminderDraft> {
    ctx.db.read(|c| {
        let Loaded { biz, invoice, .. } = load_one(c, req.business_id, req.invoice_id)?;
        if invoice.open() == 0 {
            return Err(ApiError::Conflict("that invoice has nothing outstanding".into()));
        }
        if invoice.stored == "disputed" {
            return Err(ApiError::Conflict(
                "that invoice is disputed; resolve the dispute before sending a reminder".into(),
            ));
        }
        let (subject, body) = draft_text(&biz, &invoice, req.stage);
        let to_email =
            c.query_row("SELECT email FROM customers WHERE id = ?1", [invoice.customer], |r| {
                r.get(0)
            })?;
        Ok(ReminderDraft {
            id: None,
            invoice_id: invoice.id,
            stage: req.stage,
            to_email,
            subject,
            body,
            exported_at: None,
            warning: reminder_warning(&biz, &invoice),
        })
    })
}

/// Op `reminder_save`. Save the owner's edited draft.
pub fn reminder_save(ctx: &Ctx, req: ReminderSaveReq) -> ApiResult<ReminderDraft> {
    let d = req.draft;
    if d.subject.trim().is_empty() || d.subject.len() > 300 || d.body.len() > 20_000 {
        return Err(ApiError::invalid("a reminder needs a subject and a shorter message"));
    }
    ctx.db.write(|tx| {
        let Loaded { biz, invoice, .. } = load_one(tx, req.business_id, d.invoice_id)?;
        let now = crate::dates::now_utc();
        let id = match d.id {
            Some(id) => {
                support::require(tx, "reminder_drafts", biz.id, id)?;
                tx.execute(
                    "UPDATE reminder_drafts SET stage = ?1, subject = ?2, body = ?3,
                         updated_at = ?4 WHERE id = ?5 AND invoice_id = ?6",
                    params![stage_str(d.stage), d.subject, d.body, now, id, invoice.id],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO reminder_drafts (business_id, invoice_id, customer_id, stage,
                         subject, body, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                    params![
                        biz.id,
                        invoice.id,
                        invoice.customer,
                        stage_str(d.stage),
                        d.subject,
                        d.body,
                        now
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };
        support::audit(tx, biz.id, "reminder.save", ("reminder", id), json!({}))?;
        let mut saved = tx.query_row(&format!("{DRAFTS} WHERE d.id = ?1"), [id], read_draft)?;
        saved.warning = reminder_warning(&biz, &invoice);
        Ok(saved)
    })
}

/// Op `reminder_export`. Write the draft to a text file for the owner to send.
pub fn reminder_export(ctx: &Ctx, req: ReminderExportReq) -> ApiResult<ExportResult> {
    let draft = ctx.db.read(|c| {
        support::require(c, "reminder_drafts", req.business_id, req.draft_id)?;
        Ok(c.query_row(&format!("{DRAFTS} WHERE d.id = ?1"), [req.draft_id], read_draft)?)
    })?;
    let text = format!(
        "To: {}\nSubject: {}\n\n{}\n",
        draft.to_email.as_deref().unwrap_or(""),
        draft.subject.replace(['\r', '\n'], " "),
        draft.body
    );
    let name = format!("reminder-{}.txt", req.draft_id);
    let path = support::export_path(ctx, req.dest_path.as_deref(), &name)?;
    let result = support::write_export(&path, text.as_bytes(), None)?;
    ctx.db.write(|tx| {
        tx.execute(
            "UPDATE reminder_drafts SET status = 'exported', exported_at = ?1 WHERE id = ?2",
            params![crate::dates::now_utc(), req.draft_id],
        )?;
        support::audit(
            tx,
            req.business_id,
            "reminder.export",
            ("reminder", req.draft_id),
            json!({}),
        )
    })?;
    Ok(result)
}

fn read_promise(conn: &Connection, biz: &Biz, id: i64, customer: i64) -> ApiResult<Promise> {
    let invoices = load(conn, biz, Some(customer))?;
    promises(conn, biz, Some(customer), &invoices)?
        .into_iter()
        .find(|p| p.r#ref.id == id)
        .ok_or_else(|| ApiError::not_found("that promise"))
}

/// Op `promise_record`. Record a promise to pay.
pub fn promise_record(ctx: &Ctx, req: PromiseRecordReq) -> ApiResult<Promise> {
    let on = iso(support::date_of(&req.promised_on)?);
    ctx.db.write(|tx| {
        let Loaded { biz, invoice, .. } = load_one(tx, req.business_id, req.invoice_id)?;
        if on < invoice.issued {
            return Err(ApiError::invalid(format!(
                "the invoice was issued on {}; a promise cannot be dated before that",
                spoken_iso(&invoice.issued, biz.as_of)
            )));
        }
        if let Some(m) = &req.amount
            && (m.currency != biz.currency || m.minor <= 0)
        {
            return Err(ApiError::invalid("enter an amount above zero in the business currency"));
        }
        tx.execute(
            "INSERT INTO promises_to_pay (business_id, customer_id, invoice_id, promised_on,
                 amount_minor, recorded_at, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                biz.id,
                invoice.customer,
                invoice.id,
                on,
                req.amount.as_ref().map(|m| m.minor),
                crate::dates::now_utc(),
                req.note
            ],
        )?;
        let id = tx.last_insert_rowid();
        support::audit(tx, biz.id, "promise.record", ("promise", id), json!({ "on": on }))?;
        crate::exceptions::regenerate(tx, biz.id)?;
        read_promise(tx, &biz, id, invoice.customer)
    })
}

/// Op `promise_update`. Change or close a promise.
pub fn promise_update(ctx: &Ctx, req: PromiseUpdateReq) -> ApiResult<Promise> {
    let on = req.promised_on.as_deref().map(support::date_of).transpose()?.map(iso);
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        let customer: i64 = tx
            .query_row(
                "SELECT customer_id FROM promises_to_pay WHERE business_id = ?1 AND id = ?2",
                [biz.id, req.promise_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| ApiError::not_found("that promise"))?;
        let resolved = req.status.filter(|s| *s != PromiseStatus::Open).map(|_| iso(biz.as_of));
        tx.execute(
            "UPDATE promises_to_pay SET status = COALESCE(?1, status),
                 promised_on = COALESCE(?2, promised_on), note = COALESCE(?3, note),
                 resolved_on = CASE WHEN ?1 = 'open' THEN NULL ELSE COALESCE(?4, resolved_on) END
             WHERE id = ?5",
            params![req.status.map(status_str), on, req.note, resolved, req.promise_id],
        )?;
        support::audit(
            tx,
            biz.id,
            "promise.update",
            ("promise", req.promise_id),
            json!({ "status": req.status.map(status_str), "promised_on": on }),
        )?;
        crate::exceptions::regenerate(tx, biz.id)?;
        read_promise(tx, &biz, req.promise_id, customer)
    })
}

/// Op `late_payment_effect`. Effect of a late payment on the cash outlook, worked out by the
/// cash scenario engine so both screens agree.
pub fn late_payment_effect(ctx: &Ctx, req: LatePaymentReq) -> ApiResult<Avail<ScenarioResult>> {
    if !(1..=365).contains(&req.delay_days) {
        return Err(ApiError::invalid("choose a delay of 1 to 365 days"));
    }
    let adjustment = match (req.invoice_id, req.customer_id) {
        (Some(invoice_id), None) => {
            ctx.db
                .read(|c| support::require(c, "customer_invoices", req.business_id, invoice_id))?;
            Adjustment::DelayInvoice { invoice_id, days: req.delay_days }
        }
        (None, Some(customer_id)) => {
            ctx.db.read(|c| support::require(c, "customers", req.business_id, customer_id))?;
            Adjustment::DelayCustomer { customer_id, days: req.delay_days }
        }
        _ => return Err(ApiError::invalid("choose one invoice or one customer")),
    };
    crate::cash::scenario::apply(
        ctx,
        ScenarioApplyReq {
            business_id: req.business_id,
            horizon_days: 90,
            adjustments: vec![adjustment],
        },
    )
}

/// Rows for the ReceivablesBucket and CustomerInvoices row sets, called by
/// `transactions::rows_query`.
pub fn rows(conn: &Connection, req: &RowsQueryReq) -> ApiResult<RowPage> {
    let biz = Biz::load(conn, req.business_id)?;
    let (title, key, customer) = match &req.query {
        RowSet::ReceivablesBucket { bucket } => {
            let title = BUCKETS
                .iter()
                .find(|b| b.0 == bucket)
                .map(|b| b.1)
                .or(match bucket.as_str() {
                    "open" => Some("Open invoices"),
                    "overdue" => Some("Overdue invoices"),
                    "disputed" => Some("Disputed invoices"),
                    _ => None,
                })
                .ok_or_else(|| ApiError::invalid("unknown invoice group"))?;
            (title.to_string(), bucket.as_str(), None)
        }
        RowSet::CustomerInvoices { customer_id } => {
            support::require(conn, "customers", biz.id, *customer_id)?;
            ("Unpaid invoices".to_string(), "open", Some(*customer_id))
        }
        _ => return Err(ApiError::invalid("that row set does not belong to receivables")),
    };
    let rows = load(conn, &biz, customer)?
        .iter()
        .filter_map(|i| in_bucket(&biz, i, key).map(|amount| invoice_row(i, amount)))
        .collect();
    support::page(
        conn,
        &biz,
        req,
        &title,
        "The unpaid part of each invoice: its amount less confirmed payments. Days overdue are \
         counted from the due date.",
        rows,
    )
}

/// Invoices that are late or likely to be.
pub fn findings(conn: &Connection, business_id: i64) -> ApiResult<Vec<Finding>> {
    let biz = Biz::load(conn, business_id)?;
    let invoices = load(conn, &biz, None)?;
    Ok(likely_late(&biz, &invoices)
        .into_iter()
        .map(|(i, text)| Finding {
            kind: "invoice_likely_late",
            fingerprint: format!("invoice_likely_late:{}", i.id),
            title: match i.days_overdue(biz.as_of) {
                late if late > 0 => format!(
                    "{} to {} is {} late",
                    i.number,
                    i.customer_name,
                    counted(late, "day", "days")
                ),
                _ => format!(
                    "{} to {} is due {}",
                    i.number,
                    i.customer_name,
                    i.due.map_or_else(String::new, |d| short(d, biz.as_of))
                ),
            },
            summary: text,
            subject_kind: RefKind::Invoice,
            subject_id: i.id,
            category_id: None,
            cash_impact_minor: Some(i.unclaimed()),
            due_on: i.due.map(iso),
        })
        .collect())
}
