use compasify_core::services::organization_lifecycle;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use sha2::{Digest, Sha256};

use crate::http::handlers::your_work;
use crate::models::{Group, GroupMember, Organization, OrganizationInvitation, OrganizationMember, User};

const DISABLED_MESSAGE: &str = "This organization is not available right now.";

/// The usable invitation a guest opened before being sent to sign in. It lets them create an
/// account while public registration is closed.
pub async fn pending_for_guest(session: &Session) -> laravel::Result<Option<OrganizationInvitation>> {
    let Some(intended) = session.get::<String>("url.intended") else {
        return Ok(None);
    };
    let path = intended.split(['?', '#']).next().unwrap_or_default();
    let Some(token) = path
        .strip_suffix("/accept")
        .and_then(|path| path.rsplit_once("/invitations/"))
        .map(|(_, token)| token)
    else {
        return Ok(None);
    };
    let token_hash = hex::encode(Sha256::digest(token.as_bytes()));
    let invitation = OrganizationInvitation::first_where(OrganizationInvitation::token_hash.eq(token_hash)).await?;
    let Some(invitation) = invitation.filter(|invitation| ensure_usable(invitation).is_ok()) else {
        return Ok(None);
    };
    Ok(organization_lifecycle::is_active(invitation.organization_id)
        .await?
        .then_some(invitation))
}

fn ensure_usable(invitation: &OrganizationInvitation) -> std::result::Result<(), (u16, &'static str)> {
    if invitation.revoked_at.is_some() {
        return Err((410, "This invitation has been revoked."));
    }
    if invitation.expires_at.is_past() {
        return Err((410, "This invitation has expired."));
    }
    if !invitation.is_link_invite && invitation.accepted_at.is_some() {
        return Err((410, "This invitation has already been used."));
    }
    if let Some(max_uses) = invitation.max_uses
        && invitation.use_count >= max_uses
    {
        return Err((410, "This invitation link has reached its usage limit."));
    }
    Ok(())
}

fn validate_invitation(
    invitation: &OrganizationInvitation,
    user: &User,
) -> std::result::Result<(), (u16, &'static str)> {
    ensure_usable(invitation)?;
    if let Some(target_email) = &invitation.email
        && target_email.to_lowercase() != user.email.to_lowercase()
    {
        return Err((403, "This invitation was sent to a different email address."));
    }
    Ok(())
}

pub async fn show(Authenticated(user): Authenticated<User>, Params(token): Params<String>) -> laravel::Result<Page> {
    let token_hash = hex::encode(Sha256::digest(token.as_bytes()));
    let invitation = OrganizationInvitation::query()
        .filter(OrganizationInvitation::token_hash.eq(token_hash))
        .with(OrganizationInvitation::organization)
        .first_or_fail()
        .await?;

    let status_error = if invitation.organization.disabled_at.is_some() {
        Some(DISABLED_MESSAGE)
    } else {
        validate_invitation(&invitation, &user).err().map(|(_, m)| m)
    };

    Ok(inertia::render(
        "Organizations/AcceptInvite",
        props! {
            "token" => token,
            "organization" => &*invitation.organization,
            "role" => invitation.role,
            "email" => &invitation.email,
            "error" => status_error,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Params(token): Params<String>,
) -> laravel::Result<Redirect> {
    let token_hash = hex::encode(Sha256::digest(token.as_bytes()));

    let org = db::transaction(async |tx| {
        let invitation: OrganizationInvitation = db::query!(
            tx,
            "SELECT * FROM organization_invitations WHERE token_hash = {token_hash} FOR UPDATE"
        )
        .select_one_as()
        .await?
        .or_abort(404)?;

        if let Err((status, msg)) = validate_invitation(&invitation, &user) {
            laravel::abort!(status, "{msg}");
        }
        if !organization_lifecycle::is_active(invitation.organization_id).await? {
            laravel::abort!(410, "{DISABLED_MESSAGE}");
        }

        let now = laravel::now().timestamp();
        let inv_id = invitation.id as i64;
        let updated_row = db::query!(
            tx,
            "UPDATE organization_invitations
             SET use_count = use_count + 1,
                 accepted_at = COALESCE(accepted_at, {now}),
                 updated_at = {now}
             WHERE id = {inv_id}
               AND revoked_at IS NULL
               AND expires_at > {now}
               AND (max_uses IS NULL OR use_count < max_uses)
               AND (is_link_invite OR accepted_at IS NULL)
             RETURNING id"
        )
        .update_returning()
        .await?;

        if updated_row.is_none() {
            laravel::abort!(410, "This invitation is no longer valid.");
        }

        let org = Organization::find_or_fail(invitation.organization_id).await?;

        let existing_member = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
        )
        .await?;

        if existing_member.is_none() {
            create!(OrganizationMember {
                organization_id: org.id,
                user_id: user.id,
                role: invitation.role,
                joined_at: laravel::now(),
            })
            .await?;
        }

        if let Some(users_group) =
            Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("users")).await?
        {
            let in_group = GroupMember::query()
                .filter(GroupMember::group_id.eq(users_group.id) & GroupMember::user_id.eq(user.id))
                .exists()
                .await?;
            if !in_group {
                create!(GroupMember {
                    group_id: users_group.id,
                    user_id: user.id,
                    created_at: laravel::now(),
                })
                .await?;
            }
        }

        update!(user {
            active_organization_id: Some(org.id),
        })
        .await?;

        Ok(org)
    })
    .await?;

    inertia::flash("toast", format!("Welcome to {}!", org.name))?;
    Ok(redirect!(your_work::index))
}
