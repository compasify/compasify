//! Read-only GitHub.com: explicitly selected public repositories and Projects v2.
//! Never infer a project item from an issue number, or permission from a token.

mod graph;
mod scan;
mod transport;
mod wire;

use integration_sync::Page;
use serde::Deserialize;
use std::{collections::BTreeSet, time::Duration};

pub const KINDS: &[&str] = &[
    "repository",
    "issue",
    "label",
    "comment",
    "source_project",
    "project_item",
];

/// The host is not configurable. Do not derive Debug or Serialize on credentials.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub token: String,
    pub viewer_id: String,
    pub repository_ids: Vec<String>,
    pub project_ids: Vec<String>,
}

#[async_trait::async_trait]
pub trait Gate: Send + Sync {
    async fn allowed(&self) -> bool;
}

pub struct Client(Settings);

impl Client {
    pub fn new(mut settings: Settings) -> Result<Self> {
        let mut seen = BTreeSet::new();
        if !(1..=2048).contains(&settings.token.len())
            || !settings.token.bytes().all(|c| c.is_ascii_graphic())
            || !valid_id(&settings.viewer_id)
            || !seen.insert(&settings.viewer_id)
            || settings.repository_ids.is_empty()
            || settings.repository_ids.len() + settings.project_ids.len() > 16
            || settings
                .repository_ids
                .iter()
                .chain(&settings.project_ids)
                .any(|id| !valid_id(id) || !seen.insert(id))
        {
            return Err(Failure::Configuration);
        }
        settings.repository_ids.sort();
        settings.project_ids.sort();
        let client = Self(settings);
        if client.scope().len() > 256 {
            return Err(Failure::Configuration);
        }
        Ok(client)
    }

    pub fn instance(&self) -> String {
        "https://github.com".into()
    }

    pub fn scope(&self) -> String {
        format!(
            "viewer={};repos={};projects={}",
            self.0.viewer_id,
            self.0.repository_ids.join(","),
            self.0.project_ids.join(",")
        )
    }

    pub async fn scan(&self, gate: &dyn Gate) -> Result<Page> {
        tokio::time::timeout(Duration::from_secs(120), scan::acquire(self, gate, &transport::GitHub))
            .await
            .map_err(|_| Failure::Timeout)?
    }
}

// Opaque global IDs, not paths, display names or repository-local numbers.
// Excludes our scope separators and the reserved integration_sync path prefix.
fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_/+=".contains(&b))
}

type Result<T> = std::result::Result<T, Failure>;

/// Never return a URL, provider error message, principal, token or body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Configuration,
    Destination,
    Denied,
    Transport,
    Timeout,
    RetryLater,
    Unsupported,
    Invalid,
    Inconsistent,
    Limit,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Destination => "destination",
            Self::Denied => "permission",
            Self::Transport => "transport",
            Self::Timeout => "timeout",
            Self::RetryLater => "retry_later",
            Self::Unsupported => "unsupported_profile",
            Self::Invalid => "invalid_response",
            Self::Inconsistent => "unstable_inventory",
            Self::Limit => "source_limit",
        }
    }
}

#[cfg(test)]
mod tests;
