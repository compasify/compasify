use std::fmt;

use integration_sdk::{IngestedEmail, PluginContext, SdkError, SdkResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Transport security mode for IMAP mailbox connections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailTlsMode {
    #[default]
    #[serde(alias = "implicit", alias = "tls", alias = "ssl", alias = "imaps")]
    ImplicitTls,
    #[serde(alias = "starttls")]
    StartTls,
    #[serde(alias = "none")]
    Plain,
}

impl MailTlsMode {
    /// Returns the standard TCP port for this IMAP transport mode.
    pub fn default_port(self) -> u16 {
        match self {
            Self::ImplicitTls => 993,
            Self::StartTls | Self::Plain => 143,
        }
    }

    /// Parses a string representation of an IMAP TLS mode.
    pub fn parse(raw: &str) -> SdkResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "implicit_tls" | "implicittls" | "implicit" | "tls" | "ssl" | "imaps" => Ok(Self::ImplicitTls),
            "start_tls" | "starttls" => Ok(Self::StartTls),
            "plain" | "none" | "unencrypted" => Ok(Self::Plain),
            other => Err(SdkError::InvalidConfig(format!(
                "unsupported IMAP TLS mode '{other}'; expected implicit_tls, start_tls, or plain"
            ))),
        }
    }
}

/// Configuration for polling an IMAP mailbox.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImapConfig {
    pub host: String,
    pub port: u16,
    pub tls_mode: MailTlsMode,
    pub username: String,
    pub password: String,
    pub mailbox: String,
    pub mark_seen: bool,
}

impl fmt::Debug for ImapConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImapConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("tls_mode", &self.tls_mode)
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("mailbox", &self.mailbox)
            .field("mark_seen", &self.mark_seen)
            .finish()
    }
}

impl ImapConfig {
    /// Builds an [`ImapConfig`] from a [`PluginContext`], reading non-secret fields from
    /// `ctx.config` and credentials from `ctx.secrets`.
    pub fn from_plugin_context(ctx: &PluginContext) -> SdkResult<Self> {
        let host = config_str(&ctx.config, &["imap_host", "host"])
            .ok_or_else(|| SdkError::InvalidConfig("missing required 'imap_host'".to_owned()))?;

        let tls_mode = match config_str(&ctx.config, &["imap_tls_mode", "tls_mode"]) {
            Some(raw) => MailTlsMode::parse(&raw)?,
            None => MailTlsMode::ImplicitTls,
        };

        let port = config_u16(&ctx.config, &["imap_port", "port"]).unwrap_or_else(|| tls_mode.default_port());
        if port == 0 {
            return Err(SdkError::InvalidConfig("IMAP port cannot be 0".to_owned()));
        }

        let username = config_str(&ctx.config, &["imap_username", "username"])
            .ok_or_else(|| SdkError::InvalidConfig("missing required 'imap_username'".to_owned()))?;

        let password = ctx
            .secrets
            .get("imap_password")
            .or_else(|| ctx.secrets.get("password"))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| SdkError::InvalidConfig("missing required 'imap_password' secret".to_owned()))?
            .to_owned();

        let mailbox = config_str(&ctx.config, &["imap_mailbox", "mailbox"]).unwrap_or_else(|| "INBOX".to_owned());
        let mark_seen = ctx.config.get("mark_seen").and_then(Value::as_bool).unwrap_or(true);

        Ok(Self {
            host,
            port,
            tls_mode,
            username,
            password,
            mailbox,
            mark_seen,
        })
    }
}

fn config_str(config: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(val) = config
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(val.to_owned());
        }
    }
    None
}

fn config_u16(config: &Value, keys: &[&str]) -> Option<u16> {
    for key in keys {
        if let Some(v) = config.get(*key) {
            if let Some(n) = v.as_u64().and_then(|n| u16::try_from(n).ok()) {
                return Some(n);
            }
            if let Some(s) = v.as_str()
                && let Ok(n) = s.trim().parse::<u16>()
            {
                return Some(n);
            }
        }
    }
    None
}

/// Diagnostic report returned by [`crate::ImapClient::test_connection`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImapConnectionReport {
    pub reachable: bool,
    pub authenticated: bool,
    pub tls_active: bool,
    pub mailbox: String,
    pub exists_count: Option<u32>,
    pub unseen_count: Option<u32>,
    pub latency_ms: u64,
    pub message: String,
}

/// Binary attachment extracted from a MIME email or inbound webhook payload.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedAttachment {
    pub filename: String,
    pub content_type: String,
    pub content_id: Option<String>,
    pub is_inline: bool,
    pub size_bytes: usize,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for ExtractedAttachment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtractedAttachment")
            .field("filename", &self.filename)
            .field("content_type", &self.content_type)
            .field("content_id", &self.content_id)
            .field("is_inline", &self.is_inline)
            .field("size_bytes", &self.size_bytes)
            .finish()
    }
}

/// Full parsed email representation including threading headers, stripped reply text, and attachments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedEmailDetail {
    pub uid: Option<u32>,
    pub message_id: String,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub from_email: String,
    pub from_name: Option<String>,
    pub to_addresses: Vec<String>,
    pub cc_addresses: Vec<String>,
    pub subject: String,
    pub issue_key_hint: Option<String>,
    pub text_body: String,
    pub stripped_text_body: String,
    pub html_body: Option<String>,
    pub received_at_iso: String,
    pub attachments: Vec<ExtractedAttachment>,
}

impl ParsedEmailDetail {
    /// Converts this rich email representation into the SDK's canonical [`IngestedEmail`].
    pub fn into_ingested_email(&self) -> IngestedEmail {
        let preferred_text = if !self.stripped_text_body.trim().is_empty() {
            self.stripped_text_body.clone()
        } else {
            self.text_body.clone()
        };

        IngestedEmail {
            message_id: self.message_id.clone(),
            from_email: self.from_email.clone(),
            from_name: self.from_name.clone(),
            to_addresses: self.to_addresses.clone(),
            subject: self.subject.clone(),
            text_body: preferred_text,
            html_body: self.html_body.clone(),
            received_at_iso: self.received_at_iso.clone(),
        }
    }
}

/// Provider classification for Smart Link URLs embedded in descriptions and comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartLinkKind {
    Confluence,
    GitLabMr,
    GitHubPr,
    Figma,
    Grafana,
    Sentry,
    Generic,
}

impl SmartLinkKind {
    /// Human-readable provider badge label.
    pub fn provider_label(self) -> &'static str {
        match self {
            Self::Confluence => "Confluence",
            Self::GitLabMr => "GitLab MR",
            Self::GitHubPr => "GitHub PR",
            Self::Figma => "Figma",
            Self::Grafana => "Grafana",
            Self::Sentry => "Sentry",
            Self::Generic => "Web Link",
        }
    }
}

/// Resolved OpenGraph / HTML metadata for a Smart Link card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartLinkMetadata {
    pub url: String,
    pub kind: SmartLinkKind,
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub icon_url: Option<String>,
    pub image_url: Option<String>,
    pub provider_label: String,
}
