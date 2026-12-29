use compasify_core::services::organization_lifecycle;
use integration_gitlab::{
    AlertProviderKind, CiProviderKind, verify_gitlab_token as verify_gl_headers, verify_hmac_sha256_or_bearer,
    verify_sentry_signature,
};
use integration_mail_ingest::parse_inbound_mail_webhook;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{ChatConnection, CiAlertReceiver, GitLabInstance, MailIngestConfig};
use crate::services::enterprise_integrations::{
    ChatOpsService, GitLabService, MailIngestOutcome, MailIngestService, decrypt_enterprise_secret,
};

fn collect_headers(request: &Request) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for name in [
        "content-type",
        "authorization",
        "x-gitlab-token",
        "x-gitlab-event",
        "x-hub-signature-256",
        "x-signature-256",
        "x-webhook-signature",
        "x-webhook-token",
        "x-jenkins-token",
        "x-api-key",
        "sentry-hook-signature",
        "x-slack-signature",
        "x-slack-request-timestamp",
        "x-mattermost-token",
        "x-signature-ed25519",
        "x-signature-timestamp",
        "x-mail-provider",
        "x-webhook-provider",
    ] {
        if let Some(val) = request.header(name) {
            out.push((name.to_owned(), val.to_owned()));
        }
    }
    out
}

fn unauthorized_json(msg: &str) -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({ "message": msg }))).into_response()
}

pub async fn gitlab_instance_webhook(Params(instance_id): Params<u64>, request: Request) -> laravel::Result<Response> {
    let mut instance = GitLabInstance::find(instance_id).await?.or_abort(404)?;
    if !instance.is_active {
        return Err(laravel::abort(404));
    }
    organization_lifecycle::abort_unless_active(instance.organization_id).await?;
    let Some(secret) = decrypt_enterprise_secret(
        instance.organization_id,
        "gitlab_webhook_secret",
        instance.webhook_secret_ciphertext.as_deref(),
    )?
    .filter(|s| !s.is_empty()) else {
        return Ok(unauthorized_json("GitLab webhook secret is not configured."));
    };

    let headers = collect_headers(&request);
    if !verify_gl_headers(&secret, request.header("x-gitlab-token")) {
        return Ok(unauthorized_json("Invalid GitLab webhook token."));
    }

    let raw_body = request.content().or_abort(400)?.to_vec();
    let summary = GitLabService::process_instance_webhook(&mut instance, &headers, &raw_body).await?;
    Ok(Json(summary).into_response())
}

