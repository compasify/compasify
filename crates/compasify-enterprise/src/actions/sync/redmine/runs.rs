//! Queued import runs. Each step commits its data together with the new position, so
//! an interrupted run continues where it stopped instead of starting over.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use laravel::queue::{Queueable, job};
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sync_redmine::DateWalk;

use super::import::ImportMapping;
use super::report::Report;
use super::{Actor, apply, extras, lock, prepare};
use crate::models::{SyncPolicy, User};
use crate::services::audit_logger::AuditLogger;

/// Issues handled in one transaction.
const BATCH: usize = 50;
/// A new job takes over after this long, well inside the job timeout.
const BUDGET: Duration = Duration::from_secs(100);
const MAX_STALLS: i32 = 5;

const ISSUE_COUNTERS: [&str; 4] = ["created", "skipped", "comments_imported", "links_imported"];
const EXTRA_COUNTERS: [&str; 7] = [
    "wiki_pages_imported",
    "time_entries_imported",
    "attachments_imported",
    "attachments_failed",
    "descriptions_updated",
    "descriptions_skipped_edited",
    "comments_updated",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Issues,
    Extras,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Issues => "issues",
            Self::Extras => "extras",
        }
    }

    fn first_phase(self) -> &'static str {
        match self {
            Self::Issues => "setup",
            Self::Extras => "wiki",
        }
    }
}

/// The queue only carries the run number; the approved mapping stays in the database.
#[derive(Clone, Debug, Queueable)]
pub struct ImportRedmine {
    pub run_id: i64,
    pub attempt: i64,
}

#[job(tries = 1, timeout = 300.seconds())]
impl ImportRedmine {
    pub async fn handle(self) -> laravel::Result<()> {
        Box::pin(execute(self.run_id, self.attempt)).await
    }
}

/// What a run has to remember between jobs besides its position.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Memo {
    /// Issues with a higher local id were created by this run.
    pub first_issue_id: i64,
    /// Source names by kind and source id, for readable history entries.
    pub names: BTreeMap<String, BTreeMap<i64, String>>,
    pub fields: BTreeMap<i64, prepare::Field>,
    pub versions: BTreeMap<i64, prepare::SourceVersion>,
    /// Restricted security level per target project.
    pub private_levels: BTreeMap<i64, i64>,
    pub pages: Option<VecDeque<extras::PendingPage>>,
    pub walk: Option<DateWalk>,
}

pub(super) enum Next {
    More,
    Done,
    /// The source asked for a pause of this many seconds.
    Wait(u64),
}

pub(super) struct Run {
    pub id: i64,
    pub connection: i64,
    pub actor: Actor,
    pub attempt: i64,
    pub kind: Kind,
    pub mapping: ImportMapping,
    pub ids: Vec<i64>,
    pub phase: String,
    pub position: usize,
    pub memo: Memo,
    pub report: Report,
}

#[derive(db::FromRow)]
struct Row {
    id: i64,
    connection_id: i64,
    organization_id: i64,
    actor_id: i64,
    kind: String,
    mapping: Value,
    source_ids: Value,
    phase: String,
    position: i64,
    memo: Value,
    report: Value,
    attempt: i64,
}

