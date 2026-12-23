use std::time::Instant;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_sdk::{
    CreateWikiPageInput, PluginContext, RemoteIssueLinkInput, SdkError, SdkResult, SelfHostedHttpClient,
    ValidatedTarget, WikiPage, WikiPageSummary,
};
use serde_json::{Value, json};
use url::Url;

use crate::converter::{confluence_storage_to_doc, markdown_to_confluence_storage};
use crate::types::{
    ConfluenceAttachmentRef, ConfluenceAuthMode, ConfluenceComment, ConfluenceConfig, ConfluenceConnectionReport,
    ConfluencePageBatch, ConfluencePageDetail, ConfluenceReadRestrictions, ConfluenceSpace, ConfluenceUser,
};

const MAX_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;
const CHILD_PAGE_SIZE: usize = 100;
/// Stops a server that never reports the end of a listing from looping forever.
const MAX_CHILD_PAGES: usize = 100;

/// Async SSRF-safe and Custom-CA-TLS-aware REST client for Confluence Data Center and Cloud.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConfluenceClient;

impl ConfluenceClient {
    /// Creates a new `ConfluenceClient`.
    pub fn new() -> Self {
        Self
    }

    /// Tests connectivity and authentication against `GET /rest/api/space?limit=5`.
    pub async fn test_connection(&self, ctx: &PluginContext) -> SdkResult<ConfluenceConnectionReport> {
        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let url = build_endpoint_url(&cfg.base_url, &["rest", "api", "space"], &[("limit", "5".to_owned())])?;
        let (client, target) = self.build_pinned_client(ctx, &url).await?;

        let started = Instant::now();
        let req = apply_auth(client.get(&url), &cfg, &auth_secret);
        let resp = match req.send().await {
            Ok(resp) => resp,
            Err(err) => {
                return Ok(ConfluenceConnectionReport {
                    reachable: false,
                    authenticated: false,
                    server_title: None,
                    space_count: 0,
                    latency_ms: started.elapsed().as_millis() as u64,
                    message: format!("Failed to connect to {}: {err}", target.host),
                });
            }
        };
        let latency_ms = started.elapsed().as_millis() as u64;
        let status = resp.status();

        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Ok(ConfluenceConnectionReport {
                reachable: true,
                authenticated: false,
                server_title: None,
                space_count: 0,
                latency_ms,
                message: format!("Confluence rejected credentials with HTTP {}", status.as_u16()),
            });
        }

        if !status.is_success() {
            let body_snippet = read_error_snippet(resp).await;
            return Ok(ConfluenceConnectionReport {
                reachable: true,
                authenticated: false,
                server_title: None,
                space_count: 0,
                latency_ms,
                message: format!("Confluence returned HTTP {}: {body_snippet}", status.as_u16()),
            });
        }

        let body: Value = resp
            .json()
            .await
            .map_err(|err| SdkError::Transport(format!("invalid JSON from Confluence /rest/api/space: {err}")))?;
        let space_count = body
            .get("results")
            .and_then(Value::as_array)
            .map(Vec::len)
            .or_else(|| body.get("size").and_then(Value::as_u64).map(|n| n as usize))
            .unwrap_or(0);
        let server_title = body
            .get("serverTitle")
            .or_else(|| body.get("server_title"))
            .and_then(Value::as_str)
            .map(str::to_owned);

