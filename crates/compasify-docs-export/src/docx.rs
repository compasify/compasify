use std::collections::{HashMap, HashSet};
use std::io::{self, Cursor, Write};

use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesText, Event};
use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use compasify_richtext::MacroRenderContext;
use compasify_richtext::tiptap;

const PAGE_BODY_TWIPS: u32 = 9360; // 6.5 inches (Letter/A4 usable width)

pub fn to_docx(
    title: &str,
    doc: &Value,
    include_assets: bool,
    issue_summaries: &HashMap<String, String>,
    images: &HashMap<String, Vec<u8>>,
    macros: &MacroRenderContext,
) -> crate::ExportResult<Vec<u8>> {
    let mut ctx = DocxBuildContext::new(include_assets, issue_summaries, images, macros);
    let body_xml = ctx.render_document_xml(title, doc).map_err(|err| {
        tracing::error!(?err, "Could not generate DOCX document XML");
        crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
    })?;
    let rels_xml = ctx.render_document_rels_xml().map_err(|err| {
        tracing::error!(?err, "Could not generate DOCX relationships XML");
        crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
    })?;
    let content_types_xml = ctx.render_content_types_xml().map_err(|err| {
        tracing::error!(?err, "Could not generate DOCX Content_Types XML");
        crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
    })?;
    let root_rels_xml = render_root_rels_xml().map_err(|err| {
        tracing::error!(?err, "Could not generate DOCX root rels XML");
        crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
    })?;
    let styles_xml = render_styles_xml().map_err(|err| {
        tracing::error!(?err, "Could not generate DOCX styles XML");
        crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
    })?;
    let numbering_xml = render_numbering_xml().map_err(|err| {
        tracing::error!(?err, "Could not generate DOCX numbering XML");
        crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
    })?;

    let cursor = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

    let write_entry = |zip: &mut ZipWriter<Cursor<Vec<u8>>>,
                       path: &str,
                       bytes: &[u8],
                       options: SimpleFileOptions|
     -> crate::ExportResult<()> {
        zip.start_file(path, options).map_err(|err| {
            tracing::error!(?err, path, "Could not start DOCX ZIP entry");
            crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
        })?;
        zip.write_all(bytes).map_err(|err| {
            tracing::error!(?err, path, "Could not write DOCX ZIP entry");
            crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
        })?;
        Ok(())
    };

    write_entry(&mut zip, "[Content_Types].xml", &content_types_xml, opts)?;
    write_entry(&mut zip, "_rels/.rels", &root_rels_xml, opts)?;
    write_entry(&mut zip, "word/document.xml", &body_xml, opts)?;
    write_entry(&mut zip, "word/_rels/document.xml.rels", &rels_xml, opts)?;
    write_entry(&mut zip, "word/styles.xml", &styles_xml, opts)?;
    write_entry(&mut zip, "word/numbering.xml", &numbering_xml, opts)?;

    for media in &ctx.media_entries {
        write_entry(&mut zip, &format!("word/{}", media.target), &media.bytes, stored_opts)?;
    }

    let finished = zip.finish().map_err(|err| {
        tracing::error!(?err, "Could not finalize DOCX ZIP");
        crate::ExportError(format!("Could not generate Docs DOCX: {err}"))
    })?;
    Ok(finished.into_inner())
}

struct MediaEntry {
    rid: String,
    target: String,
    ext: String,
    mime: String,
    bytes: Vec<u8>,
    cx_emu: u64,
    cy_emu: u64,
    doc_pr_id: u64,
}

struct LinkRel {
    rid: String,
    target: String,
}

struct DocxBuildContext<'a> {
    include_assets: bool,
    issue_summaries: &'a HashMap<String, String>,
    images: &'a HashMap<String, Vec<u8>>,
    macros: &'a MacroRenderContext,
    next_rid: usize,
    media_entries: Vec<MediaEntry>,
    media_by_src: HashMap<String, usize>,
    link_rels: Vec<LinkRel>,
    link_by_url: HashMap<String, String>,
}

impl<'a> DocxBuildContext<'a> {
    fn new(
        include_assets: bool,
        issue_summaries: &'a HashMap<String, String>,
        images: &'a HashMap<String, Vec<u8>>,
        macros: &'a MacroRenderContext,
    ) -> Self {
        Self {
            include_assets,
            issue_summaries,
            images,
            macros,
            next_rid: 3, // rId1 = styles.xml, rId2 = numbering.xml
            media_entries: Vec::new(),
            media_by_src: HashMap::new(),
            link_rels: Vec::new(),
            link_by_url: HashMap::new(),
        }
    }

    fn alloc_rid(&mut self) -> String {
        let rid = format!("rId{}", self.next_rid);
        self.next_rid += 1;
        rid
    }

    fn register_link(&mut self, url: &str) -> Option<String> {
        if !tiptap::is_safe_url(url) {
            return None;
        }
        let clean = url.trim().to_owned();
        if let Some(existing) = self.link_by_url.get(&clean) {
            return Some(existing.clone());
        }
        let rid = self.alloc_rid();
        self.link_rels.push(LinkRel {
            rid: rid.clone(),
            target: clean.clone(),
        });
        self.link_by_url.insert(clean, rid.clone());
        Some(rid)
    }

    fn register_image(&mut self, src: &str) -> Option<usize> {
        if !self.include_assets {
            return None;
        }
        if let Some(&idx) = self.media_by_src.get(src) {
            return Some(idx);
        }
        let bytes = self.images.get(src)?;
        let (ext, mime, px_w, px_h) = sniff_image(bytes)?;
        let idx = self.media_entries.len();
        let num = idx + 1;
        let rid = self.alloc_rid();
        let target = format!("media/image{num}.{ext}");

        let max_cx: u64 = 5_669_280; // ~6.2 inches
        let raw_cx = u64::from(px_w).saturating_mul(9525);
        let raw_cy = u64::from(px_h).saturating_mul(9525);
        let (cx_emu, cy_emu) = if raw_cx > max_cx && raw_cx > 0 {
            let scaled_cy = (raw_cy as u128 * max_cx as u128 / raw_cx as u128) as u64;
            (max_cx, scaled_cy.max(9525))
        } else {
            (raw_cx.max(9525), raw_cy.max(9525))
        };

        self.media_entries.push(MediaEntry {
            rid,
            target,
            ext: ext.to_owned(),
            mime: mime.to_owned(),
            bytes: bytes.clone(),
            cx_emu,
            cy_emu,
            doc_pr_id: num as u64,
        });
        self.media_by_src.insert(src.to_owned(), idx);
        Some(idx)
    }

