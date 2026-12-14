use laravel::cache;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::http::guards::VerifiedAgent;
use crate::models::User;
use crate::services::audit_logger::AuditLogger;
use crate::support::provenance::{self, ActorType};
use serde_json::json;

#[middleware]
pub async fn attach_correlation(mut request: Request, next: Next) -> laravel::Result<Response> {
    let id = correlation_id(&request);
    provenance::set_correlation_id(&id);
    let verified = VerifiedAgent::default();
    request.extensions_mut().insert(verified.clone());
    let route = request.current_route().map(|r| r.uri().to_owned());
    let method = request.method().to_string();
    let response = next.run(request).await;
    let status = super::api_rate_limit::operation_status(&response);
    if (400..500).contains(&status)
        && let Some(agent) = verified.account()
    {
        // Only server-defined buckets: rotating paths, methods and correlation
        // IDs must not increase audit writes before the request limiter.
        let sample = if status == 429 {
            Some("throttle")
        } else {
            verified.guard_denial()
        };
        if let Some(bucket) = sample {
            let admitted = cache::add(
                &format!("agent:denial-audit:{}:{}:{bucket}", agent.organization_id, agent.id),
                true,
                60.seconds(),
            )
            .await
            .unwrap_or_else(|_| {
                tracing::warn!(bucket, "Could not reserve agent denial audit sample");
                false
            });
            if !admitted {
                return Ok(response.with_header("x-correlation-id", id));
            }
        }
        // Never persist the raw path, query, headers, body or rejection message.
        if AuditLogger::record_with_provenance(
            agent.organization_id,
            Some(agent.user_id),
            ActorType::Agent,
            Some(&id),
            "agents",
            "agent.request_denied",
            Some("agent_account"),
            Some(agent.id),
            "Rejected verified agent API request",
            json!({"project_id":agent.project_id,"method":method,"route":route,"status":status,"sample_bucket":sample}),
            None,
        )
        .await
        .is_err()
        {
            // A failed denial audit must not replace the rejection or expose DB details.
            tracing::warn!(agent_id = agent.id, status, "Could not record agent denial");
        }
    }
    Ok(response.with_header("x-correlation-id", id))
}

#[middleware]
pub async fn attach_authenticated_provenance(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if !user.is_agent() {
        provenance::set(ActorType::Human, provenance::ensure_correlation_id(), None);
        return Ok(next
            .run(request)
            .await
            .with_header("x-actor-type", ActorType::Human.as_str()));
    }
    let agent = request
        .extension::<VerifiedAgent>()
        .and_then(VerifiedAgent::account)
        .filter(|a| a.user_id == user.id)
        .or_abort(401)?;
    let route = request.current_route().or_abort(403)?.uri().to_owned();
    let method = request.method().to_string();
    provenance::set(ActorType::Agent, provenance::ensure_correlation_id(), None);
    AuditLogger::record(
        agent.organization_id,
        Some(user.id),
        "agents",
        "agent.request",
        Some("agent_account"),
        Some(agent.id),
        "Authenticated agent API request",
        json!({"project_id":agent.project_id, "method":method,"route":route}),
        None,
    )
    .await?;
    Ok(next
        .run(request)
        .await
        .with_header("x-actor-type", ActorType::Agent.as_str())
        .with_header("cache-control", "private, no-store"))
}

#[middleware]
pub async fn attach_api_provenance(request: Request, next: Next) -> Response {
    with_provenance(request, next, ActorType::Human).await
}

fn correlation_id(request: &Request) -> String {
    request
        .header("x-correlation-id")
        .and_then(provenance::sanitize_correlation_id)
        .filter(|id| {
            !["jca_", "jco_", "jc_", "jcr_", "runline_"]
                .iter()
                .any(|prefix| id.contains(prefix))
        })
        .unwrap_or_else(provenance::generate_correlation_id)
}

async fn with_provenance(request: Request, next: Next, actor_type: ActorType) -> Response {
    let correlation_id = correlation_id(&request);
    provenance::set(actor_type, correlation_id.clone(), None);

    let response = next.run(request).await;
    response
        .with_header("x-correlation-id", correlation_id)
        .with_header("x-actor-type", actor_type.as_str())
}
