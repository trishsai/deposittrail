//! Schema, businesses, settings, audit and jobs.

use dt_core::api::dispatch;
use dt_core::{ApiError, Ctx};
use rusqlite::Connection;
use serde_json::{Value, json};

fn open() -> (tempfile::TempDir, Ctx) {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::open(dir.path()).unwrap();
    (dir, ctx)
}

fn new_business(ctx: &Ctx) -> i64 {
    let req = json!({ "name": "Test Shop", "currency": "USD",
        "timezone": "America/Los_Angeles", "as_of_date": "2026-12-17" });
    dispatch(ctx, "business_create", req).unwrap()["id"].as_i64().unwrap()
}

fn integrity(conn: &Connection) {
    let ok: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(ok, "ok");
    let violations = conn.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap();
    assert!(!violations);
}

#[test]
fn migrates_from_empty_and_reopens() {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    dt_core::migrations::migrate(&mut conn).unwrap();
    dt_core::migrations::migrate(&mut conn).unwrap();
    integrity(&conn);

    // Every foreign key points at a real table and every view can be queried.
    let names = |kind: &str| -> Vec<String> {
        conn.prepare("SELECT name FROM sqlite_master WHERE type = ?1")
            .unwrap()
            .query_map([kind], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    for table in names("table") {
        let bad: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_foreign_key_list(?1) f
                 WHERE f.\"table\" NOT IN (SELECT name FROM sqlite_master WHERE type = 'table')",
                [&table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(bad, 0, "{table}");
    }
    for view in names("view") {
        assert!(view.starts_with("v_"), "{view}");
        conn.prepare(&format!("SELECT * FROM {view}")).unwrap().exists([]).unwrap();
    }
}

#[test]
fn business_settings_and_audit() {
    let (_dir, ctx) = open();
    let id = new_business(&ctx);

    let detail = dispatch(&ctx, "business_get", json!({ "business_id": id })).unwrap();
    assert_eq!(detail["business"]["name"], "Test Shop");
    assert_eq!(detail["data"]["bank"], false);
    let as_of = ctx.db.read(|c| dt_core::business::as_of(c, id)).unwrap();
    assert_eq!(as_of.to_string(), "2026-12-17");

    let updated = dispatch(
        &ctx,
        "business_update",
        json!({ "business_id": id, "name": "Renamed", "as_of_date": "" }),
    )
    .unwrap();
    assert_eq!(updated["name"], "Renamed");
    assert_eq!(updated["as_of_date"], Value::Null);

    let set = |business: Value, v: Value| {
        dispatch(
            &ctx,
            "settings_set",
            json!({ "business_id": business, "key": "buffer",
            "value": v }),
        )
        .unwrap()
    };
    set(Value::Null, json!(1));
    assert_eq!(set(json!(id), json!(2))["values"]["buffer"], 2);
    set(json!(id), Value::Null);
    let got = dispatch(&ctx, "settings_get", json!({ "business_id": id })).unwrap();
    assert_eq!(got["values"]["buffer"], 1);

    for sql in ["UPDATE audit_events SET action = 'x'", "DELETE FROM audit_events"] {
        let denied = ctx.db.write(|tx| Ok(tx.execute(sql, [])?));
        assert!(denied.is_err(), "{sql}");
    }

    // Deleting a business cascades, after which its audit rows may be removed.
    ctx.db.write(|tx| Ok(tx.execute("DELETE FROM businesses WHERE id = ?1", [id])?)).unwrap();
    ctx.db
        .write(|tx| Ok(tx.execute("DELETE FROM audit_events WHERE business_id = ?1", [id])?))
        .unwrap();
    ctx.db
        .read(|c| {
            integrity(c);
            Ok(())
        })
        .unwrap();
}

#[test]
fn readers_cannot_write_and_bad_input_is_rejected() {
    let (_dir, ctx) = open();
    let write = ctx.db.read(|c| Ok(c.execute("DELETE FROM businesses", [])?));
    assert!(write.is_err());
    let bad = dispatch(
        &ctx,
        "business_create",
        json!({ "name": "x", "currency": "usd", "timezone": "UTC" }),
    );
    assert!(matches!(bad, Err(ApiError::InvalidArgs(_))));
    assert!(matches!(
        dispatch(&ctx, "business_get", json!({ "business_id": 99 })),
        Err(ApiError::NotFound(_))
    ));
}

#[test]
fn jobs_report_progress_and_outcomes() {
    let (_dir, ctx) = open();
    let id = ctx
        .jobs
        .spawn(&ctx, None, "test", |_, job| {
            job.progress(1, Some(1), "working")?;
            Ok(json!({ "n": 1 }))
        })
        .unwrap();
    ctx.jobs.wait(id);
    let job = dispatch(&ctx, "job_get", json!({ "job_id": id })).unwrap();
    assert_eq!(job["status"], "succeeded");
    assert_eq!(job["result"]["n"], 1);
    assert_eq!(job["current"], 1);

    let failed = ctx.jobs.spawn(&ctx, None, "test", |_, _| panic!("boom")).unwrap();
    ctx.jobs.wait(failed);
    let job = dispatch(&ctx, "job_get", json!({ "job_id": failed })).unwrap();
    assert_eq!(job["status"], "failed");
}

#[test]
fn file_paths_stay_inside_the_data_directory() {
    let (dir, _ctx) = open();
    std::fs::write(dir.path().join("pages/a.png"), b"x").unwrap();
    let resolve = |p| dt_core::api::resolve_file(dir.path(), p);
    assert!(resolve("pages/a.png").is_some());
    for bad in ["pages/../deposittrail.sqlite", "deposittrail.sqlite", "/etc/hosts", "files/x"] {
        assert!(resolve(bad).is_none(), "{bad}");
    }
}
