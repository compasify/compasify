//! Namespaced private KV store scoped strictly to `(organization_id, app_id, project_id)`.
//! Enforces key format, per-value byte limit (64 KiB), and per-app quota (1 MiB).

use integration_sdk::app_manifest::canonical_id;
use laravel::{abort_unless, db};
use serde_json::{Value, json};

const MAX_KEY_LEN: usize = 128;
const MAX_VALUE_BYTES: usize = 65_536;
const MAX_APP_TOTAL_BYTES: i64 = 1_048_576;

fn valid_kv_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_KEY_LEN
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'_' | b'-' | b'/'))
        && !key.contains("..")
}

pub async fn get(
    organization_id: u64,
    app_id: &str,
    project_id: Option<u64>,
    key: &str,
) -> laravel::Result<Option<Value>> {
    abort_unless(canonical_id(app_id).as_deref() == Ok(app_id) && valid_kv_key(key), 422)?;
    let org = organization_id as i64;
    let scope = project_id.unwrap_or(0) as i64;
    db::query!(
        "SELECT value_json FROM app_kv_entries
         WHERE organization_id = {org} AND app_id = {app_id} AND project_id = {scope} AND key = {key}"
    )
    .scalar::<Value>()
    .await
}

pub async fn set(
    organization_id: u64,
    app_id: &str,
    project_id: Option<u64>,
    key: &str,
    value: &Value,
) -> laravel::Result<Value> {
    abort_unless(canonical_id(app_id).as_deref() == Ok(app_id) && valid_kv_key(key), 422)?;
    let serialized = serde_json::to_string(value).map_err(|_| laravel::abort(422))?;
    let byte_size = serialized.len();
    abort_unless(byte_size <= MAX_VALUE_BYTES, 413)?;
    let org = organization_id as i64;
    let scope = project_id.unwrap_or(0) as i64;
    let size_i32 = byte_size as i32;

    db::transaction(async |_| {
        let current_total = db::query!(
            "SELECT COALESCE(SUM(byte_size), 0)::bigint FROM app_kv_entries
             WHERE organization_id = {org} AND app_id = {app_id} AND project_id = {scope} AND key <> {key}"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        abort_unless(current_total + i64::from(size_i32) <= MAX_APP_TOTAL_BYTES, 413)?;

        db::query!(
            "INSERT INTO app_kv_entries (organization_id, app_id, project_id, key, value_json, byte_size, updated_at)
             VALUES ({org}, {app_id}, {scope}, {key}, {serialized}::text::jsonb, {size_i32}, clock_timestamp())
             ON CONFLICT (organization_id, app_id, project_id, key) DO UPDATE
             SET value_json = EXCLUDED.value_json,
                 byte_size = EXCLUDED.byte_size,
                 updated_at = clock_timestamp()"
        )
        .statement()
        .await?;
        Ok(json!({ "key": key, "byte_size": size_i32 }))
    })
    .await
}

pub async fn delete(organization_id: u64, app_id: &str, project_id: Option<u64>, key: &str) -> laravel::Result<bool> {
    abort_unless(canonical_id(app_id).as_deref() == Ok(app_id) && valid_kv_key(key), 422)?;
    let org = organization_id as i64;
    let scope = project_id.unwrap_or(0) as i64;
    let affected = db::query!(
        "DELETE FROM app_kv_entries
         WHERE organization_id = {org} AND app_id = {app_id} AND project_id = {scope} AND key = {key}"
    )
    .update()
    .await?;
    Ok(affected > 0)
}

pub async fn list(
    organization_id: u64,
    app_id: &str,
    project_id: Option<u64>,
    prefix: Option<&str>,
    limit: usize,
) -> laravel::Result<Vec<String>> {
    abort_unless(canonical_id(app_id).as_deref() == Ok(app_id), 422)?;
    let org = organization_id as i64;
    let scope = project_id.unwrap_or(0) as i64;
    let cap = limit.clamp(1, 200) as i64;
    let pattern = match prefix.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => {
            abort_unless(valid_kv_key(p), 422)?;
            format!("{p}%")
        }
        None => "%".to_owned(),
    };
    #[derive(db::FromRow)]
    struct KeyRow {
        key: String,
    }
    let rows = db::query!(
        "SELECT key FROM app_kv_entries
         WHERE organization_id = {org} AND app_id = {app_id} AND project_id = {scope}
           AND key LIKE {pattern}
         ORDER BY key ASC LIMIT {cap}"
    )
    .select_as::<KeyRow>()
    .await?;
    Ok(rows.into_iter().map(|r| r.key).collect())
}
