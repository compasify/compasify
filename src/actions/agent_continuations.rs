use laravel::db;
use laravel::prelude::*;
use pm_agent_runtime::{ActionMode, Command};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    agent_approvals,
    agent_runs::{
        self, Principal, append_event, authorize_locked, belongs_to, lock_issue, lock_run, require_lease,
        require_run_settings,
    },
};
use crate::models::{AgentAccount, AgentRun, ApprovalRow, Issue, PersonalApiToken, Project, User};

#[derive(db::FromRow)]
struct Continuation {
    run_id: i64,
    approval_id: Option<i64>,
    state: String,
    available_at: i64,
    claims: i32,
    lease_expires_at: Option<i64>,
    claim_lease_id: Option<i64>,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(db::FromRow)]
struct PayloadRow {
    payload: Value,
}

#[derive(Serialize)]
pub(crate) struct ReadyContinuation {
    run_id: i64,
    issue_id: i64,
    observed_claims: i32,
}

fn time() -> i64 {
    laravel::now().timestamp().as_second()
}

fn can_claim(row: &Continuation, now: i64) -> bool {
    row.available_at <= now
        && match row.state.as_str() {
            "ready" | "blocked" => true,
            "claimed" => row.lease_expires_at.is_some_and(|until| until <= now),
            _ => false,
        }
}

async fn lock_parked(run: &AgentRun, principal: Principal, issue: &Issue) -> laravel::Result<()> {
    if let Some(delivery) = run.delivery_id {
        let run_id = run.id;
        let issue_id = issue.id as i64;
        let account = principal.account_id as i64;
        db::query!(
            "SELECT d.id FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
             WHERE d.id = {delivery} AND d.parked_run_id = {run_id} AND d.issue_id = {issue_id}
             AND s.agent_account_id = {account} AND d.terminal_at IS NULL AND d.acked_at IS NULL
             AND d.receipt_hash IS NULL AND NOT EXISTS (
                SELECT 1 FROM issue_activities later WHERE later.issue_id = d.issue_id
                  AND later.field_name = 'assignee_id' AND later.id > d.issue_activity_id
             ) FOR UPDATE OF d"
        )
        .select_one_as::<IdRow>()
        .await?
        .or_abort(409)?;
    } else {
        laravel::abort_unless(
            agent_runs::current_epoch(issue, principal.user_id).await? == run.assignment_activity_id,
            409,
        )?;
    }
    Ok(())
}

async fn review_is_current(
    approval_id: i64,
    run: &AgentRun,
    project: &Project,
    issue: &Issue,
    actor: &User,
) -> laravel::Result<bool> {
    let proposal = db::query!("SELECT * FROM agent_run_approvals WHERE id = {approval_id} FOR UPDATE")
        .select_one_as::<ApprovalRow>()
        .await?
        .or_abort(404)?;
    if proposal.run_id != run.id
        || proposal.requesting_user_id as u64 != actor.id
        || proposal.state != "approved"
        || proposal.expires_at <= time()
        || proposal.issue_revision != agent_runs::revision(run.issue_id).await?
    {
        return Ok(false);
    }
    let Some(reviewer_id) = proposal.reviewer_id else {
        return Ok(false);
    };
    let Some(reviewer) = User::find(reviewer_id as u64).await? else {
        return Ok(false);
    };
    let sponsor = AgentAccount::find(run.agent_account_id as u64)
        .await?
        .and_then(|a| a.sponsor_id);
    if agent_approvals::require_admin(&reviewer, project, false).await.is_err()
        || !agent_approvals::can_review(&reviewer, issue, &proposal, sponsor).await?
    {
        return Ok(false);
    }
    let policy = agent_approvals::policy_snapshot(run.project_id, run.agent_account_id, &proposal.action_kind).await?;
    let raw = db::query!("SELECT payload FROM agent_run_approval_payloads WHERE approval_id = {approval_id}")
        .select_one_as::<PayloadRow>()
        .await?
        .or_abort(404)?;
    let Some(command) = serde_json::from_value::<Command>(raw.payload).ok() else {
        return Ok(false);
    };
    let credential = PersonalApiToken::find(run.credential_id as u64).await?.or_abort(403)?;
    let scoped = credential.scopes.0.iter().any(|scope| scope == "write:issues")
        && (!matches!(command, Command::Comment { .. })
            || credential.scopes.0.iter().any(|scope| scope == "write:comments"));
    Ok(scoped
        && policy.mode == ActionMode::Approval
        && policy.versions() == (proposal.project_policy_version, proposal.agent_policy_version)
        && command.kind() == proposal.action_kind
        && command
            .digest(&proposal.issue_revision)
            .is_ok_and(|digest| digest == proposal.payload_digest)
        && agent_runs::authorize_command(&command, actor, issue).await.is_ok()
        && agent_runs::command_preview(actor, issue, &command).await.is_ok())
}

