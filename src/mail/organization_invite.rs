use laravel::mail::Mailable;

#[derive(Clone, Mailable)]
#[mail(
    subject = "You're invited to join {organization_name} on {app_name}",
    view = "mail.organization-invite"
)]
pub struct OrganizationInviteMail {
    pub app_name: String,
    pub organization_name: String,
    pub inviter_name: String,
    pub role: String,
    pub accept_url: String,
}
