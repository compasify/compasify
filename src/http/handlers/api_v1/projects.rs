use laravel::http::Created;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, Valid, invalid};
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::actions::projects::create::{CreateProjectParams, create_project};
use crate::http::guards;
use crate::models::{
    DefaultAssignee, OrganizationMember, OrganizationPolicy, Project, ProjectPolicy, ProjectTemplate, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::permissions::PermissionService;

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreProjectInput {
    #[validate(required, min_length(2), max_length(16))]
    pub key: String,
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    pub template: Option<ProjectTemplate>,
    pub lead_id: Option<u64>,
    pub default_assignee: Option<DefaultAssignee>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiUpdateProjectInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    pub lead_id: Sometimes<Option<u64>>,
    pub default_assignee: Sometimes<DefaultAssignee>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<Vec<Project>>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut projects = PermissionService::browsable_projects(&user, org.id).await?;
    if let Some(allowed) = guards::token_allowed_project_ids(&request) {
        projects.retain(|p| allowed.contains(&p.id));
    }
    Ok(Json(projects))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<ApiStoreProjectInput>,
) -> laravel::Result<Created<Project>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::create_project, &org).await?;

    let project = create_project(CreateProjectParams {
        organization: &org,
        creator: &user,
        key: &form.key,
        name: &form.name,
        description: form.description.as_deref(),
        template: form.template.unwrap_or(ProjectTemplate::Scrum),
        lead_id: form.lead_id,
        default_assignee: form.default_assignee.unwrap_or(DefaultAssignee::Unassigned),
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;

    let _ = AuditLogger::record(
        org.id,
        Some(user.id),
        "projects",
        "project.created_api",
        Some("Project"),
        Some(project.id),
        format!("Created project {} ({}) via API", project.name, project.key),
        json!({ "key": project.key }),
        None,
    )
    .await;

    Ok(Created(project))
}

pub async fn show(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Project>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    Ok(Json(project))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
    Valid(form): Valid<ApiUpdateProjectInput>,
) -> laravel::Result<Json<Project>> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    if let Sometimes::Present(name) = form.name {
        update!(project { name: name.trim() }).await?;
    }
    if let Sometimes::Present(desc) = form.description {
        update!(project {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(lead_id) = form.lead_id {
        if let Some(lid) = lead_id {
            let member = OrganizationMember::query()
                .filter(
                    OrganizationMember::organization_id.eq(project.organization_id)
                        & OrganizationMember::user_id.eq(lid),
                )
                .exists()
                .await?;
            if !member {
                invalid!(lead_id => "Project lead must belong to the organization.");
            }
        }
        update!(project { lead_id }).await?;
    }
    if let Sometimes::Present(da) = form.default_assignee {
        update!(project { default_assignee: da }).await?;
    }

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.updated_api",
        Some("Project"),
        Some(project.id),
        format!("Updated project {} via API", project.key),
        json!({}),
        None,
    )
    .await;

    Ok(Json(project))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    update!(project {
        archived_at: Some(laravel::now()),
        archived_by: Some(user.id),
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.archived_api",
        Some("Project"),
        Some(project.id),
        format!("Archived project {} via API", project.key),
        json!({}),
        None,
    )
    .await;

    Ok(Json(json!({ "archived": true, "id": project.id })))
}
