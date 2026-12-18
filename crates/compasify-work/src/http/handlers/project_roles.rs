use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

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
pub struct UpdateProjectRoleInput {
    #[validate(required)]
    pub project_role_id: u64,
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
    input: ValidRequest<AssignProjectRoleInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let valid_role = ProjectRole::query()
        .filter(ProjectRole::id.eq(form.project_role_id) & ProjectRole::organization_id.eq(project.organization_id))
        .exists()
        .await?;
    if !valid_role {
        invalid!(project_role_id => "Invalid project role for this organization.");
    }

    match form.subject_type {
        SubjectType::User => {
            let in_org = OrganizationMember::query()
                .filter(
                    OrganizationMember::organization_id.eq(project.organization_id)
                        & OrganizationMember::user_id.eq(form.subject_id),
                )
                .exists()
                .await?;
            if !in_org {
                invalid!(subject_id => "User must be a member of this organization.");
            }
        }
        SubjectType::Group => {
            let in_org = Group::query()
                .filter(Group::id.eq(form.subject_id) & Group::organization_id.eq(project.organization_id))
                .exists()
                .await?;
            if !in_org {
                invalid!(subject_id => "Group must belong to this organization.");
            }
        }
    }

    let existing = ProjectRoleAssignment::first_where(
        ProjectRoleAssignment::project_id.eq(project.id)
            & ProjectRoleAssignment::project_role_id.eq(form.project_role_id)
            & ProjectRoleAssignment::subject_type.eq(form.subject_type)
            & ProjectRoleAssignment::subject_id.eq(form.subject_id),
    )
    .await?;

    if let Some(existing_assignment) = existing {
        if request.wants_json() && request.header("x-inertia").is_none() {
            return Ok(Json(existing_assignment).into_response());
        }
        inertia::flash("toast", "Project role assigned.")?;
        return Ok(Redirect::back().into_response());
    }

    let created = create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: form.project_role_id,
        subject_type: form.subject_type,
        subject_id: form.subject_id,
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "project_roles",
        "project_role.assigned",
        Some("Project"),
        Some(project.id),
        format!("Assigned project role #{} on {}", form.project_role_id, project.key),
        serde_json::json!({ "role_id": form.project_role_id, "subject_id": form.subject_id }),
        None,
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(created).into_response());
    }

    inertia::flash("toast", "Project role assigned.")?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut assignment: ProjectRoleAssignment,
    input: ValidRequest<UpdateProjectRoleInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    if assignment.project_id != project.id {
        return Err(laravel::abort(404));
    }
    let (form, request) = input.into_parts();

    let valid_role = ProjectRole::query()
        .filter(ProjectRole::id.eq(form.project_role_id) & ProjectRole::organization_id.eq(project.organization_id))
        .exists()
        .await?;
    if !valid_role {
        invalid!(project_role_id => "Invalid project role for this organization.");
    }

    if assignment.project_role_id != form.project_role_id {
        let subject_id = assignment.subject_id;
        let duplicate = ProjectRoleAssignment::first_where(
            ProjectRoleAssignment::project_id.eq(project.id)
                & ProjectRoleAssignment::project_role_id.eq(form.project_role_id)
                & ProjectRoleAssignment::subject_type.eq(assignment.subject_type)
                & ProjectRoleAssignment::subject_id.eq(subject_id),
        )
        .await?;

        if duplicate.is_some() {
            assignment.delete().await?;
        } else {
            update!(assignment {
                project_role_id: form.project_role_id,
            })
            .await?;
        }

        let _ = AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "project_roles",
            "project_role.updated",
            Some("Project"),
            Some(project.id),
            format!(
                "Updated project role assignment to role #{} on {}",
                form.project_role_id, project.key
            ),
            serde_json::json!({ "role_id": form.project_role_id, "subject_id": subject_id }),
            None,
        )
        .await;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "updated": true })).into_response());
    }

    inertia::flash("toast", "Project role updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<RemoveProjectRoleInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    if let Some(id) = form.assignment_id {
        ProjectRoleAssignment::query()
            .filter(ProjectRoleAssignment::id.eq(id) & ProjectRoleAssignment::project_id.eq(project.id))
            .delete()
            .await?;
    } else if let (Some(role_id), Some(subject_type), Some(subject_id)) =
        (form.project_role_id, form.subject_type, form.subject_id)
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

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Project role assignment removed.")?;
    Ok(Redirect::back().into_response())
}
