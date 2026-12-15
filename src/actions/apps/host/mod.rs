//! SDK host inventory. Discovery records immutable candidates only. An
//! installation never selects the newest crate automatically. The current
//! binary, the reviewed digest AND the catalog release must all agree.
mod adapter;
mod bundled;
pub(super) use adapter::{Artifact, invoke};
pub(super) use bundled::inventory;

use super::{SystemAction, authorize_system, catalog, namespace, wasm};
use crate::services::plugin_registry::native_registry;
use integration_sdk::{
    app_grants::Source,
    app_manifest::{AppManifest, HostSupport, Origin, Release, Runtime, valid_digest},
    app_package as cpk,
};
use laravel::{abort_unless, db, prelude::*};
use native_apps::Registration;
use serde_json::{Value, json};

// This is an operator-built copy of the first-party *source*. Its provenance
// is always self_build; a developer machine cannot mint a CI endorsement.
// Changes to the reserved implementation require a reviewed host pin update.
const TEST_CASES_SHA: &str = "2e8281f63f05f424880041b149deb3ea35745d1293cbce4f40b0fcd62402d12e";

pub fn enabled() -> bool {
    cfg!(debug_assertions)
        && matches!(std::env::var("APP_ENV").as_deref(), Ok("local" | "testing"))
        && std::env::var("COMPASIFY_NATIVE_ENABLED").as_deref() == Ok("true")
        && lookup("test-cases", TEST_CASES_SHA).is_some()
}

fn lookup(app: &str, digest: &str) -> Option<&'static Registration> {
    native_registry().iter().find(|r| r.id == app && r.digest == digest)
}

pub(super) fn pinned(release: &Release) -> bool {
    release.origin == Origin::SelfBuild
        && release.publisher_id == namespace::BUILTIN_PUBLISHER
        && release.manifest.id == "test-cases"
        && release.digest == TEST_CASES_SHA
        && lookup("test-cases", TEST_CASES_SHA)
            .is_some_and(|r| AppManifest::parse(r.manifest.as_bytes()).as_ref() == Ok(&release.manifest))
        && wasm::test_cases_manifest(&release.manifest).is_some()
}

fn describe(r: &Registration) -> laravel::Result<Release> {
    let m = AppManifest::parse(r.manifest.as_bytes()).map_err(|_| laravel::abort(422))?;
    abort_unless(
        m.id == r.id && valid_digest(r.digest) && m.targets.contains(&Runtime::Native),
        422,
    )?;
    let expected = m.database.as_ref().map_or(&[][..], |d| d.migrations.as_slice());
    abort_unless(
        expected.len() == r.migrations.len()
            && expected
                .iter()
                .zip(r.migrations)
                .all(|(declared, data)| declared.digest == cpk::digest(data)),
        422,
    )?;
    abort_unless(
        match r.panel {
            Some(bytes) => {
                m.slot.is_some() && !bytes.is_empty() && bytes.len() <= 131072 && cpk::digest(bytes) == r.panel_digest
            }
            None => m.slot.is_none() && r.panel_digest.is_empty(),
        },
        422,
    )?;
    let release = Release {
        manifest: m,
        digest: r.digest.into(),
        origin: Origin::SelfBuild,
        publisher_id: if r.id == "test-cases" {
            namespace::BUILTIN_PUBLISHER
        } else {
            "local-native"
        }
        .into(),
    };
    // Inventory is not activation support. Unknown rights can be inspected,
    // but no dispatcher/approval is issued without a supported service profile.
    let declared = HostSupport {
        runtimes: [Runtime::Native].into(),
        capabilities: release.manifest.capabilities.iter().copied().collect(),
        issue_panel: true,
    };
    namespace::validate_release(&release, &declared, None).map_err(|_| laravel::abort(409))?;
    Ok(release)
}

pub(super) fn candidate(app: &str) -> Option<Value> {
    let r = native_registry().iter().find(|r| r.id == app)?;
    let release = describe(r).ok()?;
    Some(
        json!({"digest":r.digest,"version":release.manifest.version,"origin":"self_build",
        "capabilities":release.manifest.capabilities,"supported":pinned(&release),"verified":false}),
    )
}

pub(super) fn present(app: &str, digest: &str) -> bool {
    lookup(app, digest)
        .and_then(|r| describe(r).ok())
        .is_some_and(|value| pinned(&value))
}

