//! Categories, rules and spending.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod payables_support;

use payables_support::{Shop, cents, list};
use rusqlite::params;
use serde_json::{Value, json};

fn apply(shop: &Shop) -> usize {
    shop.ctx.db.write(|tx| dt_core::categories::apply_rules(tx, shop.id)).unwrap()
}

fn spend<'a>(data: &'a Value, name: &str) -> &'a Value {
    list(&data["categories"]).iter().find(|c| c["category"]["name"] == name).unwrap()
}

#[test]
fn spending_counts_fees_and_refunds_and_skips_transfers() {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    shop.txn(bank, "2026-11-30", -300_000, "RENT NOVEMBER");
    shop.txn(bank, "2026-12-01", -320_000, "RENT DECEMBER");
    shop.txn(bank, "2026-12-15", -794_000, "GUSTO PAYROLL");
    shop.txn(bank, "2026-12-16", -100_000, "ONLINE TRANSFER TO SAVINGS");
    shop.txn(bank, "2026-12-05", -5_000, "CORNER HARDWARE");
    shop.txn(bank, "2026-12-07", 90_000, "SQUARE INC TRANSFER");
    let square = shop.processor("square", "Square");
    shop.fee(square, "2026-12-10", "transaction", "Processing fee", 2_500);
    assert_eq!(apply(&shop), 5);

    let out = shop.call("spending_get", json!({}));
    let data = &out["data"];
    // 3,200.00 + 7,940.00 + 50.00 + 25.00.
    assert_eq!(cents(&data["total"]), 1_121_500);
    assert_eq!(cents(&data["uncategorised"]), 5_000);
    assert_eq!(cents(&spend(data, "Processor and bank fees")["amount"]), 2_500);
    let rent = spend(data, "Rent");
    assert_eq!(cents(&rent["amount"]), 320_000);
    // 200.00 more than November's 3,000.00.
    assert_eq!(rent["change_ppm"], 66_667);
    // 320,000 / 1,121,500.
    assert_eq!(rent["share_ppm"], 285_332);
    assert_eq!(spend(data, "Payroll")["change_ppm"], Value::Null);
    assert!(data["period"]["label"].as_str().unwrap().contains("to date"));
    assert_eq!(shop.drill(&data["total_drill"]), (1_121_500, 4));
    assert_eq!(shop.drill(&rent["drill"]), (320_000, 1));
    assert_eq!(shop.drill(&data["uncategorised_drill"]), (5_000, 1));
    assert_eq!(list(&data["series"]).len(), 6);
}

#[test]
fn an_owner_choice_is_never_overridden_and_can_teach_a_rule() {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    let first = shop.txn(bank, "2026-12-02", -4_000, "CORNER HARDWARE 4411");
    let later = shop.txn(bank, "2026-12-09", -6_000, "CORNER HARDWARE 9902");
    let equipment = shop.category("equipment");
    let result = shop.call(
        "category_assign",
        json!({ "refs": [{ "kind": "bank_transaction", "id": first }],
            "category_id": equipment, "create_rule": true }),
    );
    assert_eq!(result["updated"], 1);
    assert!(result["rule_id"].is_i64());
    let of =
        |id: i64| shop.count(&format!("SELECT category_id FROM bank_transactions WHERE id = {id}"));
    assert_eq!(of(later), equipment);

    let other = shop.category("other");
    shop.call(
        "category_assign",
        json!({ "refs": [{ "kind": "bank_transaction", "id": later }], "category_id": other }),
    );
    apply(&shop);
    assert_eq!(of(later), other);
    let detail = shop.call("category_detail", json!({ "category_id": equipment }));
    assert_eq!(cents(&detail["spend"]["amount"]), 4_000);
    assert_eq!(list(&detail["merchants"]).len(), 1);
}

#[test]
fn a_vendor_refund_reduces_its_category() {
    let shop = Shop::new();
    let bank = shop.account("checking", "Checking");
    shop.txn(bank, "2026-12-02", -10_000, "PANTRY SUPPLY");
    let back = shop.txn(bank, "2026-12-04", 2_500, "PANTRY SUPPLY REFUND");
    let inventory = shop.category("inventory");
    shop.insert(
        "UPDATE bank_transactions SET category_id = ?1, category_source = 'user'",
        params![inventory],
    );
    let out = shop.call("spending_get", json!({}));
    assert_eq!(cents(&out["data"]["total"]), 7_500);
    assert!(back > 0);
}

#[test]
fn colours_custom_categories_and_empty_data() {
    let shop = Shop::new();
    assert_eq!(shop.call("spending_get", json!({}))["state"], "not_available");
    let made = shop.call(
        "category_create",
        json!({ "name": "Catering supplies", "kind": "expense", "colour_key": "other" }),
    );
    let changed =
        shop.call("category_update", json!({ "id": made["id"], "custom_colour": "#3366aa" }));
    assert_eq!(changed["custom_colour"], "#3366aa");
    let reset = shop.call("category_update", json!({ "id": made["id"], "custom_colour": "" }));
    assert_eq!(reset["custom_colour"], Value::Null);
    assert!(
        shop.fail("category_update", json!({ "id": made["id"], "custom_colour": "blue" }))
            .contains("#rrggbb")
    );
}
