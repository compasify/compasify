use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Issue, Organization, User};

#[model]
pub struct NotificationMute {
    pub id: u64,
    pub user_id: u64,
    pub organization_id: u64,
    pub issue_id: u64,
    #[default]
    pub created_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub issue: BelongsTo<Issue>,
}

impl NotificationMute {
    pub async fn muted_issue_ids(user_id: u64, organization_id: Option<u64>) -> laravel::Result<Vec<u64>> {
        let mut query = Self::query().filter(Self::user_id.eq(user_id));
        if let Some(org_id) = organization_id {
            query = query.filter(Self::organization_id.eq(org_id));
        }
        query.order_by(Self::id.asc()).pluck(Self::issue_id).await
    }

    pub async fn is_issue_muted(user_id: u64, issue_id: u64) -> laravel::Result<bool> {
        Self::query()
            .filter(Self::user_id.eq(user_id) & Self::issue_id.eq(issue_id))
            .exists()
            .await
    }
}
