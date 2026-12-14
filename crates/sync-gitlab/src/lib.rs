//! Bounded GitLab.com Work Items pilot. No issue writes, hooks, smart commits or event dispatch.
//! Public visibility is proved by matching anonymous and authenticated projections, not by
//! assuming every non-confidential item in a readable namespace is public.

mod graph;
mod transport;
mod wire;

use std::collections::BTreeSet;
use std::time::Duration;

use integration_sync::Page;
use serde::Deserialize;

pub const KINDS: &[&str] = &["source_group", "source_project", "issue", "label", "comment"];
const SITE: &str = "https://gitlab.com";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Namespace {
    pub id: u64,
    pub full_path: String,
}

impl Namespace {
    fn valid(&self) -> bool {
        self.id != 0
            && self.full_path.len() <= 255
            && self.full_path.split('/').all(|part| {
                !part.is_empty()
                    && !matches!(part, "." | "..")
                    && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            })
    }

    fn gid(&self, group: bool) -> String {
        let kind = if group { "Group" } else { "Project" };
        format!("gid://gitlab/{kind}/{}", self.id)
    }
}

/// Deliberately not Debug or Serialize. Only the configured GitLab.com user and exact
/// project list may read. Paths are lookups corroborated by immutable numeric IDs.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub token: String,
    pub user_id: u64,
    pub group: Namespace,
    pub projects: Vec<Namespace>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Configuration,
    Destination,
    Permission,
    Transport,
    Timeout,
    RetryLater,
    Invalid,
    Unstable,
    Limit,
    Unsupported,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Destination => "destination",
            Self::Permission => "permission",
            Self::Transport => "transport",
            Self::Timeout => "timeout",
            Self::RetryLater => "retry_later",
            Self::Invalid => "invalid_response",
            Self::Unstable => "unstable_inventory",
            Self::Limit => "source_limit",
            Self::Unsupported => "unsupported_profile",
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;

#[async_trait::async_trait]
pub trait Gate: Send + Sync {
    async fn allowed(&self) -> bool;
}

pub struct Client(Settings);

impl Client {
    pub fn new(mut settings: Settings) -> Result<Self> {
        let mut paths = BTreeSet::new();
        let mut projects = BTreeSet::new();
        if settings.user_id == 0
            || !(1..=2048).contains(&settings.token.len())
            || !settings.token.bytes().all(|b| b.is_ascii_graphic())
            || !settings.group.valid()
            || !(1..=4).contains(&settings.projects.len())
            || settings.projects.iter().any(|project| {
                !project.valid()
                    || !projects.insert(project.id)
                    || !paths.insert(project.full_path.to_ascii_lowercase())
                    || project.full_path.rsplit_once('/').map(|(g, _)| g) != Some(settings.group.full_path.as_str())
            })
        {
            return Err(Failure::Configuration);
        }
        settings.projects.sort_by_key(|p| p.id);
        Ok(Self(settings))
    }

    pub fn instance(&self) -> String {
        SITE.to_owned()
    }

    pub fn scope(&self) -> String {
        let projects = self.0.projects.iter().map(|p| p.id.to_string()).collect::<Vec<_>>();
        format!(
            "user:{}/group:{}/projects:{}",
            self.0.user_id,
            self.0.group.id,
            projects.join(",")
        )
    }

    /// A mirror is a new full scan. No polling cursor survives an incomplete scan.
    pub async fn scan(&self, gate: &dyn Gate) -> Result<Page> {
        tokio::time::timeout(Duration::from_secs(120), async {
            transport::check(gate).await?;
            let http = transport::Http::pinned().await?;
            self.acquire(gate, &http).await
        })
        .await
        .map_err(|_| Failure::Timeout)?
    }

    async fn acquire(&self, gate: &dyn Gate, source: &dyn transport::Source) -> Result<Page> {
        let read = |authenticated| transport::Reader::new(&self.0, gate, source, authenticated);
        let page = graph::inventory(&read(true)).await?;
        if graph::inventory(&read(false)).await? != page {
            return Err(Failure::Permission);
        }
        if graph::inventory(&read(true)).await? != page {
            return Err(Failure::Unstable);
        }
        transport::check(gate).await?;
        Ok(page)
    }
}

#[cfg(test)]
mod tests;
