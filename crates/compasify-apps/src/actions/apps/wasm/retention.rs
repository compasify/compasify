//! Retention is a host operation, never a guest import. The second explicit
//! confirmation must belong to the original actor, revision and data region.
use super::*;
use crate::actions::apps::{SystemAction, TenantAction, authorize_system, authorize_tenant};
use integration_sdk::app_grants::{Scope, Source, SystemPolicy};

#[derive(db::FromRow)]
struct Target {
    org: i64,
    scope: i64,
    region: i64,
    revision: i64,
    operation: String,
    state: String,
    records: i64,
}

impl Target {
    async fn authorize(&self, user: &User) -> laravel::Result<()> {
        let scope = Scope {
            organization_id: self.org as u64,
            project_id: (self.scope != 0).then_some(self.scope as u64),
        };
        let current = super::super::current_actor(user.id).await?;
        abort_unless(current.active_organization_id == Some(scope.organization_id), 403)?;
        authorize_tenant(
            &current,
            Source::Session,
            scope,
            APP,
            None,
            SystemPolicy::Normal,
            TenantAction::Install,
        )
        .await
    }

    async fn resources(&self, user: &User, s: &str) -> laravel::Result<()> {
        #[derive(db::FromRow)]
        struct Resource {
            scope_id: i64,
            issue_id: i64,
        }
        let sql = format!(
            "SELECT DISTINCT scope_id,issue_id FROM {s}.test_cases WHERE org_id=$1 AND region_id=$2 LIMIT 1001"
        );
        let rows = db::default_connection()?
            .query(db::AssertSqlSafe(sql))
            .bind(self.org)
            .bind(self.region)
            .select_as::<Resource>()
            .await?;
        abort_unless(rows.len() <= 1000, 413)?;
        for row in rows {
            let issue = crate::host::current()
                .resolve_issue_access(user, row.issue_id as u64)
                .await?
                .or_abort(404)?;
            abort_unless(
                (self.scope == 0 || self.scope == row.scope_id)
                    && issue.organization_id as i64 == self.org
                    && issue.project_id as i64 == row.scope_id,
                403,
            )?;
            abort_unless(issue.can_view, 404)?;
            if self.operation == "purge" {
                abort_unless(issue.can_update, 403)?;
            }
        }
        Ok(())
    }

