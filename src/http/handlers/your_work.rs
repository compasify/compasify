use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Team, User};
use crate::services::permissions::PermissionService;

pub async fn root(user: Authenticated<User>) -> laravel::Result<Page> {
    index(user).await
}

#[laravel::auth::page(home)]
pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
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
    ))
}
