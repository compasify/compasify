use std::time::Duration;

use laravel::auth::Access;
use laravel::db::{self, AssertSqlSafe};
use laravel::http::sse::{Event, EventStream};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::guards::{TokenScopeContext, VerifiedAgent};
use crate::models::{
    AgentAccount, AgentDelivery, AgentSubscription, Issue, IssuePolicy, Page, PagePolicy, PersonalApiToken, Project,
    ProjectPolicy, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::issue_security::IssueSecurityService;

async fn consumer<'a>(user: &User, request: &'a Request) -> laravel::Result<(&'a AgentAccount, Project)> {
    let agent = request
        .extension::<VerifiedAgent>()
        .and_then(VerifiedAgent::account)
        .filter(|a| user.is_agent() && a.user_id == user.id)
        .or_abort(403)?;
    let scope = request.extension::<TokenScopeContext>().or_abort(403)?;
    laravel::abort_unless(
        scope.token_id == agent.token_id
            && scope.project_ids.as_deref() == Some(&[agent.project_id][..])
            && ["read:issues", "work:events"]
                .iter()
                .all(|required| scope.scopes.iter().any(|s| s == *required)),
        403,
    )?;
    let project = Project::find(agent.project_id)
        .await?
        .filter(|p| p.organization_id == agent.organization_id && p.archived_at.is_none())
        .or_abort(403)?;
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::work_on_issues, &project).await?;
    Ok((agent, project))
}

fn require_scope(request: &Request, required: &str) -> laravel::Result<()> {
    let scope = request.extension::<TokenScopeContext>().or_abort(403)?;
    laravel::abort_unless(scope.scopes.iter().any(|s| s == required), 403)?;
    Ok(())
}

