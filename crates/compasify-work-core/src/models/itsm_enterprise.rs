use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::Value;

#[model]
pub struct ServicePortal {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub slug: String,
    pub name: String,
    pub description: Option<String>,
    #[default]
    pub branding_config: Value,
    pub kb_space_id: Option<u64>,
    #[default]
    pub allow_public_signup: bool,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ServiceRequestType {
    pub id: u64,
    pub portal_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub issue_type_id: u64,
    pub default_priority_id: Option<u64>,
    #[default]
    pub itsm_kind: String,
    #[default]
    pub portal_fields: Value,
    #[default]
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ServiceQueue {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    #[default]
    pub cql_filter: String,
    #[default]
    pub position: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct SlaPolicy {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub name: String,
    #[default]
    pub metric_kind: String,
    #[default]
    pub target_minutes: i32,
    #[default]
    pub business_hours_only: bool,
    #[default]
    pub work_start_hour: i32,
    #[default]
    pub work_end_hour: i32,
    #[default]
    pub working_days: Value,
    #[default]
    pub pause_status_ids: Value,
    #[default]
    pub stop_status_ids: Value,
    pub priority_filter: Option<String>,
    pub customer_tier_filter: Option<String>,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct IssueSlaTimer {
    pub id: u64,
    pub issue_id: u64,
    pub sla_policy_id: u64,
    #[default]
    pub state: String,
    #[default]
    pub started_at: Timestamp,
    pub paused_at: Option<Timestamp>,
    pub completed_at: Option<Timestamp>,
    #[default]
    pub elapsed_business_minutes: i32,
    #[default]
    pub target_minutes: i32,
    pub due_at: Option<Timestamp>,
    #[default]
    pub breached: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct CmdbAsset {
    pub id: u64,
    pub organization_id: u64,
    #[default]
    pub asset_type: String,
    pub name: String,
    pub identifier: Option<String>,
    #[default]
    pub status: String,
    pub owner_id: Option<u64>,
    #[default]
    pub attributes: Value,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct IssueCmdbAsset {
    pub id: u64,
    pub issue_id: u64,
    pub asset_id: u64,
    #[default]
    pub relation_kind: String,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct WorkItemShare {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub issue_id: Option<u64>,
    pub guest_user_id: u64,
    #[default]
    pub access_level: String,
    pub expires_at: Option<Timestamp>,
    pub granted_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct SamlProvider {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub entity_id: String,
    pub sso_url: String,
    pub x509_certificate: String,
    #[default]
    pub attribute_mapping: Value,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ScimToken {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub token_hash: String,
    #[default]
    pub is_active: bool,
    pub last_used_at: Option<Timestamp>,
    pub created_by: Option<u64>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct UserPasskey {
    pub id: u64,
    pub user_id: u64,
    pub credential_id: String,
    pub public_key_cose: String,
    pub name: String,
    #[default]
    pub sign_count: i64,
    pub last_used_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct SiemStream {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    #[default]
    pub provider: String,
    pub endpoint_url: String,
    pub secret_header: Option<String>,
    #[default]
    pub is_active: bool,
    pub last_shipped_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct OrgRetentionPolicy {
    pub id: u64,
    pub organization_id: u64,
    pub entity_scope: String,
    pub retention_days: Option<i32>,
    #[default]
    pub legal_hold_enabled: bool,
    pub legal_hold_reason: Option<String>,
    pub updated_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct OrgBackupSnapshot {
    pub id: u64,
    pub organization_id: u64,
    pub checksum_sha256: String,
    #[default]
    pub payload_json: Value,
    #[default]
    pub entity_counts: Value,
    pub created_by: Option<u64>,
    #[default]
    pub created_at: Timestamp,
}

#[model]
pub struct CloudStorageLink {
    pub id: u64,
    pub organization_id: u64,
    pub issue_id: u64,
    #[default]
    pub provider: String,
    pub external_url: String,
    pub title: String,
    pub created_by: Option<u64>,
    #[default]
    pub created_at: Timestamp,
}

/// Computes exact business minutes between `[start_sec, end_sec]` respecting working days (1=Mon..7=Sun)
/// and `[work_start_hour, work_end_hour)` in UTC. Outside business hours, the SLA clock does NOT advance!
pub fn compute_business_minutes(
    start: Timestamp,
    end: Timestamp,
    business_hours_only: bool,
    work_start_hour: i32,
    work_end_hour: i32,
    working_days: &[i64],
) -> i32 {
    if end.as_second() <= start.as_second() {
        return 0;
    }
    if !business_hours_only {
        return ((end.as_second() - start.as_second()) / 60) as i32;
    }
    let start_h = work_start_hour.clamp(0, 23);
    let end_h = work_end_hour.clamp(start_h + 1, 24);
    let mut cursor = start.as_second() - (start.as_second() % 60);
    let end_s = end.as_second();
    // Cap scan to 90 days for O(1) bounded execution
    let capped_end = end_s.min(cursor + 90 * 86_400);
    let mut business_mins = 0i32;

    while cursor < capped_end {
        if let Ok(ts) = Timestamp::from_second(cursor)
            && let Ok(z) = ts.in_tz("UTC")
        {
            let wd = i64::from(z.weekday().to_monday_one_offset());
            let hr = i32::from(z.hour());
            if working_days.contains(&wd) && hr >= start_h && hr < end_h {
                business_mins += 1;
            }
        }
        cursor += 60;
    }
    business_mins
}
