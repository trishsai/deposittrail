//! Vendor bills, duplicates, credits, three-way match, price drift.
//!
//! Paid means a bank payment was observed (a confirmed bill payment); approving a bill pays
//! nothing. A probable duplicate is reported, never removed.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::{Value, json};

use crate::api::types::{
    Avail, BillDecideReq, BillDecision, BillDetail, BillDuplicateReq, BillFlag, BillLine, BillList,
    BillStatus, BillSummary, BillsListReq, BusinessIdReq, CreditRow, Decision, DecisionState,
    Drill, DuplicateGroup, DuplicateKind, IdReq, LineDifference, PdfFieldsReq, PriceChange,
    PricePoint, PriorBill, ProductImpact, ProductImpactReq, RecordRef, RefKind, ReorderRow,
    RowPage, RowSet, RowsQueryReq, Surcharge, ThreeWay, ThreeWayLine, ThreeWayReq, UsedIn,
};
use crate::context::Ctx;
use crate::dates::{add_days, days_between, iso, short, short_iso};
use crate::error::{ApiError, ApiResult};
use crate::money::{exponent, grouped};
use crate::recipes;
use crate::shared::{decode_cursor, encode_cursor, page_limit, source_refs};
use crate::support::{self, Biz, Finding, Row};

const MICRO: i128 = 1_000_000;

#[derive(Debug, Clone)]
struct Line {
    line_no: i64,
    kind: String,
    description: String,
    product: Option<i64>,
    sku: Option<String>,
    qty: Option<i64>,
    unit: Option<String>,
    pack: Option<i64>,
    pack_unit: Option<String>,
    unit_price: Option<i64>,
    total: i64,
    source_row_id: i64,
}

impl Line {
    /// What makes two lines "the same thing bought".
    fn key(&self) -> String {
        if let Some(p) = self.product {
            return format!("product:{p}");
        }
        if let Some(sku) = self.sku.as_deref().filter(|s| !s.is_empty()) {
            return format!("sku:{}", sku.to_uppercase());
        }
        // Without an identifier, ignore pack sizes written into the description.
        let words: Vec<String> = support::words(&self.description)
            .into_iter()
            .filter(|w| !w.chars().any(|c| c.is_ascii_digit()))
            .filter(|w| !["LB", "KG", "OZ", "CASE", "BAG", "BOX"].contains(&w.as_str()))
            .collect();
        format!("name:{}", words.join(" "))
    }

    fn base_unit(&self) -> String {
        let unit = if self.pack.is_some() { &self.pack_unit } else { &self.unit };
        unit.as_deref().map_or_else(|| "unit".into(), |u| u.trim().to_lowercase())
    }

    /// Quantity in base units, in millionths.
    fn base_quantity(&self) -> Option<i64> {
        let qty = self.qty.filter(|q| *q > 0)?;
        let pack = self.pack.filter(|p| *p > 0).unwrap_or(1_000_000);
        support::div_round(i128::from(qty) * i128::from(pack), MICRO)
    }

    /// Line total over base units, in millionths of a major unit.
    fn effective_unit_micro(&self, currency: &str) -> Option<i64> {
        let qty = self.qty.filter(|q| *q > 0)?;
        let pack = self.pack.filter(|p| *p > 0).unwrap_or(1_000_000);
        let scale = 10_i128.pow(exponent(currency));
        support::div_round(
            i128::from(self.total) * MICRO * MICRO * MICRO,
            scale * i128::from(qty) * i128::from(pack),
        )
    }

    /// Price of one ordered unit (a bag, a case), in millionths of a major unit.
    fn order_price_micro(&self, currency: &str) -> Option<i64> {
        let qty = self.qty.filter(|q| *q > 0)?;
        let scale = 10_i128.pow(exponent(currency));
        support::div_round(i128::from(self.total) * MICRO * MICRO, scale * i128::from(qty))
    }

    fn is_charge(&self) -> bool {
        matches!(self.kind.as_str(), "delivery" | "fuel_surcharge" | "surcharge")
            || (self.kind == "other" && self.description.to_uppercase().contains("SURCHARGE"))
    }
}

#[derive(Debug, Clone)]
struct Bill {
    id: i64,
    vendor: i64,
    vendor_name: String,
    number: Option<String>,
    issued: Date,
    due: Option<Date>,
    amount: i64,
    category: Option<i64>,
    stored: String,
    po: Option<i64>,
    source_row_id: i64,
    file_id: i64,
    paid: i64,
    /// The bill the owner said this one is a copy of. A copy counts nowhere.
    duplicate_of: Option<i64>,
    lines: Vec<Line>,
}

impl Bill {
    fn number_key(&self) -> Option<String> {
        self.number.as_deref().map(|n| support::words(n).concat()).filter(|k| !k.is_empty())
    }

    fn label(&self) -> String {
        self.number.clone().unwrap_or_else(|| format!("dated {}", self.issued))
    }

    fn status(&self) -> BillStatus {
        match self.stored.as_str() {
            "void" => BillStatus::Void,
            "disputed" => BillStatus::Disputed,
            _ if self.paid > 0 && self.paid >= self.amount => BillStatus::Paid,
            "paid" => BillStatus::Paid,
            _ if self.paid > 0 => BillStatus::Partial,
            "approved" => BillStatus::Approved,
            "scheduled" => BillStatus::Scheduled,
            _ => BillStatus::Received,
        }
    }

    /// Neither void nor marked as a copy of another bill.
    fn counts(&self) -> bool {
        self.stored != "void" && self.duplicate_of.is_none()
    }

    fn unpaid(&self) -> i64 {
        if self.duplicate_of.is_some() {
            return 0;
        }
        match self.status() {
            BillStatus::Void | BillStatus::Disputed | BillStatus::Paid => 0,
            _ => self.amount.saturating_sub(self.paid).max(0),
        }
    }
}

/// An outgoing bank payment.
#[derive(Debug, Clone)]
struct Payment {
    id: i64,
    on: Date,
    /// Positive.
    amount: i64,
    description: String,
    vendor: Option<i64>,
    card: bool,
    source_row_id: i64,
    /// Bills it is confirmed to pay.
    bills: Vec<i64>,
}

/// Everything about money out, loaded once per request.
struct Book {
    bills: Vec<Bill>,
    payments: Vec<Payment>,
    /// Vendor id to the normalised names it goes by.
    names: HashMap<i64, Vec<String>>,
    /// Bill id to the representative of its duplicate group.
    representative: HashMap<i64, i64>,
    duplicate_reasons: BTreeMap<i64, (i64, BTreeSet<String>)>,
}

fn load_bills(conn: &Connection, biz: &Biz) -> ApiResult<Vec<Bill>> {
    let mut lines: HashMap<i64, Vec<Line>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT bill_id, line_no, kind, description, product_id, sku, quantity_micro, unit,
                pack_size_micro, pack_unit, unit_price_micro, total_minor, source_row_id
         FROM vendor_bill_lines WHERE business_id = ?1 ORDER BY bill_id, line_no",
    )?;
    let mut rows = stmt.query([biz.id])?;
    while let Some(r) = rows.next()? {
        lines.entry(r.get(0)?).or_default().push(Line {
            line_no: r.get(1)?,
            kind: r.get(2)?,
            description: r.get(3)?,
            product: r.get(4)?,
            sku: r.get(5)?,
            qty: r.get(6)?,
            unit: r.get(7)?,
            pack: r.get(8)?,
            pack_unit: r.get(9)?,
            unit_price: r.get(10)?,
            total: r.get(11)?,
            source_row_id: r.get(12)?,
        });
    }
    let mut stmt = conn.prepare(
        "SELECT b.id, b.vendor_id, v.name, b.number, b.issued_on, b.due_on, b.amount_minor,
                b.category_id, b.status, b.po_id, b.source_row_id, s.source_file_id,
                COALESCE((SELECT SUM(p.amount_minor) FROM vendor_bill_payments p
                    LEFT JOIN match_groups g ON g.id = p.match_group_id
                    WHERE p.bill_id = b.id AND (p.match_group_id IS NULL
                        OR g.status IN ('auto_confirmed','approved'))), 0),
                (SELECT d.duplicate_of FROM bill_duplicate_marks d WHERE d.bill_id = b.id)
         FROM vendor_bills b
         JOIN vendors v ON v.id = b.vendor_id
         JOIN source_rows s ON s.id = b.source_row_id
         WHERE b.business_id = ?1 AND b.currency = ?2
         ORDER BY b.issued_on, b.id",
    )?;
    let mut rows = stmt.query(params![biz.id, biz.currency])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let id = r.get(0)?;
        let due: Option<String> = r.get(5)?;
        out.push(Bill {
            id,
            vendor: r.get(1)?,
            vendor_name: r.get(2)?,
            number: r.get(3)?,
            issued: support::date_of(&r.get::<_, String>(4)?)?,
            due: due.as_deref().map(support::date_of).transpose()?,
            amount: r.get(6)?,
            category: r.get(7)?,
            stored: r.get(8)?,
            po: r.get(9)?,
            source_row_id: r.get(10)?,
            file_id: r.get(11)?,
            paid: r.get(12)?,
            duplicate_of: r.get(13)?,
            lines: lines.remove(&id).unwrap_or_default(),
        });
    }
    Ok(out)
}

