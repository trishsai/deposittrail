//! S02, S09 and the fee definitions, with figures worked out by hand.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod payables_support;

use payables_support::{Shop, cents, list};
use serde_json::{Value, json};

/// Harborline: four charges of 100, 200, 300 and 400 a month (1,000.00). September and
/// October charge 2.75% + 0.10 (27.90); November charges 2.95% + 0.10 (29.90) and adds a
/// 24.95 network fee. December has sales but no statement yet.
fn harborline(shop: &Shop) -> i64 {
    let p = shop.processor("harborline", "Harborline Merchant Services");
    for month in ["09", "10", "11", "12"] {
        for (day, amount) in [(3, 10_000), (10, 20_000), (17, 30_000), (24, 40_000)] {
            if month == "12" && day > 17 {
                continue;
            }
            shop.charge(p, &format!("2026-{month}-{day:02}"), amount);
        }
    }
    shop.fee(p, "2026-09-30", "transaction", "Card processing", 2_790);
    shop.fee(p, "2026-10-31", "transaction", "Card processing", 2_790);
    shop.fee(p, "2026-11-30", "transaction", "Card processing", 2_990);
    shop.fee(p, "2026-11-30", "other", "Network access fee", 2_495);
    p
}

fn month(anchor: &str) -> Value {
    json!({ "kind": "month", "anchor": anchor })
}

fn contract(p: i64) -> Value {
    json!({ "contract": { "processor_id": p, "label": "Agreement", "rates": [
        { "fee_kind": "transaction", "rate_ppm": 27_500,
          "fixed": { "minor": 10, "currency": "USD" } } ] } })
}

#[test]
fn s09_rate_new_fee_and_contract_difference() {
    let shop = Shop::new();
    let p = harborline(&shop);
    let out = shop.call("fees_overview", json!({ "period": month("2026-11-01") }));
    let data = &out["data"];
    assert_eq!(cents(&data["total_fees"]), 5_485);
    assert_eq!(cents(&data["card_volume"]), 100_000);
    // 54.85 / 1,000.00.
    assert_eq!(data["rate_ppm"], 54_850);
    assert_eq!(data["previous_rate_ppm"], 27_900);
    assert_eq!(data["new_fee_count"], 1);
    assert_eq!(shop.drill(&data["fees_drill"]), (5_485, 2));
    assert_eq!(shop.drill(&data["volume_drill"]), (100_000, 4));

    let parts = shop.call("fees_components", json!({ "period": month("2026-11-01") }));
    let total: i64 = list(&parts).iter().map(|c| cents(&c["amount"])).sum();
    assert_eq!(total, 5_485);
    for part in list(&parts) {
        assert_eq!(shop.drill(&part["drill"]).0, cents(&part["amount"]));
    }

    let new = shop.call("fees_new_names", json!({ "period": month("2026-11-01") }));
    assert_eq!(new[0]["name"], "Network access fee");
    assert_eq!(new[0]["first_seen"], "2026-11-30");
    assert_eq!(shop.drill(&new[0]["drill"]), (2_495, 1));

    // The default period is December; the latest statement is November's.
    let up = shop.call("fees_unusual_increases", json!({}));
    assert_eq!(list(&up).len(), 1);
    assert_eq!(up[0]["name"], "Card processing");
    assert_eq!(cents(&up[0]["previous"]), 2_790);
    assert_eq!(cents(&up[0]["current"]), 2_990);
    let rule = up[0]["rule"].as_str().unwrap();
    assert!(rule.contains("2.99%") && rule.contains("2.79%"), "{rule}");

    shop.call("fees_contract_set", contract(p));
    let compared = shop.call("fees_contract_compare", json!({ "period": month("2026-11-01") }));
    let data = &compared["data"];
    // Expected 2.75% of 1,000.00 plus 4 x 0.10 = 27.90.
    assert_eq!(cents(&data["expected"]), 2_790);
    assert_eq!(cents(&data["observed"]), 5_485);
    assert_eq!(cents(&data["difference"]), 2_695);
    assert_eq!(cents(&data["lines"][0]["difference"]), 200);
    assert_eq!(data["lines"][0]["certainty"], "confirmed");
    assert!(data["lines"][1]["label"].as_str().unwrap().contains("Network access fee"));
    assert!(data["lines"][0]["calculation"].as_str().unwrap().contains("2.75%"));

    let kinds = shop.kinds();
    assert!(kinds.contains(&"new_fee") && kinds.contains(&"fee_increase"), "{kinds:?}");
}