pub(crate) async fn ready(principal: Principal) -> laravel::Result<Vec<ReadyContinuation>> {
    let account = principal.account_id as i64;
    let credential = principal.credential_id as i64;
    let now = time();
    let rows = db::query!(
        "SELECT c.* FROM agent_run_continuations c JOIN agent_runs r ON r.id = c.run_id
         WHERE r.agent_account_id = {account} AND r.credential_id = {credential} AND r.state = 'running'
           AND c.claims < 5 AND c.available_at <= {now}
           AND (c.state IN ('ready','blocked') OR (c.state = 'claimed' AND c.lease_expires_at <= {now}))
         ORDER BY c.available_at,c.run_id LIMIT 25"
    )
    .select_as::<Continuation>()
    .await?;
    let mut visible = Vec::new();
    for row in rows {
        let eligibility = db::transaction(async |_| {
            let issue = lock_issue(agent_runs::run_issue(row.run_id, principal).await?).await?;
            let (_, settings) = authorize_locked(principal, &issue, &[]).await?;
            let run = lock_run(row.run_id).await?;
            laravel::abort_unless(
                belongs_to(&run, principal, &issue)
                    && run.state == "running"
                    && agent_approvals::control(run.id).await?.as_deref() == Some("resume_queued"),
                404,
            )?;
            require_run_settings(&run, settings)?;
            Ok(issue.id as i64)
        })
        .await;
        match eligibility {
            Ok(issue_id) if can_claim(&row, time()) => visible.push(ReadyContinuation {
                run_id: row.run_id,
                issue_id,
                observed_claims: row.claims,
            }),
            Ok(_) => {}
            Err(err) if matches!(err.status().as_u16(), 403 | 404 | 409) => {}
            Err(err) => return Err(err),
        }
    }
    Ok(visible)
}

pub(crate) async fn claim(
    principal: Principal,
    id: i64,
    lease: i64,
    observed: i32,
    digest: &str,
) -> laravel::Result<Value> {
    let outcome = db::transaction(async |_| {
        let issue = lock_issue(agent_runs::run_issue(id, principal).await?).await?;
        let (actor, settings) = authorize_locked(principal, &issue, &[]).await?;
        let run = lock_run(id).await?;
        laravel::abort_unless(
            belongs_to(&run, principal, &issue)
                && run.state == "running"
                && agent_approvals::control(id).await?.as_deref() == Some("resume_queued"),
            404,
        )?;
        require_run_settings(&run, settings)?;
        if run.delivery_id.is_some() {
            let token = PersonalApiToken::find(run.credential_id as u64).await?.or_abort(403)?;
            laravel::abort_unless(token.scopes.0.iter().any(|scope| scope == "work:events"), 403)?;
        }
        lock_parked(&run, principal, &issue).await?;
        let row = db::query!("SELECT * FROM agent_run_continuations WHERE run_id = {id} FOR UPDATE")
            .select_one_as::<Continuation>()
            .await?
            .or_abort(404)?;
        let now = time();
        laravel::abort_unless(can_claim(&row, now), 409)?;
        if row.claims >= 5 {
            agent_approvals::stop_run(&run, actor.id, "resume_exhausted").await?;
            return Ok(None);
        }
        laravel::abort_unless(
            observed == row.claims && lease != run.lease_id && row.claim_lease_id != Some(lease),
            409,
        )?;
        require_lease(&issue, &actor, lease, digest).await?;
        if let Some(approval_id) = row.approval_id {
            let project = Project::find(issue.project_id).await?.or_abort(404)?;
            if !review_is_current(approval_id, &run, &project, &issue, &actor).await? {
                db::query!(
                    "UPDATE agent_run_approvals SET state = 'stale',version = version + 1 WHERE id = {approval_id}"
                )
                .update()
                .await?;
                db::query!("DELETE FROM agent_run_approval_payloads WHERE approval_id = {approval_id}")
                    .delete()
                    .await?;
                agent_approvals::stop_run(&run, actor.id, "approval_stale").await?;
                return Ok(None);
            }
        }
        crate::services::agent_limits::admit_consumer(run.project_id as u64, run.agent_account_id as u64).await?;
        require_lease(&issue, &actor, lease, digest).await?;
        let raw = format!("jcr_{}", laravel::str::random(48));
        let receipt = hex::encode(Sha256::digest(raw.as_bytes()));
        let now = time();
        let expires = now + 120;
        let attempts = row.claims + 1;
        db::query!(
            "UPDATE agent_run_continuations SET state = 'claimed',claims = {attempts}, lease_expires_at = {expires},
             receipt_digest = {receipt}, claim_lease_id = {lease} WHERE run_id = {id}"
        )
        .update()
        .await?;
        append_event(id, "state", "continuation_claimed", now).await?;
        Ok(Some(
            json!({"run_id":id,"receipt":raw,"observed_claims":attempts,"expires_at":expires,
            "execution_enabled":false}),
        ))
    })
    .await?;
    outcome.ok_or_else(|| laravel::abort_with(409, "The continuation is no longer eligible."))
}