fn load_payments(conn: &Connection, biz: &Biz) -> ApiResult<Vec<Payment>> {
    let mut links: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT p.bank_transaction_id, p.bill_id FROM vendor_bill_payments p
         LEFT JOIN match_groups g ON g.id = p.match_group_id
         WHERE p.business_id = ?1
           AND (p.match_group_id IS NULL OR g.status IN ('auto_confirmed','approved')) ORDER BY p.id",
    )?;
    let mut rows = stmt.query([biz.id])?;
    while let Some(r) = rows.next()? {
        links.entry(r.get(0)?).or_default().push(r.get(1)?);
    }
    let mut stmt = conn.prepare(
        "SELECT t.id, t.posted_on, t.amount_minor, t.description_raw, t.vendor_id, a.kind,
                t.source_row_id
         FROM bank_transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.business_id = ?1 AND t.currency = ?2 AND t.amount_minor < 0
           AND COALESCE(c.kind, '') <> 'transfer'
         ORDER BY t.posted_on, t.id",
    )?;
    let mut rows = stmt.query(params![biz.id, biz.currency])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let id = r.get(0)?;
        out.push(Payment {
            id,
            on: support::date_of(&r.get::<_, String>(1)?)?,
            amount: r.get::<_, i64>(2)?.saturating_neg(),
            description: r.get(3)?,
            vendor: r.get(4)?,
            card: r.get::<_, String>(5)? == "credit_card",
            source_row_id: r.get(6)?,
            bills: links.remove(&id).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// Share of distinct (description, amount) lines the two bills have in common, in ppm.
fn line_similarity(a: &Bill, b: &Bill) -> Option<i64> {
    let set = |x: &Bill| -> BTreeSet<(String, i64)> {
        x.lines.iter().map(|l| (support::normalise(&l.description), l.total)).collect()
    };
    let (a, b) = (set(a), set(b));
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let shared = i64::try_from(a.intersection(&b).count()).ok()?;
    let all = i64::try_from(a.union(&b).count()).ok()?;
    support::ppm(shared, all)
}

/// Why two bills from one vendor look like the same bill, with a confidence.
fn same_bill(biz: &Biz, a: &Bill, b: &Bill) -> Option<(i64, String)> {
    let days = days_between(a.issued, b.issued).abs();
    let files = if a.file_id == b.file_id { "in the same file" } else { "in different files" };
    match (a.number_key(), b.number_key()) {
        (Some(x), Some(y)) if x == y => Some(if a.amount == b.amount {
            (
                970_000,
                format!(
                    "Same vendor, invoice number {x} and amount {}, {files}.",
                    biz.show(a.amount)
                ),
            )
        } else {
            (
                700_000,
                format!(
                    "Same vendor and invoice number {x}, but {} against {}, {files}.",
                    biz.show(a.amount),
                    biz.show(b.amount)
                ),
            )
        }),
        // Different numbers are normally different bills.
        (Some(_), Some(_)) => None,
        _ => {
            let similar = line_similarity(a, b);
            (a.amount == b.amount
                && days <= 3
                && a.file_id != b.file_id
                && similar.is_none_or(|s| s >= 800_000))
            .then(|| {
                let lines = similar.map_or_else(
                    || "no lines to compare".to_string(),
                    |s| format!("{} of lines alike", support::pct(s)),
                );
                (
                    if similar.is_some() { 800_000 } else { 650_000 },
                    format!(
                        "Same vendor and amount {}, dated {} apart, {lines}; one has no readable \
                         invoice number.",
                        biz.show(a.amount),
                        crate::dates::counted(days, "day", "days")
                    ),
                )
            })
        }
    }
}

impl Book {
    fn load(conn: &Connection, biz: &Biz) -> ApiResult<Self> {
        let bills = load_bills(conn, biz)?;
        let payments = load_payments(conn, biz)?;
        let mut names: HashMap<i64, Vec<String>> = HashMap::new();
        let mut stmt = conn.prepare(
            "SELECT id, name FROM vendors WHERE business_id = ?1
             UNION ALL SELECT vendor_id, alias FROM vendor_aliases WHERE business_id = ?1 ORDER BY 1, 2",
        )?;
        let mut rows = stmt.query([biz.id])?;
        while let Some(r) = rows.next()? {
            let name: String = r.get(1)?;
            let entry = names.entry(r.get(0)?).or_default();
            entry.push(support::normalise(&name));
            entry.push(crate::recurring::merchant_key(&name));
        }

        // Group duplicates: union-find over bill positions.
        let mut parent: Vec<usize> = (0..bills.len()).collect();
        fn root(parent: &[usize], mut i: usize) -> usize {
            while parent[i] != i {
                i = parent[i];
            }
            i
        }
        let mut by_vendor: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
        for (i, b) in bills.iter().enumerate().filter(|(_, b)| b.counts()) {
            by_vendor.entry(b.vendor).or_default().push(i);
        }
        let mut candidates = Vec::new();
        for group in by_vendor.values() {
            // Only bills sharing a number or an amount can match.
            let mut buckets: BTreeMap<(Option<String>, i64), Vec<usize>> = BTreeMap::new();
            for &i in group {
                buckets.entry((None, bills[i].amount)).or_default().push(i);
                if let Some(n) = bills[i].number_key() {
                    buckets.entry((Some(n), 0)).or_default().push(i);
                }
            }
            for members in buckets.values() {
                for (n, &i) in members.iter().enumerate() {
                    for &j in &members[n + 1..] {
                        if let Some(found) = same_bill(biz, &bills[i], &bills[j]) {
                            candidates.push((i, j, found));
                        }
                    }
                }
            }
        }
        // Strongest first. A copy without a readable number must not join two bills that
        // carry different numbers.
        candidates.sort_by_key(|c| (std::cmp::Reverse(c.2.0), c.0, c.1));
        let mut numbers: Vec<Option<String>> = bills.iter().map(Bill::number_key).collect();
        let mut pairs = Vec::new();
        for (i, j, found) in candidates {
            let (a, b) = (root(&parent, i), root(&parent, j));
            if numbers[a].is_some() && numbers[b].is_some() && numbers[a] != numbers[b] {
                continue;
            }
            let merged = numbers[a].take().or_else(|| numbers[b].take());
            numbers[a.min(b)] = merged;
            parent[a.max(b)] = a.min(b);
            pairs.push((i, found));
        }
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..bills.len() {
            groups.entry(root(&parent, i)).or_default().push(i);
        }
        let mut representative = HashMap::new();
        let mut rep_of_root = HashMap::new();
        for (r, members) in &groups {
            // The copy with a payment stands for the group, else the first imported.
            let rep = members
                .iter()
                .map(|&i| &bills[i])
                .min_by_key(|b| (b.paid == 0, b.id))
                .map_or(0, |b| b.id);
            rep_of_root.insert(*r, rep);
            for &i in members {
                representative.insert(bills[i].id, rep);
            }
        }
        let mut duplicate_reasons: BTreeMap<i64, (i64, BTreeSet<String>)> = BTreeMap::new();
        for (i, (confidence, reason)) in pairs {
            let rep = rep_of_root.get(&root(&parent, i)).copied().unwrap_or_default();
            let entry = duplicate_reasons.entry(rep).or_default();
            entry.0 = entry.0.max(confidence);
            entry.1.insert(reason);
        }
        Ok(Self { bills, payments, names, representative, duplicate_reasons })
    }

    fn bill(&self, id: i64) -> ApiResult<&Bill> {
        self.bills.iter().find(|b| b.id == id).ok_or_else(|| ApiError::not_found("that bill"))
    }

    /// Bills with duplicate copies left out.
    fn distinct(&self) -> impl Iterator<Item = &Bill> {
        self.bills.iter().filter(|b| b.counts() && self.representative.get(&b.id) == Some(&b.id))
    }

    fn pays_vendor(&self, p: &Payment, vendor: i64) -> bool {
        if p.vendor == Some(vendor) {
            return true;
        }
        let text = format!(" {} ", support::normalise(&p.description));
        self.names.get(&vendor).is_some_and(|names| {
            names.iter().any(|n| !n.is_empty() && text.contains(&format!(" {n} ")))
        })
    }

    /// Vendor and amount where more payments left the bank than there were bills.
    fn paid_twice(&self) -> Vec<(Vec<&Bill>, Vec<&Payment>)> {
        let mut groups: BTreeMap<(i64, i64), Vec<&Bill>> = BTreeMap::new();
        for b in self.distinct().filter(|b| b.amount > 0) {
            groups.entry((b.vendor, b.amount)).or_default().push(b);
        }
        let mut out = Vec::new();
        for ((vendor, amount), bills) in groups {
            let ids: BTreeSet<i64> = self
                .bills
                .iter()
                .filter(|b| bills.iter().any(|x| self.representative.get(&b.id) == Some(&x.id)))
                .map(|b| b.id)
                .collect();
            let payments: Vec<&Payment> = self
                .payments
                .iter()
                .filter(|p| p.amount == amount)
                .filter(|p| {
                    let linked = p.bills.iter().any(|b| ids.contains(b));
                    let near = bills.iter().any(|b| {
                        let from = add_days(b.issued, -7).unwrap_or(b.issued);
                        let due = b.due.unwrap_or(b.issued).max(b.issued);
                        let to = add_days(due, 45).unwrap_or(due);
                        p.on >= from && p.on <= to
                    });
                    linked || (p.bills.is_empty() && near && self.pays_vendor(p, vendor))
                })
                .collect();
            if payments.len() > bills.len() {
                out.push((bills, payments));
            }
        }
        out
    }

    /// Same amount and text on the card within a day.
    fn card_repeats(&self) -> Vec<Vec<&Payment>> {
        let mut groups: BTreeMap<(i64, String), Vec<&Payment>> = BTreeMap::new();
        for p in self.payments.iter().filter(|p| p.card) {
            groups.entry((p.amount, support::normalise(&p.description))).or_default().push(p);
        }
        let mut out = Vec::new();
        for list in groups.into_values() {
            let mut run: Vec<&Payment> = Vec::new();
            for p in list {
                if run.last().is_some_and(|last| days_between(last.on, p.on) > 1) {
                    if run.len() > 1 {
                        out.push(std::mem::take(&mut run));
                    }
                    run.clear();
                }
                run.push(p);
            }
            if run.len() > 1 {
                out.push(run);
            }
        }
        out
    }
}

fn bill_row(b: &Bill, amount: i64) -> Row {
    let mut row = Row::new(
        RefKind::VendorBill,
        b.id,
        Some(iso(b.due.unwrap_or(b.issued))),
        format!("Bill {}", b.label()),
        amount,
    )
    .party(b.vendor_name.clone())
    .source(b.source_row_id);
    row.category_id = b.category;
    row
}

fn payment_row(p: &Payment) -> Row {
    Row::new(RefKind::BankTransaction, p.id, Some(iso(p.on)), p.description.clone(), p.amount)
        .source(p.source_row_id)
}

struct Credit {
    id: i64,
    vendor: i64,
    vendor_name: String,
    number: Option<String>,
    issued: Date,
    amount: i64,
    applied: i64,
    reason: Option<String>,
}

/// Credits not applied and not visible in any later bill, payment or refund.
fn outstanding_credits(conn: &Connection, biz: &Biz, book: &Book) -> ApiResult<Vec<Credit>> {
    let credits: Vec<Credit> = {
        let mut stmt = conn.prepare(
            "SELECT c.id, c.vendor_id, v.name, c.number, c.issued_on, c.amount_minor,
                    c.applied_minor, c.reason
             FROM vendor_credits c JOIN vendors v ON v.id = c.vendor_id
             WHERE c.business_id = ?1 AND c.currency = ?2 AND c.status <> 'applied'
             ORDER BY c.issued_on, c.id",
        )?;
        let mut rows = stmt.query(params![biz.id, biz.currency])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(Credit {
                id: r.get(0)?,
                vendor: r.get(1)?,
                vendor_name: r.get(2)?,
                number: r.get(3)?,
                issued: support::date_of(&r.get::<_, String>(4)?)?,
                amount: r.get(5)?,
                applied: r.get(6)?,
                reason: r.get(7)?,
            });
        }
        out
    };
    // The bank may show money back from the vendor.
    let refunds: Vec<(Date, i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT posted_on, amount_minor, description_raw FROM bank_transactions
             WHERE business_id = ?1 AND amount_minor > 0 ORDER BY posted_on, id",
        )?;
        let mut rows = stmt.query([biz.id])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push((support::date_of(&r.get::<_, String>(0)?)?, r.get(1)?, r.get(2)?));
        }
        out
    };
    Ok(credits
        .into_iter()
        .filter(|c| {
            let left = c.amount.saturating_sub(c.applied);
            if left <= 0 {
                return false;
            }
            let number = c.number.as_deref().map(|n| support::words(n).concat());
            let mut later =
                book.distinct().filter(|b| b.vendor == c.vendor && b.issued >= c.issued);
            let used = later.any(|b| {
                // Taken off a later bill, or a later bill paid short by exactly the credit.
                b.lines.iter().any(|l| {
                    l.total < 0
                        && (l.total.saturating_neg() == left
                            || number.as_deref().is_some_and(|n| {
                                !n.is_empty() && support::words(&l.description).concat().contains(n)
                            }))
                }) || (b.paid > 0 && b.amount.saturating_sub(b.paid) == left)
            });
            let refunded = refunds.iter().any(|(on, amount, text)| {
                *on >= c.issued && *amount == left && {
                    let p = Payment {
                        id: 0,
                        on: *on,
                        amount: left,
                        description: text.clone(),
                        vendor: None,
                        card: false,
                        source_row_id: 0,
                        bills: Vec::new(),
                    };
                    book.pays_vendor(&p, c.vendor)
                }
            });
            !used && !refunded
        })
        .collect())
}

