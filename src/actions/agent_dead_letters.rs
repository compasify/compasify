use laravel::db;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

use super::{agent_approvals::require_admin, agent_runs::lock_issue};
use crate::models::{AgentAccount, AgentDelivery, Issue, IssuePolicy, PersonalApiToken, Project, User};
use crate::services::audit_logger::AuditLogger;

#[derive(db::FromRow)]
struct DeadCandidate {
    id: i64,
    issue_id: i64,
    project_id: i64,
    agent_account_id: i64,
    attempts: i32,
    terminal_reason: String,
    redrive_generation: i16,
}

#[derive(Serialize)]
pub(crate) struct DeadLetter {
    pub id: i64,
    pub issue_key: String,
    pub attempts: i32,
    pub reason: String,
    pub may_redrive: bool,
}

async fn eligible(candidate: &DeadCandidate, issue: &Issue) -> laravel::Result<bool> {
    let Some(agent) = AgentAccount::find(candidate.agent_account_id as u64).await? else {
        return Ok(false);
    };
    if issue.assignee_id != Some(agent.user_id)
        || agent.project_id != issue.project_id
        || agent.organization_id != issue.organization_id
        || agent.revoked_at.is_some()
    {
        return Ok(false);
    }
    let Some(user) = User::find(agent.user_id).await? else {
        return Ok(false);
    };
    let Some(token_id) = agent.token_id else {
        return Ok(false);
    };
    let Some(token) = PersonalApiToken::find(token_id).await? else {
        return Ok(false);
    };
    let id = candidate.id;
    let redrivable = db::query!(
        "SELECT d.id FROM agent_deliveries d WHERE d.id = {id}
           AND NOT EXISTS (SELECT 1 FROM agent_runner_steps r WHERE r.delivery_id = d.id)
           AND NOT EXISTS (SELECT 1 FROM issue_activities a WHERE a.issue_id = d.issue_id
             AND a.field_name = 'assignee_id' AND a.id > d.issue_activity_id)"
    )
    .scalar::<i64>()
    .await?;
    Ok(redrivable.is_some()
        && token.expires_at.is_some_and(|expiry| !expiry.is_past())
        && ["work:events", "read:issues"]
            .iter()
            .all(|scope| token.scopes.0.iter().any(|s| s == *scope))
        && agent.accepts(&user, &token).await?
        && user.can(IssuePolicy::view, issue).await?
        && user.can(IssuePolicy::work, issue).await?)
}

pub(crate) async fn list(
    user: &User,
    project: &Project,
    before: Option<i64>,
) -> laravel::Result<(Vec<DeadLetter>, Option<i64>)> {
    require_admin(user, project, false).await?;
    let project_id = project.id as i64;
    let mut cursor = before.unwrap_or(i64::MAX);
    let mut visible = Vec::<DeadLetter>::new();
    loop {
        let rows = db::query!(
            "SELECT d.id,d.issue_id,i.project_id,s.agent_account_id,d.attempts,d.terminal_reason,d.redrive_generation
             FROM agent_deliveries d JOIN issues i ON i.id = d.issue_id JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
             WHERE i.project_id = {project_id} AND d.id < {cursor} AND d.terminal_at IS NOT NULL
             AND i.archived_at IS NULL AND i.deleted_at IS NULL ORDER BY d.id DESC LIMIT 50"
        ).select_as::<DeadCandidate>().await?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            cursor = row.id;
            let Some(issue) = Issue::find(row.issue_id as u64).await?.filter(|issue| {
                issue.project_id == project.id
                    && issue.organization_id == project.organization_id
                    && issue.archived_at.is_none()
                    && issue.deleted_at.is_none()
            }) else {
                continue;
            };
            if !user.can(IssuePolicy::view, &issue).await? {
                continue;
            }
            if visible.len() == 20 {
                let next = visible.last().map(|previous| previous.id);
                return Ok((visible, next));
            }
            let may_redrive = row.redrive_generation == 0
                && !matches!(
                    row.terminal_reason.as_str(),
                    "checkpoint_closed" | "runner_unknown" | "runner_stopped"
                )
                && eligible(&row, &issue).await?;
            visible.push(DeadLetter {
                id: row.id,
                issue_key: issue.key,
                attempts: row.attempts,
                reason: row.terminal_reason,
                may_redrive,
            });
        }
    }
    Ok((visible, None))
}

