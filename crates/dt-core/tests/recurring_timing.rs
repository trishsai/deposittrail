//! Timing over a large history. Run in release:
//! `cargo test --release -p dt-core --test recurring_timing -- --ignored --nocapture`
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod payables_support;

use std::time::Instant;

use payables_support::Shop;
use rusqlite::params;
use serde_json::json;

const TRANSACTIONS: u32 = 50_000;

#[test]
#[ignore = "timing measurement, run by hand in release"]
fn large_history() {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    let row = shop.row();
    shop.ctx
        .db
        .write(|tx| {
            let mut insert = tx.prepare(
                "INSERT INTO bank_transactions (business_id, account_id, posted_on, amount_minor,
                     currency, description_raw, dedupe_key, source_row_id)
                 VALUES (?1, ?2, ?3, ?4, 'USD', ?5, ?6, ?7)",
            )?;
            for n in 0..TRANSACTIONS {
                let on = format!("2026-{:02}-{:02}", n % 11 + 1, n % 28 + 1);
                let text = format!("SUPPLIER {} PURCHASE", (n / 7) % 400);
                let amount = -i64::from(1_000 + n % 977);
                insert.execute(params![shop.id, bank, on, amount, text, n.to_string(), row])?;
            }
            Ok(())
        })
        .unwrap();

    let time = |name: &str, run: &dyn Fn()| {
        let start = Instant::now();
        run();
        println!("{name}: {} ms", start.elapsed().as_millis());
    };
    time("apply_rules", &|| {
        shop.ctx.db.write(|tx| dt_core::categories::apply_rules(tx, shop.id)).unwrap();
    });
    time("recurring detect", &|| {
        shop.ctx.db.write(|tx| dt_core::recurring::detect(tx, shop.id)).unwrap();
    });
    let ops = [
        "spending_get",
        "recurring_list",
        "fees_overview",
        "receivables_overview",
        "bills_list",
        "chargebacks_list",
    ];
    for op in ops {
        time(op, &|| {
            shop.call(op, json!({}));
        });
    }
    time("findings", &|| {
        shop.findings();
    });
}
