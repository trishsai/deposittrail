//! Processor-fee X-ray.
//!
//! The effective rate is all processing fees charged in a period divided by the gross card
//! volume of processor `charge` entries dated in it. A processor with no fee records for the
//! period (a statement not issued yet) is left out of both sides, never counted as free.

use std::collections::{BTreeMap, BTreeSet};

use jiff::ToSpan;
use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::{Value, json};

use crate::api::types::{
    Avail, BusinessIdReq, Certainty, CompareLine, Contract, ContractComparison, ContractGetReq,
    ContractPdfReq, ContractSetReq, Drill, EffectiveFee, ExpectedRate, ExportFormat, ExportResult,
    FeeComponent, FeeExportReq, FeeHistoryMonth, FeeHistoryReq, FeeIncrease, FeeKind,
    FeeKindAmount, FeeLineItemsReq, FeePoint, FeesOverview, FeesReq, IdReq, NewFeeName, Offer,
    OfferComparison, OfferEstimate, OfferLine, OfferSaveReq, OffersCompareReq, Ok, PdfField,
    PdfFieldsReq, Period, PeriodSelector, ProcessorFeeSummary, ProcessorInfo, RecordRef, RefKind,
    RowPage, RowSet, RowsQueryReq, TransactionMix,
};
use crate::context::Ctx;
use crate::dates::{counted, iso, month_bounds, parse_iso, span, spoken_iso};
use crate::error::{ApiError, ApiResult};
use crate::shared::{resolve_period, source_refs};
use crate::support::{self, Biz, Finding, Row, custom, pct};

const DEFINITION: &str = "Effective rate = all processing fees charged in the period \
(percentage, fixed, monthly, dispute, instant payout, adjustments and other, less fees \
returned) divided by card volume: the gross of card charges dated in the period, before \
refunds, including tax and tips. Cash, check and bank-transfer sales are not card volume. \
Disputed amounts are not fees.";

const ROWS_DEFINITION: &str =
    "Every fee the processors charged in this period, less any fee they returned.";

const KINDS: [(FeeKind, &str, &str); 9] = [
    (FeeKind::TransactionPercent, "transaction_percent", "Percentage fees"),
    (FeeKind::TransactionFixed, "transaction_fixed", "Fixed per-transaction fees"),
    (FeeKind::Transaction, "transaction", "Transaction fees"),
    (FeeKind::Monthly, "monthly", "Monthly fees"),
    (FeeKind::Dispute, "dispute", "Dispute fees"),
    (FeeKind::Adjustment, "adjustment", "Adjustments"),
    (FeeKind::InstantPayout, "instant_payout", "Instant payout fees"),
    (FeeKind::RefundFeeReturned, "refund_fee_returned", "Fees returned on refunds"),
    (FeeKind::Other, "other", "Other fees"),
];

fn parse_kind(s: &str) -> FeeKind {
    KINDS.iter().find(|(_, k, _)| *k == s).map_or(FeeKind::Other, |(k, _, _)| *k)
}

fn kind_name(k: FeeKind) -> &'static str {
    KINDS.iter().find(|(x, _, _)| *x == k).map_or("other", |(_, s, _)| *s)
}

fn kind_label(k: FeeKind) -> &'static str {
    KINDS.iter().find(|(x, _, _)| *x == k).map_or("Other fees", |(_, _, l)| *l)
}

fn is_transaction(k: FeeKind) -> bool {
    matches!(k, FeeKind::Transaction | FeeKind::TransactionPercent | FeeKind::TransactionFixed)
}

#[derive(Debug, Clone)]
struct Fee {
    id: i64,
    processor: i64,
    kind: FeeKind,
    name: String,
    amount: i64,
    on: String,
    source_row_id: i64,
}

#[derive(Debug, Clone)]
struct Charge {
    id: i64,
    processor: i64,
    gross: i64,
    on: String,
    description: String,
    source_row_id: i64,
}

/// Everything about fees for one business (optionally one processor), loaded once.
struct Ledger {
    processors: BTreeMap<i64, ProcessorInfo>,
    fees: Vec<Fee>,
    charges: Vec<Charge>,
}

fn within(date: &str, p: &Period) -> bool {
    date >= p.start.as_str() && date <= p.end.as_str()
}

impl Ledger {
    fn load(conn: &Connection, biz: &Biz, processor: Option<i64>) -> ApiResult<Self> {
        Self::load_between(conn, biz, processor, "", "9999-12-31")
    }

