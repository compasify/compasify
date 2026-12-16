pub use compasify_core::services::org_context::{
    ensure_user_has_organization, find_user_active_organization,
};

pub async fn ensure_organization_metadata_defaults(organization_id: u64) -> laravel::Result<()> {
    compasify_work_core::host::current()
        .ensure_organization_metadata_defaults(organization_id)
        .await
}
