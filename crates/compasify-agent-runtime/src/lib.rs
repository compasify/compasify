//! Host-independent rules and contracts for Compasify's optional agent runtime.
//! This crate has no database, HTTP client, credentials, or issue-write authority.

pub mod issue_draft;
pub mod mcp;
pub mod provider;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_HANDOFFS: i32 = 8;
pub const MAX_COMMANDS_PER_RUN: i64 = 32;
pub const MAX_CONTEXT_READS: i64 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    pub enabled: bool,
    pub generation: i64,
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            enabled: true,
            generation: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsFence {
    pub project_generation: i64,
    pub sponsor_generation: i64,
}

/// There is no override: either the project or the sponsoring user can veto.
pub fn admit(project: Setting, sponsor: Setting) -> Option<SettingsFence> {
    (project.enabled && sponsor.enabled).then_some(SettingsFence {
        project_generation: project.generation,
        sponsor_generation: sponsor.generation,
    })
}

pub fn handoff_allowed(hops: i32, handoffs: i32) -> bool {
    (0..MAX_HANDOFFS).contains(&hops) && (0..MAX_HANDOFFS).contains(&handoffs)
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Summary { summary: String },
    Comment { body: String },
    Transition { transition_id: u64 },
}

impl Command {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Summary { .. } => "summary",
            Self::Comment { .. } => "comment",
            Self::Transition { .. } => "transition",
        }
    }

    fn normalize_and_validate(&mut self) -> bool {
        match self {
            Self::Summary { summary } => {
                normalize(summary);
                (1..=255).contains(&summary.chars().count())
            }
            Self::Comment { body } => {
                normalize(body);
                !body.is_empty() && body.len() <= 8_000
            }
            Self::Transition { transition_id } => (1..=i64::MAX as u64).contains(transition_id),
        }
    }

    pub fn digest(&self, expected_revision: &str) -> Result<String, serde_json::Error> {
        let canonical = serde_json::to_vec(&(expected_revision, self))?;
        Ok(hex::encode(
            Sha256::new()
                .chain_update(b"compasify:agent-run:command:v1\0")
                .chain_update(canonical)
                .finalize(),
        ))
    }
}

fn normalize(value: &mut String) {
    if value.trim().len() != value.len() {
        *value = value.trim().to_owned();
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandInput {
    pub operation_key: String,
    pub expected_revision: String,
    pub action: Command,
}

impl CommandInput {
    pub fn normalize_and_validate(&mut self) -> bool {
        (1..=96).contains(&self.operation_key.len())
            && self
                .operation_key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            && self.expected_revision.len() == 64
            && self
                .expected_revision
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && self.action.normalize_and_validate()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_at_either_level_vetoes_and_reenable_changes_the_fence() {
        let on = Setting::default();
        let off = Setting {
            enabled: false,
            generation: 1,
        };
        assert!(admit(off, on).is_none());
        assert!(admit(on, off).is_none());
        let on_again = Setting {
            enabled: true,
            generation: 2,
        };
        assert_ne!(admit(on, on), admit(on_again, on));
        assert_ne!(admit(on, on), admit(on, on_again));
    }

    #[test]
    fn handoff_budget_is_bounded_in_both_dimensions() {
        assert!(handoff_allowed(7, 7));
        assert!(!handoff_allowed(8, 7));
        assert!(!handoff_allowed(7, 8));
        assert!(!handoff_allowed(-1, 0));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionMode {
    Preview,
    Approval,
    Automatic,
}

impl ActionMode {
    pub fn from_storage(value: i16) -> Option<Self> {
        match value {
            0 => Some(Self::Preview),
            1 => Some(Self::Approval),
            2 => Some(Self::Automatic),
            _ => None,
        }
    }

    pub const fn storage(self) -> i16 {
        match self {
            Self::Preview => 0,
            Self::Approval => 1,
            Self::Automatic => 2,
        }
    }
}

pub fn effective_action_mode(project: Option<ActionMode>, agent: Option<ActionMode>) -> ActionMode {
    project
        .unwrap_or(ActionMode::Preview)
        .min(agent.unwrap_or(ActionMode::Preview))
}

#[cfg(test)]
mod approval_policy_tests {
    use super::*;

    #[test]
    fn both_levels_have_to_grant_each_escalation() {
        use ActionMode::{Approval, Automatic, Preview};
        for (project, agent, result) in [
            (None, Some(Automatic), Preview),
            (Some(Automatic), None, Preview),
            (Some(Preview), Some(Automatic), Preview),
            (Some(Automatic), Some(Approval), Approval),
            (Some(Approval), Some(Automatic), Approval),
            (Some(Automatic), Some(Automatic), Automatic),
        ] {
            assert_eq!(effective_action_mode(project, agent), result);
        }
        assert_eq!(ActionMode::from_storage(3), None);
    }
}
