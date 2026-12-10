use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Organization, OrganizationPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UploadOrgLogoInput {
    #[validate(required, image, max_kilobytes(2048))]
    pub logo: UploadedFile,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UploadOrgLogoInput>,
) -> laravel::Result<Redirect> {
    let mut org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::update, &org).await?;

    let ext = input.logo.extension().unwrap_or("png");
    let filename = format!("{}-{}.{ext}", org.id, laravel::str::random(8));
    let new_path = input.logo.store_as("org-logos", &filename).disk("local").await?;

    if let Some(old_path) = org.icon_path.clone()
        && old_path != new_path
    {
        let _ = storage::disk("local")?.delete(&old_path).await;
    }

    update!(org {
        icon_path: Some(new_path),
    })
    .await?;

    inertia::flash("toast", "Organization logo updated.")?;
    Ok(Redirect::back())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    organization: Organization,
) -> laravel::Result<FileResponse> {
    user.authorize(OrganizationPolicy::view, &organization).await?;

    let path = organization.icon_path.or_abort(404)?;
    storage::disk("local")?.response(&path)
}
