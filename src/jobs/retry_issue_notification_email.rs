use laravel::auth::Access;
use laravel::queue::{Queueable, job};

use crate::listeners::issue_notifications::send_issue_email;
use crate::mail::IssueNotificationMail;
use crate::models::{Issue, IssuePolicy, NotificationMute, User};

/// Sends one person the notification email that failed the first time.
#[derive(Clone, Debug, Queueable)]
pub struct RetryIssueNotificationEmail {
    pub issue_id: u64,
    pub recipient_id: u64,
    pub event_type: String,
    pub issue_key: String,
    pub title: String,
    pub actor_name: String,
    pub body: String,
    pub issue_url: String,
    pub message_id: Option<String>,
    pub reply_to: Option<String>,
    pub is_vietnamese: bool,
}

impl RetryIssueNotificationEmail {
    pub fn new(issue_id: u64, recipient_id: u64, event_type: &str, mail: &IssueNotificationMail) -> Self {
        Self {
            issue_id,
            recipient_id,
            event_type: event_type.to_owned(),
            issue_key: mail.issue_key.clone(),
            title: mail.title.clone(),
            actor_name: mail.actor_name.clone(),
            body: mail.body.clone(),
            issue_url: mail.issue_url.clone(),
            message_id: mail.message_id.clone(),
            reply_to: mail.reply_to.clone(),
            is_vietnamese: mail.is_vietnamese,
        }
    }
}

#[job(tries = 3, backoff = [5.minutes(), 30.minutes()], timeout = 60.seconds())]
impl RetryIssueNotificationEmail {
    pub async fn handle(self) -> laravel::Result<()> {
        let (Some(issue), Some(recipient)) = (Issue::find(self.issue_id).await?, User::find(self.recipient_id).await?)
        else {
            return Ok(());
        };
        if NotificationMute::is_issue_muted(recipient.id, issue.id).await?
            || IssuePolicy::view(&recipient, &issue).await? != Access::allow()
        {
            return Ok(());
        }

        let mail = IssueNotificationMail {
            issue_key: self.issue_key,
            title: self.title,
            actor_name: self.actor_name,
            body: self.body,
            issue_url: self.issue_url,
            message_id: self.message_id,
            reply_to: self.reply_to,
            is_vietnamese: self.is_vietnamese,
        };
        send_issue_email(&issue, &recipient, &self.event_type, mail).await
    }
}
