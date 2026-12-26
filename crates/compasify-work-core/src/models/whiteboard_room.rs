use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::User;

/// What people share on one whiteboard besides its items. The board belongs to a project or is a docs page.
#[model]
pub struct WhiteboardRoom {
    pub id: u64,
    pub organization_id: u64,
    pub whiteboard_id: Option<u64>,
    pub page_id: Option<u64>,
    pub timer_ends_at: Option<Timestamp>,
    /// What is left on a paused timer.
    pub timer_left_seconds: Option<i32>,
    pub private_by_id: Option<u64>,
    #[default]
    pub is_private: bool,
    /// The full items added during a private round, by id. The board itself only holds their outline until
    /// the round ends, so nothing else that reads the board can show them early.
    #[default]
    pub private_items: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct WhiteboardComment {
    pub id: u64,
    pub whiteboard_room_id: u64,
    pub parent_id: Option<u64>,
    pub author_id: u64,
    pub element_id: Option<String>,
    /// Where the pin is: from the corner of its item, or on the board itself.
    #[default]
    pub x: f64,
    #[default]
    pub y: f64,
    pub body: String,
    pub resolved_at: Option<Timestamp>,
    pub edited_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "author_id")]
    pub author: BelongsTo<User>,
}

#[model]
pub struct WhiteboardVoting {
    pub id: u64,
    pub whiteboard_room_id: u64,
    pub title: String,
    pub votes_each: i32,
    #[default]
    pub is_anonymous: bool,
    pub created_by_id: Option<u64>,
    pub ended_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct WhiteboardVote {
    pub id: u64,
    pub whiteboard_voting_id: u64,
    pub user_id: u64,
    pub element_id: String,
    pub count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[model]
pub struct WhiteboardVersion {
    pub id: u64,
    pub whiteboard_room_id: u64,
    pub saved_by_id: Option<u64>,
    pub elements_json: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "saved_by_id")]
    pub saved_by: BelongsTo<Option<User>>,
}
