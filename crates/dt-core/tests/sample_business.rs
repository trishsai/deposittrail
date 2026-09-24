//! The whole product on the fictional sample business, through ops only.
//!
//! Every expected figure comes from `sample-data/expected-facts.json`, which the sample
//! generator computes from its own ledger, not from this crate.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use dt_core::Ctx;
use dt_core::api::dispatch;
use serde_json::{Value, json};

struct Sample {
    _dir: tempfile::TempDir,
    ctx: Ctx,
    id: i64,
    facts: Value,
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
        let facts =
            serde_json::from_str(include_str!("../../../sample-data/expected-facts.json")).unwrap();
        Self { _dir: dir, ctx, id, facts }
    }

    fn call(&self, op: &str, mut args: Value) -> Value {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, op, args).unwrap_or_else(|e| panic!("{op}: {e}"))
    }

    /// Every row of a paged op.
    fn all(&self, op: &str, args: Value) -> Vec<Value> {
        let mut out = Vec::new();
        let mut cursor = Value::Null;
        loop {
            let mut a = args.clone();
            a["page"] = json!({ "cursor": cursor, "limit": 200 });
            let page = self.call(op, a);
            out.extend(list(&page["rows"]).iter().cloned());
            cursor = page["next_cursor"].clone();
            if cursor.is_null() {
                return out;
            }
        }
    }

    /// The money-in route of each payout, by the processor's id for it.
    fn payout_routes(&self) -> BTreeMap<String, Value> {
        self.all("routes_list", json!({}))
            .into_iter()
            .filter(|r| r["route"]["ref"]["kind"] == "payout")
            .map(|r| {
                let title = r["route"]["title"].as_str().unwrap();
                (title.rsplit(' ').next().unwrap().to_string(), r["route"].clone())
            })
            .collect()
    }

    /// Unpaid amount of each invoice, by number.
    fn open_invoices(&self) -> BTreeMap<String, i64> {
        self.all(
            "rows_query",
            json!({ "query": { "set": "receivables_bucket", "bucket": "open" } }),
        )
        .iter()
        .map(|r| {
            let number = r["description"].as_str().unwrap().replace("Invoice ", "");
            (number, money(&r["amount"]))
        })
        .collect()
    }

    fn series(&self) -> Vec<Value> {
        self.all("recurring_list", json!({}))
    }

    fn exceptions(&self) -> Vec<Value> {
        self.all("exceptions_list", json!({}))
    }

    /// The figures an owner decision can move.
    fn balances(&self) -> Value {
        let d = self.call("dashboard_get", json!({}));
        let r = self.call("receivables_overview", json!({}))["data"].clone();
        let unmatched = self.all("unmatched_list", json!({ "side": "bank_deposits" })).len();
        let titles: Vec<String> =
            self.exceptions().iter().map(|e| text(&e["title"]).to_string()).collect();
        let mut titles = titles;
        titles.sort();
        json!({
            "cash": d["cash_available"]["data"]["amount"],
            "coming_in": d["coming_in"]["data"]["amount"],
            "open": r["open_total"],
            "overdue": r["overdue_total"],
            "buckets": r["buckets"].as_array().unwrap().iter()
                .map(|b| b["amount"].clone()).collect::<Vec<_>>(),
            "invoices": self.open_invoices(),
            "unmatched_deposits": unmatched,
            "exceptions": titles,
        })
    }

    /// The suggestion for a bank line that pays the given invoices.
    fn suggestion(&self, deposit: i64, on: &str) -> (i64, i64) {
        let rows = self.all("unmatched_list", json!({ "side": "bank_deposits" }));
        let row = rows
            .iter()
            .find(|r| money(&r["amount"]) == deposit && r["date"] == on)
            .unwrap_or_else(|| panic!("no unmatched deposit of {deposit} on {on}"));
        let txn = row["ref"]["id"].as_i64().unwrap();
        let route =
            self.call("route_get", json!({ "ref": { "kind": "bank_transaction", "id": txn } }));
        (txn, route["match_group_id"].as_i64().unwrap())
    }
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("not a list: {v}"))
}

