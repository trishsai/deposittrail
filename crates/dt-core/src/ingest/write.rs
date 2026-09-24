//! Records from parsed rows: natural keys (so overlapping exports never count twice), the
//! inserts for each source kind, and the links between files.

use std::collections::{HashMap, HashSet};

use jiff::civil::Weekday;
use rusqlite::{Connection, OptionalExtension, params};

use crate::api::types::{RecordRef, RefKind, RowOutcome, SourceKind};
use crate::dates::{add_days, iso, parse_iso};
use crate::error::{ApiError, ApiResult};
use crate::ingest::csv::sha256_hex;
use crate::ingest::normalize::Parsed;
use crate::money::exponent;
use crate::recipes;

/// Lower case letters and digits separated by single spaces.
pub fn norm_name(text: &str) -> String {
    crate::ingest::profiles::norm_header(text)
}

/// A bill number with punctuation and spacing removed, so `CF 20931` equals `CF-20931`.
pub fn norm_number(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase()
}

/// Bank text without long numbers, for grouping the same counterparty.
pub fn norm_counterparty(text: &str) -> String {
    norm_name(text)
        .split(' ')
        .filter(|w| w.chars().filter(char::is_ascii_digit).count() < 4)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn customer_id(conn: &Connection, business: i64, name: &str) -> ApiResult<i64> {
    party(conn, business, name, "customers", "customer_aliases", "customer_id")
}

pub fn vendor_id(conn: &Connection, business: i64, name: &str) -> ApiResult<i64> {
    party(conn, business, name, "vendors", "vendor_aliases", "vendor_id")
}

/// Find by name or alias, otherwise create. Table names are literals from the two callers.
fn party(
    conn: &Connection,
    business: i64,
    name: &str,
    table: &str,
    aliases: &str,
    key: &str,
) -> ApiResult<i64> {
    let normal = norm_name(name);
    if normal.is_empty() {
        return Err(ApiError::invalid(format!("\"{name}\" is not a name")));
    }
    let found: Option<i64> = conn
        .query_row(
            &format!(
                "SELECT id FROM {table} WHERE business_id = ?1 AND normalized_name = ?2
                 UNION ALL SELECT {key} FROM {aliases} WHERE business_id = ?1 AND normalized_alias = ?2
                 LIMIT 1"
            ),
            params![business, normal],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = found {
        return Ok(id);
    }
    conn.execute(
        &format!("INSERT INTO {table} (business_id, name, normalized_name) VALUES (?1, ?2, ?3)"),
        params![business, name.trim(), normal],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn find_vendor(conn: &Connection, business: i64, name: &str) -> ApiResult<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM vendors WHERE business_id = ?1 AND normalized_name = ?2
             UNION ALL SELECT vendor_id FROM vendor_aliases WHERE business_id = ?1 AND normalized_alias = ?2
             LIMIT 1",
            params![business, norm_name(name)],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn processor_id(conn: &Connection, business: i64, key: &str, name: &str) -> ApiResult<i64> {
    let lag = match key {
        "square" => Some(1),
        "stripe" => Some(2),
        _ => None,
    };
    conn.execute(
        "INSERT OR IGNORE INTO processors (business_id, key, name, payout_lag_days) VALUES (?1, ?2, ?3, ?4)",
        params![business, key, name, lag],
    )?;
    Ok(conn.query_row(
        "SELECT id FROM processors WHERE business_id = ?1 AND key = ?2",
        params![business, key],
        |r| r.get(0),
    )?)
}

fn category_id(conn: &Connection, business: i64, name: &str) -> ApiResult<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM categories WHERE business_id = ?1 AND (lower(name) = lower(?2) OR key = lower(?2))",
            params![business, name.trim()],
            |r| r.get(0),
        )
        .optional()?)
}

fn location_id(conn: &Connection, business: i64, name: Option<&str>) -> ApiResult<Option<i64>> {
    let Some(name) = name else { return Ok(None) };
    conn.execute(
        "INSERT OR IGNORE INTO locations (business_id, name) VALUES (?1, ?2)",
        params![business, name],
    )?;
    Ok(Some(conn.query_row(
        "SELECT id FROM locations WHERE business_id = ?1 AND name = ?2",
        params![business, name],
        |r| r.get(0),
    )?))
}

/// Find a product by SKU, else by name; create it when `create` is set.
fn product_id(
    conn: &Connection,
    business: i64,
    sku: Option<&str>,
    name: &str,
    base_unit: Option<&str>,
    source_row: i64,
    create: bool,
) -> ApiResult<Option<i64>> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT id FROM products WHERE business_id = ?1
               AND ((?2 IS NOT NULL AND sku = ?2) OR (normalized_name = ?3 AND (?2 IS NULL OR sku IS NULL)))
             ORDER BY sku IS ?2 DESC, id LIMIT 1",
            params![business, sku, norm_name(name)],
            |r| r.get(0),
        )
        .optional()?;
    if found.is_some() || !create {
        return Ok(found);
    }
    conn.execute(
        "INSERT INTO products (business_id, sku, name, normalized_name, base_unit, source_row_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![business, sku, name, norm_name(name), base_unit, source_row],
    )?;
    Ok(Some(conn.last_insert_rowid()))
}

/// The next weekday, used when an export gives only the day money was sent.
fn next_business_day(date: &str) -> ApiResult<String> {
    let mut d = add_days(parse_iso(date)?, 1)?;
    while matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday) {
        d = add_days(d, 1)?;
    }
    Ok(iso(d))
}

/// What makes two rows the same event.
pub struct Key {
    pub base: String,
    /// Compared when the base key repeats: a different value is a conflict, not a duplicate.
    pub content: String,
    /// Identical rows inside one file are separate events (no unique identifier exists).
    pub by_occurrence: bool,
}

fn unique(parts: &[&str], content: String) -> Key {
    Key { base: parts.join("\u{1f}"), content, by_occurrence: false }
}

