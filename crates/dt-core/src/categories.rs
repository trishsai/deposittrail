//! Categories, rules and spending.
//!
//! Money out by category (docs/API.md): bank and card outflows that are not transfers, plus
//! processor fees withheld from payouts under Fees, less refunds received in an expense
//! category.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::json;

use crate::api::types::{
    Avail, BusinessIdReq, Category, CategoryAmount, CategoryAssignReq, CategoryAssignResult,
    CategoryCreateReq, CategoryDetail, CategoryDetailReq, CategoryKind, CategoryRule,
    CategoryRuleSaveReq, CategorySpend, CategoryTag, CategoryUpdateReq, Drill, IdReq, MatchType,
    MerchantSpend, Ok, Period, PeriodKind, RecordRef, RefKind, RowPage, RowSet, RowsQueryReq,
    RuleField, Spending, SpendingBucket, SpendingReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};
use crate::shared::resolve_period;
use crate::support::{self, Biz, Row};

const DEFINITION: &str = "Bank and card payments out, excluding transfers between your own \
accounts, plus processor fees withheld from payouts, less refunds received in a spending category.";

fn kind_str(k: CategoryKind) -> &'static str {
    match k {
        CategoryKind::Expense => "expense",
        CategoryKind::Income => "income",
        CategoryKind::Transfer => "transfer",
    }
}

fn read_category(r: &rusqlite::Row<'_>) -> rusqlite::Result<Category> {
    let kind: String = r.get(3)?;
    Ok(Category {
        id: r.get(0)?,
        key: r.get(1)?,
        name: r.get(2)?,
        kind: match kind.as_str() {
            "income" => CategoryKind::Income,
            "transfer" => CategoryKind::Transfer,
            _ => CategoryKind::Expense,
        },
        colour_key: r.get(4)?,
        custom_colour: r.get(5)?,
        is_custom: r.get(6)?,
    })
}

const COLUMNS: &str = "id, key, name, kind, colour_key, custom_colour, is_custom";

fn all(conn: &Connection, business_id: i64) -> ApiResult<Vec<Category>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM categories WHERE business_id = ?1 ORDER BY sort_order, id"
    ))?;
    let rows = stmt.query_map([business_id], read_category)?.collect::<Result<_, _>>()?;
    Ok(rows)
}

fn one(conn: &Connection, business_id: i64, id: i64) -> ApiResult<Category> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM categories WHERE business_id = ?1 AND id = ?2"),
        [business_id, id],
        read_category,
    )
    .optional()?
    .ok_or_else(|| ApiError::not_found("that category"))
}

/// Op `categories_list`. Categories with colours.
pub fn list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<Category>> {
    ctx.db.read(|c| all(c, req.business_id))
}

fn check_name(name: &str) -> ApiResult<&str> {
    let name = name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err(ApiError::invalid("enter a category name of up to 80 characters"));
    }
    Ok(name)
}

fn check_colour(colour: &str) -> ApiResult<()> {
    let ok = colour.len() == 7
        && colour.starts_with('#')
        && colour[1..].chars().all(|c| c.is_ascii_hexdigit());
    if ok { Ok(()) } else { Err(ApiError::invalid("a color is written as #rrggbb")) }
}

/// Refuse a name another category of this business already has, whatever its case.
fn name_is_free(conn: &Connection, business: i64, name: &str, except: i64) -> ApiResult<()> {
    let taken = conn
        .prepare("SELECT name FROM categories WHERE business_id = ?1 AND id <> ?2")?
        .query_map(params![business, except], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .find(|other| other.to_lowercase() == name.to_lowercase());
    match taken {
        Some(other) => {
            Err(ApiError::invalid(format!("there is already a category called {other}")))
        }
        None => Ok(()),
    }
}

/// Op `category_create`. Add a custom category.
pub fn create(ctx: &Ctx, req: CategoryCreateReq) -> ApiResult<Category> {
    let name = check_name(&req.name)?;
    if req.colour_key.trim().is_empty() || req.colour_key.len() > 40 {
        return Err(ApiError::invalid("choose a color"));
    }
    let custom = req.custom_colour.as_deref().filter(|c| !c.is_empty());
    if let Some(c) = custom {
        check_colour(c)?;
    }
    ctx.db.write(|tx| {
        crate::business::get(tx, req.business_id)?;
        name_is_free(tx, req.business_id, name, 0)?;
        tx.execute(
            "INSERT INTO categories (business_id, name, kind, colour_key, custom_colour,
                 is_custom, sort_order) VALUES (?1, ?2, ?3, ?4, ?5, 1, 200)",
            params![req.business_id, name, kind_str(req.kind), req.colour_key, custom],
        )?;
        let id = tx.last_insert_rowid();
        support::audit(tx, req.business_id, "category.create", ("category", id), json!({}))?;
        one(tx, req.business_id, id)
    })
}

