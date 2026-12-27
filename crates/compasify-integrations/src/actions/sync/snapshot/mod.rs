//! One-shot snapshot import. A verified upload is not authority to project:
//! an operator confirms a separate dry-run seal, and the worker rechecks the
//! live owner, instance, revision, target scope and all encrypted checkpoints.
pub mod fence;
mod stage;
pub use stage::{Preview, preflight, stage, stage_pinned};

use super::{
    graph::{self, Bindings},
    wizard::Actor,
};
use crate::{jobs::snapshot_cutover::SnapshotCutover, models::SyncPolicy};
use laravel::{abort_unless, db, prelude::*, time::Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use sync_redmine::{graph::Manifest, snapshot::IssueTimes};

struct Bundle {
    graph: Manifest,
    bindings: Bindings,
    times: BTreeMap<i64, IssueTimes>,
    authors: String,
    inventory: [usize; 3],
}

impl Bundle {
    fn seal(&self, op: &Operation) -> String {
        graph::digest(&(
            op.app_epoch,
            op.organization_id,
            op.connection_id,
            op.actor_id,
            &op.snapshot_hash,
            &op.instance_fingerprint,
            op.frozen_at,
            &op.graph_seal,
            &self.bindings,
            &self.times,
            &self.authors,
            self.inventory,
        ))
    }
}

#[derive(db::FromRow)]
struct Operation {
    app_epoch: Option<i64>,
    id: i64,
    organization_id: i64,
    connection_id: i64,
    actor_id: i64,
    snapshot_hash: String,
    instance_fingerprint: String,
    frozen_at: Timestamp,
    seal: String,
    graph_seal: String,
    expected_rows: i64,
    state: String,
}

impl Operation {
    fn actor(&self) -> Actor {
        Actor {
            org: self.organization_id,
            user: self.actor_id,
        }
    }
}

async fn lock(id: i64) -> laravel::Result<Operation> {
    db::query!(
        "SELECT id,organization_id,connection_id,actor_id,snapshot_hash,instance_fingerprint,
        frozen_at,seal,graph_seal,expected_rows,state,app_epoch FROM sync_snapshot_runs WHERE id={id} FOR UPDATE"
    )
    .select_one_as::<Operation>()
    .await?
    .or_abort(404)
}

/// Always called after taking the connection lock. Queued and running
/// snapshots exclude mirrors and outbound sends. A successful cutover is final.
pub(super) async fn available(connection: i64) -> laravel::Result<()> {
    let blocked = db::query!(
        "SELECT EXISTS(SELECT 1 FROM sync_snapshot_runs WHERE connection_id={connection}
        AND state IN ('queued','running','completed'))"
    )
    .scalar::<bool>()
    .await?
    .or_abort(409)?;
    abort_unless(!blocked, 409)
}

pub(super) async fn check_ledger(req: &super::Request) -> laravel::Result<()> {
    let connection = req.connection_id;
    let rev = req.revision_id;
    let actor = req.actor_id;
    let scope = &req.scope;
    let cutover = req.mode == integration_sync::Mode::Cutover;
    let denied = db::query!(
        "SELECT EXISTS(SELECT 1 FROM sync_snapshot_runs s
        WHERE s.connection_id={connection} AND s.state IN ('queued','running','completed')
        AND NOT (s.state='running' AND {cutover} AND s.actor_id={actor}
            AND {scope}='redmine:snapshot:'||s.snapshot_hash
            AND EXISTS (SELECT 1 FROM sync_mapping_revisions r WHERE r.id={rev}
                AND r.connection_id=s.connection_id AND r.rules->>'snapshot_operation'=s.id::text
                AND r.rules->>'snapshot_seal'=s.seal)))"
    )
    .scalar::<bool>()
    .await?
    .or_abort(409)?;
    abort_unless(!denied, 409)
}

/// This order fences a scan that was requested concurrently. Never stop
/// an in-flight source read by expiring a lease from under a worker.
async fn check_app(op: &Operation) -> laravel::Result<()> {
    let epoch = super::apps::current(op.actor(), op.connection_id, "redmine").await?;
    abort_unless(op.app_epoch == Some(epoch), 409)
}

