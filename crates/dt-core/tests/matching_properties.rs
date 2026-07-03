//! Randomised conservation and undo checks, and the 50,000 transaction timing.

mod matching_support;

use matching_support::{World, line_total};
use serde_json::json;

/// A small repeatable generator, so a failure can be replayed from its seed.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (self.0 >> 33) % n
    }
}

fn day(n: u64) -> String {
    format!("2026-{:02}-{:02}", 10 + n / 28, 1 + n % 28)
}

/// Amounts repeat on purpose, so combinations and ties are common.
fn business(seed: u64) -> World {
    let w = World::new();
    let mut r = Rng(seed);
    let amount = |r: &mut Rng| 500 * (1 + r.below(12) as i64);
    let square = w.processor("square", "Square");
    let names = ["Alder Cafe", "Birch Hotel", "Cedar Events"];
    let customers: Vec<i64> = names.iter().map(|n| w.customer(n)).collect();
    let vendor = w.vendor("Delta Supply");
    for n in 0..25 {
        let c = r.below(3) as usize;
        let at = r.below(70);
        w.invoice(customers[c], &format!("I-{n:04}"), &day(at), &day(at + 10), amount(&mut r));
        w.bill(vendor, &format!("B-{n:04}"), &day(at), amount(&mut r));
    }
    for n in 0..20 {
        let at = r.below(70);
        w.payout(square, &format!("p{n}"), &day(at), &day(at + 1), amount(&mut r));
    }
    for _ in 0..60 {
        let at = r.below(75);
        let value = amount(&mut r) * (1 + r.below(3) as i64);
        match r.below(4) {
            0 => w.txn(&day(at), value, "SQUARE INC"),
            1 => w.txn(&day(at), value, names[r.below(3) as usize]),
            2 => w.txn(&day(at), -value, "DELTA SUPPLY"),
            _ => w.txn(&day(at), value, "DEPOSIT"),
        };
    }
    w
}

/// Conservation, recomputed here from the stored rows.
fn check(w: &World, seed: u64) {
    let none = |sql: &str, what: &str| assert_eq!(w.number(sql), 0, "seed {seed}: {what}");
    const CONFIRMED: &str = "g.status IN ('auto_confirmed','approved')";
    none(
        "SELECT count(*) FROM (
             SELECT g.id FROM match_groups g JOIN match_members m ON m.match_group_id = g.id
             GROUP BY g.id
             HAVING SUM(CASE m.role WHEN 'target' THEN m.amount_minor ELSE 0 END)
                 != SUM(CASE m.role WHEN 'target' THEN 0 ELSE m.amount_minor END)
                    + g.difference_minor)",
        "a group does not balance",
    );
    none(
        &format!(
            "SELECT count(*) FROM (
                 SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                 JOIN bank_transactions t ON m.record_kind = 'bank_transaction' AND t.id = m.record_id
                 WHERE {CONFIRMED} GROUP BY t.id
                 HAVING SUM(abs(m.amount_minor)) > abs(t.amount_minor))"
        ),
        "a bank line is used twice",
    );
    none(
        &format!(
            "SELECT count(*) FROM (
                 SELECT 1 FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
                 WHERE m.record_kind = 'payout' AND {CONFIRMED}
                 GROUP BY m.record_id HAVING count(*) > 1)"
        ),
        "a payout is in two confirmed matches",
    );
    for (table, applied, key) in [
        ("customer_invoices", "invoice_allocations", "invoice_id"),
        ("vendor_bills", "vendor_bill_payments", "bill_id"),
    ] {
        none(
            &format!(
                "SELECT count(*) FROM {table} d WHERE d.amount_minor <
                     (SELECT COALESCE(SUM(amount_minor), 0) FROM {applied} WHERE {key} = d.id)"
            ),
            "a document is overpaid",
        );
    }
    none(
        "SELECT count(*) FROM invoice_allocations a WHERE NOT EXISTS
             (SELECT 1 FROM match_groups g WHERE g.id = a.match_group_id
                  AND g.status IN ('auto_confirmed','approved'))",
        "money applied by a match that is not confirmed",
    );
}

#[test]
fn no_sequence_of_matching_and_decisions_creates_or_loses_money() {
    for seed in 0..12 {
        let w = business(seed);
        w.run();
        check(&w, seed);
        let mut r = Rng(seed + 1_000);
        let mut history = Vec::new();
        for _ in 0..25 {
            let groups = w.groups();
            if groups.is_empty() {
                break;
            }
            let g = &groups[r.below(groups.len() as u64) as usize];
            let op = if r.below(3) == 0 { "match_reject" } else { "match_approve" };
            let before = w.state();
            match w.try_op(op, json!({ "match_group_id": g.0 })) {
                Ok(done) => history.push((done["decision"]["id"].clone(), before)),
                Err(_) => assert_eq!(w.state(), before, "seed {seed}: a refusal changed data"),
            }
            check(&w, seed);
        }
        let confirmed: Vec<i64> = w
            .groups()
            .iter()
            // Bill payments and transfers are not money-in trails.
            .filter(|g| g.1 == "approved" || g.1 == "auto_confirmed")
            .filter(|g| !g.3.contains("vendor_bill") && g.2 != "own_account_transfer")
            .map(|g| g.0)
            .collect();
        for id in confirmed {
            let route = w.op("route_get", json!({ "ref": { "kind": "match_group", "id": id } }));
            let target = route["bank_amount"]["minor"]
                .as_i64()
                .unwrap_or_else(|| route["route"]["amount"]["minor"].as_i64().unwrap());
            assert_eq!(line_total(&route), target, "seed {seed}: group {id}");
        }
        // Undoing everything, latest first, walks back through identical states.
        while let Some((decision, before)) = history.pop() {
            w.op("decision_undo", json!({ "decision_id": decision }));
            assert_eq!(w.state(), before, "seed {seed}: undo of {decision}");
        }
        // Settling, then running again, changes nothing.
        w.run();
        let settled = w.state();
        w.run();
        assert_eq!(w.state(), settled, "seed {seed}: unstable");
        check(&w, seed);
    }
}