/// One point in the price history of something bought from a vendor.
#[derive(Debug, Clone)]
struct Price {
    bill: i64,
    on: Date,
    description: String,
    product: Option<i64>,
    base_unit: String,
    unit_micro: i64,
    order_price_micro: i64,
    order_unit: Option<String>,
    pack: Option<i64>,
    base_quantity: i64,
    /// One of something, alone on its bill: it may be the bill's total rather than a price.
    lump: bool,
}

/// (vendor, item key, base unit) to every line that bought it, oldest first. Duplicate copies are
/// skipped.
fn purchases<'a>(
    biz: &Biz,
    book: &'a Book,
) -> BTreeMap<(i64, String, String), (&'a str, Vec<Price>)> {
    let mut out: BTreeMap<(i64, String, String), (&str, Vec<Price>)> = BTreeMap::new();
    for b in book.distinct() {
        let goods = |l: &&Line| {
            l.kind == "item"
                && l.total > 0
                && crate::ingest::write::line_kind(None, &l.description) == "item"
        };
        for l in b.lines.iter().filter(goods) {
            let (Some(unit_micro), Some(order_price_micro), Some(base_quantity)) = (
                l.effective_unit_micro(&biz.currency),
                l.order_price_micro(&biz.currency),
                l.base_quantity(),
            ) else {
                continue;
            };
            out.entry((b.vendor, l.key(), l.base_unit()))
                .or_insert_with(|| (b.vendor_name.as_str(), Vec::new()))
                .1
                .push(Price {
                    bill: b.id,
                    on: b.issued,
                    description: l.description.clone(),
                    product: l.product,
                    base_unit: l.base_unit(),
                    unit_micro,
                    order_price_micro,
                    order_unit: l.unit.clone(),
                    pack: l.pack,
                    base_quantity,
                    lump: b.lines.len() == 1 && l.qty == Some(1_000_000),
                });
        }
    }
    for (_, list) in out.values_mut() {
        list.sort_by_key(|p| (p.on, p.bill));
    }
    out
}

/// [`purchases`] without the lines whose price may be a total.
fn price_history<'a>(
    biz: &Biz,
    book: &'a Book,
) -> BTreeMap<(i64, String, String), (&'a str, Vec<Price>)> {
    let mut out = purchases(biz, book);
    for (_, list) in out.values_mut() {
        // Something normally bought several at a time: a lone "1" cannot be told apart from
        // a total, so it is not compared.
        let several = |p: &Price| !p.lump && p.base_quantity > p.pack.unwrap_or(1_000_000);
        if list.iter().any(several) {
            list.retain(|p| !p.lump);
        }
    }
    out
}

/// A unit price in major units with four decimals.
fn unit_text(micro: i64) -> String {
    let v = support::div_round(i128::from(micro), 100).unwrap_or(0);
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    format!("{sign}{}.{:04}", a / 10_000, a % 10_000)
}

/// A price in millionths of a major unit, rounded to the currency's smallest unit.
fn minor_of(biz: &Biz, micro: i64) -> i64 {
    let scale = 10_i128.pow(exponent(&biz.currency));
    support::div_round(i128::from(micro) * scale, MICRO).unwrap_or(0)
}

/// A unit price as money with two to four decimals: "$0.57", "$0.6477".
fn price_text(biz: &Biz, micro: i64) -> String {
    let ten_thousandths = support::div_round(i128::from(micro), 100).unwrap_or(0);
    if ten_thousandths % 100 == 0 {
        return biz.money(ten_thousandths / 100).to_string();
    }
    let a = ten_thousandths.unsigned_abs();
    let digits = format!("{:04}", a % 10_000);
    let whole = biz.money(i64::try_from(a / 10_000 * 100).unwrap_or(0)).to_string();
    let whole = whole.trim_end_matches(".00");
    format!("{whole}.{}", digits.trim_end_matches('0'))
}

/// "$28.50 for a 50 lb bag is $0.57 per lb. The same price for 44 lb is $0.6477 per lb, 13.6%
/// more."
fn price_sentence(biz: &Biz, before: &Price, after: &Price, change_ppm: i64) -> String {
    let count = |v: i64| {
        let text = format!("{}.{:06}", v / 1_000_000, (v % 1_000_000).abs());
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let order = |p: &Price| p.order_unit.clone().unwrap_or_else(|| "item".into()).to_lowercase();
    let cost = |p: &Price| biz.money(minor_of(biz, p.order_price_micro));
    let per = |p: &Price| format!("{} per {}", price_text(biz, p.unit_micro), p.base_unit);
    let what = |p: &Price| match p.pack {
        Some(v) if order(p) != p.base_unit => {
            format!("{} for a {} {} {}", cost(p), count(v), p.base_unit, order(p))
        }
        _ => format!("{} per {}", cost(p), order(p)),
    };
    let tenths = support::div_round(i128::from(change_ppm.unsigned_abs()), 1_000).unwrap_or(0);
    let more = if change_ppm < 0 { "less" } else { "more" };
    let percent = format!("{}.{}% {more}", tenths / 10, tenths % 10);
    match (before.pack, after.pack) {
        (Some(a), Some(b)) if a != b && before.order_price_micro == after.order_price_micro => {
            format!(
                "{} is {}. The same price for {} {} is {}, {percent}.",
                what(before),
                per(before),
                count(b),
                after.base_unit,
                per(after)
            )
        }
        _ if what(before).ends_with(&format!("per {}", before.base_unit)) => {
            format!("It was {}. It is now {}, {percent}.", per(before), per(after))
        }
        _ => format!(
            "{} is {}. {} is {}, {percent}.",
            what(before),
            per(before),
            what(after),
            per(after)
        ),
    }
}

/// Money per month at the billed quantities of the last 90 days.
fn monthly_impact(biz: &Biz, history: &[Price], diff_micro: i64) -> (i64, Option<i64>) {
    let from = add_days(biz.as_of, -89).unwrap_or(biz.as_of);
    let recent: i64 = history
        .iter()
        .filter(|p| p.on >= from && p.on <= biz.as_of)
        .fold(0, |a, p| a.saturating_add(p.base_quantity));
    let per_month = support::div_round(i128::from(recent), 3).unwrap_or(0);
    let scale = 10_i128.pow(exponent(&biz.currency));
    let money = (recent > 0)
        .then(|| {
            support::div_round(
                i128::from(diff_micro) * i128::from(recent) * scale,
                3 * MICRO * MICRO,
            )
        })
        .flatten();
    (per_month, money)
}

fn price_changes_in(biz: &Biz, book: &Book) -> Vec<PriceChange> {
    let mut out = Vec::new();
    for ((vendor, _, _), (vendor_name, history)) in price_history(biz, book) {
        let Some(current) = history.last() else { continue };
        let Some(before) = history.iter().rposition(|p| p.unit_micro != current.unit_micro) else {
            continue;
        };
        let previous = &history[before];
        let first_new = &history[before + 1];
        let diff = current.unit_micro.saturating_sub(previous.unit_micro);
        let Some(change_ppm) = support::ppm(diff, previous.unit_micro) else { continue };
        let hidden = diff > 0
            && matches!((previous.pack, current.pack), (Some(a), Some(b)) if b < a)
            && current.order_price_micro <= previous.order_price_micro;
        let calculation = price_sentence(biz, previous, first_new, change_ppm);
        let point = |p: &Price| PricePoint {
            bill: RecordRef { kind: RefKind::VendorBill, id: p.bill },
            date: iso(p.on),
            price: biz.money(minor_of(biz, p.order_price_micro)),
            order_unit: p.order_unit.clone(),
            pack_micro: p.pack,
            base_unit: p.base_unit.clone(),
            unit_price_micro: p.unit_micro,
        };
        out.push(PriceChange {
            vendor: RecordRef { kind: RefKind::Vendor, id: vendor },
            vendor_name: vendor_name.to_string(),
            product: current.product.map(|id| RecordRef { kind: RefKind::Product, id }),
            description: current.description.clone(),
            base_unit: current.base_unit.clone(),
            previous_unit_micro: previous.unit_micro,
            current_unit_micro: current.unit_micro,
            change_ppm,
            previous_pack_micro: previous.pack,
            current_pack_micro: current.pack,
            hidden_by_pack_change: hidden,
            before: point(previous),
            after: point(first_new),
            first_bill: RecordRef { kind: RefKind::VendorBill, id: previous.bill },
            latest_bill: RecordRef { kind: RefKind::VendorBill, id: current.bill },
            monthly_impact: monthly_impact(biz, &history, diff).1.map(|m| biz.money(m)),
            calculation,
            bills_total: biz.money(
                history[before..]
                    .iter()
                    .filter_map(|p| book.bill(p.bill).ok())
                    .map(|b| b.amount)
                    .sum(),
            ),
            drill: Drill::rows(
                biz.id,
                RowSet::Bills { ids: history[before..].iter().map(|p| p.bill).collect() },
            ),
        });
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.change_ppm));
    out
}

/// One vendor's extra charge, bill by bill.
fn charge_rows(
    conn: &Connection,
    biz: &Biz,
    req: &RowsQueryReq,
    vendor: i64,
    name: &str,
) -> ApiResult<RowPage> {
    let book = Book::load(conn, biz)?;
    let wanted = support::normalise(name);
    let mut lines = Vec::new();
    for b in book.distinct().filter(|b| b.vendor == vendor) {
        for l in b.lines.iter().filter(|l| {
            l.is_charge() && l.total > 0 && support::normalise(&l.description) == wanted
        }) {
            let mut line = crate::transactions::Line::new(
                RefKind::VendorBill,
                b.id,
                l.description.clone(),
                -l.total,
            );
            line.date = Some(iso(b.issued));
            line.counterparty = Some(b.vendor_name.clone());
            line.source_row_id = Some(l.source_row_id);
            lines.push(line);
        }
    }
    let shown = crate::cash::Biz::load(conn, biz.id)?;
    crate::transactions::page_lines(conn, &shown, name, None, lines, req)
}

