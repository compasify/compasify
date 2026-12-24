use std::time::Instant;

use integration_sdk::{
    CreateBranchInput, CreateMergeRequestInput, PluginContext, ScmBranch, ScmMergeRequest, SdkError, SdkResult,
    SelfHostedHttpClient,
};
use reqwest::RequestBuilder;
use serde_json::{Value, json};
use url::Url;

use crate::types::{
    CreateGitLabIssueInput, GitLabAuthMode, GitLabCommitDetail, GitLabConnectionReport, GitLabDeployment,
    GitLabEnvironment, GitLabGroup, GitLabIssueDto, GitLabIssueNote, GitLabMergeRequestDetail,
    GitLabMergeRequestMentions, GitLabOAuthTokenResponse, GitLabPipelineDetail, GitLabPipelineJob, GitLabProjectDto,
    GitLabReviewer, GitLabWebhookInfo, RegisterWebhookInput, UpdateGitLabIssueInput,
};

/// Pure-Rust GitLab REST API v4 client with SSRF protection, custom CA TLS, PAT/Group/Project
/// token auth, and OAuth 2.0 3LO authorize/exchange/refresh support.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitLabClient;

impl GitLabClient {
    /// Creates a new `GitLabClient`.
    pub fn new() -> Self {
        Self
    }

    /// Builds a GitLab OAuth 2.0 authorization URL (`{base_url}/oauth/authorize?...`).
    pub fn build_oauth_authorize_url(
        base_url: &str,
        client_id: &str,
        redirect_uri: &str,
        state: &str,
        scopes: &str,
    ) -> SdkResult<String> {
        let base = base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(SdkError::InvalidConfig("GitLab base_url cannot be empty".to_owned()));
        }
        if client_id.trim().is_empty() {
            return Err(SdkError::InvalidConfig(
                "GitLab OAuth client_id cannot be empty".to_owned(),
            ));
        }
        if redirect_uri.trim().is_empty() {
            return Err(SdkError::InvalidConfig(
                "GitLab OAuth redirect_uri cannot be empty".to_owned(),
            ));
        }
        if state.trim().is_empty() {
            return Err(SdkError::InvalidConfig("GitLab OAuth state cannot be empty".to_owned()));
        }

        let mut url = Url::parse(&format!("{base}/oauth/authorize"))
            .map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab base_url '{base}': {err}")))?;

        let effective_scopes = if scopes.trim().is_empty() {
            "api read_user"
        } else {
            scopes.trim()
        };

        url.query_pairs_mut()
            .append_pair("client_id", client_id.trim())
            .append_pair("redirect_uri", redirect_uri.trim())
            .append_pair("response_type", "code")
            .append_pair("state", state.trim())
            .append_pair("scope", effective_scopes);

