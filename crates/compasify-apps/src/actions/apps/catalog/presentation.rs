use super::*;

async fn entries() -> laravel::Result<Vec<Name>> {
    db::query!("SELECT app FROM app_products ORDER BY app")
        .select_as::<Name>()
        .await
}

pub async fn system_catalog(user: &User) -> laravel::Result<Value> {
    db::transaction(async |_| {
        authorize_system(user, Source::Session, SystemAction::InstallSystem).await?;
        let mut apps = vec![];
        for name in entries().await? {
            let app = name.app.as_str();
            lock(app).await?;
            let p = product(app).await?;
            let mut releases = vec![];
            for row in db::query!("SELECT id FROM app_releases WHERE app={app} ORDER BY id DESC")
                .select_as::<Key>()
                .await?
            {
                let v = version(app, row.id).await?;
                let mut release = json!(v);
                release["http_supported"] = json!(super::super::egress::available(&v.manifest));
                if v.runtime == "native" && app == "test-cases" {
                    release["in_binary"] = json!(super::super::host::present(app, &v.digest));
                }
                releases.push(release);
            }
            let rule = policies::rule(app).await?;
            // No tenant config, credentials, record contents or secret names
            // from a binding cross the system administration boundary.
            let rows = db::query!(
                "SELECT COALESCE(json_agg(x),'[]')::text FROM (
                SELECT installation,org,scope,release,generation,policy,enabled
                FROM app_bindings JOIN plugin_installations i ON i.id=installation
                WHERE app={app} ORDER BY org,scope) x"
            )
            .scalar::<String>()
            .await?
            .or_abort(409)?;
            let progress = db::query!(
                "SELECT COALESCE(json_agg(x),'[]')::text FROM (
                SELECT a.org,a.outcome,s.revision FROM app_policies p
                JOIN app_rollout a ON a.policy=p.id AND p.revision=a.revision
                LEFT JOIN app_scopes s ON s.org=a.org AND s.scope=0 AND s.app=p.app
                WHERE p.app={app} AND p.mode<>'retired' ORDER BY a.org) x"
            )
            .scalar::<String>()
            .await?
            .or_abort(409)?;
            let regions = db::query!("SELECT count(*) FROM app_regions WHERE app={app} AND state<>'purged'")
                .scalar::<i64>()
                .await?;
            let mut product = json!(p);
            let display_name = releases
                .iter()
                .find(|r| p.offered.is_some_and(|id| r["id"] == id))
                .or_else(|| releases.first())
                .and_then(|r| r["manifest"]["name"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| p.display_name.clone())
                .unwrap_or_else(|| integration_sdk::app_manifest::default_display_name(app));
            product["name"] = json!(display_name);
            if let Some(native) = super::super::host::candidate(app) {
                product["native_build"] = native;
            }
            if app == "test-cases" {
                product["request_id"] = json!(
                    db::query!(
                        "SELECT id FROM app_retention_requests
                    WHERE app={app} AND operation='drop_schema' AND status='pending'"
                    )
                    .scalar::<i64>()
                    .await?
                );
            }
            apps.push(
                json!({"product":product,"releases":releases,"policy":rule,"progress":parse::<Value>(&progress)?,
                "installed":parse::<Value>(&rows)?,"regions":regions,"drop_ready":deployments::drop_ready(app).await?}),
            );
        }
        let bundles = super::super::host::inventory().await?;
        Ok(json!({"apps":apps,"bundled":bundles}))
    })
    .await
}

fn descriptor(v: &Version, product: &Product) -> Value {
    let m = &v.manifest;
    let name = m
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(product.display_name.as_deref())
        .map(str::to_owned)
        .unwrap_or_else(|| m.display_name());
    json!({"name":name,"description":m.description,"runtime":v.runtime,"version":m.version,"state":v.state,"ready":v.installable(),
        "outbound":m.outbound,"http_supported":super::super::egress::available(m),
        "grants":m.capabilities,"config":m.config,"secrets":m.secrets,"schema":v.schema(),"kv":v.kv_version})
}