        Ok(ConfluenceConnectionReport {
            reachable: true,
            authenticated: true,
            server_title,
            space_count,
            latency_ms,
            message: format!("Connected to Confluence ({space_count} space(s) sampled)"),
        })
    }

    /// Lists spaces from `GET /rest/api/space`.
    pub async fn list_spaces(
        &self,
        ctx: &PluginContext,
        limit: usize,
        start: usize,
    ) -> SdkResult<Vec<ConfluenceSpace>> {
        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let limit = limit.clamp(1, 250);
        let url = build_endpoint_url(
            &cfg.base_url,
            &["rest", "api", "space"],
            &[("limit", limit.to_string()), ("start", start.to_string())],
        )?;
        let (client, _) = self.build_pinned_client(ctx, &url).await?;
        let resp = apply_auth(client.get(&url), &cfg, &auth_secret)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence list_spaces failed: {err}")))?;
        let body = parse_json_response(resp, "list_spaces").await?;

        let results = body
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        Ok(results
            .iter()
            .filter_map(|item| {
                let key = item.get("key").and_then(Value::as_str)?.trim().to_owned();
                if key.is_empty() {
                    return None;
                }
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(&key)
                    .trim()
                    .to_owned();
                let space_type = item.get("type").and_then(Value::as_str).unwrap_or("global").to_owned();
                let url = resolve_webui_url(&cfg.base_url, item, &format!("/display/{key}"));
                Some(ConfluenceSpace {
                    key,
                    name,
                    space_type,
                    url,
                })
            })
            .collect())
    }

    /// Searches pages via `GET /rest/api/content/search?cql=...&limit=...&expand=space,version`.
    ///
    /// If `query` does not look like a CQL expression (no `=`, `~`, `AND`, `OR`), it is
    /// automatically wrapped as `title ~ "<escaped>" OR text ~ "<escaped>"`.
    pub async fn search_cql(&self, ctx: &PluginContext, query: &str, limit: usize) -> SdkResult<Vec<WikiPageSummary>> {
        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let cql = normalize_cql_query(query)?;
        let limit = limit.clamp(1, 100);
        let url = build_endpoint_url(
            &cfg.base_url,
            &["rest", "api", "content", "search"],
            &[
                ("cql", cql),
                ("limit", limit.to_string()),
                ("expand", "space,version".to_owned()),
            ],
        )?;
        let (client, _) = self.build_pinned_client(ctx, &url).await?;
        let resp = apply_auth(client.get(&url), &cfg, &auth_secret)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence search_cql failed: {err}")))?;
        let body = parse_json_response(resp, "search_cql").await?;

        let results = body
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        Ok(results
            .iter()
            .filter_map(|item| {
                let id = extract_content_id(item)?;
                let title = item
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Untitled")
                    .to_owned();
                let space_key = extract_space_key(item).unwrap_or_default();
                let url = resolve_webui_url(&cfg.base_url, item, &format!("/pages/viewpage.action?pageId={id}"));
                let updated_at_iso = extract_updated_at(item);
                Some(WikiPageSummary {
                    id,
                    space_key,
                    title,
                    url,
                    updated_at_iso,
                })
            })
            .collect())
    }

    /// Fetches full page details including Storage XHTML, view HTML, ancestors, and attachments.
    pub async fn get_page_detail(&self, ctx: &PluginContext, page_id: &str) -> SdkResult<ConfluencePageDetail> {
        let page_id = page_id.trim();
        if page_id.is_empty() {
            return Err(SdkError::InvalidConfig("Confluence page_id cannot be empty".to_owned()));
        }

        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let url = build_endpoint_url(
            &cfg.base_url,
            &["rest", "api", "content", page_id],
            &[(
                "expand",
                "body.storage,body.view,space,version,ancestors,children.attachment".to_owned(),
            )],
        )?;
        let (client, _) = self.build_pinned_client(ctx, &url).await?;
        let resp = apply_auth(client.get(&url), &cfg, &auth_secret)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence get_page_detail failed: {err}")))?;
        let item = parse_json_response(resp, "get_page_detail").await?;
        Ok(parse_page_detail(&cfg.base_url, &item))
    }

    /// Fetches a page and converts its Storage XHTML into Markdown for [`integration_sdk::WikiProvider`].
    pub async fn get_page(&self, ctx: &PluginContext, page_id: &str) -> SdkResult<WikiPage> {
        let (cfg, _) = extract_config_and_secret(ctx)?;
        let detail = self.get_page_detail(ctx, page_id).await?;
        let converted = confluence_storage_to_doc(&detail.title, &detail.storage_xhtml, &cfg.base_url);
        Ok(WikiPage {
            id: detail.id,
            space_key: detail.space_key,
            title: detail.title,
            url: detail.url,
            content_markdown: converted.markdown,
            updated_at_iso: detail.updated_at_iso,
        })
    }

    /// Lists one slice of a space's pages using `GET /rest/api/content`.
    pub async fn list_space_pages(
        &self,
        ctx: &PluginContext,
        space_key: &str,
        limit: usize,
        start: usize,
    ) -> SdkResult<ConfluencePageBatch> {
        let space_key = space_key.trim();
        if space_key.is_empty() {
            return Err(SdkError::InvalidConfig(
                "Confluence space_key cannot be empty".to_owned(),
            ));
        }
        let (cfg, _) = extract_config_and_secret(ctx)?;
        let limit = limit.clamp(1, 100);
        let body = self
            .get_json(
                ctx,
                &["rest", "api", "content"],
                &[
                    ("spaceKey", space_key.to_owned()),
                    ("type", "page".to_owned()),
                    (
                        "expand",
                        "body.storage,space,version,ancestors,history,metadata.labels,children.attachment".to_owned(),
                    ),
                    ("limit", limit.to_string()),
                    ("start", start.to_string()),
                ],
                "list_space_pages",
            )
            .await?;
        let results = json_results(&body);
        Ok(ConfluencePageBatch {
            next_start: next_start(&body, start, results.len(), limit),
            pages: results
                .iter()
                .map(|item| parse_page_detail(&cfg.base_url, item))
                .collect(),
        })
    }

    /// Asks Confluence how many pages a space holds. Older servers do not report a total.
    pub async fn count_space_pages(&self, ctx: &PluginContext, space_key: &str) -> SdkResult<Option<u64>> {
        let escaped = space_key.trim().replace('\\', "\\\\").replace('"', "\\\"");
        let body = self
            .get_json(
                ctx,
                &["rest", "api", "content", "search"],
                &[
                    ("cql", format!(r#"space = "{escaped}" AND type = page"#)),
                    ("limit", "1".to_owned()),
                ],
                "count_space_pages",
            )
            .await?;
        Ok(["totalSize", "totalCount"]
            .iter()
            .find_map(|key| body.get(*key).and_then(Value::as_u64)))
    }

    /// Finds a current page by its exact title within a space.
    pub async fn find_page_by_title(
        &self,
        ctx: &PluginContext,
        space_key: &str,
        title: &str,
    ) -> SdkResult<Option<ConfluencePageDetail>> {
        let (cfg, _) = extract_config_and_secret(ctx)?;
        let body = self
            .get_json(
                ctx,
                &["rest", "api", "content"],
                &[
                    ("spaceKey", space_key.trim().to_owned()),
                    ("title", title.to_owned()),
                    ("type", "page".to_owned()),
                    ("expand", "space,version,ancestors".to_owned()),
                    ("limit", "1".to_owned()),
                ],
                "find_page_by_title",
            )
            .await?;
        Ok(json_results(&body)
            .first()
            .map(|item| parse_page_detail(&cfg.base_url, item)))
    }

    /// Lists every attachment of a page, following pagination.
    pub async fn list_attachments(
        &self,
        ctx: &PluginContext,
        page_id: &str,
    ) -> SdkResult<Vec<ConfluenceAttachmentRef>> {
        let items = self
            .list_children(ctx, page_id, "attachment", "version", &[], "list_attachments")
            .await?;
        Ok(items.iter().filter_map(|att| parse_attachment(page_id, att)).collect())
    }

    /// Lists every comment of a page, replies and inline comments included.
    pub async fn list_comments(&self, ctx: &PluginContext, page_id: &str) -> SdkResult<Vec<ConfluenceComment>> {
        let items = self
            .list_children(
                ctx,
                page_id,
                "comment",
                "body.storage,history,version,ancestors,extensions.inlineProperties,extensions.resolution",
                &[("depth", "all".to_owned())],
                "list_comments",
            )
            .await?;
        Ok(items.iter().filter_map(parse_comment).collect())
    }

    /// Reads who may view a page. Only restrictions set on the page itself are returned.
    pub async fn read_restrictions(&self, ctx: &PluginContext, page_id: &str) -> SdkResult<ConfluenceReadRestrictions> {
        let body = self
            .get_json(
                ctx,
                &["rest", "api", "content", page_id, "restriction", "byOperation", "read"],
                &[
                    ("expand", "restrictions.user,restrictions.group".to_owned()),
                    ("limit", "200".to_owned()),
                ],
                "read_restrictions",
            )
            .await?;
        let restrictions = body.get("restrictions").ok_or_else(|| {
            SdkError::Transport("Confluence read_restrictions returned no restriction data".to_owned())
        })?;
        let subjects = |kind: &str| -> SdkResult<Vec<Value>> {
            restrictions
                .get(kind)
                .and_then(|v| v.get("results"))
                .and_then(Value::as_array)
                .cloned()
                .ok_or_else(|| {
                    SdkError::Transport(format!(
                        "Confluence read_restrictions returned no {kind} restriction list"
                    ))
                })
        };
        Ok(ConfluenceReadRestrictions {
            users: subjects("user")?.iter().map(parse_user).collect(),
            groups: subjects("group")?
                .iter()
                .map(|g| g.get("name").and_then(Value::as_str).unwrap_or("?").to_owned())
                .collect(),
        })
    }

    /// Looks a person up by the identifier used in storage markup: a user key or a username.
    pub async fn find_user(&self, ctx: &PluginContext, key_or_username: &str) -> SdkResult<ConfluenceUser> {
        let mut last_err = None;
        for param in ["key", "username"] {
            match self
                .get_json(
                    ctx,
                    &["rest", "api", "user"],
                    &[(param, key_or_username.to_owned())],
                    "find_user",
                )
                .await
            {
                Ok(body) => return Ok(parse_user(&body)),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err.unwrap_or_else(|| SdkError::NotFound("Confluence user not found".to_owned())))
    }

    async fn list_children(
        &self,
        ctx: &PluginContext,
        page_id: &str,
        kind: &str,
        expand: &str,
        extra: &[(&str, String)],
        op: &str,
    ) -> SdkResult<Vec<Value>> {
        let mut out = Vec::new();
        let mut start = 0;
        for _ in 0..MAX_CHILD_PAGES {
            let mut query = vec![
                ("limit", CHILD_PAGE_SIZE.to_string()),
                ("start", start.to_string()),
                ("expand", expand.to_owned()),
            ];
            query.extend(extra.iter().cloned());
            let body = self
                .get_json(ctx, &["rest", "api", "content", page_id, "child", kind], &query, op)
                .await?;
            let results = json_results(&body);
            let next = next_start(&body, start, results.len(), CHILD_PAGE_SIZE);
            out.extend(results);
            match next {
                Some(value) => start = value,
                None => return Ok(out),
            }
        }
        Err(SdkError::Transport(format!(
            "Confluence {op} did not finish after {MAX_CHILD_PAGES} pages of results"
        )))
    }

    async fn get_json(
        &self,
        ctx: &PluginContext,
        segments: &[&str],
        query: &[(&str, String)],
        op: &str,
    ) -> SdkResult<Value> {
        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let url = build_endpoint_url(&cfg.base_url, segments, query)?;
        let (client, _) = self.build_pinned_client(ctx, &url).await?;
        let resp = apply_auth(client.get(&url), &cfg, &auth_secret)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence {op} failed: {err}")))?;
        parse_json_response(resp, op).await
    }

    /// Creates a Confluence page via `POST /rest/api/content`, converting `content_markdown`
    /// into Confluence Storage XHTML.
    pub async fn create_page(&self, ctx: &PluginContext, input: CreateWikiPageInput) -> SdkResult<WikiPage> {
        let space_key = input.space_key.trim();
        let title = input.title.trim();
        if space_key.is_empty() {
            return Err(SdkError::InvalidConfig(
                "Confluence space_key cannot be empty".to_owned(),
            ));
        }
        if title.is_empty() {
            return Err(SdkError::InvalidConfig(
                "Confluence page title cannot be empty".to_owned(),
            ));
        }

        let storage_xhtml = markdown_to_confluence_storage(&input.content_markdown);
        self.create_page_storage(
            ctx,
            space_key,
            title,
            input.parent_id.as_deref(),
            &storage_xhtml,
            &input.content_markdown,
        )
        .await
    }

    /// Creates a Confluence page from raw Confluence Storage XHTML via `POST /rest/api/content`.
    pub async fn create_page_storage(
        &self,
        ctx: &PluginContext,
        space_key: &str,
        title: &str,
        parent_id: Option<&str>,
        storage_xhtml: &str,
        fallback_markdown: &str,
    ) -> SdkResult<WikiPage> {
        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let url = build_endpoint_url(&cfg.base_url, &["rest", "api", "content"], &[])?;
        let (client, _) = self.build_pinned_client(ctx, &url).await?;

        let mut payload = json!({
            "type": "page",
            "title": title,
            "space": { "key": space_key },
            "body": {
                "storage": {
                    "value": storage_xhtml,
                    "representation": "storage"
                }
            }
        });
        if let Some(pid) = parent_id.map(str::trim).filter(|s| !s.is_empty()) {
            payload["ancestors"] = json!([{ "id": pid }]);
        }

        let resp = apply_auth(client.post(&url), &cfg, &auth_secret)
            .json(&payload)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence create_page failed: {err}")))?;
        let item = parse_json_response(resp, "create_page").await?;
        let detail = parse_page_detail(&cfg.base_url, &item);
        let content_markdown = if detail.storage_xhtml.is_empty() {
            fallback_markdown.to_owned()
        } else {
            confluence_storage_to_doc(&detail.title, &detail.storage_xhtml, &cfg.base_url).markdown
        };

        Ok(WikiPage {
            id: detail.id,
            space_key: if detail.space_key.is_empty() {
                space_key.to_owned()
            } else {
                detail.space_key
            },
            title: if detail.title.is_empty() {
                title.to_owned()
            } else {
                detail.title
            },
            url: detail.url,
            content_markdown,
            updated_at_iso: detail.updated_at_iso,
        })
    }

    /// Upserts a Compasify remote issue link property (`compasify-{issue_key}`) on a Confluence page.
    pub async fn add_remote_issue_link(&self, ctx: &PluginContext, input: RemoteIssueLinkInput) -> SdkResult<()> {
        let page_id = input.page_id.trim();
        let issue_key = input.issue_key.trim();
        if page_id.is_empty() || issue_key.is_empty() {
            return Err(SdkError::InvalidConfig(
                "page_id and issue_key are required for add_remote_issue_link".to_owned(),
            ));
        }

        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let prop_key = format!("compasify-{issue_key}");
        let prop_url = build_endpoint_url(
            &cfg.base_url,
            &["rest", "api", "content", page_id, "property", &prop_key],
            &[],
        )?;
        let (client, _) = self.build_pinned_client(ctx, &prop_url).await?;

        // Check existing property version for optimistic concurrency on PUT.
        let get_resp = apply_auth(client.get(&prop_url), &cfg, &auth_secret)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence property lookup failed: {err}")))?;

        let existing_version: Option<i64> = match get_resp.status().as_u16() {
            200 => {
                let v: Value = get_resp
                    .json()
                    .await
                    .map_err(|err| SdkError::Transport(format!("invalid property JSON from Confluence: {err}")))?;
                Some(
                    v.get("version")
                        .and_then(|ver| ver.get("number"))
                        .and_then(Value::as_i64)
                        .unwrap_or(1),
                )
            }
            404 => None,
            401 | 403 => {
                return Err(SdkError::AuthFailed(format!(
                    "Confluence rejected property read with HTTP {}",
                    get_resp.status().as_u16()
                )));
            }
            status => {
                let snippet = read_error_snippet(get_resp).await;
                return Err(SdkError::Transport(format!(
                    "Confluence property lookup returned HTTP {status}: {snippet}"
                )));
            }
        };

        let next_version = existing_version.map_or(1, |v| v + 1);
        let value_payload = json!({
            "issue_key": issue_key,
            "issue_title": input.issue_title,
            "issue_url": input.issue_url,
            "source": "compasify"
        });
        let put_payload = json!({
            "key": prop_key,
            "value": value_payload,
            "version": { "number": next_version }
        });

        let put_resp = apply_auth(client.put(&prop_url), &cfg, &auth_secret)
            .json(&put_payload)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence property PUT failed: {err}")))?;

        if put_resp.status().is_success() {
            return Ok(());
        }

        // Fallback to POST /rest/api/content/{page_id}/property when creating on servers that disallow PUT on non-existent keys.
        if existing_version.is_none() && matches!(put_resp.status().as_u16(), 404 | 405) {
            let create_url = build_endpoint_url(&cfg.base_url, &["rest", "api", "content", page_id, "property"], &[])?;
            let post_payload = json!({
                "key": prop_key,
                "value": value_payload,
            });
            let post_resp = apply_auth(client.post(&create_url), &cfg, &auth_secret)
                .json(&post_payload)
                .send()
                .await
                .map_err(|err| SdkError::Transport(format!("Confluence property POST failed: {err}")))?;
            let _ = parse_json_response(post_resp, "add_remote_issue_link").await?;
            return Ok(());
        }

        let _ = parse_json_response(put_resp, "add_remote_issue_link").await?;
        Ok(())
    }

    /// Deletes the Compasify remote issue link property (`compasify-{issue_key}`).
    /// HTTP `404` is treated as idempotent success (`Ok(())`).
    pub async fn remove_remote_issue_link(&self, ctx: &PluginContext, page_id: &str, issue_key: &str) -> SdkResult<()> {
        let page_id = page_id.trim();
        let issue_key = issue_key.trim();
        if page_id.is_empty() || issue_key.is_empty() {
            return Err(SdkError::InvalidConfig(
                "page_id and issue_key are required for remove_remote_issue_link".to_owned(),
            ));
        }

        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let prop_key = format!("compasify-{issue_key}");
        let prop_url = build_endpoint_url(
            &cfg.base_url,
            &["rest", "api", "content", page_id, "property", &prop_key],
            &[],
        )?;
        let (client, _) = self.build_pinned_client(ctx, &prop_url).await?;

        let resp = apply_auth(client.delete(&prop_url), &cfg, &auth_secret)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence remove_remote_issue_link failed: {err}")))?;

        match resp.status().as_u16() {
            200..=299 | 404 => Ok(()),
            401 | 403 => Err(SdkError::AuthFailed(format!(
                "Confluence rejected property delete with HTTP {}",
                resp.status().as_u16()
            ))),
            status => {
                let snippet = read_error_snippet(resp).await;
                Err(SdkError::Transport(format!(
                    "Confluence property delete returned HTTP {status}: {snippet}"
                )))
            }
        }
    }

    /// Downloads an attachment from Confluence after enforcing same-origin host parity and [`integration_sdk::SsrfPolicy`].
    pub async fn download_attachment(
        &self,
        ctx: &PluginContext,
        download_path_or_url: &str,
    ) -> SdkResult<(String, Vec<u8>)> {
        let (cfg, auth_secret) = extract_config_and_secret(ctx)?;
        let resolved_url = resolve_same_origin_url(&cfg.base_url, download_path_or_url)?;
        let (client, _) = self.build_pinned_client(ctx, &resolved_url).await?;

        let mut resp = apply_auth(client.get(&resolved_url), &cfg, &auth_secret)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Confluence attachment download failed: {err}")))?;

        let status = resp.status();
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(SdkError::AuthFailed(format!(
                "Confluence rejected attachment download with HTTP {}",
                status.as_u16()
            )));
        }
        if status.as_u16() == 404 {
            return Err(SdkError::NotFound(format!(
                "Confluence attachment not found at '{resolved_url}'"
            )));
        }
        if !status.is_success() {
            let snippet = read_error_snippet(resp).await;
            return Err(SdkError::Transport(format!(
                "Confluence attachment download returned HTTP {}: {snippet}",
                status.as_u16()
            )));
        }

        if let Some(len) = resp.content_length()
            && len > MAX_ATTACHMENT_BYTES as u64
        {
            return Err(SdkError::Transport(format!(
                "Confluence attachment exceeds max allowed size ({len} > {MAX_ATTACHMENT_BYTES} bytes)"
            )));
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|h| h.to_str().ok())
            .map(|s| s.split(';').next().unwrap_or(s).trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "application/octet-stream".to_owned());

        let mut bytes = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|err| SdkError::Transport(format!("failed reading Confluence attachment bytes: {err}")))?
        {
            if bytes.len().saturating_add(chunk.len()) > MAX_ATTACHMENT_BYTES {
                return Err(SdkError::Transport(format!(
                    "Confluence attachment exceeds max allowed size (> {MAX_ATTACHMENT_BYTES} bytes)"
                )));
            }
            bytes.extend_from_slice(&chunk);
        }

        Ok((content_type, bytes))
    }

    async fn build_pinned_client(
        &self,
        ctx: &PluginContext,
        target_url: &str,
    ) -> SdkResult<(reqwest::Client, ValidatedTarget)> {
        let target = ctx.ssrf_policy.validate_http_url_with_dns(target_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
        Ok((client, target))
    }
}

// ---------------------------------------------------------------------------
// Config, URL, Auth & Response Helpers
// ---------------------------------------------------------------------------

pub(crate) fn extract_config_and_secret(ctx: &PluginContext) -> SdkResult<(ConfluenceConfig, String)> {
    let mut cfg: ConfluenceConfig = serde_json::from_value(ctx.config.clone())
        .map_err(|err| SdkError::InvalidConfig(format!("invalid Confluence plugin config: {err}")))?;

    cfg.base_url = cfg.base_url.trim().trim_end_matches('/').to_owned();
    if cfg.base_url.is_empty() {
        return Err(SdkError::InvalidConfig(
            "Confluence base_url cannot be empty".to_owned(),
        ));
    }
    let parsed = Url::parse(&cfg.base_url)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid Confluence base_url '{}': {err}", cfg.base_url)))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(SdkError::InvalidConfig(format!(
            "Confluence base_url scheme '{}' must be http or https",
            parsed.scheme()
        )));
    }

    let secret = ctx
        .secrets
        .get("api_token")
        .or_else(|| ctx.secrets.get("token"))
        .or_else(|| ctx.secrets.get("password"))
        .unwrap_or_default()
        .trim()
        .to_owned();

    if cfg.auth_mode == ConfluenceAuthMode::BasicAuth {
        let user = cfg.username.as_deref().map(str::trim).unwrap_or("");
        if user.is_empty() {
            return Err(SdkError::InvalidConfig(
                "Confluence username is required when auth_mode is basic_auth".to_owned(),
            ));
        }
    }

    Ok((cfg, secret))
}