        Ok(url.to_string())
    }

    /// Alias for [`Self::build_oauth_authorize_url`].
    pub fn build_authorize_url(
        base_url: &str,
        client_id: &str,
        redirect_uri: &str,
        state: &str,
        scopes: &str,
    ) -> SdkResult<String> {
        Self::build_oauth_authorize_url(base_url, client_id, redirect_uri, state, scopes)
    }

    /// Exchanges an OAuth 2.0 authorization code for access & refresh tokens via `POST /oauth/token`.
    pub async fn exchange_oauth_code(
        &self,
        ctx: &PluginContext,
        base_url: &str,
        client_id: &str,
        client_secret: &str,
        code: &str,
        redirect_uri: &str,
    ) -> SdkResult<GitLabOAuthTokenResponse> {
        let base = resolve_base_url(Some(base_url), ctx)?;
        let token_url = format!("{base}/oauth/token");
        let target = ctx.ssrf_policy.validate_http_url_with_dns(&token_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;

        let resp = client
            .post(&target.url)
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", client_id.trim()),
                ("client_secret", client_secret),
                ("code", code.trim()),
                ("redirect_uri", redirect_uri.trim()),
            ])
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("GitLab OAuth token exchange failed: {err}")))?;

        parse_oauth_response(resp).await
    }

    /// Refreshes an expired GitLab OAuth 2.0 access token via `POST /oauth/token`.
    pub async fn refresh_oauth_token(
        &self,
        ctx: &PluginContext,
        base_url: &str,
        client_id: &str,
        client_secret: &str,
        refresh_token: &str,
    ) -> SdkResult<GitLabOAuthTokenResponse> {
        let base = resolve_base_url(Some(base_url), ctx)?;
        let token_url = format!("{base}/oauth/token");
        let target = ctx.ssrf_policy.validate_http_url_with_dns(&token_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;

        let resp = client
            .post(&target.url)
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", client_id.trim()),
                ("client_secret", client_secret),
                ("refresh_token", refresh_token.trim()),
            ])
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("GitLab OAuth token refresh failed: {err}")))?;

        parse_oauth_response(resp).await
    }

    /// Verifies reachability and authentication against `GET /api/v4/user` (and `GET /api/v4/version`).
    pub async fn test_connection(&self, ctx: &PluginContext) -> SdkResult<GitLabConnectionReport> {
        let base = resolve_base_url(None, ctx)?;
        let user_url = format!("{base}/api/v4/user");
        let target = ctx.ssrf_policy.validate_http_url_with_dns(&user_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;

        let started = Instant::now();
        let req = apply_auth(client.get(&target.url), ctx)?;
        let resp = req
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("GitLab connection test failed: {err}")))?;
        let latency_ms = started.elapsed().as_millis() as u64;
        let status = resp.status();

        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Ok(GitLabConnectionReport {
                reachable: true,
                authenticated: false,
                username: None,
                version: None,
                latency_ms,
                message: format!(
                    "GitLab server reachable at {}, but authentication failed (HTTP {})",
                    target.host,
                    status.as_u16()
                ),
            });
        }

        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Ok(GitLabConnectionReport {
                reachable: true,
                authenticated: false,
                username: None,
                version: None,
                latency_ms,
                message: format!(
                    "GitLab returned HTTP {} from {}: {}",
                    status.as_u16(),
                    target.host,
                    truncate_msg(&err_body, 200)
                ),
            });
        }

        let user_json: Value = resp
            .json()
            .await
            .map_err(|err| SdkError::Transport(format!("invalid GitLab /user JSON response: {err}")))?;
        let username = user_json.get("username").and_then(Value::as_str).map(str::to_owned);

        let version = self.fetch_version_best_effort(ctx, &base).await;

        Ok(GitLabConnectionReport {
            reachable: true,
            authenticated: true,
            username: username.clone(),
            version: version.clone(),
            latency_ms,
            message: format!(
                "Connected to GitLab {}{}",
                version.as_deref().unwrap_or("API v4"),
                username.as_deref().map(|u| format!(" as @{u}")).unwrap_or_default()
            ),
        })
    }

    async fn fetch_version_best_effort(&self, ctx: &PluginContext, base: &str) -> Option<String> {
        let ver_url = format!("{base}/api/v4/version");
        let target = ctx.ssrf_policy.validate_http_url_with_dns(&ver_url).await.ok()?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target)).ok()?;
        let req = apply_auth(client.get(&target.url), ctx).ok()?;
        let resp = req.send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let val: Value = resp.json().await.ok()?;
        val.get("version").and_then(Value::as_str).map(str::to_owned)
    }

    /// Lists accessible GitLab groups (`GET /api/v4/groups`).
    pub async fn list_groups(
        &self,
        ctx: &PluginContext,
        search: Option<&str>,
        per_page: usize,
    ) -> SdkResult<Vec<GitLabGroup>> {
        let base = resolve_base_url(None, ctx)?;
        let mut url = Url::parse(&format!("{base}/api/v4/groups"))
            .map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab URL: {err}")))?;
        url.query_pairs_mut()
            .append_pair("per_page", &per_page.clamp(1, 100).to_string());
        if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
            url.query_pairs_mut().append_pair("search", q);
        }

        let arr = get_json_array(ctx, url.as_str()).await?;
        Ok(arr
            .into_iter()
            .map(|g| GitLabGroup {
                id: g.get("id").and_then(Value::as_u64).unwrap_or(0),
                name: g.get("name").and_then(Value::as_str).unwrap_or("").to_owned(),
                full_path: g
                    .get("full_path")
                    .and_then(Value::as_str)
                    .or_else(|| g.get("path").and_then(Value::as_str))
                    .unwrap_or("")
                    .to_owned(),
                web_url: g.get("web_url").and_then(Value::as_str).unwrap_or("").to_owned(),
            })
            .collect())
    }

    /// Lists GitLab projects globally (`membership=true`) or scoped under a group (`GET /api/v4/groups/:id/projects`).
    pub async fn list_projects(
        &self,
        ctx: &PluginContext,
        group_id: Option<&str>,
        search: Option<&str>,
        per_page: usize,
    ) -> SdkResult<Vec<GitLabProjectDto>> {
        let base = resolve_base_url(None, ctx)?;
        let endpoint = match group_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(gid) => format!("{base}/api/v4/groups/{}/projects", encode_gitlab_id(gid)),
            None => format!("{base}/api/v4/projects"),
        };

        let mut url =
            Url::parse(&endpoint).map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab URL: {err}")))?;
        {
            let mut qp = url.query_pairs_mut();
            qp.append_pair("per_page", &per_page.clamp(1, 100).to_string());
            if group_id.is_some_and(|s| !s.trim().is_empty()) {
                qp.append_pair("include_subgroups", "true");
            } else {
                qp.append_pair("membership", "true");
                qp.append_pair("simple", "true");
            }
            if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
                qp.append_pair("search", q);
            }
        }

        let arr = get_json_array(ctx, url.as_str()).await?;
        Ok(arr
            .into_iter()
            .map(|p| GitLabProjectDto {
                id: p.get("id").and_then(Value::as_u64).unwrap_or(0),
                name: p.get("name").and_then(Value::as_str).unwrap_or("").to_owned(),
                path_with_namespace: p
                    .get("path_with_namespace")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                default_branch: p
                    .get("default_branch")
                    .and_then(Value::as_str)
                    .unwrap_or("main")
                    .to_owned(),
                web_url: p.get("web_url").and_then(Value::as_str).unwrap_or("").to_owned(),
            })
            .collect())
    }

    /// Registers a project webhook via `POST /api/v4/projects/:id/hooks`.
    pub async fn register_webhook(
        &self,
        ctx: &PluginContext,
        project: &str,
        input: RegisterWebhookInput,
    ) -> SdkResult<GitLabWebhookInfo> {
        let base = resolve_base_url(None, ctx)?;
        let hook_url = format!("{base}/api/v4/projects/{}/hooks", encode_gitlab_id(project));
        let mut body = json!({
            "url": input.url,
            "push_events": input.push_events,
            "merge_requests_events": input.merge_requests_events,
            "pipeline_events": input.pipeline_events,
            "deployment_events": input.deployment_events,
            "issues_events": input.issues_events,
            "note_events": input.note_events,
            "enable_ssl_verification": input.enable_ssl_verification,
        });
        if let Some(token) = input.secret_token.as_deref().filter(|s| !s.is_empty()) {
            body["token"] = Value::String(token.to_owned());
        }

        let val = post_json_value(ctx, &hook_url, &body).await?;
        Ok(parse_webhook_info(&val))
    }

    /// Removes a project webhook via `DELETE /api/v4/projects/:id/hooks/:hook_id`.
    ///
    /// Treats HTTP 404 as an idempotent success.
    pub async fn remove_webhook(&self, ctx: &PluginContext, project: &str, hook_id: u64) -> SdkResult<()> {
        let base = resolve_base_url(None, ctx)?;
        let hook_url = format!("{base}/api/v4/projects/{}/hooks/{hook_id}", encode_gitlab_id(project));
        let target = ctx.ssrf_policy.validate_http_url_with_dns(&hook_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;

        let resp = apply_auth(client.delete(&target.url), ctx)?
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("GitLab DELETE webhook failed: {err}")))?;

        let status = resp.status();
        if status.is_success() || status.as_u16() == 404 {
            return Ok(());
        }
        Err(map_http_error(status.as_u16(), &resp.text().await.unwrap_or_default()))
    }

    /// Creates a branch via `POST /api/v4/projects/:id/repository/branches`.
    pub async fn create_branch(&self, ctx: &PluginContext, input: CreateBranchInput) -> SdkResult<ScmBranch> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/repository/branches",
            encode_gitlab_id(&input.repo)
        );
        let body = json!({
            "branch": input.branch_name,
            "ref": input.source_ref,
        });

        let val = post_json_value(ctx, &url, &body).await?;
        Ok(ScmBranch {
            name: val
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&input.branch_name)
                .to_owned(),
            commit_sha: val
                .pointer("/commit/id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            web_url: val.get("web_url").and_then(Value::as_str).unwrap_or("").to_owned(),
        })
    }

    /// Creates a merge request via `POST /api/v4/projects/:id/merge_requests`.
    pub async fn create_merge_request(
        &self,
        ctx: &PluginContext,
        input: CreateMergeRequestInput,
    ) -> SdkResult<ScmMergeRequest> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/merge_requests",
            encode_gitlab_id(&input.repo)
        );
        let mut body = json!({
            "title": input.title,
            "source_branch": input.source_branch,
            "target_branch": input.target_branch,
        });
        if let Some(desc) = input.description {
            body["description"] = Value::String(desc);
        }

        let val = post_json_value(ctx, &url, &body).await?;
        Ok(ScmMergeRequest {
            id: val
                .get("id")
                .and_then(Value::as_u64)
                .map(|n| n.to_string())
                .unwrap_or_default(),
            number: val.get("iid").and_then(Value::as_u64).unwrap_or(0),
            title: val.get("title").and_then(Value::as_str).unwrap_or("").to_owned(),
            state: val.get("state").and_then(Value::as_str).unwrap_or("opened").to_owned(),
            web_url: val.get("web_url").and_then(Value::as_str).unwrap_or("").to_owned(),
        })
    }

    /// Lists merge requests for a project (`GET /api/v4/projects/:id/merge_requests`), including
    /// Draft, Conflicts, Merge Status, Merged state, and Approvals metadata.
    pub async fn list_merge_requests(
        &self,
        ctx: &PluginContext,
        project: &str,
        state: Option<&str>,
        per_page: usize,
    ) -> SdkResult<Vec<GitLabMergeRequestDetail>> {
        let base = resolve_base_url(None, ctx)?;
        let encoded_proj = encode_gitlab_id(project);
        let mut url = Url::parse(&format!("{base}/api/v4/projects/{encoded_proj}/merge_requests"))
            .map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab URL: {err}")))?;
        {
            let mut qp = url.query_pairs_mut();
            qp.append_pair("per_page", &per_page.clamp(1, 100).to_string());
            if let Some(st) = state.map(str::trim).filter(|s| !s.is_empty()) {
                qp.append_pair("state", st);
            }
        }

        let arr = get_json_array(ctx, url.as_str()).await?;
        let mut out = Vec::with_capacity(arr.len());
        for mr in arr {
            let mut detail = parse_merge_request_detail(&mr);
            let has_inline_approvals = mr.get("approvals_count").is_some() || mr.get("approved_by").is_some();
            if !has_inline_approvals
                && detail.iid > 0
                && detail.state == "opened"
                && let Some((req_count, count)) = self
                    .fetch_mr_approvals_best_effort(ctx, &base, &encoded_proj, detail.iid)
                    .await
            {
                detail.approvals_required = req_count;
                detail.approvals_count = count;
            }
            out.push(detail);
        }
        Ok(out)
    }

    /// Lists the most recently updated merge requests in any state, up to `max_pages` pages of 100.
    pub async fn list_recent_merge_requests(
        &self,
        ctx: &PluginContext,
        project: &str,
        max_pages: usize,
    ) -> SdkResult<Vec<GitLabMergeRequestDetail>> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/merge_requests?state=all&order_by=updated_at&sort=desc",
            encode_gitlab_id(project)
        );
        let rows = get_json_pages(ctx, &url, max_pages).await?;
        Ok(rows.iter().map(parse_merge_request_detail).collect())
    }

    pub async fn merge_request(
        &self,
        ctx: &PluginContext,
        project: &str,
        iid: u64,
    ) -> SdkResult<GitLabMergeRequestDetail> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/merge_requests/{iid}",
            encode_gitlab_id(project)
        );
        Ok(parse_merge_request_detail(&get_json_value(ctx, &url).await?))
    }

    pub async fn commit(&self, ctx: &PluginContext, project: &str, sha: &str) -> SdkResult<GitLabCommitDetail> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/repository/commits/{}",
            encode_gitlab_id(project),
            percent_encode_path_segment(sha)
        );
        let val = get_json_value(ctx, &url).await?;
        Ok(parse_commit_detail(&val, sha))
    }

    /// Reads the latest commits and public comments of a merge request.
    pub async fn merge_request_mentions(
        &self,
        ctx: &PluginContext,
        project: &str,
        iid: u64,
    ) -> SdkResult<GitLabMergeRequestMentions> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/merge_requests/{iid}",
            encode_gitlab_id(project)
        );
        let commits = get_json_array(ctx, &format!("{url}/commits?per_page=100")).await?;
        let notes = get_json_array(ctx, &format!("{url}/notes?per_page=100")).await?;
        let is_set = |note: &Value, name: &str| note.get(name).and_then(Value::as_bool).unwrap_or(false);
        Ok(GitLabMergeRequestMentions {
            commits: commits.iter().map(|commit| parse_commit_detail(commit, "")).collect(),
            comments: notes
                .iter()
                .filter(|note| {
                    !["system", "internal", "confidential"]
                        .iter()
                        .any(|name| is_set(note, name))
                })
                .filter_map(|note| note.get("body").and_then(Value::as_str).map(str::to_owned))
                .collect(),
        })
    }

    /// Lists who is asked to review a merge request together with whether they answered.
    pub async fn merge_request_reviewers(
        &self,
        ctx: &PluginContext,
        project: &str,
        iid: u64,
    ) -> SdkResult<Vec<GitLabReviewer>> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/merge_requests/{iid}/reviewers",
            encode_gitlab_id(project)
        );
        let rows = get_json_array(ctx, &url).await?;
        Ok(rows
            .iter()
            .filter_map(|row| {
                let mut reviewer = GitLabReviewer::from_json(row.get("user")?)?;
                reviewer.state = row.get("state").and_then(Value::as_str).map(str::to_owned);
                Some(reviewer)
            })
            .collect())
    }

    pub async fn branch(&self, ctx: &PluginContext, project: &str, name: &str) -> SdkResult<ScmBranch> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/repository/branches/{}",
            encode_gitlab_id(project),
            percent_encode_path_segment(name)
        );
        let val = get_json_value(ctx, &url).await?;
        let text = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or("").to_owned();
        Ok(ScmBranch {
            name: name.to_owned(),
            commit_sha: text(val.pointer("/commit/id")),
            web_url: text(val.get("web_url")),
        })
    }

    /// Lists repository branch names, up to `max_pages` pages of 100.
    pub async fn list_branch_names(
        &self,
        ctx: &PluginContext,
        project: &str,
        max_pages: usize,
    ) -> SdkResult<Vec<String>> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/repository/branches?order_by=updated_desc",
            encode_gitlab_id(project)
        );
        let rows = get_json_pages(ctx, &url, max_pages).await?;
        Ok(rows
            .iter()
            .filter_map(|row| row.get("name").and_then(Value::as_str))
            .map(str::to_owned)
            .collect())
    }

    async fn fetch_mr_approvals_best_effort(
        &self,
        ctx: &PluginContext,
        base: &str,
        encoded_proj: &str,
        iid: u64,
    ) -> Option<(u64, u64)> {
        let url = format!("{base}/api/v4/projects/{encoded_proj}/merge_requests/{iid}/approvals");
        let target = ctx.ssrf_policy.validate_http_url_with_dns(&url).await.ok()?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target)).ok()?;
        let req = apply_auth(client.get(&target.url), ctx).ok()?;
        let resp = req.send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let val: Value = resp.json().await.ok()?;
        let required = val.get("approvals_required").and_then(Value::as_u64).unwrap_or(0);
        let count = val
            .get("approved_by")
            .and_then(Value::as_array)
            .map(|a| a.len() as u64)
            .or_else(|| {
                val.get("approvals_left")
                    .and_then(Value::as_u64)
                    .map(|left| required.saturating_sub(left))
            })
            .unwrap_or(0);
        Some((required, count))
    }

    /// Lists CI/CD pipelines for a project (`GET /api/v4/projects/:id/pipelines`).
    pub async fn list_pipelines(
        &self,
        ctx: &PluginContext,
        project: &str,
        git_ref: Option<&str>,
        per_page: usize,
    ) -> SdkResult<Vec<GitLabPipelineDetail>> {
        let base = resolve_base_url(None, ctx)?;
        let mut url = Url::parse(&format!(
            "{base}/api/v4/projects/{}/pipelines",
            encode_gitlab_id(project)
        ))
        .map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab URL: {err}")))?;
        {
            let mut qp = url.query_pairs_mut();
            qp.append_pair("per_page", &per_page.clamp(1, 100).to_string());
            if let Some(r) = git_ref.map(str::trim).filter(|s| !s.is_empty()) {
                qp.append_pair("ref", r);
            }
        }

        let arr = get_json_array(ctx, url.as_str()).await?;
        Ok(arr.into_iter().map(|p| parse_pipeline_detail(&p)).collect())
    }

    /// Lists jobs for a specific GitLab pipeline (`GET /api/v4/projects/:id/pipelines/:pipeline_id/jobs`).
    pub async fn list_pipeline_jobs(
        &self,
        ctx: &PluginContext,
        project: &str,
        pipeline_id: u64,
        per_page: usize,
    ) -> SdkResult<Vec<GitLabPipelineJob>> {
        let base = resolve_base_url(None, ctx)?;
        let mut url = Url::parse(&format!(
            "{base}/api/v4/projects/{}/pipelines/{pipeline_id}/jobs",
            encode_gitlab_id(project)
        ))
        .map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab URL: {err}")))?;
        url.query_pairs_mut()
            .append_pair("per_page", &per_page.clamp(1, 100).to_string());

        let arr = get_json_array(ctx, url.as_str()).await?;
        Ok(arr
            .into_iter()
            .map(|j| GitLabPipelineJob {
                id: j.get("id").and_then(Value::as_u64).unwrap_or(0),
                name: j.get("name").and_then(Value::as_str).unwrap_or("").to_owned(),
                stage: j.get("stage").and_then(Value::as_str).unwrap_or("").to_owned(),
                status: j.get("status").and_then(Value::as_str).unwrap_or("").to_owned(),
                web_url: j.get("web_url").and_then(Value::as_str).unwrap_or("").to_owned(),
                duration_secs: json_duration_secs(j.get("duration")),
            })
            .collect())
    }

    /// Lists environments for a project (`GET /api/v4/projects/:id/environments`).
    pub async fn list_environments(
        &self,
        ctx: &PluginContext,
        project: &str,
        per_page: usize,
    ) -> SdkResult<Vec<GitLabEnvironment>> {
        let base = resolve_base_url(None, ctx)?;
        let mut url = Url::parse(&format!(
            "{base}/api/v4/projects/{}/environments",
            encode_gitlab_id(project)
        ))
        .map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab URL: {err}")))?;
        url.query_pairs_mut()
            .append_pair("per_page", &per_page.clamp(1, 100).to_string());

        let arr = get_json_array(ctx, url.as_str()).await?;
        Ok(arr
            .into_iter()
            .map(|e| GitLabEnvironment {
                id: e.get("id").and_then(Value::as_u64).unwrap_or(0),
                name: e.get("name").and_then(Value::as_str).unwrap_or("").to_owned(),
                external_url: e.get("external_url").and_then(Value::as_str).map(str::to_owned),
                state: e.get("state").and_then(Value::as_str).unwrap_or("available").to_owned(),
            })
            .collect())
    }

    /// Lists deployments for a project (`GET /api/v4/projects/:id/deployments`).
    pub async fn list_deployments(
        &self,
        ctx: &PluginContext,
        project: &str,
        environment: Option<&str>,
        per_page: usize,
    ) -> SdkResult<Vec<GitLabDeployment>> {
        let base = resolve_base_url(None, ctx)?;
        let mut url = Url::parse(&format!(
            "{base}/api/v4/projects/{}/deployments",
            encode_gitlab_id(project)
        ))
        .map_err(|err| SdkError::InvalidConfig(format!("invalid GitLab URL: {err}")))?;
        {
            let mut qp = url.query_pairs_mut();
            qp.append_pair("per_page", &per_page.clamp(1, 100).to_string());
            qp.append_pair("order_by", "created_at");
            qp.append_pair("sort", "desc");
            if let Some(env) = environment.map(str::trim).filter(|s| !s.is_empty()) {
                qp.append_pair("environment", env);
            }
        }

        let arr = get_json_array(ctx, url.as_str()).await?;
        Ok(arr
            .into_iter()
            .map(|d| GitLabDeployment {
                id: d.get("id").and_then(Value::as_u64).unwrap_or(0),
                iid: d.get("iid").and_then(Value::as_u64).unwrap_or(0),
                environment_name: d
                    .pointer("/environment/name")
                    .and_then(Value::as_str)
                    .or_else(|| d.get("environment").and_then(Value::as_str))
                    .unwrap_or("")
                    .to_owned(),
                git_ref: d.get("ref").and_then(Value::as_str).unwrap_or("").to_owned(),
                sha: d.get("sha").and_then(Value::as_str).unwrap_or("").to_owned(),
                status: d.get("status").and_then(Value::as_str).unwrap_or("").to_owned(),
                deployable_url: d
                    .pointer("/deployable/web_url")
                    .and_then(Value::as_str)
                    .or_else(|| d.get("deployable_url").and_then(Value::as_str))
                    .map(str::to_owned),
                creator_username: d.pointer("/user/username").and_then(Value::as_str).map(str::to_owned),
                created_at: d.get("created_at").and_then(Value::as_str).map(str::to_owned),
            })
            .collect())
    }

    /// Creates a GitLab project issue (`POST /api/v4/projects/:id/issues`) for bi-directional sync.
    pub async fn create_issue(
        &self,
        ctx: &PluginContext,
        project: &str,
        input: CreateGitLabIssueInput,
    ) -> SdkResult<GitLabIssueDto> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!("{base}/api/v4/projects/{}/issues", encode_gitlab_id(project));
        let mut body = json!({
            "title": input.title,
        });
        if let Some(desc) = input.description {
            body["description"] = Value::String(desc);
        }
        if !input.labels.is_empty() {
            body["labels"] = Value::String(input.labels.join(","));
        }

        let val = post_json_value(ctx, &url, &body).await?;
        Ok(parse_issue_dto(&val))
    }

    /// Updates an existing GitLab project issue (`PUT /api/v4/projects/:id/issues/:issue_iid`).
    pub async fn update_issue(
        &self,
        ctx: &PluginContext,
        project: &str,
        issue_iid: u64,
        input: UpdateGitLabIssueInput,
    ) -> SdkResult<GitLabIssueDto> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/issues/{issue_iid}",
            encode_gitlab_id(project)
        );
        let mut map = serde_json::Map::new();
        if let Some(title) = input.title {
            map.insert("title".to_owned(), Value::String(title));
        }
        if let Some(desc) = input.description {
            map.insert("description".to_owned(), Value::String(desc));
        }
        if let Some(state_event) = input.state_event {
            map.insert("state_event".to_owned(), Value::String(state_event));
        }
        if let Some(labels) = input.labels {
            map.insert("labels".to_owned(), Value::String(labels.join(",")));
        }

        let target = ctx.ssrf_policy.validate_http_url_with_dns(&url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
        let resp = apply_auth(client.put(&target.url), ctx)?
            .json(&Value::Object(map))
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("GitLab PUT issue failed: {err}")))?;
        let val = parse_json_response(resp).await?;
        Ok(parse_issue_dto(&val))
    }

    /// Adds a comment (note) to a GitLab issue (`POST /api/v4/projects/:id/issues/:issue_iid/notes`).
    pub async fn add_issue_note(
        &self,
        ctx: &PluginContext,
        project: &str,
        issue_iid: u64,
        body: &str,
    ) -> SdkResult<GitLabIssueNote> {
        let base = resolve_base_url(None, ctx)?;
        let url = format!(
            "{base}/api/v4/projects/{}/issues/{issue_iid}/notes",
            encode_gitlab_id(project)
        );
        let payload = json!({ "body": body });
        let val = post_json_value(ctx, &url, &payload).await?;
        Ok(GitLabIssueNote {
            id: val.get("id").and_then(Value::as_u64).unwrap_or(0),
            body: val.get("body").and_then(Value::as_str).unwrap_or("").to_owned(),
            author_username: val
                .pointer("/author/username")
                .and_then(Value::as_str)
                .map(str::to_owned),
            created_at: val.get("created_at").and_then(Value::as_str).map(str::to_owned),
        })
    }
}

