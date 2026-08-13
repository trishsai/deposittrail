//! S10: recurring charges, with dates and amounts worked out by hand.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod payables_support;

use payables_support::{Shop, cents, list};
use serde_json::{Value, json};

fn detect(shop: &Shop) {
    shop.ctx.db.write(|tx| dt_core::recurring::detect(tx, shop.id)).unwrap();
}

fn find<'a>(rows: &'a Value, name: &str) -> &'a Value {
    list(rows).iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("no {name}: {rows}"))
}

fn flags(row: &Value) -> Vec<&str> {
    list(&row["flags"]).iter().map(|f| f.as_str().unwrap()).collect()
}

/// Loafly: 49.00 on the 3rd from January to October, 64.00 in November and December.
/// ProofBox: 1.00 trial on 14 October, then 19.00 on the 28th of October and November.
fn s10() -> Shop {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    let card = shop.account("credit_card", "Business Visa");
    for month in 1..=10 {
        let text = ["LOAFLY *SCHED", "LOAFLY SCHEDULING", "PAYPAL *LOAFLY"][month % 3];
        shop.txn(card, &format!("2026-{month:02}-03"), -4_900, text);
    }
    shop.txn(card, "2026-11-03", -6_400, "LOAFLY *SCHED");
    shop.txn(card, "2026-12-03", -6_400, "PAYPAL *LOAFLY");
    shop.txn(card, "2026-10-14", -100, "PROOFBOX TIMER");
    shop.txn(card, "2026-10-28", -1_900, "PROOFBOX TIMER");
    shop.txn(card, "2026-11-28", -1_900, "PROOFBOX TIMER");
    // Irregular supplier payments are not a subscription.
    for (on, amount) in [("2026-10-02", -41_000), ("2026-10-09", -77_500), ("2026-11-30", -12_000)]
    {
        shop.txn(bank, on, amount, "CASCADE FLOUR CO");
    }
    detect(&shop);
    shop
}

#[test]
fn s10_increase_variants_trial_and_next_dates() {
    let shop = s10();
    let out = shop.call("recurring_list", json!({}));
    assert_eq!(list(&out["rows"]).len(), 2);
    let loafly = find(&out["rows"], "Loafly Scheduling");
    assert_eq!(loafly["cadence"], "monthly");
    assert_eq!(cents(&loafly["previous"]), 4_900);
    assert_eq!(cents(&loafly["last"]), 6_400);
    // 15 / 49 = 30.6122%.
    assert_eq!(loafly["change_ppm"], 306_122);
    assert_eq!(loafly["next_expected_on"], "2027-01-03");
    assert_eq!(flags(loafly), ["price_increase", "name_variants"]);
    let timer = find(&out["rows"], "Proofbox Timer");
    assert_eq!(flags(timer), ["trial_to_paid"]);
    assert_eq!(timer["next_expected_on"], "2026-12-28");
    assert_eq!(cents(&out["monthly_total"]), 8_300);
    assert_eq!(shop.drill(&out["monthly_drill"]), (8_300, 2));
    // Occurrences: 10 x 49.00 + 2 x 64.00.
    assert_eq!(shop.drill(&loafly["drill"]), (61_800, 12));
    let detail = shop.call("recurring_get", json!({ "id": loafly["ref"]["id"] }));
    assert_eq!(list(&detail["merchant_names"]).len(), 3);
    assert!(detail["detection_reason"].as_str().unwrap().contains("12 charges"));

    let kinds = shop.kinds();
    assert!(kinds.contains(&"subscription_increase") && kinds.contains(&"trial_converted"));
}

#[test]
fn owner_marks_survive_detection_and_a_charge_after_cancel_shows() {
    let shop = s10();
    let out = shop.call("recurring_list", json!({}));
    let id = find(&out["rows"], "Loafly Scheduling")["ref"]["id"].clone();
    shop.call(
        "recurring_classify",
        json!({ "series_id": id, "classification": "canceled", "note": "emailed them" }),
    );
    detect(&shop);
    let out = shop.call("recurring_list", json!({}));
    let loafly = find(&out["rows"], "Loafly Scheduling");
    assert_eq!(loafly["classification"], "canceled");
    assert_eq!(loafly["ref"]["id"], id);
    // Canceled charges leave the monthly total.
    assert_eq!(cents(&out["monthly_total"]), 1_900);

    let card = shop.account("credit_card", "Second card");
    // The business date moves past the next charge.
    shop.insert("UPDATE businesses SET as_of_date = '2027-01-10' WHERE id = ?1", &[&shop.id]);
    shop.txn(card, "2027-01-03", -6_400, "LOAFLY SCHEDULING");
    detect(&shop);
    let out = shop.call("recurring_list", json!({}));
    assert!(flags(find(&out["rows"], "Loafly Scheduling")).contains(&"charged_after_cancel"));
}

#[test]
fn month_end_charges_stay_at_month_end_and_renewals_follow() {
    let shop = Shop::new();
    let card = shop.account("credit_card", "Visa");
    for on in ["2026-07-31", "2026-08-31", "2026-09-30", "2026-10-31", "2026-11-30"] {
        shop.txn(card, on, -2_500, "OVENWATCH MONITORING");
    }
    detect(&shop);
    let out = shop.call("recurring_list", json!({}));
    let row = &out["rows"][0];
    assert_eq!(row["next_expected_on"], "2026-12-31");
    let id = row["ref"]["id"].clone();
    shop.call("contract_date_add", json!({ "series_id": id, "renews_on": "2027-02-01" }));
    let entries =
        shop.call("renewals_calendar", json!({ "start": "2026-12-18", "end": "2027-03-31" }));
    let dates: Vec<(&str, &str)> = list(&entries)
        .iter()
        .map(|e| (e["date"].as_str().unwrap(), e["basis"].as_str().unwrap()))
        .collect();
    assert_eq!(
        dates,
        [
            ("2026-12-31", "observed_pattern"),
            ("2027-01-31", "observed_pattern"),
            ("2027-02-01", "contract"),
            ("2027-02-28", "observed_pattern"),
            ("2027-03-31", "observed_pattern"),
        ]
    );
}

#[test]
fn nothing_recurs_in_an_empty_history() {
    let shop = Shop::new();
    detect(&shop);
    let out = shop.call("recurring_list", json!({}));
    assert!(list(&out["rows"]).is_empty());
    assert_eq!(cents(&out["monthly_total"]), 0);
}
