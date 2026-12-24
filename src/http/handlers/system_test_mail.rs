use laravel::inertia;
use laravel::mail;
use laravel::prelude::*;

use crate::config::deployment;
use crate::mail::SystemTestMail;
use crate::models::{SystemSetting, User};
use crate::services::dev_mailbox;

#[laravel::input]
#[validate(authenticated)]
pub struct SendTestMailInput {
    #[transform(lowercase)]
    #[validate(email, max_length(255))]
    pub to: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<SendTestMailInput>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(user.is_super_admin, 403)?;
    let settings = SystemSetting::current().await?;

    let recipient = input
        .to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&user.email)
        .to_owned();

    let app_name = settings.effective_app_name();
    let driver = settings.mail_driver.clone();

    let is_vietnamese = user.locale.starts_with("vi");
    let subject = if is_vietnamese {
        format!("Email thử từ {app_name}")
    } else {
        format!("Test email from {app_name}")
    };

    let mailable = SystemTestMail {
        subject: subject.clone(),
        is_vietnamese,
        app_name,
        sender_name: user.name.clone(),
        driver: driver.clone(),
    };

    dev_mailbox::record(
        &recipient,
        subject,
        "system_test_mail",
        None,
        None,
        format!("Test email triggered by {} using driver `{driver}`.", user.name),
    );

    if let Err(err) = mail::to(recipient.as_str()).send(mailable).await {
        return Ok(
            Redirect::to("/admin/system-settings?section=mail").with("status", format!("Test email failed: {err}"))
        );
    }

    if !deployment::may_email(&laravel::config(), &recipient) {
        return Ok(Redirect::to("/admin/system-settings?section=mail").with(
            "status",
            format!("Test email not sent: {recipient} is not in MAIL_ALLOWED_RECIPIENTS."),
        ));
    }

    inertia::flash("toast", format!("Test email sent to {recipient}."))?;
    Ok(Redirect::to("/admin/system-settings?section=mail"))
}
