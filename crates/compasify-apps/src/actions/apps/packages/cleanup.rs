//! Recover only our own abandoned handoffs, never the inbox. A real release
//! or a review record (even if rejected) protects the entire original.
use super::*;
use laravel::stream::StreamExt;

pub(super) async fn reconcile(actor: i64) -> laravel::Result<()> {
    store::serialize().await?;
    let (_, disk) = storage::configured().await?;
    let staging = storage::staging_dir().await?;
    let prefix = format!("{staging}/");
    let mut tickets = disk.files(&staging).take(16);
    while let Some(ticket) = tickets.next().await {
        let path = ticket?;
        let Some(id) = path.strip_prefix(prefix.as_str()).and_then(|s| s.strip_suffix(".tmp")) else {
            continue;
        };
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            continue;
        }
        let Some(age) = disk.last_modified(&path).await?.and_then(|time| time.elapsed().ok()) else {
            continue;
        };
        if age.as_secs() < 86_400 {
            continue;
        }
        let bytes = disk.get_with_limit(&path, cpk::MAX_BYTES as u64).await?;
        let Ok(signed) = cpk::verify(&bytes) else {
            continue;
        };
        let public_key = &signed.public_key;
        let app = &signed.manifest.id;
        let version = &signed.manifest.version;
        let digest = &signed.digest;
        let locked = db::query!("SELECT pg_try_advisory_xact_lock(131313,hashtext({app}))")
            .scalar::<bool>()
            .await?;
        if locked != Some(true) {
            continue;
        }
        let Some(publisher) = db::query!("SELECT publisher FROM app_signers WHERE public_key={public_key}")
            .scalar::<String>()
            .await?
        else {
            continue;
        };
        let mut audit = store::Audit::new(
            actor,
            Source::Cli,
            &json!({"action":"cleanup","publisher":publisher,
            "public_key":public_key,"app":app,"version":version,"digest":format!("sha256:{digest}")}),
        );
        let key = review::key(app, version, &publisher, digest);
        let protected = db::query!(
            "SELECT
            EXISTS(SELECT 1 FROM app_packages WHERE digest={digest} OR storage_key={key})
            OR EXISTS(SELECT 1 FROM app_releases WHERE digest={digest})
            OR EXISTS(SELECT 1 FROM app_regions WHERE app={app} AND state<>'purged')"
        )
        .scalar::<bool>()
        .await?
        .or_abort(409)?;
        // Storage may be shared with another instance. A missing DB reference
        // is never proof that a final object can be deleted. Keep it private
        // and preserve a digest-bound reconciliation notice for the operator.
        if !protected && disk.exists(&key).await? {
            audit.reason = "unlinked_original".into();
            audit.record("held").await?;
        }
        audit.reason = format!("staging_only:{}", cpk::digest(id.as_bytes()));
        audit.record("requested").await?;
        let private = disk.clone();
        db::after_commit(async move || {
            // Even if the process stops or this completion record fails, the
            // pre-delete intent is durable. A failure never affects a sibling.
            let outcome = if private.delete(&path).await.is_ok() {
                "ok"
            } else {
                "deferred"
            };
            if audit.record(outcome).await.is_err() {
                tracing::warn!("Could not record package staging cleanup outcome");
            }
            Ok(())
        })
        .await?;
    }
    Ok(())
}
