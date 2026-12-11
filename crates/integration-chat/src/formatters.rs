use integration_sdk::ChatUnfurlIssue;
use serde_json::{Value, json};

use crate::types::{ChatNotificationPayload, ChatPlatform};

/// Formats an outbound Compasify notification into a native rich payload for `platform`.
pub fn format_notification_payload(platform: ChatPlatform, channel: &str, msg: &ChatNotificationPayload) -> Value {
    let fallback = build_fallback_text(msg);
    let color_hex = resolve_color_hex(msg);
    let color_int = parse_hex_color_u32(color_hex);

    match platform {
        ChatPlatform::Slack => format_slack_notification(channel, msg, &fallback),
        ChatPlatform::MsTeams => format_teams_notification(msg),
        ChatPlatform::Mattermost => format_mattermost_notification(channel, msg, &fallback, color_hex),
        ChatPlatform::Discord => format_discord_notification(msg, &fallback, color_int),
    }
}

/// Formats an issue unfurl card payload for `platform`.
pub fn format_unfurl_payload(platform: ChatPlatform, issue: &ChatUnfurlIssue) -> Value {
    let assignee = issue.assignee.as_deref().unwrap_or("Unassigned");
    let title = format!("[{}] {}", issue.issue_key, issue.title);
    let msg = ChatNotificationPayload {
        event_type: "unfurl".to_owned(),
        title: title.clone(),
        body: format!(
            "Status: {} | Priority: {} | Assignee: {}",
            issue.status, issue.priority, assignee
        ),
        issue_key: Some(issue.issue_key.clone()),
        issue_url: Some(issue.url.clone()),
        status: Some(issue.status.clone()),
        priority: Some(issue.priority.clone()),
        assignee: Some(assignee.to_owned()),
        actor: None,
        color: Some("#2563EB".to_owned()),
    };

    match platform {
        ChatPlatform::Slack => {
            let mut blocks = vec![
                json!({
                    "type": "section",
                    "text": {
                        "type": "mrkdwn",
                        "text": format!("*<{}|{}>*", issue.url, title)
                    }
                }),
                json!({
                    "type": "section",
                    "fields": [
                        { "type": "mrkdwn", "text": format!("*Status*\n{}", issue.status) },
                        { "type": "mrkdwn", "text": format!("*Priority*\n{}", issue.priority) },
                        { "type": "mrkdwn", "text": format!("*Assignee*\n{}", assignee) }
                    ]
                }),
            ];
            blocks.push(slack_issue_actions_block(&issue.issue_key));
            json!({
                "blocks": blocks,
                "issue_key": issue.issue_key,
                "url": issue.url
            })
        }
        ChatPlatform::MsTeams => format_teams_adaptive_card(&msg),
        ChatPlatform::Mattermost => json!({
            "attachments": [format_mattermost_attachment(&msg, "#2563EB")]
        }),
        ChatPlatform::Discord => {
            let mut body = json!({
                "embeds": [format_discord_embed(&msg, 0x2563EB)],
            });
            if let Some(components) = discord_issue_components(Some(&issue.issue_key), Some(&issue.url)) {
                body["components"] = components;
            }
            body
        }
    }
}

