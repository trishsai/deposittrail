//! Minimal rows for package E tests, inserted directly so no other package is needed.

#![allow(dead_code)]

use std::cell::Cell;

use dt_core::Ctx;
use dt_core::api::dispatch;
use rusqlite::{ToSql, params};
use serde_json::{Value, json};

pub struct Shop {
    _dir: tempfile::TempDir,
    pub ctx: Ctx,
    pub id: i64,
    row: Cell<i64>,
}

impl Shop {
    /// An empty business dated Thursday 2026-12-17.
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::open(dir.path()).unwrap();
        let req = json!({ "name": "Test Shop", "currency": "USD",
            "timezone": "America/Los_Angeles", "as_of_date": "2026-12-17" });
        let id = dispatch(&ctx, "business_create", req).unwrap()["id"].as_i64().unwrap();
        Shop { _dir: dir, ctx, id, row: Cell::new(0) }
    }

    pub fn call(&self, op: &str, mut args: Value) -> Value {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, op, args).unwrap_or_else(|e| panic!("{op}: {e}"))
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

    pub fn source(&self) -> i64 {
        if self.row.get() == 0 {
            let sha = format!("{:064}", self.id);
            self.insert(
                "INSERT INTO source_files (id, business_id, name, sha256, size_bytes, media_type,
                     imported_at) VALUES (1, ?1, 'records.csv', ?2, 1, 'text/csv', 'now')",
                params![self.id, sha],
            );
            self.insert(
                "INSERT INTO import_batches (id, business_id, source_file_id, source_kind,
                     status, created_at, committed_at)
                 VALUES (1, ?1, 1, 'bank_csv', 'committed', 'now', '2026-12-17T08:00:00Z')",
                params![self.id],
            );
        }
        self.row.set(self.row.get() + 1);
        self.insert(
            "INSERT INTO source_rows (business_id, source_file_id, import_batch_id, row_number,
                 raw_json, row_hash, outcome) VALUES (?1, 1, 1, ?2, '[]', ?2, 'accepted')",
            params![self.id, self.row.get()],
        )
    }

    pub fn category(&self, key: &str) -> i64 {
        self.ctx
            .db
            .read(|c| {
                Ok(c.query_row(
                    "SELECT id FROM categories WHERE business_id = ?1 AND key = ?2",
                    params![self.id, key],
                    |r| r.get(0),
                )?)
            })
            .unwrap()
    }

    pub fn account(&self, name: &str, kind: &str) -> i64 {
        self.insert(
            "INSERT INTO accounts (business_id, kind, name, currency) VALUES (?1, ?2, ?3, 'USD')",
            params![self.id, kind, name],
        )
    }

    pub fn balance(&self, account: i64, date: &str, minor: i64) {
        self.insert(
            "INSERT INTO account_balances (business_id, account_id, as_of_date, balance_minor,
                 currency, source_row_id) VALUES (?1, ?2, ?3, ?4, 'USD', ?5)",
            params![self.id, account, date, minor, self.source()],
        );
    }

    pub fn txn(&self, account: i64, date: &str, minor: i64, text: &str) -> i64 {
        let source = self.source();
        self.insert(
            "INSERT INTO bank_transactions (business_id, account_id, posted_on, amount_minor,
                 currency, description_raw, dedupe_key, source_row_id)
             VALUES (?1, ?2, ?3, ?4, 'USD', ?5, ?6, ?6)",
            params![self.id, account, date, minor, text, source],
        )
    }

    pub fn categorise(&self, txn: i64, key: &str) {
        self.insert(
            "UPDATE bank_transactions SET category_id = ?2 WHERE id = ?1",
            params![txn, self.category(key)],
        );
    }

    pub fn processor(&self, key: &str, name: &str, lag: i64) -> i64 {
        self.insert(
            "INSERT INTO processors (business_id, key, name, payout_lag_days)
             VALUES (?1, ?2, ?3, ?4)",
            params![self.id, key, name, lag],
        )
    }

    pub fn payout(
        &self,
        processor: i64,
        ext: &str,
        arrival: &str,
        minor: i64,
        status: &str,
    ) -> i64 {
        let source = self.source();
        self.insert(
            "INSERT INTO payouts (business_id, processor_id, external_id, created_on, arrival_on,
                 amount_minor, currency, status, source_row_id)
             VALUES (?1, ?2, ?3, date(?4, '-1 day'), ?4, ?5, 'USD', ?6, ?7)",
            params![self.id, processor, ext, arrival, minor, status, source],
        )
    }

    /// A charge not yet in any payout.
    pub fn charge(&self, processor: i64, ext: &str, date: &str, gross: i64, fee: i64) -> i64 {
        let source = self.source();
        self.insert(
            "INSERT INTO processor_balance_entries (business_id, processor_id, external_id,
                 entry_type, occurred_at, occurred_date, gross_minor, fee_minor, net_minor,
                 currency, source_row_id)
             VALUES (?1, ?2, ?3, 'charge', ?4, ?4, ?5, ?6, ?5 - ?6, 'USD', ?7)",
            params![self.id, processor, ext, date, gross, fee, source],
        )
    }

    pub fn customer(&self, name: &str) -> i64 {
        self.insert(
            "INSERT INTO customers (business_id, name, normalized_name)
             VALUES (?1, ?2, lower(?2))",
            params![self.id, name],
        )
    }

    pub fn invoice(
        &self,
        customer: i64,
        number: &str,
        issued: &str,
        due: &str,
        minor: i64,
        status: &str,
    ) -> i64 {
        let source = self.source();
        self.insert(
            "INSERT INTO customer_invoices (business_id, customer_id, number, issued_on, due_on,
                 amount_minor, currency, status, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'USD', ?7, ?8)",
            params![self.id, customer, number, issued, due, minor, status, source],
        )
    }

    /// Pay part of an invoice from a bank row.
    pub fn allocate(&self, invoice: i64, txn: i64, minor: i64) {
        self.insert(
            "INSERT INTO invoice_allocations (business_id, invoice_id, bank_transaction_id,
                 amount_minor, created_at) VALUES (?1, ?2, ?3, ?4, 'now')",
            params![self.id, invoice, txn, minor],
        );
    }

    pub fn vendor(&self, name: &str) -> i64 {
        self.insert(
            "INSERT INTO vendors (business_id, name, normalized_name) VALUES (?1, ?2, lower(?2))",
            params![self.id, name],
        )
    }

    pub fn bill(&self, vendor: i64, number: &str, due: &str, minor: i64, status: &str) -> i64 {
        let source = self.source();
        self.insert(
            "INSERT INTO vendor_bills (business_id, vendor_id, number, number_norm, issued_on,
                 due_on, amount_minor, currency, status, source_row_id)
             VALUES (?1, ?2, ?3, ?3, '2026-11-20', ?4, ?5, 'USD', ?6, ?7)",
            params![self.id, vendor, number, due, minor, status, source],
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn series(
        &self,
        name: &str,
        cadence: &str,
        minor: i64,
        last_seen: &str,
        next: &str,
        category: &str,
        vendor: Option<i64>,
    ) -> i64 {
        self.insert(
            "INSERT INTO recurring_series (business_id, merchant_key, display_name, category_id,
                 vendor_id, cadence, interval_days, typical_minor, last_minor, currency,
                 last_seen_on, next_expected_on, detection_reason, confidence_ppm, created_at)
             VALUES (?1, lower(?2), ?2, ?3, ?4, ?5, CASE ?5 WHEN 'weekly' THEN 7
                 WHEN 'biweekly' THEN 14 ELSE 30 END, ?6, ?6, 'USD', ?7, ?8, 'test', 900000,
                 'now')",
            params![
                self.id,
                name,
                self.category(category),
                vendor,
                cadence,
                minor,
                last_seen,
                next
            ],
        )
    }

    pub fn matched(
        &self,
        kind: &str,
        status: &str,
        difference: i64,
        members: &[(&str, i64)],
    ) -> i64 {
        let (anchor_kind, anchor_id) = members[0];
        let key = format!("{kind}:{anchor_kind}:{anchor_id}:{status}");
        let group = self.insert(
            "INSERT INTO match_groups (business_id, kind, status, confidence_ppm, method,
                 difference_minor, currency, anchor_kind, anchor_id, proposal_key, created_at)
             VALUES (?1, ?2, ?3, 900000, 'test', ?4, 'USD', ?5, ?6, ?7,
                 '2026-12-01T00:00:00Z')",
            params![self.id, kind, status, difference, anchor_kind, anchor_id, key],
        );
        for (record_kind, record_id) in members {
            self.insert(
                "INSERT INTO match_members (business_id, match_group_id, record_kind, record_id,
                     role, amount_minor) VALUES (?1, ?2, ?3, ?4, 'component', 0)",
                params![self.id, group, record_kind, record_id],
            );
        }
        group
    }

    /// Store an assumption through the API.
    pub fn assume(&self, assumption: Value) -> Value {
        let mut base = json!({ "id": null, "kind": "one_off", "label": "x", "amount": null,
            "rate_ppm": null, "cadence": null, "date": null, "end_date": null,
            "customer_id": null, "vendor_id": null, "category_id": null,
            "certainty": "confirmed", "provenance": "owner", "basis": "", "enabled": true,
            "drill": null, "delay_days": null });
        for (k, v) in assumption.as_object().unwrap() {
            base[k] = v.clone();
        }
        self.call("cash_assumption_save", json!({ "assumption": base }))
    }

    /// Follow a drill to the end, two rows at a time: (stated total, sum of rows, row count).
    pub fn drill(&self, drill: &Value) -> (i64, i64, i64) {
        let mut args = drill["args"].clone();
        assert_eq!(drill["op"], "rows_query");
        let (mut sum, mut seen, mut pages) = (0, 0, 0);
        loop {
            args["page"] = json!({ "limit": 2, "cursor": args["page"]["cursor"] });
            let page = dispatch(&self.ctx, "rows_query", args.clone()).unwrap();
            let rows = page["rows"].as_array().unwrap();
            sum += rows.iter().map(|r| r["amount"]["minor"].as_i64().unwrap()).sum::<i64>();
            seen += rows.len() as i64;
            pages += 1;
            assert!(pages < 1000, "paging does not end");
            match page["next_cursor"].as_str() {
                Some(c) => args["page"]["cursor"] = json!(c),
                None => {
                    assert_eq!(seen, page["total_count"].as_i64().unwrap());
                    return (page["total"]["minor"].as_i64().unwrap(), sum, seen);
                }
            }
        }
    }

    /// The drill of a figure must total the figure, both as stated and row by row.
    pub fn check_drill(&self, drill: &Value, figure: i64) -> i64 {
        let (total, sum, count) = self.drill(drill);
        assert_eq!((total, sum), (figure, figure), "drill {drill}");
        count
    }
}

pub fn money(v: &Value) -> i64 {
    v["minor"].as_i64().unwrap_or_else(|| panic!("not money: {v}"))
}

pub fn usd(minor: i64) -> Value {
    json!({ "minor": minor, "currency": "USD" })
}
