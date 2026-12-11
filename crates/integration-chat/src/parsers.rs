use std::collections::{HashMap, HashSet};

use integration_sdk::{SdkError, SdkResult};
use serde_json::Value;

use crate::types::{ChatCommandAction, ChatInteractionAction, ChatPlatform, ParsedInteraction, ParsedSlashCommand};

/// Parses a `/jira ...` command string into a typed [`ChatCommandAction`].
///
/// Supported commands:
/// - `create <PROJ> <summary>`
/// - `search <query>`
/// - `mine`
/// - `link`
/// - `help` (or empty text)
pub fn parse_jira_command_text(text: &str) -> SdkResult<ChatCommandAction> {
    let cleaned = strip_leading_mentions_and_slash_jira(text);
    if cleaned.is_empty() {
        return Ok(ChatCommandAction::Help);
    }

    let mut parts = cleaned.splitn(2, char::is_whitespace);
    let sub = parts.next().unwrap_or_default().to_ascii_lowercase();
    let rest = parts.next().map(str::trim).unwrap_or("");

    match sub.as_str() {
        "help" | "?" => Ok(ChatCommandAction::Help),
        "mine" => Ok(ChatCommandAction::Mine),
        "link" => Ok(ChatCommandAction::Link),
        "search" => {
            if rest.is_empty() {
                return Err(SdkError::InvalidConfig("usage: /jira search <query>".to_owned()));
            }
            Ok(ChatCommandAction::Search { query: rest.to_owned() })
        }
        "create" => {
            let mut create_parts = rest.splitn(2, char::is_whitespace);
            let raw_proj = create_parts.next().map(str::trim).unwrap_or("");
            let summary = create_parts.next().map(str::trim).unwrap_or("");
            if raw_proj.is_empty() || summary.is_empty() {
                return Err(SdkError::InvalidConfig(
                    "usage: /jira create <PROJ> <summary>".to_owned(),
                ));
            }
            let project_key = raw_proj.to_ascii_uppercase();
            if !is_valid_project_key(&project_key) {
                return Err(SdkError::InvalidConfig(format!(
                    "invalid project key '{raw_proj}'; expected 2-10 uppercase letters/digits"
                )));
            }
            Ok(ChatCommandAction::Create {
                project_key,
                summary: summary.to_owned(),
            })
        }
        other => Err(SdkError::InvalidConfig(format!(
            "unknown /jira subcommand '{other}'; try create, search, mine, link, or help"
        ))),
    }
}

/// Parses an inbound slash command or ping/url-verification payload for `platform`.
pub fn parse_slash_command(
    platform: ChatPlatform,
    _headers: &[(String, String)],
    body: &[u8],
) -> SdkResult<ParsedSlashCommand> {
    let raw = std::str::from_utf8(body)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid UTF-8 slash command payload: {err}")))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SdkError::InvalidConfig("empty slash command payload".to_owned()));
    }

    match platform {
        ChatPlatform::Slack => parse_slack_slash_or_event(trimmed),
        ChatPlatform::MsTeams => parse_teams_command(trimmed),
        ChatPlatform::Mattermost => parse_mattermost_command(trimmed),
        ChatPlatform::Discord => parse_discord_command(trimmed),
    }
}

/// Parses an interactive button/modal payload across Slack, Teams, Mattermost, or Discord.
pub fn parse_interaction(platform: ChatPlatform, body: &[u8]) -> SdkResult<ParsedInteraction> {
    let raw = std::str::from_utf8(body)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid UTF-8 interaction payload: {err}")))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SdkError::InvalidConfig("empty interaction payload".to_owned()));
    }

    match platform {
        ChatPlatform::Slack => parse_slack_interaction(trimmed),
        ChatPlatform::MsTeams => parse_teams_interaction(trimmed),
        ChatPlatform::Mattermost => parse_mattermost_interaction(trimmed),
        ChatPlatform::Discord => parse_discord_interaction(trimmed),
    }
}

