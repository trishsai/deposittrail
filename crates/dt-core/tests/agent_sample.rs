//! Every question of the product brief on the sample business: the right subject, and a figure
//! the matching screen shows too.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;

use dt_core::Ctx;
use dt_core::api::dispatch;
use serde_json::{Value, json};

struct Sample {
    _dir: tempfile::TempDir,
    ctx: Ctx,
    id: i64,
}

impl Sample {
    fn load() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::open(dir.path()).unwrap();
        let job = dispatch(&ctx, "load_sample", json!({})).unwrap()["job_id"].as_i64().unwrap();
        ctx.jobs.wait(job);
        let done = dispatch(&ctx, "job_get", json!({ "job_id": job })).unwrap();
        assert_eq!(done["status"], "succeeded", "{done}");
        let id = dispatch(&ctx, "business_list", json!({})).unwrap()[0]["id"].as_i64().unwrap();
        Self { _dir: dir, ctx, id }
    }

    fn ask(&self, question: &str, context: Value) -> Value {
        let started = dispatch(
            &self.ctx,
            "investigation_start",
            json!({ "business_id": self.id, "question": question, "context": context,
                    "use_model": false }),
        )
        .unwrap();
        self.ctx.jobs.wait(started["job_id"].as_i64().unwrap());
        let i = dispatch(
            &self.ctx,
            "investigation_get",
            json!({ "business_id": self.id, "investigation_id": started["investigation_id"] }),
        )
        .unwrap();
        assert_eq!(i["status"], "completed", "{question}: {i}");
        i
    }

    fn count(&self, table: &str) -> i64 {
        let sql = format!("SELECT count(*) FROM {table}");
        self.ctx.db.read(|c| Ok(c.query_row(&sql, [], |r| r.get(0))?)).unwrap()
    }
}

/// Every amount a screen's data holds.
fn amounts(v: &Value, out: &mut BTreeSet<i64>) {
    match v {
        Value::Object(map) => {
            for (key, value) in map {
                if (key == "minor" || key.ends_with("_minor"))
                    && let Some(n) = value.as_i64()
                {
                    out.insert(n.abs());
                }
                amounts(value, out);
            }
        }
        Value::Array(list) => list.iter().for_each(|v| amounts(v, out)),
        _ => {}
    }
}

/// The `$1,234.56` figures of a text, in cents.
fn figures(text: &str) -> Vec<i64> {
    text.split('$')
        .skip(1)
        .filter_map(|after| {
            let run: String =
                after.chars().take_while(|c| c.is_ascii_digit() || ",.".contains(*c)).collect();
            let digits: String = run.trim_end_matches([',', '.']).replace(',', "");
            let (whole, cents) = digits.split_once('.')?;
            Some(whole.parse::<i64>().ok()? * 100 + cents.parse::<i64>().ok()?)
        })
        .collect()
}

