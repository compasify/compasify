use std::sync::{Arc, OnceLock};

use integration_sdk::hash_secret_sha256;
use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::db;
use laravel::http::{Method, Next, Request, Response, middleware};
use laravel::model::update;
use laravel::prelude::*;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::models::{
    AgentAccount, Board, Goal, Issue, IssueKeyRedirect, OauthAccessToken, OauthApp, OrganizationMember, Page,
    PageSpace, PageTemplate, PersonalApiToken, Project, ProjectPage, Sprint, User, Webhook,
};
use crate::services::docs_spaces;

#[singleton]
pub struct ApiTokens;

/// Per-request proof for the outer audit middleware, even if authorization aborts.
#[derive(Clone, Default)]
pub(crate) struct VerifiedAgent {
    account: Arc<OnceLock<AgentAccount>>,
    guard_result: Arc<OnceLock<Option<&'static str>>>,
}

impl VerifiedAgent {
    pub(crate) fn account(&self) -> Option<&AgentAccount> {
        self.account.get()
    }

    pub(crate) fn guard_denial(&self) -> Option<&'static str> {
        // A new early exit after authentication must also be sampled.
        self.guard_result.get().copied().unwrap_or(Some("guard"))
    }
}

#[derive(Clone, Debug)]
pub struct TokenScopeContext {
    pub token_id: Option<u64>,
    pub scopes: Vec<String>,
    pub project_ids: Option<Vec<u64>>,
}

pub fn token_allowed_project_ids(request: &Request) -> Option<&[u64]> {
    request
        .extension::<TokenScopeContext>()
        .and_then(|ctx| ctx.project_ids.as_deref())
        .filter(|ids| !ids.is_empty())
}

tokio::task_local! {
    static ISSUE_HIERARCHY_PROJECT_IDS: Vec<u64>;
}

fn writes_issue_hierarchy(request: &Request) -> bool {
    let Some(route) = request.current_route() else {
        return false;
    };
    let path = route.uri().strip_prefix("/api/v1").unwrap_or(route.uri());
    matches!(
        (request.method(), path),
        (
            &Method::POST,
            "/issues" | "/issues/{key}/subtasks" | "/issues/{key}/transitions"
        ) | (&Method::PATCH, "/issues/{key}")
    )
}

pub(crate) fn check_token_epic_project(project_id: u64) -> laravel::Result<()> {
    let allowed = ISSUE_HIERARCHY_PROJECT_IDS.try_with(|projects| projects.contains(&project_id));
    laravel::abort_unless(allowed.unwrap_or(true), 404)
}

pub(crate) async fn check_token_inherited_epic(organization_id: u64, epic_id: Option<u64>) -> laravel::Result<()> {
    let Some(epic_id) = epic_id else {
        return Ok(());
    };
    if ISSUE_HIERARCHY_PROJECT_IDS.try_with(|_| ()).is_err() {
        return Ok(());
    }
    let eid = epic_id as i64;
    let oid = organization_id as i64;
    // The parent is already locked; keep the inherited Epic's project stable until the write commits.
    let project = db::query!(
        "SELECT project_id FROM issues WHERE id = {eid} AND organization_id = {oid} AND deleted_at IS NULL FOR SHARE SKIP LOCKED"
    )
    .scalar::<i64>()
    .await?;
    if let Some(project_id) = project {
        return check_token_epic_project(project_id as u64);
    }

    let epic = Issue::first_where(
        Issue::id.eq(epic_id) & Issue::organization_id.eq(organization_id) & Issue::deleted_at.is_null(),
    )
    .await?
    .or_abort(404)?;
    check_token_epic_project(epic.project_id)?;
    Err(laravel::abort_with(
        409,
        "Epic changed or is being edited. Refresh and retry.",
    ))
}

pub fn required_oauth_scope_for_route(method: &Method, uri: &str) -> Option<&'static str> {
    required_scope_for_route(method, uri)
}

