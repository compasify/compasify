use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::models::{DocsPermission, Page, PagePolicy, PageSpace, PageSpacePolicy, PageViewSource, Project, User};
use crate::services::page_search::{DocsVisibility, project_ids_for_pages};
use crate::services::{docs_governance, docs_spaces};

#[derive(db::FromRow)]
struct DailyViewsRow {
    day: Date,
    views: i64,
    fallback_unique: i64,
}

#[derive(db::FromRow)]
struct DailyUniqueRow {
    day: Date,
    unique_readers: i64,
}

#[derive(db::FromRow)]
struct TopPageRow {
    page_id: i64,
    views: i64,
    unique_readers: i64,
}

#[derive(db::FromRow)]
struct ZeroResultRow {
    query_text: String,
    search_count: i64,
    last_searched_at: Timestamp,
}

#[derive(db::FromRow)]
struct CountRow {
    cnt: i64,
}

pub fn viewer_key_for_request(user: Option<&User>, request: &Request) -> String {
    if let Some(u) = user {
        return format!("u:{}", u.id);
    }
    let ip = request.ip().to_string();
    let ua = request.header("user-agent").unwrap_or("");
    let digest = hex::encode(Sha256::digest(format!("{ip}|{ua}").as_bytes()));
    format!("p:{}", &digest[..40])
}

pub async fn record_page_view(
    page: &Page,
    user: Option<&User>,
    source: PageViewSource,
    viewer_key: &str,
) -> laravel::Result<()> {
    if page.is_deleted() {
        return Ok(());
    }

    let oid = page.organization_id as i64;
    let pid = page.id as i64;
    let sid = match page.space_id {
        Some(id) => Some(id as i64),
        None => page.resolve_space().await?.map(|s| s.id as i64),
    };
    let uid = user.map(|u| u.id as i64);
    let source_str = source.as_str();
    let vk: String = viewer_key.chars().take(64).collect();
    let now: Timestamp = laravel::now().into();

    db::transaction(async |_| {
        db::query!(
            "INSERT INTO page_view_events
                 (organization_id, space_id, page_id, viewer_key, user_id, source, viewed_at)
             VALUES ({oid}, {sid}::bigint, {pid}, {vk}, {uid}::bigint, {source_str}, {now})"
        )
        .insert()
        .await?;

        db::query!(
            "INSERT INTO page_analytics_daily
                 (organization_id, space_id, page_id, day, view_count, unique_viewers)
             VALUES ({oid}, {sid}::bigint, {pid}, ({now}::timestamptz AT TIME ZONE 'UTC')::date, 1, 1)
             ON CONFLICT (page_id, day) DO UPDATE
             SET space_id = COALESCE(EXCLUDED.space_id, page_analytics_daily.space_id),
                 view_count = page_analytics_daily.view_count + 1,
                 unique_viewers = (
                     SELECT COUNT(DISTINCT pve.viewer_key)::integer
                     FROM page_view_events pve
                     WHERE pve.page_id = {pid}
                       AND (pve.viewed_at AT TIME ZONE 'UTC')::date = ({now}::timestamptz AT TIME ZONE 'UTC')::date
                 )"
        )
        .insert()
        .await?;

        Ok(())
    })
    .await?;

    Ok(())
}

