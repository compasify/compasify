use serde_json::{Value, json};
use xmlparser::{ElementEnd, Token, Tokenizer};

use crate::types::{ConfluenceImageRef, ConfluencePageLinkRef, ConvertedConfluenceDoc};

pub const MAX_XML_DEPTH: usize = 64;
pub const MAX_XML_NODES: usize = 100_000;

/// Converts Confluence Storage XHTML into TipTap ProseMirror JSON, clean sanitized HTML,
/// Markdown, plain text, and extracted image/attachment and page link references.
pub fn confluence_storage_to_doc(title: &str, storage_xhtml: &str, base_url: &str) -> ConvertedConfluenceDoc {
    let base_trimmed = base_url.trim().trim_end_matches('/');
    let mut image_refs = Vec::new();
    let mut page_links = Vec::new();
    let blocks = parse_storage_blocks(storage_xhtml, base_trimmed, &mut image_refs, &mut page_links);

    let tiptap_json = render_tiptap_doc(&blocks);
    let clean_html = render_clean_html(&blocks);
    let markdown = render_markdown(&blocks);
    let plain_text = render_plain_text(&blocks);

    ConvertedConfluenceDoc {
        title: title.to_owned(),
        tiptap_json,
        clean_html,
        markdown,
        plain_text,
        image_refs,
        page_links,
    }
}

/// Convenience helper returning only the TipTap ProseMirror JSON document for Confluence Storage XHTML.
pub fn storage_to_tiptap(storage_xhtml: &str, base_url: &str) -> Value {
    confluence_storage_to_doc("", storage_xhtml, base_url).tiptap_json
}

/// Converts a subset of Markdown into valid, XML-escaped Confluence Storage XHTML.
pub fn markdown_to_confluence_storage(markdown: &str) -> String {
    let normalized_md = markdown.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized_md.lines().collect();
    let mut out = String::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block: ```lang ... ```
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() {
                if lines[i].trim().starts_with("```") {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            let code_body = code_lines.join("\n").replace("]]>", "]]]]><![CDATA[>");
            out.push_str(r#"<ac:structured-macro ac:name="code">"#);
            if !lang.is_empty() {
                out.push_str(r#"<ac:parameter ac:name="language">"#);
                out.push_str(&escape_xml(lang));
                out.push_str("</ac:parameter>");
            }
            out.push_str("<ac:plain-text-body><![CDATA[");
            out.push_str(&code_body);
            out.push_str("]]></ac:plain-text-body></ac:structured-macro>");
            continue;
        }

        // Horizontal rule
        if matches!(trimmed, "---" | "***" | "___") {
            out.push_str("<hr />");
            i += 1;
            continue;
        }

        // ATX Headings (# .. ######)
        if let Some((level, heading_text)) = parse_atx_heading(trimmed) {
            out.push_str(&format!("<h{level}>"));
            out.push_str(&render_inline_markdown_to_xml(heading_text));
            out.push_str(&format!("</h{level}>"));
            i += 1;
            continue;
        }

        // Blockquote (> ...)
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            while i < lines.len() {
                let qt = lines[i].trim();
                if let Some(stripped) = qt.strip_prefix('>') {
                    quote_lines.push(stripped.trim_start());
                    i += 1;
                } else {
                    break;
                }
            }
            out.push_str("<blockquote><p>");
            out.push_str(&render_inline_markdown_to_xml(&quote_lines.join(" ")));
            out.push_str("</p></blockquote>");
            continue;
        }

        // Unordered list (- ... or * ...)
        if is_unordered_list_line(trimmed) {
            out.push_str("<ul>");
            while i < lines.len() {
                let lt = lines[i].trim();
                if let Some(item_text) = strip_unordered_list_prefix(lt) {
                    out.push_str("<li>");
                    out.push_str(&render_inline_markdown_to_xml(item_text));
                    out.push_str("</li>");
                    i += 1;
                } else {
                    break;
                }
            }
            out.push_str("</ul>");
            continue;
        }

        // Ordered list (1. ...)
        if strip_ordered_list_prefix(trimmed).is_some() {
            out.push_str("<ol>");
            while i < lines.len() {
                let lt = lines[i].trim();
                if let Some(item_text) = strip_ordered_list_prefix(lt) {
                    out.push_str("<li>");
                    out.push_str(&render_inline_markdown_to_xml(item_text));
                    out.push_str("</li>");
                    i += 1;
                } else {
                    break;
                }
            }
            out.push_str("</ol>");
            continue;
        }

        // Markdown table
        if trimmed.starts_with('|') && i + 1 < lines.len() && is_markdown_table_separator(lines[i + 1].trim()) {
            let header_cells = split_markdown_table_row(trimmed);
            i += 2; // skip header + separator
            out.push_str("<table><thead><tr>");
            for cell in &header_cells {
                out.push_str("<th>");
                out.push_str(&render_inline_markdown_to_xml(cell));
                out.push_str("</th>");
            }
            out.push_str("</tr></thead><tbody>");
            while i < lines.len() {
                let row_trimmed = lines[i].trim();
                if !row_trimmed.starts_with('|') {
                    break;
                }
                let cells = split_markdown_table_row(row_trimmed);
                out.push_str("<tr>");
                for cell in &cells {
                    out.push_str("<td>");
                    out.push_str(&render_inline_markdown_to_xml(cell));
                    out.push_str("</td>");
                }
                out.push_str("</tr>");
                i += 1;
            }
            out.push_str("</tbody></table>");
            continue;
        }

        // Paragraph: collect contiguous non-block lines
        let mut para_lines = Vec::new();
        while i < lines.len() {
            let pt = lines[i].trim();
            if pt.is_empty()
                || pt.starts_with("```")
                || matches!(pt, "---" | "***" | "___")
                || parse_atx_heading(pt).is_some()
                || pt.starts_with('>')
                || is_unordered_list_line(pt)
                || strip_ordered_list_prefix(pt).is_some()
            {
                break;
            }
            para_lines.push(pt);
            i += 1;
        }
        if !para_lines.is_empty() {
            out.push_str("<p>");
            out.push_str(&render_inline_markdown_to_xml(&para_lines.join(" ")));
            out.push_str("</p>");
        }
    }

    if out.is_empty() { "<p></p>".to_owned() } else { out }
}

// ---------------------------------------------------------------------------
// Markdown -> XML helpers
// ---------------------------------------------------------------------------

fn parse_atx_heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = &line[hashes..];
        if rest.starts_with(' ') || rest.starts_with('\t') {
            return Some((hashes as u8, rest.trim()));
        }
    }
    None
}

fn is_unordered_list_line(line: &str) -> bool {
    strip_unordered_list_prefix(line).is_some()
}

fn strip_unordered_list_prefix(line: &str) -> Option<&str> {
    line.strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("+ "))
        .map(str::trim)
}

fn strip_ordered_list_prefix(line: &str) -> Option<&str> {
    let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && line.len() > digits + 1 {
        let rest = &line[digits..];
        if let Some(after) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(after.trim());
        }
    }
    None
}

fn is_markdown_table_separator(line: &str) -> bool {
    if !line.starts_with('|') {
        return false;
    }
    let cells = split_markdown_table_row(line);
    !cells.is_empty()
        && cells
            .iter()
            .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' '))
}

fn split_markdown_table_row(line: &str) -> Vec<&str> {
    let inner = line.strip_prefix('|').unwrap_or(line);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner.split('|').map(str::trim).collect()
}

