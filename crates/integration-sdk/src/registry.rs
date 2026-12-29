use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::automation::AutomationActionDescriptor;
use crate::traits::{IntegrationPlugin, PluginCategory, PluginDescriptor};
use crate::ui_slots::{UiExtensionSlotDescriptor, UiExtensionSlotKind};

/// Thread-safe registry of installed integration plugins and their descriptors, UI slots,
/// and automation actions.
#[derive(Clone, Default)]
pub struct PluginRegistry {
    plugins: Arc<RwLock<HashMap<String, Arc<dyn IntegrationPlugin>>>>,
}

impl PluginRegistry {
    /// Creates an empty `PluginRegistry`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers (or replaces) a plugin keyed by `plugin.descriptor().id`.
    pub fn register(&self, plugin: Arc<dyn IntegrationPlugin>) {
        let id = plugin.descriptor().id;
        let mut guard = self.plugins.write().expect("PluginRegistry RwLock poisoned on write");
        guard.insert(id, plugin);
    }

    /// Looks up a plugin by its descriptor ID.
    pub fn get(&self, plugin_id: &str) -> Option<Arc<dyn IntegrationPlugin>> {
        let guard = self.plugins.read().expect("PluginRegistry RwLock poisoned on read");
        guard.get(plugin_id).cloned()
    }

    /// Lists plugin descriptors, optionally filtered by [`PluginCategory`], sorted by `id`.
    pub fn list_descriptors(&self, category: Option<PluginCategory>) -> Vec<PluginDescriptor> {
        let guard = self.plugins.read().expect("PluginRegistry RwLock poisoned on read");
        let mut items: Vec<PluginDescriptor> = guard
            .values()
            .map(|plugin| plugin.descriptor())
            .filter(|desc| category.is_none_or(|cat| desc.category == cat))
            .collect();
        items.sort_by(|a, b| a.id.cmp(&b.id));
        items
    }

    /// Returns all UI extension slot descriptors across registered plugins, optionally filtered
    /// by [`UiExtensionSlotKind`], ordered by `(order, plugin_id, slot_id)`.
    pub fn all_ui_slots(&self, kind: Option<UiExtensionSlotKind>) -> Vec<UiExtensionSlotDescriptor> {
        let guard = self.plugins.read().expect("PluginRegistry RwLock poisoned on read");
        let mut slots: Vec<UiExtensionSlotDescriptor> = guard
            .values()
            .flat_map(|plugin| plugin.descriptor().ui_slots)
            .filter(|slot| kind.is_none_or(|k| slot.kind == k))
            .collect();
        slots.sort_by(|a, b| {
            a.order
                .cmp(&b.order)
                .then_with(|| a.plugin_id.cmp(&b.plugin_id))
                .then_with(|| a.slot_id.cmp(&b.slot_id))
        });
        slots
    }

    /// Returns all automation action descriptors across registered plugins, sorted by
    /// `(plugin_id, action_id)`.
    pub fn all_automation_actions(&self) -> Vec<AutomationActionDescriptor> {
        let guard = self.plugins.read().expect("PluginRegistry RwLock poisoned on read");
        let mut actions: Vec<AutomationActionDescriptor> = guard
            .values()
            .flat_map(|plugin| plugin.descriptor().automation_actions)
            .collect();
        actions.sort_by(|a, b| {
            a.plugin_id
                .cmp(&b.plugin_id)
                .then_with(|| a.action_id.cmp(&b.action_id))
        });
        actions
    }
}

/// Kind of change produced or previewed by a directory sync run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncDiffKind {
    CreateUser,
    UpdateUser,
    SuspendUser,
    RemoveMember,
    ReactivateUser,
    SyncGroup,
    AddGroupMember,
    RemoveGroupMember,
}

/// Individual diff preview row for a dry-run or completed directory sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncDiffItem {
    pub kind: SyncDiffKind,
    pub subject: String,
    pub detail: String,
}

/// Aggregate summary returned by directory dry-run and live synchronization runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSummary {
    pub dry_run: bool,
    pub users_scanned: usize,
    pub users_created: usize,
    pub users_updated: usize,
    pub users_suspended: usize,
    #[serde(default)]
    pub users_removed: usize,
    pub users_reactivated: usize,
    pub groups_synced: usize,
    pub memberships_added: usize,
    pub memberships_removed: usize,
    pub warnings: Vec<String>,
    pub diff_preview: Vec<SyncDiffItem>,
}

/// Direction of an integration HTTP or webhook delivery event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryDirection {
    Outbound,
    Inbound,
}

/// Structured audit entry for an integration delivery event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryLogEntry {
    pub direction: DeliveryDirection,
    pub event_name: String,
    pub target_url: Option<String>,
    pub status_code: Option<i32>,
    pub duration_ms: i64,
    pub error_message: Option<String>,
    pub occurred_at_iso: String,
}
