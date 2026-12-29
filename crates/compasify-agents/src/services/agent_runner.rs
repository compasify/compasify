//! Opt-in built-in worker with durable, at-most-one outbound step per delivery.
//! A model suggestion is stored separately and never applies an issue mutation.
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use compasify_agent_runtime::{
    ActionMode, Command, SettingsFence,
    provider::{self, Provider, Suggestion},
};
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use reqwest::Url;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::actions::{
    agent_approvals, agent_continuations,
    agent_runs::{self, PendingNotification, lock_issue, revision},
};
use crate::models::{AgentAccount, AgentDelivery, Issue, IssuePolicy, PersonalApiToken, Project, User, WorkLease};
use crate::services::{
    agent_limits::{self, Admission, Outcome},
    agent_runtime_settings,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindingInput {
    pub subscription_id: i64,
    pub enabled: bool,
    pub provider: Provider,
    pub model: String,
    pub api_key: Option<String>,
    pub expected_version: i64,
}

#[derive(db::FromRow)]
struct Binding {
    subscription_id: i64,
    organization_id: i64,
    project_id: i64,
    account_id: i64,
    provider: String,
    model: String,
    secret_ciphertext: Option<String>,
    enabled: bool,
    version: i64,
}

#[derive(db::FromRow)]
struct Candidate {
    id: i64,
    issue_id: i64,
    subscription_id: i64,
    account_id: i64,
    attempts: i32,
    binding_version: i64,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

struct Step {
    id: i64,
    issue: u64,
    credential: u64,
    lease: u64,
    attempt: i32,
    settings: SettingsFence,
    revision: String,
    summary: String,
    binding: Binding,
}

fn flag(key: &str) -> bool {
    std::env::var(key).is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

fn global_enabled() -> bool {
    flag("COMPASIFY_AGENT_RUNNER_ENABLED")
}

fn time() -> i64 {
    laravel::now().timestamp().as_second()
}

fn credential_aad(org: i64, project: i64, account: i64, subscription: i64) -> String {
    format!("compasify.agent-runner.v1:{org}:{project}:{account}:{subscription}")
}

fn endpoint(provider: Provider) -> Result<Url, &'static str> {
    let (port_key, default_port, path) = match provider {
        Provider::Openai => {
            if !flag("COMPASIFY_AGENT_OPENAI_ALLOWED") {
                return Err("cloud provider not enabled");
            }
            return Url::parse("https://api.openai.com/v1/chat/completions").map_err(|_| "invalid provider endpoint");
        }
        Provider::Ollama => ("COMPASIFY_OLLAMA_PORT", 11434, "/api/chat"),
        Provider::Vllm => ("COMPASIFY_VLLM_PORT", 8000, "/v1/chat/completions"),
    };
    let port = match std::env::var(port_key) {
        Ok(raw) => raw
            .parse::<u16>()
            .ok()
            .filter(|v| *v > 0)
            .ok_or("invalid operator port")?,
        Err(std::env::VarError::NotPresent) => default_port,
        Err(_) => return Err("invalid operator port"),
    };
    // The server accepts ports, not caller-controlled URLs, hosts or IP ranges.
    let socket = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    Url::parse(&format!("http://{socket}{path}")).map_err(|_| "invalid provider endpoint")
}

fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 128
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'))
}

pub async fn configure(user: &User, project: &Project, input: BindingInput) -> laravel::Result<()> {
    agent_approvals::require_admin(user, project, true).await?;
    laravel::abort_unless(
        input.subscription_id > 0
            && input.expected_version >= 0
            && input.model.len() <= 128
            && (!input.enabled || valid_model(&input.model)),
        422,
    )?;
    if let Some(raw) = input.api_key.as_deref() {
        laravel::abort_unless(
            input.provider == Provider::Openai
                && (8..=512).contains(&raw.len())
                && raw.bytes().all(|b| b.is_ascii_graphic()),
            422,
        )?;
    }
    if input.enabled {
        laravel::abort_unless(global_enabled() && endpoint(input.provider).is_ok(), 403)?;
    }
    let org = project.organization_id as i64;
    let pid = project.id as i64;
    let id = input.subscription_id;
    db::transaction(async |_| {
        let account = db::query!(
            "SELECT a.id FROM agent_subscriptions s JOIN agent_accounts a ON a.id = s.agent_account_id
             WHERE s.id = {id} AND a.project_id = {pid} AND a.organization_id = {org} AND a.revoked_at IS NULL
             FOR UPDATE OF a"
        ).select_one_as::<IdRow>().await?.or_abort(404)?.id;
        let current=db::query!("SELECT * FROM agent_runner_bindings WHERE subscription_id = {id} FOR UPDATE")
            .select_one_as::<Binding>().await?;
        spawnable_configuration(&input,current.as_ref())?;
        laravel::abort_unless(current.as_ref().map_or(0,|b|b.version)==input.expected_version,409)?;
        if input.enabled {
            runner_identity(account).await?;
        }
        if input.enabled && !current.as_ref().is_some_and(|b|b.enabled) {
            let at=laravel::now();
            let busy=db::query!(
                "SELECT d.id FROM agent_deliveries d WHERE agent_subscription_id = {id} AND acked_at IS NULL
                 AND terminal_at IS NULL AND (parked_run_id IS NOT NULL OR
                 (receipt_hash IS NOT NULL AND available_at > {at}) OR
                 EXISTS (SELECT 1 FROM agent_logical_delivery_runs l WHERE l.delivery_id = d.id) OR
                 EXISTS (SELECT 1 FROM agent_run_delivery_lineage l WHERE l.delivery_id = d.id)) LIMIT 1"
            ).scalar::<i64>().await?;
            laravel::abort_unless(busy.is_none(),409)?;
        }
        let provider=input.provider.name();
        let model=input.model.as_str();
        let enabled=input.enabled;
        let secret=if let Some(key)=input.api_key.as_deref() {
            Some(crate::config::services::app_secret_cipher().and_then(|c|
                c.encrypt_str(key,credential_aad(org,pid,account,id).as_bytes())
            ).map_err(|_|laravel::abort(422))?)
        } else if input.provider==Provider::Openai {
            current.filter(|b|b.provider==provider).and_then(|b|b.secret_ciphertext)
        } else { None };
        db::query!(
            "INSERT INTO agent_runner_bindings (subscription_id,organization_id,project_id,account_id,provider,
                 model,secret_ciphertext,enabled) VALUES ({id},{org},{pid},{account},{provider},{model},{secret},{enabled})
             ON CONFLICT (subscription_id) DO UPDATE SET provider=EXCLUDED.provider,model=EXCLUDED.model,
               secret_ciphertext=EXCLUDED.secret_ciphertext,enabled=EXCLUDED.enabled,version=agent_runner_bindings.version+1"
        ).insert().await?;
        crate::services::audit_logger::AuditLogger::record(project.organization_id,Some(user.id),"agents","agent.runner_binding_changed",
            Some("project"),Some(project.id),"Changed an agent runner binding",
            serde_json::json!({"subscription_id":id,"provider":provider,"enabled":enabled}),None).await?;
        Ok(())
    }).await
}

