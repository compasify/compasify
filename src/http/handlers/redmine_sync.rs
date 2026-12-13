use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::Value;
use sync_redmine::{Auth, Settings};

use super::sync_wizard::actor;
use crate::actions::sync::redmine;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct Connect {
    pub reauthenticate_id: Option<i64>,
    pub base_url: String,
    pub auth_type: String,
    pub username: Option<String>,
    pub password: Password,
    pub custom_ca_pem: Option<String>,
    pub acknowledge_http: bool,
}

pub async fn connect(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<Connect>,
) -> laravel::Result<Json<Value>> {
    let auth_type = match input.auth_type.as_str() {
        "api_key" => Auth::ApiKey,
        "basic" => Auth::Basic,
        _ => return Err(laravel::abort(422)),
    };
    let settings = Settings {
        base_url: input.base_url.clone(),
        auth_type,
        username: input.username.clone(),
        password: input.password.as_str().to_owned(),
        custom_ca_pem: input.custom_ca_pem.clone().filter(|p| !p.trim().is_empty()),
        acknowledge_http: input.acknowledge_http,
    };
    Ok(Json(
        Box::pin(redmine::connect(actor(&user).await?, settings, input.reauthenticate_id)).await?,
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Approve {
    pub project_ids: Vec<i64>,
    pub scheduled: bool,
}

pub async fn approve(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<Approve>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        redmine::approve(actor(&user).await?, id, &input.project_ids, input.scheduled).await?,
    ))
}

pub async fn list(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::list(actor(&user).await?).await?))
}

pub async fn discovery(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::discovery(actor(&user).await?, id).await?))
}

pub async fn status(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::status(actor(&user).await?, id).await?))
}

pub async fn scan(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let actor = actor(&user).await?;
    redmine::request_scan(actor, id, false).await?;
    Ok(Json(redmine::status(actor, id).await?))
}

pub async fn pause(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::pause(actor(&user).await?, id).await?))
}
