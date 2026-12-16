use laravel::db::Json as DbJson;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Organization, Page, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AiConfigScope {
    #[default]
    System,
    Organization,
}

impl AiConfigScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Organization => "organization",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "system" => Some(Self::System),
            "organization" => Some(Self::Organization),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    #[default]
    Openai,
    Anthropic,
    Ollama,
    Vllm,
    OpenaiCompatible,
}

impl AiProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
            Self::Ollama => "ollama",
            Self::Vllm => "vllm",
            Self::OpenaiCompatible => "openai_compatible",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "openai" => Some(Self::Openai),
            "anthropic" => Some(Self::Anthropic),
            "ollama" => Some(Self::Ollama),
            "vllm" => Some(Self::Vllm),
            "openai_compatible" => Some(Self::OpenaiCompatible),
            _ => None,
        }
    }

    pub fn supports_local_endpoint(&self) -> bool {
        matches!(self, Self::Ollama | Self::Vllm | Self::OpenaiCompatible)
    }
}

/// Chunk metadata and embedding dimensions for semantic + hybrid docs search.
/// Vector payloads (`embedding DOUBLE PRECISION[]` and conditional `embedding_vec vector`)
/// are read and written via typed SQL queries in `services::page_ai`.
#[model]
pub struct PageEmbedding {
    pub id: u64,
    pub organization_id: u64,
    pub page_id: u64,
    pub chunk_index: i32,
    pub heading_anchor: Option<String>,
    #[default]
    pub heading_path: String,
    pub chunk_text: String,
    pub content_hash: String,
    #[default]
    pub embedding_dim: i32,
    pub model_name: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub page: BelongsTo<Page>,
}

#[model]
pub struct AiProviderConfig {
    pub id: u64,
    pub organization_id: Option<u64>,
    #[default]
    pub scope: AiConfigScope,
    #[default]
    pub enabled: bool,
    #[default]
    pub provider: AiProviderKind,
    pub base_url: Option<String>,
    pub chat_model: Option<String>,
    pub embedding_model: Option<String>,
    #[serde(skip)]
    pub api_key_ciphertext: Option<String>,
    #[default]
    pub allow_local_endpoint: bool,
    #[default]
    pub ssrf_allowlist: DbJson<Vec<String>>,
    pub updated_by_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Option<Organization>>,
    #[belongs_to(foreign_key = "updated_by_id")]
    pub updated_by: BelongsTo<Option<User>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiProviderConfigSummary {
    pub scope: String,
    pub organization_id: Option<u64>,
    pub enabled: bool,
    pub provider: String,
    pub base_url: Option<String>,
    pub chat_model: Option<String>,
    pub embedding_model: Option<String>,
    pub has_api_key: bool,
    pub allow_local_endpoint: bool,
    pub ssrf_allowlist: Vec<String>,
    pub updated_at: Option<Timestamp>,
}

impl AiProviderConfig {
    pub fn has_api_key(&self) -> bool {
        self.api_key_ciphertext.as_deref().is_some_and(|s| !s.trim().is_empty())
    }

    pub fn to_summary(&self) -> AiProviderConfigSummary {
        AiProviderConfigSummary {
            scope: self.scope.as_str().to_owned(),
            organization_id: self.organization_id,
            enabled: self.enabled,
            provider: self.provider.as_str().to_owned(),
            base_url: self.base_url.clone(),
            chat_model: self.chat_model.clone(),
            embedding_model: self.embedding_model.clone(),
            has_api_key: self.has_api_key(),
            allow_local_endpoint: self.allow_local_endpoint,
            ssrf_allowlist: self.ssrf_allowlist.0.clone(),
            updated_at: Some(self.updated_at),
        }
    }

    pub fn default_summary(scope: AiConfigScope, organization_id: Option<u64>) -> AiProviderConfigSummary {
        AiProviderConfigSummary {
            scope: scope.as_str().to_owned(),
            organization_id,
            enabled: false,
            provider: AiProviderKind::Openai.as_str().to_owned(),
            base_url: None,
            chat_model: None,
            embedding_model: None,
            has_api_key: false,
            allow_local_endpoint: false,
            ssrf_allowlist: Vec::new(),
            updated_at: None,
        }
    }
}
