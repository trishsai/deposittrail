//! `dt-cli call` finishes the job it starts.

use std::process::Command;

use serde_json::{Value, json};

fn call(dir: &str, op: &str, args: &Value) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_dt-cli"))
        .args(["call", dir, op, &args.to_string()])
        .output()
        .expect("dt-cli runs");
    assert!(out.status.success(), "{op}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).expect("JSON")
}

#[test]
fn a_job_is_waited_for_and_its_result_printed() {
    let temp = tempfile::tempdir().expect("temp dir");
    let dir = temp.path().join("data").display().to_string();
    let business = call(
        &dir,
        "business_create",
        &json!({ "name": "Test Cafe", "currency": "USD", "timezone": "UTC" }),
    );
    let id = business["id"].clone();
    let file = temp.path().join("bank.csv");
    std::fs::write(&file, "Date,Description,Amount\n2026-12-01,Coffee beans,-12.50\n")
        .expect("write");
    let seen = call(
        &dir,
        "import_inspect",
        &json!({ "business_id": id, "source": { "kind": "path", "path": file }, "source_kind": "bank_csv" }),
    );
    let job = call(
        &dir,
        "import_commit",
        &json!({
            "business_id": id, "inspection_id": seen["inspection_id"], "source_kind": "bank_csv",
            "mapping": seen["mapping"], "options": seen["options"],
        }),
    );
    assert_eq!(job["status"], "succeeded", "{job:#}");
    assert_eq!(job["result"]["counts"]["accepted"], 1, "{job:#}");
}
