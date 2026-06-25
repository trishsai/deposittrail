//! Minimal hand-written records for package D's tests, standing in for imports.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use dt_core::Ctx;
use dt_core::api::dispatch;
use rusqlite::{ToSql, params};
use serde_json::{Value, json};

pub struct Shop {
    _dir: tempfile::TempDir,
    pub ctx: Ctx,
    pub id: i64,
    batch: std::cell::Cell<i64>,
    counter: std::cell::Cell<i64>,
}

impl Shop {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::open(dir.path()).unwrap();
        let id = dispatch(
            &ctx,
            "business_create",
            json!({ "name": "Juniper Street Bakehouse", "currency": "USD",
                "timezone": "America/Los_Angeles", "as_of_date": "2026-12-17" }),
        )
        .unwrap()["id"]
            .as_i64()
            .unwrap();
        Self { _dir: dir, ctx, id, batch: 0.into(), counter: 0.into() }
    }

    pub fn call(&self, op: &str, mut args: Value) -> Value {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, op, args).unwrap_or_else(|e| panic!("{op}: {e}"))
    }

    pub fn fail(&self, op: &str, mut args: Value) -> String {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, op, args).expect_err(op).to_string()
    }

    pub fn insert(&self, sql: &str, values: &[&dyn ToSql]) -> i64 {
        self.ctx
            .db
            .write(|tx| {
                tx.execute(sql, values)?;
                Ok(tx.last_insert_rowid())
            })
            .unwrap()
    }

    fn next(&self) -> i64 {
        self.counter.set(self.counter.get() + 1);
        self.counter.get()
    }

    /// A new imported file; later rows belong to it. Returns the file id.
    pub fn file(&self, name: &str) -> i64 {
        let n = self.next();
        let file = self.insert(
            "INSERT INTO source_files (business_id, name, sha256, size_bytes, media_type,
                 imported_at) VALUES (?1, ?2, ?3, 1, 'application/pdf', '2026-12-17T00:00:00Z')",
            params![self.id, name, format!("{n:064}")],
        );
        self.batch.set(self.insert(
            "INSERT INTO import_batches (business_id, source_file_id, source_kind, status,
                 created_at) VALUES (?1, ?2, 'test', 'committed', '2026-12-17T00:00:00Z')",
            params![self.id, file],
        ));
        file
    }

    pub fn row(&self) -> i64 {
        if self.batch.get() == 0 {
            self.file("records.csv");
        }
        let n = self.next();
        self.insert(
            "INSERT INTO source_rows (business_id, source_file_id, import_batch_id, row_number,
                 raw_json, row_hash, outcome)
             SELECT ?1, source_file_id, id, ?2, ?3, ?4, 'accepted' FROM import_batches
             WHERE id = ?5",
            params![self.id, n, json!({ "line": n }).to_string(), n.to_string(), self.batch.get()],
        )
    }

    pub fn account(&self, kind: &str, name: &str) -> i64 {
        self.insert(
            "INSERT INTO accounts (business_id, kind, name, currency) VALUES (?1, ?2, ?3, 'USD')",
            params![self.id, kind, name],
        )
    }

    pub fn category(&self, key: &str) -> i64 {
        let list = self.call("categories_list", json!({}));
        list.as_array().unwrap().iter().find(|c| c["key"] == key).unwrap()["id"].as_i64().unwrap()
    }

    pub fn txn(&self, account: i64, on: &str, cents: i64, text: &str) -> i64 {
        let row = self.row();
        self.insert(
            "INSERT INTO bank_transactions (business_id, account_id, posted_on, amount_minor,
                 currency, description_raw, dedupe_key, source_row_id)
             VALUES (?1, ?2, ?3, ?4, 'USD', ?5, ?6, ?7)",
            params![self.id, account, on, cents, text, row.to_string(), row],
        )
    }

    pub fn processor(&self, key: &str, name: &str) -> i64 {
        self.insert(
            "INSERT INTO processors (business_id, key, name) VALUES (?1, ?2, ?3)",
            params![self.id, key, name],
        )
    }

    /// A card sale and its balance entry.
    pub fn charge(&self, processor: i64, on: &str, cents: i64) -> i64 {
        let row = self.row();
        let external = format!("ch_{row}");
        let sale = self.insert(
            "INSERT INTO sales (business_id, processor_id, external_id, sold_at, sold_date,
                 gross_minor, total_minor, currency, tender, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?5, 'USD', 'card', ?6)",
            params![self.id, processor, external, on, cents, row],
        );
        self.insert(
            "INSERT INTO processor_balance_entries (business_id, processor_id, external_id,
                 entry_type, occurred_at, occurred_date, gross_minor, net_minor, currency,
                 sale_id, source_row_id)
             VALUES (?1, ?2, ?3, 'charge', ?4, ?4, ?5, ?5, 'USD', ?6, ?7)",
            params![self.id, processor, external, on, cents, sale, row],
        );
        sale
    }

    pub fn fee(&self, processor: i64, on: &str, kind: &str, name: &str, cents: i64) -> i64 {
        let row = self.row();
        self.insert(
            "INSERT INTO processor_fees (business_id, processor_id, fee_kind, original_name,
                 amount_minor, currency, charged_on, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, 'USD', ?6, ?7)",
            params![self.id, processor, kind, name, cents, on, row],
        )
    }

    pub fn customer(&self, name: &str) -> i64 {
        self.insert(
            "INSERT INTO customers (business_id, name, normalized_name, email)
             VALUES (?1, ?2, ?3, 'ap@example.com')",
            params![self.id, name, name.to_uppercase()],
        )
    }

    pub fn invoice(&self, customer: i64, number: &str, issued: &str, due: &str, cents: i64) -> i64 {
        let row = self.row();
        self.insert(
            "INSERT INTO customer_invoices (business_id, customer_id, number, issued_on, due_on,
                 amount_minor, currency, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'USD', ?7)",
            params![self.id, customer, number, issued, due, cents, row],
        )
    }

    /// A bank deposit set against an invoice, as a confirmed match would.
    pub fn pay_invoice(&self, account: i64, invoice: i64, on: &str, cents: i64) {
        let txn = self.txn(account, on, cents, "CUSTOMER ACH");
        self.insert(
            "INSERT INTO invoice_allocations (business_id, invoice_id, bank_transaction_id,
                 amount_minor, created_at) VALUES (?1, ?2, ?3, ?4, '2026-12-17T00:00:00Z')",
            params![self.id, invoice, txn, cents],
        );
    }

    pub fn vendor(&self, name: &str) -> i64 {
        self.insert(
            "INSERT INTO vendors (business_id, name, normalized_name) VALUES (?1, ?2, ?3)",
            params![self.id, name, name.to_uppercase()],
        )
    }

    pub fn bill(
        &self,
        vendor: i64,
        number: Option<&str>,
        issued: &str,
        due: &str,
        cents: i64,
    ) -> i64 {
        let row = self.row();
        self.insert(
            "INSERT INTO vendor_bills (business_id, vendor_id, number, issued_on, due_on,
                 amount_minor, currency, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'USD', ?7)",
            params![self.id, vendor, number, issued, due, cents, row],
        )
    }

    /// `qty` ordered units of `pack` base units each (both whole numbers here).
    #[allow(clippy::too_many_arguments)]
    pub fn line(
        &self,
        bill: i64,
        no: i64,
        kind: &str,
        text: &str,
        product: Option<i64>,
        qty: Option<i64>,
        pack: Option<i64>,
        cents: i64,
    ) -> i64 {
        let row = self.row();
        self.insert(
            "INSERT INTO vendor_bill_lines (business_id, bill_id, line_no, kind, description,
                 product_id, quantity_micro, unit, pack_size_micro, pack_unit, total_minor,
                 source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'bag', ?8, ?9, ?10, ?11)",
            params![
                self.id,
                bill,
                no,
                kind,
                text,
                product,
                qty.map(|q| q * 1_000_000),
                pack.map(|p| p * 1_000_000),
                pack.map(|_| "lb"),
                cents,
                row
            ],
        )
    }

    pub fn pay_bill(&self, account: i64, bill: i64, on: &str, cents: i64, text: &str) -> i64 {
        let txn = self.txn(account, on, -cents, text);
        self.insert(
            "INSERT INTO vendor_bill_payments (business_id, bill_id, bank_transaction_id,
                 paid_on, amount_minor) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![self.id, bill, txn, on, cents],
        );
        txn
    }

    pub fn count(&self, sql: &str) -> i64 {
        self.ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }

    pub fn findings(&self) -> Vec<dt_core::support::Finding> {
        self.ctx.db.read(|c| dt_core::support::findings(c, self.id)).unwrap()
    }

    pub fn kinds(&self) -> Vec<&'static str> {
        self.findings().iter().map(|f| f.kind).collect()
    }

    /// Follow a figure's drill through the owning module's `rows`, returning (total, count).
    pub fn drill(&self, drill: &Value) -> (i64, i64) {
        assert_eq!(drill["op"], "rows_query");
        let page = dispatch(&self.ctx, "rows_query", drill["args"].clone()).unwrap();
        for row in page["rows"].as_array().unwrap() {
            assert!(!row["sources"].as_array().unwrap().is_empty(), "row without a source: {row}");
        }
        (page["total"]["minor"].as_i64().unwrap(), page["total_count"].as_i64().unwrap())
    }
}

pub fn cents(value: &Value) -> i64 {
    value["minor"].as_i64().unwrap_or_else(|| panic!("not money: {value}"))
}

pub fn list(value: &Value) -> &Vec<Value> {
    value.as_array().unwrap_or_else(|| panic!("not a list: {value}"))
}
