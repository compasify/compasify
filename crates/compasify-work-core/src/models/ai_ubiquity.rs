use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::Value;

#[model]
pub struct WorkspaceSemanticIndex {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub entity_type: String,
    pub entity_id: u64,
    pub title: String,
    pub content_text: String,
    #[default]
    pub embedding_vector: Value,
    #[default]
    pub provider: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ProjectAiBudget {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    #[default]
    pub monthly_token_limit: i64,
    #[default]
    pub tokens_used: i64,
    #[default]
    pub max_requests_per_hour: i32,
    #[default]
    pub requests_this_hour: i32,
    #[default]
    pub provider: String,
    #[default]
    pub model_name: String,
    #[default]
    pub is_enabled: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AiAutofillResult {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_id: u64,
    pub field_key: String,
    pub prompt_template: String,
    pub generated_value: String,
    #[default]
    pub tokens_used: i32,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct AgentSession {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_id: u64,
    pub agent_user_id: Option<u64>,
    #[default]
    pub status: String,
    pub current_step: Option<String>,
    #[default]
    pub steps_log: Value,
    #[default]
    pub tokens_used: i64,
    #[default]
    pub started_at: Timestamp,
    pub completed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ExternalMcpServer {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub endpoint_url: String,
    #[default]
    pub auth_mode: String,
    #[default]
    pub allowed_tools: Value,
    #[default]
    pub require_approval: bool,
    #[default]
    pub is_enabled: bool,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AgenticMarkdownWorkflow {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub name: String,
    pub page_id: Option<u64>,
    pub markdown_spec: String,
    #[default]
    pub read_only_default: bool,
    #[default]
    pub require_approval_for_writes: bool,
    #[default]
    pub is_active: bool,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Whiteboard {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub title: String,
    #[default]
    pub elements_json: Value,
    #[default]
    pub viewport_json: Value,
    #[default]
    pub version: i32,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct OfflineSyncReceipt {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub idempotency_key: String,
    pub operation_kind: String,
    #[default]
    pub response_json: Value,
    #[default]
    pub created_at: Timestamp,
}

/// Deterministic 64-dim bag-of-trigrams + token hashed unit vector for air-gapped local semantic search
/// & real-time duplicate detection (works with zero external API keys, and seamlessly accepts BYOK/Ollama vectors).
pub fn compute_local_embedding(text: &str) -> Vec<f64> {
    const DIMS: usize = 64;
    let mut vec = vec![0.0f64; DIMS];
    let lowered = text.to_lowercase();
    for token in lowered.split(|c: char| !c.is_alphanumeric()).filter(|t| t.len() >= 2) {
        let mut h: u64 = 14695981039346656037;
        for b in token.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(1099511628211);
        }
        vec[(h as usize) % DIMS] += 1.0;
        // Also hash character trigrams for fuzzy morphological matching
        let bytes = token.as_bytes();
        if bytes.len() >= 3 {
            for win in bytes.windows(3) {
                let mut gh: u64 = 2166136261;
                for b in win {
                    gh ^= u64::from(*b);
                    gh = gh.wrapping_mul(16777619);
                }
                vec[(gh as usize) % DIMS] += 0.35;
            }
        }
    }
    let norm = vec.iter().map(|x| x * x).sum::<f64>().sqrt();
    if norm > 0.0 {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

pub fn cosine_similarity(a: &[f64], b: &[f64]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 { 0.0 } else { dot / denom }
}
