use laravel::time::Timestamp;
use laravel::{abort_unless, db, prelude::*};
use sync_redmine::{Client, DateWalk, Failure, SourceRow, Window};

use super::{Actor, Connection, Permit, active_ids, fail, lock, vault};
use crate::jobs::scan_redmine::ScanRedmine;

/// Leaves room to finish the window or detail in progress before the job times out.
const LISTING_BUDGET: std::time::Duration = std::time::Duration::from_secs(120);

#[derive(db::FromRow)]
struct Due {
    connection_id: i64,
    organization_id: i64,
    created_by: i64,
}

impl Due {
    fn actor(&self) -> Actor {
        Actor {
            user: self.created_by,
            org: self.organization_id,
        }
    }
}

pub async fn dispatch_due() -> laravel::Result<()> {
    super::runs::resume_interrupted().await?;
    let due = db::query!(
        "SELECT d.connection_id,c.organization_id,c.created_by FROM sync_redmine_connections d
         JOIN sync_connections c ON c.id=d.connection_id JOIN users u ON u.id=c.created_by
         JOIN organization_members m ON m.organization_id=c.organization_id AND m.user_id=u.id
         WHERE sync_app_eligible(d.connection_id) AND d.scheduled AND NOT d.reauth_required AND c.can_read AND NOT c.can_write AND d.due_at <= clock_timestamp()
           AND (d.retry_at IS NULL OR d.retry_at <= clock_timestamp())
           AND (d.lease_until IS NULL OR d.lease_until <= clock_timestamp())
           AND EXISTS (SELECT 1 FROM sync_redmine_projects p WHERE p.connection_id=d.connection_id AND p.enabled)
           AND u.suspended_at IS NULL AND u.auth_source <> 'agent' AND m.role IN ('admin','owner')
         ORDER BY d.due_at,d.connection_id LIMIT 25"
    ).select_as::<Due>().await?;
    for row in due {
        // Each claimant must still win the atomic transition. One disabled
        // integration cannot prevent other organizations from making progress.
        if request_scan(row.actor(), row.connection_id, true).await.is_err() {
            tracing::warn!(connection_id = row.connection_id, "Redmine scan was not dispatched");
        }
    }
    Ok(())
}

pub async fn request_scan(actor: Actor, id: i64, scheduled_only: bool) -> laravel::Result<()> {
    let (generation, app_epoch) = db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        super::super::snapshot::available(id).await?;
        super::super::exchange::inactive(id).await?;
        abort_unless(
            !conn.live
                && !conn.deferred
                && !conn.reauth_required
                && conn.discovery_cipher.is_some()
                && !active_ids(id).await?.is_empty(),
            409,
        )?;
        let app_epoch = super::super::apps::current(actor, id, "redmine").await?;
        let generation = db::query!(
            "UPDATE sync_redmine_connections SET generation=generation+1,state='queued',error_code=NULL,
               lease_until=clock_timestamp()+interval '5 minutes'
             WHERE connection_id={id} AND (NOT {scheduled_only} OR (scheduled AND due_at <= clock_timestamp()))
             RETURNING generation"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        Ok((generation, app_epoch))
    })
    .await?;
    ScanRedmine {
        app_epoch,
        connection_id: id,
        generation,
    }
    .dispatch()
    .await?;
    Ok(())
}

#[derive(db::FromRow)]
struct Scan {
    upper_bound: Timestamp,
    full_scan: bool,
}

pub async fn execute(id: i64, generation: i64) -> laravel::Result<()> {
    execute_pinned(id, generation, None).await
}
pub async fn execute_pinned(id: i64, generation: i64, expected: Option<i64>) -> laravel::Result<()> {
    let owner = db::query!(
        "SELECT id AS connection_id,organization_id,created_by FROM sync_connections
        WHERE id={id} AND provider='redmine'"
    )
    .select_one_as::<Due>()
    .await?
    .or_abort(404)?;
    let actor = owner.actor();
    let scan = db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        let epoch = super::super::apps::current(actor, id, "redmine").await?;
        abort_unless(expected.is_none_or(|e| e == epoch), 409)?;
        abort_unless(
            conn.live && conn.generation == generation && conn.state == "queued",
            409,
        )?;
        db::query!(
            "UPDATE sync_redmine_connections SET state='running',lease_until=clock_timestamp()+interval '5 minutes',
             full_scan=CASE WHEN upper_bound IS NULL
                THEN last_full_at IS NULL OR last_full_at <= clock_timestamp()-interval '1 day' ELSE full_scan END,
             upper_bound=COALESCE(upper_bound,clock_timestamp())
             WHERE connection_id={id} AND lease_until > clock_timestamp() RETURNING upper_bound,full_scan"
        )
        .update_returning_as::<Scan>()
        .await?
        .or_abort(409)
    })
    .await?;
    let worker = Worker {
        actor,
        id,
        generation,
        upper: scan.upper_bound,
        full: scan.full_scan,
    };
    let result = tokio::time::timeout(std::time::Duration::from_secs(210), worker.scan()).await;
    match result {
        Ok(Ok(Ok(done))) => worker.finish(done).await,
        Ok(Ok(Err(failure))) => fail(actor, id, generation, failure).await,
        Err(_) => fail(actor, id, generation, Failure::Timeout).await,
        Ok(Err(_)) => fail(actor, id, generation, Failure::Configuration).await,
    }
}

