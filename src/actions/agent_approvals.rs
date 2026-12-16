use compasify_agent_runtime::{ActionMode, Command, effective_action_mode};
use laravel::db;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use super::agent_runs::{EventRow, append_event, lock_issue, lock_run, revision, visible_events};
use crate::models::{
    AgentAccount, AgentDelivery, AgentRun, ApprovalRow, ControlRow, Issue, IssuePolicy, OrganizationMember,
    PersonalApiToken, PolicyRow, PolicyView, Project, ProjectPolicy, User,
};
use crate::services::audit_logger::AuditLogger;

const APPROVAL_TTL_SECONDS: i64 = 3_600;

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(db::FromRow)]
struct PayloadRow {
    payload: Value,
}

pub(crate) struct PolicySnapshot {
    pub mode: ActionMode,
    project: i64,
    agent: i64,
}

impl PolicySnapshot {
    pub(crate) fn versions(&self) -> (i64, i64) {
        (self.project, self.agent)
    }
}

fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

fn allowed_action(action: &str) -> bool {
    matches!(action, "summary" | "comment" | "transition")
}

pub(crate) async fn require_admin(user: &User, project: &Project, edit_policy: bool) -> laravel::Result<()> {
    laravel::abort_unless(
        !user.is_agent() && user.suspended_at.is_none() && !project.is_archived(),
        403,
    )?;
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .or_abort(404)?;
    if edit_policy {
        laravel::abort_unless(member.role.is_admin(), 403)?;
    }
    user.authorize(ProjectPolicy::administer, project).await
}

async fn lock_policy(project: i64) -> laravel::Result<()> {
    db::query!("INSERT INTO agent_action_policy_locks (project_id) VALUES ({project}) ON CONFLICT DO NOTHING")
        .insert()
        .await?;
    db::query!("SELECT project_id AS id FROM agent_action_policy_locks WHERE project_id = {project} FOR UPDATE")
        .select_one_as::<IdRow>()
        .await?
        .or_abort(404)?;
    Ok(())
}

pub(crate) async fn policy_snapshot(project: i64, agent: i64, action: &str) -> laravel::Result<PolicySnapshot> {
    laravel::abort_unless(allowed_action(action), 422)?;
    lock_policy(project).await?;
    let rows = db::query!(
        "SELECT agent_account_id, mode, version FROM agent_action_policies
         WHERE project_id = {project} AND action_kind = {action} AND agent_account_id IN (0, {agent})"
    )
    .select_as::<PolicyRow>()
    .await?;
    let project_row = rows.iter().find(|row| row.agent_account_id == 0);
    let agent_row = rows.iter().find(|row| row.agent_account_id == agent);
    Ok(PolicySnapshot {
        mode: effective_action_mode(
            project_row.and_then(|row| ActionMode::from_storage(row.mode)),
            agent_row.and_then(|row| ActionMode::from_storage(row.mode)),
        ),
        project: project_row.map_or(0, |row| row.version),
        agent: agent_row.map_or(0, |row| row.version),
    })
}

pub(crate) async fn save_policy(
    user: &User,
    project: &Project,
    account: Option<u64>,
    action: &str,
    mode: ActionMode,
    version: i64,
) -> laravel::Result<()> {
    require_admin(user, project, true).await?;
    laravel::abort_unless(allowed_action(action) && version >= 0, 422)?;
    if let Some(id) = account {
        laravel::abort_unless(id > 0 && id <= i64::MAX as u64, 422)?;
        AgentAccount::find(id)
            .await?
            .filter(|a| {
                a.project_id == project.id && a.organization_id == project.organization_id && a.revoked_at.is_none()
            })
            .or_abort(404)?;
    }
    let pid = project.id as i64;
    let account = account.unwrap_or(0) as i64;
    let actor = user.id as i64;
    let mode = mode.storage();
    let time = now();
    db::transaction(async |_| {
        lock_policy(pid).await?;
        let current_user = User::find(user.id).await?.or_abort(403)?;
        let current_project = Project::find(project.id).await?.or_abort(404)?;
        require_admin(&current_user, &current_project, true).await?;
        let prior = db::query!(
            "SELECT agent_account_id, mode, version FROM agent_action_policies
             WHERE project_id = {pid} AND action_kind = {action} AND agent_account_id = {account}"
        ).select_one_as::<PolicyRow>().await?;
        laravel::abort_unless(prior.as_ref().map_or(0, |row| row.version) == version, 409)?;
        if prior.is_some_and(|row| row.mode == mode) {
            return Ok(());
        }
        db::query!(
            "INSERT INTO agent_action_policies (project_id, agent_account_id, action_kind, mode, version, changed_by, changed_at)
             VALUES ({pid}, {account}, {action}, {mode}, 1, {actor}, {time})
             ON CONFLICT (project_id, agent_account_id, action_kind)
             DO UPDATE SET mode = EXCLUDED.mode, changed_by = EXCLUDED.changed_by, changed_at = EXCLUDED.changed_at,
                version = agent_action_policies.version + 1"
        ).insert().await?;
        AuditLogger::record(project.organization_id, Some(user.id), "agents", "agent.policy_changed",
            Some("project"), Some(project.id), "Changed agent action policy",
            json!({"action":action,"agent_account_id":account,"mode":mode}), None).await?;
        Ok(())
    }).await
}

