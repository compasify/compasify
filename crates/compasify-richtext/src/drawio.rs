//! draw.io diagrams embedded in documents as plain mxGraph XML.

use std::collections::HashMap;

use scraper::{Html, Selector};
use serde_json::{Value, json};

/// Stays below the size limit of a single collaborative update, so a diagram can always be synced.
pub const MAX_XML_BYTES: usize = 400 * 1024;
pub const MAX_TITLE_CHARS: usize = 160;

const FILE_SUFFIXES: &[&str] = &[".drawio.svg", ".drawio.xml", ".dio.svg", ".drawio", ".dio"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagramError {
    NoDiagram,
    TooLarge,
}

impl DiagramError {
    pub fn message(self) -> String {
        match self {
            Self::NoDiagram => "No draw.io diagram was found in this file.".to_owned(),
            Self::TooLarge => format!(
                "The draw.io diagram is larger than {} KB. Save it as compressed XML in draw.io, or split it.",
                MAX_XML_BYTES / 1024
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagram {
    pub title: String,
    pub xml: String,
}

fn file_suffix(filename: &str) -> Option<&'static str> {
    let lower = filename.trim().to_ascii_lowercase();
    FILE_SUFFIXES.iter().copied().find(|suffix| lower.ends_with(suffix))
}

pub fn is_diagram_filename(filename: &str) -> bool {
    file_suffix(filename).is_some()
}

pub fn title_from_filename(filename: &str) -> String {
    let base = filename.rsplit(['/', '\\']).next().unwrap_or(filename).trim();
    let stem = file_suffix(base).map_or(base, |suffix| &base[..base.len() - suffix.len()]);
    clean_title(stem)
}

pub fn clean_title(raw: &str) -> String {
    // "-->" would end the Markdown comment that carries the title.
    let title: String = raw.replace("-->", "").trim().chars().take(MAX_TITLE_CHARS).collect();
    title.trim_end().to_owned()
}

/// Returns normalized diagram XML, or an error when the text is not a draw.io diagram.
pub fn parse_xml(raw: &str) -> Result<String, DiagramError> {
    let mut body = raw.trim_start_matches('\u{feff}').trim();
    if body.starts_with("<?xml") {
        body = body.split_once("?>").map_or("", |(_, rest)| rest.trim_start());
    }
    let is_diagram = ["<mxfile", "<mxGraphModel"].iter().any(|tag| {
        body.strip_prefix(tag)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_whitespace() || c == '>'))
    });
    if !is_diagram {
        return Err(DiagramError::NoDiagram);
    }
    if body.len() > MAX_XML_BYTES {
        return Err(DiagramError::TooLarge);
    }
    Ok(body.replace("\r\n", "\n"))
}

/// Reads the diagram out of a `.drawio` file or the copy draw.io keeps inside an exported `.drawio.svg`.
/// Only the diagram source is taken from an SVG; its markup is never kept.
pub fn read_file(filename: &str, bytes: &[u8]) -> Result<String, DiagramError> {
    let text = std::str::from_utf8(bytes).map_err(|_| DiagramError::NoDiagram)?;
    if !filename.trim().to_ascii_lowercase().ends_with(".svg") {
        return parse_xml(text);
    }
    let selector = Selector::parse("svg[content]").map_err(|_| DiagramError::NoDiagram)?;
    let html = Html::parse_fragment(text);
    let content = html
        .select(&selector)
        .next()
        .and_then(|svg| svg.value().attr("content"))
        .ok_or(DiagramError::NoDiagram)?;
    parse_xml(content)
}

pub fn block(title: &str, xml: &str) -> Value {
    json!({ "type": "drawioBlock", "attrs": { "title": clean_title(title), "xml": xml } })
}

/// Title and shape labels, one per line. Compressed diagrams only have a title.
pub fn searchable_text(title: &str, xml: &str) -> String {
    let mut lines = Vec::new();
    if !title.trim().is_empty() {
        lines.push(title.trim().to_owned());
    }
    for attr in [" name=\"", " value=\"", " label=\""] {
        for chunk in xml.split(attr).skip(1) {
            let Some((raw, _)) = chunk.split_once('"') else {
                continue;
            };
            let label = plain_label(raw);
            if !label.is_empty() {
                lines.push(label);
            }
        }
    }
    lines.join("\n")
}

fn plain_label(raw: &str) -> String {
    let markup = decode_entities(raw);
    let mut text = String::with_capacity(markup.len());
    let mut in_tag = false;
    for c in markup.chars() {
        match c {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => text.push(c),
        }
    }
    decode_entities(&text).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(raw: &str) -> String {
    raw.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#xa;", "\n")
        .replace("&#10;", "\n")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Replaces images whose `src` is a key of `diagrams` with diagram blocks, lifting them out of paragraphs.
pub fn embed_images(node: &mut Value, diagrams: &HashMap<String, Diagram>) {
    if diagrams.is_empty() {
        return;
    }
    let needs_leading_paragraph = matches!(node["type"].as_str(), Some("listItem" | "taskItem"));
    let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) else {
        return;
    };
    let mut blocks = Vec::with_capacity(children.len());
    for mut child in std::mem::take(children) {
        if let Some(diagram) = image_diagram(&child, diagrams) {
            blocks.push(block(&diagram.title, &diagram.xml));
            continue;
        }
        let holds_diagram = child["type"] == "paragraph"
            && child["content"]
                .as_array()
                .is_some_and(|inline| inline.iter().any(|n| image_diagram(n, diagrams).is_some()));
        if !holds_diagram {
            embed_images(&mut child, diagrams);
            blocks.push(child);
            continue;
        }
        let mut inline = Vec::new();
        for n in child["content"].as_array().cloned().unwrap_or_default() {
            if let Some(diagram) = image_diagram(&n, diagrams) {
                push_paragraph(&mut blocks, &mut inline);
                blocks.push(block(&diagram.title, &diagram.xml));
            } else {
                inline.push(n);
            }
        }
        push_paragraph(&mut blocks, &mut inline);
    }
    if needs_leading_paragraph && blocks.first().is_some_and(|b| b["type"] == "drawioBlock") {
        blocks.insert(0, json!({ "type": "paragraph" }));
    }
    *children = blocks;
}

fn image_diagram<'a>(node: &Value, diagrams: &'a HashMap<String, Diagram>) -> Option<&'a Diagram> {
    (node["type"] == "image")
        .then(|| node["attrs"]["src"].as_str())
        .flatten()
        .and_then(|src| diagrams.get(src))
}

fn push_paragraph(blocks: &mut Vec<Value>, inline: &mut Vec<Value>) {
    let content = std::mem::take(inline);
    let is_blank = content.iter().all(|n| {
        n["type"] == "hardBreak" || (n["type"] == "text" && n["text"].as_str().is_none_or(|t| t.trim().is_empty()))
    });
    if !is_blank {
        blocks.push(json!({ "type": "paragraph", "content": content }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<mxfile host="x"><diagram name="Page-1"><mxGraphModel><root><mxCell id="2" value="&lt;b&gt;API&lt;/b&gt;&amp;nbsp;server"/></root></mxGraphModel></diagram></mxfile>"#;

    #[test]
    fn reads_diagrams_from_plain_and_svg_files() {
        let plain = format!("\u{feff}<?xml version=\"1.0\"?>\r\n{XML}\n");
        assert_eq!(read_file("net.drawio", plain.as_bytes()), Ok(XML.to_owned()));

        let escaped = XML.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
        let svg =
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" content="{escaped}"><script>alert(1)</script></svg>"#);
        assert_eq!(read_file("net.drawio.svg", svg.as_bytes()), Ok(XML.to_owned()));

        assert_eq!(read_file("net.drawio", b"<mxfiles/>"), Err(DiagramError::NoDiagram));
        assert_eq!(read_file("net.drawio.svg", b"<svg/>"), Err(DiagramError::NoDiagram));
        let huge = format!("<mxfile>{}</mxfile>", "a".repeat(MAX_XML_BYTES));
        assert_eq!(read_file("net.drawio", huge.as_bytes()), Err(DiagramError::TooLarge));
    }

    #[test]
    fn names_and_searches_diagrams() {
        assert_eq!(title_from_filename("img/Net map.drawio.svg"), "Net map");
        assert!(!is_diagram_filename("net.drawio.png"));
        assert_eq!(searchable_text("Net", XML), "Net\nPage-1\nAPI server");
    }

    #[test]
    fn lifts_diagrams_out_of_paragraphs() {
        let diagrams = HashMap::from([(
            "tok".to_owned(),
            Diagram {
                title: "Net".to_owned(),
                xml: XML.to_owned(),
            },
        )]);
        let image = json!({ "type": "image", "attrs": { "src": "tok" } });
        let text = |t: &str| json!({ "type": "text", "text": t });
        let mut doc = json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [text("before "), image, text(" after")] },
            { "type": "bulletList", "content": [{ "type": "listItem", "content": [
                { "type": "paragraph", "content": [image] }
            ] }] }
        ] });
        embed_images(&mut doc, &diagrams);
        let kinds = |v: &Value| -> Vec<String> {
            v["content"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n["type"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(kinds(&doc), ["paragraph", "drawioBlock", "paragraph", "bulletList"]);
        assert_eq!(kinds(&doc["content"][3]["content"][0]), ["paragraph", "drawioBlock"]);
    }
}
