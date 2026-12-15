//! The only admitted data profile in v1 is Test Cases. Unknown apps, schemas,
//! code, scanner versions and unverified installations never get a fallback.
pub(crate) mod database;
mod retention;
mod runtime;
pub(super) mod schema;

use super::{catalog, packages};
use crate::models::User;
use integration_sdk::app_manifest::Capability;
use integration_sdk::{
    app_manifest::{AppManifest, valid_digest},
    app_package as cpk,
};
use laravel::{abort_unless, db, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};

pub use retention::execute as retention;
pub use runtime::{invoke, open};

const APP: &str = "test-cases";
const OWNER: &str = "compasify";
const V1: &str = include_str!("../host/profiles/v1.json");
const V2: &str = include_str!("../host/profiles/v2.json");

// The synchronous compiler cannot yet be forcibly interrupted. Do not
// admit executable packages or run a guest on production builds.
fn validation_environment() -> bool {
    cfg!(all(feature = "wasm-apps", debug_assertions))
        && matches!(std::env::var("APP_ENV").as_deref(), Ok("local" | "testing"))
}

pub fn enabled() -> bool {
    validation_environment() && std::env::var("COMPASIFY_WASM_ENABLED").as_deref() == Ok("true")
}

pub fn any_enabled() -> bool {
    enabled() || super::host::enabled()
}

pub(super) fn test_cases_manifest(m: &AppManifest) -> Option<i64> {
    let db = m.database.as_ref()?;
    let spec = match db.version {
        1 => V1,
        2 => V2,
        _ => return None,
    };
    let mut fixed = AppManifest::parse(spec.as_bytes()).ok()?;
    fixed.version = m.version.clone();
    // Preserve P05's already reviewed, WASM-only packages, never a new
    // capability, ABI or schema under the reserved product id.
    if m.targets.as_slice() == [integration_sdk::app_manifest::Runtime::Wasm] {
        fixed.targets = m.targets.clone();
    }
    (&fixed == m).then_some(i64::from(db.version))
}

/// Profile identity includes extension permissions and both schema snapshots,
/// not just the public application id. Do not execute new host APIs by default.
pub(super) fn profile(pkg: &cpk::Verified) -> Option<i64> {
    let m = &pkg.manifest;
    let v = test_cases_manifest(m)?;
    if pkg.empty_component
        || pkg.panel.as_ref().is_none_or(|p| p.is_empty() || p.len() > 131072)
        || pkg.migrations.len() != v as usize
    {
        return None;
    }
    Some(v)
}

pub(super) async fn scannable(pkg: &cpk::Verified) -> bool {
    if !validation_environment() || profile(pkg).is_none() {
        return false;
    }
    #[cfg(feature = "wasm-apps")]
    return app_runtime_wasm::verify(&pkg.component, &cpk::digest(&pkg.component))
        .await
        .is_ok();
    #[cfg(not(feature = "wasm-apps"))]
    false
}