fn render_inline_markdown_to_xml(input: &str) -> String {
    let mut out = String::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Inline code: `...`
        if bytes[i] == b'`'
            && let Some(end) = input[i + 1..].find('`')
        {
            let code_text = &input[i + 1..i + 1 + end];
            out.push_str("<code>");
            out.push_str(&escape_xml(code_text));
            out.push_str("</code>");
            i = i + 1 + end + 1;
            continue;
        }

        // Link: [label](url)
        if bytes[i] == b'['
            && let Some(close_bracket) = input[i + 1..].find(']')
        {
            let after_bracket = i + 1 + close_bracket + 1;
            if after_bracket < bytes.len()
                && bytes[after_bracket] == b'('
                && let Some(close_paren) = input[after_bracket + 1..].find(')')
            {
                let label = &input[i + 1..i + 1 + close_bracket];
                let raw_url = input[after_bracket + 1..after_bracket + 1 + close_paren].trim();
                if let Some(safe_url) = sanitize_href(raw_url) {
                    out.push_str(r#"<a href=""#);
                    out.push_str(&escape_xml_attr(&safe_url));
                    out.push_str(r#"">"#);
                    out.push_str(&render_inline_markdown_to_xml(label));
                    out.push_str("</a>");
                } else {
                    out.push_str(&escape_xml(label));
                }
                i = after_bracket + 1 + close_paren + 1;
                continue;
            }
        }

        // Bold: **...**
        if input[i..].starts_with("**")
            && let Some(end) = input[i + 2..].find("**")
        {
            let inner = &input[i + 2..i + 2 + end];
            out.push_str("<strong>");
            out.push_str(&render_inline_markdown_to_xml(inner));
            out.push_str("</strong>");
            i = i + 2 + end + 2;
            continue;
        }

        // Strikethrough: ~~...~~
        if input[i..].starts_with("~~")
            && let Some(end) = input[i + 2..].find("~~")
        {
            let inner = &input[i + 2..i + 2 + end];
            out.push_str("<s>");
            out.push_str(&render_inline_markdown_to_xml(inner));
            out.push_str("</s>");
            i = i + 2 + end + 2;
            continue;
        }

        // Italic: *...*
        if bytes[i] == b'*'
            && !input[i..].starts_with("**")
            && let Some(end) = input[i + 1..].find('*')
            && end > 0
        {
            let inner = &input[i + 1..i + 1 + end];
            out.push_str("<em>");
            out.push_str(&render_inline_markdown_to_xml(inner));
            out.push_str("</em>");
            i = i + 1 + end + 1;
            continue;
        }

        // Regular UTF-8 char
        let ch = input[i..].chars().next().expect("valid utf8 boundary");
        push_xml_escaped_char(&mut out, ch);
        i += ch.len_utf8();
    }

    out
}

// ---------------------------------------------------------------------------
// Intermediate AST for Storage XHTML -> TipTap / HTML / Markdown / Plain Text
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum InlineMark {
    Bold,
    Italic,
    Strike,
    Code,
    Link { href: String, title: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum InlineNode {
    Text { text: String, marks: Vec<InlineMark> },
    HardBreak,
    Image { src: String, alt: Option<String> },
    StatusBadge { label: String, color: String },
    JiraIssue { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ListItem {
    blocks: Vec<BlockNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TaskItem {
    checked: bool,
    blocks: Vec<BlockNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TableCell {
    is_header: bool,
    blocks: Vec<BlockNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TableRow {
    cells: Vec<TableCell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum BlockNode {
    Heading {
        level: u8,
        inlines: Vec<InlineNode>,
    },
    Paragraph {
        inlines: Vec<InlineNode>,
    },
    Blockquote {
        blocks: Vec<BlockNode>,
    },
    Callout {
        kind: String,
        title: Option<String>,
        blocks: Vec<BlockNode>,
    },
    Toggle {
        title: String,
        open: bool,
        blocks: Vec<BlockNode>,
    },
    Toc,
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    BulletList {
        items: Vec<ListItem>,
    },
    OrderedList {
        items: Vec<ListItem>,
    },
    TaskList {
        items: Vec<TaskItem>,
    },
    Table {
        rows: Vec<TableRow>,
    },
    HorizontalRule,
}

// ---------------------------------------------------------------------------
// Storage XHTML Normalization + xmlparser Tree Builder
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct RawElement {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<RawNode>,
}

#[derive(Debug, Clone)]
enum RawNode {
    Element(RawElement),
    Text(String),
    Cdata(String),
}

impl RawElement {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

struct ParseContext<'a> {
    base_url: &'a str,
    image_refs: &'a mut Vec<ConfluenceImageRef>,
    page_links: &'a mut Vec<ConfluencePageLinkRef>,
}

fn parse_storage_blocks(
    storage_xhtml: &str,
    base_url: &str,
    image_refs: &mut Vec<ConfluenceImageRef>,
    page_links: &mut Vec<ConfluencePageLinkRef>,
) -> Vec<BlockNode> {
    let trimmed = storage_xhtml.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let normalized = normalize_storage_xhtml(trimmed);
    let wrapped = format!(
        r#"<confluence-root xmlns:ac="http://atlassian.com/content" xmlns:ri="http://atlassian.com/resource/identifier">{normalized}</confluence-root>"#
    );

    let mut stack: Vec<RawElement> = Vec::new();
    let mut current_tag: Option<String> = None;
    let mut current_attrs: Vec<(String, String)> = Vec::new();
    let mut had_error = false;
    let mut limit_exceeded = false;
    let mut node_count: usize = 0;

    for token_res in Tokenizer::from(wrapped.as_str()) {
        match token_res {
            Ok(Token::ElementStart { prefix, local, .. }) => {
                node_count += 1;
                if node_count > MAX_XML_NODES || stack.len() >= MAX_XML_DEPTH {
                    limit_exceeded = true;
                    break;
                }
                let tag = format_qname(prefix.as_str(), local.as_str());
                current_tag = Some(tag);
                current_attrs.clear();
            }
            Ok(Token::Attribute {
                prefix, local, value, ..
            }) => {
                let attr_name = format_qname(prefix.as_str(), local.as_str());
                current_attrs.push((attr_name, decode_entities(value.as_str())));
            }
            Ok(Token::ElementEnd { end, .. }) => match end {
                ElementEnd::Open => {
                    if let Some(tag) = current_tag.take() {
                        if stack.len() >= MAX_XML_DEPTH {
                            limit_exceeded = true;
                            break;
                        }
                        stack.push(RawElement {
                            tag,
                            attrs: std::mem::take(&mut current_attrs),
                            children: Vec::new(),
                        });
                    }
                }
                ElementEnd::Empty => {
                    if let Some(tag) = current_tag.take() {
                        let elem = RawElement {
                            tag,
                            attrs: std::mem::take(&mut current_attrs),
                            children: Vec::new(),
                        };
                        if let Some(parent) = stack.last_mut() {
                            parent.children.push(RawNode::Element(elem));
                        }
                    }
                }
                ElementEnd::Close(prefix, local) => {
                    let close_tag = format_qname(prefix.as_str(), local.as_str());
                    if let Some(pos) = stack.iter().rposition(|el| el.tag == close_tag) {
                        while stack.len() > pos {
                            let popped = stack.pop().expect("pos < stack.len()");
                            if let Some(parent) = stack.last_mut() {
                                parent.children.push(RawNode::Element(popped));
                            } else {
                                // Closed root element
                                let mut ctx = ParseContext {
                                    base_url,
                                    image_refs,
                                    page_links,
                                };
                                let mut blocks = Vec::new();
                                convert_children_to_blocks(&popped.children, 0, &mut ctx, &mut blocks);
                                return blocks;
                            }
                        }
                    }
                }
            },
            Ok(Token::Text { text }) => {
                node_count += 1;
                if node_count > MAX_XML_NODES {
                    limit_exceeded = true;
                    break;
                }
                if let Some(parent) = stack.last_mut() {
                    let decoded = decode_entities(text.as_str());
                    if !decoded.is_empty() {
                        parent.children.push(RawNode::Text(decoded));
                    }
                }
            }
            Ok(Token::Cdata { text, .. }) => {
                node_count += 1;
                if node_count > MAX_XML_NODES {
                    limit_exceeded = true;
                    break;
                }
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(RawNode::Cdata(text.as_str().to_owned()));
                }
            }
            Ok(_) => {}
            Err(_) => {
                had_error = true;
                break;
            }
        }
    }

    if limit_exceeded {
        return Vec::new();
    }

    // Unwind any remaining open elements gracefully
    while stack.len() > 1 {
        let popped = stack.pop().expect("len > 1");
        if let Some(parent) = stack.last_mut() {
            parent.children.push(RawNode::Element(popped));
        }
    }

    if let Some(root) = stack.pop() {
        let mut ctx = ParseContext {
            base_url,
            image_refs,
            page_links,
        };
        let mut blocks = Vec::new();
        convert_children_to_blocks(&root.children, 0, &mut ctx, &mut blocks);
        if !blocks.is_empty() || !had_error {
            return blocks;
        }
    }

    // Fallback if XML was severely malformed before any nodes closed
    let stripped = strip_tags_fallback(trimmed);
    if stripped.is_empty() {
        Vec::new()
    } else {
        vec![BlockNode::Paragraph {
            inlines: vec![InlineNode::Text {
                text: stripped,
                marks: Vec::new(),
            }],
        }]
    }
}

fn format_qname(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_ascii_lowercase()
    } else {
        format!("{}:{}", prefix.to_ascii_lowercase(), local.to_ascii_lowercase())
    }
}

/// Normalizes HTML void tags (`<br>`, `<hr>`, `<img>`, `<col>`, `<wbr>`) to self-closing XML tags
/// and escapes unescaped `&` characters outside `<![CDATA[...]]>`.
fn normalize_storage_xhtml(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 32);
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Preserve CDATA verbatim
        if input[i..].starts_with("<![CDATA[") {
            if let Some(end) = input[i + 9..].find("]]>") {
                let end_idx = i + 9 + end + 3;
                out.push_str(&input[i..end_idx]);
                i = end_idx;
                continue;
            } else {
                out.push_str(&input[i..]);
                break;
            }
        }

        // Preserve XML comments verbatim
        if input[i..].starts_with("<!--") {
            if let Some(end) = input[i + 4..].find("-->") {
                let end_idx = i + 4 + end + 3;
                out.push_str(&input[i..end_idx]);
                i = end_idx;
                continue;
            } else {
                out.push_str(&input[i..]);
                break;
            }
        }

        // Tag start
        if bytes[i] == b'<'
            && i + 1 < bytes.len()
            && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'/')
            && let Some(tag_end_rel) = find_tag_close(&input[i..])
        {
            let tag_slice = &input[i..i + tag_end_rel + 1];
            let is_closing = tag_slice.starts_with("</");
            let name = extract_tag_name(tag_slice);
            if is_closing && is_html_void_tag(&name) {
                // Drop stray </br>, </hr>, </img>
                i += tag_end_rel + 1;
                continue;
            }
            if !is_closing && is_html_void_tag(&name) && !tag_slice.ends_with("/>") {
                out.push_str(&tag_slice[..tag_slice.len() - 1]);
                out.push_str(" />");
            } else {
                out.push_str(tag_slice);
            }
            i += tag_end_rel + 1;
            continue;
        }

        // Ampersand outside entity
        if bytes[i] == b'&' {
            if let Some(entity_len) = valid_entity_prefix_len(&input[i..]) {
                out.push_str(&input[i..i + entity_len]);
                i += entity_len;
            } else {
                out.push_str("&amp;");
                i += 1;
            }
            continue;
        }

        let ch = input[i..].chars().next().expect("valid utf8 boundary");
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn find_tag_close(slice: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, b) in slice.bytes().enumerate() {
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => {
                if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    return Some(idx);
                }
            }
        }
    }
    None
}

fn extract_tag_name(tag_slice: &str) -> String {
    let trimmed = tag_slice
        .trim_start_matches('<')
        .trim_start_matches('/')
        .trim_end_matches('>')
        .trim_end_matches('/');
    trimmed
        .split(|c: char| c.is_whitespace())
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn is_html_void_tag(name: &str) -> bool {
    matches!(name, "br" | "hr" | "img" | "col" | "wbr" | "input" | "meta" | "link")
}

fn valid_entity_prefix_len(slice: &str) -> Option<usize> {
    let after_amp = slice.strip_prefix('&')?;
    let semi = after_amp.find(';')?;
    if semi == 0 || semi > 16 {
        return None;
    }
    let body = &after_amp[..semi];
    if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(1 + semi + 1);
        }
        return None;
    }
    if let Some(dec) = body.strip_prefix('#') {
        if !dec.is_empty() && dec.bytes().all(|b| b.is_ascii_digit()) {
            return Some(1 + semi + 1);
        }
        return None;
    }
    if body.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Some(1 + semi + 1);
    }
    None
}

fn decode_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(len) = valid_entity_prefix_len(&input[i..])
        {
            let entity = &input[i + 1..i + len - 1];
            if let Some(decoded) = decode_single_entity(entity) {
                out.push_str(&decoded);
                i += len;
                continue;
            }
        }
        let ch = input[i..].chars().next().expect("valid utf8");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn decode_single_entity(name: &str) -> Option<String> {
    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        let cp = u32::from_str_radix(hex, 16).ok()?;
        let ch = char::from_u32(cp)?;
        return Some(if ch == '\u{00A0}' {
            " ".to_owned()
        } else {
            ch.to_string()
        });
    }
    if let Some(dec) = name.strip_prefix('#') {
        let cp = dec.parse::<u32>().ok()?;
        let ch = char::from_u32(cp)?;
        return Some(if ch == '\u{00A0}' {
            " ".to_owned()
        } else {
            ch.to_string()
        });
    }
    let mapped = match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" | "ensp" | "emsp" | "thinsp" => " ",
        "mdash" => "—",
        "ndash" => "–",
        "rsquo" => "’",
        "lsquo" => "‘",
        "rdquo" => "”",
        "ldquo" => "“",
        "hellip" => "…",
        "bull" => "•",
        "middot" => "·",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "times" => "×",
        "divide" => "÷",
        "plusmn" => "±",
        "deg" => "°",
        "sect" => "§",
        "para" => "¶",
        "rarr" => "→",
        "larr" => "←",
        "uarr" => "↑",
        "darr" => "↓",
        "laquo" => "«",
        "raquo" => "»",
        "frac12" => "½",
        "frac14" => "¼",
        "frac34" => "¾",
        _ => return None,
    };
    Some(mapped.to_owned())
}

