use laravel::auth::{Access, policy};
use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{Issue, Organization, OrganizationMember};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DevProvider {
    #[default]
    Github,
    Gitlab,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DevLinkKind {
    #[default]
    Branch,
    Commit,
    PullRequest,
    CiRun,
}

#[model]
pub struct DevIntegration {
    pub id: u64,
    pub organization_id: u64,
    #[default]
    pub provider: DevProvider,
    pub name: String,
    #[serde(skip)]
    pub webhook_secret: Encrypted<String>,
    #[serde(skip)]
    pub api_token: Option<Encrypted<String>>,
    pub repo_filter: Option<String>,
    #[default]
    pub smart_transitions_enabled: bool,
    #[default]
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub organization: BelongsTo<Organization>,
    #[has_many]
    pub dev_links: HasMany<IssueDevLink>,
}

#[model]
pub struct IssueDevLink {
    pub id: u64,
    pub issue_id: u64,
    pub dev_integration_id: u64,
    #[default]
    pub kind: DevLinkKind,
    pub external_id: String,
    pub title: String,
    pub url: String,
    pub repo_name: String,
    pub branch_name: Option<String>,
    pub status: String,
    pub author_name: Option<String>,
    #[default]
    pub metadata: Value,
    pub occurred_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to]
    pub dev_integration: BelongsTo<DevIntegration>,
}

pub struct DevIntegrationPolicy;

#[policy]
impl DevIntegrationPolicy {
    pub async fn manage(user: &User, integration: &DevIntegration) -> laravel::Result<Access> {
        let Some(member) = OrganizationMember::first_where(
            OrganizationMember::organization_id.eq(integration.organization_id)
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
                "Only organization administrators can manage development integrations.",
            ))
        }
    }
}

use crate::models::User;