pub fn required_scope_for_route(method: &Method, uri: &str) -> Option<&'static str> {
    let normalized = uri.strip_prefix("/api/v1").unwrap_or(uri);
    let is_read = *method == Method::GET || *method == Method::HEAD;

    if matches!(
        normalized,
        "/system/apps/dev" | "/system/apps/dev/forget" | "/system/apps/publish"
    ) {
        return Some("system:apps");
    }

    if normalized.starts_with("/agent-events/") {
        return Some("work:events");
    }

    if normalized == "/mcp" || normalized == "/agent-runs" || normalized.starts_with("/agent-runs/") {
        return Some("work:runs");
    }

    if normalized == "/me" && is_read {
        return Some("read:user");
    }

    if normalized.starts_with("/projects/{project}/schedule/") {
        return Some("read:projects");
    }

    if normalized == "/projects/{project}/forms/{project_form}/submit" && *method == Method::POST {
        return Some("write:issues");
    }

    if normalized == "/projects/{project}/docs/tree" && is_read {
        return Some("read:docs");
    }

    if matches!(
        normalized,
        "/docs/ai/ask" | "/docs/ai/deflect" | "/docs/{page}/ai/summarize" | "/docs/{page}/ai/summarize-diff"
    ) {
        return Some("read:docs");
    }

    if normalized == "/docs/{page}/ai/context-pack" {
        return Some("write:docs");
    }

    if normalized == "/projects/{project}/sprints" {
        return Some(if is_read { "read:sprints" } else { "write:sprints" });
    }

    if normalized == "/issues/{key}/comments" {
        return Some(if is_read { "read:comments" } else { "write:comments" });
    }

    if normalized == "/webhooks" || normalized == "/webhooks/{webhook}" {
        return Some(if is_read { "read:webhooks" } else { "write:webhooks" });
    }

    if normalized.starts_with("/docs") || normalized.starts_with("/pages") {
        return Some(if is_read { "read:docs" } else { "write:docs" });
    }

    if normalized.starts_with("/goals") {
        return Some(if is_read { "read:goals" } else { "write:goals" });
    }

    if normalized.starts_with("/projects") || normalized.starts_with("/boards") {
        return Some(if is_read { "read:projects" } else { "write:projects" });
    }

    if normalized.starts_with("/issues") || normalized.starts_with("/filters") || normalized.starts_with("/dashboards")
    {
        return Some(if is_read { "read:issues" } else { "write:issues" });
    }

    None
}

