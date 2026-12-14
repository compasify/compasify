use async_trait::async_trait;
use integration_sync::{Baseline, Decision, Mode, Node, decide};
use laravel::{abort_unless, db, prelude::*};
use sha2::{Digest, Sha256};

use super::{Lease, Request, authorize, lock};
use crate::models::ExternalEntityMapping;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub kind: String,
    pub id: i64,
}

pub struct Record {
    pub organization_id: i64,
    pub target: Target,
    pub version: String,
}

pub struct Inspection {
    pub permitted: bool,
    pub record: Option<Record>,
}

/// Trusted domain adapters must use the active database transaction, lock the real row
/// when reading, authorize the project action and suppress normal notifications and
/// automations. Never perform network I/O here. Unknown audiences are never admitted.
#[async_trait]
pub trait Domain: Sync {
    /// Must verify the node belongs to this connection/scope. Explicitly check audience
    /// containment for restricted content, not just whether the importing actor can read it.
    async fn inspect(&self, request: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Inspection>;
    async fn write(&self, request: &Request, node: &Node, mapped: Option<&Target>) -> laravel::Result<Target>;
}

pub struct Step<'a> {
    pub position: i64,
    /// Opaque connector resume token, never a credentialed URL or a percentage.
    pub cursor: &'a str,
    pub node: &'a Node,
}

pub(super) struct Plan {
    pub(super) decision: Decision,
    pub(super) mapped: Option<Target>,
    pub(super) record: Option<Record>,
    pub(super) older: bool,
}

fn check_record(request: &Request, expected: Option<&Target>, record: &Record) -> laravel::Result<()> {
    abort_unless(record.organization_id == request.organization_id, 403)?;
    abort_unless(
        expected.is_none_or(|key| key == &record.target)
            && record.target.id > 0
            && !record.target.kind.trim().is_empty()
            && record.target.kind.len() <= 64
            && !record.version.trim().is_empty(),
        409,
    )
}

pub(super) async fn plan(domain: &impl Domain, request: &Request, node: &Node) -> laravel::Result<Plan> {
    abort_unless(node.key.valid(), 422)?;
    let org = request.organization_id;
    let connection = request.connection_id;
    let kind = &node.key.kind;
    let id = node.key.source_id();
    // Two streams may overlap (e.g. the same historical author). Serialize even the
    // first insert, when there is no mapping row for SELECT FOR UPDATE to lock yet.
    let identity = format!("{connection}:{}:{kind}:{id}", kind.len());
    db::query!("SELECT pg_advisory_xact_lock(hashtextextended({identity}, 0))")
        .statement()
        .await?;
    let last = db::query!(
        "SELECT compasify_entity_type, compasify_entity_id, checksum, target_version, source_updated_at
         FROM external_entity_mappings WHERE organization_id = {org} AND connection_id = {connection}
           AND source_entity_type = {kind} AND source_id = {id} FOR UPDATE"
    )
    .select_one_as::<ExternalEntityMapping>()
    .await?;
    let mapped = last.as_ref().map(|m| Target {
        kind: m.compasify_entity_type.clone(),
        id: m.compasify_entity_id,
    });
    let Inspection { permitted, record } = domain.inspect(request, node, mapped.as_ref()).await?;
    if let Some(row) = &record {
        check_record(request, mapped.as_ref(), row)?;
    }
    let baseline = last.as_ref().map(|m| Baseline {
        checksum: &m.checksum,
        target_version: &m.target_version,
        source_updated_at: m.source_updated_at,
    });
    let older = baseline.as_ref().is_some_and(|b| node.updated_at < b.source_updated_at);
    let version = record.as_ref().map(|r| r.version.as_str());
    let decision = decide(node, baseline, version, permitted);
    Ok(Plan {
        decision,
        mapped,
        record,
        older,
    })
}

pub async fn preview(domain: &impl Domain, request: &Request, node: &Node) -> laravel::Result<Decision> {
    db::transaction(async |_| {
        authorize(request).await?;
        Ok(plan(domain, request, node).await?.decision)
    })
    .await
}

async fn save_mapping(lease: &Lease, node: &Node, record: &Record) -> laravel::Result<()> {
    let org = lease.request.organization_id;
    let connection = lease.request.connection_id;
    let run = lease.run_id;
    let kind = &node.key.kind;
    let id = node.key.source_id();
    let source_version = &node.version;
    let updated = node.updated_at;
    let checksum = node.checksum();
    let target_kind = &record.target.kind;
    let target_id = record.target.id;
    let target_version = &record.version;
    db::query!(
        "INSERT INTO external_entity_mappings
         (organization_id, connection_id, source_entity_type, source_id, source_version, checksum, source_updated_at,
          compasify_entity_type, compasify_entity_id, target_version, last_run_id)
         VALUES ({org}, {connection}, {kind}, {id}, {source_version}, {checksum}, {updated},
                 {target_kind}, {target_id}, {target_version}, {run})
         ON CONFLICT (connection_id, source_entity_type, source_id) DO UPDATE SET
           source_version = EXCLUDED.source_version, checksum = EXCLUDED.checksum,
           source_updated_at = EXCLUDED.source_updated_at, target_version = EXCLUDED.target_version,
           last_run_id = EXCLUDED.last_run_id"
    )
    .statement()
    .await?;
    Ok(())
}

