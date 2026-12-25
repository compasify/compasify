use laravel::event::Event;
use laravel::queue::Queueable;

use crate::support::provenance::ActorType;

#[derive(Clone, Debug, Event, Queueable)]
#[event(broadcast(private = "projects.{project_id}.board"))]
pub struct BoardCardMoved {
    pub project_id: u64,
    // Board subscribers have project access, not necessarily access to this issue.
    #[event(skip)]
    pub issue_id: u64,
    #[event(skip)]
    pub issue_key: String,
    #[event(skip)]
    pub status_id: u64,
    #[event(skip)]
    pub sprint_id: Option<u64>,
    #[event(skip)]
    pub rank: String,
    #[event(skip)]
    pub actor_id: u64,
}

/// Issues of a project were created, edited or removed. It names no issue, because people who can open the
/// project may not be allowed to see the issue that changed.
#[derive(Clone, Debug, Event, Queueable)]
#[event(broadcast(private = "projects.{project_id}.board"))]
pub struct ProjectIssuesChanged {
    pub project_id: u64,
}

#[derive(Clone, Debug, Event, Queueable)]
#[event(broadcast(private = "projects.{project_id}.board"))]
pub struct SprintUpdated {
    pub project_id: u64,
    pub sprint_id: u64,
    pub state: String,
    pub action: String,
    pub actor_id: u64,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct ReleasePublished {
    pub version_id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub version_name: String,
    pub actor_id: u64,
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
#[event(broadcast(private = "bulk-jobs.{job_id}"))]
pub struct BulkJobProgressUpdated {
    pub job_id: u64,
    pub status: String,
    pub total_count: i32,
    pub processed_count: i32,
    pub succeeded_count: i32,
    pub failed_count: i32,
}
