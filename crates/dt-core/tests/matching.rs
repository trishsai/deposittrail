//! Money-in matching, decisions, rules and exceptions. Every expected figure is worked out by
//! hand in the comments.

mod matching_support;

use matching_support::{SAVINGS, World, line, line_total};
use serde_json::{Value, json};

fn route(w: &World, kind: &str, id: i64) -> Value {
    w.op("route_get", json!({ "ref": { "kind": kind, "id": id } }))
}

fn confirmed(w: &World) -> Vec<(String, String)> {
    w.groups().into_iter().filter(|g| g.1 == "auto_confirmed").map(|g| (g.2, g.3)).collect()
}

fn proposed(w: &World) -> Vec<(i64, String)> {
    w.groups().into_iter().filter(|g| g.1 == "proposed").map(|g| (g.0, g.3)).collect()
}

fn open_cases(w: &World) -> Vec<(String, i64)> {
    w.op("exceptions_list", json!({}))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let amount = r["cash_impact"]["minor"].as_i64().unwrap_or(0);
            (r["kind"].as_str().unwrap().to_string(), amount)
        })
        .collect()
}

#[test]
fn empty_data_is_not_available_rather_than_zero() {
    let w = World::new();
    w.run();
    assert!(w.groups().is_empty());
    let routes = w.op("routes_list", json!({}));
    assert_eq!(routes["total_count"], 0);
    assert_eq!(routes["rows"], json!([]));
    assert_eq!(w.op("exceptions_list", json!({}))["total_count"], 0);
    let month = dt_core::api::types::Period {
        start: "2026-12-01".into(),
        end: "2026-12-31".into(),
        label: "December 2026".into(),
    };
    w.ctx
        .db
        .read(|c| {
            assert!(dt_core::matching::explained(c, w.id, &month)?.is_none());
            assert!(dt_core::matching::unexplained(c, w.id, None)?.is_none());
            Ok(())
        })
        .unwrap();
    for side in ["bank_deposits", "payouts", "invoices", "payments", "bills"] {
        let page = w.op("unmatched_list", json!({ "side": side }));
        assert_eq!(page["total"]["minor"], 0, "{side}");
    }
}

/// Two sales, one refund of an earlier sale, fees of 2.6% + 15c.
///
/// Sale A: goods 100.00, tax 8.75, tip 5.00 = 113.75; fee 2.96 + 0.15 = 3.11.
/// Sale B: goods 48.60 = 48.60; fee 1.26 + 0.15 = 1.41.
/// Refund of 48.60 from 12 November. Payout = 113.75 + 48.60 - 4.52 - 48.60 = 109.23.
fn square_day(w: &World) -> (i64, i64) {
    let square = w.processor("square", "Square");
    let old = w.sale(square, "old", "2026-11-12", (4_860, 0, 0));
    let a = w.sale(square, "a", "2026-12-10", (10_000, 875, 500));
    let b = w.sale(square, "b", "2026-12-10", (4_860, 0, 0));
    w.entry(square, "ca", "charge", "2026-12-10", 11_375, 311, Some(a), Some("po1"));
    w.entry(square, "cb", "charge", "2026-12-10", 4_860, 141, Some(b), Some("po1"));
    w.entry(square, "rf", "refund", "2026-12-10", -4_860, 0, Some(old), Some("po1"));
    let payout = w.payout(square, "po1", "2026-12-10", "2026-12-11", 10_923);
    let deposit = w.txn("2026-12-11", 10_923, "SQUARE INC 261211P2");
    (payout, deposit)
}

