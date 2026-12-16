use hmac::{Hmac, KeyInit, Mac};
use integration_sync::Decision;
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Sha256;

use super::{Actor, SCOPE, context, domain::Sample};
use crate::actions::sync::{self, Lease, Request, Step};
use crate::models::SyncPolicy;

#[derive(Serialize, Deserialize)]
pub(super) struct Entry {
    pub kind: String,
    pub source_id: String,
    pub checksum: String,
    pub source_version: String,
    pub target_id: Option<i64>,
    pub target_version: Option<String>,
    pub decision: Decision,
}

async fn snapshot(request: &Request, sample: &Sample) -> laravel::Result<Value> {
    let mut items = Vec::new();
    for node in sample.nodes() {
        let plan = sync::item::plan(sample, request, &node).await?;
        // A static sample cannot acquire a new version. Treat a changed mapping
        // after import as a conflict, not a request to mutate real project data.
        let decision = if plan.decision == Decision::Update {
            Decision::Conflict
        } else {
            plan.decision
        };
        items.push(Entry {
            kind: node.key.kind.clone(),
            source_id: node.key.source_id(),
            checksum: node.checksum(),
            source_version: node.version,
            target_id: plan.mapped.map(|t| t.id),
            target_version: plan.record.map(|r| r.version),
            decision,
        });
    }
    Ok(
        json!({"actor":request.actor_id,"org":request.organization_id,"connection":request.connection_id,
        "revision":request.revision_id,"scope":request.scope,"mode":request.mode,"mapping":sample.rules,
        "project_guard":sample.guard,"items":items}),
    )
}

async fn signature(request: &Request, manifest: &Value) -> laravel::Result<Hmac<Sha256>> {
    let id = request.connection_id;
    let scope = SCOPE;
    let generation = db::query!(
        "SELECT generation FROM sync_checkpoints WHERE connection_id = {id}
        AND scope = {scope} FOR UPDATE"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default();
    let config = laravel::config();
    let key = config
        .app
        .key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .or_abort(503)?;
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).map_err(|_| laravel::abort(503))?;
    mac.update(b"sync-wizard:v1:");
    mac.update(&generation.to_be_bytes());
    mac.update(manifest.to_string().as_bytes());
    Ok(mac)
}

pub async fn preview(actor: Actor, revision: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let (request, sample) = context(actor, revision).await?;
        let manifest = snapshot(&request, &sample).await?;
        let seal = hex::encode(signature(&request, &manifest).await?.finalize().into_bytes());
        let items = manifest["items"]
            .as_array()
            .or_abort(500)?
            .iter()
            .map(|row| json!({"kind":row["kind"],"source_id":row["source_id"],"decision":row["decision"]}))
            .collect::<Vec<_>>();
        Ok(json!({"items":items,"revision_id":revision,"seal":seal}))
    })
    .await
}

async fn attempt(id: i64, run: i64) -> laravel::Result<()> {
    db::query!("INSERT INTO sync_wizard_attempts (wizard_id, run_id) VALUES ({id}, {run})")
        .statement()
        .await?;
    Ok(())
}

pub async fn confirm(actor: Actor, revision: i64, seal: &str) -> laravel::Result<i64> {
    db::transaction(async |_| {
        let (request, sample) = context(actor, revision).await?;
        let manifest = snapshot(&request, &sample).await?;
        let bytes = hex::decode(seal).map_err(|_| laravel::abort(409))?;
        signature(&request, &manifest)
            .await?
            .verify_slice(&bytes)
            .map_err(|_| laravel::abort(409))?;
        abort_unless(
            manifest["items"]
                .as_array()
                .or_abort(500)?
                .iter()
                .all(|row| matches!(row["decision"].as_str(), Some("create" | "unchanged"))),
            409,
        )?;
        let lease = sync::start(&request).await?;
        abort_unless(sync::checkpoint(&lease).await?.blocked_id.is_none(), 409)?;
        let run = lease.run_id;
        let project = sample.rules.project_id;
        let body = manifest.to_string();
        db::query!(
            "INSERT INTO sync_wizard_runs (id, active_run_id, project_id, manifest, expected, state)
             VALUES ({run}, {run}, {project}, {body}::text::jsonb, {body}::text::jsonb, 'running')"
        )
        .statement()
        .await?;
        attempt(run, run).await?;
        Ok(run)
    })
    .await
}

#[derive(db::FromRow)]
pub(super) struct Run {
    pub active_run_id: i64,
    pub connection_id: i64,
    pub revision_id: i64,
    pub generation: i64,
    pub state: String,
    pub processed: i32,
    pub project_id: i64,
    pub manifest: String,
    pub expected: String,
    pub live: bool,
    pub current: bool,
}

