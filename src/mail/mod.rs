pub use compasify_docs::mail::page_notification;
pub use compasify_work::mail::filter_subscription;
pub use compasify_work_core::mail::issue_notification;
pub mod account;
pub mod organization_invite;
pub mod system_test_mail;

pub use account::{ResetPasswordMail, VerifyEmailMail};
pub use filter_subscription::{FilterSubscriptionIssueRow, FilterSubscriptionMail};
pub use issue_notification::IssueNotificationMail;
pub use organization_invite::OrganizationInviteMail;
pub use page_notification::PageNotificationMail;
pub use system_test_mail::SystemTestMail;
