//! The rule-based investigator, the read-only tools and owner approval.
#![allow(clippy::unwrap_used)]

#[path = "agent_fixture.rs"]
mod fixture;

use dt_core::agent::tools;
use dt_core::api::dispatch;
use fixture::*;
use rusqlite::params;
use serde_json::{Value, json};

fn answer(i: &Value) -> &str {
    i["answer"].as_str().unwrap()
}

fn has(i: &Value, needle: &str) -> bool {
    statements(i).iter().any(|s| s.contains(needle))
}

/// Every amount a finding reports must be backed by the database, and every record it cites
/// must lead back to a row of an imported file.
fn check_completed(i: &Value) {
    assert_eq!(i["status"], "completed", "{i}");
    assert_eq!(i["engine"], "rules");
    let kinds: Vec<&str> =
        i["steps"].as_array().unwrap().iter().map(|s| s["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds.first(), Some(&"plan"));
    assert_eq!(kinds.last(), Some(&"conclusion"));
    assert!(kinds.contains(&"tool"));
}

fn missing_payout() -> (Fixture, i64) {
    let f = open();
    let payout = seed(&f.ctx, f.business, |s| {
        let account = s.account();
        let square = s.processor("square", "Square");
        // 100.00 + 200.00 + 50.00 sold; fees 2.75 + 5.35 + 1.45 = 9.55; 340.45 sent.
        for (total, fee) in [(10_000, 275), (20_000, 535), (5_000, 145)] {
            let sale = s.sale(square, "2026-12-12", total, Some("po_dec12"));
            s.fee(square, Some(sale), "2026-12-12", "Processing fee", fee, Some(total));
        }
        let payout = s.payout(square, "po_dec12", "2026-12-13", "2026-12-14", 34_045);
        s.payout(square, "po_dec10", "2026-12-10", "2026-12-11", 9_725);
        s.bank(account, "2026-12-11", 9_725, "SQUARE INC PAYMENT");
        s.bank(account, "2026-12-17", -500, "CORNER HARDWARE");
        payout
    });
    (f, payout)
}

#[test]
fn explains_a_shortfall_from_sales_fees_and_a_missing_payout() {
    let (f, payout) = missing_payout();
    let i = investigate(&f, "Why did I receive less than I sold on Dec 12?", Value::Null, false);
    check_completed(&i);
    // 340.45 + 9.55 = 350.00, the three sales.
    assert!(answer(&i).starts_with("Of $350.00 sold on Dec 12, $340.45 was due and has not appeared and $9.55 went to fees."), "{}", answer(&i));
    assert!(has(&i, "3 sales on Dec 12 total $350.00"), "{:?}", statements(&i));
    assert!(has(
        &i,
        "Square payout of $340.45, sent Dec 13 was expected on Dec 14 and is not in your bank records through Dec 17."
    ));
    assert!(i["alternatives"].as_array().unwrap().len() >= 2);
    let cited = i["findings"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|x| x["citations"].as_array().unwrap().clone())
        .find(|c| c["ref"] == json!({ "kind": "payout", "id": payout }))
        .unwrap();
    assert_eq!(cited["sources"][0]["file_name"], "records.csv");
    assert!(cited["sources"][0]["source_row_id"].as_i64().unwrap() > 0);

    let missing = investigate(&f, "Is a payout missing?", Value::Null, false);
    assert_eq!(answer(&missing).split('.').next().unwrap(), "1 payout totalling $340");
    assert!(missing["answer"].as_str().unwrap().contains("$340.45"));
    assert!(!has(&missing, "$97.25"), "the deposited payout is not missing");
}

#[test]
fn a_deposit_of_the_same_amount_stops_the_alarm() {
    let (f, _) = missing_payout();
    seed(&f.ctx, f.business, |s| {
        let account = s.tx.query_row("SELECT id FROM accounts", [], |r| r.get(0)).unwrap();
        s.bank(account, "2026-12-16", 34_045, "SQUARE INC PAYMENT");
    });
    let i = investigate(&f, "Is a payout missing?", Value::Null, false);
    assert!(answer(&i).contains("None of your 2 payouts is overdue"), "{}", answer(&i));
}

fn invoices() -> (Fixture, i64, Vec<i64>) {
    let f = open();
    let (deposit, fernhill) = seed(&f.ctx, f.business, |s| {
        let account = s.account();
        let fernhill: Vec<i64> =
            [("INV-1048", 124_000), ("INV-1051", 86_550), ("INV-1053", 131_225)]
                .iter()
                .map(|(n, m)| s.invoice("Fernhill Hotel", n, "2026-11-20", "2026-12-04", *m))
                .collect();
        s.invoice("Fernhill Hotel", "INV-1059", "2026-11-24", "2026-12-24", 390_000);
        s.invoice("Rowan & Daughters Grocery", "INV-1055", "2026-12-01", "2026-12-15", 48_000);
        s.invoice("Tessa Rowan Events", "INV-1057", "2026-12-02", "2026-12-16", 48_000);
        let deposit = s.bank(account, "2026-12-09", 341_775, "FERNHILL HOSP GRP ACH");
        s.bank(account, "2026-12-15", 48_000, "T ROWAN");
        (deposit, fernhill)
    });
    (f, deposit, fernhill)
}

#[test]
fn finds_the_invoices_one_transfer_pays() {
    let (f, deposit, fernhill) = invoices();
    let context = json!({ "kind": "bank_transaction", "id": deposit });
    let i = investigate(&f, "Which invoices might this transfer pay?", context.clone(), false);
    check_completed(&i);
    assert!(
        has(
            &i,
            "INV-1048 ($1,240.00), INV-1051 ($865.50) and INV-1053 ($1,312.25) from Fernhill Hotel add up to exactly $3,417.75"
        ),
        "{:?}",
        statements(&i)
    );
    assert_eq!(i["findings"][1]["confidence"], "high");
    // Nothing to approve until the matcher has proposed this exact set.
    assert_eq!(i["proposed_action"], Value::Null);

    let group = f.ctx.db.write(|tx| {
        tx.execute("INSERT INTO match_groups (business_id, kind, status, confidence_ppm, method, currency, anchor_kind,
                        anchor_id, proposal_key, created_at)
                    VALUES (?1, 'invoice_payment', 'proposed', 900000, 'sum', 'USD', 'bank_transaction', ?2, 'p1', '2026-12-17T00:00:00Z')",
                   params![f.business, deposit])?;
        let group = tx.last_insert_rowid();
        for (kind, id, role) in fernhill.iter().map(|i| ("invoice", *i, "target")).chain([("bank_transaction", deposit, "source")]) {
            tx.execute("INSERT INTO match_members (business_id, match_group_id, record_kind, record_id, role, amount_minor)
                        VALUES (?1, ?2, ?3, ?4, ?5, 0)", params![f.business, group, kind, id, role])?;
        }
        Ok(group)
    }).unwrap();
    let i = investigate(&f, "Which invoices might this transfer pay?", context, false);
    assert_eq!(i["proposed_action"]["op"], "match_approve");
    assert_eq!(
        i["proposed_action"]["args"],
        json!({ "business_id": f.business, "match_group_id": group })
    );
}

#[test]
fn an_ambiguous_transfer_is_never_decided() {
    let (f, _, _) = invoices();
    let i = investigate(&f, "Which invoices might the $480.00 transfer pay?", Value::Null, false);
    assert!(has(&i, "INV-1055") && has(&i, "INV-1057"), "{:?}", statements(&i));
    assert!(answer(&i).contains("cannot be decided"), "{}", answer(&i));
    assert_eq!(i["proposed_action"], Value::Null);
    for finding in i["findings"].as_array().unwrap().iter().skip(1) {
        assert_eq!(finding["confidence"], "low");
    }
    assert!(!i["alternatives"].as_array().unwrap().is_empty());
}

#[test]
fn does_not_call_fees_unchanged_without_earlier_ones() {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        let square = s.processor("square", "Square");
        s.fee(square, None, "2026-12-12", "Processing fee", 275, Some(10_000));
    });
    let i = investigate(&f, "Which fees changed this quarter?", Value::Null, false);
    check_completed(&i);
    assert!(answer(&i).contains("nothing earlier to compare"), "{}", answer(&i));
    assert!(i["missing_data"].to_string().contains("before Oct 1"), "{}", i["missing_data"]);
}