/// Op `category_update`. Rename or recolour.
pub fn update(ctx: &Ctx, req: CategoryUpdateReq) -> ApiResult<Category> {
    ctx.db.write(|tx| {
        let before = one(tx, req.business_id, req.id)?;
        let name = match req.name.as_deref() {
            Some(n) => check_name(n)?.to_string(),
            None => before.name.clone(),
        };
        let colour_key = req.colour_key.clone().unwrap_or_else(|| before.colour_key.clone());
        let custom = match req.custom_colour.as_deref() {
            Some("") => None,
            Some(c) => {
                check_colour(c)?;
                Some(c.to_string())
            }
            None => before.custom_colour.clone(),
        };
        name_is_free(tx, req.business_id, &name, req.id)?;
        tx.execute(
            "UPDATE categories SET name = ?1, colour_key = ?2, custom_colour = ?3 WHERE id = ?4",
            params![name, colour_key, custom, req.id],
        )?;
        support::audit(
            tx,
            req.business_id,
            "category.update",
            ("category", req.id),
            json!({ "name_before": before.name, "colour_before": before.custom_colour }),
        )?;
        one(tx, req.business_id, req.id)
    })
}

/// Every contribution to spending in a date range. Refunds and returned fees are negative.
fn contributions(conn: &Connection, biz: &Biz, start: &str, end: &str) -> ApiResult<Vec<Row>> {
    let mut out = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT t.id, t.posted_on, t.description_raw, t.counterparty_raw, t.amount_minor,
                t.category_id, t.source_row_id
         FROM bank_transactions t
         JOIN accounts a ON a.id = t.account_id
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.business_id = ?1 AND t.posted_on BETWEEN ?2 AND ?3 AND t.currency = ?4
           AND a.kind IN ('checking','savings','credit_card','cash')
           AND COALESCE(c.kind, '') <> 'transfer'
           AND (t.amount_minor < 0 OR c.kind = 'expense')
           AND NOT EXISTS (SELECT 1 FROM match_members m
                JOIN match_groups g ON g.id = m.match_group_id
                WHERE m.record_kind = 'bank_transaction' AND m.record_id = t.id
                  AND g.kind = 'transfer' AND g.status IN ('auto_confirmed','approved')) ORDER BY t.posted_on, t.id",
    )?;
    let mut rows = stmt.query(params![biz.id, start, end, biz.currency])?;
    while let Some(r) = rows.next()? {
        let amount: i64 = r.get(4)?;
        let mut row = Row::new(
            RefKind::BankTransaction,
            r.get(0)?,
            Some(r.get(1)?),
            r.get(2)?,
            amount.checked_neg().ok_or_else(|| ApiError::internal("amount is too large"))?,
        )
        .source(r.get(6)?);
        row.counterparty = r.get(3)?;
        row.category_id = r.get(5)?;
        out.push(row);
    }

    let fees_category: Option<i64> = conn
        .query_row(
            "SELECT id FROM categories WHERE business_id = ?1 AND key = 'fees'",
            [biz.id],
            |r| r.get(0),
        )
        .optional()?;
    // A fee the processor debits from the bank is already counted as that bank payment.
    let mut stmt = conn.prepare(
        "SELECT f.id, f.charged_on, f.original_name, p.name, f.amount_minor, f.source_row_id
         FROM processor_fees f JOIN processors p ON p.id = f.processor_id
         WHERE f.business_id = ?1 AND f.charged_on BETWEEN ?2 AND ?3 AND f.currency = ?4
           AND NOT (f.payout_id IS NULL AND f.balance_entry_id IS NULL AND EXISTS (
                SELECT 1 FROM bank_transactions t WHERE t.business_id = f.business_id
                  AND t.amount_minor < 0
                  AND instr(upper(t.description_raw),
                            upper(substr(p.name, 1, instr(p.name || ' ', ' ') - 1))) > 0
                  AND t.posted_on BETWEEN f.charged_on AND date(f.charged_on, '+45 days'))) ORDER BY f.charged_on, f.id",
    )?;
    let mut rows = stmt.query(params![biz.id, start, end, biz.currency])?;
    while let Some(r) = rows.next()? {
        let name: String = r.get(2)?;
        let processor: String = r.get(3)?;
        let mut row = Row::new(RefKind::ProcessorFee, r.get(0)?, Some(r.get(1)?), name, r.get(4)?)
            .party(processor)
            .source(r.get(5)?);
        row.category_id = fees_category;
        out.push(row);
    }
    Ok(out)
}

