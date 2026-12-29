use std::collections::{HashMap, HashSet};

use integration_ldap::LdapDirectoryPlugin;
use integration_sdk::{
    DirectoryAttributeMap, DirectoryFlavor, DirectoryProvider, DirectoryProviderConfig, DirectorySecrets,
    DirectorySnapshot, DirectoryTlsMode, DirectoryUser, SdkResult, SelfHostedTlsConfig, SsrfPolicy, SyncDiffItem,
    SyncDiffKind, SyncSummary,
};
use laravel::model::{create, update};
use serde_json::{Value, json};

use crate::config::services::app_secret_cipher;
use crate::models::{
    DirectoryConfig, ExternalIdentity, Group, GroupMember, OrgRole, OrganizationMember, PluginSyncLog, User,
};

pub fn directory_aad(organization_id: u64) -> Vec<u8> {
    format!("org:{organization_id}:directory").into_bytes()
}

pub fn encrypt_bind_password(organization_id: u64, password: &str) -> SdkResult<Option<String>> {
    if password.is_empty() {
        return Ok(None);
    }
    let cipher = app_secret_cipher()?;
    let aad = directory_aad(organization_id);
    let envelope = cipher.encrypt_str(password, &aad)?;
    Ok(Some(envelope))
}

pub fn decrypt_bind_password(organization_id: u64, ciphertext: Option<&str>) -> SdkResult<String> {
    let Some(envelope) = ciphertext.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(String::new());
    };
    let cipher = app_secret_cipher()?;
    let aad = directory_aad(organization_id);
    cipher.decrypt_str(envelope, &aad)
}

pub fn parse_tls_mode(raw: &str) -> DirectoryTlsMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "none" | "plain" => DirectoryTlsMode::None,
        "ldaps" | "ssl" | "tls" => DirectoryTlsMode::Ldaps,
        _ => DirectoryTlsMode::StartTls,
    }
}

pub fn normalize_tls_mode(raw: &str) -> &'static str {
    match parse_tls_mode(raw) {
        DirectoryTlsMode::None => "none",
        DirectoryTlsMode::StartTls => "start_tls",
        DirectoryTlsMode::Ldaps => "ldaps",
    }
}

pub fn parse_directory_flavor(raw: &str) -> DirectoryFlavor {
    match raw.trim().to_ascii_lowercase().as_str() {
        "active_directory" | "ad" => DirectoryFlavor::ActiveDirectory,
        "open_ldap" | "openldap" => DirectoryFlavor::OpenLdap,
        "free_ipa" | "freeipa" => DirectoryFlavor::FreeIpa,
        _ => DirectoryFlavor::Generic,
    }
}

pub fn parse_attribute_map(raw: &Value) -> DirectoryAttributeMap {
    let mut map = DirectoryAttributeMap::default();
    let Some(obj) = raw.as_object() else {
        return map;
    };
    if let Some(v) = obj
        .get("username")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        map.username = v.trim().to_owned();
    }
    if let Some(v) = obj
        .get("email")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        map.email = v.trim().to_owned();
    }
    if let Some(v) = obj
        .get("display_name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        map.display_name = v.trim().to_owned();
    }
    if let Some(v) = obj.get("job_title").and_then(Value::as_str) {
        map.job_title = (!v.trim().is_empty()).then(|| v.trim().to_owned());
    }
    if let Some(v) = obj.get("department").and_then(Value::as_str) {
        map.department = (!v.trim().is_empty()).then(|| v.trim().to_owned());
    }
    if let Some(v) = obj.get("avatar").and_then(Value::as_str) {
        map.avatar = (!v.trim().is_empty()).then(|| v.trim().to_owned());
    }
    if let Some(v) = obj
        .get("group_name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        map.group_name = v.trim().to_owned();
    }
    if let Some(v) = obj
        .get("group_member")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        map.group_member = v.trim().to_owned();
    }
    map
}

