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
}

impl Mailable for IssueNotificationMail {
    fn build(&self) -> laravel::Result<Message> {
        let mut msg = Message::new()
            .subject(format!("[Compasify] {}: {}", self.issue_key, self.title))
            .view(view(
                "mail.issue-notification",
                data! {
                    issue_key => &self.issue_key,
                    title => &self.title,
                    actor_name => &self.actor_name,
                    body => &self.body,
                    issue_url => &self.issue_url,
                },
            ));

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
