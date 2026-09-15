//! Recurring-charge detection and renewals, from bank and card outflows only. Nothing here
//! says whether a service is used: no usage data is imported.

use std::collections::{BTreeMap, BTreeSet};

use jiff::ToSpan;
use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::json;

use crate::api::types::{
    Cadence, Certainty, Classification, ContractDateReq, Drill, IdReq, Money, RecordRef,
    RecurringClassifyReq, RecurringDetail, RecurringFlag, RecurringKind, RecurringList,
    RecurringListReq, RecurringSummary, RefKind, RenewalBasis, RenewalEntry, RenewalsReq, RowPage,
    RowSet, RowsQueryReq,
};
use crate::context::Ctx;
use crate::dates::{add_days, days_between, iso, short, span};
use crate::error::{ApiError, ApiResult};
use crate::support::{self, Biz, Finding, Row};

const PREFIXES: &[&str] = &["PAYPAL *", "PAYPAL*", "PP *", "PP*", "SQ *", "SQ*", "TST*", "TST *"];
const NOISE: &[&str] = &[
    "ACH",
    "PAYMENT",
    "PYMT",
    "PMT",
    "DEBIT",
    "PURCHASE",
    "POS",
    "CARD",
    "AUTOPAY",
    "RECURRING",
    "ONLINE",
    "WEB",
    "PPD",
    "CCD",
    "INC",
    "LLC",
    "CO",
    "BILL",
    "SUBSCRIPTION",
    "CHECKCARD",
    "DIRECT",
    "WITHDRAWAL",
    "EPAY",
    "EFT",
    "PAYPAL",
];
/// First words too common to name a merchant on their own.
const GENERIC: &[&str] = &[
    "CITY", "PACIFIC", "FIRST", "NORTH", "SOUTH", "EAST", "WEST", "GOLDEN", "AMERICAN", "NATIONAL",
    "STATE", "COUNTY", "UNITED", "THE",
];

/// Group the spellings of one merchant: `LOAFLY *SCHED`, `LOAFLY SCHEDULING` and
/// `PAYPAL *LOAFLY` share the key `LOAFLY`.
pub fn merchant_key(text: &str) -> String {
    let mut upper = text.trim().to_uppercase();
    for p in PREFIXES {
        if let Some(rest) = upper.strip_prefix(p) {
            upper = rest.to_string();
            break;
        }
    }
    let words: Vec<String> = support::words(&upper)
        .into_iter()
        .filter(|w| !w.chars().any(|c| c.is_ascii_digit()) && !NOISE.contains(&w.as_str()))
        .collect();
    match words.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [first, second, ..] => {
            if first.len() < 5 || GENERIC.contains(&first.as_str()) {
                format!("{first} {second}")
            } else {
                first.clone()
            }
        }
    }
}

/// Bank wording that is not part of a company's name.
const NOT_NAME: &[&str] = &[
    "ACH", "PMT", "PAYMENT", "AUTOPAY", "BILLPAY", "DD", "SUB", "PREM", "BIZ", "APP", "COM",
    "TRIAL",
];

fn spelled_out(word: &str) -> &str {
    match word {
        "INS" => "INSURANCE",
        "SVC" => "SERVICE",
        "CTRL" => "CONTROL",
        "SCHED" => "SCHEDULING",
        other => other,
    }
}

/// The name an owner would use for a repeating charge: `Payroll`, `Rent`, or the company as
/// the fullest of its bank spellings writes it.
fn display_name<'a>(key: &str, spellings: impl Iterator<Item = &'a str>) -> String {
    let mut best: Vec<String> = Vec::new();
    for text in spellings {
        let mut upper = text.trim().to_uppercase();
        if let Some(rest) = PREFIXES.iter().find_map(|p| upper.strip_prefix(p)) {
            upper = rest.to_string();
        }
        let words = support::words(&upper);
        if words.iter().any(|w| w == "PAYROLL") {
            return "Payroll".into();
        }
        let name: Vec<String> = words
            .into_iter()
            .filter(|w| !w.chars().any(|c| c.is_ascii_digit()))
            .filter(|w| !NOT_NAME.contains(&w.as_str()))
            .filter(|w| !matches!(w.as_str(), "CO" | "INC" | "LLC" | "PAYPAL"))
            .map(|w| spelled_out(&w).to_string())
            .take(4)
            .collect();
        if name.concat().len() > best.concat().len() {
            best = name;
        }
    }
    if best.is_empty() {
        best = key.split(' ').map(str::to_string).collect();
    }
    // `HARBORVIEW PROPERTIES RENT` is the landlord's rent, not a company ending in "Rent".
    let rent = best.iter().any(|w| w == "RENT");
    best.retain(|w| w != "RENT");
    if rent && best.is_empty() {
        return "Rent".into();
    }
    let name = best
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let lower = w.to_lowercase();
            if i > 0 && lower == "and" {
                return lower;
            }
            let mut chars = lower.chars();
            chars
                .next()
                .map_or_else(String::new, |c| format!("{}{}", c.to_uppercase(), chars.as_str()))
        })
        .collect::<Vec<_>>()
        .join(" ");
    if rent { format!("{name} rent") } else { name }
}

