use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::{Organization, OrganizationPolicy, User};

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    organization: Organization,
) -> laravel::Result<Redirect> {
    user.authorize(OrganizationPolicy::view, &organization).await?;

    update!(user {
        active_organization_id: Some(organization.id),
    })
    .await?;

    inertia::flash("toast", format!("Switched to {}.", organization.name))?;
    Ok(Redirect::back())
}
