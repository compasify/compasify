use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use super::organization_disablements::{after_leaving, record};
use crate::actions::organizations::lifecycle::{self, holds_app_data};
use crate::models::{Organization, OrganizationPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteOrganizationInput {
    #[validate(required, max_length(255))]
    pub name: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut organization: Organization,
    request: Request,
) -> laravel::Result<Redirect> {
    user.authorize(OrganizationPolicy::manage_lifecycle, &organization)
        .await?;
    let input = request.validate::<DeleteOrganizationInput>().await?;
    if input.name.trim() != organization.name.trim() {
        invalid!(name => "The name does not match this organization.");
    }
    if holds_app_data(organization.id).await? {
        invalid!(name => "An installed app still holds data for this organization. Remove the app and its data first.");
    }

    lifecycle::schedule_deletion(&mut organization).await?;
    record(
        &request,
        &user,
        &organization,
        "organization.deletion_scheduled",
        "scheduled for deletion",
    )
    .await?;

    inertia::flash("toast", format!("{} will be deleted.", organization.name))?;
    Ok(after_leaving(&request))
}
