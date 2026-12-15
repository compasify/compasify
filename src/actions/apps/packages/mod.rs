//! Shared intake, verification and private review. These records are not
//! executable releases; the runtime owns its own future admission gate.
mod cleanup;

/// The caller verifies this deployment and holds the app/signer locks.
pub(super) async fn material(digest: &str) -> laravel::Result<cpk::Verified> {
    material_for("test-cases", digest).await
}

pub(super) async fn material_for(app: &str, digest: &str) -> laravel::Result<cpk::Verified> {
    let version = db::query!(
        "SELECT version FROM app_packages WHERE app={app} AND digest={digest}
        AND state='approved' AND channel='private' AND reviewer IS NOT NULL"
    )
    .scalar::<String>()
    .await?
    .or_abort(404)?;
    let entry = store::find(app, &version).await?.or_abort(404)?;
    abort_unless(entry.digest == digest, 409)?;
    review::check(&entry).await?.or_abort(409)
}
mod review;
mod store;
use super::{SystemAction, authorize_system, catalog, namespace};
use crate::{jobs::scan_package::ScanPackage, models::User, services::file_storage::packages as storage};
use base64::{Engine, engine::general_purpose::STANDARD};
use integration_sdk::{
    app_grants::Source,
    app_manifest::{AppManifest, Capability, HostSupport, Origin, Release, Runtime, canonical_id, valid_digest},
    app_package as cpk,
};
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const CHANNEL: &str = "private";
pub(super) const POLICY: &str = "private-review-v1";
pub(super) const SCANNER: &str = "cpk1-component-v2";

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    List {},
    Show {
        app: String,
        version: String,
    },
    Trust {
        publisher: String,
        public_key: String,
        verified: bool,
    },
    Revoke {
        public_key: String,
    },
    Import {
        cpk: String,
    },
    Rescan {
        app: String,
        version: String,
        digest: String,
    },
    Approve {
        app: String,
        version: String,
        digest: String,
    },
    Reject {
        app: String,
        version: String,
        digest: String,
        reason: String,
    },
    Deploy {
        app: String,
        version: String,
        digest: String,
    },
    Rollback {
        app: String,
        version: String,
        digest: String,
    },
    Withdraw {
        app: String,
    },
    InstallSystem {
        app: String,
        required: bool,
        auto_enable: bool,
    },
    UninstallSystem {
        app: String,
        uninstall: bool,
    },
    Sync {},
    InvalidSync {},
    InvalidImport {},
}

/// Pin the actor row through the transaction, not just the HTTP session.
/// The queue and CLI cannot replace a suspended requester with a service user.
async fn lock_actor(id: i64) -> laravel::Result<()> {
    db::query!(
        "SELECT id FROM users WHERE id={id} AND is_super_admin AND suspended_at IS NULL
        AND auth_source<>'agent' FOR SHARE"
    )
    .scalar::<i64>()
    .await?
    .or_abort(403)?;
    Ok(())
}

pub async fn authorize_cli(email: &str) -> laravel::Result<User> {
    let user = User::first_where(User::email.eq(email)).await?.or_abort(403)?;
    authorize_system(&user, Source::Cli, SystemAction::Upload).await?;
    Ok(user)
}

pub async fn execute(user: &User, source: Source, input: Value) -> laravel::Result<Value> {
    execute_inner(user, source, input, None).await
}

/// The PAT boundary can import only. Keep its credential lock within the
/// original admission transaction, so a denied scan can persist its audit.
pub async fn publish(user: &User, hash: &str, cpk: String) -> laravel::Result<Value> {
    execute_inner(user, Source::Cli, json!({"action":"import","cpk":cpk}), Some(hash)).await
}

async fn execute_inner(user: &User, source: Source, input: Value, token: Option<&str>) -> laravel::Result<Value> {
    let actor = user.id as i64;
    let mut log = store::Audit::new(actor, source, &input);
    let result = db::transaction(async |_| {
        abort_unless(matches!(source, Source::Session | Source::Cli), 403)?;
        lock_actor(actor).await?;
        authorize_system(user, source, SystemAction::Upload).await?;
        let action: Action = serde_json::from_value(input).map_err(|_| laravel::abort(422))?;
        if let Some(hash) = token {
            abort_unless(matches!(&action, Action::Import { .. }), 403)?;
            super::development::credential(user, hash).await?;
        }
        let mut result = Box::pin(route(user, source, action, &mut log)).await?;
        if token.is_some() && result["ok"] == true {
            result["app"] = json!(&log.app);
            result["version"] = json!(&log.version);
            result["review_url"] = json!("/admin/system-apps");
        }
        log.record(if result["ok"] == false { "denied" } else { "ok" }).await?;
        Ok(result)
    })
    .await;
    if result.is_err() {
        log.record("denied").await?;
    }
    match result {
        Ok(value) if value["ok"] == false => Err(laravel::abort(409)),
        other => other,
    }
}

