use laravel::mail::{Mailable, Message};
use laravel::view::{data, view};

/// How long the framework keeps a reset or verification link valid.
const LINK_MINUTES: u32 = 60;

/// The framework's password reset email, in the language of the account.
#[derive(Clone)]
pub struct ResetPasswordMail {
    pub url: String,
    pub token: String,
    pub is_vietnamese: bool,
}

impl ResetPasswordMail {
    pub fn subject(&self) -> &'static str {
        if self.is_vietnamese {
            "Đặt lại mật khẩu"
        } else {
            "Reset your password"
        }
    }
}

impl Mailable for ResetPasswordMail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new().subject(self.subject()).view(view(
            "laravel::auth.reset-password",
            data! { url => self.url, minutes => LINK_MINUTES, is_vietnamese => self.is_vietnamese },
        )))
    }
}

/// The framework's email verification, in the language of the account.
#[derive(Clone)]
pub struct VerifyEmailMail {
    pub url: String,
    pub is_vietnamese: bool,
}

impl VerifyEmailMail {
    pub fn subject(&self) -> &'static str {
        if self.is_vietnamese {
            "Xác minh địa chỉ email"
        } else {
            "Verify your email address"
        }
    }
}

impl Mailable for VerifyEmailMail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new().subject(self.subject()).view(view(
            "laravel::auth.verify-email",
            data! { url => self.url, minutes => LINK_MINUTES, is_vietnamese => self.is_vietnamese },
        )))
    }
}
