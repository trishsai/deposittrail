//! Forecast, calendar, scenarios, can-we-pay and the cash bridge, against hand-worked figures.

mod cash_support;

use cash_support::{Shop, money, usd};
use dt_core::api::dispatch;
use serde_json::{Value, json};

/// Opening 10,000.00 on Thursday 17 December (2,000.00 of savings is a reserve, not counted):
/// +500.00 payout Fri 18, -3,000.00 bill Mon 21, -100.00 software Tue 22 (monthly),
/// +1,000.00 invoice due Sun 20 paid usually 4 days late so Thu 24,
/// -4,000.00 payroll every two weeks from Thu 31.
struct Fixture {
    shop: Shop,
    customer: i64,
    bill: i64,
    series: i64,
}

fn fixture() -> Fixture {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    let savings = shop.account("Savings", "savings");
    shop.balance(checking, "2026-12-17", 1_000_000);
    shop.balance(savings, "2026-12-15", 200_000);
    let square = shop.processor("square", "Square", 1);
    shop.payout(square, "PO-1", "2026-12-18", 50_000, "in_transit");

    let customer = shop.customer("Fernhill");
    // Three paid invoices, 2, 4 and 10 days late.
    for (n, paid) in [("A", "2026-09-03"), ("B", "2026-09-05"), ("C", "2026-09-11")] {
        let inv = shop.invoice(customer, n, "2026-08-01", "2026-09-01", 1_000, "paid");
        let t = shop.txn(checking, paid, 1_000, "FERNHILL");
        shop.allocate(inv, t, 1_000);
    }
    shop.invoice(customer, "D", "2026-12-01", "2026-12-20", 100_000, "open");

    let vendor = shop.vendor("Cascade");
    let bill = shop.bill(vendor, "CF-1", "2026-12-21", 300_000, "received");
    let series =
        shop.series("Loafly", "monthly", 10_000, "2026-11-22", "2026-12-22", "software", None);
    shop.assume(json!({ "kind": "payroll", "label": "Payroll", "amount": usd(400_000),
        "cadence": "biweekly", "date": "2026-12-31" }));
    Fixture { shop, customer, bill, series }
}

fn day<'a>(outlook: &'a Value, date: &str) -> &'a Value {
    outlook["days"].as_array().unwrap().iter().find(|d| d["date"] == date).unwrap()
}

fn balances(outlook: &Value, date: &str) -> (i64, i64) {
    let d = day(outlook, date);
    (money(&d["expected"]), money(&d["low"]))
}

#[test]
fn outlook_matches_the_hand_worked_balances() {
    let f = fixture();
    let got = f.shop.call("cash_outlook", json!({}));
    assert_eq!(got["state"], "ok");
    let o = &got["data"];
    assert_eq!(money(&o["opening"]), 1_000_000);
    assert_eq!(
        o["opening_note"],
        "Starts from Checking. Savings is kept as a reserve and not counted."
    );
    assert_eq!(o["days"].as_array().unwrap().len(), 42);
    assert_eq!(balances(o, "2026-12-17"), (1_000_000, 1_000_000));
    assert_eq!(balances(o, "2026-12-18"), (1_050_000, 1_050_000));
    assert_eq!(balances(o, "2026-12-21"), (750_000, 750_000));
    assert_eq!(balances(o, "2026-12-22"), (740_000, 740_000));
    // The invoice is an estimate, so the low case does not include it.
    assert_eq!(balances(o, "2026-12-24"), (840_000, 740_000));
    assert_eq!(balances(o, "2026-12-31"), (440_000, 340_000));
    assert_eq!(balances(o, "2027-01-14"), (40_000, -60_000));
    assert_eq!(balances(o, "2027-01-22"), (30_000, -70_000));
    assert_eq!(o["lowest_expected"]["date"], "2027-01-22");
    assert_eq!(money(&o["lowest_low"]["low"]), -70_000);

    let delay =
        o["assumptions"].as_array().unwrap().iter().find(|a| a["kind"] == "payment_delay").unwrap();
    assert_eq!(delay["delay_days"], 4);
    assert_eq!(delay["provenance"], "history");
    assert!(delay["basis"].as_str().unwrap().contains("within 10 days"), "{delay}");
    // Same records and date, same answer.
    assert_eq!(f.shop.call("cash_outlook", json!({})), got);
}

