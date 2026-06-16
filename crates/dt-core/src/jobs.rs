//! Background work with progress, polled through `job_get`.
//!
//! Owner: architect (complete).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;

use crate::api::types::{Job, JobIdReq, JobListReq, JobStatus, Ok as Done};
use crate::context::Ctx;
use crate::dates::now_utc;
use crate::db::Db;
use crate::error::{ApiError, ApiResult};

struct Running {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Clone, Default)]
pub struct Jobs {
    running: Arc<Mutex<HashMap<i64, Running>>>,
}

pub struct JobHandle {
    pub id: i64,
    db: Arc<Db>,
    cancel: Arc<AtomicBool>,
}

impl JobHandle {
    pub fn is_canceled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Do not call from inside a `db.write` closure (it takes the writer itself).
    pub fn progress(&self, current: u64, total: Option<u64>, message: &str) -> ApiResult<()> {
        self.db.write(|tx| {
            tx.execute(
                "UPDATE jobs SET progress_current = ?2, progress_total = ?3, message = ?4,
                     updated_at = ?5 WHERE id = ?1",
                params![
                    self.id,
                    i64::try_from(current).unwrap_or(i64::MAX),
                    total.and_then(|t| i64::try_from(t).ok()),
                    message,
                    now_utc()
                ],
            )?;
            Ok(())
        })
    }
}

impl Jobs {
    /// Record a job and run `work` on its own thread. The returned value becomes the result.
    pub fn spawn<F>(
        &self,
        ctx: &Ctx,
        business_id: Option<i64>,
        kind: &str,
        work: F,
    ) -> ApiResult<i64>
    where
        F: FnOnce(&Ctx, &JobHandle) -> ApiResult<Value> + Send + 'static,
    {
        let id = ctx.db.write(|tx| {
            let now = now_utc();
            tx.execute(
                "INSERT INTO jobs (business_id, kind, status, created_at, updated_at)
                 VALUES (?1, ?2, 'running', ?3, ?3)",
                params![business_id, kind, now],
            )?;
            Ok(tx.last_insert_rowid())
        })?;
        let cancel = Arc::new(AtomicBool::new(false));
        let handle = JobHandle { id, db: ctx.db.clone(), cancel: cancel.clone() };
        let job_ctx = ctx.clone();
        let mut running = self.lock();
        let thread = std::thread::Builder::new().name(format!("job-{id}")).spawn(move || {
            let outcome =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&job_ctx, &handle)))
                    .unwrap_or_else(|_| Err(ApiError::internal("the task stopped unexpectedly")));
            let (status, result, error) = match outcome {
                Ok(v) => ("succeeded", Some(v.to_string()), None),
                Err(_) if handle.is_canceled() => ("canceled", None, None),
                Err(e) => ("failed", None, Some(e.to_string())),
            };
            let saved = handle.db.write(|tx| {
                let now = now_utc();
                tx.execute(
                    "UPDATE jobs SET status = ?2, result_json = ?3, error = ?4,
                         updated_at = ?5, finished_at = ?5 WHERE id = ?1",
                    params![handle.id, status, result, error, now],
                )?;
                Ok(())
            });
            if let Err(e) = saved {
                eprintln!("job {}: could not record the outcome: {e}", handle.id);
            }
        })?;
        running.retain(|_, r| r.thread.as_ref().is_none_or(|t| !t.is_finished()));
        running.insert(id, Running { cancel, thread: Some(thread) });
        Ok(id)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<i64, Running>> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn request_cancel(&self, id: i64) -> bool {
        match self.lock().get(&id) {
            Some(r) => {
                r.cancel.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    /// Block until the job's thread ends (used by the CLI and tests).
    pub fn wait(&self, id: i64) {
        let thread = self.lock().get_mut(&id).and_then(|r| r.thread.take());
        if let Some(t) = thread {
            let _ = t.join();
        }
    }
}

/// Jobs left `running` by a previous process can never finish.
pub fn mark_interrupted(db: &Db) -> ApiResult<()> {
    db.write(|tx| {
        tx.execute(
            "UPDATE jobs SET status = 'interrupted', finished_at = ?1
             WHERE status IN ('queued', 'running')",
            [now_utc()],
        )?;
        Ok(())
    })
}

const COLUMNS: &str = "id, business_id, kind, status, progress_current, progress_total, message,
    result_json, error, created_at, finished_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Job> {
    let status: String = r.get(3)?;
    let result: Option<String> = r.get(7)?;
    Ok(Job {
        id: r.get(0)?,
        business_id: r.get(1)?,
        kind: r.get(2)?,
        status: match status.as_str() {
            "queued" => JobStatus::Queued,
            "running" => JobStatus::Running,
            "succeeded" => JobStatus::Succeeded,
            "canceled" => JobStatus::Canceled,
            "interrupted" => JobStatus::Interrupted,
            _ => JobStatus::Failed,
        },
        current: r.get(4)?,
        total: r.get(5)?,
        message: r.get(6)?,
        result: result.and_then(|s| serde_json::from_str(&s).ok()),
        error: r.get(8)?,
        created_at: r.get(9)?,
        finished_at: r.get(10)?,
    })
}

pub fn get(conn: &Connection, id: i64) -> ApiResult<Job> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM jobs WHERE id = ?1"), [id], from_row)
        .optional()?
        .ok_or_else(|| ApiError::not_found("that task"))
}

/// Op `job_get`.
pub fn get_op(ctx: &Ctx, req: JobIdReq) -> ApiResult<Job> {
    ctx.db.read(|c| get(c, req.job_id))
}

/// Op `job_cancel`. Cancellation is cooperative.
pub fn cancel_op(ctx: &Ctx, req: JobIdReq) -> ApiResult<Done> {
    Ok(Done { ok: ctx.jobs.request_cancel(req.job_id) })
}

/// Op `job_list`, newest first, at most 100.
pub fn list_op(ctx: &Ctx, req: JobListReq) -> ApiResult<Vec<Job>> {
    ctx.db.read(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {COLUMNS} FROM jobs WHERE ?1 IS NULL OR business_id = ?1
             ORDER BY id DESC LIMIT 100"
        ))?;
        let jobs = stmt.query_map([req.business_id], from_row)?.collect::<Result<_, _>>()?;
        Ok(jobs)
    })
}