impl Run {
    async fn load(id: i64, attempt: i64) -> laravel::Result<Option<Self>> {
        let Some(row) = db::query!(
            "SELECT id,connection_id,organization_id,actor_id,kind,mapping,source_ids,phase,position,memo,report,attempt
             FROM sync_redmine_import_runs WHERE id={id} AND attempt={attempt} AND state='running'"
        )
        .select_one_as::<Row>()
        .await?
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            id: row.id,
            connection: row.connection_id,
            actor: Actor {
                user: row.actor_id,
                org: row.organization_id,
            },
            attempt: row.attempt,
            kind: if row.kind == "issues" {
                Kind::Issues
            } else {
                Kind::Extras
            },
            mapping: serde_json::from_value(row.mapping).map_err(|_| laravel::abort(422))?,
            ids: serde_json::from_value(row.source_ids).map_err(|_| laravel::abort(422))?,
            phase: row.phase,
            position: usize::try_from(row.position).unwrap_or(0),
            memo: serde_json::from_value(row.memo).map_err(|_| laravel::abort(422))?,
            report: serde_json::from_value(row.report).map_err(|_| laravel::abort(422))?,
        }))
    }

    pub fn source_projects(&self) -> Vec<(i64, i64)> {
        self.mapping.projects.iter().map(|(src, dst)| (*src, *dst)).collect()
    }

    pub fn enter(&mut self, phase: &str) {
        phase.clone_into(&mut self.phase);
        self.position = 0;
    }

    /// Fails when another worker took the run over, which rolls the step back.
    pub async fn save(&self) -> laravel::Result<()> {
        let (id, attempt) = (self.id, self.attempt);
        let phase = &self.phase;
        let position = self.position as i64;
        let memo = json!(self.memo).to_string();
        let report = json!(self.report).to_string();
        let saved = db::query!(
            "UPDATE sync_redmine_import_runs SET phase={phase},position={position},memo={memo}::text::jsonb,
               report={report}::text::jsonb,stalls=0,updated_at=clock_timestamp(),
               lease_until=clock_timestamp()+interval '6 minutes'
             WHERE id={id} AND attempt={attempt} AND state='running'"
        )
        .update()
        .await?;
        abort_unless(saved == 1, 409)
    }

    /// Keeps a long step from looking interrupted.
    pub async fn renew(&self) -> laravel::Result<()> {
        let (id, attempt) = (self.id, self.attempt);
        let renewed = db::query!(
            "UPDATE sync_redmine_import_runs SET lease_until=clock_timestamp()+interval '6 minutes'
             WHERE id={id} AND attempt={attempt} AND state='running'"
        )
        .update()
        .await?;
        abort_unless(renewed == 1, 409)
    }

    fn in_batches(&self) -> bool {
        matches!(self.phase.as_str(), "issues" | "content" | "links")
    }

    async fn step(&mut self, size: usize) -> laravel::Result<Next> {
        let end = (self.position + size).min(self.ids.len());
        match self.phase.as_str() {
            "setup" => Box::pin(prepare::setup(self)).await,
            "issues" => Box::pin(apply::issues(self, end)).await,
            "content" => Box::pin(apply::content(self, end)).await,
            "finish" => Box::pin(apply::finish(self)).await,
            "wiki" => Box::pin(extras::wiki(self)).await,
            "time_entries" => Box::pin(extras::time_entries(self)).await,
            "attachments" => Box::pin(extras::attachments(self, end)).await,
            "links" => Box::pin(extras::links(self, end)).await,
            _ => Err(laravel::abort(422)),
        }
    }

    /// Records one issue that cannot be imported and moves on. Access is checked
    /// again first, so lost permissions stop the run instead of skipping everything.
    async fn skip_one(&mut self) -> laravel::Result<()> {
        db::transaction(async |_| {
            let conn = lock(self.actor, self.connection).await?;
            super::import::authorize_mapping(self.actor, self.connection, &self.mapping, false).await?;
            if let Some(&source) = self.ids.get(self.position) {
                let project = super::import::load_staged_ids(&conn, &[source])
                    .await?
                    .first()
                    .map_or(0, |item| item.project_id);
                self.report
                    .warn(project, "issues_failed", format!("#{source}"), self.phase.clone());
            }
            self.position += 1;
            self.save().await
        })
        .await
    }

    async fn requeue(&self, wait: Option<u64>) -> laravel::Result<()> {
        let (id, attempt) = (self.id, self.attempt);
        let seconds = wait.map_or(1800, |secs| secs.clamp(1, 3600)) as i64;
        let next = db::query!(
            "UPDATE sync_redmine_import_runs SET attempt=attempt+1,state='queued',updated_at=clock_timestamp(),
               lease_until=clock_timestamp()+make_interval(secs => {seconds}::bigint::double precision)
             WHERE id={id} AND attempt={attempt} AND state='running' RETURNING attempt"
        )
        .scalar::<i64>()
        .await?;
        if wait.is_none()
            && let Some(attempt) = next
        {
            ImportRedmine { run_id: id, attempt }.dispatch().await?;
        }
        Ok(())
    }

    async fn close(&self, error: Option<&str>) -> laravel::Result<()> {
        let (id, attempt) = (self.id, self.attempt);
        let state = if error.is_some() { "failed" } else { "complete" };
        db::query!(
            "UPDATE sync_redmine_import_runs SET state={state},error_code={error},lease_until=NULL,
               updated_at=clock_timestamp(),finished_at=clock_timestamp()
             WHERE id={id} AND attempt={attempt} AND state='running'"
        )
        .update()
        .await?;
        let action = match (self.kind, error) {
            (_, Some(_)) => "redmine_import.failed",
            (Kind::Issues, None) => "redmine_import.completed",
            (Kind::Extras, None) => "redmine_import.extras_completed",
        };
        let _ = AuditLogger::record(
            self.actor.org as u64,
            Some(self.actor.user as u64),
            "sync",
            action,
            Some("SyncConnection"),
            Some(self.connection as u64),
            format!(
                "Redmine import run #{id} for connection #{}: {} created, {} skipped",
                self.connection,
                self.report.total("created"),
                self.report.total("skipped")
            ),
            json!({"run_id": id, "kind": self.kind.as_str(), "error": error, "totals": self.report.totals}),
            None,
        )
        .await;
        Ok(())
    }
}