#[test]
fn exact_payout_is_confirmed_and_its_lines_add_to_the_deposit() {
    let w = World::new();
    let (payout, deposit) = square_day(&w);
    w.run();
    assert_eq!(
        confirmed(&w),
        vec![(
            "payout_on_expected_date".to_string(),
            format!("bank_transaction:{deposit} payout:{payout}")
        )]
    );
    let r = route(&w, "payout", payout);
    assert_eq!(r["status"], "auto_confirmed");
    assert_eq!(r["bank_amount"]["minor"], 10_923);
    assert_eq!(line(&r, "sales"), 14_860);
    assert_eq!(line(&r, "tax"), 875);
    assert_eq!(line(&r, "tips"), 500);
    assert_eq!(line(&r, "fee"), -452);
    assert_eq!(line(&r, "refund"), -4_860);
    assert_eq!(line(&r, "unexplained"), 0);
    assert_eq!(line_total(&r), 10_923);
    assert_eq!(r["explained"]["minor"], 10_923);
    assert_eq!(r["unexplained"]["minor"], 0);
    assert_eq!(r["route"]["state"], "matched");
    let stages: Vec<&str> = r["route"]["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["stage"].as_str().unwrap())
        .collect();
    assert_eq!(stages, ["sale", "processor", "payout", "bank"]);
    assert_eq!(r["route"]["stages"][0]["amount"]["minor"], 16_235);
    assert!(
        r["lines"].as_array().unwrap().iter().all(|l| !l["sources"].as_array().unwrap().is_empty())
    );
    // The refund is named for the day of the sale it reverses.
    assert!(r["lines"].to_string().contains("2026-11-12"));
    // The same trail opens from the deposit, a sale and the match itself.
    assert_eq!(line_total(&route(&w, "bank_transaction", deposit)), 10_923);
    let sale = w.number("SELECT id FROM sales WHERE external_id = 'a'");
    assert_eq!(route(&w, "sale", sale)["bank_amount"]["minor"], 10_923);
    let group = w.number("SELECT id FROM match_groups");
    assert_eq!(line_total(&route(&w, "match_group", group)), 10_923);

    let drill = w.op("rows_query", json!({ "query": { "set": "payout", "payout_id": payout } }));
    assert_eq!(drill["total"]["minor"], 10_923);
    assert_eq!(drill["total_count"], 3);

    let list = w.op("routes_list", json!({}));
    assert_eq!(list["total_count"], 1);
    assert_eq!(list["rows"][0]["route"]["state"], "matched");
    assert!(open_cases(&w).is_empty());
}

#[test]
fn running_again_writes_nothing() {
    let w = World::new();
    square_day(&w);
    let shop = w.customer("Corner Cafe");
    w.invoice(shop, "INV-1", "2026-12-01", "2026-12-15", 5_000);
    w.txn("2026-12-12", 5_000, "CORNER CAFE ACH");
    w.txn("2026-12-14", 777, "UNKNOWN");
    w.run();
    let before = w.state();
    let changed = w.ctx.db.write(|tx| dt_core::matching::run(tx, w.id)).unwrap();
    assert_eq!(changed, 0);
    w.run();
    assert_eq!(w.state(), before);
}

#[test]
fn late_payouts_are_delayed_then_missing_by_business_days() {
    let w = World::new();
    let square = w.processor("square", "Square");
    let stripe = w.processor("stripe", "Stripe");
    // Expected Monday the 14th; three business days (15, 16, 17) have passed.
    w.payout(square, "gone", "2026-12-13", "2026-12-14", 210_000);
    // Expected Wednesday the 16th; one business day has passed.
    w.payout(stripe, "slow", "2026-12-14", "2026-12-16", 5_000);
    // Expected tomorrow.
    w.payout(stripe, "due", "2026-12-16", "2026-12-18", 6_000);
    w.txn("2026-12-01", -100, "BANK FEE");
    w.txn("2026-12-17", -100, "BANK FEE");
    w.balance("2026-12-17", 1_000_000);
    w.run();
    let cases = w.op("exceptions_list", json!({}));
    let rows = cases["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["kind"], "missing_deposit");
    // Urgent 3000 + timing 500 (overdue) + size 400 * 210000 / 1000000 = 84.
    assert_eq!(rows[0]["severity"], "urgent");
    assert_eq!(rows[0]["score"], 3_584);
    assert_eq!(rows[1]["kind"], "delayed_payout");
    // Urgent 3000 + 500 + 400 * 5000 / 1000000 = 2.
    assert_eq!(rows[1]["score"], 3_502);
    let detail = w.op("exception_get", json!({ "id": rows[0]["id"] }));
    assert!(detail["score_detail"].as_str().unwrap().contains("3584"));
    assert!(!detail["evidence"][0]["sources"].as_array().unwrap().is_empty());

    let routes = w.op("routes_list", json!({ "state": "missing" }));
    assert_eq!(routes["total_count"], 1);
    assert_eq!(routes["rows"][0]["route"]["amount"]["minor"], 210_000);
    assert_eq!(routes["rows"][0]["route"]["state"], "missing");
    let missing = routes["rows"][0]["route"]["ref"]["id"].as_i64().unwrap();
    let r = route(&w, "payout", missing);
    assert_eq!(r["bank_amount"], Value::Null);
    assert_eq!(line_total(&r), 210_000);
    assert_eq!(r["missing_links"].as_array().unwrap().last().unwrap()["stage"], "bank");

    // The money lands on the 16th, two business days late, and the case clears.
    let deposit = w.txn("2026-12-16", 210_000, "SQUARE INC");
    w.run();
    assert!(confirmed(&w).iter().any(|c| c.0 == "payout_in_window"));
    assert_eq!(route(&w, "bank_transaction", deposit)["bank_amount"]["minor"], 210_000);
    assert_eq!(open_cases(&w), vec![("delayed_payout".to_string(), 5_000)]);
}

#[test]
fn a_deposit_posted_twice_is_flagged_not_matched_twice() {
    let w = World::new();
    let square = w.processor("square", "Square");
    let payout = w.payout(square, "po", "2026-11-05", "2026-11-06", 43_210);
    let first = w.txn("2026-11-06", 43_210, "SQUARE INC 1105");
    let second = w.txn("2026-11-09", 43_210, "SQUARE INC 1105");
    w.run();
    assert_eq!(
        confirmed(&w),
        vec![(
            "payout_on_expected_date".to_string(),
            format!("bank_transaction:{first} payout:{payout}")
        )]
    );
    assert!(proposed(&w).is_empty());
    assert_eq!(open_cases(&w), vec![("duplicate_deposit".to_string(), 43_210)]);
    let case = w.op("exceptions_list", json!({}))["rows"][0]["id"].clone();
    let detail = w.op("exception_get", json!({ "id": case }));
    assert_eq!(detail["subject"], json!({ "kind": "bank_transaction", "id": second }));
}

#[test]
fn two_payouts_in_one_deposit_and_one_payout_in_two() {
    let w = World::new();
    let square = w.processor("square", "Square");
    let a = w.payout(square, "sat", "2026-12-05", "2026-12-07", 1_000);
    let b = w.payout(square, "sun", "2026-12-06", "2026-12-07", 2_345);
    let both = w.txn("2026-12-07", 3_345, "SQUARE INC");
    let c = w.payout(square, "big", "2026-12-08", "2026-12-09", 9_000);
    let x = w.txn("2026-12-09", 4_000, "SQUARE INC");
    let y = w.txn("2026-12-09", 5_000, "SQUARE INC PART");
    w.run();
    assert_eq!(
        confirmed(&w),
        vec![(
            "payouts_same_day".to_string(),
            format!("bank_transaction:{both} payout:{a} payout:{b}")
        )]
    );
    assert_eq!(line_total(&route(&w, "bank_transaction", both)), 3_345);
    // One payout split by the bank is only ever suggested.
    assert_eq!(
        proposed(&w).into_iter().map(|p| p.1).collect::<Vec<_>>(),
        vec![format!("bank_transaction:{x} bank_transaction:{y} payout:{c}")]
    );
    w.op("match_approve", json!({ "match_group_id": proposed(&w)[0].0 }));
    let r = route(&w, "payout", c);
    assert_eq!(r["bank_amount"]["minor"], 9_000);
    assert_eq!(line_total(&r), 9_000);
}

#[test]
fn two_equal_combinations_are_not_confirmed() {
    let w = World::new();
    let square = w.processor("square", "Square");
    for (n, amount) in [100, 200, 150, 150].into_iter().enumerate() {
        w.payout(square, &format!("p{n}"), "2026-12-06", "2026-12-07", amount);
    }
    w.txn("2026-12-07", 300, "SQUARE INC");
    w.run();
    assert!(confirmed(&w).is_empty());
    assert_eq!(proposed(&w).len(), 2);
}

#[test]
fn batches_from_a_processor_without_payouts_match_a_days_net() {
    let w = World::new();
    let harbor = w.processor("harborline", "Harborline Merchant Services");
    // 50.00 less 1.48 and 30.00 less 0.93 = 77.59.
    let a = w.entry(harbor, "h1", "charge", "2026-12-08", 5_000, 148, None, None);
    let b = w.entry(harbor, "h2", "charge", "2026-12-08", 3_000, 93, None, None);
    let deposit = w.txn("2026-12-10", 7_759, "HARBORLINE SETTLEMENT");
    w.run();
    assert_eq!(
        confirmed(&w),
        vec![(
            "daily_batch".to_string(),
            format!("balance_entry:{a} balance_entry:{b} bank_transaction:{deposit}")
        )]
    );
    let r = route(&w, "bank_transaction", deposit);
    assert_eq!(line(&r, "sales"), 8_000);
    assert_eq!(line(&r, "fee"), -241);
    assert_eq!(line_total(&r), 7_759);
}

#[test]
fn transfers_between_own_accounts_are_recognised_and_not_counted() {
    let w = World::new();
    let out = w.txn("2026-12-09", -50_000, "ONLINE TRANSFER TO SAVINGS 9082");
    let inn = w.txn_on(SAVINGS, "2026-12-10", 50_000, "ONLINE TRANSFER FROM CHECKING");
    let loose = w.txn("2026-12-11", 2_000, "MYSTERY CREDIT");
    w.run();
    assert_eq!(
        confirmed(&w),
        vec![(
            "own_account_transfer".to_string(),
            format!("bank_transaction:{out} bank_transaction:{inn}")
        )]
    );
    let month = json!({ "set": "unexplained", "period": { "kind": "month" } });
    let rows = w.op("rows_query", json!({ "query": month }));
    assert_eq!(rows["total"]["minor"], 2_000);
    assert_eq!(rows["rows"][0]["ref"]["id"], loose);
}

/// S05: one transfer pays three invoices; the bank shortens the customer's name.
fn fernhill(w: &World) -> (i64, [i64; 3], i64) {
    let hotel = w.customer("Fernhill Hotel");
    let a = w.invoice(hotel, "INV-1048", "2026-11-10", "2026-12-10", 124_000);
    let b = w.invoice(hotel, "INV-1051", "2026-11-17", "2026-12-17", 86_550);
    let c = w.invoice(hotel, "INV-1053", "2026-11-24", "2026-12-24", 131_225);
    w.invoice(hotel, "INV-1059", "2026-12-01", "2026-12-24", 390_000);
    let deposit = w.txn("2026-12-09", 341_775, "FERNHILL HOSP GRP ACH");
    (hotel, [a, b, c], deposit)
}

#[test]
fn several_invoices_are_suggested_then_learned_from_the_approval() {
    let w = World::new();
    let (hotel, [a, b, c], deposit) = fernhill(&w);
    w.run();
    assert!(confirmed(&w).is_empty());
    let list = proposed(&w);
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].1,
        format!("bank_transaction:{deposit} invoice:{a} invoice:{b} invoice:{c}")
    );
    let r = route(&w, "bank_transaction", deposit);
    assert_eq!(r["status"], "proposed");
    assert_eq!(line(&r, "invoice"), 341_775);
    assert_eq!(line_total(&r), 341_775);
    assert!(r["reasons"].to_string().contains("part of the name"));
    assert_eq!(w.number("SELECT count(*) FROM invoice_allocations"), 0);

    let before = w.state();
    // Both previews say what would be remembered, and save nothing.
    let same_payer = w.txn("2026-12-01", 1_234, "FERNHILL HOSP GRP ACH");
    let held = w.state();
    let by_hand: Vec<Value> = [a, b, c]
        .iter()
        .map(|id| json!({ "ref": { "kind": "invoice", "id": id }, "role": "source" }))
        .collect();
    for args in [
        json!({ "match_group_id": list[0].0 }),
        json!({ "anchor": { "kind": "bank_transaction", "id": deposit }, "members": by_hand }),
    ] {
        let preview = w.op("match_preview", args);
        assert_eq!(preview["difference"]["minor"], 0, "{preview}");
        assert!(preview["rule"]["name"].as_str().unwrap().contains("fernhill hosp grp"));
        assert_eq!(preview["rule"]["affected_count"], 1);
        assert_eq!(preview["rule"]["affected"][0]["ref"]["id"], same_payer);
        assert_eq!(w.state(), held);
        assert!(w.op("match_rules_list", json!({})).as_array().unwrap().is_empty());
    }
    w.ctx
        .db
        .write(|tx| Ok(tx.execute("DELETE FROM bank_transactions WHERE id = ?1", [same_payer])?))
        .unwrap();
    assert_eq!(w.state(), before);
    let result = w.op("match_approve", json!({ "match_group_id": list[0].0, "learn": true }));
    assert_eq!(w.number("SELECT SUM(amount_minor) FROM invoice_allocations"), 341_775);
    assert_eq!(w.number("SELECT count(*) FROM customer_invoices WHERE status = 'paid'"), 3);
    assert!(open_cases(&w).is_empty());

    let rules = w.op("match_rules_list", json!({}));
    assert_eq!(rules[0]["kind"], "payer_alias");
    assert_eq!(rules[0]["criteria"]["payer_text"], "fernhill hosp grp");
    assert_eq!(rules[0]["criteria"]["customer_id"], hotel);
    assert_eq!(rules[0]["learned_from"]["id"], result["decision"]["id"]);
    assert_eq!(rules[0]["preview_count"], 0);

    // Undo removes the rule, the allocations and the statuses, byte for byte.
    w.op("decision_undo", json!({ "decision_id": result["decision"]["id"] }));
    assert_eq!(w.state(), before);
    assert!(w.try_op("decision_undo", json!({ "decision_id": result["decision"]["id"] })).is_err());

    w.op("match_approve", json!({ "match_group_id": list[0].0, "learn": true }));
    // The next transfer with that text names the customer by itself.
    let next = w.txn("2026-12-16", 390_000, "FERNHILL HOSP GRP ACH");
    let rule = w.op("match_rules_list", json!({}))[0].clone();
    assert_eq!(rule["preview_count"], 1);
    w.run();
    assert_eq!(confirmed(&w)[0].0, "named_customer_exact_amount");
    assert_eq!(route(&w, "bank_transaction", next)["status"], "auto_confirmed");
    assert_eq!(w.op("match_rules_list", json!({}))[0]["times_applied"], 1);

    // Disabled, the rule no longer confirms anything.
    w.op("match_rules_disable", json!({ "rule_id": rule["id"], "disabled": true }));
    w.run();
    assert!(confirmed(&w).is_empty());
    assert_eq!(route(&w, "bank_transaction", next)["status"], "proposed");
    let renamed = w.op("match_rules_update", json!({ "rule_id": rule["id"], "name": "Hotel" }));
    assert_eq!(renamed["name"], "Hotel");
    assert!(
        w.try_op("match_rules_update", json!({ "rule_id": rule["id"], "criteria": {} })).is_err()
    );
}

