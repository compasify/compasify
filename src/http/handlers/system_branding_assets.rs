use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage::FileResponse;
use laravel::validation::invalid;

use crate::http::handlers::organization_logos::detect_logo_extension;
use crate::models::{SystemSetting, User};
use crate::services::file_storage;

#[laravel::input]
#[validate(authenticated)]
pub struct UploadBrandingAssetInput {
    #[validate(required, file, max_kilobytes(2048))]
    pub file: UploadedFile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrandingSlot {
    LogoLight,
    LogoDark,
    LogoMark,
    Favicon,
}

impl BrandingSlot {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "logo-light" | "logo_light" => Some(Self::LogoLight),
            "logo-dark" | "logo_dark" => Some(Self::LogoDark),
            "logo-mark" | "logo_mark" => Some(Self::LogoMark),
            "favicon" => Some(Self::Favicon),
            _ => None,
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::LogoLight => "logo-light",
            Self::LogoDark => "logo-dark",
            Self::LogoMark => "logo-mark",
            Self::Favicon => "favicon",
        }
    }

    fn current_path(self, settings: &SystemSetting) -> Option<&str> {
        match self {
            Self::LogoLight => settings.logo_light_path.as_deref(),
            Self::LogoDark => settings.logo_dark_path.as_deref(),
            Self::LogoMark => settings.logo_mark_path.as_deref(),
            Self::Favicon => settings.favicon_path.as_deref(),
        }
    }
}

async fn detect_branding_extension(file: &UploadedFile, slot: BrandingSlot) -> laravel::Result<&'static str> {
    if slot == BrandingSlot::Favicon {
        let claims_ico = file.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ico"))
            || file
                .client_extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ico"))
            || file.client_content_type().is_some_and(|ct| {
                ct.eq_ignore_ascii_case("image/x-icon") || ct.eq_ignore_ascii_case("image/vnd.microsoft.icon")
            });
        if claims_ico {
            let bytes = tokio::fs::read(file.path()).await?;
            // Standard ICO header starts with 00 00 01 00
            if bytes.len() >= 4 && bytes[0] == 0 && bytes[1] == 0 && bytes[2] == 1 && bytes[3] == 0 {
                return Ok("ico");
            }
            invalid!(file => "The favicon ICO file is invalid.");
        }
    }

    detect_logo_extension(file).await
}

async fn update_slot_path(
    settings: &mut SystemSetting,
    slot: BrandingSlot,
    new_path: Option<String>,
) -> laravel::Result<()> {
    match slot {
        BrandingSlot::LogoLight => {
            update!(settings {
                logo_light_path: new_path,
            })
            .await?;
        }
        BrandingSlot::LogoDark => {
            update!(settings {
                logo_dark_path: new_path,
            })
            .await?;
        }
        BrandingSlot::LogoMark => {
            update!(settings {
                logo_mark_path: new_path,
            })
            .await?;
        }
        BrandingSlot::Favicon => {
            update!(settings { favicon_path: new_path }).await?;
        }
    }
    Ok(())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(slot_raw): Params<String>,
    Valid(input): Valid<UploadBrandingAssetInput>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let slot = BrandingSlot::parse(&slot_raw).or_abort(404)?;

    let ext = detect_branding_extension(&input.file, slot).await?;
    let filename = format!("{}-{}.{ext}", slot.slug(), laravel::str::random(10));
    let new_path = file_storage::store_upload_as("system-branding", &input.file, &filename).await?;

    let mut settings = SystemSetting::current().await?;
    let old_path = slot.current_path(&settings).map(str::to_owned);

    update_slot_path(&mut settings, slot, Some(new_path.clone())).await?;

    if let Some(old) = old_path
        && old != new_path
    {
        let _ = file_storage::delete_reference(&old).await;
    }

    inertia::flash("toast", "Branding asset updated.")?;
    Ok(Redirect::to("/admin/system-settings?section=branding"))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(slot_raw): Params<String>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let slot = BrandingSlot::parse(&slot_raw).or_abort(404)?;

    let mut settings = SystemSetting::current().await?;
    let old_path = slot.current_path(&settings).map(str::to_owned);

    update_slot_path(&mut settings, slot, None).await?;

    if let Some(old) = old_path {
        let _ = file_storage::delete_reference(&old).await;
    }

    inertia::flash("toast", "Branding asset reset to default.")?;
    Ok(Redirect::to("/admin/system-settings?section=branding"))
}

pub async fn show(Params(slot_raw): Params<String>) -> laravel::Result<FileResponse> {
    let slot = BrandingSlot::parse(&slot_raw).or_abort(404)?;
    let settings = SystemSetting::current().await?;
    let path = slot.current_path(&settings).or_abort(404)?;
    file_storage::response_for_reference(path).await
}
