mod apply;
mod receipt;

use super::{
    Actor, Session, SyncPolicy, hash,
    inspect::{Baseline, Live, inspect},
    mode, owner,
};
use integration_sync::conflict::{Resolution, choose, clocks_trusted};
use laravel::{abort_unless, db, prelude::*, time::Timestamp};
use serde_json::{Value, json};
use sync_redmine::bridge::Change;

#[derive(db::FromRow)]
struct Operation {
    id: i64,
    issue_id: i64,
    comment_id: Option<i64>,
    origin: String,
    field: String,
    state: String,
    created_at: Timestamp,
    db_now: Timestamp,
    original: Option<String>,
    audience: Option<String>,
    seal: Option<String>,
    force_review: bool,
    choice: Option<String>,
    approver: Option<i64>,
    sent_hash: Option<String>,
    remote_revision: Option<i64>,
}

fn translate_db_timestamp(ts: Timestamp, db_now: Timestamp, app_now: Timestamp) -> Option<Timestamp> {
    let offset = app_now.as_nanosecond().checked_sub(db_now.as_nanosecond())?;
    let adjusted = ts.as_nanosecond().checked_add(offset)?;
    Timestamp::from_nanosecond(adjusted).ok()
}

impl Operation {
    fn key(&self, s: &Session) -> String {
        format!("compasify:{}:{}:{}", s.id, s.generation, self.id)
    }

    async fn load(s: &Session, id: i64) -> laravel::Result<Option<Self>> {
        let connection = s.id;
        let generation = s.generation;
        let revision = s.revision;
        db::query!(
            "SELECT id,issue_id,comment_id,origin,field,state,created_at,clock_timestamp() AS db_now,original,audience,seal,
            force_review,choice,approver,sent_hash,remote_revision FROM sync_exchange_intents WHERE id={id} AND
            connection_id={connection} AND generation={generation} AND revision_id={revision}
            AND state NOT IN ('cancelled','done') FOR UPDATE"
        )
        .select_one_as::<Self>()
        .await
    }

    async fn current(&self, s: &Session) -> laravel::Result<(Baseline, Live)> {
        let connection = s.id;
        let issue = self.issue_id;
        let b = db::query!(
            "SELECT issue_id,source_id,project_id,source_project,subject,status
            FROM sync_exchange_baselines WHERE connection_id={connection} AND issue_id={issue}
            FOR UPDATE"
        )
        .select_one_as::<Baseline>()
        .await?
        .or_abort(409)?;
        let live = Box::pin(inspect(s, &b, &self.key(s), &self.field)).await?;
        if let Some(approver) = self.approver {
            SyncPolicy::authorize(approver, s.owner.org).await?;
            abort_unless(s.map.users.values().any(|u| *u == approver), 403)?;
        }
        Ok((b, live))
    }

    async fn settle(&self, s: &Session, digest: &str) -> laravel::Result<()> {
        let connection = s.id;
        let issue = self.issue_id;
        let id = self.id;
        let field = &self.field;
        db::query!(
            "UPDATE sync_exchange_baselines SET subject=CASE WHEN {field}='subject' THEN {digest}
               ELSE subject END,status=CASE WHEN {field}='status' THEN {digest} ELSE status END
            WHERE connection_id={connection} AND issue_id={issue}"
        )
        .update()
        .await?;
        db::query!("UPDATE sync_exchange_intents SET state='done' WHERE id={id}")
            .update()
            .await?;
        Ok(())
    }

