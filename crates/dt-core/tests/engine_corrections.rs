//! Corrections found by using the finished screens, checked on the fictional sample business.
#![allow(clippy::unwrap_used, clippy::expect_used)]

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

    fn call(&self, op: &str, mut args: Value) -> Value {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, op, args).unwrap_or_else(|e| panic!("{op}: {e}"))
    }
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("not a list: {v}"))
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("not text: {v}"))
}

#[test]
fn the_screens_say_only_what_the_records_support() {
    let s = Sample::load();
    price_rises(&s);
    one_call_each(&s);
    preview_reads_like_the_file(&s);
    a_week_adds_its_own_estimates(&s);
    one_count_of_files_and_their_size(&s);
    cash_figures_name_their_accounts(&s);
    every_drill_opens_onto_its_figure(&s);
    credits_and_paid_bills_show_their_amounts(&s);
    the_ledger_view_exports_as_shown(&s);
    files_are_read_for_what_they_are(&s);
    routes_show_only_their_own_stages(&s);
    obligations_are_not_subscriptions(&s);
    unfinished_month_compares_like_with_like(&s);
    investigations_stay_on_the_record(&s);
}

/// S08 is the one planted price rise; nothing else may be reported.
fn price_rises(s: &Sample) {
    let changes = s.call("price_changes", json!({}));
    let names: Vec<&str> = list(&changes).iter().map(|c| text(&c["description"])).collect();
    assert_eq!(names, ["Bread flour"], "{changes:#}");
    let flour = &changes[0];
    assert_eq!(int(&flour["change_ppm"]), 136_363);
    assert_eq!(int(&flour["before"]["pack_micro"]), 50_000_000);
    assert_eq!(int(&flour["after"]["pack_micro"]), 44_000_000);
    assert!(text(&flour["before"]["date"]) < text(&flour["after"]["date"]));
    assert_ne!(flour["first_bill"], flour["latest_bill"]);
    let findings = s.call("exceptions_list", json!({ "kind": "price_increase" }));
    assert_eq!(int(&findings["total_count"]), 1, "{findings:#}");
    let surcharges = s.call("surcharges", json!({}));
    assert!(list(&surcharges).iter().any(|c| text(&c["name"]) == "Fuel surcharge"));
}

