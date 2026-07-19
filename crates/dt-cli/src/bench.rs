//! Timings on a real data directory, or on synthetic histories of a chosen size.
//!
//! The synthetic rows are inserted directly, so they measure reading, not importing.

use std::error::Error;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use dt_core::api::dispatch;
use dt_core::{ApiResult, Ctx};
use rusqlite::params;
use serde_json::{Value, json};

const AS_OF: &str = "2026-12-17";
/// Days of history the synthetic rows are spread over.
const DAYS: i64 = 730;
const WARM_RUNS: usize = 5;

fn millis(started: Instant) -> f64 {
    (started.elapsed().as_secs_f64() * 100_000.0).round() / 100.0
}

/// Create a business with `rows` bank transactions and matching side records.
pub fn seed(dir: &Path, rows: i64) -> ApiResult<i64> {
    let ctx = Ctx::open(dir)?;
    let business = dispatch(
        &ctx,
        "business_create",
        json!({ "name": "Bench", "currency": "USD", "timezone": "America/Los_Angeles",
            "as_of_date": AS_OF }),
    )?["id"]
        .as_i64()
        .unwrap_or(1);
    ctx.db.write(|tx| {
        tx.execute_batch(&format!(
            "CREATE TEMP TABLE n(i INTEGER PRIMARY KEY);
             WITH RECURSIVE c(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM c WHERE i < {rows})
             INSERT INTO n SELECT i FROM c;

             INSERT INTO source_files (id, business_id, name, sha256, size_bytes, media_type,
                 imported_at) VALUES (1, {business}, 'bench.csv', '{sha}', 1, 'text/csv',
                 '{AS_OF}');
             INSERT INTO import_batches (id, business_id, source_file_id, source_kind, status,
                 created_at, committed_at)
                 VALUES (1, {business}, 1, 'bank_csv', 'committed', 'now', '{AS_OF}');
             INSERT INTO source_rows (id, business_id, source_file_id, import_batch_id,
                 row_number, raw_json, row_hash, outcome)
                 SELECT i, {business}, 1, 1, i, '[]', i, 'accepted' FROM n;

             INSERT INTO accounts (id, business_id, kind, name, currency) VALUES
                 (1, {business}, 'checking', 'Checking', 'USD'),
                 (2, {business}, 'savings', 'Savings', 'USD');
             INSERT INTO account_balances (business_id, account_id, as_of_date, balance_minor,
                 currency, source_row_id) VALUES
                 ({business}, 1, '{AS_OF}', 4000000, 'USD', 1),
                 ({business}, 2, '{AS_OF}', 1200000, 'USD', 1);

             INSERT INTO bank_transactions (id, business_id, account_id, posted_on, amount_minor,
                 currency, description_raw, counterparty_raw, category_id, dedupe_key,
                 source_row_id)
             SELECT i, {business}, 1 + (i % 10 = 0),
                 date('{AS_OF}', '-' || ((i * 7919) % {DAYS}) || ' days'),
                 CASE WHEN i % 3 = 0 THEN 1000 + (i * 37) % 90000
                      ELSE -(100 + (i * 53) % 30000) END,
                 'USD',
                 CASE i % 6 WHEN 0 THEN 'SQUARE INC TRANSFER ' WHEN 1 THEN 'CASCADE FLOUR '
                      WHEN 2 THEN 'NORTHBANK DAIRY ' WHEN 3 THEN 'ACH CREDIT CAFE '
                      WHEN 4 THEN 'LOAFLY SCHEDULING ' ELSE 'CARD PURCHASE ' END || i,
                 CASE i % 6 WHEN 1 THEN 'Cascade Flour' WHEN 2 THEN 'Northbank Dairy' END,
                 (SELECT id FROM categories WHERE business_id = {business} AND key =
                     CASE i % 6 WHEN 1 THEN 'inventory' WHEN 2 THEN 'inventory'
                          WHEN 4 THEN 'software' WHEN 5 THEN 'other' END),
                 i, i
             FROM n;

             -- Nineteen deposits in twenty are matched.
             INSERT INTO match_groups (id, business_id, kind, status, confidence_ppm, method,
                 currency, anchor_kind, anchor_id, proposal_key, created_at, difference_minor)
             SELECT i, {business}, 'payout_deposit', 'auto_confirmed', 990000, 'bench', 'USD',
                 'bank_transaction', i, i, 'now', CASE WHEN i % 3000 = 0 THEN 25 ELSE 0 END
             FROM n WHERE i % 3 = 0 AND i % 60 <> 0;
             INSERT INTO match_members (business_id, match_group_id, record_kind, record_id,
                 role, amount_minor)
             SELECT {business}, id, 'bank_transaction', id, 'target', 0 FROM match_groups;

             INSERT INTO processors (id, business_id, key, name, payout_lag_days)
                 VALUES (1, {business}, 'square', 'Square', 1);
             INSERT INTO payouts (business_id, processor_id, external_id, created_on, arrival_on,
                 amount_minor, currency, status, source_row_id)
             SELECT {business}, 1, 'po' || i, date('{AS_OF}', '-' || (i % {DAYS}) || ' days'),
                 date('{AS_OF}', '-' || (i % {DAYS}) || ' days', '+1 day'), 50000, 'USD', 'paid', i
             FROM n WHERE i <= 1400;
             INSERT INTO match_groups (business_id, kind, status, confidence_ppm, method,
                 currency, anchor_kind, anchor_id, proposal_key, created_at)
             SELECT {business}, 'payout_deposit', 'auto_confirmed', 990000, 'bench', 'USD',
                 'payout', id, 'p' || id, 'now' FROM payouts WHERE id > 3;
             INSERT INTO match_members (business_id, match_group_id, record_kind, record_id,
                 role, amount_minor)
             SELECT {business}, id, anchor_kind, anchor_id, 'source', 0 FROM match_groups
                 WHERE anchor_kind = 'payout';
             INSERT INTO match_members (business_id, match_group_id, record_kind, record_id,
                 role, amount_minor)
             SELECT {business}, id, 'bank_transaction', anchor_id * 3, 'target', 0
                 FROM match_groups WHERE anchor_kind = 'payout';
             INSERT INTO processor_balance_entries (business_id, processor_id, external_id,
                 entry_type, occurred_at, occurred_date, gross_minor, fee_minor, net_minor,
                 currency, payout_external_id, source_row_id)
             SELECT {business}, 1, 'e' || i, 'charge', d, d, 1500, 54, 1446, 'USD', 'po', i
             FROM (SELECT i, date('{AS_OF}', '-' || (i % {DAYS}) || ' days') AS d FROM n);

             INSERT INTO customers (id, business_id, name, normalized_name)
                 SELECT i, {business}, 'Customer ' || i, 'customer ' || i FROM n WHERE i <= 100;
             INSERT INTO customer_invoices (business_id, customer_id, number, issued_on, due_on,
                 amount_minor, currency, status, source_row_id)
             SELECT {business}, 1 + i % 100, 'INV-' || i,
                 date('{AS_OF}', '-' || (i % 120) || ' days'),
                 date('{AS_OF}', '-' || (i % 120) || ' days', '+30 days'), 25000, 'USD',
                 CASE WHEN i % 10 = 0 THEN 'open' ELSE 'paid' END, i
             FROM n WHERE i <= 2000;
             INSERT INTO vendors (id, business_id, name, normalized_name)
                 SELECT i, {business}, 'Vendor ' || i, 'vendor ' || i FROM n WHERE i <= 50;
             INSERT INTO vendor_bills (business_id, vendor_id, number, number_norm, issued_on,
                 due_on, amount_minor, currency, status, source_row_id)
             SELECT {business}, 1 + i % 50, 'B' || i, 'B' || i,
                 date('{AS_OF}', '-' || (i % 90) || ' days'),
                 date('{AS_OF}', '-' || (i % 90) || ' days', '+30 days'), 12000 + i, 'USD',
                 CASE WHEN i % 8 = 0 THEN 'received' ELSE 'paid' END, i
             FROM n WHERE i <= 2000;",
            sha = "0".repeat(64),
        ))?;
        tx.execute_batch("DROP TABLE n")?;
        tx.execute("UPDATE businesses SET is_sample = 0 WHERE id = ?1", params![business])?;
        Ok(())
    })?;
    Ok(business)
}