#[derive(Debug, Clone)]
struct Charge {
    txn: i64,
    on: Date,
    /// Positive.
    amount: i64,
    name: String,
    source_row_id: i64,
    category_id: Option<i64>,
    vendor_id: Option<i64>,
}

/// A small first charge followed by a much larger one.
fn is_trial(amounts: &[i64]) -> bool {
    matches!(amounts, [first, second, ..] if *first <= 500 && first.saturating_mul(4) <= *second)
}

struct Pattern {
    cadence: Cadence,
    interval_days: i64,
    typical: i64,
    last: i64,
    last_seen: Date,
    next: Option<Date>,
    confidence_ppm: i64,
    reason: String,
}

fn cadence_of(days: i64) -> Option<(Cadence, i64, i64)> {
    match days {
        6..=8 => Some((Cadence::Weekly, 6, 8)),
        12..=16 => Some((Cadence::Biweekly, 12, 16)),
        26..=35 => Some((Cadence::Monthly, 26, 35)),
        84..=98 => Some((Cadence::Quarterly, 84, 98)),
        350..=380 => Some((Cadence::Annual, 350, 380)),
        _ => None,
    }
}

fn cadence_str(c: Cadence) -> &'static str {
    match c {
        Cadence::Weekly => "weekly",
        Cadence::Biweekly => "biweekly",
        Cadence::Monthly => "monthly",
        Cadence::Quarterly => "quarterly",
        Cadence::Annual => "annual",
        Cadence::Irregular => "irregular",
    }
}

fn parse_cadence(s: &str) -> Cadence {
    match s {
        "weekly" => Cadence::Weekly,
        "biweekly" => Cadence::Biweekly,
        "monthly" => Cadence::Monthly,
        "quarterly" => Cadence::Quarterly,
        "annual" => Cadence::Annual,
        _ => Cadence::Irregular,
    }
}

fn step(from: Date, cadence: Cadence, day: i8) -> Option<Date> {
    let months = match cadence {
        Cadence::Weekly => return add_days(from, 7).ok(),
        Cadence::Biweekly => return add_days(from, 14).ok(),
        Cadence::Monthly => 1,
        Cadence::Quarterly => 3,
        Cadence::Annual => 12,
        Cadence::Irregular => return None,
    };
    // Keep the usual day of the month, clamped to the month's length.
    let moved = from.first_of_month().checked_add(months.months()).ok()?;
    Date::new(moved.year(), moved.month(), day.min(moved.days_in_month())).ok()
}

fn usual_day(dates: &[Date]) -> i8 {
    let mut count: BTreeMap<i8, usize> = BTreeMap::new();
    for d in dates {
        *count.entry(d.day()).or_default() += 1;
    }
    // Ties go to the later day, so a month-end charge is not pulled earlier.
    count.into_iter().max_by_key(|(day, n)| (*n, *day)).map_or(1, |(day, _)| day)
}

