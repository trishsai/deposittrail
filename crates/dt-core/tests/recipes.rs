//! Recipe files: import, undo, how much of an ingredient is used and what it costs in each
//! item. Every expected number is worked out by hand from the rows shown beside it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use dt_core::api::dispatch;
use dt_core::api::types::{ImportSummary, ParseOptions};
use dt_core::{Ctx, ingest};
use serde_json::{Value, json};

struct Shop {
    dir: tempfile::TempDir,
    ctx: Ctx,
    id: i64,
}

fn shop() -> Shop {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::open(dir.path().join("data").as_path()).unwrap();
    let req = json!({ "name": "Test Bakery", "currency": "USD",
        "timezone": "America/Los_Angeles", "as_of_date": "2026-12-17" });
    let id = dispatch(&ctx, "business_create", req).unwrap()["id"].as_i64().unwrap();
    Shop { dir, ctx, id }
}

impl Shop {
    fn path(&self, name: &str, content: &str) -> std::path::PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn import(&self, name: &str, content: &str) -> ImportSummary {
        let path = self.path(name, content);
        ingest::import_file(&self.ctx, self.id, &path, None, ParseOptions::default()).unwrap()
    }

    fn op(&self, name: &str, mut args: Value) -> Value {
        args["business_id"] = json!(self.id);
        dispatch(&self.ctx, name, args).unwrap()
    }

    fn int(&self, sql: &str) -> i64 {
        self.ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
    }