pub async fn ci_webhook(
    Params((provider, token)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let receiver = CiAlertReceiver::first_where(
        CiAlertReceiver::endpoint_token.eq(&token)
            & CiAlertReceiver::kind.eq("ci")
            & CiAlertReceiver::is_active.eq(true),
    )
    .await?
    .or_abort(404)?;
    organization_lifecycle::abort_unless_active(receiver.organization_id).await?;

    if CiProviderKind::from_slug(&receiver.provider) != CiProviderKind::from_slug(&provider) {
        return Err(laravel::abort(404));
    }

    let Some(secret) = decrypt_enterprise_secret(
        receiver.organization_id,
        "ci_alert_secret",
        receiver.secret_ciphertext.as_deref(),
    )?
    .filter(|s| !s.is_empty()) else {
        return Ok(unauthorized_json("CI receiver webhook secret is not configured."));
    };

    let headers = collect_headers(&request);
    let raw_body = request.content().or_abort(400)?.to_vec();
    if !verify_hmac_sha256_or_bearer(&secret, &headers, &raw_body) {
        return Ok(unauthorized_json("Invalid CI webhook signature or bearer token."));
    }

    let result = GitLabService::process_ci_webhook(&receiver, &headers, &raw_body).await?;
    Ok(Json(result).into_response())
}

pub async fn alert_webhook(
    Params((provider, token)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let receiver = CiAlertReceiver::first_where(
        CiAlertReceiver::endpoint_token.eq(&token)
            & CiAlertReceiver::kind.eq("alert")
            & CiAlertReceiver::is_active.eq(true),
    )
    .await?
    .or_abort(404)?;
    organization_lifecycle::abort_unless_active(receiver.organization_id).await?;

    let alert_kind = AlertProviderKind::from_slug(&provider);
    if AlertProviderKind::from_slug(&receiver.provider) != alert_kind {
        return Err(laravel::abort(404));
    }

    let Some(secret) = decrypt_enterprise_secret(
        receiver.organization_id,
        "ci_alert_secret",
        receiver.secret_ciphertext.as_deref(),
    )?
    .filter(|s| !s.is_empty()) else {
        return Ok(unauthorized_json("Alert receiver webhook secret is not configured."));
    };

    let headers = collect_headers(&request);
    let raw_body = request.content().or_abort(400)?.to_vec();

    let sig_valid = if alert_kind == AlertProviderKind::Sentry {
        verify_sentry_signature(&secret, request.header("sentry-hook-signature"), &raw_body)
            || verify_hmac_sha256_or_bearer(&secret, &headers, &raw_body)
    } else {
        verify_hmac_sha256_or_bearer(&secret, &headers, &raw_body)
    };
    if !sig_valid {
        return Ok(unauthorized_json("Invalid alert webhook signature or token."));
    }

    let results = GitLabService::process_alert_webhook(&receiver, &headers, &raw_body).await?;
    Ok(Json(json!({ "ok": true, "results": results })).into_response())
}

async fn load_verified_chat_connection(
    provider: &str,
    connection_id: u64,
    request: &Request,
) -> Result<(ChatConnection, Vec<(String, String)>, Vec<u8>), Response> {
    let conn =
        match ChatConnection::first_where(ChatConnection::id.eq(connection_id) & ChatConnection::is_active.eq(true))
            .await
        {
            Ok(Some(c)) if c.platform.eq_ignore_ascii_case(provider.trim()) => c,
            _ => return Err(laravel::abort(404).into_response()),
        };
    if let Err(error) = organization_lifecycle::abort_unless_active(conn.organization_id).await {
        return Err(error.into_response());
    }

    let headers = collect_headers(request);
    let raw_body = match request.content() {
        Some(bytes) => bytes.to_vec(),
        None => return Err(laravel::abort(400).into_response()),
    };

    if !ChatOpsService::verify_connection_webhook(&conn, &headers, &raw_body) {
        return Err(unauthorized_json("Invalid ChatOps webhook signature."));
    }

    Ok((conn, headers, raw_body))
}

pub async fn chat_commands(
    Params((provider, connection_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let (conn, headers, raw_body) = match load_verified_chat_connection(&provider, connection_id, &request).await {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let resp = ChatOpsService::handle_slash_command(&conn, &headers, &raw_body).await?;
    Ok(Json(resp).into_response())
}

pub async fn chat_interactions(
    Params((provider, connection_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let (conn, _headers, raw_body) = match load_verified_chat_connection(&provider, connection_id, &request).await {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let resp = ChatOpsService::handle_interaction(&conn, &raw_body).await?;
    Ok(Json(resp).into_response())
}

pub async fn chat_events(
    Params((provider, connection_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let (conn, _headers, raw_body) = match load_verified_chat_connection(&provider, connection_id, &request).await {
        Ok(v) => v,
        Err(resp) => return Ok(resp),
    };
    let resp = ChatOpsService::handle_events(&conn, &raw_body).await?;
    Ok(Json(resp).into_response())
}

pub async fn mail_webhook(Params(token): Params<String>, request: Request) -> laravel::Result<Response> {
    let cfg = MailIngestConfig::first_where(
        MailIngestConfig::webhook_token.eq(&token) & MailIngestConfig::is_active.eq(true),
    )
    .await?
    .or_abort(404)?;
    organization_lifecycle::abort_unless_active(cfg.organization_id).await?;

    let Some(secret) = decrypt_enterprise_secret(
        cfg.organization_id,
        "mail_webhook_secret",
        cfg.webhook_secret_ciphertext.as_deref(),
    )?
    .filter(|s| !s.is_empty()) else {
        return Ok(unauthorized_json("Mail ingest webhook secret is not configured."));
    };

    let headers = collect_headers(&request);
    let raw_body = request.content().or_abort(400)?.to_vec();
    if !verify_hmac_sha256_or_bearer(&secret, &headers, &raw_body) {
        return Ok(unauthorized_json("Invalid inbound mail webhook signature or token."));
    }

    let parsed = parse_inbound_mail_webhook(&headers, &raw_body).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let outcome = MailIngestService::ingest_parsed_email(&cfg, parsed).await?;
    let body = match outcome {
        MailIngestOutcome::CreatedIssue(id) => json!({ "ok": true, "action": "created_issue", "issue_id": id }),
        MailIngestOutcome::CreatedComment(id) => json!({ "ok": true, "action": "created_comment", "comment_id": id }),
        MailIngestOutcome::DuplicateSkipped => json!({ "ok": true, "action": "duplicate_skipped" }),
    };
    Ok(Json(body).into_response())
}
