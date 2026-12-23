use compasify_approvals::engine::{self, Target};
use laravel::auth::Access;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::page_approvals::reject_guest;
use crate::models::{Page, PagePolicy, User};
use crate::services::docs_approvals;

const RESULTS: usize = 10;

#[laravel::query]
pub struct ReviewerSearch {
    #[default]
    pub q: String,
    /// The open request whose reviewers are being changed. Left out, the people offered are those
    /// a new request could ask.
    pub approval_id: Option<u64>,
    /// Ids, separated by commas, of people not to offer.
    #[default]
    pub exclude: String,
}

/// The people a page can be sent to for review, for whoever may send it, manage its open
/// request, or pass on their own part of it.
pub async fn index(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(search): Query<ReviewerSearch>,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    reject_guest(
        &user,
        page.organization_id,
        "External guests cannot manage page approvals.",
    )
    .await?;
    user.authorize(PagePolicy::view, &page).await?;

    let open = docs_approvals::open_request(page.id).await?;
    let manages = match &open {
        Some(open) => {
            open.requester_id == Some(user.id)
                || PagePolicy::is_space_admin(&user, &page).await?
                || engine::can_hand_over(&user, open).await?
        }
        None => false,
    };
    laravel::abort_unless(
        manages || PagePolicy::update(&user, &page).await? == Access::allow(),
        403,
    )?;

    let subject = docs_approvals::subject(page.id);
    let target = match (&open, search.approval_id) {
        (Some(open), Some(id)) if open.id == id => Target::Request(open),
        _ => Target::Item(&subject, &user),
    };
    let users = engine::eligible_reviewers(target, page.organization_id, &search.q, &search.exclude, RESULTS).await?;
    Ok(Json(json!({ "users": users })))
}