/// S13: one transfer fits two invoices from two customers.
fn rowan(w: &World) -> (i64, i64, i64) {
    let grocery = w.customer("Rowan & Daughters Grocery");
    let events = w.customer("Tessa Rowan Events");
    let a = w.invoice(grocery, "INV-1055", "2026-12-01", "2026-12-31", 48_000);
    let b = w.invoice(events, "INV-1057", "2026-12-03", "2027-01-02", 48_000);
    let deposit = w.txn("2026-12-15", 48_000, "T ROWAN");
    (a, b, deposit)
}

#[test]
fn an_ambiguous_transfer_waits_for_the_owner() {
    let w = World::new();
    let (a, b, deposit) = rowan(&w);
    w.run();
    w.run();
    assert!(confirmed(&w).is_empty());
    let list = proposed(&w);
    assert_eq!(list.len(), 2);
    let r = route(&w, "bank_transaction", deposit);
    assert_eq!(r["status"], "proposed");
    assert_eq!(r["alternatives"].as_array().unwrap().len(), 1);
    assert!(r["reasons"].to_string().contains("other way"));
    assert_eq!(open_cases(&w), vec![("unmatched_transfer".to_string(), 48_000)]);

    let before = w.state();
    let pick = |invoice: i64| {
        list.iter().find(|g| g.1.ends_with(&format!("invoice:{invoice}"))).unwrap().0
    };
    let approved = w.op("match_approve", json!({ "match_group_id": pick(a) }));
    assert_eq!(w.text(&format!("SELECT status FROM customer_invoices WHERE id = {a}")), "paid");
    assert_eq!(w.text(&format!("SELECT status FROM customer_invoices WHERE id = {b}")), "open");
    assert!(open_cases(&w).is_empty());
    // The other suggestion is replaced, and cannot be approved as well.
    assert!(w.try_op("match_approve", json!({ "match_group_id": pick(b) })).is_err());
    w.run();
    assert_eq!(w.number("SELECT count(*) FROM match_groups WHERE status = 'approved'"), 1);
    w.op("decision_undo", json!({ "decision_id": approved["decision"]["id"] }));
    assert_eq!(w.state(), before);

    // A rejected pairing is never proposed again, and nothing is then confirmed by itself.
    let rejected = w.op("match_reject", json!({ "match_group_id": pick(b) }));
    assert_eq!(rejected["decision"]["state"], "rejected");
    w.run();
    w.run();
    assert_eq!(proposed(&w).into_iter().map(|g| g.0).collect::<Vec<_>>(), vec![pick(a)]);
    assert!(confirmed(&w).is_empty());
    assert_eq!(
        w.text(&format!("SELECT status FROM match_groups WHERE id = {}", pick(b))),
        "rejected"
    );
    assert_eq!(w.number("SELECT count(*) FROM audit_events WHERE action LIKE 'match.%'"), 3);
}

