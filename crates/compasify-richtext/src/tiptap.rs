use std::collections::{BTreeMap, HashMap, HashSet};

use ego_tree::NodeRef;
use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use scraper::{Html, Node};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::drawio;
use crate::macro_context::MacroRenderContext;

pub const MAX_HTML_DEPTH: usize = 64;
const MAX_COLLAPSE_TEXT_LEN: usize = 500;
const MAX_ATTR_TEXT_LEN: usize = 2_000;
const MAX_MATH_INLINE_LEN: usize = 4_096;
const MAX_MATH_BLOCK_LEN: usize = 16_384;
const MAX_MERMAID_CODE_LEN: usize = 32_768;
const MAX_TABLE_SPAN: u64 = 32;
const MAX_PROP_SUMMARY_LEN: usize = 1_000;
const MAX_PROP_OWNER_LEN: usize = 160;
const MAX_PROP_CUSTOM_ENTRIES: usize = 20;
const MAX_PROP_CUSTOM_KEY_LEN: usize = 64;
const MAX_PROP_CUSTOM_VAL_LEN: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtractedMentions {
    pub user_ids: Vec<u64>,
    pub team_ids: Vec<u64>,
    pub team_handles: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFrontmatter {
    pub title: Option<String>,
    pub icon: Option<String>,
    pub access: Option<String>,
    pub labels: Vec<String>,
    pub author: Option<String>,
    pub created_at: Option<String>,
    pub summary: Option<String>,
    pub owner: Option<String>,
    #[serde(default)]
    pub custom: BTreeMap<String, String>,
}

impl PageFrontmatter {
    pub fn to_properties_value(&self) -> Value {
        let mut obj = Map::new();
        if let Some(summary) = self.summary.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert(
                "summary".to_owned(),
                Value::String(truncate_chars(summary, MAX_PROP_SUMMARY_LEN)),
            );
        }
        if let Some(owner) = self.owner.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert(
                "owner".to_owned(),
                Value::String(truncate_chars(owner, MAX_PROP_OWNER_LEN)),
            );
        }
        if !self.custom.is_empty() {
            let mut custom_obj = Map::new();
            for (k, v) in self.custom.iter().take(MAX_PROP_CUSTOM_ENTRIES) {
                let key = truncate_chars(k.trim(), MAX_PROP_CUSTOM_KEY_LEN);
                let val = truncate_chars(v.trim(), MAX_PROP_CUSTOM_VAL_LEN);
                if !key.is_empty() && !val.is_empty() {
                    custom_obj.insert(key, Value::String(val));
                }
            }
            if !custom_obj.is_empty() {
                obj.insert("custom".to_owned(), Value::Object(custom_obj));
            }
        }
        Value::Object(obj)
    }
}

