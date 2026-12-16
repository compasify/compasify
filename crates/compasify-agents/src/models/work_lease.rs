use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct WorkLease {
    pub id: u64,
    pub issue_id: u64,
    pub user_id: u64,
    #[serde(skip)]
    pub credential_digest: String,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
