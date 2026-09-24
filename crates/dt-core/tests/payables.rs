//! S07a, S07b, S07c, S08, S11 and S15, with figures worked out by hand.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod payables_support;

use payables_support::{Shop, cents, list};
use rusqlite::params;
use serde_json::json;

#[test]
fn s07a_one_invoice_in_three_files_is_one_duplicate_group() {
    let shop = Shop::new();
    let flour = shop.vendor("Cascade Flour Co.");
    let mut ids = Vec::new();
    for (file, number) in [
        ("cascade-flour-dec.pdf", Some("CF-20931")),
        ("scan_0047.pdf", None),
        ("bills.csv", Some("CF 20931")),
    ] {
        shop.file(file);
        let bill = shop.bill(flour, number, "2026-12-03", "2026-12-22", 184_600);
        shop.line(bill, 1, "item", "Bread flour", None, Some(40), Some(44), 184_600);
        ids.push(bill);
    }
    // A different bill for the same amount is not a copy.
    shop.file("other.pdf");
    shop.bill(flour, Some("CF-20999"), "2026-12-04", "2026-12-30", 184_600);

    let groups = shop.call("bill_duplicates", json!({}));
    let groups = list(&groups);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["kind"], "bill");
    assert_eq!(groups[0]["confidence_ppm"], 970_000);
    assert_eq!(list(&groups[0]["members"]).len(), 3);
    assert_eq!(cents(&groups[0]["exposure"]), 369_200);
    assert!(list(&groups[0]["reasons"]).iter().any(|r| r.as_str().unwrap().contains("CF20931")));
    for member in list(&groups[0]["members"]) {
        assert_eq!(list(&member["sources"]).len(), 1);
    }

    let bills = shop.call("bills_list", json!({}));
    let flagged = list(&bills["rows"])
        .iter()
        .filter(|b| list(&b["flags"]).iter().any(|f| f == "possible_duplicate"))
        .count();
    assert_eq!(flagged, 3);
    // The contract counts every unpaid bill: 4 x 1,846.00.
    assert_eq!(cents(&bills["open_total"]), 738_400);
    assert_eq!(shop.drill(&bills["open_drill"]), (738_400, 4));
    assert_eq!(shop.kinds().iter().filter(|k| **k == "duplicate_bill").count(), 1);
}

#[test]
fn s07b_paid_twice_is_found_and_a_single_payment_is_not() {
    let shop = Shop::new();
    let dairy = shop.vendor("Northbank Dairy");
    let bank = shop.account("checking", "Checking");
    let bill = shop.bill(dairy, Some("ND-7716"), "2026-11-17", "2026-11-24", 64_280);
    shop.pay_bill(bank, bill, "2026-11-24", 64_280, "NORTHBANK DAIRY ACH");
    assert!(list(&shop.call("bill_duplicates", json!({}))).is_empty());

    shop.txn(bank, "2026-12-01", -64_280, "NORTHBANK DAIRY ACH");
    let groups = shop.call("bill_duplicates", json!({}));
    assert_eq!(groups[0]["kind"], "double_payment");
    assert_eq!(cents(&groups[0]["exposure"]), 64_280);
    // The bill and both payments.
    assert_eq!(list(&groups[0]["members"]).len(), 3);
    assert_eq!(shop.kinds(), ["paid_twice"]);
}

#[test]
fn two_bills_paid_once_each_are_not_paid_twice() {
    let shop = Shop::new();
    let dairy = shop.vendor("Northbank Dairy");
    let bank = shop.account("checking", "Checking");
    for (number, issued, paid) in
        [("ND-1", "2026-11-03", "2026-11-10"), ("ND-2", "2026-11-10", "2026-11-17")]
    {
        let bill = shop.bill(dairy, Some(number), issued, paid, 50_000);
        shop.pay_bill(bank, bill, paid, 50_000, "NORTHBANK DAIRY ACH");
    }
    assert!(list(&shop.call("bill_duplicates", json!({}))).is_empty());
}