fn pattern(charges: &[Charge], as_of: Date) -> Option<Pattern> {
    let amounts: Vec<i64> = charges.iter().map(|c| c.amount).collect();
    let trial = is_trial(&amounts);
    let paid = if trial { &charges[1..] } else { charges };
    let first = paid.first()?;
    let last = paid.last()?;
    let paid_amounts: Vec<i64> = paid.iter().map(|c| c.amount).collect();
    let typical = support::median(&paid_amounts)?;
    if paid.len() == 1 {
        return trial.then(|| Pattern {
            cadence: Cadence::Irregular,
            interval_days: days_between(charges[0].on, last.on),
            typical,
            last: last.amount,
            last_seen: last.on,
            next: None,
            confidence_ppm: 300_000,
            reason: format!(
                "A small trial charge on {} was followed by one full charge on {}. There is \
                 not yet enough history to say when the next one falls.",
                short(charges[0].on, as_of),
                short(last.on, as_of)
            ),
        });
    }
    let gaps: Vec<i64> = paid.windows(2).map(|w| days_between(w[0].on, w[1].on)).collect();
    let interval = support::median(&gaps)?;
    let (cadence, low, high) = cadence_of(interval)?;
    let enough = paid.len() >= 3 || trial || cadence == Cadence::Annual;
    // A skipped period (twice the gap) still counts as on schedule.
    let on_time = gaps
        .iter()
        .filter(|g| (low..=high).contains(*g) || (low * 2..=high * 2).contains(*g))
        .count();
    if !enough || on_time * 3 < gaps.len() * 2 {
        return None;
    }
    let min = *paid_amounts.iter().min()?;
    let max = *paid_amounts.iter().max()?;
    let stable = match cadence {
        Cadence::Weekly | Cadence::Biweekly => {
            paid_amounts.iter().all(|a| (a - typical).abs().saturating_mul(20) <= typical)
        }
        _ => i128::from(max) * 10 <= i128::from(min) * 16,
    };
    if !stable {
        return None;
    }
    let dates: Vec<Date> = paid.iter().map(|c| c.on).collect();
    let day = usual_day(&dates);
    let grace = (interval / 4).max(5);
    let next = step(last.on, cadence, day)
        .filter(|n| add_days(*n, grace).is_ok_and(|limit| limit >= as_of));
    let weight = i64::try_from(paid.len().min(6)).unwrap_or(6) + 4;
    let regular =
        support::ppm(i64::try_from(on_time).unwrap_or(0), i64::try_from(gaps.len()).unwrap_or(1))?;
    let mut reason = format!(
        "{} charges about every {interval} days ({}), {}; {}.",
        paid.len(),
        cadence_str(cadence),
        span(first.on, last.on),
        match gaps.len() {
            1 => "the one gap is on schedule".to_string(),
            n if n == on_time => format!("all {n} gaps are on schedule"),
            n => format!("{on_time} of {n} gaps are on schedule"),
        }
    );
    if trial {
        reason
            .push_str(&format!(" A trial charge came first, on {}.", short(charges[0].on, as_of)));
    }
    if next.is_none() {
        reason.push_str(" The expected charge after the last one has not appeared.");
    }
    Some(Pattern {
        cadence,
        interval_days: interval,
        typical,
        last: last.amount,
        last_seen: last.on,
        next,
        confidence_ppm: (regular * weight / 10).min(950_000),
        reason,
    })
}

