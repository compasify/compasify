use laravel::prelude::*;
use laravel::validation::Valid;
use serde_json::json;

use crate::models::{Project, ProjectPolicy, User};
use crate::services::{agent_runtime_settings, audit_logger::AuditLogger};

#[laravel::input]
#[validate(authenticated)]
pub struct PreferenceInput {
    pub enabled: bool,
}

pub async fn update_user(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<PreferenceInput>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(!user.is_agent(), 403)?;
    agent_runtime_settings::set_user(user.id, input.enabled).await?;
    Ok(Redirect::back())
}

pub async fn update_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<PreferenceInput>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(!user.is_agent(), 403)?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    agent_runtime_settings::set_project(project.id, input.enabled).await?;
    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.agent_runtime_setting",
        Some("project"),
        Some(project.id),
        "Changed the project Agent Runtime setting",
        json!({"enabled":input.enabled}),
        None,
    )
    .await;
    Ok(Redirect::back())
}

#[cfg(feature = "agent-runtime")]
pub async fn update_runner(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut request: Request,
) -> laravel::Result<Redirect> {
    // Parse sensitive configuration without session validation-flash or echo.
    crate::actions::agent_approvals::require_admin(&user, &project, true).await?;
    laravel::abort_unless(
        request.is_secure()
            || (request.ip().is_loopback()
                && matches!(request.host().as_str(), "localhost" | "127.0.0.1" | "::1" | "[::1]")),
        403,
    )?;
    request.load_input().await?;
    let raw = request.content().or_abort(400)?;
    laravel::abort_unless(raw.len() <= 8192, 413)?;
    let input = serde_json::from_slice(raw).map_err(|_| laravel::abort(422))?;
    crate::services::agent_runner::configure(&user, &project, input).await?;
    Ok(Redirect::back())
}
