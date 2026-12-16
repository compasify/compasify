use laravel::config::Section;
use laravel::db::Json as DbJson;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;
use serde_json::json;

use crate::actions::apps::development;
use crate::config::services::{OAuthConfig, SocialPolicyConfig};
use crate::models::{AiConfigScope, SocialAuthProvider, SystemSetting, User};
use crate::services::file_storage::{self, StorageDriver};
use crate::services::{oauth, page_ai};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSystemSettingsInput {
    pub allow_development_packages: Sometimes<bool>,
    pub allow_self_service_organizations: Sometimes<bool>,
    pub show_public_home_page: Sometimes<bool>,
    #[validate(max_length(32))]
    pub oidc_login_display_mode: Sometimes<String>,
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

#[derive(Debug, Serialize)]
pub struct SystemSocialProviderDto {
    pub provider: String,
    pub enabled: bool,
    pub client_id: Option<String>,
    pub has_client_secret: bool,
    pub redirect_uri: Option<String>,
    pub default_callback_url: String,
    pub tenant: Option<String>,
    pub allowed_domains: Vec<String>,
    pub allowed_tenants: Vec<String>,
    pub trusted_tenants: Vec<String>,
    pub enterprise_url: Option<String>,
    pub effective_mode: String,
    pub credential_source: String,
    pub env_configured: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSocialProviderInput {
    pub enabled: Sometimes<bool>,
    #[validate(max_length(255))]
    pub client_id: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub client_secret: Sometimes<Option<String>>,
    pub clear_client_secret: Sometimes<bool>,
    #[validate(max_length(500))]
    pub redirect_uri: Sometimes<Option<String>>,
    #[validate(max_length(128))]
    pub tenant: Sometimes<Option<String>>,
    pub allowed_domains: Sometimes<Vec<String>>,
    pub allowed_tenants: Sometimes<Vec<String>>,
    pub trusted_tenants: Sometimes<Vec<String>>,
    #[validate(max_length(500))]
    pub enterprise_url: Sometimes<Option<String>>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    oauth_cfg: Section<OAuthConfig>,
    policy_cfg: Section<SocialPolicyConfig>,
) -> laravel::Result<Page> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let settings = SystemSetting::current().await?;

    let effective_social = oauth::load_all_effective_providers(&oauth_cfg, &policy_cfg).await?;
    let social_providers: Vec<SystemSocialProviderDto> = effective_social
        .into_iter()
        .map(|p| SystemSocialProviderDto {
            provider: p.slug.to_owned(),
            enabled: p.enabled,
            client_id: p.client_id,
            has_client_secret: p.has_client_secret,
            redirect_uri: p.configured_redirect_uri,
            default_callback_url: p.default_callback_url,
            tenant: (p.slug == "microsoft").then_some(p.microsoft_tenant),
            allowed_domains: p.allowed_domains,
            allowed_tenants: p.allowed_tenants,
            trusted_tenants: p.trusted_tenants,
            enterprise_url: (p.slug == "github").then_some(p.github_url),
            effective_mode: p.runtime_mode.as_str().to_owned(),
            credential_source: p.credential_source.to_owned(),
            env_configured: p.env_configured,
        })
        .collect();

    let dev = development::configured().await?;
    let ai_config = page_ai::get_config_summary(AiConfigScope::System, None).await?;
    Ok(inertia::render(
        "Admin/SystemSettings",
        props! {
            "allowDevelopmentPackages" => dev,
            "developmentAvailable" => development::available(),
            "allowSelfServiceOrganizations" => settings.allow_self_service_organizations,
            "showPublicHomePage" => settings.show_public_home_page,
            "oidcLoginDisplayMode" => settings.oidc_login_display_mode,
            "socialProviders" => social_providers,
            "aiConfig" => ai_config,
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
                && !matches!(&input.show_public_home_page, Sometimes::Present(_))
                && !matches!(&input.oidc_login_display_mode, Sometimes::Present(_))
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
    if let Sometimes::Present(show) = input.show_public_home_page {
        update!(settings {
            show_public_home_page: show,
        })
        .await?;
    }
    if let Sometimes::Present(mode_raw) = input.oidc_login_display_mode {
        let mode = match mode_raw.trim() {
            "direct_buttons" => "direct_buttons",
            "sso_button" => "sso_button",
            _ => invalid!(oidc_login_display_mode => "Choose either 'sso_button' or 'direct_buttons'."),
        };
        update!(settings {
            oidc_login_display_mode: mode,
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

pub async fn update_social_provider(
    Authenticated(user): Authenticated<User>,
    Params(provider): Params<String>,
    Valid(input): Valid<UpdateSocialProviderInput>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(user.is_super_admin, 403)?;

    let normalized_provider = provider.trim().to_ascii_lowercase();
    laravel::abort_unless(
        matches!(normalized_provider.as_str(), "google" | "microsoft" | "github"),
        404,
    )?;

    if let Sometimes::Present(Some(ref raw_redirect)) = input.redirect_uri {
        let trimmed = raw_redirect.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('/') {
            let parsed = url::Url::parse(trimmed).ok();
            let valid = parsed.is_some_and(|u| matches!(u.scheme(), "http" | "https"));
            if !valid {
                invalid!(redirect_uri => "Redirect URI must be a relative path or an http/https URL.");
            }
        }
    }

    if let Sometimes::Present(Some(ref raw_enterprise)) = input.enterprise_url {
        let trimmed = raw_enterprise.trim();
        if !trimmed.is_empty() {
            let parsed = url::Url::parse(trimmed).ok();
            let valid = parsed.is_some_and(|u| matches!(u.scheme(), "http" | "https"));
            if !valid {
                invalid!(enterprise_url => "GitHub Enterprise URL must be a valid http/https URL.");
            }
        }
    }

    let mut record =
        match SocialAuthProvider::first_where(SocialAuthProvider::provider.eq(&normalized_provider)).await? {
            Some(existing) => existing,
            None => {
                create!(SocialAuthProvider {
                    provider: &normalized_provider,
                    enabled: true,
                    tenant: (normalized_provider == "microsoft").then_some("common"),
                })
                .await?
            }
        };

    if let Sometimes::Present(enabled) = input.enabled {
        update!(record { enabled }).await?;
    }

    if let Sometimes::Present(client_id) = input.client_id {
        let cleaned = client_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(record { client_id: cleaned }).await?;
    }

    if matches!(input.clear_client_secret, Sometimes::Present(true)) {
        update!(record {
            client_secret_encrypted: None::<String>,
        })
        .await?;
    } else if let Sometimes::Present(secret_opt) = input.client_secret {
        if let Some(plain) = secret_opt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let encrypted = oauth::encrypt_provider_secret(&normalized_provider, plain)?;
            update!(record {
                client_secret_encrypted: Some(encrypted),
            })
            .await?;
        }
    }

    if let Sometimes::Present(redirect_uri) = input.redirect_uri {
        let cleaned = redirect_uri.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(record { redirect_uri: cleaned }).await?;
    }

    if normalized_provider == "microsoft"
        && let Sometimes::Present(tenant) = input.tenant
    {
        let cleaned = tenant
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("common");
        if cleaned.contains(['/', '\\', '?', '#']) || cleaned.chars().any(char::is_whitespace) {
            invalid!(tenant => "Microsoft tenant must be `common`, `organizations`, `consumers`, or a valid tenant ID.");
        }
        update!(record { tenant: Some(cleaned) }).await?;
    }

    if let Sometimes::Present(domains) = input.allowed_domains {
        let cleaned: Vec<String> = oauth::normalize_string_list(&domains)
            .into_iter()
            .map(|d| d.to_ascii_lowercase())
            .collect();
        update!(record {
            allowed_domains: DbJson(cleaned),
        })
        .await?;
    }

    if let Sometimes::Present(tenants) = input.allowed_tenants {
        let cleaned = oauth::normalize_string_list(&tenants);
        update!(record {
            allowed_tenants: DbJson(cleaned),
        })
        .await?;
    }

    if let Sometimes::Present(tenants) = input.trusted_tenants {
        let cleaned = oauth::normalize_string_list(&tenants);
        update!(record {
            trusted_tenants: DbJson(cleaned),
        })
        .await?;
    }

    if normalized_provider == "github"
        && let Sometimes::Present(enterprise_url) = input.enterprise_url
    {
        let cleaned = enterprise_url
            .as_deref()
            .map(|s| s.trim().trim_end_matches('/'))
            .filter(|s| !s.is_empty());
        update!(record {
            enterprise_url: cleaned,
        })
        .await?;
    }

    inertia::flash("toast", "Social login provider settings updated.")?;
    Ok(Redirect::to("/admin/system-settings"))
}
