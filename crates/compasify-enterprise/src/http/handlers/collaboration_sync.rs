use super::sync_wizard::actor;
use crate::{
    actions::sync::{
        collaboration::{self, Provider},
        profiles,
    },
    models::User,
};
use laravel::{prelude::*, validation::ValidRequest};
use serde_json::Value;

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Params(provider): Params<String>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        collaboration::list(actor(&user).await?, Provider::parse(&provider)?).await?,
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Preview {
    pub relink: Option<bool>,
    #[validate(max_length(64))]
    pub binding: String,
}

pub async fn preview(
    Authenticated(user): Authenticated<User>,
    Params((provider, alias)): Params<(String, String)>,
    input: ValidRequest<Preview>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(collaboration::execute(
            actor(&user).await?,
            Provider::parse(&provider)?,
            &alias,
            &input.binding,
            None,
            input.relink.unwrap_or(false),
        ))
        .await?,
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Apply {
    #[validate(max_length(64))]
    pub binding: String,
    #[validate(max_length(64))]
    pub seal: String,
}

pub async fn apply(
    Authenticated(user): Authenticated<User>,
    Params((provider, alias)): Params<(String, String)>,
    input: ValidRequest<Apply>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(collaboration::execute(
            actor(&user).await?,
            Provider::parse(&provider)?,
            &alias,
            &input.binding,
            Some(&input.seal),
            false,
        ))
        .await?,
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpsertProfileRequest {
    #[validate(max_length(48))]
    pub alias: String,
    pub mapping: Value,
    pub settings: Value,
    #[serde(default)]
    pub bidirectional_enabled: bool,
    pub conflict_strategy: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BidirectionalCycleRequest {
    pub strategy: Option<String>,
}

pub async fn list_profiles(
    Authenticated(user): Authenticated<User>,
    Params(provider): Params<String>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(profiles::list_safe(actor(&user).await?, &provider).await?))
}

pub async fn upsert_profile(
    Authenticated(user): Authenticated<User>,
    Params(provider): Params<String>,
    input: ValidRequest<UpsertProfileRequest>,
) -> laravel::Result<Json<Value>> {
    let mapping = serde_json::from_value(input.mapping.clone()).map_err(|_| laravel::abort(422))?;
    let payload = profiles::UpsertProfileInput {
        alias: input.alias.clone(),
        mapping,
        settings: input.settings.clone(),
        bidirectional_enabled: input.bidirectional_enabled,
        conflict_strategy: input.conflict_strategy.clone(),
    };
    Ok(Json(
        Box::pin(profiles::upsert(actor(&user).await?, &provider, payload)).await?,
    ))
}

pub async fn delete_profile(
    Authenticated(user): Authenticated<User>,
    Params((provider, alias)): Params<(String, String)>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(profiles::destroy(actor(&user).await?, &provider, &alias).await?))
}

pub async fn bidirectional_status(
    Authenticated(user): Authenticated<User>,
    Params((provider, alias)): Params<(String, String)>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(collaboration::live::status(
            actor(&user).await?,
            Provider::parse(&provider)?,
            &alias,
        ))
        .await?,
    ))
}

pub async fn bidirectional_enroll(
    Authenticated(user): Authenticated<User>,
    Params((provider, alias)): Params<(String, String)>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(collaboration::live::enroll(
            actor(&user).await?,
            Provider::parse(&provider)?,
            &alias,
        ))
        .await?,
    ))
}

pub async fn bidirectional_cycle(
    Authenticated(user): Authenticated<User>,
    Params((provider, alias)): Params<(String, String)>,
    input: ValidRequest<BidirectionalCycleRequest>,
) -> laravel::Result<Json<Value>> {
    let strategy = input.strategy.as_deref().unwrap_or("queue");
    Ok(Json(
        Box::pin(collaboration::live::cycle_live(
            actor(&user).await?,
            Provider::parse(&provider)?,
            &alias,
            strategy,
        ))
        .await?,
    ))
}
