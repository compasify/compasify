//! Converts staged Redmine text (Markdown/CommonMark, Textile, or plain text)
//! into sanitized TipTap JSON documents and resolves inline attachment
//! references to Compasify `/attachments/{id}` URLs.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sync_redmine::staged::{StagedAttachment, StagedIssue};

use crate::services::tiptap::{self, ImportLinkContext, MarkdownImportOptions, UnresolvedLinkKind};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TextFormatting {
    #[default]
    Markdown,
    Textile,
    PlainText,
}

impl TextFormatting {
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "markdown" | "common_mark" | "commonmark" | "gfm" => Some(Self::Markdown),
            "textile" => Some(Self::Textile),
            "plain_text" | "plain" | "plaintext" | "none" => Some(Self::PlainText),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Textile => "textile",
            Self::PlainText => "plain_text",
        }
    }
}

/// Samples staged Redmine descriptions and public comments to suggest whether
/// the remote instance is configured with Markdown or Textile formatting.
pub fn detect_text_formatting(issues: &[StagedIssue]) -> TextFormatting {
    let mut markdown_score = 0usize;
    let mut textile_score = 0usize;
    let mut sampled_descriptions = 0usize;
    let mut sampled_notes = 0usize;

    let mut score_text = |text: &str| {
        if text.contains("```") {
            markdown_score += 3;
        }
        if text.contains("](") && (text.contains("](http://") || text.contains("](https://") || text.contains("![")) {
            markdown_score += 3;
        }
        if has_paired_marker(text, "**") {
            markdown_score += 2;
        }
        if has_paired_marker(text, "`") {
            markdown_score += 1;
        }
        if text.contains("<pre>") || text.contains("</pre>") || text.contains("<pre><code") {
            textile_score += 3;
        }
        if text.contains("\":http://") || text.contains("\":https://") {
            textile_score += 3;
        }
        for line in text.lines() {
            let trimmed = line.trim_start();
            let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
                markdown_score += if hashes >= 2 { 2 } else { 1 };
            }
            if parse_textile_heading(trimmed).is_some()
                || parse_textile_block_prefix(trimmed, "bc").is_some()
                || parse_textile_block_prefix(trimmed, "bq").is_some()
                || trimmed.starts_with("|_.")
                || trimmed.contains("|_.")
            {
                textile_score += 3;
            }
            if contains_textile_image(trimmed) {
                textile_score += 3;
            }
        }
    };

    for issue in issues {
        if sampled_descriptions < 50
            && let Some(desc) = issue.description.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            score_text(desc);
            sampled_descriptions += 1;
        }
        for journal in &issue.journals {
            if sampled_notes >= 50 {
                break;
            }
            let notes = journal.notes.trim();
            if !journal.private_notes && !notes.is_empty() {
                score_text(notes);
                sampled_notes += 1;
            }
        }
        if sampled_descriptions >= 50 && sampled_notes >= 50 {
            break;
        }
    }

    if textile_score >= 2 && textile_score > markdown_score {
        TextFormatting::Textile
    } else {
        TextFormatting::Markdown
    }
}

/// Builds a case-insensitive filename -> attachment_id lookup. Callers should
/// pass rows ordered newest-first (`ORDER BY id DESC`) so duplicate filenames
/// resolve to the latest attachment, matching Redmine's inline image behavior.
pub fn build_attachment_map(rows: &[(u64, String)]) -> HashMap<String, u64> {
    let mut map = HashMap::with_capacity(rows.len() * 2);
    for (id, filename) in rows {
        let trimmed = filename.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        map.entry(lower).or_insert(*id);
        let decoded = percent_decode_lossy(trimmed).to_lowercase();
        map.entry(decoded).or_insert(*id);
    }
    map
}

pub fn to_page_doc(raw: &str, format: TextFormatting) -> Value {
    to_issue_doc(raw, format, &HashMap::new(), &[])
}

pub fn to_issue_doc(
    raw: &str,
    format: TextFormatting,
    attachments_by_name: &HashMap<String, u64>,
    staged_attachments: &[StagedAttachment],
) -> Value {
    match format {
        TextFormatting::PlainText => tiptap::plain_text_to_doc(raw),
        TextFormatting::Markdown => {
            let markdown = textile_leftovers_to_markdown(raw);
            markdown_to_sanitized_doc(&markdown, attachments_by_name, staged_attachments)
        }
        TextFormatting::Textile => {
            let markdown = textile_to_markdown(raw);
            markdown_to_sanitized_doc(&markdown, attachments_by_name, staged_attachments)
        }
    }
}

