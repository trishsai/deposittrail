//! Every home-screen figure, worked by hand, and the rows behind each one.

mod cash_support;

use cash_support::{Shop, money, usd};
use serde_json::{Value, json};

struct Fixture {
    shop: Shop,
    missing_payout: i64,
}

fn fixture() -> Fixture {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    let savings = shop.account("Savings", "savings");
    shop.balance(checking, "2026-12-17", 1_000_000);
    shop.balance(savings, "2026-12-15", 200_000);

    // Deposits: confirmed 400.00, confirmed 300.00 with a 5.00 difference, unmatched 200.00,
    // a transfer from savings, one unmatched in November and one older than 90 days.
    let d1 = shop.txn(checking, "2026-12-02", 40_000, "SQUARE ONE");
    let d2 = shop.txn(checking, "2026-12-10", 30_000, "SQUARE TWO");
    shop.txn(checking, "2026-12-12", 20_000, "MYSTERY CREDIT");
    let transfer = shop.txn(checking, "2026-12-11", 10_000, "FROM SAVINGS");
    shop.categorise(transfer, "transfer");
    shop.txn(checking, "2026-11-06", 1_000, "NOVEMBER CREDIT");
    shop.txn(checking, "2026-08-01", 7_000, "AUGUST CREDIT");
    shop.txn(checking, "2026-12-17", -4_000, "COFFEE BEANS");

    let square = shop.processor("square", "Square", 2);
    let matched = shop.payout(square, "PO-1", "2026-12-02", 40_000, "paid");
    shop.matched(
        "payout_deposit",
        "auto_confirmed",
        0,
        &[("bank_transaction", d1), ("payout", matched)],
    );
    shop.matched("invoice_payment", "approved", 500, &[("bank_transaction", d2)]);
    // Expected Monday 14 December, three business days ago.
    let missing_payout = shop.payout(square, "PO-2", "2026-12-14", 210_000, "paid");
    shop.payout(square, "PO-3", "2026-12-18", 50_000, "in_transit");
    shop.payout(square, "PO-4", "2026-12-15", 99_999, "failed");
    shop.charge(square, "ch-1", "2026-12-16", 10_000, 300);

    let customer = shop.customer("Fernhill");
    let open = shop.invoice(customer, "I-1", "2026-12-01", "2026-12-28", 100_000, "partial");
    let part = shop.txn(savings, "2026-12-05", 25_000, "PART PAYMENT");
    shop.categorise(part, "transfer");
    shop.allocate(open, part, 25_000);
    shop.invoice(customer, "I-2", "2026-12-01", "2026-12-28", 5_000, "void");
    shop.invoice(customer, "I-3", "2026-12-01", "2026-12-28", 6_000, "disputed");

    let vendor = shop.vendor("Cascade");
    shop.bill(vendor, "CF-1", "2026-12-21", 300_000, "received");
    shop.bill(vendor, "CF-1", "2026-12-21", 300_000, "received"); // the same bill again
    shop.bill(vendor, "CF-0", "2026-12-01", 5_000, "approved"); // overdue
    shop.bill(vendor, "CF-P", "2026-12-20", 8_000, "paid");
    shop.bill(vendor, "CF-L", "2027-01-15", 9_000, "received");
    shop.series("Loafly", "monthly", 10_000, "2026-11-22", "2026-12-22", "software", None);
    // The same charge as bill CF-1, seen as a repeating payment.
    shop.series(
        "Cascade",
        "monthly",
        300_000,
        "2026-11-21",
        "2026-12-21",
        "inventory",
        Some(vendor),
    );
    shop.assume(json!({ "kind": "payroll", "label": "Payroll", "amount": usd(400_000),
        "cadence": "once", "date": "2026-12-31" }));
    Fixture { shop, missing_payout }
}

fn data<'a>(d: &'a Value, key: &str) -> &'a Value {
    assert_eq!(d[key]["state"], "ok", "{key}: {}", d[key]);
    &d[key]["data"]
}

