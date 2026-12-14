//! The HTTP profile is deliberately not an extension of the database world.
//! No database handle, socket, cookies or inbound session token enter it.
#[cfg(feature = "wasm-apps")]
mod host;
#[cfg(feature = "wasm-apps")]
mod ledger;

use super::packages;
use crate::models::User;
use integration_sdk::{app_manifest::AppManifest, app_package as cpk};
use laravel::{abort_unless, db, prelude::*};
use serde_json::Value;

pub(super) const APP: &str = "http-probe";
pub(super) const SCANNER: &str = "cpk1-http-v1";
const PROFILE: &[u8] = include_bytes!("../../../../crates/test-cases/examples/http-probe/compasify-app.json");

// Ship quarantined until independent full host + tenant-bound TLS and
// concurrency acceptance. No environment setting can skip this release gate.
const HTTP_ACCEPTED: bool = false;

pub fn supported() -> bool {
    HTTP_ACCEPTED && super::wasm::enabled() && std::env::var("COMPASIFY_WASM_HTTP_ENABLED").as_deref() == Ok("true")
}

fn profile(m: &AppManifest) -> bool {
    AppManifest::parse(PROFILE).as_ref() == Ok(m)
}

pub(super) fn available(m: &AppManifest) -> bool {
    supported() && profile(m)
}

pub(super) fn scanner(m: &AppManifest) -> &'static str {
    if m.outbound.is_empty() {
        packages::SCANNER
    } else {
        SCANNER
    }
}

pub(super) async fn scannable(pkg: &cpk::Verified) -> bool {
    if !available(&pkg.manifest) || pkg.empty_component || pkg.panel.is_some() || !pkg.migrations.is_empty() {
        return false;
    }
    #[cfg(feature = "wasm-apps")]
    {
        // Only a locally attested, reviewed build of the example is eligible,
        // not an arbitrary signed binary with matching manifest metadata.
        let hash = cpk::digest(&pkg.component);
        if std::env::var("COMPASIFY_WASM_HTTP_COMPONENT_SHA256").as_deref() != Ok(hash.as_str()) {
            return false;
        }
        app_runtime_wasm::egress::verify(&pkg.component, &hash).await.is_ok()
    }
    #[cfg(not(feature = "wasm-apps"))]
    false
}

pub(super) async fn ready(release: i64) -> laravel::Result<()> {
    abort_unless(supported(), 409)?;
    let scanner = SCANNER;
    let policy = packages::POLICY;
    let app = APP;
    let manifest = db::query!(
        "SELECT r.manifest::text FROM app_releases r
        JOIN app_deployments d ON d.release=r.id
        JOIN app_packages p ON p.app=r.app AND p.digest=r.digest AND p.publisher=r.publisher
        JOIN app_signers s ON s.publisher=p.publisher AND s.public_key=p.public_key
        WHERE r.id={release} AND r.app={app} AND r.publisher='compasify' AND r.origin='package' AND r.runtime='wasm'
        AND d.state='ready' AND d.reconciled AND d.schema_version=0 AND d.kv_version=1
        AND p.state='approved' AND p.manifest=r.manifest AND p.channel='private' AND p.reviewer IS NOT NULL
        AND p.scanner={scanner} AND p.policy={policy} AND NOT s.revoked FOR SHARE OF p,s,d"
    )
    .scalar::<String>()
    .await?
    .or_abort(409)?;
    abort_unless(AppManifest::parse(manifest.as_bytes()).is_ok_and(|m| profile(&m)), 409)
}

#[cfg(feature = "wasm-apps")]
pub(super) struct Binding {
    pub(super) manifest: AppManifest,
    pub(super) origin: String,
    pub(super) config: Value,
    pub(super) policy: integration_sdk::app_egress::Policy,
    pub(super) token: Option<String>,
}

pub async fn probe(user: &User, input: Value) -> laravel::Result<Value> {
    abort_unless(supported(), 404)?;
    #[cfg(feature = "wasm-apps")]
    return Box::pin(host::execute(user, input)).await;
    #[cfg(not(feature = "wasm-apps"))]
    {
        let _ = (user, input);
        Err(laravel::abort(404))
    }
}
