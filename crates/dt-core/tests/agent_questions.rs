//! The plain questions on hand-made records, with every expected figure worked out by hand.
#![allow(clippy::unwrap_used)]

#[path = "agent_fixture.rs"]
mod fixture;

use dt_core::api::dispatch;
use fixture::*;
use rusqlite::params;
use serde_json::{Value, json};

fn ask(f: &Fixture, question: &str) -> Value {
    let i = investigate(f, question, Value::Null, false);
    assert_eq!(i["status"], "completed", "{question}: {i}");
    assert_eq!(i["proposed_action"], Value::Null, "{question}");
    i
}

fn answer(i: &Value) -> &str {
    i["answer"].as_str().unwrap()
}

#[track_caller]
fn starts(i: &Value, prefix: &str) {
    assert!(answer(i).starts_with(prefix), "{}", answer(i));
}

#[track_caller]
fn says(i: &Value, needle: &str) {
    let all = format!("{} {:?}", answer(i), statements(i));
    assert!(all.contains(needle), "{needle}\n{all}");
}

fn count(f: &Fixture, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    f.ctx.db.read(|c| Ok(c.query_row(&sql, [], |r| r.get(0))?)).unwrap()
}

/// Dec 17, 2026 is a Thursday. $5,000.00 in checking. Owed to Cascade Flour: $1,846.00 on
/// Dec 22 (imported twice) and $2,308.50 on Dec 30, both inventory. Owed to Northbank Dairy:
/// $3,000.00 on Dec 29. Coming in: $1,000.00 from Harbor Cafe on Dec 24 and $200.00 from
/// Pier Deli on Dec 28.
///
/// Expected balance with all of it: 5,000.00; 3,154.00 on Dec 22; 4,154.00 on Dec 24;
/// 4,354.00 on Dec 28; 1,354.00 on Dec 29; −954.50 on Dec 30.
fn shop() -> Fixture {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        let account = s.account();
        let source = s.source("balance");
        s.insert(
            "INSERT INTO account_balances (business_id, account_id, as_of_date, balance_minor,
                 currency, source_row_id) VALUES (?1, ?2, '2026-12-17', 500000, 'USD', ?3)",
            params![s.business, account, source],
        );
        s.bank(account, "2026-12-17", -100, "CORNER HARDWARE");
        let flour = s.vendor("Cascade Flour Co.");
        s.bill(flour, "CF-1", "2026-12-01", "2026-12-22", 184_600);
        s.bill(flour, "CF 1", "2026-12-01", "2026-12-22", 184_600);
        s.bill(flour, "CF-2", "2026-12-10", "2026-12-30", 230_850);
        let dairy = s.vendor("Northbank Dairy");
        s.bill(dairy, "ND-7", "2026-12-14", "2026-12-29", 300_000);
        s.tx.execute_batch(
            "UPDATE vendor_bills SET number_norm = replace(replace(number, '-', ''), ' ', '');
             UPDATE vendor_bills SET category_id =
                 (SELECT id FROM categories WHERE key = 'inventory') WHERE number LIKE 'CF%';",
        )
        .unwrap();
        s.invoice("Harbor Cafe", "INV-1", "2026-12-10", "2026-12-24", 100_000);
        s.invoice("Pier Deli", "INV-2", "2026-12-14", "2026-12-28", 20_000);
    });
    f
}

#[test]
fn says_no_for_a_vendor_whose_bill_came_twice() {
    let f = shop();
    let i = ask(&f, "Can we pay Cascade Flour on Friday?");
    // 1,846.00 + 2,308.50 = 4,154.50 on Fri Dec 18. Without those two bills the lowest is
    // 6,200.00 − 3,000.00 = 3,200.00 on Dec 29, so paying leaves 3,200.00 − 4,154.50.
    starts(
        &i,
        "No. Paying $4,154.50 on Friday, December 18 is expected to take the balance to −$954.50 on Tuesday, December 29.",
    );
    says(
        &i,
        "This pays 2 open bills from Cascade Flour Co. together: CF-1 (counted once) and CF-2.",
    );
    says(
        &i,
        "On Dec 18 the expected balance is $5,000.00 without this payment and $845.50 after it.",
    );
    assert_eq!(i["findings"][0]["citations"][0]["sources"][0]["file_name"], "records.csv");
}

