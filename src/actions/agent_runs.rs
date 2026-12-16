use compasify_agent_runtime::{ActionMode, Command, MAX_COMMANDS_PER_RUN, MAX_CONTEXT_READS, SettingsFence};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::{broadcast, db};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{agent_approvals, agent_continuations};
use crate::events::{IssueCommented, IssueUpdated};
use crate::models::{
    AgentAccount, AgentRun, Issue, IssueActivity, IssuePolicy, Page, PagePolicy, PersonalApiToken, Project,
    ProjectMemory, ProjectPolicy, User, WorkLease, WorkflowTransition,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::project_memory_sources::{SourceScopes, is_internal_source, visible_source};
use crate::services::workflow_engine::{TransitionTxOutcome, WorkflowEngine};
use crate::support::provenance::{self, ActorType};

// Guarded issue execution requires transaction-bound policy/approval, live
// cancellation, lease fencing, and budget admission checks.
const ISSUE_EFFECTS_ADMITTED: bool = true;

pub(crate) enum CommandResult {
    Disabled,
    Applied,
    Preview(Value),
    Approval { id: i64, state: String },
}

pub(crate) struct PendingNotification {
    notification: Notification,
    origin: String,
}

impl PendingNotification {
    pub(crate) async fn emit(self) {
        provenance::with_provenance(ActorType::Agent, Some(self.origin), None, self.notification.emit()).await;
    }
}

enum SubmitOutcome {
    Result(CommandResult),
    StaleApproval,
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

pub(crate) async fn authorize_command(command: &Command, actor: &User, issue: &Issue) -> laravel::Result<()> {
    match command {
        Command::Summary { .. } => actor.authorize(IssuePolicy::update, issue).await,
        Command::Comment { .. } => actor.authorize(IssuePolicy::comment, issue).await,
        Command::Transition { .. } => actor.authorize(IssuePolicy::transition, issue).await,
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
    target_project_runtime_generation: i64,
    target_sponsor_runtime_generation: i64,
}

async fn lock_delivery_fence(
    issue: &Issue,
    principal: Principal,
    id: i64,
    parked_for: Option<i64>,
) -> laravel::Result<DeliveryFence> {
    let issue_id = issue.id as i64;
    let account_id = principal.account_id as i64;
    let row = db::query!(
        "SELECT d.id, d.attempts, d.receipt_hash, d.available_at, l.parent_run_id, l.root_run_id, l.hop,
          l.target_project_runtime_generation, l.target_sponsor_runtime_generation,
          (SELECT MAX(a.id) FROM issue_activities a WHERE a.issue_id = d.issue_id AND a.field_name = 'assignee_id')
            AS assignment_activity_id
         FROM agent_deliveries d
         JOIN agent_run_delivery_lineage l ON l.delivery_id = d.id AND l.activity_id = d.issue_activity_id
         JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
         JOIN agent_runs root ON root.id = l.root_run_id
         JOIN agent_runs source ON source.id = l.parent_run_id
         JOIN agent_accounts source_agent ON source_agent.id = source.agent_account_id
         LEFT JOIN project_agent_runtime_settings source_project_pref ON source_project_pref.project_id = source.project_id
         LEFT JOIN user_agent_runtime_settings source_user_pref ON source_user_pref.user_id = source_agent.sponsor_id
         WHERE d.id = {id} AND d.issue_id = {issue_id} AND s.agent_account_id = {account_id}
           AND root.organization_id = (SELECT organization_id FROM issues WHERE id = {issue_id})
           AND source_agent.sponsor_id IS NOT NULL AND source_agent.revoked_at IS NULL
           AND COALESCE(source_project_pref.enabled, true) AND COALESCE(source_user_pref.enabled, true)
           AND COALESCE(source_project_pref.generation, 0) = source.project_runtime_generation
           AND COALESCE(source_user_pref.generation, 0) = source.sponsor_runtime_generation
           AND d.acked_at IS NULL AND d.terminal_at IS NULL AND d.attempts > 0
           AND (({parked_for}::bigint IS NULL AND d.parked_run_id IS NULL AND d.receipt_hash IS NOT NULL)
             OR (d.parked_run_id = {parked_for} AND d.receipt_hash IS NULL))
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

fn require_delivery_settings(delivery: &DeliveryFence, settings: SettingsFence) -> laravel::Result<()> {
    laravel::abort_unless(
        delivery.target_project_runtime_generation == settings.project_generation
            && delivery.target_sponsor_runtime_generation == settings.sponsor_generation,
        409,
    )
}

pub(crate) fn require_run_settings(run: &AgentRun, settings: SettingsFence) -> laravel::Result<()> {
    laravel::abort_unless(
        run.project_runtime_generation == settings.project_generation
            && run.sponsor_runtime_generation == settings.sponsor_generation,
        409,
    )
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
            Ok(Some(lock_delivery_fence(issue, principal, delivery_id, None).await?))
        }
        None => Ok(None),
    }
}

/// A checkpoint consumes the receipt. Only the bound run may inspect its prior
/// decision or request a fresh continuation; this never admits a new command.
pub(crate) async fn require_parked(run: &AgentRun, principal: Principal, issue: &Issue) -> laravel::Result<()> {
    laravel::abort_unless(belongs_to(run, principal, issue), 404)?;
    if let Some(id) = run.delivery_id {
        let token = PersonalApiToken::find(principal.credential_id).await?.or_abort(403)?;
        laravel::abort_unless(token.scopes.0.iter().any(|scope| scope == "work:events"), 403)?;
        let delivery = lock_delivery_fence(issue, principal, id, Some(run.id)).await?;
        laravel::abort_unless(
            run.delivery_attempt == Some(delivery.attempts)
                && run.assignment_activity_id == delivery.assignment_activity_id
                && run.parent_run_id == Some(delivery.parent_run_id)
                && run.root_run_id == Some(delivery.root_run_id)
                && run.hop == delivery.hop
                && run.project_runtime_generation == delivery.target_project_runtime_generation
                && run.sponsor_runtime_generation == delivery.target_sponsor_runtime_generation,
            409,
        )
    } else {
        laravel::abort_unless(
            run.assignment_activity_id == current_epoch(issue, principal.user_id).await?,
            409,
        )
    }
}

async fn verify_epoch(
    run: &AgentRun,
    actor: &User,
    issue: &Issue,
    fence: Option<&DeliveryFence>,
    settings: SettingsFence,
) -> laravel::Result<()> {
    require_run_settings(run, settings)?;
    if let Some(delivery) = fence {
        require_delivery_settings(delivery, settings)?;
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
pub(crate) struct EventRow {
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
    admission_current: bool,
    control_state: Option<String>,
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

pub(crate) async fn current_epoch(issue: &Issue, user_id: u64) -> laravel::Result<i64> {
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

pub(crate) async fn lock_issue(issue_id: u64) -> laravel::Result<Issue> {
    let id = i64::try_from(issue_id).map_err(|_| laravel::abort(404))?;
    db::query!("SELECT * FROM issues WHERE id = {id} AND archived_at IS NULL AND deleted_at IS NULL FOR UPDATE")
        .select_one_as::<Issue>()
        .await?
        .or_abort(404)
}

/// Match account -> token with agent revocation. The issue is already locked,
/// which also serializes against a lease handoff or an issue assignment.
pub(crate) async fn authorize_locked(
    principal: Principal,
    issue: &Issue,
    extra_scopes: &[&str],
) -> laravel::Result<(User, SettingsFence)> {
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
    let settings =
        crate::services::agent_runtime_settings::lock_admission(agent.project_id, agent.sponsor_id.or_abort(403)?)
            .await?;
    Ok((actor, settings))
}

pub(crate) async fn require_lease(issue: &Issue, actor: &User, lease_id: i64, digest: &str) -> laravel::Result<()> {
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

pub(crate) async fn revision(issue_id: i64) -> laravel::Result<String> {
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

pub(crate) async fn append_event(run_id: i64, kind: &str, reason: &str, now: i64) -> laravel::Result<()> {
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

async fn readable_memory(
    user: &User,
    project: &Project,
    scopes: &SourceScopes,
    id: u64,
) -> laravel::Result<Option<ProjectMemory>> {
    let Some(memory) = ProjectMemory::find(id).await?.filter(|entry| {
        entry.project_id == project.id
            && entry.state == "approved"
            && entry
                .expires_at
                .is_none_or(|expiry| expiry > laravel::now().timestamp())
            && scopes.allows(&entry.source_ref)
    }) else {
        return Ok(None);
    };
    if is_internal_source(&memory.source_ref) && visible_source(user, project, &memory.source_ref).await?.is_none() {
        return Ok(None);
    }
    Ok(Some(memory))
}

// Keep the numeric wire format within JavaScript's safe integer range.
// The anchor remains valid even if the referenced document becomes hidden.
fn event_cursor(user: u64, run: i64, sequence: i64) -> laravel::Result<i64> {
    use hmac::{Hmac, KeyInit, Mac};
    let config = laravel::config();
    let key = config
        .app
        .key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .or_abort(503)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).map_err(|_| laravel::abort(503))?;
    mac.update(b"agent-events:v1:");
    mac.update(&user.to_be_bytes());
    mac.update(&run.to_be_bytes());
    mac.update(&sequence.to_be_bytes());
    let bytes = mac.finalize().into_bytes();
    let mut prefix = [0; 8];
    prefix.copy_from_slice(&bytes[..8]);
    Ok(((u64::from_be_bytes(prefix) >> 12) + 1) as i64)
}

/// Both the agent and human console get a projection of currently visible
/// references. Raw ledger sequence gaps would disclose counts of hidden reads.
pub(crate) async fn visible_events(
    user: &User,
    run: &AgentRun,
    before: Option<i64>,
    limit: usize,
) -> laravel::Result<(Vec<EventRow>, Option<i64>)> {
    use std::collections::HashMap;

    let id = run.id;
    let project = Project::find(run.project_id as u64).await?.or_abort(404)?;
    let can_browse = user.can(ProjectPolicy::browse, &project).await?;
    let (can_read_project, scopes) = if user.is_agent() {
        let credential = PersonalApiToken::find(run.credential_id as u64).await?.or_abort(403)?;
        let granted = |scope: &str| credential.scopes.0.iter().any(|s| s == scope);
        let projects = can_browse && granted("read:projects");
        (projects, SourceScopes::from_grants(user, &credential.scopes.0))
    } else {
        (can_browse, SourceScopes::all())
    };

    // Context events are capped per run. Check a reference only once even if
    // the agent read it repeatedly. Never apply a page limit before filtering.
    let mut decisions = HashMap::new();
    let events = db::query!(
        "SELECT sequence, event_kind, reason_code, reference_id, created_at FROM agent_run_events
         WHERE run_id = {id} ORDER BY sequence"
    )
    .select_as::<EventRow>()
    .await?;
    let mut visible = Vec::new();
    let mut found = before.is_none();
    for mut event in events {
        if let Some(cursor) = before
            && event_cursor(user.id, id, event.sequence)? == cursor
        {
            found = true;
            break;
        }
        if let Some(reference) = event.reference_id {
            let key = (event.event_kind.clone(), reference);
            let allowed = if let Some(&cached) = decisions.get(&key) {
                cached
            } else {
                let allowed = match event.event_kind.as_str() {
                    "doc_read" if can_read_project && scopes.docs => match Page::find(reference as u64).await? {
                        Some(page)
                            if !page.is_deleted()
                                && !page.is_archived()
                                && page.organization_id == project.organization_id
                                && page.project_id().await? == Some(project.id) =>
                        {
                            user.can(PagePolicy::view, &page).await?
                        }
                        _ => false,
                    },
                    "memory_read" if can_read_project => readable_memory(user, &project, &scopes, reference as u64)
                        .await?
                        .is_some(),
                    _ => false,
                };
                decisions.insert(key, allowed);
                allowed
            };
            if !allowed {
                continue;
            }
        } else if matches!(event.event_kind.as_str(), "doc_read" | "memory_read") {
            continue;
        }
        let anchor = event.sequence;
        event.sequence = visible.len() as i64 + 1;
        visible.push((anchor, event));
    }
    laravel::abort_unless(found, 422)?;
    visible.reverse();
    let more = visible.len() > limit;
    visible.truncate(limit);
    let next = visible
        .last()
        .filter(|_| more)
        .map(|(anchor, _)| event_cursor(user.id, id, *anchor))
        .transpose()?;
    Ok((visible.into_iter().map(|(_, event)| event).collect(), next))
}

async fn to_view(run: AgentRun, settings: SettingsFence, actor: &User) -> laravel::Result<RunView> {
    let id = run.id;
    let (events, _) = visible_events(actor, &run, None, 50).await?;
    Ok(RunView {
        id,
        issue_id: run.issue_id,
        lease_id: run.lease_id,
        root_run_id: run.root_run_id.unwrap_or(id),
        parent_run_id: run.parent_run_id,
        hop: run.hop,
        trigger_kind: run.trigger_kind,
        admission_current: run.project_runtime_generation == settings.project_generation
            && run.sponsor_runtime_generation == settings.sponsor_generation,
        control_state: agent_approvals::control(run.id).await?,
        state: run.state,
        version: run.version,
        issue_revision: revision(run.issue_id).await?,
        started_at: run.started_at,
        ended_at: run.ended_at,
        events,
    })
}

pub(crate) fn belongs_to(run: &AgentRun, principal: Principal, issue: &Issue) -> bool {
    run.agent_account_id == principal.account_id as i64
        && run.credential_id == principal.credential_id as i64
        && run.issue_id == issue.id as i64
        && run.organization_id == issue.organization_id as i64
        && run.project_id == issue.project_id as i64
}

pub(crate) async fn run_issue(run_id: i64, principal: Principal) -> laravel::Result<u64> {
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

pub(crate) async fn lock_run(id: i64) -> laravel::Result<AgentRun> {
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
        let (actor, settings) = authorize_locked(principal, &issue, scopes).await?;
        laravel::abort_unless(!agent_approvals::blocked_issue(issue.id).await?, 409)?;
        let fence = if let Some(claim) = claim {
            let delivery = lock_delivery_fence(&issue, principal, claim.id, None).await?;
            let receipt_digest = hex::encode(Sha256::digest(claim.receipt.as_bytes()));
            laravel::abort_unless(delivery.receipt_hash.as_deref() == Some(receipt_digest.as_str()), 409)?;
            verify_delivery(&delivery, delivery.attempts)?;
            require_delivery_settings(&delivery, settings)?;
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
            require_run_settings(&existing, settings)?;
            require_lease(&issue, &actor, lease_id, digest).await?;
            return to_view(existing, settings, &actor).await;
        }

        if let Some(delivery) = &fence {
            let delivery_id = delivery.id;
            if let Some(logical) = db::query!(
                "SELECT run_id AS id FROM agent_logical_delivery_runs WHERE delivery_id = {delivery_id} FOR UPDATE"
            ).select_one_as::<IdRow>().await? {
                let prior = lock_run(logical.id).await?;
                laravel::abort_unless(
                    belongs_to(&prior, principal, &issue) && prior.state == "running"
                        && prior.assignment_activity_id == epoch && agent_approvals::control(prior.id).await?.is_none()
                        && prior.delivery_attempt.is_some_and(|attempt| attempt < delivery.attempts),
                    409,
                )?;
                require_run_settings(&prior, settings)?;
                require_lease(&issue, &actor, lease_id, digest).await?;
                verify_delivery(delivery, delivery.attempts)?;
                let id = prior.id;
                db::query!(
                    "UPDATE agent_runs SET lease_id = {lease_id}, delivery_attempt = {delivery_attempt}, version = version + 1 WHERE id = {id}"
                ).update().await?;
                append_event(id, "state", "delivery_reclaimed", laravel::now().timestamp().as_second()).await?;
                return to_view(lock_run(id).await?, settings, &actor).await;
            }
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
        let project_generation = settings.project_generation;
        let sponsor_generation = settings.sponsor_generation;
        let run = db::query!(
            "INSERT INTO agent_runs (organization_id, project_id, agent_account_id, credential_id, issue_id,
                assignment_activity_id, lease_id, root_run_id, parent_run_id, hop, trigger_kind, state, started_at, delivery_id, delivery_attempt,
                project_runtime_generation, sponsor_runtime_generation)
             VALUES ({organization_id}, {project_id}, {account_id}, {credential_id}, {issue_id},
                {epoch}, {lease_id}, {root}, {parent}, {hop}, {trigger}, 'running', {now}, {delivery_id}, {delivery_attempt},
                {project_generation}, {sponsor_generation}) RETURNING *"
        )
        .select_one_as::<AgentRun>()
        .await?
        .or_abort(500)?;
        if let Some(delivery) = delivery_id {
            let run_id = run.id;
            db::query!("INSERT INTO agent_logical_delivery_runs (delivery_id,run_id) VALUES ({delivery},{run_id})")
                .insert().await?;
        }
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
        to_view(run, settings, &actor).await
    })
    .await
}

pub(crate) async fn show(principal: Principal, id: i64) -> laravel::Result<RunView> {
    let issue_id = run_issue(id, principal).await?;
    db::transaction(async |_| {
        let issue = lock_issue(issue_id).await?;
        let (actor, settings) = authorize_locked(principal, &issue, &[]).await?;
        let run = lock_run(id).await?;
        laravel::abort_unless(belongs_to(&run, principal, &issue), 404)?;
        to_view(run, settings, &actor).await
    })
    .await
}

pub(crate) async fn command_preview(actor: &User, issue: &Issue, command: &Command) -> laravel::Result<Value> {
    match command {
        Command::Summary { summary } => Ok(json!({"kind":"summary","before":issue.summary,"after":summary})),
        Command::Comment { body } => Ok(json!({"kind":"comment","body":body})),
        Command::Transition { transition_id } => {
            let project = Project::find(issue.project_id).await?.or_abort(404)?;
            let transitions = WorkflowEngine::available_transitions(actor, &project, issue).await?;
            let transition = transitions
                .into_iter()
                .find(|row| {
                    row.id == *transition_id
                        && row.allowed
                        && !row.requires_screen
                        && !row.requires_comment
                        && row.handoff.is_none()
                })
                .or_abort(422)?;
            let stored = WorkflowTransition::find(*transition_id).await?.or_abort(422)?;
            laravel::abort_unless(stored.post_functions.as_array().is_some_and(Vec::is_empty), 422)?;
            Ok(json!({"kind":"transition","from_status_id":issue.status_id,"to_status_id":transition.to_status_id}))
        }
    }
}

pub(crate) async fn apply_fenced_command_in_tx(
    run: &AgentRun,
    issue: Issue,
    actor: &User,
    operation_key: &str,
    payload_digest: &str,
    command: &Command,
) -> laravel::Result<Option<PendingNotification>> {
    let id = run.id;
    let count = db::query!("SELECT COUNT(*) AS id FROM agent_run_commands WHERE run_id = {id}")
        .select_one_as::<IdRow>()
        .await?
        .or_abort(500)?;
    laravel::abort_unless(count.id < MAX_COMMANDS_PER_RUN, 429)?;

    let org_id = issue.organization_id;
    let issue_id = issue.id;
    let kind = command.kind();
    let preimage = matches!(command, Command::Summary { .. }).then(|| issue.summary.clone());
    let origin = format!("runline_{}", laravel::str::random(36));
    db::query!("INSERT INTO agent_run_effect_origins (correlation_id, run_id) VALUES ({origin}, {id})")
        .insert()
        .await?;
    let notification = provenance::with_provenance(
        ActorType::Agent,
        Some(origin.clone()),
        None,
        execute_in_tx(issue, actor, command),
    )
    .await?
    .map(|notification| PendingNotification { notification, origin });
    if let Some(preimage) = preimage.filter(|_| notification.is_some()) {
        let post_revision = revision(run.issue_id).await?;
        let time = laravel::now().timestamp().as_second();
        db::query!(
            "INSERT INTO agent_summary_compensations (run_id,operation_key,preimage,post_revision,created_at)
             VALUES ({id},{operation_key},{preimage},{post_revision},{time})"
        )
        .insert()
        .await?;
    }
    AuditLogger::record(
        org_id,
        Some(actor.id),
        "agents",
        "agent.run_command",
        Some("agent_run"),
        Some(id as u64),
        "Applied fenced agent command",
        json!({"issue_id": issue_id, "action": kind}),
        None,
    )
    .await?;
    let now = laravel::now().timestamp().as_second();
    db::query!(
        "INSERT INTO agent_run_commands (run_id, operation_key, payload_digest, action_kind, outcome, created_at)
         VALUES ({id}, {operation_key}, {payload_digest}, {kind}, 'applied', {now})"
    )
    .insert()
    .await?;
    append_event(id, "tool_result", "applied", now).await?;
    Ok(notification)
}

pub(crate) async fn create_runner_run_in_tx(
    issue: &Issue,
    actor: &User,
    account_id: i64,
    credential_id: i64,
    lease_id: i64,
    settings: SettingsFence,
) -> laravel::Result<AgentRun> {
    laravel::abort_unless(!agent_approvals::blocked_issue(issue.id).await?, 409)?;
    let epoch = current_epoch(issue, actor.id).await?;
    let root = db::query!(
        "SELECT id FROM agent_runs WHERE assignment_activity_id = {epoch}
         AND root_run_id IS NULL AND trigger_kind = 'assignment' FOR UPDATE"
    )
    .select_one_as::<IdRow>()
    .await?
    .map(|row| row.id);
    let issue_id = issue.id as i64;
    let previous = db::query!(
        "SELECT id FROM agent_runs WHERE issue_id = {issue_id} AND state = 'running'
         ORDER BY id FOR UPDATE"
    )
    .select_as::<IdRow>()
    .await?;
    let now = laravel::now().timestamp().as_second();
    for row in previous {
        let id = row.id;
        db::query!("UPDATE agent_runs SET state = 'stopped', ended_at = {now}, version = version + 1 WHERE id = {id}")
            .update()
            .await?;
        append_event(id, "state", "lease_superseded", now).await?;
    }
    let organization_id = issue.organization_id as i64;
    let project_id = issue.project_id as i64;
    let project_generation = settings.project_generation;
    let sponsor_generation = settings.sponsor_generation;
    let run = db::query!(
        "INSERT INTO agent_runs (organization_id, project_id, agent_account_id, credential_id, issue_id,
            assignment_activity_id, lease_id, root_run_id, parent_run_id, hop, trigger_kind, state, started_at,
            delivery_id, delivery_attempt, project_runtime_generation, sponsor_runtime_generation)
         VALUES ({organization_id}, {project_id}, {account_id}, {credential_id}, {issue_id},
            {epoch}, {lease_id}, {root}, NULL, 0, 'assignment', 'running', {now},
            NULL, NULL, {project_generation}, {sponsor_generation}) RETURNING *"
    )
    .select_one_as::<AgentRun>()
    .await?
    .or_abort(500)?;
    append_event(run.id, "trigger", "confirmed_assignment", now).await?;
    append_event(run.id, "state", "run_started", now).await?;
    AuditLogger::record(
        issue.organization_id,
        Some(actor.id),
        "agents",
        "agent.run_started",
        Some("agent_run"),
        Some(run.id as u64),
        "Started a fenced agent run",
        json!({"issue_id": issue.id, "project_id": issue.project_id}),
        None,
    )
    .await?;
    Ok(run)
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
    let payload_digest = command.digest(expected_revision).map_err(|_| laravel::abort(500))?;

    let (outcome, notification) = db::transaction(async |_| {
        let issue = lock_issue(issue_id).await?;
        let (actor, settings) = authorize_locked(principal, &issue, required).await?;
        authorize_command(command, &actor, &issue).await?;
        let run = lock_run(id).await?;
        laravel::abort_unless(belongs_to(&run, principal, &issue), 404)?;
        laravel::abort_unless(run.state == "running", 409)?;
        require_run_settings(&run, settings)?;

        // Idempotent replay for already-recorded commands (including approved continuations
        // whose parked delivery has already been acked).
        if let Some(receipt) = db::query!(
            "SELECT payload_digest, outcome FROM agent_run_commands WHERE run_id = {id} AND operation_key = {operation_key}"
        )
        .select_one_as::<ReceiptRow>()
        .await?
        {
            if let Some(delivery_id) = run.delivery_id {
                let run_parent = run.parent_run_id;
                let lineage_ok = db::query!(
                    "SELECT 1 FROM agent_run_delivery_lineage l
                     JOIN agent_runs source ON source.id = l.parent_run_id
                     JOIN agent_accounts sa ON sa.id = source.agent_account_id
                     LEFT JOIN project_agent_runtime_settings sp ON sp.project_id = source.project_id
                     LEFT JOIN user_agent_runtime_settings su ON su.user_id = sa.sponsor_id
                     WHERE l.delivery_id = {delivery_id} AND l.parent_run_id = COALESCE({run_parent}, l.parent_run_id)
                       AND sa.revoked_at IS NULL AND sa.sponsor_id IS NOT NULL
                       AND COALESCE(sp.enabled, true) AND COALESCE(su.enabled, true)
                       AND COALESCE(sp.generation, 0) = source.project_runtime_generation
                       AND COALESCE(su.generation, 0) = source.sponsor_runtime_generation"
                )
                .scalar::<i32>()
                .await?
                .is_some();
                laravel::abort_unless(lineage_ok, 409)?;
            }
            laravel::abort_unless(run.assignment_activity_id == current_epoch(&issue, actor.id).await?, 409)?;
            require_lease(&issue, &actor, run.lease_id, digest).await?;
            laravel::abort_unless(receipt.payload_digest == payload_digest, 409)?;
            let result = match receipt.outcome.as_str() {
                "execution_disabled" => CommandResult::Disabled,
                "applied" => CommandResult::Applied,
                _ => return Err(laravel::abort(500)),
            };
            return Ok((SubmitOutcome::Result(result), None));
        }

        // The issue lock serializes proposals and decisions. A parked delivery
        // cannot pass the normal live-receipt fence after a lost HTTP response.
        if let Some(prior) = agent_approvals::prior_proposal(id, operation_key).await? {
            require_parked(&run, principal, &issue).await?;
            laravel::abort_unless(prior.payload_digest == payload_digest, 409)?;
            let now = laravel::now().timestamp().as_second();
            let ctl = agent_approvals::control(id).await?;
            match prior.state.as_str() {
                "pending" => {
                    laravel::abort_unless(prior.expires_at > now && ctl.as_deref() == Some("waiting"), 409)?;
                    return Ok((
                        SubmitOutcome::Result(CommandResult::Approval {
                            id: prior.id,
                            state: prior.state,
                        }),
                        None,
                    ));
                }
                "approved" => {
                    laravel::abort_unless(ctl.as_deref() == Some("resume_queued"), 409)?;
                    let cont = db::query!("SELECT * FROM agent_run_continuations WHERE run_id = {id} FOR UPDATE")
                        .select_one_as::<agent_continuations::Continuation>()
                        .await?
                        .or_abort(409)?;
                    laravel::abort_unless(cont.approval_id == Some(prior.id), 409)?;
                    if matches!(cont.state.as_str(), "ready" | "blocked") {
                        laravel::abort_unless(prior.expires_at > now, 409)?;
                        return Ok((
                            SubmitOutcome::Result(CommandResult::Approval {
                                id: prior.id,
                                state: prior.state,
                            }),
                            None,
                        ));
                    }
                    laravel::abort_unless(
                        cont.state == "claimed" && cont.lease_expires_at.is_some_and(|until| until > now),
                        409,
                    )?;
                    let claim_lease_id = cont.claim_lease_id.or_abort(409)?;
                    require_lease(&issue, &actor, claim_lease_id, digest).await?;
                    laravel::abort_unless(revision(run.issue_id).await? == expected_revision, 409)?;
                    let project = Project::find(issue.project_id).await?.or_abort(404)?;
                    if !agent_continuations::review_is_current(prior.id, &run, &project, &issue, &actor).await? {
                        let expired = prior.expires_at <= now;
                        let stale_state = if expired { "expired" } else { "stale" };
                        let approval_id = prior.id;
                        db::query!(
                            "UPDATE agent_run_approvals SET state = {stale_state}, decided_at = COALESCE(decided_at, {now}),
                             version = version + 1 WHERE id = {approval_id}"
                        )
                        .update()
                        .await?;
                        db::query!("DELETE FROM agent_run_approval_payloads WHERE approval_id = {approval_id}")
                            .delete()
                            .await?;
                        let reason = if expired { "approval_expired" } else { "approval_stale" };
                        agent_approvals::stop_run(&run, actor.id, reason).await?;
                        return Ok((SubmitOutcome::StaleApproval, None));
                    }
                    crate::services::agent_limits::admit_consumer(
                        run.project_id as u64,
                        run.agent_account_id as u64,
                    )
                    .await?;
                    require_lease(&issue, &actor, claim_lease_id, digest).await?;
                    db::query!(
                        "UPDATE agent_run_continuations SET state = 'consumed', lease_expires_at = NULL,
                         receipt_digest = NULL WHERE run_id = {id}"
                    )
                    .update()
                    .await?;
                    db::query!("DELETE FROM agent_run_controls WHERE run_id = {id}")
                        .delete()
                        .await?;
                    db::query!("UPDATE agent_runs SET lease_id = {claim_lease_id}, version = version + 1 WHERE id = {id}")
                        .update()
                        .await?;
                    let approval_id = prior.id;
                    db::query!("DELETE FROM agent_run_approval_payloads WHERE approval_id = {approval_id}")
                        .delete()
                        .await?;
                    let notification =
                        apply_fenced_command_in_tx(&run, issue, &actor, operation_key, &payload_digest, command)
                            .await?;
                    if let Some(delivery_id) = run.delivery_id {
                        let ack = laravel::now();
                        let rows = db::query!(
                            "UPDATE agent_deliveries SET acked_at = {ack}, parked_run_id = NULL
                             WHERE id = {delivery_id} AND parked_run_id = {id} AND terminal_at IS NULL AND acked_at IS NULL"
                        )
                        .update()
                        .await?;
                        laravel::abort_unless(rows == 1, 409)?;
                    }
                    return Ok((SubmitOutcome::Result(CommandResult::Applied), notification));
                }
                _ => return Err(laravel::abort(409)),
            }
        }

        let delivery = fence_for_run(principal, &issue, id).await?;
        verify_epoch(&run, &actor, &issue, delivery.as_ref(), settings).await?;
        laravel::abort_unless(agent_approvals::control(run.id).await?.is_none(), 409)?;
        require_lease(&issue, &actor, run.lease_id, digest).await?;
        laravel::abort_unless(revision(run.issue_id).await? == expected_revision, 409)?;
        let preview = command_preview(&actor, &issue, command).await?;
        let policy = agent_approvals::policy_snapshot(run.project_id, run.agent_account_id, kind).await?;
        match policy.mode {
            ActionMode::Preview => return Ok((SubmitOutcome::Result(CommandResult::Preview(preview)), None)),
            ActionMode::Approval => {
                require_lease(&issue, &actor, run.lease_id, digest).await?;
                let proposal = agent_approvals::Proposal {
                    operation_key,
                    revision: expected_revision,
                    digest: &payload_digest,
                    command,
                    preview: &preview,
                };
                let approval_id = agent_approvals::propose(&run, &actor, proposal, policy).await?;
                return Ok((
                    SubmitOutcome::Result(CommandResult::Approval {
                        id: approval_id,
                        state: "pending".to_owned(),
                    }),
                    None,
                ));
            }
            ActionMode::Automatic => {}
        }

        if ISSUE_EFFECTS_ADMITTED {
            crate::services::agent_limits::admit_consumer(run.project_id as u64, run.agent_account_id as u64).await?;
            require_lease(&issue, &actor, run.lease_id, digest).await?;
            if let Some(delivery) = &delivery {
                verify_delivery(delivery, run.delivery_attempt.or_abort(409)?)?;
            }
            let notification =
                apply_fenced_command_in_tx(&run, issue, &actor, operation_key, &payload_digest, command).await?;
            if let Some(delivery) = &delivery {
                verify_delivery(delivery, run.delivery_attempt.or_abort(409)?)?;
                let delivery_id = delivery.id;
                let ack = laravel::now();
                let rows = db::query!(
                    "UPDATE agent_deliveries SET acked_at = {ack}, parked_run_id = NULL
                     WHERE id = {delivery_id} AND terminal_at IS NULL AND acked_at IS NULL"
                )
                .update()
                .await?;
                laravel::abort_unless(rows == 1, 409)?;
            }
            Ok((SubmitOutcome::Result(CommandResult::Applied), notification))
        } else {
            let count = db::query!("SELECT COUNT(*) AS id FROM agent_run_commands WHERE run_id = {id}")
                .select_one_as::<IdRow>()
                .await?
                .or_abort(500)?;
            laravel::abort_unless(count.id < MAX_COMMANDS_PER_RUN, 429)?;
            let now = laravel::now().timestamp().as_second();
            db::query!(
                "INSERT INTO agent_run_commands (run_id, operation_key, payload_digest, action_kind, outcome, created_at)
                 VALUES ({id}, {operation_key}, {payload_digest}, {kind}, 'execution_disabled', {now})"
            )
            .insert()
            .await?;
            append_event(id, "tool_result", "execution_disabled", now).await?;
            Ok((SubmitOutcome::Result(CommandResult::Disabled), None))
        }
    })
    .await?;
    if let Some(pending) = notification {
        pending.emit().await;
    }
    match outcome {
        SubmitOutcome::Result(result) => Ok(result),
        SubmitOutcome::StaleApproval => Err(laravel::abort_with(409, "The approval is no longer current.")),
    }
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
        let (actor, settings) = authorize_locked(principal, &issue, required).await?;
        let delivery = fence_for_run(principal, &issue, id).await?;
        let run = lock_run(id).await?;
        laravel::abort_unless(belongs_to(&run, principal, &issue), 404)?;
        laravel::abort_unless(run.state == "running", 409)?;
        verify_epoch(&run, &actor, &issue, delivery.as_ref(), settings).await?;
        laravel::abort_unless(agent_approvals::control(run.id).await?.is_none(), 409)?;
        let count = db::query!(
            "SELECT COUNT(*) AS id FROM agent_run_events
             WHERE run_id = {id} AND event_kind IN ('doc_read', 'memory_read')"
        )
        .select_one_as::<IdRow>()
        .await?
        .or_abort(500)?;
        laravel::abort_unless(count.id < MAX_CONTEXT_READS, 429)?;

        let (kind, reference_id, result) = match reference {
            ContextReference::Doc(doc_id) => {
                let page = Page::find(doc_id)
                    .await?
                    .filter(|page| !page.is_deleted() && !page.is_archived())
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
                let project = Project::find(issue.project_id).await?.or_abort(404)?;
                laravel::abort_unless(project.organization_id == issue.organization_id, 404)?;
                actor.authorize(ProjectPolicy::browse, &project).await?;
                let credential = PersonalApiToken::find(principal.credential_id).await?.or_abort(403)?;
                let scopes = SourceScopes::from_grants(&actor, &credential.scopes.0);
                let memory = readable_memory(&actor, &project, &scopes, memory_id)
                    .await?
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