/// Time one operation: the first run and the median of the next few.
fn time(ctx: &Ctx, name: &str, op: &str, args: &Value) -> Value {
    // Progress goes to stderr so a slow operation can be named while it is still running.
    eprintln!("bench: {name}");
    let started = Instant::now();
    let first = dispatch(ctx, op, args.clone());
    let cold = millis(started);
    eprintln!("bench: {name} {cold} ms");
    if let Err(e) = first {
        return json!({ "name": name, "error": e.to_string() });
    }
    let mut warm: Vec<f64> = (0..WARM_RUNS)
        .map(|_| {
            let started = Instant::now();
            let _ = dispatch(ctx, op, args.clone());
            millis(started)
        })
        .collect();
    warm.sort_by(f64::total_cmp);
    json!({ "name": name, "first_ms": cold, "median_ms": warm[WARM_RUNS / 2] })
}

/// Peak resident memory of this process where the system reports it without native calls.
fn peak_rss_bytes() -> Option<i64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    Some(line.split_whitespace().nth(1)?.parse::<i64>().ok()? * 1024)
}

/// Time the read paths of an existing data directory.
pub fn run(dir: &Path, business: Option<i64>) -> ApiResult<Value> {
    let started = Instant::now();
    let ctx = Ctx::open(dir)?;
    let open_ms = millis(started);
    let mut ops = vec![time(&ctx, "business_list", "business_list", &Value::Null)];
    let mut rows = None;
    if let Some(id) = business {
        let list = |filter: Value, sort: Value, cursor: &Value| {
            json!({ "business_id": id, "filter": filter, "sort": sort,
                "page": { "limit": 100, "cursor": cursor } })
        };
        ops.push(time(&ctx, "dashboard_get", "dashboard_get", &json!({ "business_id": id })));
        ops.push(time(&ctx, "cash_outlook", "cash_outlook", &json!({ "business_id": id })));
        ops.push(time(&ctx, "cash_bridge", "cash_bridge", &json!({ "business_id": id })));
        for (name, query) in
            [("search_word", "dairy"), ("search_number", "B1200"), ("search_amount", "120.00")]
        {
            ops.push(time(&ctx, name, "search", &json!({ "business_id": id, "query": query })));
        }
        let null = Value::Null;
        let first = list(null.clone(), null.clone(), &null);
        let page = dispatch(&ctx, "transactions_list", first.clone())?;
        rows = page["total_count"].as_i64();
        ops.push(time(&ctx, "list_first_page", "transactions_list", &first));
        // Fifty pages in, to show that later pages cost no more.
        let mut cursor = page["next_cursor"].clone();
        for _ in 0..49 {
            if cursor.is_null() {
                break;
            }
            let args = list(null.clone(), null.clone(), &cursor);
            cursor = dispatch(&ctx, "transactions_list", args)?["next_cursor"].clone();
        }
        let deep = list(null.clone(), null.clone(), &cursor);
        ops.push(time(&ctx, "list_page_51", "transactions_list", &deep));
        let by_amount = list(null.clone(), json!({ "key": "amount", "dir": "asc" }), &null);
        ops.push(time(&ctx, "list_by_amount", "transactions_list", &by_amount));
        let filtered = list(json!({ "search": "cascade" }), null.clone(), &null);
        ops.push(time(&ctx, "list_search_filter", "transactions_list", &filtered));
    }
    Ok(json!({ "open_ms": open_ms, "bank_rows": rows, "ops": ops,
        "peak_rss_bytes": peak_rss_bytes() }))
}

