use std::fmt;

use serde::{Deserialize, Serialize};
use url::Url;

/// Authentication mode for a GitLab instance or client call.
///
/// `Pat` covers Personal Access Tokens, Group Access Tokens, and Project Access Tokens
/// (all sent via the `PRIVATE-TOKEN` header in GitLab API v4).
/// `OAuth` sends an `Authorization: Bearer <access_token>` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitLabAuthMode {
    #[default]
    Pat,
    OAuth,
}

/// OAuth 2.0 token response from GitLab `POST /oauth/token`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabOAuthTokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default = "default_token_type")]
    pub token_type: String,
    #[serde(default)]
    pub expires_in: Option<i64>,
    #[serde(default)]
    pub created_at: Option<i64>,
}

fn default_token_type() -> String {
    "Bearer".to_owned()
}

impl fmt::Debug for GitLabOAuthTokenResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GitLabOAuthTokenResponse")
            .field("access_token", &"[REDACTED]")
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "[REDACTED]"))
            .field("token_type", &self.token_type)
            .field("expires_in", &self.expires_in)
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// Connectivity and authentication diagnostic report for a GitLab instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabConnectionReport {
    pub reachable: bool,
    pub authenticated: bool,
    pub username: Option<String>,
    pub version: Option<String>,
    pub latency_ms: u64,
    pub message: String,
}

/// GitLab group DTO returned by `GET /api/v4/groups`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabGroup {
    pub id: u64,
    pub name: String,
    pub full_path: String,
    pub web_url: String,
}

/// GitLab project (repository) DTO returned by `GET /api/v4/projects`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabProjectDto {
    pub id: u64,
    pub name: String,
    pub path_with_namespace: String,
    pub default_branch: String,
    pub web_url: String,
}

/// GitLab project webhook DTO returned by `POST/GET /api/v4/projects/:id/hooks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabWebhookInfo {
    pub id: u64,
    pub url: String,
    pub push_events: bool,
    pub merge_requests_events: bool,
    pub pipeline_events: bool,
    pub deployment_events: bool,
    pub issues_events: bool,
    pub note_events: bool,
}

/// Input parameters for registering a project webhook on GitLab.
#[derive(Clone, PartialEq, Eq)]
pub struct RegisterWebhookInput {
    pub url: String,
    pub secret_token: Option<String>,
    pub push_events: bool,
    pub merge_requests_events: bool,
    pub pipeline_events: bool,
    pub deployment_events: bool,
    pub issues_events: bool,
    pub note_events: bool,
    pub enable_ssl_verification: bool,
}

impl fmt::Debug for RegisterWebhookInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegisterWebhookInput")
            .field("url", &self.url)
            .field("secret_token", &self.secret_token.as_ref().map(|_| "[REDACTED]"))
            .field("push_events", &self.push_events)
            .field("merge_requests_events", &self.merge_requests_events)
            .field("pipeline_events", &self.pipeline_events)
            .field("deployment_events", &self.deployment_events)
            .field("issues_events", &self.issues_events)
            .field("note_events", &self.note_events)
            .field("enable_ssl_verification", &self.enable_ssl_verification)
            .finish()
    }
}

impl RegisterWebhookInput {
    /// Creates a webhook registration input with all Compasify-supported GitLab events enabled.
    pub fn new(url: impl Into<String>, secret_token: Option<String>) -> Self {
        Self {
            url: url.into(),
            secret_token,
            push_events: true,
            merge_requests_events: true,
            pipeline_events: true,
            deployment_events: true,
            issues_events: true,
            note_events: true,
            enable_ssl_verification: true,
        }
    }
}

/// Commit details returned by `GET /api/v4/projects/:id/repository/commits/:sha`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabCommitDetail {
    pub sha: String,
    pub message: String,
    pub author_name: Option<String>,
    pub web_url: String,
}

/// A merge request, commit or branch named by a pasted GitLab address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitLabResource {
    MergeRequest(u64),
    Commit(String),
    Branch(String),
}