pub(crate) async fn control(run_id: i64) -> laravel::Result<Option<String>> {
    Ok(
        db::query!("SELECT state FROM agent_run_controls WHERE run_id = {run_id}")
            .select_one_as::<ControlRow>()
            .await?
            .map(|row| row.state),
    )
}

pub(crate) async fn blocked_issue(issue_id: u64) -> laravel::Result<bool> {
    let issue = issue_id as i64;
    let row = db::query!(
        "SELECT r.* FROM agent_runs r JOIN agent_run_controls c ON c.run_id = r.id
         WHERE r.issue_id = {issue} AND r.state = 'running' AND c.state IN ('waiting','paused','resume_queued')
         LIMIT 1 FOR UPDATE OF r"
    )
    .select_one_as::<AgentRun>()
    .await?;
    let Some(run) = row else {
        return Ok(false);
    };
    Ok(!retire_if_stale(&run).await?)
}

async fn set_control(id: i64, actor: u64, state: &str) -> laravel::Result<()> {
    let actor = actor as i64;
    let time = now();
    db::query!(
        "INSERT INTO agent_run_controls (run_id,state,changed_by,changed_at)
         VALUES ({id},{state},{actor},{time}) ON CONFLICT (run_id)
         DO UPDATE SET state = EXCLUDED.state, changed_by = EXCLUDED.changed_by, changed_at = EXCLUDED.changed_at"
    )
    .insert()
    .await?;
    db::query!("UPDATE agent_runs SET version = version + 1 WHERE id = {id}")
        .update()
        .await?;
    Ok(())
}

async fn park_delivery(run: &AgentRun) -> laravel::Result<()> {
    if let Some(delivery_id) = run.delivery_id {
        let run_id = run.id;
        let attempt = run.delivery_attempt.or_abort(409)?;
        let time = laravel::now();
        let parked = db::query!(
            "UPDATE agent_deliveries SET parked_run_id = {run_id}, receipt_hash = NULL
             WHERE id = {delivery_id} AND attempts = {attempt} AND receipt_hash IS NOT NULL
               AND available_at > {time} AND terminal_at IS NULL AND acked_at IS NULL AND parked_run_id IS NULL"
        )
        .update()
        .await?;
        laravel::abort_unless(parked == 1, 409)?;
    }
    Ok(())
}

async fn release_lease(run: &AgentRun) -> laravel::Result<()> {
    let id = run.lease_id;
    let issue = run.issue_id;
    let time = laravel::now();
    db::query!(
        "UPDATE work_leases SET expires_at = {time} WHERE id = {id} AND issue_id = {issue} AND expires_at > {time}"
    )
    .update()
    .await?;
    Ok(())
}

pub(crate) async fn stop_run(run: &AgentRun, actor: u64, reason: &str) -> laravel::Result<()> {
    let id = run.id;
    let time = now();
    set_control(id, actor, "cancelled").await?;
    db::query!("UPDATE agent_runs SET state = 'stopped', ended_at = COALESCE(ended_at, {time}) WHERE id = {id}")
        .update()
        .await?;
    let at = laravel::now();
    let issue = run.issue_id;
    db::query!(
        "UPDATE work_leases SET expires_at = {at}
         WHERE issue_id = {issue} AND id IN (SELECT claim_lease_id FROM agent_run_continuations WHERE run_id = {id})
         AND expires_at > {at}"
    )
    .update()
    .await?;
    db::query!("UPDATE agent_run_continuations SET state = 'cancelled', receipt_digest = NULL, lease_expires_at = NULL WHERE run_id = {id}")
        .update().await?;
    db::query!(
        "DELETE FROM agent_run_approval_payloads WHERE approval_id IN
         (SELECT id FROM agent_run_approvals WHERE run_id = {id})"
    )
    .delete()
    .await?;
    release_lease(run).await?;
    if let Some(delivery_id) = run.delivery_id
        && let Some(delivery) =
            db::query!("SELECT * FROM agent_deliveries WHERE id = {delivery_id} AND parked_run_id = {id} FOR UPDATE")
                .select_one_as::<AgentDelivery>()
                .await?
    {
        delivery
            .dead_letter("checkpoint_closed", laravel::now().timestamp())
            .await?;
    }
    append_event(id, "state", reason, time).await
}

pub(crate) async fn prior_proposal(run_id: i64, operation_key: &str) -> laravel::Result<Option<ApprovalRow>> {
    db::query!("SELECT * FROM agent_run_approvals WHERE run_id = {run_id} AND operation_key = {operation_key}")
        .select_one_as::<ApprovalRow>()
        .await
}

pub(crate) struct Proposal<'a> {
    pub operation_key: &'a str,
    pub revision: &'a str,
    pub digest: &'a str,
    pub command: &'a Command,
    pub preview: &'a Value,
}