fn repeatable(parts: &[&str]) -> Key {
    Key { base: parts.join("\u{1f}"), content: String::new(), by_occurrence: true }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Target {
    pub account_id: Option<i64>,
    pub processor_id: Option<i64>,
}

pub fn natural_key(kind: SourceKind, target: Target, p: &Parsed) -> Key {
    use SourceKind as K;
    let t = |f: &str| p.text(f).unwrap_or_default().to_string();
    let m = |f: &str| p.money(f).map(|v| v.to_string()).unwrap_or_default();
    let d = |f: &str| p.date(f).unwrap_or_default().to_string();
    let q = |f: &str| p.micro(f).map(|v| v.to_string()).unwrap_or_default();
    let proc = target.processor_id.unwrap_or(0).to_string();
    match kind {
        K::BankCsv | K::CardCsv => repeatable(&[
            "bank",
            &target.account_id.unwrap_or(0).to_string(),
            &d("posted_on"),
            &bank_amount(p).map(|v| v.to_string()).unwrap_or_default(),
            &norm_name(&t("description")),
            &t("reference"),
            &t("check_number"),
        ]),
        K::SquareTransactions => {
            let id =
                p.text("payment_id").or(p.text("transaction_id")).unwrap_or_default().to_string();
            let refund = if is_square_refund(p) { "refund" } else { "sale" };
            unique(&["square", &proc, &id, refund], m("total_collected"))
        }
        K::SquareTransfers => match p.text("transaction_id") {
            Some(txn) => {
                repeatable(&["transfer", &proc, &t("deposit_id"), txn, &t("type"), &m("deposited")])
            }
            None if p.text("type").is_some() => {
                repeatable(&["transfer", &proc, &t("deposit_id"), &t("type"), &m("deposited")])
            }
            None => unique(&["deposit", &proc, &t("deposit_id")], m("deposited")),
        },
        K::SquareItems => repeatable(&[
            "item",
            &proc,
            &t("transaction_id"),
            &t("item"),
            &t("sku"),
            &q("quantity"),
            &m("net_sales"),
        ]),
        K::StripeBalance => unique(&["balance", &proc, &t("id")], m("gross")),
        K::StripePayouts => unique(&["po", &proc, &t("id")], m("amount")),
        K::StripePayments => unique(&["pay", &proc, &t("id")], m("amount")),
        K::StripeRefunds => unique(&["re", &proc, &t("id")], m("amount")),
        // Status changes over time, so it is part of the content and updates the record.
        K::StripeDisputes => unique(&["dp", &proc, &t("id"), &t("status")], m("amount")),
        K::Generic | K::Unknown => match p.text("transaction_id") {
            // Approval codes and receipt numbers come round again, so the day is part of the key.
            Some(id) => unique(&["generic", &proc, id, &d("date")], m("gross")),
            None => repeatable(&[
                "generic",
                &proc,
                &t("batch_id"),
                &d("date"),
                &m("gross"),
                &m("net"),
                &t("description"),
            ]),
        },
        K::Invoices => unique(&["invoice", &norm_name(&t("customer")), &t("number")], m("amount")),
        K::CustomerPayments => repeatable(&[
            "payment",
            &norm_name(&t("customer")),
            &d("received"),
            &m("amount"),
            &t("reference"),
            &t("invoice_number"),
        ]),
        // The exact number text: a differently written number is kept for duplicate detection.
        K::VendorBills => repeatable(&[
            "bill",
            &norm_name(&t("vendor")),
            &t("number"),
            &d("issued"),
            &m("amount"),
        ]),
        K::VendorBillLines => repeatable(&[
            "billline",
            &norm_name(&t("vendor")),
            &t("number"),
            &t("line_no"),
            &t("description"),
            &m("total"),
        ]),
        K::VendorCredits => repeatable(&[
            "credit",
            &norm_name(&t("vendor")),
            &t("number"),
            &d("issued"),
            &m("amount"),
        ]),
        K::PurchaseOrders => repeatable(&[
            "po-line",
            &norm_name(&t("vendor")),
            &t("po_number"),
            &t("line_no"),
            &t("sku"),
            &t("description"),
            &q("quantity"),
        ]),
        K::Receiving => repeatable(&[
            "rcv-line",
            &norm_name(&t("vendor")),
            &t("number"),
            &t("line_no"),
            &t("sku"),
            &t("description"),
            &q("quantity"),
        ]),
        K::Products => unique(&["product", &t("sku"), &norm_name(&t("name"))], String::new()),
        K::Inventory => unique(
            &["inventory", &d("counted_on"), &t("sku"), &norm_name(&t("name")), &t("location")],
            q("quantity"),
        ),
        K::Recipes => {
            let of = |name: &str, sku: &str| norm_name(&format!("{} {}", t(name), t(sku)));
            unique(
                &["recipe", &of("item", "item_sku"), &of("ingredient", "ingredient_sku")],
                format!("{}\u{1f}{}\u{1f}{}", q("quantity"), t("unit"), q("makes")),
            )
        }
        K::PdfInvoice | K::PdfStatement | K::PdfContract => unique(&["pdf"], String::new()),
    }
}

/// Signed bank amount from either one amount column or the pair.
pub fn bank_amount(p: &Parsed) -> Option<i64> {
    if let Some(a) = p.money("amount") {
        return Some(a);
    }
    match (p.money("debit"), p.money("credit")) {
        (None, None) => None,
        (d, c) => c.unwrap_or(0).checked_abs()?.checked_sub(d.unwrap_or(0).checked_abs()?),
    }
}

fn is_square_refund(p: &Parsed) -> bool {
    p.text("event_type").is_some_and(|e| e.to_lowercase().contains("refund"))
        || p.money("total_collected").is_some_and(|v| v < 0)
}

pub enum Seen {
    New(String),
    /// Already recorded; `batch` owns the record.
    Duplicate {
        hash: String,
        batch: i64,
        row: i64,
    },
    Conflict {
        hash: String,
        batch: i64,
        row: i64,
    },
}

/// Remembers keys within one file so identical legitimate rows get an occurrence number.
#[derive(Default)]
pub struct Dedupe {
    counts: HashMap<[u8; 32], u32>,
    /// Keys plus running balance, and unique keys, seen in this file.
    local: HashMap<String, (i64, String)>,
    balances: HashSet<String>,
}

impl Dedupe {
    pub fn check(
        &mut self,
        conn: &Connection,
        business: i64,
        batch: i64,
        row_number: i64,
        key: &Key,
        balance: Option<i64>,
    ) -> ApiResult<Seen> {
        let mut digest = [0_u8; 32];
        digest.copy_from_slice(&<sha2::Sha256 as sha2::Digest>::digest(key.base.as_bytes()));
        let hash = if key.by_occurrence {
            // A repeated running balance means the export listed one transaction twice.
            if let Some(balance) = balance
                && !self.balances.insert(format!("{}\u{1f}{balance}", key.base))
            {
                let hash =
                    sha256_hex(format!("{}\u{1f}repeat\u{1f}{row_number}", key.base).as_bytes());
                return Ok(Seen::Duplicate { hash, batch, row: 0 });
            }
            let n = self.counts.entry(digest).or_insert(0);
            let hash = sha256_hex(format!("{}\u{1f}{n}", key.base).as_bytes());
            *n += 1;
            hash
        } else {
            sha256_hex(key.base.as_bytes())
        };
        if let Some((row, content)) = self.local.get(&hash) {
            let (row, same) = (*row, *content == key.content);
            return Ok(if same {
                Seen::Duplicate { hash, batch, row }
            } else {
                Seen::Conflict { hash, batch, row }
            });
        }
        let earlier: Option<(i64, i64, Option<String>)> = conn
            .query_row(
                "SELECT import_batch_id, row_number, json_extract(raw_json, '$.content')
                 FROM source_rows
                 WHERE business_id = ?1 AND row_hash = ?2 AND outcome = 'accepted' AND import_batch_id <> ?3
                 ORDER BY id LIMIT 1",
                params![business, hash, batch],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if !key.by_occurrence {
            self.local.insert(hash.clone(), (row_number, key.content.clone()));
        }
        Ok(match earlier {
            None => Seen::New(hash),
            Some((batch, row, content)) if content.clone().unwrap_or_default() == key.content => {
                Seen::Duplicate { hash, batch, row }
            }
            Some((batch, row, _)) => Seen::Conflict { hash, batch, row },
        })
    }
}

/// What happened when a row was written.
pub struct Written {
    pub record: Option<RecordRef>,
    pub outcome: RowOutcome,
    pub reason: Option<(&'static str, String)>,
    /// Another batch whose record this row relies on; it cannot be undone first.
    pub depends_on: Option<i64>,
    /// Extra facts kept beside the raw cells for linking and undo.
    pub links: serde_json::Map<String, serde_json::Value>,
}

impl Written {
    fn record(kind: RefKind, id: i64) -> Self {
        Self {
            record: Some(RecordRef { kind, id }),
            outcome: RowOutcome::Accepted,
            reason: None,
            depends_on: None,
            links: serde_json::Map::new(),
        }
    }

    fn nothing(outcome: RowOutcome, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            record: None,
            outcome,
            reason: Some((code, message.into())),
            depends_on: None,
            links: serde_json::Map::new(),
        }
    }

    fn link(mut self, key: &str, value: impl Into<serde_json::Value>) -> Self {
        self.links.insert(key.into(), value.into());
        self
    }
}

/// Which batch a record came from.
fn owner_of(conn: &Connection, table: &str, id: i64) -> ApiResult<Option<i64>> {
    // `table` is always a literal.
    Ok(conn
        .query_row(
            &format!("SELECT s.import_batch_id FROM {table} t JOIN source_rows s ON s.id = t.source_row_id WHERE t.id = ?1"),
            [id],
            |r| r.get(0),
        )
        .optional()?)
}

pub struct Writer<'a> {
    pub conn: &'a Connection,
    pub business: i64,
    pub batch: i64,
    pub kind: SourceKind,
    pub currency: &'a str,
    pub target: Target,
    pub negate: bool,
}

struct Entry<'a> {
    external_id: &'a str,
    entry_type: &'a str,
    at: &'a str,
    date: &'a str,
    gross: i64,
    fee: i64,
    net: i64,
    currency: &'a str,
    payout: Option<&'a str>,
    description: Option<&'a str>,
    card_brand: Option<&'a str>,
}

struct Sale<'a> {
    external_id: &'a str,
    at: &'a str,
    date: &'a str,
    gross: i64,
    discount: i64,
    tax: i64,
    tip: i64,
    total: i64,
    currency: &'a str,
    tender: &'a str,
    card_brand: Option<&'a str>,
    channel: Option<&'a str>,
    order_ref: Option<&'a str>,
    payout: Option<&'a str>,
    customer: Option<i64>,
    location: Option<i64>,
}

fn timestamp<'a>(p: &'a Parsed, field: &str) -> (&'a str, &'a str) {
    let date = p.date(field).unwrap_or_default();
    (p.at(field).unwrap_or(date), date)
}

