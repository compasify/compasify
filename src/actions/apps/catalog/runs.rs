//! Host-only reservation and commit fence; no guest code runs in this module.
//! Persist hashes, not operation names, arguments, intermediate data or errors.
use super::*;
use integration_sdk::app_grants::{Installation, Invocation, Permit, Policy, ProjectOverride};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy)]
pub struct Reservation {
    pub bytes: i64,
    pub milliseconds: i64,
}

fn installation(t: Target<'_>, b: &Binding, v: &Version) -> Installation {
    Installation {
        scope: t.sdk(),
        id: b.installation as u64,
        generation: b.generation as u64,
        data_region_id: b.region as u64,
        app_id: t.app.into(),
        publisher_id: v.publisher.clone(),
        release_digest: v.digest.clone(),
        policy_id: b.policy.map(|id| id as u64),
        enabled: b.enabled,
        approved: b.grants.clone(),
    }
}

struct Authorized {
    permit: Permit,
    release: i64,
    fingerprint: String,
}

async fn authorized(caller: &Caller<'_>, q: &Invocation, support: &HostSupport) -> laravel::Result<Authorized> {
    let t = Target::new(q.scope, &q.app_id)?;
    lock(t.app).await?;
    let org = t.root().binding().await?;
    let project = if t.scope != 0 { t.binding().await? } else { None };
    let access = org.as_ref().map_or(SystemPolicy::Normal, Binding::access);
    let selected = if matches!(access, SystemPolicy::Required { .. }) {
        org.as_ref()
    } else {
        project.as_ref().or(org.as_ref())
    }
    .or_abort(403)?;
    let version = version(t.app, selected.release).await?;
    abort_unless(selected.enabled && selected.complete(&version), 403)?;
    let inherited = org.as_ref().is_some_and(|b| b.installation == selected.installation);
    configuration::verify(if inherited { t.root() } else { t }, selected).await?;
    let state = t.state().await?;
    let parent = t.root().state().await?;
    let release = version.release()?;
    let grants = version.grants();
    let org_row = org.as_ref().map(|b| installation(t.root(), b, &version));
    let project_row = project.as_ref().map(|b| installation(t, b, &version));
    let policy = Policy {
        release: &release,
        support,
        scope: q.scope,
        system: access,
        // An org tombstone suppresses automatic policy *provisioning*, not
        // an independent project registration.
        org_blocked: false,
        system_grants: &grants,
        org_grants: &selected.grants,
        organization: org_row.as_ref(),
        project: if t.scope != 0 && state.blocked {
            ProjectOverride::Blocked
        } else {
            project_row
                .as_ref()
                .map_or(ProjectOverride::Inherit, ProjectOverride::Installed)
        },
    };
    let permit = authorize_call(caller, &policy, q).await?;
    let parent_fence = if inherited { parent.revision } else { 0 };
    let fingerprint = hex::encode(Sha256::digest(format!("{q:?}:{}:{parent_fence}", state.revision)));
    Ok(Authorized {
        permit,
        release: version.id,
        fingerprint,
    })
}

#[cfg(feature = "wasm-apps")]
pub(in crate::actions::apps) async fn refresh(
    caller: &Caller<'_>,
    q: &Invocation,
    support: &HostSupport,
) -> laravel::Result<Permit> {
    Ok(Box::pin(authorized(caller, q, support)).await?.permit)
}