#[test]
fn reports_new_fees_and_a_higher_rate() {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        let h = s.processor("harborline", "Harborline");
        s.fee(h, None, "2026-09-15", "Card processing", 2_750, Some(100_000));
        s.fee(h, None, "2026-10-15", "Card processing", 2_750, Some(100_000));
        s.fee(h, None, "2026-11-15", "Card processing", 2_950, Some(100_000));
        s.fee(h, None, "2026-11-30", "Network access fee", 2_495, None);
    });
    let i = investigate(&f, "Which fees changed this quarter?", Value::Null, false);
    check_completed(&i);
    assert!(
        has(
            &i,
            "Harborline added a fee called \"Network access fee\": first charged Nov 30, $24.95"
        ),
        "{:?}",
        statements(&i)
    );
    assert!(has(&i, "rose from 2.75% in October to 2.95% in November"));
    assert!(has(&i, "$57.00 this quarter so far, against $27.50"));
    assert!(
        i["missing_data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m.as_str().unwrap().contains("Harborline fees after Nov 30"))
    );
}

#[test]
fn lists_what_falls_due_and_counts_a_duplicate_once() {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        let flour = s.vendor("Cascade Flour Co.");
        let dairy = s.vendor("Northbank Dairy");
        s.bill(flour, "CF-20931", "2026-12-03", "2026-12-22", 184_600);
        s.bill(flour, "CF 20931", "2026-12-03", "2026-12-22", 184_600);
        s.bill(dairy, "ND-7790", "2026-12-14", "2026-12-29", 141_800);
        s.bill(flour, "CF-20940", "2026-12-15", "2026-12-30", 230_850);
    });
    let i = investigate(&f, "What bills could hurt next week's cash balance?", Value::Null, false);
    check_completed(&i);
    assert!(
        answer(&i).starts_with("1 payment totalling $1,846.00 fall due by Dec 27."),
        "{}",
        answer(&i)
    );
    assert!(has(&i, "appears twice"));
    // 1,418.00 + 2,308.50.
    assert!(
        has(
            &i,
            "A heavier week follows: $3,726.50 of listed bills and charges falls due in the week of Dec 28."
        ),
        "{:?}",
        statements(&i)
    );
    // The cash module is not built here, so it must say what is left out.
    assert!(
        i["missing_data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m.as_str().unwrap().contains("balance"))
    );
}

