use laravel::auth::Access;
use serde_json::{Value, json};

use crate::models::{
    Page, PageApproval, PageApprovalReviewer, PageApprovalStatus, PagePolicy, PageShare, PageShareSubjectType,
    ReviewerDecision, User,
};
use crate::services::docs_freshness;

const LIST_LIMIT: usize = 6;
/// Rows read before permission checks, so that a few hidden pages do not leave a list short.
const CANDIDATE_LIMIT: u64 = 30;

/// The reader's own starting points on the Docs home, across every space they can open.
pub async fn personal_lists(user: &User, organization_id: u64) -> laravel::Result<Value> {
    let edited = Page::query()
        .filter(
            Page::organization_id.eq(organization_id)
                & (Page::updated_by_id.eq(user.id) | Page::owned_by_id.eq(user.id)),
        )
        .order_by(Page::updated_at.desc())
        .limit(CANDIDATE_LIMIT)
        .get()
        .await?;

    let shared_ids: Vec<u64> = PageShare::query()
        .filter(
            PageShare::organization_id.eq(organization_id)
                & PageShare::subject_type.eq(PageShareSubjectType::User)
                & PageShare::subject_id.eq(user.id),
        )
        .order_by(PageShare::created_at.desc())
        .limit(CANDIDATE_LIMIT)
        .get()
        .await?
        .into_iter()
        .map(|share| share.page_id)
        .collect();

    let approval_ids: Vec<u64> = PageApprovalReviewer::query()
        .filter(
            PageApprovalReviewer::user_id.eq(user.id) & PageApprovalReviewer::decision.eq(ReviewerDecision::Pending),
        )
        .order_by(PageApprovalReviewer::created_at.desc())
        .limit(CANDIDATE_LIMIT)
        .get()
        .await?
        .into_iter()
        .map(|reviewer| reviewer.page_approval_id)
        .collect();
    let review_ids: Vec<u64> = PageApproval::query()
        .filter(
            PageApproval::id.is_in(&approval_ids)
                & PageApproval::organization_id.eq(organization_id)
                & PageApproval::status.eq(PageApprovalStatus::InReview),
        )
        .order_by(PageApproval::created_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|approval| approval.page_id)
        .collect();

    let shared = pages_in_order(&shared_ids)
        .await?
        .into_iter()
        .filter(|page| page.owned_by_id != user.id)
        .collect();

    Ok(json!({
        "continueWriting": readable(user, edited).await?,
        "sharedWithMe": readable(user, shared).await?,
        "toReview": readable(user, pages_in_order(&review_ids).await?).await?,
        "needsRefresh": docs_freshness::pages_needing_review(user, organization_id).await?,
    }))
}

async fn pages_in_order(ids: &[u64]) -> laravel::Result<Vec<Page>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut pages = Page::find_many(ids.to_vec()).await?;
    pages.sort_by_key(|page| ids.iter().position(|id| *id == page.id));
    Ok(pages)
}

async fn readable(user: &User, pages: Vec<Page>) -> laravel::Result<Vec<Value>> {
    let mut items = Vec::new();
    for page in pages {
        if page.is_deleted() || page.is_archived() || PagePolicy::view(user, &page).await? != Access::allow() {
            continue;
        }
        items.push(json!({
            "id": page.id,
            "title": page.title,
            "icon_emoji": page.icon_emoji,
            "content_type": page.content_type,
            "access": page.access,
            "is_locked": page.is_locked,
            "verification_status": page.verification_status,
            "updated_at": page.updated_at,
            "url": page.url_for(page.project_id().await?),
        }));
        if items.len() == LIST_LIMIT {
            break;
        }
    }
    Ok(items)
}