pub async fn tenant_catalog(user: &User, scope: Scope) -> laravel::Result<Value> {
    db::transaction(async |_|{
        let actor=super::super::current_actor(user.id).await?;
        let org=Organization::find_or_fail(scope.organization_id).await?;
        actor.authorize(OrganizationPolicy::manage_schemes,&org).await?;
        project_in_scope(scope).await?;
        let org=scope.organization_id as i64;
        let mut apps=vec![];
        for name in entries().await?{
            let app=name.app.as_str();
            let t=Target::new(scope,app)?;
            let key=t.scope;
            lock(app).await?;
            let p=product(app).await?;
            let state=t.state().await?;
            let root=t.root().state().await?;
            if !p.available(org)&&state.revision==0&&root.revision==0 {continue;}
            let parent=t.root().binding().await?;
            let b=t.binding().await?;
            let required=parent.as_ref().is_some_and(|x|x.required);
            let inherited=key!=0 && parent.is_some() && (required || (!state.blocked&&b.is_none()));
            let selected=if inherited{parent.as_ref()}else{b.as_ref()};
            let mut current=Value::Null;
            let mut complete=false;
            let mut affected=vec![];
            let mut health=None;
            if let Some(row)=selected{
                let v=version(app,row.release).await?;
                current=descriptor(&v,&p);
                let id=row.installation;
                let release=row.release;
                health=db::query!("SELECT status FROM app_runs WHERE org={org} AND scope={key} AND app={app}
                    AND installation={id} AND release={release} AND status NOT IN ('queued','running')
                    ORDER BY id DESC LIMIT 1").scalar::<String>().await?;
                complete=row.complete(&v);
                if key==0{affected=lifecycle::inheritors(t).await?;}
            }
            let offered=if p.available(org){
                Some(descriptor(&version(app,p.offered.or_abort(409)?).await?,&p))
            }else{None};
            let regions=db::query!("SELECT COALESCE(json_agg(x),'[]')::text FROM (
                SELECT r.id,r.revision,r.records,r.state,r.schema_version,r.kv_version,q.operation,q.status,q.id AS request_id
                FROM app_regions r LEFT JOIN app_retention_requests q ON q.region=r.id AND q.status IN ('pending','running')
                WHERE r.org={org} AND r.scope={key} AND r.app={app} AND r.state<>'purged' ORDER BY r.id) x")
                .scalar::<String>().await?.or_abort(409)?;
            let display_name = current
                .get("name")
                .and_then(Value::as_str)
                .or_else(|| offered.as_ref().and_then(|o| o.get("name")).and_then(Value::as_str))
                .or(p.display_name.as_deref())
                .map(str::to_owned)
                .unwrap_or_else(|| integration_sdk::app_manifest::default_display_name(app));
            apps.push(json!({"app":app,"name":display_name,"sync":namespace::SYNC_IDS.contains(&app),"publisher":p.publisher,"catalog_revision":p.revision,"offered":offered,
                "current":current,"health":health,"revision":state.revision,"org_revision":root.revision,"blocked":state.blocked,
                "required":required,"inherited":inherited,"binding":selected,"complete":complete,"projects":affected,
                "regions":parse::<Value>(&regions)?}));
        }
        let runs=db::query!("SELECT COALESCE(json_agg(x),'[]')::text FROM (
            SELECT a.id,a.scope,a.app,r.version,a.status,a.elapsed_ms,a.consumed_bytes FROM app_runs a
            JOIN app_releases r ON a.release=r.id WHERE org={org} ORDER BY a.id DESC LIMIT 50) x").scalar::<String>().await?.or_abort(409)?;
        let unlinked = db::query!("SELECT count(*) FROM sync_connections c WHERE c.organization_id={org}
            AND c.provider<>'sample' AND NOT EXISTS(SELECT FROM sync_app_links l WHERE l.connection_id=c.id)")
            .scalar::<i64>().await?.or_abort(409)?;
        let development=if scope.project_id.is_none() {
            super::super::development::catalog(org).await?
        } else {Value::Null};
        Ok(json!({"development":development,"developmentPanelOrigin":crate::http::handlers::wasm_apps::panel_origin(),
            "unlinked_sync":unlinked,"organization_id":org,"project_id":scope.project_id,"apps":apps,"runs":parse::<Value>(&runs)?}))
    }).await
}