fn apply_auth(req: reqwest::RequestBuilder, cfg: &ConfluenceConfig, secret: &str) -> reqwest::RequestBuilder {
    let req = req.header(reqwest::header::ACCEPT, "application/json");
    if secret.is_empty() {
        return req;
    }
    match cfg.auth_mode {
        ConfluenceAuthMode::PatBearer => req.bearer_auth(secret),
        ConfluenceAuthMode::BasicAuth => {
            let username = cfg.username.as_deref().map(str::trim).unwrap_or_default();
            let encoded = STANDARD.encode(format!("{username}:{secret}"));
            req.header(reqwest::header::AUTHORIZATION, format!("Basic {encoded}"))
        }
    }
}

fn build_endpoint_url(base_url: &str, segments: &[&str], query: &[(&str, String)]) -> SdkResult<String> {
    let mut url = Url::parse(base_url)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid Confluence base_url '{base_url}': {err}")))?;
    {
        let mut path_mut = url.path_segments_mut().map_err(|_| {
            SdkError::InvalidConfig(format!(
                "Confluence base_url '{base_url}' does not support path segments"
            ))
        })?;
        path_mut.pop_if_empty();
        for seg in segments {
            path_mut.push(seg);
        }
    }
    if !query.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (k, v) in query {
            pairs.append_pair(k, v);
        }
    }
    Ok(url.to_string())
}

