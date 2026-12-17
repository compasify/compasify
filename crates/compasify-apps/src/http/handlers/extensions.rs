//! HTTP handlers for Remote Companion Apps, org capability/quota policies,
//! per-app observability metrics, and unified project tool invocation.

use crate::actions::apps::{companions, tool_registry};
use crate::models::{Project, User};
use compasify_core::services::org_context::ensure_user_has_organization;
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::Value;

pub async fn list_companions(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    Ok(Json(companions::list(&user, org.id).await?))
}

pub async fn register_companion(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let input: companions::RegisterCompanionInput =
        serde_json::from_value(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    Ok(Json(companions::register(&user, org.id, input).await?))
}

#[derive(Deserialize)]
struct StatusTransitionBody {
    status: String,
}

pub async fn transition_companion(
    Authenticated(mut user): Authenticated<User>,
    Params(app_id): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let body: StatusTransitionBody =
        serde_json::from_value(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    Ok(Json(
        companions::transition_status(&user, org.id, &app_id, &body.status).await?,
    ))
}

pub async fn destroy_companion(
    Authenticated(mut user): Authenticated<User>,
    Params(app_id): Params<String>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    Ok(Json(companions::destroy(&user, org.id, &app_id).await?))
}

pub async fn get_org_policy(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    Ok(Json(tool_registry::get_org_policy(&user, org.id).await?))
}

pub async fn update_org_policy(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let input: tool_registry::UpdateOrgPolicyInput =
        serde_json::from_value(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    Ok(Json(tool_registry::update_org_policy(&user, org.id, input).await?))
}

pub async fn observability(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    Ok(Json(tool_registry::observability(&user, org.id).await?))
}

pub async fn invoke_project_tool(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let mut input: tool_registry::InvokeToolInput =
        serde_json::from_value(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    if user.is_agent() {
        input.caller_source = "mcp".to_owned();
    } else if input.caller_source == "api" && !request.path().starts_with("/api/") {
        input.caller_source = "ui".to_owned();
    }
    Ok(Json(
        Box::pin(tool_registry::invoke_tool(&user, &project, input)).await?,
    ))
}
