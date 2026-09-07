//! The row sets and figures this module owns, computed in one place so that a drill total
//! always equals the figure it was opened from.

use rusqlite::{Connection, OptionalExtension, params};

use super::status;
use crate::api::types::{
    DepositState, EvidenceRow, Money, PageReq, Period, RecordRef, RefKind, RowPage, RowSet,
    RowsQueryReq, SortDir, SortKey, StageState, UnmatchedReq, UnmatchedSide,
};
use crate::business;
use crate::dates::iso;
use crate::error::{ApiError, ApiResult};
use crate::shared::{decode_cursor, encode_cursor, page_limit, source_refs};

fn sum(values: impl Iterator<Item = i64>) -> ApiResult<i64> {
    values
        .into_iter()
        .try_fold(0i64, i64::checked_add)
        .ok_or_else(|| ApiError::internal("amounts are too large to add"))
}

/// The "explained value" figure: see docs/API.md.
pub struct Explained {
    pub explained_minor: i64,
    pub total_minor: i64,
    /// Deposits not fully explained.
    pub open_count: i64,
    /// `(record, explained amount)` for each confirmed deposit.
    pub rows: Vec<(RecordRef, i64)>,
}

/// `None` when the period has no deposits.
pub fn explained(
    conn: &Connection,
    business_id: i64,
    period: &Period,
) -> ApiResult<Option<Explained>> {
    let list = status::in_period(conn, business_id, Some(period))?;
    if list.is_empty() {
        return Ok(None);
    }
    let rows: Vec<(RecordRef, i64)> = list
        .iter()
        .filter(|d| d.state == DepositState::Confirmed)
        .map(|d| (bank_ref(d.id), d.explained()))
        .collect();
    Ok(Some(Explained {
        explained_minor: sum(rows.iter().map(|r| r.1))?,
        total_minor: sum(list.iter().map(|d| d.amount))?,
        open_count: list.iter().filter(|d| d.explained() < d.amount).count() as i64,
        rows,
    }))
}

fn bank_ref(id: i64) -> RecordRef {
    RecordRef { kind: RefKind::BankTransaction, id }
}

/// The "unexplained" figure: deposits nothing explains and differences left on confirmed
/// matches.
pub struct Unexplained {
    pub amount_minor: i64,
    /// `(record, absolute amount)`.
    pub rows: Vec<(RecordRef, i64)>,
}

/// Without a period, every imported deposit. `None` when no bank records are imported.
pub fn unexplained(
    conn: &Connection,
    business_id: i64,
    period: Option<&Period>,
) -> ApiResult<Option<Unexplained>> {
    let has_bank: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM bank_transactions WHERE business_id = ?1)",
        [business_id],
        |r| r.get(0),
    )?;
    if !has_bank {
        return Ok(None);
    }
    let rows: Vec<(RecordRef, i64)> = status::in_period(conn, business_id, period)?
        .iter()
        .filter(|d| d.unexplained() > 0)
        .map(|d| (bank_ref(d.id), d.unexplained()))
        .collect();
    Ok(Some(Unexplained { amount_minor: sum(rows.iter().map(|r| r.1))?, rows }))
}