/// Every line of spending in a date range, for a question that adds it up its own way, and the
/// first day anything was recorded. `None` when no statement has been imported.
pub(crate) fn lines(
    conn: &Connection,
    business_id: i64,
    start: &str,
    end: &str,
) -> ApiResult<Option<(Vec<Row>, String)>> {
    let biz = Biz::load(conn, business_id)?;
    let first: Option<String> = conn.query_row(
        "SELECT min(posted_on) FROM bank_transactions WHERE business_id = ?1",
        [biz.id],
        |r| r.get(0),
    )?;
    let Some(first) = first else { return Ok(None) };
    Ok(Some((contributions(conn, &biz, start, end)?, first)))
}

fn sum_where(rows: &[Row], keep: impl Fn(&Row) -> bool) -> i64 {
    rows.iter().filter(|r| keep(r)).map(|r| r.amount).fold(0, i64::saturating_add)
}

fn in_range(r: &Row, p: &Period) -> bool {
    r.date.as_deref().is_some_and(|d| d >= p.start.as_str() && d <= p.end.as_str())
}

/// The selected period and up to five before it, oldest first.
fn six_periods(kind: PeriodKind, current: &Period) -> ApiResult<Vec<Period>> {
    let mut out = vec![current.clone()];
    while out.len() < 6 {
        let Some(first) = out.first() else { break };
        let Some(prev) = support::previous_period(kind, first)? else { break };
        out.insert(0, prev);
    }
    Ok(out)
}

struct SpendingData {
    rows: Vec<Row>,
    periods: Vec<Period>,
    previous: Option<Period>,
    current: Period,
}

fn load(
    conn: &Connection,
    biz: &Biz,
    selector: Option<&crate::api::types::PeriodSelector>,
) -> ApiResult<SpendingData> {
    let kind = support::kind_of(selector);
    let current = resolve_period(selector, biz.as_of)?;
    let periods = six_periods(kind, &current)?;
    let previous = support::previous_period(kind, &current)?;
    let start = periods.first().map_or(current.start.clone(), |p| p.start.clone());
    let rows = contributions(conn, biz, &start, &current.end)?;
    Ok(SpendingData { rows, periods, previous, current })
}

fn tag(c: &Category) -> CategoryTag {
    CategoryTag {
        r#ref: RecordRef { kind: RefKind::Category, id: c.id },
        name: c.name.clone(),
        colour_key: c.colour_key.clone(),
        custom_colour: c.custom_colour.clone(),
    }
}

fn spend_for(biz: &Biz, data: &SpendingData, category: &Category, total: i64) -> CategorySpend {
    let id = Some(category.id);
    let amount = sum_where(&data.rows, |r| r.category_id == id && in_range(r, &data.current));
    let change = data.previous.as_ref().and_then(|p| {
        let before = sum_where(&data.rows, |r| r.category_id == id && in_range(r, p));
        // A zero or negative base gives no meaningful percentage.
        (before > 0).then(|| support::ppm(amount.saturating_sub(before), before)).flatten()
    });
    CategorySpend {
        category: tag(category),
        amount: biz.money(amount),
        share_ppm: if total > 0 { support::ppm(amount, total).unwrap_or(0) } else { 0 },
        change_ppm: change,
        sparkline: data
            .periods
            .iter()
            .map(|p| sum_where(&data.rows, |r| r.category_id == id && in_range(r, p)))
            .collect(),
        drill: Drill::rows(
            biz.id,
            RowSet::Category {
                category_id: id,
                period: support::custom(&data.current.start, &data.current.end),
            },
        ),
    }
}