#[test]
fn takes_the_due_date_when_no_day_is_named_and_says_so() {
    let f = shop();
    let i = ask(&f, "Can we pay Northbank Dairy?");
    // On Dec 29 without that bill: 4,354.00; CF-2 follows: 2,045.50 − 3,000.00.
    starts(
        &i,
        "No. Paying $3,000.00 on Tuesday, December 29 is expected to take the balance to −$954.50 on Wednesday, December 30.",
    );
    says(&i, "No day was named, so this uses the bill's due date, Dec 29.");
    let number = ask(&f, "can we pay bill ND-7 on monday");
    // Monday is Dec 21, across the weekend.
    starts(&number, "No. Paying $3,000.00 on Monday, December 21");
    says(&number, "This is for Northbank Dairy ND-7.");
}

#[test]
fn a_plain_amount_is_paid_on_top_of_the_bills() {
    let f = shop();
    // The lowest of −954.50 less 500.00.
    let i = ask(&f, "Can we pay $500 on Friday?");
    starts(
        &i,
        "No. Paying $500.00 on Friday, December 18 is expected to take the balance to −$1,454.50",
    );
    says(&i, "on top of the bills already in the forecast");
    // With 20,000.00 in the bank the same payment is fine.
    f.ctx
        .db
        .write(|tx| Ok(tx.execute("UPDATE account_balances SET balance_minor = 2000000", [])?))
        .unwrap();
    starts(
        &ask(&f, "Can we pay $500 on Friday?"),
        "Yes. Paying $500.00 on Friday, December 18 leaves at least",
    );
}

#[test]
fn does_not_guess_an_amount_a_day_or_a_vendor() {
    let f = shop();
    for q in ["Can we pay five hundred dollars on Friday?", "can we pay a couple grand tomorrow"] {
        let i = ask(&f, q);
        starts(&i, "Cannot tell. I could not read the amount.");
        assert!(statements(&i).is_empty(), "{q}");
    }
    starts(
        &ask(&f, "Can we pay Cascade Flour sometime next month?"),
        "Cannot tell. I could not tell which day you mean.",
    );
    let unknown = ask(&f, "Can we pay Acme Supplies on Friday?");
    starts(&unknown, "Cannot tell. I have no vendor or bill called “acme supplies”.");
    says(&unknown, "Vendors with an open bill: Cascade Flour Co. and Northbank Dairy.");
    starts(
        &ask(&f, "Can we pay this vendor on Friday?"),
        "Cannot tell yet. Which vendor or bill do you mean?",
    );
}

#[test]
fn a_late_customer_is_tried_and_nothing_is_saved() {
    let f = shop();
    let i = ask(&f, "What if our biggest client pays two weeks late?");
    // Harbor Cafe owes the most. Without its 1,000.00 before Jan 7 the low is −1,954.50.
    starts(
        &i,
        "Your biggest customer by what they owe now is Harbor Cafe, at $1,000.00. A scenario, not a promise: if Harbor Cafe pays 14 days later, the lowest expected balance in the next 6 weeks goes from −$954.50 on Dec 30 to −$1,954.50 on Dec 30.",
    );
    assert_eq!(count(&f, "forecast_scenarios"), 0);
    let named = ask(&f, "what if Harbor Cafe is 2 weeks late");
    says(&named, "goes from −$954.50 on Dec 30 to −$1,954.50 on Dec 30.");
    says(&ask(&f, "What if our biggest client pays late?"), "I need to know how late");
}

