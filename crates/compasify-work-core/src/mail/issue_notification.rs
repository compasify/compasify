use laravel::mail::{Mailable, Message};
use laravel::view::{data, view};

#[derive(Clone)]
pub struct IssueNotificationMail {
    pub issue_key: String,
    pub title: String,
    pub actor_name: String,
    pub body: String,
    pub issue_url: String,
    pub message_id: Option<String>,
    pub reply_to: Option<String>,
    pub is_vietnamese: bool,
}

impl IssueNotificationMail {
    pub fn subject_for(issue_key: &str, title: &str, reply_enabled: bool) -> String {
        if reply_enabled {
            format!("[Compasify] [{issue_key}]: {title}")
        } else {
            format!("[Compasify] {issue_key}: {title}")
        }
    }
}

impl Mailable for IssueNotificationMail {
    fn build(&self) -> laravel::Result<Message> {
        let mut msg = Message::new()
            .subject(Self::subject_for(&self.issue_key, &self.title, self.reply_to.is_some()))
            .view(view(
                "mail.issue-notification",
                data! {
                    issue_key => &self.issue_key,
                    title => &self.title,
                    actor_name => &self.actor_name,
                    body => &self.body,
                    issue_url => &self.issue_url,
                    is_vietnamese => self.is_vietnamese,
                },
            ));

        if let Some(address) = &self.reply_to {
            msg = msg.reply_to(address.as_str());
        }

        if let Some(ref mid) = self.message_id {
            let trimmed = mid.trim();
            if !trimmed.is_empty() {
                let formatted = if trimmed.starts_with('<') && trimmed.ends_with('>') {
                    trimmed.to_owned()
                } else {
                    format!("<{}>", trimmed.trim_start_matches('<').trim_end_matches('>'))
                };
                msg = msg
                    .header("References", formatted.clone())
                    .header("X-Compasify-Thread-ID", formatted);
            }
        }

        Ok(msg)
    }
}