async fn check_project_scope_from_route(
    request: &Request,
    token: &PersonalApiToken,
    user: &User,
) -> laravel::Result<()> {
    let Some(allowed) = token.restricted_project_ids() else {
        return Ok(());
    };

    if let Some(route) = request.current_route() {
        let normalized = route.uri().strip_prefix("/api/v1").unwrap_or(route.uri());
        if normalized == "/projects" && *request.method() == Method::POST {
            return Err(laravel::abort_with(
                403,
                "Project-scoped API tokens cannot create new projects.",
            ));
        }
    }

    if let Some(raw_project) = request.route("project") {
        let project_id = if let Ok(id) = raw_project.parse::<u64>() {
            Some(id)
        } else {
            resolve_project_id_by_key(user, raw_project).await?
        };
        if let Some(pid) = project_id
            && !allowed.contains(&pid)
        {
            return Err(laravel::abort_with(
                403,
                "API token is not authorized for this project.",
            ));
        }
    }

    if let Some(raw_board) = request.route("board")
        && let Ok(board_id) = raw_board.parse::<u64>()
        && let Some(board) = Board::find(board_id).await?
        && !allowed.contains(&board.project_id)
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }

    if let Some(raw_key) = request.route("key") {
        let resolved_issue = resolve_issue_for_scope_check(user, raw_key).await?;
        if let Some(issue) = resolved_issue
            && !allowed.contains(&issue.project_id)
        {
            return Err(laravel::abort_with(
                403,
                "API token is not authorized for this project.",
            ));
        }
    }

    if let Some(raw_issue) = request.route("issue")
        && let Ok(issue_id) = raw_issue.parse::<u64>()
        && let Some(issue) = Issue::find(issue_id).await?
        && !allowed.contains(&issue.project_id)
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }

    if let Some(raw_sprint) = request.route("sprint")
        && let Ok(sprint_id) = raw_sprint.parse::<u64>()
        && let Some(sprint) = Sprint::find(sprint_id).await?
        && !allowed.contains(&sprint.project_id)
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }

    if let Some(raw_webhook) = request.route("webhook")
        && let Ok(webhook_id) = raw_webhook.parse::<u64>()
        && let Some(webhook) = Webhook::find(webhook_id).await?
        && webhook.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }

    if let Some(raw_page) = request.route("page") {
        let page_id_str = raw_page.strip_suffix(".md").unwrap_or(raw_page);
        if let Ok(page_id) = page_id_str.parse::<u64>()
            && let Some(page) = Page::find(page_id).await?
        {
            let linked_project_ids: Vec<u64> = ProjectPage::query()
                .filter(ProjectPage::page_id.eq(page.id))
                .pluck(ProjectPage::project_id)
                .await?;
            if !linked_project_ids.iter().any(|pid| allowed.contains(pid)) {
                return Err(laravel::abort_with(
                    403,
                    "API token is not authorized for this project.",
                ));
            }
        }
    }

    if let Some(raw_space) = request.route("space")
        && let Some(space) = resolve_space_for_scope_check(user, raw_space).await?
        && space.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(403, "API token is not authorized for this space."));
    }

    if let Some(raw_template) = request.route("page_template")
        && let Ok(template_id) = raw_template.parse::<u64>()
        && let Some(template) = PageTemplate::find(template_id).await?
    {
        if let Some(pid) = template.project_id {
            if !allowed.contains(&pid) {
                return Err(laravel::abort_with(
                    403,
                    "API token is not authorized for this template.",
                ));
            }
        } else if *request.method() == Method::DELETE {
            return Err(laravel::abort_with(
                403,
                "Project-scoped API tokens cannot delete organization templates.",
            ));
        }
    }

    if let Some(raw_goal) = request.route("goal")
        && let Ok(goal_id) = raw_goal.parse::<u64>()
        && let Some(goal) = Goal::find(goal_id).await?
        && goal.project_id.is_none_or(|pid| !allowed.contains(&pid))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }

    if let Some(query) = request.uri().query() {
        for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
            if k == "project_id"
                && let Ok(pid) = v.parse::<u64>()
                && !allowed.contains(&pid)
            {
                return Err(laravel::abort_with(
                    403,
                    "API token is not authorized for this project.",
                ));
            }
        }
    }

    Ok(())
}

async fn resolve_project_id_by_key(user: &User, raw_key: &str) -> laravel::Result<Option<u64>> {
    let key_upper = raw_key.trim().to_ascii_uppercase();
    if let Some(active_org_id) = user.active_organization_id
        && let Some(project) =
            Project::first_where(Project::organization_id.eq(active_org_id) & Project::key.eq(&key_upper)).await?
    {
        return Ok(Some(project.id));
    }

    let org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;
    if org_ids.is_empty() {
        return Ok(None);
    }

    Ok(
        Project::first_where(Project::organization_id.is_in(org_ids) & Project::key.eq(&key_upper))
            .await?
            .map(|p| p.id),
    )
}