    /// Only the fees and charges dated in `from..=to`.
    fn load_between(
        conn: &Connection,
        biz: &Biz,
        processor: Option<i64>,
        from: &str,
        to: &str,
    ) -> ApiResult<Self> {
        let processors: BTreeMap<i64, ProcessorInfo> = conn
            .prepare("SELECT id, key, name FROM processors WHERE business_id = ?1 ORDER BY id")?
            .query_map([biz.id], |r| {
                Ok((r.get(0)?, ProcessorInfo { id: r.get(0)?, key: r.get(1)?, name: r.get(2)? }))
            })?
            .collect::<Result<_, _>>()?;
        if let Some(id) = processor
            && !processors.contains_key(&id)
        {
            return Err(ApiError::not_found("that processor"));
        }
        let fees = conn
            .prepare(
                "SELECT id, processor_id, fee_kind, original_name, amount_minor, charged_on,
                        source_row_id
                 FROM processor_fees WHERE business_id = ?1 AND currency = ?2
                   AND (?3 IS NULL OR processor_id = ?3)
                   AND charged_on BETWEEN ?4 AND ?5 ORDER BY charged_on, id",
            )?
            .query_map(params![biz.id, biz.currency, processor, from, to], |r| {
                Ok(Fee {
                    id: r.get(0)?,
                    processor: r.get(1)?,
                    kind: parse_kind(&r.get::<_, String>(2)?),
                    name: r.get(3)?,
                    amount: r.get(4)?,
                    on: r.get(5)?,
                    source_row_id: r.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let charges = conn
            .prepare(
                "SELECT id, processor_id, gross_minor, occurred_date,
                        COALESCE(description, 'Card charge ' || external_id), source_row_id
                 FROM processor_balance_entries
                 WHERE business_id = ?1 AND entry_type = 'charge' AND currency = ?2
                   AND (?3 IS NULL OR processor_id = ?3)
                   AND occurred_date BETWEEN ?4 AND ?5 ORDER BY occurred_date, id",
            )?
            .query_map(params![biz.id, biz.currency, processor, from, to], |r| {
                Ok(Charge {
                    id: r.get(0)?,
                    processor: r.get(1)?,
                    gross: r.get(2)?,
                    on: r.get(3)?,
                    description: r.get(4)?,
                    source_row_id: r.get(5)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(Self { processors, fees, charges })
    }

    fn fees_in<'a>(&'a self, p: &'a Period) -> impl Iterator<Item = &'a Fee> {
        self.fees.iter().filter(move |f| within(&f.on, p))
    }

    /// Processors that have at least one fee record in the period.
    fn billed(&self, p: &Period) -> BTreeSet<i64> {
        self.fees_in(p).map(|f| f.processor).collect()
    }

    /// The charges that count as card volume for the period.
    fn volume_in(&self, p: &Period) -> Vec<&Charge> {
        let billed = self.billed(p);
        self.charges.iter().filter(|c| within(&c.on, p) && billed.contains(&c.processor)).collect()
    }

    /// Processors with card charges but no fee records, which are left out.
    fn unbilled(&self, p: &Period) -> Vec<String> {
        let billed = self.billed(p);
        let ids: BTreeSet<i64> = self
            .charges
            .iter()
            .filter(|c| within(&c.on, p) && !billed.contains(&c.processor))
            .map(|c| c.processor)
            .collect();
        ids.iter().filter_map(|id| self.processors.get(id).map(|p| p.name.clone())).collect()
    }

    /// (fees, card volume, rate).
    fn totals(&self, p: &Period, processor: Option<i64>) -> (i64, i64, Option<i64>) {
        let keep = |id: i64| processor.is_none_or(|x| x == id);
        let fees = self
            .fees_in(p)
            .filter(|f| keep(f.processor))
            .fold(0_i64, |a, f| a.saturating_add(f.amount));
        let volume = self
            .volume_in(p)
            .iter()
            .filter(|c| keep(c.processor))
            .fold(0_i64, |a, c| a.saturating_add(c.gross));
        (fees, volume, support::ppm(fees, volume))
    }
}

fn definition_for(ledger: &Ledger, period: &Period) -> String {
    let left_out = ledger.unbilled(period);
    if left_out.is_empty() {
        DEFINITION.into()
    } else {
        format!(
            "{DEFINITION} Left out because no fees are imported for this period: {}.",
            left_out.join(", ")
        )
    }
}

fn fees_drill(biz: &Biz, processor: Option<i64>, p: &Period) -> Drill {
    Drill::rows(
        biz.id,
        RowSet::Fees {
            processor_id: processor,
            period: custom(&p.start, &p.end),
            fee_name: None,
            fee_kind: None,
        },
    )
}

/// Calendar months ending with the month containing `end`, oldest first.
fn months_back(end: Date, count: i32) -> ApiResult<Vec<Period>> {
    let mut out = Vec::new();
    for back in (0..count).rev() {
        let first = end
            .first_of_month()
            .checked_sub(back.months())
            .map_err(|_| ApiError::invalid("date is out of range"))?;
        let (start, last) = month_bounds(first);
        out.push(Period {
            start: iso(start),
            end: iso(last),
            label: first.strftime("%b %Y").to_string(),
        });
    }
    Ok(out)
}

/// The series and increases are anchored on the selected period, but never beyond today.
fn anchor(biz: &Biz, period: &Period) -> ApiResult<Date> {
    Ok(support::date_of(&period.end)?.min(biz.as_of))
}

fn no_data() -> (String, Vec<String>) {
    (
        "No processor fees or card charges have been imported.".into(),
        vec!["A Square or Stripe export, or a processor statement".into()],
    )
}

fn build_overview(
    conn: &Connection,
    business_id: i64,
    processor_id: Option<i64>,
    selector: Option<&PeriodSelector>,
) -> ApiResult<Avail<FeesOverview>> {
    let biz = Biz::load(conn, business_id)?;
    let ledger = Ledger::load(conn, &biz, processor_id)?;
    if ledger.fees.is_empty() {
        let (reason, needs) = no_data();
        return Ok(Avail::NotAvailable { reason, needs });
    }
    let period = resolve_period(selector, biz.as_of)?;
    let previous = support::previous_period(support::kind_of(selector), &period)?;
    let (total, volume, rate) = ledger.totals(&period, None);
    let before = previous.as_ref().map(|p| ledger.totals(p, None));

    let today = iso(biz.as_of);
    let series = months_back(anchor(&biz, &period)?, 12)?
        .into_iter()
        .filter(|m| ledger.fees_in(m).next().is_some())
        .map(|m| {
            let (fees, volume, rate_ppm) = ledger.totals(&m, None);
            FeePoint {
                fees: biz.money(fees),
                volume: biz.money(volume),
                rate_ppm,
                drill: fees_drill(&biz, processor_id, &m),
                is_current: within(&today, &m),
                label: m.label,
                start: m.start,
                end: m.end,
            }
        })
        .collect();

    let by_processor = ledger
        .billed(&period)
        .into_iter()
        .filter_map(|id| ledger.processors.get(&id).cloned())
        .map(|processor| {
            let id = processor.id;
            let (fees, volume, rate_ppm) = ledger.totals(&period, Some(id));
            ProcessorFeeSummary {
                drill: fees_drill(&biz, Some(id), &period),
                previous_rate_ppm: previous.as_ref().and_then(|p| ledger.totals(p, Some(id)).2),
                processor,
                fees: biz.money(fees),
                volume: biz.money(volume),
                rate_ppm,
            }
        })
        .collect();

    let new_fee_count = i64::try_from(first_seen(&biz, &ledger, &period).len()).unwrap_or(i64::MAX);
    Ok(Avail::Ok {
        data: FeesOverview {
            definition: definition_for(&ledger, &period),
            total_fees: biz.money(total),
            card_volume: biz.money(volume),
            rate_ppm: rate,
            previous_rate_ppm: before.and_then(|b| b.2),
            previous_total: previous
                .as_ref()
                .filter(|p| ledger.fees_in(p).next().is_some())
                .and(before)
                .map(|b| biz.money(b.0)),
            series,
            by_processor,
            new_fee_count,
            fees_drill: fees_drill(&biz, processor_id, &period),
            volume_drill: Drill::rows(
                biz.id,
                RowSet::CardVolume { processor_id, period: custom(&period.start, &period.end) },
            ),
            period: support::labelled(&biz, period, previous.as_ref())?,
        },
    })
}

/// The home screen's fee rate: this month and the one before, without the history, the
/// breakdown or the drill rows of the full overview.
pub fn headline_rate(conn: &Connection, business_id: i64) -> ApiResult<Avail<EffectiveFee>> {
    let biz = Biz::load(conn, business_id)?;
    let any: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM processor_fees WHERE business_id = ?1 AND currency = ?2)",
        params![biz.id, biz.currency],
        |r| r.get(0),
    )?;
    if !any {
        let (reason, needs) = no_data();
        return Ok(Avail::NotAvailable { reason, needs });
    }
    let period = resolve_period(None, biz.as_of)?;
    let previous = support::previous_period(support::kind_of(None), &period)?;
    let from = previous.as_ref().map_or(period.start.as_str(), |p| p.start.as_str());
    let ledger = Ledger::load_between(conn, &biz, None, from, &period.end)?;
    let Some(rate_ppm) = ledger.totals(&period, None).2 else {
        return Ok(Avail::NotAvailable {
            reason: "No card volume in this period".into(),
            needs: vec!["Processor exports".into()],
        });
    };
    Ok(Avail::Ok {
        data: EffectiveFee {
            rate_ppm,
            previous_rate_ppm: previous.as_ref().and_then(|p| ledger.totals(p, None).2),
            definition: definition_for(&ledger, &period),
            drill: fees_drill(&biz, None, &period),
            period: support::labelled(&biz, period, previous.as_ref())?,
        },
    })
}

/// Op `fees_overview`. Effective rate, totals, history and per-processor summary.
pub fn overview(ctx: &Ctx, req: FeesReq) -> ApiResult<Avail<FeesOverview>> {
    ctx.db.read(|c| build_overview(c, req.business_id, req.processor_id, req.period.as_ref()))
}

fn build_components(
    conn: &Connection,
    business_id: i64,
    processor_id: Option<i64>,
    selector: Option<&PeriodSelector>,
) -> ApiResult<Vec<FeeComponent>> {
    let biz = Biz::load(conn, business_id)?;
    let ledger = Ledger::load(conn, &biz, processor_id)?;
    let period = resolve_period(selector, biz.as_of)?;
    let previous = support::previous_period(support::kind_of(selector), &period)?;
    let (total, volume, _) = ledger.totals(&period, None);
    let mut out = Vec::new();
    for (kind, _, label) in KINDS {
        let mine: Vec<&Fee> = ledger.fees_in(&period).filter(|f| f.kind == kind).collect();
        if mine.is_empty() {
            continue;
        }
        let amount = mine.iter().fold(0_i64, |a, f| a.saturating_add(f.amount));
        let names: BTreeSet<String> = mine.iter().map(|f| f.name.clone()).collect();
        out.push(FeeComponent {
            kind,
            label: label.into(),
            amount: biz.money(amount),
            share_ppm: support::ppm(amount, total).unwrap_or(0),
            rate_ppm: support::ppm(amount, volume),
            count: i64::try_from(mine.len()).unwrap_or(i64::MAX),
            previous: previous.as_ref().map(|p| {
                biz.money(
                    ledger
                        .fees_in(p)
                        .filter(|f| f.kind == kind)
                        .fold(0_i64, |a, f| a.saturating_add(f.amount)),
                )
            }),
            original_names: names.into_iter().collect(),
            drill: Drill::rows(
                biz.id,
                RowSet::Fees {
                    processor_id,
                    period: custom(&period.start, &period.end),
                    fee_name: None,
                    fee_kind: Some(kind),
                },
            ),
        });
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.amount.minor));
    Ok(out)
}

/// Op `fees_components`. Fees broken down by kind.
pub fn components(ctx: &Ctx, req: FeesReq) -> ApiResult<Vec<FeeComponent>> {
    ctx.db.read(|c| build_components(c, req.business_id, req.processor_id, req.period.as_ref()))
}

/// Op `fees_history`. Every month's fees split by kind, in one call. A month with no fee
/// records is left out: it is missing, not free.
pub fn history(ctx: &Ctx, req: FeeHistoryReq) -> ApiResult<Vec<FeeHistoryMonth>> {
    let months = i32::try_from(req.months.unwrap_or(12).clamp(1, 36)).unwrap_or(12);
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let ledger = Ledger::load(c, &biz, req.processor_id)?;
        let today = iso(biz.as_of);
        let mut out = Vec::new();
        for month in months_back(biz.as_of, months)? {
            if ledger.fees_in(&month).next().is_none() {
                continue;
            }
            let (fees, volume, rate_ppm) = ledger.totals(&month, None);
            let kinds = KINDS
                .iter()
                .filter_map(|&(kind, _, label)| {
                    let mine: Vec<i64> = ledger
                        .fees_in(&month)
                        .filter(|f| f.kind == kind)
                        .map(|f| f.amount)
                        .collect();
                    (!mine.is_empty()).then(|| FeeKindAmount {
                        kind,
                        label: label.into(),
                        amount: biz.money(mine.iter().fold(0_i64, |a, b| a.saturating_add(*b))),
                        drill: Drill::rows(
                            biz.id,
                            RowSet::Fees {
                                processor_id: req.processor_id,
                                period: custom(&month.start, &month.end),
                                fee_name: None,
                                fee_kind: Some(kind),
                            },
                        ),
                    })
                })
                .collect();
            out.push(FeeHistoryMonth {
                is_current: within(&today, &month),
                fees: biz.money(fees),
                volume: biz.money(volume),
                rate_ppm,
                drill: fees_drill(&biz, req.processor_id, &month),
                kinds,
                month,
            });
        }
        Ok(out)
    })
}

fn fee_row(ledger: &Ledger, f: &Fee) -> Row {
    let mut row =
        Row::new(RefKind::ProcessorFee, f.id, Some(f.on.clone()), f.name.clone(), f.amount)
            .source(f.source_row_id);
    row.counterparty = ledger.processors.get(&f.processor).map(|p| p.name.clone());
    row.basis = Some(kind_label(f.kind).into());
    row
}

fn fee_rows(
    ledger: &Ledger,
    period: &Period,
    name: Option<&str>,
    kind: Option<FeeKind>,
) -> Vec<Row> {
    ledger
        .fees_in(period)
        .filter(|f| name.is_none_or(|n| f.name.trim().eq_ignore_ascii_case(n.trim())))
        .filter(|f| kind.is_none_or(|k| f.kind == k))
        .map(|f| fee_row(ledger, f))
        .collect()
}

/// Op `fees_line_items`. Individual fee rows.
pub fn line_items(ctx: &Ctx, req: FeeLineItemsReq) -> ApiResult<RowPage> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let period = resolve_period(req.period.as_ref(), biz.as_of)?;
        rows(
            c,
            &RowsQueryReq {
                business_id: req.business_id,
                query: RowSet::Fees {
                    processor_id: req.processor_id,
                    period: custom(&period.start, &period.end),
                    fee_name: req.name.clone(),
                    fee_kind: req.fee_kind,
                },
                sort: None,
                search: None,
                page: req.page.clone(),
            },
        )
    })
}