#[test]
fn every_figure_matches_hand_work_and_its_rows() {
    let f = fixture();
    let shop = &f.shop;
    let d = shop.call("dashboard_get", json!({}));

    let cash = data(&d, "cash_available");
    assert_eq!(money(&cash["amount"]), 1_200_000);
    assert_eq!(cash["as_of"], "2026-12-15");
    assert_eq!(shop.check_drill(&cash["drill"], 1_200_000), 2);
    for account in cash["accounts"].as_array().unwrap() {
        shop.check_drill(&account["drill"], money(&account["amount"]));
    }

    // Payouts 2,100.00 and 500.00, a charge worth 97.00 net, 750.00 still open on I-1.
    let coming = data(&d, "coming_in");
    assert_eq!(money(&coming["amount"]), 344_700);
    assert_eq!(coming["count"], 4);
    assert_eq!(coming["next_date"], "2026-12-18");
    assert_eq!(shop.check_drill(&coming["drill"], 344_700), 4);

    // CF-1 once, CF-0, the software charge and payroll.
    let due = data(&d, "due_soon");
    assert_eq!(money(&due["amount"]), 715_000);
    assert_eq!(due["count"], 4);
    assert_eq!(shop.check_drill(&due["drill"], 715_000), 4);

    // 200.00, 10.00 and 70.00 unexplained and a 5.00 difference. The payout that has not
    // arrived is not money in the bank; the queue and the headline carry it.
    let un = data(&d, "unexplained");
    assert_eq!(money(&un["amount"]), 28_500);
    assert_eq!(un["count"], 4);
    assert_eq!(shop.check_drill(&un["drill"], 28_500), 4);
    // 40,000 + 29,500 confirmed; nothing suggested.
    let status = &d["deposit_status"];
    assert_eq!(money(&status["confirmed"]["amount"]), 69_500);
    assert_eq!(money(&status["total"]), 98_000);
    assert_eq!(status["suggested"]["count"], 0);

    // December deposits 900.00; 400.00 and 295.00 explained.
    let gauge = data(&d, "explained_gauge");
    assert_eq!(money(&gauge["total"]), 90_000);
    assert_eq!(money(&gauge["explained"]), 69_500);
    assert_eq!(gauge["value_ppm"], 772_222);
    assert_eq!(gauge["open_count"], 2);
    assert_eq!(gauge["previous_ppm"], 0);
    assert_eq!(shop.check_drill(&gauge["drill"], 20_500), 2);
    let explained = json!({ "op": "rows_query", "args": { "business_id": shop.id,
        "query": { "set": "explained",
                   "period": { "kind": "month", "anchor": "2026-12-17" } } } });
    assert_eq!(shop.check_drill(&explained, 69_500), 3);

    let movement = data(&d, "cash_movement");
    let buckets = |k: &str| movement[k].as_array().unwrap().clone();
    // History starts in August, so there are no invented earlier months.
    assert_eq!(buckets("months12").len(), 5);
    assert_eq!(buckets("months3").len(), 3);
    let expected = [(7_000, 0), (0, 0), (0, 0), (1_000, 0), (90_000, 4_000)];
    for (bucket, (incoming, outgoing)) in buckets("months12").iter().zip(expected) {
        assert_eq!((money(&bucket["in"]), money(&bucket["out"])), (incoming, outgoing));
        assert_eq!(money(&bucket["net"]), incoming - outgoing);
        shop.check_drill(&bucket["drill"], incoming - outgoing);
        for (side, figure) in [("in", incoming), ("out", outgoing)] {
            let mut drill = bucket["drill"].clone();
            drill["args"]["query"]["direction"] = json!(side);
            shop.check_drill(&drill, figure);
        }
    }

    assert_eq!(d["headline"]["text"], "A $2,100.00 payout has not arrived in the bank");
    assert_eq!(d["headline"]["tone"], "urgent");
    assert_eq!(
        d["headline"]["reason_codes"],
        json!(["missing_payout", "unexplained_deposits", "bills_due"])
    );
    assert_eq!(shop.check_drill(&d["headline"]["drill"], 210_000), 1);
    assert_eq!(d["headline"]["drill"]["args"]["query"]["refs"][0]["id"], f.missing_payout);
    assert_eq!(d["freshness"]["bank_through"], "2026-12-17");
    assert_eq!(d["freshness"]["stale_days"], 0);

    // Fee rate, spending and routes belong to other modules; until they exist they say so.
    for key in ["effective_fee", "money_out_by_category", "money_route"] {
        match d[key]["state"].as_str() {
            Some("not_available") => assert!(!d[key]["reason"].as_str().unwrap().is_empty()),
            Some("ok") => {}
            other => panic!("{key}: {other:?}"),
        }
    }
    if d["money_out_by_category"]["state"] == "ok" {
        for c in d["money_out_by_category"]["data"].as_array().unwrap() {
            shop.check_drill(&c["drill"], money(&c["amount"]));
        }
    }
}

