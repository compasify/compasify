use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{
    Group, OrganizationMember, Project, ProjectPolicy, ProjectRole, ProjectRoleAssignment, SubjectType, User,
};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct AssignProjectRoleInput {
    #[validate(required)]
    pub project_role_id: u64,
    #[validate(required)]
    pub subject_type: SubjectType,
    #[validate(required)]
    pub subject_id: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RemoveProjectRoleInput {
    pub assignment_id: Option<u64>,
    pub project_role_id: Option<u64>,
    pub subject_type: Option<SubjectType>,
    pub subject_id: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<AssignProjectRoleInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    let valid_role = ProjectRole::query()
        .filter(ProjectRole::id.eq(input.project_role_id) & ProjectRole::organization_id.eq(project.organization_id))
        .exists()
        .await?;
    if !valid_role {
        invalid!(project_role_id => "Invalid project role for this organization.");
    }

    match input.subject_type {
        SubjectType::User => {
            let in_org = OrganizationMember::query()
                .filter(
                    OrganizationMember::organization_id.eq(project.organization_id)
                        & OrganizationMember::user_id.eq(input.subject_id),
                )
                .exists()
                .await?;
            if !in_org {
                invalid!(subject_id => "User must be a member of this organization.");
            }
        }
        SubjectType::Group => {
            let in_org = Group::query()
                .filter(Group::id.eq(input.subject_id) & Group::organization_id.eq(project.organization_id))
                .exists()
                .await?;
            if !in_org {
                invalid!(subject_id => "Group must belong to this organization.");
            }
        }
    }

    let exists = ProjectRoleAssignment::query()
        .filter(
            ProjectRoleAssignment::project_id.eq(project.id)
                & ProjectRoleAssignment::project_role_id.eq(input.project_role_id)
                & ProjectRoleAssignment::subject_type.eq(input.subject_type)
                & ProjectRoleAssignment::subject_id.eq(input.subject_id),
        )
        .exists()
        .await?;

    if !exists {
        create!(ProjectRoleAssignment {
            project_id: project.id,
            project_role_id: input.project_role_id,
            subject_type: input.subject_type,
            subject_id: input.subject_id,
        })
        .await?;

        let _ = AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "project_roles",
            "project_role.assigned",
            Some("Project"),
            Some(project.id),
            format!("Assigned project role #{} on {}", input.project_role_id, project.key),
            serde_json::json!({ "role_id": input.project_role_id, "subject_id": input.subject_id }),
            None,
        )
        .await;
    }

    inertia::flash("toast", "Project role assigned.")?;
    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<RemoveProjectRoleInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    if let Some(id) = input.assignment_id {
        ProjectRoleAssignment::query()
            .filter(ProjectRoleAssignment::id.eq(id) & ProjectRoleAssignment::project_id.eq(project.id))
            .delete()
            .await?;
    } else if let (Some(role_id), Some(subject_type), Some(subject_id)) =
        (input.project_role_id, input.subject_type, input.subject_id)
    {
        ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(project.id)
                    & ProjectRoleAssignment::project_role_id.eq(role_id)
                    & ProjectRoleAssignment::subject_type.eq(subject_type)
                    & ProjectRoleAssignment::subject_id.eq(subject_id),
            )
            .delete()
            .await?;
    }

    inertia::flash("toast", "Project role assignment removed.")?;
    Ok(Redirect::back())
}