fn spawnable_configuration(input: &BindingInput, current: Option<&Binding>) -> laravel::Result<()> {
    laravel::abort_unless(
        !input.enabled
            || input.provider != Provider::Openai
            || input.api_key.is_some()
            || current.is_some_and(|b| b.provider == "openai" && b.secret_ciphertext.is_some()),
        422,
    )
}

fn runner_lease_digest(project: i64, account: i64, delivery: i64, binding_version: i64) -> String {
    hex::encode(Sha256::digest(
        format!("compasify:runner:v1\0{project}:{account}:{delivery}:{binding_version}").as_bytes(),
    ))
}

// The internal lease does not use a bearer but needs the same explicit grants
// as the REST claim, lease and run endpoints.
fn runner_scopes(scopes: &[String]) -> bool {
    ["read:issues", "work:events", "work:runs", "write:issues"]
        .iter()
        .all(|name| scopes.iter().any(|scope| scope == *name))
}

fn suggestion_scoped(scopes: &[String], command: &Command) -> bool {
    runner_scopes(scopes)
        && match command {
            Command::Summary { .. } => true,
            Command::Comment { .. } => scopes.iter().any(|scope| scope == "write:comments"),
            Command::Transition { .. } => false,
        }
}

async fn runner_identity(account: i64) -> laravel::Result<(AgentAccount, User, PersonalApiToken)> {
    let account = db::query!("SELECT * FROM agent_accounts WHERE id = {account} FOR UPDATE")
        .select_one_as::<AgentAccount>()
        .await?
        .or_abort(404)?;
    let token_id = account.token_id.or_abort(403)? as i64;
    let token = db::query!("SELECT * FROM personal_api_tokens WHERE id = {token_id} FOR UPDATE")
        .select_one_as::<PersonalApiToken>()
        .await?
        .or_abort(403)?;
    let actor = User::find(account.user_id).await?.or_abort(403)?;
    laravel::abort_unless(
        account.accepts(&actor, &token).await?
            && token.expires_at.is_some_and(|t| !t.is_past())
            && runner_scopes(&token.scopes.0),
        403,
    )?;
    Ok((account, actor, token))
}

async fn current_agent(issue: &Issue, account: i64) -> laravel::Result<(User, PersonalApiToken, SettingsFence)> {
    let (account, actor, token) = runner_identity(account).await?;
    laravel::abort_unless(
        account.project_id == issue.project_id
            && account.organization_id == issue.organization_id
            && issue.assignee_id == Some(actor.id),
        403,
    )?;
    actor.authorize(IssuePolicy::view, issue).await?;
    actor.authorize(IssuePolicy::work, issue).await?;
    let fence = agent_runtime_settings::lock_admission(issue.project_id, account.sponsor_id.or_abort(403)?).await?;
    Ok((actor, token, fence))
}