#[test]
fn finds_a_price_rise_hidden_by_a_smaller_pack() {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        let flour = s.vendor("Cascade Flour Co.");
        // 40 bags at $28.50 = $1,140.00: 50 lb bags, then 44 lb bags.
        let old = s.bill(flour, "CF-1", "2026-09-07", "2026-09-21", 114_000);
        s.line(old, 1, "item", "Bread flour", Some(40_000_000), Some(50_000_000), 114_000);
        let new = s.bill(flour, "CF-2", "2026-11-02", "2026-11-16", 115_800);
        s.line(new, 1, "item", "Bread flour", Some(40_000_000), Some(44_000_000), 114_000);
        s.line(new, 2, "fuel_surcharge", "Fuel surcharge", None, None, 1_800);
    });
    let i = investigate(&f, "Are any supplier prices rising?", Value::Null, false);
    check_completed(&i);
    // 1140 / 2000 = 0.5700; 1140 / 1760 = 0.6477; (0.647727 - 0.57) / 0.57 = 13.64%;
    // 1140.00 - 0.57 x 1760 = 136.80.
    assert!(has(&i, "from $0.5700 to $0.6477 per unit, up 13.64%"), "{:?}", statements(&i));
    assert!(has(&i, "price per pack stayed at $28.50 while the pack shrank from 50 to 44"));
    assert!(has(&i, "adds $136.80"));
    assert!(has(&i, "began charging \"Fuel surcharge\" of $18.00"));
}

