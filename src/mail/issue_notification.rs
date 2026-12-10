use laravel::mail::Mailable;

#[derive(Clone, Mailable)]
#[mail(subject = "[Compasify] {issue_key}: {title}", view = "mail.issue-notification")]
pub struct IssueNotificationMail {
    pub issue_key: String,
    pub title: String,
    pub actor_name: String,
    pub body: String,
    pub issue_url: String,
}