/// Seed each size under `work`, then time it in a fresh process so opening is cold and peak
/// memory belongs to that size alone.
pub fn synthetic(work: &Path, sizes: &[i64]) -> Result<Value, Box<dyn Error>> {
    let exe = std::env::current_exe()?;
    let mut results = Vec::new();
    for &size in sizes {
        let dir = work.join(format!("bench-{size}"));
        let started = Instant::now();
        let business = if dir.exists() { 1 } else { seed(&dir, size)? };
        let seed_ms = millis(started);
        let mut command = if cfg!(target_os = "macos") {
            let mut c = Command::new("/usr/bin/time");
            c.arg("-l").arg(&exe);
            c
        } else {
            Command::new(&exe)
        };
        let out = command.arg("bench").arg(&dir).arg(business.to_string()).output()?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
        }
        let mut report: Value = serde_json::from_slice(&out.stdout)?;
        report["seed_ms"] = json!(seed_ms);
        let peak = String::from_utf8_lossy(&out.stderr)
            .lines()
            .find(|l| l.contains("maximum resident set size"))
            .and_then(|l| l.split_whitespace().next()?.parse::<i64>().ok());
        if let Some(peak) = peak {
            report["peak_rss_bytes"] = json!(peak);
        }
        results.push(report);
    }
    Ok(json!({ "results": results }))
}