/// Rebuild `recurring_series` and occurrences, keeping owner classifications.
/// Called by `pipeline::after_import`.
pub fn detect(conn: &Connection, business_id: i64) -> ApiResult<usize> {
    let biz = Biz::load(conn, business_id)?;
    let mut groups: BTreeMap<String, Vec<Charge>> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT t.id, t.posted_on, t.amount_minor, COALESCE(t.counterparty_raw, t.description_raw),
                t.source_row_id, t.category_id, t.vendor_id
         FROM bank_transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.business_id = ?1 AND t.amount_minor < 0 AND t.currency = ?2
           AND t.posted_on <= ?3 AND a.kind IN ('checking','savings','credit_card')
           AND COALESCE(c.kind, '') <> 'transfer'
           AND NOT EXISTS (SELECT 1 FROM match_members m
                JOIN match_groups g ON g.id = m.match_group_id
                WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
                  AND g.kind = 'transfer' AND g.status IN ('auto_confirmed','approved'))
         ORDER BY t.posted_on, t.id",
    )?;
    let mut rows = stmt.query(params![biz.id, biz.currency, iso(biz.as_of)])?;
    while let Some(r) = rows.next()? {
        let name: String = r.get(3)?;
        let key = merchant_key(&name);
        if key.is_empty() || key == "CHECK" {
            continue;
        }
        let amount: i64 = r.get(2)?;
        groups.entry(key).or_default().push(Charge {
            txn: r.get(0)?,
            on: support::date_of(&r.get::<_, String>(1)?)?,
            amount: amount.saturating_neg(),
            name,
            source_row_id: r.get(4)?,
            category_id: r.get(5)?,
            vendor_id: r.get(6)?,
        });
    }

    let mut kept = BTreeSet::new();
    for (key, charges) in &groups {
        let Some(p) = pattern(charges, biz.as_of) else { continue };
        let Some(latest) = charges.last() else { continue };
        let id: i64 = conn.query_row(
            "INSERT INTO recurring_series (business_id, merchant_key, display_name, category_id,
                 vendor_id, cadence, interval_days, typical_minor, last_minor, currency,
                 last_seen_on, next_expected_on, detection_reason, confidence_ppm, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT (business_id, merchant_key) DO UPDATE SET
                 display_name = excluded.display_name, category_id = excluded.category_id, vendor_id = excluded.vendor_id,
                 cadence = excluded.cadence, interval_days = excluded.interval_days,
                 typical_minor = excluded.typical_minor, last_minor = excluded.last_minor,
                 last_seen_on = excluded.last_seen_on,
                 next_expected_on = excluded.next_expected_on,
                 detection_reason = excluded.detection_reason,
                 confidence_ppm = excluded.confidence_ppm
             RETURNING id",
            params![
                biz.id,
                key,
                display_name(key, charges.iter().map(|c| c.name.as_str())),
                latest.category_id,
                latest.vendor_id,
                cadence_str(p.cadence),
                p.interval_days,
                p.typical,
                p.last,
                biz.currency,
                iso(p.last_seen),
                p.next.map(iso),
                p.reason,
                p.confidence_ppm,
                crate::dates::now_utc()
            ],
            |r| r.get(0),
        )?;
        conn.execute("DELETE FROM recurring_occurrences WHERE series_id = ?1", [id])?;
        let mut insert = conn.prepare_cached(
            "INSERT INTO recurring_occurrences (business_id, series_id, bank_transaction_id,
                 occurred_on, amount_minor) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for c in charges {
            insert.execute(params![biz.id, id, c.txn, iso(c.on), c.amount])?;
        }
        kept.insert(id);
    }

    // Series the records no longer support go, unless the owner has said something about them.
    let stale: Vec<i64> = conn
        .prepare(
            "SELECT id FROM recurring_series WHERE business_id = ?1
             AND classification = 'unreviewed' AND contract_renews_on IS NULL AND note IS NULL ORDER BY id",
        )?
        .query_map([biz.id], |r| r.get(0))?
        .collect::<Result<Vec<i64>, _>>()?
        .into_iter()
        .filter(|id| !kept.contains(id))
        .collect();
    for id in stale {
        conn.execute("DELETE FROM recurring_series WHERE id = ?1", [id])?;
    }
    Ok(kept.len())
}

struct Series {
    id: i64,
    name: String,
    category_id: Option<i64>,
    category_key: Option<String>,
    cadence: Cadence,
    typical: i64,
    last: i64,
    last_seen: String,
    next: Option<String>,
    renews: Option<String>,
    classification: Classification,
    note: Option<String>,
    reason: String,
    confidence: i64,
    charges: Vec<Charge>,
    canceled_on: Option<String>,
}

fn class_str(c: Classification) -> &'static str {
    match c {
        Classification::Unreviewed => "unreviewed",
        Classification::Known => "known",
        Classification::Needed => "needed",
        Classification::Canceled => "canceled",
        Classification::Investigate => "investigate",
    }
}

fn parse_class(s: &str) -> Classification {
    match s {
        "known" => Classification::Known,
        "needed" => Classification::Needed,
        "canceled" => Classification::Canceled,
        "investigate" => Classification::Investigate,
        _ => Classification::Unreviewed,
    }
}

