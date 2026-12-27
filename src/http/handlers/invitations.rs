use std::collections::HashSet;

use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::actions::organizations::invite::{CreateInvitationParams, create_invitation};
use crate::models::{
    Group, GroupMember, OrgRole, OrganizationInvitation, OrganizationMember, OrganizationPolicy, User,
};

#[derive(Serialize)]
pub struct MemberRow {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
    pub job_title: Option<String>,
    pub role: OrgRole,
    pub joined_at: laravel::time::Timestamp,
    pub can_create_projects: bool,
    pub can_create_projects_direct: bool,
    pub can_create_projects_via_group: bool,
}

#[derive(Serialize)]
pub struct GroupOptionRow {
    pub id: u64,
    pub name: String,
    pub slug: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateMemberInput {
    pub role: Sometimes<OrgRole>,
    pub can_create_projects: Sometimes<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateGlobalPermissionsInput {
    #[validate(required, one_of(["admins_only", "selected", "all_members"]))]
    pub create_project_mode: String,
    #[serde(default)]
    pub create_project_group_ids: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateInvitationInput {
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    pub email: Option<String>,
    #[serde(default = "default_member_role")]
    pub role: OrgRole,
    #[serde(default)]
    pub is_link_invite: bool,
    #[validate(min_value(1), max_value(500))]
    pub max_uses: Option<i32>,
    #[validate(min_value(1), max_value(90))]
    pub expires_in_days: Option<i64>,
}

fn default_member_role() -> OrgRole {
    OrgRole::Member
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let caller_member = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?;
    if caller_member.is_some_and(|m| m.role.is_guest()) {
        return Err(laravel::abort(403));
    }
    let can_manage = user.can(OrganizationPolicy::manage_members, &org).await?;

    let memberships = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .order_by(OrganizationMember::joined_at)
        .get()
        .await?;

    let global_perms = org.global_permissions();

    let org_groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .order_by(Group::name)
        .get()
        .await?;
    let group_options: Vec<GroupOptionRow> = org_groups
        .iter()
        .map(|g| GroupOptionRow {
            id: g.id,
            name: g.name.clone(),
            slug: g.slug.clone(),
        })
        .collect();

    let allowed_group_ids: Vec<u64> = org_groups
        .iter()
        .map(|g| g.id)
        .filter(|id| global_perms.create_project_group_ids.contains(id))
        .collect();
    let group_granted_user_ids: HashSet<u64> = if allowed_group_ids.is_empty() {
        HashSet::new()
    } else {
        GroupMember::query()
            .filter(GroupMember::group_id.is_in(allowed_group_ids))
            .pluck(GroupMember::user_id)
            .await?
            .into_iter()
            .collect()
    };

    let members: Vec<MemberRow> = memberships
        .into_iter()
        .map(|m| {
            let direct = !m.role.is_guest() && global_perms.create_project_user_ids.contains(&m.user.id);
            let via_group = !m.role.is_guest() && group_granted_user_ids.contains(&m.user.id);
            let can_create = !m.role.is_guest()
                && (m.role.is_admin() || global_perms.create_project_mode == "all_members" || direct || via_group);
            MemberRow {
                id: m.id,
                user_id: m.user.id,
                name: m.user.name.clone(),
                email: m.user.email.clone(),
                avatar_url: m.user.avatar_url(),
                job_title: m.user.job_title.clone(),
                role: m.role,
                joined_at: m.joined_at,
                can_create_projects: can_create,
                can_create_projects_direct: direct,
                can_create_projects_via_group: via_group,
            }
        })
        .collect();

    let invitations = if can_manage {
        OrganizationInvitation::query()
            .filter(OrganizationInvitation::organization_id.eq(org.id) & OrganizationInvitation::revoked_at.is_null())
            .order_by(OrganizationInvitation::created_at.desc())
            .get()
            .await?
    } else {
        Vec::new()
    };

    Ok(inertia::render(
        "Organizations/Members",
        props! {
            "organization" => org,
            "members" => members,
            "invitations" => invitations,
            "canManage" => can_manage,
            "groups" => group_options,
            "globalPermissions" => global_perms,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<CreateInvitationInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_members, &org).await?;

    if input.role == OrgRole::Owner {
        return Err(laravel::abort(403));
    }
    if input.role.is_guest() {
        invalid!(role => "Invite external guests from the Docs settings of a project instead of organization invitations.");
    }

    let result = create_invitation(CreateInvitationParams {
        organization: &org,
        inviter: &user,
        email: input.email.as_deref(),
        role: input.role,
        is_link_invite: input.is_link_invite,
        max_uses: input.max_uses,
        expires_in_days: input.expires_in_days,
    })
    .await?;

    inertia::flash("invite_url", result.accept_url)?;
    inertia::flash("invite_token", result.raw_token)?;
    inertia::flash("toast", "Invitation created.")?;

    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(invitation_id): Params<u64>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_members, &org).await?;

    let mut invitation = OrganizationInvitation::find_or_fail(invitation_id).await?;
    laravel::abort_unless(invitation.organization_id == org.id, 404)?;

    laravel::model::update!(invitation {
        revoked_at: Some(laravel::now().timestamp()),
    })
    .await?;

    inertia::flash("toast", "Invitation revoked.")?;
    Ok(Redirect::back())
}

pub async fn update_member(
    Authenticated(mut user): Authenticated<User>,
    Params(member_id): Params<u64>,
    Valid(input): Valid<UpdateMemberInput>,
) -> laravel::Result<Redirect> {
    let mut org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_members, &org).await?;

    let mut target = OrganizationMember::find_or_fail(member_id).await?;
    laravel::abort_unless(target.organization_id == org.id, 404)?;

    let effective_role = match input.role {
        Sometimes::Present(new_role) => new_role,
        Sometimes::Missing => target.role,
    };

    if matches!(input.can_create_projects, Sometimes::Present(true)) && effective_role.is_guest() {
        return Err(laravel::abort(403));
    }

    if let Sometimes::Present(new_role) = input.role {
        if target.role == OrgRole::Owner || new_role == OrgRole::Owner {
            return Err(laravel::abort(403));
        }
        if target.role.is_guest() && !new_role.is_guest() {
            return Err(laravel::abort(403));
        }
        if target.user_id == user.id && !new_role.is_admin() {
            return Err(laravel::abort(403));
        }
        update!(target { role: new_role }).await?;
        if new_role.is_guest() {
            let mut perms = org.global_permissions();
            if perms.create_project_user_ids.contains(&target.user_id) {
                perms.create_project_user_ids.retain(|id| *id != target.user_id);
                let next_settings = org.with_global_permissions_settings(&perms);
                update!(org {
                    settings: next_settings,
                })
                .await?;
            }
        }
    }

    if let Sometimes::Present(allow_create) = input.can_create_projects {
        let mut perms = org.global_permissions();
        if allow_create {
            if !perms.create_project_user_ids.contains(&target.user_id) {
                perms.create_project_user_ids.push(target.user_id);
            }
            if perms.create_project_mode == "admins_only" {
                perms.create_project_mode = "selected".to_owned();
            }
        } else {
            perms.create_project_user_ids.retain(|id| *id != target.user_id);
        }
        let next_settings = org.with_global_permissions_settings(&perms);
        update!(org {
            settings: next_settings,
        })
        .await?;
    }

    inertia::flash("toast", "Member permissions updated.")?;
    Ok(Redirect::back())
}

pub async fn update_global_permissions(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UpdateGlobalPermissionsInput>,
) -> laravel::Result<Redirect> {
    let mut org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_members, &org).await?;

    let valid_group_ids: Vec<u64> = if input.create_project_group_ids.is_empty() {
        Vec::new()
    } else {
        Group::query()
            .filter(Group::organization_id.eq(org.id) & Group::id.is_in(input.create_project_group_ids))
            .pluck(Group::id)
            .await?
    };

    let mut perms = org.global_permissions();
    perms.create_project_mode = input.create_project_mode;
    perms.create_project_group_ids = if perms.create_project_mode == "admins_only" {
        Vec::new()
    } else {
        valid_group_ids
    };
    if perms.create_project_mode == "admins_only" {
        perms.create_project_user_ids.clear();
    }

    let next_settings = org.with_global_permissions_settings(&perms);
    update!(org {
        settings: next_settings,
    })
    .await?;

    inertia::flash("toast", "Project creation permissions updated.")?;
    Ok(Redirect::back())
}