pub fn build_provider_config(config: &DirectoryConfig) -> SdkResult<(DirectoryProviderConfig, DirectorySecrets)> {
    let bind_password = decrypt_bind_password(config.organization_id, config.bind_password_ciphertext.as_deref())?;
    let cfg = DirectoryProviderConfig {
        ldap_url: config.ldap_url.clone(),
        tls_mode: parse_tls_mode(&config.tls_mode),
        tls: SelfHostedTlsConfig {
            custom_ca_pem: config.custom_ca_pem.clone(),
            allow_insecure_tls: config.allow_insecure_tls,
            timeout_secs: 15,
        },
        ssrf_policy: SsrfPolicy::new(config.ssrf_allowlist.0.clone()),
        bind_dn: config.bind_dn.clone(),
        base_dn: config.base_dn.clone(),
        user_search_base: config.user_search_base.clone(),
        user_filter: config.user_filter.clone(),
        group_search_base: config.group_search_base.clone(),
        group_filter: config.group_filter.clone(),
        flavor: parse_directory_flavor(&config.directory_flavor),
        page_size: config.page_size.max(0) as u32,
        attribute_map: parse_attribute_map(&config.attribute_map),
    };
    Ok((cfg, DirectorySecrets { bind_password }))
}

pub fn directory_provider_key(config_id: u64) -> String {
    format!("ldap:{config_id}")
}

/// Parses `group_mapping` JSON object `{ external_group_dn_or_cn: compasify_group_slug }`.
/// Returns `(lowercased_external_to_slug, managed_slugs)`.
pub fn parse_group_mapping(group_mapping: &Value) -> (HashMap<String, String>, HashSet<String>) {
    let mut ext_to_slug = HashMap::new();
    let mut managed_slugs = HashSet::new();

    if let Some(obj) = group_mapping.as_object() {
        for (ext_key, slug_val) in obj {
            let ext_norm = ext_key.trim().to_ascii_lowercase();
            let Some(slug_raw) = slug_val.as_str() else {
                continue;
            };
            let slug_norm = slug_raw.trim().to_ascii_lowercase();
            if !ext_norm.is_empty() && !slug_norm.is_empty() {
                ext_to_slug.insert(ext_norm, slug_norm.clone());
                managed_slugs.insert(slug_norm);
            }
        }
    }

    (ext_to_slug, managed_slugs)
}

pub fn resolve_mapped_slugs(external_groups: &[String], ext_to_slug: &HashMap<String, String>) -> HashSet<String> {
    let mut target_slugs = HashSet::new();
    for raw_grp in external_groups {
        let lower = raw_grp.trim().to_ascii_lowercase();
        if let Some(slug) = ext_to_slug.get(&lower) {
            target_slugs.insert(slug.clone());
        }
        // Also allow matching the leading RDN value (e.g. `cn=Developers,ou=groups,...` -> `developers`)
        if let Some(first_rdn) = lower.split(',').next()
            && let Some((_, val)) = first_rdn.split_once('=')
        {
            let cn = val.trim();
            if let Some(slug) = ext_to_slug.get(cn) {
                target_slugs.insert(slug.clone());
            }
        }
    }
    target_slugs
}

