use laravel::event::Event;
use laravel::queue::Queueable;

#[derive(Clone, Debug, Event, Queueable)]
#[event(broadcast(private = "issues.{issue_id}"))]
pub struct IssueCreated {
    pub issue_id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_key: String,
    pub summary: String,
    pub actor_id: u64,
    pub mentioned_user_ids: Vec<u64>,
    pub mentioned_team_ids: Vec<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
#[event(broadcast(private = "issues.{issue_id}"))]
pub struct IssueUpdated {
    pub issue_id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_key: String,
    pub actor_id: u64,
    pub updated_fields: Vec<String>,
    pub description_version: i32,
    pub assignee_changed: bool,
    pub mentioned_user_ids: Vec<u64>,
    pub mentioned_team_ids: Vec<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event, Queueable)]
#[event(broadcast(private = "issues.{issue_id}"))]
pub struct IssueCommented {
    pub issue_id: u64,
    pub comment_id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_key: String,
    pub actor_id: u64,
    pub excerpt: String,
    pub mentioned_user_ids: Vec<u64>,
    pub mentioned_team_ids: Vec<u64>,
    pub automation_depth: u8,
}

#[derive(Clone, Debug, Event)]
#[event(broadcast(private = "users.{user_id}"))]
pub struct UserNotificationCreated {
    pub user_id: u64,
    pub notification_id: u64,
    pub issue_id: Option<u64>,
    pub event_type: String,
    pub title: String,
    pub body: String,
    pub url: String,
    pub unread_count: i64,
}