#[test]
fn collision_week_and_priority_items() {
    let f = fixture();
    f.shop.call("settings_set", json!({ "key": "cash.buffer_minor", "value": 600_000 }));
    for (title, score, severity, status, due) in [
        ("Small", 1100, "watch", "open", None::<&str>),
        ("Payout missing", 3725, "urgent", "open", Some("2026-12-18")),
        ("Dismissed", 9000, "urgent", "dismissed", None),
    ] {
        f.shop.insert(
            "INSERT INTO exception_cases (business_id, kind, title, summary, severity,
                 priority_score, cash_impact_minor, currency, due_on, status, fingerprint,
                 subject_kind, subject_id, first_seen_at, last_seen_at)
             VALUES (?1, 'missing_deposit', ?2, 'Why it matters', ?3, ?4, 210000, 'USD', ?5, ?6,
                 ?2, 'payout', 1, 'now', 'now')",
            rusqlite::params![f.shop.id, title, severity, score, due, status],
        );
    }
    let d = f.shop.call("dashboard_get", json!({}));
    let items = d["priority_items"].as_array().unwrap();
    let titles: Vec<&str> = items.iter().map(|i| i["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Payout missing", "Small"]);
    assert_eq!(items[0]["action_label"], "Trace the payout");
    // 3000 for urgent, 475 for one day away, the remaining 250 for size.
    assert!(items[0]["score_detail"].as_str().unwrap().starts_with("3000 because"));
    assert!(items[0]["score_detail"].as_str().unwrap().contains("475"));
    assert!(items[0]["score_detail"].as_str().unwrap().contains("250"));

    // With the bill, software and overdue amounts the low case stays above 6,000.00 until
    // payroll on 31 December, which is the only payment that week.
    let week = &d["collision_week"];
    assert!(week.is_null(), "{week}");

    f.shop.assume(json!({ "kind": "rent", "label": "Rent", "amount": usd(200_000),
        "cadence": "once", "date": "2027-01-01" }));
    let d = f.shop.call("dashboard_get", json!({}));
    let week = &d["collision_week"];
    assert_eq!(week["week_start"], "2026-12-28", "{week}");
    assert_eq!(money(&week["obligations"]), 600_000);
    let net = money(&week["expected_in"]) - money(&week["obligations"]);
    f.shop.check_drill(&week["drill"], net);
}

#[test]
fn brief_states_the_same_facts_with_rows() {
    let f = fixture();
    let brief = f.shop.call("brief_get", json!({}));
    let fact = |code: &str| {
        brief["facts"].as_array().unwrap().iter().find(|x| x["code"] == code).unwrap().clone()
    };
    assert_eq!(money(&fact("cash_available")["amount"]), 1_200_000);
    assert_eq!(money(&fact("coming_in")["amount"]), 344_700);
    assert_eq!(money(&fact("due_soon")["amount"]), 715_000);
    let un = fact("unexplained");
    f.shop.check_drill(&un["drill"], money(&un["amount"]));
    let text = brief["rule_text"].as_str().unwrap();
    assert!(text.starts_with("The bank records "), "{text}");
    assert!(text.contains("A $2,100.00 payout"), "{text}");
    // Dates are spoken, never ISO, and no sentence uses a dash to bolt on a clause.
    assert!(!text.contains("2026-") && !text.contains('\u{2014}'), "{text}");
    assert_eq!(brief["ai_text"], Value::Null);
}

#[test]
fn empty_business_shows_unavailable_states() {
    let shop = Shop::new();
    let d = shop.call("dashboard_get", json!({}));
    for key in [
        "cash_available",
        "coming_in",
        "due_soon",
        "unexplained",
        "explained_gauge",
        "cash_movement",
        "effective_fee",
        "money_out_by_category",
        "money_route",
    ] {
        assert_eq!(d[key]["state"], "not_available", "{key}");
    }
    assert_eq!(d["headline"]["reason_codes"], json!(["no_data"]));
    assert_eq!(d["collision_week"], Value::Null);
    assert_eq!(d["freshness"]["bank_through"], Value::Null);
    assert_eq!(shop.call("brief_get", json!({}))["facts"].as_array().unwrap().len(), 4);
}

#[test]
fn accounted_for_only_when_nothing_is_missing() {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    shop.balance(checking, "2026-12-17", 1_000);
    let deposit = shop.txn(checking, "2026-12-16", 1_000, "DEPOSIT");
    shop.matched("invoice_payment", "approved", 0, &[("bank_transaction", deposit)]);
    // Without any record of sales or invoices the app cannot claim this.
    let d = shop.call("dashboard_get", json!({}));
    assert_eq!(d["headline"]["reason_codes"], json!(["missing_data"]));
    let customer = shop.customer("A");
    shop.invoice(customer, "1", "2026-12-01", "2026-12-10", 1_000, "paid");
    let d = shop.call("dashboard_get", json!({}));
    assert_eq!(d["headline"]["text"], "Your money is accounted for");
    assert_eq!(d["explained_gauge"]["data"]["value_ppm"], 1_000_000);
}

#[test]
fn a_transfer_known_only_from_its_match_is_not_a_deposit() {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    let confirmed = shop.txn(checking, "2026-12-03", 50_000, "MOVED IN");
    let proposed = shop.txn(checking, "2026-12-04", 30_000, "MAYBE MOVED IN");
    shop.matched("transfer", "approved", 0, &[("bank_transaction", confirmed)]);
    shop.matched("transfer", "proposed", 0, &[("bank_transaction", proposed)]);
    let d = shop.call("dashboard_get", json!({}));
    // Only the undecided row is still a deposit, in the gauge and in money in.
    assert_eq!(money(&data(&d, "explained_gauge")["total"]), 30_000);
    let month = &data(&d, "cash_movement")["months3"][0];
    assert_eq!(money(&month["in"]), 30_000);
    let mut drill = month["drill"].clone();
    drill["args"]["query"]["direction"] = json!("in");
    assert_eq!(shop.check_drill(&drill, 30_000), 1);
}