    fn render_document_xml(&mut self, title: &str, doc: &Value) -> io::Result<Vec<u8>> {
        let mut w = Writer::new(Vec::new());
        w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))))?;

        w.create_element("w:document")
            .with_attributes([
                (
                    "xmlns:w",
                    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                ),
                (
                    "xmlns:r",
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
                ),
                (
                    "xmlns:wp",
                    "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
                ),
                ("xmlns:a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
                ("xmlns:pic", "http://schemas.openxmlformats.org/drawingml/2006/picture"),
            ])
            .write_inner_content(|w| {
                w.create_element("w:body").write_inner_content(|w| {
                    if !title.trim().is_empty() {
                        write_styled_paragraph(w, Some("Title"), None, |w| {
                            write_run(w, title.trim(), &RunFmt::default())
                        })?;
                    }
                    let headings = tiptap::extract_headings(doc);
                    let mut wrote_any = !title.trim().is_empty();
                    for node in children(doc) {
                        if node.get("type").and_then(Value::as_str) == Some("tocBlock") {
                            if !headings.is_empty() {
                                write_styled_paragraph(w, Some("Heading2"), None, |w| {
                                    write_run(w, "Table of Contents", &RunFmt::default())
                                })?;
                                for h in &headings {
                                    let left_twips = 360 * u32::from(h.level.saturating_sub(1));
                                    write_indented_paragraph(w, left_twips, |w| {
                                        write_run(w, &h.text, &RunFmt::default())
                                    })?;
                                }
                                wrote_any = true;
                            }
                        } else {
                            self.write_block(w, node, 0, 0)?;
                            wrote_any = true;
                        }
                    }
                    if !wrote_any {
                        w.create_element("w:p").write_empty()?;
                    }
                    w.create_element("w:sectPr").write_inner_content(|w| {
                        w.create_element("w:pgSz")
                            .with_attributes([("w:w", "11906"), ("w:h", "16838")])
                            .write_empty()?;
                        w.create_element("w:pgMar")
                            .with_attributes([
                                ("w:top", "1134"),
                                ("w:right", "1134"),
                                ("w:bottom", "1134"),
                                ("w:left", "1134"),
                            ])
                            .write_empty()?;
                        Ok(())
                    })?;
                    Ok(())
                })?;
                Ok(())
            })?;

        Ok(w.into_inner())
    }

    fn write_block(
        &mut self,
        w: &mut Writer<Vec<u8>>,
        node: &Value,
        list_level: usize,
        macro_depth: usize,
    ) -> io::Result<()> {
        let node_type = node.get("type").and_then(Value::as_str).unwrap_or_default();
        match node_type {
            "heading" => {
                let level = node
                    .get("attrs")
                    .and_then(|a| a.get("level"))
                    .and_then(Value::as_u64)
                    .unwrap_or(1)
                    .clamp(1, 6);
                let style = format!("Heading{level}");
                write_styled_paragraph(w, Some(&style), None, |w| {
                    self.write_inlines(w, children(node), &RunFmt::default())
                })?;
            }
            "paragraph" => {
                self.write_paragraph_node(w, node, None, None)?;
            }
            "bulletList" | "orderedList" | "taskList" => {
                let num_id = if node_type == "orderedList" { "2" } else { "1" };
                let lvl = list_level.min(8);
                for item in children(node) {
                    if node_type == "taskList" {
                        let checked = item
                            .get("attrs")
                            .and_then(|a| a.get("checked"))
                            .and_then(Value::as_bool)
                            == Some(true);
                        let prefix = if checked { "[x] " } else { "[ ] " };
                        let prefix_color = if checked { "16A34A" } else { "64748B" };
                        let item_children = children(item);
                        if item_children.is_empty() {
                            write_indented_paragraph(w, (lvl as u32 + 1) * 360, |w| {
                                write_run(
                                    w,
                                    prefix,
                                    &RunFmt {
                                        bold: true,
                                        mono: true,
                                        color: Some(prefix_color.to_owned()),
                                        ..Default::default()
                                    },
                                )
                            })?;
                        } else {
                            for (idx, child) in item_children.iter().enumerate() {
                                if idx == 0 && child.get("type").and_then(Value::as_str) == Some("paragraph") {
                                    write_indented_paragraph(w, (lvl as u32 + 1) * 360, |w| {
                                        write_run(
                                            w,
                                            prefix,
                                            &RunFmt {
                                                bold: true,
                                                mono: true,
                                                color: Some(prefix_color.to_owned()),
                                                ..Default::default()
                                            },
                                        )?;
                                        self.write_inlines(w, children(child), &RunFmt::default())
                                    })?;
                                } else {
                                    self.write_block(w, child, lvl + 1, macro_depth)?;
                                }
                            }
                        }
                    } else {
                        for (idx, child) in children(item).iter().enumerate() {
                            if idx == 0 && child.get("type").and_then(Value::as_str) == Some("paragraph") {
                                self.write_paragraph_node(w, child, Some("ListParagraph"), Some((num_id, lvl)))?;
                            } else {
                                self.write_block(w, child, lvl + 1, macro_depth)?;
                            }
                        }
                    }
                }
            }
            "blockquote" => {
                for child in children(node) {
                    if child.get("type").and_then(Value::as_str) == Some("paragraph") {
                        write_styled_paragraph(w, Some("Quote"), None, |w| {
                            self.write_inlines(
                                w,
                                children(child),
                                &RunFmt {
                                    italic: true,
                                    color: Some("44546F".to_owned()),
                                    ..Default::default()
                                },
                            )
                        })?;
                    } else {
                        self.write_block(w, child, list_level, macro_depth)?;
                    }
                }
            }
            "callout" => {
                let tone = attr(node, "tone").unwrap_or_else(|| "info".to_owned());
                let (fill, border_color, label) = match tone.as_str() {
                    "warning" => ("FFF7D6", "D97706", "WARNING"),
                    "success" => ("DCFFF1", "16A34A", "SUCCESS"),
                    "danger" => ("FFECEB", "DC2626", "DANGER"),
                    "neutral" => ("F1F2F4", "64748B", "NOTE"),
                    _ => ("E9F2FF", "0C66E4", "INFO"),
                };
                self.write_callout_table(w, fill, border_color, label, children(node), macro_depth)?;
            }
            "codeBlock" => {
                let lang = attr(node, "language");
                let code = raw_text(node);
                if lang.as_deref().is_some_and(|l| l.eq_ignore_ascii_case("mermaid")) {
                    self.write_code_box(w, Some("Mermaid Diagram"), &code, "EEF2FF", "6366F1")?;
                } else {
                    let header = match (attr(node, "filename"), lang) {
                        (Some(f), Some(l)) => Some(format!("{f} ({l})")),
                        (Some(f), None) => Some(f),
                        (None, Some(l)) => Some(l),
                        (None, None) => None,
                    };
                    self.write_code_box(w, header.as_deref(), &code, "F4F5F7", "CBD5E1")?;
                }
            }
            "drawioBlock" => {
                let title = attr(node, "title").unwrap_or_default();
                self.write_code_box(w, Some("draw.io Diagram"), &title, "EEF2FF", "6366F1")?;
            }
            "mermaidBlock" => {
                let code = attr(node, "code").unwrap_or_default();
                self.write_code_box(w, Some("Mermaid Diagram"), &code, "EEF2FF", "6366F1")?;
            }
            "mathBlock" => {
                let latex = attr(node, "latex").unwrap_or_default();
                self.write_code_box(w, Some("Formula (LaTeX)"), &latex, "F8FAFC", "CBD5E1")?;
            }
            "table" => {
                self.write_table(w, node, macro_depth)?;
            }
            "layoutColumns" => {
                let cols: Vec<&Value> = children(node)
                    .iter()
                    .filter(|c| c.get("type").and_then(Value::as_str) == Some("layoutColumn"))
                    .collect();
                if !cols.is_empty() {
                    let col_w = (PAGE_BODY_TWIPS / cols.len() as u32).max(1200);
                    w.create_element("w:tbl").write_inner_content(|w| {
                        w.create_element("w:tblPr").write_inner_content(|w| {
                            w.create_element("w:tblW")
                                .with_attributes([("w:w", &*PAGE_BODY_TWIPS.to_string()), ("w:type", "dxa")])
                                .write_empty()?;
                            w.create_element("w:tblBorders").write_inner_content(|w| {
                                for edge in ["w:top", "w:left", "w:bottom", "w:right", "w:insideH", "w:insideV"] {
                                    w.create_element(edge).with_attribute(("w:val", "none")).write_empty()?;
                                }
                                Ok(())
                            })?;
                            Ok(())
                        })?;
                        w.create_element("w:tr").write_inner_content(|w| {
                            for col in &cols {
                                w.create_element("w:tc").write_inner_content(|w| {
                                    w.create_element("w:tcPr").write_inner_content(|w| {
                                        w.create_element("w:tcW")
                                            .with_attributes([("w:w", &*col_w.to_string()), ("w:type", "dxa")])
                                            .write_empty()?;
                                        Ok(())
                                    })?;
                                    let inner = children(col);
                                    if inner.is_empty() {
                                        w.create_element("w:p").write_empty()?;
                                    } else {
                                        for child in inner {
                                            self.write_block(w, child, 0, macro_depth)?;
                                        }
                                    }
                                    Ok(())
                                })?;
                            }
                            Ok(())
                        })?;
                        Ok(())
                    })?;
                }
            }
            "tabsBlock" => {
                for panel in children(node) {
                    if panel.get("type").and_then(Value::as_str) != Some("tabPanel") {
                        continue;
                    }
                    let title = attr(panel, "title").unwrap_or_else(|| "Tab".to_owned());
                    let header = match attr(panel, "language") {
                        Some(l) => format!("{title} ({l})"),
                        None => title,
                    };
                    write_styled_paragraph(w, Some("Heading4"), None, |w| {
                        write_run(
                            w,
                            &header,
                            &RunFmt {
                                bold: true,
                                color: Some("0C66E4".to_owned()),
                                ..Default::default()
                            },
                        )
                    })?;
                    for child in children(panel) {
                        self.write_block(w, child, list_level, macro_depth)?;
                    }
                }
            }
            "toggleBlock" => {
                let title = attr(node, "title").unwrap_or_else(|| "Toggle".to_owned());
                write_styled_paragraph(w, None, None, |w| {
                    write_run(
                        w,
                        &format!("▸ {title}"),
                        &RunFmt {
                            bold: true,
                            ..Default::default()
                        },
                    )
                })?;
                for child in children(node) {
                    self.write_block(w, child, list_level, macro_depth)?;
                }
            }
            "excerpt" => {
                if let Some(name) = attr(node, "name") {
                    write_styled_paragraph(w, None, None, |w| {
                        write_run(
                            w,
                            &format!("Excerpt: {name}"),
                            &RunFmt {
                                bold: true,
                                italic: true,
                                color: Some("64748B".to_owned()),
                                ..Default::default()
                            },
                        )
                    })?;
                }
                for child in children(node) {
                    self.write_block(w, child, list_level, macro_depth)?;
                }
            }
            "excerptInclude" => {
                if let Some(page_id) = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64) {
                    let excerpt_name = attr(node, "excerpt_name");
                    let key = MacroRenderContext::excerpt_key(page_id, excerpt_name.as_deref());
                    if macro_depth == 0
                        && let Some(resolved) = self.macros.excerpts.get(&key)
                        && !resolved.restricted
                        && let Some(content_doc) = &resolved.content_doc
                    {
                        for child in children(content_doc) {
                            self.write_block(w, child, 0, macro_depth + 1)?;
                        }
                    } else {
                        write_styled_paragraph(w, None, None, |w| {
                            write_run(
                                w,
                                "[Restricted Page]",
                                &RunFmt {
                                    italic: true,
                                    color: Some("64748B".to_owned()),
                                    ..Default::default()
                                },
                            )
                        })?;
                    }
                }
            }
            "contentByLabel" => {
                let key = MacroRenderContext::content_by_label_key(node);
                if let Some(entries) = self.macros.content_by_label.get(&key) {
                    for entry in entries {
                        let rid = self.register_link(&entry.url);
                        let title = entry.title.clone();
                        let excerpt = entry.excerpt_text.clone();
                        write_styled_paragraph(w, Some("ListParagraph"), Some(("1", 0)), |w| {
                            if let Some(ref rid) = rid {
                                write_hyperlink_run(w, rid, &title, &RunFmt::default())?;
                            } else {
                                write_run(w, &title, &RunFmt::default())?;
                            }
                            if let Some(ref ex) = excerpt
                                && !ex.trim().is_empty()
                            {
                                write_run(
                                    w,
                                    &format!(" — {}", ex.trim()),
                                    &RunFmt {
                                        color: Some("64748B".to_owned()),
                                        ..Default::default()
                                    },
                                )?;
                            }
                            Ok(())
                        })?;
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
                            "content": [{ "type": "paragraph", "content": [{
                                "type": "text",
                                "text": row.title,
                                "marks": [{ "type": "link", "attrs": { "href": row.url } }]
                            }] }]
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
                    self.write_table(w, &synthetic, macro_depth)?;
                }
            }
            "inlineTasksReport" => {
                let key = MacroRenderContext::inline_tasks_report_key(node);
                if let Some(tasks) = self.macros.inline_tasks_reports.get(&key) {
                    for task in tasks {
                        let box_str = if task.checked { "[x] " } else { "[ ] " };
                        let box_color = if task.checked { "16A34A" } else { "64748B" };
                        let rid = self.register_link(&task.page_url);
                        let body = task.body_text.clone();
                        let due = task.due_date.clone();
                        let page_title = task.page_title.clone();
                        write_indented_paragraph(w, 360, |w| {
                            write_run(
                                w,
                                box_str,
                                &RunFmt {
                                    bold: true,
                                    mono: true,
                                    color: Some(box_color.to_owned()),
                                    ..Default::default()
                                },
                            )?;
                            write_run(w, &body, &RunFmt::default())?;
                            if let Some(ref d) = due {
                                write_run(
                                    w,
                                    &format!(" ({d})"),
                                    &RunFmt {
                                        mono: true,
                                        color: Some("64748B".to_owned()),
                                        ..Default::default()
                                    },
                                )?;
                            }
                            write_run(w, " — ", &RunFmt::default())?;
                            if let Some(ref rid) = rid {
                                write_hyperlink_run(w, rid, &page_title, &RunFmt::default())?;
                            } else {
                                write_run(w, &page_title, &RunFmt::default())?;
                            }
                            Ok(())
                        })?;
                    }
                }
            }
            "footnoteDefinition" => {
                let id = attr(node, "id").unwrap_or_else(|| "1".to_owned());
                let def_children = children(node);
                if def_children.is_empty() {
                    write_styled_paragraph(w, None, None, |w| {
                        write_run(
                            w,
                            &format!("[^{id}]:"),
                            &RunFmt {
                                bold: true,
                                color: Some("64748B".to_owned()),
                                ..Default::default()
                            },
                        )
                    })?;
                } else {
                    for (idx, child) in def_children.iter().enumerate() {
                        if idx == 0 && child.get("type").and_then(Value::as_str) == Some("paragraph") {
                            write_indented_paragraph(w, 240, |w| {
                                write_run(
                                    w,
                                    &format!("[^{id}]: "),
                                    &RunFmt {
                                        bold: true,
                                        color: Some("64748B".to_owned()),
                                        ..Default::default()
                                    },
                                )?;
                                self.write_inlines(w, children(child), &RunFmt::default())
                            })?;
                        } else {
                            self.write_block(w, child, 0, macro_depth)?;
                        }
                    }
                }
            }
            "horizontalRule" => {
                w.create_element("w:p").write_inner_content(|w| {
                    w.create_element("w:pPr").write_inner_content(|w| {
                        w.create_element("w:pBdr").write_inner_content(|w| {
                            w.create_element("w:bottom")
                                .with_attributes([
                                    ("w:val", "single"),
                                    ("w:sz", "6"),
                                    ("w:space", "1"),
                                    ("w:color", "CBD5E1"),
                                ])
                                .write_empty()?;
                            Ok(())
                        })?;
                        Ok(())
                    })?;
                    Ok(())
                })?;
            }
            "image" | "mediaEmbed" => {
                self.write_media_paragraph(w, node)?;
            }
            "tocBlock" => {}
            _ => {
                let ch = children(node);
                if ch.is_empty() {
                    if matches!(
                        node_type,
                        "text"
                            | "mention"
                            | "statusBadge"
                            | "dateInline"
                            | "mathInline"
                            | "footnoteReference"
                            | "issueEmbed"
                            | "pageEmbed"
                            | "smartLink"
                    ) {
                        write_styled_paragraph(w, None, None, |w| self.write_inline_node(w, node, &RunFmt::default()))?;
                    }
                } else {
                    for child in ch {
                        self.write_block(w, child, list_level, macro_depth)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn write_paragraph_node(
        &mut self,
        w: &mut Writer<Vec<u8>>,
        node: &Value,
        style: Option<&str>,
        numbering: Option<(&str, usize)>,
    ) -> io::Result<()> {
        let mut inline_buf: Vec<Value> = Vec::new();
        for child in children(node) {
            if matches!(child.get("type").and_then(Value::as_str), Some("image" | "mediaEmbed")) {
                if !inline_buf.is_empty() {
                    write_styled_paragraph(w, style, numbering, |w| {
                        self.write_inlines(w, &inline_buf, &RunFmt::default())
                    })?;
                    inline_buf.clear();
                }
                self.write_media_paragraph(w, child)?;
            } else {
                inline_buf.push(child.clone());
            }
        }
        if !inline_buf.is_empty() || children(node).is_empty() {
            write_styled_paragraph(w, style, numbering, |w| {
                self.write_inlines(w, &inline_buf, &RunFmt::default())
            })?;
        }
        Ok(())
    }

    fn write_media_paragraph(&mut self, w: &mut Writer<Vec<u8>>, node: &Value) -> io::Result<()> {
        if let Some(src) = attr(node, "src")
            && let Some(idx) = self.register_image(&src)
        {
            let media = &self.media_entries[idx];
            let rid = media.rid.clone();
            let cx = media.cx_emu.to_string();
            let cy = media.cy_emu.to_string();
            let doc_pr_id = media.doc_pr_id.to_string();
            let alt = attr(node, "alt")
                .or_else(|| attr(node, "filename"))
                .unwrap_or_else(|| format!("Image {}", media.doc_pr_id));
            return w
                .create_element("w:p")
                .write_inner_content(|w| {
                    w.create_element("w:r").write_inner_content(|w| {
                        w.create_element("w:drawing").write_inner_content(|w| {
                            w.create_element("wp:inline").write_inner_content(|w| {
                                w.create_element("wp:extent")
                                    .with_attributes([("cx", cx.as_str()), ("cy", cy.as_str())])
                                    .write_empty()?;
                                w.create_element("wp:docPr")
                                    .with_attributes([("id", doc_pr_id.as_str()), ("name", alt.as_str())])
                                    .write_empty()?;
                                w.create_element("a:graphic").write_inner_content(|w| {
                                    w.create_element("a:graphicData")
                                        .with_attribute((
                                            "uri",
                                            "http://schemas.openxmlformats.org/drawingml/2006/picture",
                                        ))
                                        .write_inner_content(|w| {
                                            w.create_element("pic:pic").write_inner_content(|w| {
                                                w.create_element("pic:nvPicPr").write_inner_content(|w| {
                                                    w.create_element("pic:cNvPr")
                                                        .with_attributes([
                                                            ("id", doc_pr_id.as_str()),
                                                            ("name", alt.as_str()),
                                                        ])
                                                        .write_empty()?;
                                                    w.create_element("pic:cNvPicPr").write_empty()?;
                                                    Ok(())
                                                })?;
                                                w.create_element("pic:blipFill").write_inner_content(|w| {
                                                    w.create_element("a:blip")
                                                        .with_attribute(("r:embed", rid.as_str()))
                                                        .write_empty()?;
                                                    w.create_element("a:stretch").write_inner_content(|w| {
                                                        w.create_element("a:fillRect").write_empty()?;
                                                        Ok(())
                                                    })?;
                                                    Ok(())
                                                })?;
                                                w.create_element("pic:spPr").write_inner_content(|w| {
                                                    w.create_element("a:xfrm").write_inner_content(|w| {
                                                        w.create_element("a:off")
                                                            .with_attributes([("x", "0"), ("y", "0")])
                                                            .write_empty()?;
                                                        w.create_element("a:ext")
                                                            .with_attributes([("cx", cx.as_str()), ("cy", cy.as_str())])
                                                            .write_empty()?;
                                                        Ok(())
                                                    })?;
                                                    w.create_element("a:prstGeom")
                                                        .with_attribute(("prst", "rect"))
                                                        .write_empty()?;
                                                    Ok(())
                                                })?;
                                                Ok(())
                                            })?;
                                            Ok(())
                                        })?;
                                    Ok(())
                                })?;
                                Ok(())
                            })?;
                            Ok(())
                        })?;
                        Ok(())
                    })?;
                    Ok(())
                })
                .map(|_| ());
        }
        let fallback = attr(node, "alt")
            .or_else(|| attr(node, "filename"))
            .unwrap_or_else(|| "Attachment".to_owned());
        write_styled_paragraph(w, None, None, |w| {
            write_run(
                w,
                &format!("[{fallback}]"),
                &RunFmt {
                    italic: true,
                    color: Some("64748B".to_owned()),
                    ..Default::default()
                },
            )
        })
    }

    fn write_callout_table(
        &mut self,
        w: &mut Writer<Vec<u8>>,
        fill: &str,
        border_color: &str,
        label: &str,
        inner: &[Value],
        macro_depth: usize,
    ) -> io::Result<()> {
        w.create_element("w:tbl").write_inner_content(|w| {
            w.create_element("w:tblPr").write_inner_content(|w| {
                w.create_element("w:tblW")
                    .with_attributes([("w:w", &*PAGE_BODY_TWIPS.to_string()), ("w:type", "dxa")])
                    .write_empty()?;
                w.create_element("w:tblBorders").write_inner_content(|w| {
                    w.create_element("w:left")
                        .with_attributes([
                            ("w:val", "single"),
                            ("w:sz", "24"),
                            ("w:space", "0"),
                            ("w:color", border_color),
                        ])
                        .write_empty()?;
                    for edge in ["w:top", "w:bottom", "w:right"] {
                        w.create_element(edge)
                            .with_attributes([("w:val", "single"), ("w:sz", "4"), ("w:space", "0"), ("w:color", fill)])
                            .write_empty()?;
                    }
                    Ok(())
                })?;
                Ok(())
            })?;
            w.create_element("w:tr").write_inner_content(|w| {
                w.create_element("w:tc").write_inner_content(|w| {
                    w.create_element("w:tcPr").write_inner_content(|w| {
                        w.create_element("w:tcW")
                            .with_attributes([("w:w", &*PAGE_BODY_TWIPS.to_string()), ("w:type", "dxa")])
                            .write_empty()?;
                        w.create_element("w:shd")
                            .with_attributes([("w:val", "clear"), ("w:color", "auto"), ("w:fill", fill)])
                            .write_empty()?;
                        Ok(())
                    })?;
                    write_styled_paragraph(w, None, None, |w| {
                        write_run(
                            w,
                            label,
                            &RunFmt {
                                bold: true,
                                color: Some(border_color.to_owned()),
                                ..Default::default()
                            },
                        )
                    })?;
                    for child in inner {
                        self.write_block(w, child, 0, macro_depth)?;
                    }
                    Ok(())
                })?;
                Ok(())
            })?;
            Ok(())
        })?;
        w.create_element("w:p").write_empty()?;
        Ok(())
    }

    fn write_code_box(
        &self,
        w: &mut Writer<Vec<u8>>,
        header: Option<&str>,
        code: &str,
        fill: &str,
        border_color: &str,
    ) -> io::Result<()> {
        w.create_element("w:tbl").write_inner_content(|w| {
            w.create_element("w:tblPr").write_inner_content(|w| {
                w.create_element("w:tblW")
                    .with_attributes([("w:w", &*PAGE_BODY_TWIPS.to_string()), ("w:type", "dxa")])
                    .write_empty()?;
                w.create_element("w:tblBorders").write_inner_content(|w| {
                    for edge in ["w:top", "w:left", "w:bottom", "w:right"] {
                        w.create_element(edge)
                            .with_attributes([
                                ("w:val", "single"),
                                ("w:sz", "4"),
                                ("w:space", "0"),
                                ("w:color", border_color),
                            ])
                            .write_empty()?;
                    }
                    Ok(())
                })?;
                Ok(())
            })?;
            w.create_element("w:tr").write_inner_content(|w| {
                w.create_element("w:tc").write_inner_content(|w| {
                    w.create_element("w:tcPr").write_inner_content(|w| {
                        w.create_element("w:tcW")
                            .with_attributes([("w:w", &*PAGE_BODY_TWIPS.to_string()), ("w:type", "dxa")])
                            .write_empty()?;
                        w.create_element("w:shd")
                            .with_attributes([("w:val", "clear"), ("w:color", "auto"), ("w:fill", fill)])
                            .write_empty()?;
                        Ok(())
                    })?;
                    if let Some(hdr) = header {
                        write_styled_paragraph(w, None, None, |w| {
                            write_run(
                                w,
                                hdr,
                                &RunFmt {
                                    bold: true,
                                    color: Some("475569".to_owned()),
                                    ..Default::default()
                                },
                            )
                        })?;
                    }
                    write_styled_paragraph(w, Some("CodeBlock"), None, |w| {
                        let lines: Vec<&str> = code.split('\n').collect();
                        for (idx, line) in lines.iter().enumerate() {
                            if idx > 0 {
                                w.create_element("w:r")
                                    .write_inner_content(|w| w.create_element("w:br").write_empty().map(|_| ()))?;
                            }
                            write_run(
                                w,
                                line,
                                &RunFmt {
                                    mono: true,
                                    ..Default::default()
                                },
                            )?;
                        }
                        Ok(())
                    })?;
                    Ok(())
                })?;
                Ok(())
            })?;
            Ok(())
        })?;
        w.create_element("w:p").write_empty()?;
        Ok(())
    }

    fn write_table(&mut self, w: &mut Writer<Vec<u8>>, node: &Value, macro_depth: usize) -> io::Result<()> {
        let rows = children(node);
        if rows.is_empty() {
            return Ok(());
        }
        let max_cols = rows
            .iter()
            .map(|r| {
                children(r)
                    .iter()
                    .map(|c| {
                        c.get("attrs")
                            .and_then(|a| a.get("colspan"))
                            .and_then(value_as_u64)
                            .unwrap_or(1)
                    })
                    .sum::<u64>()
            })
            .max()
            .unwrap_or(1)
            .max(1) as u32;
        let base_col_w = (PAGE_BODY_TWIPS / max_cols).max(600);

        w.create_element("w:tbl").write_inner_content(|w| {
            w.create_element("w:tblPr").write_inner_content(|w| {
                w.create_element("w:tblW")
                    .with_attributes([("w:w", &*PAGE_BODY_TWIPS.to_string()), ("w:type", "dxa")])
                    .write_empty()?;
                w.create_element("w:tblBorders").write_inner_content(|w| {
                    for edge in ["w:top", "w:left", "w:bottom", "w:right", "w:insideH", "w:insideV"] {
                        w.create_element(edge)
                            .with_attributes([
                                ("w:val", "single"),
                                ("w:sz", "4"),
                                ("w:space", "0"),
                                ("w:color", "CBD5E1"),
                            ])
                            .write_empty()?;
                    }
                    Ok(())
                })?;
                Ok(())
            })?;

            for row in rows {
                let cells = children(row);
                let is_header_row = !cells.is_empty()
                    && cells
                        .iter()
                        .all(|c| c.get("type").and_then(Value::as_str) == Some("tableHeader"));
                w.create_element("w:tr").write_inner_content(|w| {
                    if is_header_row {
                        w.create_element("w:trPr")
                            .write_inner_content(|w| w.create_element("w:tblHeader").write_empty().map(|_| ()))?;
                    }
                    for cell in cells {
                        let is_header = cell.get("type").and_then(Value::as_str) == Some("tableHeader");
                        let colspan = cell
                            .get("attrs")
                            .and_then(|a| a.get("colspan"))
                            .and_then(value_as_u64)
                            .unwrap_or(1)
                            .clamp(1, 32) as u32;
                        let tc_w = (base_col_w * colspan).to_string();
                        w.create_element("w:tc").write_inner_content(|w| {
                            w.create_element("w:tcPr").write_inner_content(|w| {
                                w.create_element("w:tcW")
                                    .with_attributes([("w:w", tc_w.as_str()), ("w:type", "dxa")])
                                    .write_empty()?;
                                if colspan > 1 {
                                    w.create_element("w:gridSpan")
                                        .with_attribute(("w:val", colspan.to_string().as_str()))
                                        .write_empty()?;
                                }
                                if is_header {
                                    w.create_element("w:shd")
                                        .with_attributes([
                                            ("w:val", "clear"),
                                            ("w:color", "auto"),
                                            ("w:fill", "F1F5F9"),
                                        ])
                                        .write_empty()?;
                                }
                                Ok(())
                            })?;
                            let inner = children(cell);
                            if inner.is_empty() {
                                w.create_element("w:p").write_empty()?;
                            } else {
                                for block in inner {
                                    if is_header && block.get("type").and_then(Value::as_str) == Some("paragraph") {
                                        write_styled_paragraph(w, None, None, |w| {
                                            self.write_inlines(
                                                w,
                                                children(block),
                                                &RunFmt {
                                                    bold: true,
                                                    ..Default::default()
                                                },
                                            )
                                        })?;
                                    } else {
                                        self.write_block(w, block, 0, macro_depth)?;
                                    }
                                }
                            }
                            Ok(())
                        })?;
                    }
                    Ok(())
                })?;
            }
            Ok(())
        })?;
        w.create_element("w:p").write_empty()?;
        Ok(())
    }

    fn write_inlines(&mut self, w: &mut Writer<Vec<u8>>, nodes: &[Value], base: &RunFmt) -> io::Result<()> {
        for node in nodes {
            self.write_inline_node(w, node, base)?;
        }
        Ok(())
    }

    fn write_inline_node(&mut self, w: &mut Writer<Vec<u8>>, node: &Value, base: &RunFmt) -> io::Result<()> {
        match node.get("type").and_then(Value::as_str).unwrap_or_default() {
            "text" => {
                let text = node.get("text").and_then(Value::as_str).unwrap_or_default();
                if text.is_empty() {
                    return Ok(());
                }
                let mut fmt = base.clone();
                let mut link_href: Option<String> = None;
                if let Some(marks) = node.get("marks").and_then(Value::as_array) {
                    for mark in marks {
                        let mtype = mark.get("type").and_then(Value::as_str).unwrap_or_default();
                        let mattrs = mark.get("attrs");
                        match mtype {
                            "bold" => fmt.bold = true,
                            "italic" => fmt.italic = true,
                            "strike" => fmt.strike = true,
                            "underline" => fmt.underline = true,
                            "code" => {
                                fmt.mono = true;
                                fmt.shading = Some("F1F5F9".to_owned());
                            }
                            "subscript" => fmt.vert_align = Some("subscript"),
                            "superscript" => fmt.vert_align = Some("superscript"),
                            "textStyle" => {
                                if let Some(hex) = mattrs
                                    .and_then(|a| a.get("color"))
                                    .and_then(Value::as_str)
                                    .and_then(normalize_hex6)
                                {
                                    fmt.color = Some(hex);
                                }
                            }
                            "highlight" => {
                                fmt.shading = Some(
                                    mattrs
                                        .and_then(|a| a.get("color"))
                                        .and_then(Value::as_str)
                                        .and_then(normalize_hex6)
                                        .unwrap_or_else(|| "FEF08A".to_owned()),
                                );
                            }
                            "link" => {
                                if let Some(href) = mattrs.and_then(|a| a.get("href")).and_then(Value::as_str) {
                                    link_href = Some(href.to_owned());
                                }
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(href) = link_href
                    && let Some(rid) = self.register_link(&href)
                {
                    write_hyperlink_run(w, &rid, text, &fmt)?;
                } else {
                    write_run(w, text, &fmt)?;
                }
            }
            "hardBreak" => {
                w.create_element("w:r")
                    .write_inner_content(|w| w.create_element("w:br").write_empty().map(|_| ()))?;
            }
            "mention" => {
                let label = attr(node, "label").or_else(|| attr(node, "id")).unwrap_or_default();
                write_run(
                    w,
                    &format!("@{}", label.trim_start_matches('@')),
                    &RunFmt {
                        bold: true,
                        color: Some("0C66E4".to_owned()),
                        ..base.clone()
                    },
                )?;
            }
            "statusBadge" => {
                if let Some(label) = attr(node, "label") {
                    let (fg, bg) = match attr(node, "color").as_deref() {
                        Some("blue") => ("0C66E4", "E9F2FF"),
                        Some("green") => ("15803D", "DCFFF1"),
                        Some("yellow") => ("B45309", "FFF7D6"),
                        Some("red") => ("B91C1C", "FFECEB"),
                        Some("purple") => ("7E22CE", "F3E8FF"),
                        _ => ("172B4D", "F1F2F4"),
                    };
                    write_run(
                        w,
                        &format!("[{}]", label.trim()),
                        &RunFmt {
                            bold: true,
                            color: Some(fg.to_owned()),
                            shading: Some(bg.to_owned()),
                            ..base.clone()
                        },
                    )?;
                }
            }
            "dateInline" => {
                if let Some(date) = attr(node, "date") {
                    write_run(
                        w,
                        &date,
                        &RunFmt {
                            mono: true,
                            shading: Some("F1F5F9".to_owned()),
                            ..base.clone()
                        },
                    )?;
                }
            }
            "mathInline" => {
                if let Some(latex) = attr(node, "latex") {
                    write_run(
                        w,
                        &latex,
                        &RunFmt {
                            mono: true,
                            shading: Some("F4F5F7".to_owned()),
                            ..base.clone()
                        },
                    )?;
                }
            }
            "footnoteReference" => {
                if let Some(id) = attr(node, "id") {
                    write_run(
                        w,
                        &format!("[^{id}]"),
                        &RunFmt {
                            bold: true,
                            vert_align: Some("superscript"),
                            color: Some("0C66E4".to_owned()),
                            ..base.clone()
                        },
                    )?;
                }
            }
            "issueEmbed" => {
                let key = attr(node, "issue_key").unwrap_or_default();
                let txt = match self.issue_summaries.get(&key) {
                    Some(summary) if !summary.is_empty() => format!("[{key}] {summary}"),
                    _ => format!("[{key}]"),
                };
                write_run(
                    w,
                    &txt,
                    &RunFmt {
                        bold: true,
                        shading: Some("F1F5F9".to_owned()),
                        ..base.clone()
                    },
                )?;
            }
            "pageEmbed" => {
                let id = node.get("attrs").and_then(|a| a.get("page_id")).and_then(value_as_u64);
                let title = attr(node, "title").unwrap_or_else(|| "Untitled".to_owned());
                if let Some(pid) = id
                    && let Some(rid) = self.register_link(&format!("/docs/{pid}"))
                {
                    write_hyperlink_run(w, &rid, &title, base)?;
                } else {
                    write_run(w, &title, base)?;
                }
            }
            "smartLink" => {
                let url = attr(node, "url").unwrap_or_default();
                let title = attr(node, "title").unwrap_or_else(|| url.clone());
                if let Some(rid) = self.register_link(&url) {
                    write_hyperlink_run(w, &rid, &title, base)?;
                } else {
                    write_run(w, &title, base)?;
                }
            }
            "anchor" | "image" | "mediaEmbed" => {}
            _ => {
                self.write_inlines(w, children(node), base)?;
            }
        }
        Ok(())
    }

    fn render_document_rels_xml(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::new(Vec::new());
        w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))))?;
        w.create_element("Relationships")
            .with_attribute(("xmlns", "http://schemas.openxmlformats.org/package/2006/relationships"))
            .write_inner_content(|w| {
                w.create_element("Relationship")
                    .with_attributes([
                        ("Id", "rId1"),
                        (
                            "Type",
                            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles",
                        ),
                        ("Target", "styles.xml"),
                    ])
                    .write_empty()?;
                w.create_element("Relationship")
                    .with_attributes([
                        ("Id", "rId2"),
                        (
                            "Type",
                            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering",
                        ),
                        ("Target", "numbering.xml"),
                    ])
                    .write_empty()?;
                for m in &self.media_entries {
                    w.create_element("Relationship")
                        .with_attributes([
                            ("Id", m.rid.as_str()),
                            (
                                "Type",
                                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image",
                            ),
                            ("Target", m.target.as_str()),
                        ])
                        .write_empty()?;
                }
                for link in &self.link_rels {
                    w.create_element("Relationship")
                        .with_attributes([
                            ("Id", link.rid.as_str()),
                            (
                                "Type",
                                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink",
                            ),
                            ("Target", link.target.as_str()),
                            ("TargetMode", "External"),
                        ])
                        .write_empty()?;
                }
                Ok(())
            })?;
        Ok(w.into_inner())
    }

    fn render_content_types_xml(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::new(Vec::new());
        w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))))?;
        w.create_element("Types")
            .with_attribute(("xmlns", "http://schemas.openxmlformats.org/package/2006/content-types"))
            .write_inner_content(|w| {
                w.create_element("Default")
                    .with_attributes([
                        ("Extension", "rels"),
                        (
                            "ContentType",
                            "application/vnd.openxmlformats-package.relationships+xml",
                        ),
                    ])
                    .write_empty()?;
                w.create_element("Default")
                    .with_attributes([("Extension", "xml"), ("ContentType", "application/xml")])
                    .write_empty()?;
                let mut seen_ext = HashSet::new();
                for m in &self.media_entries {
                    if seen_ext.insert(m.ext.as_str()) {
                        w.create_element("Default")
                            .with_attributes([("Extension", m.ext.as_str()), ("ContentType", m.mime.as_str())])
                            .write_empty()?;
                    }
                }
                w.create_element("Override")
                    .with_attributes([
                        ("PartName", "/word/document.xml"),
                        (
                            "ContentType",
                            "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
                        ),
                    ])
                    .write_empty()?;
                w.create_element("Override")
                    .with_attributes([
                        ("PartName", "/word/styles.xml"),
                        (
                            "ContentType",
                            "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml",
                        ),
                    ])
                    .write_empty()?;
                w.create_element("Override")
                    .with_attributes([
                        ("PartName", "/word/numbering.xml"),
                        (
                            "ContentType",
                            "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml",
                        ),
                    ])
                    .write_empty()?;
                Ok(())
            })?;
        Ok(w.into_inner())
    }
}

