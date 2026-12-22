//! Flags pages that may describe how things were: work they reference finished, shipped or merged
//! after anyone last edited or confirmed them.

use compasify_core::models::User;
use laravel::db;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::Page;

#[derive(db::FromRow)]
struct ReferencedIssue {
    issue_id: i64,
}

#[derive(db::FromRow)]
struct ReviewedAt {
    reviewed_at: Timestamp,
}

/// Changes to work `page` references that are newer than the page, limited to issues `user` may see.
pub async fn signals(user: &User, page: &Page) -> laravel::Result<Vec<Value>> {
    let pid = page.id as i64;
    let issue_ids: Vec<u64> = db::query!(
        "SELECT DISTINCT target_issue_id AS issue_id FROM page_logs
         WHERE page_id = {pid} AND entity_type = 'issue' AND target_issue_id IS NOT NULL"
    )
    .select_as::<ReferencedIssue>()
    .await?
    .into_iter()
    .map(|row| row.issue_id as u64)
    .collect();
    if issue_ids.is_empty() {
        return Ok(Vec::new());
    }

    let reviewed = db::query!("SELECT reviewed_at FROM page_freshness_reviews WHERE page_id = {pid}")
        .select_as::<ReviewedAt>()
        .await?
        .into_iter()
        .next()
        .map(|row| row.reviewed_at);
    // An undecided suggestion, such as a drafted update, is not yet a change to the page.
    let content = page.content_json.to_string();
    let written = if ["suggestionInsert", "suggestionDelete"]
        .iter()
        .any(|mark| content.contains(&format!("\"type\":\"{mark}\"")))
    {
        page.created_at
    } else {
        page.updated_at
    };
    let since = match reviewed {
        Some(at) if at > written => at,
        _ => written,
    };

    crate::host::current()
        .issue_changes_since(user, &issue_ids, since)
        .await
}

/// Records that `user` confirmed the page is still accurate, without touching its content.
pub async fn confirm(user: &User, page: &Page) -> laravel::Result<()> {
    let pid = page.id as i64;
    let uid = user.id as i64;
    let now: Timestamp = laravel::now().into();
    db::query!(
        "INSERT INTO page_freshness_reviews (page_id, reviewed_by_id, reviewed_at)
         VALUES ({pid}, {uid}, {now})
         ON CONFLICT (page_id) DO UPDATE SET reviewed_by_id = {uid}, reviewed_at = {now}"
    )
    .statement()
    .await?;
    Ok(())
}

/// The newest of `user`'s own pages that need another look.
pub async fn pages_needing_review(user: &User, organization_id: u64) -> laravel::Result<Vec<Value>> {
    let org = organization_id as i64;
    let uid = user.id as i64;
    let ids = db::query!(
        "SELECT p.id FROM pages p
         WHERE p.organization_id = {org}
           AND (p.created_by_id = {uid} OR p.owned_by_id = {uid})
           AND p.deleted_at IS NULL AND p.archived_at IS NULL
           AND EXISTS (SELECT 1 FROM page_logs l WHERE l.page_id = p.id AND l.entity_type = 'issue')
         ORDER BY p.updated_at DESC LIMIT 30"
    )
    .select_as::<PageId>()
    .await?;

    let mut pages = Vec::new();
    for row in ids {
        let Some(page) = Page::find(row.id as u64).await? else {
            continue;
        };
        let changes = signals(user, &page).await?;
        if !changes.is_empty() {
            pages.push(json!({
                "id": page.id,
                "title": page.title,
                "icon_emoji": page.icon_emoji,
                "url": format!("/docs/{}", page.id),
                "changes": changes.len(),
            }));
        }
        if pages.len() == 6 {
            break;
        }
    }
    Ok(pages)
}

#[derive(db::FromRow)]
struct PageId {
    id: i64,
}
