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
use crate::services::file_storage::{self, StorageDriver, StorageEnvironment};
use crate::services::system_mail::{self, MailDriver};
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
    pub storage_driver: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub s3_endpoint: Sometimes<Option<String>>,
    #[validate(max_length(255))]
    pub s3_bucket: Sometimes<Option<String>>,
    #[validate(max_length(64))]
    pub s3_region: Sometimes<Option<String>>,
    #[validate(max_length(255))]
    pub s3_access_key_id: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub s3_secret_access_key: Sometimes<Option<String>>,
    pub s3_use_path_style: Sometimes<bool>,
    #[validate(max_length(500))]
    pub s3_public_url: Sometimes<Option<String>>,
    pub max_upload_file_bytes: Sometimes<i64>,
    pub default_org_storage_quota_bytes: Sometimes<i64>,

    // Branding & Appearance
    #[validate(max_length(100))]
    pub app_name: Sometimes<Option<String>>,
    #[validate(max_length(240))]
    pub app_tagline: Sometimes<Option<String>>,
    #[validate(max_length(16))]
    pub brand_accent_color: Sometimes<Option<String>>,
    #[validate(max_length(1000))]
    pub login_welcome_message: Sometimes<Option<String>>,
    pub show_powered_by: Sometimes<bool>,

    // Defaults & Localization
    #[validate(max_length(10))]
    pub default_locale: Sometimes<String>,
    #[validate(max_length(16))]
    pub default_theme: Sometimes<String>,
    #[validate(max_length(16))]
    pub default_ui_density: Sometimes<String>,
    #[validate(max_length(64))]
    pub default_timezone: Sometimes<String>,
    #[validate(max_length(16))]
    pub default_week_start: Sometimes<String>,

    // Announcement Banner & Links
    pub announcement_enabled: Sometimes<bool>,
    #[validate(max_length(16))]
    pub announcement_level: Sometimes<String>,
    #[validate(max_length(1000))]
    pub announcement_message: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub announcement_link_url: Sometimes<Option<String>>,
    #[validate(max_length(120))]
    pub announcement_link_label: Sometimes<Option<String>>,
    pub announcement_dismissible: Sometimes<bool>,
    #[validate(max_length(500))]
    pub guides_url: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub support_url: Sometimes<Option<String>>,
    #[validate(max_length(255))]
    pub support_email: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub terms_url: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub privacy_url: Sometimes<Option<String>>,

    // Access, Registration & Maintenance
    pub allow_public_registration: Sometimes<bool>,
    pub allowed_signup_domains: Sometimes<Vec<String>>,
    pub allow_password_login: Sometimes<bool>,
    pub maintenance_mode: Sometimes<bool>,
    #[validate(max_length(1000))]
    pub maintenance_message: Sometimes<Option<String>>,

    // Outbound Mail
    #[validate(max_length(32))]
    pub mail_driver: Sometimes<String>,
    #[validate(max_length(255))]
    pub mail_from_address: Sometimes<Option<String>>,
    #[validate(max_length(120))]
    pub mail_from_name: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub mail_resend_api_key: Sometimes<Option<String>>,
    pub clear_mail_resend_api_key: Sometimes<bool>,
    #[validate(max_length(255))]
    pub mail_smtp_host: Sometimes<Option<String>>,
    pub mail_smtp_port: Sometimes<i32>,
    #[validate(max_length(255))]
    pub mail_smtp_username: Sometimes<Option<String>>,
    #[validate(max_length(500))]
    pub mail_smtp_password: Sometimes<Option<String>>,
    pub clear_mail_smtp_password: Sometimes<bool>,
    #[validate(max_length(16))]
    pub mail_smtp_encryption: Sometimes<String>,
    #[validate(max_length(65535))]
    pub mail_smtp_custom_ca_pem: Sometimes<Option<String>>,
}

