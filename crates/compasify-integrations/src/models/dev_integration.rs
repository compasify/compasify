use std::collections::HashMap;

use laravel::auth::{Access, policy};
use laravel::crypt::Encrypted;
use laravel::db::{self, col};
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

impl DevIntegration {
    pub fn name_for_repository(instance_name: &str, repository: &str) -> String {
        format!("{instance_name} / {repository}")
    }

    /// Whether mapping a repository to a project created this connection, rather than an administrator.
    pub fn made_for_repository(&self) -> bool {
        self.repo_filter
            .as_deref()
            .is_some_and(|repository| self.name.ends_with(&Self::name_for_repository("", repository)))
    }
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
    /// Set when a person removes the link; webhooks keep the row up to date but never bring it back.
    pub dismissed_at: Option<Timestamp>,
    pub occurred_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub issue: BelongsTo<Issue>,
    #[belongs_to]
    pub dev_integration: BelongsTo<DevIntegration>,
}

/// A pull or merge request as shown next to an issue.
#[derive(Clone, Debug, Serialize)]
pub struct MergeRequestSummary {
    pub title: String,
    pub url: String,
    pub status: String,
}

impl IssueDevLink {
    /// The merge requests of each issue, newest first. The caller has checked that the issues may be seen.
    pub async fn merge_requests(issue_ids: &[u64]) -> laravel::Result<HashMap<u64, Vec<MergeRequestSummary>>> {
        let mut by_issue: HashMap<u64, Vec<MergeRequestSummary>> = HashMap::new();
        if issue_ids.is_empty() {
            return Ok(by_issue);
        }
        for link in Self::query()
            .filter(
                Self::issue_id.is_in(issue_ids)
                    & Self::kind.eq(DevLinkKind::PullRequest)
                    & Self::dismissed_at.is_null(),
            )
            .order_by(Self::occurred_at.desc())
            .get()
            .await?
        {
            by_issue.entry(link.issue_id).or_default().push(MergeRequestSummary {
                title: link.title,
                url: link.url,
                status: link.status,
            });
        }
        Ok(by_issue)
    }

    /// Links that may be shown. Branches, merge requests and commits name the issue themselves; a CI run needs a commit
    /// that belongs to this issue alone.
    pub fn verified_source_association() -> db::Condition {
        let matching_commit = |sha_column| {
            db::exists(
                db::table("dev_commit_associations").filter(
                    col("dev_commit_associations.repo_name").eq(col("issue_dev_links.repo_name"))
                        & col("dev_commit_associations.commit_sha").eq(sha_column)
                        & col("dev_commit_associations.first_issue_id").eq(col("issue_dev_links.issue_id"))
                        & col("dev_commit_associations.is_ambiguous").eq(false)
                        & db::exists(
                            db::table("dev_integrations").filter(
                                col("dev_integrations.id").eq(col("issue_dev_links.dev_integration_id"))
                                    & col("dev_integrations.organization_id")
                                        .eq(col("dev_commit_associations.organization_id")),
                            ),
                        ),
                ),
            )
        };
        let verified_run = db::exists(db::table("dev_ci_run_associations").filter(
            col("dev_ci_run_associations.dev_integration_id").eq(col("issue_dev_links.dev_integration_id"))
                & col("dev_ci_run_associations.external_id").eq(col("issue_dev_links.external_id"))
                & col("dev_ci_run_associations.repo_name").eq(col("issue_dev_links.repo_name"))
                & col("dev_ci_run_associations.first_issue_id").eq(col("issue_dev_links.issue_id"))
                & col("dev_ci_run_associations.is_quarantined").eq(false)
                & col("dev_ci_run_associations.is_verified").eq(true)
                & matching_commit(col("dev_ci_run_associations.commit_sha")),
        ));
        Self::dismissed_at.is_null()
            & (Self::kind.is_in([DevLinkKind::Branch, DevLinkKind::PullRequest, DevLinkKind::Commit])
                | (Self::kind.eq(DevLinkKind::CiRun) & verified_run))
    }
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
