use laravel::model::model;
use serde_json::Value;

#[model]
pub struct ProjectTriageRule {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub name: String,
    #[default]
    pub is_active: bool,
    #[default]
    pub match_keywords: Value,
    pub match_source: Option<String>,
    pub default_assignee_id: Option<u64>,
    pub default_priority_id: Option<u64>,
    #[default]
    pub default_labels: Value,
    #[default]
    pub auto_accept: bool,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}
