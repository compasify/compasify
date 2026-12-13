//! Connector jobs carry only their run/generation IDs. After loading the immutable
//! run, call this worker with a trusted source, not with arbitrary queued payloads.
use async_trait::async_trait;
use integration_sync::{Decision, Node};

use crate::actions::sync::{self, Domain, Lease, Request, Step};
use crate::models::SyncCheckpoint;

/// A source must provide a resumable token for the exact prefix through this item.
/// Missing permissions, an incomplete page or an unresolved required reference
/// must never be interpreted as end-of-stream.
pub enum Delivery {
    Item { node: Node, cursor: String },
    Incomplete,
    VerifiedEnd,
}

#[async_trait]
pub trait Source: Sync {
    async fn next(&self, request: &Request, checkpoint: &SyncCheckpoint) -> laravel::Result<Delivery>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Item(Decision),
    Paused,
    Completed,
}

/// Bounded work per invocation. The network read is *between* transactions; both
/// pre-fetch and apply revalidate the actor, connection, revision and lease.
pub async fn advance(lease: &Lease, source: &impl Source, domain: &impl Domain) -> laravel::Result<Progress> {
    let point = sync::checkpoint(lease).await?;
    match source.next(&lease.request, &point).await? {
        Delivery::Item { node, cursor } => {
            let position = point.position.checked_add(1).ok_or_else(|| laravel::abort(409))?;
            let step = Step {
                node: &node,
                cursor: &cursor,
                position,
            };
            let decision = sync::apply(domain, lease, &step).await?;
            Ok(Progress::Item(decision))
        }
        Delivery::Incomplete => {
            sync::stop(lease, point.position, false).await?;
            Ok(Progress::Paused)
        }
        Delivery::VerifiedEnd => {
            sync::stop(lease, point.position, true).await?;
            Ok(Progress::Completed)
        }
    }
}