impl Writer<'_> {
    fn processor(&self) -> ApiResult<i64> {
        self.target.processor_id.ok_or_else(|| ApiError::internal("no processor for this import"))
    }

    fn existing(&self, table: &str, column: &str, value: &str) -> ApiResult<Option<i64>> {
        // `table` and `column` are literals.
        Ok(self
            .conn
            .query_row(
                &format!("SELECT id FROM {table} WHERE business_id = ?1 AND processor_id = ?2 AND {column} = ?3"),
                params![self.business, self.processor()?, value],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// A duplicate of a record made by another file, after filling in what it lacked.
    fn already(&self, table: &str, id: i64, what: &str) -> ApiResult<Written> {
        let owner = owner_of(self.conn, table, id)?;
        let mut w = Written::nothing(
            RowOutcome::Duplicate,
            "already_imported",
            format!("This {what} is already recorded from another file."),
        );
        w.depends_on = owner.filter(|o| *o != self.batch);
        Ok(w)
    }

    fn entry(&self, e: &Entry<'_>, source_row: i64) -> ApiResult<i64> {
        self.conn.execute(
            "INSERT INTO processor_balance_entries (business_id, processor_id, external_id, entry_type,
                 occurred_at, occurred_date, gross_minor, fee_minor, net_minor, currency,
                 payout_external_id, description, card_brand, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![self.business, self.processor()?, e.external_id, e.entry_type, e.at, e.date, e.gross,
                e.fee, e.net, e.currency, e.payout, e.description, e.card_brand, source_row],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    fn entry_exists(&self, external_id: &str, entry_type: &str) -> ApiResult<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM processor_balance_entries WHERE business_id = ?1 AND processor_id = ?2
                     AND external_id = ?3 AND entry_type = ?4",
                params![self.business, self.processor()?, external_id, entry_type],
                |r| r.get(0),
            )
            .optional()?)
    }

    #[allow(clippy::too_many_arguments)]
    fn fee(
        &self,
        entry: Option<i64>,
        kind: &str,
        name: &str,
        amount: i64,
        currency: &str,
        basis: Option<i64>,
        date: &str,
        source_row: i64,
    ) -> ApiResult<i64> {
        self.conn.execute(
            "INSERT INTO processor_fees (business_id, processor_id, balance_entry_id, fee_kind,
                 original_name, amount_minor, currency, basis_minor, charged_on, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                self.business,
                self.processor()?,
                entry,
                kind,
                name,
                amount,
                currency,
                basis,
                date,
                source_row
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    fn sale(&self, s: &Sale<'_>, source_row: i64) -> ApiResult<i64> {
        self.conn.execute(
            "INSERT INTO sales (business_id, location_id, processor_id, customer_id, external_id, sold_at,
                 sold_date, gross_minor, discount_minor, tax_minor, tip_minor, total_minor, currency, tender,
                 card_brand, channel, order_ref, payout_external_id, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![self.business, s.location, self.processor()?, s.customer, s.external_id, s.at, s.date,
                s.gross, s.discount, s.tax, s.tip, s.total, s.currency, s.tender, s.card_brand, s.channel,
                s.order_ref, s.payout, source_row],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    fn currency_of<'p>(&'p self, p: &'p Parsed) -> String {
        p.text("currency").map_or_else(|| self.currency.to_string(), str::to_ascii_uppercase)
    }

    /// Checks that depend on records already imported, shared by preview and commit.
    pub fn check(&self, p: &Parsed) -> ApiResult<Option<(RowOutcome, &'static str, String)>> {
        use SourceKind as K;
        Ok(match self.kind {
            K::BankCsv | K::CardCsv => {
                if bank_amount(p).is_none() {
                    Some((RowOutcome::Rejected, "missing_value", "No amount on this line.".into()))
                } else if p.money("debit").is_some_and(|v| v != 0) && p.money("credit").is_some_and(|v| v != 0) {
                    Some((RowOutcome::NeedsReview, "both_sides", "This line has both money in and money out. Check the column mapping.".into()))
                } else if self.currency_of(p) != self.currency {
                    Some((RowOutcome::NeedsReview, "other_currency", format!("This line is in {}, not {}. Import it into a separate business or convert it first.", self.currency_of(p), self.currency)))
                } else {
                    None
                }
            }
            K::SquareTransactions if !is_square_refund(p) => {
                square_parts(p).err().map(|m| (RowOutcome::NeedsReview, "does_not_add_up", m))
            }
            K::VendorBillLines if self.bill_for(p)?.is_none() => Some((
                RowOutcome::NeedsReview,
                "no_bill",
                format!("No bill {} from {} has been imported. Import the bill list first.", p.text("number").unwrap_or(""), p.text("vendor").unwrap_or("")),
            )),
            K::SquareItems if self.sale_for(p)?.is_none() => Some((
                RowOutcome::NeedsReview,
                "no_sale",
                "The sale for this item has not been imported. Import the transactions export first.".into(),
            )),
            K::Inventory if p.text("name").is_none() && p.text("sku").is_none() => {
                Some((RowOutcome::Rejected, "missing_value", "No product name or SKU.".into()))
            }
            K::Recipes => self.recipe_line(p)?.err().map(|(code, m)| (RowOutcome::Rejected, code, m)),
            _ => None,
        })
    }

    /// The product a recipe names: by its code, or by a name or code in one column.
    fn named_product(&self, name: Option<&str>, sku: Option<&str>) -> ApiResult<Option<i64>> {
        let find = |sku: Option<&str>, name: &str| {
            product_id(self.conn, self.business, sku, name, None, 0, false)
        };
        match (sku, name) {
            (Some(sku), name) => find(Some(sku), name.unwrap_or(sku)),
            (None, Some(name)) => match find(None, name)? {
                Some(id) => Ok(Some(id)),
                None => find(Some(name), name),
            },
            (None, None) => Ok(None),
        }
    }

    /// What a recipe row says, checked against the products and recipes already there.
    /// `Err` is the reason it is rejected.
    fn recipe_line(&self, p: &Parsed) -> ApiResult<Result<RecipeLine, (&'static str, String)>> {
        type Side = Result<(i64, String), (&'static str, String)>;
        let side = |name: &str, sku: &str, what: &str| -> ApiResult<Side> {
            let (name, sku) = (p.text(name), p.text(sku));
            let Some(label) = name.or(sku) else {
                return Ok(Err(("missing_value", format!("No {what} on this line."))));
            };
            Ok(match self.named_product(name, sku)? {
                Some(id) => Ok((id, label.to_string())),
                None => Err((
                    "unknown_product",
                    format!(
                        "There is no product called \"{label}\". Add it to the product list first."
                    ),
                )),
            })
        };
        let (item, item_name) = match side("item", "item_sku", "item sold")? {
            Ok(v) => v,
            Err(e) => return Ok(Err(e)),
        };
        let (ingredient, ingredient_name) =
            match side("ingredient", "ingredient_sku", "ingredient")? {
                Ok(v) => v,
                Err(e) => return Ok(Err(e)),
            };
        let quantity = p.micro("quantity").unwrap_or(0);
        if quantity <= 0 {
            return Ok(Err(("bad_quantity", "The quantity must be more than zero.".into())));
        }
        let makes = p.micro("makes").unwrap_or(1_000_000);
        if makes <= 0 {
            return Ok(Err(("bad_makes", "\"Makes\" must be more than zero.".into())));
        }
        let unit = p.text("unit").unwrap_or_default();
        let Some(base) = recipes::base_unit(self.conn, ingredient)? else {
            return Ok(Err((
                "no_unit",
                format!("{ingredient_name} has no unit. Add it to the product list first."),
            )));
        };
        let Some(per_item) = recipes::per_item(quantity, unit, &base, makes) else {
            return Ok(Err((
                "bad_unit",
                if recipes::convertible(unit, &base) {
                    "The quantity for one item is too small or too large to hold.".into()
                } else {
                    format!(
                        "{ingredient_name} is kept in {base}, and {unit} cannot be turned into {base}."
                    )
                },
            )));
        };
        if recipes::Book::load(self.conn, self.business)?.uses(ingredient, item) {
            return Ok(Err((
                "recipe_loop",
                format!(
                    "This makes a loop: {ingredient_name} is already made with {item_name}, or is {item_name}."
                ),
            )));
        }
        Ok(Ok(RecipeLine { item, ingredient, per_item, unit: base }))
    }

    fn recipe(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let line = self.recipe_line(p)?.map_err(|(_, m)| ApiError::invalid(m))?;
        let inserted = self.conn.execute(
            "INSERT OR IGNORE INTO recipe_lines (business_id, item_product_id, ingredient_product_id,
                 quantity_micro, unit, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![self.business, line.item, line.ingredient, line.per_item, line.unit, source_row],
        )?;
        if inserted == 0 {
            return Ok(Written::nothing(
                RowOutcome::NeedsReview,
                "conflict",
                "This item already has a line for this ingredient. Check which is right.",
            ));
        }
        Ok(Written::record(RefKind::Product, line.item))
    }

    fn bill_for(&self, p: &Parsed) -> ApiResult<Option<(i64, i64)>> {
        let (Some(vendor), Some(number)) = (p.text("vendor"), p.text("number")) else {
            return Ok(None);
        };
        let Some(vendor) = find_vendor(self.conn, self.business, vendor)? else { return Ok(None) };
        Ok(self
            .conn
            .query_row(
                "SELECT id, vendor_id FROM vendor_bills WHERE business_id = ?1 AND vendor_id = ?2 AND number_norm = ?3
                 ORDER BY number = ?4 DESC, id LIMIT 1",
                params![self.business, vendor, norm_number(number), number],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    fn sale_for(&self, p: &Parsed) -> ApiResult<Option<i64>> {
        let id = p.text("payment_id").or(p.text("transaction_id")).unwrap_or_default();
        let order = p.text("transaction_id").unwrap_or_default();
        // Two indexed lookups. One query with OR reads every sale of the processor, once for
        // every item row. The `+` keeps the second on the order reference index.
        Ok(self
            .conn
            .prepare_cached(
                "SELECT id FROM sales WHERE business_id = ?1 AND processor_id IS ?2 AND external_id IN (?3, ?4)
                 UNION ALL
                 SELECT id FROM sales WHERE business_id = ?1 AND +processor_id IS ?2 AND order_ref = ?4
                 LIMIT 1",
            )?
            .query_row(params![self.business, self.target.processor_id, id, order], |r| r.get(0))
            .optional()?)
    }

    pub fn write(&self, p: &Parsed, source_row: i64, dedupe_key: &str) -> ApiResult<Written> {
        use SourceKind as K;
        match self.kind {
            K::BankCsv | K::CardCsv => self.bank(p, source_row, dedupe_key),
            K::SquareTransactions => self.square_transaction(p, source_row),
            K::SquareTransfers => self.square_transfer(p, source_row),
            K::SquareItems => self.square_item(p, source_row),
            K::StripeBalance => self.stripe_balance(p, source_row),
            K::StripePayouts => self.stripe_payout(p, source_row),
            K::StripePayments => self.stripe_payment(p, source_row),
            K::StripeRefunds => self.stripe_refund(p, source_row),
            K::StripeDisputes => self.stripe_dispute(p, source_row),
            K::Generic | K::Unknown => self.generic(p, source_row),
            K::Invoices => self.invoice(p, source_row),
            K::CustomerPayments => self.customer_payment(p, source_row),
            K::VendorBills => self.vendor_bill(p, source_row),
            K::VendorBillLines => self.bill_line(p, source_row),
            K::VendorCredits => self.vendor_credit(p, source_row),
            K::PurchaseOrders => self.purchase_order(p, source_row),
            K::Receiving => self.receiving(p, source_row),
            K::Products => {
                let name = p.text("name").unwrap_or_default();
                if let Some(id) = product_id(
                    self.conn,
                    self.business,
                    p.text("sku"),
                    name,
                    None,
                    source_row,
                    false,
                )? {
                    self.conn.execute(
                        "UPDATE products SET base_unit = coalesce(base_unit, ?2) WHERE id = ?1",
                        params![id, p.text("base_unit")],
                    )?;
                    return Ok(Written::record(RefKind::Product, id));
                }
                let id = product_id(
                    self.conn,
                    self.business,
                    p.text("sku"),
                    name,
                    p.text("base_unit"),
                    source_row,
                    true,
                )?;
                Ok(Written::record(RefKind::Product, id.unwrap_or(0)))
            }
            K::Inventory => self.inventory(p, source_row),
            K::Recipes => self.recipe(p, source_row),
            K::PdfInvoice | K::PdfStatement | K::PdfContract => {
                Err(ApiError::internal("PDF files are not imported as rows"))
            }
        }
    }

    fn bank(&self, p: &Parsed, source_row: i64, dedupe_key: &str) -> ApiResult<Written> {
        let account = self
            .target
            .account_id
            .ok_or_else(|| ApiError::internal("no account for this import"))?;
        let mut amount = bank_amount(p).ok_or_else(|| ApiError::internal("row without amount"))?;
        if self.negate && p.money("amount").is_some() {
            amount =
                amount.checked_neg().ok_or_else(|| ApiError::invalid("amount is too large"))?;
        }
        let (at, date) = timestamp(p, "posted_on");
        let description = p.text("description").unwrap_or_default();
        let counterparty = p.text("counterparty");
        let category = match p.text("category") {
            Some(c) => category_id(self.conn, self.business, c)?,
            None => None,
        };
        let inserted = self.conn.execute(
            "INSERT OR IGNORE INTO bank_transactions (business_id, account_id, posted_on, posted_at,
                 amount_minor, currency, description_raw, counterparty_raw, counterparty_norm, reference,
                 check_number, txn_type, balance_after_minor, category_id, category_source, dedupe_key,
                 source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![self.business, account, date, (at != date).then_some(at), amount, self.currency, description,
                counterparty, norm_counterparty(counterparty.unwrap_or(description)), p.text("reference"),
                p.text("check_number"), p.text("txn_type"), p.money("balance"), category,
                if category.is_some() { "import" } else { "none" }, dedupe_key, source_row],
        )?;
        if inserted == 0 {
            return Ok(Written::nothing(
                RowOutcome::Duplicate,
                "already_imported",
                "This transaction is already recorded.",
            ));
        }
        Ok(Written::record(RefKind::BankTransaction, self.conn.last_insert_rowid()))
    }

    fn square_transaction(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let id = p.text("payment_id").or(p.text("transaction_id")).unwrap_or_default();
        let (at, date) = timestamp(p, "date");
        let at = match p.text("time").and_then(crate::ingest::normalize::parse_time) {
            Some(t) => format!("{date}T{t}"),
            None => at.to_string(),
        };
        let currency = self.currency_of(p);
        let total = p.money("total_collected").unwrap_or(0);
        // Square shows its fee as a negative number; a cost is positive here.
        let fee = -p.money("fees").unwrap_or(0);
        let payout = p.text("deposit_id");
        if is_square_refund(p) {
            if let Some(found) = self.existing("refunds", "external_id", id)? {
                return self.already("refunds", found, "refund");
            }
            let amount =
                total.checked_abs().ok_or_else(|| ApiError::invalid("amount is too large"))?;
            let entry = self.entry(
                &Entry {
                    external_id: id,
                    entry_type: "refund",
                    at: &at,
                    date,
                    gross: -amount,
                    fee,
                    net: -amount - fee,
                    currency: &currency,
                    payout,
                    description: p.text("description"),
                    card_brand: p.text("card_brand"),
                },
                source_row,
            )?;
            if fee != 0 {
                self.fee(
                    Some(entry),
                    "refund_fee_returned",
                    "Square processing fee returned",
                    fee,
                    &currency,
                    Some(amount),
                    date,
                    source_row,
                )?;
            }
            self.conn.execute(
                "INSERT INTO refunds (business_id, processor_id, external_id, refunded_at, refunded_date, amount_minor, currency, source_row_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![self.business, self.processor()?, id, at, date, amount, currency, source_row],
            )?;
            let refund = self.conn.last_insert_rowid();
            return Ok(Written::record(RefKind::Refund, refund)
                .link("sale_ref", p.text("transaction_id").unwrap_or(id)));
        }
        if let Some(found) = self.existing("sales", "external_id", id)? {
            return self.already("sales", found, "sale");
        }
        let (gross, discount) = square_parts(p).map_err(ApiError::InvalidArgs)?;
        let brand = p.text("card_brand");
        let card = p.money("card").unwrap_or(0);
        let cash = p.money("cash").unwrap_or(0);
        let is_card = card != 0
            || brand.is_some()
            || fee != 0
            || (!p.values.contains_key("card") && cash == 0);
        let tender = if is_card {
            "card"
        } else if cash != 0 {
            "cash"
        } else {
            "other"
        };
        let location = location_id(self.conn, self.business, p.text("location"))?;
        let customer = match p.text("customer") {
            Some(c) if !norm_name(c).is_empty() => Some(customer_id(self.conn, self.business, c)?),
            _ => None,
        };
        let sale = self.sale(
            &Sale {
                external_id: id,
                at: &at,
                date,
                gross,
                discount,
                tax: p.money("tax").unwrap_or(0),
                tip: p.money("tip").unwrap_or(0),
                total,
                currency: &currency,
                tender,
                card_brand: brand,
                channel: p.text("channel"),
                order_ref: p.text("transaction_id"),
                payout,
                customer,
                location,
            },
            source_row,
        )?;
        if is_card {
            // A split tender charges only the card part.
            let charged = if card != 0 { card } else { total };
            let entry = self.entry(
                &Entry {
                    external_id: id,
                    entry_type: "charge",
                    at: &at,
                    date,
                    gross: charged,
                    fee,
                    net: charged - fee,
                    currency: &currency,
                    payout,
                    description: p.text("description"),
                    card_brand: brand,
                },
                source_row,
            )?;
            if fee != 0 {
                self.fee(
                    Some(entry),
                    "transaction",
                    "Square processing fee",
                    fee,
                    &currency,
                    Some(charged),
                    date,
                    source_row,
                )?;
            }
        }
        Ok(Written::record(RefKind::Sale, sale))
    }

    /// Create the deposit on its first row and add later rows to it.
    #[allow(clippy::too_many_arguments)]
    fn payout_add(
        &self,
        external_id: &str,
        sent: &str,
        arrival: Option<&str>,
        amount: i64,
        currency: &str,
        status: &str,
        source_row: i64,
    ) -> ApiResult<Written> {
        if let Some(found) = self.existing("payouts", "external_id", external_id)? {
            self.conn.execute(
                "UPDATE payouts SET amount_minor = amount_minor + ?2 WHERE id = ?1",
                params![found, amount],
            )?;
            let owner = owner_of(self.conn, "payouts", found)?;
            let mut w = Written::record(RefKind::Payout, found)
                .link("payout_add", found)
                .link("amount", amount);
            w.depends_on = owner.filter(|o| *o != self.batch);
            return Ok(w);
        }
        let arrival = match arrival {
            Some(a) => a.to_string(),
            None => next_business_day(sent)?,
        };
        self.conn.execute(
            "INSERT INTO payouts (business_id, processor_id, external_id, created_on, arrival_on, amount_minor, currency, status, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![self.business, self.processor()?, external_id, sent, arrival, amount, currency, status, source_row],
        )?;
        Ok(Written::record(RefKind::Payout, self.conn.last_insert_rowid()))
    }

    fn square_transfer(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let deposit = p.text("deposit_id").unwrap_or_default();
        let (at, date) = timestamp(p, "deposit_date");
        let amount = p.money("deposited").unwrap_or(0);
        let currency = self.currency_of(p);
        let written = self.payout_add(
            deposit,
            date,
            p.date("arrival_date"),
            amount,
            &currency,
            payout_status(p.text("status")),
            source_row,
        )?;
        Ok(match p.text("transaction_id") {
            Some(txn) => written.link("txn", txn).link("payout", deposit),
            None => {
                // A line with no sale behind it, such as an adjustment or reserve.
                if p.text("type").is_some_and(|t| !t.to_lowercase().contains("payment")) {
                    let external = format!("{deposit}:{source_row}");
                    self.entry(
                        &Entry {
                            external_id: &external,
                            entry_type: "adjustment",
                            at,
                            date,
                            gross: amount,
                            fee: 0,
                            net: amount,
                            currency: &currency,
                            payout: Some(deposit),
                            description: p.text("type"),
                            card_brand: None,
                        },
                        source_row,
                    )?;
                }
                written
            }
        })
    }

    fn square_item(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let sale = self.sale_for(p)?.ok_or_else(|| ApiError::internal("item without sale"))?;
        let name = p.text("item").unwrap_or_default();
        let product =
            product_id(self.conn, self.business, p.text("sku"), name, None, source_row, false)?;
        let quantity = p.micro("quantity").unwrap_or(0);
        let total = p.money("net_sales").unwrap_or(0);
        let unit = (quantity != 0)
            .then(|| i128::from(total) * 1_000_000 / i128::from(quantity))
            .and_then(|v| i64::try_from(v).ok());
        self.conn.execute(
            "INSERT INTO sale_items (business_id, sale_id, product_id, description, quantity_micro, unit_price_minor, total_minor, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![self.business, sale, product, name, quantity, unit, total, source_row],
        )?;
        let mut w = Written::record(RefKind::Sale, sale);
        w.depends_on = owner_of(self.conn, "sales", sale)?.filter(|o| *o != self.batch);
        Ok(w)
    }

    fn stripe_balance(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let id = p.text("id").unwrap_or_default();
        let kind = p.text("type").unwrap_or_default().to_lowercase().replace(' ', "_");
        let description = p.text("description");
        let about_dispute = description.is_some_and(|d| {
            let d = d.to_lowercase();
            d.contains("dispute") || d.contains("chargeback")
        });
        let entry_type = match kind.as_str() {
            "charge" | "payment" => "charge",
            "refund" | "payment_refund" | "partial_capture_reversal" => "refund",
            "payout" => "payout",
            "dispute" => "dispute",
            "dispute_reversal" => "dispute_reversal",
            "adjustment" if about_dispute => {
                if p.money("gross").unwrap_or(0) > 0 {
                    "dispute_reversal"
                } else {
                    "dispute"
                }
            }
            "adjustment" => "adjustment",
            "fee" | "stripe_fee" | "application_fee" => "fee",
            "reserve" | "reserve_transaction" | "reserved_funds" => "reserve",
            "transfer" => "transfer",
            _ => "other",
        };
        let source = p.text("source").filter(|s| !s.is_empty());
        let external = match entry_type {
            "charge" | "refund" | "payout" => source.unwrap_or(id),
            _ => id,
        };
        let (at, date) = timestamp(p, "created");
        let currency = self.currency_of(p);
        let gross = p.money("gross").unwrap_or(0);
        let fee = p.money("fee").unwrap_or(0);
        let net = p.money("net").unwrap_or(0);
        if gross.checked_sub(fee) != Some(net) {
            return Ok(Written::nothing(
                RowOutcome::NeedsReview,
                "does_not_add_up",
                "Amount minus fee is not the net on this line.",
            ));
        }
        let payout = if entry_type == "payout" { Some(external) } else { p.text("payout_id") };
        if let Some(found) = self.entry_exists(external, entry_type)? {
            self.conn.execute(
                "UPDATE processor_balance_entries SET payout_external_id = coalesce(payout_external_id, ?2) WHERE id = ?1",
                params![found, payout],
            )?;
            return self.already("processor_balance_entries", found, "balance transaction");
        }
        let entry = self.entry(
            &Entry {
                external_id: external,
                entry_type,
                at,
                date,
                gross,
                fee,
                net,
                currency: &currency,
                payout,
                description,
                card_brand: p.text("card_brand"),
            },
            source_row,
        )?;
        let mut written = Written::record(RefKind::BalanceEntry, entry);
        if fee != 0 {
            let (fee_kind, name) = match entry_type {
                "charge" => ("transaction", "Stripe processing fees"),
                "refund" => ("refund_fee_returned", "Stripe processing fee returned"),
                "dispute" | "dispute_reversal" => ("dispute", "Stripe dispute fee"),
                _ => ("other", "Stripe fee"),
            };
            let basis = (entry_type == "charge").then_some(gross);
            self.fee(Some(entry), fee_kind, name, fee, &currency, basis, date, source_row)?;
        }
        match entry_type {
            "charge" if self.existing("sales", "external_id", external)?.is_none() => {
                let sale = self.sale(
                    &Sale {
                        external_id: external,
                        at,
                        date,
                        gross,
                        discount: 0,
                        tax: 0,
                        tip: 0,
                        total: gross,
                        currency: &currency,
                        tender: "card",
                        card_brand: p.text("card_brand"),
                        channel: Some("online"),
                        order_ref: None,
                        payout,
                        customer: None,
                        location: None,
                    },
                    source_row,
                )?;
                written.record = Some(RecordRef { kind: RefKind::Sale, id: sale });
            }
            "refund" if self.existing("refunds", "external_id", external)?.is_none() => {
                self.conn.execute(
                    "INSERT INTO refunds (business_id, processor_id, external_id, refunded_at, refunded_date, amount_minor, currency, source_row_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![self.business, self.processor()?, external, at, date, gross.checked_abs().unwrap_or(0), currency, source_row],
                )?;
                written.record =
                    Some(RecordRef { kind: RefKind::Refund, id: self.conn.last_insert_rowid() });
            }
            "fee" => {
                let name = description.unwrap_or("Stripe fee");
                let lower = name.to_lowercase();
                let fee_kind = if lower.contains("instant") {
                    "instant_payout"
                } else if lower.contains("month") {
                    "monthly"
                } else {
                    "other"
                };
                self.fee(Some(entry), fee_kind, name, -gross, &currency, None, date, source_row)?;
            }
            "payout" if self.existing("payouts", "external_id", external)?.is_none() => {
                let arrival = p.date("payout_date").or(p.date("available_on")).unwrap_or(date);
                self.conn.execute(
                    "INSERT INTO payouts (business_id, processor_id, external_id, created_on, arrival_on, amount_minor, currency, status, source_row_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'paid', ?8)",
                    params![self.business, self.processor()?, external, date, arrival, -gross, currency, source_row],
                )?;
                written.record =
                    Some(RecordRef { kind: RefKind::Payout, id: self.conn.last_insert_rowid() });
            }
            _ => {}
        }
        Ok(written)
    }

    fn stripe_payout(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let id = p.text("id").unwrap_or_default();
        let amount = p.money("amount").unwrap_or(0);
        let arrival = p.date("arrival_date").unwrap_or_default();
        let status = payout_status(p.text("status"));
        if let Some(found) = self.existing("payouts", "external_id", id)? {
            // The payouts export is the authority on arrival and status.
            self.conn.execute(
                "UPDATE payouts SET arrival_on = ?2, status = ?3, bank_reference = coalesce(bank_reference, ?4) WHERE id = ?1",
                params![found, arrival, status, p.text("description")],
            )?;
            return self.already("payouts", found, "payout");
        }
        self.conn.execute(
            "INSERT INTO payouts (business_id, processor_id, external_id, created_on, arrival_on, amount_minor, currency, status, bank_reference, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![self.business, self.processor()?, id, p.date("created").unwrap_or(arrival), arrival, amount,
                self.currency_of(p), status, p.text("description"), source_row],
        )?;
        Ok(Written::record(RefKind::Payout, self.conn.last_insert_rowid()))
    }

    fn stripe_payment(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let id = p.text("id").unwrap_or_default();
        let status = p.text("status").unwrap_or_default().to_lowercase();
        if !(status.contains("paid")
            || status.contains("succeeded")
            || status.contains("refunded")
            || status.contains("disput"))
        {
            return Ok(Written::nothing(
                RowOutcome::Skipped,
                "not_paid",
                format!("Payment status is \"{status}\", so no money moved."),
            ));
        }
        let (at, date) = timestamp(p, "created");
        let currency = self.currency_of(p);
        let amount = p.money("amount").unwrap_or(0);
        let fee = p.money("fee").unwrap_or(0);
        let payout = p.text("payout_id");
        let customer = match p.text("customer") {
            Some(c) if !norm_name(c).is_empty() => Some(customer_id(self.conn, self.business, c)?),
            _ => None,
        };
        if let Some(found) = self.existing("sales", "external_id", id)? {
            self.conn.execute(
                "UPDATE sales SET customer_id = coalesce(customer_id, ?2), payout_external_id = coalesce(payout_external_id, ?3) WHERE id = ?1",
                params![found, customer, payout],
            )?;
            return self.already("sales", found, "payment");
        }
        let sale = self.sale(
            &Sale {
                external_id: id,
                at,
                date,
                gross: amount,
                discount: 0,
                tax: 0,
                tip: 0,
                total: amount,
                currency: &currency,
                tender: "card",
                card_brand: p.text("card_brand"),
                channel: Some("online"),
                order_ref: p.text("invoice_number"),
                payout,
                customer,
                location: None,
            },
            source_row,
        )?;
        if self.entry_exists(id, "charge")?.is_none() {
            let entry = self.entry(
                &Entry {
                    external_id: id,
                    entry_type: "charge",
                    at,
                    date,
                    gross: amount,
                    fee,
                    net: amount - fee,
                    currency: &currency,
                    payout,
                    description: p.text("description"),
                    card_brand: p.text("card_brand"),
                },
                source_row,
            )?;
            if fee != 0 {
                self.fee(
                    Some(entry),
                    "transaction",
                    "Stripe processing fees",
                    fee,
                    &currency,
                    Some(amount),
                    date,
                    source_row,
                )?;
            }
        }
        Ok(Written::record(RefKind::Sale, sale))
    }

    fn stripe_refund(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let id = p.text("id").unwrap_or_default();
        if p.text("status")
            .is_some_and(|s| matches!(s.to_lowercase().as_str(), "failed" | "canceled"))
        {
            return Ok(Written::nothing(
                RowOutcome::Skipped,
                "not_paid",
                "This refund did not go through.",
            ));
        }
        if let Some(found) = self.existing("refunds", "external_id", id)? {
            self.conn.execute(
                "UPDATE refunds SET reason = coalesce(reason, ?2) WHERE id = ?1",
                params![found, p.text("reason")],
            )?;
            let w = self.already("refunds", found, "refund")?;
            return Ok(match p.text("charge") {
                Some(c) => w.link("sale_ref", c).link("refund", found),
                None => w,
            });
        }
        let (at, date) = timestamp(p, "created");
        self.conn.execute(
            "INSERT INTO refunds (business_id, processor_id, external_id, refunded_at, refunded_date, amount_minor, currency, reason, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![self.business, self.processor()?, id, at, date, p.money("amount").unwrap_or(0).checked_abs().unwrap_or(0),
                self.currency_of(p), p.text("reason"), source_row],
        )?;
        let w = Written::record(RefKind::Refund, self.conn.last_insert_rowid());
        Ok(match p.text("charge") {
            Some(c) => w.link("sale_ref", c),
            None => w,
        })
    }

    fn stripe_dispute(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let id = p.text("id").unwrap_or_default();
        let status =
            match p.text("status").unwrap_or_default().to_lowercase().replace(' ', "_").as_str() {
                "needs_response" | "warning_needs_response" => "needs_response",
                "under_review" | "warning_under_review" => "under_review",
                "won" => "won",
                "lost" | "charge_refunded" => "lost",
                _ => "unknown",
            };
        let due = p.date("due");
        let fee = p.money("fee").unwrap_or(0).checked_abs().unwrap_or(0);
        if let Some(found) = self.existing("chargebacks", "external_id", id)? {
            self.conn.execute(
                "UPDATE chargebacks SET status = ?2, due_on = coalesce(?3, due_on) WHERE id = ?1",
                params![found, status, due],
            )?;
            return self.already("chargebacks", found, "dispute");
        }
        let invoice: Option<i64> = match p.text("invoice_number") {
            Some(n) => self
                .conn
                .query_row(
                    "SELECT id FROM customer_invoices WHERE business_id = ?1 AND number = ?2",
                    params![self.business, n],
                    |r| r.get(0),
                )
                .optional()?,
            None => None,
        };
        let (_, date) = timestamp(p, "created");
        self.conn.execute(
            "INSERT INTO chargebacks (business_id, processor_id, invoice_id, external_id, opened_on, due_on, amount_minor, fee_minor, currency, reason, status, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![self.business, self.processor()?, invoice, id, date, due, p.money("amount").unwrap_or(0).checked_abs().unwrap_or(0),
                fee, self.currency_of(p), p.text("reason"), status, source_row],
        )?;
        let w = Written::record(RefKind::Chargeback, self.conn.last_insert_rowid());
        Ok(match p.text("charge") {
            Some(c) => w.link("sale_ref", c),
            None => w,
        })
    }

    fn generic(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let (at, date) = timestamp(p, "date");
        let currency = self.currency_of(p);
        let gross = p.money("gross").unwrap_or(0);
        let fixed = p.money("fixed_fee").map(|f| f.checked_abs().unwrap_or(0));
        let percent = p.money("fee").map(|f| f.checked_abs().unwrap_or(0));
        let fee = match (percent, fixed, p.money("net")) {
            (None, None, Some(net)) => gross - net,
            _ => percent.unwrap_or(0) + fixed.unwrap_or(0),
        };
        let net = p.money("net").unwrap_or(gross - fee);
        if gross.checked_sub(fee) != Some(net) {
            return Ok(Written::nothing(
                RowOutcome::NeedsReview,
                "does_not_add_up",
                "Sales minus fee is not the net on this line.",
            ));
        }
        let txn = p.text("transaction_id");
        let batch = p.text("batch_id");
        let taken = |id: &str| -> ApiResult<bool> {
            Ok(self.conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM processor_balance_entries WHERE business_id = ?1
                     AND processor_id = ?2 AND external_id = ?3 AND occurred_date <> ?4)",
                params![self.business, self.processor()?, id, date],
                |r| r.get(0),
            )?)
        };
        // Rows without an identifier were told apart before they got here.
        let external = match (txn, batch) {
            (Some(t), _) if taken(t)? => format!("{t} {date}"),
            (Some(t), _) => t.to_string(),
            (None, Some(b)) => format!("batch {b} row {source_row}"),
            (None, None) => format!("row {date} {source_row}"),
        };
        let payout = batch
            .map(str::to_string)
            .or_else(|| p.date("payout_date").map(|d| format!("funding {d}")));
        let tender = p.text("tender").map(str::to_lowercase).unwrap_or_default();
        let tender = if tender.contains("cash") {
            "cash"
        } else if tender.contains("check") {
            "check"
        } else {
            "card"
        };
        let entry_type = if gross < 0 { "refund" } else { "charge" };
        if let Some(found) = self.entry_exists(&external, entry_type)? {
            return self.already("processor_balance_entries", found, "sale");
        }
        let location = location_id(self.conn, self.business, p.text("location"))?;
        let mut record = None;
        if txn.is_some() && gross >= 0 {
            let sale = self.sale(
                &Sale {
                    external_id: &external,
                    at,
                    date,
                    gross: gross - p.money("tax").unwrap_or(0) - p.money("tip").unwrap_or(0),
                    discount: 0,
                    tax: p.money("tax").unwrap_or(0),
                    tip: p.money("tip").unwrap_or(0),
                    total: gross,
                    currency: &currency,
                    tender,
                    card_brand: p.text("card_brand"),
                    channel: Some("in person"),
                    order_ref: None,
                    payout: payout.as_deref(),
                    customer: None,
                    location,
                },
                source_row,
            )?;
            record = Some(RecordRef { kind: RefKind::Sale, id: sale });
        }
        if tender == "card" {
            let entry = self.entry(
                &Entry {
                    external_id: &external,
                    entry_type,
                    at,
                    date,
                    gross,
                    fee,
                    net,
                    currency: &currency,
                    payout: payout.as_deref(),
                    description: p.text("description"),
                    card_brand: p.text("card_brand"),
                },
                source_row,
            )?;
            // Two columns stay two charges, so the rate and the per-item part can be told apart.
            let parts = match (percent, fixed) {
                (Some(percent), Some(fixed)) => vec![
                    ("transaction_percent", "Percentage fee", percent),
                    ("transaction_fixed", "Per-item fee", fixed),
                ],
                _ => vec![("transaction", "Processing fee", fee)],
            };
            for (kind, name, amount) in parts.into_iter().filter(|p| p.2 != 0) {
                self.fee(
                    Some(entry),
                    kind,
                    name,
                    amount,
                    &currency,
                    Some(gross),
                    date,
                    source_row,
                )?;
            }
            record = record.or(Some(RecordRef { kind: RefKind::BalanceEntry, id: entry }));
        }
        let mut written = match (&payout, tender) {
            (Some(id), "card") => {
                let sent = date;
                self.payout_add(
                    id,
                    sent,
                    p.date("payout_date"),
                    net,
                    &currency,
                    "paid",
                    source_row,
                )?
            }
            _ => Written::record(RefKind::Sale, 0),
        };
        written.record = record.or(written.record.filter(|r| r.id != 0));
        Ok(written)
    }

    fn invoice(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let customer =
            customer_id(self.conn, self.business, p.text("customer").unwrap_or_default())?;
        let number = p.text("number").unwrap_or_default();
        let amount = p.money("amount").unwrap_or(0);
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM customer_invoices WHERE business_id = ?1 AND customer_id = ?2 AND number = ?3",
                params![self.business, customer, number],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(found) = existing {
            return self.already("customer_invoices", found, "invoice");
        }
        let text = p.text("status").unwrap_or_default().to_lowercase();
        let paid = p.money("amount_paid").unwrap_or(0);
        let status = if text.contains("void") || text.contains("cancel") {
            "void"
        } else if text.contains("disput") {
            "disputed"
        } else if text.contains("partial") || (paid > 0 && paid < amount) {
            "partial"
        } else if (text.contains("paid") && !text.contains("unpaid"))
            || (amount > 0 && paid >= amount)
        {
            "paid"
        } else {
            "open"
        };
        self.conn.execute(
            "INSERT INTO customer_invoices (business_id, customer_id, number, issued_on, due_on, amount_minor, tax_minor, currency, status, notes, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![self.business, customer, number, p.date("issued"), p.date("due"), amount, p.money("tax").unwrap_or(0),
                self.currency_of(p), status, p.text("notes"), source_row],
        )?;
        Ok(Written::record(RefKind::Invoice, self.conn.last_insert_rowid()))
    }

    fn customer_payment(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let payer = p.text("customer").unwrap_or_default();
        let customer = customer_id(self.conn, self.business, payer)?;
        let amount = p.money("amount").unwrap_or(0);
        self.conn.execute(
            "INSERT INTO customer_payments (business_id, customer_id, received_on, amount_minor, currency, method, reference, payer_name_raw, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![self.business, customer, p.date("received"), amount, self.currency_of(p), p.text("method"), p.text("reference"), payer, source_row],
        )?;
        let payment = self.conn.last_insert_rowid();
        let written = Written::record(RefKind::CustomerPayment, payment);
        if let Some(number) = p.text("invoice_number") {
            let invoice: Option<(i64, i64)> = self
                .conn
                .query_row(
                    "SELECT i.id, i.amount_minor - coalesce((SELECT sum(amount_minor) FROM invoice_allocations a WHERE a.invoice_id = i.id), 0)
                     FROM customer_invoices i WHERE i.business_id = ?1 AND i.number = ?2 ORDER BY i.customer_id = ?3 DESC LIMIT 1",
                    params![self.business, number, customer],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((invoice, open)) = invoice.filter(|(_, open)| *open > 0 && amount > 0) {
                self.conn.execute(
                    "INSERT INTO invoice_allocations (business_id, invoice_id, payment_id, amount_minor, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![self.business, invoice, payment, amount.min(open), crate::dates::now_utc()],
                )?;
                refresh_invoice_status(self.conn, invoice)?;
            }
        }
        Ok(written)
    }

    fn vendor_bill(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let vendor = vendor_id(self.conn, self.business, p.text("vendor").unwrap_or_default())?;
        let number = p.text("number");
        let category = match p.text("category") {
            Some(c) => category_id(self.conn, self.business, c)?,
            None => None,
        };
        let po: Option<i64> = match p.text("po_number") {
            Some(n) => self
                .conn
                .query_row("SELECT id FROM purchase_orders WHERE business_id = ?1 AND vendor_id = ?2 AND number = ?3", params![self.business, vendor, n], |r| r.get(0))
                .optional()?,
            None => None,
        };
        let text = p.text("status").unwrap_or_default().to_lowercase();
        let status = ["approved", "scheduled", "partial", "void", "disputed"]
            .into_iter()
            .find(|s| text.contains(s))
            .unwrap_or(if text.contains("paid") && !text.contains("unpaid") {
                "paid"
            } else {
                "received"
            });
        self.conn.execute(
            "INSERT INTO vendor_bills (business_id, vendor_id, number, number_norm, issued_on, received_on, due_on, amount_minor,
                 tax_minor, surcharge_minor, currency, category_id, status, po_id, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![self.business, vendor, number, number.map(norm_number), p.date("issued"), p.date("received"), p.date("due"),
                p.money("amount"), p.money("tax").unwrap_or(0), p.money("surcharge").unwrap_or(0), self.currency_of(p),
                category, status, po, source_row],
        )?;
        let w = Written::record(RefKind::VendorBill, self.conn.last_insert_rowid());
        Ok(match p.text("po_number") {
            Some(n) => w.link("po_number", n),
            None => w,
        })
    }

    fn bill_line(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let (bill, vendor) =
            self.bill_for(p)?.ok_or_else(|| ApiError::internal("line without bill"))?;
        add_bill_line(
            self.conn,
            self.business,
            bill,
            vendor,
            &BillLine {
                line_no: p.text("line_no").and_then(|n| n.parse().ok()),
                kind: p.text("kind"),
                description: p.text("description").unwrap_or_default(),
                sku: p.text("sku"),
                quantity: p.micro("quantity"),
                unit: p.text("unit"),
                pack_size: p.micro("pack_size"),
                pack_unit: p.text("pack_unit"),
                unit_price: p.micro("unit_price"),
                total: p.money("total").unwrap_or(0),
            },
            self.currency,
            source_row,
        )?;
        let mut w = Written::record(RefKind::VendorBill, bill);
        w.depends_on = owner_of(self.conn, "vendor_bills", bill)?.filter(|o| *o != self.batch);
        Ok(w)
    }

    fn vendor_credit(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let vendor = vendor_id(self.conn, self.business, p.text("vendor").unwrap_or_default())?;
        let amount = p.money("amount").unwrap_or(0).checked_abs().unwrap_or(0);
        let applied: Option<i64> = match p.text("applied_bill") {
            Some(n) => self
                .conn
                .query_row("SELECT id FROM vendor_bills WHERE business_id = ?1 AND vendor_id = ?2 AND number_norm = ?3 LIMIT 1", params![self.business, vendor, norm_number(n)], |r| r.get(0))
                .optional()?,
            None => None,
        };
        let used = p.text("applied_bill").map_or(0, |_| amount);
        self.conn.execute(
            "INSERT INTO vendor_credits (business_id, vendor_id, number, issued_on, amount_minor, currency, reason, applied_bill_id, applied_minor, status, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![self.business, vendor, p.text("number"), p.date("issued"), amount, self.currency_of(p), p.text("reason"),
                applied, used, if used > 0 { "applied" } else { "open" }, source_row],
        )?;
        Ok(Written::record(RefKind::VendorCredit, self.conn.last_insert_rowid()))
    }

    fn purchase_order(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let vendor = vendor_id(self.conn, self.business, p.text("vendor").unwrap_or_default())?;
        let number = p.text("po_number").unwrap_or_default();
        let quantity = p.micro("quantity").unwrap_or(0);
        let price = p.micro("unit_price");
        let scale = 10_i128.pow(exponent(self.currency));
        let total = p.money("total").or_else(|| {
            price.and_then(|u| {
                i64::try_from(i128::from(u) * i128::from(quantity) * scale / 1_000_000_000_000).ok()
            })
        });
        let existing: Option<i64> = self
            .conn
            .query_row("SELECT id FROM purchase_orders WHERE business_id = ?1 AND vendor_id = ?2 AND number = ?3", params![self.business, vendor, number], |r| r.get(0))
            .optional()?;
        let (po, depends) = match existing {
            Some(po) => {
                (po, owner_of(self.conn, "purchase_orders", po)?.filter(|o| *o != self.batch))
            }
            None => {
                self.conn.execute(
                    "INSERT INTO purchase_orders (business_id, vendor_id, number, ordered_on, expected_on, total_minor, currency, source_row_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7)",
                    params![self.business, vendor, number, p.date("ordered"), p.date("expected"), self.currency_of(p), source_row],
                )?;
                let po = self.conn.last_insert_rowid();
                self.conn.execute(
                    "UPDATE vendor_bills SET po_id = ?1 WHERE business_id = ?2 AND vendor_id = ?3 AND po_id IS NULL
                         AND source_row_id IN (SELECT id FROM source_rows WHERE json_extract(raw_json, '$.po_number') = ?4)",
                    params![po, self.business, vendor, number],
                )?;
                (po, None)
            }
        };
        let line: i64 = match p.text("line_no").and_then(|n| n.parse().ok()) {
            Some(n) => n,
            None => self.conn.query_row(
                "SELECT coalesce(max(line_no), 0) + 1 FROM purchase_order_lines WHERE po_id = ?1",
                [po],
                |r| r.get(0),
            )?,
        };
        let description = p.text("description").unwrap_or_default();
        let product = product_id(
            self.conn,
            self.business,
            p.text("sku"),
            description,
            p.text("unit"),
            source_row,
            false,
        )?;
        let inserted = self.conn.execute(
            "INSERT OR IGNORE INTO purchase_order_lines (business_id, po_id, line_no, product_id, sku, description, quantity_micro, unit, pack_size_micro, unit_price_micro, total_minor, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![self.business, po, line, product, p.text("sku"), description, quantity, p.text("unit"), p.micro("pack_size"), price, total, source_row],
        )?;
        if inserted == 0 {
            return Ok(Written::nothing(
                RowOutcome::NeedsReview,
                "conflict",
                format!("Purchase order {number} already has a different line {line}."),
            ));
        }
        self.conn.execute(
            "UPDATE purchase_orders SET total_minor = total_minor + ?2 WHERE id = ?1",
            params![po, total.unwrap_or(0)],
        )?;
        let mut w = Written::record(RefKind::PurchaseOrder, po)
            .link("po_add", po)
            .link("amount", total.unwrap_or(0));
        w.depends_on = depends;
        Ok(w)
    }

    fn receiving(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let vendor = vendor_id(self.conn, self.business, p.text("vendor").unwrap_or_default())?;
        let number = p.text("number").unwrap_or_default();
        let po: Option<i64> = match p.text("po_number") {
            Some(n) => self
                .conn
                .query_row("SELECT id FROM purchase_orders WHERE business_id = ?1 AND vendor_id = ?2 AND number = ?3", params![self.business, vendor, n], |r| r.get(0))
                .optional()?,
            None => None,
        };
        let existing: Option<i64> = self
            .conn
            .query_row("SELECT id FROM receiving_records WHERE business_id = ?1 AND vendor_id = ?2 AND number = ?3", params![self.business, vendor, number], |r| r.get(0))
            .optional()?;
        let (receipt, depends) = match existing {
            Some(r) => {
                (r, owner_of(self.conn, "receiving_records", r)?.filter(|o| *o != self.batch))
            }
            None => {
                self.conn.execute(
                    "INSERT INTO receiving_records (business_id, vendor_id, po_id, number, received_on, source_row_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![self.business, vendor, po, number, p.date("received"), source_row],
                )?;
                (self.conn.last_insert_rowid(), None)
            }
        };
        let line: i64 = match p.text("line_no").and_then(|n| n.parse().ok()) {
            Some(n) => n,
            None => self.conn.query_row(
                "SELECT coalesce(max(line_no), 0) + 1 FROM receiving_lines WHERE receiving_id = ?1",
                [receipt],
                |r| r.get(0),
            )?,
        };
        let description = p.text("description").unwrap_or_default();
        let po_line: Option<i64> = match po {
            Some(po) => self
                .conn
                .query_row(
                    "SELECT id FROM purchase_order_lines WHERE po_id = ?1 AND ((?2 IS NOT NULL AND sku = ?2) OR lower(description) = lower(?3))
                     ORDER BY line_no LIMIT 1",
                    params![po, p.text("sku"), description],
                    |r| r.get(0),
                )
                .optional()?,
            None => None,
        };
        let product = product_id(
            self.conn,
            self.business,
            p.text("sku"),
            description,
            p.text("unit"),
            source_row,
            false,
        )?;
        let inserted = self.conn.execute(
            "INSERT OR IGNORE INTO receiving_lines (business_id, receiving_id, line_no, po_line_id, product_id, sku, description, quantity_micro, unit, pack_size_micro, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![self.business, receipt, line, po_line, product, p.text("sku"), description, p.micro("quantity"), p.text("unit"), p.micro("pack_size"), source_row],
        )?;
        if inserted == 0 {
            return Ok(Written::nothing(
                RowOutcome::NeedsReview,
                "conflict",
                format!("Receipt {number} already has a different line {line}."),
            ));
        }
        let mut w = Written::record(RefKind::ReceivingRecord, receipt);
        w.depends_on = depends;
        Ok(w)
    }

    fn inventory(&self, p: &Parsed, source_row: i64) -> ApiResult<Written> {
        let sku = p.text("sku");
        let name = p.text("name").or(sku).unwrap_or_default();
        let product =
            product_id(self.conn, self.business, sku, name, p.text("unit"), source_row, true)?
                .unwrap_or(0);
        let location = location_id(self.conn, self.business, p.text("location"))?;
        self.conn.execute(
            "INSERT INTO inventory_snapshots (business_id, product_id, location_id, counted_on, quantity_micro, unit, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![self.business, product, location, p.date("counted_on"), p.micro("quantity"), p.text("unit"), source_row],
        )?;
        Ok(Written::record(RefKind::Product, product))
    }
}

struct RecipeLine {
    item: i64,
    ingredient: i64,
    /// Millionths of `unit` in one sold item.
    per_item: i64,
    unit: String,
}

/// Square's sale figures as (gross, discount) with `total = gross - discount + tax + tip`.
fn square_parts(p: &Parsed) -> Result<(i64, i64), String> {
    let total = p.money("total_collected").unwrap_or(0);
    let tax = p.money("tax").unwrap_or(0);
    let tip = p.money("tip").unwrap_or(0);
    let discount = p.money("discounts").unwrap_or(0).checked_abs().unwrap_or(0);
    let derived = total + discount - tax - tip;
    let Some(gross) = p.money("gross_sales") else { return Ok((derived, discount)) };
    let extras = p.money("service_charges").unwrap_or(0) + p.money("gift_card_sales").unwrap_or(0);
    let refunds = p.money("partial_refunds").unwrap_or(0);
    if derived == gross + extras + refunds {
        Ok((derived, discount))
    } else {
        Err("Gross sales, discounts, tax and tip do not add up to the total collected. Check the column mapping.".into())
    }
}

fn payout_status(text: Option<&str>) -> &'static str {
    match text.unwrap_or_default().to_lowercase().replace(' ', "_").as_str() {
        "pending" => "pending",
        "in_transit" | "sending" => "in_transit",
        "failed" => "failed",
        "canceled" | "cancelled" => "canceled",
        _ => "paid",
    }
}

pub struct BillLine<'a> {
    pub line_no: Option<i64>,
    pub kind: Option<&'a str>,
    pub description: &'a str,
    pub sku: Option<&'a str>,
    pub quantity: Option<i64>,
    pub unit: Option<&'a str>,
    pub pack_size: Option<i64>,
    pub pack_unit: Option<&'a str>,
    pub unit_price: Option<i64>,
    pub total: i64,
}