/// Extracts unique `KEY-N` issue keys from message text and unfurled link URLs.
pub fn extract_unfurl_issue_keys(text: &str, link_urls: &[String]) -> Vec<String> {
    let mut keys = Vec::new();
    let mut seen = HashSet::new();
    collect_issue_keys(text, &mut keys, &mut seen);
    for url in link_urls {
        collect_issue_keys(url, &mut keys, &mut seen);
    }
    keys
}

/// Extracts URLs from a Slack `link_shared` Events API payload.
pub fn extract_slack_link_shared_urls(body: &[u8]) -> Vec<String> {
    let Ok(val) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let Some(links) = val.get("event").and_then(|e| e.get("links")).and_then(Value::as_array) else {
        return Vec::new();
    };
    links
        .iter()
        .filter_map(|item| item.get("url").and_then(Value::as_str))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_slack_slash_or_event(trimmed: &str) -> SdkResult<ParsedSlashCommand> {
    if trimmed.starts_with('{') {
        let val: Value = serde_json::from_str(trimmed)
            .map_err(|err| SdkError::InvalidConfig(format!("invalid Slack JSON payload: {err}")))?;
        if val.get("type").and_then(Value::as_str) == Some("url_verification") {
            let challenge = val.get("challenge").and_then(Value::as_str).map(str::to_owned);
            return Ok(ParsedSlashCommand {
                platform: ChatPlatform::Slack,
                command: String::new(),
                text: String::new(),
                action: ChatCommandAction::Help,
                external_workspace_id: val
                    .get("team_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                external_user_id: String::new(),
                channel_id: String::new(),
                response_url: None,
                trigger_id: None,
                interaction_token: None,
                application_id: None,
                is_ping: true,
                challenge,
            });
        }

        if val.get("type").and_then(Value::as_str) == Some("event_callback") {
            let event = val.get("event").unwrap_or(&Value::Null);
            let raw_text = event.get("text").and_then(Value::as_str).unwrap_or("");
            let action = parse_jira_command_text(raw_text).unwrap_or(ChatCommandAction::Help);
            return Ok(ParsedSlashCommand {
                platform: ChatPlatform::Slack,
                command: "/jira".to_owned(),
                text: raw_text.to_owned(),
                action,
                external_workspace_id: val
                    .get("team_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                external_user_id: event.get("user").and_then(Value::as_str).unwrap_or_default().to_owned(),
                channel_id: event
                    .get("channel")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                response_url: None,
                trigger_id: None,
                interaction_token: None,
                application_id: None,
                is_ping: false,
                challenge: None,
            });
        }

        let text = val.get("text").and_then(Value::as_str).unwrap_or("").to_owned();
        let action = parse_jira_command_text(&text)?;
        return Ok(ParsedSlashCommand {
            platform: ChatPlatform::Slack,
            command: val.get("command").and_then(Value::as_str).unwrap_or("/jira").to_owned(),
            text,
            action,
            external_workspace_id: val
                .get("team_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            external_user_id: val
                .get("user_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            channel_id: val
                .get("channel_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            response_url: opt_str(val.get("response_url")),
            trigger_id: opt_str(val.get("trigger_id")),
            interaction_token: None,
            application_id: None,
            is_ping: false,
            challenge: None,
        });
    }

    let form = parse_form(trimmed);
    let text = form.get("text").cloned().unwrap_or_default();
    let action = parse_jira_command_text(&text)?;
    let workspace = form
        .get("team_id")
        .or_else(|| form.get("enterprise_id"))
        .cloned()
        .unwrap_or_default();

    Ok(ParsedSlashCommand {
        platform: ChatPlatform::Slack,
        command: form
            .get("command")
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/jira".to_owned()),
        text,
        action,
        external_workspace_id: workspace,
        external_user_id: form.get("user_id").cloned().unwrap_or_default(),
        channel_id: form.get("channel_id").cloned().unwrap_or_default(),
        response_url: form.get("response_url").cloned().filter(|s| !s.is_empty()),
        trigger_id: form.get("trigger_id").cloned().filter(|s| !s.is_empty()),
        interaction_token: None,
        application_id: None,
        is_ping: false,
        challenge: None,
    })
}

fn parse_teams_command(trimmed: &str) -> SdkResult<ParsedSlashCommand> {
    let val: Value = serde_json::from_str(trimmed)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid MS Teams JSON payload: {err}")))?;
    let raw_text = val.get("text").and_then(Value::as_str).unwrap_or("");
    let action = parse_jira_command_text(raw_text)?;
    let workspace = val
        .get("channelData")
        .and_then(|cd| {
            cd.get("team")
                .and_then(|t| t.get("id"))
                .or_else(|| cd.get("tenant").and_then(|t| t.get("id")))
        })
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();

    Ok(ParsedSlashCommand {
        platform: ChatPlatform::MsTeams,
        command: "/jira".to_owned(),
        text: raw_text.to_owned(),
        action,
        external_workspace_id: workspace,
        external_user_id: val
            .get("from")
            .and_then(|f| f.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        channel_id: val
            .get("conversation")
            .and_then(|c| c.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        response_url: opt_str(val.get("serviceUrl")),
        trigger_id: None,
        interaction_token: None,
        application_id: None,
        is_ping: false,
        challenge: None,
    })
}

fn parse_mattermost_command(trimmed: &str) -> SdkResult<ParsedSlashCommand> {
    if trimmed.starts_with('{') {
        let val: Value = serde_json::from_str(trimmed)
            .map_err(|err| SdkError::InvalidConfig(format!("invalid Mattermost JSON payload: {err}")))?;
        let text = val.get("text").and_then(Value::as_str).unwrap_or("").to_owned();
        let action = parse_jira_command_text(&text)?;
        return Ok(ParsedSlashCommand {
            platform: ChatPlatform::Mattermost,
            command: val.get("command").and_then(Value::as_str).unwrap_or("/jira").to_owned(),
            text,
            action,
            external_workspace_id: val
                .get("team_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            external_user_id: val
                .get("user_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            channel_id: val
                .get("channel_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            response_url: opt_str(val.get("response_url")),
            trigger_id: opt_str(val.get("trigger_id")),
            interaction_token: None,
            application_id: None,
            is_ping: false,
            challenge: None,
        });
    }

    let form = parse_form(trimmed);
    let text = form.get("text").cloned().unwrap_or_default();
    let action = parse_jira_command_text(&text)?;

    Ok(ParsedSlashCommand {
        platform: ChatPlatform::Mattermost,
        command: form
            .get("command")
            .cloned()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/jira".to_owned()),
        text,
        action,
        external_workspace_id: form.get("team_id").cloned().unwrap_or_default(),
        external_user_id: form.get("user_id").cloned().unwrap_or_default(),
        channel_id: form.get("channel_id").cloned().unwrap_or_default(),
        response_url: form.get("response_url").cloned().filter(|s| !s.is_empty()),
        trigger_id: form.get("trigger_id").cloned().filter(|s| !s.is_empty()),
        interaction_token: None,
        application_id: None,
        is_ping: false,
        challenge: None,
    })
}

fn parse_discord_command(trimmed: &str) -> SdkResult<ParsedSlashCommand> {
    let val: Value = serde_json::from_str(trimmed)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid Discord JSON payload: {err}")))?;
    let interaction_type = val.get("type").and_then(Value::as_u64).unwrap_or(0);
    let external_user_id = val
        .get("member")
        .and_then(|m| m.get("user"))
        .and_then(|u| u.get("id"))
        .or_else(|| val.get("user").and_then(|u| u.get("id")))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let external_workspace_id = val
        .get("guild_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let channel_id = val
        .get("channel_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let interaction_token = opt_str(val.get("token"));
    let application_id = opt_str(val.get("application_id"));

    if interaction_type == 1 {
        return Ok(ParsedSlashCommand {
            platform: ChatPlatform::Discord,
            command: String::new(),
            text: String::new(),
            action: ChatCommandAction::Help,
            external_workspace_id,
            external_user_id,
            channel_id,
            response_url: None,
            trigger_id: None,
            interaction_token,
            application_id,
            is_ping: true,
            challenge: None,
        });
    }

    let data = val.get("data").unwrap_or(&Value::Null);
    let cmd_name = data.get("name").and_then(Value::as_str).unwrap_or("jira");
    let text = build_discord_command_text(data);
    let action = parse_jira_command_text(&text)?;

    Ok(ParsedSlashCommand {
        platform: ChatPlatform::Discord,
        command: format!("/{cmd_name}"),
        text,
        action,
        external_workspace_id,
        external_user_id,
        channel_id,
        response_url: None,
        trigger_id: None,
        interaction_token,
        application_id,
        is_ping: false,
        challenge: None,
    })
}

fn build_discord_command_text(data: &Value) -> String {
    let Some(options) = data.get("options").and_then(Value::as_array) else {
        return String::new();
    };
    if options.is_empty() {
        return String::new();
    }

    let first = &options[0];
    // Discord SUB_COMMAND (type == 1)
    if first.get("type").and_then(Value::as_u64) == Some(1) {
        let sub = first.get("name").and_then(Value::as_str).unwrap_or("");
        let sub_opts = first.get("options").and_then(Value::as_array);
        return match sub {
            "create" => {
                let proj = find_discord_opt(sub_opts, &["project", "project_key"]).unwrap_or_default();
                let summary = find_discord_opt(sub_opts, &["summary", "title"]).unwrap_or_default();
                format!("create {proj} {summary}").trim().to_owned()
            }
            "search" => {
                let query = find_discord_opt(sub_opts, &["query", "text"]).unwrap_or_default();
                format!("search {query}").trim().to_owned()
            }
            other => other.to_owned(),
        };
    }

    if let Some(text_val) = find_discord_opt(Some(options), &["text", "command", "query"]) {
        return text_val;
    }

    options
        .iter()
        .filter_map(|opt| opt.get("value").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

fn find_discord_opt(opts: Option<&Vec<Value>>, names: &[&str]) -> Option<String> {
    let opts = opts?;
    for name in names {
        if let Some(found) = opts
            .iter()
            .find(|o| o.get("name").and_then(Value::as_str) == Some(*name))
            && let Some(val) = found.get("value").and_then(Value::as_str)
        {
            return Some(val.trim().to_owned());
        }
    }
    None
}

fn parse_slack_interaction(trimmed: &str) -> SdkResult<ParsedInteraction> {
    let json_str = if trimmed.starts_with('{') {
        trimmed.to_owned()
    } else {
        let form = parse_form(trimmed);
        form.get("payload")
            .cloned()
            .ok_or_else(|| SdkError::InvalidConfig("missing 'payload' field in Slack interaction".to_owned()))?
    };

    let val: Value = serde_json::from_str(&json_str)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid Slack interaction JSON: {err}")))?;

    let external_user_id = val
        .get("user")
        .and_then(|u| u.get("id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let external_workspace_id = val
        .get("team")
        .and_then(|t| t.get("id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let channel_id = val
        .get("channel")
        .and_then(|c| c.get("id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let message_id = opt_str(val.get("message").and_then(|m| m.get("ts")));
    let response_url = opt_str(val.get("response_url"));
    let trigger_id = opt_str(val.get("trigger_id"));

    if val.get("type").and_then(Value::as_str) == Some("view_submission") {
        let view = val.get("view").unwrap_or(&Value::Null);
        let callback_id = view.get("callback_id").and_then(Value::as_str).unwrap_or("");
        let metadata = view.get("private_metadata").and_then(Value::as_str).unwrap_or("");
        let (action_name, fallback_key) = parse_action_and_key_pair(callback_id, metadata);
        let comment = extract_slack_view_text(view);
        let action = build_interaction_action(&action_name, &fallback_key, None, comment)?;
        return Ok(ParsedInteraction {
            platform: ChatPlatform::Slack,
            action,
            external_workspace_id,
            external_user_id,
            channel_id,
            message_id,
            response_url,
            trigger_id,
            interaction_token: None,
            application_id: None,
        });
    }

    let first_action = val
        .get("actions")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| SdkError::InvalidConfig("Slack interaction missing 'actions[0]'".to_owned()))?;

    let action_id = first_action
        .get("action_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let raw_value = first_action
        .get("value")
        .or_else(|| first_action.get("selected_option").and_then(|o| o.get("value")))
        .and_then(Value::as_str)
        .unwrap_or_default();

    let action = parse_action_from_id_and_value(action_id, raw_value)?;

    Ok(ParsedInteraction {
        platform: ChatPlatform::Slack,
        action,
        external_workspace_id,
        external_user_id,
        channel_id,
        message_id,
        response_url,
        trigger_id,
        interaction_token: None,
        application_id: None,
    })
}

fn parse_teams_interaction(trimmed: &str) -> SdkResult<ParsedInteraction> {
    let val: Value = serde_json::from_str(trimmed)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid MS Teams interaction JSON: {err}")))?;

    let data = val.get("value").or_else(|| val.get("data")).unwrap_or(&val);

    let action_name = data
        .get("action")
        .and_then(Value::as_str)
        .ok_or_else(|| SdkError::InvalidConfig("MS Teams interaction missing 'action'".to_owned()))?;
    let issue_key = data.get("issue_key").and_then(Value::as_str).unwrap_or_default();
    let transition_name = opt_str(data.get("transition_name"));
    let comment = opt_str(data.get("comment"));

    let action = build_interaction_action(action_name, issue_key, transition_name, comment)?;

    let workspace = val
        .get("channelData")
        .and_then(|cd| {
            cd.get("team")
                .and_then(|t| t.get("id"))
                .or_else(|| cd.get("tenant").and_then(|t| t.get("id")))
        })
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();

    Ok(ParsedInteraction {
        platform: ChatPlatform::MsTeams,
        action,
        external_workspace_id: workspace,
        external_user_id: val
            .get("from")
            .and_then(|f| f.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        channel_id: val
            .get("conversation")
            .and_then(|c| c.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        message_id: opt_str(val.get("replyToId")),
        response_url: opt_str(val.get("serviceUrl")),
        trigger_id: None,
        interaction_token: None,
        application_id: None,
    })
}

fn parse_mattermost_interaction(trimmed: &str) -> SdkResult<ParsedInteraction> {
    let val: Value = serde_json::from_str(trimmed)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid Mattermost interaction JSON: {err}")))?;

    let ctx = val.get("context").unwrap_or(&val);
    let action_name = ctx
        .get("action")
        .or_else(|| val.get("action"))
        .and_then(Value::as_str)
        .ok_or_else(|| SdkError::InvalidConfig("Mattermost interaction missing 'context.action'".to_owned()))?;
    let issue_key = ctx.get("issue_key").and_then(Value::as_str).unwrap_or_default();
    let transition_name = opt_str(ctx.get("transition_name"));
    let comment = opt_str(ctx.get("comment"));

    let action = build_interaction_action(action_name, issue_key, transition_name, comment)?;

    Ok(ParsedInteraction {
        platform: ChatPlatform::Mattermost,
        action,
        external_workspace_id: val
            .get("team_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        external_user_id: val
            .get("user_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        channel_id: val
            .get("channel_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        message_id: opt_str(val.get("post_id")),
        response_url: opt_str(val.get("response_url")),
        trigger_id: opt_str(val.get("trigger_id")),
        interaction_token: None,
        application_id: None,
    })
}

fn parse_discord_interaction(trimmed: &str) -> SdkResult<ParsedInteraction> {
    let val: Value = serde_json::from_str(trimmed)
        .map_err(|err| SdkError::InvalidConfig(format!("invalid Discord interaction JSON: {err}")))?;

    let data = val
        .get("data")
        .ok_or_else(|| SdkError::InvalidConfig("Discord interaction missing 'data'".to_owned()))?;
    let custom_id = data
        .get("custom_id")
        .and_then(Value::as_str)
        .ok_or_else(|| SdkError::InvalidConfig("Discord interaction missing 'data.custom_id'".to_owned()))?;

    let modal_comment = extract_discord_modal_text(data);
    let action = if custom_id.trim_start().starts_with('{') {
        let parsed: Value = serde_json::from_str(custom_id)
            .map_err(|err| SdkError::InvalidConfig(format!("invalid Discord custom_id JSON: {err}")))?;
        let action_name = parsed.get("action").and_then(Value::as_str).unwrap_or_default();
        let issue_key = parsed.get("issue_key").and_then(Value::as_str).unwrap_or_default();
        let transition_name = opt_str(parsed.get("transition_name"));
        let comment = modal_comment.or_else(|| opt_str(parsed.get("comment")));
        build_interaction_action(action_name, issue_key, transition_name, comment)?
    } else {
        let stripped = custom_id
            .strip_prefix("compasify:")
            .or_else(|| custom_id.strip_prefix("compasify:"))
            .unwrap_or(custom_id);
        let mut parts = stripped.splitn(3, ':');
        let action_name = parts.next().unwrap_or_default();
        let issue_key = parts.next().unwrap_or_default();
        let extra = parts.next().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let (transition_name, comment) = match action_name {
            "transition" | "transition_issue" => (extra, None),
            "add_comment" => (None, modal_comment.or(extra)),
            _ => (None, None),
        };
        build_interaction_action(action_name, issue_key, transition_name, comment)?
    };

    let external_user_id = val
        .get("member")
        .and_then(|m| m.get("user"))
        .and_then(|u| u.get("id"))
        .or_else(|| val.get("user").and_then(|u| u.get("id")))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();

    Ok(ParsedInteraction {
        platform: ChatPlatform::Discord,
        action,
        external_workspace_id: val
            .get("guild_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        external_user_id,
        channel_id: val
            .get("channel_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        message_id: opt_str(val.get("message").and_then(|m| m.get("id"))),
        response_url: None,
        trigger_id: None,
        interaction_token: opt_str(val.get("token")),
        application_id: opt_str(val.get("application_id")),
    })
}

fn parse_action_from_id_and_value(action_id: &str, raw_value: &str) -> SdkResult<ChatInteractionAction> {
    if raw_value.trim_start().starts_with('{') {
        let parsed: Value = serde_json::from_str(raw_value)
            .map_err(|err| SdkError::InvalidConfig(format!("invalid interaction action value JSON: {err}")))?;
        let action_name = parsed.get("action").and_then(Value::as_str).unwrap_or(action_id);
        let issue_key = parsed.get("issue_key").and_then(Value::as_str).unwrap_or_default();
        let transition_name = opt_str(parsed.get("transition_name"));
        let comment = opt_str(parsed.get("comment"));
        return build_interaction_action(action_name, issue_key, transition_name, comment);
    }

    // Also support colon-delimited value like "PROJ-12:Done"
    if let Some((key, extra)) = raw_value.split_once(':') {
        return match action_id.trim() {
            "transition" | "transition_issue" => build_interaction_action(
                action_id,
                key,
                Some(extra.trim().to_owned()).filter(|s| !s.is_empty()),
                None,
            ),
            "add_comment" => build_interaction_action(
                action_id,
                key,
                None,
                Some(extra.trim().to_owned()).filter(|s| !s.is_empty()),
            ),
            _ => build_interaction_action(action_id, key, None, None),
        };
    }

    build_interaction_action(action_id, raw_value, None, None)
}

fn build_interaction_action(
    action_name: &str,
    issue_key: &str,
    transition_name: Option<String>,
    comment: Option<String>,
) -> SdkResult<ChatInteractionAction> {
    let key = issue_key.trim().to_ascii_uppercase();
    if key.is_empty() {
        return Err(SdkError::InvalidConfig(
            "interaction payload missing issue_key".to_owned(),
        ));
    }

    match action_name.trim().to_ascii_lowercase().as_str() {
        "assign_to_me" => Ok(ChatInteractionAction::AssignToMe { issue_key: key }),
        "transition" | "transition_issue" => Ok(ChatInteractionAction::Transition {
            issue_key: key,
            transition_name,
        }),
        "add_comment" => Ok(ChatInteractionAction::AddComment {
            issue_key: key,
            comment,
        }),
        other => Err(SdkError::InvalidConfig(format!(
            "unsupported interaction action '{other}'"
        ))),
    }
}

fn parse_action_and_key_pair(callback_id: &str, metadata: &str) -> (String, String) {
    if let Some((action, key)) = callback_id.split_once(':') {
        return (action.trim().to_owned(), key.trim().to_owned());
    }
    (callback_id.trim().to_owned(), metadata.trim().to_owned())
}

fn extract_slack_view_text(view: &Value) -> Option<String> {
    let values = view.get("state")?.get("values")?.as_object()?;
    for block in values.values() {
        if let Some(obj) = block.as_object() {
            for elem in obj.values() {
                if let Some(val) = elem.get("value").and_then(Value::as_str) {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_owned());
                    }
                }
            }
        }
    }
    None
}

fn extract_discord_modal_text(data: &Value) -> Option<String> {
    let rows = data.get("components")?.as_array()?;
    for row in rows {
        if let Some(comps) = row.get("components").and_then(Value::as_array) {
            for comp in comps {
                if let Some(val) = comp.get("value").and_then(Value::as_str) {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_owned());
                    }
                }
            }
        }
    }
    None
}

fn parse_form(raw: &str) -> HashMap<String, String> {
    url::form_urlencoded::parse(raw.as_bytes()).into_owned().collect()
}

fn opt_str(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn strip_leading_mentions_and_slash_jira(input: &str) -> String {
    let mut s = input.trim();
    // Strip MS Teams <at>BotName</at> prefix(es)
    while let Some(after_open) = s.strip_prefix("<at>") {
        if let Some((_, rest)) = after_open.split_once("</at>") {
            s = rest.trim();
        } else {
            break;
        }
    }
    // Strip Slack <@U12345> mention prefix(es)
    while s.starts_with("<@") {
        if let Some((_, rest)) = s.split_once('>') {
            s = rest.trim();
        } else {
            break;
        }
    }
    // Strip optional leading `/jira`
    if let Some(rest) = strip_leading_case_insensitive_cmd(s, "/jira") {
        s = rest.trim();
    } else if let Some(rest) = strip_leading_case_insensitive_cmd(s, "jira") {
        s = rest.trim();
    }
    s.to_owned()
}

fn strip_leading_case_insensitive_cmd<'a>(s: &'a str, cmd: &str) -> Option<&'a str> {
    if s.len() < cmd.len() || !s[..cmd.len()].eq_ignore_ascii_case(cmd) {
        return None;
    }
    let rest = &s[cmd.len()..];
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest)
    } else {
        None
    }
}

fn is_valid_project_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    (2..=10).contains(&bytes.len())
        && bytes[0].is_ascii_uppercase()
        && bytes[1..].iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn collect_issue_keys(text: &str, keys: &mut Vec<String>, seen: &mut HashSet<String>) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if !bytes[i].is_ascii_uppercase() {
            i += 1;
            continue;
        }
        if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }

        let start = i;
        let mut j = i + 1;
        while j < len && (bytes[j].is_ascii_uppercase() || bytes[j].is_ascii_digit()) {
            j += 1;
        }

        let prefix_len = j - start;
        if (2..=10).contains(&prefix_len) && j < len && bytes[j] == b'-' {
            let num_start = j + 1;
            let mut k = num_start;
            while k < len && bytes[k].is_ascii_digit() {
                k += 1;
            }
            if k > num_start && (k == len || !bytes[k].is_ascii_alphanumeric()) {
                let candidate = &text[start..k];
                if seen.insert(candidate.to_owned()) {
                    keys.push(candidate.to_owned());
                }
                i = k;
                continue;
            }
        }
        i += 1;
    }
}