#[test]
fn a_later_decision_must_be_undone_first() {
    let w = World::new();
    let cafe = w.customer("Alder & Pine Cafe");
    let inv = w.invoice(cafe, "INV-1044", "2026-10-29", "2026-11-28", 118_000);
    let first = w.txn("2026-12-02", 60_000, "ALDER AND PINE CAFE");
    w.run();
    // S06: part payment, 600.00 of 1,180.00.
    assert!(confirmed(&w).is_empty());
    let r = route(&w, "bank_transaction", first);
    assert!(r["lines"][0]["label"].as_str().unwrap().contains("part payment"));
    let one = w.op("match_approve", json!({ "match_group_id": proposed(&w)[0].0 }));
    let status = || w.text("SELECT status FROM customer_invoices");
    assert_eq!(status(), "partial");
    assert_eq!(w.number(&format!("SELECT open_minor FROM v_invoices WHERE id = {inv}")), 58_000);

    w.txn("2026-12-16", 58_000, "ALDER AND PINE CAFE");
    w.run();
    // The remainder is exact and the customer is named in full.
    assert_eq!(confirmed(&w)[0].0, "named_customer_exact_amount");
    assert_eq!(status(), "paid");
    let auto = w.number("SELECT id FROM match_groups WHERE status = 'auto_confirmed'");
    let two = w.op("match_approve", json!({ "match_group_id": auto }));
    let err = w.try_op("decision_undo", json!({ "decision_id": one["decision"]["id"] }));
    assert!(matches!(err, Err(dt_core::ApiError::Conflict(_))), "{err:?}");
    assert_eq!(status(), "paid");
    w.op("decision_undo", json!({ "decision_id": two["decision"]["id"] }));
    w.op("match_reject", json!({ "match_group_id": auto }));
    assert_eq!(status(), "partial");
}

