use serde::{Deserialize, Serialize};

/// Metadata describing an automation rule action exposed by an integration plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationActionDescriptor {
    pub action_id: String,
    pub plugin_id: String,
    pub label: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

/// Result returned after executing a plugin automation action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationActionResult {
    pub status: String,
    pub detail: String,
    pub output: serde_json::Value,
}
