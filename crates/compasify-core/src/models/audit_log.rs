use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Organization, User};
use crate::support::provenance::ActorType;

#[model]
pub struct AuditLog {
    pub id: u64,
    pub organization_id: u64,
    pub actor_id: Option<u64>,
    #[default]
    pub actor_type: ActorType,
    pub correlation_id: Option<String>,
    pub category: String,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<i64>,
    pub summary: String,
    #[default]
    pub diff: Value,
    pub ip_address: Option<String>,
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to(foreign_key = "actor_id")]
    pub actor: BelongsTo<Option<User>>,
}