pub(crate) async fn propose(
    run: &AgentRun,
    actor: &User,
    proposal: Proposal<'_>,
    policy: PolicySnapshot,
) -> laravel::Result<i64> {
    let Proposal {
        operation_key,
        revision,
        digest,
        command,
        preview,
    } = proposal;
    let run_id = run.id;
    let project = run.project_id;
    let issue = run.issue_id;
    let account = run.agent_account_id as u64;
    let sponsor = AgentAccount::find(account)
        .await?
        .and_then(|a| a.sponsor_id)
        .or_abort(403)? as i64;
    let user = actor.id as i64;
    let kind = command.kind();
    let time = now();
    let expires = time + APPROVAL_TTL_SECONDS;
    let project_policy = policy.project;
    let agent_policy = policy.agent;
    let (from_status, to_status) = if matches!(command, Command::Transition { .. }) {
        (
            Some(preview["from_status_id"].as_i64().or_abort(422)?),
            Some(preview["to_status_id"].as_i64().or_abort(422)?),
        )
    } else {
        (None, None)
    };
    let proposal = db::query!(
        "INSERT INTO agent_run_approvals (run_id,project_id,issue_id,requesting_user_id,sponsor_id,
            operation_key,action_kind,payload_digest,issue_revision,project_policy_version,agent_policy_version,
            state,opened_at,expires_at,transition_from_status_id,transition_to_status_id)
         VALUES ({run_id},{project},{issue},{user},{sponsor},{operation_key},{kind},{digest},{revision},
            {project_policy},{agent_policy},'pending',{time},{expires},{from_status},{to_status}) RETURNING id"
    )
    .select_one_as::<IdRow>()
    .await?
    .or_abort(500)?;
    let id = proposal.id;
    let payload = serde_json::to_value(command).map_err(|_| laravel::abort(500))?;
    db::query!("INSERT INTO agent_run_approval_payloads (approval_id,payload) VALUES ({id},{payload})")
        .insert()
        .await?;
    park_delivery(run).await?;
    set_control(run_id, actor.id, "waiting").await?;
    release_lease(run).await?;
    append_event(run_id, "state", "approval_pending", time).await?;
    AuditLogger::record(
        run.organization_id as u64,
        Some(actor.id),
        "agents",
        "agent.approval_proposed",
        Some("agent_run"),
        Some(run_id as u64),
        "Agent proposal requires independent review",
        json!({"approval_id":id,"issue_id":issue,"action":kind}),
        None,
    )
    .await?;
    Ok(id)
}

pub(crate) async fn can_review(
    user: &User,
    issue: &Issue,
    row: &ApprovalRow,
    sponsor: Option<u64>,
) -> laravel::Result<bool> {
    if user.id as i64 == row.requesting_user_id || user.id as i64 == row.sponsor_id || sponsor == Some(user.id) {
        return Ok(false);
    }
    if !user.can(IssuePolicy::view, issue).await? {
        return Ok(false);
    }
    match row.action_kind.as_str() {
        "summary" => user.can(IssuePolicy::update, issue).await,
        "comment" => user.can(IssuePolicy::comment, issue).await,
        "transition" => user.can(IssuePolicy::transition, issue).await,
        _ => Ok(false),
    }
}

#[derive(db::FromRow, Serialize)]
struct TransitionDiff {
    from_name: String,
    to_name: String,
}

async fn transition_diff(id: i64, transition: u64, issue: &Issue) -> laravel::Result<Option<TransitionDiff>> {
    let transition = transition as i64;
    let issue_id = issue.id as i64;
    let org = issue.organization_id as i64;
    let from = issue.status_id as i64;
    db::query!(
        "SELECT src.name AS from_name, dst.name AS to_name
         FROM agent_run_approvals a
         JOIN workflow_transitions t ON t.id = {transition} AND t.to_status_id = a.transition_to_status_id
           AND (t.from_status_id IS NULL OR t.from_status_id = a.transition_from_status_id)
         JOIN statuses src ON src.id = a.transition_from_status_id AND src.organization_id = {org}
         JOIN statuses dst ON dst.id = a.transition_to_status_id AND dst.organization_id = {org}
         WHERE a.id = {id} AND a.issue_id = {issue_id} AND a.transition_from_status_id = {from}"
    )
    .select_one_as::<TransitionDiff>()
    .await
}

/// A transition ID by itself is not the change the reviewer agreed to.
/// Proposals predating the status snapshot cannot be approved or resumed.
pub(crate) async fn transition_matches(id: i64, command: &Command, issue: &Issue) -> laravel::Result<bool> {
    match command {
        Command::Transition { transition_id } => Ok(transition_diff(id, *transition_id, issue).await?.is_some()),
        _ => Ok(true),
    }
}

#[derive(Serialize)]
pub(crate) struct ApprovalView {
    id: i64,
    issue_key: String,
    version: i64,
    expires_at: i64,
    action_kind: String,
    current_summary: Option<String>,
    transition: Option<TransitionDiff>,
    stale_revision: bool,
    payload: Value,
}

