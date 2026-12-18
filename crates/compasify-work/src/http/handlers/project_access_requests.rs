use laravel::db;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::models::{
    OrganizationMember, Project, ProjectAccessRequest, ProjectAccessRequestStatus, ProjectPolicy, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAccessRequestInput {
    pub requested_role_id: Option<u64>,
    #[validate(max_length(500))]
    pub message: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApproveAccessRequestInput {
    pub project_role_id: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreAccessRequestInput>,
) -> laravel::Result<Response> {
    let in_org = OrganizationMember::query()
        .filter(
            OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .exists()
        .await?;
    if !in_org {
        return Err(laravel::abort(403));
    }

    let (form, request) = input.into_parts();

    if let Some(role_id) = form.requested_role_id {
        let valid_role = ProjectRole::query()
            .filter(ProjectRole::id.eq(role_id) & ProjectRole::organization_id.eq(project.organization_id))
            .exists()
            .await?;
        if !valid_role {
            invalid!(requested_role_id => "Invalid project role for this organization.");
        }
    }

    let existing = ProjectAccessRequest::first_where(
        ProjectAccessRequest::project_id.eq(project.id)
            & ProjectAccessRequest::user_id.eq(user.id)
            & ProjectAccessRequest::status.eq(ProjectAccessRequestStatus::Pending),
    )
    .await?;

    if let Some(existing_req) = existing {
        if request.wants_json() && request.header("x-inertia").is_none() {
            return Ok(Json(existing_req).into_response());
        }
        inertia::flash("toast", "Access request is already pending.")?;
        return Ok(Redirect::back().into_response());
    }

    let created = create!(ProjectAccessRequest {
        organization_id: project.organization_id,
        project_id: project.id,
        user_id: user.id,
        requested_role_id: form.requested_role_id,
        message: form.message.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        status: ProjectAccessRequestStatus::Pending,
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "project_access",
        "project_access_request.created",
        Some("Project"),
        Some(project.id),
        format!("Requested access to project {}", project.key),
        json!({ "request_id": created.id }),
        None,
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(created).into_response());
    }

    inertia::flash("toast", "Access request submitted.")?;
    Ok(Redirect::back().into_response())
}

pub async fn approve(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut access_request: ProjectAccessRequest,
    input: ValidRequest<ApproveAccessRequestInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    if access_request.project_id != project.id {
        return Err(laravel::abort(404));
    }
    if access_request.status != ProjectAccessRequestStatus::Pending {
        invalid!(status => "This access request has already been reviewed.");
    }

    let (form, request) = input.into_parts();

    let target_role_id = match form.project_role_id.or(access_request.requested_role_id) {
        Some(role_id) => {
            let valid = ProjectRole::query()
                .filter(ProjectRole::id.eq(role_id) & ProjectRole::organization_id.eq(project.organization_id))
                .exists()
                .await?;
            if !valid {
                invalid!(project_role_id => "Invalid project role for this organization.");
            }
            role_id
        }
        None => {
            let default_role = ProjectRole::first_where(
                ProjectRole::organization_id.eq(project.organization_id) & ProjectRole::name.eq("Developers"),
            )
            .await?
            .or(ProjectRole::query()
                .filter(ProjectRole::organization_id.eq(project.organization_id))
                .order_by(ProjectRole::id)
                .first()
                .await?)
            .or_abort(422)?;
            default_role.id
        }
    };

    db::transaction(async |_| {
        update!(access_request {
            status: ProjectAccessRequestStatus::Approved,
            reviewed_by: Some(user.id),
            reviewed_at: Some(laravel::now()),
        })
        .await?;

        let exists = ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(project.id)
                    & ProjectRoleAssignment::project_role_id.eq(target_role_id)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                    & ProjectRoleAssignment::subject_id.eq(access_request.user_id),
            )
            .exists()
            .await?;

        if !exists {
            create!(ProjectRoleAssignment {
                project_id: project.id,
                project_role_id: target_role_id,
                subject_type: SubjectType::User,
                subject_id: access_request.user_id,
            })
            .await?;
        }
        Ok(())
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "project_access",
        "project_access_request.approved",
        Some("Project"),
        Some(project.id),
        format!(
            "Approved access request #{} for project {}",
            access_request.id, project.key
        ),
        json!({ "request_id": access_request.id, "role_id": target_role_id }),
        None,
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "approved": true, "role_id": target_role_id })).into_response());
    }

    inertia::flash("toast", "Access request approved.")?;
    Ok(Redirect::back().into_response())
}

pub async fn deny(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut access_request: ProjectAccessRequest,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    if access_request.project_id != project.id {
        return Err(laravel::abort(404));
    }
    if access_request.status != ProjectAccessRequestStatus::Pending {
        invalid!(status => "This access request has already been reviewed.");
    }

    update!(access_request {
        status: ProjectAccessRequestStatus::Denied,
        reviewed_by: Some(user.id),
        reviewed_at: Some(laravel::now()),
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "project_access",
        "project_access_request.denied",
        Some("Project"),
        Some(project.id),
        format!(
            "Denied access request #{} for project {}",
            access_request.id, project.key
        ),
        json!({ "request_id": access_request.id }),
        None,
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "denied": true })).into_response());
    }

    inertia::flash("toast", "Access request denied.")?;
    Ok(Redirect::back().into_response())
}
