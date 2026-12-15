use crate::actions::apps::{SystemAction, authorize_system, catalog};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{OrganizationPolicy, User};
use integration_sdk::app_grants::{Scope, Source};
use laravel::{
    inertia::{self, Page, props},
    prelude::*,
};
use serde_json::{Value, json};

#[laravel::query]
pub struct ScopeQuery {
    pub organization_id: u64,
    pub project_id: Option<u64>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<ScopeQuery>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    laravel::abort_unless(query.organization_id == org.id, 409)?;
    Ok(Json(
        Box::pin(catalog::tenant_catalog(
            &user,
            Scope {
                organization_id: org.id,
                project_id: query.project_id,
            },
        ))
        .await?,
    ))
}

pub async fn change(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let input =
        serde_json::from_value::<catalog::TenantCommand>(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    Box::pin(catalog::tenant(&user, org.id, input)).await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn system(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    authorize_system(&user, Source::Session, SystemAction::InstallSystem).await?;
    let catalog = Box::pin(catalog::system_catalog(&user)).await?;
    let packages = Box::pin(crate::actions::apps::packages::execute(
        &user,
        Source::Session,
        json!({"action":"list"}),
    ))
    .await?;
    Ok(inertia::render(
        "Admin/SystemApps",
        props! {"catalog"=>catalog,"packages"=>packages},
    ))
}

pub async fn publish(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    authorize_system(&user, Source::Session, SystemAction::InstallSystem).await?;
    let input =
        serde_json::from_value::<catalog::SystemCommand>(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    Box::pin(catalog::system(&user, input)).await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn development(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let input = request.json::<Value>()?;
    Box::pin(crate::actions::apps::development::install(&user, input)).await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn preview(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let input = request.json::<Value>()?;
    let origin = super::wasm_apps::panel_origin();
    let result = Box::pin(crate::actions::apps::development::preview(&user, input, origin)).await?;
    Ok(Json(result)
        .into_response()
        .with_header("cache-control", "private, no-store"))
}
