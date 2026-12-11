use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;

use crate::models::{SystemSetting, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSystemSettingsInput {
    pub allow_self_service_organizations: bool,
}

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let settings = SystemSetting::current().await?;

    Ok(inertia::render(
        "Admin/SystemSettings",
        props! { "allowSelfServiceOrganizations" => settings.allow_self_service_organizations },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<UpdateSystemSettingsInput>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let mut settings = SystemSetting::current().await?;
    update!(settings {
        allow_self_service_organizations: input.allow_self_service_organizations,
    })
    .await?;

    inertia::flash("toast", "System settings updated.")?;
    Ok(Redirect::to("/admin/system-settings"))
}