#[test]
fn quoted_invoice_numbers_confirm_and_equal_weekly_invoices_pair_off() {
    let w = World::new();
    let hotel = w.customer("Fernhill Hotel");
    let quoted = w.invoice(hotel, "INV-1001", "2026-11-01", "2026-11-30", 12_345);
    let deposit = w.txn("2026-11-20", 12_345, "ACH CREDIT REF INV-1001");
    let cafe = w.customer("Juniper Cafe");
    let week1 = w.invoice(cafe, "W-0001", "2026-11-02", "2026-11-09", 24_000);
    let week2 = w.invoice(cafe, "W-0002", "2026-11-09", "2026-11-16", 24_000);
    let pay1 = w.txn("2026-11-03", 24_000, "JUNIPER CAFE");
    let pay2 = w.txn("2026-11-10", 24_000, "JUNIPER CAFE");
    w.run();
    let found = confirmed(&w);
    assert!(found.contains(&(
        "invoice_number_and_amount".to_string(),
        format!("bank_transaction:{deposit} invoice:{quoted}")
    )));
    for (txn, invoice) in [(pay1, week1), (pay2, week2)] {
        assert!(found.contains(&(
            "named_customer_exact_amount".to_string(),
            format!("bank_transaction:{txn} invoice:{invoice}")
        )));
    }
}

