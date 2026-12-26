//! Markdown for issue descriptions and comments. The issue editor knows fewer blocks than the Docs
//! editor and cannot open a document holding an unknown one, so those become the closest supported block.

use serde_json::{Value, json};

use crate::tiptap::{ImportLinkContext, MarkdownImportOptions, markdown_to_doc_with_options, sanitize_doc_for_page};

const SUPPORTED_NODES: &[&str] = &[
    "text",
    "paragraph",
    "heading",
    "bulletList",
    "orderedList",
    "listItem",
    "taskList",
    "taskItem",
    "blockquote",
    "codeBlock",
    "horizontalRule",
    "hardBreak",
    "table",
    "tableRow",
    "tableHeader",
    "tableCell",
    "image",
    "smartLink",
    "statusBadge",
    "mathInline",
    "mathBlock",
    "footnoteReference",
    "footnoteDefinition",
    "mention",
];

const SUPPORTED_MARKS: &[&str] = &["bold", "italic", "strike", "code", "link", "underline"];

pub fn markdown_to_issue_doc(markdown: &str) -> Value {
    let options = MarkdownImportOptions {
        allow_frontmatter: false,
        hard_breaks: true,
    };
    let mut doc = markdown_to_doc_with_options(markdown, &ImportLinkContext::default(), options).doc;
    let mut blocks = supported_children(&mut doc);
    if blocks.is_empty() {
        blocks.push(json!({ "type": "paragraph" }));
    }
    doc["content"] = Value::Array(blocks);
    sanitize_doc_for_page(&doc)
}

fn supported_children(node: &mut Value) -> Vec<Value> {
    let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) else {
        return Vec::new();
    };
    std::mem::take(children).into_iter().flat_map(supported_nodes).collect()
}

fn supported_nodes(mut node: Value) -> Vec<Value> {
    let kind = node["type"].as_str().unwrap_or_default().to_owned();
    if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
        marks.retain(|mark| {
            mark["type"]
                .as_str()
                .is_some_and(|name| SUPPORTED_MARKS.contains(&name))
        });
    }
    let children = supported_children(&mut node);
    match kind.as_str() {
        "paragraph" | "heading" => split_at_images(node, children),
        "callout" => vec![json!({ "type": "blockquote", "content": children })],
        "toggleBlock" => {
            let title = node["attrs"]["title"].as_str().unwrap_or_default();
            let mut blocks = Vec::new();
            if !title.is_empty() {
                blocks.push(json!({
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": title, "marks": [{ "type": "bold" }] }]
                }));
            }
            blocks.extend(children);
            blocks
        }
        "mermaidBlock" => match node["attrs"]["code"].as_str().filter(|code| !code.is_empty()) {
            Some(code) => vec![json!({
                "type": "codeBlock",
                "attrs": { "language": "mermaid" },
                "content": [{ "type": "text", "text": code }]
            })],
            None => Vec::new(),
        },
        "drawioBlock" => match node["attrs"]["xml"].as_str().filter(|xml| !xml.is_empty()) {
            Some(xml) => vec![json!({
                "type": "codeBlock",
                "attrs": { "language": "drawio" },
                "content": [{ "type": "text", "text": xml }]
            })],
            None => Vec::new(),
        },
        "dateInline" => match node["attrs"]["date"].as_str() {
            Some(date) => vec![json!({ "type": "text", "text": date })],
            None => Vec::new(),
        },
        kind if SUPPORTED_NODES.contains(&kind) => {
            if !children.is_empty() {
                node["content"] = Value::Array(children);
            }
            vec![node]
        }
        _ => children,
    }
}

/// Images are blocks in the issue editor, so one inside a line of text splits that line.
fn split_at_images(node: Value, children: Vec<Value>) -> Vec<Value> {
    if !children.iter().any(|child| child["type"] == "image") {
        let mut node = node;
        node["content"] = Value::Array(children);
        return vec![node];
    }
    let mut blocks = Vec::new();
    let mut line = Vec::new();
    let finish_line = |line: &mut Vec<Value>, blocks: &mut Vec<Value>| {
        if !line.is_empty() {
            let mut part = node.clone();
            part["content"] = Value::Array(std::mem::take(line));
            blocks.push(part);
        }
    };
    for child in children {
        if child["type"] == "image" {
            finish_line(&mut line, &mut blocks);
            blocks.push(child);
        } else {
            line.push(child);
        }
    }
    finish_line(&mut line, &mut blocks);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiptap::extract_text;

    fn kinds(doc: &Value) -> Vec<&str> {
        doc["content"]
            .as_array()
            .unwrap()
            .iter()
            .map(|block| block["type"].as_str().unwrap())
            .collect()
    }

    fn assert_supported(node: &Value) {
        if let Some(kind) = node["type"].as_str() {
            assert!(kind == "doc" || SUPPORTED_NODES.contains(&kind), "{kind}");
        }
        for child in node["content"].as_array().into_iter().flatten() {
            assert_supported(child);
        }
    }

    #[test]
    fn everyday_markdown_keeps_its_formatting() {
        let doc =
            markdown_to_issue_doc("## Mục tiêu\n\n- **Một**\n- Hai\n\nViệc\n\n- [x] Xong\n\n```rust\nfn a() {}\n```");
        assert_supported(&doc);
        assert_eq!(doc["content"][0]["type"], "heading");
        assert!(kinds(&doc).contains(&"bulletList"));
        assert!(kinds(&doc).contains(&"codeBlock"));
        assert!(doc.to_string().contains("\"bold\""));
    }

    #[test]
    fn blocks_only_docs_can_show_become_supported_ones() {
        let doc = markdown_to_issue_doc(
            "> [!WARNING]\n> Cẩn thận\n\n```mermaid\ngraph TD; A-->B\n```\n\n[TOC]\n\n<details><summary>Thêm</summary>\n\nẨn\n\n</details>\n\nTrước ![ảnh](https://example.org/a.png) sau",
        );
        assert_supported(&doc);
        let text = extract_text(&doc);
        for kept in ["Cẩn thận", "graph TD", "Ẩn", "Trước", "sau"] {
            assert!(text.contains(kept), "{kept}: {text}");
        }
        assert!(kinds(&doc).contains(&"image"));
    }

    #[test]
    fn plain_text_stays_plain_and_keeps_its_lines() {
        let doc = markdown_to_issue_doc("Dòng một\nDòng hai");
        assert_eq!(kinds(&doc), ["paragraph"]);
        assert!(doc.to_string().contains("hardBreak"));
        assert_eq!(kinds(&markdown_to_issue_doc("")), ["paragraph"]);
    }
}
