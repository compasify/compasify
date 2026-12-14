use super::*;
use crate::config::services::app_secret_cipher;
use integration_sdk::{SsrfPolicy, app_manifest::FieldType};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub config: Value,
    /// Omitted keys keep current values; JSON null explicitly clears a key.
    pub secrets: BTreeMap<String, Option<String>>,
    pub grants: Grants,
    /// Required installs have no tenant Enable/Disable action. Configuration
    /// may opt in after all tenant-specific prerequisites have been met.
    pub activate_required: bool,
}

fn valid_origin(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|url| {
        url.scheme() == "https"
            && url.origin().ascii_serialization() == raw
            && SsrfPolicy::strict().validate_http_url(raw).is_ok()
    })
}

pub(super) fn valid(v: &Version, config: &Value, secrets: &[String], complete: bool) -> bool {
    let Some(fields) = config.as_object() else { return false };
    let m = &v.manifest;
    if super::super::namespace::SYNC_IDS.contains(&m.id.as_str()) && complete && config["source_verified"] != true {
        return false;
    }
    fields.len() <= m.config.len()
        && fields.keys().all(|k| m.config.iter().any(|f| f.key == *k))
        && (m.outbound.is_empty() || !complete || integration_sdk::app_egress::origin(m, config, 0).is_ok())
        && secrets.iter().all(|k| m.secrets.iter().any(|s| s.key == *k))
        && m.secrets
            .iter()
            .all(|s| !complete || !s.required || secrets.contains(&s.key))
        && m.config.iter().all(|f| {
            let Some(x) = fields.get(&f.key) else {
                return !complete || !f.required;
            };
            match f.kind {
                FieldType::Boolean => x.is_boolean(),
                FieldType::Int64 => x.is_i64(),
                FieldType::Text => x.as_str().is_some_and(|s| s.len() <= 4096 && !s.trim().is_empty()),
                FieldType::HttpsOrigin => x.as_str().is_some_and(valid_origin),
            }
        })
}

/// Restrict global defaults to non-secret flags and counters. Arbitrary strings,
/// credentials and network origins always require an organization decision.
pub(super) fn safe_defaults(v: &Version, config: &Value) -> bool {
    valid(v, config, &[], false)
        && config
            .as_object()
            .is_some_and(|o| o.values().all(|x| x.is_boolean() || x.is_i64()))
}

fn aad(t: Target<'_>, id: i64, name: &str, config: &Value) -> laravel::Result<String> {
    // Preserve all established, non-HTTP envelopes byte-for-byte. For this
    // profile an origin change makes even a copied ciphertext unusable.
    if t.app == super::super::egress::APP {
        let endpoint = config["endpoint"].as_str().filter(|s| valid_origin(s)).or_abort(409)?;
        return integration_sdk::app_egress::credential_aad(t.org, t.scope, t.app, id, name, endpoint)
            .map_err(|_| laravel::abort(409));
    }
    Ok(format!("app:v1:{}:{}:{}:{id}:{name}", t.org, t.scope, t.app))
}

#[derive(db::FromRow)]
struct Ciphertext {
    name: String,
    ciphertext: String,
}

pub(super) async fn open(t: Target<'_>, id: i64, config: &Value) -> laravel::Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    for row in db::query!("SELECT name,ciphertext FROM app_credentials WHERE installation={id}")
        .select_as::<Ciphertext>()
        .await?
    {
        let cipher = app_secret_cipher().map_err(|_| laravel::abort(503))?;
        let value: String = cipher
            .decrypt_json(&row.ciphertext, aad(t, id, &row.name, config)?.as_bytes())
            .map_err(|_| laravel::abort(409))?;
        result.insert(row.name, value);
    }
    Ok(result)
}

pub(super) async fn verify(t: Target<'_>, b: &Binding) -> laravel::Result<()> {
    let secrets = open(t, b.installation, &b.config).await?;
    abort_unless(
        secrets.len() == b.secrets.len()
            && b.secrets.iter().all(|k| secrets.contains_key(k))
            && secrets.values().all(|s| {
                !s.trim().is_empty()
                    && (t.app != super::super::egress::APP || integration_sdk::app_egress::valid_bearer(s))
            }),
        409,
    )
}

pub(super) async fn save(
    t: Target<'_>,
    b: &mut Binding,
    v: &Version,
    input: Settings,
    actor: i64,
) -> laravel::Result<bool> {
    let id = b.installation;
    abort_unless(
        input.grants.is_subset(&v.grants()) && (!input.activate_required || b.required),
        422,
    )?;
    let changed_origin = v
        .manifest
        .config
        .iter()
        .any(|f| f.kind == FieldType::HttpsOrigin && b.config.get(&f.key) != input.config.get(&f.key));
    let http = !v.manifest.outbound.is_empty();
    abort_unless(!http || super::super::egress::available(&v.manifest), 409)?;
    let old = open(t, id, &b.config).await?;
    let mut next = if changed_origin { BTreeMap::new() } else { old.clone() };
    for (name, value) in input.secrets {
        abort_unless(v.manifest.secrets.iter().any(|s| s.key == name), 422)?;
        if let Some(value) = value {
            abort_unless(!value.trim().is_empty() && value.len() <= 16384, 422)?;
            next.insert(name, value);
        } else {
            next.remove(&name);
        }
    }
    let names = next.keys().cloned().collect::<Vec<_>>();
    abort_unless(valid(v, &input.config, &names, false), 422)?;
    if b.required {
        abort_unless(input.grants.is_superset(&b.grants), 403)?;
    }
    let before = b.enabled;
    let changed = b.config != input.config || b.grants != input.grants || old != next;
    if http {
        if !next.is_empty() || input.config.get("endpoint").is_some() {
            integration_sdk::app_egress::origin(&v.manifest, &input.config, 0).map_err(|_| laravel::abort(422))?;
        }
        abort_unless(next.values().all(|v| integration_sdk::app_egress::valid_bearer(v)), 422)?;
        if changed_origin {
            db::query!("DELETE FROM app_http_policies WHERE installation={id}")
                .statement()
                .await?;
        }
    }
    if old != next || (http && changed_origin) {
        db::query!("DELETE FROM app_credentials WHERE installation={id}")
            .statement()
            .await?;
        for (name, value) in &next {
            let cipher = app_secret_cipher().map_err(|_| laravel::abort(503))?;
            let envelope = cipher
                .encrypt_json(value, aad(t, id, name, &input.config)?.as_bytes())
                .map_err(|_| laravel::abort(503))?;
            db::query!("INSERT INTO app_credentials(installation,name,ciphertext) VALUES({id},{name},{envelope})")
                .statement()
                .await?;
        }
    }
    if b.grants != input.grants {
        b.approved_by = (!input.grants.is_empty()).then_some(actor);
    }
    b.config = input.config;
    b.grants = input.grants;
    b.secrets = names;
    let complete = b.complete(v);
    abort_unless(!input.activate_required || complete, 409)?;
    // A required app must not be indirectly disabled by clearing configuration.
    abort_unless(!before || !b.required || complete, 403)?;
    b.enabled = (before && complete) || input.activate_required;
    Ok(changed || before != b.enabled)
}