fn operation(id: i64) -> String {
    format!("runner-delivery-{id}")
}

async fn claim(row: &Candidate) -> laravel::Result<Option<Step>> {
    db::transaction(async |_| {
        let issue=lock_issue(row.issue_id as u64).await?;
        let (actor,token,settings)=current_agent(&issue,row.account_id).await?;
        let subscription=row.subscription_id;
        let binding=db::query!("SELECT * FROM agent_runner_bindings WHERE subscription_id = {subscription} FOR UPDATE")
            .select_one_as::<Binding>().await?.or_abort(404)?;
        laravel::abort_unless(binding.enabled && binding.project_id==issue.project_id as i64
            && binding.organization_id==issue.organization_id as i64 && binding.account_id==row.account_id
            && binding.version == row.binding_version,403)?;
        let provider=Provider::parse(&binding.provider).or_abort(422)?;
        laravel::abort_unless(endpoint(provider).is_ok() && valid_model(&binding.model),403)?;
        agent_runs::current_epoch(&issue,actor.id).await?;
        laravel::abort_unless(!agent_approvals::blocked_issue(issue.id).await?,409)?;
        let id=row.id;
        let stored_issue=issue.id as i64;
        let mut d=db::query!(
            "SELECT d.* FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
             WHERE d.id = {id} AND s.id = {subscription} AND d.issue_id = {stored_issue}
               AND s.event_kind IN ('issue.assigned','issue.transitioned')
               AND NOT EXISTS (SELECT 1 FROM agent_runner_steps r WHERE r.delivery_id = d.id)
               AND NOT EXISTS (SELECT 1 FROM agent_logical_delivery_runs l WHERE l.delivery_id = d.id)
               AND NOT EXISTS (SELECT 1 FROM agent_run_delivery_lineage l WHERE l.delivery_id = d.id)
               AND NOT EXISTS (SELECT 1 FROM issue_activities a WHERE a.issue_id = d.issue_id
                 AND a.field_name = 'assignee_id' AND a.id > d.issue_activity_id)
             FOR UPDATE OF d"
        ).select_one_as::<AgentDelivery>().await?.or_abort(404)?;
        let now: Timestamp=laravel::now().into();
        laravel::abort_unless(d.attempts==row.attempts && d.available_at<=now && d.acked_at.is_none()
            && d.terminal_at.is_none() && d.parked_run_id.is_none(),409)?;
        if d.exhausted() {
            d.dead_letter("attempts_exhausted",now).await?;
            return Ok(None);
        }
        let latest=WorkLease::query().filter(WorkLease::issue_id.eq(issue.id)).order_by(WorkLease::id.desc()).first().await?;
        laravel::abort_unless(latest.is_none_or(|lease|lease.expires_at<=now),409)?;
        let op=operation(id);
        if agent_limits::reserve(binding.project_id,binding.account_id,&op,provider::RESERVED_TOKENS).await? != Admission::Reserved {
            return Ok(None);
        }
        let digest=runner_lease_digest(binding.project_id,binding.account_id,id,binding.version);
        let lease=create!(WorkLease{issue_id:issue.id,user_id:actor.id,credential_digest:&digest,expires_at:now+120.seconds()}).await?;
        let attempt=d.attempts.checked_add(1).ok_or_else(||laravel::abort(409))?;
        update!(d { attempts:attempt, available_at:now+120.seconds(), receipt_hash:None }).await?;
        let credential=token.id as i64;
        let lease_id=lease.id as i64;
        let project=binding.project_id;
        let account=binding.account_id;
        let version=binding.version;
        let project_generation=settings.project_generation;
        let sponsor_generation=settings.sponsor_generation;
        let revision=revision(stored_issue).await?;
        let time=time();
        db::query!(
            "INSERT INTO agent_runner_steps(delivery_id,subscription_id,project_id,account_id,credential_id,work_lease_id,
                delivery_attempt,settings_project_generation,settings_sponsor_generation,binding_version,issue_revision,phase,started_at)
             VALUES ({id},{subscription},{project},{account},{credential},{lease_id},{attempt},{project_generation},
                {sponsor_generation},{version},{revision},'reserved',{time})"
        ).insert().await?;
        let summary=issue.summary.chars().take(450).collect();
        Ok(Some(Step{id,issue:issue.id,credential:token.id,lease:lease.id,attempt,settings,revision,summary,binding}))
    }).await
}

