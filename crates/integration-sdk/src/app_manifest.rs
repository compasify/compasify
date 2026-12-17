//! Strict v1 authoring contract. Describing a target does not make it runnable.
//! Publisher, provenance, selected target and artifact digest are host evidence,
//! never values supplied by the guest in compasify-app.json.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::app_database::DatabaseSchema;

pub const FILE_NAME: &str = "compasify-app.json";
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestError {
    InvalidManifest,
    UnsupportedVersion,
    InvalidId,
    InvalidTarget,
    InvalidCapability,
    InvalidSchema,
    InvalidEntry,
    InvalidConfiguration,
    InvalidDigest,
    Unsupported,
    OwnerMismatch,
    ContractMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Runtime {
    Native,
    Wasm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Capability {
    #[serde(rename = "issue:read")]
    IssueRead,
    #[serde(rename = "issue:write")]
    IssueWrite,
    #[serde(rename = "docs:read")]
    DocsRead,
    #[serde(rename = "docs:write")]
    DocsWrite,
    #[serde(rename = "sync:read")]
    SyncRead,
    #[serde(rename = "sync:write")]
    SyncWrite,
    #[serde(rename = "database:read")]
    DatabaseRead,
    #[serde(rename = "database:write")]
    DatabaseWrite,
    #[serde(rename = "kv:read")]
    KvRead,
    #[serde(rename = "kv:write")]
    KvWrite,
    #[serde(rename = "http:outbound")]
    HttpOutbound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    IssueDetailPanel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionSlot {
    IssueDetailPanel,
    ProjectSidebarTab,
    IssueActionMenu,
    DashboardGadget,
    CustomFieldRenderer,
    GlobalWorkspacePage,
    InteractiveToolUi,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    #[serde(default = "default_tool_schema")]
    pub input_schema: serde_json::Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_capabilities: Vec<Capability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_resource: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_policy: Option<String>,
}

fn default_tool_schema() -> serde_json::Value {
    serde_json::json!({ "type": "object", "properties": {} })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomationActionSpec {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default = "default_tool_schema")]
    pub input_schema: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomFieldTypeSpec {
    pub id: String,
    pub name: String,
    pub value_kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Boolean,
    Text,
    Int64,
    HttpsOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigField {
    pub key: String,
    pub kind: FieldType,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretRef {
    pub key: String,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Destination {
    Https { host: String, port: u16 },
    Config { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outbound {
    pub destination: Destination,
    pub secret_ref: Option<String>,
}

/// The exact same I/O contract and callable name are used by both adapters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contract {
    pub entry: String,
    pub input: String,
    pub output: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppManifest {
    pub manifest_version: u32,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub version: String,
    pub targets: Vec<Runtime>,
    pub contract: Contract,
    pub capabilities: Vec<Capability>,
    pub slot: Option<Slot>,
    #[serde(default)]
    pub config: Vec<ConfigField>,
    #[serde(default)]
    pub secrets: Vec<SecretRef>,
    #[serde(default)]
    pub outbound: Vec<Outbound>,
    pub database: Option<DatabaseSchema>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ui_slots: Vec<ExtensionSlot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automation_actions: Vec<AutomationActionSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_field_types: Vec<CustomFieldTypeSpec>,
}

/// Derives a readable fallback display name from a canonical app ID when the
/// manifest does not declare an explicit `name` (e.g. `sync-ms-project` -> `Ms Project`).
pub fn default_display_name(app_id: &str) -> String {
    let base = app_id.strip_prefix("sync-").unwrap_or(app_id);
    base.split('-')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn valid_label(value: &str, max_len: usize) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.len() == value.len()
        && trimmed.len() <= max_len
        && !trimmed.chars().any(char::is_control)
}

pub fn valid_digest(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

/// For collision comparison only. A manifest must already be canonical.
pub fn canonical_id(value: &str) -> Result<String, ManifestError> {
    let id = value.trim().to_ascii_lowercase();
    if !(1..=64).contains(&id.len())
        || !id.as_bytes()[0].is_ascii_lowercase()
        || id.contains("--")
        || id.ends_with('-')
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(ManifestError::InvalidId);
    }
    Ok(id)
}

fn key(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn version(s: &str) -> bool {
    s.split('.').count() == 3
        && s.split('.').all(|part| {
            (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|c| c.is_ascii_digit())
                && part.parse::<u32>().is_ok()
        })
}

pub(crate) fn valid_host(s: &str) -> bool {
    s.len() <= 253
        && s.contains('.')
        && crate::SsrfPolicy::strict()
            .validate_http_url(&format!("https://{s}"))
            .is_ok()
        && s.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        && matches!(url::Host::parse(s),Ok(url::Host::Domain(d)) if d==s)
}

impl AppManifest {
    pub fn display_name(&self) -> String {
        self.name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| default_display_name(&self.id))
    }

    pub fn parse(json: &[u8]) -> Result<Self, ManifestError> {
        if json.len() > MAX_MANIFEST_BYTES {
            return Err(ManifestError::InvalidManifest);
        }
        let manifest: Self = serde_json::from_slice(json).map_err(|_| ManifestError::InvalidManifest)?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), ManifestError> {
        use Capability::*;
        use ManifestError::*;
        if self.manifest_version != 1 || !version(&self.version) {
            return Err(UnsupportedVersion);
        }
        if canonical_id(&self.id)? != self.id {
            return Err(InvalidId);
        }
        if self.name.as_deref().is_some_and(|n| !valid_label(n, 64))
            || self.description.as_deref().is_some_and(|d| !valid_label(d, 256))
        {
            return Err(InvalidManifest);
        }
        if self.targets.is_empty() || self.targets.iter().collect::<BTreeSet<_>>().len() != self.targets.len() {
            return Err(InvalidTarget);
        }
        if !key(&self.contract.entry) || !key(&self.contract.input) || !key(&self.contract.output) {
            return Err(InvalidEntry);
        }
        let caps = self.capabilities.iter().copied().collect::<BTreeSet<_>>();
        if caps.is_empty()
            || caps.len() != self.capabilities.len()
            || self.slot.is_some() && !caps.contains(&IssueRead)
            || self.database.is_some() != (caps.contains(&DatabaseRead) || caps.contains(&DatabaseWrite))
            || self.outbound.is_empty() == caps.contains(&HttpOutbound)
        {
            return Err(InvalidCapability);
        }
        if let Some(db) = &self.database {
            db.validate().map_err(|_| InvalidSchema)?;
        }
        let mut names = BTreeSet::new();
        if self.config.len() > 64
            || self.secrets.len() > 32
            || self.outbound.len() > 32
            || self
                .config
                .iter()
                .map(|f| &f.key)
                .chain(self.secrets.iter().map(|s| &s.key))
                .any(|k| !key(k) || !names.insert(k))
        {
            return Err(InvalidConfiguration);
        }
        // One template per index and one declared audience per secret. Never
        // let a caller choose between several targets for the same credential.
        let mut destinations = BTreeSet::new();
        let mut bound_keys = BTreeSet::new();
        for endpoint in &self.outbound {
            let valid = match &endpoint.destination {
                Destination::Https { host, port } => *port > 0 && valid_host(host),
                Destination::Config { key } => self
                    .config
                    .iter()
                    .any(|f| &f.key == key && f.kind == FieldType::HttpsOrigin),
            };
            if !valid
                || !destinations.insert(&endpoint.destination)
                || endpoint
                    .secret_ref
                    .as_ref()
                    .is_some_and(|k| !bound_keys.insert(k) || !self.secrets.iter().any(|s| &s.key == k))
            {
                return Err(InvalidConfiguration);
            }
        }
        if self.ui_slots.len() > 7
            || self.ui_slots.iter().collect::<BTreeSet<_>>().len() != self.ui_slots.len()
            || self.tools.len() > 32
            || self.events.len() > 32
            || self.automation_actions.len() > 32
            || self.custom_field_types.len() > 16
        {
            return Err(InvalidConfiguration);
        }
        let mut tool_names = BTreeSet::new();
        for tool in &self.tools {
            if !key(&tool.name)
                || !tool_names.insert(&tool.name)
                || !valid_label(&tool.description, 256)
                || !tool.input_schema.is_object()
                || tool
                    .ui_resource
                    .as_deref()
                    .is_some_and(|u| !u.starts_with("ui://") || u.len() > 160 || u.chars().any(char::is_control))
                || tool
                    .approval_policy
                    .as_deref()
                    .is_some_and(|p| !matches!(p, "auto" | "dry_run" | "require_approval"))
                || tool.required_capabilities.iter().any(|c| !caps.contains(c))
            {
                return Err(InvalidConfiguration);
            }
        }
        for event in &self.events {
            if event.is_empty()
                || event.len() > 64
                || !event
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_')
            {
                return Err(InvalidConfiguration);
            }
        }
        for action in &self.automation_actions {
            if !key(&action.id) || !valid_label(&action.name, 80) || !action.input_schema.is_object() {
                return Err(InvalidConfiguration);
            }
        }
        for field in &self.custom_field_types {
            if !key(&field.id)
                || !valid_label(&field.name, 80)
                || !matches!(
                    field.value_kind.as_str(),
                    "text" | "number" | "boolean" | "date" | "select" | "json"
                )
            {
                return Err(InvalidConfiguration);
            }
        }
        Ok(())
    }
}

/// No default: the host must explicitly opt into a runtime and each capability.
#[derive(Debug, Clone)]
pub struct HostSupport {
    pub runtimes: BTreeSet<Runtime>,
    pub capabilities: BTreeSet<Capability>,
    pub issue_panel: bool,
}

/// Created from the running binary or a server-verified review decision.
/// Not Deserialize: a package cannot supply its own release evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    OfficialBinary,
    SelfBuild,
    ReviewedPackage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub manifest: AppManifest,
    pub digest: String,
    pub publisher_id: String,
    pub origin: Origin,
}

impl Release {
    pub fn runtime(&self) -> Runtime {
        match self.origin {
            Origin::OfficialBinary | Origin::SelfBuild => Runtime::Native,
            Origin::ReviewedPackage => Runtime::Wasm,
        }
    }

    pub fn validate(&self, support: &HostSupport) -> Result<(), ManifestError> {
        use ManifestError::*;
        self.manifest.validate()?;
        if !valid_digest(&self.digest) {
            return Err(InvalidDigest);
        }
        if !key(&self.publisher_id) {
            return Err(OwnerMismatch);
        }
        if !self.manifest.targets.contains(&self.runtime()) {
            return Err(InvalidTarget);
        }
        if !support.runtimes.contains(&self.runtime())
            || self
                .manifest
                .capabilities
                .iter()
                .any(|cap| !support.capabilities.contains(cap))
            || self.manifest.slot.is_some() && !support.issue_panel
        {
            return Err(Unsupported);
        }
        Ok(())
    }

    pub fn replaces(&self, prior: &Release) -> Result<(), ManifestError> {
        if self.manifest.id != prior.manifest.id || self.publisher_id != prior.publisher_id {
            return Err(ManifestError::OwnerMismatch);
        }
        if self.manifest.contract != prior.manifest.contract {
            return Err(ManifestError::ContractMismatch);
        }
        Ok(())
    }
}