pub fn sanitize_page_properties(raw: &Value) -> Result<Value, String> {
    let Some(obj) = raw.as_object() else {
        return Err("Page properties must be a JSON object.".to_owned());
    };
    let mut out = Map::new();
    if let Some(summary_val) = obj.get("summary") {
        match summary_val {
            Value::Null => {}
            Value::String(s) => {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    if trimmed.chars().count() > MAX_PROP_SUMMARY_LEN {
                        return Err(format!("Summary must be {MAX_PROP_SUMMARY_LEN} characters or fewer."));
                    }
                    out.insert("summary".to_owned(), Value::String(trimmed.to_owned()));
                }
            }
            _ => return Err("Summary property must be a string.".to_owned()),
        }
    }
    if let Some(owner_val) = obj.get("owner") {
        match owner_val {
            Value::Null => {}
            Value::String(s) => {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    if trimmed.chars().count() > MAX_PROP_OWNER_LEN {
                        return Err(format!("Owner must be {MAX_PROP_OWNER_LEN} characters or fewer."));
                    }
                    out.insert("owner".to_owned(), Value::String(trimmed.to_owned()));
                }
            }
            _ => return Err("Owner property must be a string.".to_owned()),
        }
    }
    if let Some(custom_val) = obj.get("custom") {
        match custom_val {
            Value::Null => {}
            Value::Object(map) => {
                if map.len() > MAX_PROP_CUSTOM_ENTRIES {
                    return Err(format!(
                        "At most {MAX_PROP_CUSTOM_ENTRIES} custom properties are allowed."
                    ));
                }
                let mut custom_out = Map::new();
                for (k, v) in map {
                    let key = k.trim();
                    if key.is_empty() || key.chars().count() > MAX_PROP_CUSTOM_KEY_LEN {
                        return Err(format!(
                            "Custom property keys must be 1..={MAX_PROP_CUSTOM_KEY_LEN} characters."
                        ));
                    }
                    let Some(val_str) = v.as_str() else {
                        return Err("Custom property values must be strings.".to_owned());
                    };
                    let val = val_str.trim();
                    if val.chars().count() > MAX_PROP_CUSTOM_VAL_LEN {
                        return Err(format!(
                            "Custom property values must be {MAX_PROP_CUSTOM_VAL_LEN} characters or fewer."
                        ));
                    }
                    if !val.is_empty() {
                        custom_out.insert(key.to_owned(), Value::String(val.to_owned()));
                    }
                }
                if !custom_out.is_empty() {
                    out.insert("custom".to_owned(), Value::Object(custom_out));
                }
            }
            _ => return Err("Custom properties must be an object.".to_owned()),
        }
    }
    Ok(Value::Object(out))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedInlineTask {
    pub task_key: String,
    pub body_text: String,
    pub checked: bool,
    pub assignee_id: Option<u64>,
    pub due_date: Option<String>,
    pub position: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtractedExcerpt {
    pub name: Option<String>,
    pub hidden: bool,
    pub content: Vec<Value>,
}

pub use crate::issue_markdown::markdown_to_issue_doc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnresolvedLinkKind {
    WikiPage {
        target: String,
        label: Option<String>,
    },
    RelativeDoc {
        path: String,
        label: Option<String>,
    },
    RelativeAsset {
        path: String,
        alt: Option<String>,
        is_image: bool,
    },
    IssueKey {
        key: String,
    },
    RemoteImage {
        url: String,
        alt: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnresolvedDocLink {
    pub placeholder_token: String,
    pub kind: UnresolvedLinkKind,
}

#[derive(Clone, Debug, Default)]
pub struct ImportLinkContext {
    pub known_issue_keys: HashMap<String, u64>,
}

#[derive(Clone, Debug)]
pub struct MarkdownImportResult {
    pub doc: Value,
    pub frontmatter: PageFrontmatter,
    pub inferred_title: Option<String>,
    pub unresolved_links: Vec<UnresolvedDocLink>,
}

fn has_mark(node: &Value, mark_type: &str) -> bool {
    node.get("marks").and_then(Value::as_array).is_some_and(|marks| {
        marks
            .iter()
            .any(|m| m.get("type").and_then(Value::as_str) == Some(mark_type))
    })
}

/// The document without its pending suggestions: suggested insertions are left out and text
/// suggested for deletion stays, unmarked.
pub fn approved_document(doc: &Value) -> Value {
    let mut node = doc.clone();
    if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
        marks.retain(|m| m.get("type").and_then(Value::as_str) != Some("suggestionDelete"));
    }
    if let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) {
        *content = content
            .iter()
            .filter(|child| !has_mark(child, "suggestionInsert"))
            .map(approved_document)
            .collect();
    }
    node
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
            // Text is read as last approved: a suggested insertion is not part of it yet.
            if has_mark(node, "suggestionInsert") {
                return;
            }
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
        "statusBadge" => {
            if let Some(label) = attr_str(node, "label") {
                push_inline_token(out, &label);
            }
            return;
        }
        "dateInline" => {
            if let Some(date) = attr_str(node, "date") {
                push_inline_token(out, &date);
            }
            return;
        }
        "anchor" => return,
        "drawioBlock" => {
            let (title, xml) = drawio_attrs(node);
            out.push_str(&drawio::searchable_text(&title, &xml));
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            return;
        }
        "mermaidBlock" => {
            if let Some(code) = attr_str(node, "code") {
                out.push_str(&code);
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            return;
        }
        "excerptInclude" | "contentByLabel" | "pagePropertiesReport" | "inlineTasksReport" | "inlineDatabase" => {
            return;
        }
        "jqlIssuesBlock" => {
            if let Some(name) = attr_str(node, "saved_filter_name") {
                push_inline_token(out, &name);
            } else if let Some(jql) = attr_str(node, "jql") {
                push_inline_token(out, &jql);
            }
            return;
        }
        "openApiBlock" => {
            if let Some(title) = attr_str(node, "title") {
                push_inline_token(out, &title);
            }
            return;
        }
        "syncedBlock" => {
            if node
                .get("attrs")
                .and_then(|a| a.get("restricted"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                return;
            }
        }
        "mathInline" => {
            if let Some(latex) = attr_str(node, "latex") {
                push_inline_token(out, &latex);
            }
            return;
        }
        "mathBlock" => {
            if let Some(latex) = attr_str(node, "latex") {
                out.push_str(&latex);
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            return;
        }
        "footnoteReference" => {
            if let Some(id) = attr_str(node, "id") {
                out.push_str(&format!("[^{id}]"));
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
        "tabPanel" => {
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
            | "footnoteDefinition"
            | "layoutColumn"
            | "tabPanel"
            | "excerpt"
            | "syncedBlock"
    ) && !out.ends_with('\n')
    {
        out.push('\n');
    } else if matches!(node_type, "tableCell" | "tableHeader") && !out.ends_with(' ') && !out.ends_with('\n') {
        out.push(' ');
    }
}

pub fn extract_inline_tasks(doc: &Value) -> Vec<ExtractedInlineTask> {
    let mut tasks = Vec::new();
    collect_inline_tasks(doc, &mut tasks);
    tasks
}

fn collect_inline_tasks(node: &Value, tasks: &mut Vec<ExtractedInlineTask>) {
    if node.get("type").and_then(Value::as_str) == Some("taskItem") {
        let pos = tasks.len() as i32;
        let attrs = node.get("attrs");
        let checked = attrs.and_then(|a| a.get("checked")).and_then(Value::as_bool) == Some(true);

        let mut own_text = String::new();
        for child in children(node) {
            if !matches!(
                child.get("type").and_then(Value::as_str),
                Some("taskList" | "bulletList" | "orderedList")
            ) {
                collect_text(child, &mut own_text);
            }
        }
        let body_text = own_text.trim().to_owned();

        let assignee_id = attrs
            .and_then(|a| a.get("assignee_id"))
            .and_then(value_as_u64)
            .or_else(|| find_first_task_assignee(node));

        let due_date = attrs
            .and_then(|a| a.get("due_date"))
            .and_then(Value::as_str)
            .filter(|d| is_valid_iso_date(d))
            .map(str::to_owned)
            .or_else(|| find_first_task_due_date(node));

        tasks.push(ExtractedInlineTask {
            task_key: format!("t-{pos}"),
            body_text,
            checked,
            assignee_id,
            due_date,
            position: pos,
        });
    }

    for child in children(node) {
        collect_inline_tasks(child, tasks);
    }
}

fn find_first_task_assignee(task_item: &Value) -> Option<u64> {
    for child in children(task_item) {
        if matches!(
            child.get("type").and_then(Value::as_str),
            Some("taskList" | "bulletList" | "orderedList")
        ) {
            continue;
        }
        if let Some(uid) = find_mention_user_id_in_subtree(child) {
            return Some(uid);
        }
    }
    None
}

fn find_mention_user_id_in_subtree(node: &Value) -> Option<u64> {
    if node.get("type").and_then(Value::as_str) == Some("mention")
        && let Some(attrs) = node.get("attrs")
    {
        let kind = attrs.get("type").and_then(Value::as_str).unwrap_or("");
        let id_val = attrs.get("id");
        let id_str = id_val.and_then(Value::as_str).unwrap_or("");
        if kind != "team" && !id_str.starts_with("team:") {
            if let Some(uid) = id_str
                .strip_prefix("user:")
                .and_then(|s| s.parse::<u64>().ok())
                .or_else(|| id_str.parse::<u64>().ok())
                .or_else(|| id_val.and_then(Value::as_u64))
            {
                return Some(uid);
            }
        }
    }
    for child in children(node) {
        if let Some(uid) = find_mention_user_id_in_subtree(child) {
            return Some(uid);
        }
    }
    None
}

fn find_first_task_due_date(task_item: &Value) -> Option<String> {
    for child in children(task_item) {
        if matches!(
            child.get("type").and_then(Value::as_str),
            Some("taskList" | "bulletList" | "orderedList")
        ) {
            continue;
        }
        if let Some(d) = find_date_inline_in_subtree(child) {
            return Some(d);
        }
    }
    None
}

fn find_date_inline_in_subtree(node: &Value) -> Option<String> {
    if node.get("type").and_then(Value::as_str) == Some("dateInline")
        && let Some(date) = node
            .get("attrs")
            .and_then(|a| a.get("date"))
            .and_then(Value::as_str)
            .filter(|d| is_valid_iso_date(d))
    {
        return Some(date.to_owned());
    }
    for child in children(node) {
        if let Some(d) = find_date_inline_in_subtree(child) {
            return Some(d);
        }
    }
    None
}

pub fn extract_excerpts(doc: &Value) -> Vec<ExtractedExcerpt> {
    let mut excerpts = Vec::new();
    collect_excerpts(doc, &mut excerpts);
    excerpts
}

fn collect_excerpts(node: &Value, out: &mut Vec<ExtractedExcerpt>) {
    if node.get("type").and_then(Value::as_str) == Some("excerpt") {
        let attrs = node.get("attrs");
        let name = attrs
            .and_then(|a| a.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| truncate_chars(s, 80));
        let hidden = attrs.and_then(|a| a.get("hidden")).and_then(Value::as_bool) == Some(true);
        let content = children(node).to_vec();
        out.push(ExtractedExcerpt { name, hidden, content });
    }
    for child in children(node) {
        collect_excerpts(child, out);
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
        vec![json!({ "type": "paragraph" })]
    } else {
        text.lines()
            .map(|line| {
                if line.is_empty() {
                    json!({ "type": "paragraph" })
                } else {
                    json!({
                        "type": "paragraph",
                        "content": [{ "type": "text", "text": line }]
                    })
                }
            })
            .collect()
    };

    json!({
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

fn is_import_placeholder_url(raw: &str) -> bool {
    let url = raw.trim();
    if let Some(rest) = url.strip_prefix("compasify-import://") {
        let mut parts = rest.split('/');
        matches!(
            (parts.next(), parts.next(), parts.next()),
            (Some("asset" | "wiki" | "doc"), Some(idx), None)
                if !idx.is_empty() && idx.chars().all(|c| c.is_ascii_digit())
        )
    } else {
        false
    }
}

fn is_safe_url_with_mode(raw: &str, allow_placeholders: bool) -> bool {
    is_safe_url(raw) || (allow_placeholders && is_import_placeholder_url(raw))
}

fn is_relative_doc_or_asset_ref(raw: &str) -> bool {
    let s = raw.trim();
    if s.is_empty()
        || s.chars().any(char::is_control)
        || s.starts_with("//")
        || s.starts_with('#')
        || s.starts_with('/')
    {
        return false;
    }
    // Reject explicit URI schemes (javascript:, data:, vbscript:, mailto:, http:, compasify-import:, etc.).
    let head = s.split(['/', '?', '#']).next().unwrap_or("");
    if head.contains(':') {
        return false;
    }
    true
}

fn looks_like_relative_doc_path(raw: &str) -> bool {
    let path_only = raw.trim().split(['?', '#']).next().unwrap_or("");
    let lower = path_only.to_ascii_lowercase();
    if lower.ends_with(".md")
        || lower.ends_with(".markdown")
        || lower.ends_with(".html")
        || lower.ends_with(".htm")
        || lower.ends_with(".docx")
        || lower.ends_with('/')
    {
        return true;
    }
    let last_segment = path_only.rsplit('/').next().unwrap_or("");
    !last_segment.contains('.')
}

/// Rebuild only ordinary prose. Embedded labels, links and unknown subtrees can
/// carry cached information from resources the reader cannot access.
pub fn agent_document(doc: &Value) -> Value {
    fn project_into(node: &Value, out: &mut Vec<Value>) {
        let Some(kind) = node.get("type").and_then(Value::as_str) else {
            return;
        };
        match kind {
            "text" => {
                let is_sug_delete = node.get("marks").and_then(Value::as_array).is_some_and(|ms| {
                    ms.iter()
                        .any(|m| m.get("type").and_then(Value::as_str) == Some("suggestionDelete"))
                });
                if is_sug_delete {
                    return;
                }
                if node.get("marks").is_some_and(|m| {
                    !m.as_array().is_some_and(|marks| {
                        marks.iter().all(|mark| {
                            matches!(
                                mark["type"].as_str(),
                                Some(
                                    "bold"
                                        | "italic"
                                        | "underline"
                                        | "strike"
                                        | "code"
                                        | "subscript"
                                        | "superscript"
                                        | "textStyle"
                                        | "highlight"
                                        | "commentHighlight"
                                        | "suggestionInsert"
                                )
                            )
                        })
                    })
                }) {
                    return;
                }
                if let Some(text) = node.get("text").and_then(Value::as_str) {
                    out.push(json!({"type": "text", "text": text}));
                }
            }
            "hardBreak" => out.push(json!({"type": kind})),
            "statusBadge" => {
                if let Some(label) = attr_str(node, "label") {
                    out.push(json!({"type": "text", "text": format!("[{}]", label.trim())}));
                }
            }
            "mathInline" => {
                if let Some(latex) = attr_str(node, "latex") {
                    out.push(json!({"type": "text", "text": latex}));
                }
            }
            "mathBlock" => {
                if let Some(latex) = attr_str(node, "latex") {
                    out.push(json!({
                        "type": "codeBlock",
                        "content": [{ "type": "text", "text": latex }]
                    }));
                }
            }
            "footnoteReference" => {
                if let Some(id) = attr_str(node, "id") {
                    out.push(json!({"type": "text", "text": format!("[^{}]", id.trim())}));
                }
            }
            "footnoteDefinition" => {
                for child in children(node) {
                    project_into(child, out);
                }
            }
            "dateInline" => {
                if let Some(date) = attr_str(node, "date") {
                    out.push(json!({"type": "text", "text": date}));
                }
            }
            "drawioBlock" => {
                let (title, xml) = drawio_attrs(node);
                let labels = drawio::searchable_text(&title, &xml);
                out.push(json!({
                    "type": "codeBlock",
                    "content": [{ "type": "text", "text": format!("[draw.io diagram]\n{labels}") }]
                }));
            }
            "mermaidBlock" => {
                let code = attr_str(node, "code").unwrap_or_default();
                out.push(json!({
                    "type": "codeBlock",
                    "attrs": { "language": "mermaid" },
                    "content": if code.is_empty() { vec![] } else { vec![json!({ "type": "text", "text": code })] }
                }));
            }
            "layoutColumns" | "layoutColumn" | "tabsBlock" | "tabPanel" | "excerpt" => {
                for child in children(node) {
                    project_into(child, out);
                }
            }
            "anchor" | "excerptInclude" | "contentByLabel" | "pagePropertiesReport" | "inlineTasksReport" => {}
            "jqlIssuesBlock" | "inlineDatabase" | "syncedBlock" => {
                out.push(json!({
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "[Restricted]" }]
                }));
            }
            "openApiBlock" => {
                let label = attr_str(node, "title")
                    .map(|t| format!("[OpenAPI: {}]", t.trim()))
                    .unwrap_or_else(|| "[OpenAPI Spec]".to_owned());
                out.push(json!({
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": label }]
                }));
            }
            "doc" | "paragraph" | "heading" | "bulletList" | "orderedList" | "listItem" | "blockquote"
            | "codeBlock" | "table" | "tableRow" | "tableHeader" | "tableCell" | "taskList" | "taskItem" => {
                let mut content = Vec::new();
                for child in children(node) {
                    project_into(child, &mut content);
                }
                out.push(json!({"type": kind, "content": content}));
            }
            _ => {}
        }
    }

    let mut projected = Vec::new();
    project_into(doc, &mut projected);
    projected
        .into_iter()
        .next()
        .filter(|v| v["type"] == "doc")
        .unwrap_or_else(empty_doc)
}

/// Normalizes a document before it is persisted on a page: enforces a strict node/attr/mark allowlist,
/// strips cached issue fields, and drops unsafe URLs and unknown node types.
pub fn sanitize_doc_for_page(doc: &Value) -> Value {
    sanitize_doc_internal(doc, false)
}

/// Sanitizes a document for anonymous public link rendering: rewrites eligible asset and subpage
/// URLs to public-link routes and redacts restricted pages, assets, issues, macros, and user metadata.
pub fn sanitize_doc_for_public(doc: &Value, token: &str, allowed_public_page_ids: &HashSet<u64>) -> Value {
    let base = sanitize_doc_for_page(doc);
    let mut sanitized = sanitize_public_node(&base, token, allowed_public_page_ids).unwrap_or_else(empty_doc);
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

pub fn to_public_clean_html(title: &str, doc: &Value, token: &str, allowed_public_page_ids: &HashSet<u64>) -> String {
    let sanitized = sanitize_doc_for_public(doc, token, allowed_public_page_ids);
    let macros = MacroRenderContext::default();
    let summaries = HashMap::new();
    render_clean_html_internal(title, &sanitized, true, &summaries, &macros, 0)
}

fn sanitize_public_node(node: &Value, token: &str, allowed_public_page_ids: &HashSet<u64>) -> Option<Value> {
    let obj = node.as_object()?;
    let node_type = obj.get("type").and_then(Value::as_str)?;
    let attrs = obj.get("attrs").and_then(Value::as_object);

    match node_type {
        "excerptInclude" | "contentByLabel" | "pagePropertiesReport" | "inlineTasksReport" => Some(json!({
            "type": "paragraph",
            "content": [{ "type": "text", "text": "[Restricted]" }]
        })),
        "issueEmbed" => {
            let key = attrs
                .and_then(|a| a.get("issue_key"))
                .and_then(Value::as_str)?
                .trim()
                .to_uppercase();
            if !is_issue_key(&key) {
                return None;
            }
            Some(json!({
                "type": "issueEmbed",
                "attrs": { "issue_key": key, "restricted": true }
            }))
        }
        "pageEmbed" => {
            let page_id = attrs.and_then(|a| a.get("page_id")).and_then(value_as_u64)?;
            if allowed_public_page_ids.contains(&page_id) {
                let title = attrs
                    .and_then(|a| a.get("title"))
                    .and_then(Value::as_str)
                    .map(|s| truncate_chars(s.trim(), MAX_COLLAPSE_TEXT_LEN))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Untitled".to_owned());
                Some(json!({
                    "type": "pageEmbed",
                    "attrs": {
                        "page_id": page_id,
                        "title": title,
                        "public_url": format!("/public/docs/{token}/pages/{page_id}"),
                    }
                }))
            } else {
                Some(json!({ "type": "text", "text": "[Restricted Page]" }))
            }
        }
        "image" => {
            let src = attrs.and_then(|a| a.get("src")).and_then(Value::as_str)?.trim();
            let rewritten_src = rewrite_public_asset_src(src, token, allowed_public_page_ids)?;
            let mut safe_attrs = attrs.cloned().unwrap_or_default();
            safe_attrs.insert("src".to_owned(), Value::String(rewritten_src));
            Some(json!({ "type": "image", "attrs": safe_attrs }))
        }
        "mediaEmbed" => {
            let src = attrs.and_then(|a| a.get("src")).and_then(Value::as_str)?.trim();
            let rewritten_src = rewrite_public_asset_src(src, token, allowed_public_page_ids)?;
            let mut safe_attrs = attrs.cloned().unwrap_or_default();
            safe_attrs.insert("src".to_owned(), Value::String(rewritten_src));
            Some(json!({ "type": "mediaEmbed", "attrs": safe_attrs }))
        }
        "smartLink" => {
            let url = attrs.and_then(|a| a.get("url")).and_then(Value::as_str)?.trim();
            if let Some((pid, aid)) = parse_doc_asset_url(url) {
                if allowed_public_page_ids.contains(&pid) {
                    let mut safe_attrs = attrs.cloned().unwrap_or_default();
                    safe_attrs.insert(
                        "url".to_owned(),
                        Value::String(format!("/public/docs/{token}/assets/{aid}")),
                    );
                    return Some(json!({ "type": "smartLink", "attrs": safe_attrs }));
                }
                return Some(json!({ "type": "text", "text": "[Restricted]" }));
            }
            if let Some(pid) = page_id_from_href(url) {
                if allowed_public_page_ids.contains(&pid) {
                    let mut safe_attrs = attrs.cloned().unwrap_or_default();
                    safe_attrs.insert(
                        "url".to_owned(),
                        Value::String(format!("/public/docs/{token}/pages/{pid}")),
                    );
                    return Some(json!({ "type": "smartLink", "attrs": safe_attrs }));
                }
                return Some(json!({ "type": "text", "text": "[Restricted Page]" }));
            }
            if is_internal_app_path(url) {
                return Some(json!({ "type": "text", "text": "[Restricted]" }));
            }
            Some(node.clone())
        }
        "mention" => {
            let raw_label = attrs
                .and_then(|a| a.get("label"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Member");
            let clean_label = if raw_label.contains('@') && raw_label.contains('.') {
                "Member".to_owned()
            } else {
                truncate_chars(raw_label.trim_start_matches('@'), 120)
            };
            Some(json!({
                "type": "mention",
                "attrs": { "label": clean_label }
            }))
        }
        "taskItem" => {
            let mut safe_attrs = Map::new();
            let checked = attrs
                .and_then(|a| a.get("checked"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            safe_attrs.insert("checked".to_owned(), Value::Bool(checked));
            if let Some(due_date) = attrs.and_then(|a| a.get("due_date")).and_then(Value::as_str) {
                safe_attrs.insert("due_date".to_owned(), Value::String(due_date.to_owned()));
            }
            let content = ensure_block_content(sanitize_public_children(
                obj.get("content"),
                token,
                allowed_public_page_ids,
            ));
            Some(json!({
                "type": "taskItem",
                "attrs": safe_attrs,
                "content": content,
            }))
        }
        "jqlIssuesBlock" | "inlineDatabase" => Some(json!({
            "type": "paragraph",
            "content": [{ "type": "text", "text": "[Restricted]" }]
        })),
        "syncedBlock" => Some(json!({
            "type": "paragraph",
            "content": [{ "type": "text", "text": "[Restricted Block]" }]
        })),
        "openApiBlock" => {
            let source_type = obj
                .get("attrs")
                .and_then(|a| a.get("source_type"))
                .and_then(Value::as_str)
                .unwrap_or("inline");
            let mut safe_attrs = Map::new();
            safe_attrs.insert("source_type".to_owned(), Value::String("inline".to_owned()));
            if let Some(title) = obj
                .get("attrs")
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("title".to_owned(), Value::String(truncate_chars(title, 160)));
            }
            if source_type == "inline"
                && let Some(spec_text) = obj
                    .get("attrs")
                    .and_then(|a| a.get("spec_text"))
                    .and_then(Value::as_str)
            {
                safe_attrs.insert("spec_text".to_owned(), Value::String(spec_text.to_owned()));
            }
            Some(json!({
                "type": "openApiBlock",
                "attrs": safe_attrs,
            }))
        }
        "text" => {
            let text = obj.get("text").and_then(Value::as_str)?;
            let mut redacted_page_link = false;
            let mut safe_marks = Vec::new();
            if let Some(marks_arr) = obj.get("marks").and_then(Value::as_array) {
                for mark in marks_arr {
                    let Some(m_obj) = mark.as_object() else { continue };
                    let m_type = m_obj.get("type").and_then(Value::as_str).unwrap_or_default();
                    if m_type == "suggestionDelete" {
                        return None;
                    }
                    if m_type == "commentHighlight" || m_type == "suggestionInsert" {
                        continue;
                    }
                    if m_type == "link" {
                        let href = m_obj
                            .get("attrs")
                            .and_then(|a| a.get("href"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .unwrap_or_default();
                        if let Some((pid, aid)) = parse_doc_asset_url(href) {
                            if allowed_public_page_ids.contains(&pid) {
                                let mut next_mark = m_obj.clone();
                                if let Some(Value::Object(a)) = next_mark.get_mut("attrs") {
                                    a.insert(
                                        "href".to_owned(),
                                        Value::String(format!("/public/docs/{token}/assets/{aid}")),
                                    );
                                }
                                safe_marks.push(Value::Object(next_mark));
                            }
                            continue;
                        }
                        if let Some(pid) = page_id_from_href(href) {
                            if allowed_public_page_ids.contains(&pid) {
                                let mut next_mark = m_obj.clone();
                                if let Some(Value::Object(a)) = next_mark.get_mut("attrs") {
                                    a.insert(
                                        "href".to_owned(),
                                        Value::String(format!("/public/docs/{token}/pages/{pid}")),
                                    );
                                }
                                safe_marks.push(Value::Object(next_mark));
                            } else {
                                redacted_page_link = true;
                            }
                            continue;
                        }
                        if is_internal_app_path(href) {
                            continue;
                        }
                    }
                    safe_marks.push(mark.clone());
                }
            }
            if redacted_page_link {
                return Some(json!({ "type": "text", "text": "[Restricted Page]" }));
            }
            let mut out = Map::new();
            out.insert("type".to_owned(), Value::String("text".to_owned()));
            out.insert("text".to_owned(), Value::String(text.to_owned()));
            if !safe_marks.is_empty() {
                out.insert("marks".to_owned(), Value::Array(safe_marks));
            }
            Some(Value::Object(out))
        }
        _ => {
            let mut out = obj.clone();
            if let Some(raw_content) = obj.get("content") {
                let next_content = sanitize_public_children(Some(raw_content), token, allowed_public_page_ids);
                if matches!(
                    node_type,
                    "blockquote" | "bulletList" | "orderedList" | "taskList" | "table" | "tableRow"
                ) && next_content.is_empty()
                {
                    return None;
                }
                if matches!(
                    node_type,
                    "listItem"
                        | "tableHeader"
                        | "tableCell"
                        | "callout"
                        | "toggleBlock"
                        | "footnoteDefinition"
                        | "layoutColumn"
                        | "tabPanel"
                        | "excerpt"
                ) {
                    out.insert("content".to_owned(), Value::Array(ensure_block_content(next_content)));
                } else if matches!(node_type, "doc") && next_content.is_empty() {
                    out.insert("content".to_owned(), json!([{ "type": "paragraph" }]));
                } else if next_content.is_empty() {
                    out.remove("content");
                } else {
                    out.insert("content".to_owned(), Value::Array(next_content));
                }
            }
            Some(Value::Object(out))
        }
    }
}

fn sanitize_public_children(raw: Option<&Value>, token: &str, allowed_public_page_ids: &HashSet<u64>) -> Vec<Value> {
    raw.and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| sanitize_public_node(item, token, allowed_public_page_ids))
                .collect()
        })
        .unwrap_or_default()
}

fn strip_url_origin(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(idx) = trimmed.find("://") {
        let rest = &trimmed[idx + 3..];
        match rest.find('/') {
            Some(slash) => &rest[slash..],
            None => "/",
        }
    } else {
        trimmed
    }
}

fn parse_doc_asset_url(raw: &str) -> Option<(u64, u64)> {
    let path = strip_url_origin(raw);
    if !path.starts_with('/') {
        return None;
    }
    let path = path.split(['?', '#']).next()?.trim_end_matches('/');
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match segments.as_slice() {
        ["docs", pid, "assets", aid] | ["projects", _, "docs", pid, "assets", aid] => {
            Some((pid.parse().ok()?, aid.parse().ok()?))
        }
        _ => None,
    }
}

fn is_internal_app_path(raw: &str) -> bool {
    let path = strip_url_origin(raw);
    if !path.starts_with('/') {
        return false;
    }
    let clean = path.split(['?', '#']).next().unwrap_or(path);
    [
        "/docs",
        "/projects",
        "/issues",
        "/browse",
        "/attachments",
        "/uploads",
        "/organizations",
        "/teams",
        "/admin",
        "/filters",
        "/dashboards",
        "/goals",
        "/profile",
    ]
    .iter()
    .any(|prefix| clean == *prefix || clean.starts_with(&format!("{prefix}/")))
}

fn rewrite_public_asset_src(src: &str, token: &str, allowed_public_page_ids: &HashSet<u64>) -> Option<String> {
    if let Some((pid, aid)) = parse_doc_asset_url(src) {
        return allowed_public_page_ids
            .contains(&pid)
            .then(|| format!("/public/docs/{token}/assets/{aid}"));
    }
    if is_internal_app_path(src) {
        return None;
    }
    Some(src.to_owned())
}

fn sanitize_doc_internal(doc: &Value, allow_placeholders: bool) -> Value {
    let mut sanitized = sanitize_node(doc, allow_placeholders).unwrap_or_else(empty_doc);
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

fn sanitize_node(node: &Value, allow_placeholders: bool) -> Option<Value> {
    let obj = node.as_object()?;
    let node_type = obj.get("type").and_then(Value::as_str)?;
    let attrs = obj.get("attrs").and_then(Value::as_object);

    match node_type {
        "doc" => {
            let content = sanitize_children(obj.get("content"), allow_placeholders);
            let final_content = if content.is_empty() {
                vec![json!({ "type": "paragraph" })]
            } else {
                content
            };
            Some(json!({ "type": "doc", "content": final_content }))
        }
        "paragraph" => {
            let mut out = Map::new();
            out.insert("type".to_owned(), Value::String("paragraph".to_owned()));
            if let Some(raw_content) = obj.get("content") {
                let content = sanitize_inline_children(raw_content, allow_placeholders);
                if !content.is_empty() {
                    out.insert("content".to_owned(), Value::Array(content));
                }
            }
            Some(Value::Object(out))
        }
        "heading" => {
            let level = attrs
                .and_then(|a| a.get("level"))
                .and_then(value_as_u64)
                .unwrap_or(1)
                .clamp(1, 6);
            let mut out = Map::new();
            out.insert("type".to_owned(), Value::String("heading".to_owned()));
            out.insert("attrs".to_owned(), json!({ "level": level }));
            if let Some(raw_content) = obj.get("content") {
                let content = sanitize_inline_children(raw_content, allow_placeholders);
                if !content.is_empty() {
                    out.insert("content".to_owned(), Value::Array(content));
                }
            }
            Some(Value::Object(out))
        }
        "blockquote" => {
            let content = sanitize_children(obj.get("content"), allow_placeholders);
            if content.is_empty() {
                return None;
            }
            Some(json!({ "type": "blockquote", "content": content }))
        }
        "bulletList" => {
            let content: Vec<Value> = sanitize_children(obj.get("content"), allow_placeholders)
                .into_iter()
                .filter(|c| c.get("type").and_then(Value::as_str) == Some("listItem"))
                .collect();
            if content.is_empty() {
                return None;
            }
            Some(json!({ "type": "bulletList", "content": content }))
        }
        "orderedList" => {
            let start = attrs
                .and_then(|a| a.get("start"))
                .and_then(value_as_u64)
                .filter(|&n| n >= 1)
                .unwrap_or(1);
            let content: Vec<Value> = sanitize_children(obj.get("content"), allow_placeholders)
                .into_iter()
                .filter(|c| c.get("type").and_then(Value::as_str) == Some("listItem"))
                .collect();
            if content.is_empty() {
                return None;
            }
            Some(json!({
                "type": "orderedList",
                "attrs": { "start": start },
                "content": content,
            }))
        }
        "listItem" => {
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            Some(json!({ "type": "listItem", "content": content }))
        }
        "taskList" => {
            let content: Vec<Value> = sanitize_children(obj.get("content"), allow_placeholders)
                .into_iter()
                .filter(|c| c.get("type").and_then(Value::as_str) == Some("taskItem"))
                .collect();
            if content.is_empty() {
                return None;
            }
            Some(json!({ "type": "taskList", "content": content }))
        }
        "taskItem" => {
            let checked = attrs
                .and_then(|a| a.get("checked"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut safe_attrs = Map::new();
            safe_attrs.insert("checked".to_owned(), Value::Bool(checked));
            if let Some(assignee_id) = attrs.and_then(|a| a.get("assignee_id")).and_then(value_as_u64) {
                safe_attrs.insert("assignee_id".to_owned(), json!(assignee_id));
            }
            if let Some(assignee_label) = attrs
                .and_then(|a| a.get("assignee_label"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 120))
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("assignee_label".to_owned(), Value::String(assignee_label));
            }
            if let Some(due_date) = attrs
                .and_then(|a| a.get("due_date"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|d| is_valid_iso_date(d))
            {
                safe_attrs.insert("due_date".to_owned(), Value::String(due_date.to_owned()));
            }
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            Some(json!({
                "type": "taskItem",
                "attrs": safe_attrs,
                "content": content,
            }))
        }
        "codeBlock" => {
            let mut out = Map::new();
            out.insert("type".to_owned(), Value::String("codeBlock".to_owned()));
            let mut safe_attrs = Map::new();
            if let Some(lang) = attrs
                .and_then(|a| a.get("language"))
                .and_then(Value::as_str)
                .and_then(sanitize_code_language)
            {
                safe_attrs.insert("language".to_owned(), Value::String(lang));
            }
            if let Some(filename) = attrs
                .and_then(|a| a.get("filename"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 160))
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("filename".to_owned(), Value::String(filename));
            }
            if attrs.and_then(|a| a.get("show_line_numbers")).and_then(Value::as_bool) == Some(true) {
                safe_attrs.insert("show_line_numbers".to_owned(), Value::Bool(true));
            }
            if attrs.and_then(|a| a.get("word_wrap")).and_then(Value::as_bool) == Some(true) {
                safe_attrs.insert("word_wrap".to_owned(), Value::Bool(true));
            }
            if !safe_attrs.is_empty() {
                out.insert("attrs".to_owned(), Value::Object(safe_attrs));
            }
            let text_children: Vec<Value> = obj
                .get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|child| {
                    let c_obj = child.as_object()?;
                    if c_obj.get("type").and_then(Value::as_str) == Some("text") {
                        let text = c_obj.get("text").and_then(Value::as_str)?;
                        if text.is_empty() {
                            return None;
                        }
                        Some(json!({ "type": "text", "text": text }))
                    } else {
                        None
                    }
                })
                .collect();
            if !text_children.is_empty() {
                out.insert("content".to_owned(), Value::Array(text_children));
            }
            Some(Value::Object(out))
        }
        "horizontalRule" | "hardBreak" | "tocBlock" => Some(json!({ "type": node_type })),
        "table" => {
            let content: Vec<Value> = sanitize_children(obj.get("content"), allow_placeholders)
                .into_iter()
                .filter(|c| c.get("type").and_then(Value::as_str) == Some("tableRow"))
                .collect();
            if content.is_empty() {
                return None;
            }
            Some(json!({ "type": "table", "content": content }))
        }
        "tableRow" => {
            let content: Vec<Value> = sanitize_children(obj.get("content"), allow_placeholders)
                .into_iter()
                .filter(|c| matches!(c.get("type").and_then(Value::as_str), Some("tableHeader" | "tableCell")))
                .collect();
            if content.is_empty() {
                return None;
            }
            Some(json!({ "type": "tableRow", "content": content }))
        }
        "tableHeader" | "tableCell" => {
            let mut safe_attrs = Map::new();
            if let Some(a) = attrs {
                for key in ["colspan", "rowspan"] {
                    if let Some(n) = a.get(key).and_then(value_as_u64) {
                        safe_attrs.insert(key.to_owned(), json!(n.clamp(1, MAX_TABLE_SPAN)));
                    }
                }
                if let Some(widths) = a.get("colwidth").and_then(Value::as_array) {
                    let clean_widths: Vec<Value> = widths
                        .iter()
                        .filter_map(value_as_u64)
                        .filter(|&w| w > 0)
                        .take(MAX_TABLE_SPAN as usize)
                        .map(|w| json!(w))
                        .collect();
                    if !clean_widths.is_empty() {
                        safe_attrs.insert("colwidth".to_owned(), Value::Array(clean_widths));
                    }
                }
            }
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            let mut out = Map::new();
            out.insert("type".to_owned(), Value::String(node_type.to_owned()));
            if !safe_attrs.is_empty() {
                out.insert("attrs".to_owned(), Value::Object(safe_attrs));
            }
            out.insert("content".to_owned(), Value::Array(content));
            Some(Value::Object(out))
        }
        "image" => {
            let src = attrs
                .and_then(|a| a.get("src"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| is_safe_url_with_mode(s, allow_placeholders))?
                .to_owned();
            let mut safe_attrs = Map::new();
            safe_attrs.insert("src".to_owned(), Value::String(src));
            if let Some(alt) = attrs.and_then(|a| a.get("alt")).and_then(Value::as_str) {
                safe_attrs.insert("alt".to_owned(), Value::String(truncate_chars(alt, MAX_ATTR_TEXT_LEN)));
            }
            if let Some(title) = attrs.and_then(|a| a.get("title")).and_then(Value::as_str) {
                safe_attrs.insert(
                    "title".to_owned(),
                    Value::String(truncate_chars(title, MAX_COLLAPSE_TEXT_LEN)),
                );
            }
            Some(json!({ "type": "image", "attrs": safe_attrs }))
        }
        "mediaEmbed" => {
            let src = attrs
                .and_then(|a| a.get("src"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| is_safe_url_with_mode(s, allow_placeholders))?
                .to_owned();
            let kind = match attrs.and_then(|a| a.get("kind")).and_then(Value::as_str) {
                Some(k @ ("image" | "video" | "file")) => k,
                _ => "file",
            };
            let filename = attrs
                .and_then(|a| a.get("filename"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), MAX_COLLAPSE_TEXT_LEN))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Attachment".to_owned());
            let mut safe_attrs = Map::new();
            safe_attrs.insert("src".to_owned(), Value::String(src));
            safe_attrs.insert("kind".to_owned(), Value::String(kind.to_owned()));
            safe_attrs.insert("filename".to_owned(), Value::String(filename));
            if let Some(asset_id) = attrs.and_then(|a| a.get("asset_id")).and_then(value_as_u64) {
                safe_attrs.insert("asset_id".to_owned(), json!(asset_id));
            }
            Some(json!({ "type": "mediaEmbed", "attrs": safe_attrs }))
        }
        "callout" => {
            let tone = match attrs.and_then(|a| a.get("tone")).and_then(Value::as_str) {
                Some(t @ ("info" | "warning" | "success" | "danger" | "neutral")) => t,
                _ => "info",
            };
            let icon = attrs
                .and_then(|a| a.get("icon"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 16))
                .unwrap_or_default();
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            Some(json!({
                "type": "callout",
                "attrs": { "tone": tone, "icon": icon },
                "content": content,
            }))
        }
        "toggleBlock" => {
            let title = attrs
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 300))
                .unwrap_or_default();
            let open = attrs
                .and_then(|a| a.get("open"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            Some(json!({
                "type": "toggleBlock",
                "attrs": { "title": title, "open": open },
                "content": content,
            }))
        }
        "issueEmbed" => {
            let key = attrs
                .and_then(|a| a.get("issue_key"))
                .and_then(Value::as_str)?
                .trim()
                .to_uppercase();
            if !is_issue_key(&key) {
                return None;
            }
            let issue_id = attrs.and_then(|a| a.get("issue_id")).and_then(value_as_u64);
            Some(json!({
                "type": "issueEmbed",
                "attrs": { "issue_id": issue_id, "issue_key": key },
            }))
        }
        "pageEmbed" => {
            let page_id = attrs.and_then(|a| a.get("page_id")).and_then(value_as_u64)?;
            let title = attrs
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), MAX_COLLAPSE_TEXT_LEN))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Untitled".to_owned());
            Some(json!({
                "type": "pageEmbed",
                "attrs": { "page_id": page_id, "title": title },
            }))
        }
        "smartLink" => {
            let url = attrs
                .and_then(|a| a.get("url"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| is_safe_url(s))?
                .to_owned();
            let mut safe_attrs = Map::new();
            safe_attrs.insert("url".to_owned(), Value::String(url));
            for field in ["kind", "title", "description", "site_name", "provider_label"] {
                if let Some(val) = attrs.and_then(|a| a.get(field)).and_then(Value::as_str) {
                    safe_attrs.insert(field.to_owned(), Value::String(truncate_chars(val, MAX_ATTR_TEXT_LEN)));
                }
            }
            for url_field in ["icon_url", "image_url"] {
                if let Some(val) = attrs
                    .and_then(|a| a.get(url_field))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| is_safe_url(s))
                {
                    safe_attrs.insert(url_field.to_owned(), Value::String(val.to_owned()));
                }
            }
            Some(json!({ "type": "smartLink", "attrs": safe_attrs }))
        }
        "mention" => {
            let a = attrs?;
            let id_val = match a.get("id") {
                Some(Value::String(s)) if !s.trim().is_empty() => Value::String(truncate_chars(s.trim(), 128)),
                Some(Value::Number(n)) if n.as_u64().is_some() => Value::Number(n.clone()),
                _ => return None,
            };
            let mut safe_attrs = Map::new();
            safe_attrs.insert("id".to_owned(), id_val.clone());
            let label = a
                .get("label")
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 200))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| match &id_val {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => String::new(),
                });
            safe_attrs.insert("label".to_owned(), Value::String(label));
            if let Some(kind @ ("user" | "team")) = a.get("type").and_then(Value::as_str) {
                safe_attrs.insert("type".to_owned(), Value::String(kind.to_owned()));
            }
            if let Some(handle) = a
                .get("handle")
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 128))
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("handle".to_owned(), Value::String(handle));
            }
            Some(json!({ "type": "mention", "attrs": safe_attrs }))
        }
        "statusBadge" => {
            let label = attrs
                .and_then(|a| a.get("label"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 64))
                .filter(|s| !s.is_empty())?;
            let color = match attrs.and_then(|a| a.get("color")).and_then(Value::as_str) {
                Some(c @ ("neutral" | "blue" | "green" | "yellow" | "red" | "purple")) => c,
                _ => "neutral",
            };
            Some(json!({
                "type": "statusBadge",
                "attrs": { "label": label, "color": color },
            }))
        }
        "footnoteReference" => {
            let id = attrs
                .and_then(|a| a.get("id"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 64))
                .filter(|s| !s.is_empty())?;
            Some(json!({
                "type": "footnoteReference",
                "attrs": { "id": id },
            }))
        }
        "footnoteDefinition" => {
            let id = attrs
                .and_then(|a| a.get("id"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 64))
                .filter(|s| !s.is_empty())?;
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            Some(json!({
                "type": "footnoteDefinition",
                "attrs": { "id": id },
                "content": content,
            }))
        }
        "mathInline" => {
            let latex = attrs
                .and_then(|a| a.get("latex"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s, MAX_MATH_INLINE_LEN))?;
            if latex.is_empty() {
                return None;
            }
            Some(json!({
                "type": "mathInline",
                "attrs": { "latex": latex },
            }))
        }
        "mathBlock" => {
            let latex = attrs
                .and_then(|a| a.get("latex"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s, MAX_MATH_BLOCK_LEN))?;
            if latex.is_empty() {
                return None;
            }
            Some(json!({
                "type": "mathBlock",
                "attrs": { "latex": latex },
            }))
        }
        "drawioBlock" => {
            let (title, raw_xml) = drawio_attrs(node);
            Some(drawio::block(&title, &drawio::parse_xml(&raw_xml).unwrap_or_default()))
        }
        "mermaidBlock" => {
            let code = attrs
                .and_then(|a| a.get("code"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s, MAX_MERMAID_CODE_LEN))
                .unwrap_or_default();
            let view_mode = match attrs.and_then(|a| a.get("view_mode")).and_then(Value::as_str) {
                Some(m @ ("preview" | "code" | "split")) => m,
                _ => "preview",
            };
            Some(json!({
                "type": "mermaidBlock",
                "attrs": { "code": code, "view_mode": view_mode },
            }))
        }
        "layoutColumns" => {
            let raw_cols = attrs.and_then(|a| a.get("columns")).and_then(value_as_u64).unwrap_or(2);
            let columns: usize = if raw_cols == 3 { 3 } else { 2 };
            let mut cols: Vec<Value> = sanitize_children(obj.get("content"), allow_placeholders)
                .into_iter()
                .filter(|c| c.get("type").and_then(Value::as_str) == Some("layoutColumn"))
                .take(3)
                .collect();
            if cols.is_empty() {
                return None;
            }
            while cols.len() < columns {
                cols.push(json!({ "type": "layoutColumn", "content": [{ "type": "paragraph" }] }));
            }
            cols.truncate(columns);
            Some(json!({
                "type": "layoutColumns",
                "attrs": { "columns": columns },
                "content": cols,
            }))
        }
        "layoutColumn" => {
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            Some(json!({
                "type": "layoutColumn",
                "content": content,
            }))
        }
        "tabsBlock" => {
            let panels: Vec<Value> = sanitize_children(obj.get("content"), allow_placeholders)
                .into_iter()
                .filter(|c| c.get("type").and_then(Value::as_str) == Some("tabPanel"))
                .take(12)
                .collect();
            if panels.is_empty() {
                return None;
            }
            let active_tab = attrs
                .and_then(|a| a.get("active_tab"))
                .and_then(value_as_u64)
                .unwrap_or(0)
                .min((panels.len() - 1) as u64);
            Some(json!({
                "type": "tabsBlock",
                "attrs": { "active_tab": active_tab },
                "content": panels,
            }))
        }
        "tabPanel" => {
            let title = attrs
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 80))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Tab".to_owned());
            let mut safe_attrs = Map::new();
            safe_attrs.insert("title".to_owned(), Value::String(title));
            if let Some(lang) = attrs
                .and_then(|a| a.get("language"))
                .and_then(Value::as_str)
                .and_then(sanitize_code_language)
            {
                safe_attrs.insert("language".to_owned(), Value::String(lang));
            }
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            Some(json!({
                "type": "tabPanel",
                "attrs": safe_attrs,
                "content": content,
            }))
        }
        "dateInline" => {
            let date = attrs
                .and_then(|a| a.get("date"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|d| is_valid_iso_date(d))?;
            Some(json!({
                "type": "dateInline",
                "attrs": { "date": date },
            }))
        }
        "anchor" => {
            let id = attrs
                .and_then(|a| a.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| is_safe_anchor_id(id))?;
            Some(json!({
                "type": "anchor",
                "attrs": { "id": id },
            }))
        }
        "excerpt" => {
            let mut safe_attrs = Map::new();
            if let Some(name) = attrs
                .and_then(|a| a.get("name"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 80))
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("name".to_owned(), Value::String(name));
            }
            let hidden = attrs.and_then(|a| a.get("hidden")).and_then(Value::as_bool) == Some(true);
            safe_attrs.insert("hidden".to_owned(), Value::Bool(hidden));
            let content = ensure_block_content(sanitize_children(obj.get("content"), allow_placeholders));
            Some(json!({
                "type": "excerpt",
                "attrs": safe_attrs,
                "content": content,
            }))
        }
        "excerptInclude" => {
            let page_id = attrs
                .and_then(|a| a.get("page_id"))
                .and_then(value_as_u64)
                .filter(|&id| id > 0)?;
            let mut safe_attrs = Map::new();
            safe_attrs.insert("page_id".to_owned(), json!(page_id));
            if let Some(name) = attrs
                .and_then(|a| a.get("excerpt_name"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 80))
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("excerpt_name".to_owned(), Value::String(name));
            }
            let show_panel = attrs
                .and_then(|a| a.get("show_panel"))
                .and_then(Value::as_bool)
                .unwrap_or(true);
            safe_attrs.insert("show_panel".to_owned(), Value::Bool(show_panel));
            Some(json!({
                "type": "excerptInclude",
                "attrs": safe_attrs,
            }))
        }
        "contentByLabel" => {
            let labels = sanitize_string_list(attrs.and_then(|a| a.get("labels")), 20, 80);
            let scope = match attrs.and_then(|a| a.get("scope")).and_then(Value::as_str) {
                Some(s @ ("all" | "space" | "subtree")) => s,
                _ => "space",
            };
            let mut safe_attrs = Map::new();
            safe_attrs.insert("labels".to_owned(), json!(labels));
            safe_attrs.insert("scope".to_owned(), Value::String(scope.to_owned()));
            if let Some(pid) = attrs.and_then(|a| a.get("parent_page_id")).and_then(value_as_u64) {
                safe_attrs.insert("parent_page_id".to_owned(), json!(pid));
            }
            let limit = attrs
                .and_then(|a| a.get("limit"))
                .and_then(value_as_u64)
                .unwrap_or(20)
                .clamp(1, 50);
            safe_attrs.insert("limit".to_owned(), json!(limit));
            let show_excerpt = attrs
                .and_then(|a| a.get("show_excerpt"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            safe_attrs.insert("show_excerpt".to_owned(), Value::Bool(show_excerpt));
            Some(json!({
                "type": "contentByLabel",
                "attrs": safe_attrs,
            }))
        }
        "pagePropertiesReport" => {
            let labels = sanitize_string_list(attrs.and_then(|a| a.get("labels")), 20, 80);
            let columns = sanitize_string_list(attrs.and_then(|a| a.get("columns")), 20, 64);
            let mut safe_attrs = Map::new();
            safe_attrs.insert("labels".to_owned(), json!(labels));
            if let Some(pid) = attrs.and_then(|a| a.get("parent_page_id")).and_then(value_as_u64) {
                safe_attrs.insert("parent_page_id".to_owned(), json!(pid));
            }
            safe_attrs.insert("columns".to_owned(), json!(columns));
            let limit = attrs
                .and_then(|a| a.get("limit"))
                .and_then(value_as_u64)
                .unwrap_or(20)
                .clamp(1, 50);
            safe_attrs.insert("limit".to_owned(), json!(limit));
            Some(json!({
                "type": "pagePropertiesReport",
                "attrs": safe_attrs,
            }))
        }
        "inlineTasksReport" => {
            let scope = match attrs.and_then(|a| a.get("scope")).and_then(Value::as_str) {
                Some(s @ ("all" | "space" | "page" | "mine")) => s,
                _ => "space",
            };
            let status = match attrs.and_then(|a| a.get("status")).and_then(Value::as_str) {
                Some(s @ ("pending" | "completed" | "all")) => s,
                _ => "pending",
            };
            let mut safe_attrs = Map::new();
            safe_attrs.insert("scope".to_owned(), Value::String(scope.to_owned()));
            safe_attrs.insert("status".to_owned(), Value::String(status.to_owned()));
            if let Some(aid) = attrs.and_then(|a| a.get("assignee_id")).and_then(value_as_u64) {
                safe_attrs.insert("assignee_id".to_owned(), json!(aid));
            }
            let limit = attrs
                .and_then(|a| a.get("limit"))
                .and_then(value_as_u64)
                .unwrap_or(50)
                .clamp(1, 100);
            safe_attrs.insert("limit".to_owned(), json!(limit));
            Some(json!({
                "type": "inlineTasksReport",
                "attrs": safe_attrs,
            }))
        }
        "jqlIssuesBlock" => {
            let mut safe_attrs = Map::new();
            let jql = attrs
                .and_then(|a| a.get("jql"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 1000))
                .unwrap_or_default();
            safe_attrs.insert("jql".to_owned(), Value::String(jql));
            if let Some(fid) = attrs.and_then(|a| a.get("saved_filter_id")).and_then(value_as_u64)
                && fid > 0
            {
                safe_attrs.insert("saved_filter_id".to_owned(), json!(fid));
            }
            if let Some(fname) = attrs
                .and_then(|a| a.get("saved_filter_name"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 120))
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("saved_filter_name".to_owned(), Value::String(fname));
            }
            let view_mode = match attrs.and_then(|a| a.get("view_mode")).and_then(Value::as_str) {
                Some("board") => "board",
                _ => "table",
            };
            safe_attrs.insert("view_mode".to_owned(), Value::String(view_mode.to_owned()));
            let allowed_cols = [
                "key",
                "summary",
                "status",
                "priority",
                "assignee",
                "story_points",
                "due_date",
            ];
            let mut cols: Vec<String> = attrs
                .and_then(|a| a.get("columns"))
                .and_then(Value::as_array)
                .map(|arr| {
                    let mut out = Vec::new();
                    for item in arr {
                        if let Some(c) = item.as_str()
                            && allowed_cols.contains(&c)
                            && !out.iter().any(|existing| existing == c)
                        {
                            out.push(c.to_owned());
                        }
                    }
                    out
                })
                .unwrap_or_default();
            if cols.is_empty() {
                cols = ["key", "summary", "status", "priority", "assignee"]
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect();
            }
            safe_attrs.insert("columns".to_owned(), json!(cols));
            let limit = attrs
                .and_then(|a| a.get("limit"))
                .and_then(value_as_u64)
                .unwrap_or(20)
                .clamp(1, 100);
            safe_attrs.insert("limit".to_owned(), json!(limit));
            Some(json!({
                "type": "jqlIssuesBlock",
                "attrs": safe_attrs,
            }))
        }
        "inlineDatabase" => {
            let mut safe_attrs = Map::new();
            if let Some(db_id) = attrs.and_then(|a| a.get("database_id")).and_then(value_as_u64)
                && db_id > 0
            {
                safe_attrs.insert("database_id".to_owned(), json!(db_id));
            }
            if let Some(vid) = attrs.and_then(|a| a.get("view_id")).and_then(value_as_u64)
                && vid > 0
            {
                safe_attrs.insert("view_id".to_owned(), json!(vid));
            }
            Some(json!({
                "type": "inlineDatabase",
                "attrs": safe_attrs,
            }))
        }
        "syncedBlock" => {
            let sync_group_id = attrs
                .and_then(|a| a.get("sync_group_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| is_safe_anchor_id(id))?;
            let mut safe_attrs = Map::new();
            safe_attrs.insert("sync_group_id".to_owned(), Value::String(sync_group_id.to_owned()));
            if let Some(spid) = attrs.and_then(|a| a.get("source_page_id")).and_then(value_as_u64)
                && spid > 0
            {
                safe_attrs.insert("source_page_id".to_owned(), json!(spid));
            }
            if attrs.and_then(|a| a.get("restricted")).and_then(Value::as_bool) == Some(true) {
                safe_attrs.insert("restricted".to_owned(), Value::Bool(true));
            }
            if attrs.and_then(|a| a.get("can_edit")).and_then(Value::as_bool) == Some(false) {
                safe_attrs.insert("can_edit".to_owned(), Value::Bool(false));
            }
            let sanitized_children = sanitize_children(obj.get("content"), allow_placeholders);
            let no_nested = strip_nested_synced_blocks_value(&sanitized_children);
            Some(json!({
                "type": "syncedBlock",
                "attrs": safe_attrs,
                "content": ensure_block_content(no_nested),
            }))
        }
        "openApiBlock" => {
            let source_type = match attrs.and_then(|a| a.get("source_type")).and_then(Value::as_str) {
                Some(s @ ("inline" | "asset" | "url")) => s,
                _ => "inline",
            };
            let mut safe_attrs = Map::new();
            safe_attrs.insert("source_type".to_owned(), Value::String(source_type.to_owned()));
            if let Some(spec_text) = attrs.and_then(|a| a.get("spec_text")).and_then(Value::as_str) {
                let mut end = spec_text.len().min(262_144);
                while !spec_text.is_char_boundary(end) {
                    end -= 1;
                }
                safe_attrs.insert("spec_text".to_owned(), Value::String(spec_text[..end].to_owned()));
            }
            if let Some(aid) = attrs.and_then(|a| a.get("asset_id")).and_then(value_as_u64)
                && aid > 0
            {
                safe_attrs.insert("asset_id".to_owned(), json!(aid));
            }
            if let Some(url) = attrs
                .and_then(|a| a.get("spec_url"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|u| !u.is_empty() && is_safe_url_with_mode(u, allow_placeholders))
            {
                safe_attrs.insert(
                    "spec_url".to_owned(),
                    Value::String(truncate_chars(url, MAX_ATTR_TEXT_LEN)),
                );
            }
            if let Some(title) = attrs
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 160))
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("title".to_owned(), Value::String(title));
            }
            Some(json!({
                "type": "openApiBlock",
                "attrs": safe_attrs,
            }))
        }
        "text" => {
            let text = obj.get("text").and_then(Value::as_str)?;
            if text.is_empty() {
                return None;
            }
            let mut out = Map::new();
            out.insert("type".to_owned(), Value::String("text".to_owned()));
            out.insert("text".to_owned(), Value::String(text.to_owned()));
            if let Some(marks_arr) = obj.get("marks").and_then(Value::as_array) {
                let marks: Vec<Value> = marks_arr
                    .iter()
                    .filter_map(|m| sanitize_mark(m, allow_placeholders))
                    .collect();
                if !marks.is_empty() {
                    out.insert("marks".to_owned(), Value::Array(marks));
                }
            }
            Some(Value::Object(out))
        }
        _ => None,
    }
}

fn sanitize_children(raw: Option<&Value>, allow_placeholders: bool) -> Vec<Value> {
    raw.and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| sanitize_node(item, allow_placeholders))
                .collect()
        })
        .unwrap_or_default()
}

