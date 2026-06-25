//! Calls the package D ops that the scenario tests do not reach.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod payables_support;

use payables_support::{Shop, list};
use serde_json::json;

#[test]
fn remaining_ops_answer() {
    let shop = Shop::new();
    let stripe = shop.processor("stripe", "Stripe");
    shop.fee(stripe, "2026-12-02", "transaction", "Processing fee", 2_500);
    let customer = shop.customer("Orchard Room Events");
    let invoice = shop.invoice(customer, "INV-1", "2026-11-01", "2026-11-15", 10_000);

    let lines = shop.call("fees_line_items", json!({}));
    assert_eq!(list(&lines["rows"]).len(), 1);
    assert!(shop.call("fees_contract_get", json!({ "processor_id": stripe })).is_null());
    assert!(list(&shop.call("fees_offers_list", json!({}))).is_empty());
    assert!(shop.fail("fees_contract_pdf_fields", json!({ "file_id": 999 })).len() > 1);
    assert!(shop.fail("fees_offer_delete", json!({ "id": 999_999 })).contains("not found"));
    let customers = shop.call("customers_list", json!({ "search": "orchard" }));
    assert_eq!(list(&customers["rows"]).len(), 1);
    let promise =
        shop.call("promise_record", json!({ "invoice_id": invoice, "promised_on": "2026-12-20" }));
    let updated = shop.call(
        "promise_update",
        json!({ "promise_id": promise["ref"]["id"], "promised_on": "2026-12-22" }),
    );
    assert_eq!(updated["promised_on"], "2026-12-22");

    let category = shop.category("rent");
    let rule = shop.call(
        "category_rule_save",
        json!({ "rule": { "id": null, "category_id": category, "field": "description",
            "pattern": "LANDLORD", "match_type": "contains", "priority": 10, "enabled": true } }),
    );
    assert_eq!(list(&shop.call("category_rules_list", json!({}))).len(), 1);
    shop.call("category_rule_delete", json!({ "id": rule["id"] }));
    assert!(list(&shop.call("category_rules_list", json!({}))).is_empty());
}
