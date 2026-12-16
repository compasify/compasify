use laravel::http::StatusCode;
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::issues::bulk::{
    BulkEditPayload, BulkError, BulkInput, BulkMovePayload, BulkOperationKind, BulkTransitionPayload, execute_bulk,
};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct BulkIssuesInput {
    pub operation: BulkOperationKind,
    #[validate(required)]
    pub issue_ids: Vec<u64>,
    pub edit: Option<BulkEditPayload>,
    pub transition: Option<BulkTransitionPayload>,
    #[serde(rename = "move")]
    pub move_payload: Option<BulkMovePayload>,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<BulkIssuesInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    let wants_json = request.wants_json() && request.header("x-inertia").is_none();

    let res = execute_bulk(
        &user,
        org.id,
        BulkInput {
            operation: form.operation,
            issue_ids: form.issue_ids,
            edit: form.edit,
            transition: form.transition,
            move_payload: form.move_payload,
        },
    )
    .await;

    match res {
        Ok(result) => {
            if wants_json {
                Ok(Json(result).into_response())
            } else {
                inertia::flash(
                    "toast",
                    format!(
                        "Bulk operation completed: {} succeeded, {} failed.",
                        result.succeeded_ids.len(),
                        result.failed.len()
                    ),
                )?;
                Ok(Redirect::back().into_response())
            }
        }
        Err(BulkError::NotFound) => Err(laravel::abort(404)),
        Err(BulkError::Forbidden(msg)) => {
            if wants_json {
                Ok((StatusCode::FORBIDDEN, Json(json!({ "error": msg }))).into_response())
            } else {
                Err(laravel::abort(403))
            }
        }
        Err(BulkError::Validation(msg)) => {
            if wants_json {
                Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "error": msg }))).into_response())
            } else {
                inertia::flash("toast", msg)?;
                Ok(Redirect::back().into_response())
            }
        }
        Err(BulkError::Internal(err)) => Err(err),
    }
}