#[test]
fn a_cost_rise_and_a_moved_payment_are_tried() {
    let f = shop();
    // 15% of 1,846.00 is 276.90 and of 2,308.50 is 346.28: 623.18 more by Dec 30.
    let i = ask(&f, "What if inventory costs rise 15%?");
    says(
        &i,
        "if Inventory costs rise 15%, the lowest expected balance in the next 6 weeks goes from −$954.50 on Dec 30 to −$1,577.68 on Dec 30.",
    );
    // Dec 29 + 14 days is Jan 12, and everything else has happened by then.
    let moved = ask(&f, "What if we pay Northbank Dairy two weeks late?");
    says(&moved, "goes from −$954.50 on Dec 30 to −$954.50 on Jan 12, 2027.");
    says(&ask(&f, "What if inventory costs rise fifteen percent?"), "I need to know by how much");
    says(
        &ask(&f, "What if Cascade Flour raises its prices 15%?"),
        "not of Cascade Flour Co. alone",
    );
    assert_eq!(count(&f, "forecast_scenarios"), 0);
}

#[test]
fn chases_the_oldest_first_with_the_reason() {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        s.invoice("Alder Cafe", "INV-4", "2026-11-14", "2026-11-28", 118_000);
        let late = s.invoice("Marigold Market", "INV-3", "2026-11-06", "2026-11-20", 246_000);
        s.insert(
            "INSERT INTO promises_to_pay (business_id, customer_id, invoice_id, promised_on,
                 recorded_at, status)
             SELECT business_id, customer_id, id, '2026-12-11', 'now', 'broken'
             FROM customer_invoices WHERE id = ?1",
            [late],
        );
    });
    let i = ask(&f, "Which invoice should I follow up on first?");
    // Dec 17 less Nov 20 is 27 days; 2,460.00 + 1,180.00 = 3,640.00.
    starts(
        &i,
        "Chase INV-3 from Marigold Market first: $2,460.00, 27 days late and a promise was missed. Customers owe $3,640.00 past due in all.",
    );
    says(&i, "A promise to pay on Dec 11 was missed.");
    assert!(
        statements(&i)[1].starts_with("INV-4 from Alder Cafe: $1,180.00 unpaid, 19 days late.")
    );
    starts(&ask(&f, "does Alder Cafe owe us"), "Chase INV-4 from Alder Cafe first");
}

#[test]
fn lists_doubled_bills_and_unused_credits() {
    let f = shop();
    seed(&f.ctx, f.business, |s| {
        let source = s.source("CM-1");
        s.insert(
            "INSERT INTO vendor_credits (business_id, vendor_id, number, issued_on, amount_minor,
                 currency, source_row_id)
             SELECT ?1, id, 'CM-1', '2026-10-28', 21200, 'USD', ?2 FROM vendors
             WHERE name = 'Cascade Flour Co.'",
            params![s.business, source],
        );
    });
    let i = ask(&f, "Which bills look doubled?");
    starts(
        &i,
        "1 thing looks doubled or paid twice, with $1,846.00 at risk. 1 vendor credit is not used yet.",
    );
    says(&i, "of $1,846.00 is in your records 2 times.");
    says(&i, "Cascade Flour Co. credit CM-1 of Oct 28: $212.00 has not been used.");
}

#[test]
fn walks_the_cash_bridge() {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        let account = s.account();
        let source = s.source("balance");
        s.insert(
            "INSERT INTO account_balances (business_id, account_id, as_of_date, balance_minor,
                 currency, source_row_id) VALUES (?1, ?2, '2026-12-17', 500000, 'USD', ?3)",
            params![s.business, account, source],
        );
        s.bank(account, "2026-11-28", -1, "OPENING");
        s.bank(account, "2026-12-01", -100_000, "MAPLE PROPERTY RENT");
        s.bank(account, "2026-12-03", -40_000, "CASCADE FLOUR");
        s.tx.execute_batch(
            "UPDATE bank_transactions SET category_id =
                 (SELECT id FROM categories WHERE key = 'rent') WHERE amount_minor = -100000;
             UPDATE bank_transactions SET category_id =
                 (SELECT id FROM categories WHERE key = 'inventory') WHERE amount_minor = -40000;",
        )
        .unwrap();
        s.invoice("Harbor Cafe", "INV-9", "2026-12-02", "2026-12-30", 70_000);
    });
    let i = ask(&f, "Why did sales go up but deposits go down?");
    // Out: 1,000.00 rent and 400.00 stock, so the month started at 5,000.00 + 1,400.00.
    // The 700.00 invoiced is not paid yet.
    says(&i, "sales are $700.00 so far, and cash went down $1,400.00.");
    says(&i, "The balance went from $6,400.00 to $5,000.00.");
    says(
        &i,
        "The biggest pulls on cash: bills and regular costs ($1,000.00), customers paying now or later ($700.00) and inventory purchases ($400.00).",
    );
    says(&i, "Customers paying now or later: −$700.00.");
}

