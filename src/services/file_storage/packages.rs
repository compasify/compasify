//! Private, system-owned content. No tenant attachment, quota or public URL.
//! All writers must hold the package admission lock on this database.
use super::{StorageDriver, StorageSettings, active_disk, resolve_settings};
use integration_sdk::app_package::{MAX_BYTES, digest};
use laravel::{OrAbort, abort_unless, db, storage::Disk};

pub async fn staging_dir() -> laravel::Result<String> {
    let id = db::query!("SELECT id::text FROM app_package_store WHERE singleton")
        .scalar::<String>()
        .await?
        .or_abort(409)?;
    Ok(format!("app-staging/{id}"))
}

pub async fn configured() -> laravel::Result<(String, Disk)> {
    let s: StorageSettings = resolve_settings().await?;
    let nodes = std::env::var("APP_PACKAGE_NODES")
        .unwrap_or_else(|_| "1".into())
        .parse::<u32>()
        .unwrap_or(0);
    let shared = std::env::var("APP_PACKAGE_SHARED_VOLUME").as_deref() == Ok("true");
    if nodes == 0 || (nodes > 1 && s.driver == StorageDriver::Local && !shared) {
        return Err(laravel::Error::msg(
            "Multiple app nodes require S3 or APP_PACKAGE_SHARED_VOLUME=true on a shared disk",
        ));
    }
    active_disk(&s)
}

async fn checked(disk: &Disk, path: &str, hash: &str) -> laravel::Result<Vec<u8>> {
    let bytes = disk.get_with_limit(path, MAX_BYTES as u64).await?;
    abort_unless(digest(&bytes) == hash, 409)?;
    Ok(bytes.to_vec())
}

/// None means confirmed changed bytes; an unavailable disk must not revoke a
/// valid package. Callers must deny the operation in either case.
pub async fn load(name: &str, path: &str, hash: &str) -> laravel::Result<Option<Vec<u8>>> {
    let (active, disk) = configured().await?;
    abort_unless(active == name && path.starts_with("app-releases/"), 409)?;
    match disk.get_with_limit(path, MAX_BYTES as u64).await {
        Ok(bytes) => Ok((digest(&bytes) == hash).then(|| bytes.to_vec())),
        Err(error) if error.is::<laravel::storage::TooLarge>() => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn save(path: &str, hash: &str, raw: &[u8]) -> laravel::Result<String> {
    let (name, disk) = configured().await?;
    abort_unless(path.starts_with("app-releases/") && digest(raw) == hash, 409)?;
    // All nodes serialize admission, including retries after a lost DB commit.
    // Never replace an existing object, even if its bytes no longer match.
    if !disk.exists(path).await? {
        let tmp = format!("{}/{}.tmp", staging_dir().await?, laravel::str::random(32));
        // Preserve a private recovery ticket until the *outermost* transaction
        // commits. A crashed or rolled-back intake can then be reconciled.
        disk.put(&tmp, raw).await?;
        let verified = checked(&disk, &tmp, hash).await?;
        abort_unless(!disk.exists(path).await?, 409)?;
        disk.put(path, verified.as_slice()).await?;
        let staging = disk.clone();
        laravel::db::after_commit(async move || {
            if staging.delete(&tmp).await.is_err() {
                tracing::warn!("Package staging cleanup deferred until app:sync");
            }
            Ok(())
        })
        .await?;
    }
    checked(&disk, path, hash).await?;
    Ok(name)
}