/// Reconciles `GroupMember` rows for `user_id` strictly within directory-managed Compasify groups
/// (those whose slugs appear in `group_mapping.values()`), preserving all manual/unmapped groups.
pub async fn reconcile_user_mapped_groups(
    organization_id: u64,
    user_id: u64,
    external_groups: &[String],
    group_mapping: &Value,
) -> laravel::Result<(usize, usize, usize)> {
    let (ext_to_slug, managed_slugs) = parse_group_mapping(group_mapping);
    if managed_slugs.is_empty() {
        return Ok((0, 0, 0));
    }

    let desired_slugs = resolve_mapped_slugs(external_groups, &ext_to_slug);

    let existing_groups = Group::query()
        .filter(Group::organization_id.eq(organization_id))
        .get()
        .await?;
    let mut group_by_slug: HashMap<String, Group> = existing_groups
        .into_iter()
        .map(|g| (g.slug.to_ascii_lowercase(), g))
        .collect();

    let mut managed_groups = Vec::with_capacity(managed_slugs.len());
    for slug in &managed_slugs {
        if let Some(g) = group_by_slug.get(slug) {
            managed_groups.push(g.clone());
        } else {
            let display_name = humanize_slug(slug);
            let created = create!(Group {
                organization_id,
                name: display_name,
                slug: slug.as_str(),
                is_system: false,
            })
            .await?;
            group_by_slug.insert(slug.clone(), created.clone());
            managed_groups.push(created);
        }
    }

    let managed_ids: Vec<u64> = managed_groups.iter().map(|g| g.id).collect();
    let existing_memberships = if managed_ids.is_empty() {
        Vec::new()
    } else {
        GroupMember::query()
            .filter(GroupMember::user_id.eq(user_id) & GroupMember::group_id.is_in(&managed_ids))
            .get()
            .await?
    };

    let current_group_ids: HashSet<u64> = existing_memberships.iter().map(|m| m.group_id).collect();
    let mut added = 0_usize;
    let mut removed = 0_usize;

    for group in &managed_groups {
        let should_be_member = desired_slugs.contains(&group.slug.to_ascii_lowercase());
        let is_member = current_group_ids.contains(&group.id);
        if should_be_member && !is_member {
            create!(GroupMember {
                group_id: group.id,
                user_id,
                created_at: laravel::now(),
            })
            .await?;
            added += 1;
        }
    }

    let desired_ids: HashSet<u64> = managed_groups
        .iter()
        .filter(|g| desired_slugs.contains(&g.slug.to_ascii_lowercase()))
        .map(|g| g.id)
        .collect();

    for membership in existing_memberships {
        if !desired_ids.contains(&membership.group_id) {
            membership.delete().await?;
            removed += 1;
        }
    }

    Ok((managed_groups.len(), added, removed))
}

fn humanize_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_valid_email(email: &str) -> bool {
    let trimmed = email.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty()
}

pub async fn dry_run_directory_sync(config: &DirectoryConfig) -> laravel::Result<SyncSummary> {
    let (provider_cfg, secrets) = build_provider_config(config).map_err(|err| laravel::Error::msg(err.to_string()))?;
    let plugin = LdapDirectoryPlugin::new();
    let snapshot = plugin
        .list_users_and_groups(&provider_cfg, &secrets)
        .await
        .map_err(|err| laravel::Error::msg(err.to_string()))?;

    compute_dry_run_summary(config, &snapshot).await
}

