use laravel::event::Event;
use laravel::time::Timestamp;
use serde_json::Value;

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
