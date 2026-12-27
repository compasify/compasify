use std::collections::{HashMap, HashSet};

use laravel::auth::Access;

use crate::models::{
    GranteeType, Group, GroupMember, OrganizationMember, PermissionSchemeGrant, Project, ProjectPermission,
    ProjectRoleAssignment, SubjectType, User,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, laravel::db::FromRow)]
pub struct AgentScope {
    pub id: i64,
    pub organization_id: i64,
    pub project_id: i64,
    pub sponsor_id: Option<i64>,
}

impl AgentScope {
    pub fn organization_id_u64(&self) -> u64 {
        self.organization_id as u64
    }

    pub fn project_id_u64(&self) -> u64 {
        self.project_id as u64
    }
}

pub async fn agent_scope_for_user(user: &User) -> laravel::Result<Option<AgentScope>> {
    let uid = user.id as i64;
    laravel::db::query!(
        "SELECT id, organization_id, project_id, sponsor_id
         FROM agent_accounts
         WHERE user_id = {uid} AND revoked_at IS NULL
         LIMIT 1"
    )
    .select_one_as::<AgentScope>()
    .await
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PermissionContext {
    pub reporter_id: Option<u64>,
    pub assignee_id: Option<u64>,
}

pub struct PermissionService;

impl PermissionService {
    pub async fn is_eligible_automation_assignee(project: &Project, user_id: u64) -> laravel::Result<bool> {
        let Some(user) = User::find(user_id).await?.filter(|user| user.suspended_at.is_none()) else {
            return Ok(false);
        };
        Self::can_project(&user, project, ProjectPermission::AssignableUser).await
    }

    pub async fn authorize_project(
        user: &User,
        project: &Project,
        permission: ProjectPermission,
    ) -> laravel::Result<Access> {
        Self::authorize_project_with_context(user, project, permission, PermissionContext::default()).await
    }

    pub async fn authorize_project_with_context(
        user: &User,
        project: &Project,
        permission: ProjectPermission,
        ctx: PermissionContext,
    ) -> laravel::Result<Access> {
        if user.is_agent()
            && agent_scope_for_user(user)
                .await?
                .is_none_or(|a| a.project_id_u64() != project.id || a.organization_id_u64() != project.organization_id)
        {
            return Ok(Access::deny_as_not_found());
        }
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_guest() {
            return Ok(Access::deny_as_not_found());
        }

        if member.role.is_admin() {
            return Ok(Access::allow());
        }

        let org_groups = Group::query()
            .filter(Group::organization_id.eq(project.organization_id))
            .get()
            .await?;

        let org_group_ids: Vec<u64> = org_groups.iter().map(|g| g.id).collect();
        let site_admins_group_id = org_groups.iter().find(|g| g.slug == "site-admins").map(|g| g.id);

        let user_group_ids: HashSet<u64> = if org_group_ids.is_empty() {
            HashSet::new()
        } else {
            GroupMember::query()
                .filter(GroupMember::user_id.eq(user.id) & GroupMember::group_id.is_in(&org_group_ids))
                .pluck(GroupMember::group_id)
                .await?
                .into_iter()
                .collect()
        };

        if let Some(admin_gid) = site_admins_group_id
            && user_group_ids.contains(&admin_gid)
        {
            return Ok(Access::allow());
        }

        let grants = PermissionSchemeGrant::query()
            .filter(
                PermissionSchemeGrant::permission_scheme_id.eq(project.permission_scheme_id)
                    & PermissionSchemeGrant::permission.eq(permission),
            )
            .get()
            .await?;

        if grants.is_empty() {
            return Ok(Access::deny("You do not have permission to perform this action."));
        }

        let mut user_role_ids: HashSet<u64> = HashSet::new();
        let needs_role_lookup = grants.iter().any(|g| g.grantee_type == GranteeType::ProjectRole);

        if needs_role_lookup {
            let role_project_ids = Self::role_project_ids(project).await?;

            let direct_roles = ProjectRoleAssignment::query()
                .filter(
                    ProjectRoleAssignment::project_id.is_in(&role_project_ids)
                        & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                        & ProjectRoleAssignment::subject_id.eq(user.id),
                )
                .pluck(ProjectRoleAssignment::project_role_id)
                .await?;
            user_role_ids.extend(direct_roles);

            if !user_group_ids.is_empty() {
                let group_id_vec: Vec<u64> = user_group_ids.iter().copied().collect();
                let group_roles = ProjectRoleAssignment::query()
                    .filter(
                        ProjectRoleAssignment::project_id.is_in(&role_project_ids)
                            & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                            & ProjectRoleAssignment::subject_id.is_in(group_id_vec),
                    )
                    .pluck(ProjectRoleAssignment::project_role_id)
                    .await?;
                user_role_ids.extend(group_roles);
            }
        }

        let allowed = grants.iter().any(|grant| match grant.grantee_type {
            GranteeType::AnyLoggedIn => true,
            GranteeType::User => grant.grantee_id == Some(user.id),
            GranteeType::Group => grant.grantee_id.is_some_and(|gid| user_group_ids.contains(&gid)),
            GranteeType::ProjectRole => grant.grantee_id.is_some_and(|rid| user_role_ids.contains(&rid)),
            GranteeType::ProjectLead => project.lead_id == Some(user.id),
            GranteeType::Reporter => ctx.reporter_id == Some(user.id),
            GranteeType::Assignee => ctx.assignee_id == Some(user.id),
        });

        if allowed {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You do not have permission to perform this action."))
        }
    }

    /// The project and the parents it takes members from.
    async fn role_project_ids(project: &Project) -> laravel::Result<Vec<u64>> {
        let mut ids = vec![project.id];
        if project.inherit_members {
            let mut next = project.parent_project_id;
            let mut depth = 0_u8;
            while let Some(id) = next
                && depth < 8
                && !ids.contains(&id)
            {
                ids.push(id);
                next = Project::find(id)
                    .await?
                    .filter(|parent| parent.inherit_members || depth == 0)
                    .and_then(|parent| parent.parent_project_id);
                depth += 1;
            }
        }
        Ok(ids)
    }

    /// Which of these people `can_project` allows, asked at once instead of person by person.
    /// Agents are left out: their access depends on the account they run under.
    pub async fn people_who_can(
        project: &Project,
        permission: ProjectPermission,
        user_ids: &[u64],
    ) -> laravel::Result<HashSet<u64>> {
        let mut allowed = HashSet::new();
        if user_ids.is_empty() {
            return Ok(allowed);
        }
        let agents: HashSet<u64> = User::query()
            .filter(User::id.is_in(user_ids) & User::auth_source.eq("agent"))
            .pluck(User::id)
            .await?
            .into_iter()
            .collect();
        let mut others = Vec::new();
        for member in OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(project.organization_id)
                    & OrganizationMember::user_id.is_in(user_ids),
            )
            .get()
            .await?
        {
            if member.role.is_guest() || agents.contains(&member.user_id) {
                continue;
            }
            if member.role.is_admin() {
                allowed.insert(member.user_id);
            } else {
                others.push(member.user_id);
            }
        }
        if others.is_empty() {
            return Ok(allowed);
        }

        let groups = Group::query()
            .filter(Group::organization_id.eq(project.organization_id))
            .get()
            .await?;
        let site_admins = groups
            .iter()
            .find(|group| group.slug == "site-admins")
            .map(|group| group.id);
        let group_ids: Vec<u64> = groups.iter().map(|group| group.id).collect();
        let mut groups_of: HashMap<u64, HashSet<u64>> = HashMap::new();
        if !group_ids.is_empty() {
            for member in GroupMember::query()
                .filter(GroupMember::group_id.is_in(&group_ids) & GroupMember::user_id.is_in(&others))
                .get()
                .await?
            {
                groups_of.entry(member.user_id).or_default().insert(member.group_id);
            }
        }

        let grants = PermissionSchemeGrant::query()
            .filter(
                PermissionSchemeGrant::permission_scheme_id.eq(project.permission_scheme_id)
                    & PermissionSchemeGrant::permission.eq(permission),
            )
            .get()
            .await?;
        let assignments = if grants
            .iter()
            .any(|grant| grant.grantee_type == GranteeType::ProjectRole)
        {
            ProjectRoleAssignment::query()
                .filter(ProjectRoleAssignment::project_id.is_in(Self::role_project_ids(project).await?))
                .get()
                .await?
        } else {
            Vec::new()
        };

        let no_groups = HashSet::new();
        allowed.extend(others.into_iter().filter(|user_id| {
            let own_groups = groups_of.get(user_id).unwrap_or(&no_groups);
            site_admins.is_some_and(|id| own_groups.contains(&id))
                || grants.iter().any(|grant| match grant.grantee_type {
                    GranteeType::AnyLoggedIn => true,
                    GranteeType::User => grant.grantee_id == Some(*user_id),
                    GranteeType::Group => grant.grantee_id.is_some_and(|id| own_groups.contains(&id)),
                    GranteeType::ProjectRole => assignments.iter().any(|role| {
                        grant.grantee_id == Some(role.project_role_id)
                            && match role.subject_type {
                                SubjectType::User => role.subject_id == *user_id,
                                SubjectType::Group => own_groups.contains(&role.subject_id),
                            }
                    }),
                    GranteeType::ProjectLead => project.lead_id == Some(*user_id),
                    GranteeType::Reporter | GranteeType::Assignee => false,
                })
        }));
        Ok(allowed)
    }

    pub async fn can_project(user: &User, project: &Project, permission: ProjectPermission) -> laravel::Result<bool> {
        let access = Self::authorize_project(user, project, permission).await?;
        Ok(access == Access::allow())
    }

    pub async fn can_project_with_context(
        user: &User,
        project: &Project,
        permission: ProjectPermission,
        ctx: PermissionContext,
    ) -> laravel::Result<bool> {
        let access = Self::authorize_project_with_context(user, project, permission, ctx).await?;
        Ok(access == Access::allow())
    }

    pub async fn browsable_projects(user: &User, organization_id: u64) -> laravel::Result<Vec<Project>> {
        if user.is_agent() {
            let Some(agent) = agent_scope_for_user(user).await? else {
                return Ok(Vec::new());
            };
            let Some(project) = Project::find(agent.project_id_u64()).await? else {
                return Ok(Vec::new());
            };
            if project.organization_id == organization_id
                && project.archived_at.is_none()
                && Self::authorize_project(user, &project, ProjectPermission::BrowseProjects).await? == Access::allow()
            {
                return Ok(vec![project]);
            }
            return Ok(Vec::new());
        }
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Vec::new());
        };

        if member.role.is_guest() {
            return Ok(Vec::new());
        }

        let projects = Project::query()
            .filter(Project::organization_id.eq(organization_id) & Project::archived_at.is_null())
            .order_by(Project::name)
            .get()
            .await?;

        if projects.is_empty() || member.role.is_admin() {
            return Ok(projects);
        }

        let org_groups = Group::query()
            .filter(Group::organization_id.eq(organization_id))
            .get()
            .await?;
        let org_group_ids: Vec<u64> = org_groups.iter().map(|g| g.id).collect();
        let site_admins_group_id = org_groups.iter().find(|g| g.slug == "site-admins").map(|g| g.id);

        let user_group_ids: HashSet<u64> = if org_group_ids.is_empty() {
            HashSet::new()
        } else {
            GroupMember::query()
                .filter(GroupMember::user_id.eq(user.id) & GroupMember::group_id.is_in(&org_group_ids))
                .pluck(GroupMember::group_id)
                .await?
                .into_iter()
                .collect()
        };

        if let Some(admin_gid) = site_admins_group_id
            && user_group_ids.contains(&admin_gid)
        {
            return Ok(projects);
        }

        let scheme_ids: Vec<u64> = projects
            .iter()
            .map(|p| p.permission_scheme_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let grants = PermissionSchemeGrant::query()
            .filter(
                PermissionSchemeGrant::permission_scheme_id.is_in(scheme_ids)
                    & PermissionSchemeGrant::permission.eq(ProjectPermission::BrowseProjects),
            )
            .get()
            .await?;

        let mut grants_by_scheme: HashMap<u64, Vec<PermissionSchemeGrant>> = HashMap::new();
        for g in grants {
            grants_by_scheme.entry(g.permission_scheme_id).or_default().push(g);
        }

        let needs_roles = grants_by_scheme
            .values()
            .flatten()
            .any(|g| g.grantee_type == GranteeType::ProjectRole);

        let mut roles_by_project: HashMap<u64, HashSet<u64>> = HashMap::new();
        if needs_roles {
            let project_ids: Vec<u64> = projects.iter().map(|p| p.id).collect();
            let direct = ProjectRoleAssignment::query()
                .filter(
                    ProjectRoleAssignment::project_id.is_in(&project_ids)
                        & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                        & ProjectRoleAssignment::subject_id.eq(user.id),
                )
                .get()
                .await?;
            for a in direct {
                roles_by_project
                    .entry(a.project_id)
                    .or_default()
                    .insert(a.project_role_id);
            }
            if !user_group_ids.is_empty() {
                let gids: Vec<u64> = user_group_ids.iter().copied().collect();
                let group_assigns = ProjectRoleAssignment::query()
                    .filter(
                        ProjectRoleAssignment::project_id.is_in(&project_ids)
                            & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                            & ProjectRoleAssignment::subject_id.is_in(gids),
                    )
                    .get()
                    .await?;
                for a in group_assigns {
                    roles_by_project
                        .entry(a.project_id)
                        .or_default()
                        .insert(a.project_role_id);
                }
            }

            // Propagate inherited roles down parent -> child trees when inherit_members is enabled
            let parent_map: HashMap<u64, (Option<u64>, bool)> = projects
                .iter()
                .map(|p| (p.id, (p.parent_project_id, p.inherit_members)))
                .collect();
            for p in &projects {
                if !p.inherit_members {
                    continue;
                }
                let mut inherited = HashSet::new();
                let mut cur = p.parent_project_id;
                let mut seen = HashSet::from([p.id]);
                let mut depth = 0_u8;
                while let Some(pid) = cur
                    && depth < 8
                    && seen.insert(pid)
                {
                    if let Some(rset) = roles_by_project.get(&pid) {
                        inherited.extend(rset.iter().copied());
                    }
                    cur = parent_map.get(&pid).and_then(|(gp, inh)| if *inh { *gp } else { None });
                    depth += 1;
                }
                if !inherited.is_empty() {
                    roles_by_project.entry(p.id).or_default().extend(inherited);
                }
            }
        }

        let empty_roles = HashSet::new();
        Ok(projects
            .into_iter()
            .filter(|project| {
                let Some(scheme_grants) = grants_by_scheme.get(&project.permission_scheme_id) else {
                    return false;
                };
                let p_roles = roles_by_project.get(&project.id).unwrap_or(&empty_roles);
                scheme_grants.iter().any(|grant| match grant.grantee_type {
                    GranteeType::AnyLoggedIn => true,
                    GranteeType::User => grant.grantee_id == Some(user.id),
                    GranteeType::Group => grant.grantee_id.is_some_and(|gid| user_group_ids.contains(&gid)),
                    GranteeType::ProjectRole => grant.grantee_id.is_some_and(|rid| p_roles.contains(&rid)),
                    GranteeType::ProjectLead => project.lead_id == Some(user.id),
                    GranteeType::Reporter | GranteeType::Assignee => false,
                })
            })
            .collect())
    }

    pub async fn project_permissions_map(user: &User, project: &Project) -> laravel::Result<Vec<&'static str>> {
        let mut granted = Vec::new();
        for &perm in ProjectPermission::ALL {
            if Self::can_project(user, project, perm).await? {
                granted.push(perm.as_str());
            }
        }
        Ok(granted)
    }
}