/// Encodes a numeric GitLab project/group ID or `group/subgroup/repo` path for `/api/v4/projects/:id`.
pub fn encode_gitlab_id(id_or_path: &str) -> String {
    let trimmed = id_or_path.trim().trim_matches('/');
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        return trimmed.to_owned();
    }
    percent_encode_path_segment(trimmed)
}

fn percent_encode_path_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

pub(crate) fn resolve_base_url(explicit: Option<&str>, ctx: &PluginContext) -> SdkResult<String> {
    let candidate = explicit
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            ctx.config
                .get("base_url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .ok_or_else(|| SdkError::InvalidConfig("missing GitLab base_url in config".to_owned()))?;

    Ok(candidate.trim_end_matches('/').to_owned())
}

fn resolve_auth_mode(ctx: &PluginContext) -> GitLabAuthMode {
    match ctx
        .config
        .get("auth_mode")
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("oauth") => GitLabAuthMode::OAuth,
        _ => GitLabAuthMode::Pat,
    }
}

fn apply_auth(req: RequestBuilder, ctx: &PluginContext) -> SdkResult<RequestBuilder> {
    match resolve_auth_mode(ctx) {
        GitLabAuthMode::OAuth => {
            let token = ctx
                .secrets
                .get("oauth_access_token")
                .or_else(|| ctx.secrets.get("api_token"))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| SdkError::AuthFailed("missing GitLab OAuth access token".to_owned()))?;
            Ok(req.bearer_auth(token))
        }
        GitLabAuthMode::Pat => {
            let token = ctx
                .secrets
                .get("api_token")
                .or_else(|| ctx.secrets.get("token"))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| SdkError::AuthFailed("missing GitLab API token".to_owned()))?;
            Ok(req.header("PRIVATE-TOKEN", token))
        }
    }
}

