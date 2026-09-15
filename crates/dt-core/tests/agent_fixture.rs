//! Minimal records for agent and portability tests, written straight to the tables the way an
//! import would leave them. Also a test target of its own with no tests.
#![allow(dead_code, clippy::unwrap_used)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dt_core::Ctx;
use dt_core::api::dispatch;
use rusqlite::{Transaction, params};
use serde_json::{Value, json};
use tempfile::TempDir;
use tiny_http::{Response, Server};

pub const AS_OF: &str = "2026-12-17";

pub struct Fixture {
    pub dir: TempDir,
    pub ctx: Ctx,
    pub business: i64,
}

pub fn open() -> Fixture {
    named("Test Bakehouse")
}

pub fn named(name: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::open(dir.path()).unwrap();
    let business = create(&ctx, name);
    Fixture { dir, ctx, business }
}

pub fn create(ctx: &Ctx, name: &str) -> i64 {
    dispatch(
        ctx,
        "business_create",
        json!({ "name": name, "currency": "USD",
        "timezone": "America/Los_Angeles", "as_of_date": AS_OF }),
    )
    .unwrap()["id"]
        .as_i64()
        .unwrap()
}

/// Inserts rows for one business; each record gets its own source row.
pub struct Seed<'a> {
    pub tx: &'a Transaction<'a>,
    pub business: i64,
    file: i64,
    batch: i64,
    next_row: std::cell::Cell<i64>,
}

