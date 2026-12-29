use laravel::db::Json;
use laravel::model::model;

#[model]
pub struct SystemSetting {
    pub id: u64,
    pub allow_self_service_organizations: bool,
    /// Empty means the environment decides.
    pub storage_driver: Option<String>,
    pub s3_endpoint: Option<String>,
    pub s3_bucket: Option<String>,
    pub s3_region: Option<String>,
    pub s3_access_key_id: Option<String>,
    #[serde(skip)]
    pub s3_secret_access_key_encrypted: Option<String>,
    #[default]
    pub s3_use_path_style: bool,
    pub s3_public_url: Option<String>,
    #[default]
    pub max_upload_file_bytes: i64,
    #[default]
    pub default_org_storage_quota_bytes: i64,
    #[default]
    pub oidc_login_display_mode: String,
    #[default]
    pub show_public_home_page: bool,

    // Branding & Appearance
    pub app_name: Option<String>,
    pub app_tagline: Option<String>,
    pub logo_light_path: Option<String>,
    pub logo_dark_path: Option<String>,
    pub logo_mark_path: Option<String>,
    pub favicon_path: Option<String>,
    pub brand_accent_color: Option<String>,
    pub login_welcome_message: Option<String>,
    #[default]
    pub show_powered_by: bool,

    // Defaults & Localization
    #[default]
    pub default_locale: String,
    #[default]
    pub default_theme: String,
    #[default]
    pub default_ui_density: String,
    #[default]
    pub default_timezone: String,
    #[default]
    pub default_week_start: String,

    // Announcement Banner & Links
    #[default]
    pub announcement_enabled: bool,
    #[default]
    pub announcement_level: String,
    pub announcement_message: Option<String>,
    pub announcement_link_url: Option<String>,
    pub announcement_link_label: Option<String>,
    #[default]
    pub announcement_dismissible: bool,
    pub guides_url: Option<String>,
    pub support_url: Option<String>,
    pub support_email: Option<String>,
    pub terms_url: Option<String>,
    pub privacy_url: Option<String>,

    // Access, Registration & Maintenance
    #[default]
    pub allow_public_registration: bool,
    #[default]
    pub allowed_signup_domains: Json<Vec<String>>,
    #[default]
    pub allow_password_login: bool,
    #[default]
    pub maintenance_mode: bool,
    pub maintenance_message: Option<String>,

    // Outbound Mail
    #[default]
    pub mail_driver: String,
    pub mail_from_address: Option<String>,
    pub mail_from_name: Option<String>,
    #[serde(skip)]
    pub mail_resend_api_key_encrypted: Option<String>,
    pub mail_smtp_host: Option<String>,
    #[default]
    pub mail_smtp_port: i32,
    pub mail_smtp_username: Option<String>,
    #[serde(skip)]
    pub mail_smtp_password_encrypted: Option<String>,
    #[default]
    pub mail_smtp_encryption: String,
    pub mail_smtp_custom_ca_pem: Option<String>,
}

impl SystemSetting {
    pub async fn current() -> laravel::Result<Self> {
        Self::find_or_fail(1).await
    }

    pub fn effective_app_name(&self) -> String {
        self.app_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                let config = laravel::config();
                let fallback = config.app.name.trim();
                if fallback.is_empty() {
                    "Compasify".to_owned()
                } else {
                    fallback.to_owned()
                }
            })
    }

    pub fn effective_guides_url(&self) -> String {
        self.guides_url
            .as_deref()
            .map(str::trim)
            .map(|s| s.trim_end_matches('/'))
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                std::env::var("GUIDES_URL")
                    .ok()
                    .map(|value| value.trim().trim_end_matches('/').to_owned())
                    .filter(|value| !value.is_empty())
            })
            .unwrap_or_else(|| "https://docs.compasify.com".to_owned())
    }

    pub fn branding_asset_url(slot: &str, path: Option<&str>) -> Option<String> {
        let cleaned = path.map(str::trim).filter(|s| !s.is_empty())?;
        let version = cleaned.rsplit('/').next().unwrap_or(cleaned);
        Some(format!("/system/branding/{slot}?v={version}"))
    }

    pub fn logo_light_url(&self) -> Option<String> {
        Self::branding_asset_url("logo-light", self.logo_light_path.as_deref())
    }

    pub fn logo_dark_url(&self) -> Option<String> {
        Self::branding_asset_url("logo-dark", self.logo_dark_path.as_deref())
    }

    pub fn logo_mark_url(&self) -> Option<String> {
        Self::branding_asset_url("logo-mark", self.logo_mark_path.as_deref())
    }

    pub fn favicon_url(&self) -> Option<String> {
        Self::branding_asset_url("favicon", self.favicon_path.as_deref())
    }

    pub fn normalized_default_locale(&self) -> &'static str {
        match self.default_locale.trim() {
            "vi" => "vi",
            _ => "en",
        }
    }

    pub fn normalized_default_theme(&self) -> &'static str {
        match self.default_theme.trim() {
            "light" => "light",
            "dark" => "dark",
            _ => "system",
        }
    }

    pub fn normalized_default_ui_density(&self) -> &'static str {
        match self.default_ui_density.trim() {
            "compact" => "compact",
            _ => "comfortable",
        }
    }

    pub fn normalized_default_timezone(&self) -> &str {
        let tz = self.default_timezone.trim();
        if tz.is_empty() { "UTC" } else { tz }
    }

    pub fn normalized_default_week_start(&self) -> &'static str {
        match self.default_week_start.trim() {
            "sunday" => "sunday",
            _ => "monday",
        }
    }

    pub fn is_signup_email_allowed(&self, email: &str) -> bool {
        if self.allowed_signup_domains.is_empty() {
            return true;
        }
        let Some((_, domain)) = email.trim().rsplit_once('@') else {
            return false;
        };
        let normalized = domain.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            return false;
        }
        self.allowed_signup_domains.iter().any(|allowed| {
            let clean = allowed.trim().trim_start_matches('@').to_ascii_lowercase();
            !clean.is_empty() && clean == normalized
        })
    }
}
