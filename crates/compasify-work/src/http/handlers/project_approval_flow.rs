//! The approval flow a project requires for its issues, files, change requests, gates and budgets.

use compasify_approvals::flows::{FlowInput, FlowOwner};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::Value;

use crate::models::{Project, ProjectPolicy, User};
use crate::support::approval_adapter::flow_scope;

fn owner(project: &Project) -> FlowOwner<'_> {
    FlowOwner {
        organization_id: project.organization_id,
        scope: flow_scope(project.id),
        name: &project.name,
        audit_category: "projects",
    }
}

pub async fn show(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    Ok(Json(owner(&project).settings().await?))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<FlowInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();
    let owner = owner(&project);
    owner.save(&user, form, &request).await?;
    Ok(Json(owner.settings().await?))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let owner = owner(&project);
    owner.reset(&user, &request).await?;
    Ok(Json(owner.settings().await?))
}
