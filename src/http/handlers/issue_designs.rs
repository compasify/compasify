use compasify_docs::services::design_library;
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde_json::{Value, json};

use crate::http::guards;
use crate::http::handlers::api_v1::issues::resolve_link_issue;
use crate::models::{Issue, IssuePolicy, Page, PageContentType, PagePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct ShowDesignOnIssueInput {
    pub design_id: u64,
}

async fn listed(user: &User, issue: &Issue) -> laravel::Result<Json<Value>> {
    let designs = design_library::on_issue(user, issue.organization_id, issue.id).await?;
    Ok(Json(json!({ "designs": designs })))
}

async fn add(user: &User, issue: &Issue, design_id: u64) -> laravel::Result<Json<Value>> {
    user.authorize(IssuePolicy::link, issue).await?;
    let page = Page::find(design_id).await?.filter(|page| {
        page.organization_id == issue.organization_id
            && page.content_type == PageContentType::Design
            && !page.is_deleted()
    });
    let Some(page) = page else {
        invalid!(design_id => "This design does not exist.");
    };
    user.authorize(PagePolicy::view, &page).await?;
    design_library::show_on_issue(user, &page, issue.id).await?;
    listed(user, issue).await
}

async fn remove(user: &User, issue: &Issue, page: &Page) -> laravel::Result<Json<Value>> {
    user.authorize(IssuePolicy::link, issue).await?;
    design_library::take_off_issue(page, issue.id).await?;
    listed(user, issue).await
}

pub async fn index(Authenticated(user): Authenticated<User>, issue: Issue) -> laravel::Result<Json<Value>> {
    user.authorize(IssuePolicy::view, &issue).await?;
    listed(&user, &issue).await
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Valid(input): Valid<ShowDesignOnIssueInput>,
) -> laravel::Result<Json<Value>> {
    add(&user, &issue, input.design_id).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    page: Page,
) -> laravel::Result<Json<Value>> {
    remove(&user, &issue, &page).await
}

pub async fn api_index(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_link_issue(&mut user, &key, guards::token_allowed_project_ids(&request)).await?;
    user.authorize(IssuePolicy::view, &issue).await?;
    listed(&user, &issue).await
}

pub async fn api_store(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_link_issue(&mut user, &key, guards::token_allowed_project_ids(&request)).await?;
    let input: ShowDesignOnIssueInput = request.validate().await?;
    add(&user, &issue, input.design_id).await
}

pub async fn api_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params((key, design_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let issue = resolve_link_issue(&mut user, &key, guards::token_allowed_project_ids(&request)).await?;
    let page = Page::find(design_id).await?.or_abort(404)?;
    remove(&user, &issue, &page).await
}
