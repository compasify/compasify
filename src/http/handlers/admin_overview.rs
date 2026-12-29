use std::collections::HashMap;

use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::actions::organizations::lifecycle::DELETION_GRACE_DAYS;
use crate::models::{
    Group, GroupMember, Issue, Organization, OrganizationInvitation, OrganizationMember, OrganizationPolicy, Project,
    User,
};

#[derive(db::FromRow)]
struct StoredMembership {
    organization_id: i64,
    user_id: i64,
}

#[derive(Serialize)]
struct SystemOverviewSummary {
    organizations_count: u64,
    projects_count: u64,
    archived_projects_count: u64,
    users_count: u64,
    suspended_users_count: u64,
    super_admins_count: u64,
    groups_count: u64,
    issues_count: u64,
}

#[derive(Serialize)]
struct SystemOrgRow {
    id: u64,
    name: String,
    slug: String,
    require_two_factor: bool,
    members_count: u64,
    projects_count: u64,
    disabled_at: Option<String>,
    deletion_due_at: Option<String>,
    created_at: String,
}

#[derive(Serialize)]
struct SystemProjectRow {
    id: u64,
    key: String,
    name: String,
    organization_id: u64,
    organization_name: String,
    template: String,
    access_level: String,
    issue_counter: i64,
    archived_at: Option<String>,
    created_at: String,
}

#[derive(Serialize)]
struct SystemUserRow {
    id: u64,
    name: String,
    email: String,
    is_super_admin: bool,
    email_verified: bool,
    two_factor_enabled: bool,
    suspended_at: Option<String>,
    auth_source: String,
    organizations_count: u64,
    created_at: String,
}

#[derive(Serialize)]
struct SystemGroupRow {
    id: u64,
    name: String,
    slug: String,
    organization_id: u64,
    organization_name: String,
    is_system: bool,
    members_count: u64,
    created_at: String,
}

#[derive(Serialize)]
struct OrgOverviewSummary {
    projects_count: u64,
    archived_projects_count: u64,
    members_count: u64,
    groups_count: u64,
    pending_invitations_count: u64,
    issues_count: u64,
}

#[derive(Serialize)]
struct OrgProjectRow {
    id: u64,
    key: String,
    name: String,
    template: String,
    access_level: String,
    lead_name: Option<String>,
    issue_counter: i64,
    archived_at: Option<String>,
    created_at: String,
}

#[derive(Serialize)]
struct OrgMemberRow {
    user_id: u64,
    name: String,
    email: String,
    role: String,
    two_factor_enabled: bool,
    suspended_at: Option<String>,
    joined_at: String,
}

#[derive(Serialize)]
struct OrgGroupRow {
    id: u64,
    name: String,
    slug: String,
    is_system: bool,
    members_count: u64,
}

pub async fn system_index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    laravel::abort_unless(user.is_super_admin, 403)?;

    let organizations = Organization::query().order_by(Organization::id.desc()).get().await?;
    let projects = Project::query().order_by(Project::id.desc()).get().await?;
    let users = User::query().order_by(User::id.desc()).get().await?;
    let groups = Group::query().order_by(Group::id.desc()).get().await?;
    let group_members = GroupMember::query().get().await?;
    let issues_count = Issue::query().count().await?;

    let mut org_names: HashMap<u64, String> = HashMap::with_capacity(organizations.len());
    for org in &organizations {
        org_names.insert(org.id, org.name.clone());
    }

    let mut members_per_org: HashMap<u64, u64> = HashMap::new();
    let mut orgs_per_user: HashMap<u64, u64> = HashMap::new();
    // The stored memberships, so disabled organizations keep their real member count.
    let memberships = db::query!("SELECT organization_id, user_id FROM organization_memberships")
        .select_as::<StoredMembership>()
        .await?;
    for m in &memberships {
        *members_per_org.entry(m.organization_id as u64).or_default() += 1;
        *orgs_per_user.entry(m.user_id as u64).or_default() += 1;
    }

    let mut projects_per_org: HashMap<u64, u64> = HashMap::new();
    let mut archived_projects_count = 0u64;
    for p in &projects {
        *projects_per_org.entry(p.organization_id).or_default() += 1;
        if p.archived_at.is_some() {
            archived_projects_count += 1;
        }
    }

    let mut members_per_group: HashMap<u64, u64> = HashMap::new();
    for gm in &group_members {
        *members_per_group.entry(gm.group_id).or_default() += 1;
    }

    let suspended_users_count = users.iter().filter(|u| u.suspended_at.is_some()).count() as u64;
    let super_admins_count = users.iter().filter(|u| u.is_super_admin).count() as u64;

    let summary = SystemOverviewSummary {
        organizations_count: organizations.len() as u64,
        projects_count: projects.len() as u64,
        archived_projects_count,
        users_count: users.len() as u64,
        suspended_users_count,
        super_admins_count,
        groups_count: groups.len() as u64,
        issues_count,
    };

    let org_rows: Vec<SystemOrgRow> = organizations
        .into_iter()
        .map(|o| SystemOrgRow {
            members_count: members_per_org.get(&o.id).copied().unwrap_or(0),
            projects_count: projects_per_org.get(&o.id).copied().unwrap_or(0),
            id: o.id,
            name: o.name,
            slug: o.slug,
            require_two_factor: o.require_two_factor,
            disabled_at: o.disabled_at.map(|ts| ts.to_string()),
            deletion_due_at: o.deletion_due_at.map(|ts| ts.to_string()),
            created_at: o.created_at.to_string(),
        })
        .collect();

    let project_rows: Vec<SystemProjectRow> = projects
        .into_iter()
        .map(|p| SystemProjectRow {
            organization_name: org_names
                .get(&p.organization_id)
                .cloned()
                .unwrap_or_else(|| format!("#{}", p.organization_id)),
            id: p.id,
            key: p.key,
            name: p.name,
            organization_id: p.organization_id,
            template: format!("{:?}", p.template).to_ascii_lowercase(),
            access_level: format!("{:?}", p.access_level).to_ascii_lowercase(),
            issue_counter: p.issue_counter,
            archived_at: p.archived_at.map(|ts| ts.to_string()),
            created_at: p.created_at.to_string(),
        })
        .collect();

    let user_rows: Vec<SystemUserRow> = users
        .into_iter()
        .map(|u| SystemUserRow {
            organizations_count: orgs_per_user.get(&u.id).copied().unwrap_or(0),
            id: u.id,
            name: u.name,
            email: u.email,
            is_super_admin: u.is_super_admin,
            email_verified: u.email_verified_at.is_some(),
            two_factor_enabled: u.two_factor.is_some(),
            suspended_at: u.suspended_at.map(|ts| ts.to_string()),
            auth_source: u.auth_source,
            created_at: u.created_at.to_string(),
        })
        .collect();

    let group_rows: Vec<SystemGroupRow> = groups
        .into_iter()
        .map(|g| SystemGroupRow {
            organization_name: org_names
                .get(&g.organization_id)
                .cloned()
                .unwrap_or_else(|| format!("#{}", g.organization_id)),
            members_count: members_per_group.get(&g.id).copied().unwrap_or(0),
            id: g.id,
            name: g.name,
            slug: g.slug,
            organization_id: g.organization_id,
            is_system: g.is_system,
            created_at: g.created_at.to_string(),
        })
        .collect();

    Ok(inertia::render(
        "Admin/SystemOverview",
        props! {
            "summary" => summary,
            "organizations" => org_rows,
            "deletionGraceDays" => DELETION_GRACE_DAYS,
            "projects" => project_rows,
            "users" => user_rows,
            "groups" => group_rows,
        },
    ))
}