#[test]
fn a_month_without_a_statement_is_not_a_free_month() {
    let shop = Shop::new();
    let p = harborline(&shop);
    let out = shop.call("fees_overview", json!({}));
    assert_eq!(out["data"]["rate_ppm"], Value::Null);
    assert_eq!(cents(&out["data"]["card_volume"]), 0);
    assert!(out["data"]["definition"].as_str().unwrap().contains("Harborline"));
    shop.call("fees_contract_set", contract(p));
    let compared = shop.call("fees_contract_compare", json!({}));
    assert_eq!(compared["state"], "not_available");
}

#[test]
fn no_data_and_no_contract_are_explicit() {
    let shop = Shop::new();
    assert_eq!(shop.call("fees_overview", json!({}))["state"], "not_available");
    assert_eq!(shop.call("fees_contract_compare", json!({}))["state"], "not_available");
    assert_eq!(
        shop.call("fees_offers_compare", json!({ "offer_ids": [] }))["state"],
        "not_available"
    );
    assert!(shop.fail("fees_review_export", json!({ "format": "html" })).contains("no fees"));
}

#[test]
fn a_refunded_fee_reduces_the_total_and_month_ends_are_inside_the_month() {
    let shop = Shop::new();
    let p = shop.processor("square", "Square");
    shop.charge(p, "2026-11-01", 4_860);
    shop.charge(p, "2026-11-30", 5_140);
    shop.charge(p, "2026-12-01", 99_999);
    shop.fee(p, "2026-11-30", "transaction", "Processing fee", 300);
    shop.fee(p, "2026-11-30", "refund_fee_returned", "Fee returned", -100);
    let out = shop.call("fees_overview", json!({ "period": month("2026-11-15") }));
    assert_eq!(cents(&out["data"]["total_fees"]), 200);
    assert_eq!(cents(&out["data"]["card_volume"]), 10_000);
    assert_eq!(out["data"]["rate_ppm"], 20_000);
}

#[test]
fn offers_are_priced_on_the_real_mix_and_exports_are_self_contained() {
    let shop = Shop::new();
    harborline(&shop);
    let offer = shop.call(
        "fees_offer_save",
        json!({ "offer": { "name": "Quote A", "percent_rate_ppm": 25_000,
            "per_transaction": { "minor": 5, "currency": "USD" },
            "monthly_fee": { "minor": 1_000, "currency": "USD" } } }),
    );
    let out = shop.call(
        "fees_offers_compare",
        json!({ "offer_ids": [offer["id"]], "period": month("2026-11-01") }),
    );
    let data = &out["data"];
    assert_eq!(data["mix"]["transaction_count"], 4);
    assert_eq!(cents(&data["current"]), 5_485);
    // 2.5% of 1,000.00 + 4 x 0.05 + 10.00 = 35.20.
    assert_eq!(cents(&data["offers"][0]["estimated"]), 3_520);
    assert_eq!(cents(&data["offers"][0]["difference"]), -1_965);
    assert!(!list(&data["assumptions"]).is_empty());

    for (format, needle) in [("html", "Network access fee"), ("csv", "24.95")] {
        let file = shop
            .call("fees_review_export", json!({ "format": format, "period": month("2026-11-01") }));
        let text = std::fs::read_to_string(file["path"].as_str().unwrap()).unwrap();
        assert!(text.contains(needle), "{format}");
        assert!(text.contains("records.csv"), "{format} lists its source file");
        assert!(!text.contains("http://") && !text.contains("https://"), "{format}");
        assert_eq!(file["rows"], 2);
    }
}