/// Build the evidence row for a record, with its source links.
pub fn evidence(conn: &Connection, business_id: i64, record: RecordRef) -> ApiResult<EvidenceRow> {
    // (date, description, counterparty, amount, currency, source row)
    let sql = match record.kind {
        RefKind::BankTransaction => {
            "SELECT posted_on, description_raw, counterparty_raw, amount_minor, currency,
                    source_row_id FROM bank_transactions WHERE id = ?1 AND business_id = ?2"
        }
        RefKind::Payout => {
            "SELECT COALESCE(p.arrival_on, p.created_on), c.name || ' payout ' || p.external_id,
                    c.name, p.amount_minor, p.currency, p.source_row_id
             FROM payouts p JOIN processors c ON c.id = p.processor_id
             WHERE p.id = ?1 AND p.business_id = ?2"
        }
        RefKind::Sale => {
            "SELECT sold_date, 'Sale ' || external_id, NULL, total_minor, currency, source_row_id
             FROM sales WHERE id = ?1 AND business_id = ?2"
        }
        RefKind::BalanceEntry => {
            "SELECT occurred_date, COALESCE(description, entry_type) || ' ' || external_id, NULL,
                    net_minor, currency, source_row_id
             FROM processor_balance_entries WHERE id = ?1 AND business_id = ?2"
        }
        RefKind::Invoice => {
            "SELECT i.issued_on, 'Invoice ' || i.number, c.name, i.amount_minor, i.currency,
                    i.source_row_id
             FROM customer_invoices i JOIN customers c ON c.id = i.customer_id
             WHERE i.id = ?1 AND i.business_id = ?2"
        }
        RefKind::VendorBill => {
            "SELECT b.issued_on, 'Bill ' || COALESCE(b.number, ''), v.name, b.amount_minor,
                    b.currency, b.source_row_id
             FROM vendor_bills b JOIN vendors v ON v.id = b.vendor_id
             WHERE b.id = ?1 AND b.business_id = ?2"
        }
        RefKind::Refund => {
            "SELECT refunded_date, 'Refund ' || external_id, NULL, amount_minor, currency,
                    source_row_id FROM refunds WHERE id = ?1 AND business_id = ?2"
        }
        RefKind::Chargeback => {
            "SELECT opened_on, 'Dispute ' || external_id, NULL, amount_minor, currency,
                    source_row_id FROM chargebacks WHERE id = ?1 AND business_id = ?2"
        }
        RefKind::CustomerPayment => {
            "SELECT received_on, 'Payment ' || COALESCE(reference, ''), payer_name_raw,
                    amount_minor, currency, source_row_id
             FROM customer_payments WHERE id = ?1 AND business_id = ?2"
        }
        RefKind::MatchGroup => {
            "SELECT t.posted_on, 'Difference on ' || t.description_raw, NULL, g.difference_minor,
                    g.currency, t.source_row_id
             FROM match_groups g JOIN bank_transactions t ON t.id = g.anchor_id
             WHERE g.id = ?1 AND g.business_id = ?2"
        }
        _ => return Err(ApiError::invalid("that kind of record has no rows")),
    };
    let row = conn
        .prepare_cached(sql)?
        .query_row([record.id, business_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })
        .optional()?
        .ok_or_else(|| ApiError::not_found("that record"))?;
    let (date, description, counterparty, amount, currency, source) = row;
    Ok(EvidenceRow {
        r#ref: record,
        date: Some(date),
        description,
        counterparty,
        amount: Money::new(amount, currency),
        category: None,
        state: None,
        state_label: None,
        sources: source_refs(conn, &[source])?.into_values().collect(),
        basis: None,
        figures: Vec::new(),
    })
}

