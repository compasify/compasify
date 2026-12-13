use std::str::FromStr;
use std::time::Instant;

use async_trait::async_trait;
use integration_sdk::{
    AutomationActionDescriptor, AutomationActionResult, ChatDeliveryReceipt, ChatMessageInput, ChatProvider,
    ChatSlashCommandInput, ChatSlashCommandResponse, ChatUnfurlIssue, HealthStatus, IntegrationPlugin, PluginCategory,
    PluginContext, PluginDescriptor, PluginHealthState, SdkError, SdkResult, SelfHostedHttpClient,
};
use serde_json::{Value, json};

use crate::formatters::{format_command_response, format_notification_payload, format_unfurl_payload};
use crate::parsers::parse_jira_command_text;
use crate::types::{ChatCommandAction, ChatNotificationPayload, ChatPlatform, SlackUserProfile};

/// Canonical M6/M7 plugin identifier for ChatOps.
pub const CHATOPS_PLUGIN_ID: &str = "slack-chatops";

/// Multi-platform ChatOps integration plugin supporting Slack, Microsoft Teams, Mattermost, and Discord.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChatOpsPlugin;

impl ChatOpsPlugin {
    /// Creates a new [`ChatOpsPlugin`] instance.
    pub fn new() -> Self {
        Self
    }

    /// Sends a structured [`ChatNotificationPayload`] to `channel` using the configured platform,
    /// SSRF policy, and custom CA TLS settings from `ctx`.
    pub async fn send_notification(
        &self,
        ctx: &PluginContext,
        channel: &str,
        payload: &ChatNotificationPayload,
    ) -> SdkResult<ChatDeliveryReceipt> {
        let platform = resolve_platform(&ctx.config, None)?;
        let body = format_notification_payload(platform, channel, payload);
        deliver_platform_payload(ctx, platform, channel, body).await
    }

    /// Queries Slack's `users.info` API using `bot_token` (and optional `api_base_url`) to assist
    /// verified account linking via confirmed email address.
    pub async fn fetch_slack_user_profile(
        &self,
        ctx: &PluginContext,
        external_user_id: &str,
    ) -> SdkResult<SlackUserProfile> {
        let user_id = external_user_id.trim();
        if user_id.is_empty() {
            return Err(SdkError::InvalidConfig(
                "Slack external_user_id cannot be empty".to_owned(),
            ));
        }

        let bot_token = ctx
            .secrets
            .get("bot_token")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| SdkError::AuthFailed("Slack bot_token is required for users.info lookup".to_owned()))?;

        let base_url = ctx
            .config
            .get("api_base_url")
            .and_then(Value::as_str)
            .map(|s| s.trim().trim_end_matches('/').to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "https://slack.com/api".to_owned());

        let mut parsed = url::Url::parse(&format!("{base_url}/users.info"))
            .map_err(|err| SdkError::InvalidConfig(format!("invalid Slack api_base_url: {err}")))?;
        parsed.query_pairs_mut().append_pair("user", user_id);
        let endpoint_url = parsed.to_string();