pub async fn subscriptions(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let (agent, _) = consumer(&user, &request).await?;
    let rows = AgentSubscription::query()
        .filter(AgentSubscription::agent_account_id.eq(agent.id))
        .order_by(AgentSubscription::event_kind.asc())
        .get()
        .await?;
    Ok(Json(
        json!({"subscriptions":rows.into_iter().map(|s| s.event_kind).collect::<Vec<_>>()}),
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct SubscriptionInput {
    pub event_kind: String,
    pub enabled: bool,
}

pub async fn subscribe(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<SubscriptionInput>,
) -> laravel::Result<Json<Value>> {
    let (input, request) = form.into_parts();
    let (agent, _) = consumer(&user, &request).await?;
    let kind = input.event_kind.as_str();
    laravel::abort_unless(AgentDelivery::ALL_EVENT_KINDS.contains(&kind), 422)?;
    let account = agent.id as i64;
    db::transaction(async |_| {
        let now = laravel::now();
        if input.enabled {
            db::query!(
                "INSERT INTO agent_subscriptions (agent_account_id, event_kind, created_at, updated_at)
                VALUES ({account}, {kind}, {now}, {now}) ON CONFLICT (agent_account_id, event_kind) DO NOTHING"
            )
            .insert()
            .await?;
        } else {
            #[cfg(feature = "agent-runtime")]
            {
                db::query!("SELECT id FROM agent_accounts WHERE id = {account} FOR UPDATE")
                    .scalar::<i64>()
                    .await?
                    .or_abort(403)?;
                if let Some(subscription) = db::query!(
                    "SELECT id FROM agent_subscriptions WHERE agent_account_id = {account} AND event_kind = {kind}"
                )
                .scalar::<i64>()
                .await?
                {
                    crate::actions::agent_continuations::invalidate(agent.id, Some(subscription), user.id).await?;
                }
            }
            db::query!("DELETE FROM agent_subscriptions WHERE agent_account_id = {account} AND event_kind = {kind}")
                .delete()
                .await?;
        }
        let result = json!({"event_kind":kind,"enabled":input.enabled});
        audit(agent, "agent.subscription_set", result.clone()).await?;
        Ok(Json(result))
    })
    .await
}

// Older assignment cycles must not revive when an issue returns to the same agent.
const ELIGIBLE: &str = "s.agent_account_id = $1 AND i.organization_id = $2 AND i.project_id = $3
    AND i.assignee_id = $4 AND i.archived_at IS NULL AND i.deleted_at IS NULL
    AND NOT EXISTS (SELECT 1 FROM issue_activities later WHERE later.issue_id = i.id
        AND later.field_name = 'assignee_id' AND later.id > d.issue_activity_id)";

#[derive(db::FromRow)]
struct IssueReadyRow {
    delivery_id: i64,
    event_kind: String,
    issue_key: String,
    attempts: i32,
    available_at: Timestamp,
}

#[derive(db::FromRow)]
struct SignalReadyRow {
    delivery_id: i64,
    event_kind: String,
    issue_id: Option<i64>,
    issue_key: Option<String>,
    page_id: Option<i64>,
    payload_json: Value,
    attempts: i32,
    available_at: Timestamp,
}

#[derive(serde::Serialize)]
struct ReadyEvent {
    delivery_id: i64,
    event_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    issue_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    payload: Option<Value>,
    attempts: i32,
}

async fn ready_events_for_agent(
    user: &User,
    agent: &AgentAccount,
    project: &Project,
) -> laravel::Result<Vec<ReadyEvent>> {
    let mut next = 6;
    let (security, binds) = IssueSecurityService::sql_filter_for_user(
        user.id,
        agent.organization_id,
        std::slice::from_ref(project),
        &mut next,
    )
    .await?;
    let now = laravel::now().timestamp();
    let sql = format!(
        "SELECT d.id AS delivery_id, s.event_kind, i.key AS issue_key, d.attempts, d.available_at
        FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
        JOIN issues i ON i.id = d.issue_id WHERE {ELIGIBLE} AND d.acked_at IS NULL AND d.terminal_at IS NULL
        AND d.parked_run_id IS NULL AND (d.attempts::bigint - d.attempt_base) < d.attempt_cap
        AND d.available_at <= $5
        AND NOT EXISTS (SELECT 1 FROM agent_runner_bindings b WHERE b.subscription_id=d.agent_subscription_id AND b.enabled)
        AND NOT EXISTS (SELECT 1 FROM agent_runner_steps r WHERE r.delivery_id=d.id)
        AND {security} ORDER BY d.available_at, d.id LIMIT 25"
    );
    let conn = db::default_connection()?;
    let mut query = conn
        .query(AssertSqlSafe(sql))
        .bind(agent.id as i64)
        .bind(agent.organization_id as i64)
        .bind(agent.project_id as i64)
        .bind(user.id as i64)
        .bind(now);
    for value in binds {
        query = query.bind(value);
    }
    let issue_rows = query.select_as::<IssueReadyRow>().await?;

    let account_id = agent.id as i64;
    let org_id = agent.organization_id as i64;
    let project_id = agent.project_id as i64;
    let signal_rows = db::query!(
        "SELECT d.id AS delivery_id, d.event_kind, d.issue_id, i.key AS issue_key, d.page_id,
                d.payload_json, d.attempts, d.available_at
         FROM agent_signal_deliveries d
         JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
         LEFT JOIN issues i ON i.id = d.issue_id
         WHERE s.agent_account_id = {account_id}
           AND d.organization_id = {org_id}
           AND d.project_id = {project_id}
           AND d.acked_at IS NULL
           AND d.terminal_at IS NULL
           AND d.attempts < d.attempt_cap
           AND d.available_at <= {now}
         ORDER BY d.available_at, d.id
         LIMIT 50"
    )
    .select_as::<SignalReadyRow>()
    .await?;

    let mut merged: Vec<(Timestamp, ReadyEvent)> = Vec::with_capacity(issue_rows.len() + signal_rows.len());
    for row in issue_rows {
        merged.push((
            row.available_at,
            ReadyEvent {
                delivery_id: row.delivery_id,
                event_kind: row.event_kind,
                issue_key: Some(row.issue_key),
                page_id: None,
                payload: None,
                attempts: row.attempts,
            },
        ));
    }

    for row in signal_rows {
        if let Some(iid) = row.issue_id {
            let Some(issue) = Issue::find(iid as u64).await? else {
                continue;
            };
            if issue.deleted_at.is_some()
                || issue.archived_at.is_some()
                || issue.project_id != agent.project_id
                || issue.organization_id != agent.organization_id
                || IssuePolicy::view(user, &issue).await? != Access::allow()
            {
                continue;
            }
        }
        if let Some(pid) = row.page_id {
            let Some(page) = Page::find(pid as u64).await? else {
                continue;
            };
            if page.deleted_at.is_some()
                || page.organization_id != agent.organization_id
                || PagePolicy::view(user, &page).await? != Access::allow()
            {
                continue;
            }
        }
        merged.push((
            row.available_at,
            ReadyEvent {
                delivery_id: row.delivery_id,
                event_kind: row.event_kind,
                issue_key: row.issue_key,
                page_id: row.page_id.map(|id| id as u64),
                payload: Some(row.payload_json),
                attempts: row.attempts,
            },
        ));
    }

    merged.sort_by_key(|(at, ev)| (*at, ev.delivery_id));
    merged.truncate(25);
    Ok(merged.into_iter().map(|(_, ev)| ev).collect())
}

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let (agent, project) = consumer(&user, &request).await?;
    let rows = ready_events_for_agent(&user, agent, &project).await?;
    Ok(Json(json!({"data": rows})))
}

fn query_param(request: &Request, key: &str) -> Option<String> {
    let query = request.uri().query()?;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(v.to_owned());
        }
    }
    None
}

