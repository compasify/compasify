use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::json;

use crate::models::{Project, ProjectPolicy, ProjectShortcut, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProjectShortcutInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(required, max_length(1000))]
    pub url: String,
    #[validate(max_length(255))]
    pub description: Option<String>,
    #[validate(max_length(48))]
    pub icon: Option<String>,
    pub position: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProjectShortcutInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(required, max_length(1000))]
    pub url: Sometimes<String>,
    #[validate(max_length(255))]
    pub description: Sometimes<Option<String>>,
    #[validate(max_length(48))]
    pub icon: Sometimes<String>,
    pub position: Sometimes<i32>,
}

fn validate_safe_shortcut_url(raw: &str) -> laravel::Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 1000 {
        invalid!(url => "URL is required and must be at most 1000 characters.");
    }
    let is_safe_http = trimmed.starts_with("https://") || trimmed.starts_with("http://");
    let is_safe_relative = trimmed.starts_with('/') && !trimmed.starts_with("//");
    if !is_safe_http && !is_safe_relative {
        invalid!(url => "URL must start with https://, http://, or /.");
    }
    if trimmed.chars().any(char::is_control) {
        invalid!(url => "URL contains invalid control characters.");
    }
    Ok(trimmed.to_owned())
}

fn normalize_icon(raw: Option<&str>) -> String {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => v.chars().take(48).collect(),
        None => "link".to_owned(),
    }
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let shortcuts = ProjectShortcut::query()
        .filter(
            ProjectShortcut::project_id.eq(project.id) & ProjectShortcut::organization_id.eq(project.organization_id),
        )
        .order_by(ProjectShortcut::position.asc())
        .order_by(ProjectShortcut::id.asc())
        .get()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "project": project,
            "shortcuts": shortcuts,
            "canAdminister": can_administer,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/Shortcuts",
        props! {
            "project" => project,
            "shortcuts" => shortcuts,
            "canAdminister" => can_administer,
        },
    )
    .into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreProjectShortcutInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let name = form.name.trim().to_owned();
    if name.is_empty() {
        invalid!(name => "Shortcut name is required.");
    }
    let url = validate_safe_shortcut_url(&form.url)?;
    let description = form
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(255).collect::<String>());
    let icon = normalize_icon(form.icon.as_deref());

    let position = match form.position {
        Some(pos) => pos,
        None => {
            let max_pos = ProjectShortcut::query()
                .filter(ProjectShortcut::project_id.eq(project.id))
                .order_by(ProjectShortcut::position.desc())
                .first()
                .await?
                .map(|s| s.position)
                .unwrap_or(-1);
            max_pos + 1
        }
    };

    let shortcut = create!(ProjectShortcut {
        organization_id: project.organization_id,
        project_id: project.id,
        name: &name,
        url: &url,
        description: description.as_deref(),
        icon: &icon,
        position,
        created_by: Some(user.id),
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(shortcut).into_response());
    }

    inertia::flash("toast", format!("Shortcut '{}' added.", shortcut.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut shortcut: ProjectShortcut,
    input: ValidRequest<UpdateProjectShortcutInput>,
) -> laravel::Result<Response> {
    if shortcut.project_id != project.id || shortcut.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(ref raw_name) = form.name {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            invalid!(name => "Shortcut name is required.");
        }
        update!(shortcut { name: trimmed }).await?;
    }

    if let Sometimes::Present(ref raw_url) = form.url {
        let safe_url = validate_safe_shortcut_url(raw_url)?;
        update!(shortcut { url: &safe_url }).await?;
    }

    if let Sometimes::Present(ref raw_desc) = form.description {
        let desc = raw_desc
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(255).collect::<String>());
        update!(shortcut {
            description: desc.as_deref(),
        })
        .await?;
    }

    if let Sometimes::Present(ref raw_icon) = form.icon {
        let icon = normalize_icon(Some(raw_icon));
        update!(shortcut { icon: &icon }).await?;
    }

    if let Sometimes::Present(position) = form.position {
        update!(shortcut { position }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(shortcut).into_response());
    }

    inertia::flash("toast", "Shortcut updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    shortcut: ProjectShortcut,
    request: Request,
) -> laravel::Result<Response> {
    if shortcut.project_id != project.id || shortcut.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;

    shortcut.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Shortcut deleted.")?;
    Ok(Redirect::back().into_response())
}
