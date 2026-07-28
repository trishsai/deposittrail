//! The API contract: every op dispatches, and types.ts matches the Rust types.

use dt_core::api::{OP_NAMES, dispatch, ops};
use dt_core::{ApiError, Ctx};
use serde_json::json;

const TYPES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/src/lib/api/types.ts");

#[test]
fn types_ts_is_current() {
    let generated = ops::typescript();
    assert_eq!(generated, ops::typescript(), "generation must be deterministic");
    if std::env::var_os("UPDATE_TYPES").is_some() {
        std::fs::write(TYPES, &generated).unwrap();
    }
    let committed = std::fs::read_to_string(TYPES).unwrap_or_default().replace('\r', "");
    assert!(
        committed == generated,
        "types.ts is stale: run UPDATE_TYPES=1 cargo test -p dt-core --test contract"
    );
}

#[test]
fn every_op_is_registered_once_and_dispatches() {
    let mut names = OP_NAMES.to_vec();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), OP_NAMES.len());

    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::open(dir.path()).unwrap();
    for op in OP_NAMES {
        // Empty arguments must give a typed error or a result, never a panic.
        let outcome = dispatch(&ctx, op, json!({}));
        assert!(!matches!(outcome, Err(ApiError::UnknownOp(_))), "{op}");
    }
    assert!(matches!(dispatch(&ctx, "nope", json!({})), Err(ApiError::UnknownOp(_))));
    assert!(matches!(
        // Not 1: the walk above also started loading the sample, which creates it.
        dispatch(&ctx, "dashboard_get", json!({ "business_id": 999 })),
        Err(ApiError::NotFound(_))
    ));
}