async fn model(step: &Step) -> Result<Suggestion, &'static str> {
    let provider = Provider::parse(&step.binding.provider).ok_or("invalid provider")?;
    let url = endpoint(provider)?;
    let payload = provider::request_body(provider, &step.binding.model, &step.summary)?;
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .tls_backend_rustls()
        .no_proxy()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| "provider transport unavailable")?;
    let mut req = client.post(url).json(&payload);
    if provider == Provider::Openai {
        let b = &step.binding;
        let raw = b.secret_ciphertext.as_deref().ok_or("missing cloud configuration")?;
        let key = crate::config::services::app_secret_cipher()
            .and_then(|c| {
                c.decrypt_str(
                    raw,
                    credential_aad(b.organization_id, b.project_id, b.account_id, b.subscription_id).as_bytes(),
                )
            })
            .map_err(|_| "invalid credential reference")?;
        req = req.bearer_auth(&key);
    }
    let mut response = req.send().await.map_err(|_| "provider I/O uncertain")?;
    if !response.status().is_success() {
        return Err("provider declined the request");
    }
    if response
        .content_length()
        .is_some_and(|x| x > provider::MAX_RESPONSE_BYTES as u64)
    {
        return Err("provider response too large");
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "provider I/O uncertain")? {
        if bytes.len().saturating_add(chunk.len()) > provider::MAX_RESPONSE_BYTES {
            return Err("provider response too large");
        }
        bytes.extend_from_slice(&chunk);
    }
    provider::decode(provider, &bytes)
}

async fn check_before_io(step: &Step) -> laravel::Result<()> {
    laravel::abort_unless(global_enabled(), 403)?;
    db::transaction(async |_| {
        let issue = lock_issue(step.issue).await?;
        let (user, credential, settings) = current_agent(&issue, step.binding.account_id).await?;
        laravel::abort_unless(credential.id == step.credential && settings == step.settings, 409)?;
        let id = step.id;
        let subscription = step.binding.subscription_id;
        let current =
            db::query!("SELECT * FROM agent_runner_bindings WHERE subscription_id = {subscription} FOR UPDATE")
                .select_one_as::<Binding>()
                .await?
                .or_abort(409)?;
        let delivery = db::query!("SELECT * FROM agent_deliveries WHERE id = {id} FOR UPDATE")
            .select_one_as::<AgentDelivery>()
            .await?
            .or_abort(409)?;
        let d = runner_lease_digest(current.project_id, current.account_id, id, current.version);
        agent_limits::require_dispatch(current.project_id, current.account_id, &operation(id)).await?;
        crate::actions::agent_runs::require_lease(&issue, &user, step.lease as i64, &d).await?;
        let now: Timestamp = laravel::now().into();
        laravel::abort_unless(
            current.enabled
                && current.version == step.binding.version
                && delivery.attempts == step.attempt
                && delivery.terminal_at.is_none()
                && delivery.acked_at.is_none()
                && delivery.available_at > now
                && revision(step.issue as i64).await? == step.revision,
            409,
        )
    })
    .await
}