/// Rows for the Fees and CardVolume row sets, called by `transactions::rows_query`.
pub fn rows(conn: &Connection, req: &RowsQueryReq) -> ApiResult<RowPage> {
    let biz = Biz::load(conn, req.business_id)?;
    match &req.query {
        RowSet::Fees { processor_id, period, fee_name, fee_kind } => {
            let ledger = Ledger::load(conn, &biz, *processor_id)?;
            let period = resolve_period(Some(period), biz.as_of)?;
            let rows = fee_rows(&ledger, &period, fee_name.as_deref(), *fee_kind);
            let title = format!("Processor fees, {}", period.label);
            support::page(conn, &biz, req, &title, ROWS_DEFINITION, rows)
        }
        RowSet::CardVolume { processor_id, period } => {
            let ledger = Ledger::load(conn, &biz, *processor_id)?;
            let period = resolve_period(Some(period), biz.as_of)?;
            let rows = ledger
                .volume_in(&period)
                .into_iter()
                .map(|c| {
                    let mut row = Row::new(
                        RefKind::BalanceEntry,
                        c.id,
                        Some(c.on.clone()),
                        c.description.clone(),
                        c.gross,
                    )
                    .source(c.source_row_id);
                    row.counterparty = ledger.processors.get(&c.processor).map(|p| p.name.clone());
                    row
                })
                .collect();
            let title = format!("Card volume, {}", period.label);
            support::page(conn, &biz, req, &title, &definition_for(&ledger, &period), rows)
        }
        _ => Err(ApiError::invalid("that row set does not belong to fees")),
    }
}

struct FirstSeen<'a> {
    processor: i64,
    name: &'a str,
    on: &'a str,
    amount: i64,
    count: i64,
}

/// Fee names whose first appearance falls in the period, for processors that had already
/// been charging fees in an earlier month (otherwise every name would be new).
fn first_seen<'a>(biz: &Biz, ledger: &'a Ledger, period: &Period) -> Vec<FirstSeen<'a>> {
    let today = iso(biz.as_of);
    let mut started: BTreeMap<i64, &str> = BTreeMap::new();
    let mut names: BTreeMap<(i64, String), FirstSeen<'a>> = BTreeMap::new();
    // `fees` is in date order.
    for f in ledger.fees.iter().filter(|f| f.on <= today) {
        started.entry(f.processor).or_insert(&f.on);
        let entry = names.entry((f.processor, f.name.trim().to_lowercase())).or_insert_with(|| {
            FirstSeen { processor: f.processor, name: &f.name, on: &f.on, amount: 0, count: 0 }
        });
        entry.amount = entry.amount.saturating_add(f.amount);
        entry.count += 1;
    }
    names
        .into_values()
        .filter(|n| {
            within(n.on, period)
                && started.get(&n.processor).is_some_and(|s| s.get(..7) < n.on.get(..7))
        })
        .collect()
}

