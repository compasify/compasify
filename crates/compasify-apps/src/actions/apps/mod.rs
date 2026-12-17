//! Server boundaries for new apps. Existing M6/M7 plugins keep their own
//! installation resolution, JSON descriptors and default behavior.
pub mod catalog;
pub mod companions;
pub mod development;
pub mod egress;
mod execution;
pub mod host;
pub mod kv;
pub mod namespace;
pub mod packages;
pub mod tool_registry;
pub mod wasm;

use crate::models::{Organization, OrganizationPolicy, PluginInstallation, PluginInstallationPolicy, Project, User};
pub use execution::{Caller, authorize_call, recheck_call};
use integration_sdk::app_grants::{Scope, Source, SystemPolicy};
use laravel::{abort_unless, prelude::*};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemAction {
    Upload,
    Approve,
    Deploy,
    Upgrade,
    Rollback,
    InstallSystem,
    DropSchema,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TenantAction {
    Install,
    Configure,
    Enable,
    Disable,
    Uninstall,
    RestoreInheritance,
}

/// Admin credentials are allowed only at authenticated management boundaries.
/// Workers must load the original requesting user, never a service impersonation.
fn allowed_source(source: Source) -> bool {
    matches!(source, Source::Session | Source::Cli | Source::Worker)
}

async fn current_actor(user_id: u64) -> laravel::Result<User> {
    let user = User::find_or_fail(user_id).await?;
    abort_unless(user.suspended_at.is_none() && !user.is_agent(), 403)?;
    Ok(user)
}

pub async fn authorize_system(actor: &User, source: Source, _action: SystemAction) -> laravel::Result<()> {
    abort_unless(allowed_source(source), 403)?;
    let user = current_actor(actor.id).await?;
    abort_unless(user.is_super_admin, 403)
}

async fn project_in_scope(scope: Scope) -> laravel::Result<Option<Project>> {
    if let Some(id) = scope.project_id {
        let project = Project::find_or_fail(id).await?;
        abort_unless(
            project.organization_id == scope.organization_id && project.archived_at.is_none(),
            404,
        )?;
        return Ok(Some(project));
    }
    Ok(None)
}

/// Only the host supplies the current system policy and the expected app
/// binding. Call in the same transaction as the management action.
/// No action here can reveal a secret value, regardless of administrator role.
pub async fn authorize_tenant(
    actor: &User,
    source: Source,
    scope: Scope,
    app_id: &str,
    installation_id: Option<u64>,
    policy: SystemPolicy,
    action: TenantAction,
) -> laravel::Result<()> {
    use integration_sdk::app_manifest::canonical_id;
    abort_unless(
        allowed_source(source) && canonical_id(app_id).as_deref() == Ok(app_id),
        403,
    )?;
    let user = current_actor(actor.id).await?;
    let org = Organization::find_or_fail(scope.organization_id).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    project_in_scope(scope).await?;
    if matches!(policy, SystemPolicy::Blocked) {
        abort_unless(matches!(action, TenantAction::Disable | TenantAction::Uninstall), 403)?;
    }
    if let SystemPolicy::Required { policy_id } = policy {
        abort_unless(policy_id != 0 && action == TenantAction::Configure, 403)?;
    }
    match (action, installation_id) {
        (TenantAction::Install, None) => Ok(()),
        (TenantAction::Install, Some(_)) | (_, None) => laravel::abort_unless(false, 403),
        (_, Some(id)) => {
            let row = PluginInstallation::find_or_fail(id).await?;
            abort_unless(
                row.organization_id == scope.organization_id
                    && row.project_id == scope.project_id
                    && row.plugin_id == app_id,
                404,
            )?;
            user.authorize(PluginInstallationPolicy::manage, &row).await?;
            Ok(())
        }
    }
}
