use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage::FileResponse;
use laravel::validation::invalid;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Organization, OrganizationPolicy, User};
use crate::services::file_storage;

const ALLOWED_RASTER_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

#[laravel::input]
#[validate(authenticated)]
pub struct UploadOrgLogoInput {
    #[validate(required, file, max_kilobytes(2048))]
    pub logo: UploadedFile,
}

fn has_inline_event_handler(lower_svg: &str) -> bool {
    let bytes = lower_svg.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        let prev_is_boundary = i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'/';
        if prev_is_boundary && bytes[i] == b'o' && bytes[i + 1] == b'n' && bytes[i + 2].is_ascii_alphabetic() {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn is_safe_svg(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let lower = text.to_ascii_lowercase();
    if !lower.contains("<svg") {
        return false;
    }
    let forbidden = [
        "<script",
        "</script",
        "javascript:",
        "<foreignobject",
        "<iframe",
        "<object",
        "<embed",
    ];
    if forbidden.iter().any(|token| lower.contains(token)) {
        return false;
    }
    !has_inline_event_handler(&lower)
}

pub async fn detect_logo_extension(logo: &UploadedFile) -> laravel::Result<&'static str> {
    if let Some(ext) = logo.extension()
        && let Some(&allowed) = ALLOWED_RASTER_EXTENSIONS.iter().find(|&&a| a.eq_ignore_ascii_case(ext))
    {
        return Ok(allowed);
    }

    let claims_svg = logo
        .client_extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
        || logo
            .client_content_type()
            .is_some_and(|ct| ct.eq_ignore_ascii_case("image/svg+xml"));

    if claims_svg {
        let bytes = tokio::fs::read(logo.path()).await?;
        if is_safe_svg(&bytes) {
            return Ok("svg");
        }
        invalid!(logo => "The logo SVG file is invalid or contains unsupported scripts.");
    }

    invalid!(logo => "The logo field must be a PNG, JPG, WebP, or SVG image.");
}

pub async fn store_org_logo(org: &mut Organization, logo: &UploadedFile) -> laravel::Result<()> {
    let ext = detect_logo_extension(logo).await?;
    let filename = format!("{}-{}.{ext}", org.id, laravel::str::random(8));
    let new_path = file_storage::store_upload_as("org-logos", logo, &filename).await?;

    if let Some(old_path) = org.icon_path.clone()
        && old_path != new_path
    {
        let _ = file_storage::delete_reference(&old_path).await;
    }

    update!(org {
        icon_path: Some(new_path),
    })
    .await?;

    Ok(())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UploadOrgLogoInput>,
) -> laravel::Result<Redirect> {
    let mut org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::update, &org).await?;

    store_org_logo(&mut org, &input.logo).await?;

    inertia::flash("toast", "Organization logo updated.")?;
    Ok(Redirect::back())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    organization: Organization,
) -> laravel::Result<FileResponse> {
    user.authorize(OrganizationPolicy::view, &organization).await?;

    let path = organization.icon_path.or_abort(404)?;
    file_storage::response_for_reference(&path).await
}
