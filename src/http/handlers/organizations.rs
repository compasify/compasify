use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;

use crate::actions::organizations::bootstrap::{
    create_organization_with_defaults, ensure_user_has_organization, sync_active_organization,
};
use crate::actions::organizations::lifecycle::DELETION_GRACE_DAYS;
use crate::models::{AiConfigScope, OrgRole, Organization, OrganizationMember, OrganizationPolicy, User};
use crate::services::page_ai;

#[derive(Serialize)]
pub struct OrgListEntry {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub role: OrgRole,
    pub member_count: u64,
    pub is_active: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateOrganizationInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(80), alpha_dash)]
    pub slug: Option<String>,
}

#[laravel::input(fills = Organization)]
#[validate(authenticated)]
pub struct UpdateOrganizationInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(required, max_length(80), alpha_dash)]
    pub slug: Sometimes<String>,
    pub require_two_factor: Sometimes<bool>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let active_org = sync_active_organization(&mut user).await?;
    let memberships = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .with(OrganizationMember::organization)
        .get()
        .await?;

    let mut entries = Vec::with_capacity(memberships.len());
    for m in memberships {
        let member_count = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(m.organization.id))
            .count()
            .await?;
        entries.push(OrgListEntry {
            id: m.organization.id,
            name: m.organization.name.clone(),
            slug: m.organization.slug.clone(),
            role: m.role,
            member_count,
            is_active: active_org.as_ref().is_some_and(|org| org.id == m.organization.id),
        });
    }

    if request.wants_json() {
        return Ok(Json(entries).into_response());
    }

    Ok(Redirect::to("/organizations/settings").into_response())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<CreateOrganizationInput>,
) -> laravel::Result<Redirect> {
    user.authorize(OrganizationPolicy::create, ()).await?;
    let normalized_slug = input
        .slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.ascii().slug());
    if let Some(ref normalized) = normalized_slug {
        if normalized.is_empty() {
            invalid!(slug => "The slug must contain at least one letter or number.");
        }
        let taken = Organization::query()
            .filter(Organization::slug.eq(normalized))
            .exists()
            .await?;
        if taken {
            invalid!(slug => "This organization slug is already taken.");
        }
    }

    let org = create_organization_with_defaults(&user, &input.name, normalized_slug.as_deref()).await?;
    update!(user {
        active_organization_id: Some(org.id),
    })
    .await?;

    inertia::flash("toast", "Organization created.")?;
    Ok(Redirect::to("/organizations/settings"))
}

pub async fn settings(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = sync_active_organization(&mut user).await?;
    let can_manage = if let Some(ref org) = org {
        user.can(OrganizationPolicy::update, org).await?
    } else {
        false
    };
    let can_manage_lifecycle = if let Some(ref org) = org {
        user.can(OrganizationPolicy::manage_lifecycle, org).await?
    } else {
        false
    };
    let icon_url = org
        .as_ref()
        .filter(|org| org.icon_path.is_some())
        .map(|org| format!("/organizations/{}/logo", org.id));
    let can_manage_ai = if let Some(ref org) = org {
        user.can(OrganizationPolicy::manage_schemes, org).await?
    } else {
        false
    };
    let ai_config = if can_manage_ai {
        if let Some(ref org) = org {
            Some(page_ai::get_config_summary(AiConfigScope::Organization, Some(org.id)).await?)
        } else {
            None
        }
    } else {
        None
    };

    Ok(inertia::render(
        "Organizations/Settings",
        props! {
            "organization" => org,
            "iconUrl" => icon_url,
            "canManage" => can_manage,
            "canManageLifecycle" => can_manage_lifecycle,
            "deletionGraceDays" => DELETION_GRACE_DAYS,
            "canCreateOrganization" => user.can(OrganizationPolicy::create, ()).await?,
            "aiConfig" => ai_config,
        },
    ))
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UpdateOrganizationInput>,
) -> laravel::Result<Redirect> {
    let mut org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::update, &org).await?;

    let mut input = input;
    if let Sometimes::Present(slug) = &mut input.slug {
        let normalized = slug.trim().ascii().slug();
        if normalized.is_empty() {
            invalid!(slug => "The slug must contain at least one letter or number.");
        }
        let taken = Organization::query()
            .filter(Organization::slug.eq(&normalized) & Organization::id.ne(org.id))
            .exists()
            .await?;
        if taken {
            invalid!(slug => "This organization slug is already taken.");
        }
        *slug = normalized;
    }

    update!(org { ..input }).await?;
    inertia::flash("toast", "Organization settings updated.")?;
    Ok(Redirect::back())
}