fn buckets(biz: &Biz, data: &SpendingData, only: Option<i64>) -> Vec<SpendingBucket> {
    data.periods
        .iter()
        .map(|p| {
            let mut by: BTreeMap<i64, i64> = BTreeMap::new();
            let mut total = 0_i64;
            for r in data.rows.iter().filter(|r| in_range(r, p)) {
                if only.is_some() && r.category_id != only {
                    continue;
                }
                total = total.saturating_add(r.amount);
                if let Some(id) = r.category_id {
                    let slot = by.entry(id).or_default();
                    *slot = slot.saturating_add(r.amount);
                }
            }
            let period = support::custom(&p.start, &p.end);
            SpendingBucket {
                label: p.label.clone(),
                start: p.start.clone(),
                end: p.end.clone(),
                total: biz.money(total),
                by_category: by
                    .into_iter()
                    .map(|(category_id, v)| CategoryAmount { category_id, amount: biz.money(v) })
                    .collect(),
                drill: Drill::rows(
                    biz.id,
                    match only {
                        Some(id) => RowSet::Category { category_id: Some(id), period },
                        None => RowSet::Spending { period },
                    },
                ),
            }
        })
        .collect()
}

/// Op `spending_get`. Spending by category over a period.
pub fn spending(ctx: &Ctx, req: SpendingReq) -> ApiResult<Avail<Spending>> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let has_data: bool = c.query_row(
            "SELECT EXISTS (SELECT 1 FROM bank_transactions WHERE business_id = ?1)
                 OR EXISTS (SELECT 1 FROM processor_fees WHERE business_id = ?1)",
            [biz.id],
            |r| r.get(0),
        )?;
        if !has_data {
            return Ok(Avail::NotAvailable {
                reason: "No bank or card transactions have been imported.".into(),
                needs: vec!["A bank or card statement export".into()],
            });
        }
        let data = load(c, &biz, req.period.as_ref())?;
        let total = sum_where(&data.rows, |r| in_range(r, &data.current));
        let mut categories: Vec<CategorySpend> = all(c, biz.id)?
            .iter()
            .filter(|cat| cat.kind == CategoryKind::Expense)
            .map(|cat| spend_for(&biz, &data, cat, total))
            .filter(|s| s.amount.minor != 0 || s.sparkline.iter().any(|v| *v != 0))
            .collect();
        categories.sort_by_key(|s| std::cmp::Reverse(s.amount.minor));
        let uncategorised =
            sum_where(&data.rows, |r| r.category_id.is_none() && in_range(r, &data.current));
        let selector = support::custom(&data.current.start, &data.current.end);
        Ok(Avail::Ok {
            data: Spending {
                series: buckets(&biz, &data, None),
                period: support::labelled(&biz, data.current.clone(), data.previous.as_ref())?,
                total: biz.money(total),
                total_drill: Drill::rows(biz.id, RowSet::Spending { period: selector.clone() }),
                categories,
                uncategorised: biz.money(uncategorised),
                uncategorised_drill: Drill::rows(
                    biz.id,
                    RowSet::Category { category_id: None, period: selector },
                ),
            },
        })
    })
}

/// Op `category_detail`. One category: trend, merchants and rows.
pub fn detail(ctx: &Ctx, req: CategoryDetailReq) -> ApiResult<CategoryDetail> {
    ctx.db.read(|c| {
        let biz = Biz::load(c, req.business_id)?;
        let category = one(c, biz.id, req.category_id)?;
        let data = load(c, &biz, req.period.as_ref())?;
        let total = sum_where(&data.rows, |r| in_range(r, &data.current));
        let mine: Vec<&Row> = data
            .rows
            .iter()
            .filter(|r| r.category_id == Some(category.id) && in_range(r, &data.current))
            .collect();
        let mut merchants: BTreeMap<String, (i64, Vec<RecordRef>)> = BTreeMap::new();
        for r in &mine {
            let name = r.counterparty.clone().unwrap_or_else(|| r.description.clone());
            let slot = merchants.entry(name).or_default();
            slot.0 = slot.0.saturating_add(r.amount);
            slot.1.push(RecordRef { kind: r.kind, id: r.id });
        }
        let mut merchants: Vec<MerchantSpend> = merchants
            .into_iter()
            .map(|(name, (amount, refs))| MerchantSpend {
                name,
                amount: biz.money(amount),
                count: i64::try_from(refs.len()).unwrap_or(i64::MAX),
                drill: Drill::rows(biz.id, RowSet::Records { refs }),
            })
            .collect();
        merchants.sort_by_key(|m| std::cmp::Reverse(m.amount.minor));
        let mut recent: Vec<Row> = mine.iter().map(|r| (*r).clone()).collect();
        recent.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
        recent.truncate(20);
        let previous = data.previous.as_ref().map(|p| {
            biz.money(sum_where(&data.rows, |r| {
                r.category_id == Some(category.id) && in_range(r, p)
            }))
        });
        Ok(CategoryDetail {
            spend: spend_for(&biz, &data, &category, total),
            series: buckets(&biz, &data, Some(category.id)),
            period: support::labelled(&biz, data.current.clone(), data.previous.as_ref())?,
            previous,
            merchants,
            recent: support::evidence(c, &biz, &recent)?,
        })
    })
}

