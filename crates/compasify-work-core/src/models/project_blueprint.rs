use laravel::model::model;
use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use compasify_core::models::ProjectTemplate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BlueprintStatus {
    #[default]
    Draft,
    Published,
}

#[model]
pub struct ProjectBlueprint {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub template: ProjectTemplate,
    pub status: BlueprintStatus,
    pub staging_data: Value,
    pub created_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}
