//! Deleting a business's local data.
//!
//! Removes the business's rows and stored originals, then rewrites the database so the old
//! text is not left in free pages or the write-ahead log. Generated pages, exports and safety
//! copies inside the data folder may contain the business, so they are removed too, and so are
//! the generated sample files once no sample business is left. Files the
//! owner saved elsewhere (backups, exports) are theirs and are not touched. Nor are backups
//! saved inside the data folder: they are locked, and the owner made them to get records back.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::json;

use super::{require_idle, stored_file};
use crate::api::types::{DeleteBusinessReq, Ok};
use crate::audit::{self, NewAudit};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Full-text indexes keep removed words until they are merged.
fn optimize_search_indexes(conn: &Connection) -> ApiResult<()> {
    let indexes = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND sql LIKE '%USING fts5%'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    for name in indexes {
        // The name comes from the schema.
        conn.execute(&format!("INSERT INTO \"{name}\"(\"{name}\") VALUES ('optimize')"), [])?;
    }
    Ok(())
}

/// Rewrite the database without free pages and empty the write-ahead log.
fn scrub(path: &Path) -> ApiResult<()> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    conn.execute_batch("PRAGMA secure_delete = ON;")?;
    optimize_search_indexes(&conn)?;
    conn.execute_batch("VACUUM;")?;
    let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    if busy != 0 {
        return Err(ApiError::Conflict(
            "the data was deleted, but the database was busy and could not be compacted; close and reopen the app".into(),
        ));
    }
    Ok(())
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match entry.file_type() {
            Result::Ok(t) if t.is_dir() => files_under(&entry.path(), out),
            Result::Ok(_) => out.push(entry.path()),
            Err(_) => {}
        }
    }
}

fn empty_dir(dir: &Path, keep: Option<&str>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if keep.is_some() && entry.path().extension().and_then(|e| e.to_str()) == keep {
            continue;
        }
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    Result::Ok(())
}

/// A renamed sample can be loaded a second time; both read the same generated files.
fn another_sample(ctx: &Ctx) -> ApiResult<bool> {
    ctx.db.read(|c| {
        Result::Ok(c.query_row(
            "SELECT EXISTS (SELECT 1 FROM businesses WHERE is_sample = 1)",
            [],
            |r| r.get(0),
        )?)
    })
}

/// Op `delete_business_data`. Delete the business, its rows and its stored files; needs the exact name.
pub fn delete_business(ctx: &Ctx, req: DeleteBusinessReq) -> ApiResult<Ok> {
    let id = req.business_id;
    let business = ctx.db.read(|c| crate::business::get(c, id))?;
    if req.confirm_name != business.name {
        return Err(ApiError::invalid("type the business name exactly to delete its data"));
    }
    require_idle(ctx)?;

    let stored: Vec<String> = ctx.db.read(|c| {
        let paths = c
            .prepare("SELECT stored_path FROM source_files WHERE business_id = ?1 AND stored_path IS NOT NULL")?
            .query_map([id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Result::Ok(paths)
    })?;

    let kept: HashSet<String> = ctx.db.write(|tx| {
        tx.execute_batch("PRAGMA secure_delete = ON;")?;
        tx.execute("DELETE FROM businesses WHERE id = ?1", [id])?;
        // Allowed only now that the business is gone (see the audit triggers).
        tx.execute("DELETE FROM audit_events WHERE business_id = ?1", [id])?;
        tx.execute(
            "DELETE FROM jobs WHERE business_id IS NULL AND status NOT IN ('queued','running')",
            [],
        )?;
        audit::append(
            tx,
            NewAudit {
                business_id: None,
                actor: "owner",
                action: "business.delete",
                entity: None,
                detail: json!({}),
            },
        )?;
        let kept = tx
            .prepare("SELECT stored_path FROM source_files WHERE stored_path IS NOT NULL")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Result::Ok(kept)
    })?;

    // Stored originals, unless another business imported the very same file.
    for relative in stored.iter().filter(|s| !kept.contains(*s)) {
        if let Some(path) = stored_file(&ctx.data_dir, relative) {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
    }
    // Anything left in files/ that no record points to (for example a failed import).
    let keep: HashSet<PathBuf> =
        kept.iter().filter_map(|k| stored_file(&ctx.data_dir, k)).collect();
    let mut present = Vec::new();
    files_under(&ctx.data_dir.join("files"), &mut present);
    for path in present.into_iter().filter(|p| !keep.contains(p)) {
        std::fs::remove_file(path)?;
    }
    for dir in ["pages", "safety", "restore-staging", "files.old"] {
        empty_dir(&ctx.data_dir.join(dir), None)?;
    }
    // A backup saved here without a chosen path is still the owner's backup, and is locked.
    empty_dir(&ctx.data_dir.join("exports"), Some("dtbackup"))?;
    if business.is_sample && !another_sample(ctx)? {
        // `remove_dir_all` never follows a link, so nothing outside the data folder can go.
        match std::fs::remove_dir_all(ctx.data_dir.join("sample")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    ctx.db.close_readers();
    scrub(ctx.db.path())?;
    Result::Ok(Ok { ok: true })
}