#[test]
fn bills_are_matched_and_a_second_payment_is_not_confirmed() {
    let w = World::new();
    let dairy = w.vendor("Northbank Dairy");
    let flour = w.vendor("Cascade Flour Co.");
    let once = w.bill(dairy, "ND-7716", "2026-11-10", 64_280);
    let other = w.bill(flour, "CF-20931", "2026-11-25", 184_600);
    let p1 = w.txn("2026-11-24", -64_280, "NORTHBANK DAIRY");
    let p2 = w.txn("2026-12-01", -64_280, "NORTHBANK DAIRY");
    let p3 = w.txn("2026-12-03", -184_600, "CASCADE FLOUR CF-20931");
    w.run();
    // The first payment settles the bill. The second is money to get back, not a second
    // suggestion for the same bill.
    let mut found = confirmed(&w);
    found.sort();
    assert_eq!(
        found,
        vec![
            (
                "bill_number_and_amount".to_string(),
                format!("bank_transaction:{p3} vendor_bill:{other}")
            ),
            (
                "named_vendor_exact_amount".to_string(),
                format!("bank_transaction:{p1} vendor_bill:{once}")
            ),
        ]
    );
    assert!(proposed(&w).is_empty());
    assert!(open_cases(&w).contains(&("duplicate_charge".to_string(), 64_280)), "{p2}");
    assert_eq!(w.text(&format!("SELECT status FROM vendor_bills WHERE id = {other}")), "paid");
    assert_eq!(w.number("SELECT SUM(amount_minor) FROM vendor_bill_payments"), 184_600 + 64_280);
}

#[test]
fn a_deposit_with_a_different_amount_needs_approval_and_stays_visible() {
    let w = World::new();
    let square = w.processor("square", "Square");
    let payout = w.payout(square, "po", "2026-12-09", "2026-12-10", 100_000);
    let deposit = w.txn("2026-12-10", 99_500, "SQUARE INC");
    w.run();
    assert!(confirmed(&w).is_empty());
    let group = proposed(&w)[0].0;
    assert_eq!(open_cases(&w)[0].0, "processor_bank_mismatch");
    // Learning a tolerance needs a reason.
    let unexplained = w.try_op("match_approve", json!({ "match_group_id": group, "learn": true }));
    assert!(unexplained.is_err());
    assert_eq!(w.number("SELECT count(*) FROM approval_decisions"), 0);
    let ok = w.op(
        "match_approve",
        json!({ "match_group_id": group, "learn": true, "note": "bank wire charge" }),
    );
    assert!(ok["learned_rule_id"].is_i64());
    let r = route(&w, "payout", payout);
    assert_eq!(line(&r, "unexplained"), -500);
    assert_eq!(line_total(&r), 99_500);
    assert_eq!(r["explained"]["minor"], 100_000);
    assert_eq!(r["unexplained"]["minor"], -500);
    assert_eq!(r["route"]["state"], "partial");
    assert_eq!(open_cases(&w), vec![("unexplained_difference".to_string(), 500)]);

    // Explained: 995.00 - 5.00 of 995.00. Unexplained: the 5.00 difference.
    let month = json!({ "set": "explained", "period": { "kind": "month" } });
    assert_eq!(w.op("rows_query", json!({ "query": month }))["total"]["minor"], 99_000);
    let gap = json!({ "set": "unexplained" });
    assert_eq!(w.op("rows_query", json!({ "query": gap }))["total"]["minor"], 500);

    // The rule ranks a similar near miss higher but never confirms it.
    w.payout(square, "po2", "2026-12-15", "2026-12-16", 50_000);
    let near = w.txn("2026-12-16", 49_600, "SQUARE INC");
    w.run();
    assert!(confirmed(&w).is_empty());
    let r = route(&w, "bank_transaction", near);
    assert!(r["reasons"].to_string().contains("bank wire charge"));
    assert_eq!(r["status"], "proposed");
    let _ = deposit;
}

#[test]
fn correct_and_split_keep_every_cent_and_undo_exactly() {
    let w = World::new();
    let cafe = w.customer("Marigold Market");
    let a = w.invoice(cafe, "INV-1", "2026-11-01", "2026-11-20", 246_000);
    let b = w.invoice(cafe, "INV-2", "2026-11-02", "2026-11-21", 30_000);
    let deposit = w.txn("2026-12-12", 100_000, "BRANCH DEPOSIT");
    w.run();
    let before = w.state();

    // 1,000.00: 300.00 settles INV-2 and the remaining 700.00 goes toward INV-1.
    let corrected = w.op(
        "match_correct",
        json!({
            "anchor": { "kind": "bank_transaction", "id": deposit },
            "members": [
                { "ref": { "kind": "invoice", "id": b }, "role": "source" },
                { "ref": { "kind": "invoice", "id": a }, "role": "source" },
            ],
        }),
    );
    let paid = |id: i64| w.number(&format!("SELECT paid_minor FROM v_invoices WHERE id = {id}"));
    assert_eq!((paid(a), paid(b)), (70_000, 30_000));
    let r = route(&w, "bank_transaction", deposit);
    assert_eq!(r["status"], "approved");
    assert_eq!(line_total(&r), 100_000);
    let group = corrected["match_group_ids"][0].as_i64().unwrap();

    // Split it: 600.00 toward INV-1, 400.00 of which only 300.00 is INV-2.
    let split = w.op(
        "match_split",
        json!({
            "match_group_id": group,
            "parts": [
                { "members": [{ "ref": { "kind": "invoice", "id": a }, "role": "source",
                                "amount": { "minor": 60_000, "currency": "USD" } }] },
                { "members": [{ "ref": { "kind": "invoice", "id": b }, "role": "source" }] },
            ],
        }),
    );
    assert_eq!(split["match_group_ids"].as_array().unwrap().len(), 2);
    assert_eq!((paid(a), paid(b)), (60_000, 30_000));
    let r = route(&w, "bank_transaction", deposit);
    assert_eq!(line(&r, "invoice"), 90_000);
    assert_eq!(line(&r, "unexplained"), 10_000);
    assert_eq!(line_total(&r), 100_000);
    assert_eq!(
        w.number(
            "SELECT SUM(m.amount_minor) FROM match_members m JOIN match_groups g
             ON g.id = m.match_group_id WHERE g.status = 'approved' AND m.role = 'target'"
        ),
        100_000
    );
    // INV-1 is overdue with 2,460.00 - 600.00 still owed; the split leaves 100.00 unexplained.
    assert_eq!(
        open_cases(&w),
        vec![
            ("overdue_invoice".to_string(), 186_000),
            ("unexplained_difference".to_string(), 10_000),
        ]
    );

    // Too much is refused without changing anything.
    let now = w.state();
    let over = w.try_op(
        "match_correct",
        json!({
            "anchor": { "kind": "bank_transaction", "id": deposit },
            "match_group_id": split["match_group_ids"][0],
            "members": [{ "ref": { "kind": "invoice", "id": a }, "role": "source",
                          "amount": { "minor": 200_000, "currency": "USD" } }],
        }),
    );
    assert!(over.is_err());
    assert_eq!(w.state(), now);

    w.op("decision_undo", json!({ "decision_id": split["decision"]["id"] }));
    w.op("decision_undo", json!({ "decision_id": corrected["decision"]["id"] }));
    assert_eq!(w.state(), before);
}

