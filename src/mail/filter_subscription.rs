use laravel::mail::Mailable;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct FilterSubscriptionIssueRow {
    pub key: String,
    pub summary: String,
    pub status_name: String,
    pub priority_name: String,
    pub assignee_name: String,
    pub url: String,
}

#[derive(Clone, Mailable)]
#[mail(
    subject = "[Compasify] Filter Subscription: {filter_name} ({total_count} issues)",
    view = "mail.filter-subscription"
)]
pub struct FilterSubscriptionMail {
    pub filter_name: String,
    pub jql: String,
    pub total_count: u64,
    pub filter_url: String,
    pub issues: Vec<FilterSubscriptionIssueRow>,
}
