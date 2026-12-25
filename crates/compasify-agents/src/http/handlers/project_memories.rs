use std::collections::HashMap;

use laravel::axum::body::{Body, to_bytes};
use laravel::db;
use laravel::http::{Created, Next, middleware};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::http::guards::TokenScopeContext;
use crate::models::{Issue, IssuePolicy, MemoryRevision, Project, ProjectMemory, ProjectPolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs;
use crate::services::project_memory_sources::{
    SourceScopes, is_internal_source, resolve_proposed_source, visible_source, visible_sources,
};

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
pub struct Edit {
    #[validate(required, max_length(8000))]
    pub content: String,
    pub expected_version: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Approval {
    pub expected_version: i32,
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
    user.authorize(ProjectPolicy::create_memories, &project).await?;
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
    user.authorize(ProjectPolicy::create_memories, &project).await?;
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
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let search = filters.q.as_deref().unwrap_or_default().trim();
    let query = published_entries(&project, search);
    let items = entries(query, (filters.page, 100)).await?.into_items();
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
    let query = published_entries(&project, "").filter(ProjectMemory::pinned.eq(true));
    let pins = entries(query, (1, 100)).await?;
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
    let search = filters.q.as_deref().unwrap_or_default().trim();
    let results = entries(matching_entries(&project, search), (filters.page, 25)).await?;
    let last_page = results.last_page().max(1);
    if filters.page > last_page {
        return Ok(Redirect::to(memory_url(project.id, search, last_page)).into_response());
    }
    let total = results.total();
    let memories = results.into_items();
    // Everyone in the project reads every entry; only the link to its source depends on the viewer.
    let cited: Vec<String> = memories.iter().map(|memory| memory.source_ref.clone()).collect();
    let source_links: HashMap<_, _> = visible_sources(&user, &project, &cited)
        .await?
        .into_iter()
        .map(|(reference, source)| (reference, source.url))
        .collect();
    let editable = !project.is_archived();
    let can_propose = editable && user.can(ProjectPolicy::create_memories, &project).await?;
    let can_approve = editable && user.can(ProjectPolicy::approve_memories, &project).await?;
    let can_edit = editable && user.can(ProjectPolicy::edit_memories, &project).await?;
    let can_delete = editable && user.can(ProjectPolicy::delete_memories, &project).await?;
    let can_create = editable && user.can(ProjectPolicy::create_issues, &project).await?;
    let ai_enabled = can_create && assistant::ai_enabled(&user, &project).await?;
    let sprints = assistant::sprint_options(&project).await?;
    Ok(inertia::render(
        "Projects/Memory",
        props! {
            "project" => project,
            "memories" => memories,
            "sourceLinks" => source_links,
            "canApprove" => can_approve,
            "canEdit" => can_edit,
            "canDelete" => can_delete,
            "canPropose" => can_propose,
            "canCreate" => can_create,
            "aiEnabled" => ai_enabled,
            "sprints" => sprints,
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

fn matching_entries(project: &Project, search: &str) -> db::Builder<ProjectMemory> {
    let query =
        ProjectMemory::query().filter(ProjectMemory::project_id.eq(project.id) & ProjectMemory::state.ne("revoked"));
    if search.is_empty() {
        return query;
    }
    // The search box matches literal substrings, including SQL pattern characters.
    let text = search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let pattern = format!("%{text}%");
    query.filter(
        ProjectMemory::content.like(&pattern)
            | ProjectMemory::source_ref.like(&pattern)
            | ProjectMemory::category.like(&pattern)
            | ProjectMemory::state.like(&pattern),
    )
}

fn published_entries(project: &Project, search: &str) -> db::Builder<ProjectMemory> {
    matching_entries(project, search).filter(
        ProjectMemory::state.eq("approved")
            & (ProjectMemory::expires_at.is_null() | ProjectMemory::expires_at.gt(laravel::now())),
    )
}

async fn entries(
    query: db::Builder<ProjectMemory>,
    (page, per_page): (u64, u64),
) -> laravel::Result<Paginator<ProjectMemory>> {
    query
        .order_by(ProjectMemory::updated_at.desc())
        .order_by(ProjectMemory::id.desc())
        .paginate(per_page)
        .page(Some(page))
        .await
}

async fn source_scopes(request: &Request, user: &User) -> laravel::Result<SourceScopes> {
    let Some(token) = request.bearer_token() else {
        return Ok(SourceScopes::all());
    };
    let scopes = if let Some(context) = request.extension::<TokenScopeContext>() {
        context.scopes.clone()
    } else if token.starts_with("jco_") {
        let hash = integration_sdk::hash_secret_sha256(token);
        crate::host::current().oauth_access_token_scopes(&hash).await?
    } else {
        Vec::new()
    };
    Ok(SourceScopes::from_grants(user, &scopes))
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
    Ok(crate::host::current()
        .render_issue_show(&user, issue)
        .await?
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(filters): Query<MemorySearch>,
    Valid(form): Valid<Review>,
) -> laravel::Result<Response> {
    let action = match form.action.as_str() {
        "approve" => Change::Approve,
        "reject" => Change::Reject,
        "pin" => Change::Pin(true),
        "unpin" => Change::Pin(false),
        "edit" => Change::Edit(form.content.unwrap_or_default()),
        "delete" => Change::Delete,
        _ => return Err(laravel::abort(403)),
    };
    change_entry(&user, &project, form.memory_id, Some(form.expected_version), action).await?;
    let search = filters.q.as_deref().unwrap_or_default().trim();
    Ok(Redirect::to(memory_url(project.id, search, filters.page)).into_response())
}

pub async fn update_entry(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_memory: ProjectMemory,
    Valid(form): Valid<Edit>,
) -> laravel::Result<Json<ProjectMemory>> {
    let action = Change::Edit(form.content);
    let memory = change_entry(&user, &project, project_memory.id, form.expected_version, action).await?;
    Ok(Json(memory))
}

pub async fn destroy_entry(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_memory: ProjectMemory,
) -> laravel::Result<Json<Value>> {
    let memory = change_entry(&user, &project, project_memory.id, None, Change::Delete).await?;
    Ok(Json(json!({ "deleted": true, "id": memory.id })))
}

pub async fn approve_entry(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_memory: ProjectMemory,
    Valid(form): Valid<Approval>,
) -> laravel::Result<Json<ProjectMemory>> {
    let expected = Some(form.expected_version);
    let memory = change_entry(&user, &project, project_memory.id, expected, Change::Approve).await?;
    Ok(Json(memory))
}

enum Change {
    Approve,
    Reject,
    Pin(bool),
    Edit(String),
    Delete,
}

async fn change_entry(
    user: &User,
    project: &Project,
    id: u64,
    expected_version: Option<i32>,
    change: Change,
) -> laravel::Result<ProjectMemory> {
    user.authorize(ProjectPolicy::browse, project).await?;
    match change {
        Change::Approve | Change::Reject | Change::Pin(_) => {
            user.authorize(ProjectPolicy::approve_memories, project).await?;
        }
        Change::Edit(_) => user.authorize(ProjectPolicy::edit_memories, project).await?,
        Change::Delete => user.authorize(ProjectPolicy::delete_memories, project).await?,
    }
    let id = id as i64;
    let pid = project.id as i64;
    db::transaction(async |_| {
        let project = db::query!("SELECT * FROM projects WHERE id = {pid} FOR SHARE")
            .select_one_as::<Project>()
            .await?
            .or_abort(404)?;
        require_active_project(&project)?;
        let mut memory = db::query!(
            "SELECT * FROM project_memories
             WHERE id = {id} AND project_id = {pid} AND state <> 'revoked' FOR UPDATE"
        )
        .select_one_as::<ProjectMemory>()
        .await?
        .or_abort(404)?;
        let expired = memory.expires_at.is_some_and(|time| time <= laravel::now().into());
        if expected_version.is_some_and(|expected| expected != memory.version)
            || (expired && !matches!(change, Change::Delete))
        {
            return Err(laravel::abort(409));
        }
        let version = memory.version + 1;
        match (memory.state.as_str(), &change) {
            ("pending", Change::Approve) => {
                update!(memory {
                    state: "approved",
                    version
                })
                .await?
            }
            ("pending", Change::Reject) => {
                update!(memory {
                    state: "rejected",
                    version
                })
                .await?
            }
            ("approved", Change::Pin(pinned)) => {
                update!(memory {
                    pinned: *pinned,
                    version
                })
                .await?
            }
            ("pending" | "approved", Change::Edit(content)) => {
                if content.trim().is_empty() {
                    invalid!(content => "Content is required.");
                }
                update!(memory {
                    content: content.as_str(),
                    state: "pending",
                    pinned: false,
                    version
                })
                .await?
            }
            // The row and its revisions stay for the record; no page or API shows it again.
            (_, Change::Delete) => {
                update!(memory {
                    state: "revoked",
                    pinned: false,
                    version
                })
                .await?
            }
            _ => return Err(laravel::abort(403)),
        };
        record_revision(&memory, user).await?;
        Ok(memory)
    })
    .await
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