    async fn propose(&self, s: &Session, b: &Baseline, live: &Live) -> laravel::Result<Proposal> {
        let r = &live.remote;
        let app_now = Timestamp::now();
        let local_at = (self.origin == "local")
            .then(|| translate_db_timestamp(self.created_at, self.db_now, app_now))
            .flatten();
        let (base, source, local, raw, source_at, change) = match self.field.as_str() {
            "subject" => (
                b.subject.as_str(),
                r.subject.clone(),
                live.issue.summary.clone(),
                live.issue.summary.clone(),
                r.subject_at,
                Change::Subject(live.issue.summary.clone()),
            ),
            "status" => (
                b.status.as_str(),
                r.status_id.to_string(),
                live.status.to_string(),
                live.issue.status_id.to_string(),
                r.status_at,
                Change::Status(live.status),
            ),
            "note" => {
                abort_unless(
                    r.notes.len() < 1000
                        && receipt::allocation_floor(s.id).await? < i64::MAX
                        && !r.notes.iter().any(|n| n.id == i64::MAX),
                    413,
                )?;
                let value = apply::local_note(self, live).await?;
                (
                    "",
                    String::new(),
                    value.clone(),
                    value.clone(),
                    None,
                    Change::Note(value),
                )
            }
            _ => return Err(laravel::abort(422)),
        };
        if self.field == "subject" {
            abort_unless(
                local == local.trim()
                    && !local.is_empty()
                    && local.chars().count() <= 255
                    && !local.chars().any(char::is_control),
                422,
            )?;
        }
        if self.origin == "local" {
            abort_unless(
                self.original.as_deref() == Some(hash(&raw).as_str()) && self.audience.as_ref() == Some(&live.audience),
                403,
            )?;
        }
        let src = hash(&source);
        let dst = hash(&local);
        let trusted = r.clock_trusted && clocks_trusted(r.observed_at, app_now, source_at, local_at);
        let resolution = if self.field == "note" {
            Resolution::Compasify
        } else {
            choose(
                s.strategy,
                &base,
                &src.as_str(),
                &dst.as_str(),
                source_at,
                local_at,
                trusted,
            )
        };
        let resolution = if self.force_review && resolution != Resolution::Equal {
            Resolution::Review
        } else {
            resolution
        };
        // No persisted plaintext diffs. Freshly reconstruct the proposal under
        // policy on every display, decision, dispatch and retry.
        let seal = super::super::graph::digest(&(
            s.app_epoch,
            self.key(s),
            s.bridge.instance(),
            s.revision,
            &self.field,
            base,
            &src,
            &dst,
            (r.id, r.revision, r.acl_revision, r.epoch()),
            (&live.issue.key, live.issue.updated_at, &live.audience),
        ));
        Ok(Proposal {
            source,
            local,
            seal,
            resolution,
            change,
        })
    }
}

struct Proposal {
    source: String,
    local: String,
    seal: String,
    resolution: Resolution,
    change: Change,
}

