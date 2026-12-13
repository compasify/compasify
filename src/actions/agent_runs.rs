use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::{broadcast, db};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::events::{IssueCommented, IssueUpdated};
use crate::models::{
    AgentAccount, AgentRun, Issue, IssueActivity, IssuePolicy, Page, PagePolicy, PersonalApiToken, ProjectMemory,
    ProjectPolicy, User, WorkLease,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::workflow_engine::{TransitionTxOutcome, WorkflowEngine};
use crate::support::provenance::{self, ActorType};

const MAX_COMMANDS: i64 = 32;

// This is deliberately not configurable: phase 2/3 must supply transaction-bound
// approval, live cancellation and budgets before issue edits can be admitted.
const ISSUE_EFFECTS_ADMITTED: bool = false;

pub(crate) enum CommandResult {
    Disabled,
    Applied,
}

enum Notification {
    Issue(IssueUpdated),
    Comment(IssueCommented),
    Transition(Box<TransitionTxOutcome>, u64),
}

impl Notification {
    async fn emit(self) {
        match self {
            Self::Issue(event) => {
                let _ = broadcast::event(event).to_others().await;
            }
            Self::Comment(event) => {
                let _ = broadcast::event(event).await;
            }
            Self::Transition(outcome, actor_id) => {
                WorkflowEngine::broadcast_transition_events(&outcome, actor_id, 0).await;
            }
        }
    }
}

async fn execute_in_tx(issue: Issue, actor: &User, command: &Command) -> laravel::Result<Option<Notification>> {
    match command {
        Command::Summary { summary } => {
            let mut issue = issue;
            let changed = crate::actions::issues::update::update_summary_in_tx(&mut issue, actor.id, summary).await?;
            Ok(changed.then(|| {
                Notification::Issue(IssueUpdated {
                    issue_id: issue.id,
                    organization_id: issue.organization_id,
                    project_id: issue.project_id,
                    issue_key: issue.key,
                    actor_id: actor.id,
                    updated_fields: vec!["summary".to_owned()],
                    description_version: issue.description_version,
                    assignee_changed: false,
                    mentioned_user_ids: Vec::new(),
                    mentioned_team_ids: Vec::new(),
                    automation_depth: 0,
                })
            }))
        }
        Command::Comment { body } => {
            let event = crate::actions::issues::agent_comment::create_in_tx(&issue, actor, body).await?;
            Ok(Some(Notification::Comment(event)))
        }
        Command::Transition { transition_id } => {
            let outcome = WorkflowEngine::execute_agent_transition_in_tx(issue, actor, *transition_id)
                .await
                .map_err(|e| e.into_laravel_error())?;
            Ok(Some(Notification::Transition(Box::new(outcome), actor.id)))
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Principal {
    pub account_id: u64,
    pub credential_id: u64,
    pub user_id: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Command {
    Summary { summary: String },
    Comment { body: String },
    Transition { transition_id: u64 },
}

impl Command {
    pub(crate) fn validate(&mut self) -> laravel::Result<()> {
        let valid = match self {
            Self::Summary { summary } => {
                trim_in_place(summary);
                (1..=255).contains(&summary.chars().count())
            }
            Self::Comment { body } => {
                trim_in_place(body);
                !body.is_empty() && body.len() <= 8_000
            }
            Self::Transition { transition_id } => (1..=i64::MAX as u64).contains(transition_id),
        };
        laravel::abort_unless(valid, 422)
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::Summary { .. } => "summary",
            Self::Comment { .. } => "comment",
            Self::Transition { .. } => "transition",
        }
    }

    async fn authorize(&self, actor: &User, issue: &Issue) -> laravel::Result<()> {
        match self {
            Self::Summary { .. } => actor.authorize(IssuePolicy::update, issue).await,
            Self::Comment { .. } => actor.authorize(IssuePolicy::comment, issue).await,
            Self::Transition { .. } => actor.authorize(IssuePolicy::transition, issue).await,
        }
    }
}

fn trim_in_place(value: &mut String) {
    if value.trim().len() != value.len() {
        *value = value.trim().to_owned();
    }
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

pub(crate) struct DeliveryClaim<'a> {
    pub id: i64,
    pub receipt: &'a str,
}

#[derive(db::FromRow)]
struct DeliveryFence {
    id: i64,
    attempts: i32,
    receipt_hash: Option<String>,
    available_at: Timestamp,
    parent_run_id: i64,
    root_run_id: i64,
    hop: i32,
    assignment_activity_id: i64,
}

async fn lock_delivery_fence(issue: &Issue, principal: Principal, id: i64) -> laravel::Result<DeliveryFence> {
    let issue_id = issue.id as i64;
    let account_id = principal.account_id as i64;
    let row = db::query!(
        "SELECT d.id, d.attempts, d.receipt_hash, d.available_at, l.parent_run_id, l.root_run_id, l.hop,
          (SELECT MAX(a.id) FROM issue_activities a WHERE a.issue_id = d.issue_id AND a.field_name = 'assignee_id')
            AS assignment_activity_id
         FROM agent_deliveries d
         JOIN agent_run_delivery_lineage l ON l.delivery_id = d.id AND l.activity_id = d.issue_activity_id
         JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
         JOIN agent_runs root ON root.id = l.root_run_id
         WHERE d.id = {id} AND d.issue_id = {issue_id} AND s.agent_account_id = {account_id}
           AND root.organization_id = (SELECT organization_id FROM issues WHERE id = {issue_id})
           AND d.acked_at IS NULL AND d.receipt_hash IS NOT NULL AND d.attempts > 0
           AND EXISTS (SELECT 1 FROM issue_activities a WHERE a.issue_id = d.issue_id AND a.field_name = 'assignee_id')
           AND NOT EXISTS (SELECT 1 FROM issue_activities a WHERE a.issue_id = d.issue_id
                           AND a.field_name = 'assignee_id' AND a.id > d.issue_activity_id)
         FOR UPDATE OF d"
    )
    .select_one_as::<DeliveryFence>()
    .await?
    .or_abort(404)?;
    Ok(row)
}

fn verify_delivery(fence: &DeliveryFence, expected_attempt: i32) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().into();
    laravel::abort_unless(fence.attempts == expected_attempt && fence.available_at > now, 409)
}

async fn fence_for_run(principal: Principal, issue: &Issue, id: i64) -> laravel::Result<Option<DeliveryFence>> {
    let account_id = principal.account_id as i64;
    let credential_id = principal.credential_id as i64;
    let run = db::query!(
        "SELECT * FROM agent_runs WHERE id = {id} AND agent_account_id = {account_id} AND credential_id = {credential_id}"
    ).select_one_as::<AgentRun>().await?.or_abort(404)?;
    match run.delivery_id {
        Some(delivery_id) => {
            // The credential is already locked by authorize_locked; require the same
            // exact event grant for every continuation, not just at claim admission.
            let credential = PersonalApiToken::find(principal.credential_id).await?.or_abort(403)?;
            laravel::abort_unless(credential.scopes.0.iter().any(|scope| scope == "work:events"), 403)?;
            Ok(Some(lock_delivery_fence(issue, principal, delivery_id).await?))
        }
        None => Ok(None),
    }
}

async fn verify_epoch(
    run: &AgentRun,
    actor: &User,
    issue: &Issue,
    fence: Option<&DeliveryFence>,
) -> laravel::Result<()> {
    if let Some(delivery) = fence {
        let attempt = run.delivery_attempt.or_abort(409)?;
        verify_delivery(delivery, attempt)?;
        laravel::abort_unless(
            run.delivery_id == Some(delivery.id) && run.assignment_activity_id == delivery.assignment_activity_id,
            409,
        )?;
    } else {
        laravel::abort_unless(run.assignment_activity_id == current_epoch(issue, actor.id).await?, 409)?;
    }
    Ok(())
}

#[derive(db::FromRow)]
struct RevisionRow {
    snapshot: String,
}

#[derive(db::FromRow)]
struct ReceiptRow {
    payload_digest: String,
    outcome: String,
}

#[derive(db::FromRow, Serialize)]
struct EventRow {
    sequence: i64,
    event_kind: String,
    reason_code: Option<String>,
    reference_id: Option<i64>,
    created_at: i64,
}

#[derive(Serialize)]
pub(crate) struct RunView {
    id: i64,
    issue_id: i64,
    lease_id: i64,
    root_run_id: i64,
    parent_run_id: Option<i64>,
    hop: i32,
    trigger_kind: String,
    state: String,
    version: i64,
    issue_revision: String,
    started_at: i64,
    ended_at: Option<i64>,
    events: Vec<EventRow>,
}

/// Called only from the explicit human assignment paths in the domain transaction.
pub(crate) async fn record_human_assignment(
    activity: &IssueActivity,
    actor: &User,
    assignee: u64,
) -> laravel::Result<()> {
    if actor.is_agent()
        || actor.suspended_at.is_some()
        || activity.actor_id != Some(actor.id)
        || crate::support::provenance::current_actor_type() != crate::support::provenance::ActorType::Human
        || crate::support::provenance::current_origin_rule_id().is_some()
    {
        return Ok(());
    }
    let activity_id = activity.id as i64;
    let issue_id = activity.issue_id as i64;
    let assigned_user_id = assignee as i64;
    let actor_user_id = actor.id as i64;
    let now = laravel::now().timestamp().as_second();
    db::query!(
        "INSERT INTO agent_run_assignment_epochs (activity_id, issue_id, assigned_user_id, actor_user_id, created_at)
         SELECT {activity_id}, {issue_id}, {assigned_user_id}, {actor_user_id}, {now}
         FROM users WHERE id = {assigned_user_id} AND auth_source = 'agent'
         ON CONFLICT (activity_id) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(())
}

async fn current_epoch(issue: &Issue, user_id: u64) -> laravel::Result<i64> {
    let issue_id = issue.id as i64;
    let user_id = user_id as i64;
    let row = db::query!(
        "SELECT e.activity_id AS id FROM agent_run_assignment_epochs e
         WHERE e.issue_id = {issue_id} AND e.assigned_user_id = {user_id}
           AND e.activity_id = (SELECT MAX(id) FROM issue_activities
               WHERE issue_id = {issue_id} AND field_name = 'assignee_id')"
    )
    .select_one_as::<IdRow>()
    .await?;
    row.map(|row| row.id)
        .ok_or_else(|| laravel::abort_with(409, "A current explicit human assignment is required."))
}

async fn lock_issue(issue_id: u64) -> laravel::Result<Issue> {
    let id = i64::try_from(issue_id).map_err(|_| laravel::abort(404))?;
    db::query!("SELECT * FROM issues WHERE id = {id} AND archived_at IS NULL AND deleted_at IS NULL FOR UPDATE")
        .select_one_as::<Issue>()
        .await?
        .or_abort(404)
}

/// Match account -> token with agent revocation. The issue is already locked,
/// which also serializes against a lease handoff or an issue assignment.
async fn authorize_locked(principal: Principal, issue: &Issue, extra_scopes: &[&str]) -> laravel::Result<User> {
    let account_id = principal.account_id as i64;
    let credential_id = principal.credential_id as i64;
    let agent = db::query!("SELECT * FROM agent_accounts WHERE id = {account_id} FOR UPDATE")
        .select_one_as::<AgentAccount>()
        .await?
        .or_abort(403)?;
    laravel::abort_unless(
        agent.user_id == principal.user_id
            && agent.token_id == Some(principal.credential_id)
            && issue.organization_id == agent.organization_id
            && issue.project_id == agent.project_id,
        404,
    )?;
    let credential = db::query!("SELECT * FROM personal_api_tokens WHERE id = {credential_id} FOR UPDATE")
        .select_one_as::<PersonalApiToken>()
        .await?
        .or_abort(403)?;
    let actor = User::find(principal.user_id).await?.or_abort(403)?;
    let now: Timestamp = laravel::now().into();
    laravel::abort_unless(
        credential.expires_at.is_some_and(|expiry| expiry > now)
            && ["read:issues", "work:runs"]
                .iter()
                .chain(extra_scopes.iter())
                .all(|scope| credential.scopes.0.iter().any(|granted| granted == *scope))
            && agent.accepts(&actor, &credential).await?,
        403,
    )?;
    actor.authorize(IssuePolicy::view, issue).await?;
    actor.authorize(IssuePolicy::work, issue).await?;
    laravel::abort_unless(issue.assignee_id == Some(actor.id), 404)?;
    Ok(actor)
}

async fn require_lease(issue: &Issue, actor: &User, lease_id: i64, digest: &str) -> laravel::Result<()> {
    let latest = WorkLease::query()
        .filter(WorkLease::issue_id.eq(issue.id))
        .order_by(WorkLease::id.desc())
        .first()
        .await?;
    let now: Timestamp = laravel::now().into();
    laravel::abort_unless(
        latest.is_some_and(|lease| {
            lease.id as i64 == lease_id
                && lease.user_id == actor.id
                && lease.credential_digest == digest
                && lease.expires_at > now
        }),
        409,
    )
}

async fn revision(issue_id: i64) -> laravel::Result<String> {
    // The app's timestamps can have second-level precision. Include the entire
    // current row and latest activity ID, but never persist or return this snapshot.
    let row = db::query!(
        "SELECT to_jsonb(i)::text || ':' || COALESCE((SELECT MAX(a.id)::text
            FROM issue_activities a WHERE a.issue_id = i.id), '0') AS snapshot
         FROM issues i WHERE i.id = {issue_id}"
    )
    .select_one_as::<RevisionRow>()
    .await?
    .or_abort(404)?;
    Ok(hex::encode(Sha256::digest(row.snapshot.as_bytes())))
}

async fn append_event(run_id: i64, kind: &str, reason: &str, now: i64) -> laravel::Result<()> {
    // All appends are under the run's row lock, or happen in its create transaction.
    db::query!(
        "INSERT INTO agent_run_events (run_id, sequence, event_kind, reason_code, created_at)
         SELECT {run_id}, COALESCE(MAX(sequence), 0) + 1, {kind}, {reason}, {now}
         FROM agent_run_events WHERE run_id = {run_id}"
    )
    .insert()
    .await?;
    Ok(())
}

async fn to_view(run: AgentRun) -> laravel::Result<RunView> {
    let id = run.id;
    let events = db::query!(
        "SELECT sequence, event_kind, reason_code, reference_id, created_at FROM agent_run_events
         WHERE run_id = {id} ORDER BY sequence DESC LIMIT 50"
    )
    .select_as::<EventRow>()
    .await?;
    Ok(RunView {
        id,
        issue_id: run.issue_id,
        lease_id: run.lease_id,
        root_run_id: run.root_run_id.unwrap_or(id),
        parent_run_id: run.parent_run_id,
        hop: run.hop,
        trigger_kind: run.trigger_kind,
        state: run.state,
        version: run.version,
        issue_revision: revision(run.issue_id).await?,
        started_at: run.started_at,
        ended_at: run.ended_at,
        events,
    })
}

fn belongs_to(run: &AgentRun, principal: Principal, issue: &Issue) -> bool {
    run.agent_account_id == principal.account_id as i64
        && run.credential_id == principal.credential_id as i64
        && run.issue_id == issue.id as i64
        && run.organization_id == issue.organization_id as i64
        && run.project_id == issue.project_id as i64
}

async fn run_issue(run_id: i64, principal: Principal) -> laravel::Result<u64> {
    let account_id = principal.account_id as i64;
    let credential_id = principal.credential_id as i64;
    let row = db::query!(
        "SELECT issue_id AS id FROM agent_runs WHERE id = {run_id}
         AND agent_account_id = {account_id} AND credential_id = {credential_id}"
    )
    .select_one_as::<IdRow>()
    .await?
    .or_abort(404)?;
    Ok(row.id as u64)
}

async fn lock_run(id: i64) -> laravel::Result<AgentRun> {
    db::query!("SELECT * FROM agent_runs WHERE id = {id} FOR UPDATE")
        .select_one_as::<AgentRun>()
        .await?
        .or_abort(404)
}

pub(crate) async fn start(
    principal: Principal,
    issue_id: u64,
    lease_id: i64,
    digest: &str,
    claim: Option<DeliveryClaim<'_>>,
) -> laravel::Result<RunView> {
    db::transaction(async |_| {
        let issue = lock_issue(issue_id).await?;
        let scopes: &[&str] = if claim.is_some() { &["work:events"] } else { &[] };
        let actor = authorize_locked(principal, &issue, scopes).await?;
        let fence = if let Some(claim) = claim {
            let delivery = lock_delivery_fence(&issue, principal, claim.id).await?;
            let receipt_digest = hex::encode(Sha256::digest(claim.receipt.as_bytes()));
            laravel::abort_unless(delivery.receipt_hash.as_deref() == Some(receipt_digest.as_str()), 409)?;
            verify_delivery(&delivery, delivery.attempts)?;
            Some(delivery)
        } else {
            None
        };
        let epoch = match &fence {
            Some(delivery) => delivery.assignment_activity_id,
            None => current_epoch(&issue, actor.id).await?,
        };
        let delivery_id = fence.as_ref().map(|d| d.id);
        let delivery_attempt = fence.as_ref().map(|d| d.attempts);
        if let Some(existing) = db::query!("SELECT * FROM agent_runs WHERE lease_id = {lease_id} FOR UPDATE")
            .select_one_as::<AgentRun>()
            .await?
        {
            laravel::abort_unless(belongs_to(&existing, principal, &issue) && existing.assignment_activity_id == epoch
                && existing.delivery_id == delivery_id && existing.delivery_attempt == delivery_attempt, 409)?;
            require_lease(&issue, &actor, lease_id, digest).await?;
            return to_view(existing).await;
        }

        let organization_id = issue.organization_id as i64;
        let project_id = issue.project_id as i64;
        let issue_id = issue.id as i64;
        let account_id = principal.account_id as i64;
        let credential_id = principal.credential_id as i64;
        let (root, parent, hop, trigger, trigger_reason) = match &fence {
            Some(delivery) => (Some(delivery.root_run_id), Some(delivery.parent_run_id),
                delivery.hop, "handoff", "trusted_handoff"),
            None => {
                let root = db::query!(
                    "SELECT id FROM agent_runs WHERE assignment_activity_id = {epoch}
                     AND root_run_id IS NULL AND trigger_kind = 'assignment' FOR UPDATE"
                ).select_one_as::<IdRow>().await?.map(|row| row.id);
                (root, None, 0, "assignment", "confirmed_assignment")
            }
        };
        let previous = db::query!(
            "SELECT id FROM agent_runs WHERE issue_id = {issue_id} AND state = 'running'
             ORDER BY id FOR UPDATE"
        )
        .select_as::<IdRow>()
        .await?;
        require_lease(&issue, &actor, lease_id, digest).await?;
        if let Some(delivery) = &fence {
            verify_delivery(delivery, delivery.attempts)?;
        }
        let now = laravel::now().timestamp().as_second();
        for row in previous {
            let id = row.id;
            db::query!(
                "UPDATE agent_runs SET state = 'stopped', ended_at = {now}, version = version + 1 WHERE id = {id}"
            )
            .update()
            .await?;
            append_event(id, "state", "lease_superseded", now).await?;
        }
        let run = db::query!(
            "INSERT INTO agent_runs (organization_id, project_id, agent_account_id, credential_id, issue_id,
                assignment_activity_id, lease_id, root_run_id, parent_run_id, hop, trigger_kind, state, started_at, delivery_id, delivery_attempt)
             VALUES ({organization_id}, {project_id}, {account_id}, {credential_id}, {issue_id},
                {epoch}, {lease_id}, {root}, {parent}, {hop}, {trigger}, 'running', {now}, {delivery_id}, {delivery_attempt}) RETURNING *"
        )
        .select_one_as::<AgentRun>()
        .await?
        .or_abort(500)?;
        append_event(run.id, "trigger", trigger_reason, now).await?;
        append_event(run.id, "state", "run_started", now).await?;
        AuditLogger::record(
            issue.organization_id,
            Some(actor.id),
            "agents",
            "agent.run_started",
            Some("agent_run"),
            Some(run.id as u64),
            "Started a fenced agent run",
            serde_json::json!({"issue_id": issue.id, "project_id": issue.project_id}),
            None,
        )
        .await?;
        to_view(run).await
    })
    .await
}

pub(crate) async fn show(principal: Principal, id: i64) -> laravel::Result<RunView> {
    let issue_id = run_issue(id, principal).await?;
    db::transaction(async |_| {
        let issue = lock_issue(issue_id).await?;
        authorize_locked(principal, &issue, &[]).await?;
        let run = lock_run(id).await?;
        laravel::abort_unless(belongs_to(&run, principal, &issue), 404)?;
        to_view(run).await
    })
    .await
}

pub(crate) async fn submit_command(
    principal: Principal,
    id: i64,
    operation_key: &str,
    expected_revision: &str,
    digest: &str,
    command: &Command,
) -> laravel::Result<CommandResult> {
    let issue_id = run_issue(id, principal).await?;
    let required: &[&str] = if matches!(command, Command::Comment { .. }) {
        &["write:issues", "write:comments"]
    } else {
        &["write:issues"]
    };
    let kind = command.kind();
    let canonical = serde_json::to_vec(&(expected_revision, command)).map_err(|_| laravel::abort(500))?;
    let payload_digest = hex::encode(
        Sha256::new()
            .chain_update(b"compasify:agent-run:command:v1\0")
            .chain_update(canonical)
            .finalize(),
    );

    // Future approval/budget admission belongs inside this transaction, before effects.
    let (result, notification) = db::transaction(async |_| {
        let issue = lock_issue(issue_id).await?;
        let actor = authorize_locked(principal, &issue, required).await?;
        let delivery = fence_for_run(principal, &issue, id).await?;
        let run = lock_run(id).await?;
        laravel::abort_unless(belongs_to(&run, principal, &issue), 404)?;
        laravel::abort_unless(run.state == "running", 409)?;
        verify_epoch(&run, &actor, &issue, delivery.as_ref()).await?;
        command.authorize(&actor, &issue).await?;
        require_lease(&issue, &actor, run.lease_id, digest).await?;

        if let Some(receipt) = db::query!(
            "SELECT payload_digest, outcome FROM agent_run_commands WHERE run_id = {id} AND operation_key = {operation_key}"
        )
        .select_one_as::<ReceiptRow>()
        .await?
        {
            laravel::abort_unless(receipt.payload_digest == payload_digest, 409)?;
            let result = match receipt.outcome.as_str() {
                "execution_disabled" => CommandResult::Disabled,
                "applied" => CommandResult::Applied,
                _ => return Err(laravel::abort(500)),
            };
            return Ok((result, None));
        }
        laravel::abort_unless(revision(run.issue_id).await? == expected_revision, 409)?;
        let count = db::query!("SELECT COUNT(*) AS id FROM agent_run_commands WHERE run_id = {id}")
            .select_one_as::<IdRow>()
            .await?
            .or_abort(500)?;
        laravel::abort_unless(count.id < MAX_COMMANDS, 429)?;
        let (result, outcome, notification) = if ISSUE_EFFECTS_ADMITTED {
            require_lease(&issue, &actor, run.lease_id, digest).await?;
            let org_id = issue.organization_id;
            let issue_id = issue.id;
            if let Some(delivery) = &delivery {
                verify_delivery(delivery, run.delivery_attempt.or_abort(409)?)?;
            }
            let origin = format!("runline_{}", laravel::str::random(36));
            db::query!("INSERT INTO agent_run_effect_origins (correlation_id, run_id) VALUES ({origin}, {id})")
                .insert().await?;
            let notification = provenance::with_provenance(
                ActorType::Agent, Some(origin.clone()), None, execute_in_tx(issue, &actor, command),
            ).await?.map(|event| (event, origin));
            AuditLogger::record(
                org_id, Some(actor.id), "agents", "agent.run_command", Some("agent_run"), Some(id as u64),
                "Applied fenced agent command",
                json!({"issue_id": issue_id, "action": kind}),
                None,
            ).await?;
            (CommandResult::Applied, "applied", notification)
        } else {
            (CommandResult::Disabled, "execution_disabled", None)
        };
        let now = laravel::now().timestamp().as_second();
        db::query!(
            "INSERT INTO agent_run_commands (run_id, operation_key, payload_digest, action_kind, outcome, created_at)
             VALUES ({id}, {operation_key}, {payload_digest}, {kind}, {outcome}, {now})"
        )
        .insert()
        .await?;
        append_event(id, "tool_result", outcome, now).await?;
        Ok((result, notification))
    }).await?;
    if let Some((event, origin)) = notification {
        provenance::with_provenance(ActorType::Agent, Some(origin), None, event.emit()).await;
    }
    Ok(result)
}

#[derive(Clone, Copy)]
pub(crate) enum ContextReference {
    Doc(u64),
    Memory(u64),
}

/// Log only server-authorized reads actually returned by this run-specific endpoint.
/// Existing doc/memory endpoints are unchanged and do not manufacture run events.
pub(crate) async fn read_context(
    principal: Principal,
    id: i64,
    digest: &str,
    reference: ContextReference,
) -> laravel::Result<Value> {
    let issue_id = run_issue(id, principal).await?;
    db::transaction(async |_| {
        let issue = lock_issue(issue_id).await?;
        let required: &[&str] = match reference {
            ContextReference::Doc(_) => &["read:projects", "read:docs"],
            ContextReference::Memory(_) => &["read:projects"],
        };
        let actor = authorize_locked(principal, &issue, required).await?;
        let delivery = fence_for_run(principal, &issue, id).await?;
        let run = lock_run(id).await?;
        laravel::abort_unless(belongs_to(&run, principal, &issue), 404)?;
        laravel::abort_unless(run.state == "running", 409)?;
        verify_epoch(&run, &actor, &issue, delivery.as_ref()).await?;
        let count = db::query!(
            "SELECT COUNT(*) AS id FROM agent_run_events
             WHERE run_id = {id} AND event_kind IN ('doc_read', 'memory_read')"
        )
        .select_one_as::<IdRow>()
        .await?
        .or_abort(500)?;
        laravel::abort_unless(count.id < 200, 429)?;

        let (kind, reference_id, result) = match reference {
            ContextReference::Doc(doc_id) => {
                let page = Page::find(doc_id)
                    .await?
                    .filter(|page| !page.is_deleted())
                    .or_abort(404)?;
                let project = page.project().await?.or_abort(404)?;
                laravel::abort_unless(
                    project.id == issue.project_id && project.organization_id == issue.organization_id,
                    404,
                )?;
                actor.authorize(PagePolicy::view, &page).await?;
                actor.authorize(ProjectPolicy::browse, &project).await?;
                (
                    "doc_read",
                    page.id as i64,
                    json!({
                        "id": page.id, "project_id": project.id, "title": page.title,
                        "content_json": crate::services::tiptap::agent_document(&page.content_json),
                        "content_version": page.content_version,
                    }),
                )
            }
            ContextReference::Memory(memory_id) => {
                let now: Timestamp = laravel::now().into();
                let memory = ProjectMemory::find(memory_id)
                    .await?
                    .filter(|memory| {
                        memory.project_id == issue.project_id
                            && memory.state == "approved"
                            && memory.expires_at.is_none_or(|expires| expires > now)
                    })
                    .or_abort(404)?;
                (
                    "memory_read",
                    memory.id as i64,
                    json!({
                        "id": memory.id, "project_id": memory.project_id, "category": memory.category,
                        "content": memory.content, "version": memory.version,
                    }),
                )
            }
        };
        require_lease(&issue, &actor, run.lease_id, digest).await?;
        let now = laravel::now().timestamp().as_second();
        db::query!(
            "INSERT INTO agent_run_events (run_id, sequence, event_kind, reference_id, created_at)
             SELECT {id}, COALESCE(MAX(sequence), 0) + 1, {kind}, {reference_id}, {now}
             FROM agent_run_events WHERE run_id = {id}"
        )
        .insert()
        .await?;
        Ok(result)
    })
    .await
}