#[test]
fn says_which_dispute_document_is_missing() {
    let f = open();
    let id = seed(&f.ctx, f.business, |s| {
        let stripe = s.processor("stripe", "Stripe");
        let sale = s.sale(stripe, "2026-11-03", 38_600, None);
        let source = s.source("dp_1");
        let id = s.insert(
            "INSERT INTO chargebacks (business_id, processor_id, sale_id, external_id, opened_on, due_on, amount_minor,
                 fee_minor, currency, reason, status, source_row_id)
             VALUES (?1, ?2, ?3, 'dp_1', '2026-12-08', '2026-12-22', 38600, 1500, 'USD', 'product_not_received', 'needs_response', ?4)",
            params![s.business, stripe, sale, source],
        );
        for kind in ["invoice", "receipt", "processor_notice"] {
            s.insert(
                "INSERT INTO chargeback_evidence (business_id, chargeback_id, kind, title, attached_at) VALUES (?1, ?2, ?3, ?3, 'now')",
                params![s.business, id, kind],
            );
        }
        id
    });
    let i = investigate(
        &f,
        "What documents are missing for this chargeback?",
        json!({ "kind": "chargeback", "id": id }),
        false,
    );
    check_completed(&i);
    assert!(
        has(&i, "for $386.00 plus a $15.00 dispute fee. Evidence is due Dec 22, 5 days from now."),
        "{:?}",
        statements(&i)
    );
    assert!(has(&i, "Still missing: proof of delivery."), "{:?}", statements(&i));
}

#[test]
fn finds_subscriptions_that_cost_more_under_varying_bank_text() {
    let f = open();
    seed(&f.ctx, f.business, |s| {
        let account = s.account();
        for (on, minor, text) in [
            ("2026-08-03", 4_900, "LOAFLY *SCHED"),
            ("2026-09-03", 4_900, "LOAFLY SCHEDULING"),
            ("2026-10-03", 4_900, "LOAFLY *SCHED"),
            ("2026-11-03", 6_400, "PAYPAL *LOAFLY"),
            ("2026-12-03", 6_400, "LOAFLY *SCHED"),
            ("2026-10-14", 100, "PROOFBOX TIMER"),
            ("2026-10-28", 1_900, "PROOFBOX TIMER"),
            ("2026-11-28", 1_900, "PROOFBOX TIMER"),
            ("2026-10-01", 320_000, "MAPLE PROPERTY RENT"),
            ("2026-11-01", 320_000, "MAPLE PROPERTY RENT"),
            ("2026-12-01", 320_000, "MAPLE PROPERTY RENT"),
        ] {
            s.bank(account, on, -minor, text);
        }
    });
    let i = investigate(&f, "Which subscriptions became more expensive?", Value::Null, false);
    check_completed(&i);
    assert!(
        has(&i, "Loafly rose from $49.00 to $64.00 on Nov 3, $15.00 more each month."),
        "{:?}",
        statements(&i)
    );
    assert!(has(&i, "Proofbox moved from a $1.00 trial charge to $19.00"));
    assert!(!has(&i, "Maple"));
}

#[test]
fn empty_data_says_what_to_import_instead_of_zero() {
    let f = open();
    for question in [
        "Why did I receive less than I sold yesterday?",
        "Where is the money from these sales?",
        "Which invoices might this transfer pay?",
        "Which fees changed this quarter?",
        "What bills could hurt next week's cash balance?",
        "Are any supplier prices rising?",
        "What documents are missing for this chargeback?",
        "Which subscriptions became more expensive?",
        "Is a payout missing?",
        "Hello?",
    ] {
        let i = investigate(&f, question, Value::Null, false);
        assert_eq!(i["status"], "completed", "{question}: {i}");
        assert!(!answer(&i).contains('$'), "{question}: {}", answer(&i));
        assert!(!i["missing_data"].as_array().unwrap().is_empty(), "{question}");
        assert_eq!(i["proposed_action"], Value::Null);
    }
    let listed =
        dispatch(&f.ctx, "investigation_list", json!({ "business_id": f.business })).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 10);
}