fn load(conn: &Connection, business_id: i64, only: Option<i64>) -> ApiResult<Vec<Series>> {
    let mut stmt = conn.prepare(
        "SELECT id, display_name, category_id, cadence, typical_minor, last_minor, last_seen_on,
                next_expected_on, contract_renews_on, classification, note, detection_reason,
                confidence_ppm,
                (SELECT key FROM categories c WHERE c.id = recurring_series.category_id)
         FROM recurring_series WHERE business_id = ?1 AND (?2 IS NULL OR id = ?2)
         ORDER BY display_name, id",
    )?;
    let mut series: Vec<Series> = stmt
        .query_map(params![business_id, only], |r| {
            Ok(Series {
                id: r.get(0)?,
                name: r.get(1)?,
                category_id: r.get(2)?,
                category_key: r.get(13)?,
                cadence: parse_cadence(&r.get::<_, String>(3)?),
                typical: r.get(4)?,
                last: r.get(5)?,
                last_seen: r.get(6)?,
                next: r.get(7)?,
                renews: r.get(8)?,
                classification: parse_class(&r.get::<_, String>(9)?),
                note: r.get(10)?,
                reason: r.get(11)?,
                confidence: r.get(12)?,
                charges: Vec::new(),
                canceled_on: None,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut charges = conn.prepare(
        "SELECT o.bank_transaction_id, o.occurred_on, o.amount_minor,
                COALESCE(t.counterparty_raw, t.description_raw), t.source_row_id
         FROM recurring_occurrences o JOIN bank_transactions t ON t.id = o.bank_transaction_id
         WHERE o.series_id = ?1 ORDER BY o.occurred_on, o.id",
    )?;
    for s in &mut series {
        let mut rows = charges.query([s.id])?;
        while let Some(r) = rows.next()? {
            s.charges.push(Charge {
                txn: r.get(0)?,
                on: support::date_of(&r.get::<_, String>(1)?)?,
                amount: r.get(2)?,
                name: r.get(3)?,
                source_row_id: r.get(4)?,
                category_id: None,
                vendor_id: None,
            });
        }
        if s.classification == Classification::Canceled {
            s.canceled_on = conn
                .query_row(
                    "SELECT json_extract(detail_json, '$.as_of') FROM audit_events
                     WHERE business_id = ?1 AND action = 'recurring.classify' AND entity_id = ?2
                       AND json_extract(detail_json, '$.classification') = 'canceled'
                     ORDER BY id DESC LIMIT 1",
                    params![business_id, s.id],
                    |r| r.get(0),
                )
                .optional()?;
        }
    }
    Ok(series)
}

/// Whether a repeating payment is money the business owes rather than a service it buys.
pub fn is_obligation<'a>(
    category_key: Option<&str>,
    bank_texts: impl IntoIterator<Item = &'a str>,
) -> bool {
    matches!(category_key, Some("payroll" | "rent" | "taxes" | "inventory"))
        || bank_texts.into_iter().any(|text| {
            support::words(&text.to_uppercase()).iter().any(|w| w == "LOAN" || w == "MORTGAGE")
        })
}

fn kind_of(s: &Series) -> RecurringKind {
    if is_obligation(s.category_key.as_deref(), s.charges.iter().map(|c| c.name.as_str())) {
        RecurringKind::Obligation
    } else {
        RecurringKind::Subscription
    }
}

/// A change from one steady price to another.
struct Step {
    previous: i64,
    since: Date,
}

fn price_step(charges: &[Charge]) -> Option<Step> {
    let amounts: Vec<i64> = charges.iter().map(|c| c.amount).collect();
    let paid = if is_trial(&amounts) { &charges[1..] } else { charges };
    let last = paid.last()?.amount;
    let start = paid.iter().rposition(|c| c.amount != last)? + 1;
    let previous = paid[start - 1].amount;
    // The old price must have repeated; a bill that varies every month is not a price change.
    (start >= 2 && paid[start - 2].amount == previous)
        .then(|| Step { previous, since: paid[start].on })
}

fn monthly_equivalent(cadence: Cadence, amount: i64) -> i64 {
    let (num, den) = match cadence {
        Cadence::Weekly => (52, 12),
        Cadence::Biweekly => (26, 12),
        Cadence::Quarterly => (1, 3),
        Cadence::Annual => (1, 12),
        Cadence::Monthly | Cadence::Irregular => (1, 1),
    };
    support::div_round(i128::from(amount) * num, den).unwrap_or(i64::MAX)
}

fn active(s: &Series) -> bool {
    s.next.is_some() && s.classification != Classification::Canceled
}

fn summary(conn: &Connection, biz: &Biz, s: &Series) -> ApiResult<RecurringSummary> {
    let amounts: Vec<i64> = s.charges.iter().map(|c| c.amount).collect();
    let step = price_step(&s.charges);
    let mut flags = Vec::new();
    let kind = kind_of(s);
    if kind == RecurringKind::Subscription && step.as_ref().is_some_and(|p| s.last > p.previous) {
        flags.push(RecurringFlag::PriceIncrease);
    }
    if is_trial(&amounts) {
        flags.push(RecurringFlag::TrialToPaid);
    }
    let spellings: BTreeSet<String> = s
        .charges
        .iter()
        .map(|c| {
            support::words(&c.name)
                .into_iter()
                .filter(|w| !w.chars().any(|ch| ch.is_ascii_digit()))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    if spellings.len() > 1 {
        flags.push(RecurringFlag::NameVariants);
    }
    if let Some(on) = &s.canceled_on
        && s.charges.iter().any(|c| iso(c.on) > *on)
    {
        flags.push(RecurringFlag::ChargedAfterCancel);
    }
    let history_start = amounts.len().saturating_sub(12);
    Ok(RecurringSummary {
        charged_total: biz.money(amounts.iter().sum()),
        r#ref: RecordRef { kind: RefKind::RecurringSeries, id: s.id },
        name: s.name.clone(),
        kind,
        category: match s.category_id {
            Some(id) => support::category_tag(conn, id)?,
            None => None,
        },
        cadence: s.cadence,
        typical: biz.money(s.typical),
        last: biz.money(s.last),
        previous: step.as_ref().map(|p| biz.money(p.previous)),
        change_ppm: step
            .as_ref()
            .and_then(|p| support::ppm(s.last.saturating_sub(p.previous), p.previous)),
        last_seen_on: s.last_seen.clone(),
        next_expected_on: s.next.clone(),
        monthly_equivalent: biz.money(monthly_equivalent(s.cadence, s.last)),
        classification: s.classification,
        flags,
        confidence_ppm: s.confidence,
        history_minor: amounts[history_start..].to_vec(),
        drill: Drill::rows(biz.id, RowSet::Recurring { series_id: Some(s.id), kind: None }),
    })
}

fn one(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Series> {
    load(conn, business_id, Some(id))?
        .pop()
        .ok_or_else(|| ApiError::not_found("that recurring charge"))
}

/// Op `recurring_list`. Detected recurring charges.
pub fn list(ctx: &Ctx, req: RecurringListReq) -> ApiResult<RecurringList> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let (mut monthly, mut owed) = (0_i64, 0_i64);
        let mut rows = Vec::new();
        for s in load(c, biz.id, None)? {
            let row = summary(c, &biz, &s)?;
            if active(&s) {
                let total = match row.kind {
                    RecurringKind::Subscription => &mut monthly,
                    RecurringKind::Obligation => &mut owed,
                };
                *total = total.saturating_add(row.monthly_equivalent.minor);
            }
            let wanted = req.classification.is_none_or(|k| k == s.classification)
                && (req.increased_only != Some(true)
                    || row.flags.contains(&RecurringFlag::PriceIncrease));
            if wanted {
                rows.push(row);
            }
        }
        rows.sort_by_key(|r| std::cmp::Reverse(r.monthly_equivalent.minor));
        Ok(RecurringList {
            rows,
            monthly_total: biz.money(monthly),
            monthly_drill: kind_drill(&biz, RecurringKind::Subscription),
            obligations_total: biz.money(owed),
            obligations_drill: kind_drill(&biz, RecurringKind::Obligation),
        })
    })
}

fn kind_drill(biz: &Biz, kind: RecurringKind) -> Drill {
    Drill::rows(biz.id, RowSet::Recurring { series_id: None, kind: Some(kind) })
}

fn occurrence_rows(s: &Series) -> Vec<Row> {
    s.charges
        .iter()
        .map(|c| {
            let mut row = Row::new(
                RefKind::BankTransaction,
                c.txn,
                Some(iso(c.on)),
                c.name.clone(),
                c.amount,
            )
            .party(s.name.clone())
            .source(c.source_row_id);
            row.category_id = s.category_id;
            row
        })
        .collect()
}

fn detail_of(conn: &Connection, biz: &Biz, s: &Series) -> ApiResult<RecurringDetail> {
    let names: BTreeSet<String> = s.charges.iter().map(|c| c.name.clone()).collect();
    let mut rows = occurrence_rows(s);
    rows.reverse();
    Ok(RecurringDetail {
        summary: summary(conn, biz, s)?,
        occurrences: support::evidence(conn, biz, &rows)?,
        merchant_names: names.into_iter().collect(),
        detection_reason: s.reason.clone(),
        contract_renews_on: s.renews.clone(),
        note: s.note.clone(),
    })
}

/// Op `recurring_get`. Occurrences and why it was detected.
pub fn get(ctx: &Ctx, req: IdReq) -> ApiResult<RecurringDetail> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        detail_of(c, &biz, &one(c, biz.id, req.id)?)
    })
}

