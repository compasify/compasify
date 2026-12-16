use std::collections::HashSet;

use laravel::db;

use crate::models::Page;
use crate::services::docs::MAX_REDIRECT_HOPS;

#[derive(db::FromRow)]
struct RedirectRow {
    target_page_id: i64,
    #[allow(dead_code)]
    target_project_id: Option<i64>,
}

/// Resolves multi-hop page replace/move redirects up to `MAX_REDIRECT_HOPS`,
/// traversing through intermediate moved/deleted hops and returning `Some` only
/// when the final target exists and is not deleted.
pub async fn resolve_final_target(
    start_page_id: u64,
    requested_project_id: Option<u64>,
) -> laravel::Result<Option<(Page, Option<u64>)>> {
    let Some(start_page) = Page::find(start_page_id).await? else {
        return Ok(None);
    };
    let org_id = start_page.organization_id;

    let mut seen = HashSet::new();
    let mut curr = start_page;
    let mut hops: usize = 0;
    let mut redirected_page = false;
    let mut moved_across_space = false;

    loop {
        if !seen.insert(curr.id) {
            return Ok(None);
        }

        let oid = org_id as i64;
        let sid = curr.id as i64;

        let next_page_id = if let Some(target_id) = curr.moved_to_page_id.filter(|id| *id != curr.id) {
            Some(target_id)
        } else {
            db::query!(
                "SELECT target_page_id, target_project_id
                 FROM page_redirects
                 WHERE organization_id = {oid}
                   AND source_page_id = {sid}
                   AND target_page_id <> {sid}
                 ORDER BY created_at DESC, id DESC
                 LIMIT 1"
            )
            .select_one_as::<RedirectRow>()
            .await?
            .map(|r| r.target_page_id as u64)
        };

        if let Some(next_id) = next_page_id {
            if hops >= MAX_REDIRECT_HOPS {
                return Ok(None);
            }
            hops += 1;
            let Some(next) = Page::find(next_id).await? else {
                return Ok(None);
            };
            if next.organization_id != org_id {
                return Ok(None);
            }
            curr = next;
            redirected_page = true;
            continue;
        }

        if let Some(req_pid) = requested_project_id {
            let req_pid_i64 = req_pid as i64;
            let space_row = db::query!(
                "SELECT target_page_id, target_project_id
                 FROM page_redirects
                 WHERE organization_id = {oid}
                   AND source_page_id = {sid}
                   AND source_project_id IS NOT DISTINCT FROM {req_pid_i64}::bigint
                   AND target_project_id IS DISTINCT FROM {req_pid_i64}::bigint
                 ORDER BY created_at DESC, id DESC
                 LIMIT 1"
            )
            .select_one_as::<RedirectRow>()
            .await?;
            if space_row.is_some() {
                moved_across_space = true;
            }
        }

        break;
    }

    if curr.is_deleted() {
        return Ok(None);
    }

    let final_project_id = curr.project_id().await?;
    if !redirected_page && !moved_across_space && requested_project_id == final_project_id {
        return Ok(None);
    }
    if !redirected_page && requested_project_id.is_none() {
        return Ok(None);
    }

    Ok(Some((curr, final_project_id)))
}
