//! Conditional exchange is confined to a registered, process-local test sandbox.
//! Stock Redmine, normal mirrors and cutovers have no outbound adapter.
mod inspect;
pub mod live;
mod worker;
pub use worker::{execute, reconcile, resolve as sandbox_resolve, status as sandbox_status};
mod evidence;
pub use evidence::review_absence;

async fn use_live(actor: Actor, id: i64) -> laravel::Result<bool> {
    if !live::has_config(id).await? {
        return Ok(false);
    }
    let sandbox_active = db::transaction(async |_| Ok(super::redmine::sandbox(actor, id, false).await.is_ok()))
        .await
        .unwrap_or(false);
    Ok(!sandbox_active)
}

pub async fn status(actor: Actor, id: i64) -> laravel::Result<Value> {
    if use_live(actor, id).await? {
        return Box::pin(live::status(actor, id)).await;
    }
    Box::pin(sandbox_status(actor, id)).await
}

pub async fn resolve(
    actor: Actor,
    id: i64,
    generation: i64,
    operation: i64,
    seal: &str,
    choice: &str,
) -> laravel::Result<()> {
    if use_live(actor, id).await? {
        return Box::pin(live::resolve(actor, id, generation, operation, seal, choice)).await;
    }
    Box::pin(sandbox_resolve(actor, id, generation, operation, seal, choice)).await
}

use super::{graph::Bindings, wizard::Actor};
use crate::{jobs::exchange_redmine::ExchangeRedmine, models::SyncPolicy, services::audit_logger::AuditLogger};
use integration_sync::conflict::Strategy;
use laravel::{abort_unless, db, prelude::*};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sync_redmine::bridge::Sandbox;

fn hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

#[derive(db::FromRow)]
struct Mode {
    app_epoch: Option<i64>,
    generation: i64,
    mode: String,
    strategy: String,
    revision_id: i64,
    instance: String,
}

async fn mode(id: i64) -> laravel::Result<Option<Mode>> {
    db::query!(
        "SELECT generation,mode,strategy,revision_id,instance,app_epoch FROM sync_exchange_modes
        WHERE connection_id={id} FOR UPDATE"
    )
    .select_one_as::<Mode>()
    .await
}

/// Called with the REST connection locked. Pausing is not consent to a cutover.
pub(super) async fn inactive(id: i64) -> laravel::Result<()> {
    let busy = db::query!(
        "SELECT EXISTS(SELECT 1 FROM sync_exchange_modes
            WHERE connection_id={id} AND mode<>'mirror') OR EXISTS(SELECT 1 FROM
            sync_exchange_intents WHERE connection_id={id} AND state='uncertain')"
    )
    .scalar::<bool>()
    .await?
    .or_abort(409)?;
    abort_unless(!busy, 409)
}

struct Session {
    receipt_only: bool,
    app_epoch: i64,
    id: i64,
    owner: Actor,
    reviewer: Actor,
    generation: i64,
    revision: i64,
    strategy: Strategy,
    active: bool,
    bridge: Sandbox,
    map: Bindings,
}

async fn owner(id: i64) -> laravel::Result<Actor> {
    #[derive(db::FromRow)]
    struct Row {
        created_by: i64,
        organization_id: i64,
    }
    let row = db::query!(
        "SELECT created_by,organization_id FROM sync_connections
        WHERE id={id} AND provider='redmine' AND can_read AND NOT can_write"
    )
    .select_one_as::<Row>()
    .await?
    .or_abort(404)?;
    Ok(Actor {
        user: row.created_by,
        org: row.organization_id,
    })
}

async fn uncertain(id: i64) -> laravel::Result<Option<i64>> {
    db::query!(
        "SELECT id FROM sync_exchange_intents WHERE connection_id={id}
      AND state='uncertain' ORDER BY id LIMIT 1 FOR UPDATE"
    )
    .scalar::<i64>()
    .await
}

