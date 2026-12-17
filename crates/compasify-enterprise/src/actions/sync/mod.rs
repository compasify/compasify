//! Transaction boundary for connector work. Only an application-owned adapter may
//! interpret remote data as domain changes. No network or event dispatch in this module.
pub mod apps;
pub mod catalog;
pub mod collaboration;
pub mod exchange;
pub mod graph;
mod item;
pub mod jira;
pub mod profiles;
pub mod redmine;
pub mod snapshot;
pub mod wizard;

pub use item::{Domain, Inspection, Record, SourceIdentity, Step, Target, apply, preview, reverse_target};

use integration_sync::{Capabilities, Mode};
use laravel::{abort_unless, db, prelude::*};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::models::{SyncCheckpoint, SyncConnection, SyncPolicy};
use crate::services::audit_logger::AuditLogger;

#[derive(Clone, Debug)]
pub struct Request {
    pub actor_id: i64,
    pub organization_id: i64,
    pub connection_id: i64,
    pub revision_id: i64,
    pub scope: String,
    pub mode: Mode,
}

#[derive(Clone, Debug)]
pub struct Lease {
    pub request: Request,
    pub run_id: i64,
    pub generation: i64,
}

/// Called with the adapter's stable, normalized instance identity, not a credentialed URL.
pub async fn connect(
    actor: i64,
    org: i64,
    provider: &str,
    instance: &str,
    capabilities: Capabilities,
) -> laravel::Result<i64> {
    abort_unless(provider == "sample", 403)?;
    insert(actor, org, provider, instance, capabilities).await
}

async fn insert(
    actor: i64,
    org: i64,
    provider: &str,
    instance: &str,
    capabilities: Capabilities,
) -> laravel::Result<i64> {
    abort_unless(
        !instance.trim().is_empty()
            && !provider.is_empty()
            && provider.len() <= 64
            && provider
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
        422,
    )?;
    let fingerprint = hex::encode(Sha256::digest(instance.as_bytes()));
    let Capabilities { read, write } = capabilities;
    db::transaction(async |_| {
        SyncPolicy::authorize(actor, org).await?;
        db::query!(
            "INSERT INTO sync_connections
             (organization_id, provider, instance_fingerprint, can_read, can_write, created_by)
             VALUES ({org}, {provider}, {fingerprint}, {read}, {write}, {actor})
             ON CONFLICT DO NOTHING RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)
    })
    .await
}