#[test]
fn refunds_and_disputes_that_do_not_add_up_are_raised() {
    let w = World::new();
    let stripe = w.processor("stripe", "Stripe");
    let sale = w.sale(stripe, "s", "2026-11-03", (38_600, 0, 0));
    w.entry(stripe, "d1", "charge", "2026-11-03", 38_600, 1_149, Some(sale), Some("p1"));
    w.payout(stripe, "p1", "2026-11-04", "2026-11-06", 37_451);
    w.txn("2026-11-06", 37_451, "STRIPE TRANSFER");
    // The dispute and its 15.00 fee come out of a later payout: 100.00 - 386.00 - 15.00 < 0,
    // so add a 500.00 charge: 500.00 - 14.80 - 401.00 = 84.20.
    let big = w.sale(stripe, "t", "2026-12-07", (50_000, 0, 0));
    w.entry(stripe, "d2", "charge", "2026-12-07", 50_000, 1_480, Some(big), Some("p2"));
    w.entry(stripe, "d3", "dispute", "2026-12-08", -38_600, 1_500, Some(sale), Some("p2"));
    let p2 = w.payout(stripe, "p2", "2026-12-08", "2026-12-10", 8_420);
    let d2 = w.txn("2026-12-10", 8_420, "STRIPE TRANSFER");
    w.sql(&format!(
        "INSERT INTO refunds (business_id, sale_id, processor_id, external_id, refunded_at,
             refunded_date, amount_minor, currency, source_row_id)
         VALUES ({id}, {sale}, {stripe}, 're1', '2026-12-01', '2026-12-01', 4860, 'USD', 1);
         INSERT INTO chargebacks (business_id, processor_id, external_id, opened_on,
             amount_minor, fee_minor, currency, status, source_row_id)
         VALUES ({id}, {stripe}, 'dp1', '2026-12-08', 38600, 1500, 'USD', 'needs_response', 1);",
        id = w.id
    ));
    w.run();
    let r = route(&w, "payout", p2);
    assert_eq!(line(&r, "chargeback"), -38_600);
    assert_eq!(line(&r, "fee"), -2_980);
    assert_eq!(line_total(&r), 8_420);
    assert_eq!(r["bank_amount"]["minor"], 8_420);
    assert_eq!(route(&w, "bank_transaction", d2)["status"], "auto_confirmed");
    let mut cases = open_cases(&w);
    cases.sort();
    assert_eq!(
        cases,
        vec![("unaccounted_refund".to_string(), 4_860), ("unusual_chargeback".to_string(), 40_100)]
    );
}