fn strip_tags_fallback(raw: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------
// RawElement Tree -> BlockNode / InlineNode AST
// ---------------------------------------------------------------------------

fn convert_children_to_blocks(nodes: &[RawNode], depth: usize, ctx: &mut ParseContext<'_>, out: &mut Vec<BlockNode>) {
    if depth > MAX_XML_DEPTH {
        return;
    }
    let mut inline_buf: Vec<InlineNode> = Vec::new();
    let flush_inlines = |buf: &mut Vec<InlineNode>, blocks: &mut Vec<BlockNode>| {
        let trimmed = trim_edge_whitespace_inlines(std::mem::take(buf));
        if !trimmed.is_empty() {
            blocks.push(BlockNode::Paragraph { inlines: trimmed });
        }
    };

    for node in nodes {
        match node {
            RawNode::Text(t) | RawNode::Cdata(t) => {
                if !t.trim().is_empty() || !inline_buf.is_empty() {
                    push_normalized_text(&mut inline_buf, t, &[]);
                }
            }
            RawNode::Element(el) => {
                if is_ignored_tag(&el.tag) {
                    continue;
                }
                if is_inline_tag(&el.tag) || is_inline_macro(el) {
                    collect_inlines_from_element(el, depth + 1, &[], ctx, &mut inline_buf);
                } else {
                    flush_inlines(&mut inline_buf, out);
                    convert_block_element(el, depth + 1, ctx, out);
                }
            }
        }
    }
    flush_inlines(&mut inline_buf, out);
}

fn is_inline_macro(el: &RawElement) -> bool {
    if el.tag != "ac:structured-macro" {
        return false;
    }
    let macro_name = el
        .attr("ac:name")
        .or_else(|| el.attr("name"))
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(macro_name.as_str(), "status" | "jira")
}

fn is_ignored_tag(tag: &str) -> bool {
    matches!(tag, "script" | "style" | "iframe" | "object" | "embed" | "noscript")
}

fn is_inline_tag(tag: &str) -> bool {
    matches!(
        tag,
        "strong"
            | "b"
            | "em"
            | "i"
            | "u"
            | "s"
            | "del"
            | "strike"
            | "code"
            | "tt"
            | "kbd"
            | "a"
            | "span"
            | "sub"
            | "sup"
            | "br"
            | "img"
            | "ac:image"
            | "ac:link"
            | "ri:user"
    )
}

fn convert_block_element(el: &RawElement, depth: usize, ctx: &mut ParseContext<'_>, out: &mut Vec<BlockNode>) {
    if depth > MAX_XML_DEPTH {
        return;
    }
    match el.tag.as_str() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = el.tag[1..].parse::<u8>().unwrap_or(1).clamp(1, 6);
            let mut inlines = Vec::new();
            collect_inlines_from_children(&el.children, depth + 1, &[], ctx, &mut inlines);
            let inlines = trim_edge_whitespace_inlines(inlines);
            out.push(BlockNode::Heading { level, inlines });
        }
        "p" => {
            let mut inlines = Vec::new();
            collect_inlines_from_children(&el.children, depth + 1, &[], ctx, &mut inlines);
            let inlines = trim_edge_whitespace_inlines(inlines);
            out.push(BlockNode::Paragraph { inlines });
        }
        "hr" => {
            out.push(BlockNode::HorizontalRule);
        }
        "blockquote" => {
            let mut inner = Vec::new();
            convert_children_to_blocks(&el.children, depth + 1, ctx, &mut inner);
            if inner.is_empty() {
                inner.push(BlockNode::Paragraph { inlines: Vec::new() });
            }
            out.push(BlockNode::Blockquote { blocks: inner });
        }
        "pre" => {
            let code = collect_raw_text(&el.children);
            out.push(BlockNode::CodeBlock { language: None, code });
        }
        "ul" => {
            let items = collect_list_items(&el.children, depth + 1, ctx);
            if !items.is_empty() {
                out.push(BlockNode::BulletList { items });
            }
        }
        "ol" => {
            let items = collect_list_items(&el.children, depth + 1, ctx);
            if !items.is_empty() {
                out.push(BlockNode::OrderedList { items });
            }
        }
        "ac:task-list" => {
            let items = collect_task_items(&el.children, depth + 1, ctx);
            if !items.is_empty() {
                out.push(BlockNode::TaskList { items });
            }
        }
        "table" => {
            let rows = collect_table_rows(&el.children, depth + 1, ctx);
            if !rows.is_empty() {
                out.push(BlockNode::Table { rows });
            }
        }
        "ac:structured-macro" => {
            convert_structured_macro(el, depth + 1, ctx, out);
        }
        "div" | "section" | "article" | "header" | "footer" | "main" | "ac:layout" | "ac:layout-section"
        | "ac:layout-cell" | "ac:rich-text-body" => {
            convert_children_to_blocks(&el.children, depth + 1, ctx, out);
        }
        _ => {
            convert_children_to_blocks(&el.children, depth + 1, ctx, out);
        }
    }
}