fn surcharges_in(biz: &Biz, book: &Book) -> Vec<Surcharge> {
    let mut groups: BTreeMap<(i64, String), Vec<(&Bill, &Line)>> = BTreeMap::new();
    for b in book.distinct() {
        for l in b.lines.iter().filter(|l| l.is_charge() && l.total > 0) {
            groups.entry((b.vendor, support::normalise(&l.description))).or_default().push((b, l));
        }
    }
    let recent = add_days(biz.as_of, -89).unwrap_or(biz.as_of);
    let mut out = Vec::new();
    for ((vendor, _), mut list) in groups {
        list.sort_by_key(|(b, _)| (b.issued, b.id));
        let (Some(first), Some(latest)) = (list.first().copied(), list.last().copied()) else {
            continue;
        };
        let is_new = first.0.issued >= recent
            && book.distinct().any(|b| b.vendor == vendor && b.issued < first.0.issued);
        let change_ppm = list
            .iter()
            .rev()
            .find(|(_, l)| l.total != latest.1.total)
            .and_then(|(_, l)| support::ppm(latest.1.total - l.total, l.total));
        if !is_new && change_ppm.is_none() {
            continue;
        }
        out.push(Surcharge {
            charged_total: biz.money(list.iter().map(|(_, l)| l.total).sum()),
            vendor: RecordRef { kind: RefKind::Vendor, id: vendor },
            vendor_name: first.0.vendor_name.clone(),
            name: latest.1.description.clone(),
            amount: biz.money(latest.1.total),
            first_seen: iso(first.0.issued),
            is_new,
            change_ppm,
            drill: Drill::rows(
                biz.id,
                RowSet::Charges { vendor_id: vendor, name: latest.1.description.clone() },
            ),
        });
    }
    out
}

struct OrderLine {
    id: i64,
    line: Line,
    received: i64,
    has_receipt: bool,
}

struct Comparison {
    po: i64,
    receiving: Vec<i64>,
    lines: Vec<ThreeWayLine>,
    total_difference: i64,
    quantity_mismatch: bool,
}

enum Compared {
    Ready(Comparison),
    Missing(&'static str, &'static str),
}

/// The purchase order for a bill: its own link, or that of another copy of the same number.
fn order_of(book: &Book, bill: &Bill) -> Option<i64> {
    bill.po.or_else(|| {
        let key = bill.number_key()?;
        book.bills
            .iter()
            .find(|b| {
                b.vendor == bill.vendor && b.number_key().as_ref() == Some(&key) && b.po.is_some()
            })
            .and_then(|b| b.po)
    })
}

/// The copy of a bill with the most detail.
fn detailed<'a>(book: &'a Book, bill: &'a Bill) -> &'a Bill {
    if !bill.lines.is_empty() {
        return bill;
    }
    let rep = book.representative.get(&bill.id);
    book.bills
        .iter()
        .filter(|b| book.representative.get(&b.id) == rep)
        .max_by_key(|b| b.lines.len())
        .unwrap_or(bill)
}

fn compare_three_way(
    conn: &Connection,
    biz: &Biz,
    book: &Book,
    bill: &Bill,
) -> ApiResult<Compared> {
    let Some(po) = order_of(book, bill) else {
        return Ok(Compared::Missing(
            "No purchase order is linked to this bill.",
            "A purchase order list that includes this order",
        ));
    };
    let mut order: Vec<OrderLine> = conn
        .prepare(
            "SELECT id, line_no, description, product_id, sku, quantity_micro, unit,
                    pack_size_micro, unit_price_micro, total_minor, source_row_id
             FROM purchase_order_lines WHERE po_id = ?1 AND business_id = ?2 ORDER BY line_no",
        )?
        .query_map([po, biz.id], |r| {
            Ok(OrderLine {
                id: r.get(0)?,
                line: Line {
                    line_no: r.get(1)?,
                    kind: "item".into(),
                    description: r.get(2)?,
                    product: r.get(3)?,
                    sku: r.get(4)?,
                    qty: Some(r.get(5)?),
                    unit: r.get(6)?,
                    pack: r.get(7)?,
                    pack_unit: None,
                    unit_price: r.get(8)?,
                    total: r.get::<_, Option<i64>>(9)?.unwrap_or(0),
                    source_row_id: r.get(10)?,
                },
                received: 0,
                has_receipt: false,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut receiving = BTreeSet::new();
    let mut receipt_sources: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT r.id, l.po_line_id, l.product_id, l.sku, l.description, l.quantity_micro,
                l.source_row_id
         FROM receiving_records r JOIN receiving_lines l ON l.receiving_id = r.id
         WHERE r.po_id = ?1 AND r.business_id = ?2 ORDER BY r.received_on, l.line_no",
    )?;
    let mut rows = stmt.query([po, biz.id])?;
    while let Some(r) = rows.next()? {
        receiving.insert(r.get::<_, i64>(0)?);
        let po_line: Option<i64> = r.get(1)?;
        let product: Option<i64> = r.get(2)?;
        let sku: Option<String> = r.get(3)?;
        let description: String = r.get(4)?;
        let found = order.iter_mut().find(|o| {
            po_line == Some(o.id)
                || (po_line.is_none()
                    && ((product.is_some() && o.line.product == product)
                        || (sku.is_some() && o.line.sku == sku)
                        || support::normalise(&o.line.description)
                            == support::normalise(&description)))
        });
        if let Some(o) = found {
            o.received = o.received.saturating_add(r.get(5)?);
            o.has_receipt = true;
            receipt_sources.entry(o.id).or_default().push(r.get(6)?);
        }
    }
    if receiving.is_empty() {
        return Ok(Compared::Missing(
            "Nothing records what was received against this order.",
            "A receiving record for the order",
        ));
    }

    let billed = detailed(book, bill);
    let mut used = BTreeSet::new();
    let mut lines = Vec::new();
    let mut total = 0_i64;
    let mut quantity_mismatch = false;
    let qty_text = |v: i64| {
        support::div_round(i128::from(v), 10_000).map_or_else(String::new, |h| {
            if h % 100 == 0 {
                format!("{}", h / 100)
            } else {
                format!("{}.{:02}", h / 100, h % 100)
            }
        })
    };
    let scale = 10_i128.pow(exponent(&biz.currency));
    let money = |qty_micro: i64, price_micro: i64| {
        support::div_round(i128::from(qty_micro) * i128::from(price_micro) * scale, MICRO * MICRO)
            .unwrap_or(0)
    };
    for o in &order {
        let mine = billed.lines.iter().enumerate().find(|(i, l)| {
            !used.contains(i)
                && l.kind == "item"
                && ((l.product.is_some() && l.product == o.line.product)
                    || (l.sku.is_some() && l.sku == o.line.sku)
                    || support::normalise(&l.description)
                        == support::normalise(&o.line.description))
        });
        let mut differences = Vec::new();
        let line = mine.map(|(i, l)| {
            used.insert(i);
            l
        });
        let billed_qty = line.and_then(|l| l.qty);
        let bill_price = line.and_then(|l| l.order_price_micro(&biz.currency));
        let po_price = o.line.unit_price.or_else(|| o.line.order_price_micro(&biz.currency));
        let received = if o.has_receipt { o.received } else { 0 };
        match (line, billed_qty) {
            (Some(l), Some(q)) => {
                let price = bill_price.or(l.unit_price).unwrap_or(0);
                if q != received {
                    quantity_mismatch = true;
                    let amount = money(q.saturating_sub(received), price);
                    total = total.saturating_add(amount);
                    differences.push(LineDifference {
                        kind: "quantity".into(),
                        text: format!(
                            "Billed {} but {} received.",
                            qty_text(q),
                            qty_text(received)
                        ),
                        amount: Some(biz.money(amount)),
                    });
                }
                if o.line.qty.is_some_and(|ordered| ordered != received) {
                    differences.push(LineDifference {
                        kind: "delivery".into(),
                        text: format!(
                            "Ordered {} but {} received.",
                            qty_text(o.line.qty.unwrap_or(0)),
                            qty_text(received)
                        ),
                        amount: None,
                    });
                }
                if let Some(ordered_price) = po_price
                    && ordered_price != price
                {
                    let amount = money(q, price.saturating_sub(ordered_price));
                    total = total.saturating_add(amount);
                    differences.push(LineDifference {
                        kind: "unit_price".into(),
                        text: format!(
                            "Billed at {} each; the order said {}.",
                            unit_text(price),
                            unit_text(ordered_price)
                        ),
                        amount: Some(biz.money(amount)),
                    });
                }
                if let (Some(a), Some(b)) = (o.line.pack, l.pack)
                    && a != b
                {
                    differences.push(LineDifference {
                        kind: "pack_size".into(),
                        text: format!(
                            "Pack size billed {} against {} ordered.",
                            qty_text(b),
                            qty_text(a)
                        ),
                        amount: None,
                    });
                }
            }
            _ => differences.push(LineDifference {
                kind: "not_billed".into(),
                text: "Ordered, but not on the bill.".into(),
                amount: None,
            }),
        }
        let mut ids = vec![o.line.source_row_id];
        ids.extend(receipt_sources.get(&o.id).into_iter().flatten());
        ids.extend(line.map(|l| l.source_row_id));
        lines.push(ThreeWayLine {
            description: o.line.description.clone(),
            ordered_qty_micro: o.line.qty,
            received_qty_micro: o.has_receipt.then_some(o.received),
            billed_qty_micro: billed_qty,
            po_unit_price_micro: po_price,
            bill_unit_price_micro: bill_price,
            differences,
            sources: source_refs(conn, &ids)?.into_values().collect(),
        });
    }
    for (i, l) in billed.lines.iter().enumerate() {
        if used.contains(&i) {
            continue;
        }
        total = total.saturating_add(l.total);
        let kind = match l.kind.as_str() {
            "item" => "not_ordered",
            "tax" => "tax",
            "delivery" => "delivery",
            "discount" => "discount",
            _ => "surcharge",
        };
        lines.push(ThreeWayLine {
            description: l.description.clone(),
            ordered_qty_micro: None,
            received_qty_micro: None,
            billed_qty_micro: l.qty,
            po_unit_price_micro: None,
            bill_unit_price_micro: l.order_price_micro(&biz.currency),
            differences: vec![LineDifference {
                kind: kind.into(),
                text: "On the bill but not on the order.".into(),
                amount: Some(biz.money(l.total)),
            }],
            sources: source_refs(conn, &[l.source_row_id])?.into_values().collect(),
        });
    }
    Ok(Compared::Ready(Comparison {
        po,
        receiving: receiving.into_iter().collect(),
        lines,
        total_difference: total,
        quantity_mismatch,
    }))
}

/// What the flags on every bill are worked out from.
struct Flags {
    paid_twice: BTreeSet<i64>,
    price_up: BTreeSet<i64>,
    new_charge: BTreeSet<i64>,
    quantity: BTreeSet<i64>,
    credit_vendors: BTreeSet<i64>,
    unconfirmed_files: BTreeSet<i64>,
}

impl Flags {
    fn load(conn: &Connection, biz: &Biz, book: &Book) -> ApiResult<Self> {
        let paid_twice =
            book.paid_twice().iter().flat_map(|(bills, _)| bills.iter().map(|b| b.id)).collect();
        let price_up = price_changes_in(biz, book)
            .iter()
            .filter(|c| c.change_ppm > 0)
            .map(|c| c.first_bill.id)
            .collect();
        let new_names: BTreeSet<(i64, String, String)> = surcharges_in(biz, book)
            .into_iter()
            .filter(|s| s.is_new)
            .map(|s| (s.vendor.id, support::normalise(&s.name), s.first_seen))
            .collect();
        let new_charge = book
            .distinct()
            .filter(|b| {
                b.lines.iter().any(|l| {
                    new_names.contains(&(
                        b.vendor,
                        support::normalise(&l.description),
                        iso(b.issued),
                    ))
                })
            })
            .map(|b| b.id)
            .collect();
        let mut quantity = BTreeSet::new();
        for b in book.bills.iter().filter(|b| b.counts() && order_of(book, b).is_some()) {
            if let Compared::Ready(c) = compare_three_way(conn, biz, book, b)?
                && c.quantity_mismatch
            {
                quantity.insert(b.id);
            }
        }
        let credit_vendors =
            outstanding_credits(conn, biz, book)?.iter().map(|c| c.vendor).collect();
        let unconfirmed_files = conn
            .prepare(
                "SELECT DISTINCT source_file_id FROM pdf_fields
                 WHERE business_id = ?1 AND status = 'unconfirmed' AND affects IS NOT NULL ORDER BY source_file_id",
            )?
            .query_map([biz.id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(Self { paid_twice, price_up, new_charge, quantity, credit_vendors, unconfirmed_files })
    }

    fn of(&self, biz: &Biz, book: &Book, b: &Bill) -> Vec<BillFlag> {
        let mut out = Vec::new();
        let rep = book.representative.get(&b.id).copied().unwrap_or(b.id);
        if book.duplicate_reasons.contains_key(&rep) {
            out.push(BillFlag::PossibleDuplicate);
        }
        let checks = [
            (self.paid_twice.contains(&b.id), BillFlag::PaidTwice),
            (self.price_up.contains(&b.id), BillFlag::PriceIncrease),
            (self.new_charge.contains(&b.id), BillFlag::NewSurcharge),
            (self.quantity.contains(&b.id), BillFlag::QuantityMismatch),
            (
                b.unpaid() > 0 && self.credit_vendors.contains(&b.vendor),
                BillFlag::CreditOutstanding,
            ),
            (b.unpaid() > 0 && b.due.is_some_and(|d| d < biz.as_of), BillFlag::Overdue),
            (self.unconfirmed_files.contains(&b.file_id), BillFlag::NeedsConfirmation),
        ];
        out.extend(checks.into_iter().filter(|c| c.0).map(|c| c.1));
        out
    }
}

fn bill_summary(
    conn: &Connection,
    biz: &Biz,
    book: &Book,
    flags: &Flags,
    b: &Bill,
) -> ApiResult<BillSummary> {
    Ok(BillSummary {
        r#ref: RecordRef { kind: RefKind::VendorBill, id: b.id },
        vendor: RecordRef { kind: RefKind::Vendor, id: b.vendor },
        vendor_name: b.vendor_name.clone(),
        number: b.number.clone(),
        issued_on: Some(iso(b.issued)),
        due_on: b.due.map(iso),
        amount: biz.money(b.amount),
        paid: biz.money(b.paid),
        status: b.status(),
        category: match b.category {
            Some(id) => support::category_tag(conn, id)?,
            None => None,
        },
        flags: flags.of(biz, book, b),
        source_file_id: b.file_id,
        duplicate_of: b.duplicate_of.map(|id| RecordRef { kind: RefKind::VendorBill, id }),
    })
}

/// Op `bills_list`. Vendor bills with flags.
pub fn bills_list(ctx: &Ctx, req: BillsListReq) -> ApiResult<BillList> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let book = Book::load(c, &biz)?;
        let flags = Flags::load(c, &biz, &book)?;
        let search = req.search.as_deref().map(|s| s.trim().to_lowercase()).unwrap_or_default();
        let mine = |b: &&Bill| req.vendor_id.is_none_or(|v| v == b.vendor);
        let mut list: Vec<&Bill> = book
            .bills
            .iter()
            .filter(mine)
            .filter(|b| req.status.is_none_or(|s| s == b.status()))
            .filter(|b| {
                search.is_empty()
                    || b.vendor_name.to_lowercase().contains(&search)
                    || b.number.as_deref().is_some_and(|n| n.to_lowercase().contains(&search))
            })
            .collect();
        // Unpaid bills first, soonest due first; then the rest, newest first.
        list.sort_by_key(|b| {
            let open = b.unpaid() > 0;
            let due = b.due.unwrap_or(b.issued);
            (
                !open,
                if open { days_between(biz.as_of, due) } else { days_between(due, biz.as_of) },
                b.id,
            )
        });
        let offset: usize = decode_cursor(req.page.as_ref())?.unwrap_or(0);
        let rows = list
            .iter()
            .skip(offset)
            .take(page_limit(req.page.as_ref()))
            .map(|b| bill_summary(c, &biz, &book, &flags, b))
            .collect::<ApiResult<Vec<_>>>()?;
        let next = offset + rows.len();
        let open_total =
            book.bills.iter().filter(mine).fold(0_i64, |a, b| a.saturating_add(b.unpaid()));
        Ok(BillList {
            next_cursor: (next < list.len()).then(|| encode_cursor(&next)),
            total_count: i64::try_from(list.len()).unwrap_or(i64::MAX),
            rows,
            open_total: biz.money(open_total),
            open_drill: Drill::rows(
                biz.id,
                RowSet::VendorBills { vendor_id: req.vendor_id, open_only: true },
            ),
        })
    })
}

fn decision(r: &rusqlite::Row<'_>) -> rusqlite::Result<Decision> {
    let json = |i: usize| -> rusqlite::Result<Value> {
        let text: Option<String> = r.get(i)?;
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null))
    };
    let state: String = r.get(3)?;
    Ok(Decision {
        id: r.get(0)?,
        action: r.get(1)?,
        subject: RecordRef { kind: RefKind::VendorBill, id: r.get(2)? },
        state: match state.as_str() {
            "approved" => DecisionState::Approved,
            "rejected" => DecisionState::Rejected,
            "undone" => DecisionState::Undone,
            _ => DecisionState::Pending,
        },
        proposed_by: r.get(4)?,
        note: r.get(5)?,
        created_at: r.get(6)?,
        decided_at: r.get(7)?,
        undone_at: r.get(8)?,
        before: json(9)?,
        after: json(10)?,
    })
}

