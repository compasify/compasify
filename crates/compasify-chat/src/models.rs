use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ConversationKind {
    /// Anyone in the organization can read and join.
    Public,
    /// Only its members know it exists.
    Private,
    /// Follows who can see the project.
    Project,
    Direct,
    Group,
}

impl ConversationKind {
    pub fn is_channel(self) -> bool {
        matches!(self, Self::Public | Self::Private | Self::Project)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    Owner,
    Member,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotifyLevel {
    All,
    Mentions,
    None,
}

#[model]
pub struct ChatConversation {
    pub id: u64,
    pub organization_id: u64,
    pub kind: ConversationKind,
    #[default]
    pub name: String,
    #[default]
    pub topic: String,
    pub project_id: Option<u64>,
    /// The ids of the people of a direct conversation, so the same people always meet in the same one.
    pub people_key: Option<String>,
    #[default]
    pub last_seq: i64,
    #[default]
    pub last_change: i64,
    pub last_message_at: Option<Timestamp>,
    pub created_by_id: Option<u64>,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ChatMember {
    pub id: u64,
    pub conversation_id: u64,
    pub user_id: u64,
    #[default]
    pub role: ChatRole,
    #[default]
    pub last_read_seq: i64,
    #[default]
    pub notify: NotifyLevel,
    #[default]
    pub is_starred: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ChatMessage {
    pub id: u64,
    pub conversation_id: u64,
    pub author_id: Option<u64>,
    /// The message this one replies to; replies are never replied to themselves.
    pub parent_id: Option<u64>,
    pub seq: i64,
    pub change: i64,
    /// Chosen by the browser, so sending again after a lost answer does not make a second message.
    pub client_id: String,
    pub body: Value,
    #[default]
    pub plain_text: String,
    #[default]
    pub reply_count: i32,
    pub last_reply_at: Option<Timestamp>,
    pub edited_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub pinned_at: Option<Timestamp>,
    pub pinned_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ChatAttachment {
    pub id: u64,
    pub conversation_id: u64,
    pub message_id: Option<u64>,
    pub uploader_id: Option<u64>,
    pub filename: String,
    pub storage_disk: String,
    pub storage_path: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
