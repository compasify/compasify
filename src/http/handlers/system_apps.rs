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