#[test]
fn s07c_credit_stays_outstanding_until_it_appears_somewhere() {
    let shop = Shop::new();
    let flour = shop.vendor("Cascade Flour Co.");
    let row = shop.row();
    shop.insert(
        "INSERT INTO vendor_credits (business_id, vendor_id, number, issued_on, amount_minor,
             currency, reason, source_row_id)
         VALUES (?1, ?2, 'CM-118', '2026-10-28', 21200, 'USD', 'damaged bags', ?3)",
        params![shop.id, flour, row],
    );
    let later = shop.bill(flour, Some("CF-20931"), "2026-12-03", "2026-12-22", 184_600);
    let credits = shop.call("credits_outstanding", json!({}));
    assert_eq!(cents(&credits[0]["outstanding"]), 21_200);
    assert_eq!(credits[0]["number"], "CM-118");
    assert_eq!(shop.kinds(), ["credit_missing"]);

    // A discount line for exactly the credit on a later bill applies it.
    shop.line(later, 1, "discount", "Credit CM-118", None, None, None, -21_200);
    assert!(list(&shop.call("credits_outstanding", json!({}))).is_empty());
}

#[test]
fn s08_smaller_bag_at_the_same_price_is_a_price_rise_and_the_surcharge_is_new() {
    let shop = Shop::new();
    let flour = shop.vendor("Cascade Flour Co.");
    let old = shop.bill(flour, Some("CF-1"), "2026-09-30", "2026-10-14", 2_850);
    shop.line(old, 1, "item", "Bread flour 50 lb", None, Some(1), Some(50), 2_850);
    let new = shop.bill(flour, Some("CF-2"), "2026-10-05", "2026-10-19", 2_850);
    shop.line(new, 1, "item", "Bread flour 44 lb", None, Some(1), Some(44), 2_850);
    let november = shop.bill(flour, Some("CF-3"), "2026-11-02", "2026-11-16", 4_650);
    shop.line(november, 1, "item", "Bread flour 44 lb", None, Some(1), Some(44), 2_850);
    shop.line(november, 2, "fuel_surcharge", "Fuel surcharge", None, None, None, 1_800);

    let changes = shop.call("price_changes", json!({}));
    assert_eq!(list(&changes).len(), 1);
    let change = &changes[0];
    // 28.50 / 50 = 0.570000; 28.50 / 44 = 0.647727; 0.077727 / 0.57 = 13.6363%.
    assert_eq!(change["previous_unit_micro"], 570_000);
    assert_eq!(change["current_unit_micro"], 647_727);
    assert_eq!(change["change_ppm"], 136_363);
    assert_eq!(change["hidden_by_pack_change"], true);
    assert_eq!(change["base_unit"], "lb");
    assert_eq!(change["first_bill"]["id"], old);
    assert_eq!(change["latest_bill"]["id"], november);
    let calculation = change["calculation"].as_str().unwrap();
    assert_eq!(
        calculation,
        "$28.50 for a 50 lb bag is $0.57 per lb. The same price for 44 lb is $0.6477 per lb, \
         13.6% more."
    );
    assert_eq!(change["before"]["price"]["minor"], 2_850);
    assert_eq!(change["before"]["pack_micro"], 50_000_000);
    assert_eq!(change["after"]["unit_price_micro"], 647_727);
    assert!(change["before"]["date"].as_str() < change["after"]["date"].as_str());

    let charges = shop.call("surcharges", json!({}));
    assert_eq!(cents(&charges[0]["amount"]), 1_800);
    assert_eq!(charges[0]["is_new"], true);
    assert_eq!(charges[0]["first_seen"], "2026-11-02");

    let detail = shop.call("bill_get", json!({ "id": november }));
    assert_eq!(detail["prior"]["ref"]["id"], new);
    assert_eq!(cents(&detail["prior"]["difference"]), 1_800);
    assert!(list(&detail["summary"]["flags"]).iter().any(|f| f == "new_surcharge"));
    assert!(shop.kinds().contains(&"price_rise"));
}

