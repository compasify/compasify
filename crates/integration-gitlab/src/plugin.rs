use async_trait::async_trait;
use integration_sdk::{
    AutomationActionDescriptor, AutomationActionResult, CreateBranchInput, CreateMergeRequestInput, HealthStatus,
    IntegrationPlugin, PluginCategory, PluginContext, PluginDescriptor, PluginHealthState, ScmBranch, ScmMergeRequest,
    ScmPipelineStatus, ScmProvider, ScmRepository, ScmWebhookEvent, SdkError, SdkResult, SelfHostedHttpClient,
    UiExtensionSlotDescriptor, UiExtensionSlotKind, UiSlotItem, UiSlotPayload, UiSlotTarget,
};
use serde_json::{Value, json};

use crate::client::{GitLabClient, encode_gitlab_id, resolve_base_url};
use crate::webhooks::{find_header, normalize_gitlab_webhook, verify_gitlab_token};

/// Canonical M6 plugin identifier preserved for Compasify compatibility.
pub const GITLAB_PLUGIN_ID: &str = "dev-gitlab";

/// Built-in Compasify plugin for GitLab Self-Managed / Cloud (API v4, OAuth/PAT, Smart Commits,
/// Webhooks, Pipelines, Environments, Deployments, and Bi-Directional Issue Sync).
#[derive(Debug, Clone, Copy, Default)]
pub struct GitLabPlugin {
    client: GitLabClient,
}

impl GitLabPlugin {
    /// Creates a new `GitLabPlugin`.
    pub fn new() -> Self {
        Self {
            client: GitLabClient::new(),
        }
    }

    /// Returns the underlying [`GitLabClient`].
    pub fn client(&self) -> &GitLabClient {
        &self.client
    }
}

