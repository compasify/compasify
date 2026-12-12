use std::collections::HashMap;
use std::sync::LazyLock;

use krilla::Document;
use krilla::geom::{Point, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::text::{Font as PdfFont, TextDirection};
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

/// Folds accented Latin letters to ASCII for the download filename.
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
    fn embedded(self) -> PdfFont {
        static REGULAR: LazyLock<PdfFont> =
            LazyLock::new(|| embedded_font(include_bytes!("../../resources/fonts/NotoSans-Regular.ttf")));
        static BOLD: LazyLock<PdfFont> =
            LazyLock::new(|| embedded_font(include_bytes!("../../resources/fonts/NotoSans-Bold.ttf")));
        static MONO: LazyLock<PdfFont> =
            LazyLock::new(|| embedded_font(include_bytes!("../../resources/fonts/NotoSansMono-Regular.ttf")));
        match self {
            Self::Regular => REGULAR.clone(),
            Self::Bold => BOLD.clone(),
            Self::Mono => MONO.clone(),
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

fn embedded_font(bytes: &'static [u8]) -> PdfFont {
    PdfFont::new(bytes.to_vec().into(), 0).expect("bundled Docs PDF font is valid")
}

struct Line {
    font: Font,
    size: f32,
    indent: f32,
    text: String,
    space_before: f32,
}

enum Block {
    Text(Line),
    Image { image: Image, size: Size, indent: f32 },
}

struct Layout<'a> {
    blocks: Vec<Block>,
    issue_summaries: &'a HashMap<String, String>,
    include_assets: bool,
    images: &'a HashMap<String, Image>,
}

impl Layout<'_> {
    fn push_wrapped(&mut self, text: &str, font: Font, size: f32, indent: f32, space_before: f32) {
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
        self.blocks.push(Block::Text(Line {
            font,
            size,
            indent,
            text,
            space_before: if *first { space_before } else { 0.0 },
        }));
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
                let mut text = prefix.to_owned();
                for child in children(node) {
                    if self.include_assets && is_media(child) {
                        if !text.trim().is_empty() {
                            self.push_wrapped(&text, Font::Regular, 11.0, indent, 6.0);
                        }
                        text.clear();
                        self.media(child, indent);
                    } else {
                        text.push_str(&self.inline_node(child));
                    }
                }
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
                    self.table_media(row, indent);
                }
            }
            "horizontalRule" => self.push_wrapped(
                "----------------------------------------",
                Font::Regular,
                11.0,
                indent,
                8.0,
            ),
            "image" | "mediaEmbed" => self.media(node, indent),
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

    fn media(&mut self, node: &Value, indent: f32) {
        if !self.include_assets {
            return;
        }
        if let Some(image) = attr(node, "src").and_then(|src| self.images.get(&src)) {
            let (width, height) = image.size();
            let (width, height) = (width as f32, height as f32);
            let scale = (0.75_f32)
                .min((PAGE_WIDTH - 2.0 * MARGIN - indent).max(1.0) / width)
                .min((PAGE_HEIGHT - 2.0 * MARGIN - 6.0) / height);
            if let Some(size) = Size::from_wh(width * scale, height * scale) {
                self.blocks.push(Block::Image {
                    image: image.clone(),
                    size,
                    indent,
                });
                return;
            }
        }
        let name = attr(node, "alt")
            .or_else(|| attr(node, "filename"))
            .unwrap_or_else(|| "Attachment".to_owned());
        self.push_wrapped(&format!("[{name}]"), Font::Regular, 10.0, indent, 6.0);
    }

    fn table_media(&mut self, node: &Value, indent: f32) {
        for child in children(node) {
            if is_media(child) {
                self.media(child, indent);
            } else {
                self.table_media(child, indent);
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

fn is_media(node: &Value) -> bool {
    matches!(node.get("type").and_then(Value::as_str), Some("image" | "mediaEmbed"))
}

pub fn media_sources(doc: &Value) -> impl Iterator<Item = String> {
    let mut nodes = vec![doc];
    std::iter::from_fn(move || {
        while let Some(node) = nodes.pop() {
            nodes.extend(children(node).iter().rev());
            if is_media(node)
                && let Some(src) = attr(node, "src")
            {
                return Some(src);
            }
        }
        None
    })
}

pub fn pdf_image(bytes: Vec<u8>) -> Option<Image> {
    let image = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Image::from_png(bytes.into(), true)
    } else if bytes.starts_with(b"\xff\xd8") {
        Image::from_jpeg(bytes.into(), true)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Image::from_gif(bytes.into(), true)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Image::from_webp(bytes.into(), true)
    } else {
        return None;
    }
    .ok()?;
    let (width, height) = image.size();
    (width > 0 && height > 0 && u64::from(width) * u64::from(height) <= 20_000_000).then_some(image)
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

pub fn to_pdf(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    images: &HashMap<String, Image>,
) -> laravel::Result<Vec<u8>> {
    let mut layout = Layout {
        blocks: Vec::new(),
        issue_summaries,
        include_assets,
        images,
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
    let mut document = Document::new();
    document.set_metadata(Metadata::new().title(title.to_owned()));
    let mut blocks = layout.blocks.into_iter().peekable();
    loop {
        let mut page = document.start_page_with(PageSettings::from_wh(PAGE_WIDTH, PAGE_HEIGHT).unwrap());
        let mut surface = page.surface();
        let mut y = MARGIN;
        while let Some(block) = blocks.peek() {
            let height = match block {
                Block::Text(line) => line.space_before + line.size * 1.4,
                Block::Image { size, .. } => 6.0 + size.height(),
            };
            if y + height > PAGE_HEIGHT - MARGIN && y > MARGIN {
                break;
            }
            match blocks.next().unwrap() {
                Block::Text(line) if !line.text.is_empty() => surface.draw_text(
                    Point::from_xy(MARGIN + line.indent, y + line.space_before + line.size),
                    line.font.embedded(),
                    line.size,
                    &line.text,
                    false,
                    TextDirection::Auto,
                ),
                Block::Text(_) => {}
                Block::Image { image, size, indent } => {
                    surface.push_transform(&Transform::from_translate(MARGIN + indent, y + 6.0));
                    surface.draw_image(image, size);
                    surface.pop();
                }
            }
            y += height;
        }
        surface.finish();
        page.finish();
        if blocks.peek().is_none() {
            break;
        }
    }
    document.finish().map_err(|err| {
        tracing::error!(?err, "Could not generate Docs PDF");
        laravel::abort(500)
    })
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
        let pdf = to_pdf("Tài liệu", &doc, true, &HashMap::new(), &HashMap::new()).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-"));
        assert!(text.contains("/ToUnicode"));
        assert!(text.trim_end().ends_with("%%EOF"));
    }
}