#[test]
fn s15_three_way_difference_is_two_bags() {
    let shop = Shop::new();
    let flour = shop.vendor("Cascade Flour Co.");
    let po_row = shop.row();
    let po = shop.insert(
        "INSERT INTO purchase_orders (business_id, vendor_id, number, ordered_on, currency,
             source_row_id) VALUES (?1, ?2, 'PO-3312', '2026-11-28', 'USD', ?3)",
        params![shop.id, flour, po_row],
    );
    let row = shop.row();
    let po_line = shop.insert(
        "INSERT INTO purchase_order_lines (business_id, po_id, line_no, description,
             quantity_micro, unit, pack_size_micro, unit_price_micro, total_minor, source_row_id)
         VALUES (?1, ?2, 1, 'Bread flour', 40000000, 'bag', 44000000, 28500000, 114000, ?3)",
        params![shop.id, po, row],
    );
    let bill = shop.bill(flour, Some("CF-20931"), "2026-12-03", "2026-12-22", 114_000);
    shop.line(bill, 1, "item", "Bread flour", None, Some(40), Some(44), 114_000);
    shop.insert("UPDATE vendor_bills SET po_id = ?1 WHERE id = ?2", params![po, bill]);

    // Without a receiving record there is nothing to compare against.
    let missing = shop.call("bill_three_way", json!({ "bill_id": bill }));
    assert_eq!(missing["state"], "not_available");

    let row = shop.row();
    let receipt = shop.insert(
        "INSERT INTO receiving_records (business_id, vendor_id, po_id, number, received_on,
             source_row_id) VALUES (?1, ?2, ?3, 'RCV-1', '2026-12-03', ?4)",
        params![shop.id, flour, po, row],
    );
    let row = shop.row();
    shop.insert(
        "INSERT INTO receiving_lines (business_id, receiving_id, line_no, po_line_id,
             description, quantity_micro, source_row_id)
         VALUES (?1, ?2, 1, ?3, 'Bread flour', 38000000, ?4)",
        params![shop.id, receipt, po_line, row],
    );

    let compared = shop.call("bill_three_way", json!({ "bill_id": bill }));
    let data = &compared["data"];
    let line = &data["lines"][0];
    assert_eq!(line["ordered_qty_micro"], 40_000_000);
    assert_eq!(line["received_qty_micro"], 38_000_000);
    assert_eq!(line["billed_qty_micro"], 40_000_000);
    // 2 bags x 28.50.
    assert_eq!(cents(&data["total_difference"]), 5_700);
    assert_eq!(list(&line["sources"]).len(), 3);
    let detail = shop.call("bill_get", json!({ "id": bill }));
    assert!(list(&detail["summary"]["flags"]).iter().any(|f| f == "quantity_mismatch"));
}

#[test]
fn approval_is_recorded_reversible_and_does_not_pay() {
    let shop = Shop::new();
    let vendor = shop.vendor("Northbank Dairy");
    let bill = shop.bill(vendor, Some("ND-7790"), "2026-12-15", "2026-12-29", 141_800);
    let done = shop.call("bill_approve", json!({ "bill_id": bill, "note": "checked" }));
    assert_eq!(done["bill"]["status"], "approved");
    assert_eq!(cents(&done["bill"]["paid"]), 0);
    assert_eq!(done["decision"]["state"], "approved");
    assert!(shop.fail("bill_approve", json!({ "bill_id": bill })).contains("waiting"));
    let back = shop.call("bill_unapprove", json!({ "bill_id": bill }));
    assert_eq!(back["bill"]["status"], "received");
    assert_eq!(back["decision"]["state"], "undone");
    assert_eq!(shop.count("SELECT count(*) FROM audit_events WHERE action LIKE 'bill.%'"), 2);
}

#[test]
fn empty_and_missing_data_are_stated_not_zeroed() {
    let shop = Shop::new();
    assert!(list(&shop.call("bill_duplicates", json!({}))).is_empty());
    assert!(list(&shop.call("price_changes", json!({}))).is_empty());
    let bills = shop.call("bills_list", json!({}));
    assert_eq!(cents(&bills["open_total"]), 0);
    let reorder = shop.call("reorder_view", json!({}));
    assert_eq!(reorder["state"], "not_available");
    assert_eq!(list(&reorder["needs"]).len(), 2);
    assert_eq!(shop.call("product_impact", json!({}))["state"], "not_available");
}