fn build_new_names(
    conn: &Connection,
    business_id: i64,
    processor_id: Option<i64>,
    selector: Option<&PeriodSelector>,
) -> ApiResult<Vec<NewFeeName>> {
    let biz = Biz::load(conn, business_id)?;
    let ledger = Ledger::load(conn, &biz, processor_id)?;
    let period = resolve_period(selector, biz.as_of)?;
    Ok(first_seen(&biz, &ledger, &period)
        .into_iter()
        .filter_map(|n| {
            let processor = ledger.processors.get(&n.processor)?.clone();
            Some(NewFeeName {
                drill: Drill::rows(
                    biz.id,
                    RowSet::Fees {
                        processor_id: Some(processor.id),
                        period: custom(n.on, &iso(biz.as_of)),
                        fee_name: Some(n.name.into()),
                        fee_kind: None,
                    },
                ),
                processor,
                name: n.name.into(),
                first_seen: n.on.into(),
                amount_to_date: biz.money(n.amount),
                occurrences: n.count,
            })
        })
        .collect())
}

/// Op `fees_new_names`. Fee names first seen in the period.
pub fn new_names(ctx: &Ctx, req: FeesReq) -> ApiResult<Vec<NewFeeName>> {
    ctx.db.read(|c| build_new_names(c, req.business_id, req.processor_id, req.period.as_ref()))
}

fn increases_in(biz: &Biz, ledger: &Ledger, period: &Period) -> ApiResult<Vec<FeeIncrease>> {
    let end = anchor(biz, period)?;
    // Statements arrive after the month they cover, so look back up to two months.
    let earliest = months_back(support::date_of(&period.start)?, 3)?
        .first()
        .map_or_else(|| period.start.clone(), |m| m.start.clone());
    let months = months_back(end, 14)?;
    let mut out = Vec::new();
    for processor in ledger.processors.values() {
        let billed: Vec<&Period> = months
            .iter()
            .filter(|m| ledger.fees_in(m).any(|f| f.processor == processor.id))
            .collect();
        let Some((target, history)) = billed.split_last() else { continue };
        if target.end < earliest {
            continue;
        }
        let history = &history[history.len().saturating_sub(6)..];
        if history.len() < 2 {
            continue;
        }
        let month_of = |m: &Period, name: &str| -> Option<(i64, FeeKind)> {
            ledger.fees_in(m).filter(|f| f.processor == processor.id && f.name == name).fold(
                None,
                |acc: Option<(i64, FeeKind)>, f| {
                    Some((acc.map_or(0, |a| a.0).saturating_add(f.amount), f.kind))
                },
            )
        };
        let names: BTreeSet<&str> = ledger
            .fees_in(target)
            .filter(|f| f.processor == processor.id)
            .map(|f| f.name.as_str())
            .collect();
        for name in names {
            let Some((current, kind)) = month_of(target, name) else { continue };
            if matches!(kind, FeeKind::Dispute | FeeKind::RefundFeeReturned) {
                continue;
            }
            let found = if is_transaction(kind) {
                // Volume changes move the amount, so compare the rate.
                let rate = |m: &Period| {
                    let volume = ledger.totals(m, Some(processor.id)).1;
                    month_of(m, name).and_then(|(a, _)| support::ppm(a, volume))
                };
                let rates: Vec<i64> = history.iter().filter_map(|m| rate(m)).collect();
                let (Some(now), Some(usual)) = (rate(target), support::median(&rates)) else {
                    continue;
                };
                let volume = ledger.totals(target, Some(processor.id)).1;
                let rise = now.saturating_sub(usual);
                (rates.len() >= 2 && rise >= 1500 && rise.saturating_mul(25) >= usual)
                    .then(|| {
                        let at_usual =
                            support::div_round(i128::from(volume) * i128::from(usual), 1_000_000)?;
                        Some((
                            at_usual,
                            support::ppm(rise, usual)?,
                            format!(
                                "{} was {} of card volume in {}, against a median of {} over \
                                 the {} months before. {} of {} would be {}; {} was charged.",
                                name,
                                pct(now),
                                target.label,
                                pct(usual),
                                rates.len(),
                                pct(usual),
                                biz.show(volume),
                                biz.show(at_usual),
                                biz.show(current)
                            ),
                        ))
                    })
                    .flatten()
            } else {
                let amounts: Vec<i64> =
                    history.iter().filter_map(|m| month_of(m, name).map(|v| v.0)).collect();
                let Some(usual) = support::median(&amounts) else { continue };
                let rise = current.saturating_sub(usual);
                (amounts.len() >= 2 && usual > 0 && rise >= 1000 && rise.saturating_mul(4) >= usual)
                    .then(|| {
                        Some((
                            usual,
                            support::ppm(rise, usual)?,
                            format!(
                                "{} was {} in {}, at least 25% and {} above its median of {} \
                                 over the {} months before.",
                                name,
                                biz.show(current),
                                target.label,
                                biz.show(1000),
                                biz.show(usual),
                                amounts.len()
                            ),
                        ))
                    })
                    .flatten()
            };
            let Some((previous, change_ppm, rule)) = found else { continue };
            out.push(FeeIncrease {
                processor: processor.clone(),
                name: name.into(),
                kind,
                previous: biz.money(previous),
                current: biz.money(current),
                change_ppm,
                rule,
                drill: Drill::rows(
                    biz.id,
                    RowSet::Fees {
                        processor_id: Some(processor.id),
                        period: custom(&target.start, &target.end),
                        fee_name: Some(name.into()),
                        fee_kind: None,
                    },
                ),
            });
        }
    }
    Ok(out)
}

/// Op `fees_unusual_increases`. Fees that rose beyond the stated rule.
pub fn unusual_increases(ctx: &Ctx, req: FeesReq) -> ApiResult<Vec<FeeIncrease>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let ledger = Ledger::load(c, &biz, req.processor_id)?;
        let period = resolve_period(req.period.as_ref(), biz.as_of)?;
        increases_in(&biz, &ledger, &period)
    })
}

/// New fee names and unusual increases from the last 90 days.
pub fn findings(conn: &Connection, business_id: i64) -> ApiResult<Vec<Finding>> {
    let biz = Biz::load(conn, business_id)?;
    let ledger = Ledger::load(conn, &biz, None)?;
    let selector = PeriodSelector {
        kind: crate::api::types::PeriodKind::Last90,
        anchor: None,
        start: None,
        end: None,
    };
    let period = resolve_period(Some(&selector), biz.as_of)?;
    let fees_category: Option<i64> = conn
        .query_row(
            "SELECT id FROM categories WHERE business_id = ?1 AND key = 'fees'",
            [biz.id],
            |r| r.get(0),
        )
        .optional()?;
    let finding = |kind, fingerprint, title, summary, processor, impact| Finding {
        kind,
        fingerprint,
        title,
        summary,
        subject_kind: RefKind::Processor,
        subject_id: processor,
        category_id: fees_category,
        cash_impact_minor: Some(impact),
        due_on: None,
    };
    let mut out = Vec::new();
    for n in first_seen(&biz, &ledger, &period) {
        let Some(p) = ledger.processors.get(&n.processor) else { continue };
        out.push(finding(
            "new_fee",
            format!("new_fee:{}:{}", p.id, n.name.trim().to_lowercase()),
            format!("New {} fee: {}", p.name, n.name),
            format!(
                "First charged {}. {} so far across {}.",
                spoken_iso(n.on, biz.as_of),
                biz.show(n.amount),
                counted(n.count, "line", "lines")
            ),
            p.id,
            n.amount,
        ));
    }
    for i in increases_in(&biz, &ledger, &period)? {
        out.push(finding(
            "fee_increase",
            format!("fee_increase:{}:{}:{}", i.processor.id, i.name, i.current.minor),
            format!("{} fee rose: {}", i.processor.name, i.name),
            i.rule.clone(),
            i.processor.id,
            i.current.minor.saturating_sub(i.previous.minor),
        ));
    }
    Ok(out)
}

