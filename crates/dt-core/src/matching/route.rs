//! The money trail: sale or invoice, processor, payout, bank.
//!
//! The invariant, checked every time a route is built: the signed arithmetic lines sum exactly
//! to the bank amount (to the payout amount while there is no deposit), with any gap on its own
//! `unexplained` line.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, params};

use super::store;
use super::text::{add_business_days, business_days_after, late_cutoff};
use crate::api::types::{
    ArithmeticLine, Decision, Drill, LineKind, MatchCandidate, MatchMember, MatchReason,
    MatchStatus, MemberRole, MissingLink, Money, PageReq, RecordRef, RefKind, Route, RouteDetail,
    RouteGetReq, RouteLink, RouteList, RouteStage, RouteSummary, RoutesListReq, RowPage, RowSet,
    RowsQueryReq, SourceRef, StageKind, StageState, StateCount, TimelineEvent,
};
use crate::business;
use crate::cash::Biz;
use crate::context::Ctx;
use crate::dates::{iso, parse_iso, short_iso};
use crate::error::{ApiError, ApiResult};
use crate::shared::{decode_cursor, encode_cursor, page_limit, resolve_period, source_refs};

#[derive(Clone)]
struct Group {
    id: i64,
    status: String,
    confidence: i64,
    rank: u32,
    reasons: Vec<MatchReason>,
    difference: i64,
}

impl Group {
    fn confirmed(&self) -> bool {
        self.status == "auto_confirmed" || self.status == "approved"
    }

    fn match_status(&self) -> MatchStatus {
        match self.status.as_str() {
            "proposed" => MatchStatus::Proposed,
            "auto_confirmed" => MatchStatus::AutoConfirmed,
            "approved" => MatchStatus::Approved,
            "rejected" => MatchStatus::Rejected,
            _ => MatchStatus::Superseded,
        }
    }
}

struct Bank {
    id: i64,
    date: String,
    amount: i64,
    description: String,
    source: i64,
}

struct Payout {
    id: i64,
    processor: String,
    external: String,
    created: String,
    expected: Date,
    amount: i64,
    source: i64,
}

struct Entry {
    id: i64,
    payout: Option<i64>,
    kind: String,
    date: String,
    gross: i64,
    fee: i64,
    net: i64,
    sale: Option<Sale>,
    source: i64,
}

#[derive(Clone)]
struct Sale {
    id: i64,
    date: String,
    gross: i64,
    discount: i64,
    tax: i64,
    tip: i64,
    total: i64,
    source: i64,
}

struct Invoice {
    id: i64,
    number: String,
    customer: String,
    issued: String,
    applied: i64,
    face: i64,
    source: i64,
}

/// Everything behind one route.
#[derive(Default)]
struct Trail {
    groups: Vec<Group>,
    banks: Vec<Bank>,
    payouts: Vec<Payout>,
    entries: Vec<Entry>,
    /// (payout, kind, amount, source) for payouts without balance entries.
    components: Vec<(i64, String, i64, i64)>,
    invoices: Vec<Invoice>,
    /// Other members: transfers, refunds, disputes.
    others: Vec<(RecordRef, i64, String)>,
    lone_sale: Option<Sale>,
}

fn group(conn: &Connection, id: i64) -> ApiResult<Group> {
    Ok(conn
        .prepare_cached(
            "SELECT status, confidence_ppm, rank, reasons_json, difference_minor
             FROM match_groups WHERE id = ?1",
        )?
        .query_row([id], |r| {
            let reasons: String = r.get(3)?;
            Ok(Group {
                id,
                status: r.get(0)?,
                confidence: r.get(1)?,
                rank: r.get(2)?,
                reasons: serde_json::from_str(&reasons).unwrap_or_default(),
                difference: r.get(4)?,
            })
        })?)
}