/// Records of one kind to open an investigation on.
fn some(s: &Sample, sql: &str) -> Vec<i64> {
    s.ctx
        .db
        .read(|c| {
            let rows =
                c.prepare(sql)?.query_map([s.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            Ok(rows)
        })
        .unwrap()
}

fn investigate(s: &Sample, question: &str, context: &Value) -> Value {
    let started = s.call(
        "investigation_start",
        json!({ "question": question, "context": context, "use_model": false }),
    );
    if let Some(job) = started["job_id"].as_i64() {
        s.ctx.jobs.wait(job);
    }
    s.call("investigation_get", json!({ "investigation_id": started["investigation_id"] }))
}

/// Every record the findings cite, as (kind, id).
fn cited(investigation: &Value) -> Vec<(String, i64)> {
    list(&investigation["findings"])
        .iter()
        .flat_map(|f| list(&f["citations"]))
        .map(|c| (text(&c["ref"]["kind"]).to_string(), int(&c["ref"]["id"])))
        .collect()
}

/// Each suggested question, asked of each kind of record, is answered about that record.
fn investigations_stay_on_the_record(s: &Sample) {
    let kinds = [
        (
            "invoice",
            "SELECT id FROM customer_invoices WHERE business_id = ?1 AND number IN ('INV-1039','INV-1053') ORDER BY number",
        ),
        (
            "customer",
            "SELECT customer_id FROM customer_invoices WHERE business_id = ?1 AND number IN ('INV-1039','INV-1053') ORDER BY number",
        ),
        (
            "bank_transaction",
            "SELECT id FROM v_deposit_status WHERE business_id = ?1 AND (state != 'confirmed' OR id IN (SELECT MIN(id) FROM v_deposit_status GROUP BY state, explained_by)) ORDER BY id LIMIT 8",
        ),
        ("sale", "SELECT MAX(id) FROM sales WHERE business_id = ?1 GROUP BY processor_id"),
        ("payout", "SELECT MAX(id) FROM payouts WHERE business_id = ?1 GROUP BY processor_id"),
        ("processor", "SELECT id FROM processors WHERE business_id = ?1"),
        (
            "processor_fee",
            "SELECT MAX(id) FROM processor_fees WHERE business_id = ?1 GROUP BY processor_id",
        ),
        (
            "vendor_bill",
            "SELECT MAX(id) FROM vendor_bills WHERE business_id = ?1 GROUP BY vendor_id",
        ),
        (
            "vendor",
            "SELECT id FROM vendors WHERE business_id = ?1 AND id IN (SELECT vendor_id FROM vendor_bills)",
        ),
        ("chargeback", "SELECT id FROM chargebacks WHERE business_id = ?1"),
        ("recurring_series", "SELECT id FROM recurring_series WHERE business_id = ?1"),
        ("exception", "SELECT id FROM exception_cases WHERE business_id = ?1 AND status = 'open'"),
    ];
    let mut wrong = Vec::new();
    for (kind, sql) in kinds {
        let ids = some(s, sql);
        assert!(!ids.is_empty(), "no {kind} in the sample");
        for id in ids {
            let context = json!({ "kind": kind, "id": id });
            let questions = s.call("suggested_questions", json!({ "context": context }));
            assert!(!list(&questions).is_empty(), "{kind}");
            for q in list(&questions) {
                let question = text(&q["question"]);
                let i = investigate(s, question, &context);
                assert_eq!(i["status"], "completed", "{i:#}");
                let problem = off_record(s, kind, id, &cited(&i));
                if std::env::var_os("SHOW_ANSWERS").is_some() {
                    eprintln!("{kind} {id} | {question}\n    {}", text(&i["answer"]));
                }
                if let Some(problem) = problem {
                    wrong.push(format!("{kind} {id} | {question} | {problem} | {}", i["answer"]));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Why an answer about this record is about something else, if it is.
fn off_record(s: &Sample, kind: &str, id: i64, cites: &[(String, i64)]) -> Option<String> {
    let has = |k: &str, i: i64| cites.iter().any(|c| c.0 == k && c.1 == i);
    let of = |k: &str| cites.iter().filter(|c| c.0 == k).map(|c| c.1).collect::<Vec<_>>();
    // All cited records of one kind must be among those the query returns for this record.
    let within = |k: &str, sql: &str| {
        let allowed = some(s, &sql.replace("?2", &id.to_string()));
        of(k).into_iter().find(|c| !allowed.contains(c)).map(|c| format!("cites {k} {c}"))
    };
    let must = |k: &str| (!has(k, id)).then(|| format!("does not cite it: {cites:?}"));
    match kind {
        "invoice" | "bank_transaction" | "sale" | "payout" | "chargeback" => must(kind),
        "customer" => within(
            "invoice",
            "SELECT id FROM customer_invoices WHERE business_id = ?1 AND customer_id = ?2",
        ),
        "processor" => within(
            "processor_fee",
            "SELECT id FROM processor_fees WHERE business_id = ?1 AND processor_id = ?2",
        ),
        "processor_fee" => within(
            "processor_fee",
            "SELECT id FROM processor_fees WHERE business_id = ?1 AND processor_id = (SELECT processor_id FROM processor_fees WHERE id = ?2)",
        ),
        "vendor" => within(
            "vendor_bill",
            "SELECT id FROM vendor_bills WHERE business_id = ?1 AND vendor_id = ?2",
        ),
        "vendor_bill" => within(
            "vendor_bill",
            "SELECT id FROM vendor_bills WHERE business_id = ?1 AND vendor_id = (SELECT vendor_id FROM vendor_bills WHERE id = ?2)",
        ),
        "recurring_series" => must(kind),
        _ => {
            let item = s.call("exception_get", json!({ "id": id }));
            let shown: Vec<(String, i64)> = list(&item["evidence"])
                .iter()
                .map(|e| (text(&e["ref"]["kind"]).to_string(), int(&e["ref"]["id"])))
                .collect();
            cites.iter().find(|c| !shown.contains(c)).map(|c| format!("cites {c:?}"))
        }
    }
}

/// December is still running: its $10.00 monthly fee is not yet due, and the transaction
/// fees alone are $3.86 over the contract.
fn unfinished_month_compares_like_with_like(s: &Sample) {
    let processors =
        some(s, "SELECT id FROM processors WHERE business_id = ?1 AND key = 'harborline'");
    let out = s.call(
        "fees_contract_compare",
        json!({ "processor_id": processors[0], "period": { "kind": "month" } }),
    );
    let data = &out["data"];
    assert_eq!(int(&data["difference"]["minor"]), 386, "{out:#}");
    let monthly = list(&data["lines"]).iter().find(|l| l["label"] == "Monthly fee").unwrap();
    assert_eq!(int(&monthly["expected"]["minor"]), 0, "{out:#}");
    assert!(list(&data["uncertainties"]).iter().any(|n| text(n).contains("not counted")));
}

/// Payroll, rent and taxes are owed, not subscribed to, and each charge keeps its name.
fn obligations_are_not_subscriptions(s: &Sample) {
    let all = s.call("recurring_list", json!({}));
    let rows = list(&all["rows"]);
    let kind_of = |name: &str| {
        let row = rows.iter().find(|r| r["name"] == name);
        text(&row.unwrap_or_else(|| panic!("no series {name}: {all:#}"))["kind"]).to_string()
    };
    for name in
        ["Payroll", "Harborview Properties rent", "State Revenue Office", "Dockside Pier Lease"]
    {
        assert_eq!(kind_of(name), "obligation", "{name}");
    }
    assert_eq!(kind_of("Loafly Scheduling"), "subscription");
    for (total, drill) in
        [("monthly_total", "monthly_drill"), ("obligations_total", "obligations_drill")]
    {
        let page = s.call("rows_query", all[drill]["args"].clone());
        assert_eq!(page["total"]["minor"], all[total]["minor"], "{total}: {page:#}");
    }
    // 7,940.00 fortnightly is 17,203.33 a month, on its own more than every subscription.
    assert!(int(&all["monthly_total"]["minor"]) < 500_000, "{all:#}");
    let went_up = s.call("recurring_list", json!({ "increased_only": true }));
    assert!(list(&went_up["rows"]).iter().all(|r| r["kind"] == "subscription"), "{went_up:#}");
    let findings = s.call("exceptions_list", json!({ "kind": "subscription_increase" }));
    for f in list(&findings["rows"]) {
        assert!(!text(&f["title"]).starts_with("Payroll"), "{f}");
    }
}

/// A transfer from a customer has no processor or payout, and a confirmed one says so.
fn routes_show_only_their_own_stages(s: &Sample) {
    let paid = some(
        s,
        "SELECT m.record_id FROM match_members m JOIN match_groups g ON g.id = m.match_group_id
         WHERE g.business_id = ?1 AND g.kind = 'invoice_payment' AND g.status != 'proposed'
           AND g.difference_minor = 0 AND m.record_kind = 'bank_transaction' LIMIT 3",
    );
    assert!(!paid.is_empty(), "the sample has no confirmed invoice payment");
    for id in paid {
        let r = s.call("route_get", json!({ "ref": { "kind": "bank_transaction", "id": id } }));
        let stages: Vec<&str> =
            list(&r["route"]["stages"]).iter().map(|x| text(&x["stage"])).collect();
        assert_eq!(stages, ["sale", "bank"], "{r:#}");
        assert_eq!(list(&r["route"]["links"]).len(), 1);
        assert_eq!(r["route"]["links"][0]["state"], "matched", "{r:#}");
        assert!(list(&r["route"]["stages"]).iter().all(|x| x["state"] == "matched"), "{r:#}");
    }
}

fn inspect(s: &Sample, file: &str) -> Result<Value, String> {
    let path = format!("{}/../../sample-data/{file}", env!("CARGO_MANIFEST_DIR"));
    dispatch(
        &s.ctx,
        "import_inspect",
        json!({ "business_id": s.id, "source": { "kind": "path", "path": path } }),
    )
    .map_err(|e| e.to_string())
}

fn files_are_read_for_what_they_are(s: &Sample) {
    let refused = inspect(s, "malformed/not-a-pdf.pdf").unwrap_err();
    assert!(refused.contains("plain text"), "{refused}");
    let refused = inspect(s, "malformed/broken-quote.csv").unwrap_err();
    assert!(refused.contains("Line 2 "), "{refused}");

    let own = inspect(s, "invoices/INV-1059.pdf").unwrap();
    let first = list(&own["preview_rows"][0]);
    assert_eq!(first[0], "Issued by", "{own:#}");
    assert!(text(&own["reasons"][0]).contains("your own invoice to Fernhill Hotel"), "{own:#}");

    // Every bill of a vendor whose bills are categorised has the category, PDFs included.
    let bare = some(
        s,
        "SELECT id FROM vendor_bills b WHERE business_id = ?1 AND category_id IS NULL
           AND EXISTS (SELECT 1 FROM vendor_bills o
               WHERE o.vendor_id = b.vendor_id AND o.category_id IS NOT NULL)",
    );
    assert!(bare.is_empty(), "{bare:?}");

    for id in some(s, "SELECT id FROM chargebacks WHERE business_id = ?1") {
        let case = s.call("chargeback_get", json!({ "id": id }));
        let mut files: Vec<i64> = list(&case["checklist"])
            .iter()
            .flat_map(|c| list(&c["items"]))
            .filter_map(|i| i["file_id"].as_i64())
            .collect();
        let all = files.len();
        files.sort_unstable();
        files.dedup();
        assert_eq!(files.len(), all, "a document is listed twice: {case:#}");
    }
}

/// The file has the rows of the view, in its order, and they add up to its total.
fn the_ledger_view_exports_as_shown(s: &Sample) {
    let view = json!({ "set": "bank_transactions", "filter": { "date_from": "2026-01-01" } });
    let sort = json!({ "key": "amount", "dir": "asc" });
    let page = s.call("rows_query", json!({ "query": view, "sort": sort }));
    let out = s.call("rows_export", json!({ "query": view, "sort": sort }));
    assert_eq!(out["rows"], page["total_count"], "{out}");
    assert!(int(&page["total_count"]) > 500, "one page would not show paging");
    let csv = std::fs::read_to_string(text(&out["path"])).unwrap();
    let lines: Vec<&str> = csv.lines().skip(1).collect();
    assert_eq!(lines.len() as i64, int(&page["total_count"]));
    let first = &page["rows"][0];
    assert!(lines[0].starts_with(text(&first["date"])), "{}", lines[0]);
    let mut seen: Vec<&str> = lines.clone();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), lines.len(), "a row was written twice");
}

/// Fee history by kind, the row behind any source row, and removing a saved what-if.
fn one_call_each(s: &Sample) {
    let months = s.call("fees_history", json!({}));
    assert_eq!(list(&months).len(), 12, "{months:#}");
    for month in list(&months) {
        let kinds: i64 = list(&month["kinds"]).iter().map(|k| int(&k["amount"]["minor"])).sum();
        assert_eq!(kinds, int(&month["fees"]["minor"]), "{month:#}");
    }

    let source =
        some(s, "SELECT source_row_id FROM bank_transactions WHERE business_id = ?1 LIMIT 1");
    let row = s.call("import_row_get", json!({ "source_row_id": source[0] }));
    assert_eq!(row["row"]["source"]["source_row_id"], source[0]);
    assert_eq!(row["row"]["record"]["kind"], "bank_transaction", "{row:#}");
    assert!(row["batch"]["file_name"].is_string(), "{row:#}");
    assert!(row["batch"]["file_id"].is_i64());

    let saved = s.call("cash_scenario_save", json!({ "name": "Try", "adjustments": [] }));
    let gone = s.call("cash_scenario_delete", json!({ "id": saved["id"] }));
    assert_eq!(gone["scenario"]["name"], "Try");
    let left = s.call("cash_scenarios_list", json!({}));
    assert!(list(&left).iter().all(|x| x["id"] != saved["id"]));
}

/// Import preview values follow the file's columns and are written for reading.
fn preview_reads_like_the_file(s: &Sample) {
    let path = s._dir.path().join("preview.csv");
    std::fs::write(&path, "Memo,Amount,Date\nCoffee beans,-1234.5,2026-12-01\n").unwrap();
    let seen = s.call(
        "import_inspect",
        json!({ "source": { "kind": "path", "path": path }, "source_kind": "bank_csv" }),
    );
    let preview = s.call(
        "import_preview",
        json!({
            "inspection_id": seen["inspection_id"], "source_kind": "bank_csv",
            "mapping": seen["mapping"], "options": seen["options"],
        }),
    );
    let row = &preview["rows"][0];
    let shown: Vec<&str> = list(&row["normalized"]).iter().map(|v| text(&v["value"])).collect();
    assert_eq!(shown, ["Coffee beans", "\u{2212}$1,234.50", "Dec 1, 2026"], "{row:#}");
    assert_eq!(row["raw"], json!(["Coffee beans", "-1234.5", "2026-12-01"]));
}

/// The screen never adds the estimates of a day itself.
fn a_week_adds_its_own_estimates(s: &Sample) {
    let mut seen = 0;
    for week_start in ["2026-12-14", "2026-12-21", "2026-12-28"] {
        let week = s.call("cash_week_get", json!({ "week_start": week_start }));
        assert_eq!(list(&week["days"]).len(), 7);
        for day in list(&week["days"]) {
            let (mut into, mut out) = (0, 0);
            for item in list(&week["items"]) {
                if item["date"] == day["date"] && item["certainty"] == "estimate" {
                    let amount = int(&item["amount"]["minor"]);
                    into += amount.max(0);
                    out -= amount.min(0);
                    seen += 1;
                }
            }
            assert_eq!(int(&day["estimated_inflows"]["minor"]), into, "{day:#}");
            assert_eq!(int(&day["estimated_outflows"]["minor"]), out, "{day:#}");
            let of = |sign: i64| -> i64 {
                list(&week["items"])
                    .iter()
                    .filter(|i| i["date"] == day["date"])
                    .map(|i| int(&i["amount"]["minor"]))
                    .filter(|a| a.signum() == sign)
                    .map(i64::abs)
                    .sum()
            };
            assert_eq!(int(&day["inflows"]["minor"]), of(1), "{day:#}");
            assert_eq!(int(&day["outflows"]["minor"]), of(-1), "{day:#}");
        }
    }
    assert!(seen > 0);
}

/// Records and Settings count imported files the same way, and the size on disk is real.
fn one_count_of_files_and_their_size(s: &Sample) {
    let batches = s.call("import_list", json!({}));
    let standing = list(&batches).iter().filter(|b| b["status"] == "committed").count() as i64;
    let detail = s.call("business_get", json!({}));
    let counted = list(&detail["counts"]).iter().find(|c| c["label"] == "Imported files").unwrap();
    assert_eq!(int(&counted["count"]), standing);
    assert_eq!(int(&s.call("dashboard_get", json!({}))["freshness"]["files_count"]), standing);

    let before = s.call("data_size", json!({}));
    assert!(int(&before["database_bytes"]) > 0 && int(&before["files_count"]) >= standing);
    assert_eq!(int(&before["backups_count"]), 0);
    let away = tempfile::tempdir().unwrap();
    let dest = away.path().join("copy.dtbackup");
    let made =
        s.call("backup_create", json!({ "passphrase": "a long test phrase", "dest_path": dest }));
    let after = s.call("data_size", json!({}));
    assert_eq!(int(&after["backups_count"]), 1);
    assert_eq!(after["backups_bytes"], made["bytes"]);
}

/// Home counts savings and the forecast does not; both say so, and they reconcile.
fn cash_figures_name_their_accounts(s: &Sample) {
    let home = s.call("dashboard_get", json!({}))["cash_available"]["data"].clone();
    let outlook = s.call("cash_outlook", json!({ "horizon_days": 30 }))["data"].clone();
    assert_eq!(home["accounts_label"], "Checking and savings", "{home:#}");
    assert_eq!(outlook["accounts_label"], "Checking", "{outlook:#}");
    let held_back: i64 = list(&home["accounts"])
        .iter()
        .filter(|a| a["kind"] == "savings")
        .map(|a| int(&a["amount"]["minor"]))
        .sum();
    assert!(held_back > 0);
    assert_eq!(int(&home["amount"]["minor"]) - held_back, int(&outlook["opening"]["minor"]));
}

fn drills<'a>(v: &'a Value, path: String, out: &mut Vec<(String, &'a Value, &'a Value)>) {
    match v {
        Value::Object(map) => {
            for (key, child) in map {
                if (key == "drill" || key.ends_with("_drill")) && child["op"].is_string() {
                    out.push((format!("{path}.{key}"), v, child));
                } else {
                    drills(child, format!("{path}.{key}"), out);
                }
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                drills(child, format!("{path}[{i}]"), out);
            }
        }
        _ => {}
    }
}

/// Every figure that can be opened adds up to what its rows add up to.
fn every_drill_opens_onto_its_figure(s: &Sample) {
    let mut replies: Vec<(String, Value)> = [
        "dashboard_get",
        "bills_list",
        "credits_outstanding",
        "bill_duplicates",
        "price_changes",
        "surcharges",
        "receivables_overview",
        "customers_list",
        "fees_overview",
        "fees_components",
        "fees_history",
        "fees_new_names",
        "fees_unusual_increases",
        "fees_contract_compare",
        "cash_outlook",
        "cash_bridge",
        "recurring_list",
        "chargebacks_list",
    ]
    .iter()
    .map(|op| ((*op).to_string(), s.call(op, json!({}))))
    .collect();
    replies.push((
        "renewals_calendar".into(),
        s.call("renewals_calendar", json!({ "start": "2026-12-01", "end": "2027-03-31" })),
    ));
    replies.push((
        "cash_calendar".into(),
        s.call("cash_calendar", json!({ "start": "2026-12-01", "end": "2027-01-31" })),
    ));
    for (list_op, get_op, table) in [
        ("customers", "customer_get", "customers"),
        ("bills", "bill_get", "vendor_bills"),
        ("invoices", "invoice_get", "customer_invoices"),
        ("series", "recurring_get", "recurring_series"),
        ("disputes", "chargeback_get", "chargebacks"),
    ] {
        let sql = format!("SELECT id FROM {table} WHERE business_id = ?1 ORDER BY id");
        for id in some(s, &sql) {
            replies.push((format!("{list_op} {id}"), s.call(get_op, json!({ "id": id }))));
        }
    }
    let mut wrong = Vec::new();
    let mut checked = 0;
    for (name, reply) in &replies {
        let mut found = Vec::new();
        drills(reply, name.clone(), &mut found);
        for (path, holder, drill) in found {
            let figures: Vec<i64> = holder
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(_, v)| v["minor"].as_i64())
                .map(i64::abs)
                .collect();
            let page = s.call(text(&drill["op"]), drill["args"].clone());
            let total = page["total"]["minor"].as_i64();
            checked += 1;
            if let Some(total) = total
                && !figures.is_empty()
                && !figures.contains(&total.abs())
            {
                wrong.push(format!(
                    "{path}: rows total {total} ({} rows), figures {figures:?}, {}",
                    page["total_count"], drill["args"]["query"]
                ));
            }
        }
    }
    assert!(checked > 50, "{checked}");
    assert!(wrong.is_empty(), "{} of {checked}:\n{}", wrong.len(), wrong.join("\n"));
}

fn credits_and_paid_bills_show_their_amounts(s: &Sample) {
    let credit = s.call("credits_outstanding", json!({}))[0].clone();
    assert_eq!(credit["outstanding"]["minor"], 21200, "{credit:#}");
    let page = s.call("rows_query", credit["drill"]["args"].clone());
    assert_eq!(page["total_count"], 1);
    assert_eq!(page["total"]["minor"], 21200);
    assert_eq!(page["rows"][0]["sources"].as_array().map(Vec::len), Some(1), "{page:#}");

    let bills = s.call("bills_list", json!({}));
    let paid = list(&bills["rows"]).iter().find(|b| b["status"] == "paid").expect("a paid bill");
    let page =
        s.call("rows_query", json!({ "query": { "set": "records", "refs": [paid["ref"]] } }));
    assert_eq!(int(&page["total"]["minor"]), -int(&paid["amount"]["minor"]), "{page:#}");
    assert_eq!(page["rows"][0]["basis"], "Paid");
}

/// Keys whose strings are data as imported, or are for the machine.
const NOT_PROSE: &[&str] = &[
    "args",
    "drill",
    "raw",
    "raw_text",
    "cells",
    "sources",
    "file_name",
    "path",
    "data_dir",
    "result",
    "detail",
    "record",
    "content",
    "evidence_quote",
];

fn has_iso_date(t: &str) -> bool {
    t.as_bytes().windows(10).any(|w| {
        w.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
    })
}

/// A whole string that is one date, time or month is a machine field.
fn is_machine_date(t: &str) -> bool {
    t.len() >= 10
        && t.get(..10).is_some_and(has_iso_date)
        && (t.len() == 10 || t.as_bytes()[10] == b'T')
}

fn one_of_many(t: &str) -> bool {
    let words: Vec<&str> = t.split_whitespace().collect();
    words.windows(2).enumerate().any(|(i, w)| {
        let next = w[1].trim_end_matches(|c: char| !c.is_alphanumeric());
        // "1 business day" is right; look at the word after "business".
        let next = match next {
            "business" => {
                words.get(i + 2).map_or("", |w| w.trim_end_matches(|c: char| !c.is_alphanumeric()))
            }
            other => other,
        };
        w[0].trim_start_matches('(') == "1"
            && next.ends_with('s')
            && !next.ends_with("ss")
            && !["is", "was", "has", "its", "as", "this"].contains(&next)
    })
}

fn has_processor_id(t: &str) -> bool {
    t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| {
        ["po_", "ch_", "txn_", "dp_", "re_", "py_", "fee_", "pyt_"]
            .iter()
            .any(|p| word.len() > p.len() + 3 && word.starts_with(p))
    })
}

fn complaints(key: &str, t: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    if has_iso_date(t) && !is_machine_date(t) {
        out.push("ISO date");
    }
    if t.contains("  ") {
        out.push("double space");
    }
    if one_of_many(t) || t.contains("(s)") {
        out.push("plural");
    }
    if t.contains('\u{2014}') {
        out.push("em dash");
    }
    if t.starts_with("-$") || t.contains(" -$") || t.contains("(-$") {
        out.push("hyphen for a minus sign");
    }
    if ["title", "headline", "label", "name", "question", "short"].contains(&key)
        && has_processor_id(t)
    {
        out.push("processor id in a title");
    }
    if t.contains("late or likely to be") || t.contains("Import A ") {
        out.push("wording");
    }
    out
}

fn read_prose(v: &Value, at: &str, key: &str, out: &mut Vec<(String, String)>) {
    match v {
        Value::String(t) => {
            for complaint in complaints(key, t) {
                out.push((format!("{complaint}: {t}"), at.to_string()));
            }
        }
        Value::Object(map) => {
            // A route's title is documented to keep processor ids; `label` is its clean name.
            let route = map.contains_key("stages") && map.contains_key("label");
            for (k, child) in map {
                if !(NOT_PROSE.contains(&k.as_str()) || route && k == "title") {
                    read_prose(child, &format!("{at}.{k}"), k, out);
                }
            }
        }
        Value::Array(items) => {
            for child in items {
                read_prose(child, at, key, out);
            }
        }
        _ => {}
    }
}

/// No sentence or title anywhere reads like a database.
#[test]
fn no_screen_text_reads_like_a_database() {
    let s = &Sample::load();
    let opener = [
        ("vendor_bill", "vendor_bills"),
        ("invoice", "customer_invoices"),
        ("payout", "payouts"),
        ("recurring_series", "recurring_series"),
        ("vendor", "vendors"),
    ];
    for (kind, table) in opener {
        let id = some(s, &format!("SELECT id FROM {table} WHERE business_id = ?1 LIMIT 1"))[0];
        let context = json!({ "kind": kind, "id": id });
        for q in list(&s.call("suggested_questions", json!({ "context": context }))).clone() {
            investigate(s, text(&q["question"]), &q["context"]);
        }
    }
    for q in list(&s.call("suggested_questions", json!({}))).clone() {
        investigate(s, text(&q["question"]), &q["context"]);
    }
    let mut found = Vec::new();
    let mut drills_seen = std::collections::BTreeSet::new();
    let mut read = |s: &Sample, op: &str, args: Value| {
        let reply = s.call(op, args);
        read_prose(&reply, op, "", &mut found);
        let mut opened = Vec::new();
        drills(&reply, op.to_string(), &mut opened);
        for (_, _, drill) in opened {
            if drills_seen.insert(drill["args"]["query"].to_string()) {
                let mut args = drill["args"].clone();
                args["page"] = json!({ "limit": 50 });
                let page = s.call(text(&drill["op"]), args);
                read_prose(&page, &format!("rows {}", drill["args"]["query"]), "", &mut found);
            }
        }
        reply
    };
    for op in [
        "business_get",
        "audit_list",
        "sample_tour",
        "import_list",
        "template_list",
        "dashboard_get",
        "brief_get",
        "routes_list",
        "match_rules_list",
        "exceptions_list",
        "fees_overview",
        "fees_components",
        "fees_history",
        "fees_new_names",
        "fees_unusual_increases",
        "fees_contract_compare",
        "fees_offers_list",
        "cash_assumptions_list",
        "cash_scenarios_list",
        "cash_outlook",
        "cash_bridge",
        "receivables_overview",
        "customers_list",
        "bills_list",
        "bill_duplicates",
        "credits_outstanding",
        "price_changes",
        "surcharges",
        "product_impact",
        "reorder_view",
        "recurring_list",
        "chargebacks_list",
        "categories_list",
        "spending_get",
        "category_rules_list",
        "investigation_list",
        "suggested_questions",
        "transactions_list",
    ] {
        read(s, op, json!({}));
    }
    for side in ["bank_deposits", "payouts", "invoices", "payments", "bills"] {
        read(s, "unmatched_list", json!({ "side": side }));
    }
    read(s, "cash_calendar", json!({ "start": "2026-12-01", "end": "2027-01-31" }));
    read(s, "renewals_calendar", json!({ "start": "2026-12-01", "end": "2027-03-31" }));
    for week in ["2026-12-14", "2026-12-28"] {
        read(s, "cash_week_get", json!({ "week_start": week }));
    }
    for amount in [50_000, 5_000_000] {
        read(
            s,
            "cash_ask_can_pay",
            json!({ "amount": { "minor": amount, "currency": "USD" }, "date": "2026-12-22" }),
        );
    }
    for period in ["quarter", "all"] {
        for op in ["dashboard_get", "cash_bridge", "fees_overview", "spending_get"] {
            read(s, op, json!({ "period": { "kind": period } }));
        }
    }
    for (op, key, table) in [
        ("exception_get", "id", "exception_cases"),
        ("customer_get", "id", "customers"),
        ("bill_get", "id", "vendor_bills"),
        ("invoice_get", "id", "customer_invoices"),
        ("recurring_get", "id", "recurring_series"),
        ("chargeback_get", "id", "chargebacks"),
        ("import_get", "batch_id", "import_batches"),
        ("investigation_get", "investigation_id", "investigations"),
    ] {
        let sql = format!("SELECT id FROM {table} WHERE business_id = ?1 ORDER BY id");
        for id in some(s, &sql) {
            let mut args = json!({});
            args[key] = json!(id);
            read(s, op, args);
        }
    }
    for id in some(
        s,
        "SELECT i.id FROM customer_invoices i WHERE i.business_id = ?1 AND i.status <> 'void'
         AND i.amount_minor > ifnull((SELECT sum(a.amount_minor) FROM invoice_allocations a
             WHERE a.invoice_id = i.id), 0) ORDER BY i.due_on LIMIT 8",
    ) {
        // An invoice already claimed by a transfer awaiting confirmation is refused.
        for stage in ["first", "second", "later"] {
            let args = json!({ "business_id": s.id, "invoice_id": id, "stage": stage });
            if dispatch(&s.ctx, "reminder_draft", args).is_ok() {
                read(s, "reminder_draft", json!({ "invoice_id": id, "stage": stage }));
            }
        }
        read(s, "late_payment_effect", json!({ "invoice_id": id, "delay_days": 14 }));
    }
    for id in some(s, "SELECT id FROM vendor_bills WHERE business_id = ?1 LIMIT 12") {
        read(s, "bill_three_way", json!({ "bill_id": id }));
    }
    for id in some(s, "SELECT id FROM payouts WHERE business_id = ?1 LIMIT 12") {
        read(s, "route_get", json!({ "ref": { "kind": "payout", "id": id } }));
    }
    for id in some(
        s,
        "SELECT id FROM bank_transactions WHERE business_id = ?1 AND amount_minor > 0
         ORDER BY posted_on DESC LIMIT 25",
    ) {
        read(s, "route_get", json!({ "ref": { "kind": "bank_transaction", "id": id } }));
    }
    let export = s.call("fees_review_export", json!({ "format": "html" }));
    let html = std::fs::read_to_string(text(&export["path"])).unwrap();
    // The footer's generation time is a machine stamp.
    let body = html.split("</style>").last().unwrap().replace("<", "\n<");
    for line in body.lines().filter(|l| has_iso_date(l)) {
        found.push((format!("ISO date: {line}"), "fee review document".into()));
    }
    // A priority says why, in words; the sum behind it is a separate field.
    let top = s.call("dashboard_get", json!({}))["priority_items"][0].clone();
    let why = text(&top["score_explanation"]);
    assert!(why.starts_with("Urgent: ") || why.starts_with("Soon: "), "{why}");
    assert!(!why.contains("points"), "{why}");
    assert!(text(&top["score_detail"]).contains("because it is"), "{top:#}");
    let late = list(&s.call("exceptions_list", json!({}))["rows"])
        .iter()
        .map(|r| text(&r["title"]).to_string())
        .filter(|t| t.starts_with("INV-1039"))
        .collect::<Vec<_>>();
    assert_eq!(late, ["INV-1039 to Marigold Market is 27 days late"]);
    let mut seen = std::collections::BTreeMap::new();
    for (complaint, at) in found {
        seen.entry(complaint).or_insert(at);
    }
    let lines: Vec<String> = seen.iter().map(|(c, at)| format!("{at}: {c}")).collect();
    assert!(lines.is_empty(), "{} sentences:\n{}", lines.len(), lines.join("\n"));
}

/// The bounds the forms enforce are the engine's too, and each refusal says what is wrong.
#[test]
fn the_engine_refuses_what_the_forms_refuse() {
    let s = &Sample::load();
    let refused = |op: &str, mut args: Value| {
        args["business_id"] = json!(s.id);
        dispatch(&s.ctx, op, args).expect_err(op).to_string()
    };
    let one = |sql: &str| some(s, sql)[0];

    let invoice = one("SELECT id FROM customer_invoices WHERE business_id = ?1 LIMIT 1");
    let said =
        refused("promise_record", json!({ "invoice_id": invoice, "promised_on": "2000-01-01" }));
    assert!(said.contains("before that"), "{said}");

    let series = one("SELECT id FROM recurring_series WHERE business_id = ?1 LIMIT 1");
    let said =
        refused("contract_date_add", json!({ "series_id": series, "renews_on": "2026-12-16" }));
    assert!(said.contains("renewal date cannot be before"), "{said}");

    let said = refused(
        "cash_assumption_save",
        json!({ "assumption": {
            "kind": "one_off", "label": "Old", "cadence": "once", "date": "2026-12-16",
            "amount": { "minor": 100, "currency": "USD" },
            "certainty": "estimate", "provenance": "owner", "basis": "", "enabled": true,
        } }),
    );
    assert!(said.contains("one-off cannot be dated before"), "{said}");

    let again = json!({ "name": "payroll", "kind": "expense", "colour_key": "other" });
    let said = refused("category_create", again);
    assert!(said.contains("already a category called Payroll"), "{said}");
    let rent = one("SELECT id FROM categories WHERE business_id = ?1 AND key = 'rent'");
    let said = refused("category_update", json!({ "id": rent, "name": "PAYROLL" }));
    assert!(said.contains("already a category called Payroll"), "{said}");

    let long = "x".repeat(201);
    let said = refused("business_update", json!({ "name": long }));
    assert!(said.contains("at most 200 characters"), "{said}");
    let said =
        refused("business_create", json!({ "name": long, "currency": "USD", "timezone": "UTC" }));
    assert!(said.contains("at most 200 characters"), "{said}");
}
