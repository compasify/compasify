use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::{Map, Value, json};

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
        "issueEmbed" => {
            if let Some(key) = attr_str(node, "issue_key") {
                push_inline_token(out, &key);
            }
            return;
        }
        "pageEmbed" => {
            if let Some(title) = attr_str(node, "title") {
                push_inline_token(out, &title);
            }
            return;
        }
        "mediaEmbed" => {
            if let Some(name) = attr_str(node, "filename") {
                push_inline_token(out, &name);
            }
            return;
        }
        "tocBlock" => return,
        "toggleBlock" => {
            if let Some(title) = attr_str(node, "title") {
                out.push_str(&title);
                out.push('\n');
            }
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
        "paragraph"
            | "heading"
            | "listItem"
            | "taskItem"
            | "blockquote"
            | "codeBlock"
            | "tableRow"
            | "horizontalRule"
            | "callout"
            | "toggleBlock"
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DocHeading {
    pub level: u8,
    pub text: String,
    pub id: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DocStats {
    pub words: usize,
    pub characters: usize,
    pub paragraphs: usize,
    pub reading_time_seconds: usize,
}

pub fn empty_doc() -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph" }] })
}

pub fn is_safe_url(raw: &str) -> bool {
    let url = raw.trim();
    if url.is_empty() || url.chars().any(char::is_control) {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || (url.starts_with('/') && !url.starts_with("//"))
        || url.starts_with('#')
}

/// Rebuild only ordinary prose. Embedded labels, links and unknown subtrees can
/// carry cached information from resources the reader cannot access.
pub fn agent_document(doc: &Value) -> Value {
    fn project(node: &Value) -> Option<Value> {
        let kind = node.get("type")?.as_str()?;
        match kind {
            "text" => {
                if node.get("marks").is_some_and(|m| {
                    !m.as_array().is_some_and(|marks| {
                        marks.iter().all(|mark| {
                            matches!(
                                mark["type"].as_str(),
                                Some("bold" | "italic" | "underline" | "strike" | "code" | "commentHighlight")
                            )
                        })
                    })
                }) {
                    return None;
                }
                Some(json!({"type":"text", "text":node.get("text")?.as_str()?}))
            }
            "hardBreak" => Some(json!({"type":kind})),
            "doc" | "paragraph" | "heading" | "bulletList" | "orderedList" | "listItem" | "blockquote"
            | "codeBlock" | "table" | "tableRow" | "tableHeader" | "tableCell" | "taskList" | "taskItem" => {
                let content = node
                    .get("content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(project)
                    .collect::<Vec<_>>();
                Some(json!({"type":kind,"content":content}))
            }
            _ => None,
        }
    }
    project(doc).filter(|v| v["type"] == "doc").unwrap_or_else(empty_doc)
}

/// Normalizes a document before it is persisted on a page: issue embeds keep only their identity and unsafe URLs are removed.
pub fn sanitize_doc_for_page(doc: &Value) -> Value {
    let mut sanitized = sanitize_node(doc).unwrap_or_else(empty_doc);
    if sanitized.get("type").and_then(Value::as_str) != Some("doc") {
        sanitized = json!({ "type": "doc", "content": [sanitized] });
    }
    let empty = sanitized
        .get("content")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty);
    if empty {
        sanitized["content"] = json!([{ "type": "paragraph" }]);
    }
    sanitized
}

fn sanitize_node(node: &Value) -> Option<Value> {
    let obj = node.as_object()?;
    let node_type = obj.get("type").and_then(Value::as_str)?;

    match node_type {
        "issueEmbed" => {
            let key = attr_str(node, "issue_key")?.trim().to_uppercase();
            if !is_issue_key(&key) {
                return None;
            }
            let issue_id = node.get("attrs").and_then(|a| a.get("issue_id")).and_then(value_as_u64);
            return Some(json!({
                "type": "issueEmbed",
                "attrs": { "issue_id": issue_id, "issue_key": key },
            }));
        }
        "image" | "mediaEmbed" => {
            let src = attr_str(node, "src").unwrap_or_default();
            if !is_safe_url(&src) {
                return None;
            }
        }
        "smartLink" => {
            let url = attr_str(node, "url").unwrap_or_default();
            if !is_safe_url(&url) {
                return None;
            }
        }
        _ => {}
    }

    let mut out = Map::new();
    for (key, value) in obj {
        match key.as_str() {
            "content" => {
                let children: Vec<Value> = value
                    .as_array()
                    .map(|items| items.iter().filter_map(sanitize_node).collect())
                    .unwrap_or_default();
                out.insert(key.clone(), Value::Array(children));
            }
            "marks" => {
                let marks: Vec<Value> = value
                    .as_array()
                    .map(|items| items.iter().filter(|m| is_safe_mark(m)).cloned().collect())
                    .unwrap_or_default();
                if !marks.is_empty() {
                    out.insert(key.clone(), Value::Array(marks));
                }
            }
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    Some(Value::Object(out))
}

fn is_safe_mark(mark: &Value) -> bool {
    match mark.get("type").and_then(Value::as_str) {
        Some("link") => mark
            .get("attrs")
            .and_then(|a| a.get("href"))
            .and_then(Value::as_str)
            .is_some_and(is_safe_url),
        Some(_) => true,
        None => false,
    }
}

pub fn extract_issue_keys(doc: &Value) -> Vec<String> {
    let mut keys = Vec::new();
    let mut seen = HashSet::new();
    collect_issue_embed_keys(doc, &mut keys, &mut seen);

    for key in scan_issue_keys(&extract_text(doc)) {
        if seen.insert(key.clone()) {
            keys.push(key);
        }
    }
    keys
}

fn collect_issue_embed_keys(node: &Value, keys: &mut Vec<String>, seen: &mut HashSet<String>) {
    if node.get("type").and_then(Value::as_str) == Some("issueEmbed")
        && let Some(key) = attr_str(node, "issue_key")
    {
        let key = key.trim().to_uppercase();
        if is_issue_key(&key) && seen.insert(key.clone()) {
            keys.push(key);
        }
    }
    for child in children(node) {
        collect_issue_embed_keys(child, keys, seen);
    }
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub fn is_issue_key(candidate: &str) -> bool {
    scan_issue_keys(candidate).first().is_some_and(|k| k == candidate)
}

fn scan_issue_keys(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut keys = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let at_boundary = i == 0 || !is_word_char(chars[i - 1]);
        if !at_boundary || !chars[i].is_ascii_uppercase() {
            i += 1;
            continue;
        }

        let mut j = i + 1;
        while j < chars.len() && (chars[j].is_ascii_uppercase() || chars[j].is_ascii_digit()) {
            j += 1;
        }
        let prefix_len = j - i;
        if !(2..=10).contains(&prefix_len) || j >= chars.len() || chars[j] != '-' {
            i = j.max(i + 1);
            continue;
        }

        let digits_start = j + 1;
        let mut k = digits_start;
        while k < chars.len() && chars[k].is_ascii_digit() {
            k += 1;
        }
        if k > digits_start && (k == chars.len() || !is_word_char(chars[k])) {
            keys.push(chars[i..k].iter().collect());
        }
        i = k.max(i + 1);
    }

    keys
}

pub fn extract_page_links(doc: &Value) -> Vec<u64> {
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    collect_page_links(doc, &mut ids, &mut seen);
    ids
}

fn collect_page_links(node: &Value, ids: &mut Vec<u64>, seen: &mut HashSet<u64>) {
    if node.get("type").and_then(Value::as_str) == Some("pageEmbed")
        && let Some(id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64)
        && seen.insert(id)
    {
        ids.push(id);
    }

    if let Some(marks) = node.get("marks").and_then(Value::as_array) {
        for mark in marks {
            if mark.get("type").and_then(Value::as_str) == Some("link")
                && let Some(href) = mark.get("attrs").and_then(|a| a.get("href")).and_then(Value::as_str)
                && let Some(id) = page_id_from_href(href)
                && seen.insert(id)
            {
                ids.push(id);
            }
        }
    }

    for child in children(node) {
        collect_page_links(child, ids, seen);
    }
}

fn page_id_from_href(href: &str) -> Option<u64> {
    let href = href.trim();
    let path = match href.find("://") {
        Some(idx) => {
            let rest = &href[idx + 3..];
            &rest[rest.find('/')?..]
        }
        None => href,
    };
    if !path.starts_with('/') {
        return None;
    }
    let path = path.split(['?', '#']).next()?.trim_end_matches('/');
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match segments.as_slice() {
        ["docs", id] | ["projects", _, "docs", id] => id.parse().ok(),
        _ => None,
    }
}

pub fn heading_slug(text: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for c in text.trim().to_lowercase().chars() {
        if c.is_alphanumeric() {
            slug.push(c);
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() { "section".to_owned() } else { slug }
}

pub fn extract_headings(doc: &Value) -> Vec<DocHeading> {
    let mut headings = Vec::new();
    let mut used: HashMap<String, usize> = HashMap::new();
    collect_headings(doc, &mut headings, &mut used);
    headings
}

fn collect_headings(node: &Value, headings: &mut Vec<DocHeading>, used: &mut HashMap<String, usize>) {
    if node.get("type").and_then(Value::as_str) == Some("heading") {
        let level = heading_level(node);
        let text = inline_plain(node);
        if (1..=3).contains(&level) && !text.trim().is_empty() {
            let base = heading_slug(&text);
            let count = used.entry(base.clone()).or_insert(0);
            *count += 1;
            let id = if *count == 1 { base } else { format!("{base}-{count}") };
            headings.push(DocHeading {
                level,
                text: text.trim().to_owned(),
                id,
            });
        }
        return;
    }
    for child in children(node) {
        collect_headings(child, headings, used);
    }
}

pub fn doc_stats(doc: &Value) -> DocStats {
    let text = extract_text(doc);
    let words = text.split_whitespace().count();
    let characters = text.chars().filter(|c| *c != '\n').count();
    let mut paragraphs = 0;
    count_paragraphs(doc, &mut paragraphs);

    DocStats {
        words,
        characters,
        paragraphs,
        reading_time_seconds: (words * 60).div_ceil(200),
    }
}

fn count_paragraphs(node: &Value, count: &mut usize) {
    if matches!(node.get("type").and_then(Value::as_str), Some("paragraph" | "heading"))
        && !inline_plain(node).trim().is_empty()
    {
        *count += 1;
    }
    for child in children(node) {
        count_paragraphs(child, count);
    }
}

pub fn to_markdown(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
) -> String {
    let ctx = RenderContext {
        include_assets,
        issue_summaries,
        headings: extract_headings(doc),
    };
    let mut blocks = Vec::new();
    if !title.trim().is_empty() {
        blocks.push(format!("# {}", md_escape_inline(title.trim())));
    }
    blocks.extend(md_blocks(children(doc), &ctx));
    let mut out = blocks.join("\n\n");
    out.push('\n');
    out
}

pub fn to_clean_html(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
) -> String {
    let ctx = RenderContext {
        include_assets,
        issue_summaries,
        headings: extract_headings(doc),
    };
    let mut out = String::new();
    if !title.trim().is_empty() {
        out.push_str(&format!("<h1 class=\"doc-title\">{}</h1>", html_escape(title.trim())));
    }
    let mut heading_cursor = 0;
    html_children(doc, &ctx, &mut heading_cursor, &mut out);
    if out.is_empty() { "<p></p>".to_owned() } else { out }
}

struct RenderContext<'a> {
    include_assets: bool,
    issue_summaries: &'a HashMap<String, String>,
    headings: Vec<DocHeading>,
}

impl RenderContext<'_> {
    fn issue_label(&self, key: &str) -> String {
        match self.issue_summaries.get(key) {
            Some(summary) if !summary.is_empty() => format!("[{key}] {summary}"),
            _ => format!("[{key}]"),
        }
    }
}

fn children(node: &Value) -> &[Value] {
    node.get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn attr_str(node: &Value, key: &str) -> Option<String> {
    let value = node.get("attrs")?.get(key)?;
    match value {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn value_as_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
}

fn push_inline_token(out: &mut String, token: &str) {
    if !out.is_empty() && !out.ends_with(['\n', ' ']) {
        out.push(' ');
    }
    out.push_str(token.trim());
    out.push(' ');
}

fn heading_level(node: &Value) -> u8 {
    node.get("attrs")
        .and_then(|a| a.get("level"))
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 6) as u8
}

fn inline_plain(node: &Value) -> String {
    let mut out = String::new();
    collect_text(node, &mut out);
    out.trim().to_owned()
}

fn raw_text(node: &Value) -> String {
    children(node)
        .iter()
        .filter_map(|t| t.get("text").and_then(Value::as_str))
        .collect()
}

pub fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn safe_href(raw: &str) -> Option<String> {
    is_safe_url(raw).then(|| html_escape(raw.trim()))
}

fn callout_tone(node: &Value) -> String {
    match attr_str(node, "tone").as_deref() {
        Some(tone @ ("info" | "warning" | "success" | "danger" | "neutral")) => tone.to_owned(),
        _ => "info".to_owned(),
    }
}

fn html_children(node: &Value, ctx: &RenderContext<'_>, cursor: &mut usize, out: &mut String) {
    for child in children(node) {
        html_node(child, ctx, cursor, out);
    }
}

fn html_node(node: &Value, ctx: &RenderContext<'_>, cursor: &mut usize, out: &mut String) {
    let node_type = node.get("type").and_then(Value::as_str).unwrap_or_default();
    let inner = |out: &mut String, cursor: &mut usize| html_children(node, ctx, cursor, out);

    match node_type {
        "text" => out.push_str(&html_text(node)),
        "paragraph" => {
            out.push_str("<p>");
            inner(out, cursor);
            out.push_str("</p>");
        }
        "heading" => {
            let level = heading_level(node);
            let text = inline_plain(node);
            let id = if (1..=3).contains(&level) && !text.is_empty() {
                let heading = ctx.headings.get(*cursor).map(|h| h.id.clone());
                *cursor += 1;
                heading
            } else {
                None
            };
            match id {
                Some(id) => out.push_str(&format!("<h{level} id=\"{}\">", html_escape(&id))),
                None => out.push_str(&format!("<h{level}>")),
            }
            inner(out, cursor);
            out.push_str(&format!("</h{level}>"));
        }
        "bulletList" => {
            out.push_str("<ul>");
            inner(out, cursor);
            out.push_str("</ul>");
        }
        "orderedList" => {
            let start = node
                .get("attrs")
                .and_then(|a| a.get("start"))
                .and_then(Value::as_u64)
                .unwrap_or(1);
            if start == 1 {
                out.push_str("<ol>");
            } else {
                out.push_str(&format!("<ol start=\"{start}\">"));
            }
            inner(out, cursor);
            out.push_str("</ol>");
        }
        "listItem" => {
            out.push_str("<li>");
            inner(out, cursor);
            out.push_str("</li>");
        }
        "taskList" => {
            out.push_str("<ul class=\"task-list\" data-type=\"taskList\">");
            inner(out, cursor);
            out.push_str("</ul>");
        }
        "taskItem" => {
            let checked = node
                .get("attrs")
                .and_then(|a| a.get("checked"))
                .and_then(Value::as_bool)
                == Some(true);
            out.push_str(&format!(
                "<li class=\"task-item\" data-checked=\"{checked}\"><input type=\"checkbox\" disabled{}> <div>",
                if checked { " checked" } else { "" }
            ));
            inner(out, cursor);
            out.push_str("</div></li>");
        }
        "blockquote" => {
            out.push_str("<blockquote>");
            inner(out, cursor);
            out.push_str("</blockquote>");
        }
        "codeBlock" => {
            let lang = attr_str(node, "language")
                .filter(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '+'));
            match lang {
                Some(lang) => out.push_str(&format!("<pre><code class=\"language-{lang}\">")),
                None => out.push_str("<pre><code>"),
            }
            out.push_str(&html_escape(&raw_text(node)));
            out.push_str("</code></pre>");
        }
        "horizontalRule" => out.push_str("<hr>"),
        "hardBreak" => out.push_str("<br>"),
        "table" => {
            out.push_str("<table>");
            inner(out, cursor);
            out.push_str("</table>");
        }
        "tableRow" => {
            out.push_str("<tr>");
            inner(out, cursor);
            out.push_str("</tr>");
        }
        "tableHeader" | "tableCell" => {
            let tag = if node_type == "tableHeader" { "th" } else { "td" };
            let mut attrs = String::new();
            for span in ["colspan", "rowspan"] {
                if let Some(n) = node.get("attrs").and_then(|a| a.get(span)).and_then(Value::as_u64)
                    && n > 1
                {
                    attrs.push_str(&format!(" {span}=\"{n}\""));
                }
            }
            out.push_str(&format!("<{tag}{attrs}>"));
            inner(out, cursor);
            out.push_str(&format!("</{tag}>"));
        }
        "image" => {
            if ctx.include_assets
                && let Some(src) = attr_str(node, "src").and_then(|s| safe_href(&s))
            {
                let alt = html_escape(&attr_str(node, "alt").unwrap_or_default());
                out.push_str(&format!("<img src=\"{src}\" alt=\"{alt}\">"));
            }
        }
        "mediaEmbed" => {
            if ctx.include_assets
                && let Some(src) = attr_str(node, "src").and_then(|s| safe_href(&s))
            {
                let name = html_escape(&attr_str(node, "filename").unwrap_or_else(|| "Attachment".to_owned()));
                let kind = attr_str(node, "kind").unwrap_or_default();
                if kind == "video" {
                    out.push_str(&format!("<video controls src=\"{src}\"></video>"));
                } else {
                    out.push_str(&format!("<p class=\"media-embed\"><a href=\"{src}\">{name}</a></p>"));
                }
            }
        }
        "callout" => {
            let tone = callout_tone(node);
            let icon = attr_str(node, "icon").map(|i| html_escape(&i)).unwrap_or_default();
            out.push_str(&format!(
                "<div class=\"callout callout-{tone}\" data-tone=\"{tone}\"><span class=\"callout-icon\">{icon}</span><div class=\"callout-body\">"
            ));
            inner(out, cursor);
            out.push_str("</div></div>");
        }
        "toggleBlock" => {
            let open = node.get("attrs").and_then(|a| a.get("open")).and_then(Value::as_bool) == Some(true);
            let title = html_escape(&attr_str(node, "title").unwrap_or_default());
            out.push_str(&format!(
                "<details class=\"toggle-block\"{}><summary>{title}</summary>",
                if open { " open" } else { "" }
            ));
            inner(out, cursor);
            out.push_str("</details>");
        }
        "tocBlock" => {
            out.push_str("<nav class=\"toc\"><ul>");
            for heading in &ctx.headings {
                out.push_str(&format!(
                    "<li class=\"toc-level-{}\"><a href=\"#{}\">{}</a></li>",
                    heading.level,
                    html_escape(&heading.id),
                    html_escape(&heading.text)
                ));
            }
            out.push_str("</ul></nav>");
        }
        "issueEmbed" => {
            if let Some(key) = attr_str(node, "issue_key") {
                out.push_str(&format!(
                    "<span class=\"issue-embed\" data-issue-key=\"{}\">{}</span>",
                    html_escape(&key),
                    html_escape(&ctx.issue_label(&key))
                ));
            }
        }
        "pageEmbed" => {
            if let Some(id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64) {
                let title = html_escape(&attr_str(node, "title").unwrap_or_else(|| "Untitled".to_owned()));
                out.push_str(&format!("<a class=\"page-embed\" href=\"/docs/{id}\">{title}</a>"));
            }
        }
        "smartLink" => {
            if let Some(href) = attr_str(node, "url").and_then(|u| safe_href(&u)) {
                let label =
                    html_escape(&attr_str(node, "title").unwrap_or_else(|| attr_str(node, "url").unwrap_or_default()));
                out.push_str(&format!(
                    "<a class=\"smart-link\" href=\"{href}\" rel=\"noopener noreferrer\">{label}</a>"
                ));
            }
        }
        "mention" => {
            let label = attr_str(node, "label")
                .or_else(|| attr_str(node, "id"))
                .unwrap_or_default();
            let label = label.trim_start_matches('@');
            out.push_str(&format!("<span class=\"mention\">@{}</span>", html_escape(label)));
        }
        _ => inner(out, cursor),
    }
}

fn html_text(node: &Value) -> String {
    let text = node.get("text").and_then(Value::as_str).unwrap_or_default();
    let mut html = html_escape(text);
    let Some(marks) = node.get("marks").and_then(Value::as_array) else {
        return html;
    };
    for mark in marks {
        let attrs = mark.get("attrs");
        html = match mark.get("type").and_then(Value::as_str).unwrap_or_default() {
            "bold" => format!("<strong>{html}</strong>"),
            "italic" => format!("<em>{html}</em>"),
            "strike" => format!("<s>{html}</s>"),
            "underline" => format!("<u>{html}</u>"),
            "code" => format!("<code>{html}</code>"),
            "highlight" => format!("<mark>{html}</mark>"),
            "commentHighlight" => {
                let anchor = attrs
                    .and_then(|a| a.get("anchorId"))
                    .and_then(Value::as_str)
                    .map(html_escape)
                    .unwrap_or_default();
                format!("<mark class=\"comment-highlight\" data-anchor-id=\"{anchor}\">{html}</mark>")
            }
            "link" => match attrs
                .and_then(|a| a.get("href"))
                .and_then(Value::as_str)
                .and_then(safe_href)
            {
                Some(href) => format!("<a href=\"{href}\" rel=\"noopener noreferrer\">{html}</a>"),
                None => html,
            },
            _ => html,
        };
    }
    html
}

fn md_escape_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn md_inline(nodes: &[Value], ctx: &RenderContext<'_>) -> String {
    let mut out = String::new();
    for node in nodes {
        match node.get("type").and_then(Value::as_str).unwrap_or_default() {
            "text" => out.push_str(&md_text(node)),
            "hardBreak" => out.push_str("  \n"),
            "mention" => {
                let label = attr_str(node, "label")
                    .or_else(|| attr_str(node, "id"))
                    .unwrap_or_default();
                out.push('@');
                out.push_str(&md_escape_inline(label.trim_start_matches('@')));
            }
            "issueEmbed" => {
                if let Some(key) = attr_str(node, "issue_key").filter(|k| is_issue_key(k)) {
                    out.push_str(&format!("[{key}]"));
                    if let Some(summary) = ctx.issue_summaries.get(&key).filter(|s| !s.is_empty()) {
                        out.push(' ');
                        out.push_str(&md_escape_inline(summary));
                    }
                }
            }
            "pageEmbed" => {
                if let Some(id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64) {
                    let title = attr_str(node, "title").unwrap_or_else(|| "Untitled".to_owned());
                    out.push_str(&format!("[{}](/docs/{id})", md_escape_inline(&title)));
                }
            }
            "image" => {
                if ctx.include_assets
                    && let Some(src) = attr_str(node, "src").filter(|s| is_safe_url(s))
                {
                    let alt = attr_str(node, "alt").unwrap_or_default();
                    out.push_str(&format!("![{}]({src})", md_escape_inline(&alt)));
                }
            }
            _ => out.push_str(&md_inline(children(node), ctx)),
        }
    }
    out
}

fn md_text(node: &Value) -> String {
    let text = node.get("text").and_then(Value::as_str).unwrap_or_default();
    let marks: Vec<&Value> = node
        .get("marks")
        .and_then(Value::as_array)
        .map(|m| m.iter().collect())
        .unwrap_or_default();
    let is_code = marks
        .iter()
        .any(|m| m.get("type").and_then(Value::as_str) == Some("code"));
    let mut out = if is_code {
        format!("`{}`", text.replace('`', "'"))
    } else {
        md_escape_inline(text)
    };
    for mark in marks {
        out = match mark.get("type").and_then(Value::as_str).unwrap_or_default() {
            "bold" => format!("**{out}**"),
            "italic" => format!("*{out}*"),
            "strike" => format!("~~{out}~~"),
            "link" => match mark
                .get("attrs")
                .and_then(|a| a.get("href"))
                .and_then(Value::as_str)
                .filter(|h| is_safe_url(h))
            {
                Some(href) => format!("[{out}]({})", href.trim()),
                None => out,
            },
            _ => out,
        };
    }
    out
}

fn md_blocks(nodes: &[Value], ctx: &RenderContext<'_>) -> Vec<String> {
    nodes.iter().filter_map(|node| md_block(node, ctx)).collect()
}

fn md_prefix_lines(block: &str, first: &str, rest: &str) -> String {
    block
        .lines()
        .enumerate()
        .map(|(i, line)| {
            let prefix = if i == 0 { first } else { rest };
            if line.is_empty() && i > 0 {
                prefix.trim_end().to_owned()
            } else {
                format!("{prefix}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn md_list_item(node: &Value, marker: &str, ctx: &RenderContext<'_>) -> String {
    let body = md_blocks(children(node), ctx).join("\n");
    let indent = " ".repeat(marker.chars().count());
    md_prefix_lines(if body.is_empty() { " " } else { &body }, marker, &indent)
}

fn md_block(node: &Value, ctx: &RenderContext<'_>) -> Option<String> {
    let node_type = node.get("type").and_then(Value::as_str).unwrap_or_default();
    let block = match node_type {
        "paragraph" => md_inline(children(node), ctx),
        "heading" => format!(
            "{} {}",
            "#".repeat(heading_level(node) as usize),
            md_inline(children(node), ctx)
        ),
        "bulletList" => children(node)
            .iter()
            .map(|item| md_list_item(item, "- ", ctx))
            .collect::<Vec<_>>()
            .join("\n"),
        "orderedList" => {
            let start = node
                .get("attrs")
                .and_then(|a| a.get("start"))
                .and_then(Value::as_u64)
                .unwrap_or(1);
            children(node)
                .iter()
                .enumerate()
                .map(|(i, item)| md_list_item(item, &format!("{}. ", start + i as u64), ctx))
                .collect::<Vec<_>>()
                .join("\n")
        }
        "taskList" => children(node)
            .iter()
            .map(|item| {
                let checked = item
                    .get("attrs")
                    .and_then(|a| a.get("checked"))
                    .and_then(Value::as_bool)
                    == Some(true);
                md_list_item(item, if checked { "- [x] " } else { "- [ ] " }, ctx)
            })
            .collect::<Vec<_>>()
            .join("\n"),
        "blockquote" => md_prefix_lines(&md_blocks(children(node), ctx).join("\n\n"), "> ", "> "),
        "callout" => {
            let label = match callout_tone(node).as_str() {
                "warning" => "WARNING",
                "success" => "TIP",
                "danger" => "CAUTION",
                _ => "NOTE",
            };
            let body = md_blocks(children(node), ctx).join("\n\n");
            md_prefix_lines(&format!("[!{label}]\n{body}"), "> ", "> ")
        }
        "toggleBlock" => {
            let title = attr_str(node, "title").unwrap_or_default();
            let body = md_blocks(children(node), ctx).join("\n\n");
            format!(
                "<details>\n<summary>{}</summary>\n\n{body}\n\n</details>",
                html_escape(&title)
            )
        }
        "codeBlock" => {
            let lang = attr_str(node, "language").unwrap_or_default();
            let code = raw_text(node);
            let fence = if code.contains("```") { "~~~~" } else { "```" };
            format!("{fence}{lang}\n{code}\n{fence}")
        }
        "horizontalRule" => "---".to_owned(),
        "table" => md_table(node, ctx),
        "image" => md_inline(std::slice::from_ref(node), ctx),
        "mediaEmbed" => {
            if !ctx.include_assets {
                return None;
            }
            let src = attr_str(node, "src").filter(|s| is_safe_url(s))?;
            let name = attr_str(node, "filename").unwrap_or_else(|| "Attachment".to_owned());
            format!("[{}]({src})", md_escape_inline(&name))
        }
        "smartLink" => {
            let url = attr_str(node, "url").filter(|s| is_safe_url(s))?;
            let title = attr_str(node, "title").unwrap_or_else(|| url.clone());
            format!("[{}]({url})", md_escape_inline(&title))
        }
        "tocBlock" => {
            if ctx.headings.is_empty() {
                return None;
            }
            ctx.headings
                .iter()
                .map(|h| {
                    format!(
                        "{}- [{}](#{})",
                        "  ".repeat(h.level.saturating_sub(1) as usize),
                        md_escape_inline(&h.text),
                        h.id
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        "issueEmbed" | "pageEmbed" | "text" | "mention" => md_inline(std::slice::from_ref(node), ctx),
        _ => md_blocks(children(node), ctx).join("\n\n"),
    };

    (!block.trim().is_empty()).then_some(block)
}

fn md_table(node: &Value, ctx: &RenderContext<'_>) -> String {
    let rows: Vec<Vec<String>> = children(node)
        .iter()
        .map(|row| {
            children(row)
                .iter()
                .map(|cell| {
                    md_blocks(children(cell), ctx)
                        .join(" ")
                        .replace('\n', " ")
                        .replace('|', "\\|")
                })
                .collect()
        })
        .collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return String::new();
    }

    let mut lines = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let mut cells = row.clone();
        cells.resize(width, String::new());
        lines.push(format!("| {} |", cells.join(" | ")));
        if i == 0 {
            lines.push(format!("|{}|", vec![" --- "; width].join("|")));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_doc() -> Value {
        json!({
            "type": "doc",
            "content": [
                { "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": "Overview" }] },
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "See ORION-12 and " },
                    { "type": "issueEmbed", "attrs": { "issue_id": 7, "issue_key": "ORION-7", "summary": "Secret" } },
                    { "type": "text", "text": " docs", "marks": [{ "type": "link", "attrs": { "href": "/docs/42" } }] }
                ]},
                { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Overview" }] },
                { "type": "callout", "attrs": { "tone": "warning", "icon": "!" }, "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Careful <b>" }] }
                ]},
                { "type": "toggleBlock", "attrs": { "title": "More", "open": false }, "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Hidden" }] }
                ]},
                { "type": "taskList", "content": [
                    { "type": "taskItem", "attrs": { "checked": true }, "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "Done" }] }
                    ]}
                ]},
                { "type": "pageEmbed", "attrs": { "page_id": 9, "title": "Runbook" } },
                { "type": "paragraph", "content": [
                    { "type": "text", "text": "bad", "marks": [{ "type": "link", "attrs": { "href": "javascript:alert(1)" } }] }
                ]},
                { "type": "image", "attrs": { "src": "data:image/png;base64,AAA" } }
            ]
        })
    }

    #[test]
    fn sanitize_strips_cached_issue_fields_and_unsafe_urls() {
        let clean = sanitize_doc_for_page(&sample_doc());
        let text = clean.to_string();
        assert!(!text.contains("Secret"));
        assert!(!text.contains("javascript:"));
        assert!(!text.contains("data:image"));
        assert!(text.contains("ORION-7"));
    }

    #[test]
    fn extracts_issue_keys_page_links_and_headings() {
        let doc = sample_doc();
        assert_eq!(
            extract_issue_keys(&doc),
            vec!["ORION-7".to_owned(), "ORION-12".to_owned()]
        );
        assert_eq!(extract_page_links(&doc), vec![42, 9]);
        let headings = extract_headings(&doc);
        assert_eq!(headings.len(), 2);
        assert_eq!(headings[0].id, "overview");
        assert_eq!(headings[1].id, "overview-2");
        assert!(!is_issue_key("orion-1"));
        assert!(is_issue_key("AB-1"));
    }

    #[test]
    fn renders_markdown_and_escaped_html() {
        let doc = sanitize_doc_for_page(&sample_doc());
        let mut summaries = HashMap::new();
        summaries.insert("ORION-7".to_owned(), "(Restricted)".to_owned());

        let md = to_markdown("Spec", &doc, true, &summaries);
        assert!(md.starts_with("# Spec"));
        assert!(md.contains("> [!WARNING]"));
        assert!(md.contains("- [x] Done"));
        assert!(md.contains("[ORION-7] (Restricted)"));

        let html = to_clean_html("", &doc, true, &HashMap::new());
        assert!(html.contains("<h1 id=\"overview\">"));
        assert!(html.contains("Careful &lt;b&gt;"));
        assert!(html.contains("<details class=\"toggle-block\">"));
        assert!(!html.contains("javascript:"));
        assert!(html.contains("[ORION-7]"));

        let stats = doc_stats(&doc);
        assert!(stats.words > 5);
        assert!(stats.reading_time_seconds > 0);
    }
}
