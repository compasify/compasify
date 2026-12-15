//! App IDs describe the product, not its current deployment channel.
//! Resolve ownership inside the future catalog transaction, before reserving
//! any name. An existing legacy row is never renamed or silently adopted.
use crate::services::plugin_registry::global_registry;
use integration_sdk::app_manifest::{HostSupport, ManifestError, Origin, Release, canonical_id};
use laravel::db;
use std::collections::{BTreeMap, BTreeSet};

pub const BUILTIN_PUBLISHER: &str = "compasify";
pub const SYNC_IDS: [&str; 12] = [
    "sync-redmine",
    "sync-jira",
    "sync-linear",
    "sync-github",
    "sync-gitlab",
    "sync-trello",
    "sync-asana",
    "sync-clickup",
    "sync-monday",
    "sync-youtrack",
    "sync-openproject",
    "sync-plane",
];

pub(super) fn reserved(id: &str) -> bool {
    matches!(id, "test-cases" | "http-probe") || SYNC_IDS.contains(&id) || global_registry().get(id).is_some()
}

/// Channel and digest have already been authenticated by the host.
/// A reviewed package may replace a native target of the *same* publisher.
pub fn validate_release(
    release: &Release,
    support: &HostSupport,
    prior: Option<&Release>,
) -> Result<(), ManifestError> {
    release.validate(support)?;
    let official = release.publisher_id == BUILTIN_PUBLISHER;
    if (reserved(&release.manifest.id) && !official)
        || (release.origin == Origin::OfficialBinary && !official)
        || (release.origin == Origin::SelfBuild && official && !super::host::pinned(release))
    {
        return Err(ManifestError::OwnerMismatch);
    }
    if let Some(current) = prior {
        release.replaces(current)?;
    }
    Ok(())
}

#[derive(db::FromRow)]
pub struct LegacyName {
    pub organization_id: i64,
    pub project_id: Option<i64>,
    pub plugin_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamespaceError {
    InvalidName,
    DuplicateScope,
    NameCollision,
    AlreadyInstalled,
}

/// Read IDs only, never legacy configuration or encrypted material.
pub async fn legacy_names() -> laravel::Result<Vec<LegacyName>> {
    db::query!("SELECT organization_id, project_id, plugin_id FROM plugin_installations WHERE category <> 'managed' ORDER BY id")
        .select_as::<LegacyName>()
        .await
}

pub fn check_new_name(id: &str, existing: &[LegacyName]) -> Result<(), NamespaceError> {
    let invalid = NamespaceError::InvalidName;
    if canonical_id(id).map_err(|_| invalid)? != id {
        return Err(invalid);
    }
    let mut scopes = BTreeSet::new();
    let mut seen = BTreeMap::new();
    for row in existing {
        let normalized = canonical_id(&row.plugin_id).map_err(|_| invalid)?;
        if row.plugin_id.chars().count() > 64 || row.organization_id <= 0 || row.project_id.is_some_and(|p| p <= 0) {
            return Err(invalid);
        }
        if !scopes.insert((row.organization_id, row.project_id, normalized.clone())) {
            return Err(NamespaceError::DuplicateScope);
        }
        if seen
            .insert(normalized, &row.plugin_id)
            .is_some_and(|prev| prev != &row.plugin_id)
        {
            return Err(NamespaceError::NameCollision);
        }
    }
    if seen.contains_key(id) || global_registry().get(id).is_some() {
        return Err(NamespaceError::AlreadyInstalled);
    }
    Ok(())
}
