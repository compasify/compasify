use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    GranteeType, Group, OrganizationMember, OrganizationPolicy, PermissionScheme, PermissionSchemeGrant, Project,
    ProjectPermission, ProjectRole, User,
};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[derive(Clone, Debug)]
pub struct GrantSpecInput {
    pub permission: ProjectPermission,
    pub grantee_type: GranteeType,
    pub grantee_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateSchemeInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[serde(default)]
    pub grants: Vec<GrantSpecInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSchemeInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub grants: Option<Vec<GrantSpecInput>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateProjectRoleInput {
    #[validate(required, max_length(100))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    pub copy_from_role_id: Option<u64>,
}

#[derive(Serialize)]
pub struct SchemeWithGrantsDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub is_default: bool,
    pub grants: Vec<PermissionSchemeGrant>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let can_manage = user.can(OrganizationPolicy::manage_schemes, &org).await?;

    let schemes = PermissionScheme::query()
        .filter(PermissionScheme::organization_id.eq(org.id))
        .with(PermissionScheme::grants)
        .order_by(PermissionScheme::id)
        .get()
        .await?;

    let scheme_dtos: Vec<SchemeWithGrantsDto> = schemes
        .into_iter()
        .map(|s| SchemeWithGrantsDto {
            id: s.id,
            organization_id: s.organization_id,
            name: s.name,
            description: s.description,
            is_default: s.is_default,
            grants: s.grants.to_vec(),
        })
        .collect();

    let roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id))
        .order_by(ProjectRole::id)
        .get()
        .await?;

    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name)
        .get()
        .await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<_> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let permissions: Vec<&'static str> = ProjectPermission::ALL.iter().map(ProjectPermission::as_str).collect();

    Ok(inertia::render(
        "Organizations/PermissionSchemes",
        props! {
            "organization" => org,
            "schemes" => scheme_dtos,
            "roles" => roles,
            "groups" => groups,
            "users" => users,
            "permissions" => permissions,
            "canManage" => can_manage,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<CreateSchemeInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let created_scheme = db::transaction(async |_| {
        let scheme = create!(PermissionScheme {
            organization_id: org.id,
            name: input.name.trim(),
            description: input.description.as_deref(),
            is_default: false,
        })
        .await?;

        for g in input.grants {
            create!(PermissionSchemeGrant {
                permission_scheme_id: scheme.id,
                permission: g.permission,
                grantee_type: g.grantee_type,
                grantee_id: g.grantee_id,
            })
            .await?;
        }

        Ok(scheme)
    })
    .await?;

    let _ = AuditLogger::record(
        org.id,
        Some(user.id),
        "permission_schemes",
        "permission_scheme.created",
        Some("PermissionScheme"),
        Some(created_scheme.id),
        format!("Created permission scheme '{}'", created_scheme.name),
        serde_json::json!({}),
        None,
    )
    .await;

    inertia::flash("toast", "Permission scheme created.")?;
    Ok(Redirect::back())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Params(scheme_id): Params<u64>,
    Valid(input): Valid<UpdateSchemeInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let mut scheme = PermissionScheme::find_or_fail(scheme_id).await?;
    laravel::abort_unless(scheme.organization_id == org.id, 404)?;

    db::transaction(async |_| {
        if let Sometimes::Present(name) = &input.name {
            update!(scheme { name: name.trim() }).await?;
        }
        if let Sometimes::Present(desc) = &input.description {
            update!(scheme {
                description: desc.as_deref(),
            })
            .await?;
        }

        if let Some(grants) = input.grants {
            PermissionSchemeGrant::query()
                .filter(PermissionSchemeGrant::permission_scheme_id.eq(scheme.id))
                .delete()
                .await?;

            for g in grants {
                create!(PermissionSchemeGrant {
                    permission_scheme_id: scheme.id,
                    permission: g.permission,
                    grantee_type: g.grantee_type,
                    grantee_id: g.grantee_id,
                })
                .await?;
            }
        }

        Ok(())
    })
    .await?;

    let _ = AuditLogger::record(
        org.id,
        Some(user.id),
        "permission_schemes",
        "permission_scheme.updated",
        Some("PermissionScheme"),
        Some(scheme_id),
        format!("Updated permission scheme '{}'", scheme.name),
        serde_json::json!({}),
        None,
    )
    .await;

    inertia::flash("toast", "Permission scheme updated.")?;
    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(scheme_id): Params<u64>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let scheme = PermissionScheme::find_or_fail(scheme_id).await?;
    laravel::abort_unless(scheme.organization_id == org.id, 404)?;

    if scheme.is_default {
        laravel::abort!(422, "The default permission scheme cannot be deleted.");
    }

    let in_use = Project::query()
        .filter(Project::permission_scheme_id.eq(scheme.id))
        .exists()
        .await?;
    if in_use {
        laravel::abort!(
            422,
            "Reassign projects using this permission scheme before deleting it."
        );
    }

    let scheme_name = scheme.name.clone();
    scheme.delete().await?;
    let _ = AuditLogger::record(
        org.id,
        Some(user.id),
        "permission_schemes",
        "permission_scheme.deleted",
        Some("PermissionScheme"),
        Some(scheme_id),
        format!("Deleted permission scheme '{scheme_name}'"),
        serde_json::json!({}),
        None,
    )
    .await;
    inertia::flash("toast", "Permission scheme deleted.")?;
    Ok(Redirect::back())
}

pub async fn roles_index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;

    let roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id))
        .order_by(ProjectRole::id)
        .get()
        .await?;

    if request.wants_json() {
        return Ok(Json(roles).into_response());
    }

    Ok(Redirect::to("/organizations/permission-schemes").into_response())
}

