//! All writes, including dispatch and tenant setup, share the per-app lock.
//! No cached grant decisions: every read rebuilds from committed DB state.
mod configuration;
mod network;
#[cfg(feature = "wasm-apps")]
pub(super) use network::network_config;
mod deployments;
mod lifecycle;
mod policies;
mod presentation;
mod runs;

pub use configuration::Settings;
pub use deployments::{Control, Deployment, SystemCommand, admit, deployment, system};
pub use lifecycle::{Change, Region, TenantCommand, tenant};
pub use policies::{apply_new_organization, run_batch};
pub use presentation::{system_catalog, tenant_catalog};
pub(super) use runs::refresh;
pub use runs::{Reservation, begin, finish, reserve};

use super::{
    Caller, SystemAction, TenantAction, authorize_call, authorize_system, authorize_tenant, namespace, project_in_scope,
};
use crate::models::{Organization, OrganizationPolicy, User};
use integration_sdk::{
    app_grants::{Grants, Scope, Source, SystemPolicy},
    app_manifest::{AppManifest, Capability, HostSupport, Origin, Release, canonical_id},
};
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

#[derive(db::FromRow)]
struct Key {
    id: i64,
}

#[derive(db::FromRow)]
struct Name {
    app: String,
}

fn parse<T: DeserializeOwned>(s: &str) -> laravel::Result<T> {
    serde_json::from_str(s).map_err(|_| laravel::abort(409))
}

pub(super) async fn lock(app: &str) -> laravel::Result<()> {
    abort_unless(canonical_id(app).as_deref() == Ok(app), 422)?;
    db::query!("SELECT pg_advisory_xact_lock(131313,hashtext({app}))")
        .statement()
        .await?;
    Ok(())
}

/// Same lock as admission; old routes must never create, update, delete or
/// probe an app, even during a deploy or after withdrawal.
pub async fn legacy_only(app: &str) -> laravel::Result<()> {
    if let Ok(name) = canonical_id(app) {
        lock(&name).await?;
        let used = db::query!("SELECT count(*) FROM app_products WHERE app={name}")
            .scalar::<i64>()
            .await?;
        abort_unless(
            !namespace::SYNC_IDS.contains(&name.as_str())
                && !matches!(name.as_str(), "test-cases" | "http-probe")
                && used == Some(0),
            403,
        )?;
    }
    Ok(())
}

async fn revision() -> laravel::Result<i64> {
    db::query!("SELECT nextval('app_revision')")
        .scalar::<i64>()
        .await?
        .or_abort(409)
}

#[derive(Clone, Copy)]
struct Target<'a> {
    org: i64,
    scope: i64,
    app: &'a str,
}

impl<'a> Target<'a> {
    fn new(scope: Scope, app: &'a str) -> laravel::Result<Self> {
        let org = scope.organization_id as i64;
        let key = scope.project_id.unwrap_or(0) as i64;
        abort_unless(org > 0 && key >= 0 && scope.project_id != Some(0), 404)?;
        Ok(Self { org, scope: key, app })
    }

    fn sdk(self) -> Scope {
        Scope {
            organization_id: self.org as u64,
            project_id: (self.scope != 0).then_some(self.scope as u64),
        }
    }

    fn root(self) -> Self {
        Self { scope: 0, ..self }
    }

    async fn state(self) -> laravel::Result<State> {
        let Self { org, scope, app } = self;
        let row =
            db::query!("SELECT row_to_json(s)::text FROM app_scopes s WHERE org={org} AND scope={scope} AND app={app}")
                .scalar::<String>()
                .await?;
        row.map(|s| parse(&s)).transpose().map(Option::unwrap_or_default)
    }

    async fn mark(self, blocked: bool, actor: i64, id: Option<i64>, kind: &str) -> laravel::Result<i64> {
        let Self { org, scope, app } = self;
        let rev = revision().await?;
        db::query!(
            "INSERT INTO app_scopes(org,scope,app,blocked,revision)
            VALUES({org},{scope},{app},{blocked},{rev}) ON CONFLICT(org,scope,app)
            DO UPDATE SET blocked=excluded.blocked,revision=excluded.revision"
        )
        .statement()
        .await?;
        if app == "test-cases" {
            // A project override can revoke an inherited panel without
            // changing the organization installation's generation.
            db::query!("DELETE FROM app_wasm_frames WHERE org={org} AND (scope={scope} OR installation={id})")
                .statement()
                .await?;
        }
        db::query!(
            "UPDATE app_runs SET status='cancelled'
            WHERE org={org} AND app={app} AND status IN ('queued','running')
            AND (scope={scope} OR installation={id})"
        )
        .statement()
        .await?;
        db::query!(
            "INSERT INTO app_events(app,org,scope,installation,actor,kind,revision)
            VALUES({app},{org},{scope},{id},{actor},{kind},{rev})"
        )
        .statement()
        .await?;
        Ok(rev)
    }

