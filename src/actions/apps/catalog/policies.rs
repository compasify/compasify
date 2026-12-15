use super::*;

#[derive(Deserialize, Serialize)]
pub(super) struct Rule {
    pub id: i64,
    pub revision: i64,
    pub mode: String,
    pub release: i64,
    pub grants: Grants,
    pub auto_enable: bool,
    pub defaults: Value,
    pub actor: i64,
    pub executor: i64,
    pub done: bool,
    after_org: i64,
    failed_org: Option<i64>,
    generation: i64,
}

impl Rule {
    pub(super) fn active(&self) -> bool {
        matches!(self.mode.as_str(), "default" | "required")
    }
}

pub(super) async fn bootstrap_lock() -> laravel::Result<()> {
    db::query!("SELECT pg_advisory_xact_lock(131314,0)").statement().await?;
    Ok(())
}

pub(super) async fn rule(app: &str) -> laravel::Result<Option<Rule>> {
    let row = db::query!("SELECT row_to_json(p)::text FROM app_policies p WHERE app={app} AND mode<>'retired'")
        .scalar::<String>()
        .await?;
    row.map(|s| parse(&s)).transpose()
}

pub(super) fn safe_auto(v: &Version) -> bool {
    use Capability::*;
    v.manifest
        .capabilities
        .iter()
        .all(|g| matches!(g, DatabaseRead | DatabaseWrite | KvRead | KvWrite))
}