#[test]
fn owner_actions_on_exceptions_survive_regeneration_and_hooks_work() {
    use dt_core::api::types::{ExceptionKind, RecordRef, RefKind};
    use dt_core::exceptions::{Raise, clear_stale, raise};

    let w = World::new();
    let square = w.processor("square", "Square");
    w.payout(square, "gone", "2026-12-08", "2026-12-09", 10_000);
    w.txn("2026-12-01", -1, "X");
    w.txn("2026-12-17", -1, "X");
    w.run();
    let id = w.op("exceptions_list", json!({}))["rows"][0]["id"].clone();
    w.op("exception_note", json!({ "id": id, "note": "called them" }));
    w.op("exception_dismiss", json!({ "id": id }));
    w.run();
    assert!(open_cases(&w).is_empty());
    let dismissed = w.op("exceptions_list", json!({ "status": "dismissed" }));
    assert_eq!(dismissed["rows"][0]["note"], "called them");
    w.op("exception_reopen", json!({ "id": id }));
    assert!(w.try_op("exception_snooze", json!({ "id": id, "until": "2026-12-17" })).is_err());
    w.op("exception_snooze", json!({ "id": id, "until": "2026-12-21" }));
    w.run();
    assert!(open_cases(&w).is_empty());
    // The snooze runs out with the date.
    w.sql("UPDATE businesses SET as_of_date = '2026-12-21'");
    assert_eq!(open_cases(&w).len(), 1);
    w.op("exception_resolve", json!({ "id": id }));
    w.run();
    assert!(open_cases(&w).is_empty());
    assert_eq!(w.number("SELECT count(*) FROM exception_events"), 5);

    // Another package raises its own, and clears it when the condition goes.
    let business = w.id;
    let case = |amount| Raise {
        kind: ExceptionKind::DuplicateBill,
        fingerprint: "payables/duplicate/cf20931".into(),
        title: "Bill entered twice".into(),
        summary: "Check before paying.".into(),
        subject: RecordRef { kind: RefKind::VendorBill, id: 1 },
        cash_impact_minor: Some(amount),
        due_on: Some(jiff::civil::date(2026, 12, 29)),
        category_id: None,
        breaks_buffer: false,
    };
    let first = w.ctx.db.write(|tx| raise(tx, business, case(184_600))).unwrap();
    let again = w.ctx.db.write(|tx| raise(tx, business, case(184_600))).unwrap();
    assert_eq!(first, again);
    w.run();
    let rows = w.op("exceptions_list", json!({}));
    // Eight days out: soon 2000 + timing 500 - 200 = 300, no cash balance imported.
    assert_eq!(rows["rows"][0]["severity"], "soon");
    assert_eq!(rows["rows"][0]["score"], 2_300);
    w.ctx.db.write(|tx| clear_stale(tx, business, "payables/", &Default::default())).unwrap();
    assert!(open_cases(&w).is_empty());
}

#[test]
fn too_many_combinations_is_said_out_loud() {
    let w = World::new();
    let shop = w.customer("Northside Deli");
    for n in 0..30 {
        w.invoice(shop, &format!("N-{n:04}"), "2026-12-01", "2026-12-31", 1_000);
    }
    w.txn("2026-12-10", 3_000, "NORTHSIDE DELI");
    w.run();
    assert!(confirmed(&w).is_empty());
    let cases = w.op("exceptions_list", json!({}));
    assert_eq!(cases["rows"][0]["kind"], "needs_review");
    assert!(cases["rows"][0]["summary"].as_str().unwrap().contains("too many"));
    assert_eq!(cases["total_count"], 1);
}

#[test]
fn figures_follow_month_ends() {
    let w = World::new();
    let hotel = w.customer("Fernhill Hotel");
    w.invoice(hotel, "INV-9", "2026-10-01", "2026-10-31", 10_000);
    w.txn("2026-10-31", 10_000, "FERNHILL HOTEL");
    w.txn("2026-11-01", 30_000, "MYSTERY");
    w.run();
    let explained = |start: &str, end: &str| {
        let period = dt_core::api::types::Period {
            start: start.into(),
            end: end.into(),
            label: String::new(),
        };
        w.ctx
            .db
            .read(|c| {
                Ok(dt_core::matching::explained(c, w.id, &period)?
                    .map(|e| (e.explained_minor, e.total_minor, e.open_count)))
            })
            .unwrap()
    };
    assert_eq!(explained("2026-10-01", "2026-10-31"), Some((10_000, 10_000, 0)));
    assert_eq!(explained("2026-11-01", "2026-11-30"), Some((0, 30_000, 1)));
    assert_eq!(explained("2026-12-01", "2026-12-31"), None);
    let list =
        w.op("routes_list", json!({ "period": { "kind": "month", "anchor": "2026-10-15" } }));
    assert_eq!(list["total_count"], 1);
    let page = w.op("routes_list", json!({ "page": { "limit": 1 } }));
    assert_eq!(page["rows"][0]["route"]["date"], "2026-11-01");
    let next =
        w.op("routes_list", json!({ "page": { "limit": 1, "cursor": page["next_cursor"] } }));
    assert_eq!(next["rows"][0]["route"]["date"], "2026-10-31");
    assert_eq!(next["next_cursor"], Value::Null);
}

#[test]
fn forgetting_records_removes_their_matches_and_restores_statuses() {
    use dt_core::api::types::{RecordRef, RefKind};
    let w = World::new();
    let (_, _, deposit) = fernhill(&w);
    w.run();
    w.op("match_approve", json!({ "match_group_id": proposed(&w)[0].0 }));
    let business = w.id;
    let removed = w
        .ctx
        .db
        .write(|tx| {
            let records = [RecordRef { kind: RefKind::BankTransaction, id: deposit }];
            dt_core::matching::forget_records(tx, business, &records)
        })
        .unwrap();
    assert_eq!(removed, 1);
    assert_eq!(w.number("SELECT count(*) FROM invoice_allocations"), 0);
    assert_eq!(w.number("SELECT count(*) FROM customer_invoices WHERE status = 'open'"), 4);
    assert_eq!(w.number("SELECT count(*) FROM match_status_marks"), 0);
}
