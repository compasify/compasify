use laravel::mail::Mailable;

#[derive(Clone, Mailable)]
#[mail(subject = "{subject}", view = "mail.organization-invite")]
pub struct OrganizationInviteMail {
    pub subject: String,
    pub is_vietnamese: bool,
    pub app_name: String,
    pub organization_name: String,
    pub inviter_name: String,
    pub role: String,
    pub accept_url: String,
}
