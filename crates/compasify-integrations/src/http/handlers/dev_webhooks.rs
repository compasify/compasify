use compasify_core::services::organization_lifecycle;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{DevIntegration, DevProvider};
use crate::services::dev_webhooks::{
    process_github_webhook, process_gitlab_webhook, verify_github_signature, verify_gitlab_token,
};

pub async fn github(integration: DevIntegration, request: Request) -> laravel::Result<Response> {
    if integration.provider != DevProvider::Github || !integration.is_active {
        return Err(laravel::abort(404));
    }

    organization_lifecycle::abort_unless_active(integration.organization_id).await?;

    let raw_body = request.content().or_abort(400)?;
    let sig_header = request.header("x-hub-signature-256");
    if !verify_github_signature(&integration.webhook_secret, raw_body, sig_header) {
        return Ok((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Invalid GitHub webhook signature." })),
        )
            .into_response());
    }

    let event_name = request.header("x-github-event").unwrap_or("push");
    let payload: Value = serde_json::from_slice(raw_body).map_err(|_| laravel::abort(400))?;
    let summary = process_github_webhook(&integration, event_name, &payload).await?;

    Ok(Json(json!({
        "ok": true,
        "provider": "github",
        "event": event_name,
        "links_upserted": summary.links_upserted,
        "smart_transitions": summary.smart_transitions,
        "failed_transitions": summary.failed_transitions,
        "matched_issue_keys": summary.matched_issue_keys,
    }))
    .into_response())
}

pub async fn gitlab(integration: DevIntegration, request: Request) -> laravel::Result<Response> {
    if integration.provider != DevProvider::Gitlab || !integration.is_active {
        return Err(laravel::abort(404));
    }

    organization_lifecycle::abort_unless_active(integration.organization_id).await?;

    let token_header = request.header("x-gitlab-token");
    if !verify_gitlab_token(&integration.webhook_secret, token_header) {
        return Ok((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Invalid GitLab webhook token." })),
        )
            .into_response());
    }

    let raw_body = request.content().or_abort(400)?;
    let event_name = request.header("x-gitlab-event").unwrap_or("Push Hook");
    let payload: Value = serde_json::from_slice(raw_body).map_err(|_| laravel::abort(400))?;
    let summary = process_gitlab_webhook(&integration, event_name, &payload).await?;

    Ok(Json(json!({
        "ok": true,
        "provider": "gitlab",
        "event": event_name,
        "links_upserted": summary.links_upserted,
        "smart_transitions": summary.smart_transitions,
        "failed_transitions": summary.failed_transitions,
        "matched_issue_keys": summary.matched_issue_keys,
    }))
    .into_response())
}
