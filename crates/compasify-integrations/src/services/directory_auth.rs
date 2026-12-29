use integration_ldap::LdapDirectoryPlugin;
use integration_sdk::DirectoryProvider;
use laravel::model::{create, update};

use crate::actions::directory::sync::{
    build_provider_config, directory_provider_key, ensure_org_membership, reconcile_user_mapped_groups,
};
use crate::models::{DirectoryConfig, ExternalIdentity, OrgRole, OrganizationDomain, OrganizationMember, User};

pub enum DirectoryAuthOutcome {
    Authenticated(Box<User>),
    Suspended(String),
    NoMatch { warnings: Vec<String> },
}

pub async fn authenticate_via_directories(identifier: &str, password: &str) -> laravel::Result<DirectoryAuthOutcome> {
    authenticate_via_directories_scoped(identifier, password, None).await
}

pub async fn authenticate_via_directories_scoped(
    identifier: &str,
    password: &str,
    organization_id: Option<u64>,
) -> laravel::Result<DirectoryAuthOutcome> {
    let trimmed = identifier.trim();
    if trimmed.is_empty() || password.is_empty() {
        return Ok(DirectoryAuthOutcome::NoMatch { warnings: Vec::new() });
    }

    let resolved_org_id = if let Some(org_id) = organization_id {
        Some(org_id)
    } else if let Some((_, domain_raw)) = trimmed.split_once('@') {
        let domain = domain_raw.trim().to_ascii_lowercase();
        if domain.is_empty() {
            None
        } else {
            OrganizationDomain::first_where(
                OrganizationDomain::domain.eq(&domain) & OrganizationDomain::verified_at.is_not_null(),
            )
            .await?
            .map(|d| d.organization_id)
        }
    } else {
        None
    };

    let disabled = compasify_core::services::organization_lifecycle::disabled_ids().await?;
    let configs = if let Some(org_id) = resolved_org_id {
        DirectoryConfig::query()
            .filter(
                DirectoryConfig::is_active.eq(true)
                    & DirectoryConfig::organization_id.eq(org_id)
                    & DirectoryConfig::organization_id.is_not_in(disabled),
            )
            .order_by(DirectoryConfig::id.asc())
            .get()
            .await?
    } else {
        DirectoryConfig::query()
            .filter(DirectoryConfig::is_active.eq(true) & DirectoryConfig::organization_id.is_not_in(disabled))
            .order_by(DirectoryConfig::id.asc())
            .get()
            .await?
    };

    if configs.is_empty() {
        return Ok(DirectoryAuthOutcome::NoMatch { warnings: Vec::new() });
    }

    let plugin = LdapDirectoryPlugin::new();
    let mut warnings = Vec::new();

    for cfg in configs {
        let (provider_cfg, secrets) = match build_provider_config(&cfg) {
            Ok(pair) => pair,
            Err(err) => {
                tracing::warn!(
                    directory_id = cfg.id,
                    organization_id = cfg.organization_id,
                    error = %err,
                    "Directory config decryption/build error; continuing to next directory"
                );
                warnings.push(format!("Directory '{}' configuration error: {err}", cfg.name));
                continue;
            }
        };

        let dir_user = match plugin
            .authenticate_user(&provider_cfg, &secrets, trimmed, password)
            .await
        {
            Ok(Some(user)) => user,
            Ok(None) => continue,
            Err(err) => {
                // Fault isolation: log error without any secret and continue trying other active directories.
                tracing::warn!(
                    directory_id = cfg.id,
                    organization_id = cfg.organization_id,
                    error = %err,
                    "LDAP authentication request failed; continuing to next active directory"
                );
                warnings.push(format!("Directory '{}' unreachable or failed: {err}", cfg.name));
                continue;
            }
        };

        if dir_user.is_disabled {
            return Ok(DirectoryAuthOutcome::Suspended(
                "This directory account is disabled.".to_owned(),
            ));
        }

        let email_lower = dir_user.email.trim().to_ascii_lowercase();
        if email_lower.is_empty() || !email_lower.contains('@') {
            warnings.push(format!(
                "LDAP user '{}' ({}) has no valid email attribute.",
                dir_user.username, dir_user.external_subject
            ));
            continue;
        }

        let provider_key = directory_provider_key(cfg.id);
        let now = laravel::now();
        let display_name = if dir_user.display_name.trim().is_empty() {
            dir_user.username.trim().to_owned()
        } else {
            dir_user.display_name.trim().to_owned()
        };

        if let Some(mut ei) = ExternalIdentity::first_where(
            ExternalIdentity::provider_type.eq("ldap")
                & ExternalIdentity::provider_key.eq(&provider_key)
                & ExternalIdentity::external_subject.eq(&dir_user.external_subject),
        )
        .await?
        {
            let Some(mut user) = User::find(ei.user_id).await? else {
                continue;
            };

            if user.auth_source == "local" && user.is_super_admin {
                continue;
            }

            if user.suspended_at.is_some() && !ei.suspended_by_directory {
                return Ok(DirectoryAuthOutcome::Suspended(
                    "This account has been suspended.".to_owned(),
                ));
            }

            if user.suspended_at.is_some() && ei.suspended_by_directory {
                update!(user { suspended_at: None }).await?;
                update!(ei {
                    suspended_by_directory: false,
                })
                .await?;
            }

            update!(user {
                name: &display_name,
                job_title: dir_user.job_title.as_deref(),
                department: dir_user.department.as_deref(),
            })
            .await?;

            update!(ei {
                external_username: Some(dir_user.username.trim()),
                raw_attributes: dir_user.raw_attributes.clone(),
                last_synced_at: Some(now),
            })
            .await?;

            ensure_org_membership(cfg.organization_id, user.id).await?;
            reconcile_user_mapped_groups(cfg.organization_id, user.id, &dir_user.groups, &cfg.group_mapping).await?;

            return Ok(DirectoryAuthOutcome::Authenticated(Box::new(user)));
        }

        if let Some(mut existing_user) = User::first_where(User::email.eq(&email_lower)).await? {
            if existing_user.auth_source == "local" && existing_user.is_super_admin {
                continue;
            }
            if existing_user.suspended_at.is_some() {
                return Ok(DirectoryAuthOutcome::Suspended(
                    "This account has been suspended.".to_owned(),
                ));
            }

            update!(existing_user {
                name: &display_name,
                job_title: dir_user.job_title.as_deref(),
                department: dir_user.department.as_deref(),
            })
            .await?;

            create!(ExternalIdentity {
                organization_id: cfg.organization_id,
                user_id: existing_user.id,
                provider_type: "ldap",
                provider_key: &provider_key,
                external_subject: &dir_user.external_subject,
                external_username: Some(dir_user.username.trim()),
                raw_attributes: dir_user.raw_attributes.clone(),
                suspended_by_directory: false,
                last_synced_at: Some(now),
            })
            .await?;

            ensure_org_membership(cfg.organization_id, existing_user.id).await?;
            reconcile_user_mapped_groups(
                cfg.organization_id,
                existing_user.id,
                &dir_user.groups,
                &cfg.group_mapping,
            )
            .await?;

            return Ok(DirectoryAuthOutcome::Authenticated(Box::new(existing_user)));
        }

        if !cfg.auto_provision {
            continue;
        }

        let new_user = create!(User {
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
            active_organization_id: Some(cfg.organization_id),
        })
        .await?;

        create!(OrganizationMember {
            organization_id: cfg.organization_id,
            user_id: new_user.id,
            role: OrgRole::Member,
            joined_at: now.clone(),
        })
        .await?;

        create!(ExternalIdentity {
            organization_id: cfg.organization_id,
            user_id: new_user.id,
            provider_type: "ldap",
            provider_key: &provider_key,
            external_subject: &dir_user.external_subject,
            external_username: Some(dir_user.username.trim()),
            raw_attributes: dir_user.raw_attributes.clone(),
            suspended_by_directory: false,
            last_synced_at: Some(now),
        })
        .await?;

        reconcile_user_mapped_groups(cfg.organization_id, new_user.id, &dir_user.groups, &cfg.group_mapping).await?;

        return Ok(DirectoryAuthOutcome::Authenticated(Box::new(new_user)));
    }

    Ok(DirectoryAuthOutcome::NoMatch { warnings })
}