    async fn data(&self, s: &str, ver: i64) -> laravel::Result<Value> {
        let mut export =
            json!({"schema_version":ver,"app":APP,"organization":self.org,"scope":self.scope,"region":self.region});
        let mut records = 0i64;
        for table in ["test_cases", "test_runs"] {
            let sql = format!(
                "SELECT COALESCE(json_agg(data ORDER BY scope_id,id),'[]')::text FROM (
                SELECT to_jsonb(t)-'org_id'-'region_id'-'row_version' AS data,scope_id,id
                FROM {s}.{table} t WHERE org_id=$1 AND region_id=$2 AND ($3::bigint=0 OR scope_id=$3)
                LIMIT 10001) q"
            );
            let raw = db::default_connection()?
                .query(db::AssertSqlSafe(sql))
                .bind(self.org)
                .bind(self.region)
                .bind(self.scope)
                .scalar::<String>()
                .await?
                .or_abort(409)?;
            abort_unless(raw.len() <= 8 * 1024 * 1024, 413)?;
            let rows: Vec<Value> = serde_json::from_str(&raw).map_err(|_| laravel::abort(409))?;
            abort_unless(rows.len() <= 10000, 413)?;
            records += rows.len() as i64;
            export[table] = Value::Array(rows);
        }
        abort_unless(records == self.records, 409)?;
        Ok(export)
    }

    async fn purge(&self, s: &str) -> laravel::Result<()> {
        let region = self.region;
        let revision = self.revision;
        db::query!("SELECT id FROM app_regions WHERE id={region} AND state='purging' AND revision={revision}
            AND NOT EXISTS(SELECT FROM app_bindings WHERE region={region})
            AND NOT EXISTS(SELECT FROM app_runs WHERE region={region} AND status IN ('queued','running') AND deadline>clock_timestamp())")
            .scalar::<i64>().await?.or_abort(409)?;
        for table in ["test_runs", "test_cases"] {
            let rest = format!("SELECT count(*) FROM {s}.{table} WHERE region_id<>{region}");
            let before = schema::count(rest.clone()).await?;
            let sql =
                format!("DELETE FROM {s}.{table} WHERE org_id=$1 AND region_id=$2 AND ($3::bigint=0 OR scope_id=$3)");
            db::default_connection()?
                .query(db::AssertSqlSafe(sql))
                .bind(self.org)
                .bind(region)
                .bind(self.scope)
                .statement()
                .await?;
            abort_unless(
                before == schema::count(rest).await?
                    && before == schema::count(format!("SELECT count(*) FROM {s}.{table}")).await?,
                409,
            )?;
        }
        db::query!("DELETE FROM app_wasm_receipts WHERE region={region}")
            .statement()
            .await?;
        db::query!(
            "UPDATE app_regions SET state='purged',revision=nextval('app_revision'),records=0,bytes_used=0
            WHERE id={region} AND revision={revision} AND state='purging' RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        Ok(())
    }
}

async fn drop_schema(user: &User, id: i64, s: &str) -> laravel::Result<()> {
    authorize_system(user, Source::Session, SystemAction::DropSchema).await?;
    let app = APP;
    db::query!("SELECT p.revision FROM app_products p JOIN app_retention_requests q
        ON q.app=p.app AND q.revision=p.revision AND q.id={id}
        WHERE p.app={app} AND p.dropping AND NOT p.distributing AND p.publisher='compasify'
        AND NOT EXISTS(SELECT FROM app_policies WHERE app={app} AND mode<>'retired')
        AND NOT EXISTS(SELECT FROM app_bindings WHERE app={app})
        AND NOT EXISTS(SELECT FROM app_regions WHERE app={app} AND state<>'purged')
        AND NOT EXISTS(SELECT FROM app_deployments d JOIN app_releases r ON r.id=d.release WHERE r.app={app}
            AND (state='deploying' OR (state<>'approved' AND NOT reconciled)))
        AND NOT EXISTS(SELECT FROM app_runs WHERE app={app} AND status IN ('queued','running'))
        AND NOT EXISTS(SELECT FROM app_retention_requests WHERE app={app} AND id<>{id} AND status IN ('pending','running','failed'))
        AND NOT EXISTS(SELECT FROM app_wasm_receipts) FOR UPDATE OF p").scalar::<i64>().await?.or_abort(409)?;
    for table in ["test_cases", "test_runs"] {
        abort_unless(
            schema::count(format!("SELECT count(*) FROM {s}.{table}")).await? == 0,
            409,
        )?;
    }
    // No CASCADE. Unknown objects or external references must stop the drop.
    schema::ddl(format!("SET LOCAL ROLE {s}_owner")).await?;
    schema::ddl(format!("DROP TABLE {s}.test_runs RESTRICT")).await?;
    schema::ddl(format!("DROP TABLE {s}.test_cases RESTRICT")).await?;
    schema::ddl(format!("DROP SCHEMA {s} RESTRICT")).await?;
    schema::ddl("RESET ROLE".into()).await?;
    db::query!("UPDATE app_wasm_schemas SET dropped=true WHERE physical={s}")
        .statement()
        .await?;
    db::query!(
        "UPDATE app_deployments SET state='revoked' WHERE release IN (SELECT id FROM app_releases WHERE app={app})"
    )
    .statement()
    .await?;
    db::query!("UPDATE app_products SET dropping=false,offered=NULL,revision=nextval('app_revision') WHERE app={app}")
        .statement()
        .await?;
    Ok(())
}

pub async fn execute(user: &User, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        db::query!("SET LOCAL statement_timeout='5s'").statement().await?;
        db::query!("SET LOCAL lock_timeout='2s'").statement().await?;
        catalog::lock(APP).await?;
        let actor = user.id as i64;
        let operation = db::query!(
            "SELECT operation FROM app_retention_requests WHERE id={id} AND actor={actor}
            AND app='test-cases' AND status='pending' FOR UPDATE"
        )
        .scalar::<String>()
        .await?
        .or_abort(404)?;
        let (s, ver) = schema::identity().await?;
        schema::verify(&s, ver).await?;
        let mut export = Value::Null;
        if operation == "drop_schema" {
            drop_schema(user, id, &s).await?;
        } else {
            let t = db::query!(
                "SELECT q.org,q.scope,q.region,q.revision,q.operation,r.state,r.records
                FROM app_retention_requests q JOIN app_regions r ON q.region=r.id AND q.org=r.org AND q.scope=r.scope
                AND q.app=r.app AND q.revision=r.revision WHERE q.id={id} AND r.publisher='compasify' FOR UPDATE OF r"
            )
            .select_as::<Target>()
            .await?
            .into_iter()
            .next()
            .or_abort(409)?;
            t.authorize(user).await?;
            t.resources(user, &s).await?;
            if t.operation == "export" && matches!(t.state.as_str(), "retained" | "attached") {
                // One private, no-store response; no persistent download URL,
                // signed bearer token or temporary export to revoke after use.
                export = t.data(&s, ver).await?;
                t.resources(user, &s).await?;
            } else {
                abort_unless(t.operation == "purge" && t.state == "purging", 409)?;
                t.purge(&s).await?;
            }
            t.authorize(user).await?;
        }
        db::query!("UPDATE app_retention_requests SET status='done' WHERE id={id}")
            .statement()
            .await?;
        db::query!(
            "INSERT INTO app_events(app,org,scope,actor,kind,revision)
            SELECT app,org,scope,actor,operation||'_completed',revision FROM app_retention_requests WHERE id={id}"
        )
        .statement()
        .await?;
        Ok(json!({"ok":true,"export":export}))
    })
    .await
}