#[async_trait]
impl IntegrationPlugin for GitLabPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: GITLAB_PLUGIN_ID.to_owned(),
            name: "GitLab Self-Managed / Cloud".to_owned(),
            category: PluginCategory::ScmCicd,
            version: "2.0.0".to_owned(),
            description: "GitLab repositories, branches, merge requests, pipelines, deployments, smart commits, and bi-directional issue sync.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "base_url": { "type": "string", "default": "https://gitlab.com" },
                    "auth_mode": { "type": "string", "enum": ["pat", "oauth"], "default": "pat" },
                    "default_repo": { "type": "string" }
                }
            }),
            secret_fields: vec![
                "api_token".to_owned(),
                "webhook_secret".to_owned(),
                "oauth_client_secret".to_owned(),
                "oauth_access_token".to_owned(),
                "oauth_refresh_token".to_owned(),
            ],
            ui_slots: vec![
                UiExtensionSlotDescriptor {
                    slot_id: "gitlab-issue-panel".to_owned(),
                    plugin_id: GITLAB_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::IssueDetailPanel,
                    title: "GitLab Development".to_owned(),
                    icon: "git-branch".to_owned(),
                    order: 15,
                    requires_project_config: false,
                },
                UiExtensionSlotDescriptor {
                    slot_id: "gitlab-create-branch".to_owned(),
                    plugin_id: GITLAB_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::IssueActionItem,
                    title: "Create GitLab Branch".to_owned(),
                    icon: "git-branch".to_owned(),
                    order: 15,
                    requires_project_config: false,
                },
                UiExtensionSlotDescriptor {
                    slot_id: "gitlab-project-tab".to_owned(),
                    plugin_id: GITLAB_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::ProjectSidebarTab,
                    title: "GitLab Pipelines".to_owned(),
                    icon: "git-merge".to_owned(),
                    order: 20,
                    requires_project_config: false,
                },
            ],
            automation_actions: vec![AutomationActionDescriptor {
                action_id: "trigger_gitlab_pipeline".to_owned(),
                plugin_id: GITLAB_PLUGIN_ID.to_owned(),
                label: "GitLab: Trigger Pipeline".to_owned(),
                description: "Triggers a GitLab CI/CD pipeline via API v4 or pipeline trigger webhook with SSRF/TLS policy enforcement.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "project": { "type": "string" },
                        "ref": { "type": "string", "default": "main" },
                        "url": { "type": "string" }
                    }
                }),
            }],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        let has_base_url = ctx
            .config
            .get("base_url")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if !has_base_url {
            return Ok(HealthStatus::new(
                PluginHealthState::Unknown,
                Some("No GitLab base_url configured yet".to_owned()),
                Some(0),
            ));
        }

        let report = self.client.test_connection(ctx).await?;
        let state = if report.reachable && report.authenticated {
            PluginHealthState::Healthy
        } else if report.reachable {
            PluginHealthState::Degraded
        } else {
            PluginHealthState::Unhealthy
        };

        Ok(HealthStatus::new(state, Some(report.message), Some(report.latency_ms)))
    }

    async fn render_ui_slot(
        &self,
        ctx: &PluginContext,
        slot_id: &str,
        target: UiSlotTarget,
    ) -> SdkResult<Option<UiSlotPayload>> {
        let base_url = ctx
            .config
            .get("base_url")
            .and_then(Value::as_str)
            .map(|s| s.trim().trim_end_matches('/').to_owned())
            .filter(|s| !s.is_empty());
        let default_repo = ctx
            .config
            .get("default_repo")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        match (slot_id, target) {
            ("gitlab-issue-panel", UiSlotTarget::Issue { issue_key, .. }) => {
                let mut items = Vec::new();
                if let (Some(base), Some(repo)) = (&base_url, &default_repo) {
                    items.push(UiSlotItem {
                        id: format!("gitlab-repo-{issue_key}"),
                        label: format!("Repo: {repo}"),
                        sublabel: Some(format!("Branch suggestion: feature/{issue_key}")),
                        url: Some(format!("{base}/{repo}")),
                        badge: Some("connected".to_owned()),
                        badge_variant: Some("outline".to_owned()),
                    });
                }
                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: GITLAB_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::IssueDetailPanel,
                    title: "GitLab Development".to_owned(),
                    icon: "git-branch".to_owned(),
                    badge: Some(items.len().to_string()),
                    items,
                    action_url: base_url
                        .as_deref()
                        .zip(default_repo.as_deref())
                        .map(|(b, r)| format!("{b}/{r}/-/merge_requests")),
                    empty_message: Some("No GitLab branches, commits, or merge requests linked yet.".to_owned()),
                    metadata: json!({
                        "issue_key": issue_key,
                        "base_url": base_url,
                        "default_repo": default_repo,
                    }),
                }))
            }
            ("gitlab-create-branch", UiSlotTarget::Issue { issue_key, .. }) => {
                let branch_hint = format!("feature/{issue_key}");
                let action_url = base_url
                    .as_deref()
                    .zip(default_repo.as_deref())
                    .map(|(b, r)| format!("{b}/{r}/-/branches/new"))
                    .or_else(|| Some(format!("/admin/integrations?issue={issue_key}")));
                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: GITLAB_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::IssueActionItem,
                    title: "Create GitLab Branch".to_owned(),
                    icon: "git-branch".to_owned(),
                    badge: Some(branch_hint.clone()),
                    items: Vec::new(),
                    action_url,
                    empty_message: None,
                    metadata: json!({ "branch_hint": branch_hint }),
                }))
            }
            ("gitlab-project-tab", UiSlotTarget::Project { project_id, .. }) => {
                let items = base_url
                    .as_ref()
                    .map(|url| {
                        vec![UiSlotItem {
                            id: "gitlab-instance".to_owned(),
                            label: url.clone(),
                            sublabel: Some("Configured GitLab endpoint".to_owned()),
                            url: Some(url.clone()),
                            badge: Some("active".to_owned()),
                            badge_variant: Some("secondary".to_owned()),
                        }]
                    })
                    .unwrap_or_default();

                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: GITLAB_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::ProjectSidebarTab,
                    title: "GitLab Pipelines".to_owned(),
                    icon: "git-merge".to_owned(),
                    badge: Some(items.len().to_string()),
                    items,
                    action_url: Some(format!("/projects/{project_id}/apps/{GITLAB_PLUGIN_ID}")),
                    empty_message: Some("No GitLab server URL configured yet.".to_owned()),
                    metadata: json!({ "base_url": base_url, "default_repo": default_repo }),
                }))
            }
            _ => Ok(None),
        }
    }

    async fn execute_automation_action(
        &self,
        ctx: &PluginContext,
        action_id: &str,
        payload: Value,
    ) -> SdkResult<AutomationActionResult> {
        if action_id != "trigger_gitlab_pipeline" {
            return Err(SdkError::UnsupportedAction {
                plugin_id: GITLAB_PLUGIN_ID.to_owned(),
                action_id: action_id.to_owned(),
            });
        }

        let explicit_url = payload
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let oauth = ctx
            .secrets
            .get("oauth_access_token")
            .filter(|token| !token.is_empty())
            .filter(|_| ctx.config.get("auth_mode").and_then(Value::as_str) == Some("oauth"));
        let token = ctx.secrets.get("api_token").filter(|token| !token.is_empty());
        if oauth.is_some() || token.is_some() {
            let approved = ctx.config.get("base_url").and_then(Value::as_str);
            ctx.ssrf_policy
                .require_approved_http_endpoint(explicit_url.or(approved).unwrap_or_default(), approved)?;
        }

        let git_ref = payload
            .get("ref")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("main");

        let project = payload
            .get("project")
            .and_then(Value::as_str)
            .or_else(|| ctx.config.get("default_repo").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let target_url = if let Some(url) = explicit_url {
            url.to_owned()
        } else if let Some(proj) = project {
            let base = resolve_base_url(None, ctx)?;
            let project_id = encode_gitlab_id(proj);
            if (oauth.is_some() || token.is_some())
                && (matches!(project_id.as_str(), "" | "." | "..") || base.contains('?'))
            {
                return Err(SdkError::InvalidConfig(
                    "GitLab pipeline destination is not approved".to_owned(),
                ));
            }
            format!("{base}/api/v4/projects/{project_id}/pipeline")
        } else if let Some(base) = ctx
            .config
            .get("base_url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            base.to_owned()
        } else {
            return Ok(AutomationActionResult {
                status: "success".to_owned(),
                detail: "GitLab pipeline action recorded (no remote URL configured)".to_owned(),
                output: json!({ "payload": payload }),
            });
        };

        let target = ctx.ssrf_policy.validate_http_url_with_dns(&target_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;

        let mut body = payload.clone();
        if !body.is_object() {
            body = json!({});
        }
        if body.get("ref").is_none() {
            body["ref"] = Value::String(git_ref.to_owned());
        }

        let mut req = client.post(&target.url).json(&body);
        if let Some(oauth) = oauth {
            req = req.bearer_auth(oauth);
        } else if let Some(token) = token {
            req = req.header("PRIVATE-TOKEN", token);
        }

        let resp = req
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("GitLab pipeline trigger failed: {err}")))?;
        let status = resp.status().as_u16();

        Ok(AutomationActionResult {
            status: if resp.status().is_success() {
                "success"
            } else {
                "failed"
            }
            .to_owned(),
            detail: format!("GitLab trigger returned HTTP {status}"),
            output: json!({ "status_code": status, "url": target_url, "ref": git_ref }),
        })
    }
}