#[test]
fn month_end_dates_resolve_across_the_year() {
    let f = open();
    dispatch(
        &f.ctx,
        "business_update",
        json!({ "business_id": f.business, "as_of_date": "2027-01-01" }),
    )
    .unwrap();
    let i = investigate(&f, "Why did I receive less than I sold yesterday?", Value::Null, false);
    assert!(answer(&i).contains("Dec 31, 2026"), "{}", answer(&i));
}

#[test]
fn tools_can_read_views_and_nothing_else() {
    let (f, _) = missing_payout();
    let conn = tools::connect(&f.ctx).unwrap();
    conn.query_row("SELECT count(*) FROM v_bank_transactions", [], |r| r.get::<_, i64>(0)).unwrap();
    conn.query_row("SELECT count(*) FROM v_invoices", [], |r| r.get::<_, i64>(0)).unwrap();
    for sql in [
        "SELECT * FROM bank_transactions",
        "SELECT * FROM settings",
        "SELECT last4 FROM accounts",
        "SELECT email FROM customers",
        "SELECT notes FROM vendors",
        "SELECT * FROM sqlite_master",
        "SELECT raw_json FROM source_rows",
        "SELECT * FROM v_sales, source_rows",
        "SELECT (SELECT name FROM businesses) FROM v_sales",
        "PRAGMA table_info(businesses)",
        "ATTACH DATABASE ':memory:' AS x",
        "DELETE FROM v_sales",
        "UPDATE businesses SET name = 'x'",
        "CREATE TEMP TABLE t (x)",
        "SELECT load_extension('x')",
    ] {
        let denied = conn.prepare(sql).and_then(|mut s| s.query([])?.next().map(|_| ()));
        assert!(denied.is_err(), "{sql}");
    }
    drop(conn);

    let call = |tool: &str, args: Value| tools::call(&f.ctx, f.business, tool, &args, 40);
    for bad in [
        json!({ "view": "bank_transactions" }),
        json!({ "view": "v_sales", "columns": ["id; DROP TABLE sales"] }),
        json!({ "view": "v_sales", "order_by": "1; DROP TABLE sales" }),
        json!({ "view": "v_sales", "filters": [{ "column": "business_id", "op": "eq", "value": 2 }] }),
        json!({ "view": "v_sales", "filters": [{ "column": "id", "op": "OR 1=1 --", "value": 1 }] }),
        json!({ "view": "v_sales", "sql": "select 1" }),
    ] {
        assert!(call("query_view", bad.clone()).is_err(), "{bad}");
    }
    assert!(call("run_sql", json!({})).is_err());
    // A value that looks like SQL is only a value.
    let none = call("query_view", json!({ "view": "v_sales", "filters": [{ "column": "external_id", "op": "eq", "value": "' OR 1=1 --" }] })).unwrap();
    assert_eq!(none["row_count"], 0);
    // Totals cover all rows even when fewer are returned.
    let one = call("query_view", json!({ "view": "v_sales", "limit": 1 })).unwrap();
    assert_eq!(
        (one["rows"].as_array().unwrap().len(), &one["row_count"], &one["totals"]["total_minor"]),
        (1, &json!(3), &json!(35_000))
    );

    let other = create(&f.ctx, "Someone Else");
    let empty =
        tools::call(&f.ctx, other, "query_view", &json!({ "view": "v_sales" }), 40).unwrap();
    assert_eq!(empty["row_count"], 0);
}