async fn finish(step: &Step, response: Result<Suggestion, &'static str>) -> laravel::Result<()> {
    let op = operation(step.id);
    let used = response.as_ref().ok().and_then(|v| v.reported_tokens);
    let outcome = match &response {
        // A valid provider response without usage still costs the full
        // reservation, but it is not a failed execution or failed probe.
        Ok(_) => Outcome::Success {
            actual: used.unwrap_or(provider::RESERVED_TOKENS),
        },
        Err(_) => Outcome::Unknown,
    };
    agent_limits::settle(step.binding.project_id, step.binding.account_id, &op, outcome).await?;
    let id = step.id;
    let result=db::transaction(async |_| {
        let issue=lock_issue(step.issue).await?;
        let (user,credential,settings)=current_agent(&issue,step.binding.account_id).await?;
        let subscription=step.binding.subscription_id;
        let current=db::query!("SELECT * FROM agent_runner_bindings WHERE subscription_id = {subscription} FOR UPDATE")
            .select_one_as::<Binding>().await?.or_abort(409)?;
        let delivery=db::query!("SELECT * FROM agent_deliveries WHERE id = {id} FOR UPDATE")
            .select_one_as::<AgentDelivery>().await?.or_abort(409)?;
        let now: Timestamp=laravel::now().into();
        let digest=runner_lease_digest(current.project_id,current.account_id,id,current.version);
        crate::actions::agent_runs::require_lease(&issue,&user,step.lease as i64,&digest).await?;
        laravel::abort_unless(current.enabled && current.version==step.binding.version && credential.id==step.credential
            && settings==step.settings && delivery.attempts==step.attempt && delivery.terminal_at.is_none()
            && delivery.acked_at.is_none() && delivery.available_at>now && revision(step.issue as i64).await?==step.revision,409)?;
        let state=match response {
            Ok(suggestion) => {
                if let Some(command)=suggestion.command {
                    // Validate against actual domain policy, then handle by configured mode.
                    if suggestion_scoped(&credential.scopes.0, &command)
                        && crate::actions::agent_runs::authorize_command(&command,&user,&issue).await.is_ok()
                        && let Ok(preview) = crate::actions::agent_runs::command_preview(&user,&issue,&command).await
                    {
                        let payload=serde_json::to_value(&command).map_err(|_|laravel::abort(500))?;
                        let policy = agent_approvals::policy_snapshot(current.project_id,current.account_id,command.kind()).await?;
                        let mode = policy.mode.storage();
                        let issue_id_i64 = issue.id as i64;
                        match policy.mode {
                            ActionMode::Preview => {
                                db::query!(
                                    "INSERT INTO agent_runner_suggestions(delivery_id,issue_id,payload,admission_mode)
                                     VALUES ({id},{issue_id_i64},{payload},{mode})"
                                ).insert().await?;
                                ("suggested", None)
                            }
                            ActionMode::Approval => {
                                let run = agent_runs::create_runner_run_in_tx(
                                    &issue, &user, current.account_id, step.credential as i64, step.lease as i64, settings,
                                ).await?;
                                let op = operation(id);
                                let digest = command.digest(&step.revision).map_err(|_| laravel::abort(500))?;
                                let approval_id = agent_approvals::propose(
                                    &run,
                                    &user,
                                    agent_approvals::Proposal {
                                        operation_key: &op,
                                        revision: &step.revision,
                                        digest: &digest,
                                        command: &command,
                                        preview: &preview,
                                    },
                                    policy,
                                ).await?;
                                let run_id = run.id;
                                db::query!(
                                    "INSERT INTO agent_runner_suggestions(delivery_id,issue_id,payload,admission_mode,run_id,approval_id)
                                     VALUES ({id},{issue_id_i64},{payload},{mode},{run_id},{approval_id})"
                                ).insert().await?;
                                ("suggested", None)
                            }
                            ActionMode::Automatic => {
                                agent_limits::admit_consumer(current.project_id as u64, current.account_id as u64).await?;
                                let run = agent_runs::create_runner_run_in_tx(
                                    &issue, &user, current.account_id, step.credential as i64, step.lease as i64, settings,
                                ).await?;
                                let run_id = run.id;
                                db::query!(
                                    "INSERT INTO agent_runner_suggestions(delivery_id,issue_id,payload,admission_mode,run_id)
                                     VALUES ({id},{issue_id_i64},{payload},{mode},{run_id})"
                                ).insert().await?;
                                let op = operation(id);
                                let digest = command.digest(&step.revision).map_err(|_| laravel::abort(500))?;
                                let note = agent_runs::apply_fenced_command_in_tx(
                                    &run, issue, &user, &op, &digest, &command,
                                ).await?;
                                let end = time();
                                db::query!(
                                    "UPDATE agent_runs SET state = 'stopped', ended_at = {end}, version = version + 1 WHERE id = {run_id}"
                                ).update().await?;
                                agent_runs::append_event(run_id, "state", "run_completed", end).await?;
                                ("suggested", note)
                            }
                        }
                    } else { ("no_action", None) }
                } else { ("no_action", None) }
            }
            Err(_) => ("unknown", None),
        };
        let (state, pending_note) = state;
        if state=="unknown" {
            delivery.dead_letter("runner_unknown",now).await?;
        } else {
            db::query!("UPDATE agent_deliveries SET acked_at = {now} WHERE id = {id}").update().await?;
        }
        let lease=step.lease as i64;
        db::query!("UPDATE work_leases SET expires_at = {now} WHERE id = {lease} AND expires_at > {now}").update().await?;
        let end=time();
        db::query!(
            "UPDATE agent_runner_steps SET phase = {state},finished_at = {end},reported_tokens = {used}
             WHERE delivery_id = {id} AND phase = 'reserved'"
        ).update().await?;
        Ok(pending_note)
    }).await;
    match result {
        Ok(pending_note) => {
            if let Some(pending) = pending_note {
                pending.emit().await;
            }
            Ok(())
        }
        Err(err) if matches!(err.status().as_u16(), 403 | 404 | 409 | 429) => stop_step(step).await,
        Err(err) => Err(err),
    }
}

async fn stop_step(step: &Step) -> laravel::Result<()> {
    let id = step.id;
    let lease = step.lease as i64;
    let attempt = step.attempt;
    let issue_id = step.issue as i64;
    db::transaction(async |_| {
        // The issue may have been deleted; its cascaded delivery needs no update.
        db::query!("SELECT id FROM issues WHERE id = {issue_id} FOR UPDATE").scalar::<i64>().await?;
        let delivery=db::query!("SELECT * FROM agent_deliveries WHERE id = {id} AND attempts = {attempt} FOR UPDATE")
            .select_one_as::<AgentDelivery>().await?;
        let at=laravel::now().timestamp();
        if let Some(row)=delivery {
            row.dead_letter("runner_stopped",at).await?;
        }
        db::query!("UPDATE work_leases SET expires_at = {at} WHERE id = {lease} AND expires_at > {at}")
            .update().await?;
        let now=time();
        db::query!("UPDATE agent_runner_steps SET phase = 'stopped',finished_at = {now} WHERE delivery_id = {id} AND phase = 'reserved'")
            .update().await?;
        Ok(())
    }).await
}