struct Entry {
    record: RecordRef,
    /// The amount this row contributes to the total.
    amount: i64,
    state: Option<(StageState, &'static str)>,
    basis: Option<String>,
}

/// Sort, total and page a set, then load the rows of the page only.
#[allow(clippy::too_many_arguments)]
fn page(
    conn: &Connection,
    business_id: i64,
    title: &str,
    definition: &str,
    entries: Vec<Entry>,
    sort: (SortKey, SortDir),
    search: Option<&str>,
    page: Option<&PageReq>,
) -> ApiResult<RowPage> {
    let currency = business::get(conn, business_id)?.currency;
    let total = sum(entries.iter().map(|e| e.amount))?;
    let mut rows = Vec::with_capacity(entries.len().min(1000));
    // Sorting by date or text needs the rows; amounts do not.
    let mut keyed = Vec::with_capacity(entries.len());
    let by_amount = sort.0 == SortKey::Amount && search.is_none();
    for (index, entry) in entries.iter().enumerate() {
        let (key, row) = if by_amount {
            ((format!("{:020}", entry.amount.saturating_add(i64::MAX / 2)), index), None)
        } else {
            let row = evidence(conn, business_id, entry.record)?;
            if let Some(needle) = search {
                let hay = format!(
                    "{} {}",
                    row.description,
                    row.counterparty.as_deref().unwrap_or_default()
                );
                if !hay.to_lowercase().contains(&needle.to_lowercase()) {
                    continue;
                }
            }
            let key = match sort.0 {
                SortKey::Description => row.description.to_lowercase(),
                SortKey::Amount => format!("{:020}", entry.amount.saturating_add(i64::MAX / 2)),
                SortKey::Date => row.date.clone().unwrap_or_default(),
            };
            ((key, index), Some(row))
        };
        keyed.push((key, row));
    }
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    if sort.1 == SortDir::Desc {
        keyed.reverse();
    }
    let total_count = keyed.len() as i64;
    let start: usize = decode_cursor(page)?.unwrap_or(0);
    let limit = page_limit(page);
    for ((_, index), row) in keyed.into_iter().skip(start).take(limit) {
        let entry = &entries[index];
        let mut row = match row {
            Some(row) => row,
            None => evidence(conn, business_id, entry.record)?,
        };
        row.amount = Money::new(entry.amount, currency.clone());
        row.state = entry.state.map(|s| s.0);
        row.state_label = entry.state.map(|s| s.1.to_string());
        row.basis = entry.basis.clone();
        rows.push(row);
    }
    let next = start + rows.len();
    Ok(RowPage {
        title: title.into(),
        definition: Some(definition.into()),
        next_cursor: ((next as i64) < total_count).then(|| encode_cursor(&next)),
        rows,
        total_count,
        total: Some(Money::new(total, currency)),
        deposit_status: None,
    })
}

/// Rows for the Payout row set, called by `transactions::rows_query`.
pub fn rows(conn: &Connection, req: &RowsQueryReq) -> ApiResult<RowPage> {
    let business_id = req.business_id;
    let sort = req.sort.map_or((SortKey::Date, SortDir::Desc), |s| (s.key, s.dir));
    let (title, definition, entries) = match &req.query {
        RowSet::Payout { payout_id } => {
            let exists: bool = conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM payouts WHERE id = ?1 AND business_id = ?2)",
                [*payout_id, business_id],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(ApiError::not_found("that payout"));
            }
            let entries = conn
                .prepare(
                    "SELECT id, net_minor, gross_minor, fee_minor FROM processor_balance_entries
                     WHERE payout_id = ?1 AND entry_type NOT IN ('payout','transfer')
                     ORDER BY id",
                )?
                .query_map([payout_id], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                    ))
                })?
                .map(|row| {
                    let (id, net, gross, fee) = row?;
                    let record = RecordRef { kind: RefKind::BalanceEntry, id };
                    let currency = business::get(conn, business_id)?.currency;
                    Ok(Entry {
                        record,
                        amount: net,
                        state: None,
                        basis: Some(format!(
                            "{} less {} fee",
                            Money::new(gross, currency.clone()),
                            Money::new(fee, currency)
                        )),
                    })
                })
                .collect::<ApiResult<Vec<_>>>()?;
            (
                "Payout activity",
                "The processor's sales, refunds and fees in this payout, after fees.",
                entries,
            )
        }
        _ => return Err(ApiError::invalid("that row set belongs to another screen")),
    };
    page(
        conn,
        business_id,
        title,
        definition,
        entries,
        sort,
        req.search.as_deref(),
        req.page.as_ref(),
    )
}

