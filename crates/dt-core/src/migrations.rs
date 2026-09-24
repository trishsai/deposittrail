//! Versioned schema. Add a file under `migrations/` and a line in `MIGRATIONS`; never edit a
//! migration that has shipped.
//!
//! Later migrations may be added by any package (next free number).

use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};

use crate::error::{ApiError, ApiResult};

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "schema", include_str!("../migrations/0001_schema.sql")),
    (2, "views", include_str!("../migrations/0002_views.sql")),
    (30, "match_status_marks", include_str!("../migrations/0030_match_status_marks.sql")),
    (50, "cash_search", include_str!("../migrations/0050_cash_search.sql")),
    (70, "integration", include_str!("../migrations/0070_integration.sql")),
    (80, "deposit_status", include_str!("../migrations/0080_deposit_status.sql")),
    (81, "row_corrections", include_str!("../migrations/0081_row_corrections.sql")),
    (90, "recipes", include_str!("../migrations/0090_recipes.sql")),
];

pub fn latest_version() -> i64 {
    MIGRATIONS.last().map_or(0, |m| m.0)
}

fn checksum(sql: &str) -> String {
    // Line endings differ between checkouts; the schema does not.
    Sha256::digest(sql.replace('\r', "").as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Apply pending migrations, each in its own transaction.
pub fn migrate(conn: &mut Connection) -> ApiResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
             version INTEGER PRIMARY KEY, name TEXT NOT NULL,
             checksum TEXT NOT NULL, applied_at TEXT NOT NULL) STRICT;",
    )?;
    let applied: Vec<(i64, String)> = conn
        .prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (version, sum) in &applied {
        let Some((_, name, sql)) = MIGRATIONS.iter().find(|m| m.0 == *version) else {
            return Err(ApiError::Conflict(
                "this data was saved by a newer version of DepositTrail; update the app".into(),
            ));
        };
        if checksum(sql) != *sum {
            return Err(ApiError::internal(format!(
                "schema step {version} ({name}) does not match this database"
            )));
        }
    }
    for (version, name, sql) in MIGRATIONS {
        if applied.iter().any(|a| a.0 == *version) {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, checksum, applied_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![version, name, checksum(sql), crate::dates::now_utc()],
        )?;
        tx.commit()?;
    }
    Ok(())
}
