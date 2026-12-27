use serde::Serialize;
use serde_json::Value;

use crate::tiptap;

const MAX_LCS_CELLS: usize = 160_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiffInlineSegment {
    pub kind: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiffBlock {
    pub kind: String,
    pub node_type: String,
    pub old_text: Option<String>,
    pub new_text: Option<String>,
    pub inline_diff: Vec<DiffInlineSegment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VersionDiffResult {
    pub title_changed: bool,
    pub old_title: String,
    pub new_title: String,
    pub blocks: Vec<DiffBlock>,
    pub added_count: usize,
    pub removed_count: usize,
    pub modified_count: usize,
    pub unchanged_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DocBlock {
    node_type: String,
    signature: String,
    text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RawOp {
    Unchanged(usize, usize),
    Removed(usize),
    Added(usize),
}

pub fn diff_documents(old_title: &str, old_doc: &Value, new_title: &str, new_doc: &Value) -> VersionDiffResult {
    let old_blocks = extract_blocks(old_doc);
    let new_blocks = extract_blocks(new_doc);
    let ops = diff_block_slices(&old_blocks, &new_blocks);
    let blocks = collapse_and_pair_ops(&old_blocks, &new_blocks, &ops);

    let mut added_count = 0usize;
    let mut removed_count = 0usize;
    let mut modified_count = 0usize;
    let mut unchanged_count = 0usize;

    for block in &blocks {
        match block.kind.as_str() {
            "added" => added_count += 1,
            "removed" => removed_count += 1,
            "modified" => modified_count += 1,
            _ => unchanged_count += 1,
        }
    }

    VersionDiffResult {
        title_changed: old_title != new_title,
        old_title: old_title.to_owned(),
        new_title: new_title.to_owned(),
        blocks,
        added_count,
        removed_count,
        modified_count,
        unchanged_count,
    }
}

fn extract_blocks(doc: &Value) -> Vec<DocBlock> {
    let Some(content) = doc.get("content").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(content.len());
    for node in content {
        if let Some(block) = node_to_block(node) {
            out.push(block);
        }
    }
    out
}

fn node_to_block(node: &Value) -> Option<DocBlock> {
    let node_type = node.get("type").and_then(Value::as_str)?.to_owned();
    let attrs = node.get("attrs");

    let (text, signature) = match node_type.as_str() {
        "paragraph" => {
            let text = inline_or_node_text(node);
            if text.is_empty() && !has_visual_inline(node) {
                return None;
            }
            (text.clone(), text)
        }
        "heading" => {
            let level = attrs
                .and_then(|a| a.get("level"))
                .and_then(Value::as_u64)
                .unwrap_or(1)
                .clamp(1, 6);
            let text = inline_or_node_text(node);
            let sig = format!("h{level}:{text}");
            (text, sig)
        }
        "horizontalRule" => ("---".to_owned(), "hr".to_owned()),
        "tocBlock" => ("[Table of Contents]".to_owned(), "toc".to_owned()),
        "image" => {
            let src = attrs.and_then(|a| a.get("src")).and_then(Value::as_str).unwrap_or("");
            let alt = attrs
                .and_then(|a| a.get("alt"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let label = match alt {
                Some(a) => format!("[Image: {a}]"),
                None => format!("[Image: {src}]"),
            };
            let sig = format!("img:{src}:{}", alt.unwrap_or(""));
            (label, sig)
        }
        "mediaEmbed" => {
            let name = attrs
                .and_then(|a| a.get("filename"))
                .and_then(Value::as_str)
                .unwrap_or("Attachment");
            let kind = attrs
                .and_then(|a| a.get("kind"))
                .and_then(Value::as_str)
                .unwrap_or("file");
            let src = attrs.and_then(|a| a.get("src")).and_then(Value::as_str).unwrap_or("");
            (format!("[{kind}: {name}]"), format!("media:{kind}:{name}:{src}"))
        }
        "issueEmbed" => {
            let key = attrs
                .and_then(|a| a.get("issue_key"))
                .and_then(Value::as_str)
                .unwrap_or("");
            (format!("[Issue: {key}]"), format!("issue:{key}"))
        }
        "pageEmbed" => {
            let pid = attrs
                .and_then(|a| a.get("page_id"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let title = attrs
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("Untitled");
            (format!("[Page: {title}]"), format!("page:{pid}:{title}"))
        }
        "smartLink" => {
            let title = attrs
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let url = attrs.and_then(|a| a.get("url")).and_then(Value::as_str).unwrap_or("");
            let display = title.unwrap_or(url).to_owned();
            (display, format!("link:{url}:{}", title.unwrap_or("")))
        }
        "codeBlock" => {
            let lang = attrs
                .and_then(|a| a.get("language"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let filename = attrs
                .and_then(|a| a.get("filename"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let code = tiptap::extract_text(node);
            let sig = format!("code:{lang}:{filename}:{code}");
            (code, sig)
        }
        "drawioBlock" => {
            let attr = |name| attrs.and_then(|a| a.get(name)).and_then(Value::as_str).unwrap_or("");
            let (title, xml) = (attr("title"), attr("xml"));
            (
                crate::drawio::searchable_text(title, xml),
                format!("drawio:{title}:{xml}"),
            )
        }
        "mermaidBlock" => {
            let code = attrs
                .and_then(|a| a.get("code"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            (code.to_owned(), format!("mermaid:{code}"))
        }
        "mathBlock" => {
            let latex = attrs
                .and_then(|a| a.get("latex"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            (latex.to_owned(), format!("math:{latex}"))
        }
        "bulletList" | "orderedList" | "taskList" => {
            let lines = format_list_lines(node, node_type.as_str(), 0);
            let text = lines.join("\n");
            (text.clone(), format!("{node_type}:{text}"))
        }
        "table" => {
            let text = format_table_text(node);
            (text.clone(), format!("table:{text}"))
        }
        "callout" => {
            let tone = attrs
                .and_then(|a| a.get("tone"))
                .and_then(Value::as_str)
                .unwrap_or("info");
            let body = tiptap::extract_text(node);
            (body.clone(), format!("callout:{tone}:{body}"))
        }
        "toggleBlock" => {
            let title = attrs.and_then(|a| a.get("title")).and_then(Value::as_str).unwrap_or("");
            let body = tiptap::extract_text(node);
            (body.clone(), format!("toggle:{title}:{body}"))
        }
        "tabsBlock" => {
            let mut parts = Vec::new();
            if let Some(panels) = node.get("content").and_then(Value::as_array) {
                for panel in panels {
                    let title = panel.pointer("/attrs/title").and_then(Value::as_str).unwrap_or("Tab");
                    let body = tiptap::extract_text(panel);
                    if body.is_empty() {
                        parts.push(format!("[{title}]"));
                    } else {
                        parts.push(format!("[{title}] {body}"));
                    }
                }
            }
            let text = parts.join("\n");
            (text.clone(), format!("tabs:{text}"))
        }
        "layoutColumns" => {
            let mut cols = Vec::new();
            if let Some(children) = node.get("content").and_then(Value::as_array) {
                for col in children {
                    let col_text = tiptap::extract_text(col);
                    if !col_text.is_empty() {
                        cols.push(col_text);
                    }
                }
            }
            let text = cols.join("\n---\n");
            (text.clone(), format!("columns:{text}"))
        }
        "excerpt" => {
            let name = attrs.and_then(|a| a.get("name")).and_then(Value::as_str).unwrap_or("");
            let body = tiptap::extract_text(node);
            (body.clone(), format!("excerpt:{name}:{body}"))
        }
        "excerptInclude" => {
            let pid = attrs
                .and_then(|a| a.get("page_id"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let name = attrs
                .and_then(|a| a.get("excerpt_name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let label = if name.is_empty() {
                format!("[Excerpt Include: #{pid}]")
            } else {
                format!("[Excerpt Include: #{pid} ({name})]")
            };
            (label.clone(), format!("excerptInclude:{pid}:{name}"))
        }
        "contentByLabel" => {
            let labels = attrs
                .and_then(|a| a.get("labels"))
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            let scope = attrs
                .and_then(|a| a.get("scope"))
                .and_then(Value::as_str)
                .unwrap_or("space");
            let text = format!("[Content by Label: {labels} ({scope})]");
            (text.clone(), format!("cbl:{labels}:{scope}"))
        }
        "pagePropertiesReport" => {
            let labels = attrs
                .and_then(|a| a.get("labels"))
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            let text = format!("[Page Properties Report: {labels}]");
            (text.clone(), format!("ppr:{labels}"))
        }
        "inlineTasksReport" => {
            let scope = attrs
                .and_then(|a| a.get("scope"))
                .and_then(Value::as_str)
                .unwrap_or("space");
            let status = attrs
                .and_then(|a| a.get("status"))
                .and_then(Value::as_str)
                .unwrap_or("pending");
            let text = format!("[Tasks Report: {scope} / {status}]");
            (text.clone(), format!("itr:{scope}:{status}"))
        }
        "jqlIssuesBlock" => {
            let label = attrs
                .and_then(|a| a.get("saved_filter_name").or_else(|| a.get("jql")))
                .and_then(Value::as_str)
                .unwrap_or("JQL Issues");
            let text = format!("[JQL Issues: {label}]");
            (text.clone(), format!("jql:{label}"))
        }
        "inlineDatabase" => {
            let db_id = attrs
                .and_then(|a| a.get("database_id"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let text = format!("[Database #{db_id}]");
            (text.clone(), format!("db:{db_id}"))
        }
        "syncedBlock" => {
            let gid = attrs
                .and_then(|a| a.get("sync_group_id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let body = tiptap::extract_text(node);
            let text = if body.is_empty() {
                format!("[Synced Block: {gid}]")
            } else {
                body.clone()
            };
            (text, format!("synced:{gid}:{body}"))
        }
        "openApiBlock" => {
            let title = attrs
                .and_then(|a| a.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("OpenAPI Spec");
            let source_type = attrs
                .and_then(|a| a.get("source_type"))
                .and_then(Value::as_str)
                .unwrap_or("inline");
            let text = format!("[OpenAPI: {title}]");
            (text, format!("openapi:{source_type}:{title}"))
        }
        "footnoteDefinition" => {
            let id = attrs.and_then(|a| a.get("id")).and_then(Value::as_str).unwrap_or("");
            let body = tiptap::extract_text(node);
            let text = format!("[^{id}]: {body}");
            (text.clone(), format!("fn:{id}:{body}"))
        }
        _ => {
            let text = tiptap::extract_text(node);
            (text.clone(), format!("{node_type}:{text}"))
        }
    };

    Some(DocBlock {
        node_type,
        signature,
        text,
    })
}

fn inline_or_node_text(node: &Value) -> String {
    let mut text = tiptap::extract_text(node);
    if text.is_empty() {
        // Fallback for paragraphs containing only anchor/image/etc.
        let mut tokens = Vec::new();
        collect_visual_tokens(node, &mut tokens);
        text = tokens.join(" ");
    }
    text
}

fn has_visual_inline(node: &Value) -> bool {
    let Some(children) = node.get("content").and_then(Value::as_array) else {
        return false;
    };
    children.iter().any(|c| {
        matches!(
            c.get("type").and_then(Value::as_str),
            Some("image" | "anchor" | "mention" | "statusBadge" | "dateInline" | "mathInline" | "footnoteReference")
        )
    })
}

fn collect_visual_tokens(node: &Value, tokens: &mut Vec<String>) {
    match node.get("type").and_then(Value::as_str) {
        Some("anchor") => {
            if let Some(id) = node.pointer("/attrs/id").and_then(Value::as_str) {
                tokens.push(format!("#{id}"));
            }
        }
        Some("image") => {
            let alt = node
                .pointer("/attrs/alt")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("image");
            tokens.push(format!("[Image: {alt}]"));
        }
        _ => {}
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_visual_tokens(child, tokens);
        }
    }
}

fn format_list_lines(list: &Value, list_type: &str, depth: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let indent = "  ".repeat(depth);
    let Some(items) = list.get("content").and_then(Value::as_array) else {
        return lines;
    };
    let start = list.pointer("/attrs/start").and_then(Value::as_u64).unwrap_or(1);

    for (idx, item) in items.iter().enumerate() {
        let prefix = match list_type {
            "orderedList" => format!("{}. ", start + idx as u64),
            "taskList" => {
                let checked = item.pointer("/attrs/checked").and_then(Value::as_bool).unwrap_or(false);
                if checked { "[x] " } else { "[ ] " }.to_owned()
            }
            _ => "• ".to_owned(),
        };

        let mut own_parts = Vec::new();
        let mut nested = Vec::new();
        if let Some(children) = item.get("content").and_then(Value::as_array) {
            for child in children {
                let child_type = child.get("type").and_then(Value::as_str).unwrap_or("");
                if matches!(child_type, "bulletList" | "orderedList" | "taskList") {
                    nested.extend(format_list_lines(child, child_type, depth + 1));
                } else {
                    let t = tiptap::extract_text(child);
                    if !t.is_empty() {
                        own_parts.push(t);
                    }
                }
            }
        }
        lines.push(format!("{indent}{prefix}{}", own_parts.join(" ")));
        lines.extend(nested);
    }
    lines
}

fn format_table_text(table: &Value) -> String {
    let Some(rows) = table.get("content").and_then(Value::as_array) else {
        return String::new();
    };
    let mut formatted_rows = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(cells) = row.get("content").and_then(Value::as_array) else {
            continue;
        };
        let cell_texts: Vec<String> = cells
            .iter()
            .map(|c| tiptap::extract_text(c).replace('\n', " "))
            .collect();
        formatted_rows.push(format!("| {} |", cell_texts.join(" | ")));
    }
    formatted_rows.join("\n")
}

fn diff_block_slices(old_blocks: &[DocBlock], new_blocks: &[DocBlock]) -> Vec<RawOp> {
    let mut prefix = 0usize;
    let min_len = old_blocks.len().min(new_blocks.len());
    while prefix < min_len && blocks_equal(&old_blocks[prefix], &new_blocks[prefix]) {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix < (old_blocks.len() - prefix).min(new_blocks.len() - prefix)
        && blocks_equal(
            &old_blocks[old_blocks.len() - 1 - suffix],
            &new_blocks[new_blocks.len() - 1 - suffix],
        )
    {
        suffix += 1;
    }

    let mut ops = Vec::with_capacity(old_blocks.len() + new_blocks.len());
    for i in 0..prefix {
        ops.push(RawOp::Unchanged(i, i));
    }

    let old_mid = &old_blocks[prefix..old_blocks.len() - suffix];
    let new_mid = &new_blocks[prefix..new_blocks.len() - suffix];

    if old_mid.is_empty() {
        for j in 0..new_mid.len() {
            ops.push(RawOp::Added(prefix + j));
        }
    } else if new_mid.is_empty() {
        for i in 0..old_mid.len() {
            ops.push(RawOp::Removed(prefix + i));
        }
    } else if old_mid.len() * new_mid.len() <= MAX_LCS_CELLS {
        let n = old_mid.len();
        let m = new_mid.len();
        let stride = m + 1;
        let mut dp = vec![0usize; (n + 1) * stride];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i * stride + j] = if blocks_equal(&old_mid[i], &new_mid[j]) {
                    1 + dp[(i + 1) * stride + (j + 1)]
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
                };
            }
        }
        let mut i = 0usize;
        let mut j = 0usize;
        while i < n && j < m {
            if blocks_equal(&old_mid[i], &new_mid[j]) {
                ops.push(RawOp::Unchanged(prefix + i, prefix + j));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
                ops.push(RawOp::Removed(prefix + i));
                i += 1;
            } else {
                ops.push(RawOp::Added(prefix + j));
                j += 1;
            }
        }
        while i < n {
            ops.push(RawOp::Removed(prefix + i));
            i += 1;
        }
        while j < m {
            ops.push(RawOp::Added(prefix + j));
            j += 1;
        }
    } else {
        for i in 0..old_mid.len() {
            ops.push(RawOp::Removed(prefix + i));
        }
        for j in 0..new_mid.len() {
            ops.push(RawOp::Added(prefix + j));
        }
    }

    for k in 0..suffix {
        let oi = old_blocks.len() - suffix + k;
        let ni = new_blocks.len() - suffix + k;
        ops.push(RawOp::Unchanged(oi, ni));
    }

    ops
}

fn blocks_equal(a: &DocBlock, b: &DocBlock) -> bool {
    a.node_type == b.node_type && a.signature == b.signature
}

fn collapse_and_pair_ops(old_blocks: &[DocBlock], new_blocks: &[DocBlock], ops: &[RawOp]) -> Vec<DiffBlock> {
    let mut out = Vec::new();
    let mut idx = 0usize;

    while idx < ops.len() {
        match ops[idx] {
            RawOp::Unchanged(oi, _ni) => {
                let b = &old_blocks[oi];
                out.push(DiffBlock {
                    kind: "unchanged".to_owned(),
                    node_type: b.node_type.clone(),
                    old_text: Some(b.text.clone()),
                    new_text: Some(b.text.clone()),
                    inline_diff: Vec::new(),
                });
                idx += 1;
            }
            RawOp::Removed(_) | RawOp::Added(_) => {
                let mut removed_indices = Vec::new();
                let mut added_indices = Vec::new();
                while idx < ops.len() {
                    match ops[idx] {
                        RawOp::Removed(oi) => {
                            removed_indices.push(oi);
                            idx += 1;
                        }
                        RawOp::Added(ni) => {
                            added_indices.push(ni);
                            idx += 1;
                        }
                        RawOp::Unchanged(_, _) => break,
                    }
                }

                let pair_len = removed_indices.len().min(added_indices.len());
                for p in 0..pair_len {
                    let old_b = &old_blocks[removed_indices[p]];
                    let new_b = &new_blocks[added_indices[p]];
                    if should_pair_as_modified(old_b, new_b) {
                        out.push(DiffBlock {
                            kind: "modified".to_owned(),
                            node_type: new_b.node_type.clone(),
                            old_text: Some(old_b.text.clone()),
                            new_text: Some(new_b.text.clone()),
                            inline_diff: compute_inline_diff(&old_b.text, &new_b.text),
                        });
                    } else {
                        out.push(DiffBlock {
                            kind: "removed".to_owned(),
                            node_type: old_b.node_type.clone(),
                            old_text: Some(old_b.text.clone()),
                            new_text: None,
                            inline_diff: Vec::new(),
                        });
                        out.push(DiffBlock {
                            kind: "added".to_owned(),
                            node_type: new_b.node_type.clone(),
                            old_text: None,
                            new_text: Some(new_b.text.clone()),
                            inline_diff: Vec::new(),
                        });
                    }
                }
                for &oi in &removed_indices[pair_len..] {
                    let old_b = &old_blocks[oi];
                    out.push(DiffBlock {
                        kind: "removed".to_owned(),
                        node_type: old_b.node_type.clone(),
                        old_text: Some(old_b.text.clone()),
                        new_text: None,
                        inline_diff: Vec::new(),
                    });
                }
                for &ni in &added_indices[pair_len..] {
                    let new_b = &new_blocks[ni];
                    out.push(DiffBlock {
                        kind: "added".to_owned(),
                        node_type: new_b.node_type.clone(),
                        old_text: None,
                        new_text: Some(new_b.text.clone()),
                        inline_diff: Vec::new(),
                    });
                }
            }
        }
    }

    out
}

fn should_pair_as_modified(old_b: &DocBlock, new_b: &DocBlock) -> bool {
    if old_b.node_type == new_b.node_type {
        return !matches!(old_b.node_type.as_str(), "horizontalRule" | "tocBlock");
    }
    let old_tokens = tokenize_words_only(&old_b.text);
    let new_tokens = tokenize_words_only(&new_b.text);
    if old_tokens.is_empty() || new_tokens.is_empty() {
        return false;
    }
    let shared = old_tokens.iter().filter(|t| new_tokens.contains(*t)).count();
    shared * 3 >= old_tokens.len().min(new_tokens.len())
}

fn tokenize_words_only(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|s| s.to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn compute_inline_diff(old_text: &str, new_text: &str) -> Vec<DiffInlineSegment> {
    if old_text == new_text {
        return if old_text.is_empty() {
            Vec::new()
        } else {
            vec![DiffInlineSegment {
                kind: "unchanged".to_owned(),
                text: old_text.to_owned(),
            }]
        };
    }

    let old_tokens = tokenize_inline(old_text);
    let new_tokens = tokenize_inline(new_text);

    let mut prefix = 0usize;
    let min_len = old_tokens.len().min(new_tokens.len());
    while prefix < min_len && old_tokens[prefix] == new_tokens[prefix] {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix < (old_tokens.len() - prefix).min(new_tokens.len() - prefix)
        && old_tokens[old_tokens.len() - 1 - suffix] == new_tokens[new_tokens.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let mut raw: Vec<(&'static str, &str)> = Vec::new();
    for tok in &old_tokens[..prefix] {
        raw.push(("unchanged", tok));
    }

    let old_mid = &old_tokens[prefix..old_tokens.len() - suffix];
    let new_mid = &new_tokens[prefix..new_tokens.len() - suffix];

    if old_mid.is_empty() {
        for tok in new_mid {
            raw.push(("added", tok));
        }
    } else if new_mid.is_empty() {
        for tok in old_mid {
            raw.push(("removed", tok));
        }
    } else if old_mid.len() * new_mid.len() <= MAX_LCS_CELLS {
        let n = old_mid.len();
        let m = new_mid.len();
        let stride = m + 1;
        let mut dp = vec![0usize; (n + 1) * stride];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i * stride + j] = if old_mid[i] == new_mid[j] {
                    1 + dp[(i + 1) * stride + (j + 1)]
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
                };
            }
        }
        let mut i = 0usize;
        let mut j = 0usize;
        while i < n && j < m {
            if old_mid[i] == new_mid[j] {
                raw.push(("unchanged", old_mid[i]));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
                raw.push(("removed", old_mid[i]));
                i += 1;
            } else {
                raw.push(("added", new_mid[j]));
                j += 1;
            }
        }
        while i < n {
            raw.push(("removed", old_mid[i]));
            i += 1;
        }
        while j < m {
            raw.push(("added", new_mid[j]));
            j += 1;
        }
    } else {
        for tok in old_mid {
            raw.push(("removed", tok));
        }
        for tok in new_mid {
            raw.push(("added", tok));
        }
    }

    for tok in &old_tokens[old_tokens.len() - suffix..] {
        raw.push(("unchanged", tok));
    }

    let mut merged: Vec<DiffInlineSegment> = Vec::new();
    for (kind, text) in raw {
        if text.is_empty() {
            continue;
        }
        if let Some(last) = merged.last_mut()
            && last.kind == kind
        {
            last.text.push_str(text);
        } else {
            merged.push(DiffInlineSegment {
                kind: kind.to_owned(),
                text: text.to_owned(),
            });
        }
    }
    merged
}

fn tokenize_inline(input: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut iter = input.char_indices().peekable();
    while let Some((start, ch)) = iter.next() {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' {
            let mut end = start + ch.len_utf8();
            while let Some(&(next_idx, next_ch)) = iter.peek() {
                if next_ch.is_alphanumeric() || next_ch == '_' || next_ch == '-' {
                    end = next_idx + next_ch.len_utf8();
                    iter.next();
                } else {
                    break;
                }
            }
            tokens.push(&input[start..end]);
        } else if ch.is_whitespace() {
            let mut end = start + ch.len_utf8();
            while let Some(&(next_idx, next_ch)) = iter.peek() {
                if next_ch.is_whitespace() {
                    end = next_idx + next_ch.len_utf8();
                    iter.next();
                } else {
                    break;
                }
            }
            tokens.push(&input[start..end]);
        } else {
            tokens.push(&input[start..start + ch.len_utf8()]);
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn p(text: &str) -> Value {
        json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] })
    }

    fn h(level: u8, text: &str) -> Value {
        json!({ "type": "heading", "attrs": { "level": level }, "content": [{ "type": "text", "text": text }] })
    }

    #[test]
    fn diffs_blocks_and_inline_words_including_vietnamese() {
        let old_doc = json!({
            "type": "doc",
            "content": [
                h(1, "Giới thiệu"),
                p("Hệ thống cũ hoạt động chậm."),
                p("Đoạn này bị xóa.")
            ]
        });
        let new_doc = json!({
            "type": "doc",
            "content": [
                h(1, "Giới thiệu"),
                p("Hệ thống mới hoạt động rất nhanh."),
                p("Đoạn này được thêm mới.")
            ]
        });

        let diff = diff_documents("Tài liệu v1", &old_doc, "Tài liệu v2", &new_doc);
        assert!(diff.title_changed);
        assert_eq!(diff.old_title, "Tài liệu v1");
        assert_eq!(diff.new_title, "Tài liệu v2");
        assert_eq!(diff.unchanged_count, 1);
        assert_eq!(diff.modified_count, 2);
        assert_eq!(diff.added_count, 0);
        assert_eq!(diff.removed_count, 0);

        let modified = &diff.blocks[1];
        assert_eq!(modified.kind, "modified");
        assert_eq!(modified.node_type, "paragraph");
        assert!(
            modified
                .inline_diff
                .iter()
                .any(|s| s.kind == "removed" && s.text.contains("cũ"))
        );
        assert!(
            modified
                .inline_diff
                .iter()
                .any(|s| s.kind == "added" && s.text.contains("mới"))
        );
    }

    #[test]
    fn handles_insertions_deletions_and_heading_level_changes() {
        let old_doc = json!({
            "type": "doc",
            "content": [
                h(2, "Overview"),
                p("First paragraph"),
                p("Removed paragraph")
            ]
        });
        let new_doc = json!({
            "type": "doc",
            "content": [
                h(1, "Overview"),
                p("First paragraph"),
                p("Added paragraph"),
                { "type": "codeBlock", "attrs": { "language": "rust" }, "content": [{ "type": "text", "text": "fn main() {}" }] }
            ]
        });

        let diff = diff_documents("Doc", &old_doc, "Doc", &new_doc);
        assert!(!diff.title_changed);
        assert_eq!(diff.blocks[0].kind, "modified");
        assert_eq!(diff.blocks[0].node_type, "heading");
        assert_eq!(diff.blocks[1].kind, "unchanged");
        assert_eq!(diff.blocks[2].kind, "modified");
        assert_eq!(diff.blocks[3].kind, "added");
        assert_eq!(diff.blocks[3].node_type, "codeBlock");
    }

    #[test]
    fn skips_empty_paragraph_noise_on_blank_document() {
        let empty = tiptap::empty_doc();
        let populated = json!({ "type": "doc", "content": [p("Hello world")] });
        let diff = diff_documents("Untitled", &empty, "Untitled", &populated);
        assert_eq!(diff.blocks.len(), 1);
        assert_eq!(diff.blocks[0].kind, "added");
        assert_eq!(diff.added_count, 1);
        assert_eq!(diff.removed_count, 0);
        assert_eq!(diff.modified_count, 0);
    }
}
