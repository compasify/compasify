//! Encrypted, organization-scoped DB-managed connector profiles for M12.2
//! competitors (Jira, Linear, GitHub, GitLab, Trello, Asana, ClickUp, monday,
//! YouTrack, OpenProject, Plane). Coexists cleanly with operator env profiles.

use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

use super::{apps, catalog::Mapping, collaboration::Provider, wizard::Actor};
use crate::config::services::app_secret_cipher;
use crate::models::SyncPolicy;
use crate::services::audit_logger::AuditLogger;

const VALID_PROVIDERS: &[&str] = &[
    "jira",
    "linear",
    "github",
    "gitlab",
    "trello",
    "asana",
    "clickup",
    "monday",
    "youtrack",
    "openproject",
    "plane",
];

#[derive(Deserialize)]
pub struct UpsertProfileInput {
    pub alias: String,
    pub mapping: Mapping,
    pub settings: Value,
    #[serde(default)]
    pub bidirectional_enabled: bool,
    pub conflict_strategy: Option<String>,
}

#[derive(db::FromRow)]
struct ProfileRow {
    id: i64,
    organization_id: i64,
    created_by: i64,
    provider: String,
    alias: String,
    target_project_id: i64,
    mapping_json: Value,
    settings_cipher: String,
    bidirectional_enabled: bool,
    conflict_strategy: String,
}

#[derive(Serialize)]
pub struct SafeProfileSummary {
    pub id: i64,
    pub provider: String,
    pub alias: String,
    pub target_project_id: i64,
    pub bidirectional_enabled: bool,
    pub conflict_strategy: String,
}

