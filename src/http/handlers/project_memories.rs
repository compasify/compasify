use laravel::db;
use laravel::http::{Created, Next, middleware};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde_json::json;

use crate::models::{MemoryRevision, Project, ProjectMemory, ProjectPolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs;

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

fn require_active_project(project: &Project) -> laravel::Result<()> {
    if project.is_archived() {
        invalid!(project => "Restore the archived project before proposing a new memory.");
    }
    Ok(())
}

#[middleware]
pub async fn authorize_proposal(
    Authenticated(user): Authenticated<User>,
    request: Request,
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
    Ok(next.run(request).await)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<Proposal>,
) -> laravel::Result<Created<ProjectMemory>> {
    if !matches!(
        form.category.as_str(),
        "architecture" | "conventions" | "runbook" | "domain_facts" | "lessons" | "active_context"
    ) {
        invalid!(category => "Unknown memory category.");
    }
    if !(0..=100).contains(&form.confidence) {
        invalid!(confidence => "Confidence must be between 0 and 100.");
    }
    if form.ttl_hours.is_some_and(|ttl| !(1..=8760).contains(&ttl)) {
        invalid!(ttl_hours => "Use 1–8760 hours.");
    }
    let pid = project.id as i64;
    db::transaction(async |_| {
        // Serialize the insert with archiving after the pre-replay check.
        let project = db::query!("SELECT * FROM projects WHERE id = {pid} FOR SHARE")
            .select_one_as::<Project>()
            .await?
            .or_abort(404)?;
        require_active_project(&project)?;
        let memory = create!(ProjectMemory {
            project_id: project.id,
            author_id: Some(user.id),
            category: form.category,
            content: form.content,
            source_ref: form.source_ref,
            confidence: form.confidence,
            version: 1,
            state: "pending",
            pinned: false,
            expires_at: form.ttl_hours.map(|ttl| laravel::now() + ttl.hours()),
        })
        .await?;
        record_revision(&memory, &user).await?;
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
        Ok(Created(memory))
    })
    .await
}

pub async fn published(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(filters): Query<MemorySearch>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let search = filters.q.as_deref().unwrap_or_default().trim();
    let items = entries(&project, false, false, search, filters.page, 100)
        .await?
        .into_items();
    Ok(Json(items)
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

pub async fn context(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let pages = docs::tree_items(&user, project.organization_id, Some(&project), false).await?;
    let pins = entries(&project, false, true, "", 1, 100).await?;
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
    let results = entries(&project, review, false, search, filters.page, 25).await?;
    let last_page = results.last_page().max(1);
    if filters.page > last_page {
        return Ok(Redirect::to(memory_url(project.id, search, last_page)).into_response());
    }
    let total = results.total();
    let memories = results.into_items();
    Ok(inertia::render(
        "Projects/Memory",
        props! {
            "project" => project,
            "memories" => memories,
            "canReview" => review,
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

async fn entries(
    project: &Project,
    review: bool,
    pinned: bool,
    search: &str,
    page: u64,
    per_page: u64,
) -> laravel::Result<Paginator<ProjectMemory>> {
    let mut query = ProjectMemory::query().filter(ProjectMemory::project_id.eq(project.id));
    if !review {
        query = query.filter(
            ProjectMemory::state.eq("approved")
                & (ProjectMemory::expires_at.is_null() | ProjectMemory::expires_at.gt(laravel::now())),
        );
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
    Ok(query
        .order_by(ProjectMemory::updated_at.desc())
        .order_by(ProjectMemory::id.desc())
        .paginate(per_page)
        .page(Some(page))
        .await?)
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
        let mut memory = db::query!("SELECT * FROM project_memories WHERE id = {id} AND project_id = {pid} FOR UPDATE")
            .select_one_as::<ProjectMemory>()
            .await?
            .or_abort(404)?;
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
