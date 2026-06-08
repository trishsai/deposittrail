//! Ollama over localhost only; started on demand, unloaded after use. Owner: package F.
//!
//! Use `ureq` from the workspace dependencies. Never contact a non-loopback address.

use serde_json::Value;

use crate::api::types::AgentStatus;
use crate::error::{ApiError, ApiResult};

pub const BASE_URL: &str = "http://127.0.0.1:11434";

pub fn status() -> ApiResult<AgentStatus> {
    Err(ApiError::NotImplemented("agent.status"))
}

pub fn chat(_model: &str, _messages: &[Value], _tools: &[Value]) -> ApiResult<Value> {
    Err(ApiError::NotImplemented("agent.chat"))
}

/// Unload the model, and stop the server if this process started it.
pub fn release() -> ApiResult<bool> {
    Err(ApiError::NotImplemented("agent.release"))
}