/// Collects normalized plain-text renderings across all supported formats
/// (both with and without downloaded attachments) so re-imports and re-formats
/// can safely match and deduplicate unmodified Redmine comments.
pub fn plain_text_variants(
    raw: &str,
    attachments_by_name: &HashMap<String, u64>,
    staged_attachments: &[StagedAttachment],
) -> BTreeSet<String> {
    let empty = HashMap::new();
    let mut variants = BTreeSet::new();
    let raw_trimmed = raw.trim();
    if !raw_trimmed.is_empty() {
        variants.insert(raw_trimmed.to_owned());
    }
    // Earlier imports read Markdown without the Textile habits people mix into it.
    for files in [&empty, attachments_by_name] {
        let strict = tiptap::extract_text(&markdown_to_sanitized_doc(raw, files, staged_attachments));
        if !strict.trim().is_empty() {
            variants.insert(strict.trim().to_owned());
        }
    }
    for format in [
        TextFormatting::PlainText,
        TextFormatting::Markdown,
        TextFormatting::Textile,
    ] {
        let without = tiptap::extract_text(&to_issue_doc(raw, format, &empty, staged_attachments));
        if !without.trim().is_empty() {
            variants.insert(without.trim().to_owned());
        }
        if !attachments_by_name.is_empty() {
            let with = tiptap::extract_text(&to_issue_doc(raw, format, attachments_by_name, staged_attachments));
            if !with.trim().is_empty() {
                variants.insert(with.trim().to_owned());
            }
        }
    }
    variants
}

/// Teams write `h3.` headings, `!picture.png!` and `** items` on servers set to Markdown too.
/// Only forms that mean nothing in Markdown are converted, and never inside code.
fn textile_leftovers_to_markdown(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut fence: Option<&str> = None;
    let mut out = Vec::new();
    for line in normalized.split('\n') {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|mark| trimmed.starts_with(mark));
        if let Some(mark) = marker
            && fence.is_none_or(|open| open == mark)
        {
            fence = if fence.is_some() { None } else { Some(mark) };
            out.push(line.to_owned());
            continue;
        }
        let indented_code = line.starts_with("    ") || line.starts_with('\t');
        if fence.is_some() || indented_code {
            out.push(line.to_owned());
        } else if let Some((level, rest)) = parse_textile_heading(trimmed) {
            out.push(format!("{} {}", "#".repeat(level), textile_images_to_markdown(rest)));
        } else if let Some(rest) = trimmed.strip_prefix("** ").filter(|rest| !rest.contains("**")) {
            out.push(format!("- {}", textile_images_to_markdown(rest)));
        } else {
            out.push(textile_images_to_markdown(line));
        }
    }
    out.join("\n")
}