pub(crate) fn line_kind(kind: Option<&str>, description: &str) -> &'static str {
    let explicit = kind.map(|k| k.to_lowercase().replace(' ', "_"));
    // A tax return or a fee is never a product, even when the export calls the line an item.
    if explicit.as_deref().is_none_or(|k| k == "item") {
        let lower = description.to_lowercase();
        let has = |w: &str| lower.split(|c: char| !c.is_alphabetic()).any(|x| x == w);
        if has("tax") && (has("sales") || has("return") || has("prepayment") || has("payment")) {
            return "tax";
        }
        if has("fee") || has("fees") {
            return "other";
        }
    }
    let text = explicit.unwrap_or_else(|| description.to_lowercase());
    if text.contains("fuel") {
        "fuel_surcharge"
    } else if text.contains("surcharge") {
        "surcharge"
    } else if text.contains("delivery") || text.contains("freight") || text.contains("shipping") {
        "delivery"
    } else if text == "tax" || text.contains("sales tax") {
        "tax"
    } else if text.contains("discount") {
        "discount"
    } else {
        "item"
    }
}

/// Add a bill line, and for a priced item its cost per base unit.
pub fn add_bill_line(
    conn: &Connection,
    business: i64,
    bill: i64,
    vendor: i64,
    line: &BillLine<'_>,
    currency: &str,
    source_row: i64,
) -> ApiResult<()> {
    let kind = line_kind(line.kind, line.description);
    let line_no: i64 = match line.line_no {
        Some(n)
            if !conn
                .prepare("SELECT 1 FROM vendor_bill_lines WHERE bill_id = ?1 AND line_no = ?2")?
                .exists(params![bill, n])? =>
        {
            n
        }
        _ => conn.query_row(
            "SELECT coalesce(max(line_no), 0) + 1 FROM vendor_bill_lines WHERE bill_id = ?1",
            [bill],
            |r| r.get(0),
        )?,
    };
    let product = if kind == "item" {
        product_id(
            conn,
            business,
            line.sku,
            line.description,
            line.pack_unit.or(line.unit),
            source_row,
            true,
        )?
    } else {
        None
    };
    conn.execute(
        "INSERT INTO vendor_bill_lines (business_id, bill_id, line_no, kind, description, product_id, sku, quantity_micro, unit, pack_size_micro, pack_unit, unit_price_micro, total_minor, source_row_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![business, bill, line_no, kind, line.description, product, line.sku, line.quantity, line.unit, line.pack_size, line.pack_unit, line.unit_price, line.total, source_row],
    )?;
    let bill_line = conn.last_insert_rowid();
    // Surcharges on the bill header come from its lines when the header did not state them.
    if matches!(kind, "fuel_surcharge" | "surcharge" | "delivery") {
        conn.execute(
            "UPDATE vendor_bills SET surcharge_minor = max(surcharge_minor,
                 (SELECT coalesce(sum(total_minor), 0) FROM vendor_bill_lines WHERE bill_id = ?1 AND kind IN ('fuel_surcharge','surcharge','delivery')))
             WHERE id = ?1",
            [bill],
        )?;
    }
    let (Some(product), Some(quantity)) = (product, line.quantity.filter(|q| *q > 0)) else {
        return Ok(());
    };
    let base_unit = line.pack_unit.or(line.unit).unwrap_or("unit");
    let pack = line.pack_size.filter(|p| *p > 0).unwrap_or(1_000_000);
    // Millionths of a major unit per base unit: total / (quantity x pack size).
    let per = i128::from(quantity) * i128::from(pack) * 10_i128.pow(exponent(currency));
    let numerator = i128::from(line.total) * 1_000_000_000_000_000_000;
    let Ok(cost) = i64::try_from((numerator + per / 2) / per) else { return Ok(()) };
    conn.execute(
        "INSERT INTO product_cost_history (business_id, product_id, vendor_id, bill_line_id, effective_on, unit_cost_micro, base_unit, source_row_id)
         SELECT ?1, ?2, ?3, ?4, issued_on, ?5, ?6, ?7 FROM vendor_bills WHERE id = ?8",
        params![business, product, vendor, bill_line, cost, base_unit, source_row, bill],
    )?;
    Ok(())
}