fn resolve_same_origin_url(base_url: &str, download_path_or_url: &str) -> SdkResult<String> {
    let raw = download_path_or_url.trim();
    if raw.is_empty() {
        return Err(SdkError::InvalidConfig(
            "attachment download path or URL cannot be empty".to_owned(),
        ));
    }
    if raw.chars().any(char::is_control) {
        return Err(SdkError::InvalidConfig(
            "attachment path contains control characters".to_owned(),
        ));
    }

    let base = Url::parse(base_url)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid Confluence base_url '{base_url}': {err}")))?;

    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let parsed =
            Url::parse(raw).map_err(|err| SdkError::InvalidConfig(format!("invalid attachment URL '{raw}': {err}")))?;
        let same_scheme = parsed.scheme().eq_ignore_ascii_case(base.scheme());
        let same_host = parsed
            .host_str()
            .zip(base.host_str())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
        let same_port = parsed.port_or_known_default() == base.port_or_known_default();
        if !same_scheme || !same_host || !same_port {
            let bad_host = parsed.host_str().unwrap_or("<unknown>").to_owned();
            return Err(SdkError::SsrfBlocked(
                bad_host,
                "attachment download URL must match the configured Confluence origin".to_owned(),
            ));
        }
        return Ok(parsed.to_string());
    }

    if raw.starts_with("//") || raw.contains("://") {
        return Err(SdkError::InvalidConfig(format!(
            "unsupported attachment URL scheme or protocol-relative path '{raw}'"
        )));
    }

    let base_path = base.path().trim_end_matches('/');
    let joined = if !base_path.is_empty() && raw.starts_with(&format!("{base_path}/")) {
        format!(
            "{}://{}{}{}",
            base.scheme(),
            base.host_str().unwrap_or_default(),
            base.port().map(|p| format!(":{p}")).unwrap_or_default(),
            raw
        )
    } else {
        format!("{}/{}", base_url.trim_end_matches('/'), raw.trim_start_matches('/'))
    };

    let parsed = Url::parse(&joined)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid resolved attachment URL '{joined}': {err}")))?;
    Ok(parsed.to_string())
}

