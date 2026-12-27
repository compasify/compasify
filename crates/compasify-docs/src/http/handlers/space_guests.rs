use std::collections::HashMap;

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde::Serialize;
use serde_json::json;

use crate::http::handlers::pages::wants_json;
use crate::models::{
    OrgRole, OrganizationMember, Page, PageSpace, PageSpacePolicy, SpaceGuestMembership, SpaceGuestRole, User,
};
use crate::services::audit_logger::AuditLogger;
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSpaceGuestInput {
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    pub email: Option<String>,
    pub user_id: Option<u64>,
    #[validate(max_length(255))]
    pub name: Option<String>,
    pub page_id: Option<u64>,
    pub role: Option<SpaceGuestRole>,
    pub expires_at: Option<Timestamp>,
}

#[derive(Serialize)]
struct SpaceGuestDto {
    id: u64,
    organization_id: u64,
    space_id: u64,
    user_id: u64,
    page_id: Option<u64>,
    page_title: Option<String>,
    role: SpaceGuestRole,
    expires_at: Option<Timestamp>,
    is_expired: bool,
    user: crate::models::UserSummary,
    created_at: Timestamp,
}

async fn resolve_space_for_org(organization_id: u64, space_param: &str) -> laravel::Result<PageSpace> {
    let trimmed = space_param.trim();
    if trimmed.is_empty() {
        return Err(laravel::abort(404));
    }

    let space = if let Ok(id) = trimmed.parse::<u64>() {
        PageSpace::first_where(PageSpace::id.eq(id) & PageSpace::organization_id.eq(organization_id)).await?
    } else {
        let upper = trimmed.to_ascii_uppercase();
        PageSpace::first_where(PageSpace::organization_id.eq(organization_id) & PageSpace::key.eq(&upper)).await?
    };

    let Some(space) = space else {
        return Err(laravel::abort(404));
    };
    if space.is_archived() {
        return Err(laravel::abort(404));
    }
    Ok(space)
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = resolve_space_for_org(org.id, &space_param).await?;
    user.authorize(PageSpacePolicy::manage_guests, &space).await?;

    let memberships = SpaceGuestMembership::query()
        .filter(SpaceGuestMembership::space_id.eq(space.id))
        .with(SpaceGuestMembership::user)
        .order_by(SpaceGuestMembership::created_at.desc())
        .get()
        .await?;

    let page_ids: Vec<u64> = memberships.iter().filter_map(|m| m.page_id).collect();
    let page_titles: HashMap<u64, String> = if page_ids.is_empty() {
        HashMap::new()
    } else {
        Page::query()
            .filter(Page::id.is_in(&page_ids) & Page::deleted_at.is_null())
            .get()
            .await?
            .into_iter()
            .map(|p| (p.id, p.title))
            .collect()
    };

    let guests: Vec<SpaceGuestDto> = memberships
        .into_iter()
        .map(|m| SpaceGuestDto {
            id: m.id,
            organization_id: m.organization_id,
            space_id: m.space_id,
            user_id: m.user_id,
            page_id: m.page_id,
            page_title: m.page_id.and_then(|pid| page_titles.get(&pid).cloned()),
            role: m.role,
            expires_at: m.expires_at,
            is_expired: m.is_expired(),
            user: m.user.to_summary(),
            created_at: m.created_at,
        })
        .collect();

    Ok(Json(json!({
        "guests": guests,
        "allow_guest_access": space.allow_guest_access(),
    }))
    .into_response())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    input: ValidRequest<StoreSpaceGuestInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = resolve_space_for_org(org.id, &space_param).await?;
    user.authorize(PageSpacePolicy::manage_guests, &space).await?;

    if !space.allow_guest_access() {
        return Err(laravel::abort_with(403, "Guest access is turned off for this project."));
    }

    let (form, request) = input.into_parts();
    let now: Timestamp = laravel::now().into();

    if let Some(expires_at) = form.expires_at
        && expires_at <= now
    {
        invalid!(expires_at => "Expiration must be in the future.");
    }

    let mut page_title: Option<String> = None;
    if let Some(page_id) = form.page_id {
        let Some(page) = Page::find(page_id).await? else {
            invalid!(page_id => "The selected page does not exist.");
        };
        if page.organization_id != space.organization_id || page.is_deleted() {
            invalid!(page_id => "The selected page does not exist.");
        }
        let belongs_to_space = match page.space_id {
            Some(sid) => sid == space.id,
            None => page.resolve_space().await?.is_some_and(|s| s.id == space.id),
        };
        if !belongs_to_space {
            invalid!(page_id => "The selected page does not belong to this project.");
        }
        page_title = Some(page.title);
    }

    let email_opt = form
        .email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if form.user_id.is_none() && email_opt.is_none() {
        invalid!(email => "Provide an email address or user ID.");
    }

    let existing_user = if let Some(uid) = form.user_id {
        let Some(u) = User::find(uid).await? else {
            invalid!(user_id => "The selected user does not exist.");
        };
        Some(u)
    } else if let Some(ref email) = email_opt {
        User::first_where(User::email.eq(email)).await?
    } else {
        None
    };

    if let Some(ref candidate) = existing_user
        && let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(space.organization_id)
                & OrganizationMember::user_id.eq(candidate.id),
        )
        .await?
        && !member.role.is_guest()
    {
        invalid!(
            email => "This user is already an organization member. Grant docs permissions directly instead."
        );
    }

    let generated_password = if existing_user.is_none() {
        let raw_pw = laravel::str::random(32);
        Some(laravel::hash::make(&raw_pw).await?)
    } else {
        None
    };

    let role = form.role.unwrap_or(SpaceGuestRole::Viewer);
    let expires_at = form.expires_at;
    let target_page_id = form.page_id;
    let inviter_id = user.id;
    let space_id = space.id;
    let org_id = space.organization_id;

    let (guest_user, membership) = db::transaction(async |_| {
        let mut guest_user = match existing_user {
            Some(u) => u,
            None => {
                let email = email_opt.as_deref().unwrap_or_default();
                let derived_name = form
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| email.split('@').next().unwrap_or("Guest").to_owned());
                let pw_hash = generated_password
                    .as_ref()
                    .expect("generated password hash for new guest");
                create!(User {
                    name: &derived_name,
                    email,
                    password: pw_hash,
                    active_organization_id: Some(org_id),
                    timezone: "UTC",
                    locale: "en",
                    theme: "system",
                })
                .await?
            }
        };

        let existing_member = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(guest_user.id),
        )
        .await?;

        if let Some(member) = existing_member {
            if !member.role.is_guest() {
                invalid!(
                    email => "This user is already an organization member. Grant docs permissions directly instead."
                );
            }
        } else {
            create!(OrganizationMember {
                organization_id: org_id,
                user_id: guest_user.id,
                role: OrgRole::Guest,
                joined_at: laravel::now(),
            })
            .await?;
        }

        if guest_user.active_organization_id.is_none() {
            update!(guest_user {
                active_organization_id: Some(org_id),
            })
            .await?;
        }

        let existing_guest = match target_page_id {
            Some(pid) => {
                SpaceGuestMembership::first_where(
                    SpaceGuestMembership::space_id.eq(space_id)
                        & SpaceGuestMembership::user_id.eq(guest_user.id)
                        & SpaceGuestMembership::page_id.eq(pid),
                )
                .await?
            }
            None => {
                SpaceGuestMembership::first_where(
                    SpaceGuestMembership::space_id.eq(space_id)
                        & SpaceGuestMembership::user_id.eq(guest_user.id)
                        & SpaceGuestMembership::page_id.is_null(),
                )
                .await?
            }
        };

        let membership = match existing_guest {
            Some(mut m) => {
                update!(m {
                    role,
                    expires_at,
                    invited_by_id: inviter_id,
                })
                .await?;
                m
            }
            None => {
                create!(SpaceGuestMembership {
                    organization_id: org_id,
                    space_id,
                    user_id: guest_user.id,
                    page_id: target_page_id,
                    role,
                    expires_at,
                    invited_by_id: inviter_id,
                })
                .await?
            }
        };

        Ok((guest_user, membership))
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "docs",
        "space.guest.granted",
        Some("SpaceGuestMembership"),
        Some(membership.id),
        format!("Granted {} guest access in docs of '{}'", guest_user.email, space.key),
        json!({
            "space_id": space.id,
            "guest_user_id": guest_user.id,
            "page_id": membership.page_id,
            "role": membership.role,
            "expires_at": membership.expires_at,
        }),
    )
    .await;

    let dto = SpaceGuestDto {
        id: membership.id,
        organization_id: membership.organization_id,
        space_id: membership.space_id,
        user_id: membership.user_id,
        page_id: membership.page_id,
        page_title,
        role: membership.role,
        expires_at: membership.expires_at,
        is_expired: membership.is_expired(),
        user: guest_user.to_summary(),
        created_at: membership.created_at,
    };

    if wants_json(&request) {
        return Ok(Created(json!({ "guest": dto })).into_response());
    }
    inertia::flash("toast", "Guest access granted.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params((space_param, membership_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = resolve_space_for_org(org.id, &space_param).await?;
    user.authorize(PageSpacePolicy::manage_guests, &space).await?;

    let membership = SpaceGuestMembership::find(membership_id).await?.or_abort(404)?;
    if membership.space_id != space.id || membership.organization_id != space.organization_id {
        return Err(laravel::abort(404));
    }

    let guest_user_id = membership.user_id;
    let page_id = membership.page_id;
    membership.delete().await?;

    let _ = AuditLogger::record_from_request(
        &request,
        space.organization_id,
        user.id,
        "docs",
        "space.guest.revoked",
        Some("SpaceGuestMembership"),
        Some(membership_id),
        format!("Revoked guest access in docs of '{}'", space.key),
        json!({
            "space_id": space.id,
            "guest_user_id": guest_user_id,
            "page_id": page_id,
        }),
    )
    .await;

    if wants_json(&request) {
        return Ok(Json(json!({ "deleted": true, "id": membership_id })).into_response());
    }
    inertia::flash("toast", "Guest access revoked.")?;
    Ok(Redirect::back().into_response())
}
