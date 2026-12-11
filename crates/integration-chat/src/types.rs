use std::fmt;
use std::str::FromStr;

use integration_sdk::SdkError;
use serde::{Deserialize, Serialize};

/// Supported enterprise ChatOps platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatPlatform {
    #[default]
    Slack,
    #[serde(alias = "teams", alias = "msteams", alias = "ms-teams")]
    MsTeams,
    Mattermost,
    Discord,
}

impl ChatPlatform {
    /// Canonical lowercase identifier stored in database records and config JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slack => "slack",
            Self::MsTeams => "ms_teams",
            Self::Mattermost => "mattermost",
            Self::Discord => "discord",
        }
    }

    /// Human-readable display label.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Slack => "Slack",
            Self::MsTeams => "Microsoft Teams",
            Self::Mattermost => "Mattermost",
            Self::Discord => "Discord",
        }
    }
}

impl fmt::Display for ChatPlatform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ChatPlatform {
    type Err = SdkError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "slack" => Ok(Self::Slack),
            "teams" | "ms_teams" | "ms-teams" | "msteams" | "microsoft_teams" => Ok(Self::MsTeams),
            "mattermost" => Ok(Self::Mattermost),
            "discord" => Ok(Self::Discord),
            other => Err(SdkError::InvalidConfig(format!(
                "unsupported chat platform '{other}'; expected slack, ms_teams, mattermost, or discord"
            ))),
        }
    }
}

/// Rich outbound notification payload formatted for Slack, Teams, Mattermost, or Discord.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatNotificationPayload {
    pub event_type: String,
    pub title: String,
    pub body: String,
    pub issue_key: Option<String>,
    pub issue_url: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub assignee: Option<String>,
    pub actor: Option<String>,
    pub color: Option<String>,
}

/// Parsed `/jira ...` slash command action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatCommandAction {
    Create { project_key: String, summary: String },
    Search { query: String },
    Mine,
    Link,
    Help,
}

/// Normalized inbound slash command or URL-verification/ping envelope across chat platforms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedSlashCommand {
    pub platform: ChatPlatform,
    pub command: String,
    pub text: String,
    pub action: ChatCommandAction,
    pub external_workspace_id: String,
    pub external_user_id: String,
    pub channel_id: String,
    pub response_url: Option<String>,
    pub trigger_id: Option<String>,
    pub interaction_token: Option<String>,
    pub application_id: Option<String>,
    pub is_ping: bool,
    pub challenge: Option<String>,
}

/// Parsed interactive card/button action triggered by a user in chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatInteractionAction {
    AssignToMe {
        issue_key: String,
    },
    Transition {
        issue_key: String,
        transition_name: Option<String>,
    },
    AddComment {
        issue_key: String,
        comment: Option<String>,
    },
}

/// Normalized interactive button/modal submission envelope across chat platforms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedInteraction {
    pub platform: ChatPlatform,
    pub action: ChatInteractionAction,
    pub external_workspace_id: String,
    pub external_user_id: String,
    pub channel_id: String,
    pub message_id: Option<String>,
    pub response_url: Option<String>,
    pub trigger_id: Option<String>,
    pub interaction_token: Option<String>,
    pub application_id: Option<String>,
}

/// Verified user profile metadata returned by Slack `users.info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlackUserProfile {
    pub external_user_id: String,
    pub workspace_id: Option<String>,
    pub email: Option<String>,
    pub email_verified: bool,
    pub display_name: Option<String>,
    pub real_name: Option<String>,
}