/// Rows for the Category and Spending row sets, called by `transactions::rows_query`.
pub fn rows(conn: &Connection, req: &RowsQueryReq) -> ApiResult<RowPage> {
    let biz = Biz::load(conn, req.business_id)?;
    let (category, selector) = match &req.query {
        RowSet::Category { category_id, period } => (Some(*category_id), period),
        RowSet::Spending { period } => (None, period),
        _ => return Err(ApiError::invalid("that row set does not belong to categories")),
    };
    let period = resolve_period(Some(selector), biz.as_of)?;
    let mut rows = contributions(conn, &biz, &period.start, &period.end)?;
    let title = match category {
        Some(Some(id)) => {
            rows.retain(|r| r.category_id == Some(id));
            format!("{}, {}", one(conn, biz.id, id)?.name, period.label)
        }
        Some(None) => {
            rows.retain(|r| r.category_id.is_none());
            format!("Uncategorized, {}", period.label)
        }
        None => format!("Money out, {}", period.label),
    };
    support::page(conn, &biz, req, &title, DEFINITION, rows)
}

/// Words that place a payment without any rule. Whole-word phrases on normalised text.
const BUILTIN: &[(&str, &[&str])] = &[
    (
        "transfer",
        &[
            "ONLINE TRANSFER",
            "TRANSFER TO SAVINGS",
            "TRANSFER FROM SAVINGS",
            "TRANSFER TO CHECKING",
            "TRANSFER FROM CHECKING",
            "CARD PAYMENT",
            "VISA PAYMENT",
            "PAYMENT THANK YOU",
        ],
    ),
    ("payroll", &["PAYROLL"]),
    ("rent", &["RENT"]),
    ("taxes", &["SALES TAX", "DEPT OF REVENUE", "CDTFA", "IRS"]),
    ("insurance", &["INSURANCE"]),
    ("utilities", &["ELECTRIC", "WATER UTILITY", "INTERNET"]),
    ("fees", &["SERVICE CHARGE", "MAINTENANCE FEE", "OVERDRAFT FEE"]),
    ("sales", &["SQUARE", "STRIPE", "HARBORLINE"]),
];

fn matches(pattern: &str, match_type: &str, text: &str) -> bool {
    let p = support::normalise(pattern);
    if p.is_empty() {
        return false;
    }
    match match_type {
        "exact" => text == p,
        "prefix" => text.starts_with(&p),
        _ => text.contains(&p),
    }
}

/// Categorise uncategorised bank transactions from the enabled rules (never overrides an
/// owner's choice). Returns the number changed. Called by `pipeline::after_import`.
/// id, amount, description, counterparty, account, processor of an uncategorised row.
type Pending = (i64, i64, String, Option<String>, Option<i64>, Option<i64>);

