use laravel::model::model;
use laravel::time::Timestamp;

#[model]
pub struct IssueWebLink {
    pub id: u64,
    pub issue_id: u64,
    pub url: String,
    pub title: String,
    pub created_by: u64,
    #[default]
    pub created_at: Timestamp,
}
