use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use compasify_core::models::{Project, User};
use compasify_richtext::tiptap::ExtractedMentions;
use laravel::http::Request;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::Page;

#[derive(Clone, Debug)]
pub struct ResolvedIssueRef {
    pub id: u64,
    pub key: String,
    pub summary: String,
}

#[derive(Clone, Debug)]
pub struct CreateIssueFromDocRequest {
    pub project: Project,
    pub reporter: User,
    pub issue_type_id: Option<u64>,
    pub priority_id: Option<u64>,
    pub summary: String,
    pub description_json: Option<Value>,
    pub assignee_id: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct CreatedIssueSummary {
    pub id: u64,
    pub key: String,
    pub summary: String,
    pub project_id: u64,
}

#[derive(Clone, Debug)]
pub struct CommentMentionSignal {
    pub organization_id: u64,
    pub project_id: u64,
    pub page_id: u64,
    pub page_title: String,
    pub comment_id: u64,
    pub actor_id: u64,
    pub mentioned_user_ids: Vec<u64>,
    pub excerpt: String,
}

#[async_trait]
pub trait DocsHost: Send + Sync + 'static {
    async fn resolve_mentioned_targets(
        &self,
        organization_id: u64,
        mentions: &ExtractedMentions,
    ) -> laravel::Result<(Vec<u64>, Vec<u64>)>;

    async fn resolve_issue_keys(
        &self,
        organization_id: u64,
        keys: &[String],
    ) -> laravel::Result<HashMap<String, ResolvedIssueRef>>;

    async fn list_org_issue_keys(&self, organization_id: u64) -> laravel::Result<HashMap<String, u64>>;

    async fn can_view_issue(&self, user: &User, issue_id: u64) -> laravel::Result<bool>;

    async fn can_link_issue(&self, user: &User, issue_id: u64) -> laravel::Result<bool>;

    async fn issue_preview(&self, user: &User, issue_id: u64) -> laravel::Result<Option<Value>>;

    async fn issue_previews_by_ids(&self, user: &User, issue_ids: &[u64]) -> laravel::Result<Vec<Value>>;

    async fn guard_page_snapshot_fence(&self, page: &Page) -> laravel::Result<()>;

    /// Finished, released or merged work after `since` on the issues among `issue_ids` that `user`
    /// may see, newest first. Each entry has `kind`, `issue_key`, `summary`, `detail`, `url` and `at`.
    async fn issue_changes_since(
        &self,
        user: &User,
        issue_ids: &[u64],
        since: Timestamp,
    ) -> laravel::Result<Vec<Value>>;

    async fn create_issue_from_doc(&self, req: CreateIssueFromDocRequest) -> laravel::Result<CreatedIssueSummary>;

    async fn enqueue_comment_mention_signal(&self, signal: CommentMentionSignal) -> laravel::Result<()>;

    async fn enforce_agent_docs_write(
        &self,
        user: &User,
        organization_id: u64,
        project_id: Option<u64>,
        body_run_id: Option<u64>,
        request: &Request,
    ) -> laravel::Result<()>;
}

struct FailClosedDocsHost;

#[async_trait]
impl DocsHost for FailClosedDocsHost {
    async fn resolve_mentioned_targets(
        &self,
        _organization_id: u64,
        mentions: &ExtractedMentions,
    ) -> laravel::Result<(Vec<u64>, Vec<u64>)> {
        Ok((mentions.user_ids.clone(), mentions.team_ids.clone()))
    }

    async fn resolve_issue_keys(
        &self,
        _organization_id: u64,
        _keys: &[String],
    ) -> laravel::Result<HashMap<String, ResolvedIssueRef>> {
        Ok(HashMap::new())
    }

    async fn list_org_issue_keys(&self, _organization_id: u64) -> laravel::Result<HashMap<String, u64>> {
        Ok(HashMap::new())
    }

    async fn can_link_issue(&self, _user: &User, _issue_id: u64) -> laravel::Result<bool> {
        Ok(false)
    }

    async fn can_view_issue(&self, _user: &User, _issue_id: u64) -> laravel::Result<bool> {
        Ok(false)
    }

    async fn issue_preview(&self, _user: &User, _issue_id: u64) -> laravel::Result<Option<Value>> {
        Ok(None)
    }

    async fn issue_previews_by_ids(&self, _user: &User, _issue_ids: &[u64]) -> laravel::Result<Vec<Value>> {
        Ok(Vec::new())
    }

    async fn guard_page_snapshot_fence(&self, _page: &Page) -> laravel::Result<()> {
        Ok(())
    }

    async fn issue_changes_since(
        &self,
        _user: &User,
        _issue_ids: &[u64],
        _since: Timestamp,
    ) -> laravel::Result<Vec<Value>> {
        Ok(Vec::new())
    }

    async fn create_issue_from_doc(&self, _req: CreateIssueFromDocRequest) -> laravel::Result<CreatedIssueSummary> {
        Err(laravel::abort_with(503, "DocsHost is not registered."))
    }

    async fn enqueue_comment_mention_signal(&self, _signal: CommentMentionSignal) -> laravel::Result<()> {
        Ok(())
    }

    async fn enforce_agent_docs_write(
        &self,
        user: &User,
        _organization_id: u64,
        _project_id: Option<u64>,
        _body_run_id: Option<u64>,
        _request: &Request,
    ) -> laravel::Result<()> {
        if user.is_agent() {
            return Err(laravel::abort_with(403, "DocsHost is not registered for agent writes."));
        }
        Ok(())
    }
}

static DOCS_HOST: OnceLock<Arc<dyn DocsHost>> = OnceLock::new();
static FALLBACK_HOST: OnceLock<Arc<dyn DocsHost>> = OnceLock::new();

pub fn register(host: Arc<dyn DocsHost>) {
    let _ = DOCS_HOST.set(host);
}

pub fn current() -> &'static dyn DocsHost {
    if let Some(host) = DOCS_HOST.get() {
        return host.as_ref();
    }
    FALLBACK_HOST.get_or_init(|| Arc::new(FailClosedDocsHost)).as_ref()
}