async fn get_json_value(ctx: &PluginContext, url: &str) -> SdkResult<Value> {
    let target = ctx.ssrf_policy.validate_http_url_with_dns(url).await?;
    let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
    let resp = apply_auth(client.get(&target.url), ctx)?
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("GitLab GET request failed: {err}")))?;
    parse_json_response(resp).await
}

async fn get_json_array(ctx: &PluginContext, url: &str) -> SdkResult<Vec<Value>> {
    match get_json_value(ctx, url).await? {
        Value::Array(arr) => Ok(arr),
        _ => Err(SdkError::Transport(
            "expected JSON array from GitLab API v4 endpoint".to_owned(),
        )),
    }
}

async fn get_json_pages(ctx: &PluginContext, url: &str, max_pages: usize) -> SdkResult<Vec<Value>> {
    let mut rows = Vec::new();
    for page in 1..=max_pages {
        let batch = get_json_array(ctx, &format!("{url}&per_page=100&page={page}")).await?;
        let is_last = batch.len() < 100;
        rows.extend(batch);
        if is_last {
            break;
        }
    }
    Ok(rows)
}

async fn post_json_value(ctx: &PluginContext, url: &str, body: &Value) -> SdkResult<Value> {
    let target = ctx.ssrf_policy.validate_http_url_with_dns(url).await?;
    let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
    let resp = apply_auth(client.post(&target.url), ctx)?
        .json(body)
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("GitLab POST request failed: {err}")))?;
    parse_json_response(resp).await
}

