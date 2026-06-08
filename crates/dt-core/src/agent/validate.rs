//! Reject anything a model says that the data does not support. Owner: package F.

use crate::api::types::Investigation;
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Ops an investigation may propose. Each still needs `action_decide` from the owner.
pub const PROPOSABLE_OPS: &[&str] = &[
    "match_approve",
    "match_reject",
    "bill_approve",
    "exception_note",
    "exception_resolve",
    "exception_snooze",
    "recurring_classify",
    "category_assign",
    "promise_record",
];

/// Every amount, date and citation must exist in the business's records.
pub fn check(_ctx: &Ctx, _business_id: i64, _investigation: &Investigation) -> ApiResult<()> {
    Err(ApiError::NotImplemented("agent.validate"))
}