fn convert_structured_macro(el: &RawElement, depth: usize, ctx: &mut ParseContext<'_>, out: &mut Vec<BlockNode>) {
    if depth > MAX_XML_DEPTH {
        return;
    }
    let macro_name = el
        .attr("ac:name")
        .or_else(|| el.attr("name"))
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut language: Option<String> = None;
    let mut title: Option<String> = None;
    let mut open_param: Option<bool> = None;
    let mut plain_body: Option<String> = None;
    let mut rich_body_nodes: Vec<RawNode> = Vec::new();

    for child in &el.children {
        if let RawNode::Element(cel) = child {
            match cel.tag.as_str() {
                "ac:parameter" => {
                    let pname = cel
                        .attr("ac:name")
                        .or_else(|| cel.attr("name"))
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let val = collect_raw_text(&cel.children).trim().to_owned();
                    if !val.is_empty() {
                        match pname.as_str() {
                            "language" | "lang" => language = Some(val),
                            "title" => title = Some(val),
                            "open" => open_param = Some(val.eq_ignore_ascii_case("true")),
                            _ => {}
                        }
                    }
                }
                "ac:plain-text-body" => {
                    plain_body = Some(collect_raw_text(&cel.children));
                }
                "ac:rich-text-body" => {
                    rich_body_nodes.extend(cel.children.clone());
                }
                _ => {}
            }
        }
    }

    match macro_name.as_str() {
        "code" | "noformat" => {
            let code = plain_body.unwrap_or_else(|| {
                let mut tmp = Vec::new();
                convert_children_to_blocks(&rich_body_nodes, depth + 1, ctx, &mut tmp);
                render_plain_text(&tmp)
            });
            out.push(BlockNode::CodeBlock { language, code });
        }
        "info" | "warning" | "note" | "tip" | "panel" => {
            let mut inner = Vec::new();
            if !rich_body_nodes.is_empty() {
                convert_children_to_blocks(&rich_body_nodes, depth + 1, ctx, &mut inner);
            } else if let Some(text) = plain_body {
                inner.push(BlockNode::Paragraph {
                    inlines: vec![InlineNode::Text {
                        text,
                        marks: Vec::new(),
                    }],
                });
            }
            if inner.is_empty() {
                inner.push(BlockNode::Paragraph { inlines: Vec::new() });
            }
            out.push(BlockNode::Callout {
                kind: macro_name,
                title,
                blocks: inner,
            });
        }
        "expand" => {
            let mut inner = Vec::new();
            if !rich_body_nodes.is_empty() {
                convert_children_to_blocks(&rich_body_nodes, depth + 1, ctx, &mut inner);
            } else if let Some(text) = plain_body {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    inner.push(BlockNode::Paragraph {
                        inlines: vec![InlineNode::Text {
                            text: trimmed.to_owned(),
                            marks: Vec::new(),
                        }],
                    });
                }
            }
            if inner.is_empty() {
                inner.push(BlockNode::Paragraph { inlines: Vec::new() });
            }
            out.push(BlockNode::Toggle {
                title: title.unwrap_or_else(|| "Click here to expand...".to_owned()),
                open: open_param.unwrap_or(false),
                blocks: inner,
            });
        }
        "toc" => {
            out.push(BlockNode::Toc);
        }
        _ => {
            if !rich_body_nodes.is_empty() {
                convert_children_to_blocks(&rich_body_nodes, depth + 1, ctx, out);
            } else if let Some(text) = plain_body {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    out.push(BlockNode::Paragraph {
                        inlines: vec![InlineNode::Text {
                            text: trimmed.to_owned(),
                            marks: Vec::new(),
                        }],
                    });
                }
            }
        }
    }
}

fn collect_list_items(nodes: &[RawNode], depth: usize, ctx: &mut ParseContext<'_>) -> Vec<ListItem> {
    if depth > MAX_XML_DEPTH {
        return Vec::new();
    }
    let mut items = Vec::new();
    for node in nodes {
        if let RawNode::Element(el) = node
            && el.tag == "li"
        {
            let mut blocks = Vec::new();
            convert_children_to_blocks(&el.children, depth + 1, ctx, &mut blocks);
            if blocks.is_empty() {
                blocks.push(BlockNode::Paragraph { inlines: Vec::new() });
            }
            items.push(ListItem { blocks });
        }
    }
    items
}

fn collect_task_items(nodes: &[RawNode], depth: usize, ctx: &mut ParseContext<'_>) -> Vec<TaskItem> {
    if depth > MAX_XML_DEPTH {
        return Vec::new();
    }
    let mut items = Vec::new();
    for node in nodes {
        if let RawNode::Element(el) = node
            && el.tag == "ac:task"
        {
            let mut checked = false;
            let mut body_nodes: Vec<RawNode> = Vec::new();
            for child in &el.children {
                if let RawNode::Element(cel) = child {
                    match cel.tag.as_str() {
                        "ac:task-status" => {
                            let status = collect_raw_text(&cel.children).trim().to_ascii_lowercase();
                            checked = status == "complete" || status == "completed" || status == "done";
                        }
                        "ac:task-body" => {
                            body_nodes.extend(cel.children.clone());
                        }
                        _ => {}
                    }
                }
            }
            let mut blocks = Vec::new();
            convert_children_to_blocks(&body_nodes, depth + 1, ctx, &mut blocks);
            if blocks.is_empty() {
                blocks.push(BlockNode::Paragraph { inlines: Vec::new() });
            }
            items.push(TaskItem { checked, blocks });
        }
    }
    items
}