/// November: $400.00 to CASCADE FLOUR CO ACH, $60.00 to SHELF SUPPLY. December so far: $500.00
/// and $150.00 to Cascade Flour, $80.00 to SHELF SUPPLY and a $20.00 refund from it, and $45.00
/// without a category. October 30 is the first day recorded.
fn spender() -> Fixture {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        let account = s.account();
        s.bank(account, "2026-10-30", 100_000, "OPENING DEPOSIT");
        for (on, minor, text) in [
            ("2026-11-10", -40_000, "CASCADE FLOUR CO ACH"),
            ("2026-11-20", -6_000, "SHELF SUPPLY"),
            ("2026-12-01", -50_000, "CASCADE FLOUR CO ACH"),
            ("2026-12-10", -15_000, "CASCADE FLOUR CO ACH"),
            ("2026-12-11", -8_000, "SHELF SUPPLY"),
            ("2026-12-12", 2_000, "SHELF SUPPLY"),
            ("2026-12-16", -4_500, "CORNER HARDWARE"),
        ] {
            s.bank(account, on, minor, text);
        }
        s.vendor("Cascade Flour Co.");
        s.tx.execute_batch(
            "UPDATE bank_transactions SET category_id =
                 (SELECT id FROM categories WHERE key = 'inventory') WHERE description_raw LIKE 'CASCADE%';
             UPDATE bank_transactions SET category_id =
                 (SELECT id FROM categories WHERE key = 'equipment') WHERE description_raw LIKE 'SHELF%';",
        )
        .unwrap();
    });
    f
}

#[test]
fn adds_up_what_was_spent() {
    let f = spender();
    // 500 + 150 + 80 − 20 + 45 = 755, against 460 in November.
    let i = ask(&f, "How much did we spend this month?");
    starts(&i, "You spent $755.00 from Dec 1 to Dec 17. The most went on Inventory ($650.00)");
    says(&i, "From Nov 1 to Nov 30 it was $460.00.");
    assert!(i.to_string().contains("$45.00 of it has no category yet."));
    let i = ask(&f, "how much did we spend on flour in november");
    starts(
        &i,
        "You spent $400.00 on Inventory from Nov 1 to Nov 30. That is all inventory, not flour alone.",
    );
    // October is only partly recorded, so it is not set beside November.
    assert!(!answer(&i).contains("Oct"), "{}", answer(&i));
    let i = ask(&f, "what did we pay Cascade Flour this month");
    starts(&i, "You spent $650.00 with Cascade Flour Co. from Dec 1 to Dec 17.");
    says(&i, "CASCADE FLOUR CO ACH: $650.00, 2 payments.");
    let i = ask(&f, "how much have we paid shelf supply this year");
    starts(&i, "You spent $120.00 with “shelf supply” from Oct 30 to Dec 17.");
    assert!(i.to_string().contains("records begin on Oct 30"));
    let i = ask(&f, "how much did we spend on candles");
    starts(&i, "The imported records show nothing spent with “candles” from Dec 1 to Dec 17.");
    starts(
        &ask(&f, "how much did we spend last year"),
        "Cannot tell. The imported records begin on Oct 30, after Dec 31, 2025.",
    );
    // The year starts before the records do.
    let i = ask(&f, "how much did we spend this year");
    starts(&i, "You spent $1,215.00 from Oct 30 to Dec 17.");
    starts(&ask(&f, "what did we spend yesterday"), "I can add up a month, a quarter or a year");
}