async fn resolve_issue_for_scope_check(user: &User, raw_key: &str) -> laravel::Result<Option<Issue>> {
    let trimmed = raw_key.trim();
    if let Ok(id) = trimmed.parse::<u64>() {
        return Issue::find(id).await;
    }

    let upper = trimmed.to_ascii_uppercase();
    if let Some(active_org_id) = user.active_organization_id {
        if let Some(issue) =
            Issue::first_where(Issue::organization_id.eq(active_org_id) & Issue::key.eq(&upper)).await?
        {
            return Ok(Some(issue));
        }
        if let Some(redir) = IssueKeyRedirect::first_where(
            IssueKeyRedirect::organization_id.eq(active_org_id) & IssueKeyRedirect::old_key.eq(&upper),
        )
        .await?
        {
            return Issue::find(redir.issue_id).await;
        }
    }

    let org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;
    if org_ids.is_empty() {
        return Ok(None);
    }

    if let Some(issue) = Issue::first_where(Issue::organization_id.is_in(&org_ids) & Issue::key.eq(&upper)).await? {
        return Ok(Some(issue));
    }

    if let Some(redir) = IssueKeyRedirect::first_where(
        IssueKeyRedirect::organization_id.is_in(org_ids) & IssueKeyRedirect::old_key.eq(&upper),
    )
    .await?
    {
        return Issue::find(redir.issue_id).await;
    }

    Ok(None)
}

async fn resolve_space_for_scope_check(user: &User, raw_space: &str) -> laravel::Result<Option<PageSpace>> {
    let trimmed = raw_space.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    if let Some(active_org_id) = user.active_organization_id
        && let Some(space) = docs_spaces::resolve_space(active_org_id, trimmed).await?
    {
        return Ok(Some(space));
    }

    let org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;
    for org_id in org_ids {
        if user.active_organization_id == Some(org_id) {
            continue;
        }
        if let Some(space) = docs_spaces::resolve_space(org_id, trimmed).await? {
            return Ok(Some(space));
        }
    }

    Ok(None)
}

#[middleware]
pub async fn require_oauth_scope(mut request: Request, next: Next, scope: &'static str) -> laravel::Result<Response> {
    if let Some(token) = request.bearer_token().map(str::to_owned) {
        if token.starts_with("jco_") {
            let hash = hash_secret_sha256(&token);
            let Some(record) = OauthAccessToken::first_where(OauthAccessToken::access_token_hash.eq(hash)).await?
            else {
                return Err(laravel::abort(401));
            };
            if record.revoked_at.is_some() || record.expires_at.is_past() {
                return Err(laravel::abort(401));
            }
            let Some(app) = OauthApp::find(record.oauth_app_id).await? else {
                return Err(laravel::abort(401));
            };
            if !app.is_active {
                return Err(laravel::abort(401));
            }
            if !PersonalApiToken::scope_satisfied(&record.scopes.0, scope) {
                return Err(laravel::abort_with(
                    403,
                    format!("Insufficient OAuth scope; requires '{scope}'."),
                ));
            }
        } else {
            let hash = hex::encode(Sha256::digest(token.as_bytes()));
            let Some(record) = PersonalApiToken::first_where(PersonalApiToken::token_hash.eq(hash)).await? else {
                return Err(laravel::abort(401));
            };
            if let Some(expires_at) = record.expires_at
                && expires_at.is_past()
            {
                return Err(laravel::abort(401));
            }

            if !record.allows_scope(scope) {
                return Err(laravel::abort_with(
                    403,
                    format!("Insufficient API token scope; requires '{scope}'."),
                ));
            }

            if let Some(route) = request.current_route()
                && let Some(route_scope) = required_scope_for_route(request.method(), route.uri())
                && !record.allows_scope(route_scope)
            {
                return Err(laravel::abort_with(
                    403,
                    format!("Insufficient API token scope; requires '{route_scope}'."),
                ));
            }

            let Some(user) = User::find(record.user_id).await? else {
                return Err(laravel::abort(401));
            };
            if user.suspended_at.is_some() {
                return Err(laravel::abort(401));
            }

            check_project_scope_from_route(&request, &record, &user).await?;

            if let Some(allowed) = record.restricted_project_ids() {
                let is_mutating = matches!(*request.method(), Method::POST | Method::PATCH | Method::PUT);
                if is_mutating {
                    request.load_input().await?;
                    if let Some(bytes) = request.content()
                        && let Ok(val) = serde_json::from_slice::<Value>(bytes)
                    {
                        if let Some(pid) = val.get("project_id").and_then(Value::as_u64) {
                            if !allowed.contains(&pid) {
                                return Err(laravel::abort_with(
                                    403,
                                    "API token is not authorized for this project.",
                                ));
                            }
                        } else if let Some(route) = request.current_route() {
                            let normalized = route.uri().strip_prefix("/api/v1").unwrap_or(route.uri());
                            if normalized == "/webhooks" && *request.method() == Method::POST {
                                return Err(laravel::abort_with(
                                    403,
                                    "Project-scoped API tokens must specify an authorized project_id.",
                                ));
                            }
                        }
                    }
                }
            }

            let project_ids = record.restricted_project_ids();
            let hierarchy_scope = project_ids.filter(|_| writes_issue_hierarchy(&request));
            request.extensions_mut().insert(TokenScopeContext {
                token_id: Some(record.id),
                scopes: record.scopes.0.clone(),
                project_ids: project_ids.map(<[u64]>::to_vec),
            });
            if let Some(project_ids) = hierarchy_scope {
                return Ok(ISSUE_HIERARCHY_PROJECT_IDS
                    .scope(project_ids.to_vec(), next.run(request))
                    .await);
            }
        }
    }

    Ok(next.run(request).await)
}

