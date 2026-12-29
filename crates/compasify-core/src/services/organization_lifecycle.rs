//! A disabled organization keeps its data, but nobody can enter it. Access checks follow from
//! `organization_members`, which leaves disabled organizations out. Code that serves an
//! organization without asking for a member (public links, webhooks, scheduled work) asks here.

use laravel::db;

/// Organizations nobody can enter now. Use with `is_not_in` to leave them out of a query.
pub async fn disabled_ids() -> laravel::Result<Vec<u64>> {
    let ids = db::query!("SELECT id FROM organizations WHERE disabled_at IS NOT NULL")
        .select_as::<IdRow>()
        .await?;
    Ok(ids.into_iter().map(|row| row.id as u64).collect())
}

pub async fn is_active(organization_id: u64) -> laravel::Result<bool> {
    let id = organization_id as i64;
    Ok(
        db::query!("SELECT EXISTS (SELECT 1 FROM organizations WHERE id = {id} AND disabled_at IS NULL)")
            .scalar::<bool>()
            .await?
            .unwrap_or(false),
    )
}

/// Answers like an unknown address, so outsiders cannot tell that the organization exists.
pub async fn abort_unless_active(organization_id: u64) -> laravel::Result<()> {
    laravel::abort_unless(is_active(organization_id).await?, 404)
}

/// The role someone holds, also while the organization is disabled.
pub async fn stored_role(user_id: u64, organization_id: u64) -> laravel::Result<Option<String>> {
    let (user, organization) = (user_id as i64, organization_id as i64);
    db::query!("SELECT role FROM organization_memberships WHERE user_id = {user} AND organization_id = {organization}")
        .scalar::<String>()
        .await
}

/// How many disabled organizations this person owns, and so may restore.
pub async fn disabled_owned_count(user_id: u64) -> laravel::Result<i64> {
    let user = user_id as i64;
    Ok(db::query!(
        "SELECT count(*) FROM organization_memberships m
         JOIN organizations o ON o.id = m.organization_id
         WHERE m.user_id = {user} AND m.role = 'owner' AND o.disabled_at IS NOT NULL"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0))
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}