fn sanitize_inline_children(raw: &Value, allow_placeholders: bool) -> Vec<Value> {
    raw.as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| sanitize_node(item, allow_placeholders))
                .filter(|node| {
                    matches!(
                        node.get("type").and_then(Value::as_str),
                        Some(
                            "text"
                                | "hardBreak"
                                | "image"
                                | "mediaEmbed"
                                | "issueEmbed"
                                | "pageEmbed"
                                | "smartLink"
                                | "mention"
                                | "statusBadge"
                                | "dateInline"
                                | "anchor"
                                | "footnoteReference"
                                | "mathInline"
                        )
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn ensure_block_content(items: Vec<Value>) -> Vec<Value> {
    if items.is_empty() {
        vec![json!({ "type": "paragraph" })]
    } else {
        items
    }
}

fn sanitize_code_language(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '_' | '.'))
    {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

fn is_safe_css_color(raw: &str) -> bool {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        return (3..=8).contains(&hex.len()) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    if let Some(inner) = s.strip_prefix("var(--").and_then(|v| v.strip_suffix(')')) {
        return (1..=64).contains(&inner.len())
            && inner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    }
    false
}

fn is_safe_anchor_id(raw: &str) -> bool {
    (1..=64).contains(&raw.len()) && raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn is_valid_iso_date(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return false;
    }
    let Ok(year) = raw[0..4].parse::<u32>() else {
        return false;
    };
    let Ok(month) = raw[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = raw[8..10].parse::<u32>() else {
        return false;
    };
    if !(1..=12).contains(&month) || day < 1 {
        return false;
    }
    let is_leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap {
                29
            } else {
                28
            }
        }
        _ => return false,
    };
    day <= max_day
}

fn sanitize_string_list(raw: Option<&Value>, max_items: usize, max_len: usize) -> Vec<String> {
    raw.and_then(Value::as_array)
        .map(|arr| {
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            for item in arr {
                if let Some(s) = item.as_str() {
                    let clean = truncate_chars(s.trim(), max_len);
                    if !clean.is_empty() && seen.insert(clean.clone()) {
                        out.push(clean);
                        if out.len() >= max_items {
                            break;
                        }
                    }
                }
            }
            out
        })
        .unwrap_or_default()
}

fn sanitize_mark(mark: &Value, allow_placeholders: bool) -> Option<Value> {
    let obj = mark.as_object()?;
    let mark_type = obj.get("type").and_then(Value::as_str)?;
    let attrs = obj.get("attrs").and_then(Value::as_object);

    match mark_type {
        "bold" | "italic" | "strike" | "code" | "underline" | "subscript" | "superscript" => {
            Some(json!({ "type": mark_type }))
        }
        "highlight" | "textStyle" => {
            let mut safe_attrs = Map::new();
            if let Some(color) = attrs
                .and_then(|a| a.get("color"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| is_safe_css_color(c))
            {
                safe_attrs.insert("color".to_owned(), Value::String(color.to_owned()));
            }
            if safe_attrs.is_empty() {
                Some(json!({ "type": mark_type }))
            } else {
                Some(json!({ "type": mark_type, "attrs": safe_attrs }))
            }
        }
        "commentHighlight" => {
            let mut safe_attrs = Map::new();
            if let Some(anchor) = attrs
                .and_then(|a| a.get("anchorId"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| is_safe_anchor_id(id))
            {
                safe_attrs.insert("anchorId".to_owned(), Value::String(anchor.to_owned()));
            }
            if safe_attrs.is_empty() {
                Some(json!({ "type": "commentHighlight" }))
            } else {
                Some(json!({ "type": "commentHighlight", "attrs": safe_attrs }))
            }
        }
        "link" => {
            let href = attrs
                .and_then(|a| a.get("href"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|h| is_safe_url_with_mode(h, allow_placeholders))?
                .to_owned();
            let mut safe_attrs = Map::new();
            safe_attrs.insert("href".to_owned(), Value::String(href));
            if attrs.and_then(|a| a.get("target")).and_then(Value::as_str) == Some("_blank") {
                safe_attrs.insert("target".to_owned(), Value::String("_blank".to_owned()));
            }
            if let Some(title) = attrs
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), MAX_COLLAPSE_TEXT_LEN))
                .filter(|s| !s.is_empty())
            {
                safe_attrs.insert("title".to_owned(), Value::String(title));
            }
            Some(json!({ "type": "link", "attrs": safe_attrs }))
        }
        "suggestionInsert" | "suggestionDelete" => {
            let suggestion_id = attrs
                .and_then(|a| a.get("suggestion_id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| is_safe_anchor_id(id))?
                .to_owned();
            let author_id = attrs
                .and_then(|a| a.get("author_id"))
                .and_then(value_as_u64)
                .filter(|id| *id > 0)?;
            let author_name = attrs
                .and_then(|a| a.get("author_name"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 120))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Member".to_owned());
            let created_at = attrs
                .and_then(|a| a.get("created_at"))
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 64))
                .unwrap_or_default();
            Some(json!({
                "type": mark_type,
                "attrs": {
                    "suggestion_id": suggestion_id,
                    "author_id": author_id,
                    "author_name": author_name,
                    "created_at": created_at,
                }
            }))
        }
        _ => None,
    }
}

fn strip_nested_synced_blocks_value(blocks: &[Value]) -> Vec<Value> {
    let mut out = Vec::with_capacity(blocks.len());
    for block in blocks {
        if block.get("type").and_then(Value::as_str) == Some("syncedBlock") {
            continue;
        }
        let mut cloned = block.clone();
        if let Some(children) = cloned.get("content").and_then(Value::as_array).cloned() {
            cloned["content"] = Value::Array(strip_nested_synced_blocks_value(&children));
        }
        out.push(cloned);
    }
    out
}

pub fn is_safe_mark(mark: &Value) -> bool {
    sanitize_mark(mark, false).is_some()
}

fn drawio_attrs(node: &Value) -> (String, String) {
    (
        attr_str(node, "title")
            .map(|t| drawio::clean_title(&t))
            .unwrap_or_default(),
        attr_str(node, "xml").unwrap_or_default(),
    )
}

/// An empty fence is a diagram that has not been chosen yet; anything else must be a readable diagram.
fn drawio_fence_xml(raw: &str) -> Option<String> {
    if raw.trim().is_empty() {
        return Some(String::new());
    }
    drawio::parse_xml(raw).ok()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        s.chars().take(max_chars).collect()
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
    let macros = MacroRenderContext::default();
    render_markdown_document(title, doc, include_assets, issue_summaries, &macros, false, 0)
}

pub fn to_markdown_with_macros(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    macros: &MacroRenderContext,
) -> String {
    render_markdown_document(title, doc, include_assets, issue_summaries, macros, false, 0)
}

pub fn to_markdown_with_frontmatter(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    properties: &Value,
    macros: &MacroRenderContext,
) -> String {
    let body = render_markdown_document(title, doc, include_assets, issue_summaries, macros, false, 0);
    let fm_yaml = serialize_properties_frontmatter(properties);
    if fm_yaml.is_empty() {
        body
    } else {
        format!("---\n{fm_yaml}---\n\n{body}")
    }
}

fn serialize_properties_frontmatter(properties: &Value) -> String {
    let Some(obj) = properties.as_object() else {
        return String::new();
    };
    let mut map = serde_yml::Mapping::new();
    if let Some(summary) = obj
        .get("summary")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        map.insert(
            serde_yml::Value::String("summary".to_owned()),
            serde_yml::Value::String(summary.to_owned()),
        );
    }
    if let Some(owner) = obj
        .get("owner")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        map.insert(
            serde_yml::Value::String("owner".to_owned()),
            serde_yml::Value::String(owner.to_owned()),
        );
    }
    if let Some(custom) = obj.get("custom").and_then(Value::as_object) {
        for (k, v) in custom {
            if let Some(vs) = v.as_str().map(str::trim).filter(|s| !s.is_empty())
                && !matches!(
                    k.as_str(),
                    "title" | "icon" | "access" | "labels" | "author" | "created_at" | "summary" | "owner"
                )
            {
                map.insert(
                    serde_yml::Value::String(k.clone()),
                    serde_yml::Value::String(vs.to_owned()),
                );
            }
        }
    }
    if map.is_empty() {
        return String::new();
    }
    serde_yml::to_string(&map).unwrap_or_default()
}

pub fn to_markdown_body(doc: &Value, include_assets: bool, issue_summaries: &HashMap<String, String>) -> String {
    let macros = MacroRenderContext::default();
    render_markdown_document("", doc, include_assets, issue_summaries, &macros, false, 0)
}

pub fn to_markdown_roundtrip(doc: &Value, include_assets: bool, issue_summaries: &HashMap<String, String>) -> String {
    let macros = MacroRenderContext::default();
    render_markdown_document("", doc, include_assets, issue_summaries, &macros, true, 0)
}