#[derive(Clone, Default)]
struct RunFmt {
    bold: bool,
    italic: bool,
    strike: bool,
    underline: bool,
    mono: bool,
    color: Option<String>,
    shading: Option<String>,
    vert_align: Option<&'static str>,
}

fn write_styled_paragraph<F>(
    w: &mut Writer<Vec<u8>>,
    style: Option<&str>,
    numbering: Option<(&str, usize)>,
    body: F,
) -> io::Result<()>
where
    F: FnOnce(&mut Writer<Vec<u8>>) -> io::Result<()>,
{
    w.create_element("w:p").write_inner_content(|w| {
        if style.is_some() || numbering.is_some() {
            w.create_element("w:pPr").write_inner_content(|w| {
                if let Some(s) = style {
                    w.create_element("w:pStyle")
                        .with_attribute(("w:val", s))
                        .write_empty()?;
                }
                if let Some((num_id, ilvl)) = numbering {
                    let ilvl_str = ilvl.to_string();
                    w.create_element("w:numPr").write_inner_content(|w| {
                        w.create_element("w:ilvl")
                            .with_attribute(("w:val", ilvl_str.as_str()))
                            .write_empty()?;
                        w.create_element("w:numId")
                            .with_attribute(("w:val", num_id))
                            .write_empty()?;
                        Ok(())
                    })?;
                }
                Ok(())
            })?;
        }
        body(w)
    })?;
    Ok(())
}

