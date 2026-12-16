use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TenantCommand {
    pub organization_id: u64,
    pub app: String,
    pub project_id: Option<u64>,
    pub catalog_revision: i64,
    pub org_revision: i64,
    pub revision: i64,
    pub change: Change,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Install {
        restore: Option<Region>,
    },
    Configure {
        settings: Settings,
    },
    Enable {},
    Disable {},
    Uninstall {
        confirm_installation: i64,
        confirm_records: i64,
        confirm_projects: Vec<i64>,
    },
    Block {},
    Inherit {},
    Export {
        region: Region,
    },
    Purge {
        region: Region,
    },
    Cancel {
        region: Region,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub id: i64,
    pub revision: i64,
    pub records: i64,
}

pub async fn tenant(user: &User, org: u64, input: TenantCommand) -> laravel::Result<()> {
    db::transaction(async |_| Box::pin(change(user, org, input)).await).await
}

async fn change(user: &User, org: u64, input: TenantCommand) -> laravel::Result<()> {
    abort_unless(input.organization_id == org, 409)?;
    let app = &input.app;
    let actor = user.id as i64;
    let t = Target::new(
        Scope {
            organization_id: org,
            project_id: input.project_id,
        },
        app,
    )?;
    lock(app).await?;
    let p = product(app).await?;
    let state = t.state().await?;
    let root = t.root().binding().await?;
    let b = t.binding().await?;
    let access = root.as_ref().map_or(SystemPolicy::Normal, Binding::access);
    let required = matches!(access, SystemPolicy::Required { .. });
    use Change::*;
    let action = match &input.change {
        Enable {} => TenantAction::Enable,
        Disable {} => TenantAction::Disable,
        Configure { .. } => TenantAction::Configure,
        Uninstall { .. } => TenantAction::Uninstall,
        _ => TenantAction::Install,
    };
    // Install, block, inherit and region controls don't mutate a live installation.
    // Authorize that exact org/project instead of presenting a fabricated id.
    if matches!(
        &input.change,
        Install { .. } | Export { .. } | Purge { .. } | Cancel { .. } | Block {} | Inherit {}
    ) {
        authorize_tenant(
            user,
            Source::Session,
            t.sdk(),
            app,
            None,
            SystemPolicy::Normal,
            TenantAction::Install,
        )
        .await?;
    } else {
        authorize_tenant(
            user,
            Source::Session,
            t.sdk(),
            app,
            b.as_ref().map(|i| i.installation as u64),
            access,
            action,
        )
        .await?;
        abort_unless(!required || t.scope == 0, 403)?;
    }
    abort_unless(
        input.catalog_revision == p.revision
            && !p.dropping
            && input.revision == state.revision
            && input.org_revision == t.root().state().await?.revision,
        409,
    )?;
    match input.change {
        Install { restore } => {
            abort_unless(p.available(t.org) && b.is_none() && !required, 409)?;
            let v = version(app, p.offered.or_abort(409)?).await?;
            create(t, &v, None, actor, restore).await?;
        }
        Block {} | Inherit {} => {
            let blocked = matches!(input.change, Block {});
            abort_unless(
                t.scope != 0 && !required && b.is_none() && state.blocked != blocked && (!blocked || root.is_some()),
                403,
            )?;
            if !blocked
                && app == super::super::egress::APP
                && let Some(parent) = root.as_ref()
            {
                super::super::egress::ready(parent.release).await?;
            }
            t.mark(blocked, actor, None, if blocked { "block" } else { "inherit" })
                .await?;
        }
        Export { region } => retention(t, actor, region, "export").await?,
        Purge { region } => retention(t, actor, region, "purge").await?,
        Cancel { region } => retention(t, actor, region, "cancel").await?,
        Uninstall {
            confirm_installation,
            confirm_records,
            confirm_projects,
        } => {
            let b = b.or_abort(404)?;
            abort_unless(
                b.installation == confirm_installation
                    && b.records == confirm_records
                    && inheritors(t).await? == confirm_projects,
                409,
            )?;
            remove(t, &b, actor, true).await?;
        }
        other => {
            let mut b = b.or_abort(404)?;
            let v = version(app, b.release).await?;
            let kind = match other {
                Enable {} => {
                    abort_unless(!b.enabled && b.complete(&v), 409)?;
                    configuration::verify(t, &b).await?;
                    b.enabled = true;
                    "enable"
                }
                Disable {} => {
                    abort_unless(b.enabled, 409)?;
                    b.enabled = false;
                    "disable"
                }
                Configure { settings } => {
                    if !configuration::save(t, &mut b, &v, settings, actor).await? {
                        return Ok(());
                    }
                    "configure"
                }
                _ => return Err(laravel::abort(422)),
            };
            persist(t, &b, actor, kind).await?;
        }
    }
    Ok(())
}

pub(super) async fn inheritors(t: Target<'_>) -> laravel::Result<Vec<i64>> {
    if t.scope != 0 {
        return Ok(vec![]);
    }
    let Target { org, app, .. } = t;
    let rows = db::query!(
        "SELECT p.id FROM projects p WHERE p.organization_id={org}
        AND NOT EXISTS(SELECT 1 FROM app_scopes s LEFT JOIN app_bindings b USING(org,scope,app)
            WHERE s.org={org} AND s.app={app} AND s.scope=p.id AND (s.blocked OR b.installation IS NOT NULL))
        ORDER BY p.id"
    )
    .select_as::<Key>()
    .await?;
    Ok(rows.into_iter().map(|x| x.id).collect())
}

pub(super) async fn create(
    t: Target<'_>,
    v: &Version,
    policy: Option<&policies::Rule>,
    actor: i64,
    restore: Option<Region>,
) -> laravel::Result<()> {
    abort_unless(v.ready(), 409)?;
    if !v.manifest.outbound.is_empty() {
        super::super::egress::ready(v.id).await?;
    }
    if t.app == "test-cases" {
        super::super::wasm::ready(v.id).await?;
    }
    if namespace::SYNC_IDS.contains(&t.app) {
        let app = t.app;
        let id = v.id;
        db::query!("SELECT release FROM sync_app_products WHERE app={app} AND release={id}")
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
    }
    let Target { org, scope, app } = t;
    let publisher = &v.publisher;
    let schema = v.schema();
    let kv = v.kv_version.or_abort(409)?;
    let project = (scope != 0).then_some(scope);
    let id=db::query!("INSERT INTO plugin_installations(organization_id,project_id,plugin_id,display_name,category,enabled,created_at,updated_at)
        VALUES({org},{project},{app},{app},'managed',false,now(),now()) RETURNING id")
        .scalar::<i64>().await?.or_abort(409)?;
    let rev = t
        .mark(
            false,
            actor,
            Some(id),
            if restore.is_some() { "restore" } else { "install" },
        )
        .await?;
    let region = if let Some(Region { id, revision, records }) = restore {
        let additive = app == "test-cases" && matches!(schema, 1 | 2);
        db::query!("UPDATE app_regions SET state='attached',revision={rev},schema_version={schema}
            WHERE id={id} AND app={app} AND org={org} AND scope={scope} AND publisher={publisher}
              AND state='retained' AND (schema_version={schema} OR ({additive} AND schema_version IN (1,2))) AND kv_version={kv} AND revision={revision} AND records={records}
              AND NOT EXISTS(SELECT 1 FROM app_retention_requests WHERE region={id} AND status IN ('pending','running'))
            RETURNING id").scalar::<i64>().await?.or_abort(409)?
    } else {
        db::query!(
            "INSERT INTO app_regions(org,scope,app,publisher,schema_version,kv_version,state)
            VALUES({org},{scope},{app},{publisher},{schema},{kv},'attached') RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?
    };
    db::query!(
        "INSERT INTO app_executions(installation,org,scope,app,region) VALUES({id},{org},{scope},{app},{region})"
    )
    .statement()
    .await?;
    let release = v.id;
    db::query!(
        "INSERT INTO app_bindings(installation,org,scope,app,region,release,grants,generation)
        VALUES({id},{org},{scope},{app},{region},{release},'[]',{rev})"
    )
    .statement()
    .await?;
    if let Some(rule) = policy {
        let mut b = t.binding().await?.or_abort(409)?;
        b.policy = Some(rule.id);
        b.policy_revision = Some(rule.revision);
        b.required = rule.mode == "required";
        b.config = rule.defaults.clone();
        if rule.auto_enable && policies::safe_auto(v) {
            b.grants = rule.grants.clone();
            b.approved_by = Some(rule.actor);
            b.enabled = b.complete(v) && !v.manifest.config.iter().any(|f| f.required);
        }
        persist(t, &b, actor, "policy_install").await?;
    }
    Ok(())
}

/// Entering and leaving required mode changes the effective installation of
/// every project override. Never let an old approval or queued call become
/// usable again when control returns to a project (required -> default ABA).
async fn fence_projects(t: Target<'_>, actor: i64) -> laravel::Result<()> {
    let Target { org, app, .. } = t;
    let overrides =
        db::query!("SELECT scope AS id FROM app_bindings WHERE org={org} AND app={app} AND scope<>0 ORDER BY scope")
            .select_as::<Key>()
            .await?;
    for row in overrides {
        let scope = row.id;
        let project = Target { org, scope, app };
        let id = project.binding().await?.or_abort(409)?.installation;
        let rev = project.mark(false, actor, Some(id), "required_scope_changed").await?;
        db::query!("UPDATE app_bindings SET generation={rev} WHERE installation={id}")
            .statement()
            .await?;
    }
    Ok(())
}

pub(super) async fn persist(t: Target<'_>, b: &Binding, actor: i64, kind: &str) -> laravel::Result<()> {
    let id = b.installation;
    if t.scope == 0 && t.binding().await?.or_abort(409)?.required != b.required {
        fence_projects(t, actor).await?;
    }
    let rev = t.mark(false, actor, Some(id), kind).await?;
    let Binding {
        release,
        enabled,
        approved_by,
        policy,
        policy_revision,
        required,
        ..
    } = b;
    if t.app == super::super::egress::APP && *enabled {
        super::super::egress::ready(*release).await?;
    }
    if t.app == "test-cases" && *enabled {
        abort_unless(super::super::host::enabled_for(*release).await?, 409)?;
        super::super::wasm::ready(*release).await?;
    }
    let config = b.config.to_string();
    let grants = json!(&b.grants).to_string();
    db::query!("UPDATE plugin_installations SET enabled={enabled},config_json={config}::text::jsonb,updated_at=now() WHERE id={id}").statement().await?;
    db::query!(
        "UPDATE app_bindings SET release={release},grants={grants}::text::jsonb,approved_by={approved_by},
        generation={rev},policy={policy},policy_revision={policy_revision},required={required} WHERE installation={id}"
    )
    .statement()
    .await?;
    Ok(())
}

pub(super) async fn remove(t: Target<'_>, b: &Binding, actor: i64, tombstone: bool) -> laravel::Result<()> {
    let id = b.installation;
    let region = b.region;
    if b.required {
        fence_projects(t, actor).await?;
    }
    let rev = t.mark(tombstone, actor, Some(id), "uninstall").await?;
    // The FK removes credentials and hooks, not app data, receipts or history.
    db::query!("DELETE FROM app_bindings WHERE installation={id}")
        .statement()
        .await?;
    db::query!("DELETE FROM plugin_installations WHERE id={id} AND category='managed'")
        .statement()
        .await?;
    db::query!("UPDATE app_regions SET state='retained',revision={rev} WHERE id={region}")
        .statement()
        .await?;
    Ok(())
}

/// Phase 05 owns the physical host operation and must repeat authorization
/// under the same lock before reading, releasing a file or deleting anything.
async fn retention(t: Target<'_>, actor: i64, region: Region, operation: &str) -> laravel::Result<()> {
    let Target { app, org, scope } = t;
    // Existing requests must remain cancellable even without a host executor.
    abort_unless(operation == "cancel" || app == "test-cases", 409)?;
    let Region { id, revision, records } = region;
    let state = db::query!(
        "SELECT state FROM app_regions WHERE id={id} AND org={org} AND scope={scope} AND app={app}
        AND revision={revision} AND records={records} FOR UPDATE"
    )
    .scalar::<String>()
    .await?
    .or_abort(409)?;
    let rev = super::revision().await?;
    if operation == "cancel" {
        let op = db::query!(
            "UPDATE app_retention_requests SET status='cancelled' WHERE region={id} AND status='pending'
            RETURNING operation"
        )
        .scalar::<String>()
        .await?
        .or_abort(409)?;
        let after = if op == "purge" { "retained" } else { state.as_str() };
        db::query!("UPDATE app_regions SET state={after},revision={rev} WHERE id={id}")
            .statement()
            .await?;
    } else {
        abort_unless(
            state == "retained" || (operation == "export" && state == "attached"),
            409,
        )?;
        let busy = db::query!(
            "SELECT count(*) FROM app_retention_requests WHERE region={id} AND status IN ('pending','running')"
        )
        .scalar::<i64>()
        .await?;
        abort_unless(busy == Some(0), 409)?;
        let after = if operation == "purge" {
            "purging"
        } else {
            state.as_str()
        };
        db::query!("UPDATE app_regions SET state={after},revision={rev} WHERE id={id}")
            .statement()
            .await?;
        let expected = rev;
        db::query!(
            "INSERT INTO app_retention_requests(app,org,scope,region,operation,revision,actor)
            VALUES({app},{org},{scope},{id},{operation},{expected},{actor})"
        )
        .statement()
        .await?;
    }
    db::query!("INSERT INTO app_events(app,org,scope,actor,kind,revision) VALUES({app},{org},{scope},{actor},{operation},{rev})").statement().await?;
    Ok(())
}