    /// (row, outcome, reason code) of every row of a batch that was not accepted.
    fn problems(&self, batch: i64) -> Vec<(i64, String, String)> {
        self.ctx
            .db
            .read(|c| {
                Ok(c.prepare(
                    "SELECT row_number, outcome, reason_code FROM source_rows
                     WHERE import_batch_id = ?1 AND outcome <> 'accepted' ORDER BY row_number",
                )?
                .query_map([batch], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?)
            })
            .unwrap()
    }
}

fn counts(s: &ImportSummary) -> (i64, i64, i64, i64) {
    (s.counts.accepted, s.counts.needs_review, s.counts.rejected, s.counts.duplicate)
}

const PRODUCTS: &str = "SKU,Product Name,Base Unit\n\
FL,Bread flour,lb\n\
DOUGH,Dough,lb\n\
MILK,Whole milk,gal\n\
BR,Country loaf,each\n\
ROLL,Seeded roll,each\n";

const RECIPES: &str = "Item Sold,Ingredient,Quantity,Unit,Makes\n\
Country loaf,Bread flour,10,kg,20\n\
ROLL,MILK,2,cups,\n";

fn with_products() -> Shop {
    let s = shop();
    assert_eq!(counts(&s.import("products.csv", PRODUCTS)), (5, 0, 0, 0));
    s
}

/// Millionths of the ingredient's unit in one item.
fn per_item(s: &Shop, item: &str, ingredient: &str) -> i64 {
    s.int(&format!(
        "SELECT r.quantity_micro FROM recipe_lines r
         JOIN products i ON i.id = r.item_product_id
         JOIN products g ON g.id = r.ingredient_product_id
         WHERE i.name = '{item}' AND g.name = '{ingredient}'"
    ))
}

#[test]
fn a_recipe_file_is_recognised_mapped_and_stored_for_one_item() {
    let s = with_products();
    let path = s.path("recipes.csv", RECIPES);
    let seen = s.op("import_inspect", json!({ "source": { "kind": "path", "path": path } }));
    assert_eq!(seen["detected"], "recipes");
    let mapped: Vec<(&str, &str)> = seen["mapping"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| Some((m["field"].as_str()?, m["column"].as_str()?)))
        .collect();
    assert_eq!(
        mapped,
        [
            ("item", "Item Sold"),
            ("ingredient", "Ingredient"),
            ("quantity", "Quantity"),
            ("unit", "Unit"),
            ("makes", "Makes")
        ]
    );
    let done = s.import("recipes.csv", RECIPES);
    assert_eq!(counts(&done), (2, 0, 0, 0));
    // 10 kg / 20 loaves = 0.5 kg = 0.5 / 0.45359237 lb = 1.102311 lb.
    assert_eq!(per_item(&s, "Country loaf", "Bread flour"), 1_102_311);
    // 2 cups = 2 / 16 gal, for one roll: codes and an empty "makes".
    assert_eq!(per_item(&s, "Seeded roll", "Whole milk"), 125_000);
    assert_eq!(
        s.int("SELECT count(*) FROM recipe_lines r JOIN source_rows x ON x.id = r.source_row_id"),
        2
    );
}

#[test]
fn every_bad_row_is_rejected_with_its_reason() {
    let s = with_products();
    let text = "Item Sold,Ingredient,Quantity,Unit,Makes\n\
Baguette,Bread flour,1,lb,1\n\
Country loaf,Rye,1,lb,1\n\
Country loaf,Bread flour,0,lb,1\n\
Country loaf,Bread flour,-1,lb,1\n\
Country loaf,Bread flour,a lot,lb,1\n\
Country loaf,Bread flour,1,lb,0\n\
Country loaf,Bread flour,1,cup,1\n\
Country loaf,Bread flour,1,handful,1\n\
Country loaf,Bread flour,1,,1\n\
,Bread flour,1,lb,1\n\
Country loaf,,1,lb,1\n\
Dough,Dough,1,lb,1\n";
    let done = s.import("recipes.csv", text);
    assert_eq!(counts(&done), (0, 0, 12, 0));
    let codes: Vec<String> = s.problems(done.batch_id).into_iter().map(|p| p.2).collect();
    assert_eq!(
        codes,
        [
            "unknown_product",
            "unknown_product",
            "bad_quantity",
            "bad_quantity",
            "bad_number",
            "bad_makes",
            "bad_unit",
            "bad_unit",
            "missing_value",
            "missing_value",
            "missing_value",
            "recipe_loop"
        ]
    );
    let reason = s.int(
        "SELECT count(*) FROM source_rows WHERE reason =
         'Bread flour is kept in lb, and cup cannot be turned into lb.'",
    );
    assert_eq!(reason, 1);
    assert_eq!(s.int("SELECT count(*) FROM recipe_lines"), 0);
}

#[test]
fn a_loop_is_refused_in_the_preview_and_on_import() {
    let s = with_products();
    // Dough is made of flour, the loaf of dough; flour made of loaf closes the ring.
    let text = "Item Sold,Ingredient,Quantity,Unit\n\
Dough,Bread flour,1,lb\n\
Country loaf,Dough,1,lb\n\
Bread flour,Country loaf,1,each\n";
    let path = s.path("recipes.csv", text);
    let seen = s.op("import_inspect", json!({ "source": { "kind": "path", "path": path } }));
    let preview = s.op(
        "import_preview",
        json!({ "inspection_id": seen["inspection_id"], "source_kind": "recipes",
            "mapping": seen["mapping"], "options": seen["options"] }),
    );
    assert_eq!(preview["counts"]["accepted"], 2);
    assert_eq!(preview["counts"]["rejected"], 1);
    assert_eq!(preview["rows"][2]["reasons"][0]["code"], "recipe_loop");
    assert_eq!(s.int("SELECT count(*) FROM recipe_lines"), 0);
    assert_eq!(counts(&s.import("recipes.csv", text)), (2, 0, 1, 0));
}

#[test]
fn repeats_are_not_added_twice_and_a_different_figure_is_held() {
    let s = with_products();
    let text = "Item Sold,Ingredient,Quantity,Unit\n\
Country loaf,Bread flour,1,lb\n\
Country loaf,Bread flour,1,lb\n\
Country loaf,Bread flour,2,lb\n\
BR,FL,1,lb\n";
    let done = s.import("recipes.csv", text);
    // The same line, a different quantity, and the same pair named by code.
    assert_eq!(counts(&done), (1, 2, 0, 1));
    assert_eq!(s.int("SELECT count(*) FROM recipe_lines"), 1);
    let again = s.import(
        "recipes-again.csv",
        "Item Sold,Ingredient,Quantity,Unit\nCountry loaf,Bread flour,1,lb\n",
    );
    assert_eq!(counts(&again), (0, 0, 0, 1));
}

#[test]
fn a_rejected_row_can_be_corrected_and_undo_removes_the_recipe() {
    let s = with_products();
    let done = s.import(
        "recipes.csv",
        "Item Sold,Ingredient,Quantity,Unit\nCountry loaf,Bread flour,0,lb\n",
    );
    let row = s.int("SELECT id FROM source_rows WHERE reason_code = 'bad_quantity'");
    let fixed = s.op(
        "import_rows_resolve",
        json!({ "source_row_ids": [row], "action": "fix",
            "values": [{ "field": "Quantity", "value": "1.5" }] }),
    );
    assert_eq!(fixed["rows"][0]["applied"], true);
    assert_eq!(per_item(&s, "Country loaf", "Bread flour"), 1_500_000);
    s.op("import_undo", json!({ "batch_id": done.batch_id }));
    assert_eq!(s.int("SELECT count(*) FROM recipe_lines"), 0);
    // The products came from the other file and stay.
    assert_eq!(s.int("SELECT count(*) FROM products"), 5);
}

#[test]
fn undoing_the_product_list_keeps_products_a_recipe_still_names() {
    let s = shop();
    let products = s.import("products.csv", PRODUCTS);
    s.import("recipes.csv", RECIPES);
    s.op("import_undo", json!({ "batch_id": products.batch_id }));
    assert_eq!(s.int("SELECT count(*) FROM recipe_lines"), 2);
    assert_eq!(s.int("SELECT count(*) FROM products"), 4);
}

// ---- use and cost ----

impl Shop {
    /// Items sold on one day: (name, quantity).
    fn sell(&self, tag: &str, day: &str, items: &[(&str, i64)]) {
        let mut sales = String::from(
            "Date,Time,Gross Sales,Total Collected,Card,Cash,Transaction ID,Payment ID,Card Brand\n",
        );
        let mut lines = String::from("Date,Item,Qty,Net Sales,Transaction ID,Payment ID\n");
        for (i, (item, quantity)) in items.iter().enumerate() {
            sales.push_str(&format!(
                "{day},09:0{i}:00,$10.00,$10.00,$10.00,$0.00,T{tag}{i},P{tag}{i},Visa\n"
            ));
            lines.push_str(&format!("{day},{item},{quantity},$10.00,T{tag}{i},P{tag}{i}\n"));
        }
        assert_eq!(counts(&self.import(&format!("transactions-{tag}.csv"), &sales)).2, 0);
        let done = self.import(&format!("items-{tag}.csv"), &lines);
        assert_eq!(done.counts.accepted, items.len() as i64);
    }