/// Append validated field/identity mappings only. Credentials belong to the connector vault.
pub async fn revise(actor: i64, org: i64, connection: i64, rules: &Value) -> laravel::Result<i64> {
    abort_unless(rules.is_object(), 422)?;
    let rules = rules.to_string();
    db::transaction(async |_| {
        SyncPolicy::authorize(actor, org).await?;
        db::query!("SELECT id FROM sync_connections WHERE id = {connection} AND organization_id = {org} FOR UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        let epoch = apps::ledger(wizard::Actor { user: actor, org }, connection).await?;
        db::query!(
            "INSERT INTO sync_mapping_revisions (connection_id, rules, created_by,app_epoch)
             VALUES ({connection}, {rules}::text::jsonb, {actor},{epoch}) RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(500)
    })
    .await
}

async fn authorize(request: &Request) -> laravel::Result<SyncConnection> {
    let org = request.organization_id;
    let connection = request.connection_id;
    abort_unless(!request.scope.trim().is_empty() && request.scope.len() <= 256, 422)?;
    SyncPolicy::authorize(request.actor_id, org).await?;
    let source = db::query!(
        "SELECT id, organization_id, provider, instance_fingerprint, can_read, can_write
         FROM sync_connections WHERE id = {connection} AND organization_id = {org} FOR SHARE"
    )
    .select_one_as::<SyncConnection>()
    .await?
    .or_abort(404)?;
    if source.provider == "redmine" {
        snapshot::check_ledger(request).await?;
    }
    let capabilities = Capabilities {
        read: source.can_read,
        write: source.can_write,
    };
    abort_unless(request.mode.allowed(capabilities), 403)?;
    let epoch = apps::ledger(
        wizard::Actor {
            user: request.actor_id,
            org,
        },
        connection,
    )
    .await?;
    let latest =
        db::query!("SELECT id FROM sync_mapping_revisions WHERE connection_id = {connection} AND app_epoch IS NOT DISTINCT FROM {epoch}::bigint ORDER BY id DESC LIMIT 1")
            .scalar::<i64>()
            .await?;
    abort_unless(latest == Some(request.revision_id), 409)?;
    Ok(source)
}

pub async fn start(request: &Request) -> laravel::Result<Lease> {
    let connection = request.connection_id;
    let scope = &request.scope;
    let actor = request.actor_id;
    let mode = request.mode.as_str();
    let revision = request.revision_id;
    db::transaction(async |_| {
        authorize(request).await?;
        db::query!(
            "INSERT INTO sync_checkpoints (connection_id, scope) VALUES ({connection}, {scope}) ON CONFLICT DO NOTHING"
        )
        .statement()
        .await?;
        let generation = db::query!(
            "UPDATE sync_checkpoints
             SET generation = generation + 1, lease_until = clock_timestamp() + interval '2 minutes'
             WHERE connection_id = {connection} AND scope = {scope} AND NOT sealed
               AND (lease_until IS NULL OR lease_until <= clock_timestamp()) RETURNING generation"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        db::query!(
            "UPDATE sync_runs SET state = 'expired', ended_at = clock_timestamp()
             WHERE connection_id = {connection} AND scope = {scope} AND state = 'running'"
        )
        .update()
        .await?;
        let run_id = db::query!(
            "INSERT INTO sync_runs (connection_id, scope, generation, revision_id, actor_id, mode, state,app_epoch)
             SELECT {connection}, {scope}, {generation}, {revision}, {actor}, {mode}, 'running', app_epoch FROM sync_mapping_revisions WHERE id={revision} RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(500)?;
        AuditLogger::record(
            request.organization_id as u64,
            Some(actor as u64),
            "sync",
            "run.started",
            Some("sync_run"),
            Some(run_id as u64),
            "Started inbound synchronization",
            json!({"connection":connection,"revision":revision,"mode":mode}),
            None,
        )
        .await?;
        Ok(Lease {
            request: request.clone(),
            run_id,
            generation,
        })
    })
    .await
}

/// Lock in the same order as start(). The lease is always checked again *after* a
/// potentially slow domain operation, just before checkpoint/receipt commit.
async fn lock(lease: &Lease) -> laravel::Result<SyncCheckpoint> {
    let request = &lease.request;
    authorize(request).await?;
    let connection = request.connection_id;
    let scope = &request.scope;
    let actor = request.actor_id;
    let mode = request.mode.as_str();
    let revision = request.revision_id;
    let run = lease.run_id;
    let generation = lease.generation;
    db::query!(
        "SELECT c.position, c.cursor_token, c.blocked_type, c.blocked_id
         FROM sync_checkpoints c JOIN sync_runs r
         ON (c.connection_id, c.scope, c.generation) = (r.connection_id, r.scope, r.generation)
         WHERE c.connection_id = {connection} AND c.scope = {scope} AND c.generation = {generation}
           AND r.id = {run} AND r.actor_id = {actor} AND r.mode = {mode} AND r.revision_id = {revision}
           AND (r.app_epoch IS NULL OR r.app_epoch=(SELECT epoch FROM sync_app_links WHERE connection_id={connection})) AND r.state = 'running' AND NOT c.sealed AND c.lease_until > clock_timestamp()
         FOR UPDATE OF c, r"
    )
    .select_one_as::<SyncCheckpoint>()
    .await?
    .or_abort(409)
}

pub async fn checkpoint(lease: &Lease) -> laravel::Result<SyncCheckpoint> {
    db::transaction(async |_| lock(lease).await).await
}

/// End only at an explicitly verified boundary. A paused run can be continued by a
/// new generation, but even that generation must resolve the first failed item.
pub async fn stop(lease: &Lease, position: i64, complete: bool) -> laravel::Result<()> {
    let connection = lease.request.connection_id;
    let scope = &lease.request.scope;
    let run = lease.run_id;
    let state = if complete { "completed" } else { "paused" };
    let sealed = complete && lease.request.mode == Mode::Cutover;
    db::transaction(async |_| {
        let point = lock(lease).await?;
        abort_unless(
            position == point.position && (!complete || point.blocked_id.is_none()),
            409,
        )?;
        db::query!("UPDATE sync_runs SET state = {state}, ended_at = clock_timestamp() WHERE id = {run}")
            .update()
            .await?;
        let n = db::query!(
            "UPDATE sync_checkpoints SET lease_until = NULL, sealed = {sealed}
             WHERE connection_id = {connection} AND scope = {scope} AND lease_until > clock_timestamp()"
        )
        .update()
        .await?;
        abort_unless(n == 1, 409)
    })
    .await
}