pub async fn recover_unknown() -> laravel::Result<()> {
    let before = time() - 180;
    let rows = db::query!(
        "SELECT delivery_id AS id FROM agent_runner_steps WHERE phase='reserved'
         AND started_at <= {before} ORDER BY started_at,delivery_id LIMIT 30"
    )
    .select_as::<IdRow>()
    .await?;
    for step in rows {
        let id = step.id;
        db::transaction(async |_| {
            db::query!(
                "SELECT i.id FROM issues i JOIN agent_deliveries d ON d.issue_id=i.id WHERE d.id = {id} FOR UPDATE OF i"
            )
            .scalar::<i64>()
            .await?;
            let delivery = db::query!("SELECT * FROM agent_deliveries WHERE id = {id} FOR UPDATE")
                .select_one_as::<AgentDelivery>()
                .await?;
            let now = time();
            let attempt = db::query!(
                "UPDATE agent_runner_steps SET phase='unknown',finished_at={now}
                 WHERE delivery_id={id} AND phase='reserved' AND started_at <= {before} RETURNING delivery_attempt"
            )
            .scalar::<i32>()
            .await?;
            if let (Some(delivery), Some(attempt)) = (delivery, attempt)
                && delivery.attempts == attempt
            {
                delivery
                    .dead_letter("runner_unknown", laravel::now().timestamp())
                    .await?;
            }
            Ok(())
        })
        .await?;
    }
    Ok(())
}

// Move a temporarily ineligible candidate behind other due deliveries. Keep
// attempts unchanged and never extend an expired external receipt.
async fn defer_candidate(row: &Candidate) -> laravel::Result<()> {
    let id = row.id;
    let attempts = row.attempts;
    let version = row.binding_version;
    let subscription = row.subscription_id;
    let now = laravel::now().timestamp();
    let retry_at = now + 60.seconds();
    db::query!(
        "UPDATE agent_deliveries d SET available_at = {retry_at}, receipt_hash = NULL
         WHERE d.id = {id} AND d.agent_subscription_id = {subscription} AND d.attempts = {attempts}
           AND d.available_at <= {now} AND d.acked_at IS NULL AND d.terminal_at IS NULL AND d.parked_run_id IS NULL
           AND (d.attempts::bigint - d.attempt_base) < d.attempt_cap
           AND EXISTS (SELECT 1 FROM agent_runner_bindings b WHERE b.subscription_id = {subscription}
                       AND b.version = {version} AND b.enabled)
           AND NOT EXISTS (SELECT 1 FROM agent_runner_steps r WHERE r.delivery_id = d.id)"
    )
    .update()
    .await?;
    Ok(())
}

#[derive(db::FromRow)]
struct RunnerContinuation {
    run_id: i64,
    approval_id: i64,
    delivery_id: i64,
    issue_id: i64,
    account_id: i64,
    subscription_id: i64,
}

#[derive(db::FromRow)]
struct RunnerApproval {
    operation_key: String,
    payload_digest: String,
    expires_at: i64,
}

#[derive(db::FromRow)]
struct PayloadRow {
    payload: Value,
}

