use laravel::model::model;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a reviewer answers, and how a finished request ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approved,
    ChangesRequested,
    Rejected,
}

impl Verdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::ChangesRequested => "changes_requested",
            Self::Rejected => "rejected",
        }
    }
}

#[model]
pub struct ApprovalRequest {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub entity_type: String,
    pub entity_id: u64,
    pub title: String,
    pub description: Option<String>,
    pub requester_id: Option<u64>,
    /// `pending`, `approved`, `changes_requested`, `rejected`, `cancelled` or `superseded`.
    #[default]
    pub status: String,
    #[default]
    pub current_stage: i32,
    pub auto_transition_status_id: Option<u64>,
    pub due_at: Option<Timestamp>,
    pub decided_at: Option<Timestamp>,
    pub subject_revision: Option<String>,
    pub subject_hash: Option<String>,
    #[default]
    pub subject_meta: Value,
    #[default]
    pub exclusive: bool,
    /// Set when an approval no longer covers the item; the recorded result stays `approved`.
    pub invalidated_at: Option<Timestamp>,
    pub legacy_page_approval_id: Option<u64>,
    pub due_reminder_sent_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ApprovalStage {
    pub id: u64,
    pub approval_request_id: u64,
    #[default]
    pub stage_order: i32,
    pub name: String,
    /// `all`, `any` or `quorum`.
    #[default]
    pub rule_mode: String,
    #[default]
    pub quorum_count: i32,
    #[default]
    pub status: String,
    #[default]
    pub action: String,
    /// The step comes from an approval flow that does not leave the choice of reviewers to the
    /// sender, so the sender cannot approve it alone or weaken it.
    #[default]
    pub required_by_flow: bool,
    pub decided_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct ApprovalDecision {
    pub id: u64,
    pub approval_stage_id: u64,
    pub reviewer_id: u64,
    /// `pending`, a [`Verdict`], or `removed` / `handed_over`, which no longer count in the step.
    #[default]
    pub decision: String,
    pub comment: Option<String>,
    pub decided_at: Option<Timestamp>,
    /// `assigned`, or `override` when an administrator decided the step.
    #[default]
    pub origin: String,
    /// `submitter` or `flow`.
    #[default]
    pub picked_by: String,
    pub handed_over_from_id: Option<u64>,
    pub evidence: Option<Value>,
    #[default]
    pub created_at: Timestamp,
}

/// The flow chosen for one scope. Without a row the sender picks the reviewers.
#[model]
pub struct ApprovalFlow {
    pub id: u64,
    pub organization_id: u64,
    pub scope_type: String,
    pub scope_id: u64,
    pub preset: String,
    pub steps: Value,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Append-only history; decision rows are updated in place, so they can't tell what happened.
#[model]
pub struct ApprovalEvent {
    pub id: u64,
    pub approval_request_id: u64,
    pub approval_stage_id: Option<u64>,
    pub actor_id: Option<u64>,
    pub kind: String,
    #[default]
    pub payload: Value,
    #[default]
    pub created_at: Timestamp,
}
