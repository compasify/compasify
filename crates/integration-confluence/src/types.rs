use std::collections::{BTreeMap, HashMap};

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

/// Person as reported by the Confluence REST API. Data Center identifies people by user key and username.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceUser {
    #[serde(default)]
    pub user_key: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

impl ConfluenceUser {
    /// Best human-readable name available for this person.
    pub fn label(&self) -> String {
        [&self.display_name, &self.username, &self.email, &self.user_key]
            .into_iter()
            .flatten()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .unwrap_or("Confluence")
            .to_owned()
    }
}

/// People and groups allowed to read one page. Both lists empty means the page itself is unrestricted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceReadRestrictions {
    pub users: Vec<ConfluenceUser>,
    pub groups: Vec<String>,
}

impl ConfluenceReadRestrictions {
    pub fn is_restricted(&self) -> bool {
        !self.users.is_empty() || !self.groups.is_empty()
    }
}

/// Footer or inline comment on a Confluence page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceComment {
    pub id: String,
    pub parent_id: Option<String>,
    pub author: Option<ConfluenceUser>,
    pub created_at_iso: Option<String>,
    pub storage_xhtml: String,
    pub quoted_text: Option<String>,
    pub is_resolved: bool,
}

/// One slice of a space listing. `next_start` is `None` once the listing is exhausted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfluencePageBatch {
    pub pages: Vec<ConfluencePageDetail>,
    pub next_start: Option<usize>,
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
    /// Ancestors from the space root down to the direct parent.
    #[serde(default)]
    pub ancestor_ids: Vec<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub author: Option<ConfluenceUser>,
    #[serde(default)]
    pub created_at_iso: Option<String>,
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

/// How a file referenced by a page turned out, keyed by the placeholder URL the converter emits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedFile {
    Available(String),
    Unavailable,
}

/// Compasify member a Confluence mention resolves to; `user_id` is `None` when only the name is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMention {
    pub user_id: Option<u64>,
    pub label: String,
}

/// Knowledge gathered outside the document that the converter needs to produce its final form.
#[derive(Debug, Clone, Default)]
pub struct ConversionResources {
    /// Writes placeholder sentences in Vietnamese instead of English.
    pub vietnamese: bool,
    pub files: HashMap<String, ResolvedFile>,
    /// Keyed by the user key or username used in the storage markup.
    pub mentions: HashMap<String, ResolvedMention>,
    /// File names attached to the page, listed by the attachments macro.
    pub attachment_names: Vec<String>,
}

/// File referenced by a page. `page_title` is set when it belongs to another page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfluenceFileRef {
    pub placeholder: String,
    pub filename: String,
    pub space_key: Option<String>,
    pub page_title: Option<String>,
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
    /// Every attachment the document points at, images included.
    #[serde(default)]
    pub file_refs: Vec<ConfluenceFileRef>,
    /// User keys or usernames mentioned in the document.
    #[serde(default)]
    pub mention_refs: Vec<String>,
    /// Macros replaced by a visible placeholder, with how often each occurred.
    #[serde(default)]
    pub unsupported_macros: BTreeMap<String, usize>,
    /// The document was too deeply nested or too large to convert.
    #[serde(default)]
    pub is_oversized: bool,
}
