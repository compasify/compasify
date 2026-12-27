use laravel::prelude::*;
use serde_json::{Value, json};

use super::boards::build_board_issue_dtos;
use crate::models::{
    Component, Issue, IssuePolicy, IssueType, Label, OrganizationMember, Priority, Project, ProjectPolicy, Resolution,
    Sprint, SprintState, Team, User, Version,
};
use crate::services::custom_fields::CustomFieldService;
use crate::services::issue_security::IssueSecurityService;

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    issue: Issue,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let org_id = project.organization_id;
    if issue.project_id != project.id || issue.organization_id != org_id {
        return Err(laravel::abort(404));
    }
    user.authorize(IssuePolicy::view, &issue).await?;

    let can_edit = user.can(IssuePolicy::update, &issue).await?;
    let permissions = json!({
        "canEdit": can_edit,
        "canAssign": can_edit && user.can(IssuePolicy::assign, &issue).await?,
        "canTransition": user.can(IssuePolicy::transition, &issue).await?,
        "canManageSprints": can_edit && user.can(ProjectPolicy::manage_sprints, &project).await?,
        "canAdminister": user.can(ProjectPolicy::administer, &project).await?,
    });
    let custom_fields = CustomFieldService::issue_fields(&project, issue.issue_type_id, "edit").await?;
    let values = issue.custom_fields.clone();
    let description = json!({ "document": issue.description_json, "version": issue.description_version });
    let linked_docs = crate::services::docs::linked_docs_for_issue(&user, &issue).await?;
    let designs = compasify_docs::services::design_library::on_issue(&user, issue.organization_id, issue.id).await?;
    let dto = build_board_issue_dtos(
        &user,
        &project,
        vec![issue],
        &Default::default(),
        &Default::default(),
        &Default::default(),
    )
    .await?
    .pop()
    .or_abort(404)?;
    let epics = if dto.issue_type.hierarchy_level == 1 {
        visible_epics(&user, &project).await?
    } else {
        Vec::new()
    };
    let (members, priorities, resolutions, teams, components, versions, sprints, labels) = tokio::try_join!(
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org_id))
            .with(OrganizationMember::user)
            .get(),
        Priority::query()
            .filter(Priority::organization_id.eq(org_id))
            .order_by(Priority::rank)
            .get(),
        Resolution::query()
            .filter(Resolution::organization_id.eq(org_id))
            .order_by(Resolution::id)
            .get(),
        Team::query()
            .filter(Team::organization_id.eq(org_id))
            .order_by(Team::name)
            .get(),
        Component::query()
            .filter(Component::project_id.eq(project.id))
            .order_by(Component::name)
            .get(),
        Version::query()
            .filter(Version::project_id.eq(project.id))
            .order_by(Version::id.desc())
            .get(),
        Sprint::query()
            .filter(Sprint::project_id.eq(project.id) & Sprint::state.ne(SprintState::Closed))
            .order_by(Sprint::position.asc())
            .get(),
        Label::query()
            .filter(Label::organization_id.eq(org_id))
            .order_by(Label::name)
            .get(),
    )?;
    let users: Vec<_> = members.into_iter().map(|m| m.user.to_summary()).collect();
    let mut preview = json!(dto);
    preview["custom_fields"] = values;
    Ok(Json(json!({
        "issue": preview,
        "description": description,
        "linkedDocs": linked_docs,
        "designs": designs,
        "permissions": permissions,
        "sprints": sprints,
        "metadata": {
            "users": users,
            "priorities": priorities,
            "resolutions": resolutions,
            "teams": teams,
            "components": components,
            "versions": versions,
            "labels": labels,
            "epics": epics,
            "customFields": custom_fields,
        },
    })))
}

async fn visible_epics(user: &User, project: &Project) -> laravel::Result<Vec<Value>> {
    let types = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::hierarchy_level.ge(2))
        .pluck(IssueType::id)
        .await?;
    if types.is_empty() {
        return Ok(Vec::new());
    }
    let epics = Issue::query()
        .filter(
            Issue::project_id.eq(project.id)
                & Issue::issue_type_id.is_in(types)
                & Issue::archived_at.is_null()
                & Issue::deleted_at.is_null(),
        )
        .order_by(Issue::issue_number.desc())
        .get()
        .await?;
    let visible = IssueSecurityService::filter_visible_issues(user, project.organization_id, epics).await?;
    Ok(visible
        .into_iter()
        .map(|e| json!({ "id": e.id, "key": e.key, "summary": e.summary }))
        .collect())
}