pub async fn roles_store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<CreateProjectRoleInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let exists = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq(input.name.trim()))
        .exists()
        .await?;
    if exists {
        invalid!(name => "A project role with this name already exists.");
    }

    let source_role = if let Some(source_id) = input.copy_from_role_id {
        let candidate = ProjectRole::first_where(
            ProjectRole::id.eq(source_id) & ProjectRole::organization_id.eq(org.id),
        )
        .await?;
        if candidate.is_none() {
            invalid!(copy_from_role_id => "Selected template role was not found in this organization.");
        }
        candidate
    } else {
        None
    };

    db::transaction(async |_| {
        let created_role = create!(ProjectRole {
            organization_id: org.id,
            name: input.name.trim(),
            description: input.description.as_deref(),
            is_system: false,
        })
        .await?;

        if let Some(ref template_role) = source_role {
            let org_scheme_ids: Vec<u64> = PermissionScheme::query()
                .filter(PermissionScheme::organization_id.eq(org.id))
                .pluck(PermissionScheme::id)
                .await?;
            if !org_scheme_ids.is_empty() {
                let template_grants = PermissionSchemeGrant::query()
                    .filter(
                        PermissionSchemeGrant::permission_scheme_id.is_in(org_scheme_ids)
                            & PermissionSchemeGrant::grantee_type.eq(GranteeType::ProjectRole)
                            & PermissionSchemeGrant::grantee_id.eq(template_role.id),
                    )
                    .get()
                    .await?;
                for g in template_grants {
                    create!(PermissionSchemeGrant {
                        permission_scheme_id: g.permission_scheme_id,
                        permission: g.permission,
                        grantee_type: GranteeType::ProjectRole,
                        grantee_id: Some(created_role.id),
                    })
                    .await?;
                }
            }
        }

        Ok::<(), laravel::Error>(())
    })
    .await?;

    inertia::flash("toast", "Project role created.")?;
    Ok(Redirect::back())
}

pub async fn roles_destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(role_id): Params<u64>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let role = ProjectRole::find_or_fail(role_id).await?;
    laravel::abort_unless(role.organization_id == org.id, 404)?;

    if role.is_system {
        laravel::abort!(422, "System project roles cannot be deleted.");
    }

    db::transaction(async |_| {
        let org_scheme_ids: Vec<u64> = PermissionScheme::query()
            .filter(PermissionScheme::organization_id.eq(org.id))
            .pluck(PermissionScheme::id)
            .await?;
        if !org_scheme_ids.is_empty() {
            PermissionSchemeGrant::query()
                .filter(
                    PermissionSchemeGrant::permission_scheme_id.is_in(org_scheme_ids)
                        & PermissionSchemeGrant::grantee_type.eq(GranteeType::ProjectRole)
                        & PermissionSchemeGrant::grantee_id.eq(role.id),
                )
                .delete()
                .await?;
        }
        role.delete().await?;
        Ok::<(), laravel::Error>(())
    })
    .await?;

    inertia::flash("toast", "Project role deleted.")?;
    Ok(Redirect::back())
}