pub(crate) async fn queue(
    user: &User,
    project: &Project,
    before: Option<i64>,
) -> laravel::Result<(Vec<ApprovalView>, Option<i64>)> {
    require_admin(user, project, false).await?;
    let project_id = project.id as i64;
    let time = now();
    let mut cursor = before.unwrap_or(i64::MAX);
    let mut visible = Vec::new();
    // Never publish an unfiltered total, IDs of filtered records, or their content.
    loop {
        let rows = db::query!(
            "SELECT a.* FROM agent_run_approvals a JOIN issues i ON i.id = a.issue_id
             WHERE a.project_id = {project_id} AND a.id < {cursor} AND a.state = 'pending' AND a.expires_at > {time}
             AND i.project_id = {project_id} AND i.deleted_at IS NULL AND i.archived_at IS NULL
             ORDER BY a.id DESC LIMIT 50"
        )
        .select_as::<ApprovalRow>()
        .await?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            cursor = row.id;
            let issue = Issue::find(row.issue_id as u64).await?.filter(|i| {
                !i.is_deleted()
                    && i.archived_at.is_none()
                    && i.project_id == project.id
                    && i.organization_id == project.organization_id
            });
            let Some(issue) = issue else {
                continue;
            };
            let run = lockless_run(row.run_id).await?;
            if run.state != "running" || !obsolete_runs(Some(run.id)).await?.is_empty() {
                continue;
            }
            let sponsor = AgentAccount::find(run.agent_account_id as u64)
                .await?
                .and_then(|a| a.sponsor_id);
            if !can_review(user, &issue, &row, sponsor).await? {
                continue;
            }
            if visible.len() == 20 {
                let next = visible.last().map(|previous: &ApprovalView| previous.id);
                return Ok((visible, next));
            }
            let id = row.id;
            let Some(payload) = db::query!("SELECT payload FROM agent_run_approval_payloads WHERE approval_id = {id}")
                .select_one_as::<PayloadRow>()
                .await?
            else {
                continue;
            };
            let Ok(command) = serde_json::from_value::<Command>(payload.payload) else {
                continue;
            };
            if command.kind() != row.action_kind
                || !command
                    .digest(&row.issue_revision)
                    .is_ok_and(|d| d == row.payload_digest)
            {
                continue;
            }
            let transition = if let Command::Transition { transition_id } = &command {
                transition_diff(id, *transition_id, &issue).await?
            } else {
                None
            };
            let stale_revision = revision(row.issue_id).await? != row.issue_revision
                || (row.action_kind == "transition" && transition.is_none());
            visible.push(ApprovalView {
                id,
                issue_key: issue.key,
                version: row.version,
                expires_at: row.expires_at,
                current_summary: (row.action_kind == "summary").then_some(issue.summary),
                transition,
                stale_revision,
                action_kind: row.action_kind,
                payload: serde_json::to_value(command).map_err(|_| laravel::abort(500))?,
            });
        }
    }
    Ok((visible, None))
}

pub(crate) async fn lockless_run(id: i64) -> laravel::Result<AgentRun> {
    db::query!("SELECT * FROM agent_runs WHERE id = {id}")
        .select_one_as::<AgentRun>()
        .await?
        .or_abort(404)
}

pub(crate) async fn policies(project: u64) -> laravel::Result<Vec<PolicyView>> {
    let project = project as i64;
    db::query!(
        "SELECT agent_account_id, action_kind, mode, version FROM agent_action_policies
         WHERE project_id = {project} ORDER BY agent_account_id, action_kind"
    )
    .select_as::<PolicyView>()
    .await
}

