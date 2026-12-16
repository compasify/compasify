use laravel::http::Response;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::issues::update::update_description_optimistic;
use crate::models::{Issue, IssuePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDescriptionInput {
    pub description_json: Option<Value>,
    pub expected_description_version: i32,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Valid(input): Valid<UpdateDescriptionInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::update, &issue).await?;

    match update_description_optimistic(issue, &user, input.description_json, input.expected_description_version)
        .await?
    {
        Ok(updated) => Ok(Json(json!({
            "conflict": false,
            "description_version": updated.description_version,
            "description_json": updated.description_json,
            "description_text": updated.description_text,
            "updated_at": updated.updated_at,
        }))
        .into_response()),
        Err(conflict) => Ok((StatusCode::CONFLICT, Json(conflict)).into_response()),
    }
}
