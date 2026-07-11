//! Paging, sorting, filters and search over bank transactions.

mod cash_support;

use cash_support::{Shop, money, usd};
use serde_json::{Value, json};

/// Seven rows with repeated dates and amounts so paging has ties to break.
fn fixture() -> (Shop, Vec<i64>) {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    let ids = [
        ("2026-12-01", 500, "ALPHA DEPOSIT"),
        ("2026-12-01", -500, "BRAVO BAKERY SUPPLY"),
        ("2026-12-01", 500, "CHARLIE DEPOSIT"),
        ("2026-12-02", -2_000, "DELTA RENT"),
        ("2026-12-03", 124_000, "ECHO TRANSFER 1,240"),
        ("2026-11-30", -75, "FOXTROT FEE"),
        ("2026-12-03", 500, "GOLF DEPOSIT"),
    ]
    .map(|(date, amount, text)| shop.txn(checking, date, amount, text))
    .to_vec();
    (shop, ids)
}

/// Every id in order, three at a time.
fn walk(shop: &Shop, filter: Value, sort: Value) -> (Vec<i64>, i64, i64) {
    let mut cursor = Value::Null;
    let mut ids = Vec::new();
    loop {
        let page = shop.call(
            "transactions_list",
            json!({ "filter": filter, "sort": sort,
            "page": { "limit": 3, "cursor": cursor } }),
        );
        ids.extend(
            page["rows"].as_array().unwrap().iter().map(|r| r["ref"]["id"].as_i64().unwrap()),
        );
        if page["next_cursor"].is_null() {
            return (ids, page["total_count"].as_i64().unwrap(), money(&page["total"]));
        }
        cursor = page["next_cursor"].clone();
    }
}

#[test]
fn every_sort_pages_through_each_row_once() {
    let (shop, id) = fixture();
    let pick = |order: &[usize]| order.iter().map(|&i| id[i]).collect::<Vec<_>>();
    // The first two cancel out; then 5.00, -20.00, 1,240.00, -0.75 and 5.00.
    let total = 500 - 2_000 + 124_000 - 75 + 500;
    for (key, dir, order) in [
        ("date", "desc", [6, 4, 3, 2, 1, 0, 5]),
        ("date", "asc", [5, 0, 1, 2, 3, 4, 6]),
        ("amount", "asc", [3, 1, 5, 0, 2, 6, 4]),
        ("description", "asc", [0, 1, 2, 3, 4, 5, 6]),
    ] {
        let got = walk(&shop, json!({}), json!({ "key": key, "dir": dir }));
        assert_eq!(got, (pick(&order), 7, total), "{key} {dir}");
    }
}

#[test]
fn filters_narrow_the_rows_and_their_total() {
    let (shop, id) = fixture();
    let run = |filter: Value| walk(&shop, filter, Value::Null);
    assert_eq!(run(json!({ "direction": "out" })).2, -2_575);
    assert_eq!(run(json!({ "date_from": "2026-12-01", "date_to": "2026-12-01" })).1, 3);
    assert_eq!(run(json!({ "amount_min_minor": 501, "amount_max_minor": 2_000 })).0, [id[3]]);
    assert_eq!(run(json!({ "search": "depos" })).1, 3);
    assert_eq!(run(json!({ "search": "bakery supply" })).0, [id[1]]);
    assert_eq!(run(json!({ "search": "\"*()" })).1, 0);

    shop.matched("payout_deposit", "auto_confirmed", 0, &[("bank_transaction", id[0])]);
    shop.matched("invoice_payment", "approved", 5, &[("bank_transaction", id[2])]);
    shop.matched("invoice_payment", "proposed", 0, &[("bank_transaction", id[6])]);
    assert_eq!(run(json!({ "match_state": "matched" })).0, [id[0]]);
    assert_eq!(run(json!({ "match_state": "partial" })).0, [id[2]]);
    assert_eq!(run(json!({ "match_state": "uncertain" })).0, [id[6]]);
    assert_eq!(run(json!({ "match_state": "missing" })).1, 4);
    let rows = shop.call("transactions_list", json!({}));
    assert_eq!(rows["rows"][0]["state"], "uncertain");
    assert_eq!(rows["rows"][0]["sources"][0]["file_name"], "records.csv");
}

#[test]
fn search_finds_each_kind_and_forgets_deleted_text() {
    let (shop, id) = fixture();
    let customer = shop.customer("Marigold Market");
    let invoice = shop.invoice(customer, "INV-1039", "2026-11-01", "2026-11-20", 246_000, "open");
    let vendor = shop.vendor("Cascade Flour");
    let bill = shop.bill(vendor, "CF-20931", "2026-12-22", 184_600, "received");
    let find = |q: &str| -> Vec<(String, i64)> {
        shop.call("search", json!({ "query": q }))["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| {
                let kind = g["kind"].as_str().unwrap().to_string();
                g["hits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(move |h| (kind.clone(), h["ref"]["id"].as_i64().unwrap()))
            })
            .collect()
    };
    assert_eq!(find("marigold"), [("invoice".into(), invoice), ("customer".into(), customer)]);
    assert_eq!(find("casc"), [("vendor_bill".into(), bill), ("vendor".into(), vendor)]);
    assert_eq!(find("CF-20931"), [("vendor_bill".into(), bill)]);
    assert_eq!(find("1,846.00"), [("vendor_bill".into(), bill)]);
    assert_eq!(find("records"), [("source_file".into(), 1)]);
    assert_eq!(find("$1,240.00"), [("bank_transaction".into(), id[4])]);
    assert_eq!(find("echo"), [("bank_transaction".into(), id[4])]);
    assert!(find("").is_empty());

    shop.insert("DELETE FROM bank_transactions WHERE id = ?1", rusqlite::params![id[4]]);
    assert!(find("echo").is_empty());
    shop.insert("UPDATE customers SET name = 'Zinnia' WHERE id = ?1", rusqlite::params![customer]);
    assert_eq!(find("zinnia"), [("invoice".into(), invoice), ("customer".into(), customer)]);
    assert!(find("marigold").is_empty());
}

#[test]
fn record_and_sales_sets_total_their_rows() {
    let (shop, id) = fixture();
    let drill = |query: Value| json!({ "op": "rows_query", "args": { "business_id": shop.id, "query": query } });
    let refs: Vec<Value> =
        id[..3].iter().map(|i| json!({ "kind": "bank_transaction", "id": i })).collect();
    assert_eq!(shop.check_drill(&drill(json!({ "set": "records", "refs": refs })), 500), 3);
    let filter = json!({ "set": "bank_transactions", "filter": { "direction": "in" } });
    assert_eq!(shop.check_drill(&drill(filter), 125_500), 4);
    let empty = shop.call("transactions_list", json!({ "filter": { "account_id": 999 } }));
    assert_eq!((empty["total_count"].as_i64(), money(&empty["total"])), (Some(0), 0));
    assert_eq!(usd(0), empty["total"]);
}
