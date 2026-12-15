use super::super::egress;
use super::*;
use store::{Audit, Entry};

pub(super) fn key(app: &str, version: &str, publisher: &str, digest: &str) -> String {
    format!("app-releases/{publisher}/{app}/{version}/{digest}.cpk")
}

fn compatible_history(candidate: &AppManifest, other: &AppManifest) -> bool {
    // Compare semver numerically, never by insertion order. Rechecking a
    // rollback target only requires the common immutable history, not future
    // migrations from the newer release.
    let version = |s: &str| s.split('.').map(str::parse::<u32>).collect::<Result<Vec<_>, _>>();
    let (Ok(a), Ok(b)) = (version(&candidate.version), version(&other.version)) else {
        return false;
    };
    let (newer, older) = if a >= b { (candidate, other) } else { (other, candidate) };
    newer.contract == older.contract
        && older.database.as_ref().is_none_or(|db| {
            newer
                .database
                .as_ref()
                .is_some_and(|next| next.migrations.starts_with(&db.migrations))
        })
}

async fn policy(package: &cpk::Verified, publisher: &str) -> laravel::Result<()> {
    let m = &package.manifest;
    let app = &m.id;
    let version = &m.version;
    let digest = &package.digest;
    let mut declared = HostSupport {
        runtimes: [Runtime::Wasm].into(),
        capabilities: [
            Capability::IssueRead,
            Capability::IssueWrite,
            Capability::DatabaseRead,
            Capability::DatabaseWrite,
        ]
        .into(),
        issue_panel: true,
    };
    if !m.outbound.is_empty() || app == egress::APP {
        // Quarantine is intentionally weaker than approval. Let the system
        // reviewer inspect the requested HTTPS destinations while disabled.
        abort_unless(
            publisher == "compasify"
                && app == egress::APP
                && !m.outbound.is_empty()
                && m.capabilities.as_slice() == [Capability::HttpOutbound]
                && m.slot.is_none(),
            422,
        )?;
        declared.capabilities.insert(Capability::HttpOutbound);
    }
    let release = Release {
        manifest: m.clone(),
        digest: package.digest.clone(),
        publisher_id: publisher.into(),
        origin: Origin::ReviewedPackage,
    };
    // A review allowlist is not execution support. Never admit sync providers,
    // legacy names or an identifier already controlled by another publisher.
    abort_unless(!namespace::SYNC_IDS.contains(&app.as_str()), 422)?;
    if m.capabilities.contains(&Capability::IssueWrite) {
        abort_unless(
            app == "test-cases" && super::super::wasm::profile(package).is_some(),
            422,
        )?;
    }
    namespace::validate_release(&release, &declared, None).map_err(|_| laravel::abort(422))?;
    namespace::check_new_name(app, &namespace::legacy_names().await?).map_err(|_| laravel::abort(409))?;
    let conflict = db::query!(
        "SELECT
        EXISTS(SELECT 1 FROM app_products WHERE app={app} AND (publisher<>{publisher} OR dropping))
        OR EXISTS(SELECT 1 FROM app_packages WHERE app={app} AND publisher<>{publisher})
        OR EXISTS(SELECT 1 FROM app_releases WHERE app={app} AND version={version} AND ((origin='package' AND digest<>{digest}) OR
            (origin<>'package' AND NOT (app='test-cases' AND publisher={publisher} AND runtime='native'
                AND origin='self' AND EXISTS(SELECT 1 FROM app_native_builds n WHERE n.digest=app_releases.digest
                AND n.app=app_releases.app AND n.publisher=app_releases.publisher)))))"
    )
    .scalar::<bool>()
    .await?;
    abort_unless(conflict == Some(false), 409)?;
    #[derive(db::FromRow)]
    struct Prior {
        definition: String,
    }
    for item in db::query!(
        "SELECT manifest::text AS definition FROM app_releases WHERE app={app}
        UNION ALL SELECT manifest::text FROM app_packages WHERE app={app} AND state='approved' AND version<>{version}"
    )
    .select_as::<Prior>()
    .await?
    {
        let old: AppManifest = serde_json::from_str(&item.definition).map_err(|_| laravel::abort(409))?;
        abort_unless(compatible_history(m, &old), 409)?;
    }
    Ok(())
}