const DECISIONS: &str = "SELECT id, action, subject_id, state, proposed_by, note, created_at, \
decided_at, undone_at, before_json, after_json FROM approval_decisions";

fn prior_bill(biz: &Biz, book: &Book, bill: &Bill) -> Option<PriorBill> {
    let rep = book.representative.get(&bill.id);
    let prior = book
        .distinct()
        .filter(|b| b.vendor == bill.vendor && book.representative.get(&b.id) != rep)
        .filter(|b| (b.issued, b.id) < (bill.issued, bill.id))
        .max_by_key(|b| (b.issued, b.id))?;
    let now = detailed(book, bill);
    let mut changes = Vec::new();
    for l in &now.lines {
        match prior.lines.iter().find(|p| p.key() == l.key()) {
            None => changes.push(format!("New line: {} ({}).", l.description, biz.show(l.total))),
            Some(p) => {
                let (a, b) =
                    (p.effective_unit_micro(&biz.currency), l.effective_unit_micro(&biz.currency));
                match (a, b) {
                    (Some(a), Some(b)) if a != b => changes.push(format!(
                        "{}: {} per {u} was {}.",
                        l.description,
                        unit_text(b),
                        unit_text(a),
                        u = l.base_unit()
                    )),
                    (None, _) | (_, None) if p.total != l.total => changes.push(format!(
                        "{}: {} was {}.",
                        l.description,
                        biz.show(l.total),
                        biz.show(p.total)
                    )),
                    _ => {}
                }
            }
        }
    }
    for p in prior.lines.iter().filter(|p| !now.lines.iter().any(|l| l.key() == p.key())) {
        changes.push(format!("Not on this bill: {}.", p.description));
    }
    Some(PriorBill {
        r#ref: RecordRef { kind: RefKind::VendorBill, id: prior.id },
        number: prior.number.clone(),
        issued_on: iso(prior.issued),
        amount: biz.money(prior.amount),
        difference: biz.money(bill.amount.saturating_sub(prior.amount)),
        changes,
    })
}

/// Op `bill_get`. Lines, payments, sources and fields.
pub fn bill_get(ctx: &Ctx, req: IdReq) -> ApiResult<BillDetail> {
    let mut detail = ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let book = Book::load(c, &biz)?;
        let flags = Flags::load(c, &biz, &book)?;
        let bill = book.bill(req.id)?;
        let ids: Vec<i64> = bill.lines.iter().map(|l| l.source_row_id).collect();
        let sources = source_refs(c, &ids)?;
        let lines = bill
            .lines
            .iter()
            .map(|l| BillLine {
                line_no: l.line_no,
                kind: l.kind.clone(),
                description: l.description.clone(),
                product: l.product.map(|id| RecordRef { kind: RefKind::Product, id }),
                quantity_micro: l.qty,
                unit: l.unit.clone(),
                pack_size_micro: l.pack,
                pack_unit: l.pack_unit.clone(),
                unit_price_micro: l.unit_price,
                effective_unit_price_micro: l.effective_unit_micro(&biz.currency),
                total: biz.money(l.total),
                sources: sources.get(&l.source_row_id).cloned().into_iter().collect(),
            })
            .collect();
        let payments: Vec<Row> =
            book.payments.iter().filter(|p| p.bills.contains(&bill.id)).map(payment_row).collect();
        let decisions = c
            .prepare(&format!(
                "{DECISIONS} WHERE business_id = ?1 AND subject_kind = 'vendor_bill'
                 AND subject_id = ?2 ORDER BY id"
            ))?
            .query_map([biz.id, bill.id], decision)?
            .collect::<Result<_, _>>()?;
        Ok(BillDetail {
            summary: bill_summary(c, &biz, &book, &flags, bill)?,
            lines,
            payments: support::evidence(c, &biz, &payments)?,
            purchase_order: order_of(&book, bill)
                .map(|id| RecordRef { kind: RefKind::PurchaseOrder, id }),
            sources: source_refs(c, &[bill.source_row_id])?.into_values().collect(),
            pdf_fields: Vec::new(),
            decisions,
            prior: prior_bill(&biz, &book, bill),
        })
    })?;
    // Fields read from a scanned or text PDF belong to the PDF reader.
    let file_id = detail.summary.source_file_id;
    match crate::ingest::pdf::fields(ctx, PdfFieldsReq { business_id: req.business_id, file_id }) {
        Ok(fields) => detail.pdf_fields = fields,
        Err(ApiError::NotImplemented(_) | ApiError::NotFound(_)) => {}
        Err(e) => return Err(e),
    }
    Ok(detail)
}

