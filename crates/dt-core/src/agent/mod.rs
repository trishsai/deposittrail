//! Local AI investigator. Tools are read-only; Rust computes money; changes need approval.
//!
//! Owner: package F.

use crate::api::types::{
    ActionDecideReq, ActionProposeReq, AgentReleased, AgentStatus, BusinessIdReq, Empty,
    Investigation, InvestigationIdReq, InvestigationStartReq, InvestigationStarted,
    InvestigationSummary, Proposal, SuggestedQuestion, SuggestedQuestionsReq,
};
use crate::context::Ctx;
use crate::error::{ApiError, ApiResult};

/// Op `agent_status`. Whether a local model runtime is installed, running and which models exist.
pub fn status(_ctx: &Ctx, _req: Empty) -> ApiResult<AgentStatus> {
    Err(ApiError::NotImplemented("agent_status"))
}

/// Op `investigation_start`. Start an investigation job (model or rules).
pub fn investigation_start(
    _ctx: &Ctx,
    _req: InvestigationStartReq,
) -> ApiResult<InvestigationStarted> {
    Err(ApiError::NotImplemented("investigation_start"))
}

/// Op `investigation_get`. Steps, findings, citations, uncertainty and proposed action.
pub fn investigation_get(_ctx: &Ctx, _req: InvestigationIdReq) -> ApiResult<Investigation> {
    Err(ApiError::NotImplemented("investigation_get"))
}

/// Op `investigation_list`. Past investigations.
pub fn investigation_list(_ctx: &Ctx, _req: BusinessIdReq) -> ApiResult<Vec<InvestigationSummary>> {
    Err(ApiError::NotImplemented("investigation_list"))
}

/// Op `suggested_questions`. Questions that fit a record or the business.
pub fn suggested_questions(
    _ctx: &Ctx,
    _req: SuggestedQuestionsReq,
) -> ApiResult<Vec<SuggestedQuestion>> {
    Err(ApiError::NotImplemented("suggested_questions"))
}

/// Op `action_propose`. Record a pending change; changes nothing.
pub fn action_propose(_ctx: &Ctx, _req: ActionProposeReq) -> ApiResult<Proposal> {
    Err(ApiError::NotImplemented("action_propose"))
}

/// Op `action_decide`. Owner approves (runs the op) or rejects. Logged.
pub fn action_decide(_ctx: &Ctx, _req: ActionDecideReq) -> ApiResult<Proposal> {
    Err(ApiError::NotImplemented("action_decide"))
}

/// Op `agent_release`. Unload the model and stop the runtime if the app started it.
pub fn release(_ctx: &Ctx, _req: Empty) -> ApiResult<AgentReleased> {
    Err(ApiError::NotImplemented("agent_release"))
}

pub mod ollama;
pub mod rules;
pub mod tools;
pub mod validate;