fn valid_alias(alias: &str) -> bool {
    (1..=48).contains(&alias.len())
        && alias.as_bytes()[0].is_ascii_lowercase()
        && alias
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

fn profile_aad(org: i64, provider: &str, alias: &str, project_id: i64) -> String {
    format!("sync-profile-v1:{org}:{provider}:{alias}:{project_id}")
}

fn validate_provider_settings(provider: &str, settings: &Value) -> laravel::Result<()> {
    if provider == "jira" {
        let parsed: sync_jira::Settings = serde_json::from_value(settings.clone()).map_err(|_| laravel::abort(422))?;
        sync_jira::Client::new(parsed).map_err(|_| laravel::abort(422))?;
        return Ok(());
    }
    let prov = Provider::parse(provider)?;
    prov.validate_settings(settings)
}

pub async fn list_safe(actor: Actor, provider: &str) -> laravel::Result<Value> {
    abort_unless(VALID_PROVIDERS.contains(&provider), 404)?;
    let Actor { user, org } = actor;
    db::transaction(async |_| {
        SyncPolicy::authorize(user, org).await?;
        let rows = db::query!(
            "SELECT id, organization_id, created_by, provider, alias, target_project_id,
                    mapping_json, settings_cipher, bidirectional_enabled, conflict_strategy
             FROM sync_connector_profiles
             WHERE organization_id = {org} AND provider = {provider}
             ORDER BY alias ASC"
        )
        .select_as::<ProfileRow>()
        .await?;
        let profiles: Vec<SafeProfileSummary> = rows
            .into_iter()
            .map(|r| SafeProfileSummary {
                id: r.id,
                provider: r.provider,
                alias: r.alias,
                target_project_id: r.target_project_id,
                bidirectional_enabled: r.bidirectional_enabled,
                conflict_strategy: r.conflict_strategy,
            })
            .collect();
        Ok(json!({ "provider": provider, "profiles": profiles }))
    })
    .await
}

pub async fn upsert(actor: Actor, provider: &str, input: UpsertProfileInput) -> laravel::Result<Value> {
    abort_unless(VALID_PROVIDERS.contains(&provider), 404)?;
    abort_unless(valid_alias(&input.alias) && input.mapping.project_id > 0, 422)?;
    let strategy = input.conflict_strategy.as_deref().unwrap_or("queue");
    abort_unless(
        matches!(strategy, "queue" | "source_wins" | "compasify_wins" | "last_write_wins"),
        422,
    )?;
    if input.bidirectional_enabled {
        abort_unless(matches!(provider, "linear" | "github" | "gitlab"), 422)?;
    }
    validate_provider_settings(provider, &input.settings)?;

    let Actor { user, org } = actor;
    let alias = input.alias.clone();
    let target_project_id = input.mapping.project_id;
    let cipher = app_secret_cipher().map_err(|_| laravel::abort(503))?;
    let aad = profile_aad(org, provider, &alias, target_project_id);
    let settings_cipher = cipher
        .encrypt_json(&input.settings, aad.as_bytes())
        .map_err(|_| laravel::abort(503))?;

    db::transaction(async |_| {
        SyncPolicy::authorize(user, org).await?;
        // Require the corresponding M13 sync-<provider> app to be installed and active for the target project.
        apps::effective(actor, provider, target_project_id).await?;

        // Auto-populate readers from current org membership if caller passed an empty readers set.
        let mut mapping = input.mapping.clone();
        if mapping.readers.is_empty() {
            #[derive(db::FromRow)]
            struct Member {
                user_id: i64,
            }
            let members: BTreeSet<i64> =
                db::query!("SELECT user_id FROM organization_members WHERE organization_id = {org} ORDER BY id")
                    .select_as::<Member>()
                    .await?
                    .into_iter()
                    .map(|m| m.user_id)
                    .collect();
            mapping.readers = members;
        }
        let mapping_json = serde_json::to_string(&mapping).map_err(|_| laravel::abort(422))?;
        let bidi = input.bidirectional_enabled;

        let id = db::query!(
            "INSERT INTO sync_connector_profiles
                (organization_id, created_by, provider, alias, target_project_id,
                 mapping_json, settings_cipher, bidirectional_enabled, conflict_strategy, updated_at)
             VALUES ({org}, {user}, {provider}, {alias}, {target_project_id},
                     {mapping_json}::text::jsonb, {settings_cipher}, {bidi}, {strategy}, clock_timestamp())
             ON CONFLICT (organization_id, provider, alias) DO UPDATE
             SET created_by = EXCLUDED.created_by,
                 target_project_id = EXCLUDED.target_project_id,
                 mapping_json = EXCLUDED.mapping_json,
                 settings_cipher = EXCLUDED.settings_cipher,
                 bidirectional_enabled = EXCLUDED.bidirectional_enabled,
                 conflict_strategy = EXCLUDED.conflict_strategy,
                 updated_at = clock_timestamp()
             RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(500)?;

        AuditLogger::record(
            org as u64,
            Some(user as u64),
            "sync",
            "connector_profile.upserted",
            Some("sync_connector_profile"),
            Some(id as u64),
            format!("Saved {provider} sync profile '{alias}'"),
            json!({
                "provider": provider,
                "alias": alias,
                "target_project_id": target_project_id,
                "bidirectional_enabled": bidi,
                "conflict_strategy": strategy,
            }),
            None,
        )
        .await?;

        Ok(json!({
            "id": id,
            "provider": provider,
            "alias": alias,
            "target_project_id": target_project_id,
            "bidirectional_enabled": bidi,
            "conflict_strategy": strategy,
        }))
    })
    .await
}

pub async fn destroy(actor: Actor, provider: &str, alias: &str) -> laravel::Result<Value> {
    abort_unless(VALID_PROVIDERS.contains(&provider) && valid_alias(alias), 404)?;
    let Actor { user, org } = actor;
    db::transaction(async |_| {
        SyncPolicy::authorize(user, org).await?;
        let deleted = db::query!(
            "DELETE FROM sync_connector_profiles
             WHERE organization_id = {org} AND provider = {provider} AND alias = {alias}
             RETURNING id"
        )
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
        AuditLogger::record(
            org as u64,
            Some(user as u64),
            "sync",
            "connector_profile.deleted",
            Some("sync_connector_profile"),
            Some(deleted as u64),
            format!("Deleted {provider} sync profile '{alias}'"),
            json!({ "provider": provider, "alias": alias }),
            None,
        )
        .await?;
        Ok(json!({ "deleted": true, "id": deleted, "provider": provider, "alias": alias }))
    })
    .await
}

/// Loads decrypted profile JSON values in the exact same schema as operator env profiles
/// so `apps::profiles()` can merge DB-managed and env-configured profiles seamlessly.
pub(super) async fn load_for_actor(actor: Actor, provider: &str) -> laravel::Result<Vec<Value>> {
    let Actor { user, org } = actor;
    let cipher = app_secret_cipher().map_err(|_| laravel::abort(503))?;
    let rows = db::query!(
        "SELECT id, organization_id, created_by, provider, alias, target_project_id,
                mapping_json, settings_cipher, bidirectional_enabled, conflict_strategy
         FROM sync_connector_profiles
         WHERE organization_id = {org} AND created_by = {user} AND provider = {provider}
         ORDER BY id ASC"
    )
    .select_as::<ProfileRow>()
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let aad = profile_aad(row.organization_id, &row.provider, &row.alias, row.target_project_id);
        let Ok(settings) = cipher.decrypt_json::<Value>(&row.settings_cipher, aad.as_bytes()) else {
            continue;
        };
        out.push(json!({
            "alias": row.alias,
            "actor_id": row.created_by,
            "organization_id": row.organization_id,
            "mapping": row.mapping_json,
            "settings": settings,
        }));
    }
    Ok(out)
}
