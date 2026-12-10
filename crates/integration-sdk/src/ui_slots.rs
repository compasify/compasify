use serde::{Deserialize, Serialize};

/// Supported UI extension slot locations across Compasify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiExtensionSlotKind {
    IssueDetailPanel,
    ProjectSidebarTab,
    IssueActionItem,
}

/// Static descriptor advertised by a plugin for a UI extension slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiExtensionSlotDescriptor {
    pub slot_id: String,
    pub plugin_id: String,
    pub kind: UiExtensionSlotKind,
    pub title: String,
    pub icon: String,
    pub order: i32,
    pub requires_project_config: bool,
}

/// Target entity for rendering a UI extension slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target_type", rename_all = "snake_case")]
pub enum UiSlotTarget {
    Issue {
        issue_id: u64,
        issue_key: String,
        project_id: u64,
        project_key: String,
    },
    Project {
        project_id: u64,
        project_key: String,
    },
}

/// Single renderable item inside a `UiSlotPayload`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiSlotItem {
    pub id: String,
    pub label: String,
    pub sublabel: Option<String>,
    pub url: Option<String>,
    pub badge: Option<String>,
    pub badge_variant: Option<String>,
}

/// Dynamic payload returned by a plugin for a specific issue or project slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiSlotPayload {
    pub slot_id: String,
    pub plugin_id: String,
    pub kind: UiExtensionSlotKind,
    pub title: String,
    pub icon: String,
    pub badge: Option<String>,
    pub items: Vec<UiSlotItem>,
    pub action_url: Option<String>,
    pub empty_message: Option<String>,
    pub metadata: serde_json::Value,
}