fn agent_route_allowed(request: &Request) -> bool {
    let Some(route) = request.current_route() else {
        return false;
    };
    let path = route.uri().strip_prefix("/api/v1").unwrap_or(route.uri());
    match *request.method() {
        Method::GET => matches!(
            path,
            "/me"
                | "/agent-events/ready"
                | "/agent-events/stream"
                | "/agent-events/subscriptions"
                | "/agent-events/webhook"
                | "/agent-runs/continuations"
                | "/agent-runs/{run_id}"
                | "/agent-runs/{run_id}/docs/{doc_id}"
                | "/agent-runs/{run_id}/memories/{memory_id}"
                | "/projects"
                | "/projects/{project}"
                | "/projects/{project}/context"
                | "/projects/{project}/memories"
                | "/projects/{project}/workflows"
                | "/projects/{project}/apps/tools"
                | "/projects/{project}/schedule/evm"
                | "/projects/{project}/docs"
                | "/projects/{project}/docs/tree"
                | "/docs/search"
                | "/docs/{page}"
                | "/docs/{page}/comments"
                | "/docs/{page}/versions"
                | "/docs/{page}/versions/diff"
                | "/issues/search"
                | "/issues/work-queue"
                | "/issues/{key}"
                | "/issues/{key}/dev-links"
                | "/issues/{key}/subtasks"
                | "/issues/{key}/transitions"
        ),
        Method::POST => {
            matches!(
                path,
                "/issues/{key}/lease"
                    | "/mcp"
                    | "/projects/{project}/memories"
                    | "/projects/{project}/schedule/what-if"
                    | "/projects/{project}/schedule/explain-date"
                    | "/projects/{project}/schedule/evm"
                    | "/agent-events/subscriptions"
                    | "/agent-events/claim"
                    | "/agent-events/settle"
                    | "/agent-events/webhook/test"
                    | "/agent-runs"
                    | "/agent-runs/{run_id}/commands"
                    | "/agent-runs/{run_id}/continuation"
            ) || (cfg!(feature = "agent-runtime")
                && matches!(
                    path,
                    "/projects/{project}/docs"
                        | "/docs/{page}/sections"
                        | "/docs/{page}/comments"
                        | "/docs/{page}/change-requests"
                ))
        }
        Method::PUT => path == "/agent-events/webhook",
        Method::PATCH => path == "/issues/{key}/lease" || (cfg!(feature = "agent-runtime") && path == "/docs/{page}"),
        Method::DELETE => path == "/agent-events/webhook",
        _ => false,
    }
}