fn error_code(error: &laravel::Error) -> &'static str {
    match error.status().as_u16() {
        401 | 403 | 404 => "permission",
        409 => "conflict",
        422 => "mapping",
        _ => "internal",
    }
}

async fn execute(run_id: i64, attempt: i64) -> laravel::Result<()> {
    let claimed = db::query!(
        "UPDATE sync_redmine_import_runs SET state='running',updated_at=clock_timestamp(),
           lease_until=clock_timestamp()+interval '6 minutes'
         WHERE id={run_id} AND attempt={attempt} AND state='queued'"
    )
    .update()
    .await?;
    if claimed == 0 {
        return Ok(());
    }
    let started = Instant::now();
    // Below this position issues are retried one at a time to isolate the broken one.
    let mut careful_until = 0;
    loop {
        let Some(mut run) = Run::load(run_id, attempt).await? else {
            return Ok(());
        };
        let position = run.position;
        let size = if position < careful_until { 1 } else { BATCH };
        match run.step(size).await {
            Ok(Next::More) if started.elapsed() < BUDGET => {}
            Ok(Next::More) => return run.requeue(None).await,
            Ok(Next::Wait(seconds)) => return run.requeue(Some(seconds)).await,
            Ok(Next::Done) => return run.close(None).await,
            Err(error) => {
                tracing::warn!(run_id, phase = %run.phase, position, %error, "Redmine import step failed");
                // The failed step may have changed the copy in memory.
                let Some(mut run) = Run::load(run_id, attempt).await? else {
                    return Ok(());
                };
                if !run.in_batches() {
                    return run.close(Some(error_code(&error))).await;
                }
                if size > 1 {
                    careful_until = position + size;
                } else if let Err(error) = run.skip_one().await {
                    return run.close(Some(error_code(&error))).await;
                }
            }
        }
    }
}

pub(super) async fn active(connection: i64) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT EXISTS(SELECT 1 FROM sync_redmine_import_runs
         WHERE connection_id={connection} AND state IN ('queued','running'))"
    )
    .scalar::<bool>()
    .await?
    .unwrap_or(false))
}