#[test]
fn says_how_long_the_cash_lasts() {
    // See `shop`: 5,000.00 now, expected to end at −954.50 on Dec 30.
    let i = ask(&shop(), "When will we run out of cash?");
    starts(
        &i,
        "You have $5,000.00 available now. The balance is expected to go below zero on Dec 30 \
         and reach −$954.50 on Dec 30.",
    );
}

#[test]
fn with_no_records_every_question_says_what_is_missing_and_gives_no_figure() {
    let f = open();
    for q in [
        "Can we pay Cascade Flour on Friday?",
        "What if our biggest client pays two weeks late?",
        "What if inventory costs rise 15%?",
        "Which invoice should I follow up on first?",
        "Which bills look doubled?",
        "Why is cash tight?",
        "How much did we spend this month?",
        "When will we run out of cash?",
        "Do we have enough flour?",
        "Hello?",
    ] {
        let i = ask(&f, q);
        let findings = i["findings"].as_array().unwrap();
        assert!(findings.iter().all(|f| f["amount"].is_null()), "{q}: {findings:?}");
        // The only figure is the one in the example of how to ask.
        assert!(!answer(&i).replace("$500", "").contains('$'), "{q}: {}", answer(&i));
        assert!(!i["missing_data"].as_array().unwrap().is_empty(), "{q}");
    }
    // An amount can be asked about with nothing imported; the engine cannot tell.
    let i = ask(&f, "Can we pay $500 on Friday?");
    starts(&i, "Cannot tell. This cannot be answered until a bank balance is known.");
}

#[test]
fn a_question_that_is_not_understood_shows_the_queue_as_the_queue() {
    let f = shop();
    dispatch(
        &f.ctx,
        "settings_set",
        json!({ "business_id": null, "key": "ai.enabled", "value": false }),
    )
    .unwrap();
    seed(&f.ctx, f.business, |s| {
        s.insert(
            "INSERT INTO exception_cases (business_id, kind, title, summary, severity, currency,
                 cash_impact_minor, fingerprint, subject_kind, subject_id, first_seen_at,
                 last_seen_at)
             VALUES (?1, 'missing_payout', 'A payout is missing', 's', 'urgent', 'USD', 999, 'x',
                 'payout', 1, 'now', 'now')",
            [s.business],
        )
    });
    let i = ask(&f, "What is the weather like?");
    starts(&i, "I did not understand that question.");
    for example in
        ["Can we pay", "What if", "Which invoice", "Why is cash tight?", "payout missing"]
    {
        says(&i, example);
    }
    says(&i, "Waiting for you: A payout is missing.");
    assert_eq!(i["findings"][0]["amount"], Value::Null);
}

#[test]
fn the_new_tools_refuse_to_write_or_to_cross_businesses() {
    let f = shop();
    let other = create(&f.ctx, "Someone Else");
    let call = |business: i64, tool: &str, args: Value| {
        dt_core::agent::tools::call(&f.ctx, business, tool, &args, 40)
    };
    assert!(call(other, "can_we_pay", json!({ "bill_id": 1 })).is_err());
    assert!(call(f.business, "what_if", json!({ "change": "save" })).is_err());
    assert!(
        call(
            f.business,
            "what_if",
            json!({ "change": "sales_change", "rate_ppm": 1, "name": "x" })
        )
        .is_err()
    );
    let tried =
        call(f.business, "what_if", json!({ "change": "sales_change", "rate_ppm": 100_000 }))
            .unwrap();
    assert_eq!(tried["available"], true);
    assert_eq!(count(&f, "forecast_scenarios"), 0);
    assert_eq!(count(&f, "approval_decisions"), 0);
}
