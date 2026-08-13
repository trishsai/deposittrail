//! The database and the files SQLite keeps beside it are readable by the owner only.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::os::unix::fs::PermissionsExt;

use dt_core::Ctx;
use dt_core::api::dispatch;
use serde_json::json;

#[test]
fn database_wal_and_shm_are_owner_only() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::open(dir.path()).unwrap();
    dispatch(
        &ctx,
        "business_create",
        json!({ "name": "Test Shop", "currency": "USD", "timezone": "America/Los_Angeles" }),
    )
    .unwrap();
    let database = ctx.db.path().to_path_buf();
    for suffix in ["", "-wal", "-shm"] {
        let mut name = database.clone().into_os_string();
        name.push(suffix);
        let mode = std::fs::metadata(&name).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{name:?}");
    }
}
