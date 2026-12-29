use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Organization, User};
use crate::services::organization_lifecycle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotificationChannel {
    InApp,
    Email,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotificationEventType {
    IssueCreated,
    IssueUpdated,
    IssueAssigned,
    IssueCommented,
    UserMentioned,
    IssueMoved,
    WorklogLogged,
}

impl NotificationEventType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::IssueCreated => "issue_created",
            Self::IssueUpdated => "issue_updated",
            Self::IssueAssigned => "issue_assigned",
            Self::IssueCommented => "issue_commented",
            Self::UserMentioned => "user_mentioned",
            Self::IssueMoved => "issue_moved",
            Self::WorklogLogged => "worklog_logged",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotificationRecipientType {
    CurrentAssignee,
    Reporter,
    Watchers,
    ProjectLead,
    User,
    Group,
    ProjectRole,
    Mentioned,
}

#[model]
pub struct NotificationScheme {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub rules: HasMany<NotificationSchemeRule>,
}

#[model]
pub struct NotificationSchemeRule {
    pub id: u64,
    pub notification_scheme_id: u64,
    pub event_type: NotificationEventType,
    pub recipient_type: NotificationRecipientType,
    pub recipient_id: Option<u64>,
    #[default]
    pub channel: NotificationChannel,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub notification_scheme: BelongsTo<NotificationScheme>,
}

#[model]
pub struct Notification {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub issue_id: Option<u64>,
    pub actor_id: Option<u64>,
    pub event_type: String,
    pub title: String,
    pub body: String,
    pub url: String,
    pub read_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to(foreign_key = "actor_id")]
    pub actor: BelongsTo<Option<User>>,
}

impl Notification {
    /// Unread notifications a person can still open: those of disabled organizations do not count.
    pub async fn unread_count(user_id: u64) -> laravel::Result<u64> {
        Self::query()
            .filter(
                Self::user_id.eq(user_id)
                    & Self::read_at.is_null()
                    & Self::organization_id.is_not_in(organization_lifecycle::disabled_ids().await?),
            )
            .count()
            .await
    }
}

#[model]
pub struct DeferredNotification {
    pub id: u64,
    pub organization_id: u64,
    pub user_id: u64,
    pub issue_id: Option<u64>,
    pub event_type: String,
    pub title: String,
    pub body: Option<String>,
    pub deliver_after: Timestamp,
    pub delivered_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[factory(NotificationScheme)]
pub struct NotificationSchemeFactory;

impl NotificationSchemeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<NotificationScheme> {
        create!(NotificationScheme {
            organization: Organization::factory(),
            name: format!("{} Notification Scheme", fake.words(2)),
            is_default: false,
        })
    }
}

#[factory(NotificationSchemeRule)]
pub struct NotificationSchemeRuleFactory;

impl NotificationSchemeRuleFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<NotificationSchemeRule> {
        create!(NotificationSchemeRule {
            notification_scheme: NotificationScheme::factory(),
            event_type: NotificationEventType::IssueCreated,
            recipient_type: NotificationRecipientType::ProjectLead,
            channel: NotificationChannel::Both,
        })
    }
}

#[factory(Notification)]
pub struct NotificationFactory;

impl NotificationFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Notification> {
        create!(Notification {
            organization: Organization::factory(),
            user: User::factory(),
            event_type: "issue_created",
            title: fake.sentence(),
            body: fake.sentence(),
            url: "/browse/KAN-1",
            created_at: laravel::now(),
        })
    }
}