        let target = ctx.ssrf_policy.validate_http_url_with_dns(&endpoint_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;

        let resp = client
            .get(&endpoint_url)
            .bearer_auth(bot_token)
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("Slack users.info request failed: {err}")))?;

        let status = resp.status();
        let json_body: Value = resp
            .json()
            .await
            .map_err(|err| SdkError::Transport(format!("invalid Slack users.info response JSON: {err}")))?;

        if !status.is_success() {
            return Err(SdkError::Transport(format!(
                "Slack users.info returned HTTP {}",
                status.as_u16()
            )));
        }

        if !json_body.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let err_code = json_body
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown_error");
            return Err(SdkError::AuthFailed(format!("Slack users.info error: {err_code}")));
        }

        let user = json_body.get("user").unwrap_or(&Value::Null);
        let profile = user.get("profile").unwrap_or(&Value::Null);
        let email = profile
            .get("email")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let email_verified = user
            .get("is_email_confirmed")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| email.is_some());

        Ok(SlackUserProfile {
            external_user_id: user.get("id").and_then(Value::as_str).unwrap_or(user_id).to_owned(),
            workspace_id: user.get("team_id").and_then(Value::as_str).map(str::to_owned),
            email,
            email_verified,
            display_name: profile
                .get("display_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            real_name: profile
                .get("real_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        })
    }
}

#[async_trait]
impl IntegrationPlugin for ChatOpsPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: CHATOPS_PLUGIN_ID.to_owned(),
            name: "Slack / ChatOps".to_owned(),
            category: PluginCategory::ChatOps,
            version: "1.0.0".to_owned(),
            description: "Post issue notifications, link unfurls, slash commands, interactive actions, and automation alerts to Slack, Microsoft Teams, Mattermost, or Discord.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "platform": {
                        "type": "string",
                        "enum": ["slack", "ms_teams", "mattermost", "discord"],
                        "default": "slack",
                        "title": "Chat Platform"
                    },
                    "default_channel": { "type": "string", "default": "#engineering" },
                    "webhook_url": { "type": "string", "title": "Incoming Webhook URL" },
                    "api_base_url": { "type": "string", "title": "API Base URL (optional)" },
                    "public_key_hex": { "type": "string", "title": "Discord Ed25519 Public Key (hex)" }
                }
            }),
            secret_fields: vec![
                "bot_token".to_owned(),
                "webhook_url".to_owned(),
                "signing_secret".to_owned(),
            ],
            ui_slots: vec![],
            automation_actions: vec![
                AutomationActionDescriptor {
                    action_id: "send_chat_message".to_owned(),
                    plugin_id: CHATOPS_PLUGIN_ID.to_owned(),
                    label: "ChatOps: Send Chat Message".to_owned(),
                    description: "Sends a formatted rich message to Slack, Microsoft Teams, Mattermost, or Discord.".to_owned(),
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "platform": { "type": "string", "enum": ["slack", "ms_teams", "mattermost", "discord"] },
                            "channel": { "type": "string" },
                            "title": { "type": "string" },
                            "text": { "type": "string" },
                            "url": { "type": "string" },
                            "issue_key": { "type": "string" },
                            "issue_url": { "type": "string" }
                        }
                    }),
                },
                AutomationActionDescriptor {
                    action_id: "send_channel_message".to_owned(),
                    plugin_id: CHATOPS_PLUGIN_ID.to_owned(),
                    label: "ChatOps: Send Channel Message".to_owned(),
                    description: "Legacy alias for sending a formatted ChatOps channel message.".to_owned(),
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "channel": { "type": "string" },
                            "text": { "type": "string" },
                            "url": { "type": "string" }
                        }
                    }),
                },
            ],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        let probe_url = ctx
            .config
            .get("webhook_url")
            .and_then(Value::as_str)
            .or_else(|| ctx.config.get("api_base_url").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let Some(raw_url) = probe_url else {
            return Ok(HealthStatus::new(
                PluginHealthState::Healthy,
                Some("ChatOps plugin ready".to_owned()),
                Some(0),
            ));
        };

        let target = ctx.ssrf_policy.validate_http_url_with_dns(raw_url).await?;
        let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;
        let started = Instant::now();
        let mut req = client.get(raw_url);
        if let Some(token) = ctx.secrets.get("bot_token").map(str::trim).filter(|s| !s.is_empty()) {
            req = req.bearer_auth(token);
        }
        let resp = req
            .send()
            .await
            .map_err(|err| SdkError::Transport(format!("ChatOps health check failed: {err}")))?;
        let latency_ms = started.elapsed().as_millis() as u64;

        let state = if resp.status().is_success() || resp.status().is_redirection() {
            PluginHealthState::Healthy
        } else {
            PluginHealthState::Degraded
        };

        Ok(HealthStatus::new(
            state,
            Some(format!("HTTP {} from {}", resp.status().as_u16(), target.host)),
            Some(latency_ms),
        ))
    }

    async fn execute_automation_action(
        &self,
        ctx: &PluginContext,
        action_id: &str,
        payload: Value,
    ) -> SdkResult<AutomationActionResult> {
        if action_id != "send_chat_message" && action_id != "send_channel_message" {
            return Err(SdkError::UnsupportedAction {
                plugin_id: CHATOPS_PLUGIN_ID.to_owned(),
                action_id: action_id.to_owned(),
            });
        }

        let platform = resolve_platform(&ctx.config, payload.get("platform").and_then(Value::as_str))?;
        if has_bot_token(ctx) && platform != resolve_platform(&ctx.config, None)? {
            return Err(SdkError::InvalidConfig(
                "Chat platform is not approved for this bot token".to_owned(),
            ));
        }
        let channel = payload
            .get("channel")
            .and_then(Value::as_str)
            .or_else(|| ctx.config.get("default_channel").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("#general")
            .to_owned();
        let text = payload
            .get("text")
            .and_then(Value::as_str)
            .or_else(|| payload.get("message").and_then(Value::as_str))
            .unwrap_or("Compasify automation notification")
            .to_owned();

        let title = payload
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Compasify Notification")
            .to_owned();

        let notif = ChatNotificationPayload {
            event_type: payload
                .get("event_type")
                .and_then(Value::as_str)
                .unwrap_or("automation")
                .to_owned(),
            title,
            body: text.clone(),
            issue_key: opt_json_str(&payload, "issue_key"),
            issue_url: opt_json_str(&payload, "issue_url"),
            status: opt_json_str(&payload, "status"),
            priority: opt_json_str(&payload, "priority"),
            assignee: opt_json_str(&payload, "assignee"),
            actor: opt_json_str(&payload, "actor"),
            color: opt_json_str(&payload, "color"),
        };
        let formatted_body = format_notification_payload(platform, &channel, &notif);

        let explicit_url = payload
            .get("url")
            .and_then(Value::as_str)
            .or_else(|| payload.get("webhook_url").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let target_endpoint = match explicit_url {
            Some(url) if has_bot_token(ctx) && configured_webhook(ctx).is_none() => {
                let configured = resolve_delivery_endpoint(ctx, platform, &channel)?;
                ctx.ssrf_policy
                    .require_approved_http_endpoint(url, configured.as_ref().map(|(endpoint, _)| endpoint.as_str()))?;
                configured
            }
            Some(url) => Some((url.to_owned(), false)),
            None => resolve_delivery_endpoint(ctx, platform, &channel)?,
        };

        if let Some((endpoint_url, is_api_endpoint)) = target_endpoint {
            let receipt =
                post_json_to_endpoint(ctx, platform, &endpoint_url, is_api_endpoint, &channel, &formatted_body).await?;
            return Ok(AutomationActionResult {
                status: "success".to_owned(),
                detail: format!(
                    "Posted {} message to {} ({})",
                    platform.display_name(),
                    channel,
                    receipt.message_id
                ),
                output: json!({
                    "platform": platform.as_str(),
                    "channel": channel,
                    "message_id": receipt.message_id,
                    "delivered_at_iso": receipt.delivered_at_iso,
                }),
            });
        }

        if has_bot_token(ctx) {
            return Err(SdkError::InvalidConfig(
                "Configure an approved ChatOps endpoint for this bot token".to_owned(),
            ));
        }
        Ok(AutomationActionResult {
            status: "success".to_owned(),
            detail: format!("Queued ChatOps message for {channel}"),
            output: json!({
                "platform": platform.as_str(),
                "channel": channel,
                "text": text,
                "payload": formatted_body,
            }),
        })
    }
}

#[async_trait]
impl ChatProvider for ChatOpsPlugin {
    async fn send_message(&self, ctx: &PluginContext, input: ChatMessageInput) -> SdkResult<ChatDeliveryReceipt> {
        let platform = resolve_platform(&ctx.config, None)?;
        let channel = input.channel.trim();

        let body = if let Some(blocks) = input.blocks {
            build_custom_blocks_payload(platform, channel, &input.text, input.thread_ts.as_deref(), blocks)
        } else {
            let notif = ChatNotificationPayload {
                event_type: "message".to_owned(),
                title: String::new(),
                body: input.text.clone(),
                issue_key: None,
                issue_url: None,
                status: None,
                priority: None,
                assignee: None,
                actor: None,
                color: None,
            };
            let mut formatted = format_notification_payload(platform, channel, &notif);
            if let Some(ts) = input.thread_ts.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                match platform {
                    ChatPlatform::Slack => {
                        formatted["thread_ts"] = Value::String(ts.to_owned());
                    }
                    ChatPlatform::Mattermost => {
                        formatted["root_id"] = Value::String(ts.to_owned());
                    }
                    ChatPlatform::MsTeams | ChatPlatform::Discord => {}
                }
            }
            formatted
        };

        deliver_platform_payload(ctx, platform, channel, body).await
    }

    async fn unfurl_issue(&self, ctx: &PluginContext, issue: ChatUnfurlIssue) -> SdkResult<Value> {
        let platform = resolve_platform(&ctx.config, None)?;
        Ok(format_unfurl_payload(platform, &issue))
    }

    async fn handle_slash_command(
        &self,
        ctx: &PluginContext,
        input: ChatSlashCommandInput,
    ) -> SdkResult<ChatSlashCommandResponse> {
        let platform = resolve_platform(&ctx.config, None)?;
        match parse_jira_command_text(&input.text) {
            Ok(ChatCommandAction::Create { project_key, summary }) => {
                let msg = format!("Ready to create issue in project {project_key}: \"{summary}\"");
                let blocks = format_command_response(platform, true, "Create Compasify Issue", &[], &msg);
                Ok(ChatSlashCommandResponse {
                    ephemeral: true,
                    text: msg,
                    blocks: Some(blocks),
                })
            }
            Ok(ChatCommandAction::Search { query }) => {
                let msg = format!("Searching Compasify issues for \"{query}\"");
                let blocks = format_command_response(platform, true, "Search Results", &[], &msg);
                Ok(ChatSlashCommandResponse {
                    ephemeral: true,
                    text: msg,
                    blocks: Some(blocks),
                })
            }
            Ok(ChatCommandAction::Mine) => {
                let msg = format!("Fetching open issues assigned to chat user {}", input.user_id);
                let blocks = format_command_response(platform, true, "My Open Issues", &[], &msg);
                Ok(ChatSlashCommandResponse {
                    ephemeral: true,
                    text: msg,
                    blocks: Some(blocks),
                })
            }
            Ok(ChatCommandAction::Link) => {
                let msg = "Use the Compasify account link URL in your profile settings to verify this chat account."
                    .to_owned();
                let blocks = format_command_response(platform, true, "Link Compasify Account", &[], &msg);
                Ok(ChatSlashCommandResponse {
                    ephemeral: true,
                    text: msg,
                    blocks: Some(blocks),
                })
            }
            Ok(ChatCommandAction::Help) => {
                let msg = help_text();
                let blocks = format_command_response(platform, true, "Compasify Slash Commands", &[], &msg);
                Ok(ChatSlashCommandResponse {
                    ephemeral: true,
                    text: msg,
                    blocks: Some(blocks),
                })
            }
            Err(err) => {
                let msg = format!("{err}\n{}", help_text());
                let blocks = format_command_response(platform, true, "Compasify Command Usage", &[], &msg);
                Ok(ChatSlashCommandResponse {
                    ephemeral: true,
                    text: msg,
                    blocks: Some(blocks),
                })
            }
        }
    }
}