/// Revocation/subscription cleanup runs under the account lock. It must not
/// take issue locks after that lock, so end authority without visiting issue rows.
pub(crate) async fn invalidate(account: u64, subscription: Option<i64>, actor: u64) -> laravel::Result<()> {
    let account = account as i64;
    let actor = actor as i64;
    let at = time();
    let rows = db::query!(
        "SELECT r.id FROM agent_runs r
         WHERE r.agent_account_id = {account} AND r.state = 'running'
         AND ({subscription}::bigint IS NULL OR r.delivery_id IN (
            SELECT id FROM agent_deliveries WHERE agent_subscription_id = {subscription}))
         ORDER BY r.id FOR UPDATE"
    )
    .select_as::<IdRow>()
    .await?;
    for run in rows {
        let id = run.id;
        db::query!("UPDATE agent_runs SET state = 'stopped',ended_at = {at},version = version + 1 WHERE id = {id}")
            .update()
            .await?;
        db::query!(
            "INSERT INTO agent_run_controls (run_id,state,changed_by,changed_at) VALUES ({id},'cancelled',{actor},{at})
             ON CONFLICT (run_id) DO UPDATE SET state = 'cancelled',changed_by = EXCLUDED.changed_by,changed_at = EXCLUDED.changed_at"
        ).insert().await?;
        db::query!(
            "UPDATE agent_run_continuations SET state = 'cancelled',receipt_digest = NULL,lease_expires_at = NULL WHERE run_id = {id}"
        ).update().await?;
        db::query!(
            "UPDATE agent_run_approvals SET state = 'cancelled',decided_at = {at},version = version + 1
             WHERE run_id = {id} AND state IN ('pending','approved')"
        )
        .update()
        .await?;
        db::query!(
            "DELETE FROM agent_run_approval_payloads WHERE approval_id IN
             (SELECT id FROM agent_run_approvals WHERE run_id = {id})"
        )
        .delete()
        .await?;
        append_event(id, "state", "agent_authority_revoked", at).await?;
    }
    Ok(())
}

pub(crate) async fn sweep_exhausted() -> laravel::Result<()> {
    let now = time();
    let rows = db::query!(
        "SELECT r.* FROM agent_runs r JOIN agent_run_continuations c ON c.run_id = r.id
         WHERE r.state = 'running' AND c.state = 'claimed' AND c.claims >= 5 AND c.lease_expires_at <= {now}
         ORDER BY c.lease_expires_at,r.id LIMIT 50"
    )
    .select_as::<AgentRun>()
    .await?;
    for row in rows {
        let result = db::transaction(async |_| {
            lock_issue(row.issue_id as u64).await?;
            let run = lock_run(row.id).await?;
            let id = run.id;
            let current = db::query!("SELECT * FROM agent_run_continuations WHERE run_id = {id} FOR UPDATE")
                .select_one_as::<Continuation>()
                .await?;
            if run.state == "running"
                && current.is_some_and(|c| {
                    c.state == "claimed" && c.claims >= 5 && c.lease_expires_at.is_some_and(|until| until <= time())
                })
            {
                agent_approvals::stop_run(&run, 0, "resume_exhausted").await?;
            }
            Ok(())
        })
        .await;
        if let Err(err) = result
            && err.status().as_u16() != 404
        {
            return Err(err);
        }
    }
    Ok(())
}