/// The contract in force on `on`, or the latest one when `on` is `None`.
fn contract_for(
    conn: &Connection,
    biz: &Biz,
    processor: i64,
    on: Option<&str>,
) -> ApiResult<Option<Contract>> {
    let found = conn
        .query_row(
            "SELECT id, label, effective_from, effective_to, source_file_id
             FROM processor_contracts
             WHERE business_id = ?1 AND processor_id = ?2
               AND (?3 IS NULL OR effective_from IS NULL OR effective_from <= ?3)
             ORDER BY effective_from DESC, id DESC LIMIT 1",
            params![biz.id, processor, on],
            |r| {
                Ok(Contract {
                    id: Some(r.get(0)?),
                    processor_id: processor,
                    label: r.get(1)?,
                    effective_from: r.get(2)?,
                    effective_to: r.get(3)?,
                    rates: Vec::new(),
                    source_file_id: r.get(4)?,
                })
            },
        )
        .optional()?;
    let Some(mut contract) = found else { return Ok(None) };
    contract.rates = conn
        .prepare(
            "SELECT fee_kind, rate_ppm, fixed_minor, monthly_minor, channel, notes
             FROM processor_expected_rates WHERE contract_id = ?1 ORDER BY id",
        )?
        .query_map([contract.id], |r| {
            Ok(ExpectedRate {
                fee_kind: parse_kind(&r.get::<_, String>(0)?),
                rate_ppm: r.get(1)?,
                fixed: r.get::<_, Option<i64>>(2)?.map(|v| biz.money(v)),
                monthly: r.get::<_, Option<i64>>(3)?.map(|v| biz.money(v)),
                channel: r.get(4)?,
                notes: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Some(contract))
}

/// Op `fees_contract_get`. Expected rates for a processor.
pub fn contract_get(ctx: &Ctx, req: ContractGetReq) -> ApiResult<Option<Contract>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        support::require(c, "processors", biz.id, req.processor_id)?;
        contract_for(c, &biz, req.processor_id, None)
    })
}

fn check_amount(
    money: Option<&crate::api::types::Money>,
    currency: &str,
) -> ApiResult<Option<i64>> {
    match money {
        None => Ok(None),
        Some(m) if m.currency != currency => {
            Err(ApiError::invalid(format!("amounts must be in {currency}")))
        }
        Some(m) if m.minor < 0 => Err(ApiError::invalid("a fee cannot be negative")),
        Some(m) => Ok(Some(m.minor)),
    }
}

/// Op `fees_contract_set`. Save expected rates.
pub fn contract_set(ctx: &Ctx, req: ContractSetReq) -> ApiResult<Contract> {
    let contract = req.contract;
    let label = contract.label.trim().to_string();
    if label.is_empty() || label.len() > 200 {
        return Err(ApiError::invalid("give the contract a name"));
    }
    let from = contract.effective_from.as_deref().map(support::date_of).transpose()?.map(iso);
    let to = contract.effective_to.as_deref().map(support::date_of).transpose()?.map(iso);
    if let (Some(a), Some(b)) = (&from, &to)
        && a > b
    {
        return Err(ApiError::invalid("the contract ends before it starts"));
    }
    if contract.rates.iter().any(|r| r.rate_ppm.is_some_and(|v| !(0..=1_000_000).contains(&v))) {
        return Err(ApiError::invalid("a percentage must be between 0 and 100"));
    }
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        support::require(tx, "processors", biz.id, contract.processor_id)?;
        if let Some(file) = contract.source_file_id {
            support::require(tx, "source_files", biz.id, file)?;
        }
        let id = match contract.id {
            Some(id) => {
                support::require(tx, "processor_contracts", biz.id, id)?;
                tx.execute(
                    "UPDATE processor_contracts SET processor_id = ?1, label = ?2,
                         effective_from = ?3, effective_to = ?4, source_file_id = ?5
                     WHERE id = ?6",
                    params![contract.processor_id, label, from, to, contract.source_file_id, id],
                )?;
                tx.execute("DELETE FROM processor_expected_rates WHERE contract_id = ?1", [id])?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO processor_contracts (business_id, processor_id, label,
                         effective_from, effective_to, source_file_id, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        biz.id,
                        contract.processor_id,
                        label,
                        from,
                        to,
                        contract.source_file_id,
                        crate::dates::now_utc()
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };
        for r in &contract.rates {
            tx.execute(
                "INSERT INTO processor_expected_rates (business_id, contract_id, fee_kind,
                     rate_ppm, fixed_minor, monthly_minor, channel, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    biz.id,
                    id,
                    kind_name(r.fee_kind),
                    r.rate_ppm,
                    check_amount(r.fixed.as_ref(), &biz.currency)?,
                    check_amount(r.monthly.as_ref(), &biz.currency)?,
                    r.channel,
                    r.notes
                ],
            )?;
        }
        support::audit(
            tx,
            biz.id,
            "fees.contract_set",
            ("processor_contract", id),
            json!({ "processor_id": contract.processor_id }),
        )?;
        contract_for(tx, &biz, contract.processor_id, None)?
            .ok_or_else(|| ApiError::internal("the saved contract could not be read"))
    })
}

/// Card transactions in a period: the sales count when the processor's own entries are
/// daily batches, with a note saying which was used.
fn transaction_count(
    conn: &Connection,
    biz: &Biz,
    processor: i64,
    charges: &[&Charge],
    period: &Period,
) -> ApiResult<(i64, Option<String>)> {
    let entries = i64::try_from(charges.iter().filter(|c| c.processor == processor).count())
        .unwrap_or(i64::MAX);
    let sales: i64 = conn.query_row(
        "SELECT count(*) FROM sales WHERE business_id = ?1 AND processor_id = ?2
           AND tender = 'card' AND status <> 'voided' AND sold_date BETWEEN ?3 AND ?4",
        params![biz.id, processor, period.start, period.end],
        |r| r.get(0),
    )?;
    if sales > entries {
        return Ok((sales, Some(format!("The transaction count ({sales}) comes from sales."))));
    }
    let days: BTreeSet<&str> =
        charges.iter().filter(|c| c.processor == processor).map(|c| c.on.as_str()).collect();
    let batched = entries > 0 && i64::try_from(days.len()).unwrap_or(0) == entries && sales == 0;
    Ok((
        entries,
        batched.then(|| {
            "There is at most one charge entry per day, which may be a daily batch total. The \
             number of card transactions, and so the per-transaction fee, may be understated."
                .into()
        }),
    ))
}

fn records_drill(biz: &Biz, fees: &[&Fee]) -> Drill {
    Drill::rows(
        biz.id,
        RowSet::Records {
            refs: fees
                .iter()
                .map(|f| RecordRef { kind: RefKind::ProcessorFee, id: f.id })
                .collect(),
        },
    )
}