async fn route(user: &User, source: Source, action: Action, log: &mut store::Audit) -> laravel::Result<Value> {
    use Action::*;
    let actor = user.id as i64;
    if source != Source::Cli
        && matches!(
            &action,
            Withdraw { .. }
                | InstallSystem { .. }
                | UninstallSystem { .. }
                | Sync {}
                | InvalidSync {}
                | InvalidImport {}
        )
    {
        return Err(laravel::abort(403));
    }
    match action {
        List {} => return store::list().await,
        Show { app, version } => return store::show(&app, &version).await,
        Sync {} => Box::pin(cleanup::reconcile(actor)).await?,
        InvalidSync {} => {
            return Err(laravel::abort_with(
                422,
                "Package synchronization incomplete; inspect the inbox and per-file results.",
            ));
        }
        InvalidImport {} => return Err(laravel::abort_with(422, "Invalid or unreadable signed package.")),
        Trust {
            publisher,
            public_key,
            verified,
        } => {
            abort_unless(
                verified && canonical_id(&publisher).as_ref() == Ok(&publisher) && cpk::valid_public_key(&public_key),
                422,
            )?;
            db::query!(
                "INSERT INTO app_publishers(publisher,verified_by) VALUES({publisher},{actor}) ON CONFLICT DO NOTHING"
            )
            .statement()
            .await?;
            db::query!(
                "INSERT INTO app_signers(publisher,public_key,verified_by)
                VALUES({publisher},{public_key},{actor}) ON CONFLICT DO NOTHING"
            )
            .statement()
            .await?;
            abort_unless(store::publisher(&public_key).await? == publisher, 409)?;
        }
        Revoke { public_key } => {
            abort_unless(valid_digest(&public_key), 422)?;
            store::serialize().await?;
            log.publisher = db::query!(
                "UPDATE app_signers SET revoked=true WHERE public_key={public_key} AND NOT revoked RETURNING publisher"
            )
            .scalar::<String>()
            .await?;
            abort_unless(log.publisher.is_some(), 409)?;
            db::query!(
                "UPDATE app_packages SET state='revoked',reason='key_revoked',reviewer=NULL,updated_at=now()
                WHERE public_key={public_key} AND state NOT IN ('rejected','revoked')"
            )
            .statement()
            .await?;
        }
        Import { cpk } => {
            abort_unless(cpk.len() <= cpk::MAX_BYTES.div_ceil(3) * 4, 413)?;
            let raw = STANDARD.decode(cpk).map_err(|_| laravel::abort(422))?;
            let verified = cpk::verify(&raw).map_err(|_| laravel::abort(422))?;
            return Box::pin(review::intake(actor, verified, raw, log)).await;
        }
        Rescan { app, version, digest }
        | Approve { app, version, digest }
        | Deploy { app, version, digest }
        | Rollback { app, version, digest } => {
            let hash = store::hash(&digest)?;
            return Box::pin(review::decide(actor, &app, &version, hash, log, None)).await;
        }
        Reject {
            app,
            version,
            digest,
            reason,
        } => {
            abort_unless(
                !reason.trim().is_empty() && reason.len() <= 256 && !reason.chars().any(char::is_control),
                422,
            )?;
            return Box::pin(review::decide(
                actor,
                &app,
                &version,
                store::hash(&digest)?,
                log,
                Some(&reason),
            ))
            .await;
        }
        Withdraw { app } => policy(user, &app, catalog::Control::Withdraw {}).await?,
        InstallSystem {
            app,
            required,
            auto_enable,
        } => {
            let grants = if auto_enable {
                let raw = db::query!(
                    "SELECT (r.manifest->'capabilities')::text FROM app_products p
                    JOIN app_releases r ON r.id=p.offered WHERE p.app={app} AND p.distributing"
                )
                .scalar::<String>()
                .await?
                .or_abort(409)?;
                serde_json::from_str(&raw).map_err(|_| laravel::abort(409))?
            } else {
                Default::default()
            };
            policy(
                user,
                &app,
                catalog::Control::Policy {
                    required,
                    auto_enable,
                    defaults: json!({}),
                    grants,
                },
            )
            .await?;
        }
        UninstallSystem { app, uninstall } => policy(user, &app, catalog::Control::RemovePolicy { uninstall }).await?,
    }
    Ok(json!({"ok":true}))
}

async fn policy(user: &User, app: &str, change: catalog::Control) -> laravel::Result<()> {
    let revision = db::query!("SELECT revision FROM app_products WHERE app={app}")
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
    Box::pin(catalog::system(
        user,
        catalog::SystemCommand {
            app: app.into(),
            revision,
            change,
        },
    ))
    .await
}

pub async fn scan(job: ScanPackage) -> laravel::Result<()> {
    let mut audit = store::Audit::new(
        job.actor,
        Source::Worker,
        &json!({
            "action":"scan","app":job.app,"version":job.version,"digest":format!("sha256:{}",job.digest)
        }),
    );
    let result = db::transaction(async |_| {
        lock_actor(job.actor).await?;
        store::serialize().await?;
        Box::pin(review::scan_locked(&job, &mut audit)).await?;
        audit.record("ok").await
    })
    .await;
    if result.is_err() {
        audit.record("denied").await?;
    }
    result
}

pub async fn check_node() -> laravel::Result<()> {
    let _ = storage::configured().await?;
    #[derive(db::FromRow)]
    struct Entry {
        disk: String,
        storage_key: String,
        digest: String,
    }
    for row in db::query!(
        "SELECT p.disk,p.storage_key,p.digest FROM app_packages p
        JOIN app_releases r ON r.app=p.app AND r.digest=p.digest AND r.origin='package'
        JOIN app_deployments d ON d.release=r.id WHERE d.state='ready'"
    )
    .select_as::<Entry>()
    .await?
    {
        storage::load(&row.disk, &row.storage_key, &row.digest)
            .await
            .ok()
            .flatten()
            .ok_or_else(|| {
                laravel::Error::msg("Cannot verify a deployed app package on this node. Check shared package storage.")
            })?;
    }
    Ok(())
}