async fn prepare(s: &Session, op: &Operation) -> laravel::Result<bool> {
    let id = op.id;
    let (base, live) = Box::pin(op.current(s)).await?;
    if op.field == "journals" {
        Box::pin(apply::journals(s, op, &live)).await?;
        op.settle(s, "").await?;
        return Ok(false);
    }
    let p = op.propose(s, &base, &live).await?;
    let seal = &p.seal;
    let approved = op.seal.as_ref() == Some(seal);
    abort_unless(
        op.choice.is_none() || approved || p.resolution == Resolution::Review,
        409,
    )?;
    let use_side = match (p.resolution, approved, op.choice.as_deref()) {
        (Resolution::Review, true, Some("source")) => Resolution::Source,
        (Resolution::Review, true, Some("compasify")) => Resolution::Compasify,
        _ => p.resolution,
    };
    match use_side {
        Resolution::Equal => op.settle(s, &hash(&p.local)).await?,
        Resolution::Review => {
            db::query!(
                "UPDATE sync_exchange_intents SET state='review',force_review=true,seal={seal},
                choice=NULL,approver=NULL WHERE id={id}"
            )
            .update()
            .await?;
        }
        Resolution::Source => {
            Box::pin(apply::field(s, op, live)).await?;
            op.settle(s, &hash(&p.source)).await?;
            s.audit("exchange.received", Some(id), &op.field).await?;
        }
        Resolution::Compasify => {
            // A poll alone is never authority to export a local change.
            abort_unless(op.origin == "local", 403)?;
            let sent = hex::encode(p.change.checksum());
            let revision = live.remote.revision;
            db::query!(
                "UPDATE sync_exchange_intents SET state='uncertain',sent_hash={sent},
                remote_revision={revision},seal={seal} WHERE id={id}"
            )
            .update()
            .await?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(db::FromRow)]
struct Id {
    id: i64,
}

async fn pending(s: &Session, review: bool) -> laravel::Result<Vec<Id>> {
    let id = s.id;
    let generation = s.generation;
    db::query!(
        "SELECT id FROM sync_exchange_intents WHERE connection_id={id} AND generation={generation}
        AND state NOT IN ('done','cancelled') AND (NOT {review} OR state='review')
        ORDER BY CASE state WHEN 'uncertain' THEN 0 WHEN 'pending' THEN 1 ELSE 2 END,
            last_checked NULLS FIRST,id LIMIT 1000"
    )
    .select_as::<Id>()
    .await
}

async fn poll(actor: Actor, id: i64, generation: i64) -> laravel::Result<Vec<Id>> {
    let s = Session::open(actor, id).await?;
    s.check(generation)?;
    let revision = s.revision;
    db::query!(
        "INSERT INTO sync_exchange_intents(connection_id,generation,revision_id,issue_id,origin,field)
        SELECT {id},{generation},{revision},b.issue_id,'scan',f.kind FROM sync_exchange_baselines b
        CROSS JOIN (VALUES('subject'),('status'),('journals')) f(kind) WHERE b.connection_id={id}
        AND NOT EXISTS(SELECT FROM sync_exchange_intents t WHERE t.connection_id={id}
            AND t.generation={generation} AND t.issue_id=b.issue_id AND t.field=f.kind
            AND t.state NOT IN ('done','cancelled')) ORDER BY b.issue_id,f.kind"
    )
    .statement()
    .await?;
    pending(&s, false).await
}

pub async fn execute(id: i64, generation: i64) -> laravel::Result<()> {
    let actor = owner(id).await?;
    let work = db::transaction(async |_| Box::pin(poll(actor, id, generation)).await).await?;
    for Id { id: operation } in work {
        // TX1 is committed before any conditional operation can leave the DB.
        // A lost worker or response always resumes on the receipt path.
        let dispatch = db::transaction(async |_| {
            let s = Session::open(actor, id).await?;
            s.check(generation)?;
            // Do not interpret later edits against a baseline whose previous
            // conditional result is still unknown, even for stale worklists.
            if super::uncertain(id).await?.is_some_and(|first| first != operation) {
                return Ok(None);
            }
            let Some(op) = Operation::load(&s, operation).await? else {
                return Ok(None);
            };
            if op.state == "uncertain" {
                return Ok(Some(false));
            }
            db::query!("UPDATE sync_exchange_intents SET last_checked=clock_timestamp() WHERE id={operation}")
                .update()
                .await?;
            match db::transaction(async |_| Box::pin(prepare(&s, &op)).await).await {
                Ok(send) => Ok(send.then_some(true)),
                Err(_) => {
                    db::query!(
                        "UPDATE sync_exchange_intents SET state='blocked',seal=NULL,choice=NULL,
                        approver=NULL WHERE id={operation}"
                    )
                    .update()
                    .await?;
                    Ok(None)
                }
            }
        })
        .await?;
        if let Some(first_attempt) = dispatch {
            // Deliberately synchronous fixture CAS under local locks. This is
            // *not* permission to add network I/O inside a DB transaction.
            let still_uncertain = db::transaction(async |_| {
                let s = Session::open(actor, id).await?;
                s.check(generation)?;
                if super::uncertain(id).await? == Some(operation)
                    && let Some(op) = Operation::load(&s, operation).await?
                    && op.state == "uncertain"
                {
                    Box::pin(receipt::deliver(&s, &op, first_attempt)).await?;
                }
                Ok(super::uncertain(id).await?.is_some())
            })
            .await?;
            if still_uncertain {
                break;
            }
        }
    }
    Ok(())
}

async fn review(s: &Session, op: &Operation) -> laravel::Result<Value> {
    abort_unless(
        op.state == "review" && matches!(op.field.as_str(), "subject" | "status"),
        409,
    )?;
    let (base, live) = Box::pin(op.current(s)).await?;
    let p = op.propose(s, &base, &live).await?;
    abort_unless(
        p.resolution == Resolution::Review && op.seal.as_ref() == Some(&p.seal),
        409,
    )?;
    Ok(
        json!({"id":op.id.to_string(),"issue_key":live.issue.key,"field":op.field,
        "source":p.source,"local":p.local,"seal":p.seal}),
    )
}

pub async fn resolve(
    actor: Actor,
    id: i64,
    generation: i64,
    operation: i64,
    seal: &str,
    choice: &str,
) -> laravel::Result<()> {
    abort_unless(matches!(choice, "source" | "compasify"), 422)?;
    db::transaction(async |_| {
        let s = Session::open(actor, id).await?;
        s.check(generation)?;
        abort_unless(super::uncertain(id).await?.is_none(), 409)?;
        let op = Operation::load(&s, operation).await?.or_abort(409)?;
        let diff = Box::pin(review(&s, &op)).await?;
        abort_unless(diff["seal"] == seal, 409)?;
        let user = actor.user;
        let n = db::query!(
            "UPDATE sync_exchange_intents SET state='pending',choice={choice},approver={user}
           WHERE id={operation} AND state='review' AND seal={seal}"
        )
        .update()
        .await?;
        abort_unless(n == 1, 409)?;
        s.audit("exchange.resolved", Some(operation), choice).await
    })
    .await
}

/// The owner can request readback on the same sandbox after reauthentication.
/// Never enter poll/prepare; missing proof stays uncertain and blocks mode changes.
pub async fn reconcile(actor: Actor, id: i64, operation: i64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let s = Session::build(actor, id, true).await?;
        abort_unless(
            actor.user == s.owner.user && s.active && super::uncertain(id).await? == Some(operation),
            403,
        )?;
        let op = Operation::load(&s, operation).await?.or_abort(409)?;
        abort_unless(op.state == "uncertain", 409)?;
        Box::pin(receipt::deliver(&s, &op, false)).await?;
        abort_unless(super::uncertain(id).await? != Some(operation), 409)
    })
    .await
}

