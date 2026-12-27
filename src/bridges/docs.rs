use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use compasify_docs::{
    CommentMentionSignal, CreateIssueFromDocRequest, CreatedIssueSummary, DocsHost, ResolvedIssueRef,
};
use compasify_richtext::tiptap::ExtractedMentions;
use laravel::auth::Access;
use laravel::db;
use laravel::http::Request;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_user_issue, resolve_mentioned_targets};
use crate::models::{
    AgentDelivery, Issue, IssueDevLink, IssueKeyRedirect, IssuePolicy, IssueType, Page, SignalEvent, User,
};

pub struct AppDocsHost;

#[derive(db::FromRow)]
struct NamedChange {
    name: String,
    at: Timestamp,
}

pub fn register_docs_host() {
    compasify_docs::register_host(Arc::new(AppDocsHost));
    compasify_docs::services::docs_approvals::register();
}

pub async fn resolve_issue_keys_models(
    organization_id: u64,
    keys: &[String],
) -> laravel::Result<HashMap<String, Issue>> {
    let mut resolved = HashMap::new();
    if keys.is_empty() {
        return Ok(resolved);
    }

    for issue in Issue::query()
        .filter(Issue::organization_id.eq(organization_id) & Issue::key.is_in(keys))
        .get()
        .await?
    {
        resolved.insert(issue.key.clone(), issue);
    }

    let missing: Vec<String> = keys.iter().filter(|k| !resolved.contains_key(*k)).cloned().collect();
    if !missing.is_empty() {
        let redirects = IssueKeyRedirect::query()
            .filter(IssueKeyRedirect::organization_id.eq(organization_id) & IssueKeyRedirect::old_key.is_in(&missing))
            .get()
            .await?;
        for redirect in redirects {
            if let Some(issue) = Issue::find(redirect.issue_id).await? {
                resolved.insert(redirect.old_key.clone(), issue);
            }
        }
    }
    Ok(resolved)
}

pub async fn issue_preview_model(user: &User, mut issue: Issue) -> laravel::Result<Option<Value>> {
    if IssuePolicy::view(user, &issue).await? != Access::allow() {
        return Ok(None);
    }
    issue
        .load((Issue::status, Issue::priority, Issue::issue_type, Issue::assignee))
        .await?;
    let merge_requests = IssueDevLink::merge_requests(&[issue.id]).await?.remove(&issue.id);
    Ok(Some(json!({
        "merge_requests": merge_requests.unwrap_or_default(),
        "id": issue.id,
        "key": issue.key,
        "summary": issue.summary,
        "status": *issue.status,
        "priority": *issue.priority,
        "issue_type": *issue.issue_type,
        "assignee": issue.assignee.as_ref().map(User::to_summary),
        "url": format!("/browse/{}", issue.key),
        "restricted": false,
    })))
}

#[async_trait]
impl DocsHost for AppDocsHost {
    async fn resolve_mentioned_targets(
        &self,
        organization_id: u64,
        mentions: &ExtractedMentions,
    ) -> laravel::Result<(Vec<u64>, Vec<u64>)> {
        resolve_mentioned_targets(organization_id, mentions).await
    }

    async fn resolve_issue_keys(
        &self,
        organization_id: u64,
        keys: &[String],
    ) -> laravel::Result<HashMap<String, ResolvedIssueRef>> {
        let models = resolve_issue_keys_models(organization_id, keys).await?;
        Ok(models
            .into_iter()
            .map(|(k, issue)| {
                (
                    k,
                    ResolvedIssueRef {
                        id: issue.id,
                        key: issue.key,
                        summary: issue.summary,
                    },
                )
            })
            .collect())
    }

    async fn list_org_issue_keys(&self, organization_id: u64) -> laravel::Result<HashMap<String, u64>> {
        let mut known_issue_keys = HashMap::new();
        for issue in Issue::query()
            .filter(Issue::organization_id.eq(organization_id))
            .get()
            .await?
        {
            known_issue_keys.insert(issue.key.to_ascii_uppercase(), issue.id);
        }
        for redirect in IssueKeyRedirect::query()
            .filter(IssueKeyRedirect::organization_id.eq(organization_id))
            .get()
            .await?
        {
            known_issue_keys
                .entry(redirect.old_key.to_ascii_uppercase())
                .or_insert(redirect.issue_id);
        }
        Ok(known_issue_keys)
    }

    async fn can_view_issue(&self, user: &User, issue_id: u64) -> laravel::Result<bool> {
        let Some(issue) = Issue::find(issue_id).await? else {
            return Ok(false);
        };
        Ok(IssuePolicy::view(user, &issue).await? == Access::allow())
    }

    async fn can_link_issue(&self, user: &User, issue_id: u64) -> laravel::Result<bool> {
        let Some(issue) = Issue::find(issue_id).await? else {
            return Ok(false);
        };
        Ok(IssuePolicy::link(user, &issue).await? == Access::allow())
    }

