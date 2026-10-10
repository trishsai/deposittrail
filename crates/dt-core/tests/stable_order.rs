//! Two runs over the same data return the same bytes: the sample is loaded into two separate
//! databases and every read-only op is called on both.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use dt_core::Ctx;
use dt_core::api::dispatch;
use serde_json::{Value, json};

struct Run {
    dir: tempfile::TempDir,
    ctx: Ctx,
    id: i64,
    /// Every call and its answer, in the order made.
    calls: Vec<(String, String)>,
}

/// Times of day differ between two loads; nothing else may.
fn settle(value: &mut Value) {
    match value {
        Value::Object(map) => map.values_mut().for_each(settle),
        Value::Array(list) => list.iter_mut().for_each(settle),
        Value::String(s) => {
            let b = s.as_bytes();
            if b.len() >= 19 && b[4] == b'-' && b[10] == b'T' && b[13] == b':' {
                *s = "(time)".into();
            }
        }
        _ => {}
    }
}

impl Run {
    fn load() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::open(dir.path()).unwrap();
        let job = dispatch(&ctx, "load_sample", json!({})).unwrap()["job_id"].as_i64().unwrap();
        ctx.jobs.wait(job);
        let id = dispatch(&ctx, "business_list", json!({})).unwrap()[0]["id"].as_i64().unwrap();
        Self { dir, ctx, id, calls: Vec::new() }
    }

    fn call(&mut self, op: &str, mut args: Value) -> Value {
        args["business_id"] = json!(self.id);
        let asked = format!("{op} {args}");
        let mut answer = match dispatch(&self.ctx, op, args) {
            Ok(v) => v,
            // A call the test got wrong must not pass as two equal errors.
            Err(e) if e.to_string().starts_with(op) => panic!("{asked}: {e}"),
            Err(e) => json!({ "error": e.to_string() }),
        };
        settle(&mut answer);
        // As it is written inside a JSON string: a Windows path has its backslashes doubled there.
        let dir = json!(self.dir.path().display().to_string()).to_string();
        let text = answer.to_string().replace(dir.trim_matches('"'), "(data)");
        self.calls.push((asked, text));
        answer
    }

    /// Every row of a paged op.
    fn pages(&mut self, op: &str, args: Value) -> Vec<Value> {
        let mut out = Vec::new();
        let mut cursor = Value::Null;
        loop {
            let mut a = args.clone();
            a["page"] = json!({ "cursor": cursor, "limit": 500 });
            let page = self.call(op, a);
            out.extend(page["rows"].as_array().cloned().unwrap_or_default());
            cursor = page["next_cursor"].clone();
            if cursor.is_null() {
                return out;
            }
        }
    }
}