pub(crate) async fn decide(
    user: &User,
    project: &Project,
    id: i64,
    expected_version: i64,
    decision: &str,
    reason: &str,
) -> laravel::Result<String> {
    require_admin(user, project, false).await?;
    laravel::abort_unless(
        expected_version > 0
            && (1..=500).contains(&reason.chars().count())
            && matches!(decision, "approved" | "rejected" | "changes_requested"),
        422,
    )?;
    let pid = project.id as i64;
    let initial = db::query!("SELECT * FROM agent_run_approvals WHERE id = {id} AND project_id = {pid}")
        .select_one_as::<ApprovalRow>()
        .await?
        .or_abort(404)?;
    let (state, signal) = db::transaction(async |_| {
        let issue = lock_issue(initial.issue_id as u64).await?;
        laravel::abort_unless(
            issue.project_id == project.id && issue.organization_id == project.organization_id,
            404,
        )?;
        let run = lock_run(initial.run_id).await?;
        let account = AgentAccount::find(run.agent_account_id as u64).await?;
        let current_sponsor = account.as_ref().and_then(|a| a.sponsor_id);
        let row = db::query!("SELECT * FROM agent_run_approvals WHERE id = {id} AND project_id = {pid} FOR UPDATE")
            .select_one_as::<ApprovalRow>()
            .await?
            .or_abort(404)?;
        require_admin(user, project, false).await?;
        laravel::abort_unless(can_review(user, &issue, &row, current_sponsor).await?, 404)?;
        let reviewer = user.id as i64;
        if row.state != "pending" {
            laravel::abort_unless(
                row.version.checked_sub(1) == Some(expected_version)
                    && row.reviewer_id == Some(reviewer)
                    && row.decision_reason.as_deref() == Some(reason)
                    && row.state == decision,
                409,
            )?;
            return Ok((row.state, None));
        }
        laravel::abort_unless(
            row.version == expected_version && control(run.id).await?.as_deref() == Some("waiting"),
            409,
        )?;
        let proposed_actor = User::find(row.requesting_user_id as u64).await?;
        let credential = PersonalApiToken::find(run.credential_id as u64).await?;
        let payload = db::query!("SELECT payload FROM agent_run_approval_payloads WHERE approval_id = {id}")
            .select_one_as::<PayloadRow>()
            .await?
            .and_then(|row| serde_json::from_value::<Command>(row.payload).ok());
        let active_authority = if let (Some(account), Some(actor), Some(token), Some(command)) =
            (&account, &proposed_actor, &credential, &payload)
        {
            let needs_comment = matches!(command, Command::Comment { .. });
            let scoped = ["work:runs", "read:issues", "write:issues"]
                .iter()
                .all(|required| token.scopes.0.iter().any(|actual| actual == *required))
                && (!needs_comment || token.scopes.0.iter().any(|actual| actual == "write:comments"))
                && (run.delivery_id.is_none() || token.scopes.0.iter().any(|actual| actual == "work:events"));
            let principal = super::agent_runs::Principal {
                account_id: account.id,
                credential_id: token.id,
                user_id: actor.id,
            };
            run.state == "running"
                && account.sponsor_id == Some(row.sponsor_id as u64)
                && issue.assignee_id == Some(actor.id)
                && token.expires_at.is_some_and(|v| !v.is_past())
                && scoped
                && account.accepts(actor, token).await?
                && actor.can(IssuePolicy::view, &issue).await?
                && actor.can(IssuePolicy::work, &issue).await?
                && super::agent_runs::require_parked(&run, principal, &issue).await.is_ok()
                && row.action_kind == command.kind()
                && transition_matches(id, command, &issue).await?
                && command
                    .digest(&row.issue_revision)
                    .is_ok_and(|digest| digest == row.payload_digest)
                && super::agent_runs::authorize_command(command, actor, &issue)
                    .await
                    .is_ok()
                && super::agent_runs::command_preview(actor, &issue, command).await.is_ok()
        } else {
            false
        };
        let settings = if let Some(sponsor) = current_sponsor {
            crate::services::agent_runtime_settings::lock_admission(project.id, sponsor).await
        } else {
            Err(laravel::abort(403))
        };
        let policy = policy_snapshot(pid, run.agent_account_id, &row.action_kind).await?;
        let time = now();
        let state = if time >= row.expires_at {
            "expired"
        } else if !active_authority
            || !obsolete_runs(Some(run.id)).await?.is_empty()
            || !settings.is_ok_and(|f| super::agent_runs::require_run_settings(&run, f).is_ok())
            || policy.mode != ActionMode::Approval
            || policy.project != row.project_policy_version
            || policy.agent != row.agent_policy_version
            || revision(row.issue_id).await? != row.issue_revision
        {
            "stale"
        } else {
            decision
        };
        db::query!(
            "UPDATE agent_run_approvals SET state = {state}, reviewer_id = {reviewer}, decision_reason = {reason},
             decided_at = {time}, version = version + 1 WHERE id = {id}"
        )
        .update()
        .await?;
        if state == "approved" {
            let run_id = run.id;
            db::query!(
                "INSERT INTO agent_run_continuations (run_id, approval_id, available_at, state)
                 VALUES ({run_id}, {id}, {time}, 'ready')
                 ON CONFLICT (run_id) DO UPDATE SET
                    approval_id = EXCLUDED.approval_id,
                    available_at = EXCLUDED.available_at,
                    state = 'ready',
                    claims = 0,
                    lease_expires_at = NULL,
                    claim_lease_id = NULL,
                    receipt_digest = NULL
                 WHERE agent_run_continuations.state = 'consumed'"
            )
            .insert()
            .await?;
            set_control(run.id, user.id, "resume_queued").await?;
            append_event(run.id, "state", "approval_queued", time).await?;
        } else {
            db::query!("DELETE FROM agent_run_approval_payloads WHERE approval_id = {id}")
                .delete()
                .await?;
            stop_run(&run, user.id, state).await?;
        }
        AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "agents",
            "agent.approval_decided",
            Some("agent_run"),
            Some(run.id as u64),
            "Recorded agent approval decision",
            json!({"approval_id":id,"state":state}),
            None,
        )
        .await?;
        let signal = matches!(state, "approved" | "rejected" | "changes_requested").then(|| {
            (
                run.id,
                row.issue_id as u64,
                row.requesting_user_id as u64,
                row.action_kind.clone(),
            )
        });
        Ok((state.to_owned(), signal))
    })
    .await?;

    if let Some((run_id, issue_id, requesting_user_id, action_kind)) = signal {
        let _ = crate::models::AgentDelivery::enqueue_signal(crate::models::SignalEvent {
            organization_id: project.organization_id,
            project_id: project.id,
            event_kind: crate::models::AgentDelivery::APPROVAL_RESOLVED,
            event_key: format!("approval:{id}:{state}"),
            target_agent_user_ids: Some(vec![requesting_user_id]),
            issue_id: Some(issue_id),
            page_id: None,
            payload_json: json!({
                "approval_id": id,
                "run_id": run_id,
                "issue_id": issue_id,
                "action_kind": action_kind,
                "state": state,
                "reviewer_id": user.id,
            }),
        })
        .await;
    }

    Ok(state)
}

#[derive(db::FromRow)]
struct ObsoleteRun {
    id: i64,
    issue_id: i64,
    expired: bool,
}

