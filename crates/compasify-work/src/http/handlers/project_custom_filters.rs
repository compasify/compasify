use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::json;

use crate::actions::projects::create::ensure_project_default_board;
use crate::models::{BoardQuickFilter, Project, ProjectPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProjectCustomFilterInput {
    #[validate(required, max_length(100))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[validate(required, max_length(2000))]
    pub cql: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProjectCustomFilterInput {
    #[validate(required, max_length(100))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    #[validate(required, max_length(2000))]
    pub cql: Sometimes<String>,
}

fn validate_cql(raw: &str) -> laravel::Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        invalid!(cql => "Filter query (CQL) is required.");
    }
    if let Err(err) = cql::parse_cql(trimmed) {
        invalid!(cql => format!("Invalid CQL query: {err}"));
    }
    Ok(trimmed.to_owned())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreProjectCustomFilterInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let name = form.name.trim();
    if name.is_empty() {
        invalid!(name => "Filter name is required.");
    }
    let cql_str = validate_cql(&form.cql)?;
    let description = form.description.as_deref().map(str::trim).filter(|s| !s.is_empty());

    let board = ensure_project_default_board(&project).await?;
    let existing = BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(board.id))
        .order_by(BoardQuickFilter::position.desc())
        .first()
        .await?;
    let next_pos = existing.map_or(0, |f| f.position + 1);

    let created = create!(BoardQuickFilter {
        board_id: board.id,
        name,
        description,
        filter_spec: json!({}),
        cql: Some(cql_str.as_str()),
        position: next_pos,
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project_custom_filter.created",
        Some("Project"),
        Some(project.id),
        format!("Created custom filter '{}' on {}", created.name, project.key),
        json!({ "filter_id": created.id }),
        None,
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(created).into_response());
    }

    inertia::flash("toast", format!("Custom filter '{}' created.", created.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut filter: BoardQuickFilter,
    input: ValidRequest<UpdateProjectCustomFilterInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let board = ensure_project_default_board(&project).await?;
    if filter.board_id != board.id {
        return Err(laravel::abort(404));
    }

    let (form, request) = input.into_parts();

    if let Sometimes::Present(name) = &form.name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            invalid!(name => "Filter name is required.");
        }
        update!(filter { name: trimmed }).await?;
    }
    if let Sometimes::Present(desc) = &form.description {
        let cleaned = desc.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(filter { description: cleaned }).await?;
    }
    if let Sometimes::Present(raw_cql) = &form.cql {
        let cql_str = validate_cql(raw_cql)?;
        update!(filter {
            cql: Some(cql_str.as_str()),
            filter_spec: json!({}),
        })
        .await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(filter).into_response());
    }

    inertia::flash("toast", "Custom filter updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    filter: BoardQuickFilter,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let board = ensure_project_default_board(&project).await?;
    if filter.board_id != board.id {
        return Err(laravel::abort(404));
    }

    let name = filter.name.clone();
    filter.delete().await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project_custom_filter.deleted",
        Some("Project"),
        Some(project.id),
        format!("Deleted custom filter '{name}' on {}", project.key),
        json!({}),
        None,
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Custom filter deleted.")?;
    Ok(Redirect::back().into_response())
}
