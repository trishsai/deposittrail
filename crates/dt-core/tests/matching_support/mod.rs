//! A tiny business written straight into the tables, as imports would leave it.

#![allow(dead_code)]

use dt_core::Ctx;
use dt_core::api::dispatch;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

pub const CHECKING: i64 = 1;
pub const SAVINGS: i64 = 2;

pub struct World {
    _dir: tempfile::TempDir,
    pub ctx: Ctx,
    pub id: i64,
}

fn source(conn: &Connection, business: i64) -> i64 {
    let row: i64 = conn
        .query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM source_rows", [], |r| r.get(0))
        .unwrap();
    conn.execute(
        "INSERT INTO source_rows (id, business_id, source_file_id, import_batch_id, row_number,
             raw_json, row_hash, outcome) VALUES (?1, ?2, 1, 1, ?1, '[]', ?1, 'accepted')",
        params![row, business],
    )
    .unwrap();
    row
}

impl World {
    /// As of Thursday 17 December 2026, with a checking and a savings account.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::open(dir.path()).unwrap();
        let req = json!({ "name": "Test Shop", "currency": "USD",
            "timezone": "America/Los_Angeles", "as_of_date": "2026-12-17" });
        let id = dispatch(&ctx, "business_create", req).unwrap()["id"].as_i64().unwrap();
        let world = Self { _dir: dir, ctx, id };
        world.sql(&format!(
            "INSERT INTO source_files (id, business_id, name, sha256, size_bytes, media_type,
                 imported_at) VALUES (1, {id}, 'all.csv', '{sha}', 1, 'text/csv', 'now');
             INSERT INTO import_batches (id, business_id, source_file_id, source_kind, status,
                 created_at) VALUES (1, {id}, 1, 'bank_csv', 'committed', 'now');
             INSERT INTO accounts (id, business_id, kind, name, currency)
                 VALUES (1, {id}, 'checking', 'Checking', 'USD'),
                        (2, {id}, 'savings', 'Savings', 'USD');",
            sha = "0".repeat(64)
        ));
        world
    }

    pub fn sql(&self, batch: &str) {
        self.ctx.db.write(|tx| Ok(tx.execute_batch(batch)?)).unwrap();
    }

    fn insert(&self, sql: &str, values: &[&dyn rusqlite::ToSql], with_source: bool) -> i64 {
        self.ctx
            .db
            .write(|tx| {
                let row = with_source.then(|| source(tx, self.id));
                let mut all: Vec<&dyn rusqlite::ToSql> = vec![&self.id];
                all.extend_from_slice(values);
                if let Some(row) = &row {
                    all.push(row);
                }
                tx.execute(sql, all.as_slice())?;
                Ok(tx.last_insert_rowid())
            })
            .unwrap()
    }

    pub fn txn_on(&self, account: i64, date: &str, amount: i64, text: &str) -> i64 {
        self.insert(
            "INSERT INTO bank_transactions (business_id, account_id, posted_on, amount_minor,
                 currency, description_raw, dedupe_key, source_row_id)
             VALUES (?1, ?2, ?3, ?4, 'USD', ?5, hex(randomblob(8)), ?6)",
            &[&account, &date, &amount, &text],
            true,
        )
    }

    pub fn txn(&self, date: &str, amount: i64, text: &str) -> i64 {
        self.txn_on(CHECKING, date, amount, text)
    }

    pub fn balance(&self, date: &str, amount: i64) {
        self.insert(
            "INSERT INTO account_balances (business_id, account_id, as_of_date, balance_minor,
                 currency, source_row_id) VALUES (?1, 1, ?2, ?3, 'USD', ?4)",
            &[&date, &amount],
            true,
        );
    }

    pub fn processor(&self, key: &str, name: &str) -> i64 {
        self.insert(
            "INSERT INTO processors (business_id, key, name) VALUES (?1, ?2, ?3)",
            &[&key, &name],
            false,
        )
    }

    pub fn payout(
        &self,
        processor: i64,
        ext: &str,
        created: &str,
        arrival: &str,
        amount: i64,
    ) -> i64 {
        self.insert(
            "INSERT INTO payouts (business_id, processor_id, external_id, created_on, arrival_on,
                 amount_minor, currency, status, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'USD', 'paid', ?7)",
            &[&processor, &ext, &created, &arrival, &amount],
            true,
        )
    }

    /// `parts` is (goods, tax, tip); the total is their sum.
    pub fn sale(&self, processor: i64, ext: &str, date: &str, parts: (i64, i64, i64)) -> i64 {
        let total = parts.0 + parts.1 + parts.2;
        self.insert(
            "INSERT INTO sales (business_id, processor_id, external_id, sold_at, sold_date,
                 gross_minor, tax_minor, tip_minor, total_minor, currency, tender, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7, ?8, 'USD', 'card', ?9)",
            &[&processor, &ext, &date, &parts.0, &parts.1, &parts.2, &total],
            true,
        )
    }

    /// A balance entry linked to its payout only by the processor's payout id.
    #[allow(clippy::too_many_arguments)]
    pub fn entry(
        &self,
        processor: i64,
        ext: &str,
        kind: &str,
        date: &str,
        gross: i64,
        fee: i64,
        sale: Option<i64>,
        payout_ext: Option<&str>,
    ) -> i64 {
        let net = gross - fee;
        self.insert(
            "INSERT INTO processor_balance_entries (business_id, processor_id, external_id,
                 entry_type, occurred_at, occurred_date, gross_minor, fee_minor, net_minor,
                 currency, sale_id, payout_external_id, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7, ?8, 'USD', ?9, ?10, ?11)",
            &[&processor, &ext, &kind, &date, &gross, &fee, &net, &sale, &payout_ext],
            true,
        )
    }

    pub fn customer(&self, name: &str) -> i64 {
        self.insert(
            "INSERT INTO customers (business_id, name, normalized_name) VALUES (?1, ?2, lower(?2))",
            &[&name],
            false,
        )
    }

    pub fn invoice(
        &self,
        customer: i64,
        number: &str,
        issued: &str,
        due: &str,
        amount: i64,
    ) -> i64 {
        self.insert(
            "INSERT INTO customer_invoices (business_id, customer_id, number, issued_on, due_on,
                 amount_minor, currency, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'USD', ?7)",
            &[&customer, &number, &issued, &due, &amount],
            true,
        )
    }

    pub fn vendor(&self, name: &str) -> i64 {
        self.insert(
            "INSERT INTO vendors (business_id, name, normalized_name) VALUES (?1, ?2, lower(?2))",
            &[&name],
            false,
        )
    }

    pub fn bill(&self, vendor: i64, number: &str, issued: &str, amount: i64) -> i64 {
        self.insert(
            "INSERT INTO vendor_bills (business_id, vendor_id, number, issued_on, amount_minor,
                 currency, source_row_id) VALUES (?1, ?2, ?3, ?4, ?5, 'USD', ?6)",
            &[&vendor, &number, &issued, &amount],
            true,
        )
    }

    /// Run matching and the exception rules, as an import does.
    pub fn run(&self) {
        dt_core::pipeline::after_import(&self.ctx, self.id).unwrap();
    }

    pub fn op(&self, name: &str, mut args: Value) -> Value {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    pub fn try_op(&self, name: &str, mut args: Value) -> Result<Value, dt_core::ApiError> {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, name, args)
    }

    pub fn number(&self, sql: &str) -> i64 {
        self.ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }

    pub fn text(&self, sql: &str) -> String {
        self.ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }

    /// Groups as (status, kind, method, sorted "kind:id" members), oldest first.
    pub fn groups(&self) -> Vec<(i64, String, String, String)> {
        self.ctx
            .db
            .read(|c| {
                let rows = c
                    .prepare(
                        "SELECT g.id, g.status, g.method,
                             (SELECT group_concat(k, ' ') FROM
                                 (SELECT record_kind || ':' || record_id AS k FROM match_members
                                  WHERE match_group_id = g.id ORDER BY k))
                         FROM match_groups g ORDER BY g.id",
                    )?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                    .collect::<Result<_, _>>()?;
                Ok(rows)
            })
            .unwrap()
    }

    /// Every byte of the state a decision can change.
    pub fn state(&self) -> String {
        const TABLES: &[&str] = &[
            "match_groups",
            "match_members",
            "invoice_allocations",
            "vendor_bill_payments",
            "match_status_marks",
            "match_rules",
            "customer_aliases",
            "vendor_aliases",
            "customer_invoices",
            "vendor_bills",
            "exception_cases",
        ];
        self.ctx
            .db
            .read(|c| {
                let mut out = String::new();
                for table in TABLES {
                    let mut stmt = c.prepare(&format!("SELECT * FROM {table} ORDER BY id"))?;
                    let columns = stmt.column_count();
                    let mut rows = stmt.query([])?;
                    while let Some(row) = rows.next()? {
                        out.push_str(table);
                        for i in 0..columns {
                            out.push('|');
                            match row.get_ref(i)? {
                                ValueRef::Null => out.push('~'),
                                ValueRef::Integer(n) => out.push_str(&n.to_string()),
                                ValueRef::Text(t) => out.push_str(&String::from_utf8_lossy(t)),
                                other => panic!("unexpected column type {other:?}"),
                            }
                        }
                        out.push('\n');
                    }
                }
                Ok(out)
            })
            .unwrap()
    }
}

/// Recompute a route's total from its lines, independently of the engine.
pub fn line_total(route: &Value) -> i64 {
    route["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["sign"].as_i64().unwrap() * l["amount"]["minor"].as_i64().unwrap())
        .sum()
}

pub fn line(route: &Value, kind: &str) -> i64 {
    route["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["kind"] == kind)
        .map(|l| l["sign"].as_i64().unwrap() * l["amount"]["minor"].as_i64().unwrap())
        .sum()
}
