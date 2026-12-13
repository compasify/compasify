use laravel::db::{self, AssertSqlSafe};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::guards::{TokenScopeContext, VerifiedAgent};
use crate::models::{AgentAccount, AgentDelivery, AgentSubscription, Issue, IssuePolicy, Project, ProjectPolicy, User};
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
    laravel::abort_unless(
        matches!(kind, AgentDelivery::ASSIGNED | AgentDelivery::TRANSITIONED),
        422,
    )?;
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

#[derive(db::FromRow, serde::Serialize)]
struct ReadyEvent {
    delivery_id: i64,
    event_kind: String,
    issue_key: String,
    attempts: i32,
}

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    let (agent, project) = consumer(&user, &request).await?;
    let mut next = 6;
    let (security, binds) =
        IssueSecurityService::sql_filter_for_user(user.id, agent.organization_id, &[project], &mut next).await?;
    let sql = format!(
        "SELECT d.id AS delivery_id, s.event_kind, i.key AS issue_key, d.attempts
        FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
        JOIN issues i ON i.id = d.issue_id WHERE {ELIGIBLE} AND d.acked_at IS NULL
        AND d.available_at <= $5 AND {security} ORDER BY d.available_at, d.id LIMIT 25"
    );
    let conn = db::default_connection()?;
    let mut query = conn
        .query(AssertSqlSafe(sql))
        .bind(agent.id as i64)
        .bind(agent.organization_id as i64)
        .bind(agent.project_id as i64)
        .bind(user.id as i64)
        .bind(laravel::now().timestamp());
    for value in binds {
        query = query.bind(value);
    }
    let rows = query.select_as::<ReadyEvent>().await?;
    Ok(Json(json!({"data":rows})))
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

pub async fn claim(
    Authenticated(user): Authenticated<User>,
    form: ValidRequest<ClaimInput>,
) -> laravel::Result<Json<Value>> {
    let (input, request) = form.into_parts();
    let (agent, _) = consumer(&user, &request).await?;
    db::transaction(async |_| {
        let mut row = lock_delivery(&user, agent, input.delivery_id).await?;
        let now: Timestamp = laravel::now().into();
        laravel::abort_unless(
            row.acked_at.is_none() && row.available_at <= now && row.attempts == input.attempts,
            409,
        )?;
        let receipt = format!("jcr_{}", laravel::str::random(48));
        let digest = hex::encode(Sha256::digest(receipt.as_bytes()));
        let attempts = row.attempts + 1;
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
        Ok(Json(
            json!({"delivery_id":row.id,"receipt":receipt,"attempts":attempts,"expires_at":row.available_at}),
        ))
    })
    .await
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
    db::transaction(async |_| {
        let mut row = lock_delivery(&user, agent, input.delivery_id).await?;
        let digest = hex::encode(Sha256::digest(input.receipt.as_bytes()));
        laravel::abort_unless(row.receipt_hash.as_deref() == Some(digest.as_str()), 409)?;
        let result = json!({"delivery_id":row.id,"outcome":input.outcome});
        let ack = input.outcome == "ack";
        if row.acked_at.is_some() {
            laravel::abort_unless(ack, 409)?;
            return Ok(Json(result));
        }
        let now: Timestamp = laravel::now().into();
        laravel::abort_unless(row.available_at > now, 409)?;
        if ack {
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
        Ok(Json(result))
    })
    .await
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
    user.authorize(IssuePolicy::view, &issue).await?;
    user.authorize(IssuePolicy::work, &issue).await?;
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