pub(super) async fn check(entry: &Entry) -> laravel::Result<Option<cpk::Verified>> {
    abort_unless(
        entry.channel == CHANNEL
            && store::publisher(&entry.public_key).await? == entry.publisher
            && entry.storage_key == key(&entry.app, &entry.version, &entry.publisher, &entry.digest),
        409,
    )?;
    let Some(bytes) = storage::load(&entry.disk, &entry.storage_key, &entry.digest).await? else {
        return Ok(None);
    };
    let verified = match cpk::verify(&bytes) {
        Ok(verified) => verified,
        Err(cpk::PackageError::Signature) => return Ok(None),
        Err(_) => return Err(laravel::abort(409)),
    };
    abort_unless(
        verified.public_key == entry.public_key
            && verified.manifest == entry.manifest
            && verified.manifest.id == entry.app
            && verified.manifest.version == entry.version,
        409,
    )?;
    policy(&verified, &entry.publisher).await?;
    Ok(Some(verified))
}

async fn integrity_denial(digest: &str, log: &mut Audit) -> laravel::Result<Value> {
    db::query!(
        "UPDATE app_packages SET state='revoked',reason='verification_failed',reviewer=NULL,
        requested_by=NULL,updated_at=now() WHERE digest={digest}"
    )
    .statement()
    .await?;
    log.reason = "verification_failed".into();
    Ok(json!({"ok":false}))
}

async fn check_capacity() -> laravel::Result<()> {
    let pending = db::query!("SELECT count(*) FROM app_packages WHERE state IN ('pending','scanned')")
        .scalar::<i64>()
        .await?;
    abort_unless(pending.is_some_and(|n| n < 32), 429)
}

pub(super) async fn intake(
    actor: i64,
    verified: cpk::Verified,
    raw: Vec<u8>,
    log: &mut Audit,
) -> laravel::Result<Value> {
    let app = &verified.manifest.id;
    let version = &verified.manifest.version;
    let digest = &verified.digest;
    let public_key = &verified.public_key;
    log.app = Some(app.clone());
    log.version = Some(version.clone());
    log.digest = Some(digest.clone());
    log.public_key = Some(public_key.clone());
    store::serialize().await?;
    store::lock(app).await?;
    let publisher = store::publisher(public_key).await?;
    log.publisher = Some(publisher.clone());
    if let Some(existing) = store::find(app, version).await? {
        abort_unless(
            existing.digest == *digest && !matches!(existing.state.as_str(), "rejected" | "revoked"),
            409,
        )?;
        if check(&existing).await?.is_none() {
            return integrity_denial(digest, log).await;
        }
        log.reason = "duplicate".into();
        return Ok(json!({"ok":true,"state":existing.state,"digest":format!("sha256:{digest}")}));
    }
    policy(&verified, &publisher).await?;
    check_capacity().await?;
    let storage_key = key(app, version, &publisher, digest);
    let disk = storage::save(&storage_key, digest, &raw).await?;
    let manifest = json!(verified.manifest).to_string();
    let channel = CHANNEL;
    let policy = POLICY;
    let scanner = egress::scanner(&verified.manifest);
    db::query!(
        "INSERT INTO app_packages(app,version,digest,publisher,public_key,manifest,uploader,
        state,reason,scanner,policy,channel,storage_key,disk,requested_by)
        VALUES({app},{version},{digest},{publisher},{public_key},{manifest}::text::jsonb,{actor},
            'pending','scan_requested',{scanner},{policy},{channel},{storage_key},{disk},{actor})"
    )
    .statement()
    .await?;
    run(actor, app, version, digest, log).await
}

async fn run(actor: i64, app: &str, version: &str, digest: &str, log: &mut Audit) -> laravel::Result<Value> {
    let job = ScanPackage {
        actor,
        app: app.into(),
        version: version.into(),
        digest: digest.into(),
    };
    Box::pin(job.handle()).await?;
    let entry = store::find(app, version).await?.or_abort(409)?;
    log.reason = entry.reason;
    Ok(json!({"ok":true,"state":entry.state,"digest":format!("sha256:{digest}")}))
}

