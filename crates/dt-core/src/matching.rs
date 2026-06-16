//! Candidate generation, ranking, decisions and money-in routes. Only exact, unique, explicit-rule matches auto-confirm.
//!
//! Owner: package C.

use crate::api::types::{
    DecisionResult, DecisionUndoReq, MatchCorrectReq, MatchDecideReq, MatchSplitReq, RouteDetail,
    RouteGetReq, RouteList, RoutesListReq, RowPage, UnmatchedReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `routes_list`. Money-in routes, newest first.
pub fn routes_list(_ctx: &Ctx, _req: RoutesListReq) -> ApiResult<RouteList> {
    Err(ApiError::NotImplemented("routes_list"))
}

/// Op `route_get`. Full trail for one payout, deposit, sale or match group.
pub fn route_get(_ctx: &Ctx, _req: RouteGetReq) -> ApiResult<RouteDetail> {
    Err(ApiError::NotImplemented("route_get"))
}

/// Op `match_approve`. Owner approves a proposal; optionally learn a rule.
pub fn approve(_ctx: &Ctx, _req: MatchDecideReq) -> ApiResult<DecisionResult> {
    Err(ApiError::NotImplemented("match_approve"))
}

/// Op `match_reject`. Owner rejects a proposal; it is not proposed again.
pub fn reject(_ctx: &Ctx, _req: MatchDecideReq) -> ApiResult<DecisionResult> {
    Err(ApiError::NotImplemented("match_reject"))
}

/// Op `match_correct`. Replace the members of a match with the owner's choice.
pub fn correct(_ctx: &Ctx, _req: MatchCorrectReq) -> ApiResult<DecisionResult> {
    Err(ApiError::NotImplemented("match_correct"))
}

/// Op `match_split`. Split one match into several.
pub fn split(_ctx: &Ctx, _req: MatchSplitReq) -> ApiResult<DecisionResult> {
    Err(ApiError::NotImplemented("match_split"))
}

/// Op `decision_undo`. Reverse a decision using its stored before-state.
pub fn undo(_ctx: &Ctx, _req: DecisionUndoReq) -> ApiResult<DecisionResult> {
    Err(ApiError::NotImplemented("decision_undo"))
}

/// Op `unmatched_list`. Records on one side with no confirmed match.
pub fn unmatched(_ctx: &Ctx, _req: UnmatchedReq) -> ApiResult<RowPage> {
    Err(ApiError::NotImplemented("unmatched_list"))
}

/// Generate and rank proposals; auto-confirm only unique, exact, explicit-rule matches.
/// Idempotent through `match_groups.proposal_key`; never changes an owner's decision.
/// Called by `pipeline::after_import`.
pub fn run(_conn: &rusqlite::Connection, _business_id: i64) -> ApiResult<usize> {
    Err(ApiError::NotImplemented("matching.run"))
}

/// Drop or supersede matches that refer to records about to be deleted (import undo).
/// `match_members` has no foreign key to the records, so this must be called first.
pub fn forget_records(
    _conn: &rusqlite::Connection,
    _business_id: i64,
    _records: &[crate::api::types::RecordRef],
) -> ApiResult<usize> {
    Err(ApiError::NotImplemented("matching.forget_records"))
}

/// Rows for the Unexplained, Explained and Payout row sets, called by `transactions::rows_query`. Keeping this next to
/// the figure it explains keeps the two equal.
pub fn rows(
    _conn: &rusqlite::Connection,
    _req: &crate::api::types::RowsQueryReq,
) -> ApiResult<crate::api::types::RowPage> {
    Err(ApiError::NotImplemented("matching.rows"))
}