fn textile_images_to_markdown(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let mut in_code = false;
    let mut pos = 0;
    while let Some(ch) = line[pos..].chars().next() {
        if ch == '`' {
            in_code = !in_code;
        }
        let word_before = line[..pos].chars().next_back().is_some_and(char::is_alphanumeric);
        if ch == '!'
            && !in_code
            && !word_before
            && let Some((consumed, image)) = parse_textile_image(&line[pos..])
        {
            out.push_str(&image);
            pos += consumed;
            continue;
        }
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

fn markdown_to_sanitized_doc(
    markdown: &str,
    attachments_by_name: &HashMap<String, u64>,
    staged_attachments: &[StagedAttachment],
) -> Value {
    let ctx = ImportLinkContext::default();
    let options = MarkdownImportOptions {
        allow_frontmatter: false,
        hard_breaks: true,
    };
    let parsed = tiptap::markdown_to_doc_with_options(markdown, &ctx, options);
    let placeholders: HashMap<&str, &UnresolvedLinkKind> = parsed
        .unresolved_links
        .iter()
        .map(|link| (link.placeholder_token.as_str(), &link.kind))
        .collect();
    let mut doc = parsed.doc;
    if let Some(content) = doc.get_mut("content").and_then(Value::as_array_mut) {
        let items = std::mem::take(content);
        *content = rewrite_block_list(items, &placeholders, attachments_by_name, staged_attachments);
    }
    tiptap::sanitize_doc_for_page(&doc)
}

fn rewrite_block_list(
    blocks: Vec<Value>,
    placeholders: &HashMap<&str, &UnresolvedLinkKind>,
    attachments_by_name: &HashMap<String, u64>,
    staged_attachments: &[StagedAttachment],
) -> Vec<Value> {
    let mut out = Vec::with_capacity(blocks.len());
    for mut block in blocks {
        let node_type = block.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
        if node_type == "paragraph" {
            let children = block
                .get_mut("content")
                .and_then(Value::as_array_mut)
                .map(std::mem::take)
                .unwrap_or_default();
            if children.is_empty() {
                out.push(block);
                continue;
            }
            let rewritten: Vec<Value> = children
                .into_iter()
                .filter_map(|child| rewrite_inline_node(child, placeholders, attachments_by_name, staged_attachments))
                .collect();
            let has_image = rewritten
                .iter()
                .any(|n| n.get("type").and_then(Value::as_str) == Some("image"));
            if !has_image {
                if !rewritten.is_empty() {
                    block["content"] = Value::Array(rewritten);
                    out.push(block);
                }
                continue;
            }
            // TipTapEditor configures Image as a block node (`inline: false`).
            let mut pending_inline: Vec<Value> = Vec::new();
            for child in rewritten {
                if child.get("type").and_then(Value::as_str) == Some("image") {
                    flush_inline_paragraph(&mut pending_inline, &mut out);
                    out.push(child);
                } else {
                    pending_inline.push(child);
                }
            }
            flush_inline_paragraph(&mut pending_inline, &mut out);
            continue;
        }
        if node_type == "image" {
            if let Some(rewritten) = rewrite_image_node(block, placeholders, attachments_by_name, staged_attachments) {
                if rewritten.get("type").and_then(Value::as_str) == Some("text") {
                    out.push(json!({ "type": "paragraph", "content": [rewritten] }));
                } else {
                    out.push(rewritten);
                }
            }
            continue;
        }
        if matches!(
            node_type.as_str(),
            "blockquote"
                | "bulletList"
                | "orderedList"
                | "listItem"
                | "taskList"
                | "taskItem"
                | "table"
                | "tableRow"
                | "tableHeader"
                | "tableCell"
                | "callout"
                | "details"
                | "detailsContent"
                | "layoutColumns"
                | "layoutColumn"
                | "tabs"
                | "tabPanel"
                | "footnoteDefinition"
        ) {
            if let Some(content) = block.get_mut("content").and_then(Value::as_array_mut) {
                let items = std::mem::take(content);
                *content = rewrite_block_list(items, placeholders, attachments_by_name, staged_attachments);
            }
        } else if node_type == "heading"
            && let Some(content) = block.get_mut("content").and_then(Value::as_array_mut)
        {
            let items = std::mem::take(content);
            *content = items
                .into_iter()
                .filter_map(|child| rewrite_inline_node(child, placeholders, attachments_by_name, staged_attachments))
                .collect();
        }
        out.push(block);
    }
    out
}

fn flush_inline_paragraph(pending: &mut Vec<Value>, out: &mut Vec<Value>) {
    while pending
        .first()
        .is_some_and(|n| n.get("type").and_then(Value::as_str) == Some("hardBreak"))
    {
        pending.remove(0);
    }
    while pending
        .last()
        .is_some_and(|n| n.get("type").and_then(Value::as_str) == Some("hardBreak"))
    {
        pending.pop();
    }
    if !pending.is_empty() {
        out.push(json!({ "type": "paragraph", "content": std::mem::take(pending) }));
    }
}

fn rewrite_inline_node(
    mut node: Value,
    placeholders: &HashMap<&str, &UnresolvedLinkKind>,
    attachments_by_name: &HashMap<String, u64>,
    staged_attachments: &[StagedAttachment],
) -> Option<Value> {
    match node.get("type").and_then(Value::as_str) {
        Some("image") => rewrite_image_node(node, placeholders, attachments_by_name, staged_attachments),
        Some("text") => {
            if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
                marks.retain_mut(|mark| {
                    let Some(m_obj) = mark.as_object_mut() else {
                        return true;
                    };
                    if m_obj.get("type").and_then(Value::as_str) != Some("link") {
                        return true;
                    }
                    let Some(href) = m_obj
                        .get("attrs")
                        .and_then(|a| a.get("href"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                    else {
                        return false;
                    };
                    if let Some(kind) = placeholders.get(href.as_str()) {
                        if let UnresolvedLinkKind::RelativeAsset { path, .. } = kind
                            && let Some((att_id, _)) = lookup_relative_attachment(path, attachments_by_name)
                            && let Some(attrs) = m_obj.get_mut("attrs").and_then(Value::as_object_mut)
                        {
                            attrs.insert(
                                "href".to_owned(),
                                Value::String(format!("/attachments/{att_id}?download=1")),
                            );
                            return true;
                        }
                        return false;
                    }
                    !href.starts_with("compasify-import://")
                });
                if marks.is_empty()
                    && let Some(obj) = node.as_object_mut()
                {
                    obj.remove("marks");
                }
            }
            Some(node)
        }
        _ => Some(node),
    }
}

fn rewrite_image_node(
    mut node: Value,
    placeholders: &HashMap<&str, &UnresolvedLinkKind>,
    attachments_by_name: &HashMap<String, u64>,
    staged_attachments: &[StagedAttachment],
) -> Option<Value> {
    let src = node
        .get("attrs")
        .and_then(|a| a.get("src"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    let existing_alt = node
        .get("attrs")
        .and_then(|a| a.get("alt"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if let Some(UnresolvedLinkKind::RelativeAsset { path, alt, .. }) = placeholders.get(src.as_str()) {
        if let Some((att_id, fname)) = lookup_relative_attachment(path, attachments_by_name) {
            if let Some(attrs) = node.get_mut("attrs").and_then(Value::as_object_mut) {
                attrs.insert("src".to_owned(), Value::String(format!("/attachments/{att_id}")));
                if existing_alt.is_none() {
                    let label = alt
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(fname.as_str());
                    attrs.insert("alt".to_owned(), Value::String(label.to_owned()));
                }
            }
            return Some(node);
        }
        let label = existing_alt
            .or_else(|| {
                alt.as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| basename_of(path));
        return Some(json!({
            "type": "text",
            "text": format!("[Image: {label}]"),
        }));
    }

    if src.starts_with("compasify-import://") {
        let label = existing_alt.unwrap_or_else(|| "attachment".to_owned());
        return Some(json!({
            "type": "text",
            "text": format!("[Image: {label}]"),
        }));
    }

    // Rewrite explicit Redmine attachment download URLs when the matching file
    // has already been downloaded into Compasify.
    if let Some((att_id, fname)) = lookup_staged_attachment_url(&src, attachments_by_name, staged_attachments) {
        let attrs = node
            .as_object_mut()?
            .entry("attrs")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(obj) = attrs.as_object_mut() {
            obj.insert("src".to_owned(), Value::String(format!("/attachments/{att_id}")));
            if existing_alt.is_none() {
                obj.insert("alt".to_owned(), Value::String(fname));
            }
        }
    }

    Some(node)
}

fn lookup_relative_attachment(reference: &str, attachments_by_name: &HashMap<String, u64>) -> Option<(u64, String)> {
    if attachments_by_name.is_empty() {
        return None;
    }
    let base = basename_of(reference);
    if base.is_empty() {
        return None;
    }
    if let Some(&id) = attachments_by_name.get(&base.to_lowercase()) {
        return Some((id, base));
    }
    let decoded = percent_decode_lossy(&base);
    attachments_by_name
        .get(&decoded.to_lowercase())
        .copied()
        .map(|id| (id, decoded))
}

fn lookup_staged_attachment_url(
    src: &str,
    attachments_by_name: &HashMap<String, u64>,
    staged_attachments: &[StagedAttachment],
) -> Option<(u64, String)> {
    if attachments_by_name.is_empty() || staged_attachments.is_empty() {
        return None;
    }
    let cleaned = src.split(['?', '#']).next().unwrap_or(src);
    for att in staged_attachments {
        let matches_url = att
            .content_url
            .as_deref()
            .is_some_and(|u| u.split(['?', '#']).next().unwrap_or(u) == cleaned);
        let download_marker = format!("/attachments/download/{}/", att.id);
        let download_exact = format!("/attachments/download/{}", att.id);
        if matches_url || cleaned.contains(&download_marker) || cleaned.ends_with(&download_exact) {
            return lookup_relative_attachment(&att.filename, attachments_by_name);
        }
    }
    None
}

fn basename_of(path: &str) -> String {
    let without_query = path.split(['?', '#']).next().unwrap_or(path).trim();
    without_query
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(without_query)
        .trim()
        .to_owned()
}

fn percent_decode_lossy(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Converts the common Redmine Textile subset into Markdown so it can flow
/// through `tiptap::markdown_to_doc_with_options`, attachment rewriting, and
/// `sanitize_doc_for_page` without extra dependencies.
pub fn textile_to_markdown(input: &str) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut in_pre = false;
    let mut in_bc_extended = false;
    let mut in_bq_extended = false;
    let mut in_table = false;
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if in_pre {
            if let Some(before) = strip_closing_pre(line) {
                if !before.is_empty() {
                    out.push(before.to_owned());
                }
                out.push("```".to_owned());
                in_pre = false;
            } else {
                out.push(line.to_owned());
            }
            i += 1;
            continue;
        }

        if let Some((lang, rest)) = strip_opening_pre(trimmed) {
            close_table(&mut in_table);
            if in_bc_extended {
                out.push("```".to_owned());
                in_bc_extended = false;
            }
            in_bq_extended = false;
            if let Some(before) = strip_closing_pre(rest) {
                out.push(format!("```{lang}"));
                out.push(before.to_owned());
                out.push("```".to_owned());
            } else {
                out.push(format!("```{lang}"));
                if !rest.is_empty() {
                    out.push(rest.to_owned());
                }
                in_pre = true;
            }
            i += 1;
            continue;
        }

        if in_bc_extended {
            if is_explicit_textile_block_start(trimmed) {
                out.push("```".to_owned());
                in_bc_extended = false;
            } else {
                out.push(line.to_owned());
                i += 1;
                continue;
            }
        }

        if in_bq_extended {
            if is_explicit_textile_block_start(trimmed) {
                in_bq_extended = false;
            } else {
                if trimmed.is_empty() {
                    out.push(">".to_owned());
                } else {
                    out.push(format!("> {}", convert_textile_inline(line)));
                }
                i += 1;
                continue;
            }
        }

        if let Some((extended, rest)) = parse_textile_block_prefix(trimmed, "bc") {
            close_table(&mut in_table);
            out.push("```".to_owned());
            if !rest.is_empty() {
                out.push(rest.to_owned());
            }
            if extended {
                in_bc_extended = true;
                i += 1;
            } else {
                i += 1;
                while i < lines.len() && !lines[i].trim().is_empty() {
                    out.push(lines[i].to_owned());
                    i += 1;
                }
                out.push("```".to_owned());
            }
            continue;
        }

        if let Some((extended, rest)) = parse_textile_block_prefix(trimmed, "bq") {
            close_table(&mut in_table);
            out.push(format!("> {}", convert_textile_inline(rest)));
            if extended {
                in_bq_extended = true;
                i += 1;
            } else {
                i += 1;
                while i < lines.len() && !lines[i].trim().is_empty() {
                    out.push(format!("> {}", convert_textile_inline(lines[i])));
                    i += 1;
                }
            }
            continue;
        }

        if let Some((level, rest)) = parse_textile_heading(trimmed) {
            close_table(&mut in_table);
            out.push(format!("{} {}", "#".repeat(level), convert_textile_inline(rest)));
            i += 1;
            continue;
        }

        if let Some((_, rest)) = parse_textile_block_prefix(trimmed, "p") {
            close_table(&mut in_table);
            out.push(convert_textile_inline(rest));
            i += 1;
            continue;
        }

        if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() >= 2 {
            let cells: Vec<&str> = trimmed[1..trimmed.len() - 1].split('|').collect();
            let mut rendered_cells = Vec::with_capacity(cells.len());
            for cell in &cells {
                let cleaned = strip_textile_table_cell_prefix(cell.trim());
                rendered_cells.push(convert_textile_inline(cleaned));
            }
            out.push(format!("| {} |", rendered_cells.join(" | ")));
            if !in_table {
                let sep = vec!["---"; rendered_cells.len()].join(" | ");
                out.push(format!("| {sep} |"));
                in_table = true;
            }
            i += 1;
            continue;
        }
        close_table(&mut in_table);

        if let Some(rest) = parse_textile_list_item(line, b'*') {
            let (depth, body) = rest;
            let indent = "  ".repeat(depth.saturating_sub(1).min(5));
            out.push(format!("{indent}- {}", convert_textile_inline(body)));
            i += 1;
            continue;
        }

        if let Some((depth, body)) = parse_textile_list_item(line, b'#') {
            let indent = "   ".repeat(depth.saturating_sub(1).min(5));
            out.push(format!("{indent}1. {}", convert_textile_inline(body)));
            i += 1;
            continue;
        }

        out.push(convert_textile_inline(line));
        i += 1;
    }

    if in_pre || in_bc_extended {
        out.push("```".to_owned());
    }
    out.join("\n")
}

const fn close_table(in_table: &mut bool) {
    *in_table = false;
}

fn is_explicit_textile_block_start(trimmed: &str) -> bool {
    parse_textile_heading(trimmed).is_some()
        || parse_textile_block_prefix(trimmed, "p").is_some()
        || parse_textile_block_prefix(trimmed, "bc").is_some()
        || parse_textile_block_prefix(trimmed, "bq").is_some()
        || parse_textile_block_prefix(trimmed, "pre").is_some()
}

fn parse_textile_heading(trimmed: &str) -> Option<(usize, &str)> {
    let bytes = trimmed.as_bytes();
    if bytes.len() < 4 || bytes[0] != b'h' || !(b'1'..=b'6').contains(&bytes[1]) {
        return None;
    }
    let level = (bytes[1] - b'0') as usize;
    let (_, rest) = parse_textile_block_tail(&trimmed[2..])?;
    Some((level, rest))
}

fn parse_textile_block_prefix<'a>(trimmed: &'a str, tag: &str) -> Option<(bool, &'a str)> {
    let after = trimmed.strip_prefix(tag)?;
    parse_textile_block_tail(after)
}

fn parse_textile_block_tail(after: &str) -> Option<(bool, &str)> {
    let bytes = after.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'.' => {
                if bytes.get(i + 1) == Some(&b'.') {
                    let rest = &after[i + 2..];
                    return if rest.is_empty() || rest.starts_with(' ') {
                        Some((true, rest.trim_start_matches(' ')))
                    } else {
                        None
                    };
                }
                let rest = &after[i + 1..];
                return if rest.is_empty() || rest.starts_with(' ') {
                    Some((false, rest.trim_start_matches(' ')))
                } else {
                    None
                };
            }
            b'(' => {
                let close = after[i + 1..].find(')')?;
                i += close + 2;
            }
            b'{' => {
                let close = after[i + 1..].find('}')?;
                i += close + 2;
            }
            b'[' => {
                let close = after[i + 1..].find(']')?;
                i += close + 2;
            }
            b'<' | b'>' | b'=' | b'~' | b'^' => i += 1,
            _ => return None,
        }
    }
    None
}

fn parse_textile_list_item(line: &str, marker: u8) -> Option<(usize, &str)> {
    let trimmed = line.trim_start();
    let depth = trimmed.bytes().take_while(|&b| b == marker).count();
    if depth == 0 {
        return None;
    }
    let after = &trimmed[depth..];
    after.strip_prefix(' ').map(|body| (depth, body))
}

fn strip_textile_table_cell_prefix(cell: &str) -> &str {
    let bytes = cell.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'_' | b'<' | b'>' | b'=' | b'^' | b'~' => i += 1,
            b'\\' | b'/' => {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            b'{' => {
                let Some(close) = cell[i + 1..].find('}') else {
                    break;
                };
                i += close + 2;
            }
            b'.' if i > 0 => {
                return cell[i + 1..].trim_start();
            }
            _ => break,
        }
    }
    cell
}

fn strip_opening_pre(trimmed: &str) -> Option<(&str, &str)> {
    let lower_prefix = trimmed.get(..4)?;
    if !lower_prefix.eq_ignore_ascii_case("<pre") {
        return None;
    }
    let close_pre = trimmed.find('>')?;
    let after_pre = &trimmed[close_pre + 1..];
    if after_pre.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("<code")) {
        let close_code = after_pre.find('>')?;
        let code_tag = &after_pre[..close_code];
        let lang = extract_html_class(code_tag)
            .filter(|l| {
                l.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'.'))
            })
            .unwrap_or("");
        return Some((lang, &after_pre[close_code + 1..]));
    }
    Some(("", after_pre))
}