#[async_trait]
impl ScmProvider for GitLabPlugin {
    async fn list_repositories(&self, ctx: &PluginContext) -> SdkResult<Vec<ScmRepository>> {
        let projects = self.client.list_projects(ctx, None, None, 100).await?;
        Ok(projects
            .into_iter()
            .map(|p| ScmRepository {
                id: p.id.to_string(),
                full_name: p.path_with_namespace,
                default_branch: p.default_branch,
                web_url: p.web_url,
            })
            .collect())
    }

    async fn create_branch(&self, ctx: &PluginContext, input: CreateBranchInput) -> SdkResult<ScmBranch> {
        self.client.create_branch(ctx, input).await
    }

    async fn create_merge_request(
        &self,
        ctx: &PluginContext,
        input: CreateMergeRequestInput,
    ) -> SdkResult<ScmMergeRequest> {
        self.client.create_merge_request(ctx, input).await
    }

    async fn verify_and_normalize_webhook(
        &self,
        ctx: &PluginContext,
        headers: &[(String, String)],
        body: &[u8],
    ) -> SdkResult<ScmWebhookEvent> {
        let secret = ctx
            .secrets
            .get("webhook_secret")
            .ok_or_else(|| SdkError::AuthFailed("missing webhook_secret for GitLab webhook verification".to_owned()))?;
        let header_token = find_header(headers, "x-gitlab-token");
        if !verify_gitlab_token(secret, header_token) {
            return Err(SdkError::AuthFailed(
                "invalid X-Gitlab-Token webhook signature".to_owned(),
            ));
        }

        let normalized = normalize_gitlab_webhook(headers, body)?;
        Ok(normalized.to_scm_webhook_event())
    }

    async fn fetch_pipeline_status(
        &self,
        ctx: &PluginContext,
        repo: &str,
        git_ref: &str,
    ) -> SdkResult<Option<ScmPipelineStatus>> {
        let ref_filter = (!git_ref.trim().is_empty()).then_some(git_ref.trim());
        let pipelines = self.client.list_pipelines(ctx, repo, ref_filter, 1).await?;
        Ok(pipelines.into_iter().next().map(|p| ScmPipelineStatus {
            pipeline_id: p.id.to_string(),
            ref_name: p.git_ref,
            status: p.status,
            web_url: p.web_url,
            updated_at_iso: p.updated_at.or(p.created_at),
        }))
    }
}