async fn parse_json_response(resp: reqwest::Response) -> SdkResult<Value> {
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|err| SdkError::Transport(format!("failed reading GitLab HTTP response: {err}")))?;

    if !status.is_success() {
        return Err(map_http_error(status.as_u16(), &text));
    }

    if text.trim().is_empty() {
        return Ok(Value::Null);
    }

    serde_json::from_str(&text).map_err(|err| SdkError::Transport(format!("invalid JSON from GitLab API: {err}")))
}

async fn parse_oauth_response(resp: reqwest::Response) -> SdkResult<GitLabOAuthTokenResponse> {
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|err| SdkError::Transport(format!("failed reading GitLab OAuth response: {err}")))?;

    if !status.is_success() {
        return Err(map_http_error(status.as_u16(), &text));
    }

    serde_json::from_str(&text)
        .map_err(|err| SdkError::Transport(format!("invalid JSON from GitLab OAuth endpoint: {err}")))
}

fn map_http_error(status_code: u16, body: &str) -> SdkError {
    let excerpt = truncate_msg(body, 250);
    match status_code {
        401 | 403 => SdkError::AuthFailed(format!("GitLab HTTP {status_code}: {excerpt}")),
        404 => SdkError::NotFound(format!("GitLab HTTP 404: {excerpt}")),
        _ => SdkError::Transport(format!("GitLab HTTP {status_code}: {excerpt}")),
    }
}