/// Never import an arbitrary crate from disk. Only the generated static
/// registry can supply a function pointer. Missing binaries remain retained.
pub async fn discover() -> laravel::Result<()> {
    for r in native_registry() {
        let release = describe(r)?;
        let app = r.id;
        let publisher = &release.publisher_id;
        let version = &release.manifest.version;
        let digest = r.digest;
        let definition = json!(release.manifest).to_string();
        let panel = r.panel.map(|_| r.panel_digest);
        db::transaction(async |_| {
            catalog::lock(app).await?;
            namespace::check_new_name(app, &namespace::legacy_names().await?).map_err(|_| laravel::abort(409))?;
            db::query!(
                "SELECT 1::bigint WHERE NOT EXISTS(SELECT 1 FROM app_packages
                WHERE app={app} AND (publisher<>{publisher} OR digest={digest}))"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            db::query!("INSERT INTO app_products(app,publisher) VALUES({app},{publisher}) ON CONFLICT DO NOTHING")
                .statement()
                .await?;
            db::query!("SELECT 1::bigint FROM app_products WHERE app={app} AND publisher={publisher} FOR UPDATE")
                .scalar::<i64>()
                .await?
                .or_abort(409)?;
            let fresh = db::query!(
                "INSERT INTO app_native_builds(app,publisher,version,digest,manifest,panel_sha256)
                VALUES({app},{publisher},{version},{digest},{definition}::text::jsonb,{panel})
                ON CONFLICT DO NOTHING RETURNING 1::bigint"
            )
            .scalar::<i64>()
            .await?;
            if fresh.is_some() {
                db::query!("UPDATE app_products SET revision=nextval('app_revision') WHERE app={app}")
                    .statement()
                    .await?;
            }
            db::query!(
                "SELECT 1::bigint FROM app_native_builds WHERE app={app} AND publisher={publisher}
                AND version={version} AND digest={digest} AND manifest={definition}::text::jsonb
                AND panel_sha256 IS NOT DISTINCT FROM {panel}::text"
            )
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
            Ok(())
        })
        .await?;
    }
    bundled::discover().await
}

