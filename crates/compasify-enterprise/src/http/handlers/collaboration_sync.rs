use super::sync_wizard::actor;
use crate::{
    actions::sync::collaboration::{self, Provider},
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