/// `cargo test --release -p dt-core --test matching_properties -- --ignored --nocapture`
#[test]
#[ignore = "timing run, release only"]
fn fifty_thousand_transactions() {
    let w = World::new();
    let square = w.processor("square", "Square");
    let customers: Vec<i64> = (0..200).map(|n| w.customer(&format!("Buyer {n:03}"))).collect();
    let id = w.id;
    let mut r = Rng(7);
    let mut batch = String::new();
    let mut row = 0;
    let mut source = |batch: &mut String| {
        row += 1;
        batch.push_str(&format!(
            "INSERT INTO source_rows (id, business_id, source_file_id, import_batch_id,
             row_number, raw_json, row_hash, outcome)
             VALUES ({row}, {id}, 1, 1, {row}, '[]', {row}, 'accepted');"
        ));
        row
    };
    let date = |n: u64| {
        jiff::civil::date(2025, 1, 1).checked_add(jiff::Span::new().days(n as i64)).unwrap()
    };
    // Two years: 700 payouts, 5,000 invoices paid by transfer, 50,000 bank lines in all.
    for n in 0..700u64 {
        let (made, lands) = (date(n), date(n + 1));
        let amount = 100_000 + r.below(900_000) as i64;
        let s = source(&mut batch);
        batch.push_str(&format!(
            "INSERT INTO payouts (business_id, processor_id, external_id, created_on, arrival_on,
             amount_minor, currency, status, source_row_id) VALUES ({id}, {square}, 'p{n}',
             '{made}', '{lands}', {amount}, 'USD', 'paid', {s});"
        ));
        let s = source(&mut batch);
        batch.push_str(&format!(
            "INSERT INTO bank_transactions (business_id, account_id, posted_on, amount_minor,
             currency, description_raw, dedupe_key, source_row_id) VALUES ({id}, 1, '{lands}',
             {amount}, 'USD', 'SQUARE INC', 'k{s}', {s});"
        ));
    }
    for n in 0..5_000u64 {
        let at = r.below(700);
        let buyer = r.below(200) as usize;
        let amount = 1_000 + r.below(500_000) as i64;
        let s = source(&mut batch);
        batch.push_str(&format!(
            "INSERT INTO customer_invoices (business_id, customer_id, number, issued_on, due_on,
             amount_minor, currency, source_row_id) VALUES ({id}, {}, 'INV-{n:05}', '{}', '{}',
             {amount}, 'USD', {s});",
            customers[buyer],
            date(at),
            date(at + 14)
        ));
        let s = source(&mut batch);
        batch.push_str(&format!(
            "INSERT INTO bank_transactions (business_id, account_id, posted_on, amount_minor,
             currency, description_raw, dedupe_key, source_row_id) VALUES ({id}, 1, '{}',
             {amount}, 'USD', 'BUYER {buyer:03} ACH', 'k{s}', {s});",
            date(at + 7)
        ));
    }
    for n in 0..44_300u64 {
        let amount = -(100 + r.below(50_000) as i64);
        let s = source(&mut batch);
        batch.push_str(&format!(
            "INSERT INTO bank_transactions (business_id, account_id, posted_on, amount_minor,
             currency, description_raw, dedupe_key, source_row_id) VALUES ({id}, 1, '{}',
             {amount}, 'USD', 'CARD PURCHASE {n}', 'k{s}', {s});",
            date(r.below(700))
        ));
    }
    // In pieces: SQLite copies the rest of a long script for every statement in it.
    let statements: Vec<&str> = batch.split_inclusive(';').collect();
    for chunk in statements.chunks(500) {
        w.sql(&chunk.concat());
    }
    // One transfer that fits two customers, so there is something to approve.
    for name in ["Rowan Grocery", "Rowan Events"] {
        let customer = w.customer(name);
        w.invoice(customer, name, "2026-12-01", "2026-12-31", 123_456_789);
    }
    w.txn("2026-12-15", 123_456_789, "T ROWAN");
    let time = |what: &str, f: &dyn Fn()| {
        let start = std::time::Instant::now();
        f();
        println!("{what}: {:?}", start.elapsed());
    };
    assert_eq!(w.number("SELECT count(*) FROM bank_transactions"), 50_001);
    time("first matching run", &|| {
        w.ctx.db.write(|tx| dt_core::matching::run(tx, id)).unwrap();
    });
    time("second matching run", &|| {
        assert_eq!(w.ctx.db.write(|tx| dt_core::matching::run(tx, id)).unwrap(), 0);
    });
    time("exceptions", &|| {
        w.ctx.db.write(|tx| dt_core::exceptions::regenerate(tx, id)).unwrap();
    });
    time("routes_list", &|| {
        w.op("routes_list", json!({}));
    });
    time("route_get", &|| {
        w.op("route_get", json!({ "ref": { "kind": "payout", "id": 1 } }));
    });
    time("exceptions_list", &|| {
        w.op("exceptions_list", json!({}));
    });
    let open = w.number("SELECT COALESCE(MIN(id), 0) FROM match_groups WHERE status = 'proposed'");
    if open > 0 {
        time("approve one", &|| {
            w.op("match_approve", json!({ "match_group_id": open }));
        });
    }
    println!(
        "confirmed {} proposed {}",
        w.number("SELECT count(*) FROM match_groups WHERE status = 'auto_confirmed'"),
        w.number("SELECT count(*) FROM match_groups WHERE status = 'proposed'")
    );
}