#[test]
fn owner_delay_and_promise_replace_history() {
    let f = fixture();
    f.shop.assume(json!({ "kind": "payment_delay", "label": "Fernhill is slow",
        "customer_id": f.customer, "delay_days": 15, "certainty": "estimate" }));
    // Due 20 December plus 15 days.
    let o = f.shop.call("cash_outlook", json!({}));
    assert_eq!(money(&day(&o["data"], "2027-01-04")["inflows"]), 100_000);

    f.shop.insert(
        "INSERT INTO promises_to_pay (business_id, customer_id, invoice_id, promised_on,
             recorded_at, status)
         SELECT business_id, customer_id, id, '2026-12-28', 'now', 'open'
         FROM customer_invoices WHERE number = 'D'",
        &[],
    );
    let o = f.shop.call("cash_outlook", json!({}));
    assert_eq!(money(&day(&o["data"], "2026-12-28")["inflows"]), 100_000);
    assert_eq!(money(&day(&o["data"], "2027-01-04")["inflows"]), 0);
}

#[test]
fn weekday_sales_baseline_is_an_editable_estimate() {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    shop.balance(checking, "2026-12-17", 0);
    let square = shop.processor("square", "Square", 1);
    // Four Mondays of history to 14 December: 100, 200, 300 and 400 net.
    for (n, date) in ["2026-11-23", "2026-11-30", "2026-12-07", "2026-12-14"].iter().enumerate() {
        let gross = (n as i64 + 1) * 10_000 + 500;
        let id = shop.charge(square, &format!("c{n}"), date, gross, 500);
        // Already paid out, so it is not money still to come.
        let payout = shop.payout(square, &format!("p{n}"), date, 1, "failed");
        shop.insert(
            "UPDATE processor_balance_entries SET payout_id = ?2 WHERE id = ?1",
            rusqlite::params![id, payout],
        );
    }
    let get = || shop.call("cash_outlook", json!({ "horizon_days": 7 }))["data"].clone();
    let o = get();
    // Mondays from 23 Nov to 14 Dec: (10000+20000+30000+40000)/4. Monday 21 sells, the money
    // arrives Tuesday 22.
    assert_eq!(money(&day(&o, "2026-12-22")["inflows"]), 25_000);
    assert_eq!(balances(&o, "2026-12-23"), (25_000, 0));
    let mondays = o["assumptions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["label"] == "Square card sales on Mondays")
        .unwrap()
        .clone();
    assert_eq!(money(&mondays["amount"]), 25_000);

    let mut edited = mondays;
    edited["amount"] = usd(70_000);
    shop.call("cash_assumption_save", json!({ "assumption": edited }));
    assert_eq!(money(&day(&get(), "2026-12-22")["inflows"]), 70_000);
    let listed = shop.call("cash_assumptions_list", json!({}));
    let mondays: Vec<&Value> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["label"] == "Square card sales on Mondays")
        .collect();
    assert_eq!(mondays.len(), 1);
    assert_eq!(mondays[0]["provenance"], "owner");

    shop.call("cash_assumption_delete", json!({ "id": mondays[0]["id"] }));
    assert_eq!(money(&day(&get(), "2026-12-22")["inflows"]), 25_000);
}

#[test]
fn no_balance_is_unavailable_never_zero() {
    let shop = Shop::new();
    for op in ["cash_outlook", "cash_bridge"] {
        let got = shop.call(op, json!({}));
        assert_eq!(got["state"], "not_available", "{op}");
        assert!(!got["needs"].as_array().unwrap().is_empty(), "{op}");
    }
    let pay = shop.call("cash_ask_can_pay", json!({ "amount": usd(100), "date": "2026-12-18" }));
    assert_eq!(pay["answer"], "unknown");
    assert_eq!(pay["balance_after"], Value::Null);
    let cal = shop.call("cash_calendar", json!({ "start": "2026-12-14", "end": "2026-12-20" }));
    assert_eq!(cal["days"][4]["balance"], Value::Null);
    assert_eq!(cal["weeks"][0]["collision"], false);

    // An entered opening balance is enough to project from.
    shop.assume(json!({ "kind": "opening_balance", "label": "Till", "amount": usd(5_000),
        "date": "2026-12-01" }));
    let o = shop.call("cash_outlook", json!({}));
    assert_eq!(money(&o["data"]["opening"]), 5_000);
}

