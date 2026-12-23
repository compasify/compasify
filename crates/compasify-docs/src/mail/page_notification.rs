use laravel::mail::{Mailable, Message};
use laravel::view::{data, view};

#[derive(Clone)]
pub struct PageNotificationMail {
    pub page_title: String,
    pub actor_name: String,
    pub event_label: String,
    pub body: String,
    pub page_url: String,
    pub is_vietnamese: bool,
}

impl Mailable for PageNotificationMail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new()
            .subject(format!("[Compasify] {}: {}", self.event_label, self.page_title))
            .view(view(
                "mail.page-notification",
                data! {
                    page_title => &self.page_title,
                    actor_name => &self.actor_name,
                    event_label => &self.event_label,
                    body => &self.body,
                    page_url => &self.page_url,
                    is_vietnamese => self.is_vietnamese,
                },
            )))
    }
}
