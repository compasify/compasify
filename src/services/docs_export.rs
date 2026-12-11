use std::collections::HashMap;

use serde_json::Value;

use crate::services::tiptap;

const PAGE_WIDTH: f32 = 595.0;
const PAGE_HEIGHT: f32 = 842.0;
const MARGIN: f32 = 56.0;

pub fn html_document(title: &str, body_html: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif; color: #172b4d; background: #ffffff; max-width: 820px; margin: 40px auto; padding: 0 24px; line-height: 1.6; }}
h1, h2, h3 {{ line-height: 1.25; margin: 1.6em 0 0.6em; }}
h1.doc-title {{ font-size: 2.2em; margin-top: 0; }}
a {{ color: #0c66e4; }}
pre {{ background: #f4f5f7; border-radius: 6px; padding: 12px 16px; overflow-x: auto; }}
code {{ font-family: "SFMono-Regular", Consolas, "Liberation Mono", monospace; font-size: 0.92em; }}
blockquote {{ border-left: 3px solid #dfe1e6; margin: 1em 0; padding-left: 1em; color: #44546f; }}
table {{ border-collapse: collapse; width: 100%; margin: 1em 0; }}
th, td {{ border: 1px solid #dfe1e6; padding: 6px 10px; text-align: left; vertical-align: top; }}
th {{ background: #f7f8f9; }}
img, video {{ max-width: 100%; border-radius: 6px; }}
.callout {{ display: flex; gap: 10px; border-radius: 6px; padding: 12px 14px; margin: 1em 0; background: #e9f2ff; }}
.callout-warning {{ background: #fff7d6; }}
.callout-success {{ background: #dcfff1; }}
.callout-danger {{ background: #ffeceb; }}
.callout-neutral {{ background: #f1f2f4; }}
.callout-body > :first-child {{ margin-top: 0; }}
.callout-body > :last-child {{ margin-bottom: 0; }}
details.toggle-block {{ border: 1px solid #dfe1e6; border-radius: 6px; padding: 8px 12px; margin: 1em 0; }}
details.toggle-block summary {{ font-weight: 600; cursor: pointer; }}
ul.task-list {{ list-style: none; padding-left: 0.5em; }}
ul.task-list li {{ display: flex; gap: 8px; align-items: baseline; }}
ul.task-list li > div > p {{ margin: 0; }}
.issue-embed {{ display: inline-block; border: 1px solid #dfe1e6; border-radius: 4px; padding: 0 6px; font-size: 0.9em; background: #f7f8f9; }}
nav.toc ul {{ list-style: none; padding-left: 0; }}
nav.toc .toc-level-2 {{ padding-left: 1em; }}
nav.toc .toc-level-3 {{ padding-left: 2em; }}
mark.comment-highlight {{ background: transparent; }}
@media print {{ body {{ margin: 0; max-width: none; }} a {{ color: inherit; }} }}
</style>
</head>
<body>
{body_html}
</body>
</html>
"#,
        title = tiptap::html_escape(title),
    )
}

/// Folds Vietnamese and other accented Latin letters to ASCII so the built-in Helvetica font renders them legibly.
pub fn transliterate(text: &str) -> String {
    const GROUPS: [(&str, char); 14] = [
        ("àáạảãâầấậẩẫăằắặẳẵäåā", 'a'),
        ("èéẹẻẽêềếệểễëē", 'e'),
        ("ìíịỉĩîïī", 'i'),
        ("òóọỏõôồốộổỗơờớợởỡöøō", 'o'),
        ("ùúụủũưừứựửữûüū", 'u'),
        ("ỳýỵỷỹÿ", 'y'),
        ("đ", 'd'),
        ("ÀÁẠẢÃÂẦẤẬẨẪĂẰẮẶẲẴÄÅĀ", 'A'),
        ("ÈÉẸẺẼÊỀẾỆỂỄËĒ", 'E'),
        ("ÌÍỊỈĨÎÏĪ", 'I'),
        ("ÒÓỌỎÕÔỒỐỘỔỖƠỜỚỢỞỠÖØŌ", 'O'),
        ("ÙÚỤỦŨƯỪỨỰỬỮÛÜŪ", 'U'),
        ("ỲÝỴỶỸ", 'Y'),
        ("Đ", 'D'),
    ];

    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if ('\u{0300}'..='\u{036F}').contains(&c) {
            continue;
        }
        if let Some((_, base)) = GROUPS.iter().find(|(set, _)| set.contains(c)) {
            out.push(*base);
            continue;
        }
        match c {
            '“' | '”' | '„' => out.push('"'),
            '‘' | '’' | '‚' => out.push('\''),
            '–' | '—' => out.push('-'),
            '…' => out.push_str("..."),
            '•' => out.push('-'),
            '\u{00A0}' => out.push(' '),
            'ç' => out.push('c'),
            'Ç' => out.push('C'),
            'ñ' => out.push('n'),
            'Ñ' => out.push('N'),
            _ => out.push(c),
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Font {
    Regular,
    Bold,
    Mono,
}

impl Font {
    fn resource(self) -> &'static str {
        match self {
            Self::Regular => "F1",
            Self::Bold => "F2",
            Self::Mono => "F3",
        }
    }

    fn char_width(self, size: f32) -> f32 {
        match self {
            Self::Regular => size * 0.5,
            Self::Bold => size * 0.55,
            Self::Mono => size * 0.6,
        }
    }
}

struct Line {
    font: Font,
    size: f32,
    indent: f32,
    text: String,
    space_before: f32,
}

struct Layout<'a> {
    lines: Vec<Line>,
    issue_summaries: &'a HashMap<String, String>,
    include_assets: bool,
}

impl Layout<'_> {
    fn push_wrapped(&mut self, text: &str, font: Font, size: f32, indent: f32, space_before: f32) {
        let text = transliterate(text);
        let max_chars = (((PAGE_WIDTH - 2.0 * MARGIN - indent) / font.char_width(size)) as usize).max(10);
        let mut first = true;
        for raw_line in text.split('\n') {
            let mut current = String::new();
            for word in raw_line.split_whitespace() {
                let mut word = word.to_owned();
                while word.chars().count() > max_chars {
                    let head: String = word.chars().take(max_chars).collect();
                    word = word.chars().skip(max_chars).collect();
                    if !current.is_empty() {
                        self.emit(
                            std::mem::take(&mut current),
                            font,
                            size,
                            indent,
                            &mut first,
                            space_before,
                        );
                    }
                    self.emit(head, font, size, indent, &mut first, space_before);
                }
                if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > max_chars {
                    self.emit(
                        std::mem::take(&mut current),
                        font,
                        size,
                        indent,
                        &mut first,
                        space_before,
                    );
                }
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(&word);
            }
            if !current.is_empty() {
                self.emit(current, font, size, indent, &mut first, space_before);
            }
        }
    }

    fn push_preformatted(&mut self, text: &str, indent: f32) {
        let text = transliterate(text);
        let max_chars = (((PAGE_WIDTH - 2.0 * MARGIN - indent) / Font::Mono.char_width(9.5)) as usize).max(10);
        let mut first = true;
        for line in text.split('\n') {
            let chars: Vec<char> = line.replace('\t', "    ").chars().collect();
            if chars.is_empty() {
                self.emit(String::new(), Font::Mono, 9.5, indent, &mut first, 6.0);
                continue;
            }
            for chunk in chars.chunks(max_chars) {
                self.emit(chunk.iter().collect(), Font::Mono, 9.5, indent, &mut first, 6.0);
            }
        }
    }

    fn emit(&mut self, text: String, font: Font, size: f32, indent: f32, first: &mut bool, space_before: f32) {
        self.lines.push(Line {
            font,
            size,
            indent,
            text,
            space_before: if *first { space_before } else { 0.0 },
        });
        *first = false;
    }

    fn block(&mut self, node: &Value, indent: f32, prefix: &str) {
        let node_type = node.get("type").and_then(Value::as_str).unwrap_or_default();
        match node_type {
            "heading" => {
                let level = node
                    .get("attrs")
                    .and_then(|a| a.get("level"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                let size = match level {
                    1 => 18.0,
                    2 => 15.0,
                    _ => 12.5,
                };
                let text = self.inline(node);
                self.push_wrapped(&text, Font::Bold, size, indent, 12.0);
            }
            "paragraph" => {
                let text = format!("{prefix}{}", self.inline(node));
                if !text.trim().is_empty() {
                    self.push_wrapped(&text, Font::Regular, 11.0, indent, 6.0);
                }
            }
            "bulletList" | "orderedList" | "taskList" => {
                let start = node
                    .get("attrs")
                    .and_then(|a| a.get("start"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                for (i, item) in children(node).iter().enumerate() {
                    let marker = match node_type {
                        "orderedList" => format!("{}. ", start + i as u64),
                        "taskList" => {
                            let checked = item
                                .get("attrs")
                                .and_then(|a| a.get("checked"))
                                .and_then(Value::as_bool);
                            if checked == Some(true) {
                                "[x] ".to_owned()
                            } else {
                                "[ ] ".to_owned()
                            }
                        }
                        _ => "- ".to_owned(),
                    };
                    for (j, child) in children(item).iter().enumerate() {
                        let item_prefix = if j == 0 { marker.as_str() } else { "" };
                        self.block(child, indent + 14.0, item_prefix);
                    }
                }
            }
            "blockquote" => {
                for child in children(node) {
                    self.block(child, indent + 14.0, "");
                }
            }
            "callout" => {
                let tone = node
                    .get("attrs")
                    .and_then(|a| a.get("tone"))
                    .and_then(Value::as_str)
                    .unwrap_or("info")
                    .to_uppercase();
                self.push_wrapped(&format!("[{tone}]"), Font::Bold, 10.0, indent + 14.0, 8.0);
                for child in children(node) {
                    self.block(child, indent + 14.0, "");
                }
            }
            "toggleBlock" => {
                let title = node
                    .get("attrs")
                    .and_then(|a| a.get("title"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                self.push_wrapped(&format!("> {title}"), Font::Bold, 11.0, indent, 8.0);
                for child in children(node) {
                    self.block(child, indent + 14.0, "");
                }
            }
            "codeBlock" => {
                let code: String = children(node)
                    .iter()
                    .filter_map(|t| t.get("text").and_then(Value::as_str))
                    .collect();
                self.push_preformatted(&code, indent + 8.0);
            }
            "table" => {
                for row in children(node) {
                    let cells: Vec<String> = children(row).iter().map(|cell| self.inline(cell)).collect();
                    let is_header = children(row)
                        .first()
                        .and_then(|c| c.get("type"))
                        .and_then(Value::as_str)
                        == Some("tableHeader");
                    let font = if is_header { Font::Bold } else { Font::Regular };
                    self.push_wrapped(&cells.join("  |  "), font, 10.0, indent, 4.0);
                }
            }
            "horizontalRule" => self.push_wrapped(
                "----------------------------------------",
                Font::Regular,
                11.0,
                indent,
                8.0,
            ),
            "image" | "mediaEmbed" => {
                if self.include_assets {
                    let name = attr(node, "alt")
                        .or_else(|| attr(node, "filename"))
                        .unwrap_or_else(|| "Attachment".to_owned());
                    self.push_wrapped(&format!("[{name}]"), Font::Regular, 10.0, indent, 6.0);
                }
            }
            "tocBlock" => {}
            "issueEmbed" | "pageEmbed" | "smartLink" | "text" | "mention" => {
                let text = self.inline_node(node);
                self.push_wrapped(&format!("{prefix}{text}"), Font::Regular, 11.0, indent, 6.0);
            }
            _ => {
                for child in children(node) {
                    self.block(child, indent, "");
                }
            }
        }
    }

    fn inline(&self, node: &Value) -> String {
        children(node).iter().map(|child| self.inline_node(child)).collect()
    }

    fn inline_node(&self, node: &Value) -> String {
        match node.get("type").and_then(Value::as_str).unwrap_or_default() {
            "text" => node.get("text").and_then(Value::as_str).unwrap_or_default().to_owned(),
            "hardBreak" => "\n".to_owned(),
            "mention" => format!(
                "@{}",
                attr(node, "label")
                    .or_else(|| attr(node, "id"))
                    .unwrap_or_default()
                    .trim_start_matches('@')
            ),
            "issueEmbed" => {
                let key = attr(node, "issue_key").unwrap_or_default();
                match self.issue_summaries.get(&key) {
                    Some(summary) if !summary.is_empty() => format!("[{key}] {summary}"),
                    _ => format!("[{key}]"),
                }
            }
            "pageEmbed" => attr(node, "title").unwrap_or_else(|| "Untitled".to_owned()),
            "smartLink" => attr(node, "title").or_else(|| attr(node, "url")).unwrap_or_default(),
            "image" => String::new(),
            _ => self.inline(node),
        }
    }
}

fn children(node: &Value) -> &[Value] {
    node.get("content")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn attr(node: &Value, key: &str) -> Option<String> {
    let value = node.get("attrs")?.get(key)?;
    match value {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Renders a page into a dependency-free PDF 1.4 document using the standard Helvetica and Courier fonts.
pub fn to_pdf(title: &str, doc: &Value, include_assets: bool, issue_summaries: &HashMap<String, String>) -> Vec<u8> {
    let mut layout = Layout {
        lines: Vec::new(),
        issue_summaries,
        include_assets,
    };
    if !title.trim().is_empty() {
        layout.push_wrapped(title.trim(), Font::Bold, 22.0, 0.0, 0.0);
    }
    let headings = tiptap::extract_headings(doc);
    for node in children(doc) {
        if node.get("type").and_then(Value::as_str) == Some("tocBlock") {
            for heading in &headings {
                let indent = 14.0 * f32::from(heading.level.saturating_sub(1));
                layout.push_wrapped(&heading.text, Font::Regular, 10.0, indent, 2.0);
            }
        } else {
            layout.block(node, 0.0, "");
        }
    }
    if layout.lines.is_empty() {
        layout.push_wrapped(" ", Font::Regular, 11.0, 0.0, 0.0);
    }

    let pages = paginate(&layout.lines);
    write_pdf(&pages, title)
}

fn paginate(lines: &[Line]) -> Vec<String> {
    let mut pages = Vec::new();
    let mut stream = String::new();
    let mut y = PAGE_HEIGHT - MARGIN;

    for line in lines {
        let height = line.size * 1.4 + line.space_before;
        if y - height < MARGIN && !stream.is_empty() {
            pages.push(std::mem::take(&mut stream));
            y = PAGE_HEIGHT - MARGIN;
        }
        y -= height;
        if line.text.is_empty() {
            continue;
        }
        stream.push_str(&format!(
            "BT /{} {:.1} Tf {:.2} {:.2} Td ({}) Tj ET\n",
            line.font.resource(),
            line.size,
            MARGIN + line.indent,
            y,
            pdf_escape(&line.text)
        ));
    }
    if !stream.is_empty() || pages.is_empty() {
        pages.push(stream);
    }
    pages
}

fn pdf_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if (' '..='~').contains(&c) => out.push(c),
            c if ('\u{00A0}'..='\u{00FF}').contains(&c) => out.push_str(&format!("\\{:03o}", c as u32)),
            _ => out.push('?'),
        }
    }
    out
}

fn write_pdf(page_streams: &[String], title: &str) -> Vec<u8> {
    let font_ids = [3_usize, 4, 5];
    let first_page_obj = 6;
    let mut objects: Vec<String> = Vec::new();

    let kids: Vec<String> = (0..page_streams.len())
        .map(|i| format!("{} 0 R", first_page_obj + i * 2))
        .collect();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_owned());
    objects.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        page_streams.len()
    ));
    for base in ["Helvetica", "Helvetica-Bold", "Courier"] {
        objects.push(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{base} /Encoding /WinAnsiEncoding >>"
        ));
    }
    for (i, stream) in page_streams.iter().enumerate() {
        let content_obj = first_page_obj + i * 2 + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] /Resources << /Font << /F1 {} 0 R /F2 {} 0 R /F3 {} 0 R >> >> /Contents {content_obj} 0 R >>",
            font_ids[0], font_ids[1], font_ids[2]
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{stream}endstream", stream.len()));
    }
    let info_obj = objects.len() + 1;
    objects.push(format!(
        "<< /Title ({}) /Producer (Compasify Native Docs) >>",
        pdf_escape(&transliterate(title))
    ));

    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info {info_obj} 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn transliterates_vietnamese() {
        assert_eq!(transliterate("Tiếng Việt đẹp Đà Nẵng"), "Tieng Viet dep Da Nang");
    }

    #[test]
    fn writes_a_valid_looking_pdf() {
        let doc = json!({
            "type": "doc",
            "content": [
                { "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": "Kế hoạch" }] },
                { "type": "paragraph", "content": [{ "type": "text", "text": "Nội dung (quan trọng)" }] },
                { "type": "codeBlock", "content": [{ "type": "text", "text": "fn main() {}" }] }
            ]
        });
        let pdf = to_pdf("Tài liệu", &doc, true, &HashMap::new());
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("(Ke hoach) Tj"));
        assert!(text.contains("Noi dung \\(quan trong\\)"));
        assert!(text.trim_end().ends_with("%%EOF"));
    }
}