#[test]
fn month_end_repeats_are_clamped_not_drifted() {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    shop.balance(checking, "2026-12-17", 1_000_000);
    shop.assume(json!({ "kind": "rent", "label": "Rent", "amount": usd(1_000),
        "cadence": "monthly", "date": "2026-12-31" }));
    let o = shop.call("cash_outlook", json!({ "horizon_days": 120 }));
    let paid: Vec<&str> = o["data"]["days"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| money(&d["outflows"]) > 0)
        .map(|d| d["date"].as_str().unwrap())
        .collect();
    assert_eq!(paid, ["2026-12-31", "2027-01-31", "2027-02-28", "2027-03-31"]);
}

#[test]
fn collision_weeks_run_monday_to_sunday() {
    let f = fixture();
    // Rent on Friday 1 January joins payroll in that week; the Sunday item belongs to it and
    // the Monday item does not.
    for (label, date, amount) in [
        ("Rent", "2027-01-01", 300_000),
        ("Sunday", "2027-01-03", 1_000),
        ("Monday", "2027-01-04", 2_000),
    ] {
        f.shop.assume(json!({ "kind": "recurring_outflow", "label": label,
            "amount": usd(amount), "cadence": "once", "date": date }));
    }
    f.shop.call("settings_set", json!({ "key": "cash.buffer_minor", "value": 700_000 }));
    let week = f.shop.call("cash_week_get", json!({ "week_start": "2027-01-01" }));
    let s = &week["summary"];
    assert_eq!(
        (s["week_start"].as_str(), s["week_end"].as_str()),
        (Some("2026-12-28"), Some("2027-01-03"))
    );
    assert_eq!(money(&s["outflows"]), 701_000);
    assert_eq!(money(&s["inflows"]), 0);
    assert_eq!(s["collision"], true);
    assert_eq!(s["outflows_exceed_expected"], true);
    assert!(s["reason"].as_str().unwrap().contains("Payroll $4,000.00"), "{s}");
    // Low case: 7,400.00 before the week less 4,000.00, 3,000.00 and 10.00.
    assert_eq!(money(&week["lowest_balance"]), 39_000);
    assert_eq!(money(&week["opening_balance"]), 840_000);

    let cal = f.shop.call("cash_calendar", json!({ "start": "2026-12-21", "end": "2027-01-10" }));
    let collisions: Vec<(&str, bool)> = cal["weeks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| (w["week_start"].as_str().unwrap(), w["collision"].as_bool().unwrap()))
        .collect();
    // The week of 21 December has two payments but stays above the cushion. The week of
    // 4 January has only one payment.
    assert_eq!(collisions, [("2026-12-21", false), ("2026-12-28", true), ("2027-01-04", false)]);

    let drill = json!({ "op": "rows_query", "args": { "business_id": f.shop.id,
        "query": { "set": "week", "week_start": "2026-12-28" } } });
    assert_eq!(f.shop.check_drill(&drill, -701_000), 3);
}

#[test]
fn past_days_show_the_bank_and_its_balances() {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    shop.balance(checking, "2026-12-17", 10_000);
    shop.txn(checking, "2026-12-15", 3_000, "DEPOSIT");
    shop.txn(checking, "2026-12-16", -1_000, "CARD");
    let cal = shop.call("cash_calendar", json!({ "start": "2026-12-13", "end": "2026-12-17" }));
    let balances: Vec<Option<i64>> =
        cal["days"].as_array().unwrap().iter().map(|d| d["balance"]["minor"].as_i64()).collect();
    // Working back from 100.00 on the 17th; nothing is known before the day preceding the
    // first imported row.
    assert_eq!(balances, [None, Some(8_000), Some(11_000), Some(10_000), Some(10_000)]);
    assert_eq!(cal["days"][2]["items"][0]["kind"], "bank_transaction");
}

#[test]
fn scenario_drivers_add_up_to_the_change() {
    let f = fixture();
    let changes = json!([
        { "kind": "delay_customer", "customer_id": f.customer, "days": 14 },
        { "kind": "change_category_cost", "category_id": f.shop.category("software"),
          "rate_ppm": 150_000 },
        { "kind": "add_one_off", "label": "Oven repair", "date": "2026-12-23",
          "amount": usd(-200_000) },
        { "kind": "move_bill", "bill_id": f.bill, "date": "2026-12-30" },
    ]);
    let got =
        f.shop.call("cash_scenario_apply", json!({ "horizon_days": 42, "adjustments": changes }));
    let data = &got["data"];
    let effects: Vec<i64> =
        data["drivers"].as_array().unwrap().iter().map(|d| money(&d["effect"])).collect();
    // The lowest day is 22 January either way: the delay and the move change nothing there,
    // two software charges cost 15.00 more each, the repair costs 2,000.00.
    assert_eq!(effects, [0, -3_000, -200_000, 0]);
    assert_eq!(money(&data["baseline"]["lowest_expected"]["expected"]), 30_000);
    assert_eq!(money(&data["scenario"]["lowest_expected"]["expected"]), -173_000);
    // Delayed 14 days from 24 December.
    assert_eq!(money(&day(&data["scenario"], "2027-01-07")["inflows"]), 100_000);
    assert_eq!(data["changed_dates"][0], "2026-12-21");

    let skipped = f.shop.call(
        "cash_scenario_apply",
        json!({ "horizon_days": 42,
        "adjustments": [{ "kind": "remove_item",
            "ref": { "kind": "recurring_series", "id": f.series } }] }),
    );
    assert_eq!(money(&skipped["data"]["drivers"][0]["effect"]), 20_000);

    let saved =
        f.shop.call("cash_scenario_save", json!({ "name": "Bad month", "adjustments": changes }));
    assert_eq!(f.shop.call("cash_scenarios_list", json!({}))[0]["name"], "Bad month");
    let o = f.shop.call("cash_outlook", json!({ "scenario_id": saved["id"] }));
    assert_eq!(money(&o["data"]["lowest_expected"]["expected"]), -173_000);
}

#[test]
fn can_we_pay_yes_tight_and_no() {
    let f = fixture();
    let ask = |minor: i64| {
        f.shop.call("cash_ask_can_pay", json!({ "amount": usd(minor), "date": "2026-12-18" }))
    };
    // Through 1 January the expected balance bottoms at 4,400.00 and the low case at 3,400.00.
    let yes = ask(100_000);
    assert_eq!(yes["answer"], "yes", "{yes}");
    assert_eq!(money(&yes["balance_before"]), 1_050_000);
    assert_eq!(money(&yes["balance_after"]), 950_000);
    assert_eq!(money(&yes["lowest_after"]), 340_000);
    assert_eq!(yes["lowest_date"], "2026-12-31");

    // Fine only if the invoice arrives.
    let tight = ask(400_000);
    assert_eq!(tight["answer"], "tight", "{tight}");
    assert_eq!(money(&tight["lowest_after"]), 40_000);
    let no = ask(500_000);
    assert_eq!(no["answer"], "no");
    assert_eq!(money(&no["lowest_after"]), -60_000);
    assert!(no["caveat"].as_str().unwrap().contains("not a guarantee"));

    // Paying the listed bill early counts it once: the low point is unchanged.
    let early = f.shop.call("cash_ask_can_pay", json!({ "bill_id": f.bill, "date": "2026-12-18" }));
    assert_eq!(money(&early["amount"]), 300_000);
    assert_eq!(money(&early["balance_after"]), 750_000);
    assert_eq!(money(&early["lowest_after"]), 440_000);

    let past = dispatch(
        &f.shop.ctx,
        "cash_ask_can_pay",
        json!({ "business_id": f.shop.id, "amount": usd(1), "date": "2026-12-16" }),
    );
    assert!(past.is_err());
}

#[test]
fn bridge_steps_sum_exactly_with_the_remainder_shown() {
    let shop = Shop::new();
    let checking = shop.account("Checking", "checking");
    // The statement's opening balance is 10.00 less than the rows imply.
    shop.balance(checking, "2026-11-30", 987_500);
    shop.balance(checking, "2026-12-17", 1_000_000);
    let square = shop.processor("square", "Square", 1);
    shop.txn(checking, "2026-12-02", 97_000, "SQUARE INC TRANSFER");
    let customer = shop.customer("Cafe");
    let receipt = shop.txn(checking, "2026-12-03", 50_000, "CAFE PAYMENT");
    shop.insert(
        "UPDATE bank_transactions SET customer_id = ?2 WHERE id = ?1",
        rusqlite::params![receipt, customer],
    );
    for (date, amount, category) in [
        ("2026-12-04", -30_000, "inventory"),
        ("2026-12-05", -500, "fees"),
        ("2026-12-06", -100_000, "rent"),
        ("2026-12-09", -8_000, "transfer"),
    ] {
        let t = shop.txn(checking, date, amount, "ROW");
        shop.categorise(t, category);
    }
    shop.txn(checking, "2026-12-07", 5_000, "COUNTER DEPOSIT");
    shop.txn(checking, "2026-12-08", -2_000, "ATM");

    let sale = |ext: &str, date: &str, total: i64, tender: &str| {
        let source = shop.source();
        shop.insert(
            "INSERT INTO sales (business_id, processor_id, external_id, sold_at, sold_date,
                 gross_minor, total_minor, currency, tender, source_row_id)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?5, 'USD', ?6, ?7)",
            rusqlite::params![shop.id, square, ext, date, total, tender, source],
        );
    };
    sale("s1", "2026-12-01", 100_000, "card");
    sale("s2", "2026-12-01", 9_999, "cash");
    sale("s0", "2026-11-02", 60_000, "card");
    shop.invoice(customer, "I1", "2026-12-10", "2026-12-30", 80_000, "open");
    let source = shop.source();
    shop.insert(
        "INSERT INTO processor_fees (business_id, processor_id, fee_kind, original_name,
             amount_minor, currency, charged_on, source_row_id)
         VALUES (?1, ?2, 'transaction', 'Fee', 3000, 'USD', '2026-12-02', ?3)",
        rusqlite::params![shop.id, square, source],
    );
    let source = shop.source();
    shop.insert(
        "INSERT INTO refunds (business_id, processor_id, external_id, refunded_at, refunded_date,
             amount_minor, currency, source_row_id)
         VALUES (?1, ?2, 'r1', '2026-12-03', '2026-12-03', 1000, 'USD', ?3)",
        rusqlite::params![shop.id, square, source],
    );

    let got = shop.call("cash_bridge", json!({}));
    let b = &got["data"];
    assert_eq!(money(&b["start_cash"]), 987_500);
    assert_eq!(money(&b["end_cash"]), 1_000_000);
    assert_eq!(money(&b["sales"]), 180_000);
    assert_eq!(money(&b["previous_sales"]), 60_000);
    let steps: Vec<(&str, i64)> = b["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["key"].as_str().unwrap(), money(&s["amount"])))
        .collect();
    assert_eq!(
        steps,
        [
            ("sales", 180_000),
            ("receivables", -30_000),
            ("payout_timing", 1_000),
            ("refunds", -1_000),
            ("fees", -3_500),
            ("inventory", -30_000),
            ("bills", -100_000),
            ("other", 3_000),
            ("transfers", -8_000),
            ("remainder", 1_000),
        ]
    );
    assert_eq!(987_500 + steps.iter().map(|s| s.1).sum::<i64>(), 1_000_000);
    for step in b["steps"].as_array().unwrap() {
        shop.check_drill(&step["drill"], money(&step["amount"]));
    }
    assert!(b["period"]["label"].as_str().unwrap().ends_with("to date"));
}
