//! The only things an investigation can do: read `v_*` views and records. Owner: package F.
//!
//! Run queries on `Db::open_readonly` with a SQLite authorizer limited to the views.

use serde_json::Value;

use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

pub const TOOL_NAMES: &[&str] =
    &["query_view", "source_records", "match_group", "compare_fee_periods", "exception_cases"];

pub fn call(_ctx: &Ctx, _business_id: i64, _tool: &str, _args: &Value) -> ApiResult<Value> {
    Err(ApiError::NotImplemented("agent.tools"))
}
