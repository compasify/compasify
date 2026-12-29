use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};

use crate::models::Organization;

/// How long a deleted organization can still be restored.
pub const DELETION_GRACE_DAYS: i64 = 30;

pub async fn disable(organization: &mut Organization) -> laravel::Result<()> {
    if organization.disabled_at.is_none() {
        update!(organization {
            disabled_at: Some(laravel::now().timestamp()),
        })
        .await?;
    }
    Ok(())
}

/// Opens a disabled organization again and cancels its deletion.
pub async fn restore(organization: &mut Organization) -> laravel::Result<()> {
    update!(organization {
        disabled_at: None,
        deletion_due_at: None,
    })
    .await
}

/// Disables the organization now and leaves the permanent removal to the daily purge.
pub async fn schedule_deletion(organization: &mut Organization) -> laravel::Result<Timestamp> {
    if let Some(due) = organization.deletion_due_at {
        return Ok(due);
    }
    let now = laravel::now();
    let due = now.clone().plus(DELETION_GRACE_DAYS.days()).timestamp();
    let disabled_at = organization.disabled_at.unwrap_or_else(|| now.timestamp());
    update!(organization {
        disabled_at: Some(disabled_at),
        deletion_due_at: Some(due),
    })
    .await?;
    Ok(due)
}

/// Apps may keep records in database schemas of their own, which only the app's removal cleans up.
pub async fn holds_app_data(organization_id: u64) -> laravel::Result<bool> {
    let org = organization_id as i64;
    Ok(db::query!(
        "SELECT EXISTS (SELECT 1 FROM app_regions WHERE org = {org} AND state <> 'purged' AND records > 0)
             OR EXISTS (SELECT 1 FROM app_dev_schemas WHERE org = {org})"
    )
    .scalar::<bool>()
    .await?
    .unwrap_or(false))
}
