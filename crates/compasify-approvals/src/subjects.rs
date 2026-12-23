//! How the engine reaches the items it approves.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use async_trait::async_trait;
use compasify_core::models::User;
use serde_json::Value;

use crate::engine::Target;
use crate::models::{ApprovalRequest, Verdict};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubjectRef {
    pub entity_type: String,
    pub entity_id: u64,
}

impl SubjectRef {
    pub fn new(entity_type: impl Into<String>, entity_id: u64) -> Self {
        Self {
            entity_type: entity_type.into(),
            entity_id,
        }
    }
}

/// Where an item's approval flow is configured, in the owning domain's own terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowScope {
    pub scope_type: &'static str,
    pub scope_id: u64,
}

#[derive(Clone, Debug)]
pub struct SubjectInfo {
    pub organization_id: u64,
    /// Stored on the request. Leave empty when the request must not follow a project's lifetime.
    pub project_id: Option<u64>,
    pub title: String,
    pub url: String,
}

/// The exact version of an item that reviewers are asked about.
#[derive(Clone, Debug, Default)]
pub struct Revision {
    pub revision: Option<String>,
    pub hash: Option<String>,
    pub meta: Value,
}

/// A change the owning domain may need to mirror on the item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Submitted,
    Finished(Verdict),
    Cancelled,
    Invalidated,
}

/// Something to tell people about, delivered after the change is committed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// These reviewers now have a step to decide.
    Requested { actor_id: u64, reviewer_ids: Vec<u64> },
    /// Someone decided a step; `outcome` is set when this also finished the request.
    Decided {
        actor_id: u64,
        verdict: Verdict,
        comment: Option<String>,
        overridden: bool,
        outcome: Option<Verdict>,
    },
    /// The request finished without a new decision, because the last reviewer it waited on was removed.
    Finished { actor_id: u64, outcome: Verdict },
    /// A reviewer passed their part to someone else.
    HandedOver {
        actor_id: u64,
        reviewer_id: u64,
        comment: Option<String>,
        /// Whether the step is the one being decided, so that the new reviewer can answer now.
        is_current: bool,
    },
    /// These reviewers have not answered, and the request is due within a day.
    DueSoon { reviewer_ids: Vec<u64> },
}

/// Implemented by the domain that owns an `entity_type`.
///
/// The engine calls `lock` before it locks the request, so every writer takes the item first.
#[async_trait]
pub trait ApprovalAdapter: Send + Sync + 'static {
    /// Whether an item can have only one open request; a new one supersedes it.
    fn exclusive(&self) -> bool;

    /// Whether reviewers may change their answer while their step is still open. Each answer stays
    /// in the request's history.
    fn allows_revision(&self) -> bool {
        false
    }

    /// Lock the item until the current transaction ends. Does nothing when the item is gone.
    async fn lock(&self, subject: &SubjectRef) -> laravel::Result<()>;

    async fn describe(&self, subject: &SubjectRef) -> laravel::Result<Option<SubjectInfo>>;

    /// Record the version being submitted. Runs after `lock`, so reload the item here.
    async fn capture(&self, subject: &SubjectRef, actor: &User) -> laravel::Result<Revision>;

    async fn can_view(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool>;

    async fn can_submit(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool>;

    async fn is_admin(&self, user: &User, subject: &SubjectRef) -> laravel::Result<bool>;

    /// Everyone for whom `is_admin` answers yes.
    async fn admin_ids(&self, subject: &SubjectRef) -> laravel::Result<Vec<u64>>;

    /// Where the item's approval flow is configured, if it can have one.
    async fn flow_scope(&self, _subject: &SubjectRef) -> laravel::Result<Option<FlowScope>> {
        Ok(None)
    }

    /// Why someone who can view the item still may not review it. Asked when reviewers are picked
    /// and again when they decide.
    async fn reviewer_refusal(&self, _user: &User, _target: Target<'_>) -> laravel::Result<Option<&'static str>> {
        Ok(None)
    }

    /// The ids of the requests this person may review as far as `reviewer_refusal` goes. Override to
    /// answer for many at once.
    async fn reviewable_requests(&self, user: &User, requests: &[&ApprovalRequest]) -> laravel::Result<HashSet<u64>> {
        let mut reviewable = HashSet::new();
        for request in requests {
            if self.reviewer_refusal(user, Target::Request(request)).await?.is_none() {
                reviewable.insert(request.id);
            }
        }
        Ok(reviewable)
    }

    /// `can_view` for a request that already exists. Override when a stored request can point
    /// somewhere its item is not.
    async fn can_view_request(&self, user: &User, request: &ApprovalRequest) -> laravel::Result<bool> {
        let subject = SubjectRef::new(request.entity_type.clone(), request.entity_id);
        self.can_view(user, &subject).await
    }

    /// The ids of the requests `can_view_request` allows. Override to answer for many at once.
    async fn viewable_requests(&self, user: &User, requests: &[&ApprovalRequest]) -> laravel::Result<HashSet<u64>> {
        let mut viewable = HashSet::new();
        for request in requests {
            if self.can_view_request(user, request).await? {
                viewable.insert(request.id);
            }
        }
        Ok(viewable)
    }

    /// Where a request is shown and answered. The item's own page unless overridden.
    fn review_url(&self, _request: &ApprovalRequest, item: &SubjectInfo) -> String {
        item.url.clone()
    }

    /// `is_admin` for a request that already exists.
    async fn administers_request(&self, user: &User, request: &ApprovalRequest) -> laravel::Result<bool> {
        let subject = SubjectRef::new(request.entity_type.clone(), request.entity_id);
        self.is_admin(user, &subject).await
    }

    /// Runs inside the engine's transaction; an error discards the whole operation. The item of a
    /// cancelled request may no longer exist.
    async fn apply(&self, request: &ApprovalRequest, change: &Change) -> laravel::Result<()>;

    /// Runs after commit; a failure is logged and never undoes the operation.
    async fn notify(&self, request: &ApprovalRequest, notice: &Notice) -> laravel::Result<()>;
}

static ADAPTERS: LazyLock<RwLock<HashMap<String, Arc<dyn ApprovalAdapter>>>> = LazyLock::new(RwLock::default);

pub fn register(entity_types: &[&str], adapter: Arc<dyn ApprovalAdapter>) {
    let mut adapters = ADAPTERS.write().unwrap_or_else(PoisonError::into_inner);
    for entity_type in entity_types {
        adapters.insert((*entity_type).to_owned(), Arc::clone(&adapter));
    }
}

pub fn adapter_for(entity_type: &str) -> Option<Arc<dyn ApprovalAdapter>> {
    ADAPTERS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(entity_type)
        .cloned()
}