fn change_approval(ctx: &Ctx, req: BillDecideReq, approve: bool) -> ApiResult<BillDecision> {
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, req.business_id)?;
        let book = Book::load(tx, &biz)?;
        let status = book.bill(req.bill_id)?.status();
        let (from, to) = if approve {
            (BillStatus::Received, "approved")
        } else {
            (BillStatus::Approved, "received")
        };
        if status != from {
            return Err(ApiError::Conflict(if approve {
                "only a bill waiting for approval can be approved".into()
            } else {
                "that bill is not approved".into()
            }));
        }
        let now = crate::dates::now_utc();
        tx.execute(
            "UPDATE vendor_bills SET status = ?1, approved_at = ?2 WHERE id = ?3",
            params![to, approve.then_some(&now), req.bill_id],
        )?;
        let id: i64 = if approve {
            tx.execute(
                "INSERT INTO approval_decisions (business_id, action, subject_kind, subject_id,
                     state, proposed_by, before_json, after_json, note, created_at, decided_at)
                 VALUES (?1, 'bill.approve', 'vendor_bill', ?2, 'approved', 'owner', ?3, ?4, ?5,
                     ?6, ?6)",
                params![
                    biz.id,
                    req.bill_id,
                    json!({ "status": "received" }).to_string(),
                    json!({ "status": "approved" }).to_string(),
                    req.note,
                    now
                ],
            )?;
            tx.last_insert_rowid()
        } else {
            let found: Option<i64> = tx
                .query_row(
                    "SELECT id FROM approval_decisions WHERE business_id = ?1
                       AND subject_kind = 'vendor_bill' AND subject_id = ?2
                       AND action = 'bill.approve' AND state = 'approved'
                     ORDER BY id DESC LIMIT 1",
                    [biz.id, req.bill_id],
                    |r| r.get(0),
                )
                .optional()?;
            match found {
                Some(id) => {
                    tx.execute(
                        "UPDATE approval_decisions SET state = 'undone', undone_at = ?1,
                             note = COALESCE(?2, note) WHERE id = ?3",
                        params![now, req.note, id],
                    )?;
                    id
                }
                // Approval that arrived with an import has no earlier decision.
                None => {
                    tx.execute(
                        "INSERT INTO approval_decisions (business_id, action, subject_kind,
                             subject_id, state, proposed_by, note, created_at, decided_at)
                         VALUES (?1, 'bill.unapprove', 'vendor_bill', ?2, 'approved', 'owner',
                             ?3, ?4, ?4)",
                        params![biz.id, req.bill_id, req.note, now],
                    )?;
                    tx.last_insert_rowid()
                }
            }
        };
        let action = if approve { "bill.approve" } else { "bill.unapprove" };
        support::audit(tx, biz.id, action, ("vendor_bill", req.bill_id), json!({}))?;
        let book = Book::load(tx, &biz)?;
        let flags = Flags::load(tx, &biz, &book)?;
        Ok(BillDecision {
            decision: tx.query_row(&format!("{DECISIONS} WHERE id = ?1"), [id], decision)?,
            bill: bill_summary(tx, &biz, &book, &flags, book.bill(req.bill_id)?)?,
        })
    })
}

/// Op `bill_approve`. Owner approves a bill for payment (does not pay).
pub fn bill_approve(ctx: &Ctx, req: BillDecideReq) -> ApiResult<BillDecision> {
    change_approval(ctx, req, true)
}

/// Op `bill_unapprove`. Withdraw approval.
pub fn bill_unapprove(ctx: &Ctx, req: BillDecideReq) -> ApiResult<BillDecision> {
    change_approval(ctx, req, false)
}

/// Op `bill_mark_duplicate`. The owner says one bill is a copy of another from the same
/// vendor. The copy stays listed and stops counting.
pub fn bill_mark_duplicate(ctx: &Ctx, req: BillDuplicateReq) -> ApiResult<BillDecision> {
    change_duplicate(ctx, req.business_id, req.bill_id, Some(req.duplicate_of), req.note)
}

/// Op `bill_unmark_duplicate`. The bill counts again.
pub fn bill_unmark_duplicate(ctx: &Ctx, req: BillDecideReq) -> ApiResult<BillDecision> {
    change_duplicate(ctx, req.business_id, req.bill_id, None, req.note)
}

fn change_duplicate(
    ctx: &Ctx,
    business_id: i64,
    bill_id: i64,
    of: Option<i64>,
    note: Option<String>,
) -> ApiResult<BillDecision> {
    ctx.db.write(|tx| {
        let biz = Biz::load(tx, business_id)?;
        let book = Book::load(tx, &biz)?;
        let bill = book.bill(bill_id)?;
        let now = crate::dates::now_utc();
        let id = match of {
            Some(of) => {
                let original = book.bill(of)?;
                if of == bill_id {
                    return Err(ApiError::invalid("a bill cannot be a copy of itself"));
                }
                if original.vendor != bill.vendor {
                    return Err(ApiError::invalid("those bills are from different vendors"));
                }
                if bill.duplicate_of.is_some() || book.bills.iter().any(|b| b.duplicate_of == Some(bill_id))
                {
                    return Err(ApiError::Conflict("that bill is already part of a marked pair".into()));
                }
                if !original.counts() {
                    return Err(ApiError::Conflict("choose a bill that still counts".into()));
                }
                if bill.paid > 0 {
                    return Err(ApiError::Conflict(
                        "a payment is matched to that bill; undo the match first".into(),
                    ));
                }
                tx.execute(
                    "INSERT INTO bill_duplicate_marks (business_id, bill_id, duplicate_of, note, marked_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![biz.id, bill_id, of, note, now],
                )?;
                tx.execute(
                    "INSERT INTO approval_decisions (business_id, action, subject_kind, subject_id,
                         state, proposed_by, before_json, after_json, note, created_at, decided_at)
                     VALUES (?1, 'bill.mark_duplicate', 'vendor_bill', ?2, 'approved', 'owner',
                         ?3, ?4, ?5, ?6, ?6)",
                    params![
                        biz.id,
                        bill_id,
                        json!({ "duplicate_of": null }).to_string(),
                        json!({ "duplicate_of": of }).to_string(),
                        note,
                        now
                    ],
                )?;
                tx.last_insert_rowid()
            }
            None => {
                if tx.execute("DELETE FROM bill_duplicate_marks WHERE bill_id = ?1", [bill_id])? == 0 {
                    return Err(ApiError::Conflict("that bill is not marked as a copy".into()));
                }
                let id: i64 = tx.query_row(
                    "SELECT id FROM approval_decisions WHERE business_id = ?1
                       AND subject_kind = 'vendor_bill' AND subject_id = ?2
                       AND action = 'bill.mark_duplicate' AND state = 'approved'
                     ORDER BY id DESC LIMIT 1",
                    [biz.id, bill_id],
                    |r| r.get(0),
                )?;
                tx.execute(
                    "UPDATE approval_decisions SET state = 'undone', undone_at = ?1,
                         note = COALESCE(?2, note) WHERE id = ?3",
                    params![now, note, id],
                )?;
                id
            }
        };
        let action = if of.is_some() { "bill.mark_duplicate" } else { "bill.unmark_duplicate" };
        support::audit(tx, biz.id, action, ("vendor_bill", bill_id), json!({ "duplicate_of": of }))?;
        crate::matching::run(tx, biz.id)?;
        crate::exceptions::regenerate(tx, biz.id)?;
        let book = Book::load(tx, &biz)?;
        let flags = Flags::load(tx, &biz, &book)?;
        Ok(BillDecision {
            decision: tx.query_row(&format!("{DECISIONS} WHERE id = ?1"), [id], decision)?,
            bill: bill_summary(tx, &biz, &book, &flags, book.bill(bill_id)?)?,
        })
    })
}

struct Found<'a> {
    group: DuplicateGroup,
    bills: Vec<&'a Bill>,
}

fn duplicate_groups<'a>(conn: &Connection, biz: &Biz, book: &'a Book) -> ApiResult<Vec<Found<'a>>> {
    let mut out = Vec::new();
    for (rep, (confidence, reasons)) in &book.duplicate_reasons {
        let members: Vec<&Bill> =
            book.bills.iter().filter(|b| book.representative.get(&b.id) == Some(rep)).collect();
        let rows: Vec<Row> = members.iter().map(|b| bill_row(b, b.amount)).collect();
        let exposure: i64 =
            members.iter().filter(|b| b.id != *rep).fold(0, |a, b| a.saturating_add(b.amount));
        out.push(Found {
            group: DuplicateGroup {
                kind: DuplicateKind::Bill,
                confidence_ppm: *confidence,
                reasons: reasons.iter().cloned().collect(),
                members: support::evidence(conn, biz, &rows)?,
                exposure: biz.money(exposure),
            },
            bills: members,
        });
    }
    for (bills, payments) in book.paid_twice() {
        let Some(first) = bills.first() else { continue };
        let extra = payments.len() - bills.len();
        let exposure = first.amount.saturating_mul(i64::try_from(extra).unwrap_or(0));
        let rows: Vec<Row> = bills
            .iter()
            .map(|b| bill_row(b, b.amount))
            .chain(payments.iter().map(|p| payment_row(p)))
            .collect();
        let dates: Vec<String> = payments.iter().map(|p| short(p.on, biz.as_of)).collect();
        out.push(Found {
            group: DuplicateGroup {
                kind: DuplicateKind::DoublePayment,
                confidence_ppm: 900_000,
                reasons: vec![format!(
                    "{} payments of {} to {} ({}) against {} for that amount: {} more than \
                     billed.",
                    payments.len(),
                    biz.show(first.amount),
                    first.vendor_name,
                    dates.join(", "),
                    crate::dates::counted(bills.len() as i64, "bill", "bills"),
                    biz.show(exposure)
                )],
                members: support::evidence(conn, biz, &rows)?,
                exposure: biz.money(exposure),
            },
            bills,
        });
    }
    for payments in book.card_repeats() {
        let Some(first) = payments.first() else { continue };
        let exposure = first.amount.saturating_mul(i64::try_from(payments.len() - 1).unwrap_or(0));
        let rows: Vec<Row> = payments.iter().map(|p| payment_row(p)).collect();
        out.push(Found {
            group: DuplicateGroup {
                kind: DuplicateKind::CardCharge,
                confidence_ppm: 600_000,
                reasons: vec![format!(
                    "{} card charges of {} with the same text within a day of each other.",
                    payments.len(),
                    biz.show(first.amount)
                )],
                members: support::evidence(conn, biz, &rows)?,
                exposure: biz.money(exposure),
            },
            bills: Vec::new(),
        });
    }
    Ok(out)
}

/// Op `bill_duplicates`. Probable duplicate bills, card charges and double payments.
pub fn duplicates(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<DuplicateGroup>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let book = Book::load(c, &biz)?;
        Ok(duplicate_groups(c, &biz, &book)?.into_iter().map(|f| f.group).collect())
    })
}

/// Op `credits_outstanding`. Vendor credits not yet applied.
pub fn credits_outstanding(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<CreditRow>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let book = Book::load(c, &biz)?;
        Ok(outstanding_credits(c, &biz, &book)?
            .into_iter()
            .map(|x| CreditRow {
                r#ref: RecordRef { kind: RefKind::VendorCredit, id: x.id },
                vendor_name: x.vendor_name,
                number: x.number,
                issued_on: iso(x.issued),
                amount: biz.money(x.amount),
                applied: biz.money(x.applied),
                outstanding: biz.money(x.amount - x.applied),
                reason: x.reason,
                drill: Drill::rows(
                    biz.id,
                    RowSet::Records {
                        refs: vec![RecordRef { kind: RefKind::VendorCredit, id: x.id }],
                    },
                ),
            })
            .collect())
    })
}