async fn execute_runner_continuation(cand: &RunnerContinuation) -> laravel::Result<Option<PendingNotification>> {
    db::transaction(async |_| {
        let issue = lock_issue(cand.issue_id as u64).await?;
        let (actor, credential, settings) = current_agent(&issue, cand.account_id).await?;
        let subscription = cand.subscription_id;
        let binding =
            db::query!("SELECT * FROM agent_runner_bindings WHERE subscription_id = {subscription} FOR UPDATE")
                .select_one_as::<Binding>()
                .await?
                .or_abort(404)?;
        laravel::abort_unless(
            binding.enabled
                && binding.project_id == issue.project_id as i64
                && binding.organization_id == issue.organization_id as i64
                && binding.account_id == cand.account_id,
            403,
        )?;
        let run = agent_runs::lock_run(cand.run_id).await?;
        laravel::abort_unless(
            run.state == "running"
                && run.agent_account_id == cand.account_id
                && run.credential_id == credential.id as i64
                && agent_approvals::control(run.id).await?.as_deref() == Some("resume_queued"),
            404,
        )?;
        agent_runs::require_run_settings(&run, settings)?;
        laravel::abort_unless(
            run.assignment_activity_id == agent_runs::current_epoch(&issue, actor.id).await?,
            409,
        )?;
        let run_id = run.id;
        let cont = db::query!("SELECT * FROM agent_run_continuations WHERE run_id = {run_id} FOR UPDATE")
            .select_one_as::<agent_continuations::Continuation>()
            .await?
            .or_abort(404)?;
        let now_sec = time();
        laravel::abort_unless(agent_continuations::can_claim(&cont, now_sec), 409)?;
        if cont.claims >= 5 {
            db::query!(
                "UPDATE agent_run_approvals SET state = 'cancelled', version = version + 1
                 WHERE run_id = {run_id} AND state = 'approved'"
            )
            .update()
            .await?;
            agent_approvals::stop_run(&run, actor.id, "resume_exhausted").await?;
            return Ok(None);
        }
        laravel::abort_unless(cont.approval_id == Some(cand.approval_id), 409)?;
        let now: Timestamp = laravel::now().into();
        let latest = WorkLease::query()
            .filter(WorkLease::issue_id.eq(issue.id))
            .order_by(WorkLease::id.desc())
            .first()
            .await?;
        laravel::abort_unless(latest.is_none_or(|lease| lease.expires_at <= now), 409)?;
        let digest = runner_lease_digest(
            binding.project_id,
            binding.account_id,
            cand.delivery_id,
            binding.version,
        );
        let lease = create!(WorkLease {
            issue_id: issue.id,
            user_id: actor.id,
            credential_digest: &digest,
            expires_at: now + 120.seconds(),
        })
        .await?;
        let approval_id = cand.approval_id;
        let approval = db::query!(
            "SELECT operation_key, payload_digest, expires_at FROM agent_run_approvals
             WHERE id = {approval_id} FOR UPDATE"
        )
        .select_one_as::<RunnerApproval>()
        .await?
        .or_abort(404)?;
        let project = Project::find(issue.project_id).await?.or_abort(404)?;
        if !agent_continuations::review_is_current(approval_id, &run, &project, &issue, &actor).await? {
            let stale_state = if approval.expires_at <= time() {
                "expired"
            } else {
                "stale"
            };
            let t = time();
            db::query!(
                "UPDATE agent_run_approvals SET state = {stale_state}, decided_at = COALESCE(decided_at, {t}),
                 version = version + 1 WHERE id = {approval_id}"
            )
            .update()
            .await?;
            db::query!("DELETE FROM agent_run_approval_payloads WHERE approval_id = {approval_id}")
                .delete()
                .await?;
            let reason = if stale_state == "expired" {
                "approval_expired"
            } else {
                "approval_stale"
            };
            agent_approvals::stop_run(&run, actor.id, reason).await?;
            let lid = lease.id as i64;
            db::query!("UPDATE work_leases SET expires_at = {now} WHERE id = {lid} AND expires_at > {now}")
                .update()
                .await?;
            return Ok(None);
        }
        agent_limits::admit_consumer(run.project_id as u64, run.agent_account_id as u64).await?;
        let lease_id = lease.id as i64;
        agent_runs::require_lease(&issue, &actor, lease_id, &digest).await?;
        let raw = db::query!("SELECT payload FROM agent_run_approval_payloads WHERE approval_id = {approval_id}")
            .select_one_as::<PayloadRow>()
            .await?
            .or_abort(404)?;
        let command: Command = serde_json::from_value(raw.payload).map_err(|_| laravel::abort(422))?;
        laravel::abort_unless(suggestion_scoped(&credential.scopes.0, &command), 403)?;

        let attempts = cont.claims + 1;
        db::query!(
            "UPDATE agent_run_continuations SET state = 'consumed', claims = {attempts},
             claim_lease_id = {lease_id}, lease_expires_at = NULL, receipt_digest = NULL
             WHERE run_id = {run_id}"
        )
        .update()
        .await?;
        db::query!("DELETE FROM agent_run_controls WHERE run_id = {run_id}")
            .delete()
            .await?;
        db::query!("DELETE FROM agent_run_approval_payloads WHERE approval_id = {approval_id}")
            .delete()
            .await?;
        db::query!("UPDATE agent_runs SET lease_id = {lease_id}, version = version + 1 WHERE id = {run_id}")
            .update()
            .await?;
        let t = time();
        agent_runs::append_event(run_id, "state", "continuation_claimed", t).await?;
        let note = agent_runs::apply_fenced_command_in_tx(
            &run,
            issue,
            &actor,
            &approval.operation_key,
            &approval.payload_digest,
            &command,
        )
        .await?;
        let end = time();
        let release_at: Timestamp = laravel::now().into();
        db::query!(
            "UPDATE work_leases SET expires_at = {release_at} WHERE id = {lease_id} AND expires_at > {release_at}"
        )
        .update()
        .await?;
        db::query!(
            "UPDATE agent_runs SET state = 'stopped', ended_at = {end}, version = version + 1 WHERE id = {run_id}"
        )
        .update()
        .await?;
        agent_runs::append_event(run_id, "state", "run_completed", end).await?;
        Ok(note)
    })
    .await
}

