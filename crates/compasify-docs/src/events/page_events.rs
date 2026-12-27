use laravel::event::Event;
use laravel::queue::Queueable;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::support::provenance::ActorType;

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageContentSynced {
    pub page_id: u64,
    pub actor_id: u64,
    pub actor_name: String,
    pub title: String,
    pub content_version: i32,
    pub updated_at: Timestamp,
    pub content_json: Option<Value>,
    pub requires_refresh: bool,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageDesignEdited {
    pub page_id: u64,
    pub actor_id: u64,
    pub actor_name: String,
    /// The browser tab or tool the edit came from.
    pub client: Option<String>,
    pub version: i32,
    /// What changed since the version before. Left out when it is too large to send.
    pub ops: Option<Value>,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageInterfaceSaved {
    pub page_id: u64,
    pub actor_id: u64,
    pub actor_name: String,
    /// The browser tab that saved it. Restoring a version has none.
    pub client: Option<String>,
    pub version: i32,
}

/// The people who have an interface design open have something new to read.
#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageInterfaceRoomChanged {
    pub page_id: u64,
    pub room: String,
    pub sender: String,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageMetadataUpdated {
    pub page_id: u64,
    pub actor_id: u64,
    pub change: String,
    pub is_locked: bool,
    pub access: String,
    pub archived: bool,
    pub view_props: Value,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageCommentChanged {
    pub page_id: u64,
    pub comment_id: u64,
    pub actor_id: u64,
    pub action: String,
    pub anchor_id: Option<String>,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "doc-imports.{batch_id}"))]
pub struct DocImportProgress {
    pub batch_id: u64,
    pub status: String,
    pub processed_pages: i32,
    pub total_pages: i32,
    pub created_count: i32,
    pub updated_count: i32,
    pub skipped_count: i32,
    pub warnings: Value,
    pub summary: Option<Value>,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageCrdtDeltaBroadcast {
    pub page_id: u64,
    pub actor_id: u64,
    pub actor_name: String,
    pub update_b64: String,
    pub content_version: i32,
    pub updated_at: Timestamp,
    pub reset: bool,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageAwarenessBroadcast {
    pub page_id: u64,
    pub actor_id: u64,
    pub awareness_b64: String,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageSyncedBlockUpdated {
    pub page_id: u64,
    pub sync_group_id: String,
    pub source_page_id: u64,
    pub content_version: i32,
    pub content_json: Value,
    pub actor_id: u64,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "spaces.{space_id}"))]
pub struct PageDatabaseUpdated {
    pub space_id: u64,
    pub database_id: u64,
    pub actor_id: u64,
    pub action: String,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "pages.{page_id}"))]
pub struct PageChangeRequestUpdated {
    pub page_id: u64,
    pub change_request_id: u64,
    pub status: String,
    pub actor_id: u64,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "change-requests.{change_request_id}"))]
pub struct ChangeRequestCrdtDeltaBroadcast {
    pub change_request_id: u64,
    pub page_id: u64,
    pub actor_id: u64,
    pub update_b64: String,
    pub draft_version: i32,
    pub reset: bool,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct PageCreated {
    pub page_id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub project_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub origin_rule_id: Option<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct PageUpdated {
    pub page_id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub project_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub updated_fields: Vec<String>,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub origin_rule_id: Option<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct PagePublished {
    pub page_id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub project_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub version_number: i32,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub origin_rule_id: Option<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct PageCommented {
    pub page_id: u64,
    pub comment_id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub project_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub origin_rule_id: Option<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct PageApprovalRequested {
    pub page_id: u64,
    pub approval_id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub project_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub reviewer_ids: Vec<u64>,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub origin_rule_id: Option<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct PageApproved {
    pub page_id: u64,
    pub approval_id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub project_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub origin_rule_id: Option<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct PageVerifiedExpired {
    pub page_id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub project_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub origin_rule_id: Option<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct PageStaleDetected {
    pub page_id: u64,
    pub organization_id: u64,
    pub space_id: u64,
    pub project_id: Option<u64>,
    pub title: String,
    pub slug: String,
    pub days_since_updated: i64,
    pub rule_id: Option<u64>,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub origin_rule_id: Option<u64>,
    pub automation_depth: u8,
}