pub fn apply_rules(conn: &Connection, business_id: i64) -> ApiResult<usize> {
    let rules: Vec<(i64, String, String, String)> = conn
        .prepare(
            "SELECT category_id, field, pattern, match_type FROM category_rules
             WHERE business_id = ?1 AND enabled = 1
             ORDER BY priority, length(pattern) DESC, id",
        )?
        .query_map([business_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let keys: BTreeMap<String, i64> = conn
        .prepare(
            "SELECT key, id FROM categories WHERE business_id = ?1 AND key IS NOT NULL ORDER BY id",
        )?
        .query_map([business_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    // Vendors whose category is known, by every name they are known under.
    let vendors: Vec<(i64, String, i64)> = conn
        .prepare(
            "SELECT v.id, v.name, v.category_id FROM vendors v
             WHERE v.business_id = ?1 AND v.category_id IS NOT NULL
             UNION ALL
             SELECT v.id, a.alias, v.category_id FROM vendor_aliases a
             JOIN vendors v ON v.id = a.vendor_id
             WHERE a.business_id = ?1 AND v.category_id IS NOT NULL ORDER BY 1, 2",
        )?
        .query_map([business_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let pending: Vec<Pending> = conn
        .prepare(
            "SELECT t.id, t.amount_minor, t.description_raw, t.counterparty_raw, t.vendor_id,
                    (SELECT b.category_id FROM vendor_bill_payments p
                     JOIN vendor_bills b ON b.id = p.bill_id
                     WHERE p.bank_transaction_id = t.id AND b.category_id IS NOT NULL LIMIT 1)
             FROM bank_transactions t
             WHERE t.business_id = ?1 AND t.category_id IS NULL AND t.category_source = 'none' ORDER BY t.id",
        )?
        .query_map([business_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })?
        .collect::<Result<_, _>>()?;

    let mut update = conn.prepare(
        "UPDATE bank_transactions SET category_id = ?1, category_source = 'rule' WHERE id = ?2",
    )?;
    let mut changed = 0;
    for (id, amount, description, counterparty, vendor_id, bill_category) in pending {
        let description = support::normalise(&description);
        let counterparty = counterparty.map(|c| support::normalise(&c)).unwrap_or_default();
        let by_rule = rules.iter().find_map(|(category, field, pattern, match_type)| {
            let text = if field == "counterparty" && !counterparty.is_empty() {
                &counterparty
            } else {
                &description
            };
            matches(pattern, match_type, text).then_some(*category)
        });
        let padded = format!(" {description} ");
        let by_vendor = || {
            vendors.iter().find_map(|(vendor, name, category)| {
                let name = support::normalise(name);
                (amount < 0
                    && (vendor_id == Some(*vendor)
                        || (!name.is_empty() && padded.contains(&format!(" {name} ")))))
                .then_some(*category)
            })
        };
        let by_words = || {
            BUILTIN.iter().find_map(|(key, phrases)| {
                let fits = match *key {
                    "transfer" => true,
                    "sales" => amount > 0,
                    _ => amount < 0,
                };
                (fits && phrases.iter().any(|p| padded.contains(&format!(" {p} "))))
                    .then(|| keys.get(*key).copied())
                    .flatten()
            })
        };
        if let Some(category) = by_rule.or(bill_category).or_else(by_vendor).or_else(by_words) {
            update.execute(params![category, id])?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Op `category_assign`. Set the category of rows, optionally learning a rule.
pub fn assign(ctx: &Ctx, req: CategoryAssignReq) -> ApiResult<CategoryAssignResult> {
    ctx.db.write(|tx| {
        let category = one(tx, req.business_id, req.category_id)?;
        let mut updated = 0;
        let mut pattern: Option<String> = None;
        for r in &req.refs {
            match r.kind {
                RefKind::BankTransaction => {
                    let text: Option<(Option<String>, String)> = tx
                        .query_row(
                            "SELECT counterparty_raw, description_raw FROM bank_transactions
                             WHERE business_id = ?1 AND id = ?2",
                            [req.business_id, r.id],
                            |row| Ok((row.get(0)?, row.get(1)?)),
                        )
                        .optional()?;
                    let Some((counterparty, description)) = text else {
                        return Err(ApiError::not_found("that transaction"));
                    };
                    // Reference numbers change every time, so leave words with digits out.
                    pattern.get_or_insert_with(|| {
                        counterparty.unwrap_or_else(|| {
                            support::words(&description)
                                .into_iter()
                                .take_while(|w| !w.chars().any(|c| c.is_ascii_digit()))
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                    });
                    updated += tx.execute(
                        "UPDATE bank_transactions SET category_id = ?1, category_source = 'user'
                         WHERE id = ?2",
                        params![category.id, r.id],
                    )?;
                }
                RefKind::VendorBill => {
                    support::require(tx, "vendor_bills", req.business_id, r.id)?;
                    updated += tx.execute(
                        "UPDATE vendor_bills SET category_id = ?1 WHERE id = ?2",
                        params![category.id, r.id],
                    )?;
                }
                _ => {
                    return Err(ApiError::invalid(
                        "only bank transactions and bills can be given a category",
                    ));
                }
            }
        }
        let mut rule_id = None;
        if req.create_rule == Some(true)
            && let Some(pattern) = pattern.filter(|p| !p.trim().is_empty())
        {
            tx.execute(
                "INSERT INTO category_rules (business_id, category_id, field, pattern,
                     match_type, priority, enabled, source, created_at)
                 VALUES (?1, ?2, 'description', ?3, 'contains', 50, 1, 'learned', ?4)",
                params![req.business_id, category.id, pattern, crate::dates::now_utc()],
            )?;
            rule_id = Some(tx.last_insert_rowid());
            apply_rules(tx, req.business_id)?;
        }
        support::audit(
            tx,
            req.business_id,
            "category.assign",
            ("category", category.id),
            json!({ "refs": req.refs, "rule_id": rule_id }),
        )?;
        Ok(CategoryAssignResult { updated: i64::try_from(updated).unwrap_or(i64::MAX), rule_id })
    })
}

fn read_rule(r: &rusqlite::Row<'_>) -> rusqlite::Result<CategoryRule> {
    let field: String = r.get(2)?;
    let match_type: String = r.get(4)?;
    Ok(CategoryRule {
        id: Some(r.get(0)?),
        category_id: r.get(1)?,
        field: if field == "counterparty" {
            RuleField::Counterparty
        } else {
            RuleField::Description
        },
        pattern: r.get(3)?,
        match_type: match match_type.as_str() {
            "exact" => MatchType::Exact,
            "prefix" => MatchType::Prefix,
            _ => MatchType::Contains,
        },
        priority: r.get(5)?,
        enabled: r.get(6)?,
        source: r.get(7)?,
    })
}

const RULE_COLUMNS: &str = "id, category_id, field, pattern, match_type, priority, enabled, source";

/// Op `category_rules_list`. Categorisation rules.
pub fn rules_list(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<Vec<CategoryRule>> {
    ctx.db.read(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {RULE_COLUMNS} FROM category_rules WHERE business_id = ?1
             ORDER BY priority, id"
        ))?;
        let rows = stmt.query_map([req.business_id], read_rule)?.collect::<Result<_, _>>()?;
        Ok(rows)
    })
}

/// Op `category_rule_save`. Create or update a rule.
pub fn rule_save(ctx: &Ctx, req: CategoryRuleSaveReq) -> ApiResult<CategoryRule> {
    let rule = req.rule;
    if support::normalise(&rule.pattern).is_empty() || rule.pattern.len() > 200 {
        return Err(ApiError::invalid("enter the text the rule should look for"));
    }
    let field = match rule.field {
        RuleField::Counterparty => "counterparty",
        RuleField::Description => "description",
    };
    let match_type = match rule.match_type {
        MatchType::Contains => "contains",
        MatchType::Exact => "exact",
        MatchType::Prefix => "prefix",
    };
    ctx.db.write(|tx| {
        one(tx, req.business_id, rule.category_id)?;
        let id = match rule.id {
            Some(id) => {
                support::require(tx, "category_rules", req.business_id, id)?;
                tx.execute(
                    "UPDATE category_rules SET category_id = ?1, field = ?2, pattern = ?3,
                         match_type = ?4, priority = ?5, enabled = ?6 WHERE id = ?7",
                    params![
                        rule.category_id,
                        field,
                        rule.pattern.trim(),
                        match_type,
                        rule.priority,
                        rule.enabled,
                        id
                    ],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO category_rules (business_id, category_id, field, pattern,
                         match_type, priority, enabled, source, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'user', ?8)",
                    params![
                        req.business_id,
                        rule.category_id,
                        field,
                        rule.pattern.trim(),
                        match_type,
                        rule.priority,
                        rule.enabled,
                        crate::dates::now_utc()
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };
        apply_rules(tx, req.business_id)?;
        support::audit(
            tx,
            req.business_id,
            "category.rule_save",
            ("category_rule", id),
            json!({}),
        )?;
        Ok(tx.query_row(
            &format!("SELECT {RULE_COLUMNS} FROM category_rules WHERE id = ?1"),
            [id],
            read_rule,
        )?)
    })
}

/// Op `category_rule_delete`. Delete a rule.
pub fn rule_delete(ctx: &Ctx, req: IdReq) -> ApiResult<Ok> {
    ctx.db.write(|tx| {
        support::require(tx, "category_rules", req.business_id, req.id)?;
        tx.execute("DELETE FROM category_rules WHERE id = ?1", [req.id])?;
        support::audit(
            tx,
            req.business_id,
            "category.rule_delete",
            ("category_rule", req.id),
            json!({}),
        )?;
        Ok(Ok { ok: true })
    })
}