/// The caller holds the connection lock, so two requests cannot both start a run.
pub(super) async fn create(
    actor: Actor,
    connection: i64,
    kind: Kind,
    mapping: &ImportMapping,
    ids: &[i64],
) -> laravel::Result<i64> {
    abort_unless(!active(connection).await?, 409)?;
    let Actor { user, org } = actor;
    let kind_name = kind.as_str();
    let phase = kind.first_phase();
    let mapping = json!(mapping).to_string();
    let source_ids = json!(ids).to_string();
    // Issues created by an attempt that never finished still need their second pass.
    let unfinished = db::query!(
        "SELECT (memo->>'first_issue_id')::bigint FROM (
            SELECT memo,state FROM sync_redmine_import_runs
            WHERE connection_id={connection} AND kind='issues' ORDER BY id DESC LIMIT 1
         ) last WHERE state='failed'"
    )
    .scalar::<Option<i64>>()
    .await?
    .flatten()
    .filter(|id| *id > 0);
    let first_issue_id = match unfinished {
        Some(id) => id,
        None => db::query!("SELECT COALESCE(max(id),0) FROM issues")
            .scalar::<i64>()
            .await?
            .unwrap_or(0),
    };
    let memo = json!(Memo {
        first_issue_id,
        ..Default::default()
    })
    .to_string();
    let report = json!(Report::default()).to_string();
    db::query!(
        "INSERT INTO sync_redmine_import_runs(connection_id,organization_id,actor_id,kind,mapping,source_ids,phase,
           memo,report,lease_until)
         VALUES({connection},{org},{user},{kind_name},{mapping}::text::jsonb,{source_ids}::text::jsonb,{phase},
           {memo}::text::jsonb,{report}::text::jsonb,clock_timestamp()+interval '30 minutes') RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)
}

pub(super) async fn dispatch(run_id: i64) -> laravel::Result<()> {
    let Some(attempt) = db::query!("SELECT attempt FROM sync_redmine_import_runs WHERE id={run_id} AND state='queued'")
        .scalar::<i64>()
        .await?
    else {
        return Ok(());
    };
    ImportRedmine { run_id, attempt }.dispatch().await?;
    Ok(())
}

#[derive(db::FromRow)]
struct ViewRow {
    id: i64,
    kind: String,
    state: String,
    phase: String,
    position: i64,
    total: i64,
    pages_left: Option<i64>,
    source_projects: i64,
    report: Value,
    error_code: Option<String>,
    interrupted: bool,
    created_at: laravel::time::Timestamp,
    finished_at: Option<laravel::time::Timestamp>,
    targets: Value,
}

fn view(row: ViewRow) -> laravel::Result<Value> {
    let report: Report = serde_json::from_value(row.report).map_err(|_| laravel::abort(500))?;
    let counters: &[&str] = if row.kind == "issues" {
        &ISSUE_COUNTERS
    } else {
        &EXTRA_COUNTERS
    };
    let mut body = Map::new();
    for name in counters {
        body.insert((*name).to_owned(), json!(report.total(name)));
    }
    let total = match row.phase.as_str() {
        "issues" | "content" | "attachments" | "links" => row.total,
        "wiki" | "time_entries" => row.source_projects,
        _ => 0,
    };
    let resumable = row.state == "failed" || row.interrupted;
    body.insert("warnings".into(), json!(report.warnings));
    body.insert("counters".into(), json!(report.totals));
    body.insert(
        "projects".into(),
        report
            .projects
            .iter()
            .map(|(id, counters)| json!({"id": id, "counters": counters}))
            .collect(),
    );
    body.insert("target_projects".into(), row.targets);
    body.insert(
        "run".into(),
        json!({
            "id": row.id,
            "kind": row.kind,
            "state": row.state,
            "phase": row.phase,
            "processed": row.position.min(total),
            "total": total,
            "pages_left": row.pages_left,
            "error": row.error_code,
            "resumable": resumable,
            "created_at": row.created_at.to_string(),
            "finished_at": row.finished_at.map(|at| at.to_string()),
        }),
    );
    Ok(Value::Object(body))
}

/// The most recent run of one kind, for progress polling. It takes no lock on the
/// connection, so it does not wait for the batch in progress.
async fn latest(actor: Actor, connection: i64, kind: Kind) -> laravel::Result<Option<Value>> {
    let Actor { user, org } = actor;
    let kind = kind.as_str();
    db::query!(
        "SELECT r.id,r.kind,r.state,r.phase,r.position,jsonb_array_length(r.source_ids)::bigint AS total,
           CASE WHEN jsonb_typeof(r.memo->'pages')='array'
                THEN jsonb_array_length(r.memo->'pages')::bigint END AS pages_left,
           (SELECT count(*) FROM jsonb_object_keys(r.mapping->'projects')) AS source_projects,
           r.report,r.error_code,
           (r.state IN ('queued','running') AND r.lease_until <= clock_timestamp()) AS interrupted,
           r.created_at,r.finished_at,
           COALESCE((SELECT jsonb_agg(jsonb_build_object('id',p.id,'key',p.key,'name',p.name,
                'url','/projects/'||p.id||'/issues') ORDER BY p.name,p.id)
             FROM projects p WHERE p.organization_id=r.organization_id
               AND p.id IN (SELECT value::bigint FROM jsonb_each_text(r.mapping->'projects'))),'[]'::jsonb) AS targets
         FROM sync_redmine_import_runs r JOIN sync_connections c ON c.id=r.connection_id
         WHERE r.connection_id={connection} AND r.organization_id={org} AND c.created_by={user} AND r.kind={kind}
         ORDER BY r.id DESC LIMIT 1"
    )
    .select_one_as::<ViewRow>()
    .await?
    .map(view)
    .transpose()
}

