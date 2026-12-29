use std::collections::HashSet;

use compasify_approvals::engine;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::events::PageVerifiedExpired;
use crate::models::{Page, PageAsset, PageSpace, PageVerificationStatus, ProjectPage, SpaceRetentionPolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::{docs, docs_approvals, docs_interfaces, docs_notifications, file_storage};
use crate::support::provenance::{self, ActorType};

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct RetentionRunSummary {
    pub spaces_processed: usize,
    pub purged_trash_pages: usize,
    pub trashed_draft_pages: usize,
    pub archived_stale_pages: usize,
}

#[derive(Clone, Debug, Default)]
pub struct RetentionPolicyInput {
    pub is_enabled: bool,
    pub trash_retention_days: Option<i32>,
    pub draft_retention_days: Option<i32>,
    pub archive_stale_days: Option<i32>,
}

pub async fn verify_page(
    actor: &User,
    page: &mut Page,
    ttl_days: Option<i64>,
    request: Option<&Request>,
) -> laravel::Result<Page> {
    let space = page.resolve_space().await?;
    let default_days = space.as_ref().map_or(90, PageSpace::default_verify_days);
    let days = ttl_days.unwrap_or(default_days);
    if !(1..=365).contains(&days) {
        invalid!(ttl_days => "Verification duration must be between 1 and 365 days.");
    }

    let now_dt = laravel::now();
    let now: Timestamp = now_dt.clone().into();
    let until: Timestamp = now_dt.plus(days.days()).timestamp();

    update!(page {
        verification_status: PageVerificationStatus::Verified,
        verified_at: Some(now),
        verified_by_id: Some(actor.id),
        verified_until: Some(until),
    })
    .await?;

    let diff = json!({
        "ttl_days": days,
        "verified_at": page.verified_at,
        "verified_until": page.verified_until,
    });
    match request {
        Some(req) => {
            AuditLogger::record_from_request(
                req,
                page.organization_id,
                actor.id,
                "docs",
                "page.verified",
                Some("page"),
                Some(page.id),
                format!("Verified page '{}' for {} days", page.title, days),
                diff,
            )
            .await?;
        }
        None => {
            AuditLogger::record(
                page.organization_id,
                Some(actor.id),
                "docs",
                "page.verified",
                Some("page"),
                Some(page.id),
                format!("Verified page '{}' for {} days", page.title, days),
                diff,
                None,
            )
            .await?;
        }
    }

    Ok(page.clone())
}

pub async fn unverify_page(actor: &User, page: &mut Page, request: Option<&Request>) -> laravel::Result<Page> {
    update!(page {
        verification_status: PageVerificationStatus::Unverified,
        verified_at: None::<Timestamp>,
        verified_by_id: None::<u64>,
        verified_until: None::<Timestamp>,
    })
    .await?;

    match request {
        Some(req) => {
            AuditLogger::record_from_request(
                req,
                page.organization_id,
                actor.id,
                "docs",
                "page.unverified",
                Some("page"),
                Some(page.id),
                format!("Cleared verification for page '{}'", page.title),
                json!({}),
            )
            .await?;
        }
        None => {
            AuditLogger::record(
                page.organization_id,
                Some(actor.id),
                "docs",
                "page.unverified",
                Some("page"),
                Some(page.id),
                format!("Cleared verification for page '{}'", page.title),
                json!({}),
                None,
            )
            .await?;
        }
    }

    Ok(page.clone())
}

pub async fn expire_due_verifications() -> laravel::Result<usize> {
    let now: Timestamp = laravel::now().into();
    let rows = db::query!(
        "UPDATE pages
         SET verification_status = 'needs_review',
             updated_at = {now}
         WHERE verification_status = 'verified'
           AND verified_until IS NOT NULL
           AND verified_until <= {now}
           AND deleted_at IS NULL
           AND organization_id NOT IN (SELECT id FROM organizations WHERE disabled_at IS NOT NULL)
         RETURNING id"
    )
    .select_as::<IdRow>()
    .await?;

    if rows.is_empty() {
        return Ok(0);
    }

    let ids: Vec<u64> = rows.into_iter().map(|r| r.id as u64).collect();
    let pages = Page::find_many(ids).await?;
    let count = pages.len();

    for page in pages {
        if let Err(err) = AuditLogger::record(
            page.organization_id,
            None,
            "docs",
            "page.verification_expired",
            Some("page"),
            Some(page.id),
            format!("Verification expired for page '{}'", page.title),
            json!({
                "verified_until": page.verified_until,
                "verification_status": "needs_review",
            }),
            None,
        )
        .await
        {
            tracing::warn!(page_id = page.id, error = %err, "Failed to record verification expiry audit log");
        }

        if let Err(err) = docs_notifications::dispatch_page_verification_expired(&page).await {
            tracing::warn!(page_id = page.id, error = %err, "Failed to notify owner of verification expiry");
        }

        let project_id = if let Ok(Some(pp)) = ProjectPage::first_where(ProjectPage::page_id.eq(page.id)).await {
            Some(pp.project_id)
        } else if let Some(space_id) = page.space_id {
            PageSpace::find(space_id)
                .await
                .ok()
                .flatten()
                .and_then(|s| s.project_id)
        } else {
            None
        };
        if let Err(err) = (PageVerifiedExpired {
            page_id: page.id,
            organization_id: page.organization_id,
            space_id: page.space_id.unwrap_or(0),
            project_id,
            title: page.title.clone(),
            slug: page.slug.clone(),
            actor_id: page.owned_by_id,
            actor_type: ActorType::Human,
            correlation_id: Some(provenance::generate_correlation_id()),
            origin_rule_id: None,
            automation_depth: 0,
        })
        .dispatch()
        .await
        {
            tracing::warn!(page_id = page.id, error = %err, "Failed to dispatch PageVerifiedExpired event");
        }
    }

    Ok(count)
}

pub async fn get_retention_policy(space: &PageSpace) -> laravel::Result<Option<SpaceRetentionPolicy>> {
    SpaceRetentionPolicy::first_where(SpaceRetentionPolicy::space_id.eq(space.id)).await
}

pub fn retention_policy_dto(space: &PageSpace, policy: Option<&SpaceRetentionPolicy>) -> Value {
    match policy {
        Some(p) => json!({
            "id": p.id,
            "space_id": p.space_id,
            "is_enabled": p.is_enabled,
            "trash_retention_days": p.trash_retention_days,
            "draft_retention_days": p.draft_retention_days,
            "archive_stale_days": p.archive_stale_days,
            "updated_at": p.updated_at,
        }),
        None => json!({
            "space_id": space.id,
            "is_enabled": false,
            "trash_retention_days": Value::Null,
            "draft_retention_days": Value::Null,
            "archive_stale_days": Value::Null,
            "updated_at": Value::Null,
        }),
    }
}

fn validate_retention_days(value: Option<i32>, field: &str) -> laravel::Result<Option<i32>> {
    let Some(days) = value else {
        return Ok(None);
    };
    if !(1..=3650).contains(&days) {
        match field {
            "trash" => invalid!(trash_retention_days => "Retention days must be between 1 and 3650."),
            "draft" => invalid!(draft_retention_days => "Retention days must be between 1 and 3650."),
            _ => invalid!(archive_stale_days => "Retention days must be between 1 and 3650."),
        }
    }
    Ok(Some(days))
}

pub async fn upsert_retention_policy(
    actor: &User,
    space: &PageSpace,
    input: RetentionPolicyInput,
    request: Option<&Request>,
) -> laravel::Result<SpaceRetentionPolicy> {
    let trash_retention_days = validate_retention_days(input.trash_retention_days, "trash")?;
    let draft_retention_days = validate_retention_days(input.draft_retention_days, "draft")?;
    let archive_stale_days = validate_retention_days(input.archive_stale_days, "archive")?;

    let policy = match SpaceRetentionPolicy::first_where(SpaceRetentionPolicy::space_id.eq(space.id)).await? {
        Some(mut existing) => {
            update!(existing {
                is_enabled: input.is_enabled,
                trash_retention_days,
                draft_retention_days,
                archive_stale_days,
                updated_by_id: Some(actor.id),
            })
            .await?;
            existing
        }
        None => {
            create!(SpaceRetentionPolicy {
                organization_id: space.organization_id,
                space_id: space.id,
                is_enabled: input.is_enabled,
                trash_retention_days,
                draft_retention_days,
                archive_stale_days,
                updated_by_id: Some(actor.id),
            })
            .await?
        }
    };

    let diff = json!({
        "space_id": space.id,
        "space_key": space.key,
        "is_enabled": policy.is_enabled,
        "trash_retention_days": policy.trash_retention_days,
        "draft_retention_days": policy.draft_retention_days,
        "archive_stale_days": policy.archive_stale_days,
    });
    match request {
        Some(req) => {
            AuditLogger::record_from_request(
                req,
                space.organization_id,
                actor.id,
                "docs",
                "space.retention_updated",
                Some("page_space"),
                Some(space.id),
                format!("Updated retention policy for {} ({})", space.name, space.key),
                diff,
            )
            .await?;
        }
        None => {
            AuditLogger::record(
                space.organization_id,
                Some(actor.id),
                "docs",
                "space.retention_updated",
                Some("page_space"),
                Some(space.id),
                format!("Updated retention policy for {} ({})", space.name, space.key),
                diff,
                None,
            )
            .await?;
        }
    }

    Ok(policy)
}

pub async fn run_retention_policies() -> laravel::Result<RetentionRunSummary> {
    let policies = SpaceRetentionPolicy::query()
        .filter(
            SpaceRetentionPolicy::is_enabled.eq(true)
                & SpaceRetentionPolicy::organization_id
                    .is_not_in(compasify_core::services::organization_lifecycle::disabled_ids().await?),
        )
        .order_by(SpaceRetentionPolicy::id.asc())
        .get()
        .await?;

    let mut summary = RetentionRunSummary::default();
    let now_dt = laravel::now();
    let now: Timestamp = now_dt.clone().into();

    for policy in policies {
        let Some(space) = PageSpace::find(policy.space_id).await? else {
            continue;
        };
        summary.spaces_processed += 1;
        let oid = space.organization_id as i64;
        let sid = space.id as i64;
        let home_id = space.home_page_id.map(|id| id as i64);

        if let Some(trash_days) = policy.trash_retention_days
            && trash_days > 0
        {
            let cutoff: Timestamp = now_dt.clone().minus((trash_days as i64).days()).timestamp();
            let trash_rows = db::query!(
                "SELECT id
                 FROM pages
                 WHERE organization_id = {oid}
                   AND space_id = {sid}
                   AND deleted_at IS NOT NULL
                   AND deleted_at <= {cutoff}
                 ORDER BY id ASC"
            )
            .select_as::<IdRow>()
            .await?;

            let root_ids: Vec<u64> = trash_rows.into_iter().map(|r| r.id as u64).collect();
            if !root_ids.is_empty() {
                let purged = purge_pages_with_assets(&space, &root_ids, "expired_trash").await?;
                summary.purged_trash_pages += purged;
            }
        }

        // Every page starts as a draft and many are never sent for approval, so a page that matches may be
        // finished work. It goes to the trash, where people can still restore it.
        // Imported pages keep the dates of the system they came from, so their age here starts on arrival.
        if let Some(draft_days) = policy.draft_retention_days
            && draft_days > 0
        {
            let cutoff: Timestamp = now_dt.clone().minus((draft_days as i64).days()).timestamp();
            let draft_rows = db::query!(
                "SELECT p.id
                 FROM pages p
                 WHERE p.organization_id = {oid}
                   AND p.space_id = {sid}
                   AND p.deleted_at IS NULL
                   AND p.approval_status = 'draft'
                   AND NOT EXISTS (
                       SELECT 1 FROM approval_requests ar
                       WHERE ar.entity_type = 'page' AND ar.entity_id = p.id AND ar.status = 'approved'
                   )
                   AND p.verified_at IS NULL
                   AND p.verification_status <> 'verified'
                   AND p.updated_at <= {cutoff}
                   AND (p.external_source IS NULL
                        OR COALESCE((SELECT MIN(v.created_at) FROM page_versions v WHERE v.page_id = p.id),
                                    p.updated_at) <= {cutoff})
                   AND ({home_id}::bigint IS NULL OR p.id <> {home_id}::bigint)
                   AND NOT EXISTS (
                       WITH RECURSIVE desc_tree AS (
                           SELECT c.id, c.approval_status, c.verified_at, c.verification_status, c.updated_at,
                                  ARRAY[c.id] AS path, 1 AS depth
                           FROM pages c
                           WHERE c.parent_id = p.id AND c.deleted_at IS NULL
                           UNION ALL
                           SELECT c2.id, c2.approval_status, c2.verified_at, c2.verification_status, c2.updated_at,
                                  dt.path || c2.id, dt.depth + 1
                           FROM pages c2
                           INNER JOIN desc_tree dt ON c2.parent_id = dt.id
                           WHERE c2.deleted_at IS NULL AND dt.depth < 64 AND NOT (c2.id = ANY(dt.path))
                       )
                       SELECT 1 FROM desc_tree dt
                       WHERE dt.approval_status <> 'draft'
                          OR dt.verified_at IS NOT NULL
                          OR dt.verification_status = 'verified'
                          OR dt.updated_at > {cutoff}
                          OR EXISTS (
                              SELECT 1 FROM approval_requests ar
                              WHERE ar.entity_type = 'page' AND ar.entity_id = dt.id AND ar.status = 'approved'
                          )
                          OR EXISTS (
                              SELECT 1 FROM pages imported
                              WHERE imported.id = dt.id AND imported.external_source IS NOT NULL
                                AND (SELECT MIN(v.created_at) FROM page_versions v WHERE v.page_id = dt.id) > {cutoff}
                          )
                          OR ({home_id}::bigint IS NOT NULL AND dt.id = {home_id}::bigint)
                   )
                 ORDER BY p.id ASC"
            )
            .select_as::<IdRow>()
            .await?;

            for row in draft_rows {
                // Trashing a parent takes its subpages along, so a later row may already be there.
                let page = Page::find_or_fail(row.id as u64).await?;
                if page.is_deleted() {
                    continue;
                }
                docs::soft_delete(&page).await?;
                summary.trashed_draft_pages += 1;
                let _ = AuditLogger::record(
                    space.organization_id,
                    None,
                    "docs",
                    "retention.trashed_draft_page",
                    Some("page"),
                    Some(page.id),
                    format!(
                        "Retention moved untouched page '{}' to the trash in {}",
                        page.title, space.key
                    ),
                    json!({
                        "space_id": space.id,
                        "space_key": space.key,
                        "draft_retention_days": draft_days,
                    }),
                    None,
                )
                .await;
            }
        }

        if let Some(archive_days) = policy.archive_stale_days
            && archive_days > 0
        {
            let cutoff: Timestamp = now_dt.clone().minus((archive_days as i64).days()).timestamp();
            let stale_rows = db::query!(
                "SELECT p.id
                 FROM pages p
                 WHERE p.organization_id = {oid}
                   AND p.space_id = {sid}
                   AND p.deleted_at IS NULL
                   AND p.archived_at IS NULL
                   AND p.verification_status <> 'verified'
                   AND p.updated_at <= {cutoff}
                   AND (p.external_source IS NULL
                        OR COALESCE((SELECT MIN(v.created_at) FROM page_versions v WHERE v.page_id = p.id),
                                    p.updated_at) <= {cutoff})
                   AND ({home_id}::bigint IS NULL OR p.id <> {home_id}::bigint)
                   AND NOT EXISTS (
                       WITH RECURSIVE desc_tree AS (
                           SELECT c.id, c.approval_status, c.verified_at, c.verification_status, c.updated_at,
                                  ARRAY[c.id] AS path, 1 AS depth
                           FROM pages c
                           WHERE c.parent_id = p.id AND c.deleted_at IS NULL
                           UNION ALL
                           SELECT c2.id, c2.approval_status, c2.verified_at, c2.verification_status, c2.updated_at,
                                  dt.path || c2.id, dt.depth + 1
                           FROM pages c2
                           INNER JOIN desc_tree dt ON c2.parent_id = dt.id
                           WHERE c2.deleted_at IS NULL AND dt.depth < 64 AND NOT (c2.id = ANY(dt.path))
                       )
                       SELECT 1 FROM desc_tree dt
                       WHERE dt.approval_status <> 'draft'
                          OR dt.verified_at IS NOT NULL
                          OR dt.verification_status = 'verified'
                          OR dt.updated_at > {cutoff}
                          OR EXISTS (
                              SELECT 1 FROM pages imported
                              WHERE imported.id = dt.id AND imported.external_source IS NOT NULL
                                AND (SELECT MIN(v.created_at) FROM page_versions v WHERE v.page_id = dt.id) > {cutoff}
                          )
                          OR ({home_id}::bigint IS NOT NULL AND dt.id = {home_id}::bigint)
                   )
                 ORDER BY p.id ASC"
            )
            .select_as::<IdRow>()
            .await?;

            let stale_ids: Vec<i64> = stale_rows.into_iter().map(|r| r.id).collect();
            if !stale_ids.is_empty() {
                let stale_u64: Vec<u64> = stale_ids.iter().map(|&id| id as u64).collect();
                let pages = Page::find_many(stale_u64).await?;
                db::query!(
                    "UPDATE pages
                     SET archived_at = {now}, updated_at = {now}
                     WHERE id IN ({...stale_ids})"
                )
                .update()
                .await?;
                summary.archived_stale_pages += pages.len();

                for p in pages {
                    let _ = AuditLogger::record(
                        space.organization_id,
                        None,
                        "docs",
                        "retention.archived_stale_page",
                        Some("page"),
                        Some(p.id),
                        format!("Retention archived stale page '{}' in {}", p.title, space.key),
                        json!({
                            "space_id": space.id,
                            "space_key": space.key,
                            "archive_stale_days": archive_days,
                        }),
                        None,
                    )
                    .await;
                }
            }
        }
    }

    Ok(summary)
}

async fn purge_pages_with_assets(space: &PageSpace, page_ids: &[u64], reason: &str) -> laravel::Result<usize> {
    let mut unique_ids = HashSet::new();
    let deduped: Vec<u64> = page_ids.iter().copied().filter(|id| unique_ids.insert(*id)).collect();
    if deduped.is_empty() {
        return Ok(0);
    }

    let pages = Page::find_many(deduped.clone()).await?;
    if pages.is_empty() {
        return Ok(0);
    }

    let actual_ids_u64: Vec<u64> = pages.iter().map(|p| p.id).collect();
    let actual_ids_i64: Vec<i64> = actual_ids_u64.iter().map(|&id| id as i64).collect();

    let assets = PageAsset::query()
        .filter(PageAsset::page_id.is_in(&actual_ids_u64))
        .get()
        .await?;

    let imported_asset_ids: Vec<i64> = assets
        .iter()
        .filter(|a| a.storage_disk == file_storage::imported::DISK)
        .map(|a| a.id as i64)
        .collect();
    let mut external_blobs: Vec<(String, String)> = assets
        .into_iter()
        .filter(|a| a.storage_disk != file_storage::imported::DISK)
        .map(|a| (a.storage_disk, a.storage_path))
        .collect();
    external_blobs.extend(docs_interfaces::files_of(&actual_ids_i64).await?);

    db::transaction(async |_| {
        if !imported_asset_ids.is_empty() {
            db::query!("DELETE FROM sync_graph_blobs WHERE asset_id IN ({...imported_asset_ids})")
                .delete()
                .await?;
        }
        db::query!("DELETE FROM pages WHERE id IN ({...actual_ids_i64})")
            .delete()
            .await?;
        engine::delete_for_subjects(docs_approvals::ENTITY_TYPE, &actual_ids_u64).await?;
        Ok(())
    })
    .await?;

    for (disk, path) in external_blobs {
        let _ = file_storage::delete_stored(&disk, &path).await;
    }

    for page in &pages {
        let _ = AuditLogger::record(
            space.organization_id,
            None,
            "docs",
            "retention.purged_page",
            Some("page"),
            Some(page.id),
            format!("Retention purged page '{}' ({reason}) in {}", page.title, space.key),
            json!({
                "space_id": space.id,
                "space_key": space.key,
                "reason": reason,
            }),
            None,
        )
        .await;
    }

    Ok(pages.len())
}