/// Called only within the system-management controller's revision-fenced
/// transaction. Approval never runs DDL, offers or installs a release.
pub(super) async fn approve(app: &str, digest: &str, actor: i64) -> laravel::Result<()> {
    let r = lookup(app, digest).or_abort(409)?;
    let release = describe(r)?;
    abort_unless(pinned(&release), 422)?;
    let publisher = &release.publisher_id;
    let expected = wasm::test_cases_manifest(&release.manifest).or_abort(409)?;
    let definition = json!(release.manifest.database).to_string();
    let manifest = json!(release.manifest).to_string();
    let version = &release.manifest.version;
    db::query!("SELECT id FROM users WHERE id={actor} AND is_super_admin AND suspended_at IS NULL AND auth_source<>'agent' FOR SHARE")
        .scalar::<i64>().await?.or_abort(403)?;
    db::query!(
        "SELECT 1::bigint FROM app_native_builds WHERE digest={digest}
        AND app={app} AND publisher={publisher} AND version={version} AND manifest={manifest}::text::jsonb
        AND NOT EXISTS(SELECT 1 FROM app_releases WHERE app={app} AND digest={digest})
        AND NOT EXISTS(SELECT 1 FROM app_packages WHERE app={app} AND (publisher<>{publisher} OR digest={digest}))"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    db::query!(
        "INSERT INTO app_schema_contracts(app,schema_version,definition)
        VALUES({app},{expected},{definition}::text::jsonb) ON CONFLICT DO NOTHING"
    )
    .statement()
    .await?;
    db::query!(
        "SELECT schema_version FROM app_schema_contracts WHERE app={app}
        AND schema_version={expected} AND definition={definition}::text::jsonb"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    let id = db::query!(
        "INSERT INTO app_releases(app,publisher,origin,runtime,version,digest,manifest,approved_by)
            VALUES({app},{publisher},'self','native',{version},{digest},{manifest}::text::jsonb,{actor}) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    db::query!("INSERT INTO app_deployments(release,state) VALUES({id},'approved')")
        .statement()
        .await?;
    db::query!("INSERT INTO app_deployment_history(release,state,actor) VALUES({id},'approved',{actor})")
        .statement()
        .await?;
    Ok(())
}

#[derive(db::FromRow)]
struct Approval {
    id: i64,
    approved_by: i64,
}

/// Invoked only by the successful core migrate command, not server startup.
/// A removed or changed crate cannot deploy an earlier binary's approval.
pub async fn after_migrate() -> laravel::Result<()> {
    discover().await?;
    for r in native_registry() {
        let release = describe(r)?;
        // Local self builds can prepare isolated sample schemas only. Never
        // synthesize a release approver, offer, or production migration.
        super::development::native_schema(&release, r).await?;
        if !pinned(&release) {
            continue;
        }
        let app = r.id;
        let digest = r.digest;
        let expected = wasm::test_cases_manifest(&release.manifest).or_abort(409)?;
        let manifest = json!(release.manifest).to_string();
        db::transaction(async |_|{
            catalog::lock(app).await?;
            db::query!("SET LOCAL lock_timeout='2s'").statement().await?;
            db::query!("SET LOCAL statement_timeout='15s'").statement().await?;
            let approved=db::query!("SELECT r.id,r.approved_by FROM app_releases r JOIN app_products p ON p.app=r.app
                JOIN app_deployments d ON d.release=r.id JOIN app_native_builds n ON n.app=r.app AND n.digest=r.digest
                WHERE r.app={app} AND r.digest={digest} AND r.runtime='native' AND r.origin='self'
                AND r.publisher='compasify' AND r.manifest={manifest}::text::jsonb AND r.manifest=n.manifest
                AND d.state='approved' AND NOT p.dropping FOR UPDATE OF p,d")
                .select_as::<Approval>().await?.into_iter().next();
            let Some(Approval{id,approved_by:actor})=approved else { return Ok(()); };
            let admin=super::current_actor(actor as u64).await?;
            authorize_system(&admin,Source::Cli,SystemAction::Deploy).await?;
            db::query!("SELECT id FROM users WHERE id={actor} AND is_super_admin AND suspended_at IS NULL AND auth_source<>'agent' FOR SHARE")
                .scalar::<i64>().await?.or_abort(403)?;
            wasm::schema::apply_profile(digest,r.migrations,actor,expected,false,true).await?;
            db::query!("UPDATE app_deployments SET state='ready',schema_version={expected},kv_version=1,reconciled=true
                WHERE release={id} AND state='approved' RETURNING release").scalar::<i64>().await?.or_abort(409)?;
            db::query!("INSERT INTO app_deployment_history(release,state,schema_version,kv_version,actor)
                VALUES({id},'ready',{expected},1,{actor})").statement().await?;
            db::query!("UPDATE app_products SET revision=nextval('app_revision') WHERE app={app}").statement().await?;
            db::query!("INSERT INTO app_events(app,actor,kind,revision)
                SELECT {app},{actor},'native_deployed',revision FROM app_products WHERE app={app}").statement().await?;
            Ok(())
        }).await?;
    }
    Ok(())
}

pub(super) async fn native(release: i64) -> laravel::Result<Option<(&'static Registration, i64)>> {
    let runtime = db::query!("SELECT runtime FROM app_releases WHERE id={release} AND app='test-cases'")
        .scalar::<String>()
        .await?
        .or_abort(409)?;
    if runtime == "wasm" {
        return Ok(None);
    }
    let digest = db::query!(
        "SELECT r.digest FROM app_releases r JOIN app_deployments d ON d.release=r.id
        JOIN app_native_builds n ON n.app=r.app AND n.digest=r.digest AND n.publisher=r.publisher
        WHERE r.id={release} AND r.app='test-cases' AND r.publisher='compasify'
        AND r.runtime='native' AND r.origin='self' AND r.manifest=n.manifest
        AND d.state='ready' AND d.reconciled AND d.kv_version=1
        AND d.schema_version=(r.manifest->'database'->>'version')::bigint"
    )
    .scalar::<String>()
    .await?
    .or_abort(409)?;
    let r = lookup("test-cases", &digest).or_abort(409)?;
    let approved = describe(r)?;
    abort_unless(pinned(&approved), 409)?;
    Ok(Some((r, wasm::test_cases_manifest(&approved.manifest).or_abort(409)?)))
}

pub(super) async fn enabled_for(release: i64) -> laravel::Result<bool> {
    Ok(if native(release).await?.is_some() {
        enabled()
    } else {
        wasm::enabled()
    })
}