fn write_indented_paragraph<F>(w: &mut Writer<Vec<u8>>, left_twips: u32, body: F) -> io::Result<()>
where
    F: FnOnce(&mut Writer<Vec<u8>>) -> io::Result<()>,
{
    let left_str = left_twips.to_string();
    w.create_element("w:p").write_inner_content(|w| {
        if left_twips > 0 {
            w.create_element("w:pPr").write_inner_content(|w| {
                w.create_element("w:ind")
                    .with_attribute(("w:left", left_str.as_str()))
                    .write_empty()?;
                Ok(())
            })?;
        }
        body(w)
    })?;
    Ok(())
}

fn write_hyperlink_run(w: &mut Writer<Vec<u8>>, rid: &str, text: &str, fmt: &RunFmt) -> io::Result<()> {
    let mut link_fmt = fmt.clone();
    link_fmt.underline = true;
    if link_fmt.color.is_none() {
        link_fmt.color = Some("0C66E4".to_owned());
    }
    w.create_element("w:hyperlink")
        .with_attribute(("r:id", rid))
        .write_inner_content(|w| write_run(w, text, &link_fmt))?;
    Ok(())
}

fn write_run(w: &mut Writer<Vec<u8>>, text: &str, fmt: &RunFmt) -> io::Result<()> {
    let has_rpr = fmt.bold
        || fmt.italic
        || fmt.strike
        || fmt.underline
        || fmt.mono
        || fmt.color.is_some()
        || fmt.shading.is_some()
        || fmt.vert_align.is_some();

    w.create_element("w:r").write_inner_content(|w| {
        if has_rpr {
            w.create_element("w:rPr").write_inner_content(|w| {
                if fmt.mono {
                    w.create_element("w:rFonts")
                        .with_attributes([("w:ascii", "Consolas"), ("w:hAnsi", "Consolas"), ("w:cs", "Consolas")])
                        .write_empty()?;
                }
                if fmt.bold {
                    w.create_element("w:b").write_empty()?;
                }
                if fmt.italic {
                    w.create_element("w:i").write_empty()?;
                }
                if fmt.strike {
                    w.create_element("w:strike").write_empty()?;
                }
                if fmt.underline {
                    w.create_element("w:u")
                        .with_attribute(("w:val", "single"))
                        .write_empty()?;
                }
                if let Some(ref color) = fmt.color {
                    w.create_element("w:color")
                        .with_attribute(("w:val", color.as_str()))
                        .write_empty()?;
                }
                if let Some(ref shd) = fmt.shading {
                    w.create_element("w:shd")
                        .with_attributes([("w:val", "clear"), ("w:color", "auto"), ("w:fill", shd.as_str())])
                        .write_empty()?;
                }
                if let Some(va) = fmt.vert_align {
                    w.create_element("w:vertAlign")
                        .with_attribute(("w:val", va))
                        .write_empty()?;
                }
                Ok(())
            })?;
        }
        w.create_element("w:t")
            .with_attribute(("xml:space", "preserve"))
            .write_text_content(BytesText::new(text))?;
        Ok(())
    })?;
    Ok(())
}

