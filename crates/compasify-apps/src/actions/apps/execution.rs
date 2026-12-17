use integration_sdk::{
    app_grants::{Actor, Grants, Invocation, Permit, Policy, Resource, Source, decide},
    app_manifest::Capability,
};
use laravel::{abort_unless, auth::Access, prelude::*};

use super::{current_actor, namespace::validate_release, project_in_scope};
use crate::models::{Organization, OrganizationPolicy, PersonalApiToken, ProjectPolicy, User};

/// Supplied by the authenticator or recovered from the original trusted job
/// payload. No token hash, header or credential body crosses the app boundary.
pub struct Caller<'a> {
    pub user: &'a User,
    pub source: Source,
    pub token_id: Option<u64>,
}

fn token_scope(cap: Capability) -> &'static str {
    use Capability::*;
    match cap {
        IssueRead => "read:issues",
        IssueWrite => "write:issues",
        DocsRead => "read:docs",
        DocsWrite => "write:docs",
        SyncRead => "read:sync",
        SyncWrite => "write:sync",
        DatabaseRead => "read:app-database",
        DatabaseWrite => "write:app-database",
        KvRead => "read:app-kv",
        KvWrite => "write:app-kv",
        HttpOutbound => "app:http:outbound",
    }
}

/// Called before returning private descriptors and before dispatch. On the
/// effect path the caller must load current policy rows under the same lock.
pub async fn authorize_call(
    caller: &Caller<'_>,
    policy: &Policy<'_>,
    invocation: &Invocation,
) -> laravel::Result<Permit> {
    use Capability::*;
    abort_unless(
        caller.user.id == invocation.actor_id
            && caller.token_id == invocation.token_id
            && caller.source == invocation.source,
        403,
    )?;
    abort_unless(
        validate_release(policy.release, policy.support, None).is_ok() && policy.effective().is_ok(),
        403,
    )?;
    let user = current_actor(caller.user.id).await?;
    let scope = policy.scope;
    abort_unless(
        scope == invocation.scope && invocation.resource.project_id() == scope.project_id,
        404,
    )?;
    let org = Organization::find_or_fail(scope.organization_id).await?;
    let member = OrganizationPolicy::membership(&user, &org).await?.or_abort(404)?;
    let admin = member.role.is_admin();
    let project = project_in_scope(scope).await?;
    if let Some(p) = &project {
        user.authorize(ProjectPolicy::view, p).await?;
    }
    let can_edit = match invocation.resource {
        Resource::Issue { project_id, issue_id } => {
            let issue = crate::host::current()
                .resolve_issue_access(&user, issue_id)
                .await?
                .or_abort(404)?;
            abort_unless(
                issue.project_id == project_id && issue.organization_id == scope.organization_id && issue.can_view,
                404,
            )?;
            issue.can_update
        }
        Resource::Project(_) => {
            if let Some(p) = &project {
                ProjectPolicy::update(&user, p).await? == Access::allow()
            } else {
                false
            }
        }
        Resource::Organization => admin,
    };
    let token_grants = if let Some(id) = caller.token_id {
        let token = PersonalApiToken::find_or_fail(id).await?;
        abort_unless(
            token.user_id == user.id
                && token.expires_at.is_none_or(|t| t > laravel::now().timestamp())
                && scope.project_id.map_or_else(
                    || token.restricted_project_ids().is_none(),
                    |id| token.allows_project(id),
                ),
            403,
        )?;
        Some(
            invocation
                .required
                .iter()
                .copied()
                .filter(|&cap| token.allows_scope(token_scope(cap)))
                .collect::<Grants>(),
        )
    } else {
        None
    };
    let mut resource_grants = Grants::new();
    for &cap in &invocation.required {
        let allowed = match cap {
            IssueRead => matches!(invocation.resource, Resource::Issue { .. }),
            IssueWrite => matches!(invocation.resource, Resource::Issue { .. }) && can_edit,
            DatabaseRead | KvRead | DocsRead => true,
            DatabaseWrite | KvWrite | DocsWrite | HttpOutbound => can_edit,
            SyncRead | SyncWrite => {
                admin && matches!(invocation.resource, Resource::Project(_)) && (cap == SyncRead || can_edit)
            }
        };
        if allowed {
            resource_grants.insert(cap);
        }
    }
    let actor = Actor {
        id: user.id,
        scope,
        source: caller.source,
        token_id: caller.token_id,
        token_grants: token_grants.as_ref(),
        actor_grants: &resource_grants,
        resource: invocation.resource,
        resource_grants: &resource_grants,
    };
    let now_ms = u64::try_from(laravel::now().timestamp().as_millisecond())
        .ok()
        .or_abort(403)?;
    decide(policy, &actor, invocation, now_ms).ok().or_abort(403)
}

/// Revalidate original identity, scope, generation and grant intersection in
/// the same transaction immediately before committing each side effect.
pub async fn recheck_call(caller: &Caller<'_>, policy: &Policy<'_>, original: &Permit) -> laravel::Result<()> {
    let current = authorize_call(caller, policy, original.request()).await?;
    abort_unless(&current == original, 403)
}
