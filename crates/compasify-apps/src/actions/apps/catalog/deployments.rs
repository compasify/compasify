use super::*;
use integration_sdk::app_manifest::Runtime;

/// Host-only boundary. Channel evidence and runtime support come from the
/// verified build/package adapter, never from a management request body.
pub async fn admit(user: &User, release: &Release, support: &HostSupport) -> laravel::Result<i64> {
    db::transaction(async |_| {
        let app = &release.manifest.id;
        let actor = user.id as i64;
        lock(app).await?;
        authorize_system(user, Source::Cli, SystemAction::Approve).await?;
        // No host-built registration bypasses the signed HTTP review gate.
        abort_unless(
            release.manifest.outbound.is_empty() && app != super::super::egress::APP,
            422,
        )?;
        namespace::validate_release(release, support, None).map_err(|_| laravel::abort(422))?;
        namespace::check_new_name(app, &namespace::legacy_names().await?).map_err(|_| laravel::abort(409))?;
        let publisher = &release.publisher_id;
        let ver = &release.manifest.version;
        let digest = &release.digest;
        // Host-built attestations must never bypass a private draft, reuse a
        // package digest, or claim another publisher's reserved name.
        db::query!(
            "SELECT 1::bigint WHERE NOT EXISTS(SELECT 1 FROM app_packages
            WHERE digest={digest} OR (app={app} AND (publisher<>{publisher} OR version={ver})))"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        db::query!("INSERT INTO app_products(app,publisher) VALUES({app},{publisher}) ON CONFLICT DO NOTHING")
            .statement()
            .await?;
        let p = product(app).await?;
        abort_unless(!p.dropping && p.publisher == *publisher, 409)?;
        if let Some(id) = db::query!("SELECT min(id) FROM app_releases WHERE app={app} GROUP BY app")
            .scalar::<i64>()
            .await?
        {
            let prior = version(app, id).await?.release()?;
            release.replaces(&prior).map_err(|_| laravel::abort(409))?;
        }
        let origin = match release.origin {
            Origin::OfficialBinary => "official",
            Origin::SelfBuild => "self",
            Origin::ReviewedPackage => "package",
        };
        let runtime = match release.runtime() {
            Runtime::Native => "native",
            Runtime::Wasm => "wasm",
        };
        let schema = release.manifest.database.as_ref().map_or(0, |db| i64::from(db.version));
        let definition = json!(&release.manifest.database).to_string();
        db::query!(
            "INSERT INTO app_schema_contracts(app,schema_version,definition)
            VALUES({app},{schema},{definition}::text::jsonb) ON CONFLICT DO NOTHING"
        )
        .statement()
        .await?;
        db::query!(
            "SELECT schema_version FROM app_schema_contracts WHERE app={app}
            AND schema_version={schema} AND definition={definition}::text::jsonb"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        let manifest = json!(&release.manifest).to_string();
        let id = db::query!(
            "INSERT INTO app_releases(app,publisher,origin,runtime,version,digest,manifest,approved_by)
            VALUES({app},{publisher},{origin},{runtime},{ver},{digest},{manifest}::text::jsonb,{actor}) RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        db::query!("INSERT INTO app_deployments(release,state) VALUES({id},'approved')")
            .statement()
            .await?;
        record(app, actor, "approve").await?;
        Ok(id)
    })
    .await
}

pub enum Deployment {
    Begin,
    Ready { schema_version: i64, kv_version: i64 },
    Failed,
    Revoke,
}

/// Only the host deployer may attest migration completion. Revocation is
/// terminal for this digest. Restarting a failed deployment is explicit.
pub async fn deployment(user: &User, app: &str, id: i64, expected: i64, change: Deployment) -> laravel::Result<()> {
    db::transaction(async |_|{
        lock(app).await?;
        authorize_system(user,Source::Cli,SystemAction::Deploy).await?;
        let actor=user.id as i64;
        let p=product(app).await?;
        let v=version(app,id).await?;
        abort_unless(!p.dropping && p.revision==expected && v.state!="revoked",409)?;
        let (state,schema,kv)=match change{
            Deployment::Begin if matches!(v.state.as_str(),"approved"|"failed")=>("deploying",None,None),
            Deployment::Ready{schema_version,kv_version} if v.state=="deploying" && schema_version==v.schema() && kv_version>0=>
                ("ready",Some(schema_version),Some(kv_version)),
            Deployment::Failed if v.state=="deploying"=>("failed",None,None),
            Deployment::Revoke=>{
                for row in db::query!("SELECT org,scope FROM app_bindings WHERE release={id} ORDER BY org,scope")
                    .select_as::<Place>().await? {
                    let t=Target{org:row.org,scope:row.scope,app};
                    let mut b=t.binding().await?.or_abort(409)?;
                    b.enabled=false;
                    b.grants.clear();
                    b.approved_by=None;
                    lifecycle::persist(t,&b,actor,"revoke").await?;
                }
                db::query!("UPDATE app_products SET distributing=false WHERE app={app} AND offered={id}").statement().await?;
                ("revoked",v.schema_version,v.kv_version)
            }
            _=>return Err(laravel::abort(409))
        };
        let complete=state=="ready" || (state=="revoked" && v.reconciled);
        db::query!("UPDATE app_deployments SET state={state},schema_version={schema},kv_version={kv},reconciled={complete} WHERE release={id}").statement().await?;
        db::query!("INSERT INTO app_deployment_history(release,state,schema_version,kv_version,actor)
            VALUES({id},{state},{schema},{kv},{actor})").statement().await?;
        record(app,actor,state).await?;
        Ok(())
    }).await
}

#[derive(db::FromRow)]
struct Place {
    org: i64,
    scope: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SystemCommand {
    pub app: String,
    pub revision: i64,
    pub change: Control,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Control {
    ApproveNative {
        digest: String,
    },
    Distribute {
        release: i64,
        target_org: Option<i64>,
    },
    Withdraw {},
    HttpPolicy {
        installation: i64,
        generation: i64,
        origin: String,
        private_ranges: Vec<String>,
        custom_ca_pem: Option<String>,
    },
    Switch {
        installation: i64,
        generation: i64,
        release: i64,
    },
    Policy {
        required: bool,
        auto_enable: bool,
        defaults: Value,
        grants: Grants,
    },
    RemovePolicy {
        uninstall: bool,
    },
    Resume {},
    Resolve {
        org: i64,
        org_revision: i64,
    },
    DropSchema {
        confirm_app: String,
    },
    CancelDrop {},
}

/// The queue is notified only after the transaction commits. A dispatch
/// failure leaves an explicit resumable cursor in the System Admin view.
pub async fn system(user: &User, input: SystemCommand) -> laravel::Result<()> {
    let pending = db::transaction(async |_| Box::pin(control(user, input)).await).await?;
    if let Some((policy_id, revision)) = pending {
        db::after_commit(async move || {
            crate::jobs::apply_apps::ApplyApps { policy_id, revision }
                .dispatch()
                .await?;
            Ok(())
        })
        .await?;
    }
    Ok(())
}

async fn control(user: &User, input: SystemCommand) -> laravel::Result<Option<(i64, i64)>> {
    use Control::*;
    let actor = user.id as i64;
    let app = input.app.as_str();
    policies::bootstrap_lock().await?;
    lock(app).await?;
    let action = match &input.change {
        ApproveNative { .. } => SystemAction::Approve,
        Switch { .. } => SystemAction::Upgrade,
        DropSchema { .. } | CancelDrop {} => SystemAction::DropSchema,
        _ => SystemAction::InstallSystem,
    };
    authorize_system(user, Source::Session, action).await?;
    let p = product(app).await?;
    abort_unless(
        p.revision == input.revision && p.dropping == matches!(input.change, CancelDrop {}),
        409,
    )?;
    match input.change {
        ApproveNative { digest } => {
            super::super::host::approve(app, &digest, actor).await?;
            record(app, actor, "native_approved").await?;
        }
        Distribute { release, target_org } => {
            abort_unless(version(app, release).await?.ready(), 409)?;
            if app == super::super::egress::APP {
                super::super::egress::ready(release).await?;
            }
            if app == "test-cases" {
                super::super::wasm::ready(release).await?;
            }
            if namespace::SYNC_IDS.contains(&app) {
                db::query!("SELECT release FROM sync_app_products WHERE app={app} AND release={release}")
                    .scalar::<i64>()
                    .await?
                    .or_abort(409)?;
            }
            if let Some(org) = target_org {
                abort_unless(org > 0 && policies::rule(app).await?.is_none(), 409)?;
                Organization::find_or_fail(org as u64).await?;
            }
            db::query!(
                "UPDATE app_products SET offered={release},target_org={target_org},distributing=true WHERE app={app}"
            )
            .statement()
            .await?;
            record(app, actor, "distribute").await?;
        }
        HttpPolicy {
            installation,
            generation,
            origin,
            private_ranges,
            custom_ca_pem,
        } => {
            abort_unless(app == super::super::egress::APP, 422)?;
            network::set_policy(actor, installation, generation, origin, private_ranges, custom_ca_pem).await?;
            record(app, actor, "http_policy").await?;
        }
        Withdraw {} => {
            abort_unless(p.distributing, 409)?;
            db::query!("UPDATE app_products SET distributing=false WHERE app={app}")
                .statement()
                .await?;
            record(app, actor, "withdraw").await?;
        }
        Switch {
            installation,
            generation,
            release,
        } => {
            let row = db::query!("SELECT org,scope FROM app_bindings WHERE installation={installation} AND app={app}")
                .select_as::<Place>()
                .await?
                .into_iter()
                .next()
                .or_abort(404)?;
            let t = Target {
                org: row.org,
                scope: row.scope,
                app,
            };
            let mut b = t.binding().await?.or_abort(404)?;
            abort_unless(
                b.generation == generation && b.policy.is_none() && b.release != release,
                409,
            )?;
            let v = version(app, release).await?;
            switch(t, &mut b, &v).await?;
            lifecycle::persist(t, &b, actor, "switch").await?;
            record(app, actor, "switch").await?;
        }
        Policy {
            required,
            auto_enable,
            defaults,
            grants,
        } => {
            let mode = if required { "required" } else { "default" };
            return policies::save(&p, actor, mode, auto_enable, defaults, grants)
                .await
                .map(Some);
        }
        RemovePolicy { uninstall } => {
            let mode = if uninstall { "uninstall" } else { "detach" };
            return policies::save(&p, actor, mode, false, json!({}), Grants::new())
                .await
                .map(Some);
        }
        Resume {} => {
            let rule = policies::rule(app).await?.or_abort(409)?;
            abort_unless(!rule.done, 409)?;
            // A different active administrator can recover an interrupted
            // retirement without rewriting the original policy approval.
            db::query!("UPDATE app_policies SET executor={actor} WHERE app={app} AND NOT done")
                .statement()
                .await?;
            record(app, actor, "resume").await?;
            return Ok(Some((rule.id, rule.revision)));
        }
        Resolve { org, org_revision } => {
            let rule = policies::rule(app).await?.or_abort(409)?;
            let t = Target { org, scope: 0, app };
            abort_unless(
                org > 0 && rule.active() && p.available(org) && t.state().await?.revision == org_revision,
                409,
            )?;
            Organization::find_or_fail(org as u64).await?;
            policies::apply(t, &rule, Some(actor)).await?;
            record(app, actor, "resolve").await?;
        }
        DropSchema { confirm_app } => {
            abort_unless(confirm_app == app && drop_ready(app).await?, 409)?;
            let rev = record(app, actor, "request_drop").await?;
            db::query!("UPDATE app_products SET dropping=true WHERE app={app}")
                .statement()
                .await?;
            db::query!("INSERT INTO app_retention_requests(app,operation,revision,actor) VALUES({app},'drop_schema',{rev},{actor})").statement().await?;
        }
        CancelDrop {} => {
            db::query!(
                "UPDATE app_retention_requests SET status='cancelled' WHERE app={app} AND operation='drop_schema'
                AND status='pending' RETURNING id"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            db::query!("UPDATE app_products SET dropping=false WHERE app={app}")
                .statement()
                .await?;
            record(app, actor, "cancel_drop").await?;
        }
    }
    Ok(None)
}

/// Guard for a request only. The physical deployer must also reconcile its
/// inventory and check external dependencies before touching any objects.
pub(super) async fn drop_ready(app: &str) -> laravel::Result<bool> {
    if app != "test-cases" {
        return Ok(false);
    }
    let n=db::query!("SELECT count(*) FROM app_products p WHERE p.app={app} AND NOT p.distributing AND NOT p.dropping
        AND NOT EXISTS(SELECT 1 FROM app_policies WHERE app={app} AND mode<>'retired')
        AND NOT EXISTS(SELECT 1 FROM app_bindings WHERE app={app})
        AND NOT EXISTS(SELECT 1 FROM app_regions WHERE app={app} AND state<>'purged')
        AND NOT EXISTS(SELECT 1 FROM app_deployments d JOIN app_releases r ON r.id=d.release WHERE r.app={app}
            AND (state='deploying' OR (state<>'approved' AND NOT reconciled)))
        AND NOT EXISTS(SELECT 1 FROM app_runs WHERE app={app} AND status IN ('queued','running'))
        AND NOT EXISTS(SELECT 1 FROM app_retention_requests WHERE app={app} AND status IN ('pending','running','failed'))")
        .scalar::<i64>().await?;
    Ok(n == Some(1))
}

pub(super) async fn switch(t: Target<'_>, b: &mut Binding, v: &Version) -> laravel::Result<()> {
    let old = version(t.app, b.release).await?;
    if !v.manifest.outbound.is_empty() {
        super::super::egress::ready(v.id).await?;
    }
    if t.app == "test-cases" {
        // Both supported revisions are independently deployable over the
        // additive physical schema. Switching changes only the logical view.
        super::super::wasm::ready(v.id).await?;
        abort_unless(
            old.publisher == v.publisher
                && old.ready()
                && v.ready()
                && matches!(old.schema(), 1 | 2)
                && matches!(v.schema(), 1 | 2)
                && old.manifest.contract == v.manifest.contract
                && old.kv_version == v.kv_version,
            409,
        )?;
        let region = b.region;
        let schema = v.schema();
        db::query!(
            "UPDATE app_regions SET schema_version={schema},revision=nextval('app_revision')
            WHERE id={region} AND state='attached' RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        b.schema_version = schema;
    } else {
        abort_unless(b.compatible(v) && old.manifest.database == v.manifest.database, 409)?;
    }
    v.release()?
        .replaces(&old.release()?)
        .map_err(|_| laravel::abort(409))?;
    // A ready package row alone is not a compatible host entry point. Until
    // the dual runtime is bound, preserve the prior executable and its grants.
    if namespace::SYNC_IDS.contains(&t.app) {
        let app = t.app;
        let id = v.id;
        db::query!("SELECT release FROM sync_app_products WHERE app={app} AND release={id}")
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
        abort_unless(
            old.manifest.outbound == v.manifest.outbound
                && old.manifest.secrets == v.manifest.secrets
                && old.manifest.config == v.manifest.config
                && v.grants().is_subset(&b.grants),
            409,
        )?;
    }
    // Don't redirect existing credentials, or expand an outbound grant on
    // the basis of a matching capability name alone.
    if old.manifest.outbound != v.manifest.outbound || old.manifest.secrets != v.manifest.secrets {
        let id = b.installation;
        db::query!("DELETE FROM app_credentials WHERE installation={id}")
            .statement()
            .await?;
        b.secrets.clear();
        b.grants.remove(&Capability::HttpOutbound);
    }
    abort_unless(configuration::valid(v, &b.config, &b.secrets, false), 409)?;
    b.release = v.id;
    b.grants.retain(|g| v.manifest.capabilities.contains(g));
    b.enabled = b.enabled && b.complete(v);
    if b.enabled {
        configuration::verify(t, b).await?;
    }
    Ok(())
}
