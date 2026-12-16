use laravel::db;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::http::handlers::projects::RoleAssignmentDto;
use crate::models::{
    Group, OrganizationMember, Project, ProjectAccessLevel, ProjectPolicy, ProjectRole, ProjectRoleAssignment,
    SubjectType, User,
};
use crate::services::audit_logger::AuditLogger;

#[derive(Serialize)]
pub struct ProjectShareGroupDto {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub is_system: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProjectAccessInput {
    #[validate(required)]
    pub access_level: ProjectAccessLevel,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let (roles, groups, org_members, assignments) = tokio::try_join!(
        ProjectRole::query()
            .filter(ProjectRole::organization_id.eq(project.organization_id))
            .order_by(ProjectRole::id)
            .get(),
        Group::query()
            .filter(Group::organization_id.eq(project.organization_id))
            .order_by(Group::name)
            .get(),
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(project.organization_id))
            .with(OrganizationMember::user)
            .get(),
        ProjectRoleAssignment::query()
            .filter(ProjectRoleAssignment::project_id.eq(project.id))
            .with(ProjectRoleAssignment::project_role)
            .order_by(ProjectRoleAssignment::id)
            .get(),
    )?;

    let users: Vec<_> = org_members.into_iter().map(|m| m.user.to_summary()).collect();
    let group_dtos: Vec<ProjectShareGroupDto> = groups
        .iter()
        .map(|g| ProjectShareGroupDto {
            id: g.id,
            name: g.name.clone(),
            slug: g.slug.clone(),
            is_system: g.is_system,
        })
        .collect();

    let role_assignments: Vec<RoleAssignmentDto> = assignments
        .into_iter()
        .map(|a| {
            let subject_label = match a.subject_type {
                SubjectType::User => users
                    .iter()
                    .find(|u| u.id == a.subject_id)
                    .map(|u| format!("{} ({})", u.name, u.email))
                    .unwrap_or_else(|| format!("User #{}", a.subject_id)),
                SubjectType::Group => groups
                    .iter()
                    .find(|g| g.id == a.subject_id)
                    .map(|g| g.name.clone())
                    .unwrap_or_else(|| format!("Group #{}", a.subject_id)),
            };
            RoleAssignmentDto {
                id: a.id,
                project_role_id: a.project_role_id,
                role_name: a.project_role.name.clone(),
                subject_type: a.subject_type,
                subject_id: a.subject_id,
                subject_label,
            }
        })
        .collect();

    Ok(Json(json!({
        "access_level": project.access_level,
        "can_administer": can_administer,
        "roles": roles,
        "groups": group_dtos,
        "users": users,
        "role_assignments": role_assignments,
    })))
}

pub async fn update_access(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
    input: ValidRequest<UpdateProjectAccessInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;
    let (form, request) = input.into_parts();

    db::transaction(async |_| {
        update!(project {
            access_level: form.access_level,
        })
        .await?;

        let users_group =
            Group::first_where(Group::organization_id.eq(project.organization_id) & Group::slug.eq("users")).await?;

        if let Some(group) = users_group {
            let roles = ProjectRole::query()
                .filter(ProjectRole::organization_id.eq(project.organization_id))
                .get()
                .await?;

            let dev_viewer_role_ids: Vec<u64> = roles
                .iter()
                .filter(|r| r.name == "Developers" || r.name == "Viewers")
                .map(|r| r.id)
                .collect();

            if !dev_viewer_role_ids.is_empty() {
                ProjectRoleAssignment::query()
                    .filter(
                        ProjectRoleAssignment::project_id.eq(project.id)
                            & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                            & ProjectRoleAssignment::subject_id.eq(group.id)
                            & ProjectRoleAssignment::project_role_id.is_in(&dev_viewer_role_ids),
                    )
                    .delete()
                    .await?;
            }

            let target_role_name = match form.access_level {
                ProjectAccessLevel::Open => Some("Developers"),
                ProjectAccessLevel::Limited => Some("Viewers"),
                ProjectAccessLevel::Private => None,
            };

            if let Some(role_name) = target_role_name
                && let Some(target_role) = roles.iter().find(|r| r.name == role_name)
            {
                create!(ProjectRoleAssignment {
                    project_id: project.id,
                    project_role_id: target_role.id,
                    subject_type: SubjectType::Group,
                    subject_id: group.id,
                })
                .await?;
            }
        }

        Ok(())
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        project.organization_id,
        user.id,
        "projects",
        "project.access_updated",
        Some("Project"),
        Some(project.id),
        format!(
            "Updated access level for project {} to {:?}",
            project.key, form.access_level
        ),
        json!({ "access_level": form.access_level }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "access_level": project.access_level })).into_response());
    }

    inertia::flash("toast", "Project access level updated.")?;
    Ok(Redirect::back().into_response())
}