pub(super) async fn scan_locked(job: &ScanPackage, audit: &mut Audit) -> laravel::Result<()> {
    let ScanPackage {
        app,
        version,
        digest,
        actor,
    } = job;
    store::lock(app).await?;
    let row = store::find(app, version).await?.or_abort(404)?;
    abort_unless(
        row.digest == *digest && row.requested_by == Some(*actor) && row.state == "pending",
        409,
    )?;
    audit.publisher = Some(row.publisher.clone());
    audit.public_key = Some(row.public_key.clone());
    let verified = check(&row).await?.or_abort(409)?;
    let (state, reason) = if !verified.manifest.outbound.is_empty() && !egress::scannable(&verified).await {
        ("pending", "http_unsupported")
    } else if !verified.manifest.outbound.is_empty()
        || verified.empty_component
        || super::super::wasm::scannable(&verified).await
    {
        ("scanned", "awaiting_review")
    } else {
        ("pending", "validator_unavailable")
    };
    let scanner = egress::scanner(&verified.manifest);
    let policy = POLICY;
    db::query!(
        "UPDATE app_packages SET state={state},reason={reason},scanner={scanner},policy={policy},
        requested_by=NULL,updated_at=now() WHERE digest={digest}"
    )
    .statement()
    .await?;
    audit.reason = reason.into();
    Ok(())
}

pub(super) async fn decide(
    actor: i64,
    app: &str,
    version: &str,
    digest: &str,
    log: &mut Audit,
    rejection: Option<&str>,
) -> laravel::Result<Value> {
    store::serialize().await?;
    store::lock(app).await?;
    let row = store::find(app, version).await?.or_abort(404)?;
    abort_unless(
        digest == row.digest && !matches!(row.state.as_str(), "revoked" | "rejected"),
        409,
    )?;
    log.publisher = Some(row.publisher.clone());
    log.public_key = Some(row.public_key.clone());
    if let Some(reason) = rejection {
        abort_unless(matches!(row.state.as_str(), "scanned" | "pending"), 409)?;
        db::query!(
            "UPDATE app_packages SET state='rejected',reason={reason},reviewer={actor},requested_by=NULL,
            updated_at=now() WHERE digest={digest}"
        )
        .statement()
        .await?;
        log.reason = reason.into();
        return Ok(json!({"ok":true,"state":"rejected"}));
    }
    let Some(checked) = check(&row).await? else {
        return integrity_denial(digest, log).await;
    };
    if log.action == "rescan" {
        if row.state == "approved" {
            check_capacity().await?;
        }
        db::query!(
            "UPDATE app_packages SET state='pending',reason='scan_requested',reviewer=NULL,
            requested_by={actor},updated_at=now() WHERE digest={digest}"
        )
        .statement()
        .await?;
        return run(actor, app, version, digest, log).await;
    }
    abort_unless(
        (if !checked.manifest.outbound.is_empty() {
            egress::scannable(&checked).await
        } else {
            checked.empty_component || super::super::wasm::scannable(&checked).await
        }) && row.scanner == egress::scanner(&checked.manifest)
            && row.policy == POLICY,
        409,
    )?;
    if log.action == "approve" {
        abort_unless(row.state == "scanned", 409)?;
        let reason = if checked.empty_component {
            "runtime_unavailable"
        } else {
            "ready_to_deploy"
        };
        db::query!(
            "UPDATE app_packages SET state='approved',reason={reason},reviewer={actor},
            updated_at=now() WHERE digest={digest}"
        )
        .statement()
        .await?;
        log.reason = reason.into();
        return Ok(json!({"ok":true,"state":"approved"}));
    }
    // Empty review fixtures never reach the deployer. Validating a real
    // Component does not itself enable execution on any installation.
    abort_unless(row.state == "approved" && !checked.empty_component, 409)?;
    let reviewer = row.reviewer.or_abort(409)?;
    let release = Box::pin(super::super::wasm::deploy(
        actor,
        reviewer,
        &row.publisher,
        &checked,
        log.action == "rollback",
    ))
    .await?;
    log.reason = "deployed".into();
    db::query!("UPDATE app_packages SET reason='deployed',updated_at=now() WHERE digest={digest}")
        .statement()
        .await?;
    Ok(json!({"ok":true,"release":release,"state":"approved"}))
}