fn build_comparison(
    conn: &Connection,
    business_id: i64,
    processor_id: Option<i64>,
    selector: Option<&PeriodSelector>,
) -> ApiResult<Avail<ContractComparison>> {
    let biz = Biz::load(conn, business_id)?;
    let no_contract = || Avail::NotAvailable {
        reason: "No expected rates have been entered for this processor.".into(),
        needs: vec!["Your processor contract rates".into()],
    };
    let processor_id = match processor_id {
        Some(id) => id,
        None => {
            let ids: Vec<i64> = conn
                .prepare(
                    "SELECT DISTINCT processor_id FROM processor_contracts WHERE business_id = ?1 ORDER BY processor_id",
                )?
                .query_map([biz.id], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            match ids.as_slice() {
                [] => return Ok(no_contract()),
                [only] => *only,
                _ => return Err(ApiError::invalid("choose which processor to compare")),
            }
        }
    };
    let ledger = Ledger::load(conn, &biz, Some(processor_id))?;
    let processor = ledger
        .processors
        .get(&processor_id)
        .cloned()
        .ok_or_else(|| ApiError::not_found("that processor"))?;
    let period = resolve_period(selector, biz.as_of)?;
    let Some(contract) = contract_for(conn, &biz, processor_id, Some(&period.end))? else {
        return Ok(no_contract());
    };
    let fees: Vec<&Fee> = ledger.fees_in(&period).collect();
    if fees.is_empty() {
        return Ok(Avail::NotAvailable {
            reason: format!("No {} fees are imported for {}.", processor.name, period.label),
            needs: vec![format!("The {} statement for {}", processor.name, period.label)],
        });
    }
    let charges = ledger.volume_in(&period);
    let volume = charges.iter().fold(0_i64, |a, c| a.saturating_add(c.gross));
    let percent =
        contract.rates.iter().filter(|r| is_transaction(r.fee_kind)).find_map(|r| r.rate_ppm);
    let fixed = contract
        .rates
        .iter()
        .filter(|r| is_transaction(r.fee_kind))
        .find_map(|r| r.fixed.as_ref().map(|m| m.minor));
    let monthly = contract.rates.iter().find_map(|r| r.monthly.as_ref().map(|m| m.minor));
    let dispute = contract
        .rates
        .iter()
        .filter(|r| r.fee_kind == FeeKind::Dispute)
        .find_map(|r| r.fixed.as_ref().map(|m| m.minor));

    let mut lines = Vec::new();
    let mut notes = Vec::new();
    let mut line = |label: &str, expected: i64, mine: Vec<&Fee>, calculation: String, certainty| {
        let observed = mine.iter().fold(0_i64, |a, f| a.saturating_add(f.amount));
        lines.push(CompareLine {
            label: label.into(),
            expected: biz.money(expected),
            observed: biz.money(observed),
            difference: biz.money(observed.saturating_sub(expected)),
            calculation,
            certainty,
            drill: records_drill(&biz, &mine),
        });
    };
    if percent.is_some() || fixed.is_some() {
        if volume == 0 {
            notes.push("No card charges are imported for the period, so transaction fees cannot be checked.".into());
        } else {
            let rate = percent.unwrap_or(0);
            // Rounded per charge entry, as processors usually do.
            let by_rate = charges.iter().fold(0_i64, |a, c| {
                a.saturating_add(
                    support::div_round(i128::from(c.gross) * i128::from(rate), 1_000_000)
                        .unwrap_or(0),
                )
            });
            let (count, note) = transaction_count(conn, &biz, processor_id, &charges, &period)?;
            let each = fixed.unwrap_or(0);
            let by_count = count.saturating_mul(each);
            let certainty = if note.is_some() { Certainty::Estimate } else { Certainty::Confirmed };
            notes.extend(note);
            line(
                "Transaction fees",
                by_rate.saturating_add(by_count),
                fees.iter().copied().filter(|f| is_transaction(f.kind)).collect(),
                format!(
                    "{} × {} card volume, rounded per charge = {}; plus {count} transactions × {} \
                     = {}.",
                    pct(rate),
                    biz.show(volume),
                    biz.show(by_rate),
                    biz.show(each),
                    biz.show(by_count)
                ),
                certainty,
            );
        }
    }
    let months: BTreeSet<&str> = fees.iter().filter_map(|f| f.on.get(..7)).collect();
    if let Some(m) = monthly {
        let charged: BTreeSet<&str> = fees
            .iter()
            .filter(|f| f.kind == FeeKind::Monthly)
            .filter_map(|f| f.on.get(..7))
            .collect();
        // A month still running has not been billed its monthly fee yet, so counting it
        // would set a whole month's charge against part of a month.
        let mut due = 0_i64;
        for month in &months {
            let running = parse_iso(&format!("{month}-01"))?.last_of_month() > biz.as_of;
            if running && !charged.contains(month) {
                notes.push(format!(
                    "This month is still running and its {} monthly fee has not been charged \
                     yet, so it is not counted.",
                    biz.show(m)
                ));
            } else {
                due += 1;
            }
        }
        let billed = match due {
            0 => format!("No month is due yet, so nothing of the {} is expected.", biz.show(m)),
            1 => format!("{} × 1 month billed.", biz.show(m)),
            n => format!("{} × {n} months billed.", biz.show(m)),
        };
        line(
            "Monthly fee",
            m.saturating_mul(due),
            fees.iter().copied().filter(|f| f.kind == FeeKind::Monthly).collect(),
            billed,
            Certainty::Confirmed,
        );
    }
    if let Some(d) = dispute {
        let n: i64 = conn.query_row(
            "SELECT count(*) FROM chargebacks WHERE business_id = ?1 AND processor_id = ?2
               AND opened_on BETWEEN ?3 AND ?4",
            params![biz.id, processor_id, period.start, period.end],
            |r| r.get(0),
        )?;
        line(
            "Dispute fees",
            d.saturating_mul(n),
            fees.iter().copied().filter(|f| f.kind == FeeKind::Dispute).collect(),
            format!(
                "{} × {} opened in the period.",
                biz.show(d),
                counted(n as i64, "dispute", "disputes")
            ),
            Certainty::Confirmed,
        );
    }
    // Kinds already set against a contract line above.
    let covered = |f: &Fee| {
        (is_transaction(f.kind) && (percent.is_some() || fixed.is_some()) && volume != 0)
            || (f.kind == FeeKind::Monthly && monthly.is_some())
            || (f.kind == FeeKind::Dispute && dispute.is_some())
    };
    let mut extra: BTreeMap<&str, Vec<&Fee>> = BTreeMap::new();
    for f in fees.iter().copied().filter(|f| !covered(f)) {
        extra.entry(f.name.as_str()).or_default().push(f);
    }
    for (name, mine) in extra {
        line(
            &format!("Not in the entered contract: {name}"),
            0,
            mine,
            "The rates you entered have no line for this charge.".into(),
            Certainty::Confirmed,
        );
    }
    if contract.effective_from.as_deref().is_some_and(|d| d > period.start.as_str()) {
        notes.push("The contract starts part way through this period.".into());
    }
    if contract.effective_to.as_deref().is_some_and(|d| d < period.end.as_str()) {
        notes.push("The contract ends before this period does.".into());
    }
    if contract.rates.iter().any(|r| r.channel.is_some()) {
        notes.push("Rates for particular channels are not separated in this comparison.".into());
    }
    let sum = |f: fn(&CompareLine) -> i64| lines.iter().map(f).fold(0_i64, i64::saturating_add);
    let expected = sum(|l| l.expected.minor);
    let observed = sum(|l| l.observed.minor);
    Ok(Avail::Ok {
        data: ContractComparison {
            processor,
            period,
            expected: biz.money(expected),
            observed: biz.money(observed),
            difference: biz.money(observed.saturating_sub(expected)),
            lines,
            uncertainties: notes,
        },
    })
}

/// Op `fees_contract_compare`. Expected against observed charges, with calculations.
pub fn contract_compare(ctx: &Ctx, req: FeesReq) -> ApiResult<Avail<ContractComparison>> {
    ctx.db.read(|c| build_comparison(c, req.business_id, req.processor_id, req.period.as_ref()))
}

/// Op `fees_contract_pdf_fields`. Rates read from an imported contract PDF, to confirm.
/// Extraction belongs to the PDF reader; nothing here is used until the owner saves it.
pub fn contract_pdf_fields(ctx: &Ctx, req: ContractPdfReq) -> ApiResult<Vec<PdfField>> {
    ctx.db.read(|c| support::require(c, "source_files", req.business_id, req.file_id))?;
    crate::ingest::pdf::fields(
        ctx,
        PdfFieldsReq { business_id: req.business_id, file_id: req.file_id },
    )
}

fn read_offer(
    biz: &Biz,
    id: i64,
    name: String,
    provider: Option<String>,
    terms: &str,
) -> ApiResult<Offer> {
    let t: Value = serde_json::from_str(terms)?;
    let int = |key: &str| t.get(key).and_then(Value::as_i64);
    Ok(Offer {
        id: Some(id),
        name,
        provider,
        percent_rate_ppm: int("percent_rate_ppm").unwrap_or(0),
        per_transaction: biz.money(int("per_transaction_minor").unwrap_or(0)),
        monthly_fee: biz.money(int("monthly_fee_minor").unwrap_or(0)),
        dispute_fee: int("dispute_fee_minor").map(|v| biz.money(v)),
        notes: t.get("notes").and_then(Value::as_str).map(str::to_string),
    })
}

fn offers(conn: &Connection, biz: &Biz) -> ApiResult<Vec<Offer>> {
    let rows: Vec<(i64, String, Option<String>, String)> = conn
        .prepare(
            "SELECT id, name, provider, terms_json FROM processor_offers
             WHERE business_id = ?1 ORDER BY name, id",
        )?
        .query_map([biz.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    rows.into_iter().map(|(id, n, p, t)| read_offer(biz, id, n, p, &t)).collect()
}

/// Op `fees_offers_list`. Competing quotes entered by the owner.
pub fn offers_list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<Offer>> {
    ctx.db.read(|c| offers(c, &Biz::load(c, req.business_id)?))
}

/// Op `fees_offer_save`. Create or update a quote.
pub fn offer_save(ctx: &Ctx, req: OfferSaveReq) -> ApiResult<Offer> {
    let offer = req.offer;
    let name = offer.name.trim().to_string();
    if name.is_empty() || name.len() > 200 {
        return Err(ApiError::invalid("give the quote a name"));
    }
    if !(0..=1_000_000).contains(&offer.percent_rate_ppm) {
        return Err(ApiError::invalid("a percentage must be between 0 and 100"));
    }
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        let terms = json!({
            "percent_rate_ppm": offer.percent_rate_ppm,
            "per_transaction_minor": check_amount(Some(&offer.per_transaction), &biz.currency)?,
            "monthly_fee_minor": check_amount(Some(&offer.monthly_fee), &biz.currency)?,
            "dispute_fee_minor": check_amount(offer.dispute_fee.as_ref(), &biz.currency)?,
            "notes": offer.notes,
        })
        .to_string();
        let now = crate::dates::now_utc();
        let id = match offer.id {
            Some(id) => {
                support::require(tx, "processor_offers", biz.id, id)?;
                tx.execute(
                    "UPDATE processor_offers SET name = ?1, provider = ?2, terms_json = ?3,
                         updated_at = ?4 WHERE id = ?5",
                    params![name, offer.provider, terms, now, id],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO processor_offers (business_id, name, provider, terms_json,
                         created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                    params![biz.id, name, offer.provider, terms, now],
                )?;
                tx.last_insert_rowid()
            }
        };
        support::audit(tx, biz.id, "fees.offer_save", ("processor_offer", id), json!({}))?;
        read_offer(&biz, id, name.clone(), offer.provider.clone(), &terms)
    })
}

/// Op `fees_offer_delete`. Delete a quote.
pub fn offer_delete(ctx: &Ctx, req: IdReq) -> ApiResult<Ok> {
    ctx.db.write(|tx| {
        support::require(tx, "processor_offers", req.business_id, req.id)?;
        tx.execute("DELETE FROM processor_offers WHERE id = ?1", [req.id])?;
        support::audit(
            tx,
            req.business_id,
            "fees.offer_delete",
            ("processor_offer", req.id),
            json!({}),
        )?;
        Ok(Ok { ok: true })
    })
}

/// Op `fees_offers_compare`. Estimate quotes against the actual transaction mix.
pub fn offers_compare(ctx: &Ctx, req: OffersCompareReq) -> ApiResult<Avail<OfferComparison>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let ledger = Ledger::load(c, &biz, req.processor_id)?;
        let period = resolve_period(req.period.as_ref(), biz.as_of)?;
        let charges = ledger.volume_in(&period);
        if charges.is_empty() {
            return Ok(Avail::NotAvailable {
                reason: "No card charges with their fees are imported for this period.".into(),
                needs: vec!["Processor transactions and fees for the period".into()],
            });
        }
        let (current, volume, _) = ledger.totals(&period, None);
        let mut count = 0_i64;
        let mut notes = BTreeSet::new();
        for processor in ledger.billed(&period) {
            let (n, note) = transaction_count(c, &biz, processor, &charges, &period)?;
            count = count.saturating_add(n);
            notes.extend(note);
        }
        let months: BTreeSet<&str> = charges.iter().filter_map(|x| x.on.get(..7)).collect();
        let months = i64::try_from(months.len()).unwrap_or(1);
        let disputes: i64 = c.query_row(
            "SELECT count(*) FROM chargebacks WHERE business_id = ?1
               AND (?2 IS NULL OR processor_id = ?2) AND opened_on BETWEEN ?3 AND ?4",
            params![biz.id, req.processor_id, period.start, period.end],
            |r| r.get(0),
        )?;
        let mut estimates = Vec::new();
        for offer in offers(c, &biz)? {
            if !offer.id.is_some_and(|id| req.offer_ids.contains(&id)) {
                continue;
            }
            let percent = support::div_round(
                i128::from(volume) * i128::from(offer.percent_rate_ppm),
                1_000_000,
            )
            .ok_or_else(|| ApiError::invalid("amount is too large"))?;
            let per = offer.per_transaction.minor;
            let month = offer.monthly_fee.minor;
            let mut lines = vec![
                OfferLine {
                    label: "Percentage".into(),
                    amount: biz.money(percent),
                    calculation: format!(
                        "{} × {} card volume",
                        pct(offer.percent_rate_ppm),
                        biz.show(volume)
                    ),
                },
                OfferLine {
                    label: "Per transaction".into(),
                    amount: biz.money(per.saturating_mul(count)),
                    calculation: format!("{count} transactions × {}", biz.show(per)),
                },
                OfferLine {
                    label: "Monthly".into(),
                    amount: biz.money(month.saturating_mul(months)),
                    calculation: format!(
                        "{} × {}",
                        counted(months as i64, "month", "months"),
                        biz.show(month)
                    ),
                },
            ];
            if let Some(d) = &offer.dispute_fee {
                lines.push(OfferLine {
                    label: "Disputes".into(),
                    amount: biz.money(d.minor.saturating_mul(disputes)),
                    calculation: format!(
                        "{} × {}",
                        counted(disputes as i64, "dispute", "disputes"),
                        biz.show(d.minor)
                    ),
                });
            }
            let estimated = lines.iter().fold(0_i64, |a, l| a.saturating_add(l.amount.minor));
            estimates.push(OfferEstimate {
                estimated: biz.money(estimated),
                difference: biz.money(estimated.saturating_sub(current)),
                offer,
                lines,
            });
        }
        let mut assumptions: Vec<String> = vec![
            "Your card volume and number of transactions stay as they were in this period.".into(),
            "Each quoted rate applies to every card; premium or keyed cards are not priced \
             differently."
                .into(),
            "Only the charges written in a quote are counted. Ask what else would be billed."
                .into(),
            "Where a quote has no dispute fee, none is assumed.".into(),
        ];
        assumptions.extend(notes);
        let left_out = ledger.unbilled(&period);
        if !left_out.is_empty() {
            assumptions.push(format!(
                "{} is left out because no fees are imported for this period.",
                left_out.join(", ")
            ));
        }
        Ok(Avail::Ok {
            data: OfferComparison {
                mix: TransactionMix {
                    card_volume: biz.money(volume),
                    transaction_count: count,
                    dispute_count: disputes,
                    months,
                },
                current: biz.money(current),
                offers: estimates,
                assumptions,
                period,
            },
        })
    })
}