fn render_root_rels_xml() -> io::Result<Vec<u8>> {
    let mut w = Writer::new(Vec::new());
    w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))))?;
    w.create_element("Relationships")
        .with_attribute(("xmlns", "http://schemas.openxmlformats.org/package/2006/relationships"))
        .write_inner_content(|w| {
            w.create_element("Relationship")
                .with_attributes([
                    ("Id", "rId1"),
                    (
                        "Type",
                        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
                    ),
                    ("Target", "word/document.xml"),
                ])
                .write_empty()?;
            Ok(())
        })?;
    Ok(w.into_inner())
}

fn render_styles_xml() -> io::Result<Vec<u8>> {
    let mut w = Writer::new(Vec::new());
    w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))))?;
    w.create_element("w:styles")
        .with_attribute((
            "xmlns:w",
            "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
        ))
        .write_inner_content(|w| {
            w.create_element("w:docDefaults").write_inner_content(|w| {
                w.create_element("w:rPrDefault").write_inner_content(|w| {
                    w.create_element("w:rPr").write_inner_content(|w| {
                        w.create_element("w:rFonts")
                            .with_attributes([("w:ascii", "Calibri"), ("w:hAnsi", "Calibri"), ("w:cs", "Calibri")])
                            .write_empty()?;
                        w.create_element("w:sz").with_attribute(("w:val", "22")).write_empty()?;
                        w.create_element("w:color")
                            .with_attribute(("w:val", "172B4D"))
                            .write_empty()?;
                        Ok(())
                    })?;
                    Ok(())
                })?;
                Ok(())
            })?;

            write_paragraph_style(w, "Normal", "Normal", false, "22", None, "120", "0")?;
            write_paragraph_style(w, "Title", "Title", true, "44", Some("172B4D"), "200", "0")?;
            write_paragraph_style(w, "Heading1", "heading 1", true, "34", Some("172B4D"), "120", "240")?;
            write_paragraph_style(w, "Heading2", "heading 2", true, "28", Some("172B4D"), "100", "200")?;
            write_paragraph_style(w, "Heading3", "heading 3", true, "24", Some("172B4D"), "80", "160")?;
            write_paragraph_style(w, "Heading4", "heading 4", true, "22", Some("334155"), "60", "120")?;
            write_paragraph_style(w, "Heading5", "heading 5", true, "20", Some("475569"), "40", "100")?;
            write_paragraph_style(w, "Heading6", "heading 6", true, "20", Some("64748B"), "40", "80")?;
            write_paragraph_style(w, "ListParagraph", "List Paragraph", false, "22", None, "80", "0")?;
            write_paragraph_style(w, "Quote", "Quote", false, "22", Some("44546F"), "100", "80")?;
            write_paragraph_style(w, "CodeBlock", "Code Block", false, "19", Some("1E293B"), "60", "60")?;
            Ok(())
        })?;
    Ok(w.into_inner())
}