/// Select only work whose persisted authority is obsolete. The same query is
/// rechecked under the issue and run locks, including on synchronous admission.
async fn obsolete_runs(run_id: Option<i64>) -> laravel::Result<Vec<ObsoleteRun>> {
    let time = now();
    let at = laravel::now().timestamp();
    db::query!(
        "SELECT r.id, r.issue_id, COALESCE(ap.expires_at <= {time}, false) AS expired
         FROM agent_runs r
         LEFT JOIN issues i ON i.id = r.issue_id
         LEFT JOIN projects p ON p.id = r.project_id
         LEFT JOIN agent_accounts a ON a.id = r.agent_account_id
         LEFT JOIN personal_api_tokens t ON t.id = r.credential_id
         LEFT JOIN project_agent_runtime_settings ps ON ps.project_id = r.project_id
         LEFT JOIN user_agent_runtime_settings us ON us.user_id = a.sponsor_id
         LEFT JOIN agent_run_approvals ap ON ap.run_id = r.id AND ap.state IN ('pending','approved')
         WHERE r.state = 'running' AND ({run_id}::bigint IS NULL OR r.id = {run_id}) AND (
            ap.expires_at <= {time} OR i.id IS NULL OR i.deleted_at IS NOT NULL OR i.archived_at IS NOT NULL
            OR i.project_id <> r.project_id OR i.organization_id <> r.organization_id
            OR p.id IS NULL OR p.archived_at IS NOT NULL OR a.id IS NULL OR a.revoked_at IS NOT NULL
            OR a.token_id IS DISTINCT FROM r.credential_id OR a.sponsor_id IS NULL
            OR t.expires_at IS NULL OR t.expires_at <= {at}
            OR i.assignee_id IS DISTINCT FROM a.user_id
            OR NOT COALESCE(ps.enabled, true) OR NOT COALESCE(us.enabled, true)
            OR r.project_runtime_generation <> COALESCE(ps.generation, 0)
            OR r.sponsor_runtime_generation <> COALESCE(us.generation, 0)
            OR r.assignment_activity_id IS DISTINCT FROM (SELECT MAX(h.id) FROM issue_activities h
                WHERE h.issue_id = r.issue_id AND h.field_name = 'assignee_id')
            OR (r.delivery_id IS NOT NULL AND NOT EXISTS (
                SELECT 1 FROM agent_run_delivery_lineage l
                JOIN agent_runs source ON source.id = l.parent_run_id
                JOIN agent_accounts sa ON sa.id = source.agent_account_id
                LEFT JOIN project_agent_runtime_settings sp ON sp.project_id = source.project_id
                LEFT JOIN user_agent_runtime_settings su ON su.user_id = sa.sponsor_id
                WHERE l.delivery_id = r.delivery_id AND l.parent_run_id = r.parent_run_id
                  AND l.root_run_id = r.root_run_id AND l.hop = r.hop
                  AND sa.revoked_at IS NULL AND sa.sponsor_id IS NOT NULL
                  AND COALESCE(sp.enabled,true) AND COALESCE(su.enabled,true)
                  AND COALESCE(sp.generation,0) = source.project_runtime_generation
                  AND COALESCE(su.generation,0) = source.sponsor_runtime_generation
            ))
         ) ORDER BY r.id LIMIT 50"
    )
    .select_as::<ObsoleteRun>()
    .await
}

async fn retire_if_stale(run: &AgentRun) -> laravel::Result<bool> {
    let id = run.id;
    let Some(obsolete) = obsolete_runs(Some(id)).await?.into_iter().next() else {
        return Ok(false);
    };
    let state = if obsolete.expired { "expired" } else { "stale" };
    let time = now();
    db::query!(
        "UPDATE agent_run_approvals SET state = {state}, version = version + 1,
            decided_at = COALESCE(decided_at, {time})
         WHERE run_id = {id} AND state IN ('pending','approved')"
    )
    .update()
    .await?;
    stop_run(run, 0, state).await?;
    Ok(true)
}

/// Expired reviews are not necessarily polled again. Close their checkpoints
/// and erase executable payloads even when the issue has moved or disappeared.
pub(crate) async fn sweep_stale() -> laravel::Result<()> {
    for candidate in obsolete_runs(None).await? {
        db::transaction(async |_| {
            let issue = candidate.issue_id;
            db::query!("SELECT id FROM issues WHERE id = {issue} FOR UPDATE")
                .scalar::<i64>()
                .await?;
            let run = lock_run(candidate.id).await?;
            retire_if_stale(&run).await?;
            Ok(())
        })
        .await?;
    }
    Ok(())
}

#[derive(Serialize)]
pub(crate) struct ConsoleRun {
    id: i64,
    issue_key: String,
    state: String,
    version: i64,
}

