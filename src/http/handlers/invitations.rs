use laravel::inertia::{self, Page, props};
use laravel::mail;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::invalid;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::mail::OrganizationInviteMail;
use crate::models::{OrgRole, OrganizationInvitation, OrganizationMember, OrganizationPolicy, User};
use crate::services::dev_mailbox;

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
    let can_manage = user.can(OrganizationPolicy::manage_members, &org).await?;

    let memberships = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .order_by(OrganizationMember::joined_at)
        .get()
        .await?;

    let members: Vec<MemberRow> = memberships
        .into_iter()
        .map(|m| MemberRow {
            id: m.id,
            user_id: m.user.id,
            name: m.user.name.clone(),
            email: m.user.email.clone(),
            avatar_url: m.user.avatar_url(),
            job_title: m.user.job_title.clone(),
            role: m.role,
            joined_at: m.joined_at,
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
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<CreateInvitationInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_members, &org).await?;

    if !input.is_link_invite && input.email.is_none() {
        invalid!(email => "Please provide an email address or create a shareable invite link.");
    }

    if let Some(email) = &input.email {
        let already_member = User::first_where(User::email.eq(email)).await?;
        if let Some(existing) = already_member {
            let is_member = OrganizationMember::query()
                .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(existing.id))
                .exists()
                .await?;
            if is_member {
                invalid!(email => "This user is already a member of the organization.");
            }
        }
    }

    let raw_token = laravel::str::random(40);
    let token_hash = hex::encode(Sha256::digest(raw_token.as_bytes()));
    let days = input.expires_in_days.unwrap_or(7);
    let expires_at = laravel::now().plus(days.days()).timestamp();

    let invitation = create!(OrganizationInvitation {
        organization_id: org.id,
        email: input.email.as_deref(),
        role: input.role,
        token_hash,
        is_link_invite: input.is_link_invite,
        max_uses: input.max_uses,
        invited_by: user.id,
        expires_at,
    })
    .await?;

    let accept_url = route!(crate::http::handlers::invitation_accepts::show, token = &raw_token)?;

    if let Some(email) = &invitation.email {
        let mailable = OrganizationInviteMail {
            organization_name: org.name.clone(),
            inviter_name: user.name.clone(),
            role: input.role.as_str().to_owned(),
            accept_url: accept_url.clone(),
        };

        dev_mailbox::record(
            email,
            format!("You're invited to join {} on Compasify", org.name),
            "organization_invite",
            Some(accept_url.clone()),
            Some(raw_token.clone()),
            format!("{} invited you to join {}", user.name, org.name),
        );

        mail::to(email.as_str()).queue(mailable).await?;
    }

    inertia::flash("invite_url", accept_url)?;
    inertia::flash("invite_token", raw_token)?;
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