fn write_paragraph_style(
    w: &mut Writer<Vec<u8>>,
    id: &str,
    name: &str,
    bold: bool,
    sz: &str,
    color: Option<&str>,
    after: &str,
    before: &str,
) -> io::Result<()> {
    w.create_element("w:style")
        .with_attributes([("w:type", "paragraph"), ("w:styleId", id)])
        .write_inner_content(|w| {
            w.create_element("w:name")
                .with_attribute(("w:val", name))
                .write_empty()?;
            w.create_element("w:pPr").write_inner_content(|w| {
                w.create_element("w:spacing")
                    .with_attributes([("w:before", before), ("w:after", after)])
                    .write_empty()?;
                Ok(())
            })?;
            w.create_element("w:rPr").write_inner_content(|w| {
                if bold {
                    w.create_element("w:b").write_empty()?;
                }
                w.create_element("w:sz").with_attribute(("w:val", sz)).write_empty()?;
                if let Some(c) = color {
                    w.create_element("w:color").with_attribute(("w:val", c)).write_empty()?;
                }
                Ok(())
            })?;
            Ok(())
        })?;
    Ok(())
}

fn render_numbering_xml() -> io::Result<Vec<u8>> {
    let mut w = Writer::new(Vec::new());
    w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), Some("yes"))))?;
    w.create_element("w:numbering")
        .with_attribute((
            "xmlns:w",
            "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
        ))
        .write_inner_content(|w| {
            for (abs_id, fmt, txt) in [("0", "bullet", "•"), ("1", "decimal", "%1.")] {
                w.create_element("w:abstractNum")
                    .with_attribute(("w:abstractNumId", abs_id))
                    .write_inner_content(|w| {
                        for lvl in 0..9u32 {
                            let lvl_s = lvl.to_string();
                            let left = ((lvl + 1) * 720).to_string();
                            w.create_element("w:lvl")
                                .with_attribute(("w:ilvl", lvl_s.as_str()))
                                .write_inner_content(|w| {
                                    w.create_element("w:start")
                                        .with_attribute(("w:val", "1"))
                                        .write_empty()?;
                                    w.create_element("w:numFmt")
                                        .with_attribute(("w:val", fmt))
                                        .write_empty()?;
                                    w.create_element("w:lvlText")
                                        .with_attribute(("w:val", txt))
                                        .write_empty()?;
                                    w.create_element("w:pPr").write_inner_content(|w| {
                                        w.create_element("w:ind")
                                            .with_attributes([("w:left", left.as_str()), ("w:hanging", "360")])
                                            .write_empty()?;
                                        Ok(())
                                    })?;
                                    Ok(())
                                })?;
                        }
                        Ok(())
                    })?;
            }
            for (num_id, abs_id) in [("1", "0"), ("2", "1")] {
                w.create_element("w:num")
                    .with_attribute(("w:numId", num_id))
                    .write_inner_content(|w| {
                        w.create_element("w:abstractNumId")
                            .with_attribute(("w:val", abs_id))
                            .write_empty()?;
                        Ok(())
                    })?;
            }
            Ok(())
        })?;
    Ok(w.into_inner())
}

