use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::Value;

#[model]
pub struct ProjectMemory {
    pub id: u64,
    pub project_id: u64,
    pub author_id: Option<u64>,
    pub category: String,
    pub content: String,
    pub source_ref: String,
    pub confidence: i32,
    pub version: i32,
    pub state: String,
    pub pinned: bool,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct MemoryRevision {
    pub id: u64,
    pub project_memory_id: u64,
    pub actor_id: Option<u64>,
    pub version: i32,
    pub snapshot: Json<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
