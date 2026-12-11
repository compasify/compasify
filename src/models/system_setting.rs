use laravel::model::model;

#[model]
pub struct SystemSetting {
    pub id: u64,
    pub allow_self_service_organizations: bool,
}

impl SystemSetting {
    pub async fn current() -> laravel::Result<Self> {
        Self::find_or_fail(1).await
    }
}