pub fn refresh_invoice_status(conn: &Connection, invoice: i64) -> ApiResult<()> {
    conn.execute(
        "UPDATE customer_invoices SET status = CASE
             WHEN (SELECT coalesce(sum(amount_minor), 0) FROM invoice_allocations WHERE invoice_id = ?1) >= amount_minor THEN 'paid'
             WHEN (SELECT coalesce(sum(amount_minor), 0) FROM invoice_allocations WHERE invoice_id = ?1) > 0 THEN 'partial'
             ELSE 'open' END
         WHERE id = ?1 AND status IN ('open', 'partial', 'paid')",
        [invoice],
    )?;
    Ok(())
}

/// Connect records that arrived in different files, in any order. Safe to run repeatedly.
pub fn link(conn: &Connection, business: i64) -> ApiResult<()> {
    // Transfer exports say which deposit each transaction went into.
    conn.execute_batch("CREATE TEMP TABLE IF NOT EXISTS t_transfer (txn TEXT PRIMARY KEY, payout TEXT); DELETE FROM t_transfer;")?;
    conn.execute(
        "INSERT OR IGNORE INTO t_transfer
         SELECT json_extract(raw_json, '$.txn'), json_extract(raw_json, '$.payout') FROM source_rows
         WHERE business_id = ?1 AND outcome = 'accepted' AND json_extract(raw_json, '$.txn') IS NOT NULL",
        [business],
    )?;
    conn.execute(
        "UPDATE processor_balance_entries SET payout_external_id = (SELECT payout FROM t_transfer WHERE txn = external_id)
         WHERE business_id = ?1 AND payout_external_id IS NULL AND external_id IN (SELECT txn FROM t_transfer)",
        [business],
    )?;
    let statements = [
        "UPDATE processor_balance_entries SET sale_id = (SELECT s.id FROM sales s WHERE s.business_id = processor_balance_entries.business_id
             AND s.processor_id = processor_balance_entries.processor_id AND s.external_id = processor_balance_entries.external_id)
         WHERE business_id = ?1 AND sale_id IS NULL AND entry_type = 'charge'",
        "UPDATE processor_balance_entries SET payout_id = (SELECT p.id FROM payouts p WHERE p.business_id = processor_balance_entries.business_id
             AND p.processor_id = processor_balance_entries.processor_id AND p.external_id = processor_balance_entries.payout_external_id)
         WHERE business_id = ?1 AND payout_id IS NULL AND payout_external_id IS NOT NULL",
        "UPDATE sales SET payout_external_id = (SELECT e.payout_external_id FROM processor_balance_entries e WHERE e.sale_id = sales.id AND e.entry_type = 'charge' LIMIT 1)
         WHERE business_id = ?1 AND payout_external_id IS NULL",
        "UPDATE processor_fees SET
             payout_id = (SELECT payout_id FROM processor_balance_entries e WHERE e.id = processor_fees.balance_entry_id),
             sale_id = (SELECT sale_id FROM processor_balance_entries e WHERE e.id = processor_fees.balance_entry_id)
         WHERE business_id = ?1 AND balance_entry_id IS NOT NULL AND (payout_id IS NULL OR sale_id IS NULL)",
        "UPDATE refunds SET sale_id = (SELECT s.id FROM source_rows r, sales s WHERE r.id = refunds.source_row_id AND s.business_id = refunds.business_id
             AND s.processor_id = refunds.processor_id AND (s.external_id = json_extract(r.raw_json, '$.sale_ref') OR s.order_ref = json_extract(r.raw_json, '$.sale_ref')) LIMIT 1)
         WHERE business_id = ?1 AND sale_id IS NULL",
        "UPDATE refunds SET sale_id = (SELECT s.id FROM source_rows r, sales s WHERE json_extract(r.raw_json, '$.refund') = refunds.id AND r.business_id = refunds.business_id
             AND s.business_id = refunds.business_id AND s.external_id = json_extract(r.raw_json, '$.sale_ref') LIMIT 1)
         WHERE business_id = ?1 AND sale_id IS NULL",
        "UPDATE refunds SET payout_id = (SELECT e.payout_id FROM processor_balance_entries e WHERE e.business_id = refunds.business_id
             AND e.processor_id = refunds.processor_id AND e.external_id = refunds.external_id AND e.entry_type = 'refund')
         WHERE business_id = ?1 AND payout_id IS NULL",
        "UPDATE chargebacks SET sale_id = (SELECT s.id FROM source_rows r, sales s WHERE r.id = chargebacks.source_row_id AND s.business_id = chargebacks.business_id
             AND s.external_id = json_extract(r.raw_json, '$.sale_ref') LIMIT 1)
         WHERE business_id = ?1 AND sale_id IS NULL",
        "UPDATE sales SET status = CASE WHEN (SELECT sum(amount_minor) FROM refunds r WHERE r.sale_id = sales.id) >= total_minor THEN 'refunded' ELSE 'partially_refunded' END
         WHERE business_id = ?1 AND status <> 'voided' AND id IN (SELECT sale_id FROM refunds WHERE business_id = ?1 AND sale_id IS NOT NULL)",
    ];
    for sql in statements {
        conn.execute(sql, [business])?;
    }
    // Signed contributions of each linked entry to its payout.
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS t_new (id INTEGER PRIMARY KEY); DELETE FROM t_new;",
    )?;
    conn.execute(
        "INSERT INTO t_new SELECT e.id FROM processor_balance_entries e WHERE e.business_id = ?1 AND e.payout_id IS NOT NULL
             AND e.entry_type <> 'payout' AND NOT EXISTS (SELECT 1 FROM payout_components c WHERE c.balance_entry_id = e.id)",
        [business],
    )?;
    let parts = [
        // A sale's tip and tax are listed on their own lines.
        ("'sale'", "e.gross_minor - coalesce(s.tip_minor, 0) - coalesce(s.tax_minor, 0)", "e.entry_type = 'charge'"),
        ("'tip'", "s.tip_minor", "e.entry_type = 'charge' AND s.tip_minor <> 0"),
        ("'tax'", "s.tax_minor", "e.entry_type = 'charge' AND s.tax_minor <> 0"),
        ("CASE e.entry_type WHEN 'refund' THEN 'refund' WHEN 'dispute' THEN 'chargeback' WHEN 'dispute_reversal' THEN 'chargeback'
              WHEN 'fee' THEN 'fee' WHEN 'adjustment' THEN 'adjustment' WHEN 'reserve' THEN 'reserve' ELSE 'other' END",
         "e.gross_minor", "e.entry_type <> 'charge'"),
        ("'fee'", "-e.fee_minor", "e.fee_minor <> 0"),
    ];
    for (kind, amount, when) in parts {
        conn.execute(
            &format!(
                "INSERT INTO payout_components (business_id, payout_id, balance_entry_id, kind, amount_minor, source_row_id)
                 SELECT e.business_id, e.payout_id, e.id, {kind}, {amount}, e.source_row_id
                 FROM t_new n JOIN processor_balance_entries e ON e.id = n.id LEFT JOIN sales s ON s.id = e.sale_id
                 WHERE {when}"
            ),
            [],
        )?;
    }
    drop_covered_statement_fees(conn, business)
}

