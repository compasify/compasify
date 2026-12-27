use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use compasify_core::models::User;
use serde_json::Value;

/// What a message points at: issue keys and page addresses in its text, and issues made from it.
#[derive(Clone, Debug, Default)]
pub struct References {
    pub issue_keys: Vec<String>,
    pub issue_ids: Vec<u64>,
    pub page_ids: Vec<u64>,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Previews {
    pub issues: Vec<Value>,
    pub pages: Vec<Value>,
}

#[async_trait]
pub trait ChatHost: Send + Sync + 'static {
    /// Cards of the issues and pages this person may see. The others are left out without a word.
    async fn previews(&self, user: &User, organization_id: u64, wanted: &References) -> laravel::Result<Previews>;
}

struct FailClosedChatHost;

#[async_trait]
impl ChatHost for FailClosedChatHost {
    async fn previews(&self, _: &User, _: u64, _: &References) -> laravel::Result<Previews> {
        Err(laravel::abort_with(503, "ChatHost is not registered."))
    }
}

static HOST: OnceLock<Arc<dyn ChatHost>> = OnceLock::new();

pub fn register(host: Arc<dyn ChatHost>) {
    let _ = HOST.set(host);
}

pub fn current() -> &'static dyn ChatHost {
    HOST.get().map_or(&FailClosedChatHost, |host| host.as_ref())
}