fn normalize_cql_query(raw: &str) -> SdkResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SdkError::InvalidConfig("CQL search query cannot be empty".to_owned()));
    }
    let upper = trimmed.to_ascii_uppercase();
    let looks_like_cql = trimmed.contains('=')
        || trimmed.contains('~')
        || trimmed.contains('<')
        || trimmed.contains('>')
        || upper.contains(" AND ")
        || upper.contains(" OR ")
        || upper.contains(" IN ")
        || upper.contains(" NOT ")
        || upper.contains("ORDER BY");

    if looks_like_cql {
        Ok(trimmed.to_owned())
    } else {
        let escaped = trimmed.replace('\\', "\\\\").replace('"', "\\\"");
        Ok(format!(r#"title ~ "{escaped}" OR text ~ "{escaped}""#))
    }
}

async fn parse_json_response(resp: reqwest::Response, op: &str) -> SdkResult<Value> {
    let status = resp.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(SdkError::AuthFailed(format!(
            "Confluence {op} rejected credentials with HTTP {}",
            status.as_u16()
        )));
    }
    if status.as_u16() == 404 {
        return Err(SdkError::NotFound(format!("Confluence {op} returned HTTP 404")));
    }
    if !status.is_success() {
        let snippet = read_error_snippet(resp).await;
        return Err(SdkError::Transport(format!(
            "Confluence {op} returned HTTP {}: {snippet}",
            status.as_u16()
        )));
    }
    resp.json()
        .await
        .map_err(|err| SdkError::Transport(format!("invalid JSON from Confluence {op}: {err}")))
}

