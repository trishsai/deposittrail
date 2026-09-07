//! S05, S06 and S13-adjacent receivables behaviour.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod payables_support;

use payables_support::{Shop, cents, list};
use serde_json::{Value, json};

#[test]
fn s05_one_transfer_settles_three_invoices() {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    let hotel = shop.customer("Fernhill Hotel");
    let txn = shop.txn(bank, "2026-12-09", 341_775, "FERNHILL HOSP GRP ACH");
    for (number, amount) in [("INV-1048", 124_000), ("INV-1051", 86_550), ("INV-1053", 131_225)] {
        let invoice = shop.invoice(hotel, number, "2026-11-10", "2026-12-10", amount);
        shop.insert(
            "INSERT INTO invoice_allocations (business_id, invoice_id, bank_transaction_id,
                 amount_minor, created_at) VALUES (?1, ?2, ?3, ?4, '2026-12-09T00:00:00Z')",
            rusqlite::params![shop.id, invoice, txn, amount],
        );
    }
    let overview = shop.call("receivables_overview", json!({}));
    assert_eq!(cents(&overview["data"]["open_total"]), 0);
    let detail = shop.call("customer_get", json!({ "id": hotel }));
    let paid: i64 = list(&detail["payments"]).iter().map(|p| cents(&p["amount"])).sum();
    assert_eq!(paid, 341_775);
    assert!(list(&detail["invoices"]).iter().all(|i| i["status"] == "paid"));
}

/// Marigold paid three earlier invoices 10, 12 and 15 days late.
fn marigold(shop: &Shop, bank: i64) -> (i64, i64) {
    let customer = shop.customer("Marigold Market");
    for (n, due, paid) in [
        (1, "2026-08-20", "2026-08-30"),
        (2, "2026-09-20", "2026-10-02"),
        (3, "2026-10-20", "2026-11-04"),
    ] {
        let id = shop.invoice(customer, &format!("INV-{n}"), "2026-08-01", due, 100_000);
        shop.pay_invoice(bank, id, paid, 100_000);
    }
    let open = shop.invoice(customer, "INV-1039", "2026-10-21", "2026-11-20", 246_000);
    (customer, open)
}

#[test]
fn s06_partial_late_and_broken_promise() {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    let cafe = shop.customer("Alder & Pine Cafe");
    let part = shop.invoice(cafe, "INV-1044", "2026-10-29", "2026-11-28", 118_000);
    shop.pay_invoice(bank, part, "2026-12-02", 60_000);
    let (customer, open) = marigold(&shop, bank);
    let promise =
        shop.call("promise_record", json!({ "invoice_id": open, "promised_on": "2026-12-11" }));
    assert_eq!(promise["status"], "broken");

    let alder = shop.call("invoice_get", json!({ "id": part }));
    assert_eq!(cents(&alder["summary"]["paid"]), 60_000);
    assert_eq!(cents(&alder["summary"]["open"]), 58_000);
    assert_eq!(alder["summary"]["days_overdue"], 19);
    assert!(alder["expected_basis"].as_str().unwrap().contains("not enough history"));

    let detail = shop.call("customer_get", json!({ "id": customer }));
    assert_eq!(detail["pattern"]["sample_size"], 3);
    assert_eq!(detail["pattern"]["median_days_after_due"], 12);
    assert_eq!(detail["pattern"]["best_days_after_due"], 10);
    assert_eq!(detail["pattern"]["worst_days_after_due"], 15);
    assert!(detail["next_action"].as_str().unwrap().contains("December 11"));
    let invoice = shop.call("invoice_get", json!({ "id": open }));
    assert_eq!(invoice["summary"]["days_overdue"], 27);
    // Due date plus 12 days has passed, so no date is made up.
    assert_eq!(invoice["expected_payment_date"], Value::Null);

    let out = shop.call("receivables_overview", json!({}));
    let data = &out["data"];
    assert_eq!(cents(&data["open_total"]), 304_000);
    assert_eq!(cents(&data["overdue_total"]), 304_000);
    assert_eq!(shop.drill(&data["open_drill"]), (304_000, 2));
    assert_eq!(cents(&data["buckets"][1]["amount"]), 304_000);
    for bucket in list(&data["buckets"]) {
        assert_eq!(shop.drill(&bucket["drill"]).0, cents(&bucket["amount"]));
    }
    let summary = &detail["summary"];
    assert_eq!(shop.drill(&summary["drill"]), (246_000, 1));
    assert_eq!(shop.kinds().iter().filter(|k| **k == "invoice_likely_late").count(), 2);
}

#[test]
fn a_promise_met_in_time_is_kept() {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    let customer = shop.customer("Cafe");
    let invoice = shop.invoice(customer, "INV-9", "2026-11-01", "2026-12-01", 5_000);
    shop.call("promise_record", json!({ "invoice_id": invoice, "promised_on": "2026-12-11" }));
    shop.pay_invoice(bank, invoice, "2026-12-10", 5_000);
    let detail = shop.call("customer_get", json!({ "id": customer }));
    assert_eq!(detail["promises"][0]["status"], "kept");
    assert_eq!(detail["promises"][0]["resolved_on"], "2026-12-10");
}

#[test]
fn reminders_state_the_facts_and_only_ever_write_a_file() {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    let cafe = shop.customer("Alder & Pine Cafe");
    let invoice = shop.invoice(cafe, "INV-1044", "2026-10-29", "2026-11-28", 118_000);
    shop.pay_invoice(bank, invoice, "2026-12-02", 60_000);
    let mut subjects = Vec::new();
    for stage in ["first", "second", "later"] {
        let draft = shop.call("reminder_draft", json!({ "invoice_id": invoice, "stage": stage }));
        let body = draft["body"].as_str().unwrap();
        for fact in ["INV-1044", "November 28, 2026", "19 days", "$580.00", "$600.00", "Juniper"] {
            assert!(body.contains(fact), "{stage}: {fact}: {body}");
        }
        assert_eq!(draft["id"], Value::Null);
        subjects.push(draft["subject"].clone());
    }
    subjects.dedup();
    assert_eq!(subjects.len(), 3);
    let mut draft = shop.call("reminder_draft", json!({ "invoice_id": invoice, "stage": "first" }));
    draft["body"] = json!("Edited by the owner");
    let saved = shop.call("reminder_save", json!({ "draft": draft }));
    let file = shop.call("reminder_export", json!({ "draft_id": saved["id"] }));
    let text = std::fs::read_to_string(file["path"].as_str().unwrap()).unwrap();
    assert!(text.starts_with("To: ap@example.com\n") && text.contains("Edited by the owner"));
}

#[test]
fn no_invoices_is_not_zero() {
    let shop = Shop::new();
    assert_eq!(shop.call("receivables_overview", json!({}))["state"], "not_available");
    assert!(shop.kinds().is_empty());
}
