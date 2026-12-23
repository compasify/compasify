//! Everything a person has to approve, has sent for approval, or is done with, in one list.

use compasify_approvals::inbox::{self, InboxPage, Tab};
use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::http::guards;
use crate::models::User;

const PAGE_SIZE: usize = 25;
/// The menu shows "99+" beyond this.
const COUNT_LIMIT: usize = 100;

#[laravel::query]
pub struct InboxQuery {
    pub tab: Option<String>, // waiting | sent | done
    pub cursor: Option<u64>,
}

async fn page_of(user: &mut User, query: &InboxQuery) -> laravel::Result<(Tab, InboxPage)> {
    let org = ensure_user_has_organization(user).await?;
    let tab = Tab::parse(query.tab.as_deref());
    let page = inbox::page(user, org.id, tab, query.cursor, PAGE_SIZE).await?;
    Ok((tab, page))
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<InboxQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let (tab, page) = page_of(&mut user, &query).await?;
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(page).into_response());
    }
    Ok(inertia::render(
        "Approvals/Index",
        props! {
            "tab" => tab,
            "items" => page.items,
            "nextCursor" => page.next_cursor,
        },
    )
    .into_response())
}

/// How many requests wait for the person in their active organization. The menu asks for it after
/// the page has loaded.
pub async fn count(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let waiting = inbox::waiting_count(&user, org.id, COUNT_LIMIT).await?;
    Ok(Json(json!({ "waiting": waiting })))
}

pub async fn api_index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<InboxQuery>,
    request: Request,
) -> laravel::Result<Json<InboxPage>> {
    if guards::token_allowed_project_ids(&request).is_some() {
        return Err(laravel::abort_with(
            403,
            "Project-scoped API tokens cannot read the approval inbox.",
        ));
    }
    let (_, page) = page_of(&mut user, &query).await?;
    Ok(Json(page))
}