fn collect_table_rows(nodes: &[RawNode], depth: usize, ctx: &mut ParseContext<'_>) -> Vec<TableRow> {
    if depth > MAX_XML_DEPTH {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for node in nodes {
        if let RawNode::Element(el) = node {
            match el.tag.as_str() {
                "thead" | "tbody" | "tfoot" => {
                    rows.extend(collect_table_rows(&el.children, depth + 1, ctx));
                }
                "tr" => {
                    let mut cells = Vec::new();
                    for cell_node in &el.children {
                        if let RawNode::Element(cel) = cell_node
                            && matches!(cel.tag.as_str(), "th" | "td")
                        {
                            let is_header = cel.tag == "th";
                            let mut blocks = Vec::new();
                            convert_children_to_blocks(&cel.children, depth + 1, ctx, &mut blocks);
                            if blocks.is_empty() {
                                blocks.push(BlockNode::Paragraph { inlines: Vec::new() });
                            }
                            cells.push(TableCell { is_header, blocks });
                        }
                    }
                    if !cells.is_empty() {
                        rows.push(TableRow { cells });
                    }
                }
                _ => {}
            }
        }
    }
    rows
}

fn collect_inlines_from_children(
    nodes: &[RawNode],
    depth: usize,
    marks: &[InlineMark],
    ctx: &mut ParseContext<'_>,
    out: &mut Vec<InlineNode>,
) {
    if depth > MAX_XML_DEPTH {
        return;
    }
    for node in nodes {
        match node {
            RawNode::Text(t) | RawNode::Cdata(t) => push_normalized_text(out, t, marks),
            RawNode::Element(el) => {
                if !is_ignored_tag(&el.tag) {
                    collect_inlines_from_element(el, depth + 1, marks, ctx, out);
                }
            }
        }
    }
}

fn collect_inlines_from_element(
    el: &RawElement,
    depth: usize,
    marks: &[InlineMark],
    ctx: &mut ParseContext<'_>,
    out: &mut Vec<InlineNode>,
) {
    if depth > MAX_XML_DEPTH {
        return;
    }
    match el.tag.as_str() {
        "br" => out.push(InlineNode::HardBreak),
        "strong" | "b" => {
            let next = push_mark(marks, InlineMark::Bold);
            collect_inlines_from_children(&el.children, depth + 1, &next, ctx, out);
        }
        "em" | "i" => {
            let next = push_mark(marks, InlineMark::Italic);
            collect_inlines_from_children(&el.children, depth + 1, &next, ctx, out);
        }
        "s" | "del" | "strike" => {
            let next = push_mark(marks, InlineMark::Strike);
            collect_inlines_from_children(&el.children, depth + 1, &next, ctx, out);
        }
        "code" | "tt" | "kbd" => {
            let next = push_mark(marks, InlineMark::Code);
            collect_inlines_from_children(&el.children, depth + 1, &next, ctx, out);
        }
        "a" => {
            let raw_href = el.attr("href").unwrap_or("").trim();
            if let Some(safe_href) = resolve_safe_url(ctx.base_url, raw_href) {
                let title = el.attr("title").map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
                let next = push_mark(marks, InlineMark::Link { href: safe_href, title });
                collect_inlines_from_children(&el.children, depth + 1, &next, ctx, out);
            } else {
                collect_inlines_from_children(&el.children, depth + 1, marks, ctx, out);
            }
        }
        "img" => {
            let raw_src = el.attr("src").unwrap_or("").trim();
            if let Some(src) = resolve_safe_url(ctx.base_url, raw_src) {
                let alt = el
                    .attr("alt")
                    .or_else(|| el.attr("title"))
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty());
                ctx.image_refs.push(ConfluenceImageRef {
                    src: src.clone(),
                    filename: None,
                    alt: alt.clone(),
                    is_attachment: false,
                });
                out.push(InlineNode::Image { src, alt });
            }
        }
        "ac:image" => {
            let alt = el
                .attr("ac:alt")
                .or_else(|| el.attr("ac:title"))
                .or_else(|| el.attr("alt"))
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            let mut resolved: Option<ConfluenceImageRef> = None;
            for child in &el.children {
                if let RawNode::Element(cel) = child {
                    match cel.tag.as_str() {
                        "ri:attachment" => {
                            if let Some(filename) = cel.attr("ri:filename").map(str::trim).filter(|s| !s.is_empty()) {
                                let encoded =
                                    url::form_urlencoded::byte_serialize(filename.as_bytes()).collect::<String>();
                                let src = if ctx.base_url.is_empty() {
                                    format!("/download/attachments/{encoded}")
                                } else {
                                    format!("{}/download/attachments/{encoded}", ctx.base_url)
                                };
                                resolved = Some(ConfluenceImageRef {
                                    src,
                                    filename: Some(filename.to_owned()),
                                    alt: alt.clone().or_else(|| Some(filename.to_owned())),
                                    is_attachment: true,
                                });
                            }
                        }
                        "ri:url" => {
                            if let Some(raw) = cel.attr("ri:value").map(str::trim)
                                && let Some(src) = resolve_safe_url(ctx.base_url, raw)
                            {
                                resolved = Some(ConfluenceImageRef {
                                    src,
                                    filename: None,
                                    alt: alt.clone(),
                                    is_attachment: false,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
            if let Some(img_ref) = resolved {
                out.push(InlineNode::Image {
                    src: img_ref.src.clone(),
                    alt: img_ref.alt.clone(),
                });
                ctx.image_refs.push(img_ref);
            }
        }
        "ac:link" => {
            let mut label: Option<String> = None;
            let mut page_title: Option<String> = None;
            let mut space_key: Option<String> = None;
            for child in &el.children {
                if let RawNode::Element(cel) = child {
                    match cel.tag.as_str() {
                        "ri:page" => {
                            page_title = cel
                                .attr("ri:content-title")
                                .map(|s| s.trim().to_owned())
                                .filter(|s| !s.is_empty());
                            space_key = cel
                                .attr("ri:space-key")
                                .map(|s| s.trim().to_owned())
                                .filter(|s| !s.is_empty());
                        }
                        "ac:plain-text-link-body" | "ac:link-body" => {
                            let txt = collect_raw_text(&cel.children).trim().to_owned();
                            if !txt.is_empty() {
                                label = Some(txt);
                            }
                        }
                        _ => {}
                    }
                }
            }
            let display = label
                .or_else(|| page_title.clone())
                .unwrap_or_else(|| "Confluence Page".to_owned());
            if let Some(pt) = page_title {
                let sk = space_key.unwrap_or_default();
                let encoded_title = url::form_urlencoded::byte_serialize(pt.as_bytes()).collect::<String>();
                let encoded_space = if sk.is_empty() {
                    "_".to_owned()
                } else {
                    url::form_urlencoded::byte_serialize(sk.as_bytes()).collect::<String>()
                };
                let href = if ctx.base_url.is_empty() {
                    format!("/display/{encoded_space}/{encoded_title}")
                } else {
                    format!("{}/display/{encoded_space}/{encoded_title}", ctx.base_url)
                };
                ctx.page_links.push(ConfluencePageLinkRef {
                    space_key: sk,
                    title: pt,
                    placeholder_href: href.clone(),
                });
                let next = push_mark(marks, InlineMark::Link { href, title: None });
                push_normalized_text(out, &display, &next);
            } else {
                push_normalized_text(out, &display, marks);
            }
        }
        "ac:structured-macro" => {
            let macro_name = el
                .attr("ac:name")
                .or_else(|| el.attr("name"))
                .unwrap_or("")
                .to_ascii_lowercase();
            let mut params: Vec<(String, String)> = Vec::new();
            for child in &el.children {
                if let RawNode::Element(cel) = child
                    && cel.tag == "ac:parameter"
                {
                    let pname = cel
                        .attr("ac:name")
                        .or_else(|| cel.attr("name"))
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let val = collect_raw_text(&cel.children).trim().to_owned();
                    params.push((pname, val));
                }
            }
            let param = |name: &str| {
                params
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("")
            };
            match macro_name.as_str() {
                "status" => {
                    let label: String = param("title").trim().chars().take(64).collect();
                    if !label.is_empty() {
                        let color = match param("colour").trim().to_ascii_lowercase().as_str() {
                            "green" => "green",
                            "yellow" => "yellow",
                            "red" => "red",
                            "blue" => "blue",
                            "purple" => "purple",
                            _ => match param("color").trim().to_ascii_lowercase().as_str() {
                                "green" => "green",
                                "yellow" => "yellow",
                                "red" => "red",
                                "blue" => "blue",
                                "purple" => "purple",
                                _ => "neutral",
                            },
                        };
                        out.push(InlineNode::StatusBadge {
                            label,
                            color: color.to_owned(),
                        });
                    }
                }
                "jira" => {
                    let raw_key = param("key").trim().to_ascii_uppercase();
                    if is_valid_issue_key(&raw_key) {
                        out.push(InlineNode::JiraIssue { key: raw_key });
                    } else {
                        let fallback = param("jqlquery").trim();
                        if !fallback.is_empty() {
                            push_normalized_text(out, fallback, marks);
                        }
                    }
                }
                _ => collect_inlines_from_children(&el.children, depth + 1, marks, ctx, out),
            }
        }
        _ => collect_inlines_from_children(&el.children, depth + 1, marks, ctx, out),
    }
}

fn is_valid_issue_key(candidate: &str) -> bool {
    let Some((prefix, num)) = candidate.split_once('-') else {
        return false;
    };
    (2..=10).contains(&prefix.len())
        && prefix.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && prefix.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
}

fn push_mark(marks: &[InlineMark], mark: InlineMark) -> Vec<InlineMark> {
    let mut next = marks.to_vec();
    if !next.contains(&mark) {
        next.push(mark);
    }
    next
}

fn push_normalized_text(out: &mut Vec<InlineNode>, raw: &str, marks: &[InlineMark]) {
    // Collapse consecutive ASCII whitespace / newlines from pretty-printed XHTML into single spaces
    let mut collapsed = String::with_capacity(raw.len());
    let mut prev_ws = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                collapsed.push(' ');
                prev_ws = true;
            }
        } else {
            collapsed.push(ch);
            prev_ws = false;
        }
    }
    if collapsed.is_empty() {
        return;
    }
    if let Some(InlineNode::Text {
        text: existing,
        marks: existing_marks,
    }) = out.last_mut()
        && existing_marks.as_slice() == marks
    {
        if existing.ends_with(' ') && collapsed.starts_with(' ') {
            existing.push_str(&collapsed[1..]);
        } else {
            existing.push_str(&collapsed);
        }
        return;
    }
    out.push(InlineNode::Text {
        text: collapsed,
        marks: marks.to_vec(),
    });
}

fn trim_edge_whitespace_inlines(mut inlines: Vec<InlineNode>) -> Vec<InlineNode> {
    if let Some(InlineNode::Text { text, .. }) = inlines.first_mut() {
        let trimmed = text.trim_start().to_owned();
        *text = trimmed;
    }
    if let Some(InlineNode::Text { text, .. }) = inlines.last_mut() {
        let trimmed = text.trim_end().to_owned();
        *text = trimmed;
    }
    inlines.retain(|node| !matches!(node, InlineNode::Text { text, .. } if text.is_empty()));
    inlines
}

fn collect_raw_text(nodes: &[RawNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            RawNode::Text(t) | RawNode::Cdata(t) => out.push_str(t),
            RawNode::Element(el) => {
                if el.tag == "br" {
                    out.push('\n');
                } else {
                    out.push_str(&collect_raw_text(&el.children));
                }
            }
        }
    }
    out
}

fn sanitize_href(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed
        .bytes()
        .any(|b| (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 0x7f)
    {
        return None;
    }
    let normalized: String = trimmed
        .chars()
        .filter(|c| !c.is_ascii_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if normalized.is_empty()
        || normalized.starts_with("javascript:")
        || normalized.starts_with("vbscript:")
        || normalized.starts_with("data:text/html")
        || normalized.starts_with("data:image/svg+xml")
    {
        return None;
    }
    Some(trimmed.to_owned())
}

fn resolve_safe_url(base_url: &str, raw: &str) -> Option<String> {
    let safe = sanitize_href(raw)?;
    let lower = safe.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
        return Some(safe);
    }
    if safe.starts_with('/') && !base_url.is_empty() {
        return Some(format!("{base_url}{safe}"));
    }
    Some(safe)
}

// ---------------------------------------------------------------------------
// AST -> TipTap JSON
// ---------------------------------------------------------------------------

fn render_tiptap_doc(blocks: &[BlockNode]) -> Value {
    let content: Vec<Value> = if blocks.is_empty() {
        vec![json!({ "type": "paragraph" })]
    } else {
        blocks.iter().map(render_tiptap_block).collect()
    };
    json!({
        "type": "doc",
        "content": content
    })
}

fn render_tiptap_block(block: &BlockNode) -> Value {
    match block {
        BlockNode::Heading { level, inlines } => {
            let content = render_tiptap_inlines(inlines);
            if content.is_empty() {
                json!({ "type": "heading", "attrs": { "level": level } })
            } else {
                json!({ "type": "heading", "attrs": { "level": level }, "content": content })
            }
        }
        BlockNode::Paragraph { inlines } => {
            let content = render_tiptap_inlines(inlines);
            if content.is_empty() {
                json!({ "type": "paragraph" })
            } else {
                json!({ "type": "paragraph", "content": content })
            }
        }
        BlockNode::HorizontalRule => json!({ "type": "horizontalRule" }),
        BlockNode::Blockquote { blocks } => {
            let content: Vec<Value> = blocks.iter().map(render_tiptap_block).collect();
            json!({ "type": "blockquote", "content": content })
        }
        BlockNode::Callout { kind, title, blocks } => {
            let (tone, icon) = match kind.to_ascii_lowercase().as_str() {
                "warning" => ("warning", "⚠️"),
                "tip" => ("success", "💡"),
                "note" => ("neutral", "📝"),
                _ => ("info", "ℹ️"),
            };
            let mut content = Vec::new();
            if let Some(t) = title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                content.push(json!({
                    "type": "paragraph",
                    "content": [{
                        "type": "text",
                        "text": t,
                        "marks": [{ "type": "bold" }]
                    }]
                }));
            }
            for b in blocks {
                content.push(render_tiptap_block(b));
            }
            if content.is_empty() {
                content.push(json!({ "type": "paragraph" }));
            }
            json!({
                "type": "callout",
                "attrs": { "tone": tone, "icon": icon },
                "content": content
            })
        }
        BlockNode::Toggle { title, open, blocks } => {
            let mut content: Vec<Value> = blocks.iter().map(render_tiptap_block).collect();
            if content.is_empty() {
                content.push(json!({ "type": "paragraph" }));
            }
            json!({
                "type": "toggleBlock",
                "attrs": { "title": title, "open": open },
                "content": content
            })
        }
        BlockNode::Toc => json!({ "type": "tocBlock" }),
        BlockNode::CodeBlock { language, code } => {
            let attrs = json!({ "language": language });
            if code.is_empty() {
                json!({ "type": "codeBlock", "attrs": attrs })
            } else {
                json!({
                    "type": "codeBlock",
                    "attrs": attrs,
                    "content": [{ "type": "text", "text": code }]
                })
            }
        }
        BlockNode::BulletList { items } => {
            let content: Vec<Value> = items
                .iter()
                .map(|item| {
                    json!({
                        "type": "listItem",
                        "content": item.blocks.iter().map(render_tiptap_block).collect::<Vec<_>>()
                    })
                })
                .collect();
            json!({ "type": "bulletList", "content": content })
        }
        BlockNode::OrderedList { items } => {
            let content: Vec<Value> = items
                .iter()
                .map(|item| {
                    json!({
                        "type": "listItem",
                        "content": item.blocks.iter().map(render_tiptap_block).collect::<Vec<_>>()
                    })
                })
                .collect();
            json!({ "type": "orderedList", "content": content })
        }
        BlockNode::TaskList { items } => {
            let content: Vec<Value> = items
                .iter()
                .map(|item| {
                    json!({
                        "type": "taskItem",
                        "attrs": { "checked": item.checked },
                        "content": item.blocks.iter().map(render_tiptap_block).collect::<Vec<_>>()
                    })
                })
                .collect();
            json!({ "type": "taskList", "content": content })
        }
        BlockNode::Table { rows } => {
            let row_vals: Vec<Value> = rows
                .iter()
                .map(|row| {
                    let cell_vals: Vec<Value> = row
                        .cells
                        .iter()
                        .map(|cell| {
                            let cell_type = if cell.is_header { "tableHeader" } else { "tableCell" };
                            json!({
                                "type": cell_type,
                                "content": cell.blocks.iter().map(render_tiptap_block).collect::<Vec<_>>()
                            })
                        })
                        .collect();
                    json!({ "type": "tableRow", "content": cell_vals })
                })
                .collect();
            json!({ "type": "table", "content": row_vals })
        }
    }
}

fn render_tiptap_inlines(inlines: &[InlineNode]) -> Vec<Value> {
    inlines
        .iter()
        .map(|node| match node {
            InlineNode::HardBreak => json!({ "type": "hardBreak" }),
            InlineNode::Image { src, alt } => json!({
                "type": "image",
                "attrs": {
                    "src": src,
                    "alt": alt
                }
            }),
            InlineNode::StatusBadge { label, color } => json!({
                "type": "statusBadge",
                "attrs": {
                    "label": label,
                    "color": color
                }
            }),
            InlineNode::JiraIssue { key } => json!({
                "type": "issueEmbed",
                "attrs": {
                    "issue_id": null,
                    "issue_key": key
                }
            }),
            InlineNode::Text { text, marks } => {
                if marks.is_empty() {
                    json!({ "type": "text", "text": text })
                } else {
                    let mark_vals: Vec<Value> = marks
                        .iter()
                        .map(|m| match m {
                            InlineMark::Bold => json!({ "type": "bold" }),
                            InlineMark::Italic => json!({ "type": "italic" }),
                            InlineMark::Strike => json!({ "type": "strike" }),
                            InlineMark::Code => json!({ "type": "code" }),
                            InlineMark::Link { href, title } => json!({
                                "type": "link",
                                "attrs": {
                                    "href": href,
                                    "target": "_blank",
                                    "title": title
                                }
                            }),
                        })
                        .collect();
                    json!({ "type": "text", "text": text, "marks": mark_vals })
                }
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// AST -> Clean HTML
// ---------------------------------------------------------------------------

fn render_clean_html(blocks: &[BlockNode]) -> String {
    let mut out = String::new();
    for block in blocks {
        render_html_block(block, &mut out);
    }
    out
}

fn render_html_block(block: &BlockNode, out: &mut String) {
    match block {
        BlockNode::Heading { level, inlines } => {
            out.push_str(&format!("<h{level}>"));
            render_html_inlines(inlines, out);
            out.push_str(&format!("</h{level}>"));
        }
        BlockNode::Paragraph { inlines } => {
            out.push_str("<p>");
            render_html_inlines(inlines, out);
            out.push_str("</p>");
        }
        BlockNode::HorizontalRule => out.push_str("<hr />"),
        BlockNode::Blockquote { blocks } => {
            out.push_str("<blockquote>");
            for b in blocks {
                render_html_block(b, out);
            }
            out.push_str("</blockquote>");
        }
        BlockNode::Callout { kind, title, blocks } => {
            let safe_kind = escape_xml_attr(kind);
            out.push_str(&format!(
                r#"<div class="confluence-panel confluence-panel-{safe_kind}" data-panel="{safe_kind}">"#
            ));
            if let Some(t) = title
                && !t.is_empty()
            {
                out.push_str("<p><strong>");
                out.push_str(&escape_xml(t));
                out.push_str("</strong></p>");
            }
            for b in blocks {
                render_html_block(b, out);
            }
            out.push_str("</div>");
        }
        BlockNode::Toggle { title, open, blocks } => {
            if *open {
                out.push_str("<details open>");
            } else {
                out.push_str("<details>");
            }
            out.push_str("<summary>");
            out.push_str(&escape_xml(title));
            out.push_str("</summary>");
            for b in blocks {
                render_html_block(b, out);
            }
            out.push_str("</details>");
        }
        BlockNode::Toc => {
            out.push_str(r#"<nav class="toc" data-toc-block="true"></nav>"#);
        }
        BlockNode::CodeBlock { language, code } => {
            if let Some(lang) = language.as_deref().filter(|s| !s.is_empty()) {
                out.push_str(&format!(
                    r#"<pre><code class="language-{}">{}</code></pre>"#,
                    escape_xml_attr(lang),
                    escape_xml(code)
                ));
            } else {
                out.push_str(&format!("<pre><code>{}</code></pre>", escape_xml(code)));
            }
        }
        BlockNode::BulletList { items } => {
            out.push_str("<ul>");
            for item in items {
                out.push_str("<li>");
                for b in &item.blocks {
                    render_html_block(b, out);
                }
                out.push_str("</li>");
            }
            out.push_str("</ul>");
        }
        BlockNode::OrderedList { items } => {
            out.push_str("<ol>");
            for item in items {
                out.push_str("<li>");
                for b in &item.blocks {
                    render_html_block(b, out);
                }
                out.push_str("</li>");
            }
            out.push_str("</ol>");
        }
        BlockNode::TaskList { items } => {
            out.push_str(r#"<ul data-type="taskList">"#);
            for item in items {
                out.push_str(&format!(r#"<li data-type="taskItem" data-checked="{}">"#, item.checked));
                for b in &item.blocks {
                    render_html_block(b, out);
                }
                out.push_str("</li>");
            }
            out.push_str("</ul>");
        }
        BlockNode::Table { rows } => {
            out.push_str("<table><tbody>");
            for row in rows {
                out.push_str("<tr>");
                for cell in &row.cells {
                    let tag = if cell.is_header { "th" } else { "td" };
                    out.push_str(&format!("<{tag}>"));
                    for b in &cell.blocks {
                        render_html_block(b, out);
                    }
                    out.push_str(&format!("</{tag}>"));
                }
                out.push_str("</tr>");
            }
            out.push_str("</tbody></table>");
        }
    }
}

fn render_html_inlines(inlines: &[InlineNode], out: &mut String) {
    for node in inlines {
        match node {
            InlineNode::HardBreak => out.push_str("<br />"),
            InlineNode::Image { src, alt } => {
                out.push_str(r#"<img src=""#);
                out.push_str(&escape_xml_attr(src));
                out.push('"');
                if let Some(alt_text) = alt {
                    out.push_str(r#" alt=""#);
                    out.push_str(&escape_xml_attr(alt_text));
                    out.push('"');
                }
                out.push_str(" />");
            }
            InlineNode::StatusBadge { label, color } => {
                let safe_color = escape_xml_attr(color);
                out.push_str(&format!(
                    r#"<span class="status-badge status-badge-{safe_color}" data-status-badge="true" data-color="{safe_color}">{}</span>"#,
                    escape_xml(label)
                ));
            }
            InlineNode::JiraIssue { key } => {
                let safe_key = escape_xml_attr(key);
                out.push_str(&format!(
                    r#"<span class="issue-embed" data-issue-key="{safe_key}">{}</span>"#,
                    escape_xml(key)
                ));
            }
            InlineNode::Text { text, marks } => {
                let mut wrapped = escape_xml(text);
                for mark in marks.iter().rev() {
                    wrapped = match mark {
                        InlineMark::Code => format!("<code>{wrapped}</code>"),
                        InlineMark::Bold => format!("<strong>{wrapped}</strong>"),
                        InlineMark::Italic => format!("<em>{wrapped}</em>"),
                        InlineMark::Strike => format!("<s>{wrapped}</s>"),
                        InlineMark::Link { href, title } => {
                            let title_attr = title
                                .as_deref()
                                .map(|t| format!(r#" title="{}""#, escape_xml_attr(t)))
                                .unwrap_or_default();
                            format!(
                                r#"<a href="{}" target="_blank" rel="noopener noreferrer"{title_attr}>{wrapped}</a>"#,
                                escape_xml_attr(href)
                            )
                        }
                    };
                }
                out.push_str(&wrapped);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// AST -> Markdown
// ---------------------------------------------------------------------------

fn render_markdown(blocks: &[BlockNode]) -> String {
    let mut parts = Vec::new();
    for block in blocks {
        let rendered = render_markdown_block(block, 0);
        if !rendered.trim().is_empty() {
            parts.push(rendered);
        }
    }
    parts.join("\n\n")
}

fn render_markdown_block(block: &BlockNode, indent: usize) -> String {
    match block {
        BlockNode::Heading { level, inlines } => {
            let prefix = "#".repeat(*level as usize);
            format!("{prefix} {}", render_markdown_inlines(inlines))
        }
        BlockNode::Paragraph { inlines } => render_markdown_inlines(inlines),
        BlockNode::HorizontalRule => "---".to_owned(),
        BlockNode::Blockquote { blocks } => {
            let inner = render_markdown(blocks);
            inner
                .lines()
                .map(|line| {
                    if line.is_empty() {
                        ">".to_owned()
                    } else {
                        format!("> {line}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        BlockNode::Callout { kind, title, blocks } => {
            let header = match title.as_deref() {
                Some(t) if !t.is_empty() => format!("**[{}]** {}", kind.to_ascii_uppercase(), t),
                _ => format!("**[{}]**", kind.to_ascii_uppercase()),
            };
            let body = render_markdown(blocks);
            let combined = if body.is_empty() {
                header
            } else {
                format!("{header}\n{body}")
            };
            combined
                .lines()
                .map(|line| format!("> {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        }
        BlockNode::Toggle { title, open, blocks } => {
            let open_attr = if *open { " open" } else { "" };
            let body = render_markdown(blocks);
            if body.is_empty() {
                format!(
                    "<details{open_attr}>\n<summary>{}</summary>\n</details>",
                    escape_xml(title)
                )
            } else {
                format!(
                    "<details{open_attr}>\n<summary>{}</summary>\n\n{body}\n\n</details>",
                    escape_xml(title)
                )
            }
        }
        BlockNode::Toc => "[[toc]]".to_owned(),
        BlockNode::CodeBlock { language, code } => {
            let lang = language.as_deref().unwrap_or("");
            format!("```{lang}\n{code}\n```")
        }
        BlockNode::BulletList { items } => items
            .iter()
            .map(|item| render_markdown_list_item("- ", &item.blocks, indent))
            .collect::<Vec<_>>()
            .join("\n"),
        BlockNode::OrderedList { items } => items
            .iter()
            .enumerate()
            .map(|(idx, item)| render_markdown_list_item(&format!("{}. ", idx + 1), &item.blocks, indent))
            .collect::<Vec<_>>()
            .join("\n"),
        BlockNode::TaskList { items } => items
            .iter()
            .map(|item| {
                let marker = if item.checked { "- [x] " } else { "- [ ] " };
                render_markdown_list_item(marker, &item.blocks, indent)
            })
            .collect::<Vec<_>>()
            .join("\n"),
        BlockNode::Table { rows } => render_markdown_table(rows),
    }
}

fn render_markdown_list_item(prefix: &str, blocks: &[BlockNode], indent: usize) -> String {
    let pad = "  ".repeat(indent);
    let mut lines = Vec::new();
    for (idx, b) in blocks.iter().enumerate() {
        match b {
            BlockNode::BulletList { .. } | BlockNode::OrderedList { .. } | BlockNode::TaskList { .. } => {
                lines.push(render_markdown_block(b, indent + 1));
            }
            _ => {
                let txt = render_markdown_block(b, indent);
                if idx == 0 {
                    lines.push(format!("{pad}{prefix}{txt}"));
                } else {
                    lines.push(format!("{pad}  {txt}"));
                }
            }
        }
    }
    if lines.is_empty() {
        format!("{pad}{prefix}")
    } else {
        lines.join("\n")
    }
}

fn render_markdown_table(rows: &[TableRow]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let col_count = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    if col_count == 0 {
        return String::new();
    }

    let format_row = |row: &TableRow| -> String {
        let mut cols = Vec::with_capacity(col_count);
        for idx in 0..col_count {
            let cell_text = row
                .cells
                .get(idx)
                .map(|c| {
                    c.blocks
                        .iter()
                        .map(|b| render_markdown_block(b, 0))
                        .collect::<Vec<_>>()
                        .join(" ")
                        .replace('\n', " ")
                        .replace('|', "\\|")
                })
                .unwrap_or_default();
            cols.push(cell_text);
        }
        format!("| {} |", cols.join(" | "))
    };

    let mut out_lines = Vec::with_capacity(rows.len() + 1);
    out_lines.push(format_row(&rows[0]));
    out_lines.push(format!("| {} |", vec!["---"; col_count].join(" | ")));
    for row in rows.iter().skip(1) {
        out_lines.push(format_row(row));
    }
    out_lines.join("\n")
}

fn render_markdown_inlines(inlines: &[InlineNode]) -> String {
    let mut out = String::new();
    for node in inlines {
        match node {
            InlineNode::HardBreak => out.push_str("  \n"),
            InlineNode::Image { src, alt } => {
                let alt_str = alt.as_deref().unwrap_or("");
                out.push_str(&format!("![{alt_str}]({src})"));
            }
            InlineNode::StatusBadge { label, color } => {
                out.push_str(&format!("[status:{color}|{label}]"));
            }
            InlineNode::JiraIssue { key } => {
                out.push_str(&format!("[[issue:{key}]]"));
            }
            InlineNode::Text { text, marks } => {
                let mut wrapped = text.clone();
                for mark in marks {
                    wrapped = match mark {
                        InlineMark::Code => format!("`{wrapped}`"),
                        InlineMark::Bold => format!("**{wrapped}**"),
                        InlineMark::Italic => format!("*{wrapped}*"),
                        InlineMark::Strike => format!("~~{wrapped}~~"),
                        InlineMark::Link { href, .. } => format!("[{wrapped}]({href})"),
                    };
                }
                out.push_str(&wrapped);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// AST -> Plain Text
// ---------------------------------------------------------------------------

fn render_plain_text(blocks: &[BlockNode]) -> String {
    let mut out = String::new();
    for block in blocks {
        collect_plain_text_block(block, &mut out);
    }
    out.split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn collect_plain_text_block(block: &BlockNode, out: &mut String) {
    match block {
        BlockNode::Heading { inlines, .. } | BlockNode::Paragraph { inlines } => {
            collect_plain_text_inlines(inlines, out);
            ensure_newline(out);
        }
        BlockNode::HorizontalRule => {
            ensure_newline(out);
        }
        BlockNode::Blockquote { blocks } => {
            for b in blocks {
                collect_plain_text_block(b, out);
            }
        }
        BlockNode::Callout { kind, title, blocks } => {
            out.push('[');
            out.push_str(&kind.to_ascii_uppercase());
            out.push(']');
            if let Some(t) = title
                && !t.is_empty()
            {
                out.push(' ');
                out.push_str(t);
            }
            ensure_newline(out);
            for b in blocks {
                collect_plain_text_block(b, out);
            }
        }
        BlockNode::Toggle { title, blocks, .. } => {
            if !title.is_empty() {
                out.push_str(title);
                ensure_newline(out);
            }
            for b in blocks {
                collect_plain_text_block(b, out);
            }
        }
        BlockNode::Toc => {}
        BlockNode::CodeBlock { code, .. } => {
            out.push_str(code);
            ensure_newline(out);
        }
        BlockNode::BulletList { items } | BlockNode::OrderedList { items } => {
            for item in items {
                for b in &item.blocks {
                    collect_plain_text_block(b, out);
                }
            }
        }
        BlockNode::TaskList { items } => {
            for item in items {
                for b in &item.blocks {
                    collect_plain_text_block(b, out);
                }
            }
        }
        BlockNode::Table { rows } => {
            for row in rows {
                for (idx, cell) in row.cells.iter().enumerate() {
                    if idx > 0 && !out.ends_with(' ') && !out.ends_with('\n') {
                        out.push(' ');
                    }
                    let mut cell_buf = String::new();
                    for b in &cell.blocks {
                        collect_plain_text_block(b, &mut cell_buf);
                    }
                    out.push_str(cell_buf.trim());
                }
                ensure_newline(out);
            }
        }
    }
}

fn collect_plain_text_inlines(inlines: &[InlineNode], out: &mut String) {
    for node in inlines {
        match node {
            InlineNode::HardBreak => out.push('\n'),
            InlineNode::Image { alt, .. } => {
                if let Some(alt_text) = alt
                    && !alt_text.trim().is_empty()
                {
                    out.push_str(alt_text.trim());
                }
            }
            InlineNode::StatusBadge { label, .. } => {
                if !label.trim().is_empty() {
                    out.push_str(label.trim());
                }
            }
            InlineNode::JiraIssue { key } => {
                out.push_str(key);
            }
            InlineNode::Text { text, .. } => out.push_str(text),
        }
    }
}

fn ensure_newline(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

// ---------------------------------------------------------------------------
// XML escaping helpers
// ---------------------------------------------------------------------------

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        push_xml_escaped_char(&mut out, ch);
    }
    out
}

fn escape_xml_attr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn push_xml_escaped_char(out: &mut String, ch: char) {
    match ch {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        _ => out.push(ch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_native_callout_toggle_toc_status_jira_and_page_links() {
        let storage = r#"
<ac:structured-macro ac:name="toc" />
<ac:structured-macro ac:name="warning"><ac:parameter ac:name="title">Heads up</ac:parameter><ac:rich-text-body><p>Check <ac:structured-macro ac:name="status"><ac:parameter ac:name="title">BETA</ac:parameter><ac:parameter ac:name="colour">Yellow</ac:parameter></ac:structured-macro> and <ac:structured-macro ac:name="jira"><ac:parameter ac:name="key">ENG-42</ac:parameter></ac:structured-macro>.</p></ac:rich-text-body></ac:structured-macro>
<ac:structured-macro ac:name="expand"><ac:parameter ac:name="title">Details</ac:parameter><ac:rich-text-body><p>Inside toggle with <ac:link><ri:page ri:space-key="ENG" ri:content-title="Target Spec" /><ac:plain-text-link-body><![CDATA[Target Link]]></ac:plain-text-link-body></ac:link>.</p></ac:rich-text-body></ac:structured-macro>
"#;
        let doc = confluence_storage_to_doc("Test", storage, "https://wiki.example.com");
        let content = doc.tiptap_json["content"].as_array().unwrap();
        assert_eq!(content[0]["type"], "tocBlock");
        assert_eq!(content[1]["type"], "callout");
        assert_eq!(content[1]["attrs"]["tone"], "warning");
        let callout_para = &content[1]["content"][1]["content"];
        assert!(callout_para.as_array().unwrap().iter().any(|n| {
            n["type"] == "statusBadge" && n["attrs"]["label"] == "BETA" && n["attrs"]["color"] == "yellow"
        }));
        assert!(
            callout_para
                .as_array()
                .unwrap()
                .iter()
                .any(|n| { n["type"] == "issueEmbed" && n["attrs"]["issue_key"] == "ENG-42" })
        );
        assert_eq!(content[2]["type"], "toggleBlock");
        assert_eq!(content[2]["attrs"]["title"], "Details");
        assert_eq!(doc.page_links.len(), 1);
        assert_eq!(doc.page_links[0].space_key, "ENG");
        assert_eq!(doc.page_links[0].title, "Target Spec");
    }

    #[test]
    fn enforces_max_xml_depth_and_node_limits() {
        let mut deep = String::new();
        for _ in 0..80 {
            deep.push_str("<div>");
        }
        deep.push_str("<p>Too deep</p>");
        for _ in 0..80 {
            deep.push_str("</div>");
        }
        let doc = confluence_storage_to_doc("Deep", &deep, "");
        assert_eq!(doc.tiptap_json["type"], "doc");
        assert_eq!(doc.tiptap_json["content"].as_array().unwrap().len(), 1);
        assert_eq!(doc.tiptap_json["content"][0]["type"], "paragraph");
        assert!(doc.tiptap_json["content"][0].get("content").is_none());
    }
}
