//! Everything an operation needs. Cheap to clone; job threads get their own copy.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::db::{Db, restrict_permissions};
use crate::error::ApiResult;
use crate::jobs::Jobs;

pub const DB_FILE: &str = "deposittrail.sqlite";

#[derive(Clone)]
pub struct Ctx {
    pub db: Arc<Db>,
    /// Holds the database plus `files/` (imported originals), `pages/` (rasters), `exports/`.
    pub data_dir: PathBuf,
    pub jobs: Jobs,
}

impl Ctx {
    pub fn open(data_dir: &Path) -> ApiResult<Self> {
        std::fs::create_dir_all(data_dir)?;
        restrict_permissions(data_dir)?;
        for sub in ["files", "pages", "exports"] {
            let dir = data_dir.join(sub);
            std::fs::create_dir_all(&dir)?;
            restrict_permissions(&dir)?;
        }
        let db = Arc::new(Db::open(&data_dir.join(DB_FILE))?);
        crate::jobs::mark_interrupted(&db)?;
        crate::ingest::clear_unfinished(&db)?;
        Ok(Self { db, data_dir: data_dir.to_path_buf(), jobs: Jobs::default() })
    }
}
