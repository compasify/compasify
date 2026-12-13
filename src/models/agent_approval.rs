use laravel::db;
use serde::Serialize;

#[derive(db::FromRow)]
pub(crate) struct PolicyRow {
    pub agent_account_id: i64,
    pub mode: i16,
    pub version: i64,
}

#[derive(db::FromRow)]
pub(crate) struct ControlRow {
    pub state: String,
}

#[derive(db::FromRow)]
pub(crate) struct ApprovalRow {
    pub id: i64,
    pub run_id: i64,
    pub issue_id: i64,
    pub requesting_user_id: i64,
    pub sponsor_id: i64,
    pub action_kind: String,
    pub payload_digest: String,
    pub issue_revision: String,
    pub project_policy_version: i64,
    pub agent_policy_version: i64,
    pub state: String,
    pub version: i64,
    pub expires_at: i64,
    pub reviewer_id: Option<i64>,
    pub decision_reason: Option<String>,
}

#[derive(db::FromRow, Serialize)]
pub(crate) struct PolicyView {
    pub agent_account_id: i64,
    pub action_kind: String,
    pub mode: i16,
    pub version: i64,
}