pub(crate) async fn console(
    user: &User,
    project: &Project,
    before: Option<i64>,
) -> laravel::Result<(Vec<ConsoleRun>, Option<i64>)> {
    require_admin(user, project, false).await?;
    let project_id = project.id as i64;
    let mut cursor = before.unwrap_or(i64::MAX);
    let mut visible = Vec::new();
    loop {
        let rows = db::query!(
            "SELECT r.* FROM agent_runs r JOIN issues i ON i.id = r.issue_id
             WHERE r.project_id = {project_id} AND r.id < {cursor}
             AND i.project_id = {project_id} AND i.deleted_at IS NULL AND i.archived_at IS NULL
             ORDER BY r.id DESC LIMIT 50"
        )
        .select_as::<AgentRun>()
        .await?;
        if rows.is_empty() {
            break;
        }
        for run in rows {
            cursor = run.id;
            let Some(issue) = Issue::find(run.issue_id as u64).await?.filter(|issue| {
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
                let next = visible.last().map(|previous: &ConsoleRun| previous.id);
                return Ok((visible, next));
            }
            let state = if run.state == "stopped" {
                run.state
            } else {
                control(run.id).await?.unwrap_or(run.state)
            };
            visible.push(ConsoleRun {
                id: run.id,
                issue_key: issue.key,
                state,
                version: run.version,
            });
        }
    }
    Ok((visible, None))
}

pub(crate) async fn update_control(
    user: &User,
    project: &Project,
    id: i64,
    version: i64,
    command: &str,
) -> laravel::Result<()> {
    require_admin(user, project, false).await?;
    laravel::abort_unless(version > 0 && matches!(command, "pause" | "resume" | "cancel"), 422)?;
    let prior = lockless_run(id).await?;
    laravel::abort_unless(prior.project_id == project.id as i64, 404)?;
    db::transaction(async |_| {
        let issue = lock_issue(prior.issue_id as u64).await?;
        laravel::abort_unless(
            issue.project_id == project.id && issue.organization_id == project.organization_id,
            404,
        )?;
        user.authorize(IssuePolicy::view, &issue).await?;
        require_admin(user, project, false).await?;
        let run = lock_run(id).await?;
        laravel::abort_unless(run.state == "running" && version == run.version, 409)?;
        if command != "cancel" {
            laravel::abort_unless(obsolete_runs(Some(id)).await?.is_empty(), 409)?;
        }
        let current = control(id).await?;
        let time = now();
        match command {
            "pause" if current.is_none() => {
                park_delivery(&run).await?;
                release_lease(&run).await?;
                set_control(id, user.id, "paused").await?;
                append_event(id, "state", "paused", time).await?;
            }
            "resume" if current.as_deref() == Some("paused") => {
                db::query!(
                    "INSERT INTO agent_run_continuations (run_id, approval_id, available_at, state)
                     VALUES ({id}, NULL, {time}, 'ready')
                     ON CONFLICT (run_id) DO UPDATE SET
                        approval_id = NULL, available_at = EXCLUDED.available_at, state = 'ready',
                        claims = 0, lease_expires_at = NULL, claim_lease_id = NULL, receipt_digest = NULL"
                )
                .insert()
                .await?;
                set_control(id, user.id, "resume_queued").await?;
                append_event(id, "state", "resume_queued", time).await?;
            }
            "cancel" => {
                let rows = db::query!(
                    "UPDATE agent_run_approvals SET state = 'cancelled', version = version + 1, decided_at = {time}
                     WHERE run_id = {id} AND state IN ('pending','approved') RETURNING id"
                )
                .select_as::<IdRow>()
                .await?;
                for row in rows {
                    let aid = row.id;
                    db::query!("DELETE FROM agent_run_approval_payloads WHERE approval_id = {aid}")
                        .delete()
                        .await?;
                }
                stop_run(&run, user.id, "cancelled").await?;
            }
            _ => return Err(laravel::abort(409)),
        }
        AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "agents",
            "agent.run_control",
            Some("agent_run"),
            Some(id as u64),
            "Changed agent run control state",
            json!({"command":command}),
            None,
        )
        .await?;
        Ok(())
    })
    .await
}

pub(crate) async fn event_page(
    user: &User,
    project: &Project,
    id: i64,
    before: Option<i64>,
) -> laravel::Result<(Vec<EventRow>, Option<i64>)> {
    require_admin(user, project, false).await?;
    let run = lockless_run(id).await?;
    laravel::abort_unless(run.project_id == project.id as i64, 404)?;
    let issue = Issue::find(run.issue_id as u64)
        .await?
        .filter(|issue| {
            issue.project_id == project.id
                && issue.organization_id == project.organization_id
                && issue.archived_at.is_none()
                && issue.deleted_at.is_none()
        })
        .or_abort(404)?;
    user.authorize(IssuePolicy::view, &issue).await?;
    visible_events(user, &run, before, 25).await
}

#[derive(db::FromRow)]
struct Compensation {
    operation_key: String,
    preimage: String,
    post_revision: String,
}

pub(crate) async fn rollback_summary(user: &User, project: &Project, run_id: i64) -> laravel::Result<()> {
    require_admin(user, project, false).await?;
    let run = lockless_run(run_id).await?;
    laravel::abort_unless(run.project_id == project.id as i64, 404)?;
    let event = db::transaction(async |_| {
        let mut issue = lock_issue(run.issue_id as u64).await?;
        laravel::abort_unless(issue.project_id == project.id && issue.organization_id == project.organization_id, 404)?;
        require_admin(user, project, false).await?;
        user.authorize(IssuePolicy::view, &issue).await?;
        user.authorize(IssuePolicy::update, &issue).await?;
        let run = lock_run(run_id).await?;
        let stored = db::query!(
            "SELECT operation_key,preimage,post_revision FROM agent_summary_compensations
             WHERE run_id = {run_id} AND restored_at IS NULL ORDER BY created_at DESC, operation_key DESC LIMIT 1 FOR UPDATE"
        ).select_one_as::<Compensation>().await?
         .ok_or_else(|| laravel::abort_with(409, "No reversible summary edit is available."))?;
        laravel::abort_unless(revision(run.issue_id).await? == stored.post_revision, 409)?;
        laravel::abort_unless(crate::actions::issues::update::update_summary_in_tx(
            &mut issue, user.id, &stored.preimage,
        ).await?, 409)?;
        let at = now();
        let reviewer = user.id as i64;
        let key = stored.operation_key.as_str();
        db::query!(
            "UPDATE agent_summary_compensations SET restored_at = {at},restored_by = {reviewer}
             WHERE run_id = {run_id} AND operation_key = {key}"
        ).update().await?;
        append_event(run_id,"tool_result","summary_compensated",at).await?;
        AuditLogger::record(project.organization_id,Some(user.id),"agents","agent.summary_compensated",
            Some("agent_run"),Some(run_id as u64),"Restored an unchanged prior issue summary",
            json!({"issue_id":issue.id}),None).await?;
        let event = crate::events::IssueUpdated {
            issue_id: issue.id, organization_id: issue.organization_id, project_id: issue.project_id,
            issue_key: issue.key, actor_id: user.id, updated_fields: vec!["summary".into()],
            description_version: issue.description_version, assignee_changed: false, mentioned_user_ids: vec![],
            mentioned_team_ids: vec![], automation_depth: 0,
        };
        Ok(event)
    }).await?;
    let _ = laravel::broadcast::event(event).to_others().await;
    Ok(())
}