impl Run {
    fn lease(&self, request: Request) -> Lease {
        Lease {
            request,
            run_id: self.active_run_id,
            generation: self.generation,
        }
    }

    async fn checked(&self, actor: Actor) -> laravel::Result<(Lease, Sample, Value)> {
        let (request, sample) = context(actor, self.revision_id).await?;
        let expected: Value = serde_json::from_str(&self.expected).map_err(|_| laravel::abort(500))?;
        abort_unless(
            self.connection_id == request.connection_id
                && sample.rules.project_id == self.project_id
                && expected == snapshot(&request, &sample).await?,
            409,
        )?;
        Ok((self.lease(request), sample, expected))
    }
}

pub(super) async fn load(actor: Actor, id: i64) -> laravel::Result<Run> {
    let Actor { user, org } = actor;
    SyncPolicy::authorize(user, org).await?;
    db::query!(
        "SELECT w.active_run_id, r.connection_id, r.revision_id, r.generation, w.state, w.processed,
                w.project_id, w.manifest::text AS manifest, w.expected::text AS expected,
                c.generation = r.generation AS current, (c.generation = r.generation AND r.state = 'running' AND c.lease_until IS NOT NULL
                 AND c.lease_until > clock_timestamp()) AS live
         FROM sync_wizard_runs w JOIN sync_runs r ON r.id = w.active_run_id
         JOIN sync_connections s ON s.id = r.connection_id
         JOIN sync_checkpoints c ON c.connection_id = r.connection_id AND c.scope = r.scope
         WHERE w.id = {id} AND r.actor_id = {user} AND s.organization_id = {org} AND s.provider = 'sample'
         FOR UPDATE OF w"
    ).select_one_as::<Run>().await?.or_abort(404)
}

pub async fn control(actor: Actor, id: i64, action: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        let run = load(actor, id).await?;
        abort_unless(run.current, 409)?;
        let (lease, _, _) = run.checked(actor).await?;
        match action {
            "pause" if run.state == "running" && run.live => {
                let point = sync::checkpoint(&lease).await?;
                sync::stop(&lease, point.position, false).await?;
                db::query!("UPDATE sync_wizard_runs SET state = 'paused' WHERE id = {id}")
                    .update()
                    .await?;
            }
            "resume" if matches!(run.state.as_str(), "paused" | "blocked") || (run.state == "running" && !run.live) => {
                let next = sync::start(&lease.request).await?.run_id;
                attempt(id, next).await?;
                db::query!("UPDATE sync_wizard_runs SET state = 'running', active_run_id = {next} WHERE id = {id}")
                    .update()
                    .await?;
            }
            _ => return Err(laravel::abort(409)),
        }
        Ok(())
    })
    .await
}

/// A queued step is pinned to one generation and ordinal. A duplicate job or a
/// paused/expired worker can never silently apply the next unapproved item.
pub async fn step(actor: Actor, id: i64, active: i64, index: i32) -> laravel::Result<()> {
    db::transaction(async |_| {
        let run = load(actor, id).await?;
        abort_unless(
            run.state == "running" && run.active_run_id == active && run.processed == index && run.live,
            409,
        )?;
        let (lease, sample, mut expected) = run.checked(actor).await?;
        let nodes = sample.nodes();
        let node = nodes.get(index as usize).or_abort(409)?;
        let point = sync::checkpoint(&lease).await?;
        let position = point.position.checked_add(1).or_abort(409)?;
        let cursor = format!("sample:{id}:{index}");
        let item = Step {
            node,
            cursor: &cursor,
            position,
        };
        let outcome = Box::pin(sync::apply(&sample, &lease, &item)).await;
        if !outcome.is_ok_and(Decision::advances) {
            // A caught adapter failure committed only the error receipt, not its domain write.
            sync::stop(&lease, point.position, false).await?;
            db::query!("UPDATE sync_wizard_runs SET state = 'blocked' WHERE id = {id}")
                .update()
                .await?;
            return Ok(());
        }
        let (_, validated) = context(actor, run.revision_id).await?;
        let after = snapshot(&lease.request, &validated).await?;
        let current = &after["items"][index as usize];
        abort_unless(current["decision"] == "unchanged", 409)?;
        expected["items"][index as usize] = current.clone();
        abort_unless(expected == after, 409)?;
        let processed = index + 1;
        let done = processed as usize == nodes.len();
        if done {
            sync::stop(&lease, position, true).await?;
        }
        let state = if done { "completed" } else { "running" };
        let body = expected.to_string();
        db::query!(
            "UPDATE sync_wizard_runs SET processed = {processed}, expected = {body}::text::jsonb,
             state = {state} WHERE id = {id}"
        )
        .update()
        .await?;
        Ok(())
    })
    .await
}