fn truncate_msg(s: &str, max_chars: usize) -> String {
    s.trim().chars().take(max_chars).collect()
}

fn json_duration_secs(val: Option<&Value>) -> Option<i64> {
    val.and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
}

fn parse_webhook_info(v: &Value) -> GitLabWebhookInfo {
    GitLabWebhookInfo {
        id: v.get("id").and_then(Value::as_u64).unwrap_or(0),
        url: v.get("url").and_then(Value::as_str).unwrap_or("").to_owned(),
        push_events: v.get("push_events").and_then(Value::as_bool).unwrap_or(false),
        merge_requests_events: v.get("merge_requests_events").and_then(Value::as_bool).unwrap_or(false),
        pipeline_events: v.get("pipeline_events").and_then(Value::as_bool).unwrap_or(false),
        deployment_events: v.get("deployment_events").and_then(Value::as_bool).unwrap_or(false),
        issues_events: v.get("issues_events").and_then(Value::as_bool).unwrap_or(false),
        note_events: v.get("note_events").and_then(Value::as_bool).unwrap_or(false),
    }
}

fn parse_commit_detail(commit: &Value, sha: &str) -> GitLabCommitDetail {
    let text = |name: &str| commit.get(name).and_then(Value::as_str);
    GitLabCommitDetail {
        sha: text("id").unwrap_or(sha).to_owned(),
        message: text("message").or_else(|| text("title")).unwrap_or("").to_owned(),
        author_name: text("author_name").map(str::to_owned),
        web_url: text("web_url").unwrap_or("").to_owned(),
    }
}

