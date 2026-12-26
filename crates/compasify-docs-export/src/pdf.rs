use std::collections::HashMap;
use std::sync::LazyLock;

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
pub use krilla::image::Image as PdfImage;
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::text::{Font as PdfFont, TextDirection};
use serde_json::Value;

use compasify_richtext::MacroRenderContext;
use compasify_richtext::tiptap;

const PAGE_WIDTH: f32 = 595.0;
const PAGE_HEIGHT: f32 = 842.0;
const MARGIN_X: f32 = 52.0;
const CONTENT_WIDTH: f32 = PAGE_WIDTH - 2.0 * MARGIN_X;
const HEADER_TOP: f32 = 18.0;
const HEADER_HEIGHT: f32 = 24.0;
const CONTENT_TOP: f32 = 56.0;
const CONTENT_BOTTOM: f32 = 786.0;
const FOOTER_TOP: f32 = 798.0;
const FOOTER_HEIGHT: f32 = 24.0;

const COLOR_TEXT: [u8; 3] = [23, 43, 77];
const COLOR_MUTED: [u8; 3] = [98, 111, 134];
const COLOR_LINK: [u8; 3] = [12, 102, 228];
const COLOR_BORDER: [u8; 3] = [203, 213, 225];
const COLOR_CODE_BG: [u8; 3] = [244, 245, 247];
const COLOR_HEADER_BG: [u8; 3] = [241, 245, 249];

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
h1, h2, h3, h4, h5, h6 {{ line-height: 1.25; margin: 1.6em 0 0.6em; }}
h1.doc-title {{ font-size: 2.2em; margin-top: 0; }}
a {{ color: #0c66e4; }}
pre {{ background: #f4f5f7; border: 1px solid #dfe1e6; border-radius: 6px; padding: 12px 16px; overflow-x: auto; }}
code {{ font-family: "SFMono-Regular", Consolas, "Liberation Mono", monospace; font-size: 0.92em; }}
p code, li code, td code, th code {{ background: #f1f5f9; padding: 0.1em 0.35em; border-radius: 4px; }}
blockquote {{ border-left: 3px solid #dfe1e6; margin: 1em 0; padding-left: 1em; color: #44546f; }}
table {{ border-collapse: collapse; width: 100%; margin: 1em 0; }}
th, td {{ border: 1px solid #dfe1e6; padding: 6px 10px; text-align: left; vertical-align: top; }}
th {{ background: #f7f8f9; font-weight: 600; }}
img, video {{ max-width: 100%; border-radius: 6px; }}
.callout {{ display: flex; gap: 10px; border-left: 4px solid #0c66e4; border-radius: 6px; padding: 12px 14px; margin: 1em 0; background: #e9f2ff; }}
.callout-warning {{ border-left-color: #d97706; background: #fff7d6; }}
.callout-success {{ border-left-color: #16a34a; background: #dcfff1; }}
.callout-danger {{ border-left-color: #dc2626; background: #ffeceb; }}
.callout-neutral {{ border-left-color: #64748b; background: #f1f2f4; }}
.callout-body > :first-child {{ margin-top: 0; }}
.callout-body > :last-child {{ margin-bottom: 0; }}
details.toggle-block {{ border: 1px solid #dfe1e6; border-radius: 6px; padding: 8px 12px; margin: 1em 0; }}
details.toggle-block summary {{ font-weight: 600; cursor: pointer; }}
ul.task-list {{ list-style: none; padding-left: 0.5em; }}
ul.task-list li {{ display: flex; gap: 8px; align-items: baseline; }}
ul.task-list li > div > p {{ margin: 0; }}
.issue-embed {{ display: inline-block; border: 1px solid #dfe1e6; border-radius: 4px; padding: 0 6px; font-size: 0.9em; background: #f7f8f9; }}
.status-badge {{ display: inline-block; border-radius: 4px; padding: 1px 7px; font-size: 0.8em; font-weight: 600; background: #f1f2f4; color: #172b4d; }}
.status-badge-blue {{ background: #e9f2ff; color: #0c66e4; }}
.status-badge-green {{ background: #dcfff1; color: #15803d; }}
.status-badge-yellow {{ background: #fff7d6; color: #b45309; }}
.status-badge-red {{ background: #ffeceb; color: #b91c1c; }}
.status-badge-purple {{ background: #f3e8ff; color: #7e22ce; }}
.date-inline {{ display: inline-block; background: #f1f5f9; border-radius: 4px; padding: 0 6px; font-size: 0.9em; }}
.mermaid-block, .math-block {{ background: #f8fafc; border: 1px solid #cbd5e1; }}
.layout-columns {{ display: grid; gap: 1rem; margin: 1em 0; }}
.layout-column {{ border: 1px solid #e2e8f0; border-radius: 6px; padding: 10px 12px; }}
.tabs-block {{ border: 1px solid #dfe1e6; border-radius: 6px; padding: 10px 12px; margin: 1em 0; }}
.tab-panel + .tab-panel {{ border-top: 1px solid #e2e8f0; margin-top: 10px; padding-top: 10px; }}
.doc-excerpt, .excerpt-include {{ border-left: 3px solid #cbd5e1; padding-left: 12px; margin: 1em 0; }}
.excerpt-restricted {{ color: #64748b; font-style: italic; }}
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

#[derive(Clone, Debug, PartialEq)]
pub struct PdfLayoutBox {
    pub page: usize,
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub text: Option<String>,
}

pub struct PdfSection<'a> {
    pub title: &'a str,
    pub doc: &'a Value,
    pub issue_summaries: &'a HashMap<String, String>,
    pub images: &'a HashMap<String, Image>,
    pub macros: &'a MacroRenderContext,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Font {
    Regular,
    Bold,
    Mono,
}

impl Font {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Regular => include_bytes!("../../../resources/fonts/NotoSans-Regular.ttf"),
            Self::Bold => include_bytes!("../../../resources/fonts/NotoSans-Bold.ttf"),
            Self::Mono => include_bytes!("../../../resources/fonts/NotoSansMono-Regular.ttf"),
        }
    }

    fn embedded(self) -> PdfFont {
        static REGULAR: LazyLock<PdfFont> = LazyLock::new(|| embedded_font(Font::Regular.bytes()));
        static BOLD: LazyLock<PdfFont> = LazyLock::new(|| embedded_font(Font::Bold.bytes()));
        static MONO: LazyLock<PdfFont> = LazyLock::new(|| embedded_font(Font::Mono.bytes()));
        match self {
            Self::Regular => REGULAR.clone(),
            Self::Bold => BOLD.clone(),
            Self::Mono => MONO.clone(),
        }
    }

    fn metrics(self) -> &'static TtfMetrics {
        static REGULAR_METRICS: LazyLock<TtfMetrics> = LazyLock::new(|| TtfMetrics::parse(Font::Regular.bytes()));
        static BOLD_METRICS: LazyLock<TtfMetrics> = LazyLock::new(|| TtfMetrics::parse(Font::Bold.bytes()));
        static MONO_METRICS: LazyLock<TtfMetrics> = LazyLock::new(|| TtfMetrics::parse(Font::Mono.bytes()));
        match self {
            Self::Regular => &REGULAR_METRICS,
            Self::Bold => &BOLD_METRICS,
            Self::Mono => &MONO_METRICS,
        }
    }

    fn text_width(self, text: &str, size: f32) -> f32 {
        self.metrics().text_width(text, size)
    }

    fn char_width(self, ch: char, size: f32) -> f32 {
        self.metrics().char_width(ch, size)
    }
}

fn embedded_font(bytes: &'static [u8]) -> PdfFont {
    PdfFont::new(bytes.to_vec().into(), 0).expect("bundled Docs PDF font is valid")
}

struct TtfMetrics {
    units_per_em: f32,
    advances: Vec<u16>,
    cmap_fmt4: Vec<CmapFmt4Seg>,
    cmap_fmt12: Vec<CmapFmt12Group>,
}

struct CmapFmt4Seg {
    start_code: u16,
    end_code: u16,
    id_delta: i16,
    id_range_offset: u16,
    offset_pos: usize,
    raw_table: &'static [u8],
}

struct CmapFmt12Group {
    start_char: u32,
    end_char: u32,
    start_glyph: u32,
}

impl TtfMetrics {
    fn parse(data: &'static [u8]) -> Self {
        let mut units_per_em = 1000.0;
        let mut num_h_metrics = 0usize;
        let mut tables: HashMap<[u8; 4], &'static [u8]> = HashMap::new();

        if data.len() >= 12 {
            let num_tables = read_u16(data, 4) as usize;
            for i in 0..num_tables {
                let rec = 12 + i * 16;
                if rec + 16 > data.len() {
                    break;
                }
                let tag: [u8; 4] = [data[rec], data[rec + 1], data[rec + 2], data[rec + 3]];
                let offset = read_u32(data, rec + 8) as usize;
                let length = read_u32(data, rec + 12) as usize;
                if offset.saturating_add(length) <= data.len() {
                    tables.insert(tag, &data[offset..offset + length]);
                }
            }
        }

        if let Some(head) = tables.get(b"head")
            && head.len() >= 20
        {
            let upem = read_u16(head, 18);
            if upem > 0 {
                units_per_em = upem as f32;
            }
        }
        if let Some(hhea) = tables.get(b"hhea")
            && hhea.len() >= 36
        {
            num_h_metrics = read_u16(hhea, 34) as usize;
        }
        let mut advances = Vec::new();
        if let Some(hmtx) = tables.get(b"hmtx") {
            let count = num_h_metrics.min(hmtx.len() / 4);
            advances.reserve(count);
            for i in 0..count {
                advances.push(read_u16(hmtx, i * 4));
            }
        }

        let mut cmap_fmt4 = Vec::new();
        let mut cmap_fmt12 = Vec::new();
        if let Some(cmap) = tables.get(b"cmap")
            && cmap.len() >= 4
        {
            let num_subtables = read_u16(cmap, 2) as usize;
            let mut best4: Option<usize> = None;
            let mut best12: Option<usize> = None;
            for i in 0..num_subtables {
                let rec = 4 + i * 8;
                if rec + 8 > cmap.len() {
                    break;
                }
                let platform = read_u16(cmap, rec);
                let encoding = read_u16(cmap, rec + 2);
                let sub_off = read_u32(cmap, rec + 4) as usize;
                if sub_off + 2 > cmap.len() {
                    continue;
                }
                let fmt = read_u16(cmap, sub_off);
                let is_unicode = (platform == 3 && (encoding == 10 || encoding == 1)) || platform == 0;
                if is_unicode {
                    if fmt == 12 && best12.is_none() {
                        best12 = Some(sub_off);
                    } else if fmt == 4 && best4.is_none() {
                        best4 = Some(sub_off);
                    }
                }
            }
            if let Some(off) = best12
                && off + 16 <= cmap.len()
            {
                let num_groups = read_u32(cmap, off + 12) as usize;
                for i in 0..num_groups {
                    let g = off + 16 + i * 12;
                    if g + 12 > cmap.len() {
                        break;
                    }
                    cmap_fmt12.push(CmapFmt12Group {
                        start_char: read_u32(cmap, g),
                        end_char: read_u32(cmap, g + 4),
                        start_glyph: read_u32(cmap, g + 8),
                    });
                }
            }
            if let Some(off) = best4
                && off + 14 <= cmap.len()
            {
                let seg_count = (read_u16(cmap, off + 6) / 2) as usize;
                let end_base = off + 14;
                let start_base = end_base + seg_count * 2 + 2;
                let delta_base = start_base + seg_count * 2;
                let range_base = delta_base + seg_count * 2;
                if range_base + seg_count * 2 <= cmap.len() {
                    for i in 0..seg_count {
                        cmap_fmt4.push(CmapFmt4Seg {
                            end_code: read_u16(cmap, end_base + i * 2),
                            start_code: read_u16(cmap, start_base + i * 2),
                            id_delta: read_u16(cmap, delta_base + i * 2) as i16,
                            id_range_offset: read_u16(cmap, range_base + i * 2),
                            offset_pos: range_base + i * 2,
                            raw_table: cmap,
                        });
                    }
                }
            }
        }

        Self {
            units_per_em,
            advances,
            cmap_fmt4,
            cmap_fmt12,
        }
    }

    fn glyph_id(&self, ch: char) -> u16 {
        let cp = ch as u32;
        if !self.cmap_fmt12.is_empty() {
            for g in &self.cmap_fmt12 {
                if cp >= g.start_char && cp <= g.end_char {
                    return (g.start_glyph + (cp - g.start_char)) as u16;
                }
            }
        }
        if cp <= 0xFFFF {
            let code = cp as u16;
            for seg in &self.cmap_fmt4 {
                if code >= seg.start_code && code <= seg.end_code {
                    if seg.id_range_offset == 0 {
                        return code.wrapping_add(seg.id_delta as u16);
                    }
                    let idx = seg.offset_pos + seg.id_range_offset as usize + ((code - seg.start_code) as usize * 2);
                    if idx + 2 <= seg.raw_table.len() {
                        let gid = read_u16(seg.raw_table, idx);
                        if gid != 0 {
                            return gid.wrapping_add(seg.id_delta as u16);
                        }
                    }
                    return 0;
                }
            }
        }
        0
    }

    fn char_width(&self, ch: char, size: f32) -> f32 {
        if is_zero_width_mark(ch) {
            return 0.0;
        }
        let gid = self.glyph_id(ch) as usize;
        let raw_adv = if self.advances.is_empty() {
            (self.units_per_em * 0.52) as u16
        } else if gid < self.advances.len() {
            self.advances[gid]
        } else {
            *self.advances.last().unwrap_or(&500)
        };
        (raw_adv as f32 / self.units_per_em) * size
    }

    fn text_width(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.char_width(c, size)).sum()
    }
}

fn is_zero_width_mark(c: char) -> bool {
    matches!(
        c as u32,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0xFE20..=0xFE2F | 0x200B..=0x200D | 0xFEFF
    )
}

fn read_u16(data: &[u8], idx: usize) -> u16 {
    u16::from_be_bytes([data[idx], data[idx + 1]])
}

fn read_u32(data: &[u8], idx: usize) -> u32 {
    u32::from_be_bytes([data[idx], data[idx + 1], data[idx + 2], data[idx + 3]])
}

#[derive(Clone, Debug)]
struct TextSpan {
    text: String,
    font: Font,
    size: f32,
    italic: bool,
    underline: bool,
    strike: bool,
    color: [u8; 3],
    bg: Option<[u8; 3]>,
    y_offset: f32,
}

impl TextSpan {
    fn plain(text: impl Into<String>, font: Font, size: f32, color: [u8; 3]) -> Self {
        Self {
            text: text.into(),
            font,
            size,
            italic: false,
            underline: false,
            strike: false,
            color,
            bg: None,
            y_offset: 0.0,
        }
    }

    fn width(&self) -> f32 {
        let pad = if self.bg.is_some() { 4.0 } else { 0.0 };
        self.font.text_width(&self.text, self.size) + pad
    }
}

#[derive(Clone)]
enum CalloutTone {
    Info,
    Warning,
    Success,
    Danger,
    Neutral,
}

impl CalloutTone {
    fn parse(raw: &str) -> Self {
        match raw {
            "warning" => Self::Warning,
            "success" => Self::Success,
            "danger" => Self::Danger,
            "neutral" => Self::Neutral,
            _ => Self::Info,
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Success => "SUCCESS",
            Self::Danger => "DANGER",
            Self::Neutral => "NOTE",
        }
    }

    fn bg(&self) -> [u8; 3] {
        match self {
            Self::Info => [233, 242, 255],
            Self::Warning => [255, 247, 214],
            Self::Success => [220, 255, 241],
            Self::Danger => [255, 236, 235],
            Self::Neutral => [241, 242, 244],
        }
    }

    fn accent(&self) -> [u8; 3] {
        match self {
            Self::Info => [12, 102, 228],
            Self::Warning => [217, 119, 6],
            Self::Success => [22, 163, 74],
            Self::Danger => [220, 38, 38],
            Self::Neutral => [100, 116, 139],
        }
    }
}

#[derive(Clone)]
struct TableCellLayout {
    col_start: usize,
    col_span: usize,
    lines: Vec<Vec<TextSpan>>,
    is_header: bool,
}

#[derive(Clone)]
struct TableRowLayout {
    cells: Vec<TableCellLayout>,
    col_widths: Vec<f32>,
    height: f32,
    is_header_row: bool,
}

#[derive(Clone)]
enum BoxFrameStyle {
    Callout {
        bg: [u8; 3],
        accent: [u8; 3],
    },
    Code {
        bg: [u8; 3],
        border: [u8; 3],
        header_bg: Option<[u8; 3]>,
        header_label: Option<String>,
    },
}

#[derive(Clone)]
enum LayoutItem {
    Heading {
        level: u8,
        title: String,
        lines: Vec<Vec<TextSpan>>,
        size: f32,
        x: f32,
        width: f32,
        space_before: f32,
        rule_below: bool,
        section_marker: Option<usize>,
        heading_marker: Option<usize>,
    },
    Line {
        kind: &'static str,
        spans: Vec<TextSpan>,
        x: f32,
        width: f32,
        line_height: f32,
        space_before: f32,
        quote_bar: bool,
        right_label: Option<String>,
    },
    FrameLine {
        kind: &'static str,
        style: BoxFrameStyle,
        spans: Vec<TextSpan>,
        x: f32,
        width: f32,
        line_height: f32,
        is_first: bool,
        is_last: bool,
        space_before: f32,
        space_after: f32,
    },
    TableRow {
        x: f32,
        width: f32,
        row: TableRowLayout,
        space_before: f32,
    },
    ColumnsRow {
        columns: Vec<Vec<LayoutItem>>,
        space_before: f32,
    },
    Image {
        image: Image,
        size: Size,
        x: f32,
        space_before: f32,
    },
    Rule {
        x: f32,
        width: f32,
        space_before: f32,
    },
    PageBreak,
    TocPlaceholder {
        entries: Vec<TocEntry>,
    },
}

#[derive(Clone)]
struct TocEntry {
    level: u8,
    text: String,
    section_idx: Option<usize>,
    heading_idx: Option<usize>,
    page_num: Option<usize>,
}

struct DocCollector<'a> {
    items: Vec<LayoutItem>,
    issue_summaries: &'a HashMap<String, String>,
    include_assets: bool,
    images: &'a HashMap<String, Image>,
    macros: &'a MacroRenderContext,
    macro_depth: usize,
    section_idx: Option<usize>,
    heading_counter: usize,
    collected_headings: Vec<(usize, u8, String)>,
}

impl<'a> DocCollector<'a> {
    fn new(
        issue_summaries: &'a HashMap<String, String>,
        include_assets: bool,
        images: &'a HashMap<String, Image>,
        macros: &'a MacroRenderContext,
        macro_depth: usize,
        section_idx: Option<usize>,
    ) -> Self {
        Self {
            items: Vec::new(),
            issue_summaries,
            include_assets,
            images,
            macros,
            macro_depth,
            section_idx,
            heading_counter: 0,
            collected_headings: Vec::new(),
        }
    }

    fn collect_doc(&mut self, title: &str, doc: &Value, emit_toc_inline: bool, start_with_section_marker: bool) {
        if !title.trim().is_empty() {
            let clean = title.trim().to_owned();
            let lines = wrap_spans(
                &[TextSpan::plain(clean.clone(), Font::Bold, 20.0, COLOR_TEXT)],
                CONTENT_WIDTH,
            );
            self.items.push(LayoutItem::Heading {
                level: 1,
                title: clean,
                lines,
                size: 20.0,
                x: MARGIN_X,
                width: CONTENT_WIDTH,
                space_before: 4.0,
                rule_below: true,
                section_marker: if start_with_section_marker {
                    self.section_idx
                } else {
                    None
                },
                heading_marker: None,
            });
        }

        let headings = tiptap::extract_headings(doc);
        for node in children(doc) {
            if node.get("type").and_then(Value::as_str) == Some("tocBlock") {
                if emit_toc_inline && !headings.is_empty() {
                    let entries = headings
                        .iter()
                        .enumerate()
                        .map(|(idx, h)| TocEntry {
                            level: h.level,
                            text: h.text.clone(),
                            section_idx: self.section_idx,
                            heading_idx: Some(idx),
                            page_num: None,
                        })
                        .collect();
                    self.items.push(LayoutItem::TocPlaceholder { entries });
                }
            } else {
                self.block(node, MARGIN_X, CONTENT_WIDTH, &[], false);
            }
        }
    }

    fn block(&mut self, node: &Value, x: f32, width: f32, prefix: &[TextSpan], quote_bar: bool) {
        let node_type = node.get("type").and_then(Value::as_str).unwrap_or_default();
        match node_type {
            "heading" => {
                let level = node
                    .get("attrs")
                    .and_then(|a| a.get("level"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .clamp(1, 6) as u8;
                let size = match level {
                    1 => 17.0,
                    2 => 14.0,
                    3 => 12.0,
                    _ => 11.0,
                };
                let spans = self.inline_spans(node, Font::Bold, size, COLOR_TEXT, false);
                let title_text: String = spans.iter().map(|s| s.text.as_str()).collect();
                let marker = if (1..=3).contains(&level) && !title_text.trim().is_empty() {
                    let idx = self.heading_counter;
                    self.heading_counter += 1;
                    self.collected_headings.push((idx, level, title_text.trim().to_owned()));
                    Some(idx)
                } else {
                    None
                };
                let lines = wrap_spans(&spans, width);
                self.items.push(LayoutItem::Heading {
                    level,
                    title: title_text,
                    lines,
                    size,
                    x,
                    width,
                    space_before: 10.0,
                    rule_below: false,
                    section_marker: None,
                    heading_marker: marker,
                });
            }
            "paragraph" => {
                let mut spans: Vec<TextSpan> = prefix.to_vec();
                let mut has_content = !spans.is_empty();
                for child in children(node) {
                    if self.include_assets && is_media(child) {
                        if has_content && !spans_blank(&spans) {
                            self.emit_paragraph_lines(&spans, x, width, 10.5, 5.0, quote_bar, "paragraph");
                        }
                        spans.clear();
                        has_content = false;
                        self.media(child, x, width);
                    } else {
                        let mut child_spans = self.inline_node_spans(child, Font::Regular, 10.5, COLOR_TEXT, false);
                        if !child_spans.is_empty() {
                            has_content = true;
                            spans.append(&mut child_spans);
                        }
                    }
                }
                if has_content && !spans_blank(&spans) {
                    self.emit_paragraph_lines(&spans, x, width, 10.5, 5.0, quote_bar, "paragraph");
                }
            }
            "bulletList" | "orderedList" | "taskList" => {
                let start = node
                    .get("attrs")
                    .and_then(|a| a.get("start"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                let marker_indent = 16.0;
                for (i, item) in children(node).iter().enumerate() {
                    let marker_span = match node_type {
                        "orderedList" => {
                            TextSpan::plain(format!("{}. ", start + i as u64), Font::Bold, 10.5, COLOR_TEXT)
                        }
                        "taskList" => {
                            let checked = item
                                .get("attrs")
                                .and_then(|a| a.get("checked"))
                                .and_then(Value::as_bool)
                                == Some(true);
                            TextSpan::plain(
                                if checked { "[x] " } else { "[ ] " },
                                Font::Mono,
                                9.5,
                                if checked { [22, 163, 74] } else { COLOR_MUTED },
                            )
                        }
                        _ => TextSpan::plain("• ", Font::Bold, 10.5, COLOR_TEXT),
                    };
                    let inner_x = x + marker_indent;
                    let inner_w = (width - marker_indent).max(60.0);
                    for (j, child) in children(item).iter().enumerate() {
                        if j == 0 {
                            self.block(child, inner_x, inner_w, &[marker_span.clone()], quote_bar);
                        } else {
                            self.block(child, inner_x, inner_w, &[], quote_bar);
                        }
                    }
                }
            }
            "blockquote" => {
                let inner_x = x + 14.0;
                let inner_w = (width - 14.0).max(60.0);
                for child in children(node) {
                    self.block(child, inner_x, inner_w, &[], true);
                }
            }
            "callout" => {
                let tone = CalloutTone::parse(
                    node.get("attrs")
                        .and_then(|a| a.get("tone"))
                        .and_then(Value::as_str)
                        .unwrap_or("info"),
                );
                let pad_x = 14.0;
                let inner_w = (width - pad_x - 10.0).max(60.0);
                let mut lines: Vec<Vec<TextSpan>> = Vec::new();
                lines.push(vec![TextSpan::plain(tone.label(), Font::Bold, 9.5, tone.accent())]);
                for child in children(node) {
                    let mut child_lines = self.collect_wrapped_lines(child, inner_w, 10.0, COLOR_TEXT);
                    lines.append(&mut child_lines);
                }
                if lines.is_empty() {
                    lines.push(vec![TextSpan::plain(" ", Font::Regular, 10.0, COLOR_TEXT)]);
                }
                let style = BoxFrameStyle::Callout {
                    bg: tone.bg(),
                    accent: tone.accent(),
                };
                let count = lines.len();
                for (idx, line_spans) in lines.into_iter().enumerate() {
                    self.items.push(LayoutItem::FrameLine {
                        kind: "callout",
                        style: style.clone(),
                        spans: line_spans,
                        x,
                        width,
                        line_height: 15.0,
                        is_first: idx == 0,
                        is_last: idx + 1 == count,
                        space_before: if idx == 0 { 8.0 } else { 0.0 },
                        space_after: if idx + 1 == count { 6.0 } else { 0.0 },
                    });
                }
            }
            "toggleBlock" => {
                let title = attr(node, "title").unwrap_or_else(|| "Toggle".to_owned());
                let title_spans = vec![TextSpan::plain(format!("▸ {title}"), Font::Bold, 10.5, COLOR_TEXT)];
                self.emit_paragraph_lines(&title_spans, x, width, 10.5, 6.0, quote_bar, "paragraph");
                let inner_x = x + 12.0;
                let inner_w = (width - 12.0).max(60.0);
                for child in children(node) {
                    self.block(child, inner_x, inner_w, &[], quote_bar);
                }
            }
            "codeBlock" => {
                let lang = attr(node, "language");
                let code = raw_text(node);
                if lang.as_deref().is_some_and(|l| l.eq_ignore_ascii_case("mermaid")) {
                    self.push_framed_code("mermaid_block", Some("Mermaid Diagram"), &code, x, width, true);
                } else {
                    let label = match (attr(node, "filename"), lang) {
                        (Some(f), Some(l)) => Some(format!("{f} ({l})")),
                        (Some(f), None) => Some(f),
                        (None, Some(l)) => Some(l),
                        (None, None) => None,
                    };
                    self.push_framed_code("code_block", label.as_deref(), &code, x, width, false);
                }
            }
            "drawioBlock" => {
                let title = attr(node, "title").unwrap_or_default();
                self.push_framed_code("mermaid_block", Some("draw.io Diagram"), &title, x, width, true);
            }
            "mermaidBlock" => {
                let code = attr(node, "code").unwrap_or_default();
                let kind_hint = code
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .map(|l| l.trim().split_whitespace().next().unwrap_or("diagram"))
                    .unwrap_or("diagram");
                let title = format!("Mermaid Diagram · {kind_hint}");
                self.push_framed_code("mermaid_block", Some(&title), &code, x, width, true);
            }
            "mathBlock" => {
                let latex = attr(node, "latex").unwrap_or_default();
                self.push_framed_code("math_block", Some("Formula (LaTeX)"), &latex, x, width, false);
            }
            "table" => {
                self.push_table(node, x, width);
            }
            "layoutColumns" => {
                let col_nodes: Vec<&Value> = children(node)
                    .iter()
                    .filter(|c| c.get("type").and_then(Value::as_str) == Some("layoutColumn"))
                    .collect();
                if col_nodes.is_empty() {
                    return;
                }
                let count = col_nodes.len().clamp(1, 3);
                let gutter = 12.0;
                let col_w = ((width - gutter * (count as f32 - 1.0)) / count as f32).max(60.0);
                let mut col_items = Vec::with_capacity(count);
                for (idx, col) in col_nodes.into_iter().take(3).enumerate() {
                    let col_x = x + idx as f32 * (col_w + gutter);
                    let mut sub = DocCollector::new(
                        self.issue_summaries,
                        self.include_assets,
                        self.images,
                        self.macros,
                        self.macro_depth,
                        self.section_idx,
                    );
                    for child in children(col) {
                        sub.block(child, col_x, col_w, &[], false);
                    }
                    col_items.push(sub.items);
                }
                self.items.push(LayoutItem::ColumnsRow {
                    columns: col_items,
                    space_before: 8.0,
                });
            }
            "tabsBlock" => {
                for panel in children(node) {
                    if panel.get("type").and_then(Value::as_str) != Some("tabPanel") {
                        continue;
                    }
                    let title = attr(panel, "title").unwrap_or_else(|| "Tab".to_owned());
                    let header = match attr(panel, "language") {
                        Some(lang) => format!("[{title} · {lang}]"),
                        None => format!("[{title}]"),
                    };
                    self.emit_paragraph_lines(
                        &[TextSpan::plain(header, Font::Bold, 10.0, COLOR_LINK)],
                        x,
                        width,
                        10.0,
                        8.0,
                        false,
                        "paragraph",
                    );
                    let inner_x = x + 10.0;
                    let inner_w = (width - 10.0).max(60.0);
                    for child in children(panel) {
                        self.block(child, inner_x, inner_w, &[], false);
                    }
                }
            }
            "excerpt" => {
                if let Some(name) = attr(node, "name") {
                    self.emit_paragraph_lines(
                        &[TextSpan::plain(
                            format!("Excerpt: {name}"),
                            Font::Bold,
                            9.5,
                            COLOR_MUTED,
                        )],
                        x,
                        width,
                        9.5,
                        6.0,
                        true,
                        "paragraph",
                    );
                }
                let inner_x = x + 10.0;
                let inner_w = (width - 10.0).max(60.0);
                for child in children(node) {
                    self.block(child, inner_x, inner_w, &[], true);
                }
            }
            "excerptInclude" => {
                if let Some(page_id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64) {
                    let excerpt_name = attr(node, "excerpt_name");
                    let key = MacroRenderContext::excerpt_key(page_id, excerpt_name.as_deref());
                    if self.macro_depth == 0
                        && let Some(resolved) = self.macros.excerpts.get(&key)
                        && !resolved.restricted
                        && let Some(content_doc) = &resolved.content_doc
                    {
                        let mut sub = DocCollector::new(
                            self.issue_summaries,
                            self.include_assets,
                            self.images,
                            self.macros,
                            self.macro_depth + 1,
                            self.section_idx,
                        );
                        for child in children(content_doc) {
                            sub.block(child, x + 10.0, (width - 10.0).max(60.0), &[], true);
                        }
                        self.items.extend(sub.items);
                    } else {
                        self.emit_paragraph_lines(
                            &[TextSpan::plain("[Restricted Page]", Font::Regular, 10.0, COLOR_MUTED)],
                            x,
                            width,
                            10.0,
                            6.0,
                            true,
                            "paragraph",
                        );
                    }
                }
            }
            "contentByLabel" => {
                let key = MacroRenderContext::content_by_label_key(node);
                if let Some(entries) = self.macros.content_by_label.get(&key) {
                    for entry in entries {
                        let mut spans = vec![
                            TextSpan::plain("• ", Font::Bold, 10.0, COLOR_TEXT),
                            TextSpan {
                                underline: true,
                                ..TextSpan::plain(entry.title.clone(), Font::Regular, 10.0, COLOR_LINK)
                            },
                        ];
                        if let Some(ex) = &entry.excerpt_text
                            && !ex.trim().is_empty()
                        {
                            spans.push(TextSpan::plain(
                                format!(" — {}", ex.trim()),
                                Font::Regular,
                                9.5,
                                COLOR_MUTED,
                            ));
                        }
                        self.emit_paragraph_lines(
                            &spans,
                            x + 8.0,
                            (width - 8.0).max(60.0),
                            10.0,
                            3.0,
                            false,
                            "list_item",
                        );
                    }
                }
            }
            "pagePropertiesReport" => {
                let key = MacroRenderContext::page_properties_report_key(node);
                if let Some(rows) = self.macros.page_properties_reports.get(&key)
                    && !rows.is_empty()
                {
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
                    let mut header_cells = vec![serde_json::json!({
                        "type": "tableHeader",
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Title" }] }]
                    })];
                    for col in &cols {
                        header_cells.push(serde_json::json!({
                            "type": "tableHeader",
                            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": col }] }]
                        }));
                    }
                    let mut table_rows = vec![serde_json::json!({ "type": "tableRow", "content": header_cells })];
                    for row in rows {
                        let mut cells = vec![serde_json::json!({
                            "type": "tableCell",
                            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": row.title }] }]
                        })];
                        for col in &cols {
                            let val = property_lookup(&row.properties, col);
                            cells.push(serde_json::json!({
                                "type": "tableCell",
                                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": val }] }]
                            }));
                        }
                        table_rows.push(serde_json::json!({ "type": "tableRow", "content": cells }));
                    }
                    let synthetic = serde_json::json!({ "type": "table", "content": table_rows });
                    self.push_table(&synthetic, x, width);
                }
            }
            "inlineTasksReport" => {
                let key = MacroRenderContext::inline_tasks_report_key(node);
                if let Some(tasks) = self.macros.inline_tasks_reports.get(&key) {
                    for task in tasks {
                        let mut spans = vec![
                            TextSpan::plain(
                                if task.checked { "[x] " } else { "[ ] " },
                                Font::Mono,
                                9.5,
                                if task.checked { [22, 163, 74] } else { COLOR_MUTED },
                            ),
                            TextSpan::plain(task.body_text.clone(), Font::Regular, 10.0, COLOR_TEXT),
                        ];
                        if let Some(due) = &task.due_date {
                            spans.push(TextSpan::plain(format!(" ({due})"), Font::Mono, 9.0, COLOR_MUTED));
                        }
                        spans.push(TextSpan::plain(
                            format!(" — {}", task.page_title),
                            Font::Regular,
                            9.0,
                            COLOR_LINK,
                        ));
                        self.emit_paragraph_lines(
                            &spans,
                            x + 8.0,
                            (width - 8.0).max(60.0),
                            10.0,
                            3.0,
                            false,
                            "list_item",
                        );
                    }
                }
            }
            "jqlIssuesBlock" => {
                let label = attr(node, "saved_filter_name")
                    .or_else(|| attr(node, "jql"))
                    .unwrap_or_else(|| "JQL Issues".to_owned());
                let spans = [TextSpan::plain(
                    format!("[JQL Issues: {label}]"),
                    Font::Regular,
                    10.0,
                    COLOR_MUTED,
                )];
                self.emit_paragraph_lines(&spans, x, width, 10.0, 5.0, quote_bar, "paragraph");
            }
            "inlineDatabase" => {
                let db_label = node
                    .get("attrs")
                    .and_then(|a| a.get("database_id"))
                    .and_then(value_as_u64)
                    .map(|id| format!("[Database #{id}]"))
                    .unwrap_or_else(|| "[Database]".to_owned());
                let spans = [TextSpan::plain(db_label, Font::Regular, 10.0, COLOR_MUTED)];
                self.emit_paragraph_lines(&spans, x, width, 10.0, 5.0, quote_bar, "paragraph");
            }
            "syncedBlock" => {
                if node
                    .get("attrs")
                    .and_then(|a| a.get("restricted"))
                    .and_then(Value::as_bool)
                    == Some(true)
                {
                    let spans = [TextSpan::plain(
                        "[Restricted Block]".to_owned(),
                        Font::Regular,
                        10.0,
                        COLOR_MUTED,
                    )];
                    self.emit_paragraph_lines(&spans, x, width, 10.0, 5.0, quote_bar, "paragraph");
                } else {
                    for child in children(node) {
                        self.block(child, x, width, &[], quote_bar);
                    }
                }
            }
            "openApiBlock" => {
                let title = attr(node, "title").unwrap_or_else(|| "OpenAPI Spec".to_owned());
                let spans = [TextSpan::plain(
                    format!("[OpenAPI: {title}]"),
                    Font::Bold,
                    10.0,
                    COLOR_MUTED,
                )];
                self.emit_paragraph_lines(&spans, x, width, 10.0, 5.0, quote_bar, "paragraph");
            }
            "footnoteDefinition" => {
                let id = attr(node, "id").unwrap_or_else(|| "1".to_owned());
                let marker = [TextSpan::plain(format!("[^{id}]: "), Font::Bold, 9.5, COLOR_MUTED)];
                for (idx, child) in children(node).iter().enumerate() {
                    if idx == 0 {
                        self.block(child, x, width, &marker, false);
                    } else {
                        self.block(child, x + 14.0, (width - 14.0).max(60.0), &[], false);
                    }
                }
            }
            "horizontalRule" => {
                self.items.push(LayoutItem::Rule {
                    x,
                    width,
                    space_before: 8.0,
                });
            }
            "image" | "mediaEmbed" => self.media(node, x, width),
            "tocBlock" => {}
            "issueEmbed" | "pageEmbed" | "smartLink" | "text" | "mention" | "statusBadge" | "dateInline"
            | "mathInline" | "footnoteReference" => {
                let mut spans = prefix.to_vec();
                spans.extend(self.inline_node_spans(node, Font::Regular, 10.5, COLOR_TEXT, false));
                if !spans_blank(&spans) {
                    self.emit_paragraph_lines(&spans, x, width, 10.5, 5.0, quote_bar, "paragraph");
                }
            }
            _ => {
                for child in children(node) {
                    self.block(child, x, width, &[], quote_bar);
                }
            }
        }
    }

    fn emit_paragraph_lines(
        &mut self,
        spans: &[TextSpan],
        x: f32,
        width: f32,
        font_size: f32,
        space_before: f32,
        quote_bar: bool,
        kind: &'static str,
    ) {
        let lines = wrap_spans(spans, width);
        let line_height = font_size * 1.45;
        for (idx, line_spans) in lines.into_iter().enumerate() {
            self.items.push(LayoutItem::Line {
                kind,
                spans: line_spans,
                x,
                width,
                line_height,
                space_before: if idx == 0 { space_before } else { 0.0 },
                quote_bar,
                right_label: None,
            });
        }
    }

    fn collect_wrapped_lines(
        &self,
        node: &Value,
        max_width: f32,
        font_size: f32,
        color: [u8; 3],
    ) -> Vec<Vec<TextSpan>> {
        let node_type = node.get("type").and_then(Value::as_str).unwrap_or_default();
        match node_type {
            "heading" | "paragraph" => {
                let font = if node_type == "heading" {
                    Font::Bold
                } else {
                    Font::Regular
                };
                let size = if node_type == "heading" {
                    font_size + 1.5
                } else {
                    font_size
                };
                let spans = self.inline_spans(node, font, size, color, false);
                if spans_blank(&spans) {
                    Vec::new()
                } else {
                    wrap_spans(&spans, max_width)
                }
            }
            "bulletList" | "orderedList" | "taskList" => {
                let start = node
                    .get("attrs")
                    .and_then(|a| a.get("start"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1);
                let mut out = Vec::new();
                for (i, item) in children(node).iter().enumerate() {
                    let prefix = match node_type {
                        "orderedList" => format!("{}. ", start + i as u64),
                        "taskList" => {
                            let checked = item
                                .get("attrs")
                                .and_then(|a| a.get("checked"))
                                .and_then(Value::as_bool)
                                == Some(true);
                            if checked { "[x] ".to_owned() } else { "[ ] ".to_owned() }
                        }
                        _ => "• ".to_owned(),
                    };
                    let mut item_spans = vec![TextSpan::plain(prefix, Font::Bold, font_size, color)];
                    for child in children(item) {
                        item_spans.extend(self.inline_spans(child, Font::Regular, font_size, color, false));
                    }
                    out.extend(wrap_spans(&item_spans, max_width));
                }
                out
            }
            "codeBlock" => {
                let code = raw_text(node);
                let spans = vec![TextSpan::plain(code, Font::Mono, 9.0, color)];
                wrap_spans(&spans, max_width)
            }
            _ => {
                let mut out = Vec::new();
                if children(node).is_empty() {
                    let spans = self.inline_node_spans(node, Font::Regular, font_size, color, false);
                    if !spans_blank(&spans) {
                        out.extend(wrap_spans(&spans, max_width));
                    }
                } else {
                    for child in children(node) {
                        out.extend(self.collect_wrapped_lines(child, max_width, font_size, color));
                    }
                }
                out
            }
        }
    }

    fn push_framed_code(
        &mut self,
        kind: &'static str,
        header_label: Option<&str>,
        code: &str,
        x: f32,
        width: f32,
        is_diagram: bool,
    ) {
        let pad_x = 10.0;
        let inner_w = (width - 2.0 * pad_x).max(60.0);
        let mut lines: Vec<Vec<TextSpan>> = Vec::new();
        for raw_line in code.split('\n') {
            let expanded = raw_line.replace('\t', "    ");
            if expanded.is_empty() {
                lines.push(vec![TextSpan::plain(" ", Font::Mono, 8.8, COLOR_TEXT)]);
            } else {
                let wrapped = wrap_preformatted_line(&expanded, Font::Mono, 8.8, COLOR_TEXT, inner_w);
                lines.extend(wrapped);
            }
        }
        if lines.is_empty() {
            lines.push(vec![TextSpan::plain(" ", Font::Mono, 8.8, COLOR_TEXT)]);
        }

        let style = BoxFrameStyle::Code {
            bg: if is_diagram { [248, 250, 252] } else { COLOR_CODE_BG },
            border: if is_diagram { [165, 180, 252] } else { COLOR_BORDER },
            header_bg: if is_diagram {
                Some([238, 242, 255])
            } else if header_label.is_some() {
                Some(COLOR_HEADER_BG)
            } else {
                None
            },
            header_label: header_label.map(str::to_owned),
        };

        let mut all_lines = Vec::new();
        if let Some(label) = header_label {
            all_lines.push(vec![TextSpan::plain(
                label.to_owned(),
                Font::Bold,
                8.8,
                if is_diagram { [67, 56, 202] } else { COLOR_MUTED },
            )]);
        }
        all_lines.extend(lines);

        let count = all_lines.len();
        for (idx, line_spans) in all_lines.into_iter().enumerate() {
            self.items.push(LayoutItem::FrameLine {
                kind,
                style: style.clone(),
                spans: line_spans,
                x,
                width,
                line_height: 13.5,
                is_first: idx == 0,
                is_last: idx + 1 == count,
                space_before: if idx == 0 { 8.0 } else { 0.0 },
                space_after: if idx + 1 == count { 6.0 } else { 0.0 },
            });
        }
    }

    fn push_table(&mut self, node: &Value, x: f32, width: f32) {
        let row_nodes = children(node);
        if row_nodes.is_empty() {
            return;
        }
        let mut col_count = 0usize;
        let mut raw_colwidths: Vec<Option<u64>> = Vec::new();
        for row in row_nodes {
            let mut row_cols = 0usize;
            for cell in children(row) {
                let span = cell
                    .get("attrs")
                    .and_then(|a| a.get("colspan"))
                    .and_then(value_as_u64)
                    .unwrap_or(1)
                    .clamp(1, 16) as usize;
                if raw_colwidths.is_empty()
                    && let Some(widths) = cell
                        .get("attrs")
                        .and_then(|a| a.get("colwidth"))
                        .and_then(Value::as_array)
                {
                    for w in widths.iter().take(span) {
                        raw_colwidths.push(w.as_u64());
                    }
                } else if raw_colwidths.len() < row_cols + span {
                    raw_colwidths.resize(row_cols + span, None);
                }
                row_cols += span;
            }
            col_count = col_count.max(row_cols);
        }
        if col_count == 0 {
            return;
        }
        raw_colwidths.resize(col_count, None);

        let col_widths = compute_column_widths(col_count, &raw_colwidths, width);
        let cell_pad_x = 6.0;
        let cell_pad_y = 5.0;
        let line_height = 13.5;

        for (r_idx, row) in row_nodes.iter().enumerate() {
            let cell_nodes = children(row);
            let is_header_row = !cell_nodes.is_empty()
                && cell_nodes
                    .iter()
                    .all(|c| c.get("type").and_then(Value::as_str) == Some("tableHeader"));

            let mut cells = Vec::new();
            let mut col_cursor = 0usize;
            let mut max_lines = 1usize;

            for cell in cell_nodes {
                if col_cursor >= col_count {
                    break;
                }
                let is_header = cell.get("type").and_then(Value::as_str) == Some("tableHeader");
                let span = cell
                    .get("attrs")
                    .and_then(|a| a.get("colspan"))
                    .and_then(value_as_u64)
                    .unwrap_or(1)
                    .clamp(1, (col_count - col_cursor) as u64) as usize;
                let cell_w: f32 = col_widths[col_cursor..col_cursor + span].iter().sum();
                let inner_w = (cell_w - 2.0 * cell_pad_x).max(20.0);

                let mut lines = Vec::new();
                for block in children(cell) {
                    let mut block_lines =
                        self.collect_wrapped_lines(block, inner_w, if is_header { 9.5 } else { 9.2 }, COLOR_TEXT);
                    if is_header {
                        for line in &mut block_lines {
                            for s in line {
                                if s.font == Font::Regular {
                                    s.font = Font::Bold;
                                }
                            }
                        }
                    }
                    lines.append(&mut block_lines);
                }
                if lines.is_empty() {
                    lines.push(vec![]);
                }
                max_lines = max_lines.max(lines.len());
                cells.push(TableCellLayout {
                    col_start: col_cursor,
                    col_span: span,
                    lines,
                    is_header,
                });
                col_cursor += span;
            }

            let row_height = (max_lines as f32) * line_height + 2.0 * cell_pad_y;
            self.items.push(LayoutItem::TableRow {
                x,
                width,
                row: TableRowLayout {
                    cells,
                    col_widths: col_widths.clone(),
                    height: row_height,
                    is_header_row,
                },
                space_before: if r_idx == 0 { 8.0 } else { 0.0 },
            });
            self.table_media(row, x, width);
        }
    }

    fn media(&mut self, node: &Value, x: f32, width: f32) {
        if !self.include_assets {
            return;
        }
        if let Some(image) = attr(node, "src").and_then(|src| self.images.get(&src)) {
            let (iw, ih) = image.size();
            let (iw, ih) = (iw as f32, ih as f32);
            let max_h = (CONTENT_BOTTOM - CONTENT_TOP - 24.0).max(60.0);
            let scale = (0.75_f32).min(width.max(1.0) / iw).min(max_h / ih);
            if let Some(size) = Size::from_wh((iw * scale).max(1.0), (ih * scale).max(1.0)) {
                self.items.push(LayoutItem::Image {
                    image: image.clone(),
                    size,
                    x,
                    space_before: 6.0,
                });
                return;
            }
        }
        let name = attr(node, "alt")
            .or_else(|| attr(node, "filename"))
            .unwrap_or_else(|| "Attachment".to_owned());
        self.emit_paragraph_lines(
            &[TextSpan::plain(format!("[{name}]"), Font::Regular, 9.5, COLOR_MUTED)],
            x,
            width,
            9.5,
            5.0,
            false,
            "paragraph",
        );
    }

    fn table_media(&mut self, node: &Value, x: f32, width: f32) {
        for child in children(node) {
            if is_media(child) {
                self.media(child, x, width);
            } else {
                self.table_media(child, x, width);
            }
        }
    }

    fn inline_spans(
        &self,
        node: &Value,
        default_font: Font,
        default_size: f32,
        default_color: [u8; 3],
        default_italic: bool,
    ) -> Vec<TextSpan> {
        let mut out = Vec::new();
        for child in children(node) {
            out.extend(self.inline_node_spans(child, default_font, default_size, default_color, default_italic));
        }
        out
    }

    fn inline_node_spans(
        &self,
        node: &Value,
        default_font: Font,
        default_size: f32,
        default_color: [u8; 3],
        default_italic: bool,
    ) -> Vec<TextSpan> {
        match node.get("type").and_then(Value::as_str).unwrap_or_default() {
            "text" => {
                let text = node.get("text").and_then(Value::as_str).unwrap_or_default();
                if text.is_empty() {
                    return Vec::new();
                }
                let mut span = TextSpan::plain(text, default_font, default_size, default_color);
                span.italic = default_italic;
                if let Some(marks) = node.get("marks").and_then(Value::as_array) {
                    for mark in marks {
                        let mtype = mark.get("type").and_then(Value::as_str).unwrap_or_default();
                        let mattrs = mark.get("attrs");
                        match mtype {
                            "bold" => span.font = Font::Bold,
                            "italic" => span.italic = true,
                            "underline" => span.underline = true,
                            "strike" => span.strike = true,
                            "code" => {
                                span.font = Font::Mono;
                                span.size = (default_size * 0.9).max(8.0);
                                span.bg = Some(COLOR_HEADER_BG);
                            }
                            "subscript" => {
                                span.size = (default_size * 0.76).max(7.0);
                                span.y_offset = default_size * 0.22;
                            }
                            "superscript" => {
                                span.size = (default_size * 0.76).max(7.0);
                                span.y_offset = -default_size * 0.30;
                            }
                            "link" => {
                                span.color = COLOR_LINK;
                                span.underline = true;
                            }
                            "textStyle" => {
                                if let Some(c) = mattrs
                                    .and_then(|a| a.get("color"))
                                    .and_then(Value::as_str)
                                    .and_then(parse_hex_rgb)
                                {
                                    span.color = c;
                                }
                            }
                            "highlight" => {
                                let bg = mattrs
                                    .and_then(|a| a.get("color"))
                                    .and_then(Value::as_str)
                                    .and_then(parse_hex_rgb)
                                    .unwrap_or([254, 240, 138]);
                                span.bg = Some(bg);
                            }
                            _ => {}
                        }
                    }
                }
                vec![span]
            }
            "hardBreak" => vec![TextSpan::plain("\n", default_font, default_size, default_color)],
            "mention" => {
                let label = attr(node, "label").or_else(|| attr(node, "id")).unwrap_or_default();
                vec![TextSpan {
                    bg: Some([239, 246, 255]),
                    ..TextSpan::plain(
                        format!("@{}", label.trim_start_matches('@')),
                        Font::Bold,
                        default_size,
                        COLOR_LINK,
                    )
                }]
            }
            "statusBadge" => {
                if let Some(label) = attr(node, "label") {
                    let (fg, bg) = match attr(node, "color").as_deref() {
                        Some("blue") => ([12, 102, 228], [233, 242, 255]),
                        Some("green") => ([21, 128, 61], [220, 255, 241]),
                        Some("yellow") => ([180, 83, 9], [255, 247, 214]),
                        Some("red") => ([185, 28, 28], [255, 236, 235]),
                        Some("purple") => ([126, 34, 206], [243, 232, 255]),
                        _ => (COLOR_TEXT, COLOR_HEADER_BG),
                    };
                    vec![TextSpan {
                        bg: Some(bg),
                        ..TextSpan::plain(
                            format!("[{}]", label.trim()),
                            Font::Bold,
                            (default_size * 0.86).max(7.5),
                            fg,
                        )
                    }]
                } else {
                    Vec::new()
                }
            }
            "dateInline" => {
                if let Some(date) = attr(node, "date") {
                    vec![TextSpan {
                        bg: Some(COLOR_HEADER_BG),
                        ..TextSpan::plain(date, Font::Mono, (default_size * 0.88).max(8.0), COLOR_TEXT)
                    }]
                } else {
                    Vec::new()
                }
            }
            "mathInline" => {
                if let Some(latex) = attr(node, "latex") {
                    vec![TextSpan {
                        bg: Some(COLOR_CODE_BG),
                        ..TextSpan::plain(latex, Font::Mono, (default_size * 0.9).max(8.0), COLOR_TEXT)
                    }]
                } else {
                    Vec::new()
                }
            }
            "footnoteReference" => {
                if let Some(id) = attr(node, "id") {
                    vec![TextSpan {
                        y_offset: -default_size * 0.28,
                        ..TextSpan::plain(
                            format!("[^{id}]"),
                            Font::Bold,
                            (default_size * 0.76).max(7.0),
                            COLOR_LINK,
                        )
                    }]
                } else {
                    Vec::new()
                }
            }
            "issueEmbed" => {
                let key = attr(node, "issue_key").unwrap_or_default();
                let txt = match self.issue_summaries.get(&key) {
                    Some(summary) if !summary.is_empty() => format!("[{key}] {summary}"),
                    _ => format!("[{key}]"),
                };
                vec![TextSpan {
                    bg: Some(COLOR_HEADER_BG),
                    ..TextSpan::plain(txt, Font::Bold, (default_size * 0.92).max(8.0), COLOR_TEXT)
                }]
            }
            "pageEmbed" => {
                let title = attr(node, "title").unwrap_or_else(|| "Untitled".to_owned());
                vec![TextSpan {
                    underline: true,
                    ..TextSpan::plain(title, Font::Regular, default_size, COLOR_LINK)
                }]
            }
            "smartLink" => {
                let txt = attr(node, "title").or_else(|| attr(node, "url")).unwrap_or_default();
                vec![TextSpan {
                    underline: true,
                    ..TextSpan::plain(txt, Font::Regular, default_size, COLOR_LINK)
                }]
            }
            "image" | "anchor" => Vec::new(),
            _ => self.inline_spans(node, default_font, default_size, default_color, default_italic),
        }
    }
}

fn spans_blank(spans: &[TextSpan]) -> bool {
    spans.iter().all(|s| s.text.trim().is_empty())
}

fn wrap_preformatted_line(text: &str, font: Font, size: f32, color: [u8; 3], max_width: f32) -> Vec<Vec<TextSpan>> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut curr_w = 0.0;
    for ch in text.chars() {
        let cw = font.char_width(ch, size);
        if !current.is_empty() && curr_w + cw > max_width {
            lines.push(vec![TextSpan::plain(std::mem::take(&mut current), font, size, color)]);
            curr_w = 0.0;
        }
        current.push(ch);
        curr_w += cw;
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(vec![TextSpan::plain(current, font, size, color)]);
    }
    lines
}

fn wrap_spans(spans: &[TextSpan], max_width: f32) -> Vec<Vec<TextSpan>> {
    let mut lines: Vec<Vec<TextSpan>> = Vec::new();
    let mut curr_line: Vec<TextSpan> = Vec::new();
    let mut curr_w = 0.0;

    let flush_line = |line: &mut Vec<TextSpan>, w: &mut f32, lines: &mut Vec<Vec<TextSpan>>| {
        if let Some(last) = line.last_mut() {
            let trimmed = last.text.trim_end_matches(' ');
            if trimmed.len() != last.text.len() {
                last.text = trimmed.to_owned();
            }
            if last.text.is_empty() {
                line.pop();
            }
        }
        lines.push(std::mem::take(line));
        *w = 0.0;
    };

    for span in spans {
        let parts: Vec<&str> = span.text.split('\n').collect();
        for (p_idx, part) in parts.iter().enumerate() {
            if p_idx > 0 {
                flush_line(&mut curr_line, &mut curr_w, &mut lines);
            }
            if part.is_empty() {
                continue;
            }

            let mut tokens: Vec<&str> = Vec::new();
            let mut rest = *part;
            while !rest.is_empty() {
                if let Some(ws_idx) = rest.find(char::is_whitespace) {
                    if ws_idx > 0 {
                        tokens.push(&rest[..ws_idx]);
                    }
                    let ws_end = rest[ws_idx..]
                        .find(|c: char| !c.is_whitespace())
                        .map(|i| ws_idx + i)
                        .unwrap_or(rest.len());
                    tokens.push(&rest[ws_idx..ws_end]);
                    rest = &rest[ws_end..];
                } else {
                    tokens.push(rest);
                    break;
                }
            }

            for token in tokens {
                let is_space = token.chars().all(char::is_whitespace);
                if is_space && curr_line.is_empty() {
                    continue;
                }
                let mut tok_span = span.clone();
                tok_span.text = if is_space { " ".to_owned() } else { token.to_owned() };
                let tok_w = tok_span.width();

                if !curr_line.is_empty() && curr_w + tok_w > max_width {
                    flush_line(&mut curr_line, &mut curr_w, &mut lines);
                    if is_space {
                        continue;
                    }
                }

                if tok_w > max_width && !is_space {
                    let mut chunk = String::new();
                    let mut chunk_w = 0.0;
                    for ch in tok_span.text.chars() {
                        let cw = span.font.char_width(ch, span.size);
                        if !chunk.is_empty() && chunk_w + cw > max_width {
                            let mut part_span = span.clone();
                            part_span.text = std::mem::take(&mut chunk);
                            curr_line.push(part_span);
                            flush_line(&mut curr_line, &mut curr_w, &mut lines);
                            chunk_w = 0.0;
                        }
                        chunk.push(ch);
                        chunk_w += cw;
                    }
                    if !chunk.is_empty() {
                        let mut part_span = span.clone();
                        part_span.text = chunk;
                        curr_w += part_span.width();
                        append_span(&mut curr_line, part_span);
                    }
                } else {
                    curr_w += tok_w;
                    append_span(&mut curr_line, tok_span);
                }
            }
        }
    }

    if !curr_line.is_empty() || lines.is_empty() {
        flush_line(&mut curr_line, &mut curr_w, &mut lines);
    }
    lines
}

fn append_span(line: &mut Vec<TextSpan>, next: TextSpan) {
    if let Some(prev) = line.last_mut()
        && prev.font == next.font
        && (prev.size - next.size).abs() < 0.01
        && prev.italic == next.italic
        && prev.underline == next.underline
        && prev.strike == next.strike
        && prev.color == next.color
        && prev.bg == next.bg
        && (prev.y_offset - next.y_offset).abs() < 0.01
        && prev.bg.is_none()
    {
        prev.text.push_str(&next.text);
        return;
    }
    line.push(next);
}

fn compute_column_widths(col_count: usize, raw_widths: &[Option<u64>], total_width: f32) -> Vec<f32> {
    if raw_widths.iter().any(Option::is_some) {
        let weights: Vec<f32> = raw_widths
            .iter()
            .map(|w| w.map(|v| v.max(40) as f32).unwrap_or(140.0))
            .collect();
        let sum: f32 = weights.iter().sum();
        if sum > 0.0 {
            return weights.into_iter().map(|w| (w / sum) * total_width).collect();
        }
    }
    vec![total_width / (col_count as f32); col_count]
}

#[derive(Clone)]
enum PlacedOp {
    Heading {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        lines: Vec<Vec<TextSpan>>,
        size: f32,
        rule_below: bool,
    },
    Line {
        kind: &'static str,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        spans: Vec<TextSpan>,
        line_height: f32,
        quote_bar: bool,
        right_label: Option<String>,
    },
    FrameBox {
        kind: &'static str,
        style: BoxFrameStyle,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        lines: Vec<(Vec<TextSpan>, f32)>,
        pad_top: f32,
    },
    TableRow {
        x: f32,
        y: f32,
        width: f32,
        row: TableRowLayout,
    },
    Image {
        image: Image,
        x: f32,
        y: f32,
        size: Size,
    },
    Rule {
        x: f32,
        y: f32,
        width: f32,
    },
}

struct PageSheet {
    ops: Vec<PlacedOp>,
}

struct PaginatedResult {
    pages: Vec<PageSheet>,
    section_pages: HashMap<usize, usize>,
    heading_pages: HashMap<(usize, usize), usize>,
}

fn paginate_items(items: &[LayoutItem]) -> PaginatedResult {
    let mut pages = vec![PageSheet { ops: Vec::new() }];
    let mut y = CONTENT_TOP;
    let mut section_pages = HashMap::new();
    let mut heading_pages = HashMap::new();
    let mut current_section: Option<usize> = None;

    let mut pending_frame: Option<(
        &'static str,
        BoxFrameStyle,
        f32,
        f32,
        f32,
        Vec<(Vec<TextSpan>, f32)>,
        f32,
    )> = None;
    let flush_frame = |pending: &mut Option<(
        &'static str,
        BoxFrameStyle,
        f32,
        f32,
        f32,
        Vec<(Vec<TextSpan>, f32)>,
        f32,
    )>,
                       pages: &mut Vec<PageSheet>| {
        if let Some((kind, style, fx, fy, fw, lines, pad_top)) = pending.take()
            && !lines.is_empty()
        {
            let content_h: f32 = lines.iter().map(|(_, lh)| *lh).sum();
            let height = pad_top + content_h + 6.0;
            pages.last_mut().unwrap().ops.push(PlacedOp::FrameBox {
                kind,
                style,
                x: fx,
                y: fy,
                width: fw,
                height,
                lines,
                pad_top,
            });
        }
    };

    let mut active_table_header: Option<(f32, f32, TableRowLayout)> = None;

    for item in items {
        if !matches!(item, LayoutItem::FrameLine { .. }) {
            flush_frame(&mut pending_frame, &mut pages);
        }
        if !matches!(item, LayoutItem::TableRow { .. }) {
            active_table_header = None;
        }

        match item {
            LayoutItem::PageBreak => {
                if !pages.last().unwrap().ops.is_empty() {
                    pages.push(PageSheet { ops: Vec::new() });
                    y = CONTENT_TOP;
                }
            }
            LayoutItem::Heading {
                lines,
                size,
                x,
                width,
                space_before,
                rule_below,
                section_marker,
                heading_marker,
                ..
            } => {
                if let Some(sec) = section_marker {
                    current_section = Some(*sec);
                }
                let line_h = *size * 1.35;
                let total_h = (lines.len().max(1) as f32) * line_h + if *rule_below { 8.0 } else { 2.0 };
                let needed = *space_before + total_h;
                if y + needed > CONTENT_BOTTOM && y > CONTENT_TOP {
                    pages.push(PageSheet { ops: Vec::new() });
                    y = CONTENT_TOP;
                }
                let start_y = if y > CONTENT_TOP { y + *space_before } else { y };
                let page_num = pages.len();
                if let Some(sec) = section_marker {
                    section_pages.entry(*sec).or_insert(page_num);
                }
                if let Some(h_idx) = heading_marker {
                    heading_pages.insert((current_section.unwrap_or(0), *h_idx), page_num);
                }
                pages.last_mut().unwrap().ops.push(PlacedOp::Heading {
                    x: *x,
                    y: start_y,
                    width: *width,
                    height: total_h,
                    lines: lines.clone(),
                    size: *size,
                    rule_below: *rule_below,
                });
                y = start_y + total_h;
            }
            LayoutItem::Line {
                kind,
                spans,
                x,
                width,
                line_height,
                space_before,
                quote_bar,
                right_label,
            } => {
                let eff_space = if y > CONTENT_TOP { *space_before } else { 0.0 };
                if y + eff_space + *line_height > CONTENT_BOTTOM && y > CONTENT_TOP {
                    pages.push(PageSheet { ops: Vec::new() });
                    y = CONTENT_TOP;
                }
                let line_y = if y > CONTENT_TOP { y + *space_before } else { y };
                pages.last_mut().unwrap().ops.push(PlacedOp::Line {
                    kind,
                    x: *x,
                    y: line_y,
                    width: *width,
                    height: *line_height,
                    spans: spans.clone(),
                    line_height: *line_height,
                    quote_bar: *quote_bar,
                    right_label: right_label.clone(),
                });
                y = line_y + *line_height;
            }
            LayoutItem::FrameLine {
                kind,
                style,
                spans,
                x,
                width,
                line_height,
                is_first,
                is_last,
                space_before,
                space_after,
            } => {
                if *is_first {
                    flush_frame(&mut pending_frame, &mut pages);
                    let eff_space = if y > CONTENT_TOP { *space_before } else { 0.0 };
                    let pad_top = 6.0;
                    if y + eff_space + pad_top + *line_height + 6.0 > CONTENT_BOTTOM && y > CONTENT_TOP {
                        pages.push(PageSheet { ops: Vec::new() });
                        y = CONTENT_TOP;
                    }
                    let fy = if y > CONTENT_TOP { y + *space_before } else { y };
                    pending_frame = Some((
                        *kind,
                        style.clone(),
                        *x,
                        fy,
                        *width,
                        vec![(spans.clone(), *line_height)],
                        pad_top,
                    ));
                    y = fy + pad_top + *line_height;
                } else {
                    if y + *line_height + 6.0 > CONTENT_BOTTOM && y > CONTENT_TOP {
                        flush_frame(&mut pending_frame, &mut pages);
                        pages.push(PageSheet { ops: Vec::new() });
                        y = CONTENT_TOP;
                        let pad_top = 6.0;
                        pending_frame = Some((
                            *kind,
                            style.clone(),
                            *x,
                            y,
                            *width,
                            vec![(spans.clone(), *line_height)],
                            pad_top,
                        ));
                        y += pad_top + *line_height;
                    } else if let Some((_, _, _, _, _, lines, _)) = pending_frame.as_mut() {
                        lines.push((spans.clone(), *line_height));
                        y += *line_height;
                    }
                }
                if *is_last {
                    flush_frame(&mut pending_frame, &mut pages);
                    y += 6.0 + *space_after;
                }
            }
            LayoutItem::TableRow {
                x,
                width,
                row,
                space_before,
            } => {
                if row.is_header_row {
                    active_table_header = Some((*x, *width, row.clone()));
                }
                let eff_space = if y > CONTENT_TOP { *space_before } else { 0.0 };
                if y + eff_space + row.height > CONTENT_BOTTOM && y > CONTENT_TOP {
                    pages.push(PageSheet { ops: Vec::new() });
                    y = CONTENT_TOP;
                    if !row.is_header_row
                        && let Some((hx, hw, ref hrow)) = active_table_header
                    {
                        pages.last_mut().unwrap().ops.push(PlacedOp::TableRow {
                            x: hx,
                            y,
                            width: hw,
                            row: hrow.clone(),
                        });
                        y += hrow.height;
                    }
                }
                let ry = if y > CONTENT_TOP { y + *space_before } else { y };
                pages.last_mut().unwrap().ops.push(PlacedOp::TableRow {
                    x: *x,
                    y: ry,
                    width: *width,
                    row: row.clone(),
                });
                y = ry + row.height;
            }
            LayoutItem::ColumnsRow {
                columns, space_before, ..
            } => {
                let eff_space = if y > CONTENT_TOP { *space_before } else { 0.0 };
                let col_pages: Vec<PaginatedResult> = columns.iter().map(|c| paginate_items(c)).collect();
                let fits_single_page = col_pages.iter().all(|r| r.pages.len() == 1);
                let max_col_h = col_pages
                    .iter()
                    .map(|r| {
                        r.pages
                            .first()
                            .and_then(|p| p.ops.iter().map(op_bottom).reduce(f32::max))
                            .map(|b| (b - CONTENT_TOP).max(0.0))
                            .unwrap_or(0.0)
                    })
                    .reduce(f32::max)
                    .unwrap_or(0.0);

                if fits_single_page && max_col_h > 0.0 {
                    if y + eff_space + max_col_h > CONTENT_BOTTOM && y > CONTENT_TOP {
                        pages.push(PageSheet { ops: Vec::new() });
                        y = CONTENT_TOP;
                    }
                    let base_y = if y > CONTENT_TOP { y + *space_before } else { y };
                    let dy = base_y - CONTENT_TOP;
                    for col_res in col_pages {
                        if let Some(sheet) = col_res.pages.into_iter().next() {
                            for op in sheet.ops {
                                pages.last_mut().unwrap().ops.push(shift_op_y(op, dy));
                            }
                        }
                    }
                    y = base_y + max_col_h;
                } else {
                    // Multi-page fallback: render each column sequentially cleanly without overlap.
                    for col_items in columns {
                        let sub_items: Vec<LayoutItem> =
                            col_items.iter().map(|it| shift_item_x(it.clone(), MARGIN_X)).collect();
                        let sub_res = paginate_items(&sub_items);
                        for (idx, sheet) in sub_res.pages.into_iter().enumerate() {
                            if idx > 0 || (y > CONTENT_TOP && !pages.last().unwrap().ops.is_empty()) {
                                pages.push(PageSheet { ops: Vec::new() });
                            }
                            let bottom = sheet.ops.iter().map(op_bottom).reduce(f32::max).unwrap_or(CONTENT_TOP);
                            pages.last_mut().unwrap().ops.extend(sheet.ops);
                            y = bottom;
                        }
                    }
                }
            }
            LayoutItem::Image {
                image,
                size,
                x,
                space_before,
            } => {
                let eff_space = if y > CONTENT_TOP { *space_before } else { 0.0 };
                if y + eff_space + size.height() > CONTENT_BOTTOM && y > CONTENT_TOP {
                    pages.push(PageSheet { ops: Vec::new() });
                    y = CONTENT_TOP;
                }
                let iy = if y > CONTENT_TOP { y + *space_before } else { y };
                pages.last_mut().unwrap().ops.push(PlacedOp::Image {
                    image: image.clone(),
                    x: *x,
                    y: iy,
                    size: *size,
                });
                y = iy + size.height();
            }
            LayoutItem::Rule { x, width, space_before } => {
                let eff_space = if y > CONTENT_TOP { *space_before } else { 0.0 };
                let h = 10.0;
                if y + eff_space + h > CONTENT_BOTTOM && y > CONTENT_TOP {
                    pages.push(PageSheet { ops: Vec::new() });
                    y = CONTENT_TOP;
                }
                let ry = if y > CONTENT_TOP { y + *space_before } else { y };
                pages.last_mut().unwrap().ops.push(PlacedOp::Rule {
                    x: *x,
                    y: ry + 4.0,
                    width: *width,
                });
                y = ry + h;
            }
            LayoutItem::TocPlaceholder { entries } => {
                let line_h = 15.0;
                if !entries.is_empty() {
                    let hdr_h = 18.0;
                    if y + 6.0 + hdr_h > CONTENT_BOTTOM && y > CONTENT_TOP {
                        pages.push(PageSheet { ops: Vec::new() });
                        y = CONTENT_TOP;
                    }
                    let hy = if y > CONTENT_TOP { y + 6.0 } else { y };
                    pages.last_mut().unwrap().ops.push(PlacedOp::Line {
                        kind: "toc_entry",
                        x: MARGIN_X,
                        y: hy,
                        width: CONTENT_WIDTH,
                        height: hdr_h,
                        spans: vec![TextSpan::plain("Table of Contents", Font::Bold, 12.5, COLOR_TEXT)],
                        line_height: hdr_h,
                        quote_bar: false,
                        right_label: None,
                    });
                    y = hy + hdr_h;
                }
                for entry in entries {
                    let indent = 12.0 * f32::from(entry.level.saturating_sub(1));
                    let entry_x = MARGIN_X + indent;
                    let entry_w = (CONTENT_WIDTH - indent).max(80.0);
                    let right = entry.page_num.map(|p| format!("{p}"));
                    let text_w = (entry_w - if right.is_some() { 36.0 } else { 0.0 }).max(60.0);
                    let wrapped = wrap_spans(
                        &[TextSpan::plain(entry.text.clone(), Font::Regular, 10.0, COLOR_TEXT)],
                        text_w,
                    );
                    for (l_idx, lspans) in wrapped.into_iter().enumerate() {
                        if y + line_h > CONTENT_BOTTOM && y > CONTENT_TOP {
                            pages.push(PageSheet { ops: Vec::new() });
                            y = CONTENT_TOP;
                        }
                        pages.last_mut().unwrap().ops.push(PlacedOp::Line {
                            kind: "toc_entry",
                            x: entry_x,
                            y,
                            width: entry_w,
                            height: line_h,
                            spans: lspans,
                            line_height: line_h,
                            quote_bar: false,
                            right_label: if l_idx == 0 { right.clone() } else { None },
                        });
                        y += line_h;
                    }
                }
            }
        }
    }
    flush_frame(&mut pending_frame, &mut pages);

    PaginatedResult {
        pages,
        section_pages,
        heading_pages,
    }
}

fn op_bottom(op: &PlacedOp) -> f32 {
    match op {
        PlacedOp::Heading { y, height, .. } => y + height,
        PlacedOp::Line { y, height, .. } => y + height,
        PlacedOp::FrameBox { y, height, .. } => y + height,
        PlacedOp::TableRow { y, row, .. } => y + row.height,
        PlacedOp::Image { y, size, .. } => y + size.height(),
        PlacedOp::Rule { y, .. } => y + 6.0,
    }
}

fn shift_op_y(op: PlacedOp, dy: f32) -> PlacedOp {
    match op {
        PlacedOp::Heading {
            x,
            y,
            width,
            height,
            lines,
            size,
            rule_below,
        } => PlacedOp::Heading {
            x,
            y: y + dy,
            width,
            height,
            lines,
            size,
            rule_below,
        },
        PlacedOp::Line {
            kind,
            x,
            y,
            width,
            height,
            spans,
            line_height,
            quote_bar,
            right_label,
        } => PlacedOp::Line {
            kind,
            x,
            y: y + dy,
            width,
            height,
            spans,
            line_height,
            quote_bar,
            right_label,
        },
        PlacedOp::FrameBox {
            kind,
            style,
            x,
            y,
            width,
            height,
            lines,
            pad_top,
        } => PlacedOp::FrameBox {
            kind,
            style,
            x,
            y: y + dy,
            width,
            height,
            lines,
            pad_top,
        },
        PlacedOp::TableRow { x, y, width, row } => PlacedOp::TableRow {
            x,
            y: y + dy,
            width,
            row,
        },
        PlacedOp::Image { image, x, y, size } => PlacedOp::Image {
            image,
            x,
            y: y + dy,
            size,
        },
        PlacedOp::Rule { x, y, width } => PlacedOp::Rule { x, y: y + dy, width },
    }
}

fn shift_item_x(item: LayoutItem, new_x: f32) -> LayoutItem {
    match item {
        LayoutItem::Heading {
            level,
            title,
            lines,
            size,
            width,
            space_before,
            rule_below,
            section_marker,
            heading_marker,
            ..
        } => LayoutItem::Heading {
            level,
            title,
            lines,
            size,
            x: new_x,
            width,
            space_before,
            rule_below,
            section_marker,
            heading_marker,
        },
        LayoutItem::Line {
            kind,
            spans,
            width,
            line_height,
            space_before,
            quote_bar,
            right_label,
            ..
        } => LayoutItem::Line {
            kind,
            spans,
            x: new_x,
            width,
            line_height,
            space_before,
            quote_bar,
            right_label,
        },
        LayoutItem::FrameLine {
            kind,
            style,
            spans,
            width,
            line_height,
            is_first,
            is_last,
            space_before,
            space_after,
            ..
        } => LayoutItem::FrameLine {
            kind,
            style,
            spans,
            x: new_x,
            width,
            line_height,
            is_first,
            is_last,
            space_before,
            space_after,
        },
        LayoutItem::TableRow {
            width,
            row,
            space_before,
            ..
        } => LayoutItem::TableRow {
            x: new_x,
            width,
            row,
            space_before,
        },
        LayoutItem::Image {
            image,
            size,
            space_before,
            ..
        } => LayoutItem::Image {
            image,
            size,
            x: new_x,
            space_before,
        },
        LayoutItem::Rule {
            width, space_before, ..
        } => LayoutItem::Rule {
            x: new_x,
            width,
            space_before,
        },
        other => other,
    }
}

fn render_pages_to_pdf(title: &str, pages: Vec<PageSheet>) -> crate::ExportResult<(Vec<u8>, Vec<PdfLayoutBox>)> {
    let mut document = Document::new();
    document.set_metadata(Metadata::new().title(title.to_owned()));
    let total_pages = pages.len().max(1);
    let mut layout_boxes = Vec::new();
    let header_title = truncate_to_width(title.trim(), Font::Regular, 8.5, CONTENT_WIDTH - 40.0);

    for (page_idx, sheet) in pages.into_iter().enumerate() {
        let mut page = document.start_page_with(PageSettings::from_wh(PAGE_WIDTH, PAGE_HEIGHT).unwrap());
        let mut surface = page.surface();

        if !header_title.is_empty() {
            draw_simple_text(
                &mut surface,
                MARGIN_X,
                HEADER_TOP + 13.0,
                Font::Regular,
                8.5,
                COLOR_MUTED,
                &header_title,
            );
        }
        draw_h_line(
            &mut surface,
            MARGIN_X,
            HEADER_TOP + HEADER_HEIGHT - 2.0,
            CONTENT_WIDTH,
            [226, 232, 240],
            0.6,
        );
        layout_boxes.push(PdfLayoutBox {
            page: page_idx,
            kind: "header".to_owned(),
            x: MARGIN_X,
            y: HEADER_TOP,
            width: CONTENT_WIDTH,
            height: HEADER_HEIGHT,
            text: (!header_title.is_empty()).then(|| header_title.clone()),
        });

        for op in sheet.ops {
            draw_placed_op(&mut surface, page_idx, op, &mut layout_boxes);
        }

        draw_h_line(&mut surface, MARGIN_X, FOOTER_TOP, CONTENT_WIDTH, [226, 232, 240], 0.6);
        let footer_text = format!("Page {} of {total_pages}", page_idx + 1);
        let fw = Font::Regular.text_width(&footer_text, 8.5);
        draw_simple_text(
            &mut surface,
            (PAGE_WIDTH - MARGIN_X - fw).max(MARGIN_X),
            FOOTER_TOP + 15.0,
            Font::Regular,
            8.5,
            COLOR_MUTED,
            &footer_text,
        );
        layout_boxes.push(PdfLayoutBox {
            page: page_idx,
            kind: "footer".to_owned(),
            x: MARGIN_X,
            y: FOOTER_TOP,
            width: CONTENT_WIDTH,
            height: FOOTER_HEIGHT,
            text: Some(footer_text),
        });

        surface.finish();
        page.finish();
    }

    let bytes = document.finish().map_err(|err| {
        tracing::error!(?err, "Could not generate Docs PDF");
        crate::ExportError(format!("Could not generate Docs PDF: {err:?}"))
    })?;
    Ok((bytes, layout_boxes))
}

fn draw_placed_op(
    surface: &mut krilla::surface::Surface<'_>,
    page_idx: usize,
    op: PlacedOp,
    boxes: &mut Vec<PdfLayoutBox>,
) {
    match op {
        PlacedOp::Heading {
            x,
            y,
            width,
            height,
            lines,
            size,
            rule_below,
        } => {
            let line_h = size * 1.35;
            let mut joined = String::new();
            for (idx, line) in lines.iter().enumerate() {
                if idx > 0 {
                    joined.push(' ');
                }
                for s in line {
                    joined.push_str(&s.text);
                }
                draw_spans_line(surface, x, y + (idx as f32) * line_h + size, line);
            }
            if rule_below {
                draw_h_line(surface, x, y + height - 3.0, width, COLOR_BORDER, 0.8);
            }
            boxes.push(PdfLayoutBox {
                page: page_idx,
                kind: "heading".to_owned(),
                x,
                y,
                width,
                height,
                text: Some(joined),
            });
        }
        PlacedOp::Line {
            kind,
            x,
            y,
            width,
            height,
            spans,
            line_height,
            quote_bar,
            right_label,
        } => {
            if quote_bar {
                draw_filled_rect(surface, x - 8.0, y, 2.5, height, COLOR_BORDER);
            }
            let baseline = y + (line_height * 0.76);
            draw_spans_line(surface, x, baseline, &spans);
            if let Some(ref rlabel) = right_label {
                let rw = Font::Regular.text_width(rlabel, 9.5);
                draw_simple_text(
                    surface,
                    (x + width - rw).max(x),
                    baseline,
                    Font::Regular,
                    9.5,
                    COLOR_MUTED,
                    rlabel,
                );
            }
            let text: String = spans.iter().map(|s| s.text.as_str()).collect();
            boxes.push(PdfLayoutBox {
                page: page_idx,
                kind: kind.to_owned(),
                x,
                y,
                width,
                height,
                text: (!text.trim().is_empty()).then_some(text),
            });
        }
        PlacedOp::FrameBox {
            kind,
            style,
            x,
            y,
            width,
            height,
            lines,
            pad_top,
        } => {
            match &style {
                BoxFrameStyle::Callout { bg, accent } => {
                    draw_filled_rect(surface, x, y, width, height, *bg);
                    draw_filled_rect(surface, x, y, 3.5, height, *accent);
                }
                BoxFrameStyle::Code {
                    bg,
                    border,
                    header_bg,
                    header_label,
                    ..
                } => {
                    draw_filled_stroked_rect(surface, x, y, width, height, *bg, *border, 0.75);
                    if header_label.is_some()
                        && let Some(hbg) = header_bg
                        && let Some((_, first_lh)) = lines.first()
                    {
                        let hh = (pad_top + *first_lh + 2.0).min(height);
                        draw_filled_rect(surface, x + 0.5, y + 0.5, (width - 1.0).max(1.0), hh, *hbg);
                        draw_h_line(surface, x, y + hh, width, *border, 0.6);
                    }
                }
            }
            let text_x = match &style {
                BoxFrameStyle::Callout { .. } => x + 14.0,
                BoxFrameStyle::Code { .. } => x + 10.0,
            };
            let mut cur_y = y + pad_top;
            let mut all_text = String::new();
            for (idx, (spans, lh)) in lines.iter().enumerate() {
                if idx > 0 {
                    all_text.push('\n');
                }
                for s in spans {
                    all_text.push_str(&s.text);
                }
                draw_spans_line(surface, text_x, cur_y + lh * 0.75, spans);
                cur_y += lh;
            }
            boxes.push(PdfLayoutBox {
                page: page_idx,
                kind: kind.to_owned(),
                x,
                y,
                width,
                height,
                text: Some(all_text),
            });
        }
        PlacedOp::TableRow { x, y, width, row } => {
            let cell_pad_x = 6.0;
            let cell_pad_y = 5.0;
            let line_height = 13.5;
            for cell in &row.cells {
                let offset_x: f32 = row.col_widths[..cell.col_start].iter().sum();
                let cell_w: f32 = row.col_widths[cell.col_start..cell.col_start + cell.col_span]
                    .iter()
                    .sum();
                let cx = x + offset_x;
                let bg = if cell.is_header {
                    COLOR_HEADER_BG
                } else {
                    [255, 255, 255]
                };
                draw_filled_stroked_rect(surface, cx, y, cell_w, row.height, bg, COLOR_BORDER, 0.6);

                let mut cell_text = String::new();
                for (l_idx, line) in cell.lines.iter().enumerate() {
                    if l_idx > 0 {
                        cell_text.push('\n');
                    }
                    for s in line {
                        cell_text.push_str(&s.text);
                    }
                    let baseline = y + cell_pad_y + (l_idx as f32) * line_height + 9.5;
                    draw_spans_line(surface, cx + cell_pad_x, baseline, line);
                }
                boxes.push(PdfLayoutBox {
                    page: page_idx,
                    kind: "table_cell".to_owned(),
                    x: cx,
                    y,
                    width: cell_w,
                    height: row.height,
                    text: (!cell_text.trim().is_empty()).then_some(cell_text),
                });
            }
            let _ = width;
        }
        PlacedOp::Image { image, x, y, size } => {
            surface.push_transform(&Transform::from_translate(x, y));
            surface.draw_image(image, size);
            surface.pop();
            boxes.push(PdfLayoutBox {
                page: page_idx,
                kind: "image".to_owned(),
                x,
                y,
                width: size.width(),
                height: size.height(),
                text: None,
            });
        }
        PlacedOp::Rule { x, y, width } => {
            draw_h_line(surface, x, y, width, COLOR_BORDER, 0.9);
            boxes.push(PdfLayoutBox {
                page: page_idx,
                kind: "rule".to_owned(),
                x,
                y,
                width,
                height: 1.0,
                text: None,
            });
        }
    }
}

fn draw_spans_line(surface: &mut krilla::surface::Surface<'_>, start_x: f32, baseline_y: f32, spans: &[TextSpan]) {
    let mut cur_x = start_x;
    for span in spans {
        if span.text.is_empty() {
            continue;
        }
        let w = span.width();
        let draw_x = if let Some(bg) = span.bg {
            let box_y = baseline_y - span.size * 0.88 + span.y_offset;
            let box_h = span.size * 1.15;
            draw_filled_rect(surface, cur_x, box_y, w, box_h, bg);
            cur_x + 2.0
        } else {
            cur_x
        };
        let ty = baseline_y + span.y_offset;
        if span.italic {
            surface.set_stroke(None);
            surface.set_fill(Some(Fill {
                paint: rgb::Color::new(span.color[0], span.color[1], span.color[2]).into(),
                opacity: NormalizedF32::ONE,
                rule: FillRule::NonZero,
            }));
            surface.push_transform(&Transform::from_translate(draw_x, ty));
            surface.push_transform(&Transform::from_skew(-0.21, 0.0));
            surface.draw_text(
                Point::from_xy(0.0, 0.0),
                span.font.embedded(),
                span.size,
                &span.text,
                false,
                TextDirection::Auto,
            );
            surface.pop();
            surface.pop();
        } else {
            draw_simple_text(surface, draw_x, ty, span.font, span.size, span.color, &span.text);
        }
        let text_w = span.font.text_width(&span.text, span.size);
        if span.underline && text_w > 0.0 {
            draw_h_line(surface, draw_x, ty + 1.5, text_w, span.color, 0.6);
        }
        if span.strike && text_w > 0.0 {
            draw_h_line(surface, draw_x, ty - span.size * 0.32, text_w, span.color, 0.6);
        }
        cur_x += w;
    }
}

fn draw_simple_text(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    baseline_y: f32,
    font: Font,
    size: f32,
    color: [u8; 3],
    text: &str,
) {
    if text.is_empty() {
        return;
    }
    surface.set_stroke(None);
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(color[0], color[1], color[2]).into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }));
    surface.draw_text(
        Point::from_xy(x, baseline_y),
        font.embedded(),
        size,
        text,
        false,
        TextDirection::Auto,
    );
}

fn draw_filled_rect(surface: &mut krilla::surface::Surface<'_>, x: f32, y: f32, w: f32, h: f32, color: [u8; 3]) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let Some(rect) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    if let Some(path) = pb.finish() {
        surface.set_stroke(None);
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(color[0], color[1], color[2]).into(),
            opacity: NormalizedF32::ONE,
            rule: FillRule::NonZero,
        }));
        surface.draw_path(&path);
    }
}

fn draw_filled_stroked_rect(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill: [u8; 3],
    stroke: [u8; 3],
    stroke_width: f32,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let Some(rect) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    if let Some(path) = pb.finish() {
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(fill[0], fill[1], fill[2]).into(),
            opacity: NormalizedF32::ONE,
            rule: FillRule::NonZero,
        }));
        surface.set_stroke(Some(Stroke {
            paint: rgb::Color::new(stroke[0], stroke[1], stroke[2]).into(),
            width: stroke_width,
            ..Default::default()
        }));
        surface.draw_path(&path);
    }
}

fn draw_h_line(surface: &mut krilla::surface::Surface<'_>, x: f32, y: f32, w: f32, color: [u8; 3], stroke_width: f32) {
    if w <= 0.0 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    if let Some(path) = pb.finish() {
        surface.set_fill(None);
        surface.set_stroke(Some(Stroke {
            paint: rgb::Color::new(color[0], color[1], color[2]).into(),
            width: stroke_width,
            ..Default::default()
        }));
        surface.draw_path(&path);
    }
}

fn truncate_to_width(text: &str, font: Font, size: f32, max_w: f32) -> String {
    if font.text_width(text, size) <= max_w {
        return text.to_owned();
    }
    let ell = "…";
    let ell_w = font.text_width(ell, size);
    let mut out = String::new();
    let mut w = 0.0;
    for ch in text.chars() {
        let cw = font.char_width(ch, size);
        if w + cw + ell_w > max_w {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push_str(ell);
    out
}

fn parse_hex_rgb(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim().strip_prefix('#')?;
    match s.len() {
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            Some([r, g, b])
        }
        3 => {
            let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
            Some([r, g, b])
        }
        _ => None,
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

fn value_as_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
}

fn raw_text(node: &Value) -> String {
    children(node)
        .iter()
        .filter_map(|t| t.get("text").and_then(Value::as_str))
        .collect()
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

pub fn to_pdf(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    images: &HashMap<String, Image>,
) -> crate::ExportResult<Vec<u8>> {
    to_pdf_with_macros(
        title,
        doc,
        include_assets,
        issue_summaries,
        images,
        &MacroRenderContext::default(),
    )
}

pub fn to_pdf_with_macros(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    images: &HashMap<String, Image>,
    macros: &MacroRenderContext,
) -> crate::ExportResult<Vec<u8>> {
    let (bytes, _) = render_pdf_with_layout(title, doc, include_assets, issue_summaries, images, macros)?;
    Ok(bytes)
}

pub fn render_pdf_with_layout(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    images: &HashMap<String, Image>,
    macros: &MacroRenderContext,
) -> crate::ExportResult<(Vec<u8>, Vec<PdfLayoutBox>)> {
    let mut collector = DocCollector::new(issue_summaries, include_assets, images, macros, 0, Some(0));
    collector.collect_doc(title, doc, true, false);
    let pass1 = paginate_items(&collector.items);

    let mut items = collector.items;
    let mut updated_toc = false;
    for item in &mut items {
        if let LayoutItem::TocPlaceholder { entries } = item {
            for entry in entries {
                if let Some(h_idx) = entry.heading_idx {
                    entry.page_num = pass1.heading_pages.get(&(0, h_idx)).copied();
                }
            }
            updated_toc = true;
        }
    }
    let final_pages = if updated_toc {
        paginate_items(&items).pages
    } else {
        pass1.pages
    };
    render_pages_to_pdf(title, final_pages)
}

pub fn to_combined_pdf(
    root_title: &str,
    sections: &[PdfSection<'_>],
    include_assets: bool,
) -> crate::ExportResult<Vec<u8>> {
    let (bytes, _) = render_combined_pdf_with_layout(root_title, sections, include_assets)?;
    Ok(bytes)
}

pub fn render_combined_pdf_with_layout(
    root_title: &str,
    sections: &[PdfSection<'_>],
    include_assets: bool,
) -> crate::ExportResult<(Vec<u8>, Vec<PdfLayoutBox>)> {
    let mut toc_entries: Vec<TocEntry> = Vec::new();
    let mut section_items: Vec<LayoutItem> = Vec::new();

    for (sec_idx, section) in sections.iter().enumerate() {
        if sec_idx > 0 {
            section_items.push(LayoutItem::PageBreak);
        }
        let mut sub = DocCollector::new(
            section.issue_summaries,
            include_assets,
            section.images,
            section.macros,
            0,
            Some(sec_idx),
        );
        sub.collect_doc(section.title, section.doc, false, true);

        if !section.title.trim().is_empty() {
            toc_entries.push(TocEntry {
                level: 1,
                text: section.title.trim().to_owned(),
                section_idx: Some(sec_idx),
                heading_idx: None,
                page_num: None,
            });
        }
        for (h_idx, h_level, h_text) in &sub.collected_headings {
            toc_entries.push(TocEntry {
                level: (*h_level + 1).min(3),
                text: h_text.clone(),
                section_idx: Some(sec_idx),
                heading_idx: Some(*h_idx),
                page_num: None,
            });
        }
        section_items.extend(sub.items);
    }

    let build_full_items = |entries: Vec<TocEntry>| -> Vec<LayoutItem> {
        let mut all = Vec::new();
        if !root_title.trim().is_empty() {
            let clean = root_title.trim().to_owned();
            let lines = wrap_spans(
                &[TextSpan::plain(clean.clone(), Font::Bold, 22.0, COLOR_TEXT)],
                CONTENT_WIDTH,
            );
            all.push(LayoutItem::Heading {
                level: 1,
                title: clean,
                lines,
                size: 22.0,
                x: MARGIN_X,
                width: CONTENT_WIDTH,
                space_before: 4.0,
                rule_below: true,
                section_marker: None,
                heading_marker: None,
            });
        }
        if !entries.is_empty() {
            all.push(LayoutItem::TocPlaceholder { entries });
            all.push(LayoutItem::PageBreak);
        }
        all.extend(section_items.clone());
        all
    };

    let pass1 = paginate_items(&build_full_items(toc_entries.clone()));
    for entry in &mut toc_entries {
        entry.page_num = match (entry.section_idx, entry.heading_idx) {
            (Some(sec), Some(h)) => pass1.heading_pages.get(&(sec, h)).copied(),
            (Some(sec), None) => pass1.section_pages.get(&sec).copied(),
            _ => None,
        };
    }
    let pass2 = paginate_items(&build_full_items(toc_entries));
    render_pages_to_pdf(root_title, pass2.pages)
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
