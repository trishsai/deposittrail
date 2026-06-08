//! The exception queue. `regenerate` is idempotent via `fingerprint` and keeps owner state.
//!
//! Owner: package C.

use crate::api::types::{
    ExceptionDetail, ExceptionList, ExceptionSummary, ExceptionsListReq, IdReq, NoteReq, SnoozeReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `exceptions_list`. Exception queue, ranked by score.
pub fn list(_ctx: &Ctx, _req: ExceptionsListReq) -> ApiResult<ExceptionList> {
    Err(ApiError::NotImplemented("exceptions_list"))
}

/// Op `exception_get`. One exception with evidence, actions and history.
pub fn get(_ctx: &Ctx, _req: IdReq) -> ApiResult<ExceptionDetail> {
    Err(ApiError::NotImplemented("exception_get"))
}

/// Op `exception_resolve`. Mark resolved.
pub fn resolve(_ctx: &Ctx, _req: NoteReq) -> ApiResult<ExceptionSummary> {
    Err(ApiError::NotImplemented("exception_resolve"))
}

/// Op `exception_dismiss`. Dismiss; stays dismissed across regeneration.
pub fn dismiss(_ctx: &Ctx, _req: NoteReq) -> ApiResult<ExceptionSummary> {
    Err(ApiError::NotImplemented("exception_dismiss"))
}

/// Op `exception_snooze`. Hide until a date.
pub fn snooze(_ctx: &Ctx, _req: SnoozeReq) -> ApiResult<ExceptionSummary> {
    Err(ApiError::NotImplemented("exception_snooze"))
}

/// Op `exception_note`. Set the owner's note.
pub fn note(_ctx: &Ctx, _req: NoteReq) -> ApiResult<ExceptionSummary> {
    Err(ApiError::NotImplemented("exception_note"))
}

/// Op `exception_reopen`. Return to open.
pub fn reopen(_ctx: &Ctx, _req: IdReq) -> ApiResult<ExceptionSummary> {
    Err(ApiError::NotImplemented("exception_reopen"))
}

/// Recompute exception cases, upserting on `fingerprint` so status, notes and snoozes survive.
/// Cases whose condition cleared become resolved. Called by `pipeline::after_import`.
pub fn regenerate(_conn: &rusqlite::Connection, _business_id: i64) -> ApiResult<usize> {
    Err(ApiError::NotImplemented("exceptions.regenerate"))
}