fn money(v: &Value) -> i64 {
    v["minor"].as_i64().unwrap_or_else(|| panic!("not money: {v}"))
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("not text: {v}"))
}

/// The answer key's name for a category.
fn category_key(name: &str) -> String {
    match name {
        "Card and bank fees" => "fees".into(),
        "Equipment and repairs" => "equipment".into(),
        "Other spending" => "other".into(),
        other => other.to_lowercase(),
    }
}

fn month_period(month: &str) -> Value {
    let (year, m) = month.split_once('-').unwrap();
    let (year, m): (i32, u32) = (year.parse().unwrap(), m.parse().unwrap());
    let last = match m {
        2 if year % 4 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    // The current month ends on the as-of date.
    let end = if month == "2026-12" { 17 } else { last };
    json!({ "kind": "custom", "anchor": null, "start": format!("{month}-01"),
        "end": format!("{month}-{end:02}") })
}

#[test]
fn the_sample_business_matches_its_answer_key_and_survives_the_owner() {
    let s = Sample::load();
    balances_and_cash(&s);
    spending_and_fees(&s);
    scenarios(&s);
    recurring(&s);
    home(&s);
    one_truth(&s);
    forecast(&s);
    receivables_and_decisions(&s);
}

fn balances_and_cash(s: &Sample) {
    let f = &s.facts["balances"];
    let d = s.call("dashboard_get", json!({}));
    assert_eq!(money(&d["cash_available"]["data"]["amount"]), int(&f["cash_available_minor"]));
    let months = list(&d["cash_movement"]["data"]["months12"]);
    let mut checked = 0;
    for want in list(&s.facts["monthly_cash"]) {
        let month = text(&want["month"]);
        let Some(got) = months.iter().find(|m| text(&m["start"]).starts_with(month)) else {
            continue;
        };
        assert_eq!(money(&got["in"]), int(&want["in_minor"]), "money in, {month}");
        assert_eq!(money(&got["out"]), int(&want["out_minor"]), "money out, {month}");
        assert_eq!(money(&got["net"]), int(&want["net_minor"]), "net, {month}");
        checked += 1;
    }
    assert_eq!(checked, 12);
}

fn spending_and_fees(s: &Sample) {
    for (month, want) in s.facts["category_spend_minor"].as_object().unwrap() {
        let got = s.call("spending_get", json!({ "period": month_period(month) }));
        let got: BTreeMap<String, i64> = list(&got["data"]["categories"])
            .iter()
            .map(|c| (category_key(text(&c["category"]["name"])), money(&c["amount"])))
            .filter(|c| c.1 != 0)
            .collect();
        let want: BTreeMap<String, i64> =
            want.as_object().unwrap().iter().map(|(k, v)| (k.clone(), int(v))).collect();
        assert_eq!(got, want, "spending, {month}");
    }

    let processors = s.call("business_get", json!({}))["processors"].clone();
    for (key, months) in s.facts["fees"].as_object().unwrap() {
        let id = list(&processors).iter().find(|p| p["key"] == key.as_str()).unwrap()["id"].clone();
        for (month, want) in months.as_object().unwrap() {
            let args = json!({ "period": month_period(month), "processor_id": id });
            let overview = s.call("fees_overview", args.clone());
            let got = &list(&overview["data"]["by_processor"])
                .iter()
                .find(|p| p["processor"]["id"] == id)
                .unwrap_or_else(|| panic!("no {key} in {month}: {overview}"))
                .clone();
            assert_eq!(money(&got["fees"]), int(&want["total_fees_minor"]), "{key} {month}");
            assert_eq!(money(&got["volume"]), int(&want["card_volume_minor"]), "{key} {month}");
            assert_eq!(int(&got["rate_ppm"]), int(&want["effective_rate_ppm"]), "{key} {month}");

            // The app keeps each processor file's own wording: it may put the processor's
            // name first, and Harborline's per-sale file says percentage where its
            // statement says discount.
            let plain = |name: &str| {
                name.to_lowercase()
                    .replace(&format!("{key} "), "")
                    .replace("discount fee", "percentage fee")
                    .replace("processing fees", "processing fee")
            };
            let mut by_name: BTreeMap<String, i64> = BTreeMap::new();
            for row in s.all("fees_line_items", args) {
                *by_name.entry(plain(text(&row["description"]))).or_default() +=
                    money(&row["amount"]);
            }
            let want: BTreeMap<String, i64> = want["by_name_minor"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (plain(k), int(v)))
                .collect();
            assert_eq!(by_name, want, "fees by name, {key} {month}");
        }
    }
}

fn scenarios(s: &Sample) {
    let f = &s.facts["scenarios"];
    let routes = s.payout_routes();

    // Every payout the key says reached the bank is matched; the one it says did not, is not.
    for p in list(&s.facts["payout_map"]) {
        let id = text(&p["id"]);
        let Some(route) = routes.get(id) else { continue };
        assert_eq!(money(&route["amount"]), int(&p["amount_minor"]), "{id}");
        if !p["deposited_on"].is_null() {
            assert_eq!(route["state"], "matched", "{id}: {route}");
        }
    }

    // S01 and S02: ordinary days, and a refund netted from a later payout.
    for p in [&f["S01"]["square_transfer"], &f["S01"]["stripe_payout"], &f["S02"]["netted_from"]] {
        let route = &routes[text(&p["id"])];
        assert_eq!(route["state"], "matched", "{route}");
        assert_eq!(money(&route["amount"]), int(&p["amount_minor"]));
    }
    // S03: two days late, and matched once it arrived.
    let late = &routes[text(&f["S03"]["payout"]["id"])];
    assert_eq!(late["state"], "matched", "{late}");
    // S04: never arrived.
    let missing = &routes[text(&f["S04"]["transfer"]["id"])];
    assert_eq!(missing["state"], "missing", "{missing}");
    assert_eq!(money(&missing["amount"]), int(&f["S04"]["net_minor"]));

    let exceptions = s.exceptions();
    let found = |kind: &str, needle: &str| {
        exceptions
            .iter()
            .filter(|e| e["kind"] == kind && text(&e["title"]).contains(needle))
            .count()
    };
    assert_eq!(found("missing_deposit", "$2,148.42"), 1);
    // S05: one deposit for three invoices waits for the owner.
    assert_eq!(found("unmatched_transfer", "$3,417.75"), 1);
    // S06: the part-paid and unpaid invoices are chased; the covered ones are not.
    assert_eq!(found("overdue_invoice", "INV-1039"), 1);
    assert_eq!(found("overdue_invoice", "INV-1044"), 1);
    for number in ["INV-1048", "INV-1051", "INV-1053"] {
        assert_eq!(found("overdue_invoice", number), 0, "{number} is covered by a deposit");
    }
    // S07: a bill that arrived twice, one paid twice, a credit never applied.
    assert_eq!(found("duplicate_bill", "20931"), 1);
    assert_eq!(found("duplicate_charge", "ND-7716"), 1);
    assert_eq!(found("missing_credit", "CM-118"), 1);
    // The first payment of ND-7716 is matched to it; the second is one exception, not a
    // pair of suggestions waiting forever.
    let paid_twice = exceptions.iter().find(|e| e["kind"] == "duplicate_charge").unwrap();
    assert_eq!(money(&paid_twice["cash_impact"]), 64_280);
    let tour = s.call("sample_tour", json!({}));
    let twice = list(&tour).iter().find(|t| t["id"] == "S07b").unwrap()["ref"]["id"].clone();
    let bill = s.call("bill_get", json!({ "id": twice }));
    let paid: Vec<&str> = list(&bill["payments"]).iter().map(|p| text(&p["date"])).collect();
    assert_eq!(paid, ["2026-11-24"], "{bill}");
    // S08: flour costs more per pound.
    let flour = list(&s.call("price_changes", json!({})))
        .iter()
        .find(|c| c["description"] == "Bread flour")
        .cloned()
        .unwrap();
    assert_eq!(int(&flour["change_ppm"]), 136_363);
    assert!(
        list(&s.call("surcharges", json!({})))
            .iter()
            .any(|c| c["name"] == "Fuel surcharge" && c["is_new"] == true)
    );
    // S09: a fee that was not there before.
    assert_eq!(found("new_fee", "Network access fee"), 1);
    assert_eq!(found("fee_increase", "Percentage fee"), 1);
    // S10
    assert_eq!(found("subscription_increase", "Loafly"), 1);
    assert_eq!(found("subscription_increase", "Proofbox"), 1);
    // S12
    assert_eq!(found("chargeback_deadline", "due Dec 22"), 1);
    // S13: two invoices fit, so it stays a proposal.
    let (ambiguous, _) = s.suggestion(48_000, "2026-12-15");
    let route =
        s.call("route_get", json!({ "ref": { "kind": "bank_transaction", "id": ambiguous } }));
    assert_eq!(route["route"]["state"], "uncertain");
    assert_eq!(list(&route["alternatives"]).len(), 1, "{route}");
    // S14: both equal deposits survived import.
    let rows = s.all(
        "transactions_list",
        json!({ "filter": { "date_from": "2026-11-06", "date_to": "2026-11-09" } }),
    );
    let mut deposits: BTreeMap<(String, i64), Vec<String>> = BTreeMap::new();
    for r in rows.iter().filter(|r| money(&r["amount"]) > 0) {
        deposits
            .entry((text(&r["description"]).to_string(), money(&r["amount"])))
            .or_default()
            .push(text(&r["date"]).to_string());
    }
    assert!(
        deposits.values().any(|dates| dates.len() == 2
            && dates.contains(&"2026-11-06".to_string())
            && dates.contains(&"2026-11-09".to_string())),
        "{deposits:?}"
    );
    assert_eq!(found("duplicate_deposit", "appears twice"), 1);
    // S15: forty billed, thirty-eight received.
    let tour = s.call("sample_tour", json!({}));
    let at = |id: &str| list(&tour).iter().find(|t| t["id"] == id).unwrap()["ref"].clone();
    let three = s.call("bill_three_way", json!({ "bill_id": at("S15")["id"] }));
    let line = &three["data"]["lines"][0];
    assert_eq!(int(&line["billed_qty_micro"]), 40_000_000);
    assert_eq!(int(&line["received_qty_micro"]), 38_000_000);
    // Recipes: what the bakery sells uses up what it buys.
    let reorder = s.call("reorder_view", json!({}));
    let rows = list(&reorder["data"]);
    let boxes = rows.iter().find(|r| r["name"] == "Pastry boxes and cups").unwrap();
    // 2,543 boxes and cups in 8 weeks: 2,411 items sold that take one, and 6 more pastries in
    // each of 22 pastry boxes. 317.875 a week; 4 weeks is 1,271.5, less 900 on hand, so 372.
    assert_eq!(int(&boxes["weekly_usage_micro"]), 317_875_000);
    assert_eq!(int(&boxes["suggested_quantity_micro"]), 372_000_000);
    // The last full order: 20 cases of 100 for $776.00, $0.388 each.
    assert_eq!(money(&boxes["estimated_cost"]), 14_434);
    let facts = &s.facts["reorder"]["ingredients"];
    // Eggs: 10 cases of 180 at $42.30 in 8 weeks is 225 a week; 4 weeks less 540 is 360, at $0.235.
    let eggs = rows.iter().find(|r| r["name"] == "Cage free eggs").unwrap();
    assert_eq!(money(&eggs["estimated_cost"]), 8_460);
    for (sku, name) in [
        ("BF-BREAD", "Bread flour"),
        ("BUTTER", "European butter"),
        ("COFFEE", "Espresso blend"),
        ("EGGS", "Cage free eggs"),
        ("FRUIT", "Seasonal fruit and vegetables"),
        ("MILK", "Whole milk"),
        ("RYE", "Dark rye flour"),
        ("SUGAR", "Cane sugar"),
        ("WW-FLOUR", "Whole wheat flour"),
    ] {
        let row = rows.iter().find(|r| r["name"] == name).unwrap();
        for (ours, theirs) in [
            ("weekly_usage_micro", "weekly_use_micro"),
            ("suggested_quantity_micro", "suggested_quantity_micro"),
        ] {
            let difference = int(&row[ours]) - int(&facts[sku][theirs]);
            assert!(difference.abs() <= 2, "{name} {ours}: {row}");
        }
    }
    let impact = s.call("product_impact", json!({}));
    let bread = list(&impact["data"]).iter().find(|p| p["name"] == "Bread flour").unwrap();
    let loaf =
        list(&bread["used_in"]).iter().find(|u| u["name"] == "Country sourdough loaf").unwrap();
    // 22 lb makes 20 loaves: 1.1 lb at $0.57 and at $0.647727.
    assert_eq!(int(&loaf["previous_cost_micro"]), 627_000);
    assert_eq!(int(&loaf["current_cost_micro"]), 712_500);
    // S16 and S17: the messy files and the scanned bill came in.
    let scanned = s.call("bill_get", json!({ "id": at("S17")["id"] }));
    assert_eq!(scanned["summary"]["number"], "ND-7790");
    assert_eq!(money(&scanned["summary"]["amount"]), 141_800);
    for t in list(&tour) {
        assert!(!t["ref"].is_null(), "the tour has nowhere to point: {t}");
    }
}

fn recurring(s: &Sample) {
    let series = s.series();
    for want in list(&s.facts["recurring"]) {
        // The app calls payroll by what it is.
        let name = text(&want["name"]);
        let shown = name.to_lowercase();
        let got = series
            .iter()
            .find(|r| {
                // The bank text may say less than the owner's own name for a payee.
                let ours = text(&r["name"]).to_lowercase();
                ours.starts_with(&shown) || shown.starts_with(&ours)
            })
            .unwrap_or_else(|| {
                let names: Vec<&str> = series.iter().map(|r| text(&r["name"])).collect();
                panic!("no {name} in {names:?}")
            });
        assert_eq!(got["cadence"], want["cadence"], "{name}");
        assert_eq!(money(&got["last"]), int(&want["last_amount_minor"]), "{name}");
        assert_eq!(got["last_seen_on"], want["last_on"], "{name}");
        assert_eq!(got["next_expected_on"], want["next_expected_on"], "{name}");
        let detail = s.call("recurring_get", json!({ "id": got["ref"]["id"] }));
        // The key counts paid charges; the app also lists the small trial charge.
        let paid =
            list(&detail["occurrences"]).iter().filter(|o| money(&o["amount"]).abs() > 100).count();
        assert_eq!(i64::try_from(paid).unwrap(), int(&want["occurrences"]), "{name}");
    }
    // The key lists the fixed charges. The other repeats have amounts that move.
    assert_eq!(series.len(), list(&s.facts["recurring"]).len() + 3);
    for variable in ["Bayline Gas", "City Light and Power", "State Revenue Office"] {
        assert!(series.iter().any(|r| r["name"] == variable), "{variable}");
    }
    for wanted in ["Payroll", "Harborview Properties rent", "Bayline Gas"] {
        assert!(series.iter().any(|r| r["name"] == wanted), "{wanted}");
    }
}

/// The home screen: the headline's route first, short words, and a brief a person could read.
fn home(s: &Sample) {
    let d = s.call("dashboard_get", json!({}));
    let short = text(&d["headline"]["short"]);
    assert_eq!(short, "$2,148.42 has not landed");
    assert!(short.chars().count() <= 34);
    let first = &d["money_route"]["data"]["candidates"][0];
    assert_eq!(first["state"], "missing");
    assert_eq!(money(&first["amount"]), 214_842);
    assert_eq!(first["label"], "Square payout");
    for r in s.all("routes_list", json!({})) {
        let label = text(&r["route"]["label"]);
        assert!(!label.contains("SQD-") && !label.contains("po_"), "{label}");
    }
    for e in s.exceptions() {
        assert!(text(&e["title"]).chars().count() < 60, "{}", e["title"]);
    }
    let brief = s.call("brief_get", json!({}));
    let words = text(&brief["rule_text"]);
    assert!(words.starts_with("The bank records run through Thursday, December 17."), "{words}");
    assert!(words.trim_end_matches('.').contains("Start today here: "), "{words}");
    assert!(!words.contains("2026-") && !words.contains("2027-"), "{words}");
    assert!(!words.contains('\u{2014}'), "{words}");
}

/// Every op that states an unexplained or to-review figure states the same one.
fn one_truth(s: &Sample) {
    let dash = s.call("dashboard_get", json!({}));
    let status = dash["deposit_status"].clone();
    let n = |v: &Value, k: &str| int(&v[k]["count"]);
    let amount = |v: &Value, k: &str| money(&v[k]["amount"]);

    // The three states add up to all the money in.
    let parts = ["confirmed", "suggested", "unexplained"];
    assert_eq!(parts.iter().map(|k| amount(&status, k)).sum::<i64>(), money(&status["total"]));
    assert_eq!(parts.iter().map(|k| n(&status, k)).sum::<i64>(), int(&status["total_count"]));

    // Cash, interest and loan money is explained by what it is.
    let queue = s.exceptions();
    for row in s.all("unmatched_list", json!({ "side": "bank_deposits" })) {
        let what = text(&row["description"]).to_uppercase();
        assert!(!what.contains("CASH DEPOSIT") && !what.contains("INTEREST PAID"), "{what}");
    }
    assert!(!queue.iter().any(|e| text(&e["summary"]).contains("CASH DEPOSIT")));
    let kinds: Vec<&str> =
        list(&status["explained_by_kind"]).iter().map(|k| text(&k["kind"])).collect();
    assert!(kinds.contains(&"cash_deposit") && kinds.contains(&"interest"), "{kinds:?}");

    // Money in and its list.
    let page = s.call("unmatched_list", json!({ "side": "bank_deposits" }));
    assert_eq!(page["deposit_status"], status, "unmatched_list");
    assert_eq!(int(&page["total_count"]), n(&status, "suggested") + n(&status, "unexplained"));
    assert_eq!(
        money(&page["total"]),
        amount(&status, "suggested") + amount(&status, "unexplained")
    );
    assert_eq!(s.call("routes_list", json!({}))["deposit_status"], status, "routes_list");

    // The route states agree with the list: the uncertain deposits are the suggested ones.
    let mut uncertain = 0;
    let mut missing = 0;
    for r in s.all("routes_list", json!({})) {
        if r["route"]["ref"]["kind"] == "bank_transaction" {
            match text(&r["route"]["state"]) {
                "uncertain" => uncertain += 1,
                "missing" => missing += 1,
                _ => {}
            }
        }
    }
    assert!(uncertain <= n(&status, "suggested"));
    assert_eq!(missing, n(&status, "unexplained"));

    // Home, its drill and the brief.
    let data = &dash["unexplained"]["data"];
    assert_eq!(int(&data["count"]), n(&status, "unexplained"));
    assert_eq!(money(&data["amount"]), amount(&status, "unexplained"));
    for k in parts {
        let drill = &status[k]["drill"];
        let rows = s.call("rows_query", drill["args"].clone());
        assert_eq!(money(&rows["total"]), amount(&status, k), "drill of {k}");
        assert_eq!(int(&rows["total_count"]), n(&status, k), "drill of {k}");
    }
    let brief = s.call("brief_get", json!({}));
    for (code, state) in [("unexplained", "unexplained"), ("suggested", "suggested")] {
        let fact = list(&brief["facts"]).iter().find(|f| f["code"] == code);
        match fact {
            Some(f) => assert_eq!(money(&f["amount"]), amount(&status, state), "brief {code}"),
            None => assert_eq!(n(&status, state), 0, "brief says nothing of {state}"),
        }
    }

    // This month's gauge counts the same deposits as open.
    let gauge = &dash["explained_gauge"]["data"];
    let month = s.call("routes_list", json!({ "period": { "kind": "month" } }));
    let month = &month["deposit_status"];
    assert_eq!(int(&gauge["open_count"]), n(month, "suggested") + n(month, "unexplained"));
    let open = s.call("rows_query", gauge["drill"]["args"].clone());
    assert_eq!(int(&open["total_count"]), int(&gauge["open_count"]));

    // To review: Home's count is the queue's.
    assert_eq!(int(&dash["open_exceptions_count"]), queue.len() as i64);
    let listed = s.call("exceptions_list", json!({}));
    assert_eq!(listed["total_count"], dash["open_exceptions_count"]);

    // One payer, one item, with the count and the total; its evidence lists every deposit.
    let fernhill: Vec<&Value> =
        queue.iter().filter(|e| text(&e["title"]).contains("from Fernhill Hosp")).collect();
    assert_eq!(fernhill.len(), 1, "{queue:#?}");
    let detail = s.call("exception_get", json!({ "id": fernhill[0]["id"] }));
    let waiting: Vec<Value> = s
        .all("unmatched_list", json!({ "side": "bank_deposits" }))
        .into_iter()
        .filter(|r| text(&r["description"]).starts_with("FERNHILL"))
        .collect();
    for row in &waiting {
        assert!(
            list(&detail["evidence"]).iter().any(|e| e["ref"] == row["ref"]),
            "{row} is not in the item"
        );
    }
}

fn forecast(s: &Sample) {
    let f = &s.facts["forecast"];
    let outlook = |adjustments: Value| {
        s.call("cash_outlook", json!({ "adjustments": adjustments }))["data"].clone()
    };
    let week_low = |o: &Value| {
        list(&o["days"])
            .iter()
            .filter(|d| ("2026-12-28"..="2027-01-03").contains(&text(&d["date"])))
            .map(|d| (money(&d["expected"]), text(&d["date"]).to_string()))
            .min()
            .unwrap()
    };
    assert_eq!(money(&outlook(json!([]))["opening"]), int(&f["opening_minor"]));

    // The key counts no sales that have not happened.
    let no_sales = json!({ "kind": "change_sales", "rate_ppm": -1_000_000 });
    let expected = &f["expected_case"];
    let (low, on) = week_low(&outlook(json!([no_sales])));
    assert_eq!(low, int(&expected["week_low_minor"]));
    assert_eq!(on, text(&expected["week_low_on"]));

    // Fernhill two weeks late on INV-1059 takes that week below zero.
    let invoice = s
        .all("rows_query", json!({ "query": { "set": "receivables_bucket", "bucket": "open" } }))
        .iter()
        .find(|r| r["description"] == "Invoice INV-1059")
        .unwrap()["ref"]["id"]
        .clone();
    // The receivables screen's late-payment question is answered by the same engine.
    let effect = s.call("late_payment_effect", json!({ "invoice_id": invoice, "delay_days": 14 }));
    assert_eq!(effect["state"], "ok", "{effect}");
    assert!(
        money(&effect["data"]["scenario"]["lowest_expected"]["expected"])
            < money(&effect["data"]["baseline"]["lowest_expected"]["expected"]),
        "{effect}"
    );
    let late = json!({ "kind": "delay_invoice", "invoice_id": invoice, "days": 14 });
    let (low, _) = week_low(&outlook(json!([no_sales, late])));
    assert_eq!(low, int(&f["fernhill_two_weeks_late"]["week_low_minor"]));

    // With sales the low point is still in that week and above zero.
    let o = outlook(json!([]));
    let lowest = text(&o["lowest_expected"]["date"]);
    assert!(("2026-12-28"..="2027-01-03").contains(&lowest), "{lowest}");
    assert!(money(&o["lowest_expected"]["expected"]) > 0);

    let d = s.call("dashboard_get", json!({}));
    assert_eq!(d["collision_week"]["week_start"], "2026-12-28", "{}", d["collision_week"]);

    // The card is paid on the 10th, a Sunday in January.
    let calendar = s.call("cash_calendar", json!({ "start": "2027-01-11", "end": "2027-01-11" }));
    let items = list(&calendar["days"][0]["items"]);
    assert!(
        items.iter().any(|i| text(&i["label"]).ends_with("payment")
            && money(&i["amount"]) == -int(&f["card_payment_2027_01_11_minor"])),
        "{items:?}"
    );
}

fn receivables_and_decisions(s: &Sample) {
    let facts = &s.facts["receivables"];
    let expected = |key: &str| -> BTreeMap<String, i64> {
        list(&facts[key]["invoices"])
            .iter()
            .map(|i| (text(&i["number"]).to_string(), int(&i["open_minor"])))
            .collect()
    };
    let buckets = |key: &str| {
        let got = s.call("receivables_overview", json!({}))["data"].clone();
        let got: Vec<i64> = list(&got["buckets"]).iter().map(|b| money(&b["amount"])).collect();
        let want = &facts[key]["buckets_minor"];
        let want: Vec<i64> = ["not_due", "days_1_30", "days_31_60", "days_61_90", "over_90"]
            .iter()
            .map(|k| int(&want[*k]))
            .collect();
        assert_eq!(got, want, "ageing, {key}");
    };
    assert_eq!(s.open_invoices(), expected("as_imported"));
    buckets("as_imported");
    let original = s.balances();

    let (_, fernhill) = s.suggestion(341_775, "2026-12-09");
    let (alder_txn, alder) = s.suggestion(60_000, "2026-12-02");
    let (rowan_txn, rowan) = s.suggestion(48_000, "2026-12-15");
    let undo = |decision: &Value| {
        s.call("decision_undo", json!({ "decision_id": decision["decision"]["id"] }))
    };

    // Confirm the Fernhill deposit against its three invoices.
    let approved = s.call("match_approve", json!({ "match_group_id": fernhill }));
    let open = s.open_invoices();
    for number in ["INV-1048", "INV-1051", "INV-1053"] {
        assert!(!open.contains_key(number), "{number}");
    }
    assert!(!s.exceptions().iter().any(|e| text(&e["title"]).contains("$3,417.75")));
    undo(&approved);
    assert_eq!(s.balances(), original, "undoing the Fernhill approval");

    // Split it into one part per invoice.
    let numbers = ["INV-1048", "INV-1051", "INV-1053"];
    let rows =
        s.all("rows_query", json!({ "query": { "set": "receivables_bucket", "bucket": "open" } }));
    let (fernhill_txn, _) = s.suggestion(341_775, "2026-12-09");
    let parts: Vec<Value> = numbers
        .iter()
        .map(|n| {
            let row = rows.iter().find(|r| r["description"] == format!("Invoice {n}")).unwrap();
            json!({ "members": [
                { "ref": { "kind": "bank_transaction", "id": fernhill_txn }, "role": "target",
                  "amount": row["amount"] },
                { "ref": row["ref"], "role": "source", "amount": row["amount"] },
            ] })
        })
        .collect();
    let split = s.call("match_split", json!({ "match_group_id": fernhill, "parts": parts }));
    assert_eq!(list(&split["match_group_ids"]).len(), 3);
    assert_eq!(money(&s.balances()["open"]), money(&original["open"]) - 341_775);
    undo(&split);
    assert_eq!(s.balances(), original, "undoing the split");

    // Reject the part payment, then say what it was.
    let rejected = s.call("match_reject", json!({ "match_group_id": alder }));
    assert_eq!(s.open_invoices()["INV-1044"], 118_000);
    let invoice = rows.iter().find(|r| r["description"] == "Invoice INV-1044").unwrap();
    let corrected = s.call(
        "match_correct",
        json!({ "anchor": { "kind": "bank_transaction", "id": alder_txn },
            "members": [{ "ref": invoice["ref"], "role": "source" }] }),
    );
    assert_eq!(s.open_invoices()["INV-1044"], 58_000);
    undo(&corrected);
    undo(&rejected);
    assert_eq!(s.balances(), original, "undoing the rejection and correction");

    // Resolve the ambiguous deposit.
    let resolved = s.call("match_approve", json!({ "match_group_id": rowan }));
    let open = s.open_invoices();
    assert_eq!(
        usize::from(open.contains_key("INV-1055")) + usize::from(open.contains_key("INV-1057")),
        1,
        "one of the two is paid"
    );
    undo(&resolved);
    assert_eq!(s.balances(), original, "undoing the ambiguous deposit");
    assert_eq!(s.suggestion(48_000, "2026-12-15").0, rowan_txn);

    // Confirm what the key confirms.
    s.call("match_approve", json!({ "match_group_id": fernhill }));
    s.call("match_approve", json!({ "match_group_id": alder }));
    assert_eq!(s.open_invoices(), expected("after_confirming_matches"));
    buckets("after_confirming_matches");
}