/// A disabled/expired fixture must not strand the read-only graph. This is
/// *only* a local downgrade: no recovery from an unknown external outcome.
async fn downgrade(actor: Actor, id: i64, generation: i64, next: &str, strategy: &str) -> laravel::Result<()> {
    let Actor { user, org } = actor;
    SyncPolicy::authorize(user, org).await?;
    let owner = owner(id).await?;
    abort_unless(owner.org == org, 404)?;
    if owner.user != user {
        db::query!(
            "SELECT id FROM organization_members WHERE organization_id={org} AND user_id={user}
            AND role='owner' FOR SHARE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(403)?;
    }
    db::query!("SELECT connection_id FROM sync_redmine_connections WHERE connection_id={id} FOR UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
    db::query!("SELECT id FROM sync_connections WHERE id={id} AND organization_id={org} FOR UPDATE")
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
    super::apps::current(owner, id, "redmine").await?;
    super::snapshot::available(id).await?;
    let old = mode(id).await?.or_abort(409)?;
    abort_unless(
        generation == old.generation && old.mode != "mirror" && uncertain(id).await?.is_none(),
        409,
    )?;
    db::query!(
        "UPDATE sync_exchange_modes SET mode={next},strategy={strategy},generation=generation+1
        WHERE connection_id={id}"
    )
    .update()
    .await?;
    db::query!(
        "UPDATE sync_exchange_intents SET state='cancelled' WHERE connection_id={id}
        AND state IN ('pending','blocked','review')"
    )
    .update()
    .await?;
    AuditLogger::record(
        org as u64,
        Some(user as u64),
        "sync",
        "exchange.mode",
        Some("sync_connection"),
        Some(id as u64),
        "Rehearsal downgraded",
        json!({"previous_generation":generation,"action":next}),
        None,
    )
    .await?;
    Ok(())
}

fn parse(raw: &str) -> laravel::Result<Strategy> {
    serde_json::from_value(json!(raw)).map_err(|_| laravel::abort(422))
}

impl Session {
    async fn open(reviewer: Actor, id: i64) -> laravel::Result<Self> {
        Self::build(reviewer, id, false).await
    }
    async fn build(reviewer: Actor, id: i64, receipt_only: bool) -> laravel::Result<Self> {
        SyncPolicy::authorize(reviewer.user, reviewer.org).await?;
        let owner = owner(id).await?;
        abort_unless(owner.org == reviewer.org, 404)?;
        let bridge = super::redmine::sandbox(owner, id, receipt_only).await?;
        let app_epoch = super::apps::current(owner, id, "redmine").await?;
        let org = owner.org;
        // All mapping revisions take this same row lock. A separate audience
        // proof below pins the membership set, not just the logged-in actor.
        db::query!("SELECT id FROM sync_connections WHERE id={id} AND organization_id={org} FOR UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        let saved = mode(id).await?;
        #[derive(db::FromRow)]
        struct Rules {
            id: i64,
            bindings: Value,
        }
        let rules = db::query!(
            "SELECT r.id,r.rules->'bindings' AS bindings FROM sync_mapping_revisions r
            JOIN sync_graph_imports g ON g.connection_id=r.connection_id
            JOIN sync_runs run ON run.id=g.run_id AND run.connection_id=g.connection_id
            WHERE r.connection_id={id} AND ({receipt_only} OR r.app_epoch={app_epoch}) AND g.source_version='6.1.7' AND run.mode='mirror'
             AND run.state='completed' AND r.rules->>'redmine_graph'=g.seal
             AND r.id=(SELECT max(id) FROM sync_mapping_revisions WHERE connection_id={id})
             AND NOT EXISTS(SELECT FROM sync_relation_reports WHERE connection_id={id})
             AND NOT EXISTS(SELECT FROM sync_checkpoints WHERE connection_id={id} AND lease_until>clock_timestamp())
            FOR SHARE OF r,g,run"
        )
        .select_one_as::<Rules>()
        .await?
        .or_abort(409)?;
        let map: Bindings = serde_json::from_value(rules.bindings).map_err(|_| laravel::abort(409))?;
        let (generation, active, strategy) = if let Some(m) = saved {
            abort_unless(
                m.mode == "mirror" || (m.revision_id == rules.id && m.instance == bridge.instance()),
                409,
            )?;
            abort_unless(
                receipt_only || m.mode == "mirror" || m.app_epoch == Some(app_epoch),
                409,
            )?;
            (m.generation, m.mode == "bidirectional", parse(&m.strategy)?)
        } else {
            (0, false, Strategy::Queue)
        };
        Ok(Self {
            receipt_only,
            app_epoch,
            id,
            owner,
            reviewer,
            generation,
            active,
            strategy,
            bridge,
            map,
            revision: rules.id,
        })
    }

    fn check(&self, generation: i64) -> laravel::Result<()> {
        abort_unless(self.active && self.generation == generation, 409)
    }

    async fn audit(&self, event: &str, operation: Option<i64>, action: &str) -> laravel::Result<()> {
        AuditLogger::record(
            self.owner.org as u64,
            Some(self.reviewer.user as u64),
            "sync",
            event,
            Some("sync_connection"),
            Some(self.id as u64),
            "Redmine rehearsal",
            json!({"operation":operation,"action":action,"generation":self.generation,"revision":self.revision}),
            None,
        )
        .await?;
        Ok(())
    }
}

/// Enrol only an independently mapped, already equal graph. A mode toggle
/// cannot adopt pending divergent content as the new last common ancestor.
pub async fn configure(actor: Actor, id: i64, generation: i64, next: &str, strategy: &str) -> laravel::Result<()> {
    if use_live(actor, id).await? {
        return Box::pin(live::configure(actor, id, generation, next, strategy)).await;
    }
    abort_unless(matches!(next, "mirror" | "paused" | "bidirectional"), 422)?;
    parse(strategy)?;
    if next != "bidirectional" {
        return db::transaction(async |_| downgrade(actor, id, generation, next, strategy).await).await;
    }
    db::transaction(async |_| {
        let s = Session::open(actor, id).await?;
        abort_unless(actor.user == s.owner.user, 403)?;
        abort_unless(
            s.generation == generation && (generation > 0 || next == "bidirectional"),
            409,
        )?;
        let uncertain = db::query!(
            "SELECT EXISTS(SELECT FROM sync_exchange_intents
            WHERE connection_id={id} AND state='uncertain')"
        )
        .scalar::<bool>()
        .await?
        .or_abort(409)?;
        abort_unless(!uncertain, 409)?;
        let revision = s.revision;
        let instance = s.bridge.instance();
        let epoch = s.app_epoch;
        db::query!(
            "INSERT INTO sync_exchange_modes(connection_id,generation,revision_id,mode,strategy,instance,app_epoch)
            VALUES({id},1,{revision},{next},{strategy},{instance},{epoch})
            ON CONFLICT(connection_id) DO UPDATE SET generation=sync_exchange_modes.generation+1,
             mode=EXCLUDED.mode,strategy=EXCLUDED.strategy,instance=EXCLUDED.instance,
             revision_id=EXCLUDED.revision_id,app_epoch=EXCLUDED.app_epoch"
        )
        .statement()
        .await?;
        db::query!(
            "UPDATE sync_exchange_intents SET state='cancelled' WHERE connection_id={id}
            AND state IN ('pending','blocked','review')"
        )
        .update()
        .await?;
        if next == "bidirectional" {
            Box::pin(inspect::enrol(&s)).await?;
        }
        // A stock scan can be requested explicitly once back in mirror mode.
        db::query!("UPDATE sync_redmine_connections SET scheduled=false WHERE connection_id={id}")
            .update()
            .await?;
        s.audit("exchange.mode", None, next).await
    })
    .await
}

pub async fn cycle(actor: Actor, id: i64, generation: i64) -> laravel::Result<()> {
    if use_live(actor, id).await? {
        Box::pin(live::cycle(actor, id, generation)).await?;
        return Ok(());
    }
    db::transaction(async |_| {
        let s = Session::open(actor, id).await?;
        s.check(generation)?;
        abort_unless(s.map.users.values().any(|u| *u == actor.user), 403)
    })
    .await?;
    ExchangeRedmine {
        connection_id: id,
        generation,
    }
    .dispatch()
    .await?;
    Ok(())
}

pub async fn dispatch_due() -> laravel::Result<()> {
    #[derive(db::FromRow)]
    struct Due {
        connection_id: i64,
        generation: i64,
    }
    let rows = db::query!(
        "WITH candidates AS (SELECT m.connection_id FROM sync_exchange_modes m
         JOIN sync_app_links l ON l.connection_id=m.connection_id AND l.epoch=m.app_epoch
         JOIN sync_connections c ON c.id=m.connection_id JOIN users u ON u.id=c.created_by
         JOIN organization_members o ON o.organization_id=c.organization_id AND o.user_id=u.id
         WHERE m.mode='bidirectional' AND sync_app_eligible(m.connection_id)
           AND u.suspended_at IS NULL AND u.auth_source<>'agent' AND o.role IN ('admin','owner')
           AND (m.last_selected_at IS NULL OR m.last_selected_at < date_trunc('minute',statement_timestamp()))
         ORDER BY m.last_selected_at NULLS FIRST,m.connection_id LIMIT 100 FOR UPDATE OF m SKIP LOCKED)
         UPDATE sync_exchange_modes m SET last_selected_at=statement_timestamp()
         FROM candidates c WHERE m.connection_id=c.connection_id RETURNING m.connection_id,m.generation"
    )
    .select_as::<Due>()
    .await?;
    for Due {
        connection_id,
        generation,
    } in rows
    {
        if db::transaction(async |_| {
            let actor = owner(connection_id).await?;
            let session = Session::open(actor, connection_id).await?;
            session.check(generation)
        })
        .await
        .is_err()
        {
            continue;
        }
        if (ExchangeRedmine {
            connection_id,
            generation,
        })
        .dispatch()
        .await
        .is_err()
        {
            tracing::warn!(connection_id, "Rehearsal job unavailable");
        }
    }
    Ok(())
}
