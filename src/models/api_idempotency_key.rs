use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct ApiIdempotencyKey {
    pub id: u64,
    pub actor_scope: String,
    pub idempotency_key: String,
    pub method: String,
    pub path: String,
    pub request_hash: String,
    #[default]
    pub state: String,
    pub status_code: Option<i32>,
    pub response_content_type: Option<String>,
    pub response_body: Option<String>,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