async fn read_error_snippet(resp: reqwest::Response) -> String {
    resp.text()
        .await
        .map(|s| s.chars().take(240).collect())
        .unwrap_or_else(|_| "<unreadable response>".to_owned())
}

fn json_results(body: &Value) -> Vec<Value> {
    body.get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Servers may cap `limit` below what was asked, so an explicit next link counts as much as a full slice.
fn next_start(body: &Value, start: usize, received: usize, limit: usize) -> Option<usize> {
    if received == 0 {
        return None;
    }
    let has_next_link = body
        .get("_links")
        .and_then(|l| l.get("next"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    (has_next_link || received >= limit).then_some(start + received)
}

fn parse_user(value: &Value) -> ConfluenceUser {
    let field = |name: &str| {
        value
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    ConfluenceUser {
        user_key: field("userKey").or_else(|| field("accountId")),
        username: field("username"),
        display_name: field("displayName").or_else(|| field("publicName")),
        email: field("email"),
    }
}

fn parse_attachment(page_id: &str, att: &Value) -> Option<ConfluenceAttachmentRef> {
    let title = att.get("title").and_then(Value::as_str)?.trim().to_owned();
    let media_type = att
        .get("metadata")
        .and_then(|m| m.get("mediaType"))
        .and_then(Value::as_str)
        .or_else(|| {
            att.get("extensions")
                .and_then(|e| e.get("mediaType"))
                .and_then(Value::as_str)
        })
        .unwrap_or("application/octet-stream")
        .to_owned();
    let download_path = att
        .get("_links")
        .and_then(|l| l.get("download"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("/download/attachments/{page_id}/{title}"));
    Some(ConfluenceAttachmentRef {
        title,
        media_type,
        download_path,
    })
}

fn parse_comment(item: &Value) -> Option<ConfluenceComment> {
    let text = |path: &str| item.pointer(path).and_then(Value::as_str).map(str::to_owned);
    Some(ConfluenceComment {
        id: extract_content_id(item)?,
        parent_id: item
            .get("ancestors")
            .and_then(Value::as_array)
            .and_then(|arr| arr.last())
            .and_then(extract_content_id),
        author: item
            .pointer("/history/createdBy")
            .or_else(|| item.pointer("/version/by"))
            .map(parse_user),
        created_at_iso: text("/history/createdDate").or_else(|| text("/version/when")),
        storage_xhtml: text("/body/storage/value").unwrap_or_default(),
        quoted_text: text("/extensions/inlineProperties/originalSelection").filter(|s| !s.trim().is_empty()),
        is_resolved: text("/extensions/resolution/status").is_some_and(|s| s.eq_ignore_ascii_case("resolved")),
    })
}

fn extract_content_id(item: &Value) -> Option<String> {
    if let Some(id_str) = item.get("id").and_then(Value::as_str) {
        let trimmed = id_str.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    if let Some(id_num) = item.get("id").and_then(Value::as_u64) {
        return Some(id_num.to_string());
    }
    item.get("content")
        .and_then(|c| c.get("id"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn extract_space_key(item: &Value) -> Option<String> {
    item.get("space")
        .and_then(|s| s.get("key"))
        .and_then(Value::as_str)
        .or_else(|| {
            item.get("resultGlobalContainer")
                .and_then(|c| c.get("displayUrl"))
                .and_then(Value::as_str)
                .and_then(|u| u.trim_start_matches('/').split('/').nth(1))
        })
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn extract_updated_at(item: &Value) -> Option<String> {
    item.get("version")
        .and_then(|v| v.get("when"))
        .and_then(Value::as_str)
        .or_else(|| {
            item.get("history")
                .and_then(|h| h.get("lastUpdated"))
                .and_then(|u| u.get("when"))
                .and_then(Value::as_str)
        })
        .map(str::to_owned)
}

fn resolve_webui_url(base_url: &str, item: &Value, fallback_path: &str) -> String {
    let links = item.get("_links");
    let webui = links.and_then(|l| l.get("webui")).and_then(Value::as_str);
    let base_from_api = links.and_then(|l| l.get("base")).and_then(Value::as_str);

    if let Some(path) = webui.map(str::trim).filter(|s| !s.is_empty()) {
        if path.starts_with("http://") || path.starts_with("https://") {
            return path.to_owned();
        }
        let chosen_base = base_from_api
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(base_url)
            .trim_end_matches('/');
        return format!("{chosen_base}/{}", path.trim_start_matches('/'));
    }

    format!(
        "{}/{}",
        base_url.trim_end_matches('/'),
        fallback_path.trim_start_matches('/')
    )
}

fn parse_page_detail(base_url: &str, item: &Value) -> ConfluencePageDetail {
    let id = extract_content_id(item).unwrap_or_default();
    let space_key = extract_space_key(item).unwrap_or_default();
    let title = item
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Untitled")
        .to_owned();
    let url = resolve_webui_url(base_url, item, &format!("/pages/viewpage.action?pageId={id}"));
    let version = item
        .get("version")
        .and_then(|v| v.get("number"))
        .and_then(Value::as_i64)
        .unwrap_or(1);
    let storage_xhtml = item
        .get("body")
        .and_then(|b| b.get("storage"))
        .and_then(|s| s.get("value"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let view_html = item
        .get("body")
        .and_then(|b| b.get("view"))
        .and_then(|v| v.get("value"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let updated_at_iso = extract_updated_at(item);
    let parent_id = item
        .get("ancestors")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last())
        .and_then(extract_content_id);

    let attachments = item
        .get("children")
        .and_then(|c| c.get("attachment"))
        .and_then(|a| a.get("results"))
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(|att| parse_attachment(&id, att)).collect())
        .unwrap_or_default();

    ConfluencePageDetail {
        id,
        space_key,
        title,
        url,
        version,
        storage_xhtml,
        view_html,
        updated_at_iso,
        parent_id,
        attachments,
        ancestor_ids: item
            .get("ancestors")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(extract_content_id).collect())
            .unwrap_or_default(),
        labels: item
            .pointer("/metadata/labels/results")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|l| l.get("name").and_then(Value::as_str))
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        author: item.pointer("/history/createdBy").map(parse_user),
        created_at_iso: item
            .pointer("/history/createdDate")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}
