use laravel::mail::Mailable;

#[derive(Clone, Mailable)]
#[mail(subject = "{subject}", view = "mail.system-test")]
pub struct SystemTestMail {
    pub subject: String,
    pub is_vietnamese: bool,
    pub app_name: String,
    pub sender_name: String,
    pub driver: String,
}