async fn drain(op: &Operation) -> laravel::Result<()> {
    check_app(op).await?;
    let connection = op.connection_id;
    let actor = op.actor_id;
    let org = op.organization_id;
    let fingerprint = &op.instance_fingerprint;
    let frozen = op.frozen_at;
    SyncPolicy::authorize(actor, org).await?;
    let busy = db::query!(
        "SELECT COALESCE(lease_until>clock_timestamp(),false) FROM sync_redmine_connections
        WHERE connection_id={connection} FOR UPDATE"
    )
    .scalar::<bool>()
    .await?
    .unwrap_or(false);
    abort_unless(!busy, 409)?;
    db::query!(
        "SELECT id FROM sync_connections WHERE id={connection} AND organization_id={org}
        AND created_by={actor} AND can_read AND NOT can_write AND provider='redmine'
        AND instance_fingerprint={fingerprint} AND {frozen}::timestamptz<=clock_timestamp() FOR UPDATE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    // A downgrade leaves exchange journal receipts outside the graph ledger.
    // Like REST enrichment, reject any prior enrollment, not just active sends.
    // Enrollment takes the same connection locks before inserting its mode row.
    let blocked = db::query!(
        "SELECT EXISTS(SELECT 1 FROM sync_exchange_modes WHERE connection_id={connection})
        OR EXISTS(SELECT 1 FROM sync_checkpoints WHERE connection_id={connection}
        AND lease_until>clock_timestamp())"
    )
    .scalar::<bool>()
    .await?
    .or_abort(409)?;
    abort_unless(!blocked, 409)
}

async fn verify_origin(op: &Operation, b: &Bundle) -> laravel::Result<()> {
    drain(op).await?;
    let connection = op.connection_id;
    let frozen = op.frozen_at;
    let stale = db::query!(
        "SELECT EXISTS(SELECT 1 FROM sync_redmine_streams WHERE connection_id={connection}
        AND (watermark IS NULL OR watermark>{frozen})) OR EXISTS(SELECT 1 FROM external_entity_mappings
        WHERE connection_id={connection} AND source_updated_at>{frozen})"
    )
    .scalar::<bool>()
    .await?
    .or_abort(409)?;
    abort_unless(!stale, 409)?;
    #[derive(db::FromRow)]
    struct Seen {
        source_id: i64,
        project_id: i64,
        source_updated_at: Timestamp,
    }
    let rows = db::query!(
        "SELECT source_id,project_id,source_updated_at FROM sync_redmine_inventory
        WHERE connection_id={connection} AND verified FOR SHARE"
    )
    .select_as::<Seen>()
    .await?;
    let projects = b
        .graph
        .issues
        .iter()
        .map(|i| (i.id, i.project_id))
        .collect::<BTreeMap<_, _>>();
    if !rows.is_empty() {
        // Consult the authenticated REST body, not a timestamp supplied by
        // the snapshot itself. Never use an older or newly public projection.
        let ids = b.bindings.projects.keys().copied().collect::<Vec<_>>();
        let details = super::redmine::graph_rows(op.actor(), connection, &b.graph, &ids, true).await?;
        for body in details {
            let id = body["id"].as_i64().or_abort(409)?;
            let expected = b.times.get(&id).or_abort(409)?;
            let stamp = |v: &Value| v.as_str().and_then(|s| s.parse::<Timestamp>().ok()).or_abort(409);
            abort_unless(
                body["is_private"] == false && stamp(&body["updated_on"])? <= expected.updated_on,
                409,
            )?;
            if let Some(created) = body.get("created_on") {
                abort_unless(stamp(created)? == expected.created_on, 409)?;
            }
        }
    }
    abort_unless(
        b.times.len() == projects.len()
            && rows.into_iter().all(|item| {
                projects.get(&item.source_id) == Some(&item.project_id)
                    && b.times
                        .get(&item.source_id)
                        .is_some_and(|t| t.updated_on >= item.source_updated_at)
            }),
        409,
    )
}

