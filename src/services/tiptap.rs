use std::collections::HashSet;

use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtractedMentions {
    pub user_ids: Vec<u64>,
    pub team_ids: Vec<u64>,
    pub team_handles: Vec<String>,
}

pub fn extract_text(doc: &Value) -> String {
    let mut out = String::new();
    collect_text(doc, &mut out);
    out.split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn collect_text(node: &Value, out: &mut String) {
    let node_type = node.get("type").and_then(Value::as_str).unwrap_or_default();

    match node_type {
        "text" => {
            if let Some(text) = node.get("text").and_then(Value::as_str) {
                out.push_str(text);
            }
            return;
        }
        "hardBreak" => {
            out.push('\n');
            return;
        }
        "mention" => {
            let label = node
                .get("attrs")
                .and_then(|a| a.get("label").or_else(|| a.get("id")))
                .and_then(Value::as_str)
                .unwrap_or("");
            if !label.is_empty() {
                if !label.starts_with('@') {
                    out.push('@');
                }
                out.push_str(label);
            }
            return;
        }
        "image" => {
            if let Some(alt) = node.get("attrs").and_then(|a| a.get("alt")).and_then(Value::as_str)
                && !alt.trim().is_empty()
            {
                out.push_str(alt.trim());
            }
            return;
        }
        "smartLink" => {
            if let Some(attrs) = node.get("attrs") {
                let mut parts = Vec::new();
                for field in ["title", "site_name", "url"] {
                    if let Some(val) = attrs.get(field).and_then(Value::as_str).map(str::trim)
                        && !val.is_empty()
                    {
                        parts.push(val);
                    }
                }
                if !parts.is_empty() {
                    if !out.is_empty() && !out.ends_with(['\n', ' ']) {
                        out.push(' ');
                    }
                    out.push_str(&parts.join(" "));
                    out.push(' ');
                }
            }
            return;
        }
        _ => {}
    }

    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_text(child, out);
        }
    }

    if matches!(
        node_type,
        "paragraph" | "heading" | "listItem" | "taskItem" | "blockquote" | "codeBlock" | "tableRow" | "horizontalRule"
    ) && !out.ends_with('\n')
    {
        out.push('\n');
    } else if matches!(node_type, "tableCell" | "tableHeader") && !out.ends_with(' ') && !out.ends_with('\n') {
        out.push(' ');
    }
}

pub fn extract_mentions(doc: &Value) -> ExtractedMentions {
    let mut user_ids = Vec::new();
    let mut team_ids = Vec::new();
    let mut team_handles = Vec::new();
    let mut seen_users = HashSet::new();
    let mut seen_teams = HashSet::new();
    let mut seen_handles = HashSet::new();

    collect_mention_nodes(
        doc,
        &mut user_ids,
        &mut team_ids,
        &mut team_handles,
        &mut seen_users,
        &mut seen_teams,
        &mut seen_handles,
    );

    let plain = extract_text(doc);
    for token in plain.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '@')) {
        if let Some(rest) = token.strip_prefix('@')
            && rest.starts_with("team-")
            && rest.len() > 5
        {
            let handle = rest.to_lowercase();
            if seen_handles.insert(handle.clone()) {
                team_handles.push(handle);
            }
        }
    }

    ExtractedMentions {
        user_ids,
        team_ids,
        team_handles,
    }
}

fn collect_mention_nodes(
    node: &Value,
    user_ids: &mut Vec<u64>,
    team_ids: &mut Vec<u64>,
    team_handles: &mut Vec<String>,
    seen_users: &mut HashSet<u64>,
    seen_teams: &mut HashSet<u64>,
    seen_handles: &mut HashSet<String>,
) {
    if node.get("type").and_then(Value::as_str) == Some("mention")
        && let Some(attrs) = node.get("attrs")
    {
        let kind = attrs.get("type").and_then(Value::as_str).unwrap_or("");
        let id_val = attrs.get("id");
        let id_str = id_val.and_then(Value::as_str).unwrap_or("");
        let id_num = id_val.and_then(Value::as_u64);

        if kind == "team" || id_str.starts_with("team:") {
            if let Some(tid) = id_str
                .strip_prefix("team:")
                .and_then(|s| s.parse::<u64>().ok())
                .or(id_num)
            {
                if seen_teams.insert(tid) {
                    team_ids.push(tid);
                }
            } else if let Some(handle) = attrs.get("handle").and_then(Value::as_str) {
                let h = handle.to_lowercase();
                if seen_handles.insert(h.clone()) {
                    team_handles.push(h);
                }
            }
        } else if let Some(uid) = id_str
            .strip_prefix("user:")
            .and_then(|s| s.parse::<u64>().ok())
            .or_else(|| id_str.parse::<u64>().ok())
            .or(id_num)
            && seen_users.insert(uid)
        {
            user_ids.push(uid);
        }
    }

    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_mention_nodes(
                child,
                user_ids,
                team_ids,
                team_handles,
                seen_users,
                seen_teams,
                seen_handles,
            );
        }
    }
}

pub fn plain_text_to_doc(text: &str) -> Value {
    let paragraphs: Vec<Value> = if text.trim().is_empty() {
        vec![serde_json::json!({ "type": "paragraph" })]
    } else {
        text.lines()
            .map(|line| {
                if line.is_empty() {
                    serde_json::json!({ "type": "paragraph" })
                } else {
                    serde_json::json!({
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": line }]
                    })
                }
            })
            .collect()
    };

    serde_json::json!({
        "type": "doc",
        "content": paragraphs
    })
}