/// Formats a slash-command or interaction response payload for `platform`.
pub fn format_command_response(
    platform: ChatPlatform,
    ephemeral: bool,
    title: &str,
    issues: &[ChatUnfurlIssue],
    message: &str,
) -> Value {
    match platform {
        ChatPlatform::Slack => {
            let response_type = if ephemeral { "ephemeral" } else { "in_channel" };
            let mut blocks = vec![json!({
                "type": "section",
                "text": {
                    "type": "mrkdwn",
                    "text": format!("*{title}*\n{message}")
                }
            })];
            for issue in issues {
                let assignee = issue.assignee.as_deref().unwrap_or("Unassigned");
                blocks.push(json!({
                    "type": "section",
                    "text": {
                        "type": "mrkdwn",
                        "text": format!(
                            "• *<{}|{}>* — {}\n  Status: `{}` | Priority: `{}` | Assignee: {}",
                            issue.url, issue.issue_key, issue.title, issue.status, issue.priority, assignee
                        )
                    }
                }));
            }
            json!({
                "response_type": response_type,
                "text": format!("{title}: {message}"),
                "blocks": blocks
            })
        }
        ChatPlatform::MsTeams => {
            let mut body = vec![
                json!({
                    "type": "TextBlock",
                    "text": title,
                    "weight": "Bolder",
                    "size": "Medium",
                    "wrap": true
                }),
                json!({
                    "type": "TextBlock",
                    "text": message,
                    "wrap": true
                }),
            ];
            for issue in issues {
                let assignee = issue.assignee.as_deref().unwrap_or("Unassigned");
                body.push(json!({
                    "type": "FactSet",
                    "facts": [
                        { "title": issue.issue_key, "value": format!("{} ({}, {}, {})", issue.title, issue.status, issue.priority, assignee) }
                    ]
                }));
            }
            json!({
                "type": "message",
                "attachments": [{
                    "contentType": "application/vnd.microsoft.card.adaptive",
                    "contentUrl": Value::Null,
                    "content": {
                        "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
                        "type": "AdaptiveCard",
                        "version": "1.4",
                        "body": body
                    }
                }]
            })
        }
        ChatPlatform::Mattermost => {
            let response_type = if ephemeral { "ephemeral" } else { "in_channel" };
            let fields: Vec<Value> = issues
                .iter()
                .map(|issue| {
                    json!({
                        "short": false,
                        "title": format!("{} — {}", issue.issue_key, issue.title),
                        "value": format!(
                            "[Open]({}) | Status: {} | Priority: {} | Assignee: {}",
                            issue.url,
                            issue.status,
                            issue.priority,
                            issue.assignee.as_deref().unwrap_or("Unassigned")
                        )
                    })
                })
                .collect();
            json!({
                "response_type": response_type,
                "text": format!("**{title}**\n{message}"),
                "attachments": [{
                    "fallback": format!("{title}: {message}"),
                    "color": "#2563EB",
                    "title": title,
                    "text": message,
                    "fields": fields
                }]
            })
        }
        ChatPlatform::Discord => {
            let flags = if ephemeral { 64 } else { 0 };
            let fields: Vec<Value> = issues
                .iter()
                .map(|issue| {
                    json!({
                        "name": format!("{} — {}", issue.issue_key, issue.title),
                        "value": format!(
                            "Status: {} | Priority: {} | Assignee: {}\n{}",
                            issue.status,
                            issue.priority,
                            issue.assignee.as_deref().unwrap_or("Unassigned"),
                            issue.url
                        ),
                        "inline": false
                    })
                })
                .collect();
            json!({
                "type": 4,
                "data": {
                    "content": format!("**{title}**\n{message}"),
                    "flags": flags,
                    "embeds": [{
                        "title": title,
                        "description": message,
                        "color": 0x2563EB,
                        "fields": fields
                    }]
                }
            })
        }
    }
}

fn format_slack_notification(channel: &str, msg: &ChatNotificationPayload, fallback: &str) -> Value {
    let header_text = truncate_str(&msg.title, 150);
    let body_text = if let (Some(key), Some(url)) = (&msg.issue_key, &msg.issue_url) {
        format!("<{url}|{key}> — {}", msg.body)
    } else {
        msg.body.clone()
    };

    let mut fields = Vec::new();
    if let Some(status) = &msg.status {
        fields.push(json!({ "type": "mrkdwn", "text": format!("*Status:*\n{status}") }));
    }
    if let Some(priority) = &msg.priority {
        fields.push(json!({ "type": "mrkdwn", "text": format!("*Priority:*\n{priority}") }));
    }
    if let Some(assignee) = &msg.assignee {
        fields.push(json!({ "type": "mrkdwn", "text": format!("*Assignee:*\n{assignee}") }));
    }
    if let Some(actor) = &msg.actor {
        fields.push(json!({ "type": "mrkdwn", "text": format!("*Actor:*\n{actor}") }));
    }

    let mut main_section = json!({
        "type": "section",
        "text": {
            "type": "mrkdwn",
            "text": body_text
        }
    });
    if !fields.is_empty() {
        main_section["fields"] = Value::Array(fields);
    }

    let mut blocks = vec![
        json!({
            "type": "header",
            "text": {
                "type": "plain_text",
                "text": header_text,
                "emoji": true
            }
        }),
        main_section,
    ];

    if let Some(issue_key) = &msg.issue_key {
        blocks.push(slack_issue_actions_block(issue_key));
    }

    let mut payload = json!({
        "text": fallback,
        "blocks": blocks
    });
    if !channel.trim().is_empty() {
        payload["channel"] = Value::String(channel.trim().to_owned());
    }
    payload
}