impl RequestGuard for ApiTokens {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token() else {
            return Ok(None);
        };

        if token.starts_with("jco_") {
            let hash = hash_secret_sha256(token);
            let Some(mut record) = OauthAccessToken::first_where(OauthAccessToken::access_token_hash.eq(hash)).await?
            else {
                return Ok(None);
            };

            if record.revoked_at.is_some() || record.expires_at.is_past() {
                return Ok(None);
            }

            let Some(app) = OauthApp::find(record.oauth_app_id).await? else {
                return Ok(None);
            };
            if !app.is_active {
                return Ok(None);
            }

            let Some(user) = User::find(record.user_id).await? else {
                return Ok(None);
            };
            if user.suspended_at.is_some() || user.is_agent() {
                return Ok(None);
            }

            if let Some(route) = request.current_route()
                && let Some(required_scope) = required_oauth_scope_for_route(request.method(), route.uri())
                && !PersonalApiToken::scope_satisfied(&record.scopes.0, required_scope)
            {
                return Err(laravel::abort_with(
                    403,
                    format!("Insufficient OAuth scope; requires '{required_scope}'."),
                ));
            }

            update!(record {
                last_used_at: laravel::now(),
            })
            .await?;

            return Ok(Some(user));
        }

        let hash = hex::encode(Sha256::digest(token.as_bytes()));

        let Some(mut record) = PersonalApiToken::first_where(PersonalApiToken::token_hash.eq(hash)).await? else {
            return Ok(None);
        };

        if let Some(expires_at) = record.expires_at
            && expires_at.is_past()
        {
            return Ok(None);
        }

        let Some(user) = User::find(record.user_id).await? else {
            return Ok(None);
        };

        if user.suspended_at.is_some() {
            return Ok(None);
        }

        if user.is_agent() || token.starts_with("jca_") {
            let Some(account) = AgentAccount::for_user(&user).await? else {
                return Ok(None);
            };
            if !token.starts_with("jca_") || !account.accepts(&user, &record).await? {
                return Ok(None);
            }
            let verified = request.extension::<VerifiedAgent>().or_abort(403)?;
            verified.account.get_or_init(|| account);
            // Broad PAT write scopes never grant arbitrary mutations to an agent.
            if !agent_route_allowed(request) {
                verified.guard_result.get_or_init(|| Some("route"));
                return Err(laravel::abort(403));
            }
            // PAT scope implications (e.g. read:projects -> read:docs) do not apply to agents.
            let route = request.current_route().or_abort(403)?;
            let scope = required_scope_for_route(request.method(), route.uri()).or_abort(403)?;
            if !record.scopes.0.iter().any(|s| s == scope) {
                verified.guard_result.get_or_init(|| Some("scope"));
                return Err(laravel::abort(403));
            }
        }

        if let Some(route) = request.current_route()
            && let Some(required_scope) = required_scope_for_route(request.method(), route.uri())
            && !record.allows_scope(required_scope)
        {
            return Err(laravel::abort_with(
                403,
                format!("Insufficient API token scope; requires '{required_scope}'."),
            ));
        }

        let project_check = check_project_scope_from_route(request, &record, &user).await;
        if user.is_agent() {
            let verified = request.extension::<VerifiedAgent>().or_abort(403)?;
            verified
                .guard_result
                .get_or_init(|| project_check.is_err().then_some("project"));
        }
        project_check?;

        // The normal usage limiter runs after this guard. Avoid writes on every retry.
        if !user.is_agent() || record.last_used_at.is_none_or(|last| (last + 60.seconds()).is_past()) {
            update!(record {
                last_used_at: laravel::now(),
            })
            .await?;
        }

        Ok(Some(user))
    }
}
