use laravel::{abort_unless, db};

/// Shared by HTTP actions and background work. A worker never trusts the actor's
/// session or a membership cached when it was enqueued. Call inside a transaction.
pub struct SyncPolicy;

impl SyncPolicy {
    pub async fn authorize(actor_id: i64, organization_id: i64) -> laravel::Result<()> {
        let member = db::query!(
            "SELECT m.id FROM organization_members m JOIN users u ON u.id = m.user_id
             WHERE m.organization_id = {organization_id} AND m.user_id = {actor_id}
               AND m.role IN ('admin', 'owner') AND u.suspended_at IS NULL AND u.auth_source <> 'agent'
             FOR SHARE OF m, u"
        )
        .scalar::<i64>()
        .await?;
        abort_unless(member.is_some(), 403)
    }
}

#[derive(db::FromRow)]
pub struct SyncConnection {
    pub id: i64,
    pub organization_id: i64,
    pub provider: String,
    pub instance_fingerprint: String,
    pub can_read: bool,
    pub can_write: bool,
}

#[derive(db::FromRow)]
pub struct SyncCheckpoint {
    pub position: i64,
    pub cursor_token: Option<String>,
    pub blocked_type: Option<String>,
    pub blocked_id: Option<String>,
}

#[derive(db::FromRow)]
pub struct ExternalEntityMapping {
    pub compasify_entity_type: String,
    pub compasify_entity_id: i64,
    pub checksum: String,
    pub target_version: String,
    pub source_updated_at: Option<laravel::time::Timestamp>,
}
