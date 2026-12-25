//! Non-promotable local scratch space. No product, offer, release, installed
//! plugin, run permit, signer, or release schema is created by these methods.
mod schema;
mod session;

use super::{SystemAction, authorize_system, namespace, wasm};
use crate::models::User;
use base64::{Engine, engine::general_purpose::STANDARD};
use integration_sdk::{
    app_grants::Source,
    app_manifest::{AppManifest, Capability, Origin, Release, valid_digest},
    app_package as cpk,
};
use laravel::{abort_unless, db, prelude::*};
use serde::Deserialize;
use serde_json::{Value, json};
pub use session::{asset, install, preview};

const MAX_CPK: usize = cpk::MAX_BYTES.div_ceil(3) * 4;

pub fn available() -> bool {
    cfg!(debug_assertions) && matches!(std::env::var("APP_ENV").as_deref(), Ok("local" | "testing"))
}

pub async fn configured() -> laravel::Result<bool> {
    db::query!("SELECT enabled FROM app_development_settings WHERE singleton")
        .scalar::<bool>()
        .await?
        .or_abort(409)
}

async fn audit(
    actor: i64,
    org: Option<i64>,
    app: Option<&str>,
    digest: Option<&str>,
    kind: &str,
) -> laravel::Result<()> {
    db::query!("INSERT INTO app_dev_audit(actor,org,app,digest,kind) VALUES({actor},{org},{app},{digest},{kind})")
        .statement()
        .await?;
    Ok(())
}

async fn admin(user: &User) -> laravel::Result<i64> {
    authorize_system(user, Source::Cli, SystemAction::Upload).await?;
    let id = user.id as i64;
    db::query!("SELECT id FROM users WHERE id={id} AND is_super_admin AND suspended_at IS NULL AND auth_source<>'agent' FOR SHARE")
        .scalar::<i64>().await?.or_abort(403)
}

