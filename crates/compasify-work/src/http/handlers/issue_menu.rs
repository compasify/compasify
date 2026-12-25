//! What a page needs to offer the shared issue menu for one project.

use std::collections::HashSet;

use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Label, OrganizationMember, Priority, Project, ProjectPolicy, Resolution, Team, User, UserSummary};

pub async fn permissions(user: &User, project: &Project) -> laravel::Result<Value> {
    Ok(json!({
        "canCreate": user.can(ProjectPolicy::create_issues, project).await?,
        "canEdit": user.can(ProjectPolicy::edit_issues, project).await?,
        "canTransition": user.can(ProjectPolicy::transition_issues, project).await?,
        "canAssign": user.can(ProjectPolicy::assign_issues, project).await?,
        "canDelete": user.can(ProjectPolicy::delete_issues, project).await?,
        "canLink": user.can(ProjectPolicy::link_issues, project).await?,
        "canComment": user.can(ProjectPolicy::add_comments, project).await?,
        "canWork": user.can(ProjectPolicy::work_on_issues, project).await?,
        "canManageSprints": user.can(ProjectPolicy::manage_sprints, project).await?,
        "canAdminister": user.can(ProjectPolicy::administer, project).await?,
    }))
}

/// The organization's choices behind the menu's assign, priority, label and transition actions.
pub async fn options(project: &Project) -> laravel::Result<Value> {
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let resolutions = Resolution::query()
        .filter(Resolution::organization_id.eq(project.organization_id))
        .order_by(Resolution::id)
        .get()
        .await?;
    let teams = Team::query()
        .filter(Team::organization_id.eq(project.organization_id))
        .order_by(Team::name)
        .get()
        .await?;
    let labels = Label::query()
        .filter(Label::organization_id.eq(project.organization_id))
        .order_by(Label::name)
        .get()
        .await?;
    let members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let mut users: Vec<UserSummary> = members.into_iter().map(|m| m.user.to_summary()).collect();
    let mut seen = HashSet::new();
    users.retain(|u| seen.insert(u.id));
    users.sort_by(|a, b| a.name.cmp(&b.name));

    Ok(json!({
        "priorities": priorities,
        "resolutions": resolutions,
        "teams": teams,
        "labels": labels,
        "users": users,
    }))
}
