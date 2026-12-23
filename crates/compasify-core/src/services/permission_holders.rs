//! Finds the people behind a role, group or permission, where `PermissionService` answers for one
//! person at a time.

use std::collections::BTreeSet;

use crate::models::{
    GranteeType, Group, GroupMember, OrgRole, OrganizationMember, PermissionSchemeGrant, Project, ProjectPermission,
    ProjectRoleAssignment, SubjectType, User,
};
use crate::services::permissions::PermissionService;

/// How far `PermissionService` follows inherited project members.
const MAX_PARENTS: usize = 8;

/// People who might hold a permission. Ask the permission check about each of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Candidates {
    Everyone,
    Users(BTreeSet<u64>),
}

impl Candidates {
    /// The candidates themselves, once everyone means the organization's members.
    pub async fn resolve(self, organization_id: u64) -> laravel::Result<Vec<User>> {
        let ids: Vec<u64> = match self {
            Self::Users(ids) => ids.into_iter().collect(),
            Self::Everyone => {
                OrganizationMember::query()
                    .filter(OrganizationMember::organization_id.eq(organization_id))
                    .pluck(OrganizationMember::user_id)
                    .await?
            }
        };
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        User::find_many(ids).await
    }
}

/// Owners, administrators and members of the `site-admins` group.
pub async fn organization_admin_ids(organization_id: u64) -> laravel::Result<BTreeSet<u64>> {
    let mut ids: BTreeSet<u64> = OrganizationMember::query()
        .filter(
            OrganizationMember::organization_id.eq(organization_id)
                & OrganizationMember::role.is_in([OrgRole::Owner, OrgRole::Admin]),
        )
        .pluck(OrganizationMember::user_id)
        .await?
        .into_iter()
        .collect();
    let site_admins =
        Group::first_where(Group::organization_id.eq(organization_id) & Group::slug.eq("site-admins")).await?;
    if let Some(group) = site_admins {
        ids.extend(group_member_ids(organization_id, &[group.id]).await?);
    }
    Ok(ids)
}

/// Members of those of the groups that belong to the organization.
pub async fn group_member_ids(organization_id: u64, group_ids: &[u64]) -> laravel::Result<BTreeSet<u64>> {
    if group_ids.is_empty() {
        return Ok(BTreeSet::new());
    }
    let own: Vec<u64> = Group::query()
        .filter(Group::organization_id.eq(organization_id) & Group::id.is_in(group_ids))
        .pluck(Group::id)
        .await?;
    if own.is_empty() {
        return Ok(BTreeSet::new());
    }
    Ok(GroupMember::query()
        .filter(GroupMember::group_id.is_in(own))
        .pluck(GroupMember::user_id)
        .await?
        .into_iter()
        .collect())
}

/// People given one of the roles in one of the projects, by name or through a group.
pub async fn role_holder_ids(
    organization_id: u64,
    project_ids: &[u64],
    role_ids: &[u64],
) -> laravel::Result<BTreeSet<u64>> {
    if project_ids.is_empty() || role_ids.is_empty() {
        return Ok(BTreeSet::new());
    }
    let assignments = ProjectRoleAssignment::query()
        .filter(
            ProjectRoleAssignment::project_id.is_in(project_ids)
                & ProjectRoleAssignment::project_role_id.is_in(role_ids),
        )
        .get()
        .await?;
    let (users, groups): (Vec<_>, Vec<_>) = assignments
        .into_iter()
        .partition(|assignment| assignment.subject_type == SubjectType::User);
    let group_ids: Vec<u64> = groups.iter().map(|assignment| assignment.subject_id).collect();
    let mut ids = group_member_ids(organization_id, &group_ids).await?;
    ids.extend(users.iter().map(|assignment| assignment.subject_id));
    Ok(ids)
}

/// People who might hold a project permission. Grants to an issue's reporter or assignee name
/// nobody on the project itself.
pub async fn project_candidates(project: &Project, permission: ProjectPermission) -> laravel::Result<Candidates> {
    let organization_id = project.organization_id;
    let grants = PermissionSchemeGrant::query()
        .filter(
            PermissionSchemeGrant::permission_scheme_id.eq(project.permission_scheme_id)
                & PermissionSchemeGrant::permission.eq(permission),
        )
        .get()
        .await?;

    let mut ids = organization_admin_ids(organization_id).await?;
    let mut group_ids = Vec::new();
    let mut role_ids = Vec::new();
    for grant in grants {
        match grant.grantee_type {
            GranteeType::AnyLoggedIn => return Ok(Candidates::Everyone),
            GranteeType::User => ids.extend(grant.grantee_id),
            GranteeType::Group => group_ids.extend(grant.grantee_id),
            GranteeType::ProjectRole => role_ids.extend(grant.grantee_id),
            GranteeType::ProjectLead => ids.extend(project.lead_id),
            GranteeType::Reporter | GranteeType::Assignee => {}
        }
    }
    ids.extend(group_member_ids(organization_id, &group_ids).await?);
    if !role_ids.is_empty() {
        let mut project_ids = vec![project.id];
        let mut parent = project.inherit_members.then_some(project.parent_project_id).flatten();
        while let Some(id) = parent
            && project_ids.len() <= MAX_PARENTS
            && !project_ids.contains(&id)
        {
            project_ids.push(id);
            parent = Project::find(id).await?.and_then(|project| project.parent_project_id);
        }
        ids.extend(role_holder_ids(organization_id, &project_ids, &role_ids).await?);
    }
    Ok(Candidates::Users(ids))
}

/// Everyone for whom `PermissionService::can_project` answers yes.
pub async fn project_permission_holders(project: &Project, permission: ProjectPermission) -> laravel::Result<Vec<u64>> {
    let candidates = project_candidates(project, permission).await?;
    let mut holders = Vec::new();
    for user in candidates.resolve(project.organization_id).await? {
        if PermissionService::can_project(&user, project, permission).await? {
            holders.push(user.id);
        }
    }
    Ok(holders)
}