struct Worker {
    actor: Actor,
    id: i64,
    generation: i64,
    upper: Timestamp,
    full: bool,
}

impl Worker {
    async fn check(&self) -> laravel::Result<Connection> {
        let conn = lock(self.actor, self.id).await?;
        conn.fence(self.generation)?;
        Ok(conn)
    }

    async fn scan(&self) -> laravel::Result<std::result::Result<bool, Failure>> {
        let id = self.id;
        let projects = db::transaction(async |_| {
            self.check().await?;
            active_ids(id).await
        })
        .await?;
        let started = std::time::Instant::now();
        let mut remaining = 50;
        for &project in &projects {
            let (client, watermark, staged) = db::transaction(async |_| {
                let client = self.check().await?.client()?.guarded(Permit {
                    actor: self.actor,
                    id,
                    generation: self.generation,
                });
                let staged = db::query!(
                    "SELECT scanned_upper FROM sync_redmine_projects WHERE connection_id={id}
                    AND project_id={project}"
                )
                .scalar::<Option<Timestamp>>()
                .await?
                .or_abort(409)?;
                let watermark = db::query!(
                    "SELECT watermark FROM sync_redmine_streams WHERE connection_id={id}
                    AND project_id={project} AND resource='issues'"
                )
                .scalar::<Option<Timestamp>>()
                .await?
                .or_abort(409)?;
                Ok((client, watermark, staged))
            })
            .await?;
            if staged != Some(self.upper) {
                let window = Window {
                    previous: if self.full { None } else { watermark },
                    upper: self.upper,
                };
                match self.listing(&client, project, window, started).await? {
                    Ok(true) => {}
                    Ok(false) => return Ok(Ok(false)),
                    Err(error) => return Ok(Err(error)),
                }
            }
            // Durable per-ID pending work survives a mid-page crash. The cursor
            // for child resources advances only after the entire inventory is read.
            loop {
                let pending = db::transaction(async |_| {
                    self.check().await?;
                    db::query!("SELECT source_id FROM sync_redmine_inventory WHERE connection_id={id}
                        AND project_id={project} AND verified AND pending_detail ORDER BY source_updated_at,source_id LIMIT 1")
                        .scalar::<i64>().await
                }).await?;
                let Some(source) = pending else { break };
                if remaining == 0 {
                    return Ok(Ok(false));
                }
                remaining -= 1;
                let row = match client.detail(project, source).await {
                    Ok(detail) => detail,
                    Err(error) => return Ok(Err(error)),
                };
                if !self.detail(project, row).await? {
                    return Ok(Err(Failure::Inconsistent));
                }
            }
        }
        // A public project may have gone private since connection setup even
        // though the scanning service account can still read it. Bind fresh
        // discovery to this generation; never expand the approved IDs.
        let generation = self.generation;
        let client = db::transaction(async |_| {
            Ok(self.check().await?.client()?.guarded(Permit {
                actor: self.actor,
                id,
                generation,
            }))
        })
        .await?;
        let latest = match client.discover().await {
            Ok(latest) if latest.approve(&projects).is_ok() => latest,
            Ok(_) => return Ok(Err(Failure::Denied)),
            Err(error) => return Ok(Err(error)),
        };
        db::transaction(async |_| {
            let conn = self.check().await?;
            let sealed = vault()?
                .encrypt_json(&latest, conn.aad("discovery").as_bytes())
                .map_err(|_| laravel::abort(503))?;
            db::query!(
                "UPDATE sync_redmine_connections SET discovery_cipher={sealed},
                graph_generation={generation},graph_checked_at=clock_timestamp() WHERE connection_id={id}"
            )
            .update()
            .await?;
            Ok(())
        })
        .await?;
        Ok(Ok(true))
    }

    /// Reads the issue list, in date windows when it is too large for one read.
    /// Returns `false` when time ran out and the next job has to continue.
    async fn listing(
        &self,
        client: &Client,
        project: i64,
        window: Window,
        started: std::time::Instant,
    ) -> laravel::Result<std::result::Result<bool, Failure>> {
        let id = self.id;
        let upper = self.upper;
        let saved = db::query!(
            "SELECT listing_walk FROM sync_redmine_projects WHERE connection_id={id} AND project_id={project}
             AND listing_upper={upper} AND listing_walk IS NOT NULL"
        )
        .scalar::<serde_json::Value>()
        .await?
        .and_then(|value| serde_json::from_value::<DateWalk>(value).ok());
        let mut reset = saved.is_none();
        let mut walk = match saved {
            Some(walk) => walk,
            None => match client.issues(project, window).await {
                Ok(rows) => {
                    self.summaries(project, rows, true, None).await?;
                    return Ok(Ok(true));
                }
                Err(Failure::Limit) => match Client::issue_walk(window) {
                    Ok(walk) => walk,
                    Err(error) => return Ok(Err(error)),
                },
                Err(error) => return Ok(Err(error)),
            },
        };
        loop {
            if started.elapsed() > LISTING_BUDGET {
                return Ok(Ok(false));
            }
            let rows = match client.issues_within(project, window, &walk).await {
                Ok(rows) => rows,
                Err(Failure::Limit) if walk.shrink() => continue,
                Err(error) => return Ok(Err(error)),
            };
            let more = walk.advance();
            self.summaries(project, rows, reset, more.then_some(&walk)).await?;
            reset = false;
            if !more {
                return Ok(Ok(true));
            }
        }
    }

    async fn summaries(
        &self,
        project: i64,
        rows: Vec<SourceRow>,
        reset: bool,
        next: Option<&DateWalk>,
    ) -> laravel::Result<()> {
        let id = self.id;
        let next = next.map(|walk| serde_json::json!(walk).to_string());
        db::transaction(async |_| {
            let conn = self.check().await?;
            let cipher = vault()?;
            if self.full && reset {
                // Absence cannot tell deletion apart from lost access. Retain encrypted
                // evidence, but never expose counts or retry details of absent IDs.
                db::query!("UPDATE sync_redmine_inventory SET verified=false,pending_detail=false
                    WHERE connection_id={id} AND project_id={project}").update().await?;
            }
            for row in &rows {
                let source = row.id;
                let updated = row.updated_at;
                let aad = conn.aad(&format!("issues:{project}:{source}"));
                let body = cipher.encrypt_json(&row.body,aad.as_bytes()).map_err(|_| laravel::abort(503))?;
                db::query!(
                    "INSERT INTO sync_redmine_inventory
                     (connection_id,project_id,source_id,source_updated_at,summary_cipher)
                     VALUES ({id},{project},{source},{updated},{body})
                     ON CONFLICT (connection_id,project_id,source_id) DO UPDATE SET
                       source_updated_at=EXCLUDED.source_updated_at,summary_cipher=EXCLUDED.summary_cipher,pending_detail=true,verified=true
                     WHERE EXCLUDED.source_updated_at >= sync_redmine_inventory.source_updated_at"
                ).statement().await?;
            }
            self.check().await?;
            let upper=self.upper;
            // Local resume marker, not an externally visible watermark.
            db::query!("UPDATE sync_redmine_projects SET listing_walk={next}::text::jsonb,listing_upper={upper},
                scanned_upper=CASE WHEN {next}::text IS NULL THEN {upper}::timestamptz ELSE scanned_upper END
                WHERE connection_id={id} AND project_id={project}").update().await?;
            Ok(())
        }).await
    }

    async fn detail(&self, project: i64, row: SourceRow) -> laravel::Result<bool> {
        let id = self.id;
        let source = row.id;
        let updated = row.updated_at;
        db::transaction(async |_| {
            let conn = self.check().await?;
            let aad = conn.aad(&format!("issue_details:{project}:{source}"));
            let body = vault()?
                .encrypt_json(&row.body, aad.as_bytes())
                .map_err(|_| laravel::abort(503))?;
            // An issue edited after the listing simply brings its newer state. The
            // watermark stays at the listing's bound, so the next scan sees it again.
            let n = db::query!(
                "UPDATE sync_redmine_inventory SET detail_cipher={body},detail_updated_at={updated},
                   source_updated_at={updated},pending_detail=false
                 WHERE connection_id={id} AND project_id={project} AND source_id={source}
                   AND source_updated_at<={updated} AND verified AND pending_detail"
            )
            .update()
            .await?;
            Ok(n == 1)
        })
        .await
    }

    async fn finish(&self, done: bool) -> laravel::Result<()> {
        let id = self.id;
        let next_batch = db::transaction(async |_| {
            self.check().await?;
            if done {
                let upper = self.upper;
                // Issue IDs are instance-global. An incremental move can leave both
                // projects apparently current. Quarantine both until a full census
                // confirms exactly one owner; historical rows are not tombstones.
                db::query!(
                    "UPDATE sync_redmine_inventory i SET verified=false,pending_detail=false
                     FROM sync_redmine_projects p
                     WHERE i.connection_id={id} AND i.verified
                       AND p.connection_id=i.connection_id AND p.project_id=i.project_id AND p.enabled
                       AND i.source_id IN (
                        SELECT inv.source_id FROM sync_redmine_inventory inv
                        JOIN sync_redmine_projects pr USING(connection_id, project_id)
                        WHERE inv.connection_id={id} AND inv.verified AND pr.enabled
                        GROUP BY inv.source_id HAVING count(*)>1)"
                )
                .update()
                .await?;
                let missing = db::query!(
                    "SELECT EXISTS(SELECT 1 FROM sync_redmine_inventory i
                      JOIN sync_redmine_projects p USING(connection_id, project_id)
                      WHERE i.connection_id={id} AND p.enabled GROUP BY i.source_id
                      HAVING count(*) FILTER (WHERE i.verified AND NOT i.pending_detail
                          AND i.detail_cipher IS NOT NULL AND i.detail_updated_at=i.source_updated_at) <> 1)"
                )
                .scalar::<bool>()
                .await?
                .or_abort(409)?;
                if missing {
                    db::query!(
                        "UPDATE sync_redmine_connections SET state='failed', error_code='unverified_ids',
                        lease_until=NULL,last_full_at=NULL,upper_bound=NULL,due_at=clock_timestamp()+interval '5 minutes'
                        WHERE connection_id={id}"
                    )
                    .update()
                    .await?;
                    return Ok(None);
                }
                // All active approved projects and all child reads must succeed together.
                // A later denial must never publish a partially advanced cursor.
                let active = active_ids(id).await?;
                let streams = db::query!(
                    "UPDATE sync_redmine_streams s SET watermark={upper}
                     FROM sync_redmine_projects p
                     WHERE s.connection_id={id}
                       AND p.connection_id=s.connection_id AND p.project_id=s.project_id AND p.enabled
                       AND (s.watermark IS NULL OR s.watermark <= {upper})"
                )
                .update()
                .await?;
                abort_unless(streams as usize == 2 * active.len(), 409)?;
                db::query!(
                    "UPDATE sync_redmine_connections SET state='complete', lease_until=NULL,
                     last_full_at=CASE WHEN full_scan THEN upper_bound ELSE last_full_at END,
                     upper_bound=NULL,
                     due_at=clock_timestamp()+interval '5 minutes'
                     WHERE connection_id={id}"
                )
                .update()
                .await?;
                return Ok(None);
            }

            // More detail rows remain in this scan window: keep the window pinned and
            // immediately chain the next bounded batch job if the connection is still eligible.
            let can_chain = super::super::snapshot::available(id).await.is_ok()
                && super::super::exchange::inactive(id).await.is_ok();
            let app_epoch = if can_chain {
                super::super::apps::current(self.actor, id, "redmine").await.ok()
            } else {
                None
            };
            if let Some(app_epoch) = app_epoch {
                let next_generation = db::query!(
                    "UPDATE sync_redmine_connections
                     SET generation = generation + 1,
                         state = 'queued',
                         error_code = NULL,
                         lease_until = clock_timestamp() + interval '5 minutes',
                         due_at = clock_timestamp()
                     WHERE connection_id = {id}
                     RETURNING generation"
                )
                .scalar::<i64>()
                .await?
                .or_abort(409)?;
                Ok(Some((next_generation, app_epoch)))
            } else {
                db::query!(
                    "UPDATE sync_redmine_connections
                     SET state = 'ready', lease_until = NULL, due_at = clock_timestamp()
                     WHERE connection_id = {id}"
                )
                .update()
                .await?;
                Ok(None)
            }
        })
        .await?;

        if let Some((next_generation, app_epoch)) = next_batch
            && let Err(err) = Box::pin(async move {
                ScanRedmine {
                    app_epoch,
                    connection_id: id,
                    generation: next_generation,
                }
                .dispatch()
                .await
            })
            .await
        {
            let _ = db::transaction(async |_| {
                db::query!(
                    "UPDATE sync_redmine_connections
                     SET state = 'ready', lease_until = NULL
                     WHERE connection_id = {id} AND generation = {next_generation} AND state = 'queued'"
                )
                .update()
                .await?;
                Ok(())
            })
            .await;
            return Err(err);
        }

        Ok(())
    }
}
