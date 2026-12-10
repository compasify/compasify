use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Deserialize;

use crate::models::{Project, ProjectPolicy, User};
use crate::services::plugin_registry::PluginService;

#[derive(Deserialize)]
pub struct ProjectAppParams {
    pub plugin_id: String,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params(params): Params<ProjectAppParams>,
) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let payload = PluginService::resolve_project_tab_payload(&user, &project, &params.plugin_id)
        .await?
        .or_abort(404)?;

    Ok(inertia::render(
        "Projects/PluginTab",
        props! {
            "project" => project,
            "pluginId" => params.plugin_id,
            "slotPayload" => payload,
        },
    ))
}
