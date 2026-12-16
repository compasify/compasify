use laravel::db;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Organization, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotificationEmailMode {
    #[default]
    Instant,
    Digest,
    Off,
}

impl NotificationEmailMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Instant => "instant",
            Self::Digest => "digest",
            Self::Off => "off",
        }
    }
}

#[model]
pub struct NotificationPreference {
    pub id: u64,
    pub user_id: u64,
    pub organization_id: u64,
    #[default]
    pub channel_in_app: bool,
    #[default]
    pub email_mode: NotificationEmailMode,
    #[default]
    pub digest_hour_utc: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub organization: BelongsTo<Organization>,
}

impl NotificationPreference {
    pub async fn for_user_in_org(user_id: u64, organization_id: u64) -> laravel::Result<Self> {
        if let Some(existing) =
            Self::first_where(Self::user_id.eq(user_id) & Self::organization_id.eq(organization_id)).await?
        {
            return Ok(existing);
        }

        let uid = user_id as i64;
        let oid = organization_id as i64;
        let now: Timestamp = laravel::now().into();
        let mode = NotificationEmailMode::Instant.as_str();
        db::query!(
            "INSERT INTO notification_preferences
                (user_id, organization_id, channel_in_app, email_mode, digest_hour_utc, created_at, updated_at)
             VALUES ({uid}, {oid}, TRUE, {mode}, 9, {now}, {now})
             ON CONFLICT (user_id, organization_id) DO NOTHING"
        )
        .insert()
        .await?;

        Self::first_where(Self::user_id.eq(user_id) & Self::organization_id.eq(organization_id))
            .await?
            .or_abort(500)
    }
}