/// Approval is manual; staging alone can never enqueue a write. Re-dispatching
/// the same operation is safe after a crash or a lost queue acknowledgment.
pub async fn dispatch(actor: Actor, id: i64, seal: &str) -> laravel::Result<()> {
    let send = db::transaction(async |_| {
        SyncPolicy::authorize(actor.user, actor.org).await?;
        let op = lock(id).await?;
        abort_unless(
            actor.user == op.actor_id && actor.org == op.organization_id && op.seal == seal,
            403,
        )?;
        check_app(&op).await?;
        match op.state.as_str() {
            "completed" => return Ok(false),
            "queued" | "running" => {
                drain(&op).await?;
                return Ok(true);
            }
            "ready" | "restored" => {}
            _ => return Err(laravel::abort(409)),
        }
        let bundle = stage::load(&op).await?;
        verify_origin(&op, &bundle).await?;
        available(op.connection_id).await?;
        let (_, proof) = Box::pin(graph::snapshot_preview(
            actor,
            op.connection_id,
            bundle.graph,
            bundle.bindings,
        ))
        .await?;
        abort_unless(proof.seal == op.graph_seal, 409)?;
        db::query!("UPDATE sync_snapshot_runs SET state='queued' WHERE id={id}")
            .update()
            .await?;
        Ok(true)
    })
    .await?;
    if send {
        SnapshotCutover { operation_id: id }.dispatch().await?;
    }
    Ok(())
}

/// An active owner of the same tenant may recover a revoked actor's
/// operation, never approve it. After TX1 they must prove no domain effect
/// survived, exactly like the worker rollback branch.
pub async fn withdraw(actor: Actor, id: i64, seal: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Actor { user, org } = actor;
        SyncPolicy::authorize(user, org).await?;
        let op = lock(id).await?;
        abort_unless(org == op.organization_id && op.seal == seal, 403)?;
        let original = op.actor_id;
        if user != original {
            db::query!(
                "SELECT m.id FROM organization_members m WHERE m.user_id={user}
                AND m.organization_id={org} AND m.role='owner' AND NOT EXISTS (
                    SELECT 1 FROM organization_members a JOIN users u ON u.id=a.user_id
                    WHERE a.organization_id={org} AND a.user_id={original} AND a.role IN ('admin','owner')
                    AND u.suspended_at IS NULL AND u.auth_source<>'agent') FOR SHARE OF m"
            )
            .scalar::<i64>()
            .await?
            .or_abort(403)?;
        }
        let state = match op.state.as_str() {
            "queued" => "ready",
            "running" => {
                let guard = fence::enter(org, op.connection_id, id).await?;
                guard.verify_restored().await?;
                "restored"
            }
            _ => return Err(laravel::abort(409)),
        };
        db::query!("UPDATE sync_snapshot_runs SET state={state} WHERE id={id}")
            .update()
            .await?;
        Ok(())
    })
    .await
}

async fn project(op: &Operation) -> laravel::Result<i64> {
    let Bundle {
        graph: manifest,
        bindings,
        times,
        authors,
        ..
    } = {
        let bundle = stage::load(op).await?;
        verify_origin(op, &bundle).await?;
        bundle
    };
    let id = op.id;
    let connection = op.connection_id;
    let actor = op.actor();
    let (manifest, proof) = Box::pin(graph::snapshot_preview(actor, connection, manifest, bindings.clone())).await?;
    abort_unless(proof.seal == op.graph_seal, 409)?;
    let revision = super::revise(
        actor.user,
        actor.org,
        connection,
        &json!({"redmine_graph":proof.seal,
        "bindings":bindings,"snapshot_operation":id,"snapshot_seal":op.seal,"authors_sha256":authors}),
    )
    .await?;
    let count = manifest.content.len() as i64;
    let expected = manifest.issues.len();
    let receipt = Box::pin(graph::project_graph(
        actor,
        connection,
        revision,
        graph::Input::Snapshot(manifest),
        bindings,
        Some(graph::Cutover {
            hash: &op.snapshot_hash,
            times: &times,
        }),
    ))
    .await?;
    abort_unless(
        receipt.unresolved_edges == 0 && receipt.context.issues.len() == expected,
        409,
    )?;
    let seen = db::query!(
        "SELECT count(*) FROM sync_graph_content WHERE connection_id={connection}
        AND projection_checksum IS NOT NULL"
    )
    .scalar::<i64>()
    .await?;
    abort_unless(seen == Some(count), 409)?;
    db::query!("UPDATE sync_redmine_connections SET scheduled=false WHERE connection_id={connection}")
        .update()
        .await?;
    Ok(receipt.run_id)
}

