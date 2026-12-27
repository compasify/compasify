//! The part of the rich text format a chat message may use.

use compasify_richtext::tiptap;
use serde_json::{Map, Value, json};

const MAX_DEPTH: usize = 12;

/// Keeps the formatting a message may have and drops everything else.
pub fn clean(raw: &Value) -> Value {
    json!({ "type": "doc", "content": children(raw, 0) })
}

fn children(node: &Value, depth: usize) -> Vec<Value> {
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    node["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|child| clean_node(child, depth + 1))
        .collect()
}

fn clean_node(node: &Value, depth: usize) -> Option<Value> {
    let kind = node["type"].as_str()?;
    match kind {
        "text" => {
            let text = node["text"].as_str().filter(|text| !text.is_empty())?;
            let marks: Vec<Value> = node["marks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(clean_mark)
                .collect();
            let mut clean = json!({ "type": "text", "text": text });
            if !marks.is_empty() {
                clean["marks"] = json!(marks);
            }
            Some(clean)
        }
        "hardBreak" => Some(json!({ "type": "hardBreak" })),
        "mention" => {
            let id = node["attrs"]["id"].as_str()?;
            id.strip_prefix("user:")?.parse::<u64>().ok()?;
            let label: String = node["attrs"]["label"].as_str()?.chars().take(120).collect();
            Some(json!({ "type": "mention", "attrs": { "id": id, "label": label, "type": "user" } }))
        }
        "paragraph" | "bulletList" | "orderedList" | "listItem" | "blockquote" | "codeBlock" => {
            let mut clean = Map::new();
            clean.insert("type".to_owned(), json!(kind));
            let content = children(node, depth);
            if !content.is_empty() {
                clean.insert("content".to_owned(), json!(content));
            }
            Some(Value::Object(clean))
        }
        _ => None,
    }
}

fn clean_mark(mark: &Value) -> Option<Value> {
    match mark["type"].as_str()? {
        kind @ ("bold" | "italic" | "strike" | "code") => Some(json!({ "type": kind })),
        "link" => {
            let href = mark["attrs"]["href"].as_str()?;
            tiptap::is_safe_url(href).then(|| json!({ "type": "link", "attrs": { "href": href } }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_formatting_and_drops_the_rest() {
        let raw = json!({ "type": "doc", "content": [
            { "type": "paragraph", "attrs": { "style": "x" }, "content": [
                { "type": "text", "text": "hi", "marks": [
                    { "type": "bold" },
                    { "type": "link", "attrs": { "href": "javascript:alert(1)" } },
                    { "type": "highlight" }
                ] },
                { "type": "mention", "attrs": { "id": "user:4", "label": "An" } },
                { "type": "mention", "attrs": { "id": "team:4", "label": "Team" } }
            ] },
            { "type": "image", "attrs": { "src": "https://tracker.example/x.png" } }
        ] });
        assert_eq!(
            clean(&raw),
            json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [
                { "type": "text", "text": "hi", "marks": [{ "type": "bold" }] },
                { "type": "mention", "attrs": { "id": "user:4", "label": "An", "type": "user" } }
            ] }] })
        );
    }

    #[test]
    fn stops_at_deeply_nested_content() {
        let mut node = json!({ "type": "text", "text": "deep" });
        for _ in 0..200 {
            node = json!({ "type": "blockquote", "content": [node] });
        }
        assert!(!clean(&json!({ "content": [node] })).to_string().contains("deep"));
    }
}