async fn record_result(lease: &Lease, step: &Step<'_>, receipt: &str, decision: Decision) -> laravel::Result<()> {
    let run = lease.run_id;
    let connection = lease.request.connection_id;
    let scope = &lease.request.scope;
    let kind = &step.node.key.kind;
    let id = step.node.key.source_id();
    let position = step.position;
    let cursor = step.cursor;
    let label = decision.as_str();
    let success = decision.advances();
    db::query!(
        "INSERT INTO sync_item_results (run_id, position, source_entity_type, source_id, receipt, decision)
         VALUES ({run}, {position}, {kind}, {id}, {receipt}, {label})"
    )
    .statement()
    .await?;
    let touched = db::query!(
        "UPDATE sync_checkpoints SET
           position = CASE WHEN {success} THEN {position} ELSE position END,
           cursor_token = CASE WHEN {success} THEN {cursor} ELSE cursor_token END,
           blocked_type = CASE WHEN {success} THEN NULL ELSE {kind}::text END,
           blocked_id = CASE WHEN {success} THEN NULL ELSE {id}::text END,
           lease_until = clock_timestamp() + interval '2 minutes'
         WHERE connection_id = {connection} AND scope = {scope} AND lease_until > clock_timestamp()"
    )
    .update()
    .await?;
    abort_unless(touched == 1, 409)
}

/// One contiguous item per commit. A failed transaction leaves the cursor untouched.
/// Conflict/error decisions are durable and pin the failed identity until it succeeds.
pub async fn apply(domain: &impl Domain, lease: &Lease, step: &Step<'_>) -> laravel::Result<Decision> {
    let node = step.node;
    let position = step.position;
    let run = lease.run_id;
    abort_unless(
        node.key.valid() && position > 0 && !step.cursor.trim().is_empty() && !step.cursor.contains('\0'),
        422,
    )?;
    let receipt = hex::encode(Sha256::digest(
        serde_json::to_vec(&(node, step.cursor)).expect("canonical item"),
    ));
    db::transaction(async |_| {
        let point = lock(lease).await?;
        abort_unless(position <= point.position.saturating_add(1), 409)?;
        let ack = position <= point.position;
        abort_unless(ack || point.cursor_token.as_deref() != Some(step.cursor), 409)?;
        if ack {
            let prior = db::query!(
                "SELECT id FROM sync_item_results WHERE run_id = {run} AND position = {position}
                   AND receipt = {receipt} AND decision IN ('create', 'update', 'unchanged')"
            )
            .scalar::<i64>()
            .await?;
            abort_unless(prior.is_some(), 409)?;
        } else if let Some(blocked) = point.blocked_id {
            abort_unless(
                blocked == node.key.source_id() && point.blocked_type.as_ref() == Some(&node.key.kind),
                409,
            )?;
        }
        // A savepoint lets a failed adapter roll back all domain effects while the
        // outer transaction records the failed identity. A process crash rolls back both.
        let result = db::transaction(async |_| {
            let request = &lease.request;
            let Plan {
                decision,
                mapped,
                record,
                older,
            } = plan(domain, request, node).await?;
            if ack {
                // A delivery after commit but before ACK never creates another result or mutation.
                abort_unless(decision == Decision::Unchanged, 409)?;
                return Ok(decision);
            }
            match decision {
                Decision::Create | Decision::Update => {
                    let target = domain.write(request, node, mapped.as_ref()).await?;
                    abort_unless(mapped.as_ref().is_none_or(|old| old == &target), 409)?;
                    let verified = domain.inspect(request, node, Some(&target)).await?;
                    abort_unless(verified.permitted, 403)?;
                    let record = verified.record.or_abort(409)?;
                    check_record(request, Some(&target), &record)?;
                    save_mapping(lease, node, &record).await?;
                }
                Decision::Unchanged if !older => save_mapping(lease, node, &record.or_abort(409)?).await?,
                Decision::Unchanged | Decision::Conflict | Decision::Error => {}
            }
            Ok(decision)
        })
        .await;
        if !ack {
            record_result(
                lease,
                step,
                &receipt,
                result.as_ref().copied().unwrap_or(Decision::Error),
            )
            .await?;
        }
        Ok(result)
    })
    .await?
}

#[derive(db::FromRow)]
pub struct SourceIdentity {
    pub source_entity_type: String,
    pub source_id: String,
}

/// Identity lookup only, never an authorization to send. The outbound adapter must
/// recheck the target's tenant, current permissions and audience immediately before I/O.
pub async fn reverse_target(lease: &Lease, target: &Target) -> laravel::Result<SourceIdentity> {
    let org = lease.request.organization_id;
    let connection = lease.request.connection_id;
    let kind = &target.kind;
    let id = target.id;
    db::transaction(async |_| {
        lock(lease).await?;
        abort_unless(lease.request.mode == Mode::Bidirectional, 403)?;
        let mut matches = db::query!(
            "SELECT source_entity_type, source_id FROM external_entity_mappings
             WHERE organization_id = {org} AND connection_id = {connection}
               AND compasify_entity_type = {kind} AND compasify_entity_id = {id} LIMIT 2"
        )
        .select_as::<SourceIdentity>()
        .await?;
        abort_unless(matches.len() == 1, 409)?;
        matches.pop().or_abort(409)
    })
    .await
}