/// Op `recurring_classify`. Mark known, needed, canceled or investigate.
pub fn classify(ctx: &Ctx, req: RecurringClassifyReq) -> ApiResult<RecurringSummary> {
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        let before = one(tx, biz.id, req.series_id)?;
        tx.execute(
            "UPDATE recurring_series SET classification = ?1, note = COALESCE(?2, note)
             WHERE id = ?3",
            params![class_str(req.classification), req.note, req.series_id],
        )?;
        support::audit(
            tx,
            biz.id,
            "recurring.classify",
            ("recurring_series", req.series_id),
            json!({ "classification": class_str(req.classification),
                "before": class_str(before.classification), "as_of": iso(biz.as_of) }),
        )?;
        summary(tx, &biz, &one(tx, biz.id, req.series_id)?)
    })
}

/// Op `renewals_calendar`. Expected charges and contract renewals in a range.
pub fn renewals(ctx: &Ctx, req: RenewalsReq) -> ApiResult<Vec<RenewalEntry>> {
    let start = support::date_of(&req.start)?;
    let end = support::date_of(&req.end)?;
    if end < start || days_between(start, end) > 1100 {
        return Err(ApiError::invalid("choose a range of up to three years"));
    }
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let mut out = Vec::new();
        for s in load(c, biz.id, None)? {
            if s.classification == Classification::Canceled {
                continue;
            }
            let series = RecordRef { kind: RefKind::RecurringSeries, id: s.id };
            let amount: Money = biz.money(s.last);
            let entry = |date: Date, certainty, basis| RenewalEntry {
                date: iso(date),
                series,
                name: s.name.clone(),
                amount: amount.clone(),
                certainty,
                basis,
            };
            if let Some(next) = &s.next {
                let amounts: Vec<i64> = s.charges.iter().map(|c| c.amount).collect();
                let paid = usize::from(is_trial(&amounts));
                let dates: Vec<Date> = s.charges.iter().skip(paid).map(|c| c.on).collect();
                let day = usual_day(&dates);
                let mut on = Some(support::date_of(next)?);
                while let Some(d) = on.filter(|d| *d <= end) {
                    if d >= start {
                        out.push(entry(d, Certainty::Estimate, RenewalBasis::ObservedPattern));
                    }
                    on = step(d, s.cadence, day);
                }
            }
            if let Some(renews) = &s.renews {
                let d = support::date_of(renews)?;
                if d >= start && d <= end {
                    out.push(entry(d, Certainty::Confirmed, RenewalBasis::Contract));
                }
            }
        }
        out.sort_by(|a, b| a.date.cmp(&b.date).then(a.name.cmp(&b.name)));
        Ok(out)
    })
}