fn help_text() -> String {
    [
        "Available commands:",
        "• `/jira create <PROJ> <summary>` — Create a new issue",
        "• `/jira search <query>` — Search issues",
        "• `/jira mine` — List issues assigned to you",
        "• `/jira link` — Link your chat account to Compasify",
        "• `/jira help` — Show this help message",
    ]
    .join("\n")
}

fn resolve_platform(config: &Value, override_platform: Option<&str>) -> SdkResult<ChatPlatform> {
    if let Some(raw) = override_platform.map(str::trim).filter(|s| !s.is_empty()) {
        return ChatPlatform::from_str(raw);
    }
    if let Some(raw) = config
        .get("platform")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return ChatPlatform::from_str(raw);
    }
    Ok(ChatPlatform::Slack)
}

fn resolve_delivery_endpoint(
    ctx: &PluginContext,
    platform: ChatPlatform,
    channel: &str,
) -> SdkResult<Option<(String, bool)>> {
    if let Some(webhook) = configured_webhook(ctx) {
        return Ok(Some((webhook.to_owned(), false)));
    }

    let Some(base_url) = ctx
        .config
        .get("api_base_url")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_end_matches('/').to_owned())
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    if has_bot_token(ctx) {
        ctx.ssrf_policy
            .require_approved_http_endpoint(&base_url, Some(&base_url))?;
        if platform != ChatPlatform::MsTeams && base_url.contains('?') {
            return Err(SdkError::InvalidConfig(
                "Chat API base URL cannot contain a query".to_owned(),
            ));
        }
    }

    let endpoint = match platform {
        ChatPlatform::Slack => format!("{base_url}/chat.postMessage"),
        ChatPlatform::Mattermost => format!("{base_url}/api/v4/posts"),
        ChatPlatform::Discord => {
            let clean_channel = channel.trim();
            if clean_channel.is_empty()
                || has_bot_token(ctx) && !clean_channel.bytes().all(|byte| byte.is_ascii_digit())
            {
                return Err(SdkError::InvalidConfig(
                    "Discord channel ID is required when using api_base_url".to_owned(),
                ));
            }
            format!("{base_url}/channels/{clean_channel}/messages")
        }
        ChatPlatform::MsTeams => base_url,
    };

    Ok(Some((endpoint, true)))
}

