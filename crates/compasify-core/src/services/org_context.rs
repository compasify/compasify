use laravel::model::update;

use crate::models::{Organization, OrganizationMember, User};

pub async fn find_user_active_organization(user: &User) -> laravel::Result<Option<Organization>> {
    if let Some(active_id) = user.active_organization_id
        && let Some(org) = Organization::find(active_id).await?
    {
        let is_member = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id))
            .exists()
            .await?;
        if is_member {
            return Ok(Some(org));
        }
    }

    if let Some(membership) = OrganizationMember::first_where(OrganizationMember::user_id.eq(user.id)).await?
        && let Some(org) = Organization::find(membership.organization_id).await?
    {
        return Ok(Some(org));
    }

    Ok(None)
}

pub async fn ensure_user_has_organization(user: &mut User) -> laravel::Result<Organization> {
    sync_active_organization(user).await?.ok_or_else(|| laravel::abort(403))
}

pub async fn sync_active_organization(user: &mut User) -> laravel::Result<Option<Organization>> {
    if let Some(org) = find_user_active_organization(user).await? {
        if user.active_organization_id != Some(org.id) {
            update!(user {
                active_organization_id: Some(org.id),
            })
            .await?;
        }
        return Ok(Some(org));
    }

    Ok(None)
}