/// Atomic across workers. Quotas are shared by all project registrations
/// of an app in the organization. Retired/retained regions still cost space.
pub async fn reserve(
    caller: &Caller<'_>,
    q: &Invocation,
    support: &HostSupport,
    limits: Reservation,
) -> laravel::Result<i64> {
    db::transaction(async |_|{
        let a=Box::pin(authorized(caller,q,support)).await?;
        let Target{org,scope,app}=Target::new(q.scope,&q.app_id)?;
        let Reservation{bytes,milliseconds}=limits;
        let now=laravel::now().timestamp().as_millisecond();
        let deadline=i64::try_from(q.deadline_ms).ok().or_abort(422)?;
        abort_unless((0..=16_777_216).contains(&bytes)&&(1..=30000).contains(&milliseconds)
            && deadline>now && deadline-now<=milliseconds,422)?;
        db::query!("UPDATE app_runs SET status='expired' WHERE org={org} AND app={app}
            AND status IN ('queued','running') AND deadline<=clock_timestamp()").statement().await?;
        let room=db::query!("SELECT count(*) FILTER(WHERE started_at>=clock_timestamp()-interval '1 minute') < 120
            AND count(*) FILTER(WHERE status IN ('queued','running'))<4
            AND COALESCE(sum(reserved_ms) FILTER(WHERE started_at>=clock_timestamp()-interval '1 minute'),0)+{milliseconds}::bigint<=120000
            AND COALESCE(sum(reserved_bytes) FILTER(WHERE status IN ('queued','running')),0)+{bytes}::bigint
                +(SELECT COALESCE(sum(bytes_used),0) FROM app_regions WHERE org={org} AND app={app} AND state<>'purged')<=268435456
            FROM app_runs WHERE org={org} AND app={app} AND (started_at>=clock_timestamp()-interval '1 minute' OR status IN ('queued','running'))")
            .scalar::<bool>().await?;
        abort_unless(room==Some(true),429)?;
        let id=q.installation_id as i64;
        let generation=q.generation as i64;
        let release=a.release;
        let region=a.permit.data_region_id() as i64;
        let actor=q.actor_id as i64;
        let owner_scope=a.permit.installation_scope().project_id.unwrap_or(0) as i64;
        let hash=a.fingerprint;
        let op=hex::encode(Sha256::digest(q.operation_id.as_bytes()));
        db::query!("INSERT INTO app_runs(org,scope,owner_scope,app,region,installation,release,generation,actor,
            request_hash,operation_hash,status,reserved_bytes,reserved_ms,deadline)
            VALUES({org},{scope},{owner_scope},{app},{region},{id},{release},{generation},{actor},
            {hash},{op},'queued',{bytes},{milliseconds},to_timestamp({deadline}::bigint/1000.0))
            ON CONFLICT DO NOTHING RETURNING id").scalar::<i64>().await?.or_abort(409)
    }).await
}

pub async fn begin(caller: &Caller<'_>, q: &Invocation, support: &HostSupport, run: i64) -> laravel::Result<Permit> {
    db::transaction(async |_| {
        let a = Box::pin(authorized(caller, q, support)).await?;
        let hash = a.fingerprint;
        db::query!(
            "UPDATE app_runs SET status='running' WHERE id={run} AND request_hash={hash}
            AND status='queued' AND deadline>clock_timestamp() RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        Ok(a.permit)
    })
    .await
}

/// Invoke from the host effect transaction. A stale, late, repeated or
/// oversized result must roll that transaction back. Never log guest errors.
pub async fn finish(
    caller: &Caller<'_>,
    q: &Invocation,
    support: &HostSupport,
    run: i64,
    ok: bool,
    bytes: i64,
    rows: i64,
) -> laravel::Result<()> {
    db::transaction(async |_|{
        let a=Box::pin(authorized(caller,q,support)).await?;
        let hash=a.fingerprint;
        abort_unless(bytes>=0 && rows>=0 && (ok || (bytes==0 && rows==0)),422)?;
        let status=if ok{"ok"}else{"error"};
        let region=db::query!("UPDATE app_runs SET status={status},consumed_bytes={bytes},
            elapsed_ms=GREATEST(0,EXTRACT(epoch FROM clock_timestamp()-started_at)*1000)::bigint
            WHERE id={run} AND request_hash={hash} AND status='running' AND deadline>clock_timestamp()
            AND reserved_bytes>={bytes} RETURNING region").scalar::<i64>().await?.or_abort(409)?;
        if rows!=0||bytes!=0{
            db::query!("UPDATE app_regions SET records=records+{rows},bytes_used=bytes_used+{bytes},revision=nextval('app_revision')
                WHERE id={region} AND state='attached' RETURNING id").scalar::<i64>().await?.or_abort(409)?;
        }
        Ok(())
    }).await
}
