use laravel::http::StatusCode;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::issues::bulk::{
    BulkEditPayload, BulkError, BulkInput, BulkLinkPayload, BulkMovePayload, BulkOperationKind, BulkTransitionPayload,
    execute_bulk,
};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::jobs::ProcessBulkOperationJob;
use crate::models::{BulkJobStatus, BulkOperationJob, BulkOperationJobPolicy, User};

const ASYNC_BULK_THRESHOLD: usize = 100;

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
    #[serde(rename = "link")]
    pub link_payload: Option<BulkLinkPayload>,
    #[serde(default, rename = "async")]
    pub async_mode: bool,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<BulkIssuesInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    let wants_json = request.wants_json() && request.header("x-inertia").is_none();

    if form.issue_ids.len() > ASYNC_BULK_THRESHOLD || form.async_mode {
        let op_str = serde_json::to_value(form.operation)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "edit".into());
        let payload = json!({
            "issue_ids": form.issue_ids,
            "edit": form.edit.as_ref().map(BulkEditPayload::to_json),
            "transition": form.transition,
            "move": form.move_payload,
            "link": form.link_payload,
        });
        let job = create!(BulkOperationJob {
            organization_id: org.id,
            user_id: user.id,
            operation: &op_str,
            status: BulkJobStatus::Pending,
            total_count: form.issue_ids.len() as i32,
            processed_count: 0,
            succeeded_count: 0,
            failed_count: 0,
            payload,
        })
        .await?;

        ProcessBulkOperationJob { bulk_job_id: job.id }.dispatch().await?;

        let refreshed = BulkOperationJob::find_or_fail(job.id).await?;
        if wants_json {
            return Ok((
                StatusCode::ACCEPTED,
                Json(json!({
                    "async": true,
                    "job": refreshed,
                })),
            )
                .into_response());
        }
        inertia::flash(
            "toast",
            format!("Queued bulk operation for {} issues.", refreshed.total_count),
        )?;
        return Ok(Redirect::back().into_response());
    }

    let res = execute_bulk(
        &user,
        org.id,
        BulkInput {
            operation: form.operation,
            issue_ids: form.issue_ids,
            edit: form.edit,
            transition: form.transition,
            move_payload: form.move_payload,
            link_payload: form.link_payload,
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

pub async fn show_job(
    Authenticated(user): Authenticated<User>,
    bulk_job: BulkOperationJob,
) -> laravel::Result<Response> {
    user.authorize(BulkOperationJobPolicy::view, &bulk_job).await?;
    Ok(Json(json!({ "job": bulk_job })).into_response())
}