#[derive(db::FromRow)]
struct SuggestionRow {
    delivery_id: i64,
    issue_id: i64,
    payload: Value,
    created_at: i64,
}

#[derive(db::FromRow)]
struct DismissSuggestionRow {
    issue_id: i64,
    dismissed_at: Option<i64>,
}

#[derive(Serialize)]
pub(crate) struct SuggestionView {
    pub delivery_id: i64,
    pub issue_key: String,
    pub action_kind: String,
    pub current_summary: Option<String>,
    pub payload: Value,
    pub created_at: i64,
}

pub(crate) async fn suggestions(
    user: &User,
    project: &Project,
    before: Option<i64>,
) -> laravel::Result<(Vec<SuggestionView>, Option<i64>)> {
    require_admin(user, project, false).await?;
    let project_id = project.id as i64;
    let mut cursor = before.unwrap_or(i64::MAX);
    let mut visible = Vec::new();
    loop {
        let rows = db::query!(
            "SELECT s.delivery_id, COALESCE(s.issue_id, d.issue_id) AS issue_id, s.payload,
                    COALESCE(st.finished_at, st.started_at) AS created_at
             FROM agent_runner_suggestions s
             JOIN agent_runner_steps st ON st.delivery_id = s.delivery_id
             LEFT JOIN agent_deliveries d ON d.id = s.delivery_id
             JOIN issues i ON i.id = COALESCE(s.issue_id, d.issue_id)
             WHERE st.project_id = {project_id}
               AND s.admission_mode = 0
               AND s.dismissed_at IS NULL
               AND s.delivery_id < {cursor}
               AND i.project_id = {project_id}
               AND i.deleted_at IS NULL
               AND i.archived_at IS NULL
             ORDER BY s.delivery_id DESC LIMIT 50"
        )
        .select_as::<SuggestionRow>()
        .await?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            cursor = row.delivery_id;
            let Some(issue) = Issue::find(row.issue_id as u64).await?.filter(|i| {
                !i.is_deleted()
                    && i.archived_at.is_none()
                    && i.project_id == project.id
                    && i.organization_id == project.organization_id
            }) else {
                continue;
            };
            if !user.can(IssuePolicy::view, &issue).await? {
                continue;
            }
            let Ok(command) = serde_json::from_value::<Command>(row.payload) else {
                continue;
            };
            if visible.len() == 20 {
                let next = visible.last().map(|previous: &SuggestionView| previous.delivery_id);
                return Ok((visible, next));
            }
            let action_kind = command.kind().to_owned();
            visible.push(SuggestionView {
                delivery_id: row.delivery_id,
                issue_key: issue.key,
                current_summary: (action_kind == "summary").then_some(issue.summary),
                action_kind,
                payload: serde_json::to_value(command).map_err(|_| laravel::abort(500))?,
                created_at: row.created_at,
            });
        }
    }
    Ok((visible, None))
}

pub(crate) async fn dismiss_suggestion(user: &User, project: &Project, delivery_id: i64) -> laravel::Result<()> {
    require_admin(user, project, false).await?;
    let project_id = project.id as i64;
    db::transaction(async |_| {
        let row = db::query!(
            "SELECT COALESCE(s.issue_id, d.issue_id) AS issue_id, s.dismissed_at
             FROM agent_runner_suggestions s
             JOIN agent_runner_steps st ON st.delivery_id = s.delivery_id
             LEFT JOIN agent_deliveries d ON d.id = s.delivery_id
             WHERE s.delivery_id = {delivery_id} AND st.project_id = {project_id} AND s.admission_mode = 0
             FOR UPDATE OF s"
        )
        .select_one_as::<DismissSuggestionRow>()
        .await?
        .or_abort(404)?;
        let issue = lock_issue(row.issue_id as u64).await?;
        laravel::abort_unless(
            issue.project_id == project.id && issue.organization_id == project.organization_id,
            404,
        )?;
        require_admin(user, project, false).await?;
        laravel::abort_unless(user.can(IssuePolicy::view, &issue).await?, 404)?;
        if row.dismissed_at.is_some() {
            return Ok(());
        }
        let actor = user.id as i64;
        let at = now();
        db::query!(
            "UPDATE agent_runner_suggestions SET dismissed_by = {actor}, dismissed_at = {at}
             WHERE delivery_id = {delivery_id}"
        )
        .update()
        .await?;
        AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "agents",
            "agent.suggestion_dismissed",
            Some("agent_runner_suggestion"),
            Some(delivery_id as u64),
            "Dismissed a preview runner suggestion",
            json!({"delivery_id": delivery_id, "issue_id": issue.id}),
            None,
        )
        .await?;
        Ok(())
    })
    .await
}