/// Confirmed and proposed groups holding a record, confirmed first, then by rank.
fn groups_of(conn: &Connection, business_id: i64, kind: &str, id: i64) -> ApiResult<Vec<Group>> {
    let ids: Vec<i64> = conn
        .prepare_cached(
            "SELECT g.id FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
             WHERE m.record_kind = ?1 AND m.record_id = ?2 AND g.business_id = ?3
               AND g.status IN ('proposed','auto_confirmed','approved') AND g.kind != 'bill_payment'
             ORDER BY g.status = 'proposed', g.rank, g.id",
        )?
        .query_map(params![kind, id, business_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    ids.into_iter().map(|id| group(conn, id)).collect()
}

/// All confirmed groups, or else the best suggestion.
fn selection(mut groups: Vec<Group>) -> Vec<Group> {
    let confirmed = groups.iter().filter(|g| g.confirmed()).count();
    groups.truncate(confirmed.max(1));
    groups
}

fn bank(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Bank> {
    conn.prepare_cached(
        "SELECT posted_on, amount_minor, description_raw, source_row_id FROM bank_transactions
         WHERE id = ?1 AND business_id = ?2",
    )?
    .query_row([id, business_id], |r| {
        Ok(Bank {
            id,
            date: r.get(0)?,
            amount: r.get(1)?,
            description: r.get(2)?,
            source: r.get(3)?,
        })
    })
    .optional()?
    .ok_or_else(|| ApiError::not_found("that bank transaction"))
}

fn payout(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Payout> {
    let (processor, external, created, arrival, amount, source, lag): (
        String,
        String,
        String,
        Option<String>,
        i64,
        i64,
        Option<i64>,
    ) = conn
        .prepare_cached(
            "SELECT c.name, p.external_id, p.created_on, p.arrival_on, p.amount_minor,
                    p.source_row_id, c.payout_lag_days
             FROM payouts p JOIN processors c ON c.id = p.processor_id
             WHERE p.id = ?1 AND p.business_id = ?2",
        )?
        .query_row([id, business_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
        })
        .optional()?
        .ok_or_else(|| ApiError::not_found("that payout"))?;
    let expected = match arrival {
        Some(d) => parse_iso(&d)?,
        None => add_business_days(parse_iso(&created)?, lag.unwrap_or(2)),
    };
    Ok(Payout { id, processor, external, created, expected, amount, source })
}

fn entries(conn: &Connection, filter: &str, id: i64) -> ApiResult<Vec<Entry>> {
    // `filter` is one of the two literals below.
    let rows = conn
        .prepare_cached(&format!(
            "SELECT e.id, e.payout_id, e.entry_type, e.occurred_date, e.gross_minor, e.fee_minor,
                    e.net_minor, e.source_row_id, s.id, s.sold_date, s.gross_minor,
                    s.discount_minor, s.tax_minor, s.tip_minor, s.total_minor, s.source_row_id
             FROM processor_balance_entries e LEFT JOIN sales s ON s.id = e.sale_id
             WHERE {filter} AND e.entry_type NOT IN ('payout','transfer') ORDER BY e.id"
        ))?
        .query_map([id], |r| {
            let sale: Option<i64> = r.get(8)?;
            let sale = match sale {
                Some(id) => Some(Sale {
                    id,
                    date: r.get(9)?,
                    gross: r.get(10)?,
                    discount: r.get(11)?,
                    tax: r.get(12)?,
                    tip: r.get(13)?,
                    total: r.get(14)?,
                    source: r.get(15)?,
                }),
                None => None,
            };
            Ok(Entry {
                id: r.get(0)?,
                payout: r.get(1)?,
                kind: r.get(2)?,
                date: r.get(3)?,
                gross: r.get(4)?,
                fee: r.get(5)?,
                net: r.get(6)?,
                source: r.get(7)?,
                sale,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn gather(
    conn: &Connection,
    business_id: i64,
    groups: Vec<Group>,
    trail: &mut Trail,
) -> ApiResult<()> {
    let mut seen = BTreeSet::new();
    for g in &groups {
        let members = store::members_of(conn, g.id)?;
        for m in members {
            if !seen.insert((m.kind, m.id, m.role)) {
                continue;
            }
            match (m.kind, m.role) {
                ("bank_transaction", "target") => {
                    if !trail.banks.iter().any(|b| b.id == m.id) {
                        trail.banks.push(bank(conn, business_id, m.id)?);
                    }
                }
                ("bank_transaction", _) => {
                    let other = bank(conn, business_id, m.id)?;
                    trail.others.push((
                        RecordRef { kind: RefKind::BankTransaction, id: m.id },
                        m.amount,
                        format!("Transfer from your account, {}", other.description),
                    ));
                }
                ("payout", _) => {
                    if !trail.payouts.iter().any(|p| p.id == m.id) {
                        trail.payouts.push(payout(conn, business_id, m.id)?);
                    }
                }
                ("balance_entry", _) => {
                    trail.entries.extend(entries(conn, "e.id = ?1", m.id)?);
                }
                ("invoice", _) => {
                    let invoice = conn
                        .prepare_cached(
                            "SELECT i.number, c.name, i.issued_on, i.amount_minor, i.source_row_id
                             FROM customer_invoices i JOIN customers c ON c.id = i.customer_id
                             WHERE i.id = ?1",
                        )?
                        .query_row([m.id], |r| {
                            Ok(Invoice {
                                id: m.id,
                                number: r.get(0)?,
                                customer: r.get(1)?,
                                issued: r.get(2)?,
                                face: r.get(3)?,
                                source: r.get(4)?,
                                applied: m.amount,
                            })
                        })?;
                    trail.invoices.push(invoice);
                }
                (kind, _) => {
                    let (kind, label) = match kind {
                        "refund" => (RefKind::Refund, "Refund"),
                        _ => (RefKind::Chargeback, "Dispute"),
                    };
                    trail.others.push((RecordRef { kind, id: m.id }, m.amount, label.into()));
                }
            }
        }
    }
    trail.groups = groups;
    Ok(())
}

fn add_payout_detail(conn: &Connection, trail: &mut Trail) -> ApiResult<()> {
    let ids: Vec<i64> = trail.payouts.iter().map(|p| p.id).collect();
    for id in ids {
        let found = entries(conn, "e.payout_id = ?1", id)?;
        if found.is_empty() {
            let rows = conn
                .prepare_cached(
                    "SELECT kind, amount_minor, source_row_id FROM payout_components
                     WHERE payout_id = ?1 ORDER BY id",
                )?
                .query_map([id], |r| Ok((id, r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            trail.components.extend(rows);
        } else {
            trail.entries.extend(found);
        }
    }
    Ok(())
}

fn resolve(conn: &Connection, business_id: i64, subject: RecordRef) -> ApiResult<Trail> {
    let mut trail = Trail::default();
    match subject.kind {
        RefKind::MatchGroup => {
            let exists: bool = conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM match_groups WHERE id = ?1 AND business_id = ?2
                     AND kind != 'bill_payment')",
                [subject.id, business_id],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(ApiError::not_found("that money-in match"));
            }
            let g = group(conn, subject.id)?;
            gather(conn, business_id, vec![g], &mut trail)?;
        }
        RefKind::BankTransaction => {
            let found = bank(conn, business_id, subject.id)?;
            if found.amount <= 0 {
                return Err(ApiError::invalid("that bank line is money out, not money in"));
            }
            let groups = selection(groups_of(conn, business_id, "bank_transaction", subject.id)?);
            gather(conn, business_id, groups, &mut trail)?;
            if !trail.banks.iter().any(|b| b.id == subject.id) {
                trail.banks.insert(0, found);
            }
        }
        RefKind::Payout => {
            let found = payout(conn, business_id, subject.id)?;
            let groups = selection(groups_of(conn, business_id, "payout", subject.id)?);
            gather(conn, business_id, groups, &mut trail)?;
            if !trail.payouts.iter().any(|p| p.id == subject.id) {
                trail.payouts.push(found);
            }
        }
        RefKind::Sale => {
            let sale = conn
                .query_row(
                    "SELECT sold_date, gross_minor, discount_minor, tax_minor, tip_minor,
                            total_minor, source_row_id FROM sales
                     WHERE id = ?1 AND business_id = ?2",
                    [subject.id, business_id],
                    |r| {
                        Ok(Sale {
                            id: subject.id,
                            date: r.get(0)?,
                            gross: r.get(1)?,
                            discount: r.get(2)?,
                            tax: r.get(3)?,
                            tip: r.get(4)?,
                            total: r.get(5)?,
                            source: r.get(6)?,
                        })
                    },
                )
                .optional()?
                .ok_or_else(|| ApiError::not_found("that sale"))?;
            let paid_in: Option<(Option<i64>, i64)> = conn
                .query_row(
                    "SELECT payout_id, id FROM processor_balance_entries
                     WHERE sale_id = ?1 AND entry_type = 'charge' ORDER BY id LIMIT 1",
                    [subject.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((Some(id), _)) = paid_in {
                return resolve(conn, business_id, RecordRef { kind: RefKind::Payout, id });
            }
            if let Some((None, entry)) = paid_in {
                let groups = selection(groups_of(conn, business_id, "balance_entry", entry)?);
                if !groups.is_empty() {
                    gather(conn, business_id, groups, &mut trail)?;
                    return Ok(trail);
                }
            }
            trail.lone_sale = Some(sale);
            return Ok(trail);
        }
        _ => return Err(ApiError::invalid("open a payout, deposit, sale or match")),
    }
    add_payout_detail(conn, &mut trail)?;
    Ok(trail)
}

/// A line before its source links are loaded.
struct Line {
    label: String,
    amount: i64,
    kind: LineKind,
    record: Option<RecordRef>,
    sources: Vec<i64>,
    refs: Vec<RecordRef>,
}

#[derive(Default)]
struct Bucket {
    amount: i64,
    sources: Vec<i64>,
    refs: Vec<RecordRef>,
}

fn add(a: i64, b: i64) -> ApiResult<i64> {
    a.checked_add(b).ok_or_else(|| ApiError::internal("amounts are too large to add"))
}

fn sum(values: impl IntoIterator<Item = i64>) -> ApiResult<i64> {
    values.into_iter().try_fold(0, add)
}

/// Order of the summed lines on screen.
const SUMMED: [(LineKind, &str); 7] = [
    (LineKind::Sales, "Sales"),
    (LineKind::Discount, "Discounts"),
    (LineKind::Tax, "Sales tax collected"),
    (LineKind::Tips, "Tips"),
    (LineKind::Fee, "Processor fees"),
    (LineKind::Adjustment, "Adjustments"),
    (LineKind::Reserve, "Held in reserve"),
];

fn lines(trail: &Trail) -> ApiResult<Vec<Line>> {
    let mut buckets: BTreeMap<usize, Bucket> = BTreeMap::new();
    let mut singles: Vec<Line> = Vec::new();
    let mut put = |kind: LineKind, amount: i64, source: i64, record: RecordRef| -> ApiResult<()> {
        if amount == 0 {
            return Ok(());
        }
        let slot = SUMMED.iter().position(|s| s.0 == kind).unwrap_or(5);
        let bucket = buckets.entry(slot).or_default();
        bucket.amount = add(bucket.amount, amount)?;
        bucket.sources.push(source);
        bucket.refs.push(record);
        Ok(())
    };
    let single =
        |label: String, amount: i64, kind: LineKind, record: RecordRef, source: Option<i64>| Line {
            label,
            amount,
            kind,
            record: Some(record),
            sources: source.into_iter().collect(),
            refs: Vec::new(),
        };
    for e in &trail.entries {
        let record = RecordRef { kind: RefKind::BalanceEntry, id: e.id };
        match e.kind.as_str() {
            "charge" => match &e.sale {
                Some(s)
                    if s.total == e.gross
                        && sum([s.gross, -s.discount, s.tax, s.tip])? == e.gross =>
                {
                    let sale = RecordRef { kind: RefKind::Sale, id: s.id };
                    put(LineKind::Sales, s.gross, s.source, sale)?;
                    put(LineKind::Discount, -s.discount, s.source, sale)?;
                    put(LineKind::Tax, s.tax, s.source, sale)?;
                    put(LineKind::Tips, s.tip, s.source, sale)?;
                }
                _ => put(LineKind::Sales, e.gross, e.source, record)?,
            },
            "refund" => {
                let label = match &e.sale {
                    Some(s) => format!("Refund of a sale from {}", s.date),
                    None => "Refund".into(),
                };
                singles.push(single(label, e.gross, LineKind::Refund, record, Some(e.source)));
            }
            "dispute" | "dispute_reversal" => {
                let label = if e.kind == "dispute" {
                    "Disputed payment taken back"
                } else {
                    "Dispute returned"
                };
                singles.push(single(
                    label.into(),
                    e.gross,
                    LineKind::Chargeback,
                    record,
                    Some(e.source),
                ));
            }
            "fee" => put(LineKind::Fee, e.gross, e.source, record)?,
            "reserve" => put(LineKind::Reserve, e.gross, e.source, record)?,
            _ => put(LineKind::Adjustment, e.gross, e.source, record)?,
        }
        put(LineKind::Fee, -e.fee, e.source, record)?;
        // Net is what moved; a file whose net differs from gross less fee shows it.
        put(
            LineKind::Adjustment,
            e.net.saturating_sub(e.gross.saturating_sub(e.fee)),
            e.source,
            record,
        )?;
    }
    for (payout, kind, amount, source) in &trail.components {
        let record = RecordRef { kind: RefKind::Payout, id: *payout };
        match kind.as_str() {
            "sale" => put(LineKind::Sales, *amount, *source, record)?,
            "tip" => put(LineKind::Tips, *amount, *source, record)?,
            "tax" => put(LineKind::Tax, *amount, *source, record)?,
            "fee" => put(LineKind::Fee, *amount, *source, record)?,
            "reserve" => put(LineKind::Reserve, *amount, *source, record)?,
            "refund" => singles.push(single(
                "Refund".into(),
                *amount,
                LineKind::Refund,
                record,
                Some(*source),
            )),
            "chargeback" => singles.push(single(
                "Disputed payment taken back".into(),
                *amount,
                LineKind::Chargeback,
                record,
                Some(*source),
            )),
            _ => put(LineKind::Adjustment, *amount, *source, record)?,
        }
    }
    for p in &trail.payouts {
        let detailed = trail.entries.iter().any(|e| e.payout == Some(p.id))
            || trail.components.iter().any(|c| c.0 == p.id);
        if !detailed {
            let record = RecordRef { kind: RefKind::Payout, id: p.id };
            let label = format!("{} payout", p.processor);
            singles.push(single(label, p.amount, LineKind::Payout, record, Some(p.source)));
        }
    }
    for i in &trail.invoices {
        let record = RecordRef { kind: RefKind::Invoice, id: i.id };
        let part = if i.applied < i.face { ", part payment" } else { "" };
        let label = format!("Invoice {} from {}{part}", i.number, i.customer);
        singles.push(single(label, i.applied, LineKind::Invoice, record, Some(i.source)));
    }
    for (record, amount, label) in &trail.others {
        singles.push(single(label.clone(), *amount, LineKind::Adjustment, *record, None));
    }
    let mut out: Vec<Line> = buckets
        .into_iter()
        .filter(|(_, b)| b.amount != 0)
        .map(|(slot, mut b)| {
            b.refs.sort_by_key(|r| r.id);
            b.refs.dedup();
            let (kind, name) = SUMMED[slot];
            Line {
                label: name.into(),
                amount: b.amount,
                kind,
                record: None,
                sources: b.sources,
                refs: b.refs,
            }
        })
        .collect();
    singles.retain(|l| l.amount != 0);
    out.extend(singles);
    Ok(out)
}

struct Built {
    detail: RouteDetail,
    processor_label: String,
}

fn build(conn: &Connection, business_id: i64, subject: RecordRef) -> ApiResult<Built> {
    let trail = resolve(conn, business_id, subject)?;
    let currency = business::get(conn, business_id)?.currency;
    let as_of = business::as_of(conn, business_id)?;
    let money = |minor: i64| Money::new(minor, currency.clone());

    let selected = trail.groups.first();
    let status = match selected {
        None => MatchStatus::Unmatched,
        Some(_) if trail.groups.iter().any(|g| g.status == "approved") => MatchStatus::Approved,
        Some(g) => g.match_status(),
    };
    let confirmed = trail.groups.iter().any(Group::confirmed);
    let bank_amount = if trail.banks.is_empty() {
        None
    } else {
        Some(sum(trail.banks.iter().map(|b| b.amount))?)
    };
    let payout_total = sum(trail.payouts.iter().map(|p| p.amount))?;
    let target = match (bank_amount, &trail.lone_sale) {
        (Some(b), _) => b,
        (None, Some(s)) => s.total,
        (None, None) => payout_total,
    };

    let mut raw = lines(&trail)?;
    if let Some(s) = &trail.lone_sale {
        raw.push(Line {
            label: "Sale".into(),
            amount: s.total,
            kind: LineKind::Sales,
            record: Some(RecordRef { kind: RefKind::Sale, id: s.id }),
            sources: vec![s.source],
            refs: Vec::new(),
        });
    }
    // Nothing is explained by a deposit that has nothing behind it.
    let explained = sum(raw.iter().map(|l| l.amount))?;
    let gap = target
        .checked_sub(explained)
        .ok_or_else(|| ApiError::internal("amounts are too large to add"))?;
    if gap != 0 {
        raw.push(Line {
            label: "Unexplained".into(),
            amount: gap,
            kind: LineKind::Unexplained,
            record: None,
            sources: Vec::new(),
            refs: Vec::new(),
        });
    }

    let mut all_sources: Vec<i64> = raw.iter().flat_map(|l| l.sources.iter().copied()).collect();
    all_sources.extend(trail.banks.iter().map(|b| b.source));
    all_sources.extend(trail.payouts.iter().map(|p| p.source));
    all_sources.extend(trail.entries.iter().map(|e| e.source));
    all_sources.sort_unstable();
    all_sources.dedup();
    let links = source_refs(conn, &all_sources)?;
    let sources = |ids: &[i64]| -> Vec<SourceRef> {
        let mut seen = BTreeSet::new();
        ids.iter().filter(|id| seen.insert(**id)).filter_map(|id| links.get(id).cloned()).collect()
    };

    let single_payout = match trail.payouts.as_slice() {
        [p] => Some(p.id),
        _ => None,
    };
    let arithmetic: Vec<ArithmeticLine> = raw
        .iter()
        .map(|l| {
            let drill = match (l.refs.is_empty(), single_payout) {
                (true, _) => None,
                (false, Some(payout_id)) => {
                    Some(Drill::rows(business_id, RowSet::Payout { payout_id }))
                }
                (false, None) => {
                    Some(Drill::rows(business_id, RowSet::Records { refs: l.refs.clone() }))
                }
            };
            ArithmeticLine {
                label: l.label.clone(),
                sign: if l.amount < 0 { -1 } else { 1 },
                amount: money(l.amount.saturating_abs()),
                kind: l.kind,
                r#ref: l.record,
                sources: sources(&l.sources),
                drill,
            }
        })
        .collect();
    let total = sum(arithmetic.iter().map(|l| i64::from(l.sign) * l.amount.minor))?;
    if total != target {
        return Err(ApiError::internal("this trail does not add up; please report it"));
    }

    // Payout timing, when there is no confirmed deposit.
    let expected = trail.payouts.iter().map(|p| p.expected).max();
    let bank_through: Option<String> = conn.query_row(
        "SELECT MAX(t.posted_on) FROM bank_transactions t JOIN accounts a ON a.id = t.account_id
         WHERE t.business_id = ?1 AND a.kind IN ('checking','savings','cash')",
        [business_id],
        |r| r.get(0),
    )?;
    let checked_to =
        bank_through.as_deref().map(parse_iso).transpose()?.map_or(as_of, |d| d.min(as_of));
    let late = expected.map_or(0, |e| business_days_after(e, checked_to));
    let difference = sum(trail.groups.iter().filter(|g| g.confirmed()).map(|g| g.difference))?;

    // What the deposit's own kind says when no match does: cash, interest, a loan advance.
    let by_kind: Option<String> = match trail.banks.first() {
        Some(b) if selected.is_none() => conn
            .query_row("SELECT explained_by FROM v_deposit_status WHERE id = ?1", [b.id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()?
            .flatten(),
        _ => None,
    };
    let bank_state = match (selected, confirmed) {
        (Some(_), true) if difference == 0 => StageState::Matched,
        (Some(_), true) => StageState::Partial,
        (Some(g), false) if g.status == "proposed" => StageState::Uncertain,
        _ if by_kind.is_some() => StageState::Matched,
        _ if !trail.banks.is_empty() => StageState::Missing,
        _ if late >= 3 => StageState::Missing,
        _ => StageState::InTransit,
    };

    let breakdown = !trail.entries.is_empty() || !trail.components.is_empty();
    let net = if !trail.entries.is_empty() {
        Some(sum(trail.entries.iter().map(|e| e.net))?)
    } else if !trail.components.is_empty() {
        Some(sum(trail.components.iter().map(|c| c.2))?)
    } else {
        None
    };
    let mut sales: Vec<&Sale> = trail.entries.iter().filter_map(|e| e.sale.as_ref()).collect();
    sales.extend(trail.lone_sale.iter());
    sales.sort_by_key(|s| s.id);
    sales.dedup_by_key(|s| s.id);
    // Sales behind a refund are not new sales.
    let charged: Vec<&Sale> = if trail.lone_sale.is_some() {
        sales.clone()
    } else {
        let mut list: Vec<&Sale> = trail
            .entries
            .iter()
            .filter(|e| e.kind == "charge")
            .filter_map(|e| e.sale.as_ref())
            .collect();
        list.sort_by_key(|s| s.id);
        list.dedup_by_key(|s| s.id);
        list
    };
    let charges = sum(trail.entries.iter().filter(|e| e.kind == "charge").map(|e| e.gross))?;

    let processor_label = if let Some(p) = trail.payouts.first() {
        p.processor.clone()
    } else if let Some(i) = trail.invoices.first() {
        i.customer.clone()
    } else {
        "Bank".into()
    };
    let stage = |stage,
                 title: String,
                 amount: Option<i64>,
                 date: Option<String>,
                 source: &str,
                 record,
                 drill,
                 state,
                 note: Option<String>| {
        RouteStage {
            stage,
            title,
            amount: amount.map(money),
            date,
            source_label: source.to_string(),
            r#ref: record,
            drill,
            state,
            note,
        }
    };
    let invoice_total = sum(trail.invoices.iter().map(|i| i.applied))?;
    let mut missing = Vec::new();
    let gap_link = |stage, message: &str, needs: Option<String>| MissingLink {
        stage,
        message: message.into(),
        needs_import: needs,
    };

    let sale_stage = if !trail.invoices.is_empty() {
        let n = trail.invoices.len();
        let title = if n == 1 {
            format!("Invoice {}", trail.invoices[0].number)
        } else {
            format!("{n} invoices")
        };
        stage(
            StageKind::Sale,
            title,
            Some(invoice_total),
            trail.invoices.iter().map(|i| i.issued.clone()).min(),
            "Customer invoices",
            (n == 1).then(|| RecordRef { kind: RefKind::Invoice, id: trail.invoices[0].id }),
            Some(Drill::rows(business_id, RowSet::RouteInvoices { anchor: subject })),
            bank_state,
            None,
        )
    } else if !charged.is_empty() || charges != 0 {
        let n = charged.len();
        let refs: Vec<RecordRef> =
            charged.iter().map(|s| RecordRef { kind: RefKind::Sale, id: s.id }).collect();
        let amount = if n == 0 { charges } else { sum(charged.iter().map(|s| s.total))? };
        stage(
            StageKind::Sale,
            match n {
                0 => "Card payments".into(),
                1 => "1 sale".into(),
                _ => format!("{n} sales"),
            },
            Some(amount),
            charged.iter().map(|s| s.date.clone()).min(),
            if n == 0 { "Processor activity" } else { "Sales export" },
            (n == 1).then(|| refs[0]),
            (n > 1).then(|| Drill::rows(business_id, RowSet::Records { refs: refs.clone() })),
            StageState::Matched,
            None,
        )
    } else {
        if !trail.payouts.is_empty() {
            let needs = format!("{processor_label} sales or balance export");
            missing.push(gap_link(
                StageKind::Sale,
                "The sales behind this were not imported.",
                Some(needs),
            ));
        }
        stage(
            StageKind::Sale,
            "Sales".into(),
            None,
            None,
            "Not imported",
            None,
            None,
            StageState::Missing,
            None,
        )
    };

    let processor_stage = if !trail.invoices.is_empty() {
        stage(
            StageKind::Processor,
            "Customer payment".into(),
            bank_amount,
            trail.banks.first().map(|b| b.date.clone()),
            "Bank transfer",
            None,
            None,
            bank_state,
            None,
        )
    } else if breakdown {
        let state = if net == Some(payout_total) || trail.payouts.is_empty() {
            StageState::Matched
        } else {
            StageState::Partial
        };
        stage(
            StageKind::Processor,
            format!("{processor_label} balance"),
            net,
            trail.entries.iter().map(|e| e.date.clone()).max(),
            "After fees and refunds",
            None,
            single_payout.map(|payout_id| Drill::rows(business_id, RowSet::Payout { payout_id })),
            state,
            None,
        )
    } else {
        if !trail.payouts.is_empty() {
            let needs = format!("{processor_label} balance or transaction export");
            missing.push(gap_link(StageKind::Processor, "The activity inside this payout was not imported, so fees and refunds cannot be shown.", Some(needs)));
        }
        stage(
            StageKind::Processor,
            "Processor".into(),
            None,
            None,
            "Not imported",
            None,
            None,
            StageState::Missing,
            None,
        )
    };

    let payout_stage = if !trail.invoices.is_empty() {
        stage(
            StageKind::Payout,
            "No payout".into(),
            None,
            None,
            "Paid straight to your bank",
            None,
            None,
            bank_state,
            None,
        )
    } else if let Some(first) = trail.payouts.first() {
        let n = trail.payouts.len();
        stage(
            StageKind::Payout,
            if n == 1 { format!("{processor_label} payout") } else { format!("{n} payouts") },
            Some(payout_total),
            Some(first.created.clone()),
            &first.external,
            (n == 1).then_some(RecordRef { kind: RefKind::Payout, id: first.id }),
            single_payout.map(|payout_id| Drill::rows(business_id, RowSet::Payout { payout_id })),
            StageState::Matched,
            None,
        )
    } else {
        stage(
            StageKind::Payout,
            "Payout".into(),
            None,
            None,
            "Not imported",
            None,
            None,
            StageState::Missing,
            None,
        )
    };

    let bank_stage = if let Some(b) = trail.banks.first() {
        let n = trail.banks.len();
        stage(
            StageKind::Bank,
            if n == 1 { "Bank deposit".into() } else { format!("{n} bank deposits") },
            bank_amount,
            Some(b.date.clone()),
            &b.description,
            Some(RecordRef { kind: RefKind::BankTransaction, id: b.id }),
            None,
            bank_state,
            match (&by_kind, bank_state) {
                (Some(kind), _) => {
                    Some(format!("{}: explained by what it is", super::status::kind_label(kind)))
                }
                (None, StageState::Uncertain) => Some("Suggested, waiting for you".into()),
                (None, StageState::Missing) => Some("Nothing imported explains it".into()),
                _ => None,
            },
        )
    } else {
        let expected_text = expected.map(iso);
        let note = match (&expected_text, late) {
            (Some(d), 0) => Some(format!("Expected {}", short_iso(d, as_of))),
            (Some(d), n) => Some(format!(
                "Expected {}, {} ago",
                short_iso(d, as_of),
                crate::dates::counted(n, "business day", "business days")
            )),
            _ => None,
        };
        if !trail.payouts.is_empty() {
            let needs = expected
                .filter(|e| bank_through.as_deref().is_none_or(|t| t < iso(*e).as_str()))
                .map(|_| "Newer bank records".to_string());
            missing.push(gap_link(StageKind::Bank, "No bank deposit matches this payout.", needs));
        }
        stage(
            StageKind::Bank,
            "Bank deposit".into(),
            None,
            expected_text,
            "Not in the bank records",
            None,
            None,
            bank_state,
            note,
        )
    };
    if !trail.banks.is_empty()
        && by_kind.is_none()
        && trail.payouts.is_empty()
        && trail.invoices.is_empty()
        && trail.entries.is_empty()
        && trail.others.is_empty()
    {
        missing.push(gap_link(
            StageKind::Payout,
            "Nothing imported explains this deposit.",
            Some("processor payout exports or a customer invoice list".into()),
        ));
    }

    let zero = money(0);
    let link = |state, difference: Money, explanation: String| RouteLink {
        state,
        difference,
        explanation,
    };
    let first_link = link(
        processor_stage.state,
        zero.clone(),
        if !trail.invoices.is_empty() {
            "The customer paid these invoices.".into()
        } else if breakdown {
            "Fees, refunds and adjustments come out here.".into()
        } else {
            "The activity between sale and payout is not imported.".into()
        },
    );
    let second_gap = match (net, trail.payouts.is_empty()) {
        (Some(n), false) => payout_total.saturating_sub(n),
        _ => 0,
    };
    let second_link = link(
        payout_stage.state,
        money(second_gap),
        if second_gap != 0 {
            format!(
                "The payout differs from its activity by {}.",
                money(second_gap.saturating_abs())
            )
        } else if !trail.invoices.is_empty() {
            "No processor is involved.".into()
        } else if breakdown && !trail.payouts.is_empty() {
            "The activity adds up to the payout.".into()
        } else {
            "No payout to compare.".into()
        },
    );
    let third_gap = if confirmed { difference } else { 0 };
    let third_link = link(
        bank_state,
        money(third_gap),
        match bank_state {
            StageState::Matched if by_kind.is_some() => {
                "No match is needed for this kind of money.".into()
            }
            StageState::Matched => "The bank received exactly this amount.".into(),
            StageState::Partial => {
                format!("The bank amount differs by {}.", money(third_gap.saturating_abs()))
            }
            StageState::Uncertain => "Possible match, not yet confirmed.".into(),
            StageState::InTransit => "On its way to the bank.".into(),
            StageState::Missing if !trail.banks.is_empty() => {
                "Nothing imported explains this deposit.".into()
            }
            StageState::Missing => "This money has not arrived.".into(),
        },
    );

    let date = trail
        .banks
        .first()
        .map(|b| b.date.clone())
        .or_else(|| expected.map(iso))
        .or_else(|| trail.lone_sale.as_ref().map(|s| s.date.clone()))
        .unwrap_or_else(|| iso(as_of));
    let title = if let Some(p) = trail.payouts.first() {
        if trail.payouts.len() == 1 {
            format!("{} payout {}", p.processor, p.external)
        } else {
            format!("{} {} payouts", trail.payouts.len(), p.processor)
        }
    } else if let Some(i) = trail.invoices.first() {
        format!("Payment from {}", i.customer)
    } else if let Some(b) = trail.banks.first() {
        b.description.clone()
    } else {
        "Sale".into()
    };
    let label = if let Some(p) = trail.payouts.first() {
        let noun = if trail.payouts.len() == 1 { "payout" } else { "payouts" };
        format!("{} {noun}", p.processor)
    } else if let Some(i) = trail.invoices.first() {
        format!("{} payment", i.customer)
    } else if trail.banks.is_empty() {
        "Sale".into()
    } else {
        "Bank deposit".into()
    };
    let route_state =
        if bank_state == StageState::Matched && processor_stage.state == StageState::Partial {
            StageState::Partial
        } else {
            bank_state
        };

    // Timeline.
    let mut timeline: Vec<TimelineEvent> = Vec::new();
    let event = |date: &str, label: String, amount: Option<i64>, record, ids: &[i64], state| {
        TimelineEvent {
            date: date.to_string(),
            at: None,
            label,
            amount: amount.map(money),
            r#ref: record,
            sources: sources(ids),
            state,
        }
    };
    let mut days: BTreeMap<&str, (usize, i64, Vec<i64>)> = BTreeMap::new();
    for s in &charged {
        let day = days.entry(s.date.as_str()).or_default();
        day.0 += 1;
        day.1 = add(day.1, s.total)?;
        day.2.push(s.source);
    }
    for (day, (n, amount, ids)) in &days {
        let label = if *n == 1 { "1 sale".to_string() } else { format!("{n} sales") };
        timeline.push(event(day, label, Some(*amount), None, ids, StageState::Matched));
    }
    for e in trail
        .entries
        .iter()
        .filter(|e| matches!(e.kind.as_str(), "refund" | "dispute" | "fee" | "adjustment"))
    {
        let label = match e.kind.as_str() {
            "refund" => "Refund",
            "dispute" => "Dispute",
            "fee" => "Fee",
            _ => "Adjustment",
        };
        let record = Some(RecordRef { kind: RefKind::BalanceEntry, id: e.id });
        timeline.push(event(
            &e.date,
            label.into(),
            Some(e.net),
            record,
            &[e.source],
            StageState::Matched,
        ));
    }
    for i in &trail.invoices {
        let record = Some(RecordRef { kind: RefKind::Invoice, id: i.id });
        timeline.push(event(
            &i.issued,
            format!("Invoice {} sent", i.number),
            Some(i.face),
            record,
            &[i.source],
            StageState::Matched,
        ));
    }
    for p in &trail.payouts {
        let record = Some(RecordRef { kind: RefKind::Payout, id: p.id });
        timeline.push(event(
            &p.created,
            format!("{} sent the payout", p.processor),
            Some(p.amount),
            record,
            &[p.source],
            StageState::Matched,
        ));
        if trail.banks.is_empty() {
            timeline.push(event(
                &iso(p.expected),
                "Expected at the bank".into(),
                Some(p.amount),
                record,
                &[],
                bank_state,
            ));
        }
    }
    for b in &trail.banks {
        let record = Some(RecordRef { kind: RefKind::BankTransaction, id: b.id });
        timeline.push(event(
            &b.date,
            "Arrived at the bank".into(),
            Some(b.amount),
            record,
            &[b.source],
            bank_state,
        ));
    }
    timeline.sort_by(|a, b| a.date.cmp(&b.date));

    // Other suggestions and the history of decisions.
    let mut others: Vec<Group> = Vec::new();
    let mut decision_groups: BTreeSet<i64> = trail.groups.iter().map(|g| g.id).collect();
    let anchors: Vec<(&str, i64)> = trail
        .banks
        .iter()
        .map(|b| ("bank_transaction", b.id))
        .chain(trail.payouts.iter().map(|p| ("payout", p.id)))
        .collect();
    for (kind, id) in anchors {
        for g in groups_of(conn, business_id, kind, id)? {
            if g.status == "proposed"
                && !trail.groups.iter().any(|x| x.id == g.id)
                && !others.iter().any(|x| x.id == g.id)
            {
                others.push(g);
            }
        }
        let ids: Vec<i64> = conn
            .prepare_cached("SELECT match_group_id FROM match_members WHERE record_kind = ?1 AND record_id = ?2 ORDER BY match_group_id")?
            .query_map(params![kind, id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        decision_groups.extend(ids);
    }
    others.sort_by_key(|g| (g.rank, g.id));
    let alternatives = others
        .iter()
        .take(5)
        .map(|g| candidate(conn, business_id, g, &currency))
        .collect::<ApiResult<Vec<_>>>()?;
    let mut decisions: Vec<Decision> = Vec::new();
    let mut find = conn.prepare_cached(
        "SELECT id FROM approval_decisions WHERE business_id = ?1 AND subject_kind = 'match_group'
             AND subject_id = ?2 ORDER BY id",
    )?;
    for id in decision_groups {
        let ids: Vec<i64> =
            find.query_map([business_id, id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for id in ids {
            decisions.push(super::decide::decision(conn, business_id, id)?);
        }
    }
    decisions.sort_by_key(|d| d.id);

    let anchor_ref = if let Some(p) = trail.payouts.first().filter(|_| trail.payouts.len() == 1) {
        RecordRef { kind: RefKind::Payout, id: p.id }
    } else if let Some(b) = trail.banks.first() {
        RecordRef { kind: RefKind::BankTransaction, id: b.id }
    } else {
        subject
    };
    let unexplained = gap;
    // A route has only the stages that exist for it. A customer who pays by transfer goes
    // from invoice to bank, and money explained by what it is has nothing before the bank.
    let invoiced = !trail.invoices.is_empty() && trail.payouts.is_empty();
    let bank_only = by_kind.is_some()
        && !trail.banks.is_empty()
        && trail.payouts.is_empty()
        && trail.entries.is_empty()
        && trail.invoices.is_empty()
        && trail.others.is_empty();
    let (stages, links) = if invoiced {
        let explanation = match bank_state {
            StageState::Matched => "The customer paid this into your bank.".into(),
            StageState::Partial => format!(
                "The bank amount differs from the invoices by {}.",
                money(third_gap.saturating_abs())
            ),
            StageState::Uncertain => "Possible match, not yet confirmed.".into(),
            _ => "No bank transfer pays this yet.".into(),
        };
        let invoice = RouteStage { state: StageState::Matched, ..sale_stage };
        (vec![invoice, bank_stage], vec![link(bank_state, money(third_gap), explanation)])
    } else if bank_only {
        (vec![bank_stage], Vec::new())
    } else {
        (
            vec![sale_stage, processor_stage, payout_stage, bank_stage],
            vec![first_link, second_link, third_link],
        )
    };
    let route = Route {
        r#ref: anchor_ref,
        title,
        label,
        amount: money(target),
        date,
        state: route_state,
        stages,
        links,
    };
    Ok(Built {
        processor_label,
        detail: RouteDetail {
            r#ref: subject,
            route,
            bank_amount: bank_amount.map(money),
            lines: arithmetic,
            explained: money(target - unexplained),
            unexplained: money(unexplained),
            timeline,
            missing_links: missing,
            status,
            match_group_id: selected.map(|g| g.id),
            confidence_ppm: selected.map(|g| g.confidence),
            reasons: selected.map(|g| g.reasons.clone()).unwrap_or_default(),
            alternatives,
            decisions,
        },
    })
}

fn candidate(
    conn: &Connection,
    business_id: i64,
    g: &Group,
    currency: &str,
) -> ApiResult<MatchCandidate> {
    let mut members = Vec::new();
    for m in store::members_of(conn, g.id)?.into_iter().take(100) {
        let kind: RefKind = serde_json::from_value(serde_json::Value::String(m.kind.into()))?;
        let record = RecordRef { kind, id: m.id };
        let row = super::figures::evidence(conn, business_id, record)?;
        members.push(MatchMember {
            r#ref: record,
            role: match m.role {
                "target" => MemberRole::Target,
                "source" => MemberRole::Source,
                _ => MemberRole::Component,
            },
            amount: Money::new(m.amount, currency),
            // A payout is named by its processor; the date stands beside it.
            label: match row.description.split_once(" payout ") {
                Some((processor, _)) if record.kind == RefKind::Payout => {
                    format!("{processor} payout")
                }
                _ => row.description,
            },
            date: row.date,
            sources: row.sources,
        });
    }
    Ok(MatchCandidate {
        match_group_id: g.id,
        rank: g.rank,
        confidence_ppm: g.confidence,
        status: g.match_status(),
        members,
        difference: Money::new(g.difference, currency),
        reasons: g.reasons.clone(),
    })
}

/// The invoices on one route, each at the part this money paid.
pub fn invoice_rows(conn: &Connection, req: &RowsQueryReq) -> ApiResult<RowPage> {
    let RowSet::RouteInvoices { anchor } = &req.query else {
        return Err(ApiError::invalid("that row set does not belong to a money route"));
    };
    let biz = Biz::load(conn, req.business_id)?;
    let lines = resolve(conn, req.business_id, *anchor)?
        .invoices
        .iter()
        .map(|i| {
            let mut line = crate::transactions::Line::new(
                RefKind::Invoice,
                i.id,
                format!("Invoice {}", i.number),
                i.applied,
            );
            line.date = Some(i.issued.clone());
            line.counterparty = Some(i.customer.clone());
            line.source_row_id = Some(i.source);
            line.basis =
                (i.applied < i.face).then(|| format!("Part payment of {}", biz.money(i.face)));
            line
        })
        .collect();
    crate::transactions::page_lines(conn, &biz, "Invoices paid", None, lines, req)
}

/// Op `route_get`. Full trail for one payout, deposit, sale or match group.
pub fn route_get(ctx: &Ctx, req: RouteGetReq) -> ApiResult<RouteDetail> {
    ctx.db.read(|c| Ok(build(c, req.business_id, req.r#ref)?.detail))
}

/// One row per payout and per deposit that no payout covers. `?2` is the date before which an
/// unpaid payout is missing.
const ROUTES: &str = "
WITH routes AS (
    SELECT 'payout' AS kind, p.id, COALESCE(p.arrival_on, p.created_on) AS day,
           p.processor_id, c.name || ' payout ' || p.external_id AS title,
           CASE
             WHEN EXISTS (SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                    WHERE m.record_kind = 'payout' AND m.record_id = p.id
                      AND g.status IN ('auto_confirmed','approved') AND g.difference_minor = 0) THEN 'matched'
             WHEN EXISTS (SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                    WHERE m.record_kind = 'payout' AND m.record_id = p.id
                      AND g.status IN ('auto_confirmed','approved')) THEN 'partial'
             WHEN EXISTS (SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                    WHERE m.record_kind = 'payout' AND m.record_id = p.id
                      AND g.status = 'proposed') THEN 'uncertain'
             WHEN COALESCE(p.arrival_on, p.created_on) < ?2 THEN 'missing'
             ELSE 'in_transit' END AS state
      FROM payouts p JOIN processors c ON c.id = p.processor_id
     WHERE p.business_id = ?1 AND p.status NOT IN ('failed','canceled')
    UNION ALL
    SELECT 'bank_transaction', t.id, t.posted_on, NULL, t.description_raw,
           CASE t.state
             WHEN 'suggested' THEN 'uncertain'
             WHEN 'unexplained' THEN 'missing'
             ELSE CASE WHEN t.difference_minor = 0 THEN 'matched' ELSE 'partial' END END
      FROM v_deposit_status t
     WHERE t.business_id = ?1
       AND NOT EXISTS (SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
            WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
              AND g.status IN ('proposed','auto_confirmed','approved')
              AND EXISTS (SELECT 1 FROM match_members p
                    WHERE p.match_group_id = g.id AND p.record_kind = 'payout'))
)";

const FILTER: &str = "(?3 IS NULL OR processor_id = ?3) AND (?4 IS NULL OR day BETWEEN ?4 AND ?5)
    AND (?6 IS NULL OR instr(lower(title), lower(?6)) > 0)";

fn list(conn: &Connection, req: &RoutesListReq) -> ApiResult<RouteList> {
    let business_id = req.business_id;
    let as_of = business::as_of(conn, business_id)?;
    let currency = business::get(conn, business_id)?.currency;
    let through: Option<String> = conn.query_row(
        "SELECT MAX(posted_on) FROM bank_transactions WHERE business_id = ?1",
        [business_id],
        |r| r.get(0),
    )?;
    let checked = through.as_deref().map(parse_iso).transpose()?.map_or(as_of, |d| d.min(as_of));
    let cutoff = iso(late_cutoff(checked, 3));
    let period = req.period.as_ref().map(|p| resolve_period(Some(p), as_of)).transpose()?;
    let (from, to) = (period.as_ref().map(|p| p.start.clone()), period.map(|p| p.end));
    let state = req.state.map(|s| crate::exceptions::wire(&s));
    let search = req.search.as_deref().map(str::trim).filter(|s| !s.is_empty());

    let mut counts = Vec::new();
    let mut total_count = 0;
    let mut stmt = conn.prepare(&format!(
        "{ROUTES} SELECT state, count(*) FROM routes WHERE {FILTER} GROUP BY state ORDER BY state"
    ))?;
    let rows = stmt
        .query_map(params![business_id, cutoff, req.processor_id, from, to, search], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?;
    for row in rows {
        let (name, count) = row?;
        if state.as_ref().is_none_or(|s| *s == name) {
            total_count += count;
        }
        let state = serde_json::from_value(serde_json::Value::String(name))?;
        counts.push(StateCount { state, count });
    }

    let after: Option<(String, String, i64)> = decode_cursor(req.page.as_ref())?;
    let limit = page_limit(req.page.as_ref());
    let after = after.unzip3();
    let mut keys: Vec<(String, String, i64)> = conn
        .prepare(&format!(
            "{ROUTES} SELECT day, kind, id FROM routes WHERE {FILTER}
               AND (?7 IS NULL OR state = ?7)
               AND (?8 IS NULL OR (day, kind, id) < (?8, ?9, ?10))
             ORDER BY day DESC, kind DESC, id DESC LIMIT ?11"
        ))?
        .query_map(
            params![
                business_id,
                cutoff,
                req.processor_id,
                from,
                to,
                search,
                state,
                after.0,
                after.1,
                after.2,
                limit as i64 + 1
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?
        .collect::<Result<_, _>>()?;
    let more = keys.len() > limit;
    keys.truncate(limit);
    let next_cursor = keys.last().filter(|_| more).map(encode_cursor);
    let mut out = Vec::with_capacity(keys.len());
    for (_, kind, id) in keys {
        let kind = if kind == "payout" { RefKind::Payout } else { RefKind::BankTransaction };
        let built = build(conn, business_id, RecordRef { kind, id })?;
        let difference = built.detail.unexplained.clone();
        out.push(RouteSummary {
            route: built.detail.route,
            processor_label: built.processor_label,
            difference: if built.detail.bank_amount.is_some() {
                difference
            } else {
                Money::zero(currency.clone())
            },
            confidence_ppm: built.detail.confidence_ppm,
        });
    }
    let deposits = match &req.period {
        Some(p) => Some(resolve_period(Some(p), as_of)?),
        None => None,
    };
    let deposit_status = super::status::status(conn, business_id, deposits.as_ref())?;
    Ok(RouteList { rows: out, counts, total_count, next_cursor, deposit_status })
}

trait Unzip3 {
    fn unzip3(self) -> (Option<String>, Option<String>, Option<i64>);
}

impl Unzip3 for Option<(String, String, i64)> {
    fn unzip3(self) -> (Option<String>, Option<String>, Option<i64>) {
        match self {
            Some((a, b, c)) => (Some(a), Some(b), Some(c)),
            None => (None, None, None),
        }
    }
}

/// Op `routes_list`. Money-in routes, newest first.
pub fn routes_list(ctx: &Ctx, req: RoutesListReq) -> ApiResult<RouteList> {
    ctx.db.read(|c| list(c, &req))
}

/// The routes the home screen shows, in the order the headline speaks of them: payouts that
/// are missing, deposits nothing explains yet, payouts that are late, the next ones expected,
/// then the newest finished ones.
pub fn home(conn: &Connection, business_id: i64, limit: usize) -> ApiResult<Vec<Route>> {
    let as_of = business::as_of(conn, business_id)?;
    let (first, through): (Option<String>, Option<String>) = conn.query_row(
        "SELECT MIN(posted_on), MAX(posted_on) FROM bank_transactions WHERE business_id = ?1",
        [business_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let checked = through.as_deref().map(parse_iso).transpose()?.map_or(as_of, |d| d.min(as_of));
    let recent = iso(crate::dates::add_days(as_of, -89)?);
    let keys: Vec<(String, i64)> = conn
        .prepare(&format!(
            "{ROUTES}, ranked AS (
                SELECT kind, id, day, CASE
                    WHEN state = 'missing' AND kind = 'payout' AND day >= ?3 THEN 0
                    WHEN state IN ('uncertain','partial','missing') AND kind = 'bank_transaction'
                         AND day >= ?4 THEN 1
                    WHEN state IN ('uncertain','partial') AND day >= ?4 THEN 1
                    WHEN state = 'in_transit' AND day < ?5 THEN 2
                    WHEN state = 'in_transit' THEN 3
                    ELSE 4 END AS urgency
                  FROM routes)
             SELECT kind, id FROM ranked
             ORDER BY urgency, CASE WHEN urgency IN (2, 3) THEN day END, day DESC, id DESC
             LIMIT ?6"
        ))?
        .query_map(
            params![
                business_id,
                iso(late_cutoff(checked, 3)),
                first.unwrap_or_default(),
                recent,
                iso(checked),
                limit as i64
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
        .collect::<Result<_, _>>()?;
    keys.into_iter()
        .map(|(kind, id)| {
            let kind = if kind == "payout" { RefKind::Payout } else { RefKind::BankTransaction };
            Ok(build(conn, business_id, RecordRef { kind, id })?.detail.route)
        })
        .collect()
}

/// The newest routes, for the home screen.
pub fn routes(conn: &Connection, business_id: i64, limit: u32) -> ApiResult<Vec<RouteSummary>> {
    let req = RoutesListReq {
        business_id,
        state: None,
        processor_id: None,
        period: None,
        search: None,
        page: Some(PageReq { cursor: None, limit: Some(limit) }),
    };
    Ok(list(conn, &req)?.rows)
}