pub async fn status(actor: Actor, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        SyncPolicy::authorize(actor.user, actor.org).await?;
        abort_unless(owner(id).await?.org == actor.org, 404)?;
        super::super::apps::current(owner(id).await?, id, "redmine").await?;
        let unavailable = || {
            json!({"available":false,"mode":"mirror","strategy":"queue",
            "generation":"0","pending":0,"uncertain":0,"blocked":0,"conflicts":[]})
        };
        let Ok(s) = db::transaction(async |_| Session::open(actor, id).await).await else {
            let mut fallback = unavailable();
            if let Some(m) = mode(id).await? {
                fallback["mode"] = json!(m.mode);
                fallback["strategy"] = json!(m.strategy);
                fallback["generation"] = json!(m.generation.to_string());
                fallback["uncertain"] = json!(i64::from(super::uncertain(id).await?.is_some()));
            }
            return Ok(fallback);
        };
        if !s.map.users.values().any(|u| *u == actor.user) {
            return Ok(unavailable());
        }
        let mut result = unavailable();
        result["available"] = json!(true);
        result["strategy"] = json!(s.strategy);
        result["generation"] = json!(s.generation.to_string());
        if let Some(saved) = mode(id).await? {
            result["mode"] = json!(saved.mode);
        }
        if s.active {
            let mut conflicts = vec![];
            let mut hidden = 0;
            for Id { id: op_id } in pending(&s, true).await? {
                let op = Operation::load(&s, op_id).await?.or_abort(409)?;
                match db::transaction(async |_| Box::pin(review(&s, &op)).await).await {
                    Ok(diff) => conflicts.push(diff),
                    Err(_) => hidden += 1,
                }
            }
            let generation = s.generation;
            #[derive(db::FromRow)]
            struct Counts {
                pending: i64,
                uncertain: i64,
                blocked: i64,
            }
            let counts = db::query!(
                "SELECT count(*) FILTER(WHERE state='pending') AS pending,
              count(*) FILTER(WHERE state='uncertain') AS uncertain,count(*) FILTER(WHERE state='blocked') AS blocked
              FROM sync_exchange_intents WHERE connection_id={id} AND generation={generation}"
            )
            .select_one_as::<Counts>()
            .await?
            .or_abort(409)?;
            result["pending"] = json!(counts.pending);
            result["uncertain"] = json!(counts.uncertain);
            result["blocked"] = json!(counts.blocked + hidden);
            if counts.uncertain == 0 {
                result["conflicts"] = Value::Array(conflicts);
            }
        }
        Ok(result)
    })
    .await
}
