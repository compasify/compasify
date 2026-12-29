use std::collections::BTreeSet;

use laravel::db;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::models::{
    Group, OrganizationMember, Project, ProjectPolicy, ProjectRole, ProjectRoleAssignment, SubjectType, User,
};
use crate::services::audit_logger::AuditLogger;

const MAX_ADDED: usize = 1000;

#[laravel::input]
#[validate(authenticated)]
pub struct AddProjectMembersInput {
    #[validate(required)]
    pub project_role_id: u64,
    pub user_ids: Vec<u64>,
    pub group_ids: Vec<u64>,
}

/// Gives one role to several people and groups: all of them, or nobody when one is not allowed.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<AddProjectMembersInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();
    let role_id = form.project_role_id;
    let user_ids: Vec<u64> = form.user_ids.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
    let group_ids: Vec<u64> = form
        .group_ids
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let valid_role = ProjectRole::query()
        .filter(ProjectRole::id.eq(role_id) & ProjectRole::organization_id.eq(project.organization_id))
        .exists()
        .await?;
    if !valid_role {
        invalid!(project_role_id => "Invalid project role for this organization.");
    }
    if user_ids.is_empty() && group_ids.is_empty() {
        invalid!(user_ids => "Choose at least one person or group.");
    }
    if user_ids.len() + group_ids.len() > MAX_ADDED {
        invalid!(user_ids => "Add at most 1000 people and groups at a time.");
    }

    if !user_ids.is_empty() {
        let known: BTreeSet<u64> = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(project.organization_id)
                    & OrganizationMember::user_id.is_in(&user_ids),
            )
            .pluck(OrganizationMember::user_id)
            .await?
            .into_iter()
            .collect();
        if known.len() != user_ids.len() {
            invalid!(user_ids => "User must be a member of this organization.");
        }
    }
    if !group_ids.is_empty() {
        let known = Group::query()
            .filter(Group::organization_id.eq(project.organization_id) & Group::id.is_in(&group_ids))
            .pluck(Group::id)
            .await?;
        if known.len() != group_ids.len() {
            invalid!(group_ids => "Group must belong to this organization.");
        }
    }

    let added = db::transaction(async |_| {
        let mut added = 0_usize;
        for (subject_type, ids) in [(SubjectType::User, &user_ids), (SubjectType::Group, &group_ids)] {
            if ids.is_empty() {
                continue;
            }
            let holders: BTreeSet<u64> = ProjectRoleAssignment::query()
                .filter(
                    ProjectRoleAssignment::project_id.eq(project.id)
                        & ProjectRoleAssignment::project_role_id.eq(role_id)
                        & ProjectRoleAssignment::subject_type.eq(subject_type)
                        & ProjectRoleAssignment::subject_id.is_in(ids),
                )
                .pluck(ProjectRoleAssignment::subject_id)
                .await?
                .into_iter()
                .collect();
            for id in ids.iter().filter(|id| !holders.contains(id)) {
                create!(ProjectRoleAssignment {
                    project_id: project.id,
                    project_role_id: role_id,
                    subject_type: subject_type,
                    subject_id: *id,
                })
                .await?;
                added += 1;
            }
        }
        Ok(added)
    })
    .await?;

    if added > 0 {
        let _ = AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "project_roles",
            "project_role.assigned",
            Some("Project"),
            Some(project.id),
            format!(
                "Assigned project role #{role_id} to {added} people and groups on {}",
                project.key
            ),
            json!({ "role_id": role_id, "user_ids": user_ids, "group_ids": group_ids }),
            None,
        )
        .await;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({ "added": added })).into_response());
    }
    inertia::flash("toast", "Members added to the project.")?;
    Ok(Redirect::back().into_response())
}
