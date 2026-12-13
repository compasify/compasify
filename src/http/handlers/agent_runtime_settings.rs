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