fn strip_closing_pre(line: &str) -> Option<&str> {
    let lower = line.to_ascii_lowercase();
    if let Some(pos) = lower.find("</code></pre>") {
        return Some(&line[..pos]);
    }
    if let Some(pos) = lower.find("</pre>") {
        let before = &line[..pos];
        let trimmed_before = before.trim_end();
        if trimmed_before.len() >= 7
            && trimmed_before
                .get(trimmed_before.len() - 7..)
                .is_some_and(|s| s.eq_ignore_ascii_case("</code>"))
        {
            return Some(&trimmed_before[..trimmed_before.len() - 7]);
        }
        return Some(before);
    }
    None
}

fn extract_html_class(tag: &str) -> Option<&str> {
    let lower = tag.to_ascii_lowercase();
    let idx = lower.find("class=")?;
    let rest = &tag[idx + 6..];
    let quote = rest.as_bytes().first().copied()?;
    if quote == b'"' || quote == b'\'' {
        let end = rest[1..].find(quote as char)?;
        Some(rest[1..1 + end].trim())
    } else {
        Some(rest.split_whitespace().next()?.trim())
    }
}

fn convert_textile_inline(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 16);
    let mut pos = 0;
    while pos < line.len() {
        let rest = &line[pos..];
        let prev = line[..pos].chars().next_back();

        if rest.get(..11).is_some_and(|s| s.eq_ignore_ascii_case("<notextile>"))
            && let Some(end) = rest.to_ascii_lowercase().find("</notextile>")
        {
            out.push_str(&rest[11..end]);
            pos += end + 12;
            continue;
        }

        if let Some(after) = rest.strip_prefix('@')
            && prev.is_none_or(|c| !c.is_alphanumeric())
            && let Some(end) = after.find('@')
            && end > 0
        {
            let inner = &after[..end];
            if !inner.starts_with(char::is_whitespace) && !inner.ends_with(char::is_whitespace) {
                out.push('`');
                out.push_str(inner);
                out.push('`');
                pos += end + 2;
                continue;
            }
        }

        if let Some((consumed, md_img)) = parse_textile_image(rest) {
            out.push_str(&md_img);
            pos += consumed;
            continue;
        }

        if let Some((consumed, md_link)) = parse_textile_link(rest) {
            out.push_str(&md_link);
            pos += consumed;
            continue;
        }

        let mut matched_span = false;
        for (marker, open_md, close_md) in [('*', "**", "**"), ('_', "*", "*"), ('-', "~~", "~~")] {
            if let Some((consumed, inner)) = parse_bounded_inline(rest, prev, marker) {
                out.push_str(open_md);
                out.push_str(&convert_textile_inline(inner));
                out.push_str(close_md);
                pos += consumed;
                matched_span = true;
                break;
            }
        }
        if matched_span {
            continue;
        }

        let ch = rest.chars().next().unwrap();
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

fn parse_bounded_inline(rest: &str, prev: Option<char>, marker: char) -> Option<(usize, &str)> {
    if !rest.starts_with(marker) {
        return None;
    }
    if prev.is_some_and(|c| c.is_alphanumeric() || c == marker) {
        return None;
    }
    let after = &rest[marker.len_utf8()..];
    if after.is_empty() || after.starts_with(char::is_whitespace) || after.starts_with(marker) {
        return None;
    }
    for (idx, ch) in after.char_indices() {
        if ch != marker {
            continue;
        }
        let inner = &after[..idx];
        if inner.is_empty() || inner.ends_with(char::is_whitespace) {
            continue;
        }
        let next = after[idx + marker.len_utf8()..].chars().next();
        if next.is_some_and(|c| c.is_alphanumeric() || c == marker) {
            continue;
        }
        return Some((marker.len_utf8() + idx + marker.len_utf8(), inner));
    }
    None
}

fn parse_textile_image(rest: &str) -> Option<(usize, String)> {
    let after = rest.strip_prefix('!')?;
    if after.starts_with('[') || after.starts_with(char::is_whitespace) {
        return None;
    }
    let mut i = 0;
    let bytes = after.as_bytes();
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                let close = after[i + 1..].find('}')?;
                i += close + 2;
            }
            b'(' => {
                let close = after[i + 1..].find(')')?;
                let next_idx = i + close + 2;
                if after
                    .get(next_idx..)
                    .is_some_and(|s| !s.is_empty() && !s.starts_with('!'))
                {
                    i = next_idx;
                } else {
                    break;
                }
            }
            b'<' | b'>' | b'=' => i += 1,
            _ => break,
        }
    }
    let body = &after[i..];
    let end = body.find('!')?;
    if end == 0 {
        return None;
    }
    let spec = &body[..end];
    if spec.contains(char::is_whitespace) && !spec.contains('(') {
        return None;
    }
    let (target, alt) = if spec.ends_with(')')
        && let Some(open) = spec.rfind('(')
        && open > 0
    {
        (&spec[..open], &spec[open + 1..spec.len() - 1])
    } else {
        (spec, "")
    };
    if target.contains(char::is_whitespace) || !looks_like_image_ref(target) {
        return None;
    }
    let consumed = 1 + i + end + 1;
    Some((consumed, format!("![{alt}]({target})")))
}