async fn compute_dry_run_summary(
    config: &DirectoryConfig,
    snapshot: &DirectorySnapshot,
) -> laravel::Result<SyncSummary> {
    let provider_key = directory_provider_key(config.id);
    let existing_identities = ExternalIdentity::query()
        .filter(
            ExternalIdentity::organization_id.eq(config.organization_id)
                & ExternalIdentity::provider_type.eq("ldap")
                & ExternalIdentity::provider_key.eq(&provider_key),
        )
        .get()
        .await?;

    let existing_by_subject: HashMap<String, ExternalIdentity> = existing_identities
        .iter()
        .map(|ei| (ei.external_subject.clone(), ei.clone()))
        .collect();

    let linked_user_ids: Vec<u64> = existing_identities.iter().map(|ei| ei.user_id).collect();
    let linked_users: HashMap<u64, User> = if linked_user_ids.is_empty() {
        HashMap::new()
    } else {
        User::find_many(linked_user_ids)
            .await?
            .into_iter()
            .map(|u| (u.id, u))
            .collect()
    };

    let (ext_to_slug, managed_slugs) = parse_group_mapping(&config.group_mapping);
    let mut summary = SyncSummary {
        dry_run: true,
        users_scanned: snapshot.users.len(),
        warnings: snapshot.warnings.clone(),
        ..Default::default()
    };

    let mut seen_subjects = HashSet::new();
    let mut email_to_user: HashMap<String, User> = HashMap::new();
    for u in linked_users.values() {
        email_to_user.insert(u.email.to_ascii_lowercase(), u.clone());
    }

    for dir_user in &snapshot.users {
        if !is_valid_email(&dir_user.email) {
            summary.warnings.push(format!(
                "Skipped LDAP user '{}' ({}): missing or invalid mail attribute.",
                dir_user.username, dir_user.external_subject
            ));
            continue;
        }
        seen_subjects.insert(dir_user.external_subject.clone());

        let email_lower = dir_user.email.trim().to_ascii_lowercase();
        let matched_user = if let Some(ei) = existing_by_subject.get(&dir_user.external_subject) {
            linked_users.get(&ei.user_id).cloned()
        } else {
            User::first_where(User::email.eq(&email_lower)).await?
        };

        if let Some(u) = matched_user {
            let ei = existing_by_subject.get(&dir_user.external_subject);
            let is_break_glass = u.is_super_admin || u.auth_source == "local";
            if dir_user.is_disabled {
                if config.auto_suspend && !is_break_glass && u.suspended_at.is_none() {
                    summary.users_suspended += 1;
                    summary.diff_preview.push(SyncDiffItem {
                        kind: SyncDiffKind::SuspendUser,
                        subject: email_lower.clone(),
                        detail: "Account disabled in LDAP; would suspend user".to_owned(),
                    });
                }
            } else if u.suspended_at.is_some() && ei.is_some_and(|e| e.suspended_by_directory) {
                summary.users_reactivated += 1;
                summary.diff_preview.push(SyncDiffItem {
                    kind: SyncDiffKind::ReactivateUser,
                    subject: email_lower.clone(),
                    detail: "Account active again in LDAP; would reactivate user".to_owned(),
                });
            } else {
                summary.users_updated += 1;
                summary.diff_preview.push(SyncDiffItem {
                    kind: SyncDiffKind::UpdateUser,
                    subject: email_lower.clone(),
                    detail: format!("Would sync profile and {} LDAP group(s)", dir_user.groups.len()),
                });
            }
        } else if config.auto_provision && !dir_user.is_disabled {
            summary.users_created += 1;
            summary.diff_preview.push(SyncDiffItem {
                kind: SyncDiffKind::CreateUser,
                subject: email_lower.clone(),
                detail: format!("Would provision new LDAP user '{}'", dir_user.display_name),
            });
        }

        let mapped = resolve_mapped_slugs(&dir_user.groups, &ext_to_slug);
        for slug in mapped {
            summary.diff_preview.push(SyncDiffItem {
                kind: SyncDiffKind::SyncGroup,
                subject: format!("{email_lower} -> {slug}"),
                detail: "Mapped directory group membership".to_owned(),
            });
        }
    }

    let has_active_identities = existing_identities.iter().any(|ei| !ei.suspended_by_directory);
    if snapshot.users.is_empty() && has_active_identities {
        summary.warnings.push(
            "Empty snapshot guard triggered: directory returned 0 users while active identities exist; auto-suspension skipped."
                .to_owned(),
        );
    } else if config.remove_missing && !snapshot.users.is_empty() {
        for ei in &existing_identities {
            if !seen_subjects.contains(&ei.external_subject)
                && let Some(u) = linked_users.get(&ei.user_id)
                && removable_membership(config, ei, u).await?.is_some()
            {
                summary.users_removed += 1;
                summary.diff_preview.push(SyncDiffItem {
                    kind: SyncDiffKind::RemoveMember,
                    subject: u.email.clone(),
                    detail: "Missing from LDAP snapshot; would remove from this organization".to_owned(),
                });
            }
        }
    } else if config.auto_suspend {
        for ei in &existing_identities {
            if !seen_subjects.contains(&ei.external_subject)
                && let Some(u) = linked_users.get(&ei.user_id)
                && !u.is_super_admin
                && u.auth_source != "local"
                && u.suspended_at.is_none()
            {
                summary.users_suspended += 1;
                summary.diff_preview.push(SyncDiffItem {
                    kind: SyncDiffKind::SuspendUser,
                    subject: u.email.clone(),
                    detail: "Missing from LDAP snapshot; would suspend user".to_owned(),
                });
            }
        }
    }

    summary.groups_synced = managed_slugs.len();
    Ok(summary)
}