/// Op `bill_three_way`. Purchase order, receiving and bill compared.
pub fn three_way(ctx: &Ctx, req: ThreeWayReq) -> ApiResult<Avail<ThreeWay>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let book = Book::load(c, &biz)?;
        let bill = book.bill(req.bill_id)?;
        Ok(match compare_three_way(c, &biz, &book, bill)? {
            Compared::Missing(reason, need) => {
                Avail::NotAvailable { reason: reason.into(), needs: vec![need.into()] }
            }
            Compared::Ready(x) => Avail::Ok {
                data: ThreeWay {
                    bill: bill_summary(c, &biz, &book, &Flags::load(c, &biz, &book)?, bill)?,
                    purchase_order: Some(RecordRef { kind: RefKind::PurchaseOrder, id: x.po }),
                    receiving: x
                        .receiving
                        .into_iter()
                        .map(|id| RecordRef { kind: RefKind::ReceivingRecord, id })
                        .collect(),
                    lines: x.lines,
                    total_difference: biz.money(x.total_difference),
                },
            },
        })
    })
}

/// A bill read from a document carries no category; give it the one the vendor's other
/// bills most often have.
pub fn inherit_categories(conn: &Connection, business_id: i64) -> ApiResult<usize> {
    Ok(conn.execute(
        "UPDATE vendor_bills SET category_id = (
             SELECT o.category_id FROM vendor_bills o
             WHERE o.vendor_id = vendor_bills.vendor_id AND o.category_id IS NOT NULL
             GROUP BY o.category_id ORDER BY count(*) DESC, o.category_id LIMIT 1)
         WHERE business_id = ?1 AND category_id IS NULL
           AND EXISTS (SELECT 1 FROM vendor_bills o
                WHERE o.vendor_id = vendor_bills.vendor_id AND o.category_id IS NOT NULL)",
        [business_id],
    )?)
}

/// Op `price_changes`. Unit price changes per base unit, including pack-size changes.
pub fn price_changes(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<PriceChange>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        Ok(price_changes_in(&biz, &Book::load(c, &biz)?))
    })
}

/// Op `surcharges`. New or changed delivery, fuel and other surcharges.
pub fn surcharges(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<Surcharge>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        Ok(surcharges_in(&biz, &Book::load(c, &biz)?))
    })
}

/// Op `product_impact`. Supplier price changes by product.
pub fn product_impact(ctx: &Ctx, req: ProductImpactReq) -> ApiResult<Avail<Vec<ProductImpact>>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let linked: bool = c.query_row(
            "SELECT EXISTS (SELECT 1 FROM vendor_bill_lines
                 WHERE business_id = ?1 AND product_id IS NOT NULL)",
            [biz.id],
            |r| r.get(0),
        )?;
        if !linked {
            return Ok(Avail::NotAvailable {
                reason: "No bill lines are linked to products.".into(),
                needs: vec!["A product catalog, and bills that list item codes".into()],
            });
        }
        let names: HashMap<i64, String> = c
            .prepare("SELECT id, name FROM products WHERE business_id = ?1")?
            .query_map([biz.id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let book = Book::load(c, &biz)?;
        let mut out = Vec::new();
        let history = price_history(&biz, &book);
        let recipes = recipes::Book::load(c, biz.id)?;
        let ever_sold: HashSet<i64> = c
            .prepare(
                "SELECT DISTINCT product_id FROM sale_items
                 WHERE business_id = ?1 AND product_id IS NOT NULL",
            )?
            .query_map([biz.id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for change in price_changes_in(&biz, &book) {
            let Some(product) = change.product else { continue };
            if req.product_id.is_some_and(|p| p != product.id) {
                continue;
            }
            let key =
                (change.vendor.id, format!("product:{}", product.id), change.base_unit.clone());
            let quantity = history.get(&key).map(|(_, list)| monthly_impact(&biz, list, 0).0);
            let used_in = used_in(
                &recipes,
                &ever_sold,
                &names,
                product.id,
                &change.base_unit,
                (change.previous_unit_micro, change.current_unit_micro),
            );
            out.push(ProductImpact {
                used_in,
                product,
                name: names.get(&product.id).cloned().unwrap_or_default(),
                base_unit: change.base_unit,
                previous_unit_cost_micro: change.previous_unit_micro,
                current_unit_cost_micro: change.current_unit_micro,
                change_ppm: change.change_ppm,
                monthly_quantity_micro: quantity.filter(|q| *q > 0),
                monthly_impact: change.monthly_impact,
                drill: change.drill,
            });
        }
        Ok(Avail::Ok { data: out })
    })
}

/// The sold items made with a product, at the two prices of one `bill_unit` of it. Something
/// only ever made on the way to another item is left out.
fn used_in(
    recipes: &recipes::Book,
    ever_sold: &HashSet<i64>,
    names: &HashMap<i64, String>,
    product: i64,
    bill_unit: &str,
    (previous, current): (i64, i64),
) -> Vec<UsedIn> {
    let Some(unit) = recipes.unit_of(product) else { return Vec::new() };
    let priced = recipes::factors(unit, bill_unit);
    let mut out: Vec<UsedIn> = recipes
        .per_item(product)
        .into_iter()
        .filter(|(item, _)| !recipes.is_ingredient(*item) || ever_sold.contains(item))
        .map(|(item, quantity)| {
            let cost = |price: i64| {
                let (from, to) = priced?;
                let value = recipes::scaled(
                    i128::from(quantity).checked_mul(from)?,
                    i128::from(price),
                    to.checked_mul(MICRO)?,
                )?;
                i64::try_from(value).ok()
            };
            let (before, now) = (cost(previous), cost(current));
            UsedIn {
                item: RecordRef { kind: RefKind::Product, id: item },
                name: names.get(&item).cloned().unwrap_or_default(),
                quantity_micro: quantity,
                unit: unit.to_string(),
                previous_cost_micro: before,
                current_cost_micro: now,
                difference_micro: before.zip(now).and_then(|(b, n)| n.checked_sub(b)),
            }
        })
        .collect();
    out.sort_by(|a, b| (&a.name, a.item.id).cmp(&(&b.name, b.item.id)));
    out
}

/// Weeks of stock to hold after reordering.
const TARGET_WEEKS: i64 = 4;

/// Op `reorder_view`. Stock cover and reorder cash, only from imported inventory and sales.
pub fn reorder_view(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Avail<Vec<ReorderRow>>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let has = |table: &str| -> ApiResult<bool> {
            Ok(c.query_row(
                &format!(
                    "SELECT EXISTS (SELECT 1 FROM {table} WHERE business_id = ?1
                         AND product_id IS NOT NULL)"
                ),
                [biz.id],
                |r| r.get(0),
            )?)
        };
        let mut needs = Vec::new();
        if !has("inventory_snapshots")? {
            needs.push("An inventory count file".to_string());
        }
        if !has("sale_items")? {
            needs.push("Sales history that lists the items sold".to_string());
        }
        if !needs.is_empty() {
            return Ok(Avail::NotAvailable {
                reason: "Reorder figures need both stock counts and item sales.".into(),
                needs,
            });
        }
        let stock: Vec<(i64, String, i64, String, Option<String>)> = c
            .prepare(
                "SELECT p.id, p.name, s.quantity_micro, s.counted_on,
                        COALESCE(s.unit, p.base_unit)
                 FROM inventory_snapshots s JOIN products p ON p.id = s.product_id
                 WHERE s.business_id = ?1 AND s.counted_on = (SELECT max(x.counted_on)
                       FROM inventory_snapshots x WHERE x.product_id = s.product_id)
                 ORDER BY p.name, p.id",
            )?
            .query_map([biz.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<Result<_, _>>()?;
        // One row per product, adding up counts taken at several locations.
        let mut by_product: Vec<(i64, String, i64, String, Option<String>)> = Vec::new();
        for row in stock {
            match by_product.last_mut() {
                Some(last) if last.0 == row.0 => last.2 = last.2.saturating_add(row.2),
                _ => by_product.push(row),
            }
        }
        let book = Book::load(c, &biz)?;
        let purchases = purchases(&biz, &book);
        let recipes = recipes::Book::load(c, biz.id)?;
        let window = (add_days(biz.as_of, -55)?, biz.as_of);
        let (from, today) = (iso(window.0), iso(window.1));
        let sold: HashMap<i64, i64> = c
            .prepare(
                "SELECT i.product_id, SUM(i.quantity_micro) FROM sale_items i
                 JOIN sales s ON s.id = i.sale_id
                 WHERE i.business_id = ?1 AND i.product_id IS NOT NULL AND s.status <> 'voided'
                   AND s.sold_date BETWEEN ?2 AND ?3
                 GROUP BY i.product_id",
            )?
            .query_map(params![biz.id, from, today], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut known = HashMap::new();
        let scale = 10_i128.pow(exponent(&biz.currency));
        let mut out = Vec::new();
        for (id, name, on_hand, counted_on, unit) in by_product {
            let unit = unit.unwrap_or_else(|| "unit".into());
            let usage = usage(&recipes, &sold, &mut known, id, &unit);
            let weekly = match usage {
                Usage::Sales(total) | Usage::Recipe(total) => {
                    support::div_round(total, 8 * MICRO).filter(|w| *w > 0)
                }
                _ => None,
            };
            // Sales and recipes leave out what is sold without a list of items. When far more was
            // bought than they explain, the pace of buying is the better guide.
            let explained = weekly;
            let billed: Vec<&Price> = purchases
                .values()
                .flat_map(|(_, list)| list)
                .filter(|p| p.product == Some(id))
                .collect();
            let (bought, left_out) = bought(&billed, &unit, window);
            let by_buying = explained
                .zip(bought)
                .is_some_and(|(e, b)| i128::from(b) * 2 > i128::from(e) * 8 * 3);
            let weekly = if by_buying {
                bought.and_then(|b| support::div_round(i128::from(b), 8))
            } else {
                explained
            };
            let price = stock_price(&billed, &unit);
            let suggested = weekly.map(|w| {
                let short = w.saturating_mul(TARGET_WEEKS).saturating_sub(on_hand).max(0);
                // Whole units only.
                short.saturating_add(999_999) / 1_000_000 * 1_000_000
            });
            let cost = suggested.zip(price.as_ref()).and_then(|(q, p)| {
                support::div_round(i128::from(q) * i128::from(p.micro) * scale, MICRO * MICRO)
            });
            let counted = short_iso(&counted_on.to_string(), biz.as_of);
            let priced = match &price {
                Some(p) => {
                    let as_one = p
                        .one_as_item
                        .map_or_else(String::new, |u| format!(", with one {u} taken as one item"));
                    format!(" Cost at the {} bill{as_one}.", short(p.on, biz.as_of))
                }
                None if billed.is_empty() => " No bill gives a price.".into(),
                None => format!(" No bill gives a price per {unit}."),
            };
            let missing = match left_out {
                0 => String::new(),
                1 => " One delivery is left out: its bill does not say how much was in it.".into(),
                n => {
                    format!(" {n} deliveries are left out: their bills do not say how much was in them.")
                }
            };
            let amount = |micro: Option<i64>| {
                let whole = support::div_round(i128::from(micro.unwrap_or(0)), MICRO).unwrap_or(0);
                let whole = grouped(whole.unsigned_abs());
                if unit == "each" { whole } else { format!("{whole} {unit}") }
            };
            let weekly_basis = match (&usage, weekly) {
                (_, Some(_)) if by_buying => format!(
                    "Weekly use is from {} bought over 8 weeks, as the items sold explain only {}.\
                     {missing}{priced}",
                    amount(bought),
                    amount(explained.map(|e| e.saturating_mul(8))),
                ),
                (Usage::Recipe(_), Some(_)) => format!(
                    "Weekly use is an estimate from your recipes and 8 weeks of items sold, without \
                     waste or staff meals.{priced}"
                ),
                (_, Some(_)) => format!("Weekly use is from units sold over 8 weeks.{priced}"),
                (Usage::Mismatch(recipe_unit), None) => format!(
                    "It is counted in {unit} and the recipe file uses {recipe_unit}, so no usage is \
                     estimated."
                ),
                (Usage::TooLarge, None) => {
                    "The use is too large to add up, so none is estimated.".into()
                }
                (_, None) if recipes.is_ingredient(id) => {
                    "Nothing made with it was sold in the last 8 weeks, so no usage is estimated."
                        .into()
                }
                (_, None) => "No sales of this item are imported for the last 8 weeks, so no usage \
                              is estimated."
                    .into(),
            };
            let basis = format!("Counted {counted}. {weekly_basis}");
            out.push(ReorderRow {
                product: RecordRef { kind: RefKind::Product, id },
                name,
                unit,
                on_hand_micro: on_hand,
                counted_on,
                weekly_usage_micro: weekly,
                weeks_of_cover_ppm: weekly.and_then(|w| support::ppm(on_hand, w)),
                suggested_quantity_micro: suggested,
                estimated_cost: cost.map(|m| biz.money(m)),
                basis,
            });
        }
        Ok(Avail::Ok { data: out })
    })
}

/// What the stock went into over the period, in millionths of millionths of the counted unit.
enum Usage {
    /// Only its own sales.
    Sales(i128),
    /// Its own sales and what the recipe file says went into other items sold.
    Recipe(i128),
    /// The recipe's unit cannot be turned into the counted one.
    Mismatch(String),
    TooLarge,
}

fn usage(
    recipes: &recipes::Book,
    sold: &HashMap<i64, i64>,
    known: &mut HashMap<i64, Option<i128>>,
    product: i64,
    unit: &str,
) -> Usage {
    let own = i128::from(sold.get(&product).copied().unwrap_or(0)) * MICRO;
    let Some(recipe_unit) = recipes.unit_of(product) else { return Usage::Sales(own) };
    let Some(made) = recipes.demand(product, sold, known).and_then(|d| d.checked_sub(own)) else {
        return Usage::TooLarge;
    };
    if made <= 0 {
        return Usage::Sales(own);
    }
    let Some((from, to)) = recipes::factors(recipe_unit, unit) else {
        return Usage::Mismatch(recipe_unit.to_string());
    };
    recipes::scaled(made, from, to)
        .and_then(|made| made.checked_add(own))
        .map_or(Usage::TooLarge, Usage::Recipe)
}

/// What one counted unit of a product costs.
struct StockPrice<'a> {
    /// Millionths of a major unit.
    micro: i64,
    on: Date,
    /// The "bag" or "jar" taken as one item, when the bill does not say what is in it.
    one_as_item: Option<&'a str>,
}