/// Op `contract_date_add`. Record a contract renewal date.
pub fn contract_date_add(ctx: &Ctx, req: ContractDateReq) -> ApiResult<RecurringSummary> {
    let renews = iso(support::date_of(&req.renews_on)?);
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        one(tx, biz.id, req.series_id)?;
        if renews < iso(biz.as_of) {
            return Err(ApiError::invalid(format!(
                "a renewal date cannot be before {}",
                crate::dates::spoken(biz.as_of, biz.as_of)
            )));
        }
        tx.execute(
            "UPDATE recurring_series SET contract_renews_on = ?1, note = COALESCE(?2, note)
             WHERE id = ?3",
            params![renews, req.note, req.series_id],
        )?;
        support::audit(
            tx,
            biz.id,
            "recurring.contract_date",
            ("recurring_series", req.series_id),
            json!({ "renews_on": renews }),
        )?;
        summary(tx, &biz, &one(tx, biz.id, req.series_id)?)
    })
}

/// Rows for the Recurring row sets, called by `transactions::rows_query`.
pub fn rows(conn: &Connection, req: &RowsQueryReq) -> ApiResult<RowPage> {
    let biz = Biz::load(conn, req.business_id)?;
    let RowSet::Recurring { series_id, kind } = &req.query else {
        return Err(ApiError::invalid("that row set does not belong to recurring charges"));
    };
    match series_id {
        Some(id) => {
            let s = one(conn, biz.id, *id)?;
            let title = format!("{} charges", s.name);
            support::page(conn, &biz, req, &title, &s.reason, occurrence_rows(&s))
        }
        None => {
            let rows: Vec<Row> = load(conn, biz.id, None)?
                .iter()
                .filter(|s| active(s) && kind.is_none_or(|k| k == kind_of(s)))
                .map(|s| {
                    let mut row = Row::new(
                        RefKind::RecurringSeries,
                        s.id,
                        s.next.clone(),
                        s.name.clone(),
                        monthly_equivalent(s.cadence, s.last),
                    );
                    row.category_id = s.category_id;
                    row.source_row_ids =
                        s.charges.last().map(|c| c.source_row_id).into_iter().collect();
                    row.basis = Some(format!(
                        "{} charge of {}, expressed per month. {}",
                        capital(cadence_str(s.cadence)),
                        biz.show(s.last),
                        s.reason
                    ));
                    row
                })
                .collect();
            support::page(
                conn,
                &biz,
                req,
                match kind {
                    Some(RecurringKind::Subscription) => "Subscriptions and services per month",
                    Some(RecurringKind::Obligation) => "Repeating obligations per month",
                    None => "Recurring charges per month",
                },
                "Each active recurring charge's latest amount expressed per month: weekly × \
                 52/12, biweekly × 26/12, quarterly / 3, annual / 12.",
                rows,
            )
        }
    }
}

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Price increases and trials that became paid plans.
pub fn findings(conn: &Connection, business_id: i64) -> ApiResult<Vec<Finding>> {
    let biz = Biz::load(conn, business_id)?;
    let mut out = Vec::new();
    for s in load(conn, biz.id, None)? {
        if s.classification == Classification::Canceled {
            continue;
        }
        let base = Finding {
            kind: "subscription_increase",
            fingerprint: String::new(),
            title: String::new(),
            summary: String::new(),
            subject_kind: RefKind::RecurringSeries,
            subject_id: s.id,
            category_id: s.category_id,
            cash_impact_minor: None,
            due_on: s.next.clone(),
        };
        if let Some(p) = price_step(&s.charges).filter(|p| s.last > p.previous)
            && kind_of(&s) == RecurringKind::Subscription
            && days_between(p.since, biz.as_of) <= 120
        {
            out.push(Finding {
                fingerprint: format!("subscription_increase:{}:{}", s.id, s.last),
                title: format!("{} went up", s.name),
                summary: format!(
                    "{} became {} from {}, {} more each charge.",
                    biz.show(p.previous),
                    biz.show(s.last),
                    short(p.since, biz.as_of),
                    biz.show(s.last - p.previous)
                ),
                cash_impact_minor: Some(s.last - p.previous),
                ..base.clone()
            });
        }
        let amounts: Vec<i64> = s.charges.iter().map(|c| c.amount).collect();
        if is_trial(&amounts) && days_between(s.charges[1].on, biz.as_of) <= 90 {
            out.push(Finding {
                kind: "trial_converted",
                fingerprint: format!("trial_converted:{}", s.id),
                title: format!("{} trial became a paid charge", s.name),
                summary: format!(
                    "{} trial on {}, then {} from {}.",
                    biz.show(amounts[0]),
                    short(s.charges[0].on, biz.as_of),
                    biz.show(amounts[1]),
                    short(s.charges[1].on, biz.as_of)
                ),
                cash_impact_minor: Some(s.last),
                ..base
            });
        }
    }
    Ok(out)
}
