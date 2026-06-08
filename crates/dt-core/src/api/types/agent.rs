//! Local AI investigator. Owner: package F.

use serde_json::Value;

use super::{Money, RecordRef, SourceRef};

dto! {
    #[derive(Copy, PartialEq, Eq)]
    pub enum Engine { Model, Rules }

    pub struct ModelInfo { pub name: String, pub size_bytes: Option<i64> }

    pub struct AgentStatus {
        pub installed: bool,
        pub running: bool,
        pub models: Vec<ModelInfo>,
        pub selected_model: Option<String>,
        pub engine: Engine,
        /// Plain statement of the extra memory a running model uses.
        pub memory_note: String,
    }

    #[ts(optional_fields = nullable)]
    pub struct InvestigationStartReq {
        pub business_id: i64,
        pub question: String,
        pub context: Option<RecordRef>,
        /// Default true; falls back to rules when no model is available.
        pub use_model: Option<bool>,
    }

    pub struct InvestigationStarted { pub investigation_id: i64, pub job_id: i64 }

    pub struct InvestigationIdReq { pub business_id: i64, pub investigation_id: i64 }

    #[derive(Copy, PartialEq, Eq)]
    pub enum InvestigationStatus { Running, Completed, Failed, Canceled }

    #[derive(Copy, PartialEq, Eq)]
    pub enum StepKind { Plan, Tool, Check, Conclusion }

    pub struct InvestigationStep {
        pub seq: i64,
        pub kind: StepKind,
        pub title: String,
        pub detail: Option<String>,
        pub tool: Option<String>,
        pub result_summary: Option<String>,
        pub at: String,
    }

    #[derive(Copy, PartialEq, Eq)]
    pub enum Confidence { High, Medium, Low }

    pub struct Citation { pub r#ref: RecordRef, pub label: String, pub sources: Vec<SourceRef> }

    pub struct Finding {
        pub seq: i64,
        pub statement: String,
        pub amount: Option<Money>,
        pub confidence: Confidence,
        pub citations: Vec<Citation>,
    }

    pub struct Alternative { pub explanation: String, pub why: String }

    /// A change the owner may approve. Nothing happens without `action_decide`.
    pub struct ProposedAction {
        pub label: String,
        pub description: String,
        pub op: String,
        #[ts(type = "unknown")]
        pub args: Value,
    }

    pub struct Investigation {
        pub id: i64,
        pub question: String,
        pub context: Option<RecordRef>,
        pub engine: Engine,
        pub model_name: Option<String>,
        pub status: InvestigationStatus,
        pub job_id: Option<i64>,
        pub steps: Vec<InvestigationStep>,
        pub answer: Option<String>,
        pub findings: Vec<Finding>,
        pub uncertainty: Vec<String>,
        pub alternatives: Vec<Alternative>,
        pub missing_data: Vec<String>,
        pub proposed_action: Option<ProposedAction>,
        pub started_at: String,
        pub finished_at: Option<String>,
    }

    pub struct InvestigationSummary {
        pub id: i64,
        pub question: String,
        pub context: Option<RecordRef>,
        pub status: InvestigationStatus,
        pub started_at: String,
    }

    #[ts(optional_fields = nullable)]
    pub struct SuggestedQuestionsReq { pub business_id: i64, pub context: Option<RecordRef> }

    pub struct SuggestedQuestion { pub question: String, pub context: Option<RecordRef> }

    #[ts(optional_fields = nullable)]
    pub struct ActionProposeReq {
        pub business_id: i64,
        pub investigation_id: Option<i64>,
        /// Must be on the allow-list in `agent::validate`.
        pub op: String,
        #[ts(type = "unknown")]
        pub args: Value,
    }

    pub struct Proposal {
        pub decision: super::Decision,
        pub summary: String,
    }

    #[ts(optional_fields = nullable)]
    pub struct ActionDecideReq {
        pub business_id: i64,
        pub decision_id: i64,
        pub approve: bool,
        pub note: Option<String>,
    }

    pub struct AgentReleased { pub released: bool }
}