impl Price {
    /// The bill names what was ordered or how much is in it. A bare "14" could be eggs or cases.
    fn says_how_much(&self) -> bool {
        self.pack.is_some() || self.order_unit.as_deref().is_some_and(|u| !u.trim().is_empty())
    }

    fn per(&self, unit: &str) -> Option<i64> {
        if let Some((counted, billed)) = recipes::factors(unit, &self.base_unit) {
            return i64::try_from(recipes::scaled(i128::from(self.unit_micro), counted, billed)?)
                .ok();
        }
        // Counted in the bags or cases it is ordered in.
        let ordered = self.order_unit.as_deref()?;
        ordered.trim().eq_ignore_ascii_case(unit.trim()).then_some(self.order_price_micro)
    }
}

/// The latest price of one `unit` from a bill that says how much it was for. When none does,
/// stock counted in items takes one of what was ordered as one item. One of something alone on its
/// bill comes last: its price may be a total.
fn stock_price<'a>(billed: &[&'a Price], unit: &str) -> Option<StockPrice<'a>> {
    let stated = billed
        .iter()
        .filter(|p| p.says_how_much())
        .filter_map(|p| Some((*p, p.per(unit)?)))
        .max_by_key(|(p, _)| (!p.lump, p.on, p.bill));
    if let Some((p, micro)) = stated {
        return Some(StockPrice { micro, on: p.on, one_as_item: None });
    }
    let p = billed
        .iter()
        .filter(|p| p.pack.is_none() && recipes::factors("each", unit) == Some((1, 1)))
        .max_by_key(|p| (!p.lump, p.on, p.bill))?;
    Some(StockPrice {
        micro: p.order_price_micro,
        on: p.on,
        one_as_item: p.order_unit.as_deref().filter(|u| !u.trim().is_empty()),
    })
}

/// How much of a product came in between two days, in millionths of `unit`, and how many
/// deliveries that leaves out because their bills do not say how much was in them. One delivery
/// says nothing about pace.
fn bought(billed: &[&Price], unit: &str, (from, to): (Date, Date)) -> (Option<i64>, usize) {
    let within: Vec<&&Price> = billed.iter().filter(|p| p.on >= from && p.on <= to).collect();
    let amounts: Vec<i64> = within
        .iter()
        .filter(|p| p.says_how_much())
        .filter_map(|p| {
            let (from, to) = recipes::factors(&p.base_unit, unit)?;
            i64::try_from(recipes::scaled(i128::from(p.base_quantity), from, to)?).ok()
        })
        .collect();
    let total = amounts.iter().try_fold(0_i64, |sum, a| sum.checked_add(*a));
    (total.filter(|_| amounts.len() > 1), within.len() - amounts.len())
}

/// Rows for the VendorBills row sets, called by `transactions::rows_query`.
pub fn rows(conn: &Connection, req: &RowsQueryReq) -> ApiResult<RowPage> {
    let biz = Biz::load(conn, req.business_id)?;
    if let RowSet::Charges { vendor_id, name } = &req.query {
        return charge_rows(conn, &biz, req, *vendor_id, name);
    }
    if let RowSet::Bills { ids } = &req.query {
        let book = Book::load(conn, &biz)?;
        let rows = ids
            .iter()
            .map(|id| book.bill(*id).map(|b| bill_row(b, b.amount)))
            .collect::<ApiResult<Vec<_>>>()?;
        let definition = "Each bill at what it was billed for.";
        return support::page(conn, &biz, req, "Bills behind this price", definition, rows);
    }
    let RowSet::VendorBills { vendor_id, open_only } = &req.query else {
        return Err(ApiError::invalid("that row set does not belong to vendor bills"));
    };
    let book = Book::load(conn, &biz)?;
    let rows = book
        .bills
        .iter()
        .filter(|b| vendor_id.is_none_or(|v| v == b.vendor))
        .filter(|b| if *open_only { b.unpaid() > 0 } else { b.duplicate_of.is_none() })
        .map(|b| bill_row(b, if *open_only { b.unpaid() } else { b.amount }))
        .collect();
    let (title, definition) = if *open_only {
        (
            "Unpaid bills",
            "The part of each bill no bank payment has covered; void and disputed bills are left out.",
        )
    } else {
        ("Vendor bills", "Every imported bill at its full amount.")
    };
    support::page(conn, &biz, req, title, definition, rows)
}

/// Duplicates, double payments, forgotten credits and price rises.
pub fn findings(conn: &Connection, business_id: i64) -> ApiResult<Vec<Finding>> {
    let biz = Biz::load(conn, business_id)?;
    let book = Book::load(conn, &biz)?;
    let mut out = Vec::new();
    for f in duplicate_groups(conn, &biz, &book)? {
        let Some(first) = f.bills.first() else { continue };
        let paid_twice = f.group.kind == DuplicateKind::DoublePayment;
        // A duplicate that has already been settled is no longer a risk to cash.
        if !paid_twice && f.bills.iter().all(|b| b.unpaid() == 0) {
            continue;
        }
        let kind = if paid_twice { "paid_twice" } else { "duplicate_bill" };
        let rep = book.representative.get(&first.id).copied().unwrap_or(first.id);
        out.push(Finding {
            kind,
            fingerprint: format!("{kind}:{rep}"),
            title: if paid_twice {
                format!("{} bill {} paid twice", first.vendor_name, first.label())
            } else {
                format!("{} bill {} appears more than once", first.vendor_name, first.label())
            },
            summary: if paid_twice {
                format!(
                    "{} {} to recover or credit.",
                    f.group.reasons.join(" "),
                    biz.show(f.group.exposure.minor)
                )
            } else {
                f.group.reasons.join(" ")
            },
            subject_kind: RefKind::VendorBill,
            subject_id: rep,
            category_id: first.category,
            cash_impact_minor: Some(f.group.exposure.minor),
            due_on: if paid_twice { None } else { first.due.map(iso) },
        });
    }
    for c in outstanding_credits(conn, &biz, &book)? {
        // Only once there has been a chance to use it.
        let since = book.distinct().any(|b| b.vendor == c.vendor && b.issued > c.issued)
            || book.payments.iter().any(|p| p.on > c.issued && book.pays_vendor(p, c.vendor));
        if !since {
            continue;
        }
        let number =
            c.number.clone().unwrap_or_else(|| format!("dated {}", short(c.issued, biz.as_of)));
        out.push(Finding {
            kind: "credit_missing",
            fingerprint: format!("credit_missing:{}", c.id),
            title: format!("Credit {number} from {} not applied", c.vendor_name),
            summary: format!(
                "{} credit dated {} has not appeared on a later bill, payment or refund.",
                biz.show(c.amount - c.applied),
                short(c.issued, biz.as_of)
            ),
            subject_kind: RefKind::VendorCredit,
            subject_id: c.id,
            category_id: None,
            cash_impact_minor: Some(c.amount - c.applied),
            due_on: None,
        });
    }
    let recent = add_days(biz.as_of, -119)?;
    for change in price_changes_in(&biz, &book) {
        if change.change_ppm <= 0 || book.bill(change.first_bill.id)?.issued < recent {
            continue;
        }
        out.push(Finding {
            kind: "price_rise",
            fingerprint: format!(
                "price_rise:{}:{}:{}",
                change.vendor.id,
                support::normalise(&change.description),
                change.current_unit_micro
            ),
            title: {
                let long =
                    format!("{} raised the price of {}", change.vendor_name, change.description);
                if long.chars().count() < 60 {
                    long
                } else {
                    format!("Price up: {}", change.description)
                }
            },
            summary: change.calculation.clone(),
            subject_kind: RefKind::VendorBill,
            subject_id: change.first_bill.id,
            category_id: book.bill(change.first_bill.id)?.category,
            cash_impact_minor: change.monthly_impact.map(|m| m.minor),
            due_on: None,
        });
    }
    Ok(out)
}