fn sniff_image(bytes: &[u8]) -> Option<(&'static str, &'static str, u32, u32)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() >= 24 {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]).max(1);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]).max(1);
        return Some(("png", "image/png", w, h));
    }
    if bytes.starts_with(b"\xff\xd8") {
        let (w, h) = jpeg_dimensions(bytes).unwrap_or((480, 320));
        return Some(("jpg", "image/jpeg", w, h));
    }
    if (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) && bytes.len() >= 10 {
        let w = u32::from(u16::from_le_bytes([bytes[6], bytes[7]])).max(1);
        let h = u32::from(u16::from_le_bytes([bytes[8], bytes[9]])).max(1);
        return Some(("gif", "image/gif", w, h));
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some(("webp", "image/webp", 480, 320));
    }
    None
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize;
    while i + 9 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
            let h = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
            let w = u32::from(u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]));
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
        if i + 3 >= bytes.len() {
            break;
        }
        let seg_len = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
        if seg_len < 2 {
            break;
        }
        i += 2 + seg_len;
    }
    None
}

fn normalize_hex6(raw: &str) -> Option<String> {
    let s = raw.trim().strip_prefix('#')?;
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(s.to_ascii_uppercase());
    }
    if s.len() == 3 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut out = String::with_capacity(6);
        for c in s.chars() {
            out.push(c.to_ascii_uppercase());
            out.push(c.to_ascii_uppercase());
        }
        return Some(out);
    }
    None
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