    async fn binding(self) -> laravel::Result<Option<Binding>> {
        let Self { org, scope, app } = self;
        let row = db::query!(
            "SELECT row_to_json(x)::text FROM (
            SELECT b.*,i.enabled,i.config_json AS config,r.schema_version,r.kv_version,r.records,
            ARRAY(SELECT name FROM app_credentials c WHERE c.installation=b.installation ORDER BY name) AS secrets
            FROM app_bindings b JOIN plugin_installations i ON i.id=b.installation
            JOIN app_regions r ON r.id=b.region WHERE b.org={org} AND b.scope={scope} AND b.app={app}
        ) x"
        )
        .scalar::<String>()
        .await?;
        row.map(|s| parse(&s)).transpose()
    }
}

#[derive(Default, Deserialize, Serialize)]
struct State {
    revision: i64,
    blocked: bool,
}

#[derive(Deserialize, Serialize)]
struct Product {
    app: String,
    #[serde(skip_serializing)]
    display_name: Option<String>,
    publisher: String,
    revision: i64,
    offered: Option<i64>,
    target_org: Option<i64>,
    distributing: bool,
    dropping: bool,
}

impl Product {
    fn available(&self, org: i64) -> bool {
        self.distributing && !self.dropping && self.target_org.is_none_or(|id| id == org)
    }
}

async fn product(app: &str) -> laravel::Result<Product> {
    let row = db::query!("SELECT row_to_json(p)::text FROM app_products p WHERE app={app}")
        .scalar::<String>()
        .await?
        .or_abort(404)?;
    parse(&row)
}

async fn record(app: &str, actor: i64, kind: &str) -> laravel::Result<i64> {
    let rev = revision().await?;
    db::query!("UPDATE app_products SET revision={rev} WHERE app={app}")
        .statement()
        .await?;
    db::query!("INSERT INTO app_events(app,actor,kind,revision) VALUES({app},{actor},{kind},{rev})")
        .statement()
        .await?;
    Ok(rev)
}

#[derive(Deserialize, Serialize)]
struct Version {
    id: i64,
    publisher: String,
    origin: String,
    runtime: String,
    manifest: AppManifest,
    digest: String,
    state: String,
    schema_version: Option<i64>,
    kv_version: Option<i64>,
    reconciled: bool,
    approved_by: i64,
}

impl Version {
    fn release(&self) -> laravel::Result<Release> {
        let origin = match self.origin.as_str() {
            "package" => Origin::ReviewedPackage,
            "self" => Origin::SelfBuild,
            "official" => Origin::OfficialBinary,
            _ => return Err(laravel::abort(409)),
        };
        Ok(Release {
            manifest: self.manifest.clone(),
            origin,
            publisher_id: self.publisher.clone(),
            digest: self.digest.clone(),
        })
    }

    fn schema(&self) -> i64 {
        self.manifest.database.as_ref().map_or(0, |db| i64::from(db.version))
    }

    fn ready(&self) -> bool {
        (self.manifest.outbound.is_empty() || super::egress::available(&self.manifest))
            && self.state == "ready"
            && self.reconciled
            && self.schema_version == Some(self.schema())
            && self.kv_version.is_some_and(|v| v > 0)
    }

    // This node may still hold a ready release row for a crate removed by
    // a rebuild. Keep ready() historical for switching *from* that release.
    fn installable(&self) -> bool {
        self.ready()
            && (self.runtime != "native"
                || self.manifest.id != "test-cases"
                || super::host::present(&self.manifest.id, &self.digest))
    }

    fn grants(&self) -> Grants {
        self.manifest.capabilities.iter().copied().collect()
    }
}

async fn version(app: &str, id: i64) -> laravel::Result<Version> {
    let row = db::query!(
        "SELECT row_to_json(x)::text FROM (SELECT r.*,d.state,d.schema_version,d.kv_version,d.reconciled
        FROM app_releases r JOIN app_deployments d ON d.release=r.id WHERE r.id={id} AND r.app={app}) x"
    )
    .scalar::<String>()
    .await?
    .or_abort(404)?;
    parse(&row)
}

#[derive(Deserialize, Serialize)]
struct Binding {
    installation: i64,
    release: i64,
    region: i64,
    generation: i64,
    enabled: bool,
    grants: Grants,
    policy: Option<i64>,
    policy_revision: Option<i64>,
    required: bool,
    approved_by: Option<i64>,
    config: Value,
    secrets: Vec<String>,
    records: i64,
    schema_version: i64,
    kv_version: i64,
}

impl Binding {
    fn compatible(&self, v: &Version) -> bool {
        v.ready() && self.schema_version == v.schema() && Some(self.kv_version) == v.kv_version
    }

    fn complete(&self, v: &Version) -> bool {
        self.compatible(v)
            && self.grants == v.grants()
            && self.approved_by.is_some()
            && configuration::valid(v, &self.config, &self.secrets, true)
    }

    fn access(&self) -> SystemPolicy {
        if self.required {
            SystemPolicy::Required {
                policy_id: self.policy.unwrap_or(0) as u64,
            }
        } else {
            SystemPolicy::Normal
        }
    }
}