/// Deposits still to be explained: suggested matches waiting and those nothing explains.
fn unmatched_deposits(conn: &Connection, req: &UnmatchedReq) -> ApiResult<RowPage> {
    let entries = status::in_period(conn, req.business_id, None)?
        .into_iter()
        .filter_map(|d| {
            let state = match d.state {
                DepositState::Confirmed => return None,
                DepositState::Suggested => (StageState::Uncertain, "Suggested, waiting for you"),
                DepositState::Unexplained => (StageState::Missing, "Nothing explains it"),
            };
            Some(Entry {
                record: bank_ref(d.id),
                amount: d.amount,
                state: Some(state),
                basis: None,
            })
        })
        .collect();
    let mut out = page(
        conn,
        req.business_id,
        "Deposits to explain",
        "Deposits with a suggested match waiting for you, and deposits nothing explains yet.",
        entries,
        (SortKey::Date, SortDir::Desc),
        None,
        req.page.as_ref(),
    )?;
    out.deposit_status = Some(status::status(conn, req.business_id, None)?);
    Ok(out)
}

/// Records on one side with no confirmed match. Totals are what is still open.
pub(super) fn unmatched(conn: &Connection, req: &UnmatchedReq) -> ApiResult<RowPage> {
    let business_id = req.business_id;
    let as_of = iso(business::as_of(conn, business_id)?);
    const UNCONFIRMED: &str = "NOT EXISTS (SELECT 1 FROM match_members m
        JOIN match_groups g ON g.id = m.match_group_id
        WHERE m.record_kind = ? AND m.record_id = r.id
          AND g.status IN ('auto_confirmed','approved'))";
    let free = |kind: &str| UNCONFIRMED.replace('?', &format!("'{kind}'"));
    let (title, definition, kind, sql) = match req.side {
        UnmatchedSide::BankDeposits => return unmatched_deposits(conn, req),
        UnmatchedSide::Payouts => (
            "Payouts with no deposit",
            "Processor payouts that are not yet matched to the bank.",
            RefKind::Payout,
            format!(
                "SELECT r.id, r.amount_minor FROM payouts r
                 WHERE r.business_id = ?1 AND r.created_on <= ?2
                   AND r.status NOT IN ('failed','canceled') AND {}
                 ORDER BY r.id",
                free("payout")
            ),
        ),
        UnmatchedSide::Invoices => (
            "Invoices still open",
            "The part of each invoice that no payment covers.",
            RefKind::Invoice,
            "SELECT r.id, r.open_minor FROM v_invoices r
             WHERE r.business_id = ?1 AND r.issued_on <= ?2 AND r.open_minor > 0
               AND r.status NOT IN ('void','paid') ORDER BY r.id"
                .to_string(),
        ),
        UnmatchedSide::Payments => (
            "Payments not tied to a bank line",
            "Recorded customer payments with no bank line.",
            RefKind::CustomerPayment,
            "SELECT r.id, r.amount_minor FROM customer_payments r
             WHERE r.business_id = ?1 AND r.received_on <= ?2 AND r.bank_transaction_id IS NULL
               AND NOT EXISTS (SELECT 1 FROM invoice_allocations a WHERE a.payment_id = r.id)
             ORDER BY r.id"
                .to_string(),
        ),
        UnmatchedSide::Bills => (
            "Bills with no payment found",
            "The part of each bill that no bank payment covers.",
            RefKind::VendorBill,
            "SELECT r.id, r.amount_minor - r.paid_minor FROM v_bills r
             WHERE r.business_id = ?1 AND r.issued_on <= ?2 AND r.amount_minor > r.paid_minor
               AND r.status NOT IN ('void','paid') ORDER BY r.id"
                .to_string(),
        ),
    };
    let entries = conn
        .prepare(&sql)?
        .query_map(params![business_id, as_of], |r| {
            Ok(Entry {
                record: RecordRef { kind, id: r.get(0)? },
                amount: r.get(1)?,
                state: None,
                basis: None,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let sort = (SortKey::Date, SortDir::Desc);
    page(conn, business_id, title, definition, entries, sort, None, req.page.as_ref())
}
