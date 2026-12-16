use laravel::model::model;

#[model]
pub struct SystemSetting {
    pub id: u64,
    pub allow_self_service_organizations: bool,
    #[default]
    pub storage_driver: String,
    pub s3_endpoint: Option<String>,
    pub s3_bucket: Option<String>,
    #[default]
    pub s3_region: String,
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
}

impl SystemSetting {
    pub async fn current() -> laravel::Result<Self> {
        Self::find_or_fail(1).await
    }
}