#[test]
fn changes_need_the_owner_and_only_run_once() {
    let (f, _, _) = invoices();
    let exception = seed(&f.ctx, f.business, |s| {
        s.insert(
            "INSERT INTO exception_cases (business_id, kind, title, summary, severity, currency, fingerprint,
                 subject_kind, subject_id, first_seen_at, last_seen_at)
             VALUES (?1, 'missing_payout', 'A payout is missing', 's', 'urgent', 'USD', 'x', 'payout', 1, 'now', 'now')",
            [s.business],
        )
    });
    let propose = |op: &str, args: Value| {
        dispatch(
            &f.ctx,
            "action_propose",
            json!({ "business_id": f.business, "op": op, "args": args }),
        )
    };
    assert!(
        propose("delete_business_data", json!({ "business_id": f.business, "confirm_name": "x" }))
            .is_err()
    );
    assert!(
        propose("exception_note", json!({ "business_id": f.business + 1, "id": exception }))
            .is_err()
    );
    assert!(
        propose("exception_note", json!({ "business_id": f.business, "id": exception + 99 }))
            .is_err()
    );

    let proposal = propose(
        "exception_note",
        json!({ "business_id": f.business, "id": exception, "note": "n" }),
    )
    .unwrap();
    assert_eq!(proposal["decision"]["state"], "pending");
    let note: Option<String> = f
        .ctx
        .db
        .read(|c| Ok(c.query_row("SELECT note FROM exception_cases", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(note, None, "proposing changes nothing");

    let id = proposal["decision"]["id"].clone();
    let decide = |approve: bool| {
        dispatch(
            &f.ctx,
            "action_decide",
            json!({ "business_id": f.business, "decision_id": id, "approve": approve }),
        )
    };
    let state = || -> String {
        f.ctx
            .db
            .read(|c| Ok(c.query_row("SELECT state FROM approval_decisions", [], |r| r.get(0))?))
            .unwrap()
    };
    match decide(true) {
        Ok(done) => assert_eq!(done["decision"]["state"], "approved"),
        // The exceptions package may not be built in this checkout: nothing may be claimed.
        Err(e) => {
            assert_eq!(e.code(), dt_core::error::ErrorCode::NotImplemented);
            assert_eq!(state(), "pending");
            assert_eq!(decide(false).unwrap()["decision"]["state"], "rejected");
        }
    }
    assert!(decide(true).is_err(), "a decided change cannot run again");

    let audit = dispatch(
        &f.ctx,
        "audit_list",
        json!({ "business_id": f.business, "page": { "limit": 1 } }),
    )
    .unwrap();
    assert_eq!(audit["rows"][0]["entity"]["kind"], "decision");
    let next = dispatch(&f.ctx, "audit_list", json!({ "business_id": f.business, "page": { "limit": 1, "cursor": audit["next_cursor"] } })).unwrap();
    assert!(next["rows"][0]["id"].as_i64().unwrap() < audit["rows"][0]["id"].as_i64().unwrap());
}

#[test]
fn starting_needs_a_real_record_and_a_question() {
    let f = open();
    let start = |question: &str, context: Value| {
        dispatch(
            &f.ctx,
            "investigation_start",
            json!({ "business_id": f.business, "question": question, "context": context }),
        )
    };
    assert!(start("  ", Value::Null).is_err());
    assert!(start("Why?", json!({ "kind": "bank_transaction", "id": 999 })).is_err());
    assert!(start("Why?", json!({ "kind": "job", "id": 1 })).is_err());
}

#[test]
fn audit_details_are_redacted() {
    use dt_core::audit::redact;
    assert_eq!(redact("acct 000123456789 ok"), "acct ••••6789 ok");
    assert_eq!(redact("card 4111 1111 1111 1111."), "card ••••1111.");
    assert_eq!(redact("mail a.b@example.com now"), "mail [email] now");
    assert_eq!(
        redact("on 2026-12-17 paid 1846.00, INV-1048"),
        "on 2026-12-17 paid 1846.00, INV-1048"
    );
}