#[test]
fn reorder_view_uses_only_counted_stock_and_item_sales() {
    let shop = Shop::new();
    let flour = shop.vendor("Cascade Flour Co.");
    let product = shop.insert(
        "INSERT INTO products (business_id, name, normalized_name) VALUES (?1, 'Jam', 'JAM')",
        params![shop.id],
    );
    let row = shop.row();
    shop.insert(
        "INSERT INTO inventory_snapshots (business_id, product_id, counted_on, quantity_micro,
             source_row_id) VALUES (?1, ?2, '2026-12-14', 6000000, ?3)",
        params![shop.id, product, row],
    );
    assert_eq!(shop.call("reorder_view", json!({}))["state"], "not_available");

    let bill = shop.bill(flour, Some("J-1"), "2026-12-01", "2026-12-15", 12_000);
    shop.line(bill, 1, "item", "Jam", Some(product), Some(20), None, 12_000);
    let square = shop.processor("square", "Square");
    let sale = shop.charge(square, "2026-12-10", 10_000);
    let row = shop.row();
    shop.insert(
        "INSERT INTO sale_items (business_id, sale_id, product_id, description, quantity_micro,
             total_minor, source_row_id) VALUES (?1, ?2, ?3, 'Jam', 24000000, 10000, ?4)",
        params![shop.id, sale, product, row],
    );
    let view = shop.call("reorder_view", json!({}));
    let item = &view["data"][0];
    // 24 sold in 8 weeks = 3 a week; 6 on hand = 2 weeks; 4 weeks needs 12, so buy 6 at 6.00.
    assert_eq!(item["weekly_usage_micro"], 3_000_000);
    assert_eq!(item["weeks_of_cover_ppm"], 2_000_000);
    assert_eq!(item["suggested_quantity_micro"], 6_000_000);
    assert_eq!(cents(&item["estimated_cost"]), 3_600);
    // The bill says 20 bags and not how many jars are in one.
    assert!(
        item["basis"]
            .as_str()
            .unwrap()
            .ends_with("Cost at the Dec 1 bill, with one bag taken as one item.")
    );
}

#[test]
fn a_bill_marked_as_a_copy_stops_counting_until_the_mark_is_undone() {
    let shop = Shop::new();
    let flour = shop.vendor("Cascade Flour Co.");
    let bank = shop.account("checking", "Checking");
    let original = shop.bill(flour, Some("CF-20931"), "2026-12-03", "2026-12-22", 184_600);
    let copy = shop.bill(flour, Some("CF-2O931"), "2026-12-03", "2026-12-22", 184_600);
    let open = || cents(&shop.call("bills_list", json!({}))["open_total"]);
    // Two bills of 1,846.00.
    assert_eq!(open(), 369_200);

    let other = shop.vendor("Northbank Dairy");
    let dairy = shop.bill(other, Some("ND-1"), "2026-12-03", "2026-12-20", 100);
    let mark = |bill: i64, of: i64| json!({ "bill_id": bill, "duplicate_of": of });
    assert!(shop.fail("bill_mark_duplicate", mark(copy, copy)).contains("itself"));
    assert!(shop.fail("bill_mark_duplicate", mark(copy, dairy)).contains("different vendors"));

    let done = shop.call("bill_mark_duplicate", mark(copy, original));
    assert_eq!(done["bill"]["duplicate_of"]["id"], original);
    assert_eq!(done["decision"]["state"], "approved");
    assert_eq!(open(), 184_600 + 100);
    let list_after = shop.call("bills_list", json!({}));
    // Still visible, all three.
    assert_eq!(list(&list_after["rows"]).len(), 3);
    assert_eq!(shop.drill(&list_after["open_drill"]), (184_700, 2));
    assert!(shop.fail("bill_mark_duplicate", mark(original, copy)).contains("marked"));
    assert!(shop.fail("bill_mark_duplicate", mark(copy, original)).contains("marked"));

    let back = shop.call("bill_unmark_duplicate", json!({ "bill_id": copy }));
    assert_eq!(back["decision"]["state"], "undone");
    assert!(back["bill"]["duplicate_of"].is_null());
    assert_eq!(open(), 369_300);
    assert!(shop.fail("bill_unmark_duplicate", json!({ "bill_id": copy })).contains("not marked"));
    assert_eq!(shop.count("SELECT count(*) FROM audit_events WHERE action LIKE 'bill.%'"), 2);

    shop.pay_bill(bank, original, "2026-12-10", 184_600, "CASCADE FLOUR ACH");
    assert!(shop.fail("bill_mark_duplicate", mark(original, copy)).contains("payment"));
}