pub(super) async fn save(
    p: &Product,
    actor: i64,
    mode: &str,
    auto: bool,
    defaults: Value,
    grants: Grants,
) -> laravel::Result<(i64, i64)> {
    let app = p.app.as_str();
    let previous = rule(app).await?;
    abort_unless(previous.as_ref().is_none_or(Rule::active), 409)?;
    let release = if matches!(mode, "detach" | "uninstall") {
        previous.or_abort(409)?.release
    } else {
        abort_unless(p.distributing && p.target_org.is_none(), 409)?;
        let v = version(app, p.offered.or_abort(409)?).await?;
        abort_unless(v.installable() && configuration::safe_defaults(&v, &defaults), 409)?;
        if app == "test-cases" && v.origin == "package" {
            super::super::wasm::approved_schema(v.id).await?.or_abort(409)?;
        }
        abort_unless(if auto { grants == v.grants() } else { grants.is_empty() }, 422)?;
        v.id
    };
    let rev = record(app, actor, mode).await?;
    let config = defaults.to_string();
    let rights = json!(grants).to_string();
    let id = db::query!(
        "INSERT INTO app_policies(app,release,mode,auto_enable,defaults,grants,actor,executor,revision,generation)
        VALUES({app},{release},{mode},{auto},{config}::text::jsonb,{rights}::text::jsonb,{actor},{actor},{rev},{rev})
        ON CONFLICT(app) DO UPDATE SET release=excluded.release,mode=excluded.mode,auto_enable=excluded.auto_enable,
        defaults=excluded.defaults,grants=excluded.grants,actor=excluded.actor,executor=excluded.executor,revision=excluded.revision,
        generation=excluded.generation,after_org=0,done=false,failed_org=NULL RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    Ok((id, rev))
}

/// Called only inside create_organization_with_defaults' transaction.
/// Serialize publication with the new-org snapshot so the batch cursor
/// cannot pass an uncommitted organization that did not see the policy.
pub async fn apply_new_organization(org_id: u64) -> laravel::Result<()> {
    let org = org_id as i64;
    bootstrap_lock().await?;
    let apps = db::query!("SELECT app FROM app_policies WHERE mode IN ('default','required') ORDER BY app")
        .select_as::<Name>()
        .await?;
    for name in apps {
        let app = name.app.as_str();
        lock(app).await?;
        if let Some(rule) = rule(app).await?
            && rule.active()
        {
            Box::pin(apply(Target { org, scope: 0, app }, &rule, None)).await?;
        }
    }
    Ok(())
}

pub(super) async fn apply(t: Target<'_>, r: &Rule, resolver: Option<i64>) -> laravel::Result<()> {
    let Target { org, app, .. } = t;
    let id = r.id;
    let rev = r.revision;
    let actor = resolver.unwrap_or(r.executor);
    let row = t.binding().await?;
    let blocked = t.state().await?.blocked;
    let result = if !r.active() {
        if let Some(mut b) = row.filter(|b| b.policy == Some(id)) {
            if r.mode == "uninstall" {
                lifecycle::remove(t, &b, actor, false).await?;
            } else {
                b.policy = None;
                b.policy_revision = None;
                b.required = false;
                // A stale native approval must not trap an enabled required
                // binding. Detach disabled; keep its region for recovery.
                if app == "test-cases"
                    && b.enabled
                    && (!version(app, b.release).await?.installable()
                        || !super::super::host::enabled_for(b.release).await?)
                {
                    b.enabled = false;
                }
                lifecycle::persist(t, &b, actor, "detach").await?;
            }
            "applied"
        } else {
            "skipped"
        }
    } else if (blocked && resolver.is_none())
        || (app == "test-cases"
            && version(app, r.release).await?.origin == "package"
            && super::super::wasm::approved_schema(r.release).await?.is_none())
    {
        "blocked"
    } else if let Some(mut b) = row {
        if b.policy != Some(id) && resolver.is_none() {
            "independent"
        } else {
            abort_unless(resolver.is_none() || b.policy.is_none(), 409)?;
            if b.policy_revision != Some(rev) {
                if b.release != r.release {
                    let v = version(app, r.release).await?;
                    deployments::switch(t, &mut b, &v).await?;
                }
                b.policy = Some(id);
                b.policy_revision = Some(rev);
                b.required = r.mode == "required";
                lifecycle::persist(t, &b, actor, if resolver.is_some() { "adopt" } else { "apply" }).await?;
            }
            "applied"
        }
    } else {
        abort_unless(resolver.is_none() || blocked, 409)?;
        let v = version(app, r.release).await?;
        if !product(app).await?.available(org) || !v.installable() {
            "skipped"
        } else {
            lifecycle::create(t, &v, Some(r), actor, None).await?;
            "applied"
        }
    };
    db::query!(
        "INSERT INTO app_rollout(policy,revision,org,outcome) VALUES({id},{rev},{org},{result})
        ON CONFLICT(policy,revision,org) DO UPDATE SET outcome=excluded.outcome"
    )
    .statement()
    .await?;
    Ok(())
}

/// One durable cursor advancement per committed tenant. A stale queued
/// revision simply stops. Each job processes at most 32 organizations.
pub async fn run_batch(id: i64, rev: i64) -> laravel::Result<bool> {
    for _ in 0..32 {
        let mut failed = None;
        let step = db::transaction(async |_| {
            let Some(app) = db::query!("SELECT app FROM app_policies WHERE id={id} AND revision={rev} AND NOT done")
                .scalar::<String>()
                .await?
            else {
                return Ok(false);
            };
            lock(&app).await?;
            let Some(r) = rule(&app).await?.filter(|r| r.revision == rev && !r.done) else {
                return Ok(false);
            };
            let after = r.after_org;
            let Some(org) = db::query!("SELECT id FROM organizations WHERE id>{after} ORDER BY id LIMIT 1 FOR SHARE")
                .scalar::<i64>()
                .await?
            else {
                db::query!(
                    "UPDATE app_policies SET done=true,failed_org=NULL,
                    mode=CASE WHEN mode IN ('detach','uninstall') THEN 'retired' ELSE mode END
                    WHERE id={id} AND revision={rev}"
                )
                .statement()
                .await?;
                return Ok(false);
            };
            failed = Some((org, after));
            let user = User::find_or_fail(r.executor as u64).await?;
            authorize_system(&user, Source::Worker, SystemAction::InstallSystem).await?;
            Box::pin(apply(
                Target {
                    org,
                    app: &app,
                    scope: 0,
                },
                &r,
                None,
            ))
            .await?;
            db::query!("UPDATE app_policies SET after_org={org},failed_org=NULL WHERE id={id} AND revision={rev}")
                .statement()
                .await?;
            Ok(true)
        })
        .await;
        match step {
            Ok(true) => continue,
            Ok(false) => return Ok(false),
            Err(err) => {
                if let Some((org, after)) = failed {
                    db::query!(
                        "UPDATE app_policies SET failed_org={org} WHERE id={id} AND revision={rev}
                        AND after_org={after} AND NOT done"
                    )
                    .statement()
                    .await?;
                }
                return Err(err);
            }
        }
    }
    Ok(true)
}
