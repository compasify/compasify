//! The approval flow a space requires for its pages. Serves the web and the API.

use compasify_approvals::flows::{FlowInput, FlowOwner};
use compasify_core::services::org_context::ensure_user_has_organization;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::Value;

use crate::http::guards;
use crate::models::{PageSpace, PageSpacePolicy, User};
use crate::services::docs_approvals::flow_scope;
use crate::services::docs_spaces;

/// The space, for someone who may configure it.
async fn managed_space(user: &mut User, key: &str, request: &Request) -> laravel::Result<PageSpace> {
    let org = ensure_user_has_organization(user).await?;
    let space = docs_spaces::resolve_space(org.id, key).await?.or_abort(404)?;
    user.authorize(PageSpacePolicy::update, &space).await?;
    if let Some(allowed) = guards::token_allowed_project_ids(request)
        && space.project_id.is_none_or(|id| !allowed.contains(&id))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }
    Ok(space)
}

fn owner(space: &PageSpace) -> FlowOwner<'_> {
    FlowOwner {
        organization_id: space.organization_id,
        scope: flow_scope(space.id),
        name: &space.name,
        audit_category: "docs",
    }
}

pub async fn show(
    Authenticated(mut user): Authenticated<User>,
    Params(space): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let space = managed_space(&mut user, &space, &request).await?;
    Ok(Json(owner(&space).settings().await?))
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Params(space): Params<String>,
    input: ValidRequest<FlowInput>,
) -> laravel::Result<Json<Value>> {
    let (form, request) = input.into_parts();
    let space = managed_space(&mut user, &space, &request).await?;
    let owner = owner(&space);
    owner.save(&user, form, &request).await?;
    Ok(Json(owner.settings().await?))
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(space): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let space = managed_space(&mut user, &space, &request).await?;
    let owner = owner(&space);
    owner.reset(&user, &request).await?;
    Ok(Json(owner.settings().await?))
}
