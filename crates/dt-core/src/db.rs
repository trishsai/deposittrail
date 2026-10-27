//! SQLite access: one writer, a small pool of readers, WAL, foreign keys on.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};

use crate::error::ApiResult;

pub struct Db {
    path: PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
}

const MAX_IDLE_READERS: usize = 4;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic inside a transaction rolls it back on drop, so the connection stays usable.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA recursive_triggers = ON;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -8000;",
    )
}

impl Db {
    /// Open (creating if needed) and migrate the database at `path`.
    pub fn open(path: &Path) -> ApiResult<Self> {
        // SQLite gives the -wal and -shm files the database's own mode, so the file has to
        // be private before the first connection, not after it.
        create_private(path)?;
        let mut conn = Connection::open(path)?;
        configure(&conn)?;
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
        // Copying the log back into the database is what a slow disk waits for, so it happens
        // after 64 MB instead of SQLite's 4. On Windows the sample loads three times faster.
        // `settle` empties the log after each job, and closing the app does too.
        conn.query_row("PRAGMA wal_autocheckpoint = 16000", [], |_| Ok(()))?;
        crate::migrations::migrate(&mut conn)?;
        Ok(Self { path: path.to_path_buf(), writer: Mutex::new(conn), readers: Mutex::default() })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Run a read-only closure on a pooled connection that cannot write.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> ApiResult<T>) -> ApiResult<T> {
        let pooled = lock(&self.readers).pop();
        let conn = match pooled {
            Some(c) => c,
            None => self.open_readonly()?,
        };
        // A deferred transaction gives the whole closure one consistent snapshot.
        conn.execute_batch("BEGIN")?;
        let out = f(&conn);
        conn.execute_batch("ROLLBACK")?;
        let mut pool = lock(&self.readers);
        if pool.len() < MAX_IDLE_READERS {
            pool.push(conn);
        }
        out
    }

    /// Run a closure in an immediate transaction; commits only if it returns `Ok`.
    /// Never call `read` or `write` again from inside the closure.
    pub fn write<T>(&self, f: impl FnOnce(&Transaction<'_>) -> ApiResult<T>) -> ApiResult<T> {
        let mut conn = lock(&self.writer);
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// Copy the log into the database and empty it. Left for later if a reader is in the way.
    pub fn settle(&self) {
        let _ = lock(&self.writer).query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }

    /// A new read-only connection (for agent tools, backups and exports).
    pub fn open_readonly(&self) -> ApiResult<Connection> {
        let conn = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure(&conn)?;
        Ok(conn)
    }

    /// Close pooled readers (needed before a restore replaces the file).
    pub fn close_readers(&self) {
        lock(&self.readers).clear();
    }
}

/// Make an empty owner-only file if there is none, and close off one already there,
/// together with the files SQLite keeps beside it.
fn create_private(path: &Path) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?;
    restrict_permissions(path)?;
    for suffix in ["-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        let side = PathBuf::from(name);
        if side.exists() {
            restrict_permissions(&side)?;
        }
    }
    Ok(())
}

/// Owner-only access for data files and directories (no effect on Windows, where the
/// per-user profile directory already restricts access).
pub fn restrict_permissions(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if path.is_dir() { 0o700 } else { 0o600 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
