//! The image is a delivery mechanism, not a trust root. A locally trusted
//! Compasify signing key is mandatory, and revocation also hides old entries.
use integration_sdk::app_package as cpk;
use laravel::{abort_unless, db, prelude::*};
use serde_json::Value;
use std::{fs, path::Path};

const DIR: &str = "/app/bundled-apps";

fn inventory_files() -> laravel::Result<Vec<cpk::Verified>> {
    let root = Path::new(DIR);
    match fs::symlink_metadata(root) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Ok(info) if info.is_dir() => (),
        _ => return Err(laravel::abort(422)),
    }
    let mut items = vec![];
    let mut budget = 16 * 1024 * 1024usize;
    for (index, entry) in fs::read_dir(root)?.enumerate() {
        abort_unless(index < 64, 413)?;
        let path = entry?.path();
        if path.extension().is_none_or(|s| s != "cpk") {
            continue;
        }
        let bytes = cpk::read_file(&path).map_err(|_| laravel::abort(422))?;
        budget = budget.checked_sub(bytes.len()).or_abort(413)?;
        let pkg = cpk::verify(&bytes).map_err(|_| laravel::abort(422))?;
        let m = &pkg.manifest;
        abort_unless(
            path.file_name().and_then(|n| n.to_str()) == Some(format!("{}-{}.cpk", m.id, m.version).as_str())
                && m.targets.contains(&integration_sdk::app_manifest::Runtime::Wasm)
                && !pkg.empty_component,
            422,
        )?;
        items.push(pkg);
    }
    Ok(items)
}

pub(super) async fn discover() -> laravel::Result<()> {
    let files = tokio::task::spawn_blocking(inventory_files)
        .await
        .map_err(|_| laravel::abort(500))??;
    for pkg in files {
        let app = &pkg.manifest.id;
        let version = &pkg.manifest.version;
        let digest = &pkg.digest;
        let key = &pkg.public_key;
        db::query!(
            "INSERT INTO app_bundled_inventory(app,version,digest,public_key)
            SELECT {app},{version},{digest},{key} FROM app_signers WHERE public_key={key}
            AND publisher='compasify' AND NOT revoked
            AND NOT EXISTS (SELECT 1 FROM app_products WHERE app={app} AND publisher<>'compasify')
            ON CONFLICT DO NOTHING"
        )
        .statement()
        .await?;
    }
    Ok(())
}

pub(in crate::actions::apps) async fn inventory() -> laravel::Result<Value> {
    let raw = db::query!(
        "SELECT COALESCE(json_agg(x),'[]')::text FROM (
        SELECT b.app,b.version,b.digest FROM app_bundled_inventory b JOIN app_signers s ON s.public_key=b.public_key
        WHERE s.publisher='compasify' AND NOT s.revoked ORDER BY b.observed_at DESC,b.app LIMIT 64) x"
    )
    .scalar::<String>()
    .await?
    .or_abort(409)?;
    serde_json::from_str(&raw).map_err(|_| laravel::abort(409))
}
