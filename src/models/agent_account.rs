use laravel::db::Json;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::models::{
    GroupMember, OrgRole, OrganizationMember, PersonalApiToken, Project, ProjectPolicy, ProjectRoleAssignment,
    SubjectType, User,
};

#[model]
pub struct AgentAccount {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub user_id: u64,
    pub sponsor_id: Option<u64>,
    pub sponsor_membership_id: Option<u64>,
    pub membership_id: Option<u64>,
    pub assignment_id: Option<u64>,
    #[serde(skip)]
    pub token_id: Option<u64>,
    pub skills: Json<Vec<String>>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AgentAccount {
    pub const SCOPES: &[&str] = &[
        "read:user",
        "read:projects",
        "read:issues",
        "read:docs",
        "work:events",
        "work:runs",
        "write:comments",
        "write:docs",
        "write:issues",
        "write:projects",
    ];

    pub async fn resolve_assignable_user(
        organization_id: u64,
        project: &Project,
        agent_account_id: Option<u64>,
        user_id: Option<u64>,
        skill: Option<&str>,
    ) -> laravel::Result<Option<User>> {
        if project.organization_id != organization_id || project.archived_at.is_some() {
            return Ok(None);
        }
        let mut accounts = Self::query()
            .filter(
                Self::organization_id.eq(organization_id)
                    & Self::project_id.eq(project.id)
                    & Self::revoked_at.is_null(),
            )
            .order_by(Self::id.asc())
            .get()
            .await?;

        if let Some(id) = agent_account_id {
            accounts.retain(|a| a.id == id);
        }
        if let Some(uid) = user_id {
            accounts.retain(|a| a.user_id == uid);
        }
        if let Some(wanted) = skill.map(str::trim).filter(|s| !s.is_empty()) {
            let needle = wanted.to_lowercase();
            accounts.retain(|a| a.skills.0.iter().any(|s| s.trim().to_lowercase() == needle));
        }

        for account in accounts {
            let Some(sponsor_id) = account.sponsor_id else {
                continue;
            };
            let Some(sponsor) = User::find(sponsor_id).await? else {
                continue;
            };
            if sponsor.is_agent() || sponsor.suspended_at.is_some() {
                continue;
            }
            #[cfg(feature = "agent-runtime")]
            if !crate::services::agent_runtime_settings::runtime_enabled(project.id, sponsor_id).await? {
                continue;
            }
            let Some(agent_user) = User::find(account.user_id).await? else {
                continue;
            };
            if !agent_user.is_agent() || agent_user.suspended_at.is_some() {
                continue;
            }
            if crate::services::permissions::PermissionService::can_project(
                &agent_user,
                project,
                crate::models::ProjectPermission::AssignableUser,
            )
            .await?
            {
                return Ok(Some(agent_user));
            }
        }
        Ok(None)
    }

    pub async fn for_user(user: &User) -> laravel::Result<Option<Self>> {
        Self::first_where(Self::user_id.eq(user.id) & Self::revoked_at.is_null()).await
    }

    pub async fn accepts(&self, user: &User, token: &PersonalApiToken) -> laravel::Result<bool> {
        if !user.is_agent()
            || user.is_super_admin
            || user.suspended_at.is_some()
            || self.revoked_at.is_some()
            || user.active_organization_id != Some(self.organization_id)
            || self.user_id != user.id
            || self.token_id != Some(token.id)
            || token.user_id != user.id
            || token.expires_at.is_none()
            || token.scopes.0.is_empty()
            || token.restricted_project_ids() != Some(&[self.project_id][..])
            || token.scopes.0.iter().any(|s| !Self::SCOPES.contains(&s.as_str()))
        {
            return Ok(false);
        }
        // Bind the original memberships and assignment: leaving and rejoining must not resurrect credentials.
        let (Some(sponsor_id), Some(sponsor_membership), Some(membership), Some(assignment)) = (
            self.sponsor_id,
            self.sponsor_membership_id,
            self.membership_id,
            self.assignment_id,
        ) else {
            return Ok(false);
        };
        let Some(sponsor) = User::find(sponsor_id).await? else {
            return Ok(false);
        };
        if sponsor.is_agent() || sponsor.suspended_at.is_some() || sponsor.id == user.id {
            return Ok(false);
        }
        let Some(project) = Project::find(self.project_id).await? else {
            return Ok(false);
        };
        if project.organization_id != self.organization_id || project.archived_at.is_some() {
            return Ok(false);
        }
        let Some(owner) = OrganizationMember::find(sponsor_membership).await? else {
            return Ok(false);
        };
        let Some(member) = OrganizationMember::find(membership).await? else {
            return Ok(false);
        };
        let Some(role) = ProjectRoleAssignment::find(assignment).await? else {
            return Ok(false);
        };
        // Extra roles and groups also expand Issue Security and private Docs visibility.
        if GroupMember::query()
            .filter(GroupMember::user_id.eq(user.id))
            .exists()
            .await?
            || ProjectRoleAssignment::query()
                .filter(
                    ProjectRoleAssignment::project_id.eq(project.id)
                        & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                        & ProjectRoleAssignment::subject_id.eq(user.id),
                )
                .count()
                .await?
                != 1
        {
            return Ok(false);
        }
        Ok(owner.organization_id == self.organization_id
            && owner.user_id == sponsor.id
            && owner.role.is_admin()
            && member.organization_id == self.organization_id
            && member.user_id == user.id
            && member.role == OrgRole::Member
            && role.project_id == self.project_id
            && role.subject_type == SubjectType::User
            && role.subject_id == user.id
            && !user.can(ProjectPolicy::administer, &project).await?
            && user.can(ProjectPolicy::browse, &project).await?)
    }
}
