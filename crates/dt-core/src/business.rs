//! Businesses, their accounts and locations, and the `as_of` date.
//!
//! Owner: architect (complete). `delete` and export live in `portability` (package F).

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

use crate::api::types::{
    Account, AccountKind, AppInfo, Business, BusinessCreateReq, BusinessDetail, BusinessIdReq,
    BusinessUpdateReq, DataPresence, Empty, Location, ProcessorInfo, RecordCount,
};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::dates::{iso, now_utc, parse_iso, time_zone, today_in};
use crate::error::{ApiError, ApiResult};

const COLUMNS: &str = "id, name, currency, timezone, as_of_date, is_sample, created_at, updated_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Business> {
    Ok(Business {
        id: r.get(0)?,
        name: r.get(1)?,
        currency: r.get(2)?,
        timezone: r.get(3)?,
        as_of_date: r.get(4)?,
        is_sample: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

pub fn get(conn: &Connection, id: i64) -> ApiResult<Business> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM businesses WHERE id = ?1"), [id], from_row)
        .optional()?
        .ok_or_else(|| ApiError::not_found("that business"))
}

/// The date every analysis treats as "today": the fixed date if one is set (sample data),
/// otherwise the system date in the business time zone.
pub fn as_of(conn: &Connection, id: i64) -> ApiResult<jiff::civil::Date> {
    let b = get(conn, id)?;
    match b.as_of_date {
        Some(d) => parse_iso(&d),
        None => today_in(&b.timezone),
    }
}

fn check(name: &str, currency: &str, zone: &str, as_of_date: Option<&str>) -> ApiResult<()> {
    if name.trim().is_empty() || name.len() > 200 {
        return Err(ApiError::invalid("enter a business name"));
    }
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(ApiError::invalid("currency must be a three-letter code such as USD"));
    }
    time_zone(zone)?;
    if let Some(d) = as_of_date {
        parse_iso(d).map(iso)?;
    }
    Ok(())
}

/// Default categories seeded for each business: (key, name, kind, colour key).
pub const DEFAULT_CATEGORIES: &[(&str, &str, &str, &str)] = &[
    ("inventory", "Inventory", "expense", "inventory"),
    ("payroll", "Payroll", "expense", "payroll"),
    ("rent", "Rent", "expense", "rent"),
    ("software", "Software", "expense", "software"),
    ("marketing", "Marketing", "expense", "marketing"),
    ("utilities", "Utilities", "expense", "utilities"),
    ("fees", "Processor and bank fees", "expense", "fees"),
    ("taxes", "Taxes", "expense", "taxes"),
    ("insurance", "Insurance", "expense", "insurance"),
    ("equipment", "Equipment and repairs", "expense", "equipment"),
    ("other", "Other spending", "expense", "other"),
    ("sales", "Sales income", "income", "income"),
    ("transfer", "Transfers between accounts", "transfer", "transfer"),
];

/// Insert a business with its default categories.
pub fn insert(conn: &Connection, req: &BusinessCreateReq, is_sample: bool) -> ApiResult<Business> {
    let as_of_date = req.as_of_date.as_deref();
    check(&req.name, &req.currency, &req.timezone, as_of_date)?;
    let now = now_utc();
    conn.execute(
        "INSERT INTO businesses (name, currency, timezone, as_of_date, is_sample, created_at,
             updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![req.name.trim(), req.currency, req.timezone, as_of_date, is_sample, now],
    )?;
    let id = conn.last_insert_rowid();
    let mut stmt = conn.prepare(
        "INSERT INTO categories (business_id, key, name, kind, colour_key, sort_order)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (order, (key, name, kind, colour)) in (1_i64..).zip(DEFAULT_CATEGORIES) {
        stmt.execute(params![id, key, name, kind, colour, order])?;
    }
    audit::append(
        conn,
        NewAudit {
            business_id: Some(id),
            actor: "owner",
            action: "business.create",
            entity: Some(("business", id)),
            detail: json!({ "sample": is_sample }),
        },
    )?;
    get(conn, id)
}

/// Op `business_list`.
pub fn list(ctx: &Ctx, _req: Empty) -> ApiResult<Vec<Business>> {
    ctx.db.read(|c| {
        let mut stmt = c.prepare(&format!("SELECT {COLUMNS} FROM businesses ORDER BY name, id"))?;
        let rows = stmt.query_map([], from_row)?.collect::<Result<_, _>>()?;
        Ok(rows)
    })
}

