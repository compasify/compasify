use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Group, GroupMember, OrganizationMember, OrganizationPolicy, User};

#[derive(Serialize)]
pub struct GroupMemberDto {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
}

#[derive(Serialize)]
pub struct GroupDto {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub is_system: bool,
    pub members: Vec<GroupMemberDto>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateGroupInput {
    #[validate(required, max_length(100))]
    pub name: String,
    #[validate(max_length(80), alpha_dash)]
    pub slug: Option<String>,
    #[validate(max_length(500))]
    pub description: Option<String>,
}

#[laravel::input(fills = Group)]
#[validate(authenticated)]
pub struct UpdateGroupInput {
    #[validate(required, max_length(100))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct GroupMemberInput {
    #[validate(required, exists(User::id))]
    pub user_id: u64,
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let can_manage = user.can(OrganizationPolicy::manage_groups, &org).await?;

    let groups = Group::query()
        .filter(Group::organization_id.eq(org.id))
        .with(Group::members.with(GroupMember::user))
        .order_by(Group::name)
        .get()
        .await?;

    let group_dtos: Vec<GroupDto> = groups
        .into_iter()
        .map(|g| GroupDto {
            id: g.id,
            name: g.name,
            slug: g.slug,
            description: g.description,
            is_system: g.is_system,
            members: g
                .members
                .iter()
                .map(|gm| GroupMemberDto {
                    id: gm.id,
                    user_id: gm.user.id,
                    name: gm.user.name.clone(),
                    email: gm.user.email.clone(),
                    avatar_url: gm.user.avatar_url(),
                })
                .collect(),
        })
        .collect();

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let available_users: Vec<_> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    Ok(inertia::render(
        "Organizations/Groups",
        props! {
            "organization" => org,
            "groups" => group_dtos,
            "orgUsers" => available_users,
            "canManage" => can_manage,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<CreateGroupInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_groups, &org).await?;

    let slug = input
        .slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.slug())
        .unwrap_or_else(|| input.name.slug());

    let exists = Group::query()
        .filter(Group::organization_id.eq(org.id) & Group::slug.eq(&slug))
        .exists()
        .await?;
    if exists {
        invalid!(name => "A group with this slug already exists in this organization.");
    }

    create!(Group {
        organization_id: org.id,
        name: input.name.trim(),
        slug,
        description: input.description.as_deref(),
        is_system: false,
    })
    .await?;

    inertia::flash("toast", "Group created.")?;
    Ok(Redirect::back())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    mut group: Group,
    Valid(input): Valid<UpdateGroupInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(group.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_groups, &org).await?;

    update!(group { ..input }).await?;
    inertia::flash("toast", "Group updated.")?;
    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(mut user): Authenticated<User>, group: Group) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(group.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_groups, &org).await?;

    if group.is_system {
        laravel::abort!(422, "System groups cannot be deleted.");
    }

    group.delete().await?;
    inertia::flash("toast", "Group deleted.")?;
    Ok(Redirect::back())
}

pub async fn add_member(
    Authenticated(mut user): Authenticated<User>,
    group: Group,
    Valid(input): Valid<GroupMemberInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(group.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_groups, &org).await?;

    let is_org_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(input.user_id))
        .exists()
        .await?;
    if !is_org_member {
        invalid!(user_id => "User must be a member of this organization.");
    }

    let already = GroupMember::query()
        .filter(GroupMember::group_id.eq(group.id) & GroupMember::user_id.eq(input.user_id))
        .exists()
        .await?;
    if !already {
        create!(GroupMember {
            group_id: group.id,
            user_id: input.user_id,
            created_at: laravel::now(),
        })
        .await?;
    }

    inertia::flash("toast", "Member added to group.")?;
    Ok(Redirect::back())
}

pub async fn remove_member(
    Authenticated(mut user): Authenticated<User>,
    group: Group,
    Params((_, member_user_id)): Params<(u64, u64)>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(group.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_groups, &org).await?;

    GroupMember::query()
        .filter(GroupMember::group_id.eq(group.id) & GroupMember::user_id.eq(member_user_id))
        .delete()
        .await?;

    inertia::flash("toast", "Member removed from group.")?;
    Ok(Redirect::back())
}