impl UpdateSystemSettingsInput {
    fn has_non_development_fields(&self) -> bool {
        matches!(&self.allow_self_service_organizations, Sometimes::Present(_))
            || matches!(&self.show_public_home_page, Sometimes::Present(_))
            || matches!(&self.oidc_login_display_mode, Sometimes::Present(_))
            || matches!(&self.storage_driver, Sometimes::Present(_))
            || matches!(&self.s3_endpoint, Sometimes::Present(_))
            || matches!(&self.s3_bucket, Sometimes::Present(_))
            || matches!(&self.s3_region, Sometimes::Present(_))
            || matches!(&self.s3_access_key_id, Sometimes::Present(_))
            || matches!(&self.s3_secret_access_key, Sometimes::Present(_))
            || matches!(&self.s3_use_path_style, Sometimes::Present(_))
            || matches!(&self.s3_public_url, Sometimes::Present(_))
            || matches!(&self.max_upload_file_bytes, Sometimes::Present(_))
            || matches!(&self.default_org_storage_quota_bytes, Sometimes::Present(_))
            || matches!(&self.app_name, Sometimes::Present(_))
            || matches!(&self.app_tagline, Sometimes::Present(_))
            || matches!(&self.brand_accent_color, Sometimes::Present(_))
            || matches!(&self.login_welcome_message, Sometimes::Present(_))
            || matches!(&self.show_powered_by, Sometimes::Present(_))
            || matches!(&self.default_locale, Sometimes::Present(_))
            || matches!(&self.default_theme, Sometimes::Present(_))
            || matches!(&self.default_ui_density, Sometimes::Present(_))
            || matches!(&self.default_timezone, Sometimes::Present(_))
            || matches!(&self.default_week_start, Sometimes::Present(_))
            || matches!(&self.announcement_enabled, Sometimes::Present(_))
            || matches!(&self.announcement_level, Sometimes::Present(_))
            || matches!(&self.announcement_message, Sometimes::Present(_))
            || matches!(&self.announcement_link_url, Sometimes::Present(_))
            || matches!(&self.announcement_link_label, Sometimes::Present(_))
            || matches!(&self.announcement_dismissible, Sometimes::Present(_))
            || matches!(&self.guides_url, Sometimes::Present(_))
            || matches!(&self.support_url, Sometimes::Present(_))
            || matches!(&self.support_email, Sometimes::Present(_))
            || matches!(&self.terms_url, Sometimes::Present(_))
            || matches!(&self.privacy_url, Sometimes::Present(_))
            || matches!(&self.allow_public_registration, Sometimes::Present(_))
            || matches!(&self.allowed_signup_domains, Sometimes::Present(_))
            || matches!(&self.allow_password_login, Sometimes::Present(_))
            || matches!(&self.maintenance_mode, Sometimes::Present(_))
            || matches!(&self.maintenance_message, Sometimes::Present(_))
            || matches!(&self.mail_driver, Sometimes::Present(_))
            || matches!(&self.mail_from_address, Sometimes::Present(_))
            || matches!(&self.mail_from_name, Sometimes::Present(_))
            || matches!(&self.mail_resend_api_key, Sometimes::Present(_))
            || matches!(&self.clear_mail_resend_api_key, Sometimes::Present(_))
            || matches!(&self.mail_smtp_host, Sometimes::Present(_))
            || matches!(&self.mail_smtp_port, Sometimes::Present(_))
            || matches!(&self.mail_smtp_username, Sometimes::Present(_))
            || matches!(&self.mail_smtp_password, Sometimes::Present(_))
            || matches!(&self.clear_mail_smtp_password, Sometimes::Present(_))
            || matches!(&self.mail_smtp_encryption, Sometimes::Present(_))
            || matches!(&self.mail_smtp_custom_ca_pem, Sometimes::Present(_))
    }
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

fn is_valid_hex_color(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_http_or_relative_url(raw: &str, allow_mailto: bool, allow_relative: bool) -> bool {
    if allow_relative && raw.starts_with('/') && !raw.starts_with("//") {
        return true;
    }
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    matches!(parsed.scheme(), "http" | "https") || (allow_mailto && parsed.scheme() == "mailto")
}

fn is_valid_email_like(raw: &str) -> bool {
    let Some((local, domain)) = raw.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && domain.contains('.') && !raw.chars().any(char::is_whitespace)
}

/// Checks the settings as they will be after the update, before any of them is saved.
fn reject_unencrypted_smtp_sign_in(input: &UpdateSystemSettingsInput, settings: &SystemSetting) -> laravel::Result<()> {
    let encryption = match &input.mail_smtp_encryption {
        Sometimes::Present(value) => value.as_str(),
        _ => settings.mail_smtp_encryption.as_str(),
    };
    let username = match &input.mail_smtp_username {
        Sometimes::Present(value) => value.as_deref(),
        _ => settings.mail_smtp_username.as_deref(),
    };
    let changed = matches!(&input.mail_smtp_encryption, Sometimes::Present(_))
        || matches!(&input.mail_smtp_username, Sometimes::Present(_));

    if changed && encryption.trim().eq_ignore_ascii_case("none") && username.is_some_and(|name| !name.trim().is_empty())
    {
        invalid!(mail_smtp_encryption => "SMTP sign-in needs an encrypted connection. Choose STARTTLS or TLS, or remove the username.");
    }
    Ok(())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    oauth_cfg: Section<OAuthConfig>,
    policy_cfg: Section<SocialPolicyConfig>,
) -> laravel::Result<Page> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let settings = SystemSetting::current().await?;
    let storage_env = StorageEnvironment::load();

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
    let env_mail_driver = std::env::var("MAIL_MAILER")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "log".to_owned());
    let env_from_address = std::env::var("MAIL_FROM_ADDRESS")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "hello@example.com".to_owned());

    Ok(inertia::render(
        "Admin/SystemSettings",
        props! {
            "allowDevelopmentPackages" => dev,
            "developmentAvailable" => development::available(),
            "allowSelfServiceOrganizations" => settings.allow_self_service_organizations,
            "showPublicHomePage" => settings.show_public_home_page,
            "oidcLoginDisplayMode" => settings.oidc_login_display_mode.clone(),
            "socialProviders" => social_providers,
            "aiConfig" => ai_config,
            "brandingSettings" => json!({
                "app_name": settings.app_name,
                "effective_app_name": settings.effective_app_name(),
                "app_tagline": settings.app_tagline,
                "logo_light_url": settings.logo_light_url(),
                "logo_dark_url": settings.logo_dark_url(),
                "logo_mark_url": settings.logo_mark_url(),
                "favicon_url": settings.favicon_url(),
                "brand_accent_color": settings.brand_accent_color,
                "login_welcome_message": settings.login_welcome_message,
                "show_powered_by": settings.show_powered_by,
            }),
            "defaultsSettings" => json!({
                "default_locale": settings.normalized_default_locale(),
                "default_theme": settings.normalized_default_theme(),
                "default_ui_density": settings.normalized_default_ui_density(),
                "default_timezone": settings.normalized_default_timezone(),
                "default_week_start": settings.normalized_default_week_start(),
            }),
            "announcementSettings" => json!({
                "announcement_enabled": settings.announcement_enabled,
                "announcement_level": settings.announcement_level,
                "announcement_message": settings.announcement_message,
                "announcement_link_url": settings.announcement_link_url,
                "announcement_link_label": settings.announcement_link_label,
                "announcement_dismissible": settings.announcement_dismissible,
                "guides_url": settings.guides_url,
                "effective_guides_url": settings.effective_guides_url(),
                "support_url": settings.support_url,
                "support_email": settings.support_email,
                "terms_url": settings.terms_url,
                "privacy_url": settings.privacy_url,
            }),
            "accessSettings" => json!({
                "allow_public_registration": settings.allow_public_registration,
                "allowed_signup_domains": &*settings.allowed_signup_domains,
                "allow_password_login": settings.allow_password_login,
                "maintenance_mode": settings.maintenance_mode,
                "maintenance_message": settings.maintenance_message,
            }),
            "mailSettings" => json!({
                "mail_driver": settings.mail_driver,
                "mail_from_address": settings.mail_from_address,
                "mail_from_name": settings.mail_from_name,
                "has_resend_api_key": settings.mail_resend_api_key_encrypted.is_some(),
                "mail_smtp_host": settings.mail_smtp_host,
                "mail_smtp_port": settings.mail_smtp_port,
                "mail_smtp_username": settings.mail_smtp_username,
                "has_smtp_password": settings.mail_smtp_password_encrypted.is_some(),
                "mail_smtp_encryption": settings.mail_smtp_encryption,
                "mail_smtp_custom_ca_pem": settings.mail_smtp_custom_ca_pem,
                "env_mail_driver": env_mail_driver,
                "env_from_address": env_from_address,
            }),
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
                "env": {
                    "storage_driver": storage_env.driver,
                    "s3_endpoint": storage_env.s3_endpoint,
                    "s3_bucket": storage_env.s3_bucket,
                    "s3_region": storage_env.s3_region,
                    "has_s3_access_key": storage_env.s3_access_key_id.is_some(),
                    "has_s3_secret": storage_env.s3_secret_access_key.is_some(),
                    "s3_use_path_style": storage_env.s3_use_path_style,
                    "s3_public_url": storage_env.s3_public_url,
                },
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
        // This is a separate consent action. A subsequent validation failure
        // must never leave unsigned package intake enabled.
        laravel::abort_unless(!input.has_non_development_fields(), 422)?;
        development::configure(&user, allow).await?;
        return Ok(Redirect::to("/admin/system-settings"));
    }

    reject_unencrypted_smtp_sign_in(&input, &settings)?;
    if let Sometimes::Present(Some(pem)) = &input.mail_smtp_custom_ca_pem
        && system_mail::smtp_root_store(Some(pem)).is_err()
    {
        invalid!(mail_smtp_custom_ca_pem => "Enter a valid CA certificate in PEM format.");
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

    // Branding & Appearance
    if let Sometimes::Present(name) = input.app_name {
        let cleaned = name.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings { app_name: cleaned }).await?;
    }
    if let Sometimes::Present(tagline) = input.app_tagline {
        let cleaned = tagline.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings { app_tagline: cleaned }).await?;
    }
    if let Sometimes::Present(color_opt) = input.brand_accent_color {
        let cleaned = color_opt.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(hex) = cleaned
            && !is_valid_hex_color(hex)
        {
            invalid!(brand_accent_color => "Brand accent color must be a valid 6-digit hex color like #0C66E4.");
        }
        update!(settings {
            brand_accent_color: cleaned,
        })
        .await?;
    }
    if let Sometimes::Present(welcome_msg) = input.login_welcome_message {
        let cleaned = welcome_msg.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            login_welcome_message: cleaned,
        })
        .await?;
    }
    if let Sometimes::Present(show_powered) = input.show_powered_by {
        update!(settings {
            show_powered_by: show_powered,
        })
        .await?;
    }

    // Defaults & Localization
    if let Sometimes::Present(locale_raw) = input.default_locale {
        let locale = match locale_raw.trim() {
            "en" => "en",
            "vi" => "vi",
            _ => invalid!(default_locale => "Default locale must be 'en' or 'vi'."),
        };
        update!(settings { default_locale: locale }).await?;
    }
    if let Sometimes::Present(theme_raw) = input.default_theme {
        let theme = match theme_raw.trim() {
            "system" => "system",
            "light" => "light",
            "dark" => "dark",
            _ => invalid!(default_theme => "Default theme must be 'system', 'light', or 'dark'."),
        };
        update!(settings { default_theme: theme }).await?;
    }
    if let Sometimes::Present(density_raw) = input.default_ui_density {
        let density = match density_raw.trim() {
            "comfortable" => "comfortable",
            "compact" => "compact",
            _ => invalid!(default_ui_density => "Default density must be 'comfortable' or 'compact'."),
        };
        update!(settings {
            default_ui_density: density,
        })
        .await?;
    }
    if let Sometimes::Present(tz_raw) = input.default_timezone {
        let cleaned = tz_raw.trim();
        let tz = if cleaned.is_empty() { "UTC" } else { cleaned };
        if tz.chars().any(char::is_whitespace) {
            invalid!(default_timezone => "Timezone must be a valid IANA identifier such as UTC or Asia/Ho_Chi_Minh.");
        }
        update!(settings { default_timezone: tz }).await?;
    }
    if let Sometimes::Present(week_raw) = input.default_week_start {
        let week = match week_raw.trim() {
            "monday" => "monday",
            "sunday" => "sunday",
            _ => invalid!(default_week_start => "Week start must be 'monday' or 'sunday'."),
        };
        update!(settings {
            default_week_start: week,
        })
        .await?;
    }

    // Announcement Banner & Links
    if let Sometimes::Present(enabled) = input.announcement_enabled {
        update!(settings {
            announcement_enabled: enabled,
        })
        .await?;
    }
    if let Sometimes::Present(level_raw) = input.announcement_level {
        let level = match level_raw.trim() {
            "info" => "info",
            "warning" => "warning",
            "danger" => "danger",
            _ => invalid!(announcement_level => "Announcement level must be 'info', 'warning', or 'danger'."),
        };
        update!(settings {
            announcement_level: level,
        })
        .await?;
    }
    if let Sometimes::Present(msg) = input.announcement_message {
        let cleaned = msg.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            announcement_message: cleaned,
        })
        .await?;
    }
    if let Sometimes::Present(link_opt) = input.announcement_link_url {
        let cleaned = link_opt.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(u) = cleaned
            && !is_valid_http_or_relative_url(u, false, true)
        {
            invalid!(announcement_link_url => "Announcement link must be a relative path or http/https URL.");
        }
        update!(settings {
            announcement_link_url: cleaned,
        })
        .await?;
    }
    if let Sometimes::Present(label) = input.announcement_link_label {
        let cleaned = label.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            announcement_link_label: cleaned,
        })
        .await?;
    }
    if let Sometimes::Present(dismissible) = input.announcement_dismissible {
        update!(settings {
            announcement_dismissible: dismissible,
        })
        .await?;
    }
    if let Sometimes::Present(guides_opt) = input.guides_url {
        let cleaned = guides_opt
            .as_deref()
            .map(|s| s.trim().trim_end_matches('/'))
            .filter(|s| !s.is_empty());
        if let Some(u) = cleaned
            && !is_valid_http_or_relative_url(u, false, false)
        {
            invalid!(guides_url => "Guides URL must be a valid http/https URL.");
        }
        update!(settings { guides_url: cleaned }).await?;
    }
    if let Sometimes::Present(support_opt) = input.support_url {
        let cleaned = support_opt.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(u) = cleaned
            && !is_valid_http_or_relative_url(u, true, true)
        {
            invalid!(support_url => "Support URL must be a valid http/https, mailto, or relative URL.");
        }
        update!(settings { support_url: cleaned }).await?;
    }
    if let Sometimes::Present(email_opt) = input.support_email {
        let cleaned = email_opt.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(email) = cleaned
            && !is_valid_email_like(email)
        {
            invalid!(support_email => "Support email must be a valid email address.");
        }
        update!(settings { support_email: cleaned }).await?;
    }
    if let Sometimes::Present(terms_opt) = input.terms_url {
        let cleaned = terms_opt.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(u) = cleaned
            && !is_valid_http_or_relative_url(u, false, true)
        {
            invalid!(terms_url => "Terms URL must be a valid http/https or relative URL.");
        }
        update!(settings { terms_url: cleaned }).await?;
    }
    if let Sometimes::Present(privacy_opt) = input.privacy_url {
        let cleaned = privacy_opt.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(u) = cleaned
            && !is_valid_http_or_relative_url(u, false, true)
        {
            invalid!(privacy_url => "Privacy policy URL must be a valid http/https or relative URL.");
        }
        update!(settings { privacy_url: cleaned }).await?;
    }

    // Access, Registration & Maintenance
    if let Sometimes::Present(allow_reg) = input.allow_public_registration {
        update!(settings {
            allow_public_registration: allow_reg,
        })
        .await?;
    }
    if let Sometimes::Present(domains) = input.allowed_signup_domains {
        let cleaned: Vec<String> = oauth::normalize_string_list(&domains)
            .into_iter()
            .map(|d| d.trim().trim_start_matches('@').to_ascii_lowercase())
            .filter(|d| !d.is_empty())
            .collect();
        update!(settings {
            allowed_signup_domains: DbJson(cleaned),
        })
        .await?;
    }
    if let Sometimes::Present(allow_pw) = input.allow_password_login {
        update!(settings {
            allow_password_login: allow_pw,
        })
        .await?;
    }
    if let Sometimes::Present(maint) = input.maintenance_mode {
        update!(settings {
            maintenance_mode: maint,
        })
        .await?;
    }
    if let Sometimes::Present(maint_msg) = input.maintenance_message {
        let cleaned = maint_msg.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            maintenance_message: cleaned,
        })
        .await?;
    }

    // Outbound Mail
    if let Sometimes::Present(driver_raw) = input.mail_driver {
        let normalized = MailDriver::parse(&driver_raw).as_str();
        update!(settings {
            mail_driver: normalized,
        })
        .await?;
    }
    if let Sometimes::Present(from_addr) = input.mail_from_address {
        let cleaned = from_addr.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if let Some(email) = cleaned
            && !is_valid_email_like(email)
        {
            invalid!(mail_from_address => "From email address must be a valid email address.");
        }
        update!(settings {
            mail_from_address: cleaned,
        })
        .await?;
    }
    if let Sometimes::Present(from_name) = input.mail_from_name {
        let cleaned = from_name.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            mail_from_name: cleaned,
        })
        .await?;
    }
    if matches!(input.clear_mail_resend_api_key, Sometimes::Present(true)) {
        update!(settings {
            mail_resend_api_key_encrypted: None::<String>,
        })
        .await?;
    } else if let Sometimes::Present(key_opt) = input.mail_resend_api_key
        && let Some(plain) = key_opt.as_deref().map(str::trim).filter(|s| !s.is_empty())
    {
        let encrypted = system_mail::encrypt_resend_api_key(plain)?;
        update!(settings {
            mail_resend_api_key_encrypted: Some(encrypted),
        })
        .await?;
    }
    if let Sometimes::Present(host_opt) = input.mail_smtp_host {
        let cleaned = host_opt.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            mail_smtp_host: cleaned,
        })
        .await?;
    }
    if let Sometimes::Present(port) = input.mail_smtp_port {
        if !(1..=65535).contains(&port) {
            invalid!(mail_smtp_port => "SMTP port must be between 1 and 65535.");
        }
        update!(settings { mail_smtp_port: port }).await?;
    }
    if let Sometimes::Present(username_opt) = input.mail_smtp_username {
        let cleaned = username_opt.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            mail_smtp_username: cleaned,
        })
        .await?;
    }
    if matches!(input.clear_mail_smtp_password, Sometimes::Present(true)) {
        update!(settings {
            mail_smtp_password_encrypted: None::<String>,
        })
        .await?;
    } else if let Sometimes::Present(pass_opt) = input.mail_smtp_password
        && let Some(plain) = pass_opt.as_deref().map(str::trim).filter(|s| !s.is_empty())
    {
        let encrypted = system_mail::encrypt_smtp_password(plain)?;
        update!(settings {
            mail_smtp_password_encrypted: Some(encrypted),
        })
        .await?;
    }
    if let Sometimes::Present(enc_raw) = input.mail_smtp_encryption {
        let enc = match enc_raw.trim().to_ascii_lowercase().as_str() {
            "starttls" => "starttls",
            "tls" => "tls",
            "none" => "none",
            _ => invalid!(mail_smtp_encryption => "SMTP encryption must be 'starttls', 'tls', or 'none'."),
        };
        update!(settings {
            mail_smtp_encryption: enc,
        })
        .await?;
    }
    if let Sometimes::Present(pem) = input.mail_smtp_custom_ca_pem {
        let cleaned = pem.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings {
            mail_smtp_custom_ca_pem: cleaned,
        })
        .await?;
    }

    // Storage
    if let Sometimes::Present(driver) = input.storage_driver {
        let normalized = driver
            .as_deref()
            .filter(|d| !d.trim().is_empty())
            .map(|d| StorageDriver::parse(d).as_str());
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
        let cleaned = region.as_deref().map(str::trim).filter(|s| !s.is_empty());
        update!(settings { s3_region: cleaned }).await?;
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
    } else if let Sometimes::Present(secret_opt) = input.client_secret
        && let Some(plain) = secret_opt.as_deref().map(str::trim).filter(|s| !s.is_empty())
    {
        let encrypted = oauth::encrypt_provider_secret(&normalized_provider, plain)?;
        update!(record {
            client_secret_encrypted: Some(encrypted),
        })
        .await?;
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