/// Op `business_create`.
pub fn create(ctx: &Ctx, req: BusinessCreateReq) -> ApiResult<Business> {
    ctx.db.write(|tx| insert(tx, &req, false))
}

/// Op `business_update`. Absent fields are unchanged; an empty `as_of_date` clears it.
pub fn update(ctx: &Ctx, req: BusinessUpdateReq) -> ApiResult<Business> {
    ctx.db.write(|tx| {
        let old = get(tx, req.business_id)?;
        let name = req.name.unwrap_or(old.name);
        let zone = req.timezone.unwrap_or(old.timezone);
        let as_of_date = match req.as_of_date {
            Some(d) if d.is_empty() => None,
            Some(d) => Some(d),
            None => old.as_of_date,
        };
        check(&name, &old.currency, &zone, as_of_date.as_deref())?;
        tx.execute(
            "UPDATE businesses SET name = ?2, timezone = ?3, as_of_date = ?4, updated_at = ?5
             WHERE id = ?1",
            params![req.business_id, name.trim(), zone, as_of_date, now_utc()],
        )?;
        audit::append(
            tx,
            NewAudit {
                business_id: Some(req.business_id),
                actor: "owner",
                action: "business.update",
                entity: Some(("business", req.business_id)),
                detail: json!({}),
            },
        )?;
        get(tx, req.business_id)
    })
}

fn count(conn: &Connection, table: &str, business_id: i64) -> ApiResult<i64> {
    // `table` is always a literal from `detail` below.
    Ok(conn.query_row(
        &format!("SELECT count(*) FROM {table} WHERE business_id = ?1"),
        [business_id],
        |r| r.get(0),
    )?)
}

/// Op `business_get`.
pub fn detail(ctx: &Ctx, req: BusinessIdReq) -> ApiResult<BusinessDetail> {
    let id = req.business_id;
    ctx.db.read(|c| {
        let business = get(c, id)?;
        let accounts = c
            .prepare(
                "SELECT id, name, kind, institution, last4, currency, location_id, is_active
                 FROM accounts WHERE business_id = ?1 ORDER BY id",
            )?
            .query_map([id], |r| {
                Ok(Account {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    kind: AccountKind::from_db(&r.get::<_, String>(2)?),
                    institution: r.get(3)?,
                    last4: r.get(4)?,
                    currency: r.get(5)?,
                    location_id: r.get(6)?,
                    is_active: r.get(7)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let locations = c
            .prepare("SELECT id, name FROM locations WHERE business_id = ?1 ORDER BY id")?
            .query_map([id], |r| Ok(Location { id: r.get(0)?, name: r.get(1)? }))?
            .collect::<Result<_, _>>()?;
        let processors = c
            .prepare("SELECT id, key, name FROM processors WHERE business_id = ?1 ORDER BY id")?
            .query_map([id], |r| {
                Ok(ProcessorInfo { id: r.get(0)?, key: r.get(1)?, name: r.get(2)? })
            })?
            .collect::<Result<_, _>>()?;
        let tables = [
            ("source_files", "Imported files"),
            ("bank_transactions", "Bank transactions"),
            ("sales", "Sales"),
            ("payouts", "Payouts"),
            ("customer_invoices", "Customer invoices"),
            ("vendor_bills", "Vendor bills"),
            ("inventory_snapshots", "Inventory counts"),
            ("chargebacks", "Chargebacks"),
        ];
        let mut counts = Vec::with_capacity(tables.len());
        for (table, label) in tables {
            counts.push(RecordCount { label: label.into(), count: count(c, table, id)? });
        }
        let has = |table| count(c, table, id).map(|n| n > 0);
        let data = DataPresence {
            bank: has("bank_transactions")?,
            sales: has("sales")?,
            processor: has("processor_balance_entries")?,
            invoices: has("customer_invoices")?,
            bills: has("vendor_bills")?,
            inventory: has("inventory_snapshots")?,
        };
        Ok(BusinessDetail { business, accounts, locations, processors, counts, data })
    })
}

/// Op `app_info`.
pub fn app_info(ctx: &Ctx, _req: Empty) -> ApiResult<AppInfo> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        schema_version: crate::migrations::latest_version(),
        data_dir: ctx.data_dir.display().to_string(),
        platform: std::env::consts::OS.into(),
    })
}