pub async fn build_analytics_payload(
    user: &User,
    organization_id: u64,
    space: Option<&PageSpace>,
    range_days: i64,
    stale_days: i64,
) -> laravel::Result<Value> {
    let range_days = range_days.clamp(1, 365);
    let stale_days = stale_days.clamp(1, 3650);

    let visibility = DocsVisibility::for_user_org_or_space(user, organization_id, space).await?;
    let is_org_admin = PagePolicy::is_org_admin(user, organization_id).await?;
    let can_manage_governance = match space {
        Some(sp) => is_org_admin || PageSpacePolicy::has_permission(user, sp, DocsPermission::AdminSpace).await?,
        None => is_org_admin,
    };

    let visible_spaces = docs_spaces::list_visible_spaces(user, organization_id, false).await?;
    let space_project_ids: Vec<u64> = visible_spaces
        .iter()
        .filter_map(|s| s.project_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let space_projects: HashMap<u64, Project> = if space_project_ids.is_empty() {
        HashMap::new()
    } else {
        Project::find_many(space_project_ids)
            .await?
            .into_iter()
            .map(|p| (p.id, p))
            .collect()
    };
    let spaces_dto: Vec<Value> = visible_spaces
        .iter()
        .map(|s| docs_spaces::space_dto(s, s.project_id.and_then(|pid| space_projects.get(&pid))))
        .collect();
    let space_key_by_id: HashMap<u64, String> = visible_spaces.iter().map(|s| (s.id, s.key.clone())).collect();

    let active_space_dto =
        space.map(|sp| docs_spaces::space_dto(sp, sp.project_id.and_then(|pid| space_projects.get(&pid))));

    let now_dt = laravel::now();
    let now: Timestamp = now_dt.clone().into();
    let since_ts: Timestamp = now_dt.clone().minus(range_days.days()).timestamp();
    let since_day: Date = now_dt
        .clone()
        .minus(range_days.days())
        .in_tz("UTC")
        .map(|z| z.date())
        .unwrap_or_else(|_| now_dt.date());
    let stale_cutoff: Timestamp = now_dt.clone().minus(stale_days.days()).timestamp();

    let oid = organization_id as i64;
    let sid = space.map(|s| s.id as i64);
    let visible_csv = visibility.visible_ids_csv();

    let (total_views, unique_readers, daily_points, top_pages) = if visibility.visible_page_ids.is_empty() {
        (0_i64, 0_i64, Vec::new(), Vec::new())
    } else {
        let daily_views_rows = db::query!(
            "SELECT pad.day,
                    COALESCE(SUM(pad.view_count), 0)::bigint AS views,
                    COALESCE(MAX(pad.unique_viewers), 0)::bigint AS fallback_unique
             FROM page_analytics_daily pad
             WHERE pad.organization_id = {oid}
               AND pad.day >= {since_day}
               AND pad.page_id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])
             GROUP BY pad.day
             ORDER BY pad.day ASC"
        )
        .select_as::<DailyViewsRow>()
        .await?;

        let daily_unique_rows = db::query!(
            "SELECT (pve.viewed_at AT TIME ZONE 'UTC')::date AS day,
                    COUNT(DISTINCT pve.viewer_key)::bigint AS unique_readers
             FROM page_view_events pve
             WHERE pve.organization_id = {oid}
               AND pve.viewed_at >= {since_ts}
               AND pve.page_id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])
             GROUP BY (pve.viewed_at AT TIME ZONE 'UTC')::date
             ORDER BY day ASC"
        )
        .select_as::<DailyUniqueRow>()
        .await?;

        let unique_by_day: HashMap<Date, i64> = daily_unique_rows
            .into_iter()
            .map(|r| (r.day, r.unique_readers))
            .collect();

        let total_views: i64 = daily_views_rows.iter().map(|r| r.views).sum();

        let unique_readers = db::query!(
            "SELECT COUNT(DISTINCT pve.viewer_key)::bigint AS cnt
             FROM page_view_events pve
             WHERE pve.organization_id = {oid}
               AND pve.viewed_at >= {since_ts}
               AND pve.page_id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])"
        )
        .select_one_as::<CountRow>()
        .await?
        .map_or(0, |r| r.cnt);

        let unique_readers = if unique_readers == 0 && total_views > 0 {
            daily_views_rows.iter().map(|r| r.fallback_unique).max().unwrap_or(0)
        } else {
            unique_readers
        };

        let daily_points: Vec<Value> = daily_views_rows
            .into_iter()
            .map(|r| {
                let unique_for_day = unique_by_day
                    .get(&r.day)
                    .copied()
                    .filter(|&v| v > 0)
                    .unwrap_or(r.fallback_unique);
                json!({
                    "day": r.day.to_string(),
                    "views": r.views,
                    "unique_readers": unique_for_day,
                })
            })
            .collect();

        let top_rows = db::query!(
            "SELECT pad.page_id,
                    COALESCE(SUM(pad.view_count), 0)::bigint AS views,
                    GREATEST(
                        COALESCE((
                            SELECT COUNT(DISTINCT pve.viewer_key)
                            FROM page_view_events pve
                            WHERE pve.page_id = pad.page_id
                              AND pve.viewed_at >= {since_ts}
                        ), 0),
                        COALESCE(MAX(pad.unique_viewers), 0)
                    )::bigint AS unique_readers
             FROM page_analytics_daily pad
             WHERE pad.organization_id = {oid}
               AND pad.day >= {since_day}
               AND pad.page_id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])
             GROUP BY pad.page_id
             ORDER BY views DESC, pad.page_id ASC
             LIMIT 20"
        )
        .select_as::<TopPageRow>()
        .await?;

        let top_ids: Vec<u64> = top_rows.iter().map(|r| r.page_id as u64).collect();
        let top_page_map: HashMap<u64, Page> = if top_ids.is_empty() {
            HashMap::new()
        } else {
            Page::find_many(top_ids.clone())
                .await?
                .into_iter()
                .map(|p| (p.id, p))
                .collect()
        };
        let top_projects = project_ids_for_pages(&top_ids).await?;

        let top_pages: Vec<Value> = top_rows
            .into_iter()
            .filter_map(|row| {
                let page = top_page_map.get(&(row.page_id as u64))?;
                let pid = top_projects.get(&page.id).copied();
                let sk = page.space_id.and_then(|id| space_key_by_id.get(&id).cloned());
                Some(json!({
                    "id": page.id,
                    "title": page.title,
                    "icon_emoji": page.icon_emoji,
                    "space_key": sk,
                    "url": page.url_for(pid),
                    "views": row.views,
                    "unique_readers": row.unique_readers,
                    "updated_at": page.updated_at,
                }))
            })
            .collect();

        (total_views, unique_readers, daily_points, top_pages)
    };

    let (zero_result_queries, zero_result_count) = if can_manage_governance {
        let rows = db::query!(
            "SELECT MAX(query_text) AS query_text,
                    COUNT(*)::bigint AS search_count,
                    MAX(created_at) AS last_searched_at
             FROM search_zero_results
             WHERE organization_id = {oid}
               AND created_at >= {since_ts}
               AND ({sid}::bigint IS NULL OR space_id = {sid}::bigint)
             GROUP BY normalized_query
             ORDER BY search_count DESC, last_searched_at DESC
             LIMIT 25"
        )
        .select_as::<ZeroResultRow>()
        .await?;

        let count: i64 = rows.iter().map(|r| r.search_count).sum();
        let items: Vec<Value> = rows
            .into_iter()
            .map(|r| {
                json!({
                    "query_text": r.query_text,
                    "search_count": r.search_count,
                    "last_searched_at": r.last_searched_at,
                })
            })
            .collect();
        (items, count)
    } else {
        (Vec::new(), 0)
    };

    let stale_pages: Vec<Value> = if visibility.visible_page_ids.is_empty() {
        Vec::new()
    } else {
        let stale_id_rows = db::query!(
            "SELECT p.id
             FROM pages p
             WHERE p.organization_id = {oid}
               AND p.deleted_at IS NULL
               AND p.archived_at IS NULL
               AND p.moved_to_page_id IS NULL
               AND p.updated_at <= {stale_cutoff}
               AND p.id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])
             ORDER BY p.updated_at ASC, p.id ASC
             LIMIT 50"
        )
        .select_as::<crate::services::docs_analytics::IdRow>()
        .await?;

        let stale_ids: Vec<u64> = stale_id_rows.into_iter().map(|r| r.id as u64).collect();
        if stale_ids.is_empty() {
            Vec::new()
        } else {
            let mut pages = Page::find_many(stale_ids.clone()).await?;
            pages.sort_by(|a, b| a.updated_at.cmp(&b.updated_at).then(a.id.cmp(&b.id)));
            let stale_projects = project_ids_for_pages(&stale_ids).await?;
            let owner_ids: Vec<u64> = pages
                .iter()
                .map(|p| p.owned_by_id)
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            let owners: HashMap<u64, Value> = if owner_ids.is_empty() {
                HashMap::new()
            } else {
                User::find_many(owner_ids)
                    .await?
                    .into_iter()
                    .map(|u| (u.id, json!(u.to_summary())))
                    .collect()
            };
            let now_secs = now.as_second();
            pages
                .into_iter()
                .map(|page| {
                    let pid = stale_projects.get(&page.id).copied();
                    let sk = page.space_id.and_then(|id| space_key_by_id.get(&id).cloned());
                    let days_stale = ((now_secs - page.updated_at.as_second()) / 86_400).max(0);
                    json!({
                        "id": page.id,
                        "title": page.title,
                        "icon_emoji": page.icon_emoji,
                        "space_key": sk,
                        "url": page.url_for(pid),
                        "updated_at": page.updated_at,
                        "days_stale": days_stale,
                        "verification_status": page.verification_status,
                        "owner": owners.get(&page.owned_by_id).cloned(),
                    })
                })
                .collect()
        }
    };

    let retention_policy = if let Some(sp) = space
        && can_manage_governance
    {
        let pol = docs_governance::get_retention_policy(sp).await?;
        Some(docs_governance::retention_policy_dto(sp, pol.as_ref()))
    } else {
        None
    };

    Ok(json!({
        "space": active_space_dto,
        "spaces": spaces_dto,
        "rangeDays": range_days,
        "staleDays": stale_days,
        "canManageGovernance": can_manage_governance,
        "summary": {
            "total_views": total_views,
            "unique_readers": unique_readers,
            "stale_pages_count": stale_pages.len(),
            "zero_result_count": zero_result_count,
        },
        "daily": daily_points,
        "topPages": top_pages,
        "zeroResultQueries": zero_result_queries,
        "stalePages": stale_pages,
        "retentionPolicy": retention_policy,
    }))
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}