fn slack_issue_actions_block(issue_key: &str) -> Value {
    json!({
        "type": "actions",
        "elements": [
            {
                "type": "button",
                "action_id": "assign_to_me",
                "text": { "type": "plain_text", "text": "Assign to Me" },
                "value": issue_key
            },
            {
                "type": "button",
                "action_id": "transition",
                "text": { "type": "plain_text", "text": "Transition" },
                "value": issue_key
            },
            {
                "type": "button",
                "action_id": "add_comment",
                "text": { "type": "plain_text", "text": "Add Comment" },
                "value": issue_key
            }
        ]
    })
}

fn format_teams_notification(msg: &ChatNotificationPayload) -> Value {
    json!({
        "type": "message",
        "attachments": [{
            "contentType": "application/vnd.microsoft.card.adaptive",
            "contentUrl": Value::Null,
            "content": format_teams_adaptive_card(msg)
        }]
    })
}

fn format_teams_adaptive_card(msg: &ChatNotificationPayload) -> Value {
    let mut facts = Vec::new();
    if let Some(key) = &msg.issue_key {
        facts.push(json!({ "title": "Issue", "value": key }));
    }
    if let Some(status) = &msg.status {
        facts.push(json!({ "title": "Status", "value": status }));
    }
    if let Some(priority) = &msg.priority {
        facts.push(json!({ "title": "Priority", "value": priority }));
    }
    if let Some(assignee) = &msg.assignee {
        facts.push(json!({ "title": "Assignee", "value": assignee }));
    }
    if let Some(actor) = &msg.actor {
        facts.push(json!({ "title": "Actor", "value": actor }));
    }

    let mut body = vec![
        json!({
            "type": "TextBlock",
            "text": msg.title,
            "weight": "Bolder",
            "size": "Medium",
            "wrap": true
        }),
        json!({
            "type": "TextBlock",
            "text": msg.body,
            "wrap": true
        }),
    ];
    if !facts.is_empty() {
        body.push(json!({
            "type": "FactSet",
            "facts": facts
        }));
    }

    let mut actions = Vec::new();
    if let Some(url) = &msg.issue_url {
        actions.push(json!({
            "type": "Action.OpenUrl",
            "title": "View Issue",
            "url": url
        }));
    }
    if let Some(key) = &msg.issue_key {
        actions.push(json!({
            "type": "Action.Submit",
            "title": "Assign to Me",
            "data": { "action": "assign_to_me", "issue_key": key }
        }));
        actions.push(json!({
            "type": "Action.Submit",
            "title": "Transition",
            "data": { "action": "transition", "issue_key": key }
        }));
        actions.push(json!({
            "type": "Action.Submit",
            "title": "Add Comment",
            "data": { "action": "add_comment", "issue_key": key }
        }));
    }

    let mut card = json!({
        "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
        "type": "AdaptiveCard",
        "version": "1.4",
        "body": body
    });
    if !actions.is_empty() {
        card["actions"] = Value::Array(actions);
    }
    card
}

fn format_mattermost_notification(
    channel: &str,
    msg: &ChatNotificationPayload,
    fallback: &str,
    color_hex: &str,
) -> Value {
    let mut payload = json!({
        "text": fallback,
        "attachments": [format_mattermost_attachment(msg, color_hex)]
    });
    if !channel.trim().is_empty() {
        payload["channel"] = Value::String(channel.trim().to_owned());
    }
    payload
}