impl Seed<'_> {
    pub fn insert(&self, sql: &str, values: impl rusqlite::Params) -> i64 {
        self.tx.execute(sql, values).unwrap();
        self.tx.last_insert_rowid()
    }

    pub fn source(&self, raw: &str) -> i64 {
        let n = self.next_row.get() + 1;
        self.next_row.set(n);
        self.insert(
            "INSERT INTO source_rows (business_id, source_file_id, import_batch_id, row_number, raw_json, row_hash, outcome)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'accepted')",
            params![self.business, self.file, self.batch, n, json!([raw]).to_string(), format!("h{n}")],
        )
    }

    pub fn account(&self) -> i64 {
        self.insert(
            "INSERT INTO accounts (business_id, kind, name, last4, currency) VALUES (?1, 'checking', 'Checking', '4417', 'USD')",
            [self.business],
        )
    }

    pub fn bank(&self, account: i64, on: &str, minor: i64, text: &str) -> i64 {
        let source = self.source(text);
        self.insert(
            "INSERT INTO bank_transactions (business_id, account_id, posted_on, amount_minor, currency, description_raw,
                 counterparty_raw, counterparty_norm, dedupe_key, source_row_id)
             VALUES (?1, ?2, ?3, ?4, 'USD', ?5, ?5, lower(?5), ?6, ?7)",
            params![self.business, account, on, minor, text, format!("k{source}"), source],
        )
    }

    pub fn processor(&self, key: &str, name: &str) -> i64 {
        self.insert(
            "INSERT INTO processors (business_id, key, name) VALUES (?1, ?2, ?3)",
            params![self.business, key, name],
        )
    }

    pub fn sale(&self, processor: i64, on: &str, total: i64, payout: Option<&str>) -> i64 {
        let source = self.source("sale");
        self.insert(
            "INSERT INTO sales (business_id, processor_id, external_id, sold_at, sold_date, gross_minor, total_minor,
                 currency, tender, status, payout_external_id, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?5, 'USD', 'card', 'completed', ?6, ?7)",
            params![self.business, processor, format!("sq_{source}"), on, total, payout, source],
        )
    }

    pub fn fee(
        &self,
        processor: i64,
        sale: Option<i64>,
        on: &str,
        name: &str,
        minor: i64,
        basis: Option<i64>,
    ) -> i64 {
        let source = self.source(name);
        self.insert(
            "INSERT INTO processor_fees (business_id, processor_id, sale_id, fee_kind, original_name, amount_minor,
                 currency, basis_minor, charged_on, source_row_id)
             VALUES (?1, ?2, ?3, 'transaction', ?4, ?5, 'USD', ?6, ?7, ?8)",
            params![self.business, processor, sale, name, minor, basis, on, source],
        )
    }

    pub fn payout(
        &self,
        processor: i64,
        external: &str,
        created: &str,
        arrival: &str,
        minor: i64,
    ) -> i64 {
        let source = self.source(external);
        self.insert(
            "INSERT INTO payouts (business_id, processor_id, external_id, created_on, arrival_on, amount_minor, currency,
                 status, source_row_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'USD', 'paid', ?7)",
            params![self.business, processor, external, created, arrival, minor, source],
        )
    }

    pub fn invoice(
        &self,
        customer: &str,
        number: &str,
        issued: &str,
        due: &str,
        minor: i64,
    ) -> i64 {
        self.tx
            .execute(
                "INSERT OR IGNORE INTO customers (business_id, name, normalized_name) VALUES (?1, ?2, lower(?2))",
                params![self.business, customer],
            )
            .unwrap();
        let id: i64 = self
            .tx
            .query_row(
                "SELECT id FROM customers WHERE business_id = ?1 AND name = ?2",
                params![self.business, customer],
                |r| r.get(0),
            )
            .unwrap();
        let source = self.source(number);
        self.insert(
            "INSERT INTO customer_invoices (business_id, customer_id, number, issued_on, due_on, amount_minor, currency,
                 source_row_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'USD', ?7)",
            params![self.business, id, number, issued, due, minor, source],
        )
    }

    pub fn vendor(&self, name: &str) -> i64 {
        self.insert(
            "INSERT INTO vendors (business_id, name, normalized_name) VALUES (?1, ?2, lower(?2))",
            params![self.business, name],
        )
    }

    pub fn bill(&self, vendor: i64, number: &str, issued: &str, due: &str, minor: i64) -> i64 {
        let source = self.source(number);
        self.insert(
            "INSERT INTO vendor_bills (business_id, vendor_id, number, issued_on, due_on, amount_minor, currency, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'USD', ?7)",
            params![self.business, vendor, number, issued, due, minor, source],
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn line(
        &self,
        bill: i64,
        n: i64,
        kind: &str,
        text: &str,
        quantity: Option<i64>,
        pack: Option<i64>,
        total: i64,
    ) {
        let source = self.source(text);
        self.insert(
            "INSERT INTO vendor_bill_lines (business_id, bill_id, line_no, kind, description, quantity_micro,
                 pack_size_micro, total_minor, source_row_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![self.business, bill, n, kind, text, quantity, pack, total, source],
        );
    }
}

/// Run `f` against a fresh imported file for `business`.
pub fn seed<T>(ctx: &Ctx, business: i64, f: impl FnOnce(&Seed<'_>) -> T) -> T {
    ctx.db
        .write(|tx| {
            let n: i64 = tx.query_row("SELECT count(*) FROM source_files", [], |r| r.get(0))?;
            tx.execute(
                "INSERT INTO source_files (business_id, name, sha256, size_bytes, media_type, imported_at)
                 VALUES (?1, 'records.csv', ?2, 1, 'text/csv', '2026-12-17T00:00:00Z')",
                params![business, format!("{:064}", n + 1)],
            )?;
            let file = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO import_batches (business_id, source_file_id, source_kind, status, created_at)
                 VALUES (?1, ?2, 'bank', 'committed', '2026-12-17T00:00:00Z')",
                params![business, file],
            )?;
            let batch = tx.last_insert_rowid();
            Ok(f(&Seed { tx, business, file, batch, next_row: std::cell::Cell::new(0) }))
        })
        .unwrap()
}

/// Start an investigation, wait for it and return it as JSON.
pub fn investigate(f: &Fixture, question: &str, context: Value, use_model: bool) -> Value {
    let started = dispatch(
        &f.ctx,
        "investigation_start",
        json!({ "business_id": f.business, "question": question,
        "context": context, "use_model": use_model }),
    )
    .unwrap();
    f.ctx.jobs.wait(started["job_id"].as_i64().unwrap());
    dispatch(
        &f.ctx,
        "investigation_get",
        json!({ "business_id": f.business, "investigation_id": started["investigation_id"] }),
    )
    .unwrap()
}

pub fn statements(i: &Value) -> Vec<String> {
    i["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["statement"].as_str().unwrap().to_string())
        .collect()
}

/// A stand-in model runtime on loopback that says exactly what a test scripts.
pub enum Chat {
    /// A complete reply: the assistant message of one request.
    Say(Value),
    /// The stream ends before the reply is finished, as when the runtime dies.
    Die,
    /// Nothing arrives for this long.
    Stall(Duration),
}

pub struct Fake {
    pub url: String,
    server: Arc<Server>,
    /// Bodies of the chat requests received.
    pub requests: Arc<Mutex<Vec<Value>>>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.server.unblock();
    }
}

pub fn fake(models: Value, script: Vec<Chat>) -> Fake {
    let server = Arc::new(Server::http("127.0.0.1:0").unwrap());
    let url = format!("http://127.0.0.1:{}", server.server_addr().to_ip().unwrap().port());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (served, seen) = (server.clone(), requests.clone());
    std::thread::spawn(move || {
        let mut script: VecDeque<Chat> = script.into();
        for mut request in served.incoming_requests() {
            let reply = match request.url() {
                "/api/version" => json!({ "version": "test" }).to_string(),
                "/api/tags" => json!({ "models": models }).to_string(),
                "/api/chat" => {
                    let body: Value = serde_json::from_reader(request.as_reader()).unwrap();
                    seen.lock().unwrap().push(body);
                    match script.pop_front() {
                        Some(Chat::Say(message)) => {
                            format!("{}\n", json!({ "message": message, "done": true }))
                        }
                        Some(Chat::Stall(time)) => {
                            std::thread::sleep(time);
                            String::new()
                        }
                        Some(Chat::Die) | None => {
                            format!("{}\n", json!({ "message": { "content": "{\"expl" } }))
                        }
                    }
                }
                _ => "{}".to_string(),
            };
            let _ = request.respond(Response::from_string(reply));
        }
    });
    Fake { url, server, requests }
}

pub fn qwen() -> Value {
    json!([{ "name": "qwen3.5:4b", "size": 3_400_000_000_i64 }])
}

pub fn say(text: &str) -> Chat {
    Chat::Say(json!({ "role": "assistant", "content": text }))
}
