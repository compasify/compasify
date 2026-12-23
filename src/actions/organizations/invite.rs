use laravel::mail;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::invalid;
use sha2::{Digest, Sha256};

use crate::mail::OrganizationInviteMail;
use crate::models::{OrgRole, Organization, OrganizationInvitation, OrganizationMember, SystemSetting, User};
use crate::services::dev_mailbox;

pub struct CreateInvitationParams<'a> {
    pub organization: &'a Organization,
    pub inviter: &'a User,
    pub email: Option<&'a str>,
    pub role: OrgRole,
    pub is_link_invite: bool,
    pub max_uses: Option<i32>,
    pub expires_in_days: Option<i64>,
}

pub struct InvitationResult {
    pub invitation: OrganizationInvitation,
    pub accept_url: String,
    pub raw_token: String,
}

pub async fn create_invitation(params: CreateInvitationParams<'_>) -> laravel::Result<InvitationResult> {
    let org = params.organization;
    let inviter = params.inviter;
    let normalized_email = params.email.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty());

    if !params.is_link_invite && normalized_email.is_none() {
        invalid!(email => "Please provide an email address or create a shareable invite link.");
    }

    if let Some(ref email) = normalized_email
        && let Some(existing) = User::first_where(User::email.eq(email)).await?
    {
        let is_member = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(existing.id))
            .exists()
            .await?;
        if is_member {
            invalid!(email => "This user is already a member of the organization.");
        }
    }

    let raw_token = laravel::str::random(40);
    let token_hash = hex::encode(Sha256::digest(raw_token.as_bytes()));
    let days = params.expires_in_days.unwrap_or(7);
    let expires_at = laravel::now().plus(days.days()).timestamp();

    let invitation = create!(OrganizationInvitation {
        organization_id: org.id,
        email: normalized_email.as_deref(),
        role: params.role,
        token_hash,
        is_link_invite: params.is_link_invite,
        max_uses: params.max_uses,
        invited_by: inviter.id,
        expires_at,
    })
    .await?;

    let accept_url = route!(crate::http::handlers::invitation_accepts::show, token = &raw_token)?;

    if let Some(ref email) = invitation.email {
        let app_name = SystemSetting::find(1)
            .await
            .ok()
            .flatten()
            .map(|s| s.effective_app_name())
            .unwrap_or_else(|| "Compasify".to_owned());

        // The invited person may have no account yet, so the mail uses the inviter's language.
        let is_vietnamese = inviter.locale.starts_with("vi");
        let subject = if is_vietnamese {
            format!("Lời mời tham gia {} trên {app_name}", org.name)
        } else {
            format!("You're invited to join {} on {app_name}", org.name)
        };
        let role = match (is_vietnamese, params.role) {
            (true, OrgRole::Owner) => "chủ sở hữu",
            (true, OrgRole::Admin) => "quản trị viên",
            (true, OrgRole::Member) => "thành viên",
            (true, OrgRole::Guest) => "khách",
            (false, role) => role.as_str(),
        };
        let mailable = OrganizationInviteMail {
            subject: subject.clone(),
            is_vietnamese,
            app_name: app_name.clone(),
            organization_name: org.name.clone(),
            inviter_name: inviter.name.clone(),
            role: role.to_owned(),
            accept_url: accept_url.clone(),
        };

        dev_mailbox::record(
            email,
            subject,
            "organization_invite",
            Some(accept_url.clone()),
            Some(raw_token.clone()),
            format!("{} invited you to join {}", inviter.name, org.name),
        );

        mail::to(email.as_str()).queue(mailable).await?;
    }

    Ok(InvitationResult {
        invitation,
        accept_url,
        raw_token,
    })
}