fn format_mattermost_attachment(msg: &ChatNotificationPayload, color_hex: &str) -> Value {
    let mut fields = Vec::new();
    if let Some(status) = &msg.status {
        fields.push(json!({ "short": true, "title": "Status", "value": status }));
    }
    if let Some(priority) = &msg.priority {
        fields.push(json!({ "short": true, "title": "Priority", "value": priority }));
    }
    if let Some(assignee) = &msg.assignee {
        fields.push(json!({ "short": true, "title": "Assignee", "value": assignee }));
    }
    if let Some(actor) = &msg.actor {
        fields.push(json!({ "short": true, "title": "Actor", "value": actor }));
    }

    let mut attachment = json!({
        "fallback": build_fallback_text(msg),
        "color": color_hex,
        "title": msg.title,
        "text": msg.body,
        "fields": fields
    });
    if let Some(url) = &msg.issue_url {
        attachment["title_link"] = Value::String(url.clone());
    }
    if let Some(issue_key) = &msg.issue_key {
        attachment["actions"] = json!([
            {
                "id": "assign_to_me",
                "name": "Assign to Me",
                "integration": { "context": { "action": "assign_to_me", "issue_key": issue_key } }
            },
            {
                "id": "transition",
                "name": "Transition",
                "integration": { "context": { "action": "transition", "issue_key": issue_key } }
            },
            {
                "id": "add_comment",
                "name": "Add Comment",
                "integration": { "context": { "action": "add_comment", "issue_key": issue_key } }
            }
        ]);
    }
    attachment
}

fn format_discord_notification(msg: &ChatNotificationPayload, fallback: &str, color_int: u32) -> Value {
    let mut payload = json!({
        "content": fallback,
        "embeds": [format_discord_embed(msg, color_int)]
    });
    if let Some(components) = discord_issue_components(msg.issue_key.as_deref(), msg.issue_url.as_deref()) {
        payload["components"] = components;
    }
    payload
}

fn format_discord_embed(msg: &ChatNotificationPayload, color_int: u32) -> Value {
    let mut fields = Vec::new();
    if let Some(status) = &msg.status {
        fields.push(json!({ "name": "Status", "value": status, "inline": true }));
    }
    if let Some(priority) = &msg.priority {
        fields.push(json!({ "name": "Priority", "value": priority, "inline": true }));
    }
    if let Some(assignee) = &msg.assignee {
        fields.push(json!({ "name": "Assignee", "value": assignee, "inline": true }));
    }
    if let Some(actor) = &msg.actor {
        fields.push(json!({ "name": "Actor", "value": actor, "inline": true }));
    }

    let mut embed = json!({
        "title": msg.title,
        "description": msg.body,
        "color": color_int,
        "fields": fields
    });
    if let Some(url) = &msg.issue_url {
        embed["url"] = Value::String(url.clone());
    }
    embed
}

fn discord_issue_components(issue_key: Option<&str>, issue_url: Option<&str>) -> Option<Value> {
    let mut buttons = Vec::new();
    if let Some(key) = issue_key {
        buttons.push(json!({
            "type": 2,
            "style": 1,
            "label": "Assign to Me",
            "custom_id": format!("compasify:assign_to_me:{key}")
        }));
        buttons.push(json!({
            "type": 2,
            "style": 2,
            "label": "Transition",
            "custom_id": format!("compasify:transition:{key}")
        }));
        buttons.push(json!({
            "type": 2,
            "style": 2,
            "label": "Add Comment",
            "custom_id": format!("compasify:add_comment:{key}")
        }));
    }
    if let Some(url) = issue_url {
        buttons.push(json!({
            "type": 2,
            "style": 5,
            "label": "Open Issue",
            "url": url
        }));
    }
    if buttons.is_empty() {
        None
    } else {
        Some(json!([{ "type": 1, "components": buttons }]))
    }
}

fn build_fallback_text(msg: &ChatNotificationPayload) -> String {
    if msg.title.trim().is_empty() {
        msg.body.clone()
    } else if msg.body.trim().is_empty() {
        msg.title.clone()
    } else {
        format!("{}: {}", msg.title, msg.body)
    }
}

fn resolve_color_hex(msg: &ChatNotificationPayload) -> &str {
    if let Some(c) = msg.color.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return c;
    }
    match msg.event_type.as_str() {
        "alert_fired" => "#DC2626",
        "issue_created" => "#2563EB",
        "issue_transitioned" => "#16A34A",
        "issue_commented" => "#7C3AED",
        _ => "#0F766E",
    }
}

fn parse_hex_color_u32(hex_color: &str) -> u32 {
    let stripped = hex_color.trim().trim_start_matches('#');
    u32::from_str_radix(stripped, 16).unwrap_or(0x2563EB)
}

fn truncate_str(input: &str, max_chars: usize) -> String {
    let count = input.chars().count();
    if count <= max_chars {
        input.to_owned()
    } else {
        let mut out: String = input.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