/// Reads which merge request, commit or branch of the repository at `repo_web_url` a pasted address points to.
pub fn parse_gitlab_resource_url(repo_web_url: &str, address: &str) -> Option<GitLabResource> {
    let repo = Url::parse(repo_web_url.trim()).ok()?;
    let address = Url::parse(address.trim()).ok()?;
    if repo.host_str() != address.host_str() || repo.port_or_known_default() != address.port_or_known_default() {
        return None;
    }
    let repo_path = format!("{}/", repo.path().trim_end_matches('/'));
    let path = address.path();
    let rest = path
        .get(..repo_path.len())
        .filter(|start| start.eq_ignore_ascii_case(&repo_path))
        .map(|_| &path[repo_path.len()..])?;
    let (kind, target) = rest.strip_prefix("-/").unwrap_or(rest).split_once('/')?;
    let first = target.split('/').next().unwrap_or("");
    match kind {
        "merge_requests" => first.parse().ok().map(GitLabResource::MergeRequest),
        "commit" if first.len() >= 7 && first.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
            Some(GitLabResource::Commit(first.to_owned()))
        }
        "tree" | "commits" => {
            let branch = percent_encoding::percent_decode_str(target.trim_end_matches('/'))
                .decode_utf8()
                .ok()?;
            (!branch.is_empty()).then(|| GitLabResource::Branch(branch.into_owned()))
        }
        _ => None,
    }
}

/// A person asked to review a merge request. `state` is `None` when GitLab does not say whether they answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabReviewer {
    pub username: String,
    pub email: Option<String>,
    pub state: Option<String>,
}

impl GitLabReviewer {
    pub fn from_json(value: &serde_json::Value) -> Option<Self> {
        let text = |name: &str| {
            value
                .get(name)
                .and_then(serde_json::Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        Some(Self {
            username: text("username")?,
            // GitLab writes `[REDACTED]` when the person keeps their address private.
            email: text("email").filter(|email| email.contains('@')),
            // Lists of merge requests put the state of the account here instead of the state of the review.
            state: text("state").filter(|state| {
                matches!(
                    state.as_str(),
                    "unreviewed" | "review_started" | "reviewed" | "requested_changes" | "approved" | "unapproved"
                )
            }),
        })
    }

    pub fn is(&self, username: &str) -> bool {
        self.username.eq_ignore_ascii_case(username)
    }
}

/// Text around a merge request that can mention issues without being part of the merge request itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitLabMergeRequestMentions {
    pub commits: Vec<GitLabCommitDetail>,
    pub comments: Vec<String>,
}

/// Detailed GitLab merge request DTO including Draft, Merge Status, Conflicts, and Approvals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabMergeRequestDetail {
    pub id: u64,
    pub iid: u64,
    pub title: String,
    pub state: String,
    pub draft: bool,
    pub merge_status: String,
    pub has_conflicts: bool,
    pub approvals_required: u64,
    pub approvals_count: u64,
    pub source_branch: String,
    pub target_branch: String,
    pub author_username: String,
    pub reviewers: Vec<GitLabReviewer>,
    pub description: String,
    pub web_url: String,
    pub updated_at: String,
}

/// Detailed GitLab CI/CD pipeline DTO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabPipelineDetail {
    pub id: u64,
    pub iid: u64,
    pub git_ref: String,
    pub sha: String,
    pub status: String,
    pub source: Option<String>,
    pub web_url: String,
    pub duration_secs: Option<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// Individual job within a GitLab CI/CD pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabPipelineJob {
    pub id: u64,
    pub name: String,
    pub stage: String,
    pub status: String,
    pub web_url: String,
    pub duration_secs: Option<i64>,
}

/// GitLab deployment environment DTO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabEnvironment {
    pub id: u64,
    pub name: String,
    pub external_url: Option<String>,
    pub state: String,
}

/// GitLab deployment record DTO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabDeployment {
    pub id: u64,
    pub iid: u64,
    pub environment_name: String,
    pub git_ref: String,
    pub sha: String,
    pub status: String,
    pub deployable_url: Option<String>,
    pub creator_username: Option<String>,
    pub created_at: Option<String>,
}

/// GitLab project issue DTO (for bi-directional issue sync).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabIssueDto {
    pub id: u64,
    pub iid: u64,
    pub title: String,
    pub description: Option<String>,
    pub state: String,
    pub labels: Vec<String>,
    pub web_url: String,
}

/// Input parameters for creating a GitLab project issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateGitLabIssueInput {
    pub title: String,
    pub description: Option<String>,
    pub labels: Vec<String>,
}

/// Input parameters for updating an existing GitLab project issue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateGitLabIssueInput {
    pub title: Option<String>,
    pub description: Option<String>,
    pub state_event: Option<String>,
    pub labels: Option<Vec<String>>,
}

/// GitLab issue note (comment) DTO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitLabIssueNote {
    pub id: u64,
    pub body: String,
    pub author_username: Option<String>,
    pub created_at: Option<String>,
}