fn contains_textile_image(line: &str) -> bool {
    for (idx, ch) in line.char_indices() {
        if ch == '!' && parse_textile_image(&line[idx..]).is_some() {
            return true;
        }
    }
    false
}

fn looks_like_image_ref(target: &str) -> bool {
    let lower = target.split(['?', '#']).next().unwrap_or(target).to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with('/') {
        return true;
    }
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp", ".ico"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn parse_textile_link(rest: &str) -> Option<(usize, String)> {
    let after = rest.strip_prefix('"')?;
    let (label, tail) = after.split_once("\":")?;
    if label.is_empty() || tail.is_empty() {
        return None;
    }
    let raw_target = tail.split(char::is_whitespace).next()?;
    let target = raw_target.trim_end_matches(['.', ',', ';', ':']);
    if !(target.starts_with("http://")
        || target.starts_with("https://")
        || target.starts_with('/')
        || target.starts_with('#'))
    {
        return None;
    }
    let consumed = 1 + label.len() + 2 + target.len();
    Some((consumed, format!("[{label}]({target})")))
}

fn has_paired_marker(text: &str, marker: &str) -> bool {
    let Some((_, rest)) = text.split_once(marker) else {
        return false;
    };
    let Some((inner, _)) = rest.split_once(marker) else {
        return false;
    };
    let trimmed = inner.trim();
    !trimmed.is_empty() && !trimmed.contains('\n')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn staged_att(id: i64, filename: &str, url: &str) -> StagedAttachment {
        StagedAttachment {
            id,
            filename: filename.to_owned(),
            filesize: Some(128),
            content_type: Some("image/jpeg".to_owned()),
            content_url: Some(url.to_owned()),
            author: None,
            created_on: None,
        }
    }

    #[test]
    fn markdown_converts_formatting_hard_breaks_and_resolves_inline_images() {
        let raw = "![](mobile_otp_err.jpg)\n\n**Môi trường:**\n- Nền tảng: **Themis** (`OTP`)\n\n---\n\n> **Lỗi xung đột**\nDòng 1\nDòng 2\n";
        let unresolved = to_issue_doc(raw, TextFormatting::Markdown, &HashMap::new(), &[]);
        let unresolved_str = unresolved.to_string();
        assert!(!unresolved_str.contains("compasify-import://"));
        assert!(unresolved_str.contains("[Image: mobile_otp_err.jpg]"));
        assert!(unresolved_str.contains("\"type\":\"bold\""));
        assert!(unresolved_str.contains("\"type\":\"code\""));
        assert!(unresolved_str.contains("\"type\":\"bulletList\""));
        assert!(unresolved_str.contains("\"type\":\"horizontalRule\""));
        assert!(unresolved_str.contains("\"type\":\"blockquote\""));
        assert!(unresolved_str.contains("\"type\":\"hardBreak\""));

        let attachments = build_attachment_map(&[(42, "mobile_otp_err.jpg".to_owned())]);
        let resolved = to_issue_doc(raw, TextFormatting::Markdown, &attachments, &[]);
        let first_block = &resolved["content"][0];
        assert_eq!(first_block["type"], "image");
        assert_eq!(first_block["attrs"]["src"], "/attachments/42");
        assert_eq!(first_block["attrs"]["alt"], "mobile_otp_err.jpg");
    }

    #[test]
    fn markdown_rewrites_url_encoded_and_full_redmine_attachment_urls() {
        let attachments = build_attachment_map(&[(99, "ảnh lỗi 1.png".to_owned()), (7, "shot.jpg".to_owned())]);
        let staged = vec![staged_att(
            55,
            "shot.jpg",
            "https://redmine.example.com/attachments/download/55/shot.jpg",
        )];
        let raw = "![](%E1%BA%A3nh%20l%E1%BB%97i%201.png)\n\n![](https://redmine.example.com/attachments/download/55/shot.jpg)\n\n[[WikiPage]]";
        let doc = to_issue_doc(raw, TextFormatting::Markdown, &attachments, &staged);
        assert_eq!(doc["content"][0]["attrs"]["src"], "/attachments/99");
        assert_eq!(doc["content"][1]["attrs"]["src"], "/attachments/7");
        assert!(!doc.to_string().contains("compasify-import://"));
        assert!(tiptap::extract_text(&doc).contains("WikiPage"));
    }

    #[test]
    fn textile_converts_blocks_inline_marks_tables_and_preserves_snake_case() {
        let raw = "h2. Tiêu đề\n\nKiểm tra *đậm*, _nghiêng_, -gạch-, @foo_bar@, biến user_name_id.\n\n* Mục 1\n** Mục 1.1\n# Bước 1\n\n|_. Cột A |_. Cột B |\n| 1 | 2 |\n\n<pre><code class=\"rust\">let x = 1;</code></pre>\n\n!{width:50%}screen.png(Ảnh 1)!\nXem \"tài liệu\":https://example.com/docs.";
        let attachments = build_attachment_map(&[(12, "screen.png".to_owned())]);
        let doc = to_issue_doc(raw, TextFormatting::Textile, &attachments, &[]);
        let s = doc.to_string();
        assert!(s.contains("\"type\":\"heading\""));
        assert!(s.contains("\"type\":\"bold\""));
        assert!(s.contains("\"type\":\"italic\""));
        assert!(s.contains("\"type\":\"strike\""));
        assert!(s.contains("\"type\":\"codeBlock\""));
        assert!(s.contains("\"type\":\"table\""));
        assert!(s.contains("user_name_id"));
        assert!(s.contains("/attachments/12"));
        assert!(s.contains("https://example.com/docs"));
        assert!(!s.contains("compasify-import://"));
    }

    #[test]
    fn markdown_understands_textile_habits_but_leaves_code_alone() {
        let raw = "h3. 1. Mô tả lỗi\nNội dung\n!shot-1.png!\n!shot-2.png!\n** Các bước:\nMở app `!raw.png!`\n```\nh3. code\n!code.png!\n```\n**đậm** xong! rồi!";
        let attachments = build_attachment_map(&[(5, "shot-1.png".to_owned()), (6, "shot-2.png".to_owned())]);
        let doc = to_issue_doc(raw, TextFormatting::Markdown, &attachments, &[]);
        let all = doc.to_string();
        assert_eq!(doc["content"][0]["type"], "heading");
        assert_eq!(doc["content"][0]["attrs"]["level"], 3);
        assert!(
            all.contains("/attachments/5") && all.contains("/attachments/6"),
            "{all}"
        );
        assert!(all.contains("\"type\":\"bulletList\""), "{all}");
        assert!(all.contains("h3. code\\n!code.png!"), "{all}");
        assert!(all.contains("!raw.png!"), "{all}");
        assert!(tiptap::extract_text(&doc).contains("đậm xong! rồi!"), "{all}");

        // A comment that an earlier import stored literally is still recognised.
        assert!(plain_text_variants("h3. Kết quả", &HashMap::new(), &[]).contains("h3. Kết quả"));
        let mixed = "h3. **Kết quả**\n!shot-1.png!";
        assert!(plain_text_variants(mixed, &HashMap::new(), &[]).contains("h3. Kết quả\n!shot-1.png!"));
    }

    #[test]
    fn plain_text_keeps_literal_markers() {
        let doc = to_issue_doc("**keep**", TextFormatting::PlainText, &HashMap::new(), &[]);
        assert_eq!(tiptap::extract_text(&doc), "**keep**");
        assert!(!doc.to_string().contains("\"type\":\"bold\""));
    }

    #[test]
    fn detects_textile_vs_markdown() {
        let make = |desc: &str| StagedIssue {
            description: Some(desc.into()),
            has_detail: true,
            ..Default::default()
        };
        assert_eq!(
            detect_text_formatting(&[make("h1. Title\n\n!shot.png!\n<pre>x</pre>")]),
            TextFormatting::Textile
        );
        assert_eq!(
            detect_text_formatting(&[make("**Môi trường:**\n- Item\n![](shot.png)")]),
            TextFormatting::Markdown
        );
    }
}