fn everything(i: &Value) -> String {
    let findings: Vec<&str> = i["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["statement"].as_str().unwrap())
        .collect();
    format!("{} {}", i["answer"].as_str().unwrap(), findings.join(" "))
}

#[test]
fn each_question_of_the_brief_is_answered_about_its_own_subject() {
    let s = Sample::load();
    let flour: i64 = s
        .ctx
        .db
        .read(|c| {
            let sql = "SELECT id FROM vendors WHERE name LIKE 'Cascade%'";
            Ok(c.query_row(sql, [], |r| r.get(0))?)
        })
        .unwrap();
    let open_vendor = json!({ "kind": "vendor", "id": flour });

    // (question, record open, words the answer must hold, the screens that show its figures)
    let cases: [(&str, Value, &[&str], &[&str]); 21] = [
        (
            "How much did we spend this month?",
            Value::Null,
            &["from Dec 1 to Dec 17", "Payroll", "Inventory"],
            &["spending_get"],
        ),
        ("How much did we spend on software?", Value::Null, &["on Software"], &["spending_get"]),
        (
            "When will we run out of cash?",
            Value::Null,
            &["in the bank", "in checking", "confirmed money"],
            &["dashboard_get", "cash_outlook"],
        ),
        (
            "Do we have enough flour?",
            Value::Null,
            &["Bread flour", "Whole wheat flour", "used a week"],
            &["reorder_view"],
        ),
        (
            "Can we pay Cascade Flour on Friday?",
            Value::Null,
            &["Cascade Flour", "$4,154.50 on Friday, December 18"],
            &["bills_list"],
        ),
        (
            "Can we pay this vendor on Friday?",
            open_vendor,
            &["Cascade Flour", "$4,154.50 on Friday, December 18"],
            &["bills_list"],
        ),
        (
            "What if our biggest client pays two weeks late?",
            Value::Null,
            &["Fernhill Hotel", "14 days later", "scenario"],
            &["customers_list", "cash_outlook"],
        ),
        (
            "What if inventory costs rise 15%?",
            Value::Null,
            &["Inventory", "15%", "scenario"],
            &["cash_outlook"],
        ),
        (
            "Which invoice should I follow up on first?",
            Value::Null,
            &["Chase INV-", "Marigold Market"],
            &["receivables_overview"],
        ),
        ("Which bills look doubled?", Value::Null, &["doubled", "CF 20931"], &["bill_duplicates"]),
        (
            "Why did sales go up but deposits go down?",
            Value::Null,
            &["sales are", "cash went down"],
            &["cash_bridge"],
        ),
        (
            "Why is cash tight?",
            Value::Null,
            &["sales are", "biggest pulls on cash"],
            &["cash_bridge"],
        ),
        (
            "Why did I receive less than I sold yesterday?",
            Value::Null,
            &["sold"],
            &["routes_list", "dashboard_get"],
        ),
        (
            "Where is the money from these sales?",
            Value::Null,
            &["payout"],
            &["routes_list", "dashboard_get"],
        ),
        (
            "Which invoices might this transfer pay?",
            Value::Null,
            &["INV-"],
            &["receivables_overview", "customers_list", "routes_list"],
        ),
        (
            "Which fees changed this quarter?",
            Value::Null,
            &["Network access fee", "first charged Nov 30"],
            &["fees_new_names"],
        ),
        (
            "What bills could hurt next week’s cash balance?",
            Value::Null,
            &["payments totaling", "only confirmed money"],
            &["cash_outlook", "bills_list"],
        ),
        ("Are any supplier prices rising?", Value::Null, &["price"], &["price_changes"]),
        (
            "What documents are missing for this chargeback?",
            Value::Null,
            &["dispute", "proof of delivery"],
            &["chargebacks_list"],
        ),
        (
            "Which subscriptions became more expensive?",
            Value::Null,
            &["rose from", "Loafly"],
            &["recurring_list"],
        ),
        ("Is any payout missing?", Value::Null, &["payout"], &["routes_list", "exceptions_list"]),
    ];

    let mut wrong = Vec::new();
    for (question, context, words, screens) in cases {
        let i = s.ask(question, context);
        let said = everything(&i);
        for word in words {
            if !said.to_lowercase().contains(&word.to_lowercase()) {
                wrong.push(format!("{question}: no “{word}” in {said}"));
            }
        }
        let mut shown = BTreeSet::new();
        for op in screens {
            let mut args = json!({ "business_id": s.id });
            // The quarter the question names.
            if op.starts_with("fees_") {
                args["period"] = json!({ "kind": "quarter" });
            }
            match dispatch(&s.ctx, op, args) {
                Ok(v) => amounts(&v, &mut shown),
                Err(e) => wrong.push(format!("{question}: {op}: {e}")),
            }
        }
        if !figures(&said).iter().any(|f| shown.contains(f)) {
            wrong.push(format!("{question}: no figure of {screens:?} in {said}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(s.count("forecast_scenarios"), 0);
}