pub async fn run_directory_sync(config: &mut DirectoryConfig, trigger_mode: &str) -> laravel::Result<SyncSummary> {
    let started_at = laravel::now();
    let mut sync_log = create!(PluginSyncLog {
        organization_id: config.organization_id,
        plugin_installation_id: None,
        directory_config_id: Some(config.id),
        plugin_id: "ldap-directory",
        trigger_mode,
        status: "running",
        started_at,
    })
    .await?;

    let (provider_cfg, secrets) = match build_provider_config(config) {
        Ok(pair) => pair,
        Err(err) => {
            let msg = err.to_string();
            return finalize_sync_failure(config, &mut sync_log, &msg).await;
        }
    };

    let plugin = LdapDirectoryPlugin::new();
    let snapshot = match plugin.list_users_and_groups(&provider_cfg, &secrets).await {
        Ok(snap) => snap,
        Err(err) => {
            let msg = format!("LDAP directory fetch failed (auto-suspension skipped): {err}");
            return finalize_sync_failure(config, &mut sync_log, &msg).await;
        }
    };

    apply_directory_snapshot_with_log(config, &mut sync_log, &snapshot).await
}

pub async fn apply_directory_snapshot(
    config: &mut DirectoryConfig,
    snapshot: &DirectorySnapshot,
    trigger_mode: &str,
) -> laravel::Result<SyncSummary> {
    let started_at = laravel::now();
    let mut sync_log = create!(PluginSyncLog {
        organization_id: config.organization_id,
        plugin_installation_id: None,
        directory_config_id: Some(config.id),
        plugin_id: "ldap-directory",
        trigger_mode,
        status: "running",
        started_at,
    })
    .await?;

    apply_directory_snapshot_with_log(config, &mut sync_log, snapshot).await
}