/// The fee review as CSV (one row per fee line) or as a self-contained page.
fn review_document(conn: &Connection, req: &FeeExportReq) -> ApiResult<(String, i64, String)> {
    let biz = Biz::load(conn, req.business_id)?;
    let ledger = Ledger::load(conn, &biz, req.processor_id)?;
    let period = resolve_period(req.period.as_ref(), biz.as_of)?;
    let fees: Vec<&Fee> = ledger.fees_in(&period).collect();
    if fees.is_empty() {
        return Err(ApiError::Unavailable(format!(
            "There are no fees to review for {}. Import the processor's export or statement first.",
            period.label
        )));
    }
    let ids: Vec<i64> = fees.iter().map(|f| f.source_row_id).collect();
    let sources = source_refs(conn, &ids)?;
    let name_of = |id: i64| ledger.processors.get(&id).map_or("", |p| p.name.as_str());
    let line = |f: &Fee| -> Vec<String> {
        let source = sources.get(&f.source_row_id);
        vec![
            f.on.clone(),
            name_of(f.processor).to_string(),
            f.name.clone(),
            kind_label(f.kind).to_string(),
            biz.money(f.amount).format_plain(),
            source.map_or_else(String::new, |s| s.file_name.clone()),
            source.map_or_else(String::new, |s| s.row_number.to_string()),
        ]
    };
    let headers = ["Date", "Processor", "Fee name", "Kind", "Amount", "Source file", "Row"];
    let count = i64::try_from(fees.len()).unwrap_or(i64::MAX);
    let stem = format!("fee-review-{}-to-{}", period.start, period.end);
    match req.format {
        ExportFormat::Csv => {
            let mut out = headers.join(",") + "\r\n";
            for f in &fees {
                let cells: Vec<String> = line(f).iter().map(|c| support::csv_cell(c)).collect();
                out.push_str(&(cells.join(",") + "\r\n"));
            }
            Ok((out, count, format!("{stem}.csv")))
        }
        ExportFormat::Html => {
            let (total, volume, rate) = ledger.totals(&period, None);
            let mut body = format!(
                "<h1>Processing fee review</h1><p class=\"muted\">{} · {} · amounts in {}</p>",
                support::escape(&biz.name),
                span(support::date_of(&period.start)?, support::date_of(&period.end)?),
                biz.currency
            );
            let summary: Vec<Vec<String>> = ledger
                .billed(&period)
                .into_iter()
                .map(|id| {
                    let (f, v, r) = ledger.totals(&period, Some(id));
                    vec![
                        name_of(id).to_string(),
                        biz.show(f),
                        biz.show(v),
                        r.map_or_else(|| "no card volume".into(), pct),
                    ]
                })
                .chain(std::iter::once(vec![
                    "All".into(),
                    biz.show(total),
                    biz.show(volume),
                    rate.map_or_else(|| "no card volume".into(), pct),
                ]))
                .collect();
            body.push_str("<h2>Effective rate</h2>");
            body.push_str(&support::html_table(
                &["Processor", "Fees", "Card volume", "Effective rate"],
                &[1, 2, 3],
                &summary,
            ));
            body.push_str(&format!(
                "<p class=\"muted\">{}</p>",
                support::escape(&definition_for(&ledger, &period))
            ));

            let selector = custom(&period.start, &period.end);
            let by_kind: Vec<Vec<String>> =
                build_components(conn, biz.id, req.processor_id, Some(&selector))?
                    .into_iter()
                    .map(|c| {
                        vec![
                            c.label,
                            c.original_names.join(", "),
                            c.count.to_string(),
                            biz.show(c.amount.minor),
                        ]
                    })
                    .collect();
            body.push_str("<h2>What the fees are</h2>");
            body.push_str(&support::html_table(
                &["Kind", "Names on your records", "Lines", "Amount"],
                &[2, 3],
                &by_kind,
            ));

            let new = build_new_names(conn, biz.id, req.processor_id, Some(&selector))?;
            let increases = increases_in(&biz, &ledger, &period)?;
            if !new.is_empty() || !increases.is_empty() {
                body.push_str("<h2>Changes to ask about</h2><ul>");
                for n in new {
                    body.push_str(&format!(
                        "<li>{}: \"{}\" was first charged on {} ({} so far).</li>",
                        support::escape(&n.processor.name),
                        support::escape(&n.name),
                        crate::ingest::normalize::dated(&n.first_seen),
                        biz.show(n.amount_to_date.minor)
                    ));
                }
                for i in increases {
                    body.push_str(&format!(
                        "<li>{}: {}</li>",
                        support::escape(&i.processor.name),
                        support::escape(&i.rule)
                    ));
                }
                body.push_str("</ul>");
            }

            for id in ledger.billed(&period) {
                let Avail::Ok { data } = build_comparison(conn, biz.id, Some(id), Some(&selector))?
                else {
                    continue;
                };
                body.push_str(&format!(
                    "<h2>{}: expected against charged</h2>",
                    support::escape(&data.processor.name)
                ));
                let rows: Vec<Vec<String>> = data
                    .lines
                    .iter()
                    .map(|l| {
                        vec![
                            l.label.clone(),
                            l.calculation.clone(),
                            biz.show(l.expected.minor),
                            biz.show(l.observed.minor),
                            biz.show(l.difference.minor),
                        ]
                    })
                    .collect();
                body.push_str(&support::html_table(
                    &["Line", "Calculation", "Expected", "Charged", "Difference"],
                    &[2, 3, 4],
                    &rows,
                ));
                body.push_str(&format!(
                    "<p>Total difference: {}. Expected figures use the rates entered from your \
                     agreement.</p>",
                    biz.show(data.difference.minor)
                ));
                for note in data.uncertainties {
                    body.push_str(&format!("<p class=\"muted\">{}</p>", support::escape(&note)));
                }
            }

            body.push_str("<h2>Every fee line</h2>");
            // The document reads in words; the CSV export keeps machine dates.
            let lines: Vec<Vec<String>> = fees
                .iter()
                .map(|f| {
                    let mut cells = line(f);
                    cells[0] = crate::ingest::normalize::dated(&cells[0]);
                    cells
                })
                .collect();
            body.push_str(&support::html_table(&headers, &[4, 6], &lines));
            body.push_str(
                "<p class=\"muted\">File names and row numbers point to the records this review \
                 was built from.</p>",
            );
            Ok((
                support::html_document("Processing fee review", &body),
                count,
                format!("{stem}.html"),
            ))
        }
        _ => Err(ApiError::invalid("export the review as HTML (print it to save a PDF) or as CSV")),
    }
}

/// Op `fees_review_export`. Source-backed fee review to send to the processor.
pub fn review_export(ctx: &Ctx, req: FeeExportReq) -> ApiResult<ExportResult> {
    let (text, rows, name) = ctx.db.read(|c| review_document(c, &req))?;
    let path = support::export_path(ctx, req.dest_path.as_deref(), &name)?;
    support::write_export(&path, text.as_bytes(), Some(rows))
}