pub(super) async fn credential(user: &User, hash: &str) -> laravel::Result<i64> {
    let actor = admin(user).await?;
    db::query!(
        "SELECT id FROM personal_api_tokens
        WHERE user_id={actor} AND token_hash={hash} AND disabled_at IS NULL AND (expires_at IS NULL OR expires_at>clock_timestamp())
        AND project_ids IS NULL AND scopes @> '[\"system:apps\"]'::jsonb FOR SHARE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    Ok(actor)
}

pub async fn configure(user: &User, on: bool) -> laravel::Result<()> {
    db::transaction(async |_| {
        let actor = admin(user).await?;
        abort_unless(!on || available(), 403)?;
        let previous = db::query!("SELECT enabled FROM app_development_settings WHERE singleton FOR UPDATE")
            .scalar::<bool>()
            .await?
            .or_abort(409)?;
        if previous == on {
            return Ok(());
        }
        db::query!(
            "UPDATE app_development_settings SET enabled={on},changed_by={actor},
            revision=nextval('app_revision') WHERE singleton"
        )
        .statement()
        .await?;
        // Re-enabling this setting is not permission to re-install an old build.
        db::query!("UPDATE app_dev_packages SET installed=false,revision=nextval('app_revision') WHERE installed")
            .statement()
            .await?;
        db::query!("DELETE FROM app_dev_frames").statement().await?;
        audit(actor, None, None, None, if on { "allow" } else { "deny" }).await
    })
    .await
}

async fn epoch() -> laravel::Result<i64> {
    abort_unless(wasm::enabled(), 403)?;
    db::query!("SELECT revision FROM app_development_settings WHERE singleton AND enabled FOR SHARE")
        .scalar::<i64>()
        .await?
        .or_abort(403)
}

fn starter(m: &AppManifest) -> bool {
    use Capability::*;
    !namespace::reserved(&m.id)
        && m.contract.entry == "run"
        && m.contract.input == "starter-command-v1"
        && m.contract.output == "starter-result-v1"
        && m.config.is_empty()
        && m.secrets.is_empty()
        && m.outbound.is_empty()
        && m.capabilities.contains(&IssueRead)
        && m.capabilities
            .iter()
            .all(|c| matches!(c, IssueRead | DatabaseRead | DatabaseWrite))
        && m.database.as_ref().is_none_or(|db| {
            db.sdk_version == 1
                && db.version == 1
                && m.capabilities.contains(&DatabaseRead)
                && m.capabilities.contains(&DatabaseWrite)
                && schema::starter(db)
        })
}

fn parse(archive: &str) -> laravel::Result<cpk::Development> {
    abort_unless(archive.len() <= MAX_CPK, 413)?;
    let bytes = STANDARD.decode(archive).map_err(|_| laravel::abort(422))?;
    let package = cpk::development(&bytes).map_err(|_| laravel::abort(422))?;
    abort_unless(
        starter(&package.manifest) && package.panel.as_ref().is_none_or(|p| p.len() <= 131072),
        422,
    )?;
    Ok(package)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload {
    organization_id: i64,
    version: String,
    cpk: String,
    reset_data: bool,
}

fn number(version: &str, base: &str) -> Option<i64> {
    let suffix = version.strip_prefix(base)?.strip_prefix("-dev.")?;
    let value = suffix.parse::<i64>().ok()?;
    (value > 0 && suffix == value.to_string()).then_some(value)
}

#[cfg(feature = "wasm-apps")]
async fn validate(component: &[u8]) -> laravel::Result<()> {
    app_runtime_wasm::verify(component, &cpk::digest(component))
        .await
        .map_err(|_| laravel::abort(422))
}
#[cfg(not(feature = "wasm-apps"))]
async fn validate(_: &[u8]) -> laravel::Result<()> {
    Err(laravel::abort(403))
}

pub async fn upload(user: &User, hash: &str, input: Value) -> laravel::Result<Value> {
    db::transaction(async |_|{
        let actor=credential(user,hash).await?;
        abort_unless(wasm::enabled(),403)?;
        // Also fence the first insert and the global scratch space budget.
        db::query!("SET LOCAL lock_timeout='2s'").statement().await?;
        db::query!("SET LOCAL statement_timeout='10s'").statement().await?;
        let generation=db::query!("SELECT revision FROM app_development_settings WHERE singleton AND enabled FOR UPDATE")
            .scalar::<i64>().await?.or_abort(403)?;
        let Upload{organization_id:org,version,cpk:archive,reset_data}=serde_json::from_value(input).map_err(|_|laravel::abort(422))?;
        abort_unless((1..=9_007_199_254_740_991).contains(&org),422)?;
        db::query!("SELECT id FROM organizations WHERE id={org} FOR SHARE").scalar::<i64>().await?.or_abort(404)?;
        let package=parse(&archive)?;
        let app=&package.manifest.id;
        let digest=&package.digest;
        let serial=number(&version,&package.manifest.version).or_abort(422)?;
        namespace::check_new_name(app,&namespace::legacy_names().await?).map_err(|_|laravel::abort(409))?;
        let prev=db::query!("SELECT serial FROM app_dev_packages WHERE app={app} AND org={org} FOR UPDATE")
            .scalar::<i64>().await?;
        if let Some(n)=prev{abort_unless(serial>n,409)?;}else{
            db::query!("SELECT 1::bigint WHERE (SELECT count(*) FROM app_dev_packages)<32")
                .scalar::<i64>().await?.or_abort(429)?;
        }
        validate(&package.component).await?;
        schema::prepare(org,&package.manifest,reset_data).await?;
        let panel=package.panel.is_some();
        db::query!("INSERT INTO app_dev_packages(app,org,version,serial,actor,epoch,digest,archive,has_panel)
            VALUES({app},{org},{version},{serial},{actor},{generation},{digest},{archive},{panel})
            ON CONFLICT(app,org) DO UPDATE SET revision=nextval('app_revision'),
              installed=(app_dev_packages.installed AND app_dev_packages.epoch=excluded.epoch AND app_dev_packages.actor=excluded.actor
                AND app_dev_packages.has_panel=excluded.has_panel AND NOT {reset_data}),
              digest=excluded.digest,version=excluded.version,serial=excluded.serial,
              epoch=excluded.epoch,archive=excluded.archive,actor=excluded.actor,has_panel=excluded.has_panel")
            .statement().await?;
        db::query!("DELETE FROM app_dev_frames WHERE org={org} AND app={app}").statement().await?;
        audit(actor,Some(org),Some(app),Some(digest),if reset_data{"reset"}else{"uploaded"}).await?;
        Ok(json!({"ok":true,"app":app,"version":version,"digest":format!("sha256:{digest}"),
            "state":"dev","review_url":"/admin/system-apps"}))
    }).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forget {
    app: String,
    organization_id: i64,
    digest: String,
}

/// Explicitly release one inactive scratch slot. No schema is affected:
/// data reset remains a distinct, consented operation on a replacement build.
pub async fn forget(user: &User, hash: &str, input: Value) -> laravel::Result<()> {
    let Forget {
        app,
        organization_id: org,
        digest,
    } = serde_json::from_value(input).map_err(|_| laravel::abort(422))?;
    let expected = digest
        .strip_prefix("sha256:")
        .filter(|s| valid_digest(s))
        .or_abort(422)?;
    db::transaction(async |_| {
        let actor = credential(user, hash).await?;
        abort_unless(available() && org > 0, 403)?;
        db::query!("SELECT revision FROM app_development_settings WHERE singleton FOR UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(409)?;
        db::query!(
            "DELETE FROM app_dev_packages WHERE org={org} AND app={app} AND digest={expected} AND NOT installed
            RETURNING revision"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        audit(actor, Some(org), Some(&app), Some(expected), "forgotten").await
    })
    .await
}

pub(super) async fn catalog(org: i64) -> laravel::Result<Value> {
    if !wasm::enabled() || !configured().await? {
        return Ok(Value::Null);
    }
    let rows = db::query!(
        "SELECT COALESCE(json_agg(x),'[]')::text FROM (
        SELECT d.app,d.version,d.digest,d.org AS organization_id,d.installed,d.revision,d.has_panel
        FROM app_dev_packages d JOIN app_development_settings s ON s.singleton AND s.enabled AND d.epoch=s.revision
        JOIN users u ON u.id=d.actor AND u.is_super_admin AND u.suspended_at IS NULL AND u.auth_source<>'agent'
        WHERE d.org={org} ORDER BY d.app) x"
    )
    .scalar::<String>()
    .await?
    .or_abort(409)?;
    serde_json::from_str(&rows).map_err(|_| laravel::abort(409))
}

/// Only linked, validated native build metadata can reach this path. The
/// scratch area has no execution or publication right in app_releases.
pub(super) async fn native_schema(release: &Release, registration: &native_apps::Registration) -> laravel::Result<()> {
    let m = &release.manifest;
    if !available()
        || release.origin != Origin::SelfBuild
        || m.database.is_none()
        || !(starter(m) || super::host::pinned(release))
    {
        return Ok(());
    }
    db::transaction(async |_|{
        let actor=db::query!("SELECT changed_by FROM app_development_settings WHERE singleton AND enabled AND changed_by IS NOT NULL FOR SHARE")
            .scalar::<i64>().await?;
        let Some(actor)=actor else{return Ok(());};
        if db::query!("SELECT id FROM users WHERE id={actor} AND is_super_admin AND suspended_at IS NULL AND auth_source<>'agent' FOR SHARE")
            .scalar::<i64>().await?.is_none(){return Ok(());}
        let app=&m.id;
        super::catalog::lock(app).await?;
        schema::prepare(0,m,false).await?;
        audit(actor,None,Some(app),Some(registration.digest),"native_schema").await
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn development_versions_are_canonical_separate_envelopes() {
        assert_eq!(number("1.0.0-dev.42", "1.0.0"), Some(42));
        for v in ["1.0.0", "1.0.0-dev.0", "2.0.0-dev.1", "1.0.0-dev.01", "1.0.0-dev.+1"] {
            assert_eq!(number(v, "1.0.0"), None);
        }
    }
}
