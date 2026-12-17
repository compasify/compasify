use laravel::model::model;
use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CustomerTier {
    Enterprise,
    #[default]
    Growth,
    Starter,
    Prospect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryIdeaStatus {
    ParkingLot,
    #[default]
    Discovery,
    Prioritized,
    InDelivery,
    Shipped,
    Archived,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ScoringModel {
    #[default]
    Rice,
    Wsjf,
    Ice,
    Custom,
}

#[model]
pub struct CustomerAccount {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub domain: Option<String>,
    #[default]
    pub tier: CustomerTier,
    #[default]
    pub arr_cents: i64,
    #[default]
    pub currency_code: String,
    pub external_source: Option<String>,
    pub external_id: Option<String>,
    pub owner_id: Option<u64>,
    #[default]
    pub metadata: Value,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[model]
pub struct DiscoveryIdea {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub status: DiscoveryIdeaStatus,
    #[default]
    pub scoring_model: ScoringModel,
    #[default]
    pub reach: f64,
    #[default]
    pub impact: f64,
    #[default]
    pub confidence: f64,
    #[default]
    pub effort: f64,
    #[default]
    pub computed_score: f64,
    #[default]
    pub custom_scores: Value,
    pub promoted_issue_id: Option<u64>,
    #[default]
    pub linked_issue_ids: Value,
    #[default]
    pub votes_count: i32,
    pub created_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

impl DiscoveryIdea {
    pub fn compute_score(model: ScoringModel, reach: f64, impact: f64, confidence: f64, effort: f64) -> f64 {
        let safe_effort = effort.max(0.1);
        let raw = match model {
            ScoringModel::Rice => (reach * impact * confidence) / safe_effort,
            ScoringModel::Wsjf => (reach + impact + confidence) / safe_effort,
            ScoringModel::Ice => (impact * confidence * (10.0 / safe_effort).min(10.0)) / 10.0,
            ScoringModel::Custom => (reach * impact * confidence) / safe_effort,
        };
        (raw * 100.0).round() / 100.0
    }
}

#[model]
pub struct CustomerRequest {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub customer_account_id: Option<u64>,
    pub discovery_idea_id: Option<u64>,
    pub issue_id: Option<u64>,
    pub requester_name: Option<String>,
    pub requester_email: Option<String>,
    pub source: String,
    pub summary: String,
    #[default]
    pub impact_weight: i32,
    pub notified_at: Option<laravel::time::Timestamp>,
    pub created_by: Option<u64>,
    pub created_at: laravel::time::Timestamp,
}
