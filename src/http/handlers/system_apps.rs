use crate::{
    actions::apps::{SystemAction, authorize_system, packages},
    models::User,
};
use integration_sdk::app_grants::Source;
use laravel::prelude::*;
use serde_json::Value;

pub async fn review(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    authorize_system(&user, Source::Session, SystemAction::Upload).await?;
    Ok(Json(
        Box::pin(packages::execute(&user, Source::Session, request.json::<Value>()?)).await?,
    ))
}

use crate::actions::apps::development as dev;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Publish {
    cpk: String,
}

fn bearer(request: &Request) -> laravel::Result<String> {
    // Only first-party, explicitly scoped PATs, never OAuth, an agent,
    // a web session or a project-restricted token.
    let token = request.bearer_token().or_abort(403)?;
    laravel::abort_unless(
        request.headers().get_all("authorization").iter().count() == 1
            && token.starts_with("jc_")
            && token.len() <= 256
            && !token.contains(char::is_whitespace),
        403,
    )?;
    Ok(integration_sdk::app_package::digest(token.as_bytes()))
}

pub async fn development(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    authorize_system(&user, Source::Cli, SystemAction::Upload).await?;
    let hash = bearer(&request)?;
    Ok(Json(
        Box::pin(dev::upload(&user, &hash, request.json::<Value>()?)).await?,
    ))
}

pub async fn publish(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    authorize_system(&user, Source::Cli, SystemAction::Upload).await?;
    let hash = bearer(&request)?;
    let body: Publish = serde_json::from_value(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    Ok(Json(Box::pin(packages::publish(&user, &hash, body.cpk)).await?))
}

pub async fn forget(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    authorize_system(&user, Source::Cli, SystemAction::Upload).await?;
    let hash = bearer(&request)?;
    Box::pin(dev::forget(&user, &hash, request.json::<Value>()?)).await?;
    Ok(Json(serde_json::json!({"ok":true})))
}