    async fn issue_changes_since(
        &self,
        user: &User,
        issue_ids: &[u64],
        since: Timestamp,
    ) -> laravel::Result<Vec<Value>> {
        let mut changes: Vec<(Timestamp, Value)> = Vec::new();
        for &id in issue_ids {
            let Some(issue) = Issue::find(id).await? else {
                continue;
            };
            if IssuePolicy::view(user, &issue).await? != Access::allow() {
                continue;
            }
            let mut add = |kind: &str, detail: Option<String>, at: Timestamp| {
                changes.push((
                    at,
                    json!({
                        "kind": kind,
                        "issue_key": issue.key,
                        "summary": issue.summary,
                        "detail": detail,
                        "url": format!("/browse/{}", issue.key),
                        "at": at,
                    }),
                ));
            };

            if let Some(at) = issue.resolved_at.filter(|at| *at > since) {
                add("done", None, at);
            }

            let issue_id = issue.id as i64;
            for release in db::query!(
                "SELECT v.name AS name, v.released_at AS at FROM issue_fix_versions f
                 JOIN versions v ON v.id = f.version_id
                 WHERE f.issue_id = {issue_id} AND v.released_at > {since}"
            )
            .select_as::<NamedChange>()
            .await?
            {
                add("released", Some(release.name), release.at);
            }
            for merge in db::query!(
                "SELECT title AS name, occurred_at AS at FROM issue_dev_links
                 WHERE issue_id = {issue_id} AND status = 'merged' AND dismissed_at IS NULL AND occurred_at > {since}"
            )
            .select_as::<NamedChange>()
            .await?
            {
                add("merged", Some(merge.name), merge.at);
            }
        }
        changes.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        Ok(changes.into_iter().map(|(_, change)| change).collect())
    }

    async fn issue_preview(&self, user: &User, issue_id: u64) -> laravel::Result<Option<Value>> {
        let Some(issue) = Issue::find(issue_id).await? else {
            return Ok(None);
        };
        issue_preview_model(user, issue).await
    }

    async fn issue_previews_by_ids(&self, user: &User, issue_ids: &[u64]) -> laravel::Result<Vec<Value>> {
        let mut issues = Vec::new();
        if !issue_ids.is_empty() {
            for issue in Issue::query().filter(Issue::id.is_in(issue_ids)).get().await? {
                if let Some(preview) = issue_preview_model(user, issue).await? {
                    issues.push(preview);
                }
            }
        }
        Ok(issues)
    }

    async fn guard_page_snapshot_fence(&self, page: &Page) -> laravel::Result<()> {
        crate::actions::sync::snapshot::fence::page_file(page).await
    }

    async fn create_issue_from_doc(&self, req: CreateIssueFromDocRequest) -> laravel::Result<CreatedIssueSummary> {
        let issue_type_id = match req.issue_type_id {
            Some(id) => id,
            None => {
                IssueType::default_for_project(&req.project, "task")
                    .await?
                    .or_abort(422)?
                    .id
            }
        };
        let issue = create_user_issue(CreateIssueParams {
            project: req.project,
            reporter: req.reporter,
            issue_type_id,
            status_id: None,
            priority_id: req.priority_id,
            summary: req.summary,
            description_json: req.description_json,
            assignee_id: req.assignee_id,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: None,
            original_estimate_minutes: None,
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        })
        .await?;
        Ok(CreatedIssueSummary {
            id: issue.id,
            key: issue.key,
            summary: issue.summary,
            project_id: issue.project_id,
        })
    }

    async fn enqueue_comment_mention_signal(&self, signal: CommentMentionSignal) -> laravel::Result<()> {
        let _ = AgentDelivery::enqueue_signal(SignalEvent {
            organization_id: signal.organization_id,
            project_id: signal.project_id,
            event_kind: AgentDelivery::COMMENT_MENTIONED,
            event_key: format!("page_comment:{}:mention", signal.comment_id),
            target_agent_user_ids: Some(signal.mentioned_user_ids),
            issue_id: None,
            page_id: Some(signal.page_id),
            payload_json: json!({
                "source": "page_comment",
                "comment_id": signal.comment_id,
                "page_id": signal.page_id,
                "page_title": signal.page_title,
                "actor_id": signal.actor_id,
                "excerpt": signal.excerpt,
            }),
        })
        .await;
        Ok(())
    }

    async fn enforce_agent_docs_write(
        &self,
        user: &User,
        organization_id: u64,
        project_id: Option<u64>,
        body_run_id: Option<u64>,
        request: &Request,
    ) -> laravel::Result<()> {
        #[cfg(feature = "agent-runtime")]
        {
            if !user.is_agent() {
                return Ok(());
            }
            let pid =
                project_id.ok_or_else(|| laravel::abort_with(403, "Agent accounts can only modify project docs."))?;
            let run_id = crate::http::handlers::api_v1::agent_docs::parse_agent_run_id(body_run_id, request)?;
            crate::http::handlers::api_v1::agent_docs::ensure_agent_docs_write_admission(
                user,
                organization_id,
                pid,
                run_id,
                request,
            )
            .await?;
            Ok(())
        }
        #[cfg(not(feature = "agent-runtime"))]
        {
            let _ = (organization_id, project_id, body_run_id, request);
            if user.is_agent() {
                return Err(laravel::abort_with(403, "Agent runtime is disabled in this build."));
            }
            Ok(())
        }
    }
}