/// The package worker already holds serialization, app and signer locks and
/// revalidated the requester and the original bytes. Do DDL and catalog write
/// atomically; failure leaves an independent denial in app_package_audit.
pub(super) async fn deploy(
    actor: i64,
    reviewer: i64,
    publisher: &str,
    pkg: &cpk::Verified,
    rollback: bool,
) -> laravel::Result<i64> {
    // These are disjoint, measured profiles. No network permission can
    // accidentally fall through to Test Cases (or run a migration).
    let (app, expected) = if pkg.manifest.outbound.is_empty() {
        (APP, profile(pkg).or_abort(409)?)
    } else {
        abort_unless(super::egress::scannable(pkg).await, 409)?;
        (super::egress::APP, 0i64)
    };
    let version = &pkg.manifest.version;
    let digest = &pkg.digest;
    abort_unless(publisher == OWNER, 409)?;
    db::query!("SET LOCAL lock_timeout='2s'").statement().await?;
    db::query!("SET LOCAL statement_timeout='15s'").statement().await?;
    let existing = db::query!(
        "SELECT r.id FROM app_releases r JOIN app_deployments d ON d.release=r.id
        WHERE r.app={app} AND r.digest={digest} AND r.publisher={publisher} AND r.origin='package'
        AND d.state='ready' AND d.reconciled AND d.schema_version={expected} AND d.kv_version=1"
    )
    .scalar::<i64>()
    .await?;
    abort_unless(!rollback || existing.is_some(), 409)?;
    db::query!("INSERT INTO app_products(app,publisher) VALUES({app},{publisher}) ON CONFLICT DO NOTHING")
        .statement()
        .await?;
    db::query!(
        "SELECT 1::bigint FROM app_products WHERE app={app} AND publisher={publisher} AND NOT dropping FOR UPDATE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    if app == APP {
        schema::migrate(pkg, actor, expected, rollback).await?;
    }
    let release = if let Some(id) = existing {
        id
    } else {
        let definition = json!(pkg.manifest.database).to_string();
        db::query!("INSERT INTO app_schema_contracts(app,schema_version,definition) VALUES({app},{expected},{definition}::text::jsonb)
            ON CONFLICT DO NOTHING").statement().await?;
        db::query!("SELECT schema_version FROM app_schema_contracts WHERE app={app} AND schema_version={expected} AND definition={definition}::text::jsonb")
            .scalar::<i64>().await?.or_abort(409)?;
        let manifest = json!(pkg.manifest).to_string();
        let id=db::query!("INSERT INTO app_releases(app,publisher,origin,runtime,version,digest,manifest,approved_by)
                VALUES({app},{publisher},'package','wasm',{version},{digest},{manifest}::text::jsonb,{reviewer}) RETURNING id")
            .scalar::<i64>().await?.or_abort(409)?;
        db::query!(
            "INSERT INTO app_deployments(release,state,schema_version,kv_version,reconciled)
            VALUES({id},'ready',{expected},1,true)"
        )
        .statement()
        .await?;
        db::query!(
            "INSERT INTO app_deployment_history(release,state,schema_version,kv_version,actor)
            VALUES({id},'ready',{expected},1,{actor})"
        )
        .statement()
        .await?;
        id
    };
    // Offering/distribution, installation, switching and enabling remain
    // distinct operations. Never broaden an existing distribution's audience.
    db::query!("UPDATE app_products SET revision=nextval('app_revision') WHERE app={app}")
        .statement()
        .await?;
    let kind = if rollback { "rollback_verified" } else { "deployed" };
    db::query!(
        "INSERT INTO app_events(app,actor,kind,revision)
        SELECT {app},{actor},{kind},revision FROM app_products WHERE app={app}"
    )
    .statement()
    .await?;
    Ok(release)
}

pub(super) async fn ready(release: i64) -> laravel::Result<()> {
    if let Some((_, version)) = super::host::native(release).await? {
        let (name, actual) = schema::identity().await?;
        abort_unless(actual >= version, 409)?;
        return schema::verify(&name, actual).await;
    }
    let ver = approved_schema(release).await?.or_abort(409)?;
    let (schema, actual) = schema::identity().await?;
    abort_unless(ver >= 1 && actual >= ver, 409)?;
    schema::verify(&schema, actual).await
}

/// Hold the signer and package locks through installation.
pub(super) async fn approved_schema(release: i64) -> laravel::Result<Option<i64>> {
    let scanner = packages::SCANNER;
    let policy = packages::POLICY;
    db::query!(
        "SELECT d.schema_version FROM app_releases r JOIN app_deployments d ON d.release=r.id
        JOIN app_packages p ON p.app=r.app AND p.digest=r.digest AND p.publisher=r.publisher
        JOIN app_signers s ON s.publisher=p.publisher AND s.public_key=p.public_key
        WHERE r.id={release} AND d.state='ready' AND d.reconciled AND p.state='approved'
            AND p.scanner={scanner} AND p.policy={policy} AND NOT s.revoked AND p.manifest=r.manifest
            AND r.origin='package' AND r.runtime='wasm' AND r.app='test-cases' AND r.publisher='compasify'
        FOR SHARE OF p,s"
    )
    .scalar::<i64>()
    .await
}

pub async fn asset(digest: &str) -> laravel::Result<Vec<u8>> {
    abort_unless(any_enabled() && valid_digest(digest), 404)?;
    db::transaction(async |_| {
        catalog::lock(APP).await?;
        let release = db::query!("SELECT id FROM app_releases WHERE app='test-cases' AND digest={digest}")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        ready(release).await?;
        if let Some((reg, _)) = super::host::native(release).await? {
            abort_unless(super::host::enabled(), 404)?;
            return Ok(reg.panel.or_abort(404)?.to_vec());
        }
        abort_unless(enabled(), 404)?;
        let pkg = packages::material(digest).await?;
        abort_unless(profile(&pkg).is_some(), 409)?;
        pkg.panel.or_abort(404)
    })
    .await
}