async fn process_approved_continuations() -> laravel::Result<()> {
    let now = time();
    let candidates = db::query!(
        "SELECT c.run_id, c.approval_id, s.delivery_id, r.issue_id, r.agent_account_id AS account_id,
                st.subscription_id
         FROM agent_run_continuations c
         JOIN agent_runs r ON r.id = c.run_id
         JOIN agent_run_controls ctl ON ctl.run_id = r.id AND ctl.state = 'resume_queued'
         JOIN agent_run_approvals a ON a.id = c.approval_id AND a.state = 'approved'
         JOIN agent_runner_suggestions s ON s.run_id = r.id AND s.approval_id = a.id
         JOIN agent_runner_steps st ON st.delivery_id = s.delivery_id
         JOIN agent_runner_bindings b ON b.subscription_id = st.subscription_id AND b.enabled
         WHERE r.state = 'running'
           AND c.available_at <= {now}
           AND c.claims < 5
           AND (c.state IN ('ready', 'blocked') OR (c.state = 'claimed' AND c.lease_expires_at <= {now}))
         ORDER BY c.available_at, c.run_id LIMIT 4"
    )
    .select_as::<RunnerContinuation>()
    .await?;
    for cand in candidates {
        match execute_runner_continuation(&cand).await {
            Ok(Some(pending)) => pending.emit().await,
            Ok(None) => {}
            Err(err) if matches!(err.status().as_u16(), 403 | 404) => {
                agent_approvals::sweep_stale().await?;
            }
            Err(err) if matches!(err.status().as_u16(), 409 | 429) => {
                let run_id = cand.run_id;
                let retry_at = time() + 60;
                db::query!(
                    "UPDATE agent_run_continuations SET available_at = {retry_at}
                     WHERE run_id = {run_id} AND state IN ('ready', 'blocked')"
                )
                .update()
                .await?;
            }
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

pub async fn tick() -> laravel::Result<()> {
    recover_unknown().await?;
    if !global_enabled() {
        return Ok(());
    }
    process_approved_continuations().await?;
    let now = laravel::now().timestamp();
    let candidates = db::query!(
        "SELECT d.id,d.issue_id,s.id AS subscription_id,b.account_id,d.attempts,b.version AS binding_version
         FROM agent_deliveries d JOIN agent_subscriptions s ON s.id=d.agent_subscription_id
         JOIN agent_runner_bindings b ON b.subscription_id=s.id AND b.enabled
         WHERE d.acked_at IS NULL AND d.terminal_at IS NULL AND d.parked_run_id IS NULL AND d.available_at <= {now}
         AND b.organization_id NOT IN (SELECT id FROM organizations WHERE disabled_at IS NOT NULL)
         AND (d.attempts::bigint - d.attempt_base) < d.attempt_cap
         AND NOT EXISTS(SELECT 1 FROM agent_runner_steps r WHERE r.delivery_id=d.id)
         AND NOT EXISTS(SELECT 1 FROM agent_logical_delivery_runs l WHERE l.delivery_id=d.id)
         AND NOT EXISTS(SELECT 1 FROM agent_run_delivery_lineage l WHERE l.delivery_id=d.id)
         ORDER BY d.available_at,d.id LIMIT 4"
    )
    .select_as::<Candidate>()
    .await?;
    for row in candidates {
        match claim(&row).await {
            Ok(Some(step)) => match check_before_io(&step).await {
                Ok(()) => {
                    let response = model(&step).await;
                    finish(&step, response).await?;
                }
                Err(err) if matches!(err.status().as_u16(), 403 | 404 | 409) => {
                    agent_limits::settle(
                        step.binding.project_id,
                        step.binding.account_id,
                        &operation(step.id),
                        Outcome::AbortedBeforeIo,
                    )
                    .await?;
                    stop_step(&step).await?;
                }
                Err(err) => return Err(err),
            },
            Ok(None) => defer_candidate(&row).await?,
            Err(err) if matches!(err.status().as_u16(), 403 | 404 | 409 | 429) => defer_candidate(&row).await?,
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_storage_requires_the_same_scopes_as_an_external_command() {
        let mut scopes = ["read:issues", "work:events", "work:runs"].map(str::to_owned).to_vec();
        let summary = Command::Summary { summary: "Fix".into() };
        let comment = Command::Comment { body: "Review".into() };
        assert!(!suggestion_scoped(&scopes, &summary));
        scopes.push("write:issues".into());
        assert!(suggestion_scoped(&scopes, &summary));
        assert!(!suggestion_scoped(&scopes, &comment));
        scopes.push("write:comments".into());
        assert!(suggestion_scoped(&scopes, &comment));
        assert!(!suggestion_scoped(&scopes, &Command::Transition { transition_id: 1 }));
    }

    #[test]
    fn runner_identity_and_local_endpoint_are_not_client_controlled() {
        assert_ne!(runner_lease_digest(1, 2, 3, 4), runner_lease_digest(1, 2, 3, 5));
        for kind in [Provider::Ollama, Provider::Vllm] {
            let url = endpoint(kind).unwrap();
            assert_eq!(url.host_str(), Some("127.0.0.1"));
            assert_eq!(url.scheme(), "http");
        }
        assert!(!valid_model("model\nheader"));
    }
}