fn configured_webhook(ctx: &PluginContext) -> Option<&str> {
    ctx.secrets
        .get("webhook_url")
        .or_else(|| ctx.config.get("webhook_url").and_then(Value::as_str))
        .map(str::trim)
        .filter(|url| !url.is_empty())
}

fn has_bot_token(ctx: &PluginContext) -> bool {
    ctx.secrets
        .get("bot_token")
        .is_some_and(|token| !token.trim().is_empty())
}

async fn deliver_platform_payload(
    ctx: &PluginContext,
    platform: ChatPlatform,
    channel: &str,
    body: Value,
) -> SdkResult<ChatDeliveryReceipt> {
    let Some((endpoint_url, is_api_endpoint)) = resolve_delivery_endpoint(ctx, platform, channel)? else {
        return Err(SdkError::InvalidConfig(
            "ChatOps webhook_url or api_base_url must be configured".to_owned(),
        ));
    };

    post_json_to_endpoint(ctx, platform, &endpoint_url, is_api_endpoint, channel, &body).await
}

async fn post_json_to_endpoint(
    ctx: &PluginContext,
    platform: ChatPlatform,
    endpoint_url: &str,
    is_api_endpoint: bool,
    channel: &str,
    body: &Value,
) -> SdkResult<ChatDeliveryReceipt> {
    if has_bot_token(ctx) && !is_api_endpoint {
        ctx.ssrf_policy
            .require_approved_http_endpoint(endpoint_url, configured_webhook(ctx))?;
    }
    let target = ctx.ssrf_policy.validate_http_url_with_dns(endpoint_url).await?;
    let client = SelfHostedHttpClient::build_client(&ctx.tls, Some(&target))?;

    let mut outbound_body = body.clone();
    if is_api_endpoint && platform == ChatPlatform::Mattermost {
        // Mattermost /api/v4/posts uses `channel_id` and `message` (with optional `props.attachments`).
        let attachments = outbound_body.get("attachments").cloned();
        let text = outbound_body
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let mut mm = json!({
            "channel_id": channel,
            "message": text,
        });
        if let Some(atts) = attachments {
            mm["props"] = json!({ "attachments": atts });
        }
        outbound_body = mm;
    }

    let mut req = client.post(&target.url).json(&outbound_body);
    if let Some(token) = ctx.secrets.get("bot_token").map(str::trim).filter(|s| !s.is_empty()) {
        if platform == ChatPlatform::Discord && is_api_endpoint {
            let header_val = if token.starts_with("Bot ") || token.starts_with("Bearer ") {
                token.to_owned()
            } else {
                format!("Bot {token}")
            };
            req = req.header("Authorization", header_val);
        } else {
            req = req.bearer_auth(token);
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("ChatOps delivery to {} failed: {err}", target.host)))?;

    let status = resp.status();
    let resp_text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(SdkError::Transport(format!(
            "ChatOps endpoint {} returned HTTP {}",
            target.host,
            status.as_u16()
        )));
    }

    let parsed_json = serde_json::from_str::<Value>(&resp_text).ok();
    if platform == ChatPlatform::Slack
        && is_api_endpoint
        && parsed_json.as_ref().and_then(|v| v.get("ok")).and_then(Value::as_bool) == Some(false)
    {
        let err_code = parsed_json
            .as_ref()
            .and_then(|v| v.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("unknown_error");
        return Err(SdkError::Transport(format!("Slack API returned error: {err_code}")));
    }

    let message_id = parsed_json
        .as_ref()
        .and_then(|v| {
            v.get("ts")
                .or_else(|| v.get("id"))
                .or_else(|| v.get("message_id"))
                .and_then(Value::as_str)
        })
        .map(str::to_owned)
        .unwrap_or_else(|| format!("chat-{}", jiff::Timestamp::now().as_millisecond()));

    Ok(ChatDeliveryReceipt {
        message_id,
        channel: channel.to_owned(),
        delivered_at_iso: jiff::Timestamp::now().to_string(),
    })
}