fn parse_merge_request_detail(mr: &Value) -> GitLabMergeRequestDetail {
    let title = mr.get("title").and_then(Value::as_str).unwrap_or("").to_owned();
    let draft = mr
        .get("draft")
        .and_then(Value::as_bool)
        .or_else(|| mr.get("work_in_progress").and_then(Value::as_bool))
        .unwrap_or_else(|| title.starts_with("Draft:") || title.starts_with("WIP:"));
    let merge_status = mr
        .get("detailed_merge_status")
        .and_then(Value::as_str)
        .or_else(|| mr.get("merge_status").and_then(Value::as_str))
        .unwrap_or("unchecked")
        .to_owned();
    let has_conflicts = mr
        .get("has_conflicts")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| merge_status == "conflict");
    let approvals_required = mr
        .get("approvals_required")
        .and_then(Value::as_u64)
        .or_else(|| mr.get("approvals_before_merge").and_then(Value::as_u64))
        .unwrap_or(0);
    let approvals_count = mr
        .get("approvals_count")
        .and_then(Value::as_u64)
        .or_else(|| mr.get("approved_by").and_then(Value::as_array).map(|a| a.len() as u64))
        .unwrap_or(0);

    GitLabMergeRequestDetail {
        id: mr.get("id").and_then(Value::as_u64).unwrap_or(0),
        iid: mr.get("iid").and_then(Value::as_u64).unwrap_or(0),
        title,
        state: mr.get("state").and_then(Value::as_str).unwrap_or("opened").to_owned(),
        draft,
        merge_status,
        has_conflicts,
        approvals_required,
        approvals_count,
        source_branch: mr.get("source_branch").and_then(Value::as_str).unwrap_or("").to_owned(),
        target_branch: mr.get("target_branch").and_then(Value::as_str).unwrap_or("").to_owned(),
        author_username: mr
            .pointer("/author/username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        reviewers: mr
            .get("reviewers")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(GitLabReviewer::from_json).collect())
            .unwrap_or_default(),
        description: mr.get("description").and_then(Value::as_str).unwrap_or("").to_owned(),
        web_url: mr.get("web_url").and_then(Value::as_str).unwrap_or("").to_owned(),
        updated_at: mr.get("updated_at").and_then(Value::as_str).unwrap_or("").to_owned(),
    }
}