    fn count_stock(&self, rows: &str) {
        let text = format!("Count Date,SKU,Item Name,Quantity On Hand,Unit\n{rows}");
        assert_eq!(self.import("inventory.csv", &text).counts.rejected, 0);
    }

    /// Two bills for two bags of flour: $20.00 a 50 lb bag, then $22.00 a 44 lb bag.
    fn flour_bills(&self) {
        self.import(
            "bills.csv",
            "Vendor,Bill Number,Bill Date,Due Date,Amount\n\
             Mill,M-1,2026-10-01,2026-10-15,40.00\n\
             Mill,M-2,2026-12-01,2026-12-15,44.00\n",
        );
        let done = self.import(
            "lines.csv",
            "Vendor,Bill Number,Line,SKU,Description,Quantity,Unit,Pack Size,Pack Unit,Unit Price,Line Total\n\
             Mill,M-1,1,FL,Bread flour,2,bag,50,lb,20.00,40.00\n\
             Mill,M-2,1,FL,Bread flour,2,bag,44,lb,22.00,44.00\n",
        );
        assert_eq!(done.counts.accepted, 2);
    }

    fn reorder(&self, name: &str) -> Value {
        let view = self.op("reorder_view", json!({}));
        view["data"].as_array().unwrap().iter().find(|r| r["name"] == name).unwrap().clone()
    }
}

#[test]
fn use_comes_from_items_sold_and_is_priced_by_the_unit_counted() {
    let s = with_products();
    s.import("recipes.csv", RECIPES);
    s.flour_bills();
    s.count_stock("2026-12-14,FL,Bread flour,10,lb\n");
    s.sell("a", "2026-12-10", &[("Country loaf", 80)]);
    // Before the 8 weeks (Oct 23 to Dec 17), and voided: neither counts.
    s.sell("b", "2026-10-22", &[("Country loaf", 500)]);
    s.sell("c", "2026-12-11", &[("Country loaf", 500)]);
    s.ctx
        .db
        .write(|tx| {
            tx.execute("UPDATE sales SET status = 'voided' WHERE external_id = 'Pc0'", [])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(s.int("SELECT count(*) FROM sales WHERE status = 'voided'"), 1);

    let flour = s.reorder("Bread flour");
    // 80 loaves x 1.102311 lb = 88.18488 lb, over 8 weeks = 11.02311 lb a week.
    assert_eq!(flour["weekly_usage_micro"], 11_023_110);
    // Four weeks is 44.09244 lb; 10 on hand leaves 34.09244, so 35 whole pounds.
    assert_eq!(flour["suggested_quantity_micro"], 35_000_000);
    // $22.00 / 44 lb = $0.50 a pound, not $22.00.
    assert_eq!(flour["estimated_cost"]["minor"], 1_750);
    assert_eq!(
        flour["basis"],
        "Counted Dec 14. Weekly use is an estimate from your recipes and 8 weeks of items sold, \
         without waste or staff meals. Cost at the Dec 1 bill."
    );
}

#[test]
fn use_follows_buying_when_the_items_sold_explain_too_little() {
    let s = with_products();
    s.import("recipes.csv", RECIPES);
    s.import(
        "bills.csv",
        "Vendor,Bill Number,Bill Date,Due Date,Amount\n\
         Mill,M-0,2026-10-22,2026-11-05,500.00\n\
         Mill,M-1,2026-11-05,2026-11-19,80.00\n\
         Mill,M-2,2026-12-03,2026-12-17,60.00\n\
         Corner Shop,C-1,2026-12-15,2026-12-15,90.00\n",
    );
    s.import(
        "lines.csv",
        "Vendor,Bill Number,Line,SKU,Description,Quantity,Unit,Pack Size,Pack Unit,Unit Price,Line Total\n\
         Mill,M-0,1,FL,Bread flour,25,bag,50,lb,20.00,500.00\n\
         Mill,M-1,1,FL,Bread flour,4,bag,50,lb,20.00,80.00\n\
         Mill,M-2,1,FL,Bread flour,3,bag,40,lb,20.00,60.00\n\
         Corner Shop,C-1,1,FL,Bread flour,6,,,,15.00,90.00\n",
    );
    s.count_stock("2026-12-14,FL,Bread flour,100,lb\n");
    s.sell("a", "2026-12-10", &[("Country loaf", 80)]);

    let flour = s.reorder("Bread flour");
    // Bought Oct 23 to Dec 17: 4 x 50 + 3 x 40 = 320 lb, 40 a week. The bill of Oct 22 is outside.
    // The loaves explain 88.18 lb, and 320 is more than 1.5 times that.
    assert_eq!(flour["weekly_usage_micro"], 40_000_000);
    // Four weeks is 160 lb, less 100 on hand; $20.00 / 40 lb = $0.50 a pound.
    assert_eq!(flour["suggested_quantity_micro"], 60_000_000);
    assert_eq!(flour["estimated_cost"]["minor"], 3_000);
    // The later bill says 6 and not 6 of what: no price or amount is read from it.
    assert_eq!(
        flour["basis"],
        "Counted Dec 14. Weekly use is from 320 lb bought over 8 weeks, as the items sold explain \
         only 88 lb. One delivery is left out: its bill does not say how much was in it. Cost at \
         the Dec 3 bill."
    );
}

#[test]
fn use_stays_with_the_items_sold_when_they_explain_most_of_the_buying() {
    let s = with_products();
    s.import("recipes.csv", RECIPES);
    s.import(
        "bills.csv",
        "Vendor,Bill Number,Bill Date,Due Date,Amount\n\
         Mill,M-1,2026-11-05,2026-11-19,24.00\n\
         Mill,M-2,2026-12-03,2026-12-17,28.80\n",
    );
    s.import(
        "lines.csv",
        "Vendor,Bill Number,Line,SKU,Description,Quantity,Unit,Pack Size,Pack Unit,Unit Price,Line Total\n\
         Mill,M-1,1,FL,Bread flour,2,bag,30,lb,12.00,24.00\n\
         Mill,M-2,1,FL,Bread flour,2,bag,36,lb,14.40,28.80\n",
    );
    s.count_stock("2026-12-14,FL,Bread flour,10,lb\n");
    s.sell("a", "2026-12-10", &[("Country loaf", 80)]);
    // Bought 132 lb; one and a half times the 88.18488 lb used is 132.28 lb, so use stays.
    assert_eq!(s.reorder("Bread flour")["weekly_usage_micro"], 11_023_110);
}

#[test]
fn stock_counted_in_bags_is_priced_by_the_bag() {
    let s = shop();
    s.import("products.csv", "SKU,Product Name,Base Unit\nMIX,Pancake mix,bag\n");
    s.import(
        "bills.csv",
        "Vendor,Bill Number,Bill Date,Due Date,Amount\n\
         Mill,M-1,2026-10-01,2026-10-15,40.00\n\
         Mill,M-2,2026-12-01,2026-12-15,44.00\n",
    );
    s.import(
        "lines.csv",
        "Vendor,Bill Number,Line,SKU,Description,Quantity,Unit,Pack Size,Pack Unit,Unit Price,Line Total\n\
         Mill,M-1,1,MIX,Pancake mix,2,bag,5,lb,20.00,40.00\n\
         Mill,M-2,1,MIX,Pancake mix,2,bag,5,lb,22.00,44.00\n",
    );
    s.count_stock("2026-12-14,MIX,Pancake mix,1,bag\n");
    s.sell("a", "2026-12-10", &[("Pancake mix", 8)]);
    let mix = s.reorder("Pancake mix");
    // One bag a week; 4 weeks less 1 on hand is 3 bags at $22.00, the later bill.
    assert_eq!(mix["weekly_usage_micro"], 1_000_000);
    assert_eq!(mix["suggested_quantity_micro"], 3_000_000);
    assert_eq!(mix["estimated_cost"]["minor"], 6_600);
}

#[test]
fn an_ingredient_made_from_a_recipe_is_followed_down() {
    let s = with_products();
    // 6 lb of flour makes 10 lb of dough; a loaf takes 1.5 lb of dough.
    s.import(
        "recipes.csv",
        "Item Sold,Ingredient,Quantity,Unit,Makes\n\
         Dough,Bread flour,6,lb,10\n\
         Country loaf,Dough,24,oz,\n",
    );
    s.flour_bills();
    s.count_stock("2026-12-14,FL,Bread flour,100,lb\n2026-12-14,DOUGH,Dough,0,lb\n");
    s.sell("a", "2026-12-10", &[("Country loaf", 40), ("Dough", 4)]);
    // Dough: 4 sold + 40 x 1.5 = 64 lb, 8 a week. Flour: 64 x 0.6 = 38.4 lb, 4.8 a week.
    assert_eq!(s.reorder("Dough")["weekly_usage_micro"], 8_000_000);
    let flour = s.reorder("Bread flour");
    assert_eq!(flour["weekly_usage_micro"], 4_800_000);
    assert_eq!(flour["suggested_quantity_micro"], 0);

    let impact = s.op("product_impact", json!({}));
    let used = impact["data"][0]["used_in"].as_array().unwrap();
    let figures: Vec<_> = used
        .iter()
        .map(|u| {
            (
                u["name"].as_str().unwrap(),
                u["quantity_micro"].as_i64().unwrap(),
                u["previous_cost_micro"].as_i64().unwrap(),
                u["current_cost_micro"].as_i64().unwrap(),
                u["difference_micro"].as_i64().unwrap(),
            )
        })
        .collect();
    // Flour went from $0.40 to $0.50 a pound. A loaf holds 0.9 lb, a pound of dough 0.6 lb.
    assert_eq!(
        figures,
        [
            ("Country loaf", 900_000, 360_000, 450_000, 90_000),
            ("Dough", 600_000, 240_000, 300_000, 60_000)
        ]
    );
}

#[test]
fn a_price_in_a_unit_that_cannot_be_turned_round_gives_no_cost() {
    let s = with_products();
    s.import("recipes.csv", RECIPES);
    s.import(
        "bills.csv",
        "Vendor,Bill Number,Bill Date,Due Date,Amount\n\
         Mill,M-1,2026-10-01,2026-10-15,40.00\n\
         Mill,M-2,2026-12-01,2026-12-15,44.00\n",
    );
    s.import(
        "lines.csv",
        "Vendor,Bill Number,Line,SKU,Description,Quantity,Unit,Pack Size,Pack Unit,Unit Price,Line Total\n\
         Mill,M-1,1,FL,Bread flour,2,case,10,each,20.00,40.00\n\
         Mill,M-2,1,FL,Bread flour,2,case,10,each,22.00,44.00\n",
    );
    s.count_stock("2026-12-14,FL,Bread flour,0,lb\n");
    s.sell("a", "2026-12-10", &[("Country loaf", 80)]);
    let impact = s.op("product_impact", json!({}));
    let used = &impact["data"][0]["used_in"][0];
    assert_eq!(used["quantity_micro"], 1_102_311);
    assert!(used["current_cost_micro"].is_null() && used["difference_micro"].is_null());
    let flour = s.reorder("Bread flour");
    assert!(flour["estimated_cost"].is_null());
    assert!(flour["basis"].as_str().unwrap().ends_with("No bill gives a price per lb."));
}

#[test]
fn stock_and_sales_without_a_recipe_file_read_as_before() {
    let s = with_products();
    s.flour_bills();
    s.count_stock("2026-12-14,FL,Bread flour,10,lb\n2026-12-14,BR,Country loaf,2,each\n");
    s.sell("a", "2026-12-10", &[("Country loaf", 80)]);
    assert_eq!(s.op("product_impact", json!({}))["data"][0]["used_in"], json!([]));
    let flour = s.reorder("Bread flour");
    assert!(flour["weekly_usage_micro"].is_null() && flour["suggested_quantity_micro"].is_null());
    assert_eq!(
        flour["basis"],
        "Counted Dec 14. No sales of this item are imported for the last 8 weeks, \
         so no usage is estimated."
    );
    let loaf = s.reorder("Country loaf");
    assert_eq!(loaf["weekly_usage_micro"], 10_000_000);
    assert_eq!(
        loaf["basis"],
        "Counted Dec 14. Weekly use is from units sold over 8 weeks. No bill gives a price."
    );
}
