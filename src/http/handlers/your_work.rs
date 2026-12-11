use laravel::inertia::{self, props};
use laravel::prelude::*;

use crate::actions::organizations::bootstrap::sync_active_organization;
use crate::models::{Team, User};
use crate::services::permissions::PermissionService;

#[laravel::auth::page(home)]
pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let Some(org) = sync_active_organization(&mut user).await? else {
        return Ok(Redirect::to("/organizations/settings").into_response());
    };
    let projects = PermissionService::browsable_projects(&user, org.id).await?;
    let teams = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .order_by(Team::name)
        .limit(6)
        .get()
        .await?;

    Ok(inertia::render(
        "YourWork/Index",
        props! {
            "organization" => org,
            "recentProjects" => projects,
            "teams" => teams,
        },
    )
    .into_response())
}
