use laravel::mail::Mailable;

#[derive(Clone, Mailable)]
#[mail(subject = "Test email from {app_name}", view = "mail.system-test")]
pub struct SystemTestMail {
    pub app_name: String,
    pub sender_name: String,
    pub driver: String,
}