pub(crate) async fn redrive(
    user: &User,
    project: &Project,
    id: i64,
    attempts: i32,
    reason: &str,
) -> laravel::Result<()> {
    require_admin(user, project, false).await?;
    laravel::abort_unless(attempts >= 0 && (1..=500).contains(&reason.chars().count()), 422)?;
    let project_id = project.id as i64;
    let initial = db::query!(
        "SELECT d.id,d.issue_id,i.project_id,s.agent_account_id,d.attempts,d.terminal_reason,d.redrive_generation
         FROM agent_deliveries d JOIN issues i ON i.id = d.issue_id JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
         WHERE d.id = {id} AND i.project_id = {project_id} AND d.terminal_at IS NOT NULL"
    ).select_one_as::<DeadCandidate>().await?.or_abort(404)?;
    db::transaction(async |_| {
        let issue = lock_issue(initial.issue_id as u64).await?;
        laravel::abort_unless(
            issue.project_id == project.id
                && issue.organization_id == project.organization_id
                && initial.project_id == project_id,
            404,
        )?;
        require_admin(user, project, false).await?;
        user.authorize(IssuePolicy::view, &issue).await?;
        let account = initial.agent_account_id;
        let locked_agent = db::query!("SELECT * FROM agent_accounts WHERE id = {account} FOR UPDATE")
            .select_one_as::<AgentAccount>()
            .await?
            .or_abort(404)?;
        laravel::abort_unless(eligible(&initial, &issue).await?, 409)?;
        crate::services::agent_runtime_settings::lock_admission(project.id, locked_agent.sponsor_id.or_abort(409)?)
            .await?;
        let row = db::query!(
            "SELECT d.* FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
             WHERE d.id = {id} AND s.agent_account_id = {account} AND d.terminal_at IS NOT NULL
             AND NOT EXISTS (SELECT 1 FROM agent_runner_steps r WHERE r.delivery_id = d.id)
             AND NOT EXISTS (SELECT 1 FROM issue_activities a WHERE a.issue_id = d.issue_id
               AND a.field_name = 'assignee_id' AND a.id > d.issue_activity_id) FOR UPDATE OF d"
        )
        .select_one_as::<AgentDelivery>()
        .await?
        .or_abort(409)?;
        laravel::abort_unless(
            row.attempts == attempts
                && row.redrive_generation == 0
                && row.acked_at.is_none()
                && row.parked_run_id.is_none()
                && !matches!(
                    row.terminal_reason.as_deref(),
                    Some("checkpoint_closed" | "runner_unknown" | "runner_stopped")
                ),
            409,
        )?;
        let actor = user.id as i64;
        let now = laravel::now().timestamp();
        let recorded_at = now.as_second();
        db::query!(
            "INSERT INTO agent_delivery_redrive_audit (delivery_id,project_id,actor_id,reason,recorded_at)
             VALUES ({id},{project_id},{actor},{reason},{recorded_at})"
        )
        .insert()
        .await?;
        // Keep the source, original attempt count and logical run/operation keys.
        db::query!(
            "UPDATE agent_deliveries SET attempt_base = attempts,redrive_generation = 1,
             terminal_at = NULL,terminal_reason = NULL,receipt_hash = NULL,available_at = {now}
             WHERE id = {id}"
        )
        .update()
        .await?;
        AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "agents",
            "agent.delivery_redriven",
            Some("agent_delivery"),
            Some(id as u64),
            "Redriven one dead letter",
            json!({"delivery_id":id,"prior_attempts":attempts}),
            None,
        )
        .await?;
        Ok(())
    })
    .await
}