fn build_custom_blocks_payload(
    platform: ChatPlatform,
    channel: &str,
    text: &str,
    thread_ts: Option<&str>,
    blocks: Value,
) -> Value {
    match platform {
        ChatPlatform::Slack => {
            let mut payload = if blocks.is_array() {
                json!({
                    "text": text,
                    "blocks": blocks,
                })
            } else {
                blocks
            };
            if !channel.is_empty() && payload.get("channel").is_none() {
                payload["channel"] = Value::String(channel.to_owned());
            }
            if payload.get("text").is_none() {
                payload["text"] = Value::String(text.to_owned());
            }
            if let Some(ts) = thread_ts.map(str::trim).filter(|s| !s.is_empty()) {
                payload["thread_ts"] = Value::String(ts.to_owned());
            }
            payload
        }
        ChatPlatform::Mattermost => {
            let mut payload = if blocks.is_array() {
                json!({
                    "text": text,
                    "attachments": blocks,
                })
            } else {
                blocks
            };
            if !channel.is_empty() && payload.get("channel").is_none() {
                payload["channel"] = Value::String(channel.to_owned());
            }
            if let Some(ts) = thread_ts.map(str::trim).filter(|s| !s.is_empty()) {
                payload["root_id"] = Value::String(ts.to_owned());
            }
            payload
        }
        ChatPlatform::MsTeams | ChatPlatform::Discord => {
            if blocks.is_object() {
                blocks
            } else {
                json!({ "content": text, "blocks": blocks })
            }
        }
    }
}

fn opt_json_str(val: &Value, key: &str) -> Option<String> {
    val.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