fn items(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn id_of(x: &Value) -> Value {
    let id = if x["id"].is_i64() { &x["id"] } else { &x["ref"]["id"] };
    assert!(id.is_i64(), "{x}");
    id.clone()
}

/// Every record reference and drill anywhere in the answers so far.
fn found(run: &Run) -> (BTreeSet<String>, BTreeSet<String>) {
    fn walk(v: &Value, refs: &mut BTreeSet<String>, drills: &mut BTreeSet<String>) {
        match v {
            Value::Object(map) => {
                if map.len() == 2
                    && map.contains_key("kind")
                    && map.get("id").is_some_and(Value::is_i64)
                {
                    refs.insert(v.to_string());
                }
                if map.get("op").and_then(Value::as_str) == Some("rows_query") {
                    drills.insert(map["args"]["query"].to_string());
                }
                map.values().for_each(|v| walk(v, refs, drills));
            }
            Value::Array(list) => list.iter().for_each(|v| walk(v, refs, drills)),
            _ => {}
        }
    }
    let (mut refs, mut drills) = (BTreeSet::new(), BTreeSet::new());
    for (_, answer) in &run.calls {
        walk(&serde_json::from_str(answer).unwrap(), &mut refs, &mut drills);
    }
    (refs, drills)
}

fn read_everything(run: &mut Run) {
    let none = json!({});
    for op in [
        "app_info",
        "business_list",
        "business_get",
        "settings_get",
        "job_list",
        "sample_tour",
        "template_list",
        "dashboard_get",
        "brief_get",
        "match_rules_list",
        "cash_assumptions_list",
        "cash_scenarios_list",
        "receivables_overview",
        "bill_duplicates",
        "credits_outstanding",
        "price_changes",
        "surcharges",
        "product_impact",
        "reorder_view",
        "recurring_list",
        "chargebacks_list",
        "categories_list",
        "category_rules_list",
        "investigation_list",
        "suggested_questions",
        "fees_offers_list",
    ] {
        run.call(op, none.clone());
    }
    run.pages("audit_list", none.clone());
    for period in ["month", "quarter", "year", "all"] {
        let p = json!({ "period": { "kind": period } });
        for op in [
            "fees_overview",
            "fees_components",
            "fees_new_names",
            "fees_unusual_increases",
            "fees_contract_compare",
            "spending_get",
            "cash_bridge",
        ] {
            run.call(op, p.clone());
        }
        run.pages("fees_line_items", p.clone());
    }
    run.call("fees_history", json!({ "months": 14 }));
    for p in items(&run.call("business_get", none.clone())["processors"]) {
        run.call("fees_contract_get", json!({ "processor_id": id_of(&p) }));
    }
    for days in [14, 30, 90] {
        run.call("cash_outlook", json!({ "horizon_days": days }));
    }
    run.call("cash_calendar", json!({ "start": "2026-12-01", "end": "2027-02-28" }));
    for week in ["2026-12-14", "2026-12-21", "2026-12-28", "2027-01-04"] {
        run.call("cash_week_get", json!({ "week_start": week }));
    }
    run.call("renewals_calendar", json!({ "start": "2026-01-01", "end": "2027-12-31" }));
    for query in ["flour", "inv", "square", "12", "a"] {
        run.call("search", json!({ "query": query, "limit": 50 }));
    }
    for batch in items(&run.call("import_list", none.clone())) {
        let rows = run.call("import_get", json!({ "batch_id": batch["batch_id"] }));
        if let Some(id) = rows["rows"][0]["source"]["source_row_id"].as_i64() {
            run.call("import_row_get", json!({ "source_row_id": id }));
        }
        run.call("pdf_fields", json!({ "file_id": batch["file_id"] }));
    }
    run.pages("transactions_list", none.clone());
    run.pages("routes_list", none.clone());
    for side in ["bank_deposits", "payouts", "invoices", "payments", "bills"] {
        run.pages("unmatched_list", json!({ "side": side }));
    }
    let each = |run: &mut Run, list: Vec<Value>, op: &str, key: &str| {
        for x in list {
            run.call(op, json!({ key: id_of(&x) }));
        }
    };
    let cases = run.pages("exceptions_list", none.clone());
    each(run, cases, "exception_get", "id");
    let customers = run.pages("customers_list", none.clone());
    each(run, customers, "customer_get", "id");
    let bills = run.pages("bills_list", none.clone());
    for (n, bill) in bills.iter().enumerate() {
        if n < 10 {
            run.call("bill_get", json!({ "id": id_of(bill) }));
        }
        run.call("bill_three_way", json!({ "bill_id": id_of(bill) }));
    }
    let series = items(&run.call("recurring_list", none.clone())["rows"]);
    each(run, series, "recurring_get", "id");
    let disputes = items(&run.call("chargebacks_list", none.clone()));
    each(run, disputes, "chargeback_get", "id");
    for c in items(&run.call("categories_list", none.clone())) {
        run.call(
            "category_detail",
            json!({ "category_id": c["id"], "period": { "kind": "year" } }),
        );
    }
    for question in [
        "Why did I receive less than I sold yesterday?",
        "Is any payout missing?",
        "Which fees changed this quarter?",
        "What bills could hurt next week's cash balance?",
        "Are any supplier prices rising?",
        "Which subscriptions became more expensive?",
        "Which invoices might the latest transfer pay?",
        "What documents are missing for this chargeback?",
    ] {
        let started =
            run.call("investigation_start", json!({ "question": question, "use_model": false }));
        run.ctx.jobs.wait(started["job_id"].as_i64().unwrap());
        run.call("investigation_get", json!({ "investigation_id": started["investigation_id"] }));
    }

    // Then everything the answers above point at, and the rows behind every figure.
    let (refs, drills) = found(run);
    // A few of each kind: enough to show an unstable order without taking all day.
    let mut taken: BTreeMap<String, usize> = BTreeMap::new();
    let mut a_few = |kind: &str| {
        let n = taken.entry(kind.to_string()).or_default();
        *n += 1;
        *n <= 8
    };
    for r in refs {
        let r: Value = serde_json::from_str(&r).unwrap();
        if !a_few(r["kind"].as_str().unwrap()) {
            continue;
        }
        match r["kind"].as_str().unwrap() {
            "invoice" => {
                run.call("invoice_get", json!({ "id": r["id"] }));
                run.call("reminder_draft", json!({ "invoice_id": r["id"], "stage": "first" }));
            }
            "bank_transaction" | "payout" => {
                run.call("route_get", json!({ "ref": r }));
            }
            _ => {}
        }
    }
    for query in drills {
        let query: Value = serde_json::from_str(&query).unwrap();
        if a_few(&format!("set {}", query["set"])) {
            run.pages("rows_query", json!({ "query": query }));
        }
    }
}

#[test]
fn every_read_only_op_answers_with_the_same_bytes() {
    let started = std::time::Instant::now();
    let (mut a, mut b) = (Run::load(), Run::load());
    eprintln!("loaded after {:?}", started.elapsed());
    read_everything(&mut a);
    eprintln!("first read after {:?}, {} calls", started.elapsed(), a.calls.len());
    read_everything(&mut b);
    let differing: Vec<String> = a
        .calls
        .iter()
        .zip(&b.calls)
        .filter(|(x, y)| x != y)
        .map(|((asked, x), (other, y))| {
            let at = x.bytes().zip(y.bytes()).take_while(|(p, q)| p == q).count();
            let near = |s: &str| {
                let from = s.len().min(at.saturating_sub(120));
                String::from_utf8_lossy(&s.as_bytes()[from..s.len().min(at + 120)]).into_owned()
            };
            format!("{asked} / {other}\n  {}\n  {}", near(x), near(y))
        })
        .collect();
    let kinds: BTreeSet<&str> =
        differing.iter().map(|d| d.split(' ').next().unwrap_or("")).collect();
    assert!(
        differing.is_empty(),
        "{} of {} answers differ, in {kinds:?}\n{}",
        differing.len(),
        a.calls.len(),
        differing.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
    assert_eq!(a.calls.len(), b.calls.len());
}
