use std::collections::{HashMap, HashSet};

use laravel::axum::body::{Body, to_bytes};
use laravel::db;
use laravel::http::{Created, Next, middleware};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde::Deserialize;
use serde_json::json;

use crate::http::guards::TokenScopeContext;
use crate::models::{
    Issue, IssuePolicy, MemoryRevision, OauthAccessToken, Page, PersonalApiToken, Project, ProjectMemory,
    ProjectPolicy, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs;
use crate::services::page_search::{DocsVisibility, project_ids_for_pages};
use crate::services::permissions::IssueSecurityService;

#[path = "project_assistant.rs"]
pub mod assistant;

#[laravel::query]
pub struct MemorySearch {
    #[validate(max_length(200))]
    pub q: Option<String>,
    #[default = 1]
    #[validate(min_value(1), max_value(100000000))]
    pub page: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Proposal {
    pub category: String,
    #[validate(required, max_length(8000))]
    pub content: String,
    #[validate(required, max_length(500))]
    pub source_ref: String,
    pub confidence: i32,
    pub ttl_hours: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Review {
    pub memory_id: u64,
    pub expected_version: i32,
    pub action: String,
    #[validate(max_length(8000))]
    pub content: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    #[validate(required, max_length(8000))]
    pub content: String,
    #[validate(required, max_length(80))]
    pub source_ref: String,
}

fn require_active_project(project: &Project) -> laravel::Result<()> {
    if project.is_archived() {
        invalid!(project => "Restore the archived project before making changes.");
    }
    Ok(())
}

#[middleware]
pub async fn authorize_proposal(
    Authenticated(user): Authenticated<User>,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let id = request
        .route("project")
        .and_then(|id| id.parse::<u64>().ok())
        .or_abort(404)?;
    let project = Project::find_or_fail(id).await?;
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    require_active_project(&project)?;
    request.load_input().await?;
    // The generic middleware cannot hash multipart contents, only their length.
    if request.header("idempotency-key").is_some() && request.content().is_none() {
        return Err(laravel::abort_with(
            415,
            "Use JSON or URL-encoded form data with an Idempotency-Key.",
        ));
    }
    let form = request.parse::<Proposal>()?;
    let source = form.source_ref.trim();
    let scopes = source_scopes(&request, &user).await?;
    if !scopes.allows(source) {
        return Err(laravel::abort(403));
    }
    // The check must complete before the generic idempotency middleware can replay a response.
    if is_internal_source(source) && resolve_proposed_source(&user, &project, source).await?.is_none() {
        return unavailable_source();
    }
    let response = next.run(request).await;
    if response.status() == StatusCode::CREATED
        && response
            .headers()
            .get("idempotency-replayed")
            .is_some_and(|header| header == "true")
    {
        return verify_replayed_source(response, &user, &project, &scopes).await;
    }
    Ok(response.with_header("cache-control", "private, no-store"))
}

async fn verify_replayed_source(
    response: Response,
    user: &User,
    project: &Project,
    scopes: &SourceScopes,
) -> laravel::Result<Response> {
    #[derive(Deserialize)]
    struct CachedProposal {
        project_id: u64,
        source_ref: String,
    }

    // A request may reference a key, but new cached proposals carry the stable issue ID.
    let (parts, body) = response.into_http().into_parts();
    let bytes = to_bytes(body, 2 * 1024 * 1024).await.map_err(|_| laravel::abort(500))?;
    let saved: CachedProposal = serde_json::from_slice(&bytes).map_err(|_| laravel::abort(500))?;
    if saved.project_id != project.id || !scopes.allows(&saved.source_ref) {
        return Err(laravel::abort(403));
    }
    if is_internal_source(&saved.source_ref) && visible_source(user, project, &saved.source_ref).await?.is_none() {
        return unavailable_source();
    }
    Ok(
        Response::from_http(laravel::axum::http::Response::from_parts(parts, Body::from(bytes)))
            .with_header("cache-control", "private, no-store"),
    )
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<Proposal>,
) -> laravel::Result<Created<ProjectMemory>> {
    Ok(Created(save_proposal(&user, &project, form).await?))
}

pub async fn store_decision(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<Decision>,
) -> laravel::Result<Redirect> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    save_proposal(
        &user,
        &project,
        Proposal {
            category: "decision".into(),
            content: form.content,
            source_ref: form.source_ref,
            confidence: 100,
            ttl_hours: None,
        },
    )
    .await?;
    Ok(Redirect::to(memory_url(project.id, "", 1)))
}

async fn save_proposal(user: &User, project: &Project, mut form: Proposal) -> laravel::Result<ProjectMemory> {
    if !matches!(
        form.category.as_str(),
        "decision" | "architecture" | "conventions" | "runbook" | "domain_facts" | "lessons" | "active_context"
    ) {
        invalid!(category => "Unknown memory category.");
    }
    if !(0..=100).contains(&form.confidence) {
        invalid!(confidence => "Confidence must be between 0 and 100.");
    }
    if form.ttl_hours.is_some_and(|ttl| !(1..=8760).contains(&ttl)) {
        invalid!(ttl_hours => "Use 1–8760 hours.");
    }
    form.source_ref = form.source_ref.trim().to_owned();
    if form.content.trim().is_empty() || form.source_ref.is_empty() {
        invalid!(content => "Content and a source are required.");
    }
    if form.category == "decision" && !is_internal_source(&form.source_ref) {
        invalid!(source_ref => "A decision needs a project issue or document as its source.");
    }
    let pid = project.id as i64;
    db::transaction(async |_| {
        // Serialize the insert with archiving after the pre-replay check.
        let project = db::query!("SELECT * FROM projects WHERE id = {pid} FOR SHARE")
            .select_one_as::<Project>()
            .await?
            .or_abort(404)?;
        require_active_project(&project)?;
        let source_ref = if is_internal_source(&form.source_ref) {
            match resolve_proposed_source(user, &project, &form.source_ref).await? {
                Some(source) => source.canonical,
                None => return unavailable_source(),
            }
        } else {
            form.source_ref
        };
        let memory = create!(ProjectMemory {
            project_id: project.id,
            author_id: Some(user.id),
            category: form.category,
            content: form.content,
            source_ref,
            confidence: form.confidence,
            version: 1,
            state: "pending",
            pinned: false,
            expires_at: form.ttl_hours.map(|ttl| laravel::now() + ttl.hours()),
        })
        .await?;
        record_revision(&memory, user).await?;
        if user.is_agent() {
            AuditLogger::record(
                project.organization_id,
                Some(user.id),
                "agents",
                "memory.proposed",
                Some("project_memory"),
                Some(memory.id),
                "Agent proposed a project memory",
                json!({"project_id":project.id,"version":memory.version}),
                None,
            )
            .await?;
        }
        Ok(memory)
    })
    .await
}

fn unavailable_source<T>() -> laravel::Result<T> {
    invalid!(source_ref => "Choose a source from this project that you can view.");
}

pub async fn published(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(filters): Query<MemorySearch>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let search = filters.q.as_deref().unwrap_or_default().trim();
    let query = matching_entries(&project, false, None, false, search);
    let sources = visible_sources(&user, &project, &query, source_scopes(&request, &user).await?).await?;
    let items = entries(query, (filters.page, 100), &sources).await?.into_items();
    Ok(Json(items)
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

pub async fn context(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let scopes = source_scopes(&request, &user).await?;
    let pages = if scopes.docs {
        docs::tree_items(&user, project.organization_id, Some(&project), false).await?
    } else {
        Vec::new()
    };
    let query = matching_entries(&project, false, None, true, "");
    let sources = visible_sources(&user, &project, &query, scopes).await?;
    let pins = entries(query, (1, 100), &sources).await?;
    let total = pins.total();
    let memories = pins.into_items();
    let truncated = total > memories.len() as u64;
    Ok(
        Json(json!({"project_id": project.id, "pages": pages, "memories": memories, "memories_total": total, "memories_truncated": truncated}))
            .into_response()
            .with_header("cache-control", "private, no-store"),
    )
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(filters): Query<MemorySearch>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let review = user.can(ProjectPolicy::administer, &project).await?;
    let search = filters.q.as_deref().unwrap_or_default().trim();
    let query = matching_entries(&project, review, Some(user.id), false, search);
    let sources = visible_sources(&user, &project, &query, SourceScopes::all()).await?;
    let results = entries(query, (filters.page, 25), &sources).await?;
    let last_page = results.last_page().max(1);
    if filters.page > last_page {
        return Ok(Redirect::to(memory_url(project.id, search, last_page)).into_response());
    }
    let total = results.total();
    let memories = results.into_items();
    let source_links: HashMap<_, _> = memories
        .iter()
        .filter_map(|memory| {
            sources
                .get(&memory.source_ref)
                .map(|source| (memory.source_ref.clone(), source.url.clone()))
        })
        .collect();
    let editable = !project.is_archived();
    let can_propose = editable && user.can(ProjectPolicy::edit_issues, &project).await?;
    let can_create = editable && user.can(ProjectPolicy::create_issues, &project).await?;
    let sprints = assistant::sprint_options(&project).await?;
    Ok(inertia::render(
        "Projects/Memory",
        props! {
            "project" => project,
            "memories" => memories,
            "sourceLinks" => source_links,
            "canReview" => editable && review,
            "canPropose" => can_propose,
            "canCreate" => can_create,
            "aiEnabled" => crate::config::project_assistant::local_model().is_some(),
            "sprints" => sprints,
            "viewerId" => user.id,
            "search" => search.to_owned(),
            "page" => filters.page,
            "lastPage" => last_page,
            "total" => total,
        },
    )
    .into_response()
    .with_header("cache-control", "private, no-store"))
}

fn memory_url(project_id: u64, search: &str, page: u64) -> String {
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    if !search.is_empty() {
        params.append_pair("q", search);
    }
    if page > 1 {
        params.append_pair("page", &page.to_string());
    }
    let query = params.finish();
    let mut path = format!("/projects/{project_id}/memory");
    if !query.is_empty() {
        path.push('?');
        path.push_str(&query);
    }
    path
}

fn matching_entries(
    project: &Project,
    review: bool,
    own_decisions: Option<u64>,
    pinned: bool,
    search: &str,
) -> db::Builder<ProjectMemory> {
    let mut query = ProjectMemory::query().filter(ProjectMemory::project_id.eq(project.id));
    if !review {
        let approved = ProjectMemory::state.eq("approved")
            & (ProjectMemory::expires_at.is_null() | ProjectMemory::expires_at.gt(laravel::now()));
        let visible_state = if let Some(user_id) = own_decisions {
            approved | (ProjectMemory::author_id.eq(user_id) & ProjectMemory::category.eq("decision"))
        } else {
            approved
        };
        query = query.filter(visible_state);
    }
    if pinned {
        query = query.filter(ProjectMemory::pinned.eq(true));
    }
    if !search.is_empty() {
        // The search box matches literal substrings, including SQL pattern characters.
        let text = search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let pattern = format!("%{text}%");
        query = query.filter(
            ProjectMemory::content.like(&pattern)
                | ProjectMemory::source_ref.like(&pattern)
                | ProjectMemory::category.like(&pattern)
                | ProjectMemory::state.like(&pattern),
        );
    }
    query
}

async fn entries(
    query: db::Builder<ProjectMemory>,
    (page, per_page): (u64, u64),
    sources: &HashMap<String, ResolvedSource>,
) -> laravel::Result<Paginator<ProjectMemory>> {
    let legacy_source = !(ProjectMemory::source_ref.like("issue:%") | ProjectMemory::source_ref.like("doc:%"));
    // Use one parameter so projects with many visible sources do not hit the driver's bind limit.
    let allowed = json!(sources.keys().collect::<Vec<_>>()).to_string();
    Ok(query
        .filter(
            legacy_source
                | db::raw!("source_ref IN (SELECT value FROM jsonb_array_elements_text(CAST({allowed} AS jsonb)))"),
        )
        .order_by(ProjectMemory::updated_at.desc())
        .order_by(ProjectMemory::id.desc())
        .paginate(per_page)
        .page(Some(page))
        .await?)
}

fn is_internal_source(source_ref: &str) -> bool {
    source_ref.starts_with("issue:") || source_ref.starts_with("doc:")
}

struct SourceScopes {
    issues: bool,
    docs: bool,
}

impl SourceScopes {
    fn all() -> Self {
        Self {
            issues: true,
            docs: true,
        }
    }

    fn allows(&self, source: &str) -> bool {
        (self.issues || !source.starts_with("issue:")) && (self.docs || !source.starts_with("doc:"))
    }
}

async fn source_scopes(request: &Request, user: &User) -> laravel::Result<SourceScopes> {
    let Some(token) = request.bearer_token() else {
        return Ok(SourceScopes::all());
    };
    let scopes = if let Some(context) = request.extension::<TokenScopeContext>() {
        context.scopes.clone()
    } else if token.starts_with("jco_") {
        let hash = integration_sdk::hash_secret_sha256(token);
        OauthAccessToken::first_where(OauthAccessToken::access_token_hash.eq(hash))
            .await?
            .map(|token| token.scopes.0)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let allowed = |scope| {
        if user.is_agent() {
            scopes.iter().any(|granted| granted == scope)
        } else {
            PersonalApiToken::scope_satisfied(&scopes, scope)
        }
    };
    Ok(SourceScopes {
        issues: allowed("read:issues"),
        docs: allowed("read:docs"),
    })
}

struct ResolvedSource {
    canonical: String,
    url: String,
}

async fn resolve_proposed_source(
    user: &User,
    project: &Project,
    source: &str,
) -> laravel::Result<Option<ResolvedSource>> {
    if let Some(key) = source.strip_prefix("issue:")
        && stable_id(key).is_none()
    {
        let key = key.trim().to_ascii_uppercase();
        let issue = Issue::first_where(
            Issue::project_id.eq(project.id)
                & Issue::organization_id.eq(project.organization_id)
                & Issue::key.eq(key)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .await?;
        let Some(issue) = issue else {
            return Ok(None);
        };
        return Ok(user
            .can(IssuePolicy::view, &issue)
            .await?
            .then(|| issue_source(project.id, issue.id)));
    }
    visible_source(user, project, source).await
}

fn stable_id(value: &str) -> Option<u64> {
    value
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .map(|id| id as u64)
}

fn issue_source(project_id: u64, issue_id: u64) -> ResolvedSource {
    ResolvedSource {
        canonical: format!("issue:{issue_id}"),
        url: format!("/projects/{project_id}/memory/issues/{issue_id}"),
    }
}

pub async fn show_source_issue(
    Authenticated(user): Authenticated<User>,
    project: Project,
    issue: Issue,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    laravel::abort_unless(
        issue.organization_id == project.organization_id
            && issue.project_id == project.id
            && issue.archived_at.is_none()
            && !issue.is_deleted(),
        404,
    )?;
    user.authorize(IssuePolicy::view, &issue).await?;
    Ok(super::issues::render_issue_show(&user, issue)
        .await?
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

async fn visible_source(user: &User, project: &Project, source: &str) -> laravel::Result<Option<ResolvedSource>> {
    let mut visibility = None;
    Ok(resolve_sources(user, project, &[source.to_owned()], &mut visibility)
        .await?
        .remove(source))
}

async fn visible_sources(
    user: &User,
    project: &Project,
    entries: &db::Builder<ProjectMemory>,
    scopes: SourceScopes,
) -> laravel::Result<HashMap<String, ResolvedSource>> {
    let source = ProjectMemory::source_ref;
    let condition = match (scopes.issues, scopes.docs) {
        (false, false) => return Ok(HashMap::new()),
        (true, false) => source.like("issue:%"),
        (false, true) => source.like("doc:%"),
        (true, true) => source.like("issue:%") | source.like("doc:%"),
    };
    const BATCH_SIZE: usize = 256;
    let query = entries
        .clone()
        .filter(condition)
        .distinct()
        .order_by(source.asc())
        .limit(BATCH_SIZE as u64);
    let mut after = String::new();
    let mut visibility = None;
    let mut links = HashMap::new();
    loop {
        let batch: Vec<String> = query.clone().filter(source.gt(&after)).pluck(source).await?;
        links.extend(resolve_sources(user, project, &batch, &mut visibility).await?);
        if batch.len() < BATCH_SIZE {
            return Ok(links);
        }
        after = batch.into_iter().last().unwrap_or_default();
    }
}

async fn resolve_sources(
    user: &User,
    project: &Project,
    sources: &[String],
    docs_visibility: &mut Option<DocsVisibility>,
) -> laravel::Result<HashMap<String, ResolvedSource>> {
    let mut links = HashMap::new();
    let doc_refs: Vec<_> = sources
        .iter()
        .filter_map(|source| stable_id(source.strip_prefix("doc:")?).map(|id| (source, id)))
        .collect();
    if !doc_refs.is_empty() {
        if docs_visibility.is_none() {
            *docs_visibility = Some(DocsVisibility::for_project(user, project).await?);
        }
        let visibility = docs_visibility.as_ref().expect("visibility was loaded");
        let ids: Vec<_> = doc_refs.iter().map(|(_, id)| *id).collect();
        let projects = project_ids_for_pages(&ids).await?;
        let pages = Page::query()
            .filter(
                Page::id.is_in(&ids) & Page::archived_at.is_null() & Page::scope.eq(crate::models::PageScope::Project),
            )
            .get()
            .await?;
        let visible: HashMap<_, _> = pages
            .into_iter()
            .filter(|page| projects.get(&page.id) == Some(&project.id) && visibility.can_view(page, Some(project.id)))
            .map(|page| (page.id, page))
            .collect();
        for (source, id) in doc_refs {
            if let Some(page) = visible.get(&id) {
                links.insert(
                    source.clone(),
                    ResolvedSource {
                        canonical: format!("doc:{id}"),
                        url: page.url_for(Some(project.id)),
                    },
                );
            }
        }
    }
    // A stored key cannot establish which issue was originally cited, even with a redirect.
    let issue_refs: Vec<_> = sources
        .iter()
        .filter_map(|source| stable_id(source.strip_prefix("issue:")?).map(|id| (source, id)))
        .collect();
    if issue_refs.is_empty() {
        return Ok(links);
    }
    let ids = issue_refs.iter().map(|(_, id)| *id);
    let issues = Issue::query()
        .filter(
            Issue::id.is_in(ids)
                & Issue::project_id.eq(project.id)
                & Issue::organization_id.eq(project.organization_id)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .get()
        .await?;
    let visible: HashSet<_> = IssueSecurityService::filter_visible_issues(user, project.organization_id, issues)
        .await?
        .into_iter()
        .map(|issue| issue.id)
        .collect();
    for (source, id) in issue_refs {
        if visible.contains(&id) {
            links.insert(source.clone(), issue_source(project.id, id));
        }
    }
    Ok(links)
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(filters): Query<MemorySearch>,
    Valid(form): Valid<Review>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    let id = form.memory_id as i64;
    let pid = project.id as i64;
    db::transaction(async |_| {
        let project = db::query!("SELECT * FROM projects WHERE id = {pid} FOR SHARE")
            .select_one_as::<Project>()
            .await?
            .or_abort(404)?;
        require_active_project(&project)?;
        let mut memory = db::query!("SELECT * FROM project_memories WHERE id = {id} AND project_id = {pid} FOR UPDATE")
            .select_one_as::<ProjectMemory>()
            .await?
            .or_abort(404)?;
        if is_internal_source(&memory.source_ref)
            && visible_source(&user, &project, &memory.source_ref).await?.is_none()
        {
            return Err(laravel::abort(404));
        }
        if memory.version != form.expected_version
            || memory.expires_at.is_some_and(|time| time <= laravel::now().into())
        {
            return Err(laravel::abort(409));
        }
        let version = memory.version + 1;
        match (memory.state.as_str(), form.action.as_str()) {
            ("pending", "approve") if memory.author_id != Some(user.id) => {
                update!(memory {
                    state: "approved",
                    version
                })
                .await?
            }
            ("pending", "reject") => {
                update!(memory {
                    state: "rejected",
                    version
                })
                .await?
            }
            ("approved", "revoke") => {
                update!(memory {
                    state: "revoked",
                    pinned: false,
                    version
                })
                .await?
            }
            ("approved", "pin" | "unpin") => {
                update!(memory {
                    pinned: form.action == "pin",
                    version
                })
                .await?
            }
            ("pending" | "approved", "edit") => {
                let Some(content) = form.content.filter(|s| !s.trim().is_empty()) else {
                    invalid!(content => "Content is required.");
                };
                update!(memory {
                    content,
                    author_id: Some(user.id),
                    state: "pending",
                    pinned: false,
                    version
                })
                .await?
            }
            _ => return Err(laravel::abort(403)),
        };
        record_revision(&memory, &user).await
    })
    .await?;
    let search = filters.q.as_deref().unwrap_or_default().trim();
    Ok(Redirect::to(memory_url(project.id, search, filters.page)).into_response())
}

async fn record_revision(memory: &ProjectMemory, user: &User) -> laravel::Result<()> {
    create!(MemoryRevision {
        project_memory_id: memory.id,
        actor_id: Some(user.id),
        version: memory.version,
        snapshot: db::Json(json!(memory)),
    })
    .await?;
    Ok(())
}