pub async fn execute(id: i64) -> laravel::Result<()> {
    // TX1 drains competing writers, then creates a durable recovery point.
    // Failure at any later point must not silently release this fence.
    let active = db::transaction(async |_| {
        let op = lock(id).await?;
        check_app(&op).await?;
        match op.state.as_str() {
            "running" => return Ok(true),
            "queued" => {}
            "completed" | "ready" | "restored" => return Ok(false),
            _ => return Err(laravel::abort(409)),
        }
        let bundle = stage::load(&op).await?;
        verify_origin(&op, &bundle).await?;
        let projects = bundle.bindings.projects.values().copied().collect::<Vec<_>>();
        db::query!("UPDATE sync_snapshot_runs SET state='running' WHERE id={id}")
            .update()
            .await?;
        fence::acquire(op.organization_id, op.connection_id, id, &projects).await?;
        Ok(true)
    })
    .await?;
    if !active {
        return Ok(());
    }
    // TX2 executes *all* domain writes inside a savepoint. Return the error
    // only after a successful restoration check and its state transition commit.
    db::transaction(async |_| {
        let op = lock(id).await?;
        if op.state == "completed" {
            return Ok(Ok(()));
        }
        abort_unless(op.state == "running", 409)?;
        let guard = fence::enter(op.organization_id, op.connection_id, id).await?;
        let result = db::transaction(async |_| Box::pin(project(&op)).await).await;
        match result {
            Ok(run) => {
                guard.finish().await?;
                db::query!("UPDATE sync_snapshot_runs SET state='completed',run_id={run} WHERE id={id}")
                    .update()
                    .await?;
                Ok(Ok(()))
            }
            Err(e) => {
                guard.verify_restored().await?;
                db::query!("UPDATE sync_snapshot_runs SET state='restored' WHERE id={id}")
                    .update()
                    .await?;
                Ok(Err(e))
            }
        }
    })
    .await?
}

/// For an offline-only source. The pin comes from the independently reviewed
/// normalized REST base (including the trailing slash). Never merge an existing
/// namespace implicitly and never store a URL, token or DB access string.
pub async fn register(actor: Actor, instance: &str, installation: i64, relink: Option<i64>) -> laravel::Result<i64> {
    abort_unless(
        instance.len() == 64 && instance.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')),
        422,
    )?;
    let Actor { user, org } = actor;
    db::transaction(async |_| {
        SyncPolicy::authorize(user, org).await?;
        let pin = super::apps::selected(actor, installation).await?;
        let id = if let Some(id) = relink {
            db::query!(
                "SELECT id FROM sync_connections WHERE id={id} AND provider='redmine' AND organization_id={org}
                AND created_by={user} AND instance_fingerprint={instance}
                AND NOT EXISTS(SELECT FROM sync_redmine_connections WHERE connection_id={id}) FOR UPDATE"
            )
            .scalar::<i64>()
            .await?
            .or_abort(403)?;
            available(id).await?;
            id
        } else {
            db::query!(
            "INSERT INTO sync_connections(organization_id,provider,instance_fingerprint,can_read,can_write,created_by)
            VALUES({org},'redmine',{instance},true,false,{user}) ON CONFLICT DO NOTHING RETURNING id"
        )
            .scalar::<i64>()
            .await?
            .or_abort(409)?
        };
        super::apps::attach(actor, id, "redmine", pin, None, relink.is_some()).await?;
        Ok(id)
    })
    .await
}

pub async fn status(actor: Actor, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let Actor { org, user } = actor;
        SyncPolicy::authorize(user, org).await?;
        db::query!(
            "SELECT jsonb_build_object('operation_id',s.id,'state',s.state,'run_id',s.run_id,'seal',s.seal,
            'frozen_at',s.frozen_at,'expected',s.expected_rows,
            'staged',(SELECT count(*) FROM sync_snapshot_rows p WHERE p.operation_id=s.id))
            FROM sync_snapshot_runs s JOIN organization_members m ON m.organization_id=s.organization_id
            WHERE s.id={id} AND s.organization_id={org} AND m.user_id={user}
            AND (s.actor_id={user} OR m.role='owner')"
        )
        .scalar::<Value>()
        .await?
        .or_abort(404)
    })
    .await
}
