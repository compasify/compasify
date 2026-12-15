use serde::{Deserialize, Serialize};

/// Authentication mode for connecting to a Confluence Data Center or Cloud instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfluenceAuthMode {
    #[default]
    #[serde(alias = "pat")]
    PatBearer,
    #[serde(alias = "basic")]
    BasicAuth,
}

impl ConfluenceAuthMode {
    /// Returns the canonical database/UI string representation (`"pat"` or `"basic"`).
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::PatBearer => "pat",
            Self::BasicAuth => "basic",
        }
    }

    /// Parses `"pat"` / `"pat_bearer"` or `"basic"` / `"basic_auth"` (case-insensitive).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pat" | "pat_bearer" | "bearer" => Some(Self::PatBearer),
            "basic" | "basic_auth" => Some(Self::BasicAuth),
            _ => None,
        }
    }
}

/// Non-secret configuration extracted from a [`integration_sdk::PluginContext`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceConfig {
    pub base_url: String,
    #[serde(default)]
    pub auth_mode: ConfluenceAuthMode,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default, alias = "space_key")]
    pub default_space_key: Option<String>,
}

/// Confluence space metadata returned by `/rest/api/space`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceSpace {
    pub key: String,
    pub name: String,
    pub space_type: String,
    pub url: String,
}

/// Attachment reference associated with a Confluence page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceAttachmentRef {
    pub title: String,
    pub media_type: String,
    pub download_path: String,
}

/// Detailed Confluence page payload including Storage XHTML, view HTML, and attachments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluencePageDetail {
    pub id: String,
    pub space_key: String,
    pub title: String,
    pub url: String,
    pub version: i64,
    pub storage_xhtml: String,
    pub view_html: Option<String>,
    pub updated_at_iso: Option<String>,
    pub parent_id: Option<String>,
    pub attachments: Vec<ConfluenceAttachmentRef>,
}

/// Diagnostic connection check outcome returned by `ConfluenceClient::test_connection`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceConnectionReport {
    pub reachable: bool,
    pub authenticated: bool,
    pub server_title: Option<String>,
    pub space_count: usize,
    pub latency_ms: u64,
    pub message: String,
}

/// Image or attachment reference discovered inside a Confluence page during conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceImageRef {
    pub src: String,
    pub filename: Option<String>,
    pub alt: Option<String>,
    pub is_attachment: bool,
}

/// Internal Confluence page link (`<ac:link><ri:page .../></ac:link>`) discovered during conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluencePageLinkRef {
    pub space_key: String,
    pub title: String,
    pub placeholder_href: String,
}

/// Multi-format converted representation of a Confluence Storage XHTML document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConvertedConfluenceDoc {
    pub title: String,
    pub tiptap_json: serde_json::Value,
    pub clean_html: String,
    pub markdown: String,
    pub plain_text: String,
    pub image_refs: Vec<ConfluenceImageRef>,
    #[serde(default)]
    pub page_links: Vec<ConfluencePageLinkRef>,
}