fn parse_pipeline_detail(p: &Value) -> GitLabPipelineDetail {
    GitLabPipelineDetail {
        id: p.get("id").and_then(Value::as_u64).unwrap_or(0),
        iid: p.get("iid").and_then(Value::as_u64).unwrap_or(0),
        git_ref: p.get("ref").and_then(Value::as_str).unwrap_or("").to_owned(),
        sha: p.get("sha").and_then(Value::as_str).unwrap_or("").to_owned(),
        status: p.get("status").and_then(Value::as_str).unwrap_or("").to_owned(),
        source: p.get("source").and_then(Value::as_str).map(str::to_owned),
        web_url: p.get("web_url").and_then(Value::as_str).unwrap_or("").to_owned(),
        duration_secs: json_duration_secs(p.get("duration")),
        created_at: p.get("created_at").and_then(Value::as_str).map(str::to_owned),
        updated_at: p.get("updated_at").and_then(Value::as_str).map(str::to_owned),
    }
}

fn parse_issue_dto(v: &Value) -> GitLabIssueDto {
    let labels = v
        .get("labels")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|l| {
                    l.as_str()
                        .map(str::to_owned)
                        .or_else(|| l.get("title").and_then(Value::as_str).map(str::to_owned))
                })
                .collect()
        })
        .unwrap_or_default();

    GitLabIssueDto {
        id: v.get("id").and_then(Value::as_u64).unwrap_or(0),
        iid: v.get("iid").and_then(Value::as_u64).unwrap_or(0),
        title: v.get("title").and_then(Value::as_str).unwrap_or("").to_owned(),
        description: v.get("description").and_then(Value::as_str).map(str::to_owned),
        state: v.get("state").and_then(Value::as_str).unwrap_or("opened").to_owned(),
        labels,
        web_url: v.get("web_url").and_then(Value::as_str).unwrap_or("").to_owned(),
    }
}
