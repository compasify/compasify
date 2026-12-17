//! The application task owns the connection. Only typed messages travel from
//! either adapter. Dropping a request, failing even one call, an open handle or a
//! failed final fence aborts the entire effect transaction.
use super::super::{Caller, host};
use super::*;
use crate::host::IssueAccessRef;
use compasify_app_sdk::native::{Answer, Call, Command, Input, Request};
use integration_sdk::app_database::DatabaseError;
use integration_sdk::{
    app_grants::{Invocation, Permit, Resource, Scope, Source},
    app_manifest::{HostSupport, Runtime},
};
use std::time::Duration;
use tokio::{sync::mpsc, time::timeout};

const MAX_WRITE_BYTES: i64 = 1024 * 1024;
const BUDGET_MS: i64 = 5000;

#[derive(db::FromRow)]
struct Selection {
    installation: i64,
    generation: i64,
    release: i64,
    region: i64,
    org: i64,
    digest: String,
    version: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rpc {
    issue_id: i64,
    installation: i64,
    generation: i64,
    nonce: String,
    operation_key: String,
    command: Value,
}

fn clock() -> i64 {
    laravel::now().timestamp().as_millisecond()
}

fn support() -> HostSupport {
    use Capability::*;
    HostSupport {
        runtimes: [Runtime::Native, Runtime::Wasm].into(),
        capabilities: [IssueRead, IssueWrite, DatabaseRead, DatabaseWrite].into(),
        issue_panel: true,
    }
}

impl Selection {
    fn invocation(&self, user: &User, issue: &IssueAccessRef, writing: bool) -> Invocation {
        use Capability::*;
        let mut required = integration_sdk::app_grants::Grants::from([IssueRead, DatabaseRead]);
        if writing {
            required.extend([IssueWrite, DatabaseWrite]);
        }
        Invocation {
            actor_id: user.id,
            token_id: None,
            scope: Scope {
                organization_id: issue.organization_id,
                project_id: Some(issue.project_id),
            },
            resource: Resource::Issue {
                project_id: issue.project_id,
                issue_id: issue.id,
            },
            source: Source::Session,
            app_id: APP.into(),
            installation_id: self.installation as u64,
            generation: self.generation as u64,
            digest: self.digest.clone(),
            operation_id: hex::encode(rand::random::<[u8; 32]>()),
            deadline_ms: (clock() + BUDGET_MS) as u64,
            required,
        }
    }
}

async fn select(user: &User, id: i64) -> laravel::Result<(IssueAccessRef, Option<Selection>)> {
    abort_unless(
        any_enabled() && (1..=9_007_199_254_740_991).contains(&id) && (1..=9_007_199_254_740_991).contains(&user.id),
        404,
    )?;
    db::query!("SET LOCAL statement_timeout='1500ms'").statement().await?;
    db::query!("SET LOCAL lock_timeout='500ms'").statement().await?;
    catalog::lock(APP).await?;
    let actor = super::super::current_actor(user.id).await?;
    let issue = crate::host::current()
        .resolve_issue_access(&actor, id as u64)
        .await?
        .or_abort(404)?;
    let org = issue.organization_id as i64;
    let project = issue.project_id as i64;
    abort_unless(
        actor.active_organization_id == Some(issue.organization_id) && issue.can_view,
        404,
    )?;
    // Never filter out a disabled override before resolving inheritance.
    let selected = db::query!(
        "SELECT b.installation,b.generation,b.release,b.region,b.org,
        r.digest,d.schema_version AS version FROM app_bindings b
        JOIN app_releases r ON r.id=b.release JOIN app_deployments d ON d.release=r.id
        WHERE b.org={org} AND b.app='test-cases' AND b.scope IN (0,{project})
        ORDER BY b.required DESC,b.scope DESC LIMIT 1"
    )
    .select_as::<Selection>()
    .await?
    .into_iter()
    .next();
    Ok((issue, selected))
}

pub async fn open(user: &User, id: i64, origin: &str) -> laravel::Result<Value> {
    if !any_enabled() {
        return Ok(Value::Null);
    }
    db::transaction(async |_|{
        let (issue,selected)=select(user,id).await?;
        let Some(s)=selected else{return Ok(Value::Null);};
        if !host::enabled_for(s.release).await.unwrap_or(false) {return Ok(Value::Null);}
        let q=s.invocation(user,&issue,false);
        let caller=Caller{user,source:Source::Session,token_id:None};
        if Box::pin(catalog::refresh(&caller,&q,&support())).await.is_err(){
            return Ok(Value::Null);
        }
        ready(s.release).await?;
        let nonce=hex::encode(rand::random::<[u8;32]>());
        let hash=cpk::digest(nonce.as_bytes());
        let actor=user.id as i64;
        let scope=issue.project_id as i64;
        let Selection{org,installation,generation,digest,..}=s;
        db::query!("DELETE FROM app_wasm_frames WHERE nonce_hash IN
            (SELECT nonce_hash FROM app_wasm_frames WHERE expires_at<=clock_timestamp() LIMIT 128)").statement().await?;
        let expires_at=db::query!("INSERT INTO app_wasm_frames(nonce_hash,installation,generation,org,scope,actor,issue,digest,expires_at)
            VALUES({hash},{installation},{generation},{org},{scope},{actor},{id},{digest},clock_timestamp()+interval '5 minutes')
            RETURNING floor(extract(epoch FROM expires_at))::bigint").scalar::<i64>().await?.or_abort(409)?;
        let can_edit = issue.can_update;
        Ok(json!({"issue_id":id,"actor":actor,"installation":installation,"generation":generation,"digest":digest,
            "nonce":nonce,"expires_at":expires_at,"origin":origin,"can_edit":can_edit}))
    }).await
}

fn command(input: &Value) -> laravel::Result<(Command, bool)> {
    let c = serde_json::from_value::<Command>(input.clone()).map_err(|_| laravel::abort(422))?;
    let writing = match &c {
        Command::List { cursor } => {
            abort_unless(
                cursor
                    .as_ref()
                    .is_none_or(|c| !c.is_empty() && c.len() <= 2048 && !c.contains('\0')),
                422,
            )?;
            false
        }
        Command::Create { title } => {
            abort_unless(
                !title.trim().is_empty() && title.trim() == title && title.len() <= 200 && !title.contains('\0'),
                422,
            )?;
            true
        }
        Command::Run { id, result, note } => {
            abort_unless(
                (1..=9_007_199_254_740_991).contains(id)
                    && matches!(result.as_str(), "passed" | "failed" | "blocked")
                    && note.len() <= 1000
                    && !note.contains('\0'),
                422,
            )?;
            true
        }
    };
    Ok((c, writing))
}

struct Bridge<'a> {
    release: i64,
    ctx: database::Context,
    caller: Caller<'a>,
    q: Invocation,
    permit: Permit,
    nonce_hash: String,
    operation: String,
    handle: Option<u64>,
    committed: bool,
    changed: bool,
}

impl Bridge<'_> {
    async fn check(&self) -> laravel::Result<()> {
        let database::Context {
            org,
            scope,
            actor,
            issue,
            installation,
            generation,
            ..
        } = self.ctx;
        let hash = &self.nonce_hash;
        let digest = &self.q.digest;
        abort_unless(
            host::enabled_for(self.release).await? && (clock() as u64) < self.q.deadline_ms,
            409,
        )?;
        db::query!(
            "SELECT 1::bigint FROM app_wasm_frames f JOIN users u ON u.id=f.actor
                WHERE f.nonce_hash={hash} AND f.actor={actor} AND f.org={org} AND f.scope={scope}
                AND f.issue={issue} AND f.installation={installation} AND f.generation={generation}
                AND f.digest={digest} AND f.expires_at>clock_timestamp() AND u.active_organization_id=f.org
                AND u.suspended_at IS NULL FOR SHARE OF f,u"
        )
        .scalar::<i64>()
        .await?
        .or_abort(403)?;
        let current = Box::pin(catalog::refresh(&self.caller, &self.q, &support())).await?;
        abort_unless(self.permit == current, 403)
    }

    fn write(&mut self, tx: Option<u64>, key: &str) -> laravel::Result<()> {
        abort_unless(
            self.ctx.can_write
                && tx == self.handle
                && !self.committed
                && (tx.is_some() || !self.changed)
                && !key.is_empty()
                && key.len() <= 128
                && (key == self.operation
                    || tx.is_some()
                        && key
                            .strip_prefix(&self.operation)
                            .is_some_and(|tail| tail.starts_with(':'))),
            403,
        )?;
        self.changed = true;
        Ok(())
    }

    async fn dispatch(&mut self, call: Call) -> Result<Answer, DatabaseError> {
        use DatabaseError::{Forbidden, TransactionAborted};
        Box::pin(self.check()).await.map_err(|_| Forbidden)?;
        match call {
            Call::Begin(key) if self.handle.is_none() && !self.changed && !self.committed && key == self.operation => {
                let token = rand::random::<u64>().max(1);
                self.handle = Some(token);
                Ok(Answer::Handle(token))
            }
            Call::Commit(tx) if self.handle == Some(tx) => {
                // An intent only. The outer transaction commits only after
                // the Component has returned normally and cleared all gates.
                self.handle = None;
                self.committed = true;
                Ok(Answer::Done)
            }
            Call::Rollback(tx) if self.handle == Some(tx) => Ok(Answer::Done),
            Call::Query(tx, q) if tx == self.handle => Box::pin(self.ctx.query(q)).await.map(Answer::Page),
            Call::Mutate(tx, m) => {
                self.write(tx, &m.operation_key).map_err(|_| Forbidden)?;
                Box::pin(self.ctx.mutate(m)).await.map(Answer::Write)
            }
            Call::Bulk(tx, b) => {
                self.write(tx, &b.operation_key).map_err(|_| Forbidden)?;
                Box::pin(self.ctx.bulk(b)).await.map(Answer::Batch)
            }
            _ => Err(TransactionAborted),
        }
    }

    async fn execute(&mut self, artifact: host::Artifact, input: Input) -> laravel::Result<Value> {
        db::query!("SET LOCAL statement_timeout='350ms'").statement().await?;
        db::query!("SET LOCAL lock_timeout='250ms'").statement().await?;
        let (sender, mut rx) = mpsc::channel::<Request>(1);
        let guest = host::invoke(artifact, input, sender);
        tokio::pin!(guest);
        let mut calls = 0usize;
        let mut poisoned = false;
        let result = loop {
            tokio::select! {
                result=&mut guest=>break result,
                request=rx.recv()=>{
                    let Some(request)=request else{break guest.await;};
                    calls+=1;
                    let rollback=matches!(request.call,Call::Rollback(_));
                    let answer=if calls>24 {
                        Err(DatabaseError::LimitExceeded)
                    }else if poisoned && !rollback {
                        Err(DatabaseError::TransactionAborted)
                    }else{
                        timeout(Duration::from_millis(450),Box::pin(self.dispatch(request.call)))
                            .await.unwrap_or(Err(DatabaseError::Timeout))
                    };
                    poisoned|=rollback||answer.is_err();
                    request.reply.send(answer).map_err(|_|laravel::abort(409))?;
                }
            }
        }
        .map_err(|_| laravel::abort(409))?;
        abort_unless(
            !poisoned
                && self.handle.is_none()
                && calls > 0
                && self.ctx.can_write == self.changed
                && result.cases.len() <= 20
                && result.next.as_ref().is_none_or(|s| s.len() <= 2048),
            409,
        )?;
        let mut ids = std::collections::BTreeSet::new();
        abort_unless(
            result.cases.iter().all(|case| {
                (1..=9_007_199_254_740_991).contains(&case.id)
                    && ids.insert(case.id)
                    && !case.title.is_empty()
                    && case.title.len() <= 200
                    && case.title == case.title.trim()
                    && !case.title.contains('\0')
                    && matches!(case.status.as_str(), "untested" | "passed" | "failed" | "blocked")
            }) && result.next.as_ref().is_none_or(|s| !s.is_empty() && !s.contains('\0')),
            409,
        )?;
        let value = json!(result);
        abort_unless(value.to_string().len() <= 65536, 413)?;
        Ok(value)
    }

    async fn receipt(&self, hash: &str, request: &str) -> laravel::Result<Option<Value>> {
        let database::Context {
            region,
            installation,
            generation,
            actor,
            scope,
            issue,
            ..
        } = self.ctx;
        let row = db::query!(
            "SELECT json_build_object('request',request,'response',result)::text FROM app_wasm_receipts
            WHERE region={region} AND installation={installation} AND generation={generation} AND actor={actor}
            AND scope={scope} AND issue={issue} AND operation={hash}"
        )
        .scalar::<String>()
        .await?;
        if let Some(raw) = row {
            let mut envelope = serde_json::from_str::<Value>(&raw).map_err(|_| laravel::abort(409))?;
            abort_unless(envelope["request"] == request, 409)?;
            return Ok(Some(envelope["response"].take()));
        }
        Ok(None)
    }

    async fn commit(&self, hash: &str, request: &str, value: &Value) -> laravel::Result<()> {
        let database::Context {
            region,
            installation,
            generation,
            actor,
            scope,
            issue,
            ..
        } = self.ctx;
        let body = value.to_string();
        db::query!(
            "INSERT INTO app_wasm_receipts(region,installation,generation,actor,scope,issue,operation,request,result)
            VALUES({region},{installation},{generation},{actor},{scope},{issue},{hash},{request},{body}::text::jsonb)"
        )
        .statement()
        .await?;
        let s = &self.ctx.schema;
        let rows = schema::count(format!(
            "SELECT (SELECT count(*) FROM {s}.test_cases WHERE region_id={region})+
            (SELECT count(*) FROM {s}.test_runs WHERE region_id={region})"
        ))
        .await?;
        // A permitted write must leave the region within the bounded export
        // and access-reconciliation envelope, not just the larger org quota.
        let issues = schema::count(format!(
            "SELECT count(DISTINCT issue_id) FROM {s}.test_cases WHERE region_id={region}"
        ))
        .await?;
        abort_unless(rows <= 5000 && issues <= 1000, 413)?;
        for table in ["test_cases", "test_runs"] {
            let size = schema::count(format!(
                "SELECT COALESCE(sum(octet_length(to_jsonb(t)::text)+2),0)::bigint
                FROM {s}.{table} t WHERE region_id={region}"
            ))
            .await?;
            abort_unless(size <= 7 * 1024 * 1024, 413)?;
        }
        let bytes = schema::count(format!(
            "SELECT
            (SELECT COALESCE(sum(pg_column_size(c)),0) FROM {s}.test_cases c WHERE region_id={region})+
            (SELECT COALESCE(sum(pg_column_size(r)),0) FROM {s}.test_runs r WHERE region_id={region})+
            (SELECT COALESCE(sum(pg_column_size(x)),0) FROM app_wasm_receipts x WHERE region={region})"
        ))
        .await?;
        let capacity = MAX_WRITE_BYTES;
        db::query!(
            "UPDATE app_regions SET records={rows}, bytes_used={bytes},revision=nextval('app_revision')
            WHERE id={region} AND state='attached' AND {bytes}::bigint<=bytes_used+{capacity}::bigint RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        Ok(())
    }
}

// Reserve independently, before running guest code. A failed effect or
// a disconnected client cannot erase the org's rate/budget accounting.
async fn reserve(user: &User, rpc: &Rpc, writing: bool) -> laravel::Result<(i64, Invocation)> {
    let (issue, selected) = select(user, rpc.issue_id).await?;
    let s = selected.or_abort(404)?;
    abort_unless(
        s.installation == rpc.installation && s.generation == rpc.generation,
        403,
    )?;
    ready(s.release).await?;
    abort_unless(host::enabled_for(s.release).await?, 409)?;
    let q = s.invocation(user, &issue, writing);
    let caller = Caller {
        user,
        source: Source::Session,
        token_id: None,
    };
    let actor = user.id as i64;
    let issue_id = rpc.issue_id;
    let scope = issue.project_id as i64;
    let hash = cpk::digest(rpc.nonce.as_bytes());
    let Selection {
        installation,
        generation,
        org,
        digest,
        ..
    } = s;
    db::query!(
        "SELECT 1::bigint FROM app_wasm_frames WHERE actor={actor} AND issue={issue_id}
        AND nonce_hash={hash} AND scope={scope} AND org={org} AND generation={generation}
        AND installation={installation} AND digest={digest} AND expires_at>clock_timestamp() FOR SHARE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    let limits = catalog::Reservation {
        bytes: if writing { MAX_WRITE_BYTES } else { 0 },
        milliseconds: BUDGET_MS,
    };
    let run = Box::pin(catalog::reserve(&caller, &q, &support(), limits)).await?;
    Ok((run, q))
}

async fn perform(
    user: &User,
    rpc: Rpc,
    command: Command,
    writing: bool,
    run: i64,
    q: Invocation,
) -> laravel::Result<Value> {
    let (issue, selected) = select(user, rpc.issue_id).await?;
    let s = selected.or_abort(404)?;
    abort_unless(
        s.installation == rpc.installation && s.generation == rpc.generation && s.digest == q.digest,
        403,
    )?;
    ready(s.release).await?;
    let caller = Caller {
        user,
        source: Source::Session,
        token_id: None,
    };
    let permit = Box::pin(catalog::begin(&caller, &q, &support(), run)).await?;
    abort_unless(permit.data_region_id() == s.region as u64, 403)?;
    let actor = user.id as i64;
    let issue_id = rpc.issue_id;
    let secret = std::env::var("APP_KEY").ok().filter(|s| s.len() >= 32).or_abort(503)?;
    let ctx = database::Context {
        schema: schema::physical().await?,
        version: s.version as u32,
        org: s.org,
        region: s.region,
        scope: issue.project_id as i64,
        actor,
        issue: issue_id,
        installation: s.installation,
        generation: s.generation,
        can_write: writing,
        cursor_key: cpk::digest(format!("cpk-cursor-v1:{secret}").as_bytes()),
    };
    let hash = cpk::digest(rpc.operation_key.as_bytes());
    let request = cpk::digest(json!([s.digest, rpc.command]).to_string().as_bytes());
    let mut host = Bridge {
        release: s.release,
        ctx,
        caller,
        q,
        permit,
        nonce_hash: cpk::digest(rpc.nonce.as_bytes()),
        operation: rpc.operation_key.clone(),
        handle: None,
        committed: false,
        changed: false,
    };
    Box::pin(host.check()).await?;
    let stored = Box::pin(host.receipt(&hash, &request)).await?;
    let response = if let Some(value) = stored {
        value
    } else {
        let artifact = if let Some((reg, version)) = host::native(s.release).await? {
            abort_unless(reg.digest == s.digest && version == s.version, 409)?;
            host::Artifact::Native(reg.invoke)
        } else {
            #[cfg(feature = "wasm-apps")]
            {
                abort_unless(enabled(), 409)?;
                let pkg = Box::pin(packages::material(&s.digest)).await?;
                abort_unless(profile(&pkg) == Some(s.version), 409)?;
                host::Artifact::Wasm(pkg.component)
            }
            #[cfg(not(feature = "wasm-apps"))]
            return Err(laravel::abort(409));
        };
        let input = Input {
            issue_id,
            actor_id: actor,
            operation_key: rpc.operation_key,
            command,
        };
        let value = Box::pin(host.execute(artifact, input)).await?;
        if writing {
            Box::pin(host.commit(&hash, &request, &value)).await?;
        }
        value
    };
    Box::pin(host.check()).await?;
    Box::pin(catalog::finish(&host.caller, &host.q, &support(), run, true, 0, 0)).await?;
    let consumed = response.to_string().len() as i64;
    db::query!("UPDATE app_runs SET consumed_bytes={consumed} WHERE id={run} AND status='ok'")
        .statement()
        .await?;
    Ok(response)
}

pub async fn invoke(user: &User, input: Value) -> laravel::Result<Value> {
    abort_unless(any_enabled(), 404)?;
    let rpc: Rpc = serde_json::from_value(input).map_err(|_| laravel::abort(422))?;
    abort_unless(
        valid_digest(&rpc.nonce)
            && rpc.operation_key.len() == 36
            && rpc.operation_key.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'),
        422,
    )?;
    let (command, writing) = command(&rpc.command)?;
    let (run, q) = db::transaction(async |_| Box::pin(reserve(user, &rpc, writing)).await).await?;
    let result = db::transaction(async |_| {
        timeout(
            Duration::from_millis(BUDGET_MS as u64),
            Box::pin(perform(user, rpc, command, writing, run, q)),
        )
        .await
        .map_err(|_| laravel::abort(504))?
    })
    .await;
    if result.is_err() {
        // No live authority is needed to close a reservation that this exact
        // request minted. Never resurrect a cancellation or persist guest data.
        db::query!(
            "UPDATE app_runs SET status=CASE WHEN deadline<=clock_timestamp() THEN 'expired' ELSE 'error' END,
            elapsed_ms=GREATEST(0,EXTRACT(epoch FROM clock_timestamp()-started_at)*1000)::bigint
            WHERE id={run} AND app='test-cases' AND status IN ('queued','running')"
        )
        .statement()
        .await?;
    }
    result
}
