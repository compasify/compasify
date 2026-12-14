//! Independent, read-only profiles. A completed scan describes a bounded
//! projection of one selected scope, not a cutover or write capability.
mod columns;
mod container;
mod hierarchy;
mod json;
mod transport;

pub mod asana;
pub mod clickup;
pub mod monday;
pub mod openproject;
pub mod plane;
pub mod trello;
pub mod youtrack;

#[cfg(test)]
pub(crate) mod fixture;

use async_trait::async_trait;
use integration_sync::{Capabilities, Page, Visibility};
use std::collections::BTreeSet;
use std::time::Duration;
pub use transport::{Reader, Site};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Configuration,
    Destination,
    Permission,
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
            Self::Permission => "permission",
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

pub type Result<T> = std::result::Result<T, Failure>;

#[async_trait]
pub trait Gate: Send + Sync {
    async fn allowed(&self) -> bool;
}

#[async_trait]
pub trait Adapter: Send + Sync {
    fn site(&self) -> Result<Site>;
    async fn acquire(&self, reader: &mut Reader<'_>) -> Result<Page>;

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            read: true,
            write: false,
        }
    }

    async fn scan(&self, gate: &dyn Gate) -> Result<Page>
    where
        Self: Sized,
    {
        let mut reader = Reader::new(self.site()?, gate)?;
        tokio::time::timeout(Duration::from_secs(120), stable(self, &mut reader))
            .await
            .map_err(|_| Failure::Timeout)?
    }
}

async fn stable(adapter: &dyn Adapter, reader: &mut Reader<'_>) -> Result<Page> {
    if !adapter.capabilities().read || adapter.capabilities().write {
        return Err(Failure::Unsupported);
    }
    reader.check().await?;
    let page = adapter.acquire(reader).await?;
    validate(&page)?;
    reader.check().await?;
    let second = adapter.acquire(reader).await?;
    reader.check().await?;
    if page != second {
        return Err(Failure::Inconsistent);
    }
    Ok(page)
}

fn validate(page: &Page) -> Result<()> {
    if !page.complete || !page.unresolved.is_empty() || page.next_cursor.is_some() {
        return Err(Failure::Inconsistent);
    }
    if page.nodes.is_empty() || page.nodes.len() > 10_000 || page.edges.len() > 50_000 {
        return Err(Failure::Limit);
    }
    let mut ids = BTreeSet::new();
    for node in &page.nodes {
        if node.visibility != Visibility::Public {
            return Err(Failure::Permission);
        }
        // The ledger stores PostgreSQL timestamptz. Rounding a finer source
        // clock would let an equal-clock edit look newer on a later scan.
        if node
            .updated_at
            .is_some_and(|at| at.as_nanosecond() < 0 || at.subsec_nanosecond() % 1000 != 0)
        {
            return Err(Failure::Invalid);
        }
        if !node.key.valid() || node.version.trim().is_empty() || !ids.insert(&node.key) {
            return Err(Failure::Inconsistent);
        }
    }
    if page
        .edges
        .iter()
        .any(|edge| !ids.contains(&edge.from) || !ids.contains(&edge.to) || edge.relation.trim().is_empty())
    {
        return Err(Failure::Inconsistent);
    }
    Ok(())
}
