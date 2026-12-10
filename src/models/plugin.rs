use laravel::auth::{Access, policy};
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{DirectoryConfig, Organization, OrganizationMember, Project, User};

#[model]
pub struct PluginInstallation {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: Option<u64>,
    pub plugin_id: String,
    pub display_name: String,
    pub category: String,
    #[default]
    pub enabled: bool,
    #[default]
    pub config_json: Value,
    #[serde(skip)]
    pub secrets_ciphertext: Option<String>,
    #[default]
    pub ssrf_allowlist: Json<Vec<String>>,
    pub custom_ca_pem: Option<String>,
    #[default]
    pub allow_insecure_tls: bool,
    #[default]
    pub health_status: String,
    pub health_message: Option<String>,
    pub last_health_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub project: BelongsTo<Option<Project>>,
    #[has_many]
    pub sync_logs: HasMany<PluginSyncLog>,
    #[has_many]
    pub delivery_logs: HasMany<IntegrationDeliveryLog>,
}

#[model]
pub struct PluginSyncLog {
    pub id: u64,
    pub organization_id: u64,
    pub plugin_installation_id: Option<u64>,
    pub directory_config_id: Option<u64>,
    pub plugin_id: String,
    pub trigger_mode: String,
    pub status: String,
    #[default]
    pub users_scanned: i32,
    #[default]
    pub users_created: i32,
    #[default]
    pub users_updated: i32,
    #[default]
    pub users_suspended: i32,
    #[default]
    pub groups_synced: i32,
    #[default]
    pub summary_json: Value,
    pub error_message: Option<String>,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub plugin_installation: BelongsTo<Option<PluginInstallation>>,
    #[belongs_to]
    pub directory_config: BelongsTo<Option<DirectoryConfig>>,
}

#[model]
pub struct IntegrationDeliveryLog {
    pub id: u64,
    pub organization_id: u64,
    pub plugin_installation_id: Option<u64>,
    pub plugin_id: String,
    pub direction: String,
    pub event_name: String,
    pub target_url: Option<String>,
    pub status_code: Option<i32>,
    pub duration_ms: Option<i32>,
    #[default]
    pub payload_excerpt: Value,
    pub error_message: Option<String>,
    pub created_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[belongs_to]
    pub plugin_installation: BelongsTo<Option<PluginInstallation>>,
}

pub struct PluginInstallationPolicy;

#[policy]
impl PluginInstallationPolicy {
    pub async fn view(user: &User, installation: &PluginInstallation) -> laravel::Result<Access> {
        let is_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(installation.organization_id)
                    & OrganizationMember::user_id.eq(user.id),
            )
            .exists()
            .await?;

        if is_member {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn manage(user: &User, installation: &PluginInstallation) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(installation.organization_id)
                & OrganizationMember::user_id.eq(user.id),
        )
        .await?
        else {
            return Ok(Access::deny_as_not_found());
        };

        if member.role.is_admin() {
            Ok(Access::allow())
        } else {
            Ok(Access::deny(
                "Only organization administrators can manage plugin installations.",
            ))
        }
    }
}

#[factory(PluginInstallation)]
pub struct PluginInstallationFactory;

impl PluginInstallationFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<PluginInstallation> {
        create!(PluginInstallation {
            organization: Organization::factory(),
            plugin_id: format!("plugin-{}", fake.unique().alphanumeric(6).to_lowercase()),
            display_name: fake.words(2),
            category: "identity",
            enabled: true,
            config_json: json!({}),
            ssrf_allowlist: Json(vec![]),
        })
    }
}

#[factory(PluginSyncLog)]
pub struct PluginSyncLogFactory;

impl PluginSyncLogFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<PluginSyncLog> {
        create!(PluginSyncLog {
            organization: Organization::factory(),
            plugin_id: "ldap-directory",
            trigger_mode: "manual",
            status: "success",
            started_at: laravel::now(),
        })
    }
}

#[factory(IntegrationDeliveryLog)]
pub struct IntegrationDeliveryLogFactory;

impl IntegrationDeliveryLogFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<IntegrationDeliveryLog> {
        create!(IntegrationDeliveryLog {
            organization: Organization::factory(),
            plugin_id: "outbound-webhooks",
            direction: "outbound",
            event_name: "issue.created",
            created_at: laravel::now(),
        })
    }
}
