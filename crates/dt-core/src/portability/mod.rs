//! Backup, export and deletion of local data. Owner: package F.

use std::path::{Component, Path, PathBuf};

use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

pub mod backup;
pub mod delete;
pub mod export;

/// A stored path from the database, resolved only if it stays inside `files/`. A restored or
/// edited database must not be able to name a file elsewhere on the computer.
pub fn stored_file(data_dir: &Path, relative: &str) -> Option<PathBuf> {
    safe_relative(relative).then(|| data_dir.join(relative))
}

/// `files/...` made of plain names only.
pub(crate) fn safe_relative(relative: &str) -> bool {
    let mut parts = Path::new(relative).components();
    let first = matches!(parts.next(), Some(Component::Normal(p)) if p == "files");
    let mut rest = 0;
    first
        && !relative.contains('\\')
        && parts.all(|c| {
            rest += 1;
            matches!(c, Component::Normal(_))
        })
        && rest > 0
}

/// Where an output file goes: the path the owner picked, or `exports/<name>`. A picked path
/// may not point into the data folder other than `exports/`, so nothing live is overwritten.
pub(crate) fn output_path(ctx: &Ctx, dest: Option<&str>, default_name: &str) -> ApiResult<PathBuf> {
    let Some(dest) = dest.filter(|d| !d.is_empty()) else {
        return Ok(ctx.data_dir.join("exports").join(default_name));
    };
    let path = PathBuf::from(dest);
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(ApiError::invalid("choose a file name to save to"));
    };
    if !path.is_absolute() {
        return Err(ApiError::invalid("choose a full path to save to"));
    }
    let parent = parent
        .canonicalize()
        .map_err(|_| ApiError::invalid("the folder to save into does not exist"))?;
    let data = ctx.data_dir.canonicalize()?;
    if parent.starts_with(&data) && !parent.starts_with(data.join("exports")) {
        return Err(ApiError::invalid("choose a place outside DepositTrail's own data folder"));
    }
    Ok(parent.join(name))
}

/// Refuse while an import or investigation is writing.
pub(crate) fn require_idle(ctx: &Ctx) -> ApiResult<()> {
    let busy: i64 = ctx.db.read(|c| {
        Ok(c.query_row(
            "SELECT count(*) FROM jobs WHERE status IN ('queued','running')",
            [],
            |r| r.get(0),
        )?)
    })?;
    if busy > 0 {
        return Err(ApiError::Conflict(
            "something is still running; wait for it to finish, then try again".into(),
        ));
    }
    Ok(())
}