pub async fn stream(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<EventStream> {
    let (agent, project) = consumer(&user, &request).await?;
    let agent = agent.clone();
    let last_event_id = request
        .header("last-event-id")
        .and_then(|v| v.trim().parse::<i64>().ok())
        .or_else(|| query_param(&request, "last_event_id").and_then(|v| v.parse::<i64>().ok()))
        .unwrap_or(0);
    let once = query_param(&request, "once")
        .map(|v| matches!(v.as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);

    Ok(EventStream::channel(async move |sse| {
        let mut cursor = last_event_id;
        let max_ticks = if once { 1 } else { 600 };
        for tick in 0..max_ticks {
            if tick > 0 {
                let Some(fresh) = AgentAccount::find(agent.id).await? else {
                    break;
                };
                if fresh.revoked_at.is_some() || fresh.token_id != agent.token_id {
                    break;
                }
            }
            let events = ready_events_for_agent(&user, &agent, &project).await?;
            for ev in events {
                if ev.delivery_id <= cursor {
                    continue;
                }
                cursor = ev.delivery_id;
                let event = Event::new(ev.event_kind.clone(), Json(ev)).id(cursor.to_string());
                sse.send(event).await?;
            }
            if once {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1500)).await;
        }
        Ok(())
    })
    .without_end_event()
    .keep_alive(15.seconds())
    .with_header("cache-control", "private, no-cache, no-store"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ClaimInput {
    pub delivery_id: i64,
    pub attempts: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SettleInput {
    pub delivery_id: i64,
    pub receipt: String,
    pub outcome: String,
}

#[derive(db::FromRow)]
struct SignalDeliveryRow {
    id: i64,
    issue_id: Option<i64>,
    page_id: Option<i64>,
    attempts: i32,
    attempt_cap: i32,
    available_at: Timestamp,
    receipt_hash: Option<String>,
    acked_at: Option<Timestamp>,
    terminal_at: Option<i64>,
}

pub async fn claim(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<ClaimInput>,
) -> laravel::Result<Json<Value>> {
    let (input, request) = form.into_parts();
    let (agent, _) = consumer(&user, &request).await?;
    let delivery_id = input.delivery_id;
    let response = db::transaction(async |_| {
        let is_signal = db::query!("SELECT EXISTS (SELECT 1 FROM agent_signal_deliveries WHERE id = {delivery_id})")
            .scalar::<bool>()
            .await?
            == Some(true);
        if is_signal {
            return claim_signal(&user, agent, &input).await;
        }
        let mut row = lock_delivery(&user, agent, input.delivery_id).await?;
        let now: Timestamp = laravel::now().into();
        laravel::abort_unless(
            row.acked_at.is_none()
                && row.terminal_at.is_none()
                && row.parked_run_id.is_none()
                && row.available_at <= now,
            409,
        )?;
        // A disabled worker or a build without the runner must not transfer
        // a previously reserved provider step to an external consumer.
        let subscription = row.agent_subscription_id as i64;
        let delivery = row.id as i64;
        let runner_owned = db::query!(
            "SELECT EXISTS (SELECT 1 FROM agent_runner_bindings WHERE subscription_id = {subscription} AND enabled)
                     OR EXISTS (SELECT 1 FROM agent_runner_steps WHERE delivery_id = {delivery})"
        )
        .scalar::<bool>()
        .await?;
        laravel::abort_unless(runner_owned == Some(false), 409)?;
        // Commit the terminal tombstone before returning the conflict to the client.
        if row.exhausted() {
            row.dead_letter("attempts_exhausted", now).await?;
            return Ok(None);
        }
        laravel::abort_unless(row.attempts == input.attempts, 409)?;
        crate::services::agent_limits::admit_consumer(agent.project_id, agent.id).await?;
        let receipt = format!("jcr_{}", laravel::str::random(48));
        let digest = hex::encode(Sha256::digest(receipt.as_bytes()));
        let attempts = row.attempts.checked_add(1).ok_or_else(|| laravel::abort(409))?;
        update!(row {
            receipt_hash: Some(digest),
            attempts,
            available_at: now + 120.seconds()
        })
        .await?;
        audit(
            agent,
            "agent.delivery_claimed",
            json!({"delivery_id":row.id,"attempts":attempts}),
        )
        .await?;
        Ok(Some(Json(
            json!({"delivery_id":row.id,"receipt":receipt,"attempts":attempts,"expires_at":row.available_at}),
        )))
    })
    .await?;
    response.ok_or_else(|| laravel::abort_with(409, "Delivery attempts exhausted."))
}

pub async fn settle(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<SettleInput>,
) -> laravel::Result<Json<Value>> {
    let (input, request) = form.into_parts();
    let (agent, _) = consumer(&user, &request).await?;
    laravel::abort_unless(
        matches!(input.outcome.as_str(), "ack" | "retry") && input.receipt.len() == 52,
        422,
    )?;
    let delivery_id = input.delivery_id;
    let response = db::transaction(async |_| {
        let is_signal = db::query!("SELECT EXISTS (SELECT 1 FROM agent_signal_deliveries WHERE id = {delivery_id})")
            .scalar::<bool>()
            .await?
            == Some(true);
        if is_signal {
            return settle_signal(&user, agent, &input).await;
        }
        let mut row = lock_delivery(&user, agent, input.delivery_id).await?;
        let digest = hex::encode(Sha256::digest(input.receipt.as_bytes()));
        laravel::abort_unless(
            row.receipt_hash.as_deref() == Some(digest.as_str())
                && row.terminal_at.is_none()
                && row.parked_run_id.is_none(),
            409,
        )?;
        let ack = input.outcome == "ack";
        let result = json!({"delivery_id":row.id,"outcome":input.outcome});
        if row.acked_at.is_some() {
            laravel::abort_unless(ack, 409)?;
            return Ok(Some(Json(result)));
        }
        let now: Timestamp = laravel::now().into();
        if row.exhausted() && (row.available_at <= now || !ack) {
            let reason = if row.available_at <= now {
                "attempts_exhausted"
            } else {
                "last_retry"
            };
            row.dead_letter(reason, now).await?;
            return Ok(None);
        }
        laravel::abort_unless(row.available_at > now, 409)?;
        if ack {
            {
                let id = row.id as i64;
                // A runtime delivery settles only with its committed command result
                // or by an explicit cancellation/checkpoint, not by a legacy ack.
                let bound = db::query!("SELECT id FROM agent_runs WHERE delivery_id = {id} AND state = 'running'")
                    .scalar::<i64>()
                    .await?
                    .is_some();
                laravel::abort_unless(!bound, 409)?;
            }
            update!(row { acked_at: Some(now) }).await?;
        } else {
            update!(row {
                receipt_hash: None,
                available_at: now + 30.seconds()
            })
            .await?;
        }
        audit(
            agent,
            if ack {
                "agent.delivery_acked"
            } else {
                "agent.delivery_retried"
            },
            result.clone(),
        )
        .await?;
        Ok(Some(Json(result)))
    })
    .await?;
    response.ok_or_else(|| laravel::abort_with(409, "Delivery attempts exhausted."))
}

async fn claim_signal(user: &User, agent: &AgentAccount, input: &ClaimInput) -> laravel::Result<Option<Json<Value>>> {
    let row = lock_signal_delivery(user, agent, input.delivery_id).await?;
    let now: Timestamp = laravel::now().into();
    laravel::abort_unless(
        row.acked_at.is_none() && row.terminal_at.is_none() && row.available_at <= now,
        409,
    )?;
    let id = row.id;
    if row.attempt_cap <= 0 || row.attempts >= row.attempt_cap {
        let at = now.as_second();
        db::query!(
            "UPDATE agent_signal_deliveries
             SET terminal_at = {at}, terminal_reason = 'attempts_exhausted', receipt_hash = NULL, updated_at = {now}
             WHERE id = {id} AND terminal_at IS NULL AND acked_at IS NULL"
        )
        .update()
        .await?;
        return Ok(None);
    }
    laravel::abort_unless(row.attempts == input.attempts, 409)?;
    crate::services::agent_limits::admit_consumer(agent.project_id, agent.id).await?;
    let receipt = format!("jcr_{}", laravel::str::random(48));
    let digest = hex::encode(Sha256::digest(receipt.as_bytes()));
    let attempts = row.attempts.checked_add(1).ok_or_else(|| laravel::abort(409))?;
    let expires_at = now + 120.seconds();
    db::query!(
        "UPDATE agent_signal_deliveries
         SET receipt_hash = {digest}, attempts = {attempts}, available_at = {expires_at}, updated_at = {now}
         WHERE id = {id}"
    )
    .update()
    .await?;
    audit(
        agent,
        "agent.delivery_claimed",
        json!({"delivery_id": id, "attempts": attempts}),
    )
    .await?;
    Ok(Some(Json(
        json!({"delivery_id": id, "receipt": receipt, "attempts": attempts, "expires_at": expires_at}),
    )))
}

async fn settle_signal(user: &User, agent: &AgentAccount, input: &SettleInput) -> laravel::Result<Option<Json<Value>>> {
    let row = lock_signal_delivery(user, agent, input.delivery_id).await?;
    let digest = hex::encode(Sha256::digest(input.receipt.as_bytes()));
    laravel::abort_unless(
        row.receipt_hash.as_deref() == Some(digest.as_str()) && row.terminal_at.is_none(),
        409,
    )?;
    let ack = input.outcome == "ack";
    let id = row.id;
    let result = json!({"delivery_id": id, "outcome": input.outcome});
    if row.acked_at.is_some() {
        laravel::abort_unless(ack, 409)?;
        return Ok(Some(Json(result)));
    }
    let now: Timestamp = laravel::now().into();
    let exhausted = row.attempt_cap <= 0 || row.attempts >= row.attempt_cap;
    if exhausted && (row.available_at <= now || !ack) {
        let reason = if row.available_at <= now {
            "attempts_exhausted"
        } else {
            "last_retry"
        };
        let at = now.as_second();
        db::query!(
            "UPDATE agent_signal_deliveries
             SET terminal_at = {at}, terminal_reason = {reason}, receipt_hash = NULL, updated_at = {now}
             WHERE id = {id} AND terminal_at IS NULL AND acked_at IS NULL"
        )
        .update()
        .await?;
        return Ok(None);
    }
    laravel::abort_unless(row.available_at > now, 409)?;
    if ack {
        db::query!("UPDATE agent_signal_deliveries SET acked_at = {now}, updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
    } else {
        let next_at = now + 30.seconds();
        db::query!(
            "UPDATE agent_signal_deliveries SET receipt_hash = NULL, available_at = {next_at}, updated_at = {now} WHERE id = {id}"
        )
        .update()
        .await?;
    }
    audit(
        agent,
        if ack {
            "agent.delivery_acked"
        } else {
            "agent.delivery_retried"
        },
        result.clone(),
    )
    .await?;
    Ok(Some(Json(result)))
}

async fn lock_signal_delivery(user: &User, agent: &AgentAccount, id: i64) -> laravel::Result<SignalDeliveryRow> {
    let account = agent.id as i64;
    let org = agent.organization_id as i64;
    let project = agent.project_id as i64;
    let fresh_agent = db::query!("SELECT * FROM agent_accounts WHERE id = {account} FOR UPDATE")
        .select_one_as::<AgentAccount>()
        .await?
        .or_abort(403)?;
    laravel::abort_unless(fresh_agent.token_id == agent.token_id, 403)?;
    let credential_id = fresh_agent.token_id.or_abort(403)? as i64;
    let token = db::query!("SELECT * FROM personal_api_tokens WHERE id = {credential_id} FOR UPDATE")
        .select_one_as::<PersonalApiToken>()
        .await?
        .or_abort(403)?;
    let fresh_user = User::find(user.id).await?.or_abort(403)?;
    laravel::abort_unless(
        token.expires_at.is_some_and(|expiry| !expiry.is_past())
            && ["read:issues", "work:events"]
                .iter()
                .all(|required| token.scopes.0.iter().any(|scope| scope == *required))
            && fresh_agent.accepts(&fresh_user, &token).await?,
        403,
    )?;

    let row = db::query!(
        "SELECT d.id, d.issue_id, d.page_id, d.attempts, d.attempt_cap, d.available_at,
                d.receipt_hash, d.acked_at, d.terminal_at
         FROM agent_signal_deliveries d
         JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
         WHERE d.id = {id} AND s.agent_account_id = {account}
           AND d.organization_id = {org} AND d.project_id = {project}
         FOR UPDATE OF d"
    )
    .select_one_as::<SignalDeliveryRow>()
    .await?
    .or_abort(404)?;

    if let Some(iid) = row.issue_id {
        let issue = Issue::find(iid as u64).await?.or_abort(404)?;
        laravel::abort_unless(
            issue.deleted_at.is_none()
                && issue.archived_at.is_none()
                && issue.project_id == agent.project_id
                && issue.organization_id == agent.organization_id,
            404,
        )?;
        fresh_user.authorize(IssuePolicy::view, &issue).await?;
    }
    if let Some(pid) = row.page_id {
        let page = Page::find(pid as u64).await?.or_abort(404)?;
        laravel::abort_unless(
            page.deleted_at.is_none() && page.organization_id == agent.organization_id,
            404,
        )?;
        fresh_user.authorize(PagePolicy::view, &page).await?;
    }
    Ok(row)
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpsertWebhookInput {
    pub url: String,
    pub secret: Option<String>,
    pub enabled: Option<bool>,
}

pub async fn webhook_show(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let (agent, _) = consumer(&user, &request).await?;
    let webhook = crate::actions::agent_webhooks::get_for_agent(agent).await?;
    Ok(Json(json!({ "webhook": webhook })))
}

pub async fn webhook_upsert(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<UpsertWebhookInput>,
) -> laravel::Result<Json<Value>> {
    let (input, request) = form.into_parts();
    let (agent, _) = consumer(&user, &request).await?;
    require_scope(&request, "write:projects")?;
    let dto = crate::actions::agent_webhooks::upsert_for_agent(
        agent,
        user.id,
        &input.url,
        input.secret.as_deref(),
        None,
        input.enabled.unwrap_or(true),
    )
    .await?;
    Ok(Json(json!({ "webhook": dto })))
}

pub async fn webhook_destroy(
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let (agent, _) = consumer(&user, &request).await?;
    require_scope(&request, "write:projects")?;
    crate::actions::agent_webhooks::delete_for_agent(agent, user.id).await?;
    Ok(Json(json!({ "deleted": true })))
}

pub async fn webhook_test(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let (agent, _) = consumer(&user, &request).await?;
    require_scope(&request, "write:projects")?;
    let outcome = crate::actions::agent_webhooks::test_for_agent(agent).await?;
    Ok(Json(json!(outcome)))
}

async fn lock_delivery(user: &User, agent: &AgentAccount, id: i64) -> laravel::Result<AgentDelivery> {
    // Match parent-before-child order used by issue writes and cascading deletes.
    // Re-evaluate the assignment epoch in a new statement after any lock wait.
    let account = agent.id as i64;
    let project = agent.project_id as i64;
    let assignee = user.id as i64;
    let issue = db::query!(
        "SELECT i.* FROM issues i JOIN agent_deliveries d ON d.issue_id = i.id
        JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
        WHERE d.id = {id} AND s.agent_account_id = {account} AND i.project_id = {project}
        AND i.assignee_id = {assignee} FOR UPDATE OF i"
    )
    .select_one_as::<Issue>()
    .await?
    .or_abort(404)?;
    let fresh_agent = db::query!("SELECT * FROM agent_accounts WHERE id = {account} FOR UPDATE")
        .select_one_as::<AgentAccount>()
        .await?
        .or_abort(403)?;
    laravel::abort_unless(fresh_agent.token_id == agent.token_id, 403)?;
    let credential_id = fresh_agent.token_id.or_abort(403)? as i64;
    let token = db::query!("SELECT * FROM personal_api_tokens WHERE id = {credential_id} FOR UPDATE")
        .select_one_as::<PersonalApiToken>()
        .await?
        .or_abort(403)?;
    let fresh_user = User::find(user.id).await?.or_abort(403)?;
    laravel::abort_unless(
        token.expires_at.is_some_and(|expiry| !expiry.is_past())
            && ["read:issues", "work:events"]
                .iter()
                .all(|required| token.scopes.0.iter().any(|scope| scope == *required))
            && fresh_agent.accepts(&fresh_user, &token).await?,
        403,
    )?;
    fresh_user.authorize(IssuePolicy::view, &issue).await?;
    fresh_user.authorize(IssuePolicy::work, &issue).await?;
    let sql = format!(
        "SELECT d.* FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
        JOIN issues i ON i.id = d.issue_id WHERE {ELIGIBLE} AND d.id = $5 AND i.id = $6 FOR UPDATE OF d"
    );
    let row = db::default_connection()?
        .query(AssertSqlSafe(sql))
        .bind(agent.id as i64)
        .bind(agent.organization_id as i64)
        .bind(agent.project_id as i64)
        .bind(user.id as i64)
        .bind(id)
        .bind(issue.id as i64)
        .select_one_as::<AgentDelivery>()
        .await?
        .or_abort(404)?;
    Ok(row)
}

async fn audit(agent: &AgentAccount, action: &str, detail: Value) -> laravel::Result<()> {
    AuditLogger::record(
        agent.organization_id,
        Some(agent.user_id),
        "agents",
        action,
        Some("agent_account"),
        Some(agent.id),
        "Agent changed event queue state",
        json!({"project_id":agent.project_id,"change":detail}),
        None,
    )
    .await?;
    Ok(())
}
