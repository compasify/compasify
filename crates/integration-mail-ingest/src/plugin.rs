use async_trait::async_trait;
use integration_sdk::{
    HealthStatus, IngestedEmail, IntegrationPlugin, MailIngestProvider, PluginCategory, PluginContext,
    PluginDescriptor, PluginHealthState, SdkResult,
};
use serde_json::{Value, json};

use crate::imap::ImapClient;
use crate::types::{ImapConfig, ParsedEmailDetail};
use crate::webhook::parse_inbound_mail_webhook;

/// Enterprise Email-to-Issue ingestion & Smart Link plugin (`id = "email-ingest"`).
#[derive(Debug, Clone, Copy, Default)]
pub struct MailIngestPlugin;

impl MailIngestPlugin {
    /// Creates a new [`MailIngestPlugin`].
    pub fn new() -> Self {
        Self
    }

    /// Polls the configured IMAP mailbox and returns full [`ParsedEmailDetail`] records
    /// including threading headers (`In-Reply-To`, `References`), stripped reply text,
    /// `[KEY-123]` subject hints, and extracted binary attachments.
    pub async fn poll_mailbox_detailed(
        &self,
        ctx: &PluginContext,
        max_messages: usize,
    ) -> SdkResult<Vec<ParsedEmailDetail>> {
        let cfg = ImapConfig::from_plugin_context(ctx)?;
        ImapClient::new()
            .fetch_unseen(&cfg, &ctx.ssrf_policy, &ctx.tls, max_messages)
            .await
    }

    /// Marks the specified IMAP message UIDs as `\Seen` when `cfg.mark_seen` is enabled.
    pub async fn mark_messages_seen(&self, ctx: &PluginContext, uids: &[u32]) -> SdkResult<()> {
        if uids.is_empty() {
            return Ok(());
        }
        let cfg = ImapConfig::from_plugin_context(ctx)?;
        if !cfg.mark_seen {
            return Ok(());
        }
        ImapClient::new()
            .mark_seen(&cfg, &ctx.ssrf_policy, &ctx.tls, uids)
            .await
    }

    /// Normalizes an inbound mail webhook (Mailgun, SendGrid, Postmark, Generic JSON, or raw `.eml`)
    /// into a full [`ParsedEmailDetail`].
    pub async fn parse_inbound_webhook_detailed(
        &self,
        _ctx: &PluginContext,
        headers: &[(String, String)],
        body: &[u8],
    ) -> SdkResult<ParsedEmailDetail> {
        parse_inbound_mail_webhook(headers, body)
    }
}

#[async_trait]
impl IntegrationPlugin for MailIngestPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: "email-ingest".to_owned(),
            name: "Email-to-Issue Ingestion".to_owned(),
            category: PluginCategory::Email,
            version: "1.0.0".to_owned(),
            description: "Convert inbound support emails via pure-Rust TLS IMAP or webhooks into Compasify issues and threaded comments.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "properties": {
                    "imap_host": { "type": "string", "title": "IMAP Host" },
                    "imap_port": { "type": "integer", "default": 993 },
                    "imap_tls_mode": {
                        "type": "string",
                        "enum": ["implicit_tls", "start_tls", "plain"],
                        "default": "implicit_tls"
                    },
                    "imap_username": { "type": "string", "title": "IMAP Username" },
                    "imap_mailbox": { "type": "string", "default": "INBOX" },
                    "target_project_key": { "type": "string" },
                    "ingest_address": { "type": "string" },
                    "mark_seen": { "type": "boolean", "default": true }
                }
            }),
            secret_fields: vec!["imap_password".to_owned(), "webhook_secret".to_owned()],
            ui_slots: vec![],
            automation_actions: vec![],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        let has_host = ctx
            .config
            .get("imap_host")
            .or_else(|| ctx.config.get("host"))
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());

        if !has_host {
            return Ok(HealthStatus::new(
                PluginHealthState::Healthy,
                Some("Email ingestion configuration valid (webhook mode)".to_owned()),
                Some(0),
            ));
        }

        let cfg = ImapConfig::from_plugin_context(ctx)?;
        let report = ImapClient::new()
            .test_connection(&cfg, &ctx.ssrf_policy, &ctx.tls)
            .await?;

        if report.authenticated {
            Ok(HealthStatus::new(
                PluginHealthState::Healthy,
                Some(report.message),
                Some(report.latency_ms),
            ))
        } else {
            Ok(HealthStatus::new(
                PluginHealthState::Unhealthy,
                Some(report.message),
                Some(report.latency_ms),
            ))
        }
    }
}

#[async_trait]
impl MailIngestProvider for MailIngestPlugin {
    async fn poll_mailbox(&self, ctx: &PluginContext, max_messages: usize) -> SdkResult<Vec<IngestedEmail>> {
        let detailed = self.poll_mailbox_detailed(ctx, max_messages).await?;
        Ok(detailed.into_iter().map(|d| d.into_ingested_email()).collect())
    }

    async fn parse_inbound_webhook(
        &self,
        ctx: &PluginContext,
        headers: &[(String, String)],
        body: &[u8],
    ) -> SdkResult<IngestedEmail> {
        let detailed = self.parse_inbound_webhook_detailed(ctx, headers, body).await?;
        Ok(detailed.into_ingested_email())
    }
}
