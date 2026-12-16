use std::future::Future;

use laravel::context;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

const CTX_ACTOR_TYPE: &str = "provenance.actor_type";
const CTX_CORRELATION_ID: &str = "provenance.correlation_id";
const CTX_ORIGIN_RULE_ID: &str = "provenance.origin_rule_id";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ActorType {
    #[default]
    Human,
    Agent,
    Automation,
    Sync,
}

impl ActorType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Agent => "agent",
            Self::Automation => "automation",
            Self::Sync => "sync",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "human" => Some(Self::Human),
            "agent" => Some(Self::Agent),
            "automation" => Some(Self::Automation),
            "sync" => Some(Self::Sync),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub actor_type: ActorType,
    pub correlation_id: String,
    pub origin_rule_id: Option<u64>,
}

pub fn generate_correlation_id() -> String {
    format!("corr_{}", laravel::str::random(24))
}

pub fn current_actor_type() -> ActorType {
    context::get::<String>(CTX_ACTOR_TYPE)
        .and_then(|s| ActorType::parse(&s))
        .unwrap_or(ActorType::Human)
}

pub fn current_correlation_id() -> Option<String> {
    context::get::<String>(CTX_CORRELATION_ID).filter(|s| !s.trim().is_empty())
}

pub fn set_correlation_id(id: &str) {
    context::add(CTX_CORRELATION_ID, id.to_owned());
}

pub fn ensure_correlation_id() -> String {
    if let Some(existing) = current_correlation_id() {
        return existing;
    }
    let fresh = generate_correlation_id();
    context::add(CTX_CORRELATION_ID, fresh.clone());
    fresh
}

pub fn current_origin_rule_id() -> Option<u64> {
    context::get::<String>(CTX_ORIGIN_RULE_ID).and_then(|s| s.parse::<u64>().ok())
}

pub fn current() -> Provenance {
    Provenance {
        actor_type: current_actor_type(),
        correlation_id: ensure_correlation_id(),
        origin_rule_id: current_origin_rule_id(),
    }
}

pub fn set(actor_type: ActorType, correlation_id: impl Into<String>, origin_rule_id: Option<u64>) {
    let corr = sanitize_correlation_id(&correlation_id.into()).unwrap_or_else(generate_correlation_id);
    context::add(CTX_ACTOR_TYPE, actor_type.as_str().to_owned());
    context::add(CTX_CORRELATION_ID, corr);
    match origin_rule_id {
        Some(id) => context::add(CTX_ORIGIN_RULE_ID, id.to_string()),
        None => context::forget(CTX_ORIGIN_RULE_ID),
    }
}

pub fn sanitize_correlation_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return None;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return None;
    }
    Some(trimmed.to_owned())
}

pub async fn with_provenance<F, T>(
    actor_type: ActorType,
    correlation_id: Option<String>,
    origin_rule_id: Option<u64>,
    fut: F,
) -> T
where
    F: Future<Output = T>,
{
    let prev_actor: Option<String> = context::get(CTX_ACTOR_TYPE);
    let prev_corr: Option<String> = context::get(CTX_CORRELATION_ID);
    let prev_rule: Option<String> = context::get(CTX_ORIGIN_RULE_ID);

    let corr = correlation_id
        .and_then(|c| sanitize_correlation_id(&c))
        .or_else(current_correlation_id)
        .unwrap_or_else(generate_correlation_id);
    set(actor_type, corr, origin_rule_id);

    let out = fut.await;

    match prev_actor {
        Some(v) => context::add(CTX_ACTOR_TYPE, v),
        None => context::forget(CTX_ACTOR_TYPE),
    }
    match prev_corr {
        Some(v) => context::add(CTX_CORRELATION_ID, v),
        None => context::forget(CTX_CORRELATION_ID),
    }
    match prev_rule {
        Some(v) => context::add(CTX_ORIGIN_RULE_ID, v),
        None => context::forget(CTX_ORIGIN_RULE_ID),
    }

    out
}