/// A statement's summary of transaction fees repeats what the per-sale export already says.
/// Keeps the per-sale rows and marks the statement line, so nothing is counted twice.
fn drop_covered_statement_fees(conn: &Connection, business: i64) -> ApiResult<()> {
    let covered: Vec<(i64, i64, i64)> = conn
        .prepare(
            "SELECT f.id, f.source_row_id, (SELECT r2.import_batch_id FROM processor_fees g JOIN source_rows r2 ON r2.id = g.source_row_id
                  WHERE g.business_id = f.business_id AND g.processor_id = f.processor_id AND g.balance_entry_id IS NOT NULL
                    AND substr(g.charged_on, 1, 7) = substr(f.charged_on, 1, 7) LIMIT 1) AS owner
             FROM processor_fees f JOIN source_rows r ON r.id = f.source_row_id
             WHERE f.business_id = ?1 AND f.fee_kind = 'transaction' AND f.balance_entry_id IS NULL AND r.page IS NOT NULL
               AND owner IS NOT NULL",
        )?
        .query_map([business], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (fee, row, owner) in covered {
        conn.execute("DELETE FROM processor_fees WHERE id = ?1", [fee])?;
        conn.execute(
            "UPDATE source_rows SET outcome = 'duplicate', reason_code = 'already_imported',
                 reason = 'Transaction fees for this month are already counted from the per-sale file.',
                 raw_json = json_set(raw_json, '$.depends_on', ?2) WHERE id = ?1",
            params![row, owner],
        )?;
    }
    Ok(())
}