fn render_markdown_document(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    macros: &MacroRenderContext,
    roundtrip: bool,
    macro_depth: usize,
) -> String {
    let ctx = RenderContext {
        include_assets,
        issue_summaries,
        macros,
        headings: extract_headings(doc),
        roundtrip,
        macro_depth,
    };
    let mut blocks = Vec::new();
    if !roundtrip && !title.trim().is_empty() {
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
    let macros = MacroRenderContext::default();
    to_clean_html_with_macros(title, doc, include_assets, issue_summaries, &macros)
}

pub fn to_clean_html_with_macros(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    macros: &MacroRenderContext,
) -> String {
    render_clean_html_internal(title, doc, include_assets, issue_summaries, macros, 0)
}

fn render_clean_html_internal(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    macros: &MacroRenderContext,
    macro_depth: usize,
) -> String {
    let ctx = RenderContext {
        include_assets,
        issue_summaries,
        macros,
        headings: extract_headings(doc),
        roundtrip: false,
        macro_depth,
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
    macros: &'a MacroRenderContext,
    headings: Vec<DocHeading>,
    roundtrip: bool,
    macro_depth: usize,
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

fn html_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(semi) = after.find(';')
            && semi <= 10
        {
            let entity = &after[..=semi];
            let replacement = match entity {
                "&amp;" => Some("&"),
                "&lt;" => Some("<"),
                "&gt;" => Some(">"),
                "&quot;" => Some("\""),
                "&#39;" | "&apos;" => Some("'"),
                "&nbsp;" => Some(" "),
                _ => None,
            };
            if let Some(rep) = replacement {
                out.push_str(rep);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[amp + 1..];
    }
    out.push_str(rest);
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
            let lang = attr_str(node, "language").and_then(|l| sanitize_code_language(&l));
            if lang.as_deref().is_some_and(|l| l.eq_ignore_ascii_case("mermaid")) {
                out.push_str("<pre class=\"mermaid-block\" data-mermaid=\"true\"><code>");
                out.push_str(&html_escape(&raw_text(node)));
                out.push_str("</code></pre>");
                return;
            }
            let mut pre_attrs = String::new();
            if let Some(filename) = attr_str(node, "filename") {
                pre_attrs.push_str(&format!(" data-filename=\"{}\"", html_escape(filename.trim())));
            }
            if node
                .get("attrs")
                .and_then(|a| a.get("show_line_numbers"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                pre_attrs.push_str(" data-line-numbers=\"true\"");
            }
            if node
                .get("attrs")
                .and_then(|a| a.get("word_wrap"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                pre_attrs.push_str(" data-word-wrap=\"true\"");
            }
            match lang {
                Some(lang) => out.push_str(&format!(
                    "<pre{pre_attrs}><code class=\"language-{}\">",
                    html_escape(&lang)
                )),
                None => out.push_str(&format!("<pre{pre_attrs}><code>")),
            }
            out.push_str(&html_escape(&raw_text(node)));
            out.push_str("</code></pre>");
        }
        "drawioBlock" => {
            let (title, xml) = drawio_attrs(node);
            out.push_str(&format!(
                "<pre class=\"drawio-block\" data-drawio=\"true\" data-title=\"{}\"><code>{}</code></pre>",
                html_escape(&title),
                html_escape(&xml)
            ));
        }
        "mermaidBlock" => {
            let code = attr_str(node, "code").unwrap_or_default();
            out.push_str("<pre class=\"mermaid-block\" data-mermaid=\"true\"><code>");
            out.push_str(&html_escape(&code));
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
                let is_restricted = node
                    .get("attrs")
                    .and_then(|a| a.get("restricted"))
                    .and_then(Value::as_bool)
                    == Some(true);
                if is_restricted {
                    out.push_str(&format!(
                        "<span class=\"issue-embed-restricted\" data-issue-key=\"{0}\">{0}</span>",
                        html_escape(&key)
                    ));
                } else {
                    out.push_str(&format!(
                        "<span class=\"issue-embed\" data-issue-key=\"{}\">{}</span>",
                        html_escape(&key),
                        html_escape(&ctx.issue_label(&key))
                    ));
                }
            }
        }
        "pageEmbed" => {
            if let Some(id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64) {
                let title = html_escape(&attr_str(node, "title").unwrap_or_else(|| "Untitled".to_owned()));
                let href = attr_str(node, "public_url")
                    .and_then(|u| safe_href(&u))
                    .unwrap_or_else(|| format!("/docs/{id}"));
                out.push_str(&format!("<a class=\"page-embed\" href=\"{href}\">{title}</a>"));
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
        "statusBadge" => {
            if let Some(label) = attr_str(node, "label") {
                let color_raw = attr_str(node, "color");
                let color = match color_raw.as_deref() {
                    Some(c @ ("neutral" | "blue" | "green" | "yellow" | "red" | "purple")) => c,
                    _ => "neutral",
                };
                out.push_str(&format!(
                    "<span class=\"status-badge status-badge-{color}\" data-status-badge=\"true\" data-color=\"{color}\">{}</span>",
                    html_escape(label.trim())
                ));
            }
        }
        "mathInline" => {
            if let Some(latex) = attr_str(node, "latex") {
                out.push_str(&format!(
                    "<code class=\"math-inline\" data-math-inline=\"true\">{}</code>",
                    html_escape(&latex)
                ));
            }
        }
        "mathBlock" => {
            if let Some(latex) = attr_str(node, "latex") {
                out.push_str(&format!(
                    "<pre class=\"math-block\" data-math-block=\"true\"><code>{}</code></pre>",
                    html_escape(&latex)
                ));
            }
        }
        "footnoteReference" => {
            if let Some(id) = attr_str(node, "id") {
                let escaped_id = html_escape(id.trim());
                out.push_str(&format!(
                    "<sup class=\"footnote-ref\" data-footnote-ref=\"true\"><a href=\"#fn-{escaped_id}\">[{escaped_id}]</a></sup>"
                ));
            }
        }
        "footnoteDefinition" => {
            if let Some(id) = attr_str(node, "id") {
                let escaped_id = html_escape(id.trim());
                out.push_str(&format!(
                    "<div class=\"footnote-def\" id=\"fn-{escaped_id}\" data-footnote-def=\"true\" data-footnote-id=\"{escaped_id}\">"
                ));
                inner(out, cursor);
                out.push_str("</div>");
            }
        }
        "layoutColumns" => {
            let cols = node
                .get("attrs")
                .and_then(|a| a.get("columns"))
                .and_then(value_as_u64)
                .unwrap_or(2);
            let cols = if cols == 3 { 3 } else { 2 };
            out.push_str(&format!(
                "<div class=\"layout-columns\" data-columns=\"{cols}\" style=\"display:grid;grid-template-columns:repeat({cols},minmax(0,1fr));gap:1rem\">"
            ));
            inner(out, cursor);
            out.push_str("</div>");
        }
        "layoutColumn" => {
            out.push_str("<div class=\"layout-column\">");
            inner(out, cursor);
            out.push_str("</div>");
        }
        "tabsBlock" => {
            let active = node
                .get("attrs")
                .and_then(|a| a.get("active_tab"))
                .and_then(value_as_u64)
                .unwrap_or(0);
            out.push_str(&format!("<div class=\"tabs-block\" data-active-tab=\"{active}\">"));
            inner(out, cursor);
            out.push_str("</div>");
        }
        "tabPanel" => {
            let title = html_escape(&attr_str(node, "title").unwrap_or_else(|| "Tab".to_owned()));
            let lang_attr = attr_str(node, "language")
                .and_then(|l| sanitize_code_language(&l))
                .map(|l| format!(" data-language=\"{}\"", html_escape(&l)))
                .unwrap_or_default();
            out.push_str(&format!("<div class=\"tab-panel\" data-title=\"{title}\"{lang_attr}>"));
            out.push_str(&format!(
                "<div class=\"tab-panel-title\"><strong>{title}</strong></div>"
            ));
            inner(out, cursor);
            out.push_str("</div>");
        }
        "dateInline" => {
            if let Some(date) = attr_str(node, "date").filter(|d| is_valid_iso_date(d)) {
                let esc = html_escape(&date);
                out.push_str(&format!(
                    "<time class=\"date-inline\" data-date-inline=\"{esc}\" datetime=\"{esc}\">{esc}</time>"
                ));
            }
        }
        "anchor" => {
            if let Some(id) = attr_str(node, "id").filter(|id| is_safe_anchor_id(id)) {
                let esc = html_escape(&id);
                out.push_str(&format!("<span id=\"{esc}\" data-anchor-node=\"{esc}\"></span>"));
            }
        }
        "excerpt" => {
            let name = attr_str(node, "name")
                .map(|n| format!(" data-name=\"{}\"", html_escape(n.trim())))
                .unwrap_or_default();
            let hidden = node.get("attrs").and_then(|a| a.get("hidden")).and_then(Value::as_bool) == Some(true);
            let cls = if hidden {
                "doc-excerpt doc-excerpt-hidden"
            } else {
                "doc-excerpt"
            };
            out.push_str(&format!(
                "<div class=\"{cls}\" data-excerpt=\"true\"{name} data-hidden=\"{hidden}\">"
            ));
            inner(out, cursor);
            out.push_str("</div>");
        }
        "excerptInclude" => {
            if let Some(page_id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64) {
                let excerpt_name = attr_str(node, "excerpt_name");
                let key = MacroRenderContext::excerpt_key(page_id, excerpt_name.as_deref());
                if ctx.macro_depth == 0
                    && let Some(resolved) = ctx.macros.excerpts.get(&key)
                    && !resolved.restricted
                    && let Some(content_doc) = &resolved.content_doc
                {
                    let inner_html = render_clean_html_internal(
                        "",
                        content_doc,
                        ctx.include_assets,
                        ctx.issue_summaries,
                        ctx.macros,
                        ctx.macro_depth + 1,
                    );
                    out.push_str(&format!(
                        "<div class=\"excerpt-include\" data-page-id=\"{page_id}\">{inner_html}</div>"
                    ));
                } else {
                    out.push_str(&format!(
                        "<div class=\"excerpt-include excerpt-restricted\" data-page-id=\"{page_id}\" data-restricted=\"true\">[Restricted Page]</div>"
                    ));
                }
            }
        }
        "contentByLabel" => {
            let key = MacroRenderContext::content_by_label_key(node);
            out.push_str("<div class=\"macro-content-by-label\">");
            if let Some(entries) = ctx.macros.content_by_label.get(&key)
                && !entries.is_empty()
            {
                out.push_str("<ul>");
                for entry in entries {
                    out.push_str(&format!(
                        "<li><a href=\"{}\">{}</a>",
                        html_escape(&entry.url),
                        html_escape(&entry.title)
                    ));
                    if let Some(ex) = &entry.excerpt_text
                        && !ex.trim().is_empty()
                    {
                        out.push_str(&format!("<p>{}</p>", html_escape(ex)));
                    }
                    out.push_str("</li>");
                }
                out.push_str("</ul>");
            }
            out.push_str("</div>");
        }
        "pagePropertiesReport" => {
            let key = MacroRenderContext::page_properties_report_key(node);
            let cols: Vec<String> = node
                .get("attrs")
                .and_then(|a| a.get("columns"))
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_owned())
                        .collect()
                })
                .unwrap_or_default();
            out.push_str("<div class=\"macro-properties-report\">");
            if let Some(rows) = ctx.macros.page_properties_reports.get(&key)
                && !rows.is_empty()
            {
                out.push_str("<table><thead><tr><th>Title</th>");
                for col in &cols {
                    out.push_str(&format!("<th>{}</th>", html_escape(col)));
                }
                out.push_str("</tr></thead><tbody>");
                for row in rows {
                    out.push_str(&format!(
                        "<tr><td><a href=\"{}\">{}</a></td>",
                        html_escape(&row.url),
                        html_escape(&row.title)
                    ));
                    for col in &cols {
                        let cell_val = property_lookup(&row.properties, col);
                        out.push_str(&format!("<td>{}</td>", html_escape(&cell_val)));
                    }
                    out.push_str("</tr>");
                }
                out.push_str("</tbody></table>");
            }
            out.push_str("</div>");
        }
        "inlineTasksReport" => {
            let key = MacroRenderContext::inline_tasks_report_key(node);
            out.push_str("<div class=\"macro-inline-tasks-report\">");
            if let Some(tasks) = ctx.macros.inline_tasks_reports.get(&key)
                && !tasks.is_empty()
            {
                out.push_str("<ul class=\"task-list\">");
                for task in tasks {
                    let chk = if task.checked { " checked" } else { "" };
                    out.push_str(&format!(
                        "<li><input type=\"checkbox\" disabled{chk}> <span>{}</span>",
                        html_escape(&task.body_text)
                    ));
                    if let Some(due) = &task.due_date {
                        out.push_str(&format!(" <time data-date-inline=\"{0}\">{0}</time>", html_escape(due)));
                    }
                    out.push_str(&format!(
                        " (<a href=\"{}\">{}</a>)</li>",
                        html_escape(&task.page_url),
                        html_escape(&task.page_title)
                    ));
                }
                out.push_str("</ul>");
            }
            out.push_str("</div>");
        }
        "jqlIssuesBlock" => {
            let jql = attr_str(node, "jql").unwrap_or_default();
            let view_mode = attr_str(node, "view_mode").unwrap_or_else(|| "table".to_owned());
            out.push_str(&format!(
                "<div class=\"macro-jql-issues-block\" data-jql-issues-block=\"true\" data-jql=\"{}\" data-view-mode=\"{}\"></div>",
                html_escape(&jql),
                html_escape(&view_mode)
            ));
        }
        "inlineDatabase" => {
            let db_id = node
                .get("attrs")
                .and_then(|a| a.get("database_id"))
                .and_then(value_as_u64)
                .map(|id| id.to_string())
                .unwrap_or_default();
            out.push_str(&format!(
                "<div class=\"inline-database\" data-inline-database=\"true\" data-database-id=\"{}\"></div>",
                html_escape(&db_id)
            ));
        }
        "syncedBlock" => {
            let sync_id = attr_str(node, "sync_group_id").unwrap_or_default();
            let restricted = node
                .get("attrs")
                .and_then(|a| a.get("restricted"))
                .and_then(Value::as_bool)
                == Some(true);
            if restricted {
                out.push_str(&format!(
                    "<div class=\"synced-block\" data-synced-block=\"true\" data-sync-group-id=\"{}\" data-restricted=\"true\">[Restricted Block]</div>",
                    html_escape(&sync_id)
                ));
            } else {
                out.push_str(&format!(
                    "<div class=\"synced-block\" data-synced-block=\"true\" data-sync-group-id=\"{}\">",
                    html_escape(&sync_id)
                ));
                inner(out, cursor);
                out.push_str("</div>");
            }
        }
        "openApiBlock" => {
            let title = attr_str(node, "title").unwrap_or_else(|| "OpenAPI Spec".to_owned());
            out.push_str(&format!(
                "<div class=\"openapi-block\" data-openapi-block=\"true\" data-title=\"{0}\"><strong>{0}</strong></div>",
                html_escape(&title)
            ));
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
            "subscript" => format!("<sub>{html}</sub>"),
            "superscript" => format!("<sup>{html}</sup>"),
            "code" => format!("<code>{html}</code>"),
            "highlight" => match attrs
                .and_then(|a| a.get("color"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| is_safe_css_color(c))
            {
                Some(color) => format!(
                    "<mark data-color=\"{0}\" style=\"background-color:{0}\">{html}</mark>",
                    html_escape(color)
                ),
                None => format!("<mark>{html}</mark>"),
            },
            "textStyle" => match attrs
                .and_then(|a| a.get("color"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| is_safe_css_color(c))
            {
                Some(color) => format!("<span style=\"color:{}\">{html}</span>", html_escape(color)),
                None => html,
            },
            "commentHighlight" => {
                let anchor = attrs
                    .and_then(|a| a.get("anchorId"))
                    .and_then(Value::as_str)
                    .map(html_escape)
                    .unwrap_or_default();
                format!("<mark class=\"comment-highlight\" data-anchor-id=\"{anchor}\">{html}</mark>")
            }
            "suggestionInsert" => format!("<ins class=\"suggestion-insert\">{html}</ins>"),
            "suggestionDelete" => format!("<del class=\"suggestion-delete\">{html}</del>"),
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
                    if ctx.roundtrip {
                        match ctx.issue_summaries.get(&key).filter(|s| !s.is_empty()) {
                            Some(summary) => out.push_str(&format!("[[issue:{key}|{}]]", summary.replace("]]", ""))),
                            None => out.push_str(&format!("[[issue:{key}]]")),
                        }
                    } else {
                        out.push_str(&format!("[{key}]"));
                        if let Some(summary) = ctx.issue_summaries.get(&key).filter(|s| !s.is_empty()) {
                            out.push(' ');
                            out.push_str(&md_escape_inline(summary));
                        }
                    }
                }
            }
            "pageEmbed" => {
                if let Some(id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64) {
                    let title = attr_str(node, "title").unwrap_or_else(|| "Untitled".to_owned());
                    if ctx.roundtrip {
                        out.push_str(&format!("[[page:{id}|{}]]", title.replace("]]", "")));
                    } else {
                        out.push_str(&format!("[{}](/docs/{id})", md_escape_inline(&title)));
                    }
                }
            }
            "image" => {
                if ctx.include_assets
                    && let Some(src) = attr_str(node, "src").filter(|s| is_safe_url(s))
                {
                    let alt = attr_str(node, "alt").unwrap_or_default();
                    let title = attr_str(node, "title");
                    match title {
                        Some(t) => out.push_str(&format!(
                            "![{}]({src} \"{}\")",
                            md_escape_inline(&alt),
                            t.replace('"', "\\\"")
                        )),
                        None => out.push_str(&format!("![{}]({src})", md_escape_inline(&alt))),
                    }
                }
            }
            "statusBadge" => {
                if let Some(label) = attr_str(node, "label") {
                    let color_raw = attr_str(node, "color");
                    let color = match color_raw.as_deref() {
                        Some(c @ ("neutral" | "blue" | "green" | "yellow" | "red" | "purple")) => c,
                        _ => "neutral",
                    };
                    if ctx.roundtrip {
                        let clean_label = label.trim().replace("-->", "");
                        out.push_str(&format!("<!-- status:{color}|{clean_label} -->"));
                    } else {
                        out.push_str(&format!("[{}]", md_escape_inline(label.trim())));
                    }
                }
            }
            "dateInline" => {
                if let Some(date) = attr_str(node, "date").filter(|d| is_valid_iso_date(d)) {
                    if ctx.roundtrip {
                        out.push_str(&format!("<!-- date:{date} -->"));
                    } else {
                        out.push_str(&date);
                    }
                }
            }
            "anchor" => {
                if let Some(id) = attr_str(node, "id").filter(|id| is_safe_anchor_id(id))
                    && ctx.roundtrip
                {
                    out.push_str(&format!("<!-- anchor:{id} -->"));
                }
            }
            "excerptInclude" => {
                if let Some(page_id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64) {
                    let excerpt_name = attr_str(node, "excerpt_name");
                    if ctx.roundtrip {
                        match excerpt_name {
                            Some(name) if !name.trim().is_empty() => {
                                out.push_str(&format!("[[excerpt-include:{page_id}|{}]]", name.replace("]]", "")));
                            }
                            _ => out.push_str(&format!("[[excerpt-include:{page_id}]]")),
                        }
                    } else {
                        let key = MacroRenderContext::excerpt_key(page_id, excerpt_name.as_deref());
                        if ctx.macro_depth == 0
                            && let Some(resolved) = ctx.macros.excerpts.get(&key)
                            && !resolved.restricted
                            && let Some(content_doc) = &resolved.content_doc
                        {
                            let body = render_markdown_document(
                                "",
                                content_doc,
                                ctx.include_assets,
                                ctx.issue_summaries,
                                ctx.macros,
                                false,
                                ctx.macro_depth + 1,
                            );
                            out.push_str(body.trim());
                        } else {
                            out.push_str("[Restricted Page]");
                        }
                    }
                }
            }
            "mathInline" => {
                if let Some(latex) = attr_str(node, "latex") {
                    out.push_str(&format!("${}$", latex.trim()));
                }
            }
            "footnoteReference" => {
                if let Some(id) = attr_str(node, "id") {
                    out.push_str(&format!("[^{}]", id.trim()));
                }
            }
            "smartLink" => {
                if let Some(url) = attr_str(node, "url").filter(|s| is_safe_url(s)) {
                    let title = attr_str(node, "title").unwrap_or_else(|| url.clone());
                    out.push_str(&format!("[{}]({url})", md_escape_inline(&title)));
                }
            }
            "mediaEmbed" => {
                if ctx.include_assets
                    && let Some(src) = attr_str(node, "src").filter(|s| is_safe_url(s))
                {
                    let name = attr_str(node, "filename").unwrap_or_else(|| "Attachment".to_owned());
                    out.push_str(&format!("[{}]({src})", md_escape_inline(&name)));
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
    let is_sug_delete = marks
        .iter()
        .any(|m| m.get("type").and_then(Value::as_str) == Some("suggestionDelete"));
    if is_sug_delete {
        return String::new();
    }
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
            "underline" => format!("<u>{out}</u>"),
            "subscript" => format!("<sub>{out}</sub>"),
            "superscript" => format!("<sup>{out}</sup>"),
            "highlight" => match mark
                .get("attrs")
                .and_then(|a| a.get("color"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| is_safe_css_color(c))
            {
                Some(color) => format!("<mark data-color=\"{color}\">{out}</mark>"),
                None => format!("<mark>{out}</mark>"),
            },
            "textStyle" => match mark
                .get("attrs")
                .and_then(|a| a.get("color"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|c| is_safe_css_color(c))
            {
                Some(color) => format!("<span style=\"color:{color}\">{out}</span>"),
                None => out,
            },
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

fn md_list_item(node: &Value, marker: &str, continuation_indent: &str, ctx: &RenderContext<'_>) -> String {
    let body = md_blocks(children(node), ctx).join("\n");
    md_prefix_lines(if body.is_empty() { " " } else { &body }, marker, continuation_indent)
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
            .map(|item| md_list_item(item, "- ", "  ", ctx))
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
                .map(|(i, item)| {
                    let marker = format!("{}. ", start + i as u64);
                    let indent = " ".repeat(marker.chars().count());
                    md_list_item(item, &marker, &indent, ctx)
                })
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
                md_list_item(item, if checked { "- [x] " } else { "- [ ] " }, "  ", ctx)
            })
            .collect::<Vec<_>>()
            .join("\n"),
        "blockquote" => md_prefix_lines(&md_blocks(children(node), ctx).join("\n\n"), "> ", "> "),
        "callout" => {
            let tone = callout_tone(node);
            let label = match tone.as_str() {
                "warning" => "WARNING",
                "success" => "TIP",
                "danger" => "CAUTION",
                _ => "NOTE",
            };
            let icon = attr_str(node, "icon").unwrap_or_default();
            let body = md_blocks(children(node), ctx).join("\n\n");
            let mut prefix_comments = Vec::new();
            if ctx.roundtrip {
                if tone == "neutral" {
                    prefix_comments.push("<!-- callout:tone=neutral -->".to_owned());
                }
                if !icon.trim().is_empty() {
                    prefix_comments.push(format!("<!-- callout:icon={} -->", icon.trim().replace("-->", "")));
                }
            }
            let quote = md_prefix_lines(&format!("[!{label}]\n{body}"), "> ", "> ");
            if prefix_comments.is_empty() {
                quote
            } else {
                format!("{}\n{quote}", prefix_comments.join("\n"))
            }
        }
        "toggleBlock" => {
            let title = attr_str(node, "title").unwrap_or_default();
            let open = node.get("attrs").and_then(|a| a.get("open")).and_then(Value::as_bool) == Some(true);
            let open_attr = if ctx.roundtrip && open { " open" } else { "" };
            let body = md_blocks(children(node), ctx).join("\n\n");
            format!(
                "<details{open_attr}>\n<summary>{}</summary>\n\n{body}\n\n</details>",
                html_escape(&title)
            )
        }
        "codeBlock" => {
            let lang = attr_str(node, "language").unwrap_or_default();
            let code = raw_text(node);
            let fence = if code.contains("```") { "~~~~" } else { "```" };
            let mut meta = Map::new();
            if let Some(filename) = attr_str(node, "filename") {
                meta.insert("filename".to_owned(), Value::String(filename));
            }
            if node
                .get("attrs")
                .and_then(|a| a.get("show_line_numbers"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                meta.insert("show_line_numbers".to_owned(), Value::Bool(true));
            }
            if node
                .get("attrs")
                .and_then(|a| a.get("word_wrap"))
                .and_then(Value::as_bool)
                == Some(true)
            {
                meta.insert("word_wrap".to_owned(), Value::Bool(true));
            }
            let fenced = format!("{fence}{lang}\n{code}\n{fence}");
            if meta.is_empty() {
                fenced
            } else {
                format!("<!-- code:{} -->\n{fenced}", Value::Object(meta))
            }
        }
        "drawioBlock" => {
            let (title, xml) = drawio_attrs(node);
            let fence = if xml.contains("```") { "~~~~" } else { "```" };
            let fenced = format!("{fence}drawio\n{xml}\n{fence}");
            if title.is_empty() {
                fenced
            } else {
                format!("<!-- code:{} -->\n{fenced}", json!({ "filename": title }))
            }
        }
        "mermaidBlock" => {
            let code = attr_str(node, "code").unwrap_or_default();
            let fence = if code.contains("```") { "~~~~" } else { "```" };
            format!("{fence}mermaid\n{code}\n{fence}")
        }
        "layoutColumns" => {
            let count = node
                .get("attrs")
                .and_then(|a| a.get("columns"))
                .and_then(value_as_u64)
                .unwrap_or(2);
            let cols = if count == 3 { 3 } else { 2 };
            let inner_cols: Vec<String> = children(node)
                .iter()
                .filter(|c| c.get("type").and_then(Value::as_str) == Some("layoutColumn"))
                .map(|col| {
                    let body = md_blocks(children(col), ctx).join("\n\n");
                    format!(":::column\n{body}\n:::")
                })
                .collect();
            format!(":::columns{{count={cols}}}\n{}\n:::", inner_cols.join("\n"))
        }
        "tabsBlock" => {
            let panels: Vec<String> = children(node)
                .iter()
                .filter(|c| c.get("type").and_then(Value::as_str) == Some("tabPanel"))
                .map(|panel| {
                    let title = attr_str(panel, "title")
                        .unwrap_or_else(|| "Tab".to_owned())
                        .replace('"', "'");
                    let lang_part = attr_str(panel, "language")
                        .and_then(|l| sanitize_code_language(&l))
                        .map(|l| format!(" language=\"{l}\""))
                        .unwrap_or_default();
                    let body = md_blocks(children(panel), ctx).join("\n\n");
                    format!(":::tab{{title=\"{title}\"{lang_part}}}\n{body}\n:::")
                })
                .collect();
            format!(":::tabs\n{}\n:::", panels.join("\n"))
        }
        "excerpt" => {
            let name_part = attr_str(node, "name")
                .map(|n| format!("name=\"{}\"", n.replace('"', "'")))
                .unwrap_or_default();
            let hidden = node.get("attrs").and_then(|a| a.get("hidden")).and_then(Value::as_bool) == Some(true);
            let mut attrs_parts = Vec::new();
            if !name_part.is_empty() {
                attrs_parts.push(name_part);
            }
            attrs_parts.push(format!("hidden={hidden}"));
            let body = md_blocks(children(node), ctx).join("\n\n");
            format!(":::excerpt{{{}}}\n{body}\n:::", attrs_parts.join(" "))
        }
        "excerptInclude" => md_inline(std::slice::from_ref(node), ctx),
        "contentByLabel" => {
            if ctx.roundtrip {
                let attrs = node.get("attrs").cloned().unwrap_or_else(|| json!({}));
                format!("<!-- macro:content-by-label {attrs} -->")
            } else {
                let key = MacroRenderContext::content_by_label_key(node);
                let Some(entries) = ctx.macros.content_by_label.get(&key) else {
                    return None;
                };
                if entries.is_empty() {
                    return None;
                }
                entries
                    .iter()
                    .map(|e| format!("- [{}]({})", md_escape_inline(&e.title), e.url))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "pagePropertiesReport" => {
            if ctx.roundtrip {
                let attrs = node.get("attrs").cloned().unwrap_or_else(|| json!({}));
                format!("<!-- macro:page-properties-report {attrs} -->")
            } else {
                let key = MacroRenderContext::page_properties_report_key(node);
                let Some(rows) = ctx.macros.page_properties_reports.get(&key) else {
                    return None;
                };
                if rows.is_empty() {
                    return None;
                }
                let cols: Vec<String> = node
                    .get("attrs")
                    .and_then(|a| a.get("columns"))
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(|s| s.trim().to_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                let mut header = vec!["Title".to_owned()];
                header.extend(cols.iter().cloned());
                let mut lines = Vec::new();
                lines.push(format!("| {} |", header.join(" | ")));
                lines.push(format!("|{}|", vec![" --- "; header.len()].join("|")));
                for row in rows {
                    let mut cells = vec![format!("[{}]({})", md_escape_inline(&row.title), row.url)];
                    for col in &cols {
                        cells.push(property_lookup(&row.properties, col).replace('|', "\\|"));
                    }
                    lines.push(format!("| {} |", cells.join(" | ")));
                }
                lines.join("\n")
            }
        }
        "inlineTasksReport" => {
            if ctx.roundtrip {
                let attrs = node.get("attrs").cloned().unwrap_or_else(|| json!({}));
                format!("<!-- macro:inline-tasks-report {attrs} -->")
            } else {
                let key = MacroRenderContext::inline_tasks_report_key(node);
                let Some(tasks) = ctx.macros.inline_tasks_reports.get(&key) else {
                    return None;
                };
                if tasks.is_empty() {
                    return None;
                }
                tasks
                    .iter()
                    .map(|t| {
                        let box_str = if t.checked { "- [x] " } else { "- [ ] " };
                        let due = t.due_date.as_deref().map(|d| format!(" ({d})")).unwrap_or_default();
                        format!("{box_str}{}{due}", t.body_text)
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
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
            if ctx.roundtrip {
                "[[toc]]".to_owned()
            } else {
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
        }
        "mathBlock" => {
            let latex = attr_str(node, "latex")?;
            format!("$$\n{}\n$$", latex.trim())
        }
        "footnoteDefinition" => {
            let id = attr_str(node, "id")?;
            let body = md_blocks(children(node), ctx).join("\n\n");
            md_prefix_lines(
                if body.is_empty() { " " } else { &body },
                &format!("[^{}]: ", id.trim()),
                "    ",
            )
        }
        "jqlIssuesBlock" => {
            if ctx.roundtrip {
                let attrs = node.get("attrs").cloned().unwrap_or_else(|| json!({}));
                let payload = serde_json::to_string_pretty(&attrs).unwrap_or_default();
                let fence = if payload.contains("```") { "~~~~" } else { "```" };
                format!("{fence}compasify:jql\n{payload}\n{fence}")
            } else {
                let label = attr_str(node, "saved_filter_name")
                    .or_else(|| attr_str(node, "jql"))
                    .unwrap_or_else(|| "JQL Issues".to_owned());
                format!("> [JQL Issues: {}]", md_escape_inline(&label))
            }
        }
        "inlineDatabase" => {
            if ctx.roundtrip {
                let db_id = node
                    .get("attrs")
                    .and_then(|a| a.get("database_id"))
                    .and_then(value_as_u64)
                    .unwrap_or(0);
                let view_id = node
                    .get("attrs")
                    .and_then(|a| a.get("view_id"))
                    .and_then(value_as_u64)
                    .unwrap_or(0);
                format!(":::database{{id={db_id} view={view_id}}}\n:::")
            } else {
                let db_id = node
                    .get("attrs")
                    .and_then(|a| a.get("database_id"))
                    .and_then(value_as_u64)
                    .unwrap_or(0);
                if db_id > 0 {
                    format!("[Database #{db_id}]")
                } else {
                    String::new()
                }
            }
        }
        "syncedBlock" => {
            let sync_id = attr_str(node, "sync_group_id").unwrap_or_default();
            let restricted = node
                .get("attrs")
                .and_then(|a| a.get("restricted"))
                .and_then(Value::as_bool)
                == Some(true);
            if restricted {
                "[Restricted Block]".to_owned()
            } else if ctx.roundtrip {
                let body = md_blocks(children(node), ctx).join("\n\n");
                format!(":::synced{{id=\"{}\"}}\n{body}\n:::", sync_id.replace('"', ""))
            } else {
                md_blocks(children(node), ctx).join("\n\n")
            }
        }
        "openApiBlock" => {
            if ctx.roundtrip {
                let attrs = node.get("attrs").cloned().unwrap_or_else(|| json!({}));
                let payload = serde_json::to_string_pretty(&attrs).unwrap_or_default();
                let fence = if payload.contains("```") { "~~~~" } else { "```" };
                format!("{fence}compasify:openapi\n{payload}\n{fence}")
            } else if let Some(title) = attr_str(node, "title") {
                format!("**{}**", md_escape_inline(&title))
            } else {
                "[OpenAPI Spec]".to_owned()
            }
        }
        "issueEmbed" | "pageEmbed" | "text" | "mention" | "statusBadge" | "dateInline" | "anchor" | "mathInline"
        | "footnoteReference" => md_inline(std::slice::from_ref(node), ctx),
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

fn property_lookup(properties: &Value, col: &str) -> String {
    let trimmed = col.trim();
    if trimmed.eq_ignore_ascii_case("summary") {
        return properties
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
    }
    if trimmed.eq_ignore_ascii_case("owner") {
        return properties
            .get("owner")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
    }
    properties
        .get("custom")
        .and_then(|c| c.get(trimmed))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

// ============================================================================
// Markdown -> TipTap AST Importer
// ============================================================================

#[derive(Debug, Deserialize)]
struct RawYamlFrontmatter {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    access: Option<String>,
    #[serde(default)]
    labels: Option<serde_yml::Value>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    owner: Option<String>,
}

fn split_yaml_frontmatter(input: &str) -> (PageFrontmatter, &str) {
    let normalized = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    let after_open = if let Some(rest) = normalized.strip_prefix("---\n") {
        rest
    } else if let Some(rest) = normalized.strip_prefix("---\r\n") {
        rest
    } else {
        return (PageFrontmatter::default(), normalized);
    };

    let mut offset = 0usize;
    let mut found_end = None;
    for line in after_open.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed == "---" || trimmed == "..." {
            found_end = Some((offset, offset + line.len()));
            break;
        }
        offset += line.len();
    }
    if found_end.is_none() && after_open.trim_end_matches(['\r', '\n']) == "---" {
        found_end = Some((after_open.len(), after_open.len()));
    }

    let Some((yaml_end, body_start)) = found_end else {
        return (PageFrontmatter::default(), normalized);
    };

    let yaml_slice = &after_open[..yaml_end];
    let Ok(val) = serde_yml::from_str::<serde_yml::Value>(yaml_slice) else {
        return (PageFrontmatter::default(), normalized);
    };
    let Some(mapping) = val.as_mapping() else {
        return (PageFrontmatter::default(), normalized);
    };

    let mut custom = BTreeMap::new();
    for (k, v) in mapping {
        let Some(key_str) = k.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        if matches!(
            key_str,
            "title" | "icon" | "access" | "labels" | "author" | "created_at" | "summary" | "owner"
        ) {
            continue;
        }
        let val_str = match v {
            serde_yml::Value::String(s) => s.trim().to_owned(),
            serde_yml::Value::Number(n) => n.to_string(),
            serde_yml::Value::Bool(b) => b.to_string(),
            _ => continue,
        };
        if !val_str.is_empty() {
            custom.insert(
                truncate_chars(key_str, MAX_PROP_CUSTOM_KEY_LEN),
                truncate_chars(&val_str, MAX_PROP_CUSTOM_VAL_LEN),
            );
            if custom.len() >= MAX_PROP_CUSTOM_ENTRIES {
                break;
            }
        }
    }

    let Ok(raw) = serde_yml::from_value::<RawYamlFrontmatter>(val) else {
        return (PageFrontmatter::default(), normalized);
    };

    let labels = match raw.labels {
        Some(serde_yml::Value::Sequence(seq)) => seq
            .into_iter()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_owned()))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(serde_yml::Value::String(s)) => s
            .split(',')
            .map(|part| part.trim().to_owned())
            .filter(|part| !part.is_empty())
            .collect(),
        _ => Vec::new(),
    };

    let fm = PageFrontmatter {
        title: raw.title.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        icon: raw.icon.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        access: raw.access.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        labels,
        author: raw.author.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        created_at: raw.created_at.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
        summary: raw
            .summary
            .map(|s| truncate_chars(s.trim(), MAX_PROP_SUMMARY_LEN))
            .filter(|s| !s.is_empty()),
        owner: raw
            .owner
            .map(|s| truncate_chars(s.trim(), MAX_PROP_OWNER_LEN))
            .filter(|s| !s.is_empty()),
        custom,
    };
    (fm, &after_open[body_start..])
}

#[derive(Debug)]
enum MarkdownSegment {
    Markdown(String),
    Toggle {
        title: String,
        open: bool,
        body: String,
    },
    Columns {
        count: usize,
        columns: Vec<String>,
    },
    Tabs {
        panels: Vec<(String, Option<String>, String)>,
    },
    Excerpt {
        name: Option<String>,
        hidden: bool,
        body: String,
    },
    Database {
        database_id: Option<u64>,
        view_id: Option<u64>,
    },
    Synced {
        sync_group_id: String,
        body: String,
    },
}

fn split_toggle_segments(input: &str) -> Vec<MarkdownSegment> {
    let lines: Vec<&str> = input.lines().collect();
    let mut segments = Vec::new();
    let mut md_buf: Vec<&str> = Vec::new();
    let mut i = 0;
    let mut in_fence: Option<(char, usize)> = None;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if let Some((fence_char, fence_len)) = in_fence {
            md_buf.push(line);
            if is_closing_fence(trimmed, fence_char, fence_len) {
                in_fence = None;
            }
            i += 1;
            continue;
        }

        if let Some((fc, fl)) = detect_opening_fence(trimmed) {
            in_fence = Some((fc, fl));
            md_buf.push(line);
            i += 1;
            continue;
        }

        if is_details_open_line(trimmed)
            && let Some((title, open, body, next_idx)) = extract_details_block(&lines, i)
        {
            flush_md_buf(&mut md_buf, &mut segments);
            segments.push(MarkdownSegment::Toggle { title, open, body });
            i = next_idx;
            continue;
        }

        if is_colon_toggle_open(trimmed)
            && let Some((title, open, body, next_idx)) = extract_colon_toggle_block(&lines, i)
        {
            flush_md_buf(&mut md_buf, &mut segments);
            segments.push(MarkdownSegment::Toggle { title, open, body });
            i = next_idx;
            continue;
        }

        if trimmed.starts_with(":::columns")
            && let Some((count, columns, next_idx)) = extract_columns_block(&lines, i)
        {
            flush_md_buf(&mut md_buf, &mut segments);
            segments.push(MarkdownSegment::Columns { count, columns });
            i = next_idx;
            continue;
        }

        if trimmed.starts_with(":::tabs")
            && let Some((panels, next_idx)) = extract_tabs_block(&lines, i)
        {
            flush_md_buf(&mut md_buf, &mut segments);
            segments.push(MarkdownSegment::Tabs { panels });
            i = next_idx;
            continue;
        }

        if trimmed.starts_with(":::excerpt")
            && let Some((name, hidden, body, next_idx)) = extract_excerpt_block(&lines, i)
        {
            flush_md_buf(&mut md_buf, &mut segments);
            segments.push(MarkdownSegment::Excerpt { name, hidden, body });
            i = next_idx;
            continue;
        }

        if trimmed.starts_with(":::database")
            && let Some((database_id, view_id, next_idx)) = extract_database_block(&lines, i)
        {
            flush_md_buf(&mut md_buf, &mut segments);
            segments.push(MarkdownSegment::Database { database_id, view_id });
            i = next_idx;
            continue;
        }

        if trimmed.starts_with(":::synced")
            && let Some((sync_group_id, body, next_idx)) = extract_synced_block(&lines, i)
        {
            flush_md_buf(&mut md_buf, &mut segments);
            segments.push(MarkdownSegment::Synced { sync_group_id, body });
            i = next_idx;
            continue;
        }

        md_buf.push(line);
        i += 1;
    }

    flush_md_buf(&mut md_buf, &mut segments);
    segments
}

fn flush_md_buf(buf: &mut Vec<&str>, segments: &mut Vec<MarkdownSegment>) {
    if !buf.is_empty() {
        segments.push(MarkdownSegment::Markdown(buf.join("\n")));
        buf.clear();
    }
}

fn detect_opening_fence(trimmed: &str) -> Option<(char, usize)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    if count >= 3 {
        if first == '`' && trimmed[count..].contains('`') {
            return None;
        }
        Some((first, count))
    } else {
        None
    }
}

fn is_closing_fence(trimmed: &str, fence_char: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == fence_char).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}

fn is_details_open_line(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower == "<details>" || lower.starts_with("<details ") || lower.starts_with("<details>")
}

fn extract_details_block(lines: &[&str], start: usize) -> Option<(String, bool, String, usize)> {
    let first_trimmed = lines[start].trim();
    let tag_end = first_trimmed.find('>')?;
    let tag_header = &first_trimmed[..tag_end];
    let open = tag_header
        .to_ascii_lowercase()
        .split_whitespace()
        .skip(1)
        .any(|attr| attr == "open" || attr.starts_with("open="));

    let mut collected = Vec::new();
    let after_open = first_trimmed[tag_end + 1..].trim();
    if !after_open.is_empty() {
        if let Some(close_pos) = after_open.to_ascii_lowercase().find("</details>") {
            let inner = &after_open[..close_pos];
            let (title, body) = split_summary_from_inner(inner);
            return Some((title, open, body, start + 1));
        }
        collected.push(after_open.to_owned());
    }

    let mut depth = 1usize;
    let mut i = start + 1;
    let mut in_fence: Option<(char, usize)> = None;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if let Some((fc, fl)) = in_fence {
            collected.push(line.to_owned());
            if is_closing_fence(trimmed, fc, fl) {
                in_fence = None;
            }
            i += 1;
            continue;
        }
        if let Some((fc, fl)) = detect_opening_fence(trimmed) {
            in_fence = Some((fc, fl));
            collected.push(line.to_owned());
            i += 1;
            continue;
        }

        let lower = trimmed.to_ascii_lowercase();
        if is_details_open_line(trimmed) && !lower.contains("</details>") {
            depth += 1;
            collected.push(line.to_owned());
            i += 1;
            continue;
        }
        if let Some(close_pos) = lower.find("</details>") {
            depth -= 1;
            if depth == 0 {
                let before_close = &trimmed[..close_pos];
                if !before_close.trim().is_empty() {
                    collected.push(before_close.to_owned());
                }
                let inner = collected.join("\n");
                let (title, body) = split_summary_from_inner(&inner);
                return Some((title, open, body, i + 1));
            }
        }
        collected.push(line.to_owned());
        i += 1;
    }
    None
}

fn split_summary_from_inner(inner: &str) -> (String, String) {
    let lower = inner.to_ascii_lowercase();
    if let Some(sum_start) = lower.find("<summary")
        && let Some(rel_gt) = inner[sum_start..].find('>')
    {
        let content_start = sum_start + rel_gt + 1;
        if let Some(rel_end) = lower[content_start..].find("</summary>") {
            let content_end = content_start + rel_end;
            let raw_title = inner[content_start..content_end].trim();
            let title = html_unescape(raw_title);
            let mut body = String::new();
            body.push_str(inner[..sum_start].trim_end());
            let rest = inner[content_end + "</summary>".len()..].trim_start();
            if !body.is_empty() && !rest.is_empty() {
                body.push('\n');
            }
            body.push_str(rest);
            return (title, body);
        }
    }
    (String::new(), inner.trim().to_owned())
}

fn is_colon_toggle_open(trimmed: &str) -> bool {
    trimmed.starts_with(":::toggle")
}

fn extract_colon_toggle_block(lines: &[&str], start: usize) -> Option<(String, bool, String, usize)> {
    let header = lines[start].trim().strip_prefix(":::toggle")?.trim();
    let mut title = String::new();
    let mut open = true;

    if let Some(inner) = header.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        if let Some(t_pos) = inner.find("title=\"") {
            let rest = &inner[t_pos + 7..];
            if let Some(end_q) = rest.find('"') {
                title = rest[..end_q].to_owned();
            }
        }
        if inner.contains("open=false") {
            open = false;
        }
    } else if let Some(inner) = header.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        title = inner.trim().to_owned();
    } else if !header.is_empty() {
        title = header.trim_matches('"').to_owned();
    }

    let mut body_lines = Vec::new();
    let mut depth = 1usize;
    let mut i = start + 1;
    let mut in_fence: Option<(char, usize)> = None;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if let Some((fc, fl)) = in_fence {
            body_lines.push(line);
            if is_closing_fence(trimmed, fc, fl) {
                in_fence = None;
            }
            i += 1;
            continue;
        }
        if let Some((fc, fl)) = detect_opening_fence(trimmed) {
            in_fence = Some((fc, fl));
            body_lines.push(line);
            i += 1;
            continue;
        }
        if trimmed.starts_with(":::") && trimmed.len() > 3 {
            depth += 1;
        } else if trimmed == ":::" {
            depth -= 1;
            if depth == 0 {
                return Some((title, open, body_lines.join("\n"), i + 1));
            }
        }
        body_lines.push(line);
        i += 1;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkdownImportOptions {
    pub allow_frontmatter: bool,
    pub hard_breaks: bool,
}

impl Default for MarkdownImportOptions {
    fn default() -> Self {
        Self {
            allow_frontmatter: true,
            hard_breaks: false,
        }
    }
}

struct ParseState<'a> {
    ctx: &'a ImportLinkContext,
    unresolved_links: Vec<UnresolvedDocLink>,
    inferred_title: Option<String>,
    hard_breaks: bool,
}

impl<'a> ParseState<'a> {
    fn new(ctx: &'a ImportLinkContext) -> Self {
        Self {
            ctx,
            unresolved_links: Vec::new(),
            inferred_title: None,
            hard_breaks: false,
        }
    }

    fn record_link(&mut self, prefix: &str, kind: UnresolvedLinkKind) -> String {
        let idx = self.unresolved_links.len();
        let token = format!("compasify-import://{prefix}/{idx}");
        self.unresolved_links.push(UnresolvedDocLink {
            placeholder_token: token.clone(),
            kind,
        });
        token
    }

    fn record_remote_image(&mut self, url: String, alt: Option<String>) {
        self.unresolved_links.push(UnresolvedDocLink {
            placeholder_token: url.clone(),
            kind: UnresolvedLinkKind::RemoteImage { url, alt },
        });
    }

    fn record_issue_key(&mut self, key: String) {
        self.unresolved_links.push(UnresolvedDocLink {
            placeholder_token: format!("#{key}"),
            kind: UnresolvedLinkKind::IssueKey { key },
        });
    }
}

pub fn markdown_to_doc(markdown: &str, ctx: &ImportLinkContext) -> MarkdownImportResult {
    markdown_to_doc_with_options(markdown, ctx, MarkdownImportOptions::default())
}

pub fn markdown_to_doc_with_options(
    markdown: &str,
    ctx: &ImportLinkContext,
    options: MarkdownImportOptions,
) -> MarkdownImportResult {
    let normalized = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let (frontmatter, body) = if options.allow_frontmatter {
        split_yaml_frontmatter(&normalized)
    } else {
        (PageFrontmatter::default(), normalized.as_str())
    };
    let mut state = ParseState::new(ctx);
    state.hard_breaks = options.hard_breaks;
    state.inferred_title = frontmatter.title.clone();

    let blocks = parse_markdown_blocks(body, 0, &mut state);
    let raw_doc = json!({
        "type": "doc",
        "content": if blocks.is_empty() { vec![json!({ "type": "paragraph" })] } else { blocks }
    });
    let doc = sanitize_doc_internal(&raw_doc, true);

    MarkdownImportResult {
        doc,
        frontmatter,
        inferred_title: state.inferred_title,
        unresolved_links: state.unresolved_links,
    }
}

enum MdContainer {
    Paragraph {
        children: Vec<Value>,
    },
    Heading {
        level: u8,
        children: Vec<Value>,
    },
    BlockQuote {
        kind: Option<BlockQuoteKind>,
        pending_tone: Option<String>,
        pending_icon: Option<String>,
        children: Vec<Value>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<(Option<bool>, Vec<Value>)>,
    },
    ListItem {
        checked: Option<bool>,
        children: Vec<Value>,
        pending_inline: Vec<Value>,
    },
    CodeBlock {
        language: Option<String>,
        text: String,
    },
    Table {
        _alignments: Vec<Alignment>,
        rows: Vec<Value>,
    },
    TableHead {
        cells: Vec<Value>,
    },
    TableRow {
        cells: Vec<Value>,
    },
    TableCell {
        is_header: bool,
        children: Vec<Value>,
    },
    FootnoteDefinition {
        id: String,
        children: Vec<Value>,
    },
    Link {
        dest_url: String,
        title: String,
        children: Vec<Value>,
    },
    Image {
        dest_url: String,
        title: String,
        alt: String,
    },
}

fn extract_colon_container(lines: &[&str], start: usize) -> Option<(Vec<String>, usize)> {
    let mut body_lines = Vec::new();
    let mut depth = 1usize;
    let mut i = start + 1;
    let mut in_fence: Option<(char, usize)> = None;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if let Some((fc, fl)) = in_fence {
            body_lines.push(line.to_owned());
            if is_closing_fence(trimmed, fc, fl) {
                in_fence = None;
            }
            i += 1;
            continue;
        }
        if let Some((fc, fl)) = detect_opening_fence(trimmed) {
            in_fence = Some((fc, fl));
            body_lines.push(line.to_owned());
            i += 1;
            continue;
        }
        if trimmed.starts_with(":::") && trimmed.len() > 3 {
            depth += 1;
        } else if trimmed == ":::" {
            depth -= 1;
            if depth == 0 {
                return Some((body_lines, i + 1));
            }
        }
        body_lines.push(line.to_owned());
        i += 1;
    }
    None
}

fn extract_quoted_attr(header: &str, key: &str) -> Option<String> {
    let pattern = format!("{key}=\"");
    let pos = header.find(&pattern)?;
    let rest = &header[pos + pattern.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn extract_columns_block(lines: &[&str], start: usize) -> Option<(usize, Vec<String>, usize)> {
    let header = lines[start].trim();
    let count = if header.contains("count=3") { 3 } else { 2 };
    let (inner_lines, next_idx) = extract_colon_container(lines, start)?;
    let inner_refs: Vec<&str> = inner_lines.iter().map(String::as_str).collect();
    let mut columns = Vec::new();
    let mut j = 0usize;
    while j < inner_refs.len() {
        let t = inner_refs[j].trim();
        if t.starts_with(":::column") {
            if let Some((col_lines, after_col)) = extract_colon_container(&inner_refs, j) {
                columns.push(col_lines.join("\n"));
                j = after_col;
                continue;
            }
        }
        j += 1;
    }
    if columns.is_empty() {
        columns.push(inner_lines.join("\n"));
    }
    Some((count, columns, next_idx))
}

fn extract_tabs_block(lines: &[&str], start: usize) -> Option<(Vec<(String, Option<String>, String)>, usize)> {
    let (inner_lines, next_idx) = extract_colon_container(lines, start)?;
    let inner_refs: Vec<&str> = inner_lines.iter().map(String::as_str).collect();
    let mut panels = Vec::new();
    let mut j = 0usize;
    while j < inner_refs.len() {
        let t = inner_refs[j].trim();
        if t.starts_with(":::tab") {
            let title = extract_quoted_attr(t, "title")
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Tab".to_owned());
            let language = extract_quoted_attr(t, "language").and_then(|s| sanitize_code_language(&s));
            if let Some((tab_lines, after_tab)) = extract_colon_container(&inner_refs, j) {
                panels.push((title, language, tab_lines.join("\n")));
                j = after_tab;
                continue;
            }
        }
        j += 1;
    }
    (!panels.is_empty()).then_some((panels, next_idx))
}

fn extract_excerpt_block(lines: &[&str], start: usize) -> Option<(Option<String>, bool, String, usize)> {
    let header = lines[start].trim();
    let name = extract_quoted_attr(header, "name")
        .map(|s| truncate_chars(s.trim(), 80))
        .filter(|s| !s.is_empty());
    let hidden = header.contains("hidden=true");
    let (inner_lines, next_idx) = extract_colon_container(lines, start)?;
    Some((name, hidden, inner_lines.join("\n"), next_idx))
}

fn extract_uint_attr(header: &str, key: &str) -> Option<u64> {
    let pattern = format!("{key}=");
    let pos = header.find(&pattern)?;
    let rest = &header[pos + pattern.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok().filter(|v| *v > 0)
}

fn extract_database_block(lines: &[&str], start: usize) -> Option<(Option<u64>, Option<u64>, usize)> {
    let header = lines[start].trim();
    let database_id = extract_uint_attr(header, "id");
    let view_id = extract_uint_attr(header, "view");
    let (_inner, next_idx) = extract_colon_container(lines, start)?;
    Some((database_id, view_id, next_idx))
}

fn extract_synced_block(lines: &[&str], start: usize) -> Option<(String, String, usize)> {
    let header = lines[start].trim();
    let sync_group_id = extract_quoted_attr(header, "id")
        .map(|s| s.trim().to_owned())
        .filter(|id| is_safe_anchor_id(id))?;
    let (inner_lines, next_idx) = extract_colon_container(lines, start)?;
    Some((sync_group_id, inner_lines.join("\n"), next_idx))
}

fn parse_markdown_blocks(input: &str, depth: usize, state: &mut ParseState<'_>) -> Vec<Value> {
    if depth > MAX_HTML_DEPTH {
        return Vec::new();
    }

    let mut out = Vec::new();
    for segment in split_toggle_segments(input) {
        match segment {
            MarkdownSegment::Toggle { title, open, body } => {
                let inner_blocks = parse_markdown_blocks(&body, depth + 1, state);
                let content = ensure_block_content(inner_blocks);
                out.push(json!({
                    "type": "toggleBlock",
                    "attrs": { "title": title, "open": open },
                    "content": content,
                }));
            }
            MarkdownSegment::Columns { count, columns } => {
                let mut cols: Vec<Value> = columns
                    .into_iter()
                    .take(3)
                    .map(|col_body| {
                        let inner = ensure_block_content(parse_markdown_blocks(&col_body, depth + 1, state));
                        json!({ "type": "layoutColumn", "content": inner })
                    })
                    .collect();
                while cols.len() < count {
                    cols.push(json!({ "type": "layoutColumn", "content": [{ "type": "paragraph" }] }));
                }
                cols.truncate(count);
                out.push(json!({
                    "type": "layoutColumns",
                    "attrs": { "columns": count },
                    "content": cols,
                }));
            }
            MarkdownSegment::Tabs { panels } => {
                let tab_nodes: Vec<Value> = panels
                    .into_iter()
                    .take(12)
                    .map(|(title, language, body)| {
                        let inner = ensure_block_content(parse_markdown_blocks(&body, depth + 1, state));
                        let mut attrs = Map::new();
                        attrs.insert("title".to_owned(), Value::String(truncate_chars(&title, 80)));
                        if let Some(lang) = language {
                            attrs.insert("language".to_owned(), Value::String(lang));
                        }
                        json!({
                            "type": "tabPanel",
                            "attrs": attrs,
                            "content": inner,
                        })
                    })
                    .collect();
                if !tab_nodes.is_empty() {
                    out.push(json!({
                        "type": "tabsBlock",
                        "attrs": { "active_tab": 0 },
                        "content": tab_nodes,
                    }));
                }
            }
            MarkdownSegment::Excerpt { name, hidden, body } => {
                let inner = ensure_block_content(parse_markdown_blocks(&body, depth + 1, state));
                let mut attrs = Map::new();
                if let Some(n) = name {
                    attrs.insert("name".to_owned(), Value::String(n));
                }
                attrs.insert("hidden".to_owned(), Value::Bool(hidden));
                out.push(json!({
                    "type": "excerpt",
                    "attrs": attrs,
                    "content": inner,
                }));
            }
            MarkdownSegment::Database { database_id, view_id } => {
                let mut attrs = Map::new();
                if let Some(id) = database_id {
                    attrs.insert("database_id".to_owned(), json!(id));
                }
                if let Some(vid) = view_id {
                    attrs.insert("view_id".to_owned(), json!(vid));
                }
                out.push(json!({
                    "type": "inlineDatabase",
                    "attrs": attrs,
                }));
            }
            MarkdownSegment::Synced { sync_group_id, body } => {
                let inner = ensure_block_content(strip_nested_synced_blocks_value(&parse_markdown_blocks(
                    &body,
                    depth + 1,
                    state,
                )));
                out.push(json!({
                    "type": "syncedBlock",
                    "attrs": { "sync_group_id": sync_group_id },
                    "content": inner,
                }));
            }
            MarkdownSegment::Markdown(md) => {
                out.extend(parse_pulldown_markdown(&md, state));
            }
        }
    }
    out
}

fn parse_pulldown_markdown(md: &str, state: &mut ParseState<'_>) -> Vec<Value> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM;

    let parser = Parser::new_ext(md, options);
    let mut stack: Vec<MdContainer> = Vec::new();
    let mut top_blocks: Vec<Value> = Vec::new();
    let mut active_marks: Vec<Value> = Vec::new();
    let mut pending_callout_icon: Option<String> = None;
    let mut pending_callout_tone: Option<String> = None;
    let mut pending_code_meta: Option<Value> = None;
    let mut inline_html_mark_stack: Vec<&'static str> = Vec::new();

    // Coalesce consecutive Event::Text for accurate inline token scanning.
    let events: Vec<Event<'_>> = parser.collect();
    let mut idx = 0;

    while idx < events.len() {
        let event = &events[idx];
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => stack.push(MdContainer::Paragraph { children: Vec::new() }),
                Tag::Heading { level, .. } => {
                    let lvl = match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        HeadingLevel::H4 => 4,
                        HeadingLevel::H5 => 5,
                        HeadingLevel::H6 => 6,
                    };
                    stack.push(MdContainer::Heading {
                        level: lvl,
                        children: Vec::new(),
                    });
                }
                Tag::BlockQuote(kind) => {
                    stack.push(MdContainer::BlockQuote {
                        kind: *kind,
                        pending_tone: pending_callout_tone.take(),
                        pending_icon: pending_callout_icon.take(),
                        children: Vec::new(),
                    });
                }
                Tag::CodeBlock(kind) => {
                    let language = match kind {
                        CodeBlockKind::Fenced(info) => info.split_whitespace().next().and_then(sanitize_code_language),
                        CodeBlockKind::Indented => None,
                    };
                    stack.push(MdContainer::CodeBlock {
                        language,
                        text: String::new(),
                    });
                }
                Tag::List(start_num) => {
                    stack.push(MdContainer::List {
                        ordered: start_num.is_some(),
                        start: start_num.unwrap_or(1),
                        items: Vec::new(),
                    });
                }
                Tag::Item => {
                    stack.push(MdContainer::ListItem {
                        checked: None,
                        children: Vec::new(),
                        pending_inline: Vec::new(),
                    });
                }
                Tag::Table(alignments) => {
                    stack.push(MdContainer::Table {
                        _alignments: alignments.clone(),
                        rows: Vec::new(),
                    });
                }
                Tag::TableHead => stack.push(MdContainer::TableHead { cells: Vec::new() }),
                Tag::TableRow => stack.push(MdContainer::TableRow { cells: Vec::new() }),
                Tag::TableCell => {
                    let is_header = stack.iter().rev().any(|c| matches!(c, MdContainer::TableHead { .. }));
                    stack.push(MdContainer::TableCell {
                        is_header,
                        children: Vec::new(),
                    });
                }
                Tag::FootnoteDefinition(id) => {
                    stack.push(MdContainer::FootnoteDefinition {
                        id: id.to_string(),
                        children: Vec::new(),
                    });
                }
                Tag::Emphasis => active_marks.push(json!({ "type": "italic" })),
                Tag::Strong => active_marks.push(json!({ "type": "bold" })),
                Tag::Strikethrough => active_marks.push(json!({ "type": "strike" })),
                Tag::Subscript => active_marks.push(json!({ "type": "subscript" })),
                Tag::Superscript => active_marks.push(json!({ "type": "superscript" })),
                Tag::Link { dest_url, title, .. } => {
                    stack.push(MdContainer::Link {
                        dest_url: dest_url.to_string(),
                        title: title.to_string(),
                        children: Vec::new(),
                    });
                }
                Tag::Image { dest_url, title, .. } => {
                    stack.push(MdContainer::Image {
                        dest_url: dest_url.to_string(),
                        title: title.to_string(),
                        alt: String::new(),
                    });
                }
                _ => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Emphasis => pop_mark(&mut active_marks, "italic"),
                TagEnd::Strong => pop_mark(&mut active_marks, "bold"),
                TagEnd::Strikethrough => pop_mark(&mut active_marks, "strike"),
                TagEnd::Subscript => pop_mark(&mut active_marks, "subscript"),
                TagEnd::Superscript => pop_mark(&mut active_marks, "superscript"),
                TagEnd::Link => {
                    if let Some(MdContainer::Link {
                        dest_url,
                        title,
                        children,
                    }) = stack.pop()
                    {
                        let nodes = finalize_markdown_link(&dest_url, &title, children, &active_marks, state);
                        push_inline_many(&mut stack, nodes);
                    }
                }
                TagEnd::Image => {
                    if let Some(MdContainer::Image { dest_url, title, alt }) = stack.pop() {
                        if let Some(img) = finalize_markdown_image(&dest_url, &alt, &title, state) {
                            push_inline(&mut stack, img);
                        }
                    }
                }
                TagEnd::Paragraph => {
                    if let Some(MdContainer::Paragraph { children }) = stack.pop() {
                        pending_callout_icon = None;
                        pending_callout_tone = None;
                        pending_code_meta = None;
                        let blocks = finalize_paragraph_blocks(children);
                        for block in blocks {
                            push_block(&mut stack, &mut top_blocks, block);
                        }
                    }
                }
                TagEnd::Heading(_) => {
                    if let Some(MdContainer::Heading { level, children }) = stack.pop() {
                        pending_callout_icon = None;
                        pending_callout_tone = None;
                        pending_code_meta = None;
                        let mut heading = json!({
                            "type": "heading",
                            "attrs": { "level": level },
                        });
                        if !children.is_empty() {
                            heading["content"] = Value::Array(children);
                        }
                        if level == 1 && state.inferred_title.is_none() {
                            let plain = inline_plain(&heading);
                            if !plain.is_empty() {
                                state.inferred_title = Some(plain);
                            }
                        }
                        push_block(&mut stack, &mut top_blocks, heading);
                    }
                }
                TagEnd::CodeBlock => {
                    if let Some(MdContainer::CodeBlock { language, text }) = stack.pop() {
                        pending_callout_icon = None;
                        pending_callout_tone = None;
                        let code_meta = pending_code_meta.take();
                        let trimmed = text.strip_suffix('\n').unwrap_or(&text);
                        if language.as_deref().is_some_and(|l| l.eq_ignore_ascii_case("drawio"))
                            && let Some(xml) = drawio_fence_xml(trimmed)
                        {
                            let title = code_meta
                                .as_ref()
                                .and_then(|meta| meta.get("filename"))
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            push_block(&mut stack, &mut top_blocks, drawio::block(title, &xml));
                        } else if language.as_deref().is_some_and(|l| l.eq_ignore_ascii_case("mermaid")) {
                            push_block(
                                &mut stack,
                                &mut top_blocks,
                                json!({
                                    "type": "mermaidBlock",
                                    "attrs": {
                                        "code": truncate_chars(trimmed, MAX_MERMAID_CODE_LEN),
                                        "view_mode": "preview",
                                    }
                                }),
                            );
                        } else if language
                            .as_deref()
                            .is_some_and(|l| l.eq_ignore_ascii_case("compasify:jql"))
                            && let Ok(parsed_attrs) = serde_json::from_str::<Value>(trimmed)
                        {
                            push_block(
                                &mut stack,
                                &mut top_blocks,
                                json!({
                                    "type": "jqlIssuesBlock",
                                    "attrs": parsed_attrs,
                                }),
                            );
                        } else if language
                            .as_deref()
                            .is_some_and(|l| l.eq_ignore_ascii_case("compasify:openapi"))
                            && let Ok(parsed_attrs) = serde_json::from_str::<Value>(trimmed)
                        {
                            push_block(
                                &mut stack,
                                &mut top_blocks,
                                json!({
                                    "type": "openApiBlock",
                                    "attrs": parsed_attrs,
                                }),
                            );
                        } else {
                            let mut attrs = Map::new();
                            if let Some(lang) = language {
                                attrs.insert("language".to_owned(), Value::String(lang));
                            }
                            if let Some(meta_obj) = code_meta.and_then(|v| v.as_object().cloned()) {
                                if let Some(filename) = meta_obj
                                    .get("filename")
                                    .and_then(Value::as_str)
                                    .map(|s| truncate_chars(s.trim(), 160))
                                    .filter(|s| !s.is_empty())
                                {
                                    attrs.insert("filename".to_owned(), Value::String(filename));
                                }
                                if meta_obj.get("show_line_numbers").and_then(Value::as_bool) == Some(true) {
                                    attrs.insert("show_line_numbers".to_owned(), Value::Bool(true));
                                }
                                if meta_obj.get("word_wrap").and_then(Value::as_bool) == Some(true) {
                                    attrs.insert("word_wrap".to_owned(), Value::Bool(true));
                                }
                            }
                            let mut node = json!({ "type": "codeBlock" });
                            if !attrs.is_empty() {
                                node["attrs"] = Value::Object(attrs);
                            }
                            if !trimmed.is_empty() {
                                node["content"] = json!([{ "type": "text", "text": trimmed }]);
                            }
                            push_block(&mut stack, &mut top_blocks, node);
                        }
                    }
                }
                TagEnd::Item => {
                    if let Some(MdContainer::ListItem {
                        checked,
                        mut children,
                        pending_inline,
                    }) = stack.pop()
                    {
                        if !pending_inline.is_empty() {
                            children.push(json!({ "type": "paragraph", "content": pending_inline }));
                        }
                        if let Some(MdContainer::List { items, .. }) = stack.last_mut() {
                            items.push((checked, children));
                        }
                    }
                }
                TagEnd::List(_) => {
                    if let Some(MdContainer::List { ordered, start, items }) = stack.pop() {
                        pending_callout_icon = None;
                        pending_callout_tone = None;
                        let is_task_list = !ordered && items.iter().any(|(checked, _)| checked.is_some());
                        let list_node = if is_task_list {
                            let list_items: Vec<Value> = items
                                .into_iter()
                                .map(|(checked, content)| {
                                    json!({
                                        "type": "taskItem",
                                        "attrs": { "checked": checked.unwrap_or(false) },
                                        "content": ensure_block_content(content),
                                    })
                                })
                                .collect();
                            json!({ "type": "taskList", "content": list_items })
                        } else {
                            let list_items: Vec<Value> = items
                                .into_iter()
                                .map(|(_, content)| {
                                    json!({
                                        "type": "listItem",
                                        "content": ensure_block_content(content),
                                    })
                                })
                                .collect();
                            if ordered {
                                json!({
                                    "type": "orderedList",
                                    "attrs": { "start": start.max(1) },
                                    "content": list_items,
                                })
                            } else {
                                json!({ "type": "bulletList", "content": list_items })
                            }
                        };
                        push_block(&mut stack, &mut top_blocks, list_node);
                    }
                }
                TagEnd::BlockQuote(_) => {
                    if let Some(MdContainer::BlockQuote {
                        kind,
                        pending_tone,
                        pending_icon,
                        children,
                    }) = stack.pop()
                    {
                        let node = finalize_blockquote_or_callout(kind, pending_tone, pending_icon, children);
                        push_block(&mut stack, &mut top_blocks, node);
                    }
                }
                TagEnd::TableCell => {
                    if let Some(MdContainer::TableCell { is_header, children }) = stack.pop() {
                        let cell_type = if is_header { "tableHeader" } else { "tableCell" };
                        let content = if children.is_empty() {
                            vec![json!({ "type": "paragraph" })]
                        } else {
                            vec![json!({ "type": "paragraph", "content": children })]
                        };
                        let cell = json!({ "type": cell_type, "content": content });
                        match stack.last_mut() {
                            Some(MdContainer::TableHead { cells }) | Some(MdContainer::TableRow { cells }) => {
                                cells.push(cell);
                            }
                            _ => {}
                        }
                    }
                }
                TagEnd::TableHead => {
                    if let Some(MdContainer::TableHead { cells }) = stack.pop()
                        && let Some(MdContainer::Table { rows, .. }) = stack.last_mut()
                        && !cells.is_empty()
                    {
                        rows.push(json!({ "type": "tableRow", "content": cells }));
                    }
                }
                TagEnd::TableRow => {
                    if let Some(MdContainer::TableRow { cells }) = stack.pop()
                        && let Some(MdContainer::Table { rows, .. }) = stack.last_mut()
                        && !cells.is_empty()
                    {
                        rows.push(json!({ "type": "tableRow", "content": cells }));
                    }
                }
                TagEnd::Table => {
                    if let Some(MdContainer::Table { rows, .. }) = stack.pop()
                        && !rows.is_empty()
                    {
                        pending_callout_icon = None;
                        pending_callout_tone = None;
                        push_block(&mut stack, &mut top_blocks, json!({ "type": "table", "content": rows }));
                    }
                }
                TagEnd::FootnoteDefinition => {
                    if let Some(MdContainer::FootnoteDefinition { id, children }) = stack.pop() {
                        push_block(
                            &mut stack,
                            &mut top_blocks,
                            json!({
                                "type": "footnoteDefinition",
                                "attrs": { "id": id },
                                "content": ensure_block_content(children),
                            }),
                        );
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                // Coalesce consecutive Event::Text slices.
                let mut combined = text.to_string();
                while idx + 1 < events.len() {
                    if let Event::Text(next) = &events[idx + 1] {
                        combined.push_str(next);
                        idx += 1;
                    } else {
                        break;
                    }
                }
                if let Some(MdContainer::CodeBlock { text: code_buf, .. }) = stack.last_mut() {
                    code_buf.push_str(&combined);
                } else if let Some(MdContainer::Image { alt, .. }) = stack.last_mut() {
                    alt.push_str(&combined);
                } else if stack.iter().rev().any(|c| matches!(c, MdContainer::Link { .. })) {
                    push_inline(&mut stack, make_text_node(&combined, &active_marks));
                } else {
                    let inline_nodes = parse_inline_tokens(&combined, &active_marks, state);
                    push_inline_many(&mut stack, inline_nodes);
                }
            }
            Event::Code(code) => {
                if let Some(MdContainer::Image { alt, .. }) = stack.last_mut() {
                    alt.push_str(code);
                } else {
                    let mut marks = active_marks.clone();
                    marks.push(json!({ "type": "code" }));
                    push_inline(&mut stack, make_text_node(code, &marks));
                }
            }
            Event::InlineMath(latex) => {
                push_inline(
                    &mut stack,
                    json!({ "type": "mathInline", "attrs": { "latex": latex.to_string() } }),
                );
            }
            Event::DisplayMath(latex) => {
                push_inline(
                    &mut stack,
                    json!({ "type": "mathBlock", "attrs": { "latex": latex.to_string() } }),
                );
            }
            Event::FootnoteReference(id) => {
                push_inline(
                    &mut stack,
                    json!({ "type": "footnoteReference", "attrs": { "id": id.to_string() } }),
                );
            }
            Event::TaskListMarker(checked) => {
                for container in stack.iter_mut().rev() {
                    if let MdContainer::ListItem {
                        checked: item_checked, ..
                    } = container
                    {
                        *item_checked = Some(*checked);
                        break;
                    }
                }
            }
            Event::SoftBreak => {
                if let Some(MdContainer::CodeBlock { text: code_buf, .. }) = stack.last_mut() {
                    code_buf.push('\n');
                } else if let Some(MdContainer::Image { alt, .. }) = stack.last_mut() {
                    alt.push(' ');
                } else if state.hard_breaks {
                    push_inline(&mut stack, json!({ "type": "hardBreak" }));
                } else {
                    push_inline(&mut stack, make_text_node(" ", &active_marks));
                }
            }
            Event::HardBreak => {
                push_inline(&mut stack, json!({ "type": "hardBreak" }));
            }
            Event::Rule => {
                pending_callout_icon = None;
                pending_callout_tone = None;
                push_block(&mut stack, &mut top_blocks, json!({ "type": "horizontalRule" }));
            }
            Event::Html(raw) | Event::InlineHtml(raw) => {
                handle_markdown_html_event(
                    raw,
                    &mut stack,
                    &mut top_blocks,
                    &mut active_marks,
                    &mut inline_html_mark_stack,
                    &mut pending_callout_icon,
                    &mut pending_callout_tone,
                    &mut pending_code_meta,
                    state,
                );
            }
        }
        idx += 1;
    }

    top_blocks
}

fn pop_mark(marks: &mut Vec<Value>, mark_type: &str) {
    if let Some(pos) = marks
        .iter()
        .rposition(|m| m.get("type").and_then(Value::as_str) == Some(mark_type))
    {
        marks.remove(pos);
    }
}

fn make_text_node(text: &str, marks: &[Value]) -> Value {
    if marks.is_empty() {
        json!({ "type": "text", "text": text })
    } else {
        json!({ "type": "text", "text": text, "marks": marks })
    }
}

fn push_inline(stack: &mut [MdContainer], node: Value) {
    for container in stack.iter_mut().rev() {
        match container {
            MdContainer::Paragraph { children }
            | MdContainer::Heading { children, .. }
            | MdContainer::TableCell { children, .. }
            | MdContainer::Link { children, .. } => {
                children.push(node);
                return;
            }
            MdContainer::ListItem { pending_inline, .. } => {
                pending_inline.push(node);
                return;
            }
            _ => {}
        }
    }
}

fn push_inline_many(stack: &mut [MdContainer], nodes: Vec<Value>) {
    for node in nodes {
        push_inline(stack, node);
    }
}

fn push_block(stack: &mut [MdContainer], top_blocks: &mut Vec<Value>, node: Value) {
    for container in stack.iter_mut().rev() {
        match container {
            MdContainer::BlockQuote { children, .. } | MdContainer::FootnoteDefinition { children, .. } => {
                children.push(node);
                return;
            }
            MdContainer::ListItem {
                children,
                pending_inline,
                ..
            } => {
                if !pending_inline.is_empty() {
                    let inlines = std::mem::take(pending_inline);
                    children.push(json!({ "type": "paragraph", "content": inlines }));
                }
                children.push(node);
                return;
            }
            _ => {}
        }
    }
    top_blocks.push(node);
}

fn finalize_paragraph_blocks(children: Vec<Value>) -> Vec<Value> {
    if children.len() == 1
        && children[0].get("type").and_then(Value::as_str) == Some("text")
        && children[0]
            .get("text")
            .and_then(Value::as_str)
            .is_some_and(|t| t.trim().eq_ignore_ascii_case("[[toc]]"))
        && children[0].get("marks").is_none()
    {
        return vec![json!({ "type": "tocBlock" })];
    }

    if !children.iter().any(|c| {
        matches!(
            c.get("type").and_then(Value::as_str),
            Some("mathBlock" | "excerptInclude")
        )
    }) {
        return if children.is_empty() {
            Vec::new()
        } else {
            vec![json!({ "type": "paragraph", "content": children })]
        };
    }

    // Lift block macros (`mathBlock`, `excerptInclude`) out to block level while preserving surrounding inline paragraphs.
    let mut blocks = Vec::new();
    let mut current_inline = Vec::new();
    for child in children {
        if matches!(
            child.get("type").and_then(Value::as_str),
            Some("mathBlock" | "excerptInclude")
        ) {
            if !current_inline.is_empty() {
                blocks.push(json!({ "type": "paragraph", "content": std::mem::take(&mut current_inline) }));
            }
            blocks.push(child);
        } else {
            current_inline.push(child);
        }
    }
    if !current_inline.is_empty() {
        blocks.push(json!({ "type": "paragraph", "content": current_inline }));
    }
    blocks
}

fn finalize_blockquote_or_callout(
    kind: Option<BlockQuoteKind>,
    pending_tone: Option<String>,
    pending_icon: Option<String>,
    mut children: Vec<Value>,
) -> Value {
    let mut tone_from_kind = kind.map(|k| match k {
        BlockQuoteKind::Note | BlockQuoteKind::Important => "info".to_owned(),
        BlockQuoteKind::Tip => "success".to_owned(),
        BlockQuoteKind::Warning => "warning".to_owned(),
        BlockQuoteKind::Caution => "danger".to_owned(),
    });

    if tone_from_kind.is_none()
        && let Some((detected_tone, rest_children)) = extract_callout_marker_from_blocks(&children)
    {
        tone_from_kind = Some(detected_tone);
        children = rest_children;
    }

    if let Some(default_tone) = tone_from_kind {
        let tone = pending_tone.unwrap_or(default_tone);
        let icon = pending_icon.unwrap_or_default();
        return json!({
            "type": "callout",
            "attrs": { "tone": tone, "icon": icon },
            "content": ensure_block_content(children),
        });
    }

    json!({
        "type": "blockquote",
        "content": ensure_block_content(children),
    })
}

fn extract_callout_marker_from_blocks(blocks: &[Value]) -> Option<(String, Vec<Value>)> {
    let first = blocks.first()?;
    if first.get("type").and_then(Value::as_str) != Some("paragraph") {
        return None;
    }
    let inlines = first.get("content")?.as_array()?;
    let first_text = inlines.first()?.get("text")?.as_str()?;
    let trimmed = first_text.trim_start();
    if !trimmed.starts_with("[!") {
        return None;
    }
    let close = trimmed.find(']')?;
    let tag = trimmed[2..close].trim().to_ascii_uppercase();
    let tone = match tag.as_str() {
        "NOTE" | "INFO" => "info",
        "TIP" | "SUCCESS" => "success",
        "WARNING" => "warning",
        "CAUTION" | "DANGER" => "danger",
        _ => return None,
    };

    let after_marker = trimmed[close + 1..].trim_start_matches([' ', '\t']);
    let mut new_inlines = Vec::new();
    if !after_marker.is_empty() {
        let mut first_node = inlines[0].clone();
        first_node["text"] = Value::String(after_marker.to_owned());
        new_inlines.push(first_node);
    }
    let rest_start = if new_inlines.is_empty()
        && inlines.get(1).and_then(|n| n.get("type")).and_then(Value::as_str) == Some("hardBreak")
    {
        2
    } else {
        1
    };
    new_inlines.extend(inlines.iter().skip(rest_start).cloned());

    let mut out_blocks = Vec::new();
    if !new_inlines.is_empty() {
        out_blocks.push(json!({ "type": "paragraph", "content": new_inlines }));
    }
    out_blocks.extend(blocks.iter().skip(1).cloned());
    Some((tone.to_owned(), out_blocks))
}

fn finalize_markdown_link(
    dest_url: &str,
    title: &str,
    children: Vec<Value>,
    _active_marks: &[Value],
    state: &mut ParseState<'_>,
) -> Vec<Value> {
    let trimmed_url = dest_url.trim();

    // Direct page link `/docs/{id}` -> pageEmbed when plain text.
    if let Some(page_id) = exact_doc_page_id(trimmed_url)
        && children
            .iter()
            .all(|n| n.get("type").and_then(Value::as_str) == Some("text"))
    {
        let label: String = children
            .iter()
            .filter_map(|n| n.get("text").and_then(Value::as_str))
            .collect();
        let clean_label = if label.trim().is_empty() {
            "Untitled".to_owned()
        } else {
            label
        };
        return vec![json!({
            "type": "pageEmbed",
            "attrs": { "page_id": page_id, "title": clean_label }
        })];
    }

    let resolved_href = if is_safe_url(trimmed_url) {
        Some(trimmed_url.to_owned())
    } else if is_relative_doc_or_asset_ref(trimmed_url) {
        let label: String = children
            .iter()
            .filter_map(|n| n.get("text").and_then(Value::as_str))
            .collect();
        let opt_label = (!label.trim().is_empty()).then(|| label.trim().to_owned());
        if looks_like_relative_doc_path(trimmed_url) {
            Some(state.record_link(
                "doc",
                UnresolvedLinkKind::RelativeDoc {
                    path: trimmed_url.to_owned(),
                    label: opt_label,
                },
            ))
        } else {
            Some(state.record_link(
                "asset",
                UnresolvedLinkKind::RelativeAsset {
                    path: trimmed_url.to_owned(),
                    alt: opt_label,
                    is_image: false,
                },
            ))
        }
    } else {
        None
    };

    let Some(href) = resolved_href else {
        // Unsafe link: strip link mark, preserve inner text.
        return children;
    };

    let mut link_attrs = json!({ "href": href });
    if !title.trim().is_empty() {
        link_attrs["title"] = Value::String(title.trim().to_owned());
    }
    let link_mark = json!({ "type": "link", "attrs": link_attrs });

    children
        .into_iter()
        .map(|mut node| {
            if node.get("type").and_then(Value::as_str) == Some("text") {
                let mut marks = node.get("marks").and_then(Value::as_array).cloned().unwrap_or_default();
                marks.push(link_mark.clone());
                node["marks"] = Value::Array(marks);
            }
            node
        })
        .collect()
}

fn exact_doc_page_id(href: &str) -> Option<u64> {
    let trimmed = href.trim();
    if !trimmed.starts_with('/') || trimmed.starts_with("//") || trimmed.contains('?') || trimmed.contains('#') {
        return None;
    }
    let path = trimmed.trim_matches('/');
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["docs", id] => id.parse::<u64>().ok(),
        _ => None,
    }
}

fn finalize_markdown_image(dest_url: &str, alt: &str, title: &str, state: &mut ParseState<'_>) -> Option<Value> {
    let trimmed = dest_url.trim();
    let alt_opt = (!alt.trim().is_empty()).then(|| alt.trim().to_owned());
    let src = if is_safe_url(trimmed) {
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            state.record_remote_image(trimmed.to_owned(), alt_opt.clone());
        }
        trimmed.to_owned()
    } else if is_relative_doc_or_asset_ref(trimmed) {
        state.record_link(
            "asset",
            UnresolvedLinkKind::RelativeAsset {
                path: trimmed.to_owned(),
                alt: alt_opt.clone(),
                is_image: true,
            },
        )
    } else {
        return None;
    };

    let mut attrs = Map::new();
    attrs.insert("src".to_owned(), Value::String(src));
    if !alt.trim().is_empty() {
        attrs.insert("alt".to_owned(), Value::String(alt.trim().to_owned()));
    }
    if !title.trim().is_empty() {
        attrs.insert("title".to_owned(), Value::String(title.trim().to_owned()));
    }
    Some(json!({ "type": "image", "attrs": attrs }))
}

fn parse_inline_tokens(text: &str, marks: &[Value], state: &mut ParseState<'_>) -> Vec<Value> {
    let mut nodes = Vec::new();
    let mut pos = 0;

    while pos < text.len() {
        let rest = &text[pos..];

        // 1. Wiki / Page / Issue / TOC bracket tokens: [[...]]
        if rest.starts_with("[[")
            && let Some(close_rel) = rest[2..].find("]]")
        {
            let inner = &rest[2..2 + close_rel];
            if !inner.contains('\n') {
                if inner.trim().eq_ignore_ascii_case("toc") {
                    // Standalone [[toc]] handled at paragraph level; preserve here if inline.
                    nodes.push(make_text_node(&rest[..4 + close_rel], marks));
                    pos += 4 + close_rel;
                    continue;
                }
                if let Some(after_page) = inner.strip_prefix("page:")
                    && let Some(node) = parse_page_embed_token(after_page)
                {
                    nodes.push(node);
                    pos += 4 + close_rel;
                    continue;
                }
                if let Some(after_issue) = inner.strip_prefix("issue:")
                    && let Some(node) = parse_issue_embed_token(after_issue, state)
                {
                    nodes.push(node);
                    pos += 4 + close_rel;
                    continue;
                }
                if let Some(after_ex) = inner.strip_prefix("excerpt-include:")
                    && let Some(node) = parse_excerpt_include_token(after_ex)
                {
                    nodes.push(node);
                    pos += 4 + close_rel;
                    continue;
                }
                if !inner.trim().is_empty() {
                    let (target, label) = match inner.split_once('|') {
                        Some((t, l)) => (t.trim().to_owned(), (!l.trim().is_empty()).then(|| l.trim().to_owned())),
                        None => (inner.trim().to_owned(), None),
                    };
                    let display = label.clone().unwrap_or_else(|| target.clone());
                    let placeholder = state.record_link("wiki", UnresolvedLinkKind::WikiPage { target, label });
                    let mut link_marks = marks.to_vec();
                    link_marks.push(json!({ "type": "link", "attrs": { "href": placeholder } }));
                    nodes.push(make_text_node(&display, &link_marks));
                    pos += 4 + close_rel;
                    continue;
                }
            }
        }

        // 2. [status:color|Label]
        if rest.starts_with("[status:")
            && let Some(close_rel) = rest[8..].find(']')
        {
            let spec = &rest[8..8 + close_rel];
            if !spec.contains('\n')
                && let Some(badge) = parse_status_badge_spec(spec)
            {
                nodes.push(badge);
                pos += 9 + close_rel;
                continue;
            }
        }

        // 3. #KEY-12 issue references
        if rest.starts_with('#') {
            let prev_char = text[..pos].chars().next_back();
            let valid_before = prev_char.is_none_or(|c| !is_word_char(c) && c != '#');
            if valid_before && let Some((key, key_len)) = scan_leading_issue_key(&rest[1..]) {
                if let Some(&issue_id) = state.ctx.known_issue_keys.get(&key) {
                    nodes.push(json!({
                        "type": "issueEmbed",
                        "attrs": { "issue_id": issue_id, "issue_key": key }
                    }));
                    pos += 1 + key_len;
                    continue;
                } else {
                    state.record_issue_key(key.clone());
                    nodes.push(make_text_node(&rest[..1 + key_len], marks));
                    pos += 1 + key_len;
                    continue;
                }
            }
        }

        // 4. Standalone [KEY-12] when known in context
        if rest.starts_with('[')
            && let Some(close_rel) = rest[1..].find(']')
        {
            let candidate = &rest[1..1 + close_rel];
            let after = &rest[2 + close_rel..];
            if !after.starts_with(['(', '['])
                && is_issue_key(candidate)
                && let Some(&issue_id) = state.ctx.known_issue_keys.get(candidate)
            {
                nodes.push(json!({
                    "type": "issueEmbed",
                    "attrs": { "issue_id": issue_id, "issue_key": candidate }
                }));
                pos += 2 + close_rel;
                continue;
            }
        }

        // Advance to next potential special start (`[` or `#`) or end of text.
        let first_len = rest.chars().next().map_or(0, char::len_utf8);
        let next_special = rest[first_len..]
            .find(['[', '#'])
            .map(|offset| first_len + offset)
            .unwrap_or(rest.len());
        nodes.push(make_text_node(&rest[..next_special], marks));
        pos += next_special;
    }

    nodes
}

fn parse_page_embed_token(spec: &str) -> Option<Value> {
    let (id_part, title_part) = match spec.split_once('|') {
        Some((id, title)) => (id.trim(), title.trim()),
        None => (spec.trim(), "Untitled"),
    };
    let page_id = id_part.parse::<u64>().ok()?;
    let title = if title_part.is_empty() { "Untitled" } else { title_part };
    Some(json!({
        "type": "pageEmbed",
        "attrs": { "page_id": page_id, "title": title }
    }))
}

fn parse_issue_embed_token(spec: &str, state: &mut ParseState<'_>) -> Option<Value> {
    let key_part = spec.split('|').next().unwrap_or("").trim().to_uppercase();
    if !is_issue_key(&key_part) {
        return None;
    }
    let issue_id = state.ctx.known_issue_keys.get(&key_part).copied();
    if issue_id.is_none() {
        state.record_issue_key(key_part.clone());
    }
    Some(json!({
        "type": "issueEmbed",
        "attrs": { "issue_id": issue_id, "issue_key": key_part }
    }))
}

fn parse_excerpt_include_token(spec: &str) -> Option<Value> {
    let (id_part, name_part) = match spec.split_once('|') {
        Some((id, name)) => (id.trim(), Some(name.trim())),
        None => (spec.trim(), None),
    };
    let page_id = id_part.parse::<u64>().ok().filter(|&id| id > 0)?;
    let mut attrs = Map::new();
    attrs.insert("page_id".to_owned(), json!(page_id));
    if let Some(name) = name_part.map(|s| truncate_chars(s, 80)).filter(|s| !s.is_empty()) {
        attrs.insert("excerpt_name".to_owned(), Value::String(name));
    }
    attrs.insert("show_panel".to_owned(), Value::Bool(true));
    Some(json!({
        "type": "excerptInclude",
        "attrs": attrs,
    }))
}

fn parse_status_badge_spec(spec: &str) -> Option<Value> {
    let (color_raw, label_raw) = match spec.split_once('|') {
        Some((c, l)) => (c.trim().to_ascii_lowercase(), l.trim()),
        None => ("neutral".to_owned(), spec.trim()),
    };
    if label_raw.is_empty() {
        return None;
    }
    let color = match color_raw.as_str() {
        "neutral" | "blue" | "green" | "yellow" | "red" | "purple" => color_raw,
        _ => "neutral".to_owned(),
    };
    Some(json!({
        "type": "statusBadge",
        "attrs": { "label": truncate_chars(label_raw, 64), "color": color }
    }))
}

fn scan_leading_issue_key(text: &str) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    if i >= bytes.len() || !bytes[i].is_ascii_uppercase() {
        return None;
    }
    while i < bytes.len() && (bytes[i].is_ascii_uppercase() || bytes[i].is_ascii_digit()) {
        i += 1;
    }
    if !(2..=10).contains(&i) || i >= bytes.len() || bytes[i] != b'-' {
        return None;
    }
    let digits_start = i + 1;
    let mut j = digits_start;
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    if j == digits_start {
        return None;
    }
    if j < bytes.len() {
        let next_char = text[j..].chars().next()?;
        if is_word_char(next_char) {
            return None;
        }
    }
    Some((text[..j].to_owned(), j))
}

#[allow(clippy::too_many_arguments)]
fn handle_markdown_html_event(
    raw: &str,
    stack: &mut Vec<MdContainer>,
    top_blocks: &mut Vec<Value>,
    active_marks: &mut Vec<Value>,
    inline_mark_stack: &mut Vec<&'static str>,
    pending_callout_icon: &mut Option<String>,
    pending_callout_tone: &mut Option<String>,
    pending_code_meta: &mut Option<Value>,
    state: &mut ParseState<'_>,
) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }

    let in_inline_container = stack.iter().rev().any(|c| {
        matches!(
            c,
            MdContainer::Paragraph { .. }
                | MdContainer::Heading { .. }
                | MdContainer::TableCell { .. }
                | MdContainer::Link { .. }
                | MdContainer::ListItem { .. }
        )
    });

    // Directives in HTML comments
    if let Some(comment) = trimmed.strip_prefix("<!--").and_then(|s| s.strip_suffix("-->")) {
        let c = comment.trim();
        if c.eq_ignore_ascii_case("compasify:toc") {
            push_block(stack, top_blocks, json!({ "type": "tocBlock" }));
        } else if let Some(icon) = c.strip_prefix("callout:icon=") {
            *pending_callout_icon = Some(truncate_chars(icon.trim(), 16));
        } else if let Some(tone) = c.strip_prefix("callout:tone=") {
            let t = tone.trim().to_ascii_lowercase();
            if matches!(t.as_str(), "info" | "warning" | "success" | "danger" | "neutral") {
                *pending_callout_tone = Some(t);
            }
        } else if let Some(code_json) = c.strip_prefix("code:") {
            if let Ok(parsed) = serde_json::from_str::<Value>(code_json.trim()) {
                *pending_code_meta = Some(parsed);
            }
        } else if let Some(spec) = c.strip_prefix("status:")
            && let Some(badge) = parse_status_badge_spec(spec)
        {
            push_inline(stack, badge);
        } else if let Some(date_raw) = c.strip_prefix("date:") {
            let date = date_raw.trim();
            if is_valid_iso_date(date) {
                let node = json!({ "type": "dateInline", "attrs": { "date": date } });
                if in_inline_container {
                    push_inline(stack, node);
                } else {
                    push_block(stack, top_blocks, json!({ "type": "paragraph", "content": [node] }));
                }
            }
        } else if let Some(anchor_raw) = c.strip_prefix("anchor:") {
            let id = anchor_raw.trim();
            if is_safe_anchor_id(id) {
                let node = json!({ "type": "anchor", "attrs": { "id": id } });
                if in_inline_container {
                    push_inline(stack, node);
                } else {
                    push_block(stack, top_blocks, json!({ "type": "paragraph", "content": [node] }));
                }
            }
        } else if let Some(rest) = c.strip_prefix("macro:") {
            if let Some(json_str) = rest.strip_prefix("content-by-label") {
                if let Ok(attrs) = serde_json::from_str::<Value>(json_str.trim()) {
                    push_block(stack, top_blocks, json!({ "type": "contentByLabel", "attrs": attrs }));
                }
            } else if let Some(json_str) = rest.strip_prefix("page-properties-report") {
                if let Ok(attrs) = serde_json::from_str::<Value>(json_str.trim()) {
                    push_block(
                        stack,
                        top_blocks,
                        json!({ "type": "pagePropertiesReport", "attrs": attrs }),
                    );
                }
            } else if let Some(json_str) = rest.strip_prefix("inline-tasks-report")
                && let Ok(attrs) = serde_json::from_str::<Value>(json_str.trim())
            {
                push_block(
                    stack,
                    top_blocks,
                    json!({ "type": "inlineTasksReport", "attrs": attrs }),
                );
            }
        }
        return;
    }

    let lower = trimmed.to_ascii_lowercase();

    // Safe inline HTML tags inside Markdown
    if matches!(lower.as_str(), "<br>" | "<br/>" | "<br />") {
        push_inline(stack, json!({ "type": "hardBreak" }));
        return;
    }
    if matches!(lower.as_str(), "<hr>" | "<hr/>" | "<hr />") {
        push_block(stack, top_blocks, json!({ "type": "horizontalRule" }));
        return;
    }

    if lower.starts_with("<mark ") && lower.ends_with('>') {
        let color = extract_quoted_attr(trimmed, "data-color").filter(|c| is_safe_css_color(c));
        let mark = match color {
            Some(c) => json!({ "type": "highlight", "attrs": { "color": c } }),
            None => json!({ "type": "highlight" }),
        };
        active_marks.push(mark);
        inline_mark_stack.push("highlight");
        return;
    }
    if lower.starts_with("<span ") && lower.ends_with('>') {
        let color = extract_style_color(trimmed).filter(|c| is_safe_css_color(c));
        if let Some(c) = color {
            active_marks.push(json!({ "type": "textStyle", "attrs": { "color": c } }));
            inline_mark_stack.push("textStyle");
            return;
        }
    }
    if lower == "</span>" {
        pop_mark(active_marks, "textStyle");
        if let Some(pos) = inline_mark_stack.iter().rposition(|&m| m == "textStyle") {
            inline_mark_stack.remove(pos);
        }
        return;
    }

    for (open_tag, close_tag, mark_name) in [
        ("<u>", "</u>", "underline"),
        ("<sub>", "</sub>", "subscript"),
        ("<sup>", "</sup>", "superscript"),
        ("<mark>", "</mark>", "highlight"),
        ("<s>", "</s>", "strike"),
        ("<del>", "</del>", "strike"),
        ("<b>", "</b>", "bold"),
        ("<strong>", "</strong>", "bold"),
        ("<i>", "</i>", "italic"),
        ("<em>", "</em>", "italic"),
        ("<code>", "</code>", "code"),
    ] {
        if lower == open_tag {
            active_marks.push(json!({ "type": mark_name }));
            inline_mark_stack.push(mark_name);
            return;
        }
        if lower == close_tag {
            pop_mark(active_marks, mark_name);
            if let Some(pos) = inline_mark_stack.iter().rposition(|&m| m == mark_name) {
                inline_mark_stack.remove(pos);
            }
            return;
        }
    }

    // Inline or block HTML fragment (e.g. <img>, <table>, <p>, etc.) — walk safely via html_to_doc!
    // Discard any dangerous tags immediately.
    if starts_with_dangerous_html_tag(&lower) {
        return;
    }

    if in_inline_container {
        let parsed = parse_html_fragment_inline(trimmed, state);
        push_inline_many(stack, parsed);
    } else {
        let parsed = parse_html_fragment_blocks(trimmed, state);
        for block in parsed {
            push_block(stack, top_blocks, block);
        }
    }
}

fn extract_style_color(tag: &str) -> Option<String> {
    let style = extract_quoted_attr(tag, "style")?;
    for decl in style.split(';') {
        let mut parts = decl.splitn(2, ':');
        let prop = parts.next()?.trim();
        let val = parts.next()?.trim();
        if prop.eq_ignore_ascii_case("color") && !val.is_empty() {
            return Some(val.to_owned());
        }
    }
    None
}

fn starts_with_dangerous_html_tag(lower: &str) -> bool {
    [
        "<script",
        "<style",
        "<iframe",
        "<object",
        "<embed",
        "<form",
        "<svg",
        "<noscript",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

// ============================================================================
// HTML -> TipTap AST Safe DOM Walker
// ============================================================================

pub fn html_to_doc(html: &str, ctx: &ImportLinkContext) -> MarkdownImportResult {
    let mut state = ParseState::new(ctx);
    let document = Html::parse_document(html);
    let mut head_title: Option<String> = None;
    let mut blocks = Vec::new();
    let mut inline_buf = Vec::new();

    if let Some(body) = find_first_element(document.tree.root(), "body", 0) {
        if let Some(head) = find_first_element(document.tree.root(), "head", 0)
            && let Some(title_el) = find_first_element(head, "title", 1)
        {
            let text = collect_element_text(title_el, 2).trim().to_owned();
            if !text.is_empty() {
                head_title = Some(text);
            }
        }
        for child in body.children() {
            walk_html_block_node(child, 0, &mut blocks, &mut inline_buf, &mut state);
        }
    } else {
        for child in document.tree.root().children() {
            walk_html_block_node(child, 0, &mut blocks, &mut inline_buf, &mut state);
        }
    }
    flush_inline_buf(&mut inline_buf, &mut blocks);

    if state.inferred_title.is_none() {
        state.inferred_title = head_title;
    }

    let raw_doc = json!({
        "type": "doc",
        "content": if blocks.is_empty() { vec![json!({ "type": "paragraph" })] } else { blocks }
    });
    let doc = sanitize_doc_internal(&raw_doc, true);

    MarkdownImportResult {
        doc,
        frontmatter: PageFrontmatter::default(),
        inferred_title: state.inferred_title,
        unresolved_links: state.unresolved_links,
    }
}

fn parse_html_fragment_blocks(fragment_html: &str, state: &mut ParseState<'_>) -> Vec<Value> {
    let fragment = Html::parse_fragment(fragment_html);
    let mut blocks = Vec::new();
    let mut inline_buf = Vec::new();
    for child in fragment.tree.root().children() {
        walk_html_block_node(child, 0, &mut blocks, &mut inline_buf, state);
    }
    flush_inline_buf(&mut inline_buf, &mut blocks);
    blocks
}

fn parse_html_fragment_inline(fragment_html: &str, state: &mut ParseState<'_>) -> Vec<Value> {
    let fragment = Html::parse_fragment(fragment_html);
    let mut inlines = Vec::new();
    for child in fragment.tree.root().children() {
        walk_html_inline_node(child, 0, &[], &mut inlines, state);
    }
    inlines
}

fn find_first_element<'a>(root: NodeRef<'a, Node>, target: &str, base_depth: usize) -> Option<NodeRef<'a, Node>> {
    if base_depth >= MAX_HTML_DEPTH {
        return None;
    }
    let mut stack: Vec<(NodeRef<'a, Node>, usize)> = root.children().rev().map(|c| (c, base_depth + 1)).collect();
    while let Some((node, d)) = stack.pop() {
        if d > MAX_HTML_DEPTH {
            continue;
        }
        if let Some(el) = node.value().as_element()
            && el.name().eq_ignore_ascii_case(target)
        {
            return Some(node);
        }
        if d < MAX_HTML_DEPTH {
            for child in node.children().rev() {
                stack.push((child, d + 1));
            }
        }
    }
    None
}

fn collect_element_text(node: NodeRef<'_, Node>, base_depth: usize) -> String {
    if base_depth > MAX_HTML_DEPTH {
        return String::new();
    }
    let mut out = String::new();
    let mut stack: Vec<(NodeRef<'_, Node>, usize)> = node.children().rev().map(|c| (c, base_depth + 1)).collect();
    while let Some((cur, d)) = stack.pop() {
        if d > MAX_HTML_DEPTH {
            continue;
        }
        match cur.value() {
            Node::Text(t) => out.push_str(&t),
            Node::Element(el) => {
                if is_dangerous_html_tag(el.name()) {
                    continue;
                }
                if d < MAX_HTML_DEPTH {
                    for child in cur.children().rev() {
                        stack.push((child, d + 1));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn is_dangerous_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "script"
            | "style"
            | "iframe"
            | "object"
            | "embed"
            | "form"
            | "svg"
            | "noscript"
            | "head"
            | "template"
            | "meta"
            | "link"
            | "base"
            | "title"
    )
}

fn flush_inline_buf(inline_buf: &mut Vec<Value>, blocks: &mut Vec<Value>) {
    if inline_buf.is_empty() {
        return;
    }
    let has_meaningful = inline_buf.iter().any(|n| {
        if n.get("type").and_then(Value::as_str) == Some("text") {
            n.get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| !t.trim().is_empty())
        } else {
            true
        }
    });
    let drained = std::mem::take(inline_buf);
    if has_meaningful {
        blocks.push(json!({ "type": "paragraph", "content": drained }));
    }
}

fn walk_html_block_node(
    node: NodeRef<'_, Node>,
    depth: usize,
    blocks: &mut Vec<Value>,
    inline_buf: &mut Vec<Value>,
    state: &mut ParseState<'_>,
) {
    if depth > MAX_HTML_DEPTH {
        return;
    }

    match node.value() {
        Node::Comment(comment) => {
            let c = comment.trim();
            if c.eq_ignore_ascii_case("compasify:toc") {
                flush_inline_buf(inline_buf, blocks);
                blocks.push(json!({ "type": "tocBlock" }));
            } else if let Some(spec) = c.strip_prefix("status:")
                && let Some(badge) = parse_status_badge_spec(spec)
            {
                inline_buf.push(badge);
            }
        }
        Node::Text(text) => {
            let s: &str = text;
            if !s.is_empty() {
                inline_buf.push(json!({ "type": "text", "text": s }));
            }
        }
        Node::Element(el) => {
            let tag = el.name();
            if is_dangerous_html_tag(tag) {
                return;
            }

            if tag == "br" {
                inline_buf.push(json!({ "type": "hardBreak" }));
                return;
            }

            if tag == "hr" {
                flush_inline_buf(inline_buf, blocks);
                blocks.push(json!({ "type": "horizontalRule" }));
                return;
            }

            if let Some(level) = match tag {
                "h1" => Some(1u8),
                "h2" => Some(2),
                "h3" => Some(3),
                "h4" => Some(4),
                "h5" => Some(5),
                "h6" => Some(6),
                _ => None,
            } {
                flush_inline_buf(inline_buf, blocks);
                let mut content = Vec::new();
                for child in node.children() {
                    walk_html_inline_node(child, depth + 1, &[], &mut content, state);
                }
                let mut heading = json!({
                    "type": "heading",
                    "attrs": { "level": level },
                });
                if !content.is_empty() {
                    heading["content"] = Value::Array(content);
                }
                if level == 1 && state.inferred_title.is_none() {
                    let plain = inline_plain(&heading);
                    if !plain.is_empty() {
                        state.inferred_title = Some(plain);
                    }
                }
                blocks.push(heading);
                return;
            }

            if tag == "p" {
                flush_inline_buf(inline_buf, blocks);
                let mut content = Vec::new();
                for child in node.children() {
                    walk_html_inline_node(child, depth + 1, &[], &mut content, state);
                }
                if content.is_empty() {
                    blocks.push(json!({ "type": "paragraph" }));
                } else {
                    blocks.push(json!({ "type": "paragraph", "content": content }));
                }
                return;
            }

            if tag == "pre" {
                flush_inline_buf(inline_buf, blocks);
                let is_math_block = el.attr("data-math-block").is_some()
                    || el
                        .attr("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == "math-block"));
                let is_mermaid_block = el.attr("data-mermaid").is_some()
                    || el
                        .attr("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == "mermaid-block"));
                let raw = collect_element_text(node, depth);
                if is_math_block {
                    let trimmed = raw.trim();
                    if !trimmed.is_empty() {
                        blocks.push(json!({ "type": "mathBlock", "attrs": { "latex": trimmed } }));
                    }
                    return;
                }
                if el.attr("data-drawio").is_some()
                    && let Some(xml) = drawio_fence_xml(&raw)
                {
                    blocks.push(drawio::block(el.attr("data-title").unwrap_or_default(), &xml));
                    return;
                }
                if is_mermaid_block {
                    let trimmed = raw.strip_suffix('\n').unwrap_or(&raw);
                    blocks.push(json!({
                        "type": "mermaidBlock",
                        "attrs": { "code": truncate_chars(trimmed, MAX_MERMAID_CODE_LEN), "view_mode": "preview" }
                    }));
                    return;
                }
                let lang = find_first_element(node, "code", depth)
                    .and_then(|c| c.value().as_element())
                    .and_then(|c_el| c_el.attr("class"))
                    .and_then(|cls| {
                        cls.split_whitespace()
                            .find_map(|tok| tok.strip_prefix("language-"))
                            .and_then(sanitize_code_language)
                    });
                if lang.as_deref().is_some_and(|l| l.eq_ignore_ascii_case("mermaid")) {
                    let trimmed = raw.strip_suffix('\n').unwrap_or(&raw);
                    blocks.push(json!({
                        "type": "mermaidBlock",
                        "attrs": { "code": truncate_chars(trimmed, MAX_MERMAID_CODE_LEN), "view_mode": "preview" }
                    }));
                    return;
                }
                let mut code_attrs = Map::new();
                if let Some(l) = lang {
                    code_attrs.insert("language".to_owned(), Value::String(l));
                }
                if let Some(filename) = el.attr("data-filename").map(str::trim).filter(|s| !s.is_empty()) {
                    code_attrs.insert("filename".to_owned(), Value::String(truncate_chars(filename, 160)));
                }
                if el.attr("data-line-numbers") == Some("true") {
                    code_attrs.insert("show_line_numbers".to_owned(), Value::Bool(true));
                }
                if el.attr("data-word-wrap") == Some("true") {
                    code_attrs.insert("word_wrap".to_owned(), Value::Bool(true));
                }
                let mut code_node = json!({ "type": "codeBlock" });
                if !code_attrs.is_empty() {
                    code_node["attrs"] = Value::Object(code_attrs);
                }
                let code_text = raw.strip_suffix('\n').unwrap_or(&raw);
                if !code_text.is_empty() {
                    code_node["content"] = json!([{ "type": "text", "text": code_text }]);
                }
                blocks.push(code_node);
                return;
            }

            if tag == "blockquote" {
                flush_inline_buf(inline_buf, blocks);
                let mut child_blocks = Vec::new();
                let mut child_inline = Vec::new();
                for child in node.children() {
                    walk_html_block_node(child, depth + 1, &mut child_blocks, &mut child_inline, state);
                }
                flush_inline_buf(&mut child_inline, &mut child_blocks);
                blocks.push(finalize_blockquote_or_callout(None, None, None, child_blocks));
                return;
            }

            if tag == "ul" || tag == "ol" {
                flush_inline_buf(inline_buf, blocks);
                let ordered = tag == "ol";
                let is_task_list = !ordered
                    && (el.attr("data-type") == Some("taskList")
                        || el
                            .attr("class")
                            .is_some_and(|c| c.split_whitespace().any(|w| w == "task-list"))
                        || html_list_has_checkbox_items(node));
                let mut items = Vec::new();
                for child in node.children() {
                    if let Some(li_el) = child.value().as_element()
                        && li_el.name() == "li"
                    {
                        let (checked, item_blocks) = walk_html_list_item(child, depth + 1, is_task_list, state);
                        if is_task_list {
                            items.push(json!({
                                "type": "taskItem",
                                "attrs": { "checked": checked.unwrap_or(false) },
                                "content": ensure_block_content(item_blocks),
                            }));
                        } else {
                            items.push(json!({
                                "type": "listItem",
                                "content": ensure_block_content(item_blocks),
                            }));
                        }
                    }
                }
                if !items.is_empty() {
                    if is_task_list {
                        blocks.push(json!({ "type": "taskList", "content": items }));
                    } else if ordered {
                        let start = el
                            .attr("start")
                            .and_then(|s| s.trim().parse::<u64>().ok())
                            .filter(|&n| n >= 1)
                            .unwrap_or(1);
                        blocks.push(json!({
                            "type": "orderedList",
                            "attrs": { "start": start },
                            "content": items,
                        }));
                    } else {
                        blocks.push(json!({ "type": "bulletList", "content": items }));
                    }
                }
                return;
            }

            if tag == "table" {
                flush_inline_buf(inline_buf, blocks);
                let mut rows = Vec::new();
                collect_html_table_rows(node, depth + 1, &mut rows, state);
                if !rows.is_empty() {
                    blocks.push(json!({ "type": "table", "content": rows }));
                }
                return;
            }

            if tag == "details" {
                flush_inline_buf(inline_buf, blocks);
                let open = el.attr("open").is_some();
                let mut title = String::new();
                let mut body_blocks = Vec::new();
                let mut body_inline = Vec::new();
                let mut took_summary = false;

                for child in node.children() {
                    if !took_summary
                        && let Some(c_el) = child.value().as_element()
                        && c_el.name() == "summary"
                    {
                        title = collect_element_text(child, depth + 1).trim().to_owned();
                        took_summary = true;
                        continue;
                    }
                    walk_html_block_node(child, depth + 1, &mut body_blocks, &mut body_inline, state);
                }
                flush_inline_buf(&mut body_inline, &mut body_blocks);
                blocks.push(json!({
                    "type": "toggleBlock",
                    "attrs": { "title": title, "open": open },
                    "content": ensure_block_content(body_blocks),
                }));
                return;
            }

            if is_html_toc_element(el) {
                flush_inline_buf(inline_buf, blocks);
                blocks.push(json!({ "type": "tocBlock" }));
                return;
            }

            if is_html_callout_element(el) {
                flush_inline_buf(inline_buf, blocks);
                let tone = html_callout_tone(el);
                let mut icon = el.attr("data-icon").map(|s| s.trim().to_owned()).unwrap_or_default();
                let mut body_blocks = Vec::new();
                let mut body_inline = Vec::new();
                for child in node.children() {
                    if let Some(c_el) = child.value().as_element()
                        && c_el
                            .attr("class")
                            .is_some_and(|c| c.split_whitespace().any(|w| w == "callout-icon"))
                    {
                        if icon.is_empty() {
                            icon = collect_element_text(child, depth + 1).trim().to_owned();
                        }
                        continue;
                    }
                    walk_html_block_node(child, depth + 1, &mut body_blocks, &mut body_inline, state);
                }
                flush_inline_buf(&mut body_inline, &mut body_blocks);
                blocks.push(json!({
                    "type": "callout",
                    "attrs": { "tone": tone, "icon": truncate_chars(&icon, 16) },
                    "content": ensure_block_content(body_blocks),
                }));
                return;
            }

            if tag == "div"
                && (el.attr("data-footnote-def").is_some()
                    || el
                        .attr("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == "footnote-def")))
            {
                flush_inline_buf(inline_buf, blocks);
                let id = el
                    .attr("data-footnote-id")
                    .or_else(|| el.attr("id").and_then(|s| s.strip_prefix("fn-")))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("1");
                let mut body_blocks = Vec::new();
                let mut body_inline = Vec::new();
                for child in node.children() {
                    walk_html_block_node(child, depth + 1, &mut body_blocks, &mut body_inline, state);
                }
                flush_inline_buf(&mut body_inline, &mut body_blocks);
                blocks.push(json!({
                    "type": "footnoteDefinition",
                    "attrs": { "id": truncate_chars(id, 64) },
                    "content": ensure_block_content(body_blocks),
                }));
                return;
            }

            if tag == "div"
                && el
                    .attr("class")
                    .is_some_and(|c| c.split_whitespace().any(|w| w == "layout-columns"))
            {
                flush_inline_buf(inline_buf, blocks);
                let cols_attr = el
                    .attr("data-columns")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(2);
                let count = if cols_attr == 3 { 3 } else { 2 };
                let mut cols = Vec::new();
                for child in node.children() {
                    if let Some(c_el) = child.value().as_element()
                        && c_el.name() == "div"
                        && c_el
                            .attr("class")
                            .is_some_and(|c| c.split_whitespace().any(|w| w == "layout-column"))
                    {
                        let mut col_blocks = Vec::new();
                        let mut col_inline = Vec::new();
                        for inner in child.children() {
                            walk_html_block_node(inner, depth + 1, &mut col_blocks, &mut col_inline, state);
                        }
                        flush_inline_buf(&mut col_inline, &mut col_blocks);
                        cols.push(json!({
                            "type": "layoutColumn",
                            "content": ensure_block_content(col_blocks),
                        }));
                    }
                }
                while cols.len() < count {
                    cols.push(json!({ "type": "layoutColumn", "content": [{ "type": "paragraph" }] }));
                }
                cols.truncate(count);
                blocks.push(json!({
                    "type": "layoutColumns",
                    "attrs": { "columns": count },
                    "content": cols,
                }));
                return;
            }

            if tag == "div"
                && el
                    .attr("class")
                    .is_some_and(|c| c.split_whitespace().any(|w| w == "tabs-block"))
            {
                flush_inline_buf(inline_buf, blocks);
                let active_tab = el
                    .attr("data-active-tab")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let mut panels = Vec::new();
                for child in node.children() {
                    if let Some(c_el) = child.value().as_element()
                        && c_el.name() == "div"
                        && c_el
                            .attr("class")
                            .is_some_and(|c| c.split_whitespace().any(|w| w == "tab-panel"))
                    {
                        let title = c_el
                            .attr("data-title")
                            .map(|s| truncate_chars(s.trim(), 80))
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "Tab".to_owned());
                        let mut p_attrs = Map::new();
                        p_attrs.insert("title".to_owned(), Value::String(title));
                        if let Some(lang) = c_el.attr("data-language").and_then(sanitize_code_language) {
                            p_attrs.insert("language".to_owned(), Value::String(lang));
                        }
                        let mut p_blocks = Vec::new();
                        let mut p_inline = Vec::new();
                        for inner in child.children() {
                            if let Some(t_el) = inner.value().as_element()
                                && t_el
                                    .attr("class")
                                    .is_some_and(|c| c.split_whitespace().any(|w| w == "tab-panel-title"))
                            {
                                continue;
                            }
                            walk_html_block_node(inner, depth + 1, &mut p_blocks, &mut p_inline, state);
                        }
                        flush_inline_buf(&mut p_inline, &mut p_blocks);
                        panels.push(json!({
                            "type": "tabPanel",
                            "attrs": p_attrs,
                            "content": ensure_block_content(p_blocks),
                        }));
                    }
                }
                if !panels.is_empty() {
                    blocks.push(json!({
                        "type": "tabsBlock",
                        "attrs": { "active_tab": active_tab.min((panels.len() - 1) as u64) },
                        "content": panels,
                    }));
                }
                return;
            }

            if tag == "div"
                && (el.attr("data-excerpt").is_some()
                    || el
                        .attr("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == "doc-excerpt")))
            {
                flush_inline_buf(inline_buf, blocks);
                let mut ex_attrs = Map::new();
                if let Some(name) = el
                    .attr("data-name")
                    .map(|s| truncate_chars(s.trim(), 80))
                    .filter(|s| !s.is_empty())
                {
                    ex_attrs.insert("name".to_owned(), Value::String(name));
                }
                let hidden = el.attr("data-hidden") == Some("true");
                ex_attrs.insert("hidden".to_owned(), Value::Bool(hidden));
                let mut body_blocks = Vec::new();
                let mut body_inline = Vec::new();
                for child in node.children() {
                    walk_html_block_node(child, depth + 1, &mut body_blocks, &mut body_inline, state);
                }
                flush_inline_buf(&mut body_inline, &mut body_blocks);
                blocks.push(json!({
                    "type": "excerpt",
                    "attrs": ex_attrs,
                    "content": ensure_block_content(body_blocks),
                }));
                return;
            }

            if is_inline_html_tag(tag) {
                walk_html_inline_node(node, depth, &[], inline_buf, state);
                return;
            }

            // Benign layout wrappers (<div>, <section>, <article>, <main>, <header>, <footer>, <html>, <body>, etc.)
            if is_block_container_wrapper(tag) {
                let had_inline_before = !inline_buf.is_empty();
                if had_inline_before && matches!(tag, "div" | "section" | "article" | "main" | "header" | "footer") {
                    flush_inline_buf(inline_buf, blocks);
                }
                for child in node.children() {
                    walk_html_block_node(child, depth + 1, blocks, inline_buf, state);
                }
                if matches!(tag, "div" | "section" | "article" | "main" | "header" | "footer") {
                    flush_inline_buf(inline_buf, blocks);
                }
                return;
            }

            // Fallback for unknown HTML tags: unwrap children safely as layout wrapper.
            for child in node.children() {
                walk_html_block_node(child, depth + 1, blocks, inline_buf, state);
            }
        }
        _ => {}
    }
}

fn is_inline_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "a" | "img"
            | "strong"
            | "b"
            | "em"
            | "i"
            | "s"
            | "del"
            | "strike"
            | "code"
            | "u"
            | "sub"
            | "sup"
            | "mark"
            | "span"
            | "small"
            | "abbr"
            | "time"
            | "label"
            | "kbd"
    )
}

fn is_block_container_wrapper(tag: &str) -> bool {
    matches!(
        tag,
        "html"
            | "body"
            | "div"
            | "section"
            | "article"
            | "main"
            | "header"
            | "footer"
            | "figure"
            | "figcaption"
            | "nav"
    )
}

fn is_html_toc_element(el: &scraper::node::Element) -> bool {
    el.attr("data-toc-block").is_some()
        || (el.name() == "nav"
            && el
                .attr("class")
                .is_some_and(|c| c.split_whitespace().any(|w| w == "toc")))
}

fn is_html_callout_element(el: &scraper::node::Element) -> bool {
    if el.name() == "aside" {
        return true;
    }
    if el.attr("data-callout").is_some() || el.attr("data-tone").is_some() {
        return true;
    }
    el.attr("class")
        .is_some_and(|c| c.split_whitespace().any(|w| w == "callout"))
}

fn html_callout_tone(el: &scraper::node::Element) -> &'static str {
    if let Some(tone) = el.attr("data-tone").or_else(|| el.attr("data-callout")) {
        return match tone.trim().to_ascii_lowercase().as_str() {
            "warning" | "warn" => "warning",
            "success" | "tip" => "success",
            "danger" | "error" | "caution" => "danger",
            "neutral" => "neutral",
            _ => "info",
        };
    }
    if let Some(cls) = el.attr("class") {
        for tok in cls.split_whitespace() {
            if let Some(rest) = tok.strip_prefix("callout-") {
                return match rest {
                    "warning" => "warning",
                    "success" => "success",
                    "danger" => "danger",
                    "neutral" => "neutral",
                    _ => "info",
                };
            }
        }
    }
    "info"
}

fn html_list_has_checkbox_items(ul: NodeRef<'_, Node>) -> bool {
    for child in ul.children() {
        if let Some(el) = child.value().as_element()
            && el.name() == "li"
            && extract_checkbox_from_li(child).is_some()
        {
            return true;
        }
    }
    false
}

fn extract_checkbox_from_li(li: NodeRef<'_, Node>) -> Option<bool> {
    if let Some(el) = li.value().as_element()
        && let Some(checked) = el.attr("data-checked")
    {
        return Some(checked == "true");
    }
    for child in li.children() {
        if let Some(el) = child.value().as_element() {
            if el.name() == "input" && el.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox")) {
                return Some(el.attr("checked").is_some());
            }
            if el.name() == "p" || el.name() == "label" {
                for grand in child.children() {
                    if let Some(g_el) = grand.value().as_element()
                        && g_el.name() == "input"
                        && g_el.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox"))
                    {
                        return Some(g_el.attr("checked").is_some());
                    }
                }
            }
        }
    }
    None
}

fn walk_html_list_item(
    li: NodeRef<'_, Node>,
    depth: usize,
    is_task: bool,
    state: &mut ParseState<'_>,
) -> (Option<bool>, Vec<Value>) {
    let checked = if is_task {
        Some(extract_checkbox_from_li(li).unwrap_or(false))
    } else {
        None
    };

    let mut blocks = Vec::new();
    let mut inline_buf = Vec::new();
    for child in li.children() {
        if let Some(el) = child.value().as_element()
            && el.name() == "input"
            && el.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox"))
        {
            continue;
        }
        walk_html_block_node(child, depth + 1, &mut blocks, &mut inline_buf, state);
    }
    flush_inline_buf(&mut inline_buf, &mut blocks);
    (checked, blocks)
}

fn collect_html_table_rows(node: NodeRef<'_, Node>, depth: usize, rows: &mut Vec<Value>, state: &mut ParseState<'_>) {
    if depth > MAX_HTML_DEPTH {
        return;
    }
    for child in node.children() {
        if let Some(el) = child.value().as_element() {
            match el.name() {
                "thead" | "tbody" | "tfoot" => collect_html_table_rows(child, depth + 1, rows, state),
                "tr" => {
                    let mut cells = Vec::new();
                    for cell_node in child.children() {
                        if let Some(c_el) = cell_node.value().as_element()
                            && matches!(c_el.name(), "th" | "td")
                        {
                            let cell_type = if c_el.name() == "th" {
                                "tableHeader"
                            } else {
                                "tableCell"
                            };
                            let mut cell_blocks = Vec::new();
                            let mut cell_inline = Vec::new();
                            for inner in cell_node.children() {
                                walk_html_block_node(inner, depth + 2, &mut cell_blocks, &mut cell_inline, state);
                            }
                            flush_inline_buf(&mut cell_inline, &mut cell_blocks);
                            let mut cell = json!({
                                "type": cell_type,
                                "content": ensure_block_content(cell_blocks),
                            });
                            let mut cell_attrs = Map::new();
                            for span in ["colspan", "rowspan"] {
                                if let Some(n) = c_el.attr(span).and_then(|v| v.trim().parse::<u64>().ok())
                                    && n > 1
                                {
                                    cell_attrs.insert(span.to_owned(), json!(n.clamp(1, MAX_TABLE_SPAN)));
                                }
                            }
                            if !cell_attrs.is_empty() {
                                cell["attrs"] = Value::Object(cell_attrs);
                            }
                            cells.push(cell);
                        }
                    }
                    if !cells.is_empty() {
                        rows.push(json!({ "type": "tableRow", "content": cells }));
                    }
                }
                _ => {}
            }
        }
    }
}

fn walk_html_inline_node(
    node: NodeRef<'_, Node>,
    depth: usize,
    marks: &[Value],
    out: &mut Vec<Value>,
    state: &mut ParseState<'_>,
) {
    if depth > MAX_HTML_DEPTH {
        return;
    }

    match node.value() {
        Node::Comment(comment) => {
            if let Some(spec) = comment.trim().strip_prefix("status:")
                && let Some(badge) = parse_status_badge_spec(spec)
            {
                out.push(badge);
            }
        }
        Node::Text(text) => {
            let s: &str = text;
            if !s.is_empty() {
                out.push(make_text_node(s, marks));
            }
        }
        Node::Element(el) => {
            let tag = el.name();
            if is_dangerous_html_tag(tag) || tag == "input" {
                return;
            }
            if tag == "br" {
                out.push(json!({ "type": "hardBreak" }));
                return;
            }
            if tag == "img" {
                let src = el.attr("src").unwrap_or("");
                let alt = el.attr("alt").unwrap_or("");
                let title = el.attr("title").unwrap_or("");
                if let Some(img) = finalize_markdown_image(src, alt, title, state) {
                    out.push(img);
                }
                return;
            }
            if tag == "time"
                && let Some(date) = el
                    .attr("data-date-inline")
                    .map(str::trim)
                    .filter(|d| is_valid_iso_date(d))
            {
                out.push(json!({ "type": "dateInline", "attrs": { "date": date } }));
                return;
            }
            if tag == "span"
                && let Some(anchor_id) = el
                    .attr("data-anchor-node")
                    .map(str::trim)
                    .filter(|id| is_safe_anchor_id(id))
            {
                out.push(json!({ "type": "anchor", "attrs": { "id": anchor_id } }));
                return;
            }
            if tag == "span"
                && (el.attr("data-status-badge").is_some()
                    || el
                        .attr("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == "status-badge")))
            {
                let label = collect_element_text(node, depth).trim().to_owned();
                if !label.is_empty() {
                    let color = el
                        .attr("data-color")
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|c| matches!(c.as_str(), "neutral" | "blue" | "green" | "yellow" | "red" | "purple"))
                        .unwrap_or_else(|| "neutral".to_owned());
                    out.push(json!({
                        "type": "statusBadge",
                        "attrs": { "label": truncate_chars(&label, 64), "color": color }
                    }));
                }
                return;
            }
            if tag == "span"
                && (el.attr("data-issue-key").is_some()
                    || el
                        .attr("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == "issue-embed")))
            {
                if let Some(key) = el.attr("data-issue-key").map(|s| s.trim().to_uppercase())
                    && is_issue_key(&key)
                {
                    let issue_id = state.ctx.known_issue_keys.get(&key).copied();
                    if issue_id.is_none() {
                        state.record_issue_key(key.clone());
                    }
                    out.push(json!({
                        "type": "issueEmbed",
                        "attrs": { "issue_id": issue_id, "issue_key": key }
                    }));
                }
                return;
            }
            if tag == "code"
                && (el.attr("data-math-inline").is_some()
                    || el
                        .attr("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == "math-inline")))
            {
                let latex = collect_element_text(node, depth).trim().to_owned();
                if !latex.is_empty() {
                    out.push(json!({ "type": "mathInline", "attrs": { "latex": latex } }));
                }
                return;
            }
            if tag == "sup"
                && (el.attr("data-footnote-ref").is_some()
                    || el
                        .attr("class")
                        .is_some_and(|c| c.split_whitespace().any(|w| w == "footnote-ref")))
            {
                let raw = collect_element_text(node, depth);
                let id = raw.trim().trim_start_matches('[').trim_end_matches(']').trim();
                if !id.is_empty() {
                    out.push(json!({ "type": "footnoteReference", "attrs": { "id": truncate_chars(id, 64) } }));
                }
                return;
            }
            if tag == "a" {
                let href = el.attr("href").unwrap_or("").trim();
                let is_page_embed = el
                    .attr("class")
                    .is_some_and(|c| c.split_whitespace().any(|w| w == "page-embed"));
                if is_page_embed && let Some(page_id) = exact_doc_page_id(href) {
                    let title = collect_element_text(node, depth).trim().to_owned();
                    out.push(json!({
                        "type": "pageEmbed",
                        "attrs": { "page_id": page_id, "title": if title.is_empty() { "Untitled".to_owned() } else { title } }
                    }));
                    return;
                }
                let mut inner = Vec::new();
                for child in node.children() {
                    walk_html_inline_node(child, depth + 1, marks, &mut inner, state);
                }
                let title = el.attr("title").unwrap_or("");
                let nodes = finalize_markdown_link(href, title, inner, marks, state);
                out.extend(nodes);
                return;
            }

            let mut next_marks = marks.to_vec();
            let added_mark = match tag {
                "strong" | "b" => Some(json!({ "type": "bold" })),
                "em" | "i" => Some(json!({ "type": "italic" })),
                "s" | "del" | "strike" => Some(json!({ "type": "strike" })),
                "code" => Some(json!({ "type": "code" })),
                "u" => Some(json!({ "type": "underline" })),
                "sub" => Some(json!({ "type": "subscript" })),
                "sup" => Some(json!({ "type": "superscript" })),
                "mark" => {
                    if let Some(anchor) = el.attr("data-anchor-id").filter(|id| is_safe_anchor_id(id)) {
                        Some(json!({ "type": "commentHighlight", "attrs": { "anchorId": anchor } }))
                    } else if let Some(color) = el.attr("data-color").map(str::trim).filter(|c| is_safe_css_color(c)) {
                        Some(json!({ "type": "highlight", "attrs": { "color": color } }))
                    } else {
                        Some(json!({ "type": "highlight" }))
                    }
                }
                "span" => el
                    .attr("style")
                    .and_then(|s| {
                        s.split(';').find_map(|decl| {
                            let mut parts = decl.splitn(2, ':');
                            let prop = parts.next()?.trim();
                            let val = parts.next()?.trim();
                            (prop.eq_ignore_ascii_case("color") && is_safe_css_color(val)).then_some(val)
                        })
                    })
                    .map(|color| json!({ "type": "textStyle", "attrs": { "color": color } })),
                _ => None,
            };
            if let Some(m) = added_mark {
                next_marks.push(m);
            }
            for child in node.children() {
                walk_html_inline_node(child, depth + 1, &next_marks, out, state);
            }
        }
        _ => {}
    }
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
    fn strict_allowlist_drops_unknown_nodes_and_disallowed_attrs() {
        let dirty = json!({
            "type": "doc",
            "extraTopKey": "evil",
            "content": [
                {
                    "type": "futureEmbed",
                    "attrs": { "onclick": "alert(1)" },
                    "content": [{ "type": "text", "text": "Secret cache" }]
                },
                {
                    "type": "paragraph",
                    "attrs": { "onclick": "alert(1)", "style": "color:red" },
                    "content": [
                        {
                            "type": "text",
                            "text": "Valid",
                            "extra": 123,
                            "marks": [
                                { "type": "bold", "attrs": { "onclick": "evil()" } },
                                { "type": "evilMark" },
                                { "type": "link", "attrs": { "href": "javascript:alert(1)" } }
                            ]
                        },
                        {
                            "type": "statusBadge",
                            "attrs": { "label": "  Shipped  ", "color": "green", "onclick": "alert(1)" }
                        },
                        {
                            "type": "statusBadge",
                            "attrs": { "label": "   ", "color": "red" }
                        }
                    ]
                },
                {
                    "type": "heading",
                    "attrs": { "level": 99, "onclick": "bad" },
                    "content": [{ "type": "text", "text": "Clamped" }]
                },
                {
                    "type": "codeBlock",
                    "attrs": { "language": "rust;rm -rf /" },
                    "content": [
                        { "type": "text", "text": "fn main() {}", "marks": [{ "type": "bold" }] }
                    ]
                }
            ]
        });

        let clean = sanitize_doc_for_page(&dirty);
        let serialized = clean.to_string();
        assert!(!serialized.contains("futureEmbed"));
        assert!(!serialized.contains("Secret cache"));
        assert!(!serialized.contains("onclick"));
        assert!(!serialized.contains("extraTopKey"));
        assert!(!serialized.contains("evilMark"));
        assert!(!serialized.contains("javascript:"));
        assert!(!serialized.contains("rust;rm"));

        // Heading clamped to 6
        assert_eq!(clean["content"][1]["attrs"]["level"], 6);
        // Valid statusBadge trimmed, empty one dropped
        assert_eq!(clean["content"][0]["content"][1]["attrs"]["label"], "Shipped");
        assert_eq!(clean["content"][0]["content"].as_array().unwrap().len(), 2);
        // Bold kept without attrs; link dropped; text preserved
        assert_eq!(clean["content"][0]["content"][0]["marks"], json!([{ "type": "bold" }]));
        // Code block marks stripped
        assert!(clean["content"][2]["content"][0].get("marks").is_none());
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

    #[test]
    fn markdown_roundtrip_preserves_rich_blocks_and_embeds() {
        let mut ctx = ImportLinkContext::default();
        ctx.known_issue_keys.insert("ORION-7".to_owned(), 7);

        let md_input = r#"---
title: Architecture Spec
icon: 📐
access: workspace
labels:
  - architecture
  - docs
author: Alice
created_at: 2026-12-15
---
# Architecture Spec

[[toc]]

## Tasks & Formatting

Paragraph with **bold**, *italic*, ~~strike~~, `code`, <u>under</u>, <sub>sub</sub>, <sup>sup</sup>, and <!-- status:green|Ready -->.

- [x] Parent task
  - [ ] Nested child task
- [x] Second task

> [!WARNING]
> Check [[issue:ORION-7|Launch]] and [[page:42|Runbook]] before deploy.

<!-- callout:icon=🚀 -->
> [!NOTE]
> Custom icon callout.

<details open>
<summary>Advanced Config</summary>

| Key | Value |
| --- | --- |
| mode | strict |

</details>

```rust
fn hello() {
    println!("hi");
}
```

Inline math $E = mc^2$ and footnote[^1].

$$
\sum_{i=1}^n i
$$

[^1]: Footnote body text.
"#;

        let imported = markdown_to_doc(md_input, &ctx);
        assert_eq!(imported.frontmatter.title.as_deref(), Some("Architecture Spec"));
        assert_eq!(imported.frontmatter.icon.as_deref(), Some("📐"));
        assert_eq!(imported.frontmatter.labels, vec!["architecture", "docs"]);
        assert_eq!(imported.inferred_title.as_deref(), Some("Architecture Spec"));

        let mut summaries = HashMap::new();
        summaries.insert("ORION-7".to_owned(), "Launch".to_owned());

        let rt1 = to_markdown_roundtrip(&imported.doc, true, &summaries);
        let reimported = markdown_to_doc(&rt1, &ctx);
        let rt2 = to_markdown_roundtrip(&reimported.doc, true, &summaries);

        assert_eq!(
            imported.doc, reimported.doc,
            "AST mismatch on round-trip:\nRT1:\n{rt1}\nRT2:\n{rt2}"
        );
        assert_eq!(rt1, rt2);
        assert!(rt1.contains("[[toc]]"));
        assert!(rt1.contains("[[issue:ORION-7|Launch]]"));
        assert!(rt1.contains("[[page:42|Runbook]]"));
        assert!(rt1.contains("<!-- status:green|Ready -->"));
        assert!(rt1.contains("<!-- callout:icon=🚀 -->"));
        assert!(rt1.contains("<details open>"));
    }

    #[test]
    fn markdown_tracks_unresolved_wiki_relative_and_remote_links() {
        let ctx = ImportLinkContext::default();
        let md = "See [[Setup Guide|the setup]] and [sub](./sub/doc.md#intro) and ![arch](./img/arch.png) and ![logo](https://example.com/logo.png) and #PROJ-99.";
        let res = markdown_to_doc(md, &ctx);

        assert_eq!(res.unresolved_links.len(), 5);
        assert!(matches!(
            &res.unresolved_links[0].kind,
            UnresolvedLinkKind::WikiPage { target, label }
                if target == "Setup Guide" && label.as_deref() == Some("the setup")
        ));
        assert!(matches!(
            &res.unresolved_links[1].kind,
            UnresolvedLinkKind::RelativeDoc { path, .. } if path == "./sub/doc.md#intro"
        ));
        assert!(matches!(
            &res.unresolved_links[2].kind,
            UnresolvedLinkKind::RelativeAsset { path, is_image: true, .. } if path == "./img/arch.png"
        ));
        assert!(matches!(
            &res.unresolved_links[3].kind,
            UnresolvedLinkKind::RemoteImage { url, .. } if url == "https://example.com/logo.png"
        ));
        assert!(matches!(
            &res.unresolved_links[4].kind,
            UnresolvedLinkKind::IssueKey { key } if key == "PROJ-99"
        ));

        // Placeholder URLs stay in `res.doc` for `docs_import` Pass 2 rewriting,
        // while `sanitize_doc_for_page` strips unresolved placeholders if persisted raw.
        assert!(res.doc.to_string().contains("compasify-import://asset/2"));
        let persisted = sanitize_doc_for_page(&res.doc);
        assert!(!persisted.to_string().contains("compasify-import://"));
    }

    #[test]
    fn html_to_doc_strips_xss_and_enforces_depth_limit() {
        let ctx = ImportLinkContext::default();
        let xss_html = r#"
            <!DOCTYPE html>
            <html>
            <head><title>Ignored Head</title><script>alert('xss')</script><style>body{display:none}</style></head>
            <body onload="alert(1)">
                <h1 onclick="steal()">Safe Title</h1>
                <script>evil()</script>
                <iframe src="https://evil.example"></iframe>
                <object data="x"></object>
                <embed src="x">
                <form action="/steal"><input type="text"></form>
                <svg onload="alert(1)"><circle r="5"/></svg>
                <noscript><img src="https://evil.example/a.png"></noscript>
                <!-- secret html comment -->
                <p>Click <a href="javascript:alert(1)" onclick="alert(2)">here</a> and <img src="x" onerror="alert(3)"> and <img src="javascript:alert(4)">.</p>
                <p>Good <img src="https://cdn.example.com/ok.png" alt="OK" onerror="alert(5)">.</p>
                <div class="callout callout-warning" data-tone="warning"><p>Watch out</p></div>
                <details open><summary>Details</summary><p>Inside</p></details>
                <nav class="toc"><ul></ul></nav>
            </body>
            </html>
        "#;

        let res = html_to_doc(xss_html, &ctx);
        let serialized = res.doc.to_string();
        assert_eq!(res.inferred_title.as_deref(), Some("Safe Title"));
        assert!(!serialized.contains("alert"));
        assert!(!serialized.contains("javascript:"));
        assert!(!serialized.contains("onerror"));
        assert!(!serialized.contains("onload"));
        assert!(!serialized.contains("onclick"));
        assert!(!serialized.contains("evil"));
        assert!(!serialized.contains("secret html comment"));
        assert!(serialized.contains("https://cdn.example.com/ok.png"));
        assert!(serialized.contains("\"type\":\"callout\""));
        assert!(serialized.contains("\"type\":\"toggleBlock\""));
        assert!(serialized.contains("\"type\":\"tocBlock\""));

        // Deeply nested HTML (> MAX_HTML_DEPTH) must not overflow stack or exceed depth.
        let mut deep_html = String::new();
        for _ in 0..120 {
            deep_html.push_str("<div>");
        }
        deep_html.push_str("<p>Too deep</p>");
        for _ in 0..120 {
            deep_html.push_str("</div>");
        }
        let deep_res = html_to_doc(&deep_html, &ctx);
        assert!(!deep_res.doc.to_string().contains("Too deep"));
    }

    #[test]
    fn projections_support_new_allowlisted_nodes() {
        let doc = sanitize_doc_for_page(&json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "statusBadge", "attrs": { "label": "Beta", "color": "blue" } },
                        { "type": "text", "text": " " },
                        { "type": "mathInline", "attrs": { "latex": "a^2 + b^2 = c^2" } },
                        { "type": "footnoteReference", "attrs": { "id": "1" } }
                    ]
                },
                { "type": "mathBlock", "attrs": { "latex": "x = 1" } },
                {
                    "type": "footnoteDefinition",
                    "attrs": { "id": "1" },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Note" }] }]
                }
            ]
        }));

        let text = extract_text(&doc);
        assert!(text.contains("Beta"));
        assert!(text.contains("a^2 + b^2 = c^2"));
        assert!(text.contains("[^1]"));
        assert!(text.contains("x = 1"));
        assert!(text.contains("Note"));

        let html = to_clean_html("", &doc, true, &HashMap::new());
        assert!(html.contains("data-status-badge=\"true\""));
        assert!(html.contains("data-color=\"blue\""));
        assert!(html.contains("data-math-inline=\"true\""));
        assert!(html.contains("data-math-block=\"true\""));
        assert!(html.contains("data-footnote-ref=\"true\""));
        assert!(html.contains("data-footnote-def=\"true\""));

        let agent = agent_document(&doc);
        let agent_str = agent.to_string();
        assert!(agent_str.contains("[Beta]"));
        assert!(agent_str.contains("a^2 + b^2 = c^2"));
        assert!(agent_str.contains("[^1]"));
        assert!(agent_str.contains("codeBlock"));
        assert!(agent_str.contains("Note"));
    }

    #[test]
    fn markdown_handles_all_callout_variants_colon_toggles_and_spoof_rejection() {
        let ctx = ImportLinkContext::default();
        let md = r#"
> [!INFO]
> Info body

> [!TIP]
> Tip body

> [!SUCCESS]
> Success body

> [!CAUTION]
> Caution body

> [!DANGER]
> Danger body

:::toggle{title="Colon Toggle" open=false}
Hidden **item**
:::

[status:purple|Review]

[spoof](compasify-import://wiki/0) ![spoof-img](compasify-import://asset/0) [vb](vbscript:msgbox(1)) [proto](//evil.example/x)
"#;

        let res = markdown_to_doc(md, &ctx);
        let s = res.doc.to_string();
        assert!(s.contains("\"tone\":\"info\""));
        assert!(s.contains("\"tone\":\"success\""));
        assert!(s.contains("\"tone\":\"danger\""));
        assert!(s.contains("\"type\":\"toggleBlock\""));
        assert!(s.contains("\"title\":\"Colon Toggle\""));
        assert!(s.contains("\"open\":false"));
        assert!(s.contains("\"type\":\"statusBadge\""));
        assert!(s.contains("\"color\":\"purple\""));
        assert!(!s.contains("compasify-import://"));
        assert!(!s.contains("vbscript:"));
        assert!(!s.contains("//evil.example"));
        assert!(res.unresolved_links.is_empty());
    }

    #[test]
    fn html_to_doc_parses_tables_task_lists_and_nested_formatting() {
        let ctx = ImportLinkContext::default();
        let html = r#"
            <section>
                <h2>Matrix</h2>
                <table>
                    <thead><tr><th>Col A</th><th colspan="2">Col B</th></tr></thead>
                    <tbody><tr><td>1</td><td>2</td><td>3</td></tr></tbody>
                </table>
                <ul>
                    <li><input type="checkbox" checked> Done item</li>
                    <li><input type="checkbox"> Open item</li>
                </ul>
                <p><span data-status-badge="true" data-color="yellow">QA</span> <u>under</u> <sub>2</sub> <sup>3</sup></p>
            </section>
        "#;
        let res = html_to_doc(html, &ctx);
        let s = res.doc.to_string();
        assert!(s.contains("\"type\":\"table\""));
        assert!(s.contains("\"colspan\":2"));
        assert!(s.contains("\"type\":\"taskList\""));
        assert!(s.contains("\"checked\":true"));
        assert!(s.contains("\"checked\":false"));
        assert!(s.contains("\"type\":\"statusBadge\""));
        assert!(s.contains("\"type\":\"underline\""));
        assert!(s.contains("\"type\":\"subscript\""));
        assert!(s.contains("\"type\":\"superscript\""));
    }

    #[test]
    fn html_to_doc_caps_deep_nesting_inside_pre_and_summary() {
        let ctx = ImportLinkContext::default();
        let mut pre_inner = String::new();
        for _ in 0..90 {
            pre_inner.push_str("<span>");
        }
        pre_inner.push_str("too deep pre text");
        for _ in 0..90 {
            pre_inner.push_str("</span>");
        }

        let mut summary_inner = String::new();
        for _ in 0..90 {
            summary_inner.push_str("<span>");
        }
        summary_inner.push_str("too deep summary text");
        for _ in 0..90 {
            summary_inner.push_str("</span>");
        }

        let html = format!(
            "<pre><code>safe</code>{pre_inner}</pre><details><summary>ok{summary_inner}</summary><p>body</p></details>"
        );
        let res = html_to_doc(&html, &ctx);
        let s = res.doc.to_string();
        assert!(s.contains("\"type\":\"codeBlock\""));
        assert!(s.contains("safe"));
        assert!(!s.contains("too deep pre text"));
        assert!(s.contains("\"type\":\"toggleBlock\""));
        assert!(s.contains("\"title\":\"ok\""));
        assert!(!s.contains("too deep summary text"));
    }

    #[test]
    fn strict_allowlist_validates_rich_blocks_macros_and_marks() {
        let dirty = json!({
            "type": "doc",
            "content": [
                {
                    "type": "mermaidBlock",
                    "attrs": { "code": "graph TD; A-->B;", "view_mode": "invalid_mode", "onclick": "evil()" }
                },
                {
                    "type": "codeBlock",
                    "attrs": { "language": "rust", "filename": "src/main.rs", "show_line_numbers": true, "word_wrap": false, "evil": 1 },
                    "content": [{ "type": "text", "text": "fn main() {}" }]
                },
                {
                    "type": "layoutColumns",
                    "attrs": { "columns": 99 },
                    "content": [
                        { "type": "layoutColumn", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Col 1" }] }] },
                        { "type": "paragraph", "content": [{ "type": "text", "text": "Should be dropped" }] }
                    ]
                },
                {
                    "type": "tabsBlock",
                    "attrs": { "active_tab": 99 },
                    "content": [
                        {
                            "type": "tabPanel",
                            "attrs": { "title": "  Rust  ", "language": "rust" },
                            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "let x = 1;" }] }]
                        },
                        {
                            "type": "tabPanel",
                            "attrs": { "title": "Python", "language": "bad;lang" },
                            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "x = 1" }] }]
                        }
                    ]
                },
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "dateInline", "attrs": { "date": "2026-12-20" } },
                        { "type": "dateInline", "attrs": { "date": "not-a-date" } },
                        { "type": "anchor", "attrs": { "id": "sec_1-ok" } },
                        { "type": "anchor", "attrs": { "id": "bad anchor!" } },
                        {
                            "type": "text",
                            "text": "styled",
                            "marks": [
                                { "type": "textStyle", "attrs": { "color": "#2563eb" } },
                                { "type": "highlight", "attrs": { "color": "expression(alert(1))" } },
                                { "type": "subscript" },
                                { "type": "superscript" }
                            ]
                        }
                    ]
                },
                {
                    "type": "excerpt",
                    "attrs": { "name": "summary", "hidden": true },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Excerpt body" }] }]
                },
                {
                    "type": "excerptInclude",
                    "attrs": { "page_id": 42, "excerpt_name": "summary", "show_panel": false, "cachedHtml": "<script>xss</script>" }
                },
                {
                    "type": "excerptInclude",
                    "attrs": { "page_id": 0, "excerpt_name": "zero" }
                },
                {
                    "type": "contentByLabel",
                    "attrs": { "labels": ["spec", "spec", "  "], "scope": "invalid", "limit": 500 }
                },
                {
                    "type": "pagePropertiesReport",
                    "attrs": { "labels": ["adr"], "columns": ["owner", "status"], "limit": 0 }
                },
                {
                    "type": "inlineTasksReport",
                    "attrs": { "scope": "mine", "status": "pending", "limit": 999 }
                }
            ]
        });

        let clean = sanitize_doc_for_page(&dirty);
        let serialized = clean.to_string();
        assert!(!serialized.contains("onclick"));
        assert!(!serialized.contains("cachedHtml"));
        assert!(!serialized.contains("\"page_id\":0"));
        assert!(!serialized.contains("not-a-date"));
        assert!(!serialized.contains("bad anchor!"));
        assert!(!serialized.contains("expression("));
        assert!(!serialized.contains("Should be dropped"));
        assert!(!serialized.contains("bad;lang"));

        assert_eq!(clean["content"][0]["attrs"]["view_mode"], "preview");
        assert_eq!(clean["content"][1]["attrs"]["filename"], "src/main.rs");
        assert_eq!(clean["content"][1]["attrs"]["show_line_numbers"], true);
        assert!(clean["content"][1]["attrs"].get("word_wrap").is_none());

        // layoutColumns normalized to 2 columns, padded with empty layoutColumn
        assert_eq!(clean["content"][2]["attrs"]["columns"], 2);
        assert_eq!(clean["content"][2]["content"].as_array().unwrap().len(), 2);

        // tabsBlock active_tab clamped to last index (1)
        assert_eq!(clean["content"][3]["attrs"]["active_tab"], 1);

        // contentByLabel clamped limit to 50, deduped labels, defaulted invalid scope
        assert_eq!(clean["content"][7]["attrs"]["labels"], json!(["spec"]));
        assert_eq!(clean["content"][7]["attrs"]["scope"], "space");
        assert_eq!(clean["content"][7]["attrs"]["limit"], 50);

        // pagePropertiesReport clamped limit to 1
        assert_eq!(clean["content"][8]["attrs"]["limit"], 1);

        // inlineTasksReport clamped limit to 100
        assert_eq!(clean["content"][9]["attrs"]["limit"], 100);

        // Agent document must NEVER expand dynamic macros or anchors
        let agent = agent_document(&clean);
        let agent_str = agent.to_string();
        assert!(!agent_str.contains("excerptInclude"));
        assert!(!agent_str.contains("contentByLabel"));
        assert!(!agent_str.contains("pagePropertiesReport"));
        assert!(!agent_str.contains("inlineTasksReport"));
        assert!(!agent_str.contains("sec_1-ok"));
        assert!(agent_str.contains("2026-12-20"));
        assert!(agent_str.contains("\"language\":\"mermaid\""));
    }

    #[test]
    fn roundtrips_drawio_diagrams() {
        let ctx = ImportLinkContext::default();
        let xml = "<mxfile>\n\n  <diagram name=\"A\"><mxGraphModel/></diagram>\n</mxfile>";
        let doc = sanitize_doc_for_page(&json!({ "type": "doc", "content": [
            { "type": "drawioBlock", "attrs": { "title": "Net --> map", "xml": xml, "evil": 1 } },
            { "type": "drawioBlock", "attrs": { "title": "", "xml": "" } },
            { "type": "drawioBlock", "attrs": { "title": "Bad", "xml": "<script>alert(1)</script>" } },
        ] }));
        assert_eq!(doc["content"][0]["attrs"]["xml"], xml);
        assert!(doc["content"][0]["attrs"].get("evil").is_none());
        assert_eq!(doc["content"][2]["attrs"]["xml"], "");

        let md = to_markdown_roundtrip(&doc, true, &HashMap::new());
        assert_eq!(markdown_to_doc(&md, &ctx).doc, doc, "{md}");
        let html = to_clean_html("", &doc, true, &HashMap::new());
        assert_eq!(html_to_doc(&html, &ctx).doc["content"][0], doc["content"][0], "{html}");

        let not_a_diagram = markdown_to_doc("```drawio\nhello\n```\n", &ctx);
        assert_eq!(not_a_diagram.doc["content"][0]["type"], "codeBlock");
    }

    #[test]
    fn roundtrips_rich_blocks_macros_frontmatter_and_legacy_mermaid() {
        let ctx = ImportLinkContext::default();
        let md_input = r##"---
title: Service Spec
summary: Core architecture spec
owner: Alice
team: Platform
priority: 1
---
# Service Spec

<!-- code:{"filename":"server.rs","show_line_numbers":true,"word_wrap":true} -->
```rust
fn run() {}
```

```mermaid
graph LR;
  A-->B;
```

:::columns{count=2}
:::column
Left prose
:::
:::column
Right prose
:::
:::

:::tabs
:::tab{title="Rust" language="rust"}
```rust
let a = 1;
```
:::
:::tab{title="JSON"}
```json
{"a": 1}
```
:::
:::

:::excerpt{name="intro" hidden=false}
Reusable intro with <!-- status:blue|Active --> and <!-- date:2026-12-25 --> and <!-- anchor:top-section -->.
:::

[[excerpt-include:42|intro]]

<!-- macro:content-by-label {"labels":["rfc"],"scope":"space","limit":10,"show_excerpt":true} -->

<!-- macro:page-properties-report {"labels":["rfc"],"columns":["owner","team"],"limit":15} -->

<!-- macro:inline-tasks-report {"scope":"mine","status":"pending","limit":25} -->

Paragraph with <span style="color:#ef4444">red</span> and <mark data-color="#fef08a">hi</mark> and <sub>2</sub> and <sup>3</sup>.
"##;

        let imported = markdown_to_doc(md_input, &ctx);
        assert_eq!(imported.frontmatter.summary.as_deref(), Some("Core architecture spec"));
        assert_eq!(imported.frontmatter.owner.as_deref(), Some("Alice"));
        assert_eq!(
            imported.frontmatter.custom.get("team").map(String::as_str),
            Some("Platform")
        );
        assert_eq!(
            imported.frontmatter.custom.get("priority").map(String::as_str),
            Some("1")
        );

        let rt1 = to_markdown_roundtrip(&imported.doc, true, &HashMap::new());
        let reimported = markdown_to_doc(&rt1, &ctx);
        let rt2 = to_markdown_roundtrip(&reimported.doc, true, &HashMap::new());
        assert_eq!(imported.doc, reimported.doc, "RT1:\n{rt1}\nRT2:\n{rt2}");
        assert_eq!(rt1, rt2);

        // Legacy codeBlock({ language: "mermaid" }) still renders as Mermaid in HTML and Markdown
        let legacy = sanitize_doc_for_page(&json!({
            "type": "doc",
            "content": [{
                "type": "codeBlock",
                "attrs": { "language": "mermaid" },
                "content": [{ "type": "text", "text": "graph TD; X-->Y;" }]
            }]
        }));
        let legacy_html = to_clean_html("", &legacy, true, &HashMap::new());
        assert!(legacy_html.contains("data-mermaid=\"true\""));
        let legacy_md = to_markdown_roundtrip(&legacy, true, &HashMap::new());
        assert!(legacy_md.contains("```mermaid"));

        // Frontmatter export includes summary/owner/custom
        let props = imported.frontmatter.to_properties_value();
        let exported_md = to_markdown_with_frontmatter(
            "Service Spec",
            &imported.doc,
            true,
            &HashMap::new(),
            &props,
            &MacroRenderContext::default(),
        );
        assert!(exported_md.starts_with("---\n"));
        assert!(exported_md.contains("summary: Core architecture spec"));
        assert!(exported_md.contains("owner: Alice"));
        assert!(exported_md.contains("team: Platform"));
        assert!(exported_md.contains("[Restricted Page]"));
    }

    #[test]
    fn extracts_inline_tasks_and_excerpts_and_validates_properties() {
        let doc = sanitize_doc_for_page(&json!({
            "type": "doc",
            "content": [
                {
                    "type": "taskList",
                    "content": [
                        {
                            "type": "taskItem",
                            "attrs": { "checked": false },
                            "content": [
                                {
                                    "type": "paragraph",
                                    "content": [
                                        { "type": "text", "text": "Ship API " },
                                        { "type": "mention", "attrs": { "id": "user:7", "label": "Bob", "type": "user" } },
                                        { "type": "text", "text": " by " },
                                        { "type": "dateInline", "attrs": { "date": "2026-12-30" } }
                                    ]
                                },
                                {
                                    "type": "taskList",
                                    "content": [
                                        {
                                            "type": "taskItem",
                                            "attrs": { "checked": true, "assignee_id": 9, "due_date": "2026-12-28" },
                                            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Write tests" }] }]
                                        }
                                    ]
                                }
                            ]
                        }
                    ]
                },
                {
                    "type": "excerpt",
                    "attrs": { "name": "lead", "hidden": true },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Lead paragraph" }] }]
                }
            ]
        }));

        let tasks = extract_inline_tasks(&doc);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].task_key, "t-0");
        assert!(!tasks[0].checked);
        assert_eq!(tasks[0].assignee_id, Some(7));
        assert_eq!(tasks[0].due_date.as_deref(), Some("2026-12-30"));
        assert!(tasks[0].body_text.contains("Ship API"));
        assert!(!tasks[0].body_text.contains("Write tests"));

        assert_eq!(tasks[1].task_key, "t-1");
        assert!(tasks[1].checked);
        assert_eq!(tasks[1].assignee_id, Some(9));
        assert_eq!(tasks[1].due_date.as_deref(), Some("2026-12-28"));

        let excerpts = extract_excerpts(&doc);
        assert_eq!(excerpts.len(), 1);
        assert_eq!(excerpts[0].name.as_deref(), Some("lead"));
        assert!(excerpts[0].hidden);

        assert!(sanitize_page_properties(&json!("not-object")).is_err());
        let ok_props = sanitize_page_properties(&json!({
            "summary": "  Concise summary  ",
            "owner": "  Alice  ",
            "custom": { "tier": "p0" }
        }))
        .unwrap();
        assert_eq!(ok_props["summary"], "Concise summary");
        assert_eq!(ok_props["owner"], "Alice");
        assert_eq!(ok_props["custom"]["tier"], "p0");

        // Calendar validation for ISO dates
        assert!(!is_valid_iso_date("2026-02-31"));
        assert!(!is_valid_iso_date("2026-04-31"));
        assert!(!is_valid_iso_date("2025-02-29"));
        assert!(!is_valid_iso_date("1900-02-29"));
        assert!(is_valid_iso_date("2024-02-29"));
        assert!(is_valid_iso_date("2000-02-29"));
    }

    #[test]
    fn sanitizes_doc_and_html_for_public_links() {
        let mut allowed = HashSet::new();
        allowed.insert(10);
        allowed.insert(11);

        let dirty = json!({
            "type": "doc",
            "content": [
                {
                    "type": "paragraph",
                    "content": [
                        { "type": "issueEmbed", "attrs": { "issue_id": 99, "issue_key": "PROJ-99", "summary": "Secret internal bug" } },
                        { "type": "text", "text": " " },
                        { "type": "pageEmbed", "attrs": { "page_id": 11, "title": "Public Child" } },
                        { "type": "text", "text": " " },
                        { "type": "pageEmbed", "attrs": { "page_id": 999, "title": "Private Secret Page" } },
                        { "type": "text", "text": " " },
                        { "type": "mention", "attrs": { "id": "user:42", "label": "alice@secret.org", "type": "user" } },
                        { "type": "text", "text": " " },
                        {
                            "type": "text",
                            "text": "Private Link",
                            "marks": [{ "type": "link", "attrs": { "href": "/docs/999" } }]
                        },
                        { "type": "text", "text": " " },
                        {
                            "type": "text",
                            "text": "Child Link",
                            "marks": [{ "type": "link", "attrs": { "href": "/docs/11" } }]
                        },
                        { "type": "text", "text": " " },
                        {
                            "type": "text",
                            "text": "Asset Link",
                            "marks": [{ "type": "link", "attrs": { "href": "/docs/11/assets/55" } }]
                        },
                        { "type": "text", "text": " " },
                        {
                            "type": "text",
                            "text": "Private Asset Link",
                            "marks": [{ "type": "link", "attrs": { "href": "/docs/999/assets/88" } }]
                        }
                    ]
                },
                { "type": "image", "attrs": { "src": "/docs/10/assets/1", "alt": "Allowed" } },
                { "type": "image", "attrs": { "src": "/docs/999/assets/2", "alt": "Secret" } },
                { "type": "mediaEmbed", "attrs": { "src": "/docs/11/assets/3", "kind": "file", "filename": "spec.pdf", "asset_id": 3 } },
                { "type": "mediaEmbed", "attrs": { "src": "/docs/999/assets/4", "kind": "file", "filename": "secret.pdf", "asset_id": 4 } },
                { "type": "excerptInclude", "attrs": { "page_id": 999, "excerpt_name": "secret" } },
                { "type": "contentByLabel", "attrs": { "labels": ["confidential"] } },
                { "type": "pagePropertiesReport", "attrs": { "labels": ["hr"] } },
                { "type": "inlineTasksReport", "attrs": { "scope": "all" } }
            ]
        });

        let clean = sanitize_doc_for_public(&dirty, "tok_abc", &allowed);
        let serialized = clean.to_string();

        assert!(!serialized.contains("Secret internal bug"));
        assert!(!serialized.contains("\"issue_id\""));
        assert!(!serialized.contains("Private Secret Page"));
        assert!(!serialized.contains("999"));
        assert!(!serialized.contains("alice@secret.org"));
        assert!(!serialized.contains("user:42"));
        assert!(!serialized.contains("/docs/10/assets/1"));
        assert!(!serialized.contains("/docs/999/assets"));
        assert!(!serialized.contains("secret.pdf"));
        assert!(!serialized.contains("confidential"));

        assert!(serialized.contains("\"restricted\":true"));
        assert!(serialized.contains("\"issue_key\":\"PROJ-99\""));
        assert!(serialized.contains("/public/docs/tok_abc/assets/1"));
        assert!(serialized.contains("/public/docs/tok_abc/assets/3"));
        assert!(serialized.contains("/public/docs/tok_abc/assets/55"));
        assert!(serialized.contains("/public/docs/tok_abc/pages/11"));
        assert!(serialized.contains("[Restricted Page]"));
        assert!(serialized.contains("[Restricted]"));

        let html = to_public_clean_html("Public Doc", &dirty, "tok_abc", &allowed);
        assert!(html.contains("<span class=\"issue-embed-restricted\" data-issue-key=\"PROJ-99\">PROJ-99</span>"));
        assert!(html.contains("href=\"/public/docs/tok_abc/pages/11\""));
        assert!(html.contains("src=\"/public/docs/tok_abc/assets/1\""));
        assert!(html.contains("href=\"/public/docs/tok_abc/assets/3\""));
        assert!(html.contains("[Restricted Page]"));
        assert!(html.contains("[Restricted]"));
        assert!(!html.contains("Private Secret Page"));
        assert!(!html.contains("Secret internal bug"));
        assert!(!html.contains("alice@secret.org"));
    }

    #[test]
    fn pending_suggestions_are_not_read_as_content() {
        let doc = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [
            { "type": "text", "text": "Export is " },
            { "type": "text", "text": "planned", "marks": [{ "type": "suggestionDelete" }] },
            { "type": "text", "text": "done", "marks": [{ "type": "suggestionInsert" }] }
        ] }] });

        assert_eq!(extract_text(&doc), "Export is planned");
        assert_eq!(
            extract_text(&agent_document(&approved_document(&doc))),
            "Export is planned"
        );
    }
}
