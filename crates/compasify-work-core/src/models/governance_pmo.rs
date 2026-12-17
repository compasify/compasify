use laravel::model::model;
use laravel::time::{Timestamp, civil::Date};

#[model]
pub struct AttachmentVersion {
    pub id: u64,
    pub attachment_id: u64,
    #[default]
    pub version_number: i32,
    #[default]
    pub storage_disk: String,
    pub storage_path: String,
    pub filename: String,
    pub mime_type: String,
    #[default]
    pub size_bytes: i64,
    pub uploaded_by: Option<u64>,
    pub notes: Option<String>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct AttachmentAnnotation {
    pub id: u64,
    pub attachment_id: u64,
    #[default]
    pub version_number: i32,
    pub author_id: Option<u64>,
    pub parent_annotation_id: Option<u64>,
    #[default]
    pub x_pct: f64,
    #[default]
    pub y_pct: f64,
    pub page_number: Option<i32>,
    pub timestamp_ms: Option<i64>,
    pub body: String,
    #[default]
    pub status: String,
    pub resolved_by: Option<u64>,
    pub resolved_at: Option<Timestamp>,
    pub converted_issue_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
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
    #[default]
    pub status: String,
    #[default]
    pub current_stage: i32,
    pub auto_transition_status_id: Option<u64>,
    pub due_at: Option<Timestamp>,
    pub decided_at: Option<Timestamp>,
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
    #[default]
    pub rule_mode: String,
    #[default]
    pub quorum_count: i32,
    #[default]
    pub status: String,
    pub decided_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct ApprovalDecision {
    pub id: u64,
    pub approval_stage_id: u64,
    pub reviewer_id: u64,
    #[default]
    pub decision: String,
    pub comment: Option<String>,
    pub decided_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct ProjectLifecycleStage {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub name: String,
    #[default]
    pub stage_order: i32,
    #[default]
    pub is_gate: bool,
    #[default]
    pub status: String,
    #[default]
    pub gate_status: String,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
    pub owner_id: Option<u64>,
    pub approval_request_id: Option<u64>,
    pub notes: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct RaidItem {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    #[default]
    pub kind: String,
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub probability: i32,
    #[default]
    pub impact: i32,
    #[default]
    pub risk_score: i32,
    #[default]
    pub status: String,
    pub mitigation_plan: Option<String>,
    pub contingency_plan: Option<String>,
    pub owner_id: Option<u64>,
    pub linked_issue_id: Option<u64>,
    pub due_date: Option<Date>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ProjectMeeting {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub title: String,
    pub series_key: Option<String>,
    pub scheduled_at: Timestamp,
    #[default]
    pub duration_minutes: i32,
    #[default]
    pub status: String,
    pub location_url: Option<String>,
    pub notes: Option<String>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct MeetingAgendaItem {
    pub id: u64,
    pub meeting_id: u64,
    #[default]
    pub position: i32,
    pub title: String,
    #[default]
    pub duration_minutes: i32,
    #[default]
    pub item_kind: String,
    pub notes: Option<String>,
    pub linked_issue_id: Option<u64>,
    pub linked_page_id: Option<u64>,
    pub assignee_id: Option<u64>,
    #[default]
    pub is_completed: bool,
    pub carried_over_from_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