pub async fn org_index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    let projects = Project::query()
        .filter(Project::organization_id.eq(org.id))
        .with(Project::lead)
        .order_by(Project::id.desc())
        .get()
        .await?;

    let memberships = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .order_by(OrganizationMember::id.asc())
        .get()
        .await?;

    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name.asc())
        .get()
        .await?;

    let group_ids: Vec<u64> = groups.iter().map(|g| g.id).collect();
    let mut members_per_group: HashMap<u64, u64> = HashMap::new();
    if !group_ids.is_empty() {
        let gm_rows = GroupMember::query()
            .filter(GroupMember::group_id.is_in(&group_ids))
            .get()
            .await?;
        for gm in gm_rows {
            *members_per_group.entry(gm.group_id).or_default() += 1;
        }
    }

    let pending_invitations_count = OrganizationInvitation::query()
        .filter(OrganizationInvitation::organization_id.eq(org.id) & OrganizationInvitation::accepted_at.is_null())
        .count()
        .await?;

    let issues_count = Issue::query().filter(Issue::organization_id.eq(org.id)).count().await?;

    let archived_projects_count = projects.iter().filter(|p| p.archived_at.is_some()).count() as u64;

    let summary = OrgOverviewSummary {
        projects_count: projects.len() as u64,
        archived_projects_count,
        members_count: memberships.len() as u64,
        groups_count: groups.len() as u64,
        pending_invitations_count,
        issues_count,
    };

    let project_rows: Vec<OrgProjectRow> = projects
        .into_iter()
        .map(|p| OrgProjectRow {
            id: p.id,
            key: p.key,
            name: p.name,
            template: format!("{:?}", p.template).to_ascii_lowercase(),
            access_level: format!("{:?}", p.access_level).to_ascii_lowercase(),
            lead_name: p.lead.as_ref().map(|u| u.name.clone()),
            issue_counter: p.issue_counter,
            archived_at: p.archived_at.map(|ts| ts.to_string()),
            created_at: p.created_at.to_string(),
        })
        .collect();

    let member_rows: Vec<OrgMemberRow> = memberships
        .into_iter()
        .map(|m| OrgMemberRow {
            user_id: m.user.id,
            name: m.user.name.clone(),
            email: m.user.email.clone(),
            role: format!("{:?}", m.role).to_ascii_lowercase(),
            two_factor_enabled: m.user.two_factor.is_some(),
            suspended_at: m.user.suspended_at.map(|ts| ts.to_string()),
            joined_at: m.user.created_at.to_string(),
        })
        .collect();

    let group_rows: Vec<OrgGroupRow> = groups
        .into_iter()
        .map(|g| OrgGroupRow {
            members_count: members_per_group.get(&g.id).copied().unwrap_or(0),
            id: g.id,
            name: g.name,
            slug: g.slug,
            is_system: g.is_system,
        })
        .collect();

    Ok(inertia::render(
        "Admin/OrgOverview",
        props! {
            "organization" => serde_json::json!({
                "id": org.id,
                "name": org.name,
                "slug": org.slug,
                "require_two_factor": org.require_two_factor,
            }),
            "summary" => summary,
            "projects" => project_rows,
            "members" => member_rows,
            "groups" => group_rows,
        },
    ))
}
