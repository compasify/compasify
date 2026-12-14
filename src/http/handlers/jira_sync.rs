use super::sync_wizard::actor;
use crate::{
    actions::sync::{catalog::Approval, jira},
    models::User,
};
use laravel::{prelude::*, validation::ValidRequest};
use serde_json::Value;

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    Ok(Json(jira::list(actor(&user).await?).await?))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Preview {
    pub relink: Option<bool>,
    #[validate(max_length(64))]
    pub binding: String,
    pub incremental: bool,
}

pub async fn preview(
    Authenticated(user): Authenticated<User>,
    Params(alias): Params<String>,
    input: ValidRequest<Preview>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(jira::execute(
            actor(&user).await?,
            &alias,
            &input.binding,
            input.incremental,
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
    pub incremental: bool,
    #[validate(max_length(64))]
    pub seal: String,
    pub confirm_relinks: bool,
}

pub async fn apply(
    Authenticated(user): Authenticated<User>,
    Params(alias): Params<String>,
    input: ValidRequest<Apply>,
) -> laravel::Result<Json<Value>> {
    let approval = Approval {
        seal: &input.seal,
        confirm_relinks: input.confirm_relinks,
    };
    Ok(Json(
        Box::pin(jira::execute(
            actor(&user).await?,
            &alias,
            &input.binding,
            input.incremental,
            Some(approval),
            false,
        ))
        .await?,
    ))
}