pub(super) async fn latest_or_fail(actor: Actor, connection: i64, kind: Kind) -> laravel::Result<Value> {
    latest(actor, connection, kind).await?.or_abort(404)
}

pub async fn import_status(actor: Actor, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        SyncPolicy::authorize(actor.user, actor.org).await?;
        super::super::apps::current(actor, id, "redmine").await?;
        Ok(json!({
            "issues": latest(actor, id, Kind::Issues).await?,
            "extras": latest(actor, id, Kind::Extras).await?,
        }))
    })
    .await
}

/// Continues a failed or interrupted run from its last saved position.
pub async fn import_resume(actor: Actor, id: i64, run_id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        lock(actor, id).await?;
        let resumed = db::query!(
            "UPDATE sync_redmine_import_runs r SET state='queued',attempt=attempt+1,stalls=0,error_code=NULL,
               finished_at=NULL,updated_at=clock_timestamp(),lease_until=clock_timestamp()+interval '30 minutes'
             WHERE r.id={run_id} AND r.connection_id={id}
               AND (r.state='failed' OR (r.state IN ('queued','running') AND r.lease_until <= clock_timestamp()))
               AND NOT EXISTS (SELECT 1 FROM sync_redmine_import_runs newer
                 WHERE newer.connection_id={id} AND newer.id>r.id AND newer.kind=r.kind)
               AND NOT EXISTS (SELECT 1 FROM sync_redmine_import_runs other
                 WHERE other.connection_id={id} AND other.id<>r.id AND other.state IN ('queued','running'))"
        )
        .update()
        .await?;
        abort_unless(resumed == 1, 409)
    })
    .await?;
    dispatch(run_id).await?;
    import_status(actor, id).await
}

/// Restarts runs whose worker disappeared, and runs the source asked to pause.
pub(super) async fn resume_interrupted() -> laravel::Result<()> {
    #[derive(db::FromRow)]
    struct Due {
        id: i64,
        actor_id: i64,
        connection_id: i64,
    }
    db::query!(
        "UPDATE sync_redmine_import_runs SET state='failed',error_code='stalled',lease_until=NULL,
           updated_at=clock_timestamp(),finished_at=clock_timestamp()
         WHERE state IN ('queued','running') AND lease_until <= clock_timestamp() AND stalls >= {MAX_STALLS}"
    )
    .update()
    .await?;
    let due = db::query!(
        "SELECT id,actor_id,connection_id FROM sync_redmine_import_runs
         WHERE state IN ('queued','running') AND lease_until <= clock_timestamp() ORDER BY id LIMIT 25"
    )
    .select_as::<Due>()
    .await?;
    for run in due {
        let id = run.id;
        let renewed = db::query!(
            "UPDATE sync_redmine_import_runs SET state='queued',attempt=attempt+1,stalls=stalls+1,
               lease_until=clock_timestamp()+interval '30 minutes'
             WHERE id={id} AND state IN ('queued','running') AND lease_until <= clock_timestamp()"
        )
        .update()
        .await?;
        if renewed == 1
            && let Err(error) = dispatch(id).await
        {
            tracing::warn!(run_id = id, actor_id = run.actor_id, connection_id = run.connection_id, %error,
                "Redmine import run was not restarted");
        }
    }
    Ok(())
}

pub(super) async fn starter(actor: Actor) -> laravel::Result<User> {
    User::find_or_fail(actor.user as u64).await
}