async fn apply_directory_snapshot_with_log(
    config: &mut DirectoryConfig,
    sync_log: &mut PluginSyncLog,
    snapshot: &DirectorySnapshot,
) -> laravel::Result<SyncSummary> {
    let provider_key = directory_provider_key(config.id);
    let existing_identities = ExternalIdentity::query()
        .filter(
            ExternalIdentity::organization_id.eq(config.organization_id)
                & ExternalIdentity::provider_type.eq("ldap")
                & ExternalIdentity::provider_key.eq(&provider_key),
        )
        .get()
        .await?;

    let has_active_identities = existing_identities.iter().any(|ei| !ei.suspended_by_directory);
    let mut summary = SyncSummary {
        dry_run: false,
        users_scanned: snapshot.users.len(),
        warnings: snapshot.warnings.clone(),
        ..Default::default()
    };

    // Empty snapshot guard: never mass-suspend an org on an empty snapshot when active users already exist.
    if snapshot.users.is_empty() && has_active_identities {
        let warn = "Empty snapshot guard: LDAP returned 0 users while active synced identities exist; skipping auto-suspension."
            .to_owned();
        summary.warnings.push(warn.clone());
        let finished_at = laravel::now();
        update!(sync_log {
            status: "partial",
            users_scanned: 0,
            summary_json: serde_json::to_value(&summary).unwrap_or_else(|_| json!({})),
            error_message: Some(warn),
            finished_at: Some(finished_at.clone()),
        })
        .await?;
        update!(*config {
            last_synced_at: Some(finished_at),
            last_sync_status: Some("partial"),
        })
        .await?;
        return Ok(summary);
    }

    let mut existing_by_subject: HashMap<String, ExternalIdentity> = existing_identities
        .into_iter()
        .map(|ei| (ei.external_subject.clone(), ei))
        .collect();

    let (ext_to_slug, managed_slugs) = parse_group_mapping(&config.group_mapping);
    summary.groups_synced = managed_slugs.len();

    let mut seen_subjects = HashSet::new();
    for dir_user in &snapshot.users {
        if !is_valid_email(&dir_user.email) {
            summary.warnings.push(format!(
                "Skipped LDAP user '{}' ({}): missing or invalid mail attribute.",
                dir_user.username, dir_user.external_subject
            ));
            continue;
        }
        seen_subjects.insert(dir_user.external_subject.clone());

        let outcome =
            upsert_directory_user_and_groups(config, &provider_key, dir_user, &mut existing_by_subject, &ext_to_slug)
                .await?;

        if let Some(diff) = outcome.diff {
            match diff.kind {
                SyncDiffKind::CreateUser => summary.users_created += 1,
                SyncDiffKind::UpdateUser => summary.users_updated += 1,
                SyncDiffKind::SuspendUser => summary.users_suspended += 1,
                SyncDiffKind::ReactivateUser => summary.users_reactivated += 1,
                _ => {}
            }
            summary.diff_preview.push(diff);
        }
        summary.memberships_added += outcome.memberships_added;
        summary.memberships_removed += outcome.memberships_removed;
        if let Some(w) = outcome.warning {
            summary.warnings.push(w);
        }
    }

    if config.remove_missing && !snapshot.users.is_empty() {
        for (subject, ei) in existing_by_subject {
            if seen_subjects.contains(&subject) {
                continue;
            }
            let Some(user) = User::find(ei.user_id).await? else {
                continue;
            };
            let membership = removable_membership(config, &ei, &user).await?;
            // The link stays with a suspended account, so only its return to the directory reopens it.
            if !is_directory_exempt(&user) && !ei.suspended_by_directory {
                ei.delete().await?;
            }
            if let Some(member) = membership {
                member.delete().await?;
                summary.users_removed += 1;
                summary.diff_preview.push(SyncDiffItem {
                    kind: SyncDiffKind::RemoveMember,
                    subject: user.email,
                    detail: "Missing from LDAP snapshot; removed from this organization".to_owned(),
                });
            }
        }
    } else if config.auto_suspend && !snapshot.users.is_empty() {
        // Auto-suspend users missing from a non-empty LDAP snapshot
        for (subject, mut ei) in existing_by_subject {
            if seen_subjects.contains(&subject) {
                continue;
            }
            let Some(mut user) = User::find(ei.user_id).await? else {
                continue;
            };
            if user.is_super_admin || user.auth_source == "local" {
                continue;
            }
            if user.suspended_at.is_none() {
                let now = laravel::now();
                update!(user {
                    suspended_at: Some(now.clone()),
                })
                .await?;
                update!(ei {
                    suspended_by_directory: true,
                    last_synced_at: Some(now),
                })
                .await?;
                summary.users_suspended += 1;
                summary.diff_preview.push(SyncDiffItem {
                    kind: SyncDiffKind::SuspendUser,
                    subject: user.email,
                    detail: "User missing from LDAP snapshot; suspended by directory".to_owned(),
                });
            }
        }
    }

    let status = if summary.warnings.is_empty() {
        "success"
    } else {
        "partial"
    };
    let finished_at = laravel::now();
    update!(sync_log {
        status,
        users_scanned: summary.users_scanned as i32,
        users_created: summary.users_created as i32,
        users_updated: summary.users_updated as i32,
        users_suspended: summary.users_suspended as i32,
        groups_synced: summary.groups_synced as i32,
        summary_json: serde_json::to_value(&summary).unwrap_or_else(|_| json!({})),
        finished_at: Some(finished_at.clone()),
    })
    .await?;

    update!(*config {
        last_synced_at: Some(finished_at),
        last_sync_status: Some(status),
    })
    .await?;

    Ok(summary)
}

/// Accounts a directory never closes or removes.
fn is_directory_exempt(user: &User) -> bool {
    user.is_super_admin || user.auth_source == "local"
}

