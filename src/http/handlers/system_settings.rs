use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde_json::json;

use crate::actions::apps::development;
use crate::models::{SystemSetting, User};
use crate::services::file_storage::{self, StorageDriver};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSystemSettingsInput {
    pub allow_development_packages: Sometimes<bool>,
    pub allow_self_service_organizations: Sometimes<bool>,
    #[validate(max_length(16))]
    pub storage_driver: Sometimes<String>,
    #[validate(max_length(500))]
    pub s3_endpoint: Sometimes<Option<String>>,
    #[validate(max_length(255))]
    pub s3_bucket: Sometimes<Option<String>>,
    #[validate(max_length(64))]
    pub s3_region: Sometimes<String>,
    #[validate(max_length(255))]
    pub s3_access_key_id: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub s3_secret_access_key: Sometimes<Option<String>>,
    pub s3_use_path_style: Sometimes<bool>,
    #[validate(max_length(500))]
    pub s3_public_url: Sometimes<Option<String>>,
    pub max_upload_file_bytes: Sometimes<i64>,
    pub default_org_storage_quota_bytes: Sometimes<i64>,
}

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let settings = SystemSetting::current().await?;

    let dev = development::configured().await?;
    Ok(inertia::render(
        "Admin/SystemSettings",
        props! {
            "allowDevelopmentPackages" => dev,
            "developmentAvailable" => development::available(),
            "allowSelfServiceOrganizations" => settings.allow_self_service_organizations,
            "storageSettings" => json!({
                "storage_driver": settings.storage_driver,
                "s3_endpoint": settings.s3_endpoint,
                "s3_bucket": settings.s3_bucket,
                "s3_region": settings.s3_region,
                "s3_access_key_id": settings.s3_access_key_id,
                "has_s3_secret": settings.s3_secret_access_key_encrypted.is_some(),
                "s3_use_path_style": settings.s3_use_path_style,
                "s3_public_url": settings.s3_public_url,
                "max_upload_file_bytes": settings.max_upload_file_bytes,
                "default_org_storage_quota_bytes": settings.default_org_storage_quota_bytes,
            }),
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<UpdateSystemSettingsInput>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let mut settings = SystemSetting::current().await?;

    if let Sometimes::Present(allow) = input.allow_development_packages {
        // This is a separate consent action. A subsequent storage validation
        // failure must never leave unsigned package intake enabled.
        laravel::abort_unless(
            !matches!(&input.allow_self_service_organizations, Sometimes::Present(_))
                && !matches!(&input.storage_driver, Sometimes::Present(_))
                && !matches!(&input.s3_endpoint, Sometimes::Present(_))
                && !matches!(&input.s3_bucket, Sometimes::Present(_))
                && !matches!(&input.s3_region, Sometimes::Present(_))
                && !matches!(&input.s3_access_key_id, Sometimes::Present(_))
                && !matches!(&input.s3_secret_access_key, Sometimes::Present(_))
                && !matches!(&input.s3_use_path_style, Sometimes::Present(_))
                && !matches!(&input.s3_public_url, Sometimes::Present(_))
                && !matches!(&input.max_upload_file_bytes, Sometimes::Present(_))
                && !matches!(&input.default_org_storage_quota_bytes, Sometimes::Present(_)),
            422,
        )?;
        development::configure(&user, allow).await?;
        return Ok(Redirect::to("/admin/system-settings"));
    }
    if let Sometimes::Present(allow) = input.allow_self_service_organizations {
        update!(settings {
            allow_self_service_organizations: allow,
        })
        .await?;
    }
    if let Sometimes::Present(driver) = input.storage_driver {
        let normalized = StorageDriver::parse(&driver).as_str();
        update!(settings {
            storage_driver: normalized,
        })
        .await?;
    }
    if let Sometimes::Present(endpoint) = input.s3_endpoint {
        let cleaned = endpoint.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings { s3_endpoint: cleaned }).await?;
    }
    if let Sometimes::Present(bucket) = input.s3_bucket {
        let cleaned = bucket.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings { s3_bucket: cleaned }).await?;
    }
    if let Sometimes::Present(region) = input.s3_region {
        let cleaned = region.trim();
        let region_val = if cleaned.is_empty() { "us-east-1" } else { cleaned };
        update!(settings { s3_region: region_val }).await?;
    }
    if let Sometimes::Present(access_key) = input.s3_access_key_id {
        let cleaned = access_key.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            s3_access_key_id: cleaned,
        })
        .await?;
    }
    if let Sometimes::Present(secret_opt) = input.s3_secret_access_key {
        let encrypted = match secret_opt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(plain) => Some(file_storage::encrypt_s3_secret(plain)?),
            None => None,
        };
        update!(settings {
            s3_secret_access_key_encrypted: encrypted,
        })
        .await?;
    }
    if let Sometimes::Present(path_style) = input.s3_use_path_style {
        update!(settings {
            s3_use_path_style: path_style,
        })
        .await?;
    }
    if let Sometimes::Present(public_url) = input.s3_public_url {
        let cleaned = public_url.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings { s3_public_url: cleaned }).await?;
    }
    if let Sometimes::Present(max_file) = input.max_upload_file_bytes {
        if max_file < 0 {
            invalid!(max_upload_file_bytes => "Maximum upload file size cannot be negative.");
        }
        update!(settings {
            max_upload_file_bytes: max_file,
        })
        .await?;
    }
    if let Sometimes::Present(default_quota) = input.default_org_storage_quota_bytes {
        if default_quota < 0 {
            invalid!(default_org_storage_quota_bytes => "Default organization storage quota cannot be negative.");
        }
        update!(settings {
            default_org_storage_quota_bytes: default_quota,
        })
        .await?;
    }

    inertia::flash("toast", "System settings updated.")?;
    Ok(Redirect::to("/admin/system-settings"))
}
