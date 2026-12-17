use laravel::model::model;
use serde_json::Value;

#[model]
pub struct PublicBoard {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    pub board_mode: String,
    #[default]
    pub is_published: bool,
    #[serde(skip_serializing)]
    pub password_hash: Option<String>,
    #[default]
    pub branding_config: Value,
    #[default]
    pub allow_upvotes: bool,
    #[default]
    pub allow_comments: bool,
    #[default]
    pub allow_intake: bool,
    pub created_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[model]
pub struct PublicBoardInteraction {
    pub id: u64,
    pub public_board_id: u64,
    pub issue_id: u64,
    pub kind: String,
    pub emoji: Option<String>,
    pub author_name: Option<String>,
    pub author_email: Option<String>,
    pub body: Option<String>,
    #[default]
    pub is_approved: bool,
    pub fingerprint: Option<String>,
    pub created_at: laravel::time::Timestamp,
}