/// The membership to end for someone the directory no longer returns. Owners stay, and so does
/// anyone another directory of the same organization still provides.
async fn removable_membership(
    config: &DirectoryConfig,
    identity: &ExternalIdentity,
    user: &User,
) -> laravel::Result<Option<OrganizationMember>> {
    if is_directory_exempt(user) {
        return Ok(None);
    }
    let provided_elsewhere = ExternalIdentity::query()
        .filter(
            ExternalIdentity::organization_id.eq(config.organization_id)
                & ExternalIdentity::user_id.eq(user.id)
                & ExternalIdentity::provider_type.eq("ldap")
                & ExternalIdentity::suspended_by_directory.eq(false)
                & ExternalIdentity::id.ne(identity.id),
        )
        .exists()
        .await?;
    if provided_elsewhere {
        return Ok(None);
    }
    let member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(config.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    Ok(member.filter(|member| member.role != OrgRole::Owner))
}

struct UpsertOutcome {
    diff: Option<SyncDiffItem>,
    memberships_added: usize,
    memberships_removed: usize,
    warning: Option<String>,
}

async fn upsert_directory_user_and_groups(
    config: &DirectoryConfig,
    provider_key: &str,
    dir_user: &DirectoryUser,
    existing_by_subject: &mut HashMap<String, ExternalIdentity>,
    _ext_to_slug: &HashMap<String, String>,
) -> laravel::Result<UpsertOutcome> {
    let email_lower = dir_user.email.trim().to_ascii_lowercase();
    let display_name = if dir_user.display_name.trim().is_empty() {
        dir_user.username.trim().to_owned()
    } else {
        dir_user.display_name.trim().to_owned()
    };
    let now = laravel::now();

    if let Some(mut ei) = existing_by_subject.get(&dir_user.external_subject).cloned() {
        let Some(mut user) = User::find(ei.user_id).await? else {
            return Ok(UpsertOutcome {
                diff: None,
                memberships_added: 0,
                memberships_removed: 0,
                warning: None,
            });
        };

        if user.auth_source == "local" && user.is_super_admin {
            return Ok(UpsertOutcome {
                diff: None,
                memberships_added: 0,
                memberships_removed: 0,
                warning: Some(format!(
                    "Skipped overwriting local break-glass super-admin '{}'",
                    user.email
                )),
            });
        }

        let mut diff_kind = SyncDiffKind::UpdateUser;
        let mut detail = "Updated profile from LDAP".to_owned();

        if dir_user.is_disabled {
            if config.auto_suspend && !user.is_super_admin && user.auth_source != "local" {
                if user.suspended_at.is_none() {
                    update!(user {
                        suspended_at: Some(now.clone()),
                    })
                    .await?;
                    update!(ei {
                        suspended_by_directory: true,
                        last_synced_at: Some(now.clone()),
                    })
                    .await?;
                    diff_kind = SyncDiffKind::SuspendUser;
                    detail = "Suspended because LDAP account is disabled".to_owned();
                } else {
                    update!(ei {
                        last_synced_at: Some(now.clone()),
                    })
                    .await?;
                }
            }
        } else {
            if user.suspended_at.is_some() && ei.suspended_by_directory {
                update!(user { suspended_at: None }).await?;
                update!(ei {
                    suspended_by_directory: false,
                })
                .await?;
                diff_kind = SyncDiffKind::ReactivateUser;
                detail = "Reactivated after LDAP account re-enabled".to_owned();
            }

            update!(user {
                name: &display_name,
                job_title: dir_user.job_title.as_deref(),
                department: dir_user.department.as_deref(),
            })
            .await?;
        }

        update!(ei {
            external_username: Some(dir_user.username.trim()),
            raw_attributes: dir_user.raw_attributes.clone(),
            last_synced_at: Some(now.clone()),
        })
        .await?;
        existing_by_subject.insert(dir_user.external_subject.clone(), ei);

        ensure_org_membership(config.organization_id, user.id).await?;
        let (_, added, removed) =
            reconcile_user_mapped_groups(config.organization_id, user.id, &dir_user.groups, &config.group_mapping)
                .await?;

        return Ok(UpsertOutcome {
            diff: Some(SyncDiffItem {
                kind: diff_kind,
                subject: user.email,
                detail,
            }),
            memberships_added: added,
            memberships_removed: removed,
            warning: None,
        });
    }

    // No ExternalIdentity yet: check by email
    if let Some(mut existing_user) = User::first_where(User::email.eq(&email_lower)).await? {
        if existing_user.auth_source == "local" && existing_user.is_super_admin {
            return Ok(UpsertOutcome {
                diff: None,
                memberships_added: 0,
                memberships_removed: 0,
                warning: Some(format!(
                    "Blocked directory takeover of local break-glass super-admin '{}'",
                    existing_user.email
                )),
            });
        }

        let mut diff_kind = SyncDiffKind::UpdateUser;
        let mut detail = "Linked existing user to LDAP identity".to_owned();
        let mut suspended_by_dir = false;

        if dir_user.is_disabled
            && config.auto_suspend
            && !existing_user.is_super_admin
            && existing_user.auth_source != "local"
        {
            if existing_user.suspended_at.is_none() {
                update!(existing_user {
                    suspended_at: Some(now.clone()),
                })
                .await?;
                diff_kind = SyncDiffKind::SuspendUser;
                detail = "Linked and suspended because LDAP account is disabled".to_owned();
            }
            suspended_by_dir = true;
        } else {
            update!(existing_user {
                name: &display_name,
                job_title: dir_user.job_title.as_deref(),
                department: dir_user.department.as_deref(),
            })
            .await?;
        }

        let ei = create!(ExternalIdentity {
            organization_id: config.organization_id,
            user_id: existing_user.id,
            provider_type: "ldap",
            provider_key,
            external_subject: &dir_user.external_subject,
            external_username: Some(dir_user.username.trim()),
            raw_attributes: dir_user.raw_attributes.clone(),
            suspended_by_directory: suspended_by_dir,
            last_synced_at: Some(now.clone()),
        })
        .await?;
        existing_by_subject.insert(dir_user.external_subject.clone(), ei);

        ensure_org_membership(config.organization_id, existing_user.id).await?;
        let (_, added, removed) = reconcile_user_mapped_groups(
            config.organization_id,
            existing_user.id,
            &dir_user.groups,
            &config.group_mapping,
        )
        .await?;

        return Ok(UpsertOutcome {
            diff: Some(SyncDiffItem {
                kind: diff_kind,
                subject: existing_user.email,
                detail,
            }),
            memberships_added: added,
            memberships_removed: removed,
            warning: None,
        });
    }

    if !config.auto_provision || dir_user.is_disabled {
        return Ok(UpsertOutcome {
            diff: None,
            memberships_added: 0,
            memberships_removed: 0,
            warning: None,
        });
    }

    let user = create!(User {
        name: &display_name,
        email: &email_lower,
        email_verified_at: Some(now.clone()),
        job_title: dir_user.job_title.as_deref(),
        department: dir_user.department.as_deref(),
        timezone: "UTC",
        locale: "en",
        theme: "system",
        auth_source: "ldap",
        is_super_admin: false,
        active_organization_id: Some(config.organization_id),
    })
    .await?;

    ensure_org_membership(config.organization_id, user.id).await?;

    let ei = create!(ExternalIdentity {
        organization_id: config.organization_id,
        user_id: user.id,
        provider_type: "ldap",
        provider_key,
        external_subject: &dir_user.external_subject,
        external_username: Some(dir_user.username.trim()),
        raw_attributes: dir_user.raw_attributes.clone(),
        suspended_by_directory: false,
        last_synced_at: Some(now),
    })
    .await?;
    existing_by_subject.insert(dir_user.external_subject.clone(), ei);

    let (_, added, removed) =
        reconcile_user_mapped_groups(config.organization_id, user.id, &dir_user.groups, &config.group_mapping).await?;

    Ok(UpsertOutcome {
        diff: Some(SyncDiffItem {
            kind: SyncDiffKind::CreateUser,
            subject: user.email,
            detail: "Provisioned new user from LDAP".to_owned(),
        }),
        memberships_added: added,
        memberships_removed: removed,
        warning: None,
    })
}

pub async fn ensure_org_membership(organization_id: u64, user_id: u64) -> laravel::Result<()> {
    let exists = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user_id))
        .exists()
        .await?;
    if !exists {
        create!(OrganizationMember {
            organization_id,
            user_id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }
    Ok(())
}

async fn finalize_sync_failure(
    config: &mut DirectoryConfig,
    sync_log: &mut PluginSyncLog,
    error_message: &str,
) -> laravel::Result<SyncSummary> {
    let finished_at = laravel::now();
    let summary = SyncSummary {
        dry_run: false,
        warnings: vec![error_message.to_owned()],
        ..Default::default()
    };
    update!(*sync_log {
        status: "failed",
        summary_json: serde_json::to_value(&summary).unwrap_or_else(|_| json!({})),
        error_message: Some(error_message),
        finished_at: Some(finished_at.clone()),
    })
    .await?;
    update!(*config {
        last_synced_at: Some(finished_at),
        last_sync_status: Some("failed"),
    })
    .await?;
    Ok(summary)
}
