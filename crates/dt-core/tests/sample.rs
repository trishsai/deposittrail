//! The sample loader and tour.

use dt_core::api::dispatch;
use dt_core::{ApiError, Ctx};
use serde_json::{Value, json};

fn open() -> (tempfile::TempDir, Ctx) {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::open(dir.path()).unwrap();
    (dir, ctx)
}

fn count(ctx: &Ctx, sql: &str) -> i64 {
    ctx.db.read(|c| Ok(c.query_row(sql, [], |r| r.get(0))?)).unwrap()
}

#[test]
fn tour_is_only_for_the_sample_business() {
    let (_dir, ctx) = open();
    let id = dispatch(
        &ctx,
        "business_create",
        json!({ "name": "Test Shop", "currency": "USD", "timezone": "America/Los_Angeles" }),
    )
    .unwrap()["id"]
        .clone();
    let err = dispatch(&ctx, "sample_tour", json!({ "business_id": id })).unwrap_err();
    assert!(matches!(err, ApiError::Unavailable(_)), "{err}");
}

#[test]
fn tour_lists_every_scenario_and_points_at_records_that_exist() {
    let (_dir, ctx) = open();
    ctx.db
        .write(|tx| {
            tx.execute_batch(
                "INSERT INTO businesses (id, name, currency, timezone, is_sample, created_at, updated_at)
                 VALUES (7, 'Juniper Street Bakehouse', 'USD', 'America/Los_Angeles', 1, 'x', 'x');
                 INSERT INTO processors (id, business_id, key, name)
                 VALUES (31, 7, 'harborline', 'Harborline Merchant Services');",
            )?;
            Ok(())
        })
        .unwrap();
    let tour = dispatch(&ctx, "sample_tour", json!({ "business_id": 7 })).unwrap();
    let tour = tour.as_array().unwrap();
    let ids: Vec<&str> = tour.iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        [
            "S01", "S02", "S03", "S04", "S05", "S06", "S07a", "S07b", "S07c", "S08", "S09", "S10",
            "S11", "S12", "S13", "S14", "S15", "S16", "S17"
        ]
    );
    let by_id = |id: &str| tour.iter().find(|s| s["id"] == id).unwrap();
    assert_eq!(by_id("S09")["ref"], json!({ "kind": "processor", "id": 31 }));
    // Nothing was imported, so there is no record to open.
    assert_eq!(by_id("S05")["ref"], Value::Null);
}

/// Runs the whole load. While the import package is not built the job must fail for exactly
/// that reason; once it is, every file must import and loading again must change nothing.
#[test]
fn load_sample_imports_through_the_owner_path() {
    let (_dir, ctx) = open();
    let load = || {
        let job = dispatch(&ctx, "load_sample", json!({})).unwrap()["job_id"].as_i64().unwrap();
        ctx.jobs.wait(job);
        dispatch(&ctx, "job_get", json!({ "job_id": job })).unwrap()
    };
    let first = load();
    assert_eq!(count(&ctx, "SELECT count(*) FROM accounts"), 3);
    assert_eq!(count(&ctx, "SELECT count(*) FROM processors"), 3);
    if first["status"] == "failed" {
        let error = first["error"].as_str().unwrap();
        assert!(error.contains("not available in this build"), "{error}");
        eprintln!("load_sample was not run end to end: {error}");
        return;
    }
    assert_eq!(first["status"], "succeeded", "{first}");
    let transactions = count(&ctx, "SELECT count(*) FROM bank_transactions");
    assert!(transactions > 1_000);
    let template = "SELECT count(*) FROM import_templates WHERE name = 'Harborline batch report'";
    assert_eq!(count(&ctx, template), 1);
    let second = load();
    assert_eq!(second["status"], "succeeded", "{second}");
    assert_eq!(second["result"]["files_imported"], 0);
    assert_eq!(count(&ctx, "SELECT count(*) FROM bank_transactions"), transactions);
    assert_eq!(count(&ctx, "SELECT count(*) FROM businesses"), 1);
}
