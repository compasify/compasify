use laravel::http::{Next, middleware};
use laravel::prelude::*;
use serde_json::{Map, Value};

const PASSWORD_FIELDS: &[&str] = &["password", "password_confirmation", "current_password"];

/// Structured rich-text/JSON payload fields (TipTap documents, comments, page trees,
/// whiteboard elements, configs) rely on significant leading/trailing and standalone
/// whitespace inside nested text nodes (e.g. `" "` between a bold span and normal text).
fn should_preserve_subtree(key: &str) -> bool {
    key.ends_with("_json")
}

fn normalize_object(object: &mut Map<String, Value>, is_top_level: bool) {
    for (key, value) in object.iter_mut() {
        if should_preserve_subtree(key) {
            continue;
        }
        let is_password = is_top_level && PASSWORD_FIELDS.contains(&key.as_str());
        normalize_value(value, is_password);
    }
}

fn normalize_value(value: &mut Value, is_password: bool) {
    match value {
        Value::String(string) => {
            if !is_password {
                let trimmed = string.trim_matches(|c: char| c.is_whitespace() || c == '\0');
                if trimmed.len() != string.len() {
                    *string = trimmed.to_owned();
                }
            }
            if string.is_empty() {
                *value = Value::Null;
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                normalize_value(item, false);
            }
        }
        Value::Object(object) => normalize_object(object, false),
        _ => {}
    }
}

#[middleware]
pub async fn normalize_input(mut request: Request, next: Next) -> Response {
    request.transform_input(|input| normalize_object(input, true));
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn preserves_spaces_inside_rich_text_json_while_normalizing_regular_fields() {
        let Value::Object(mut input) = json!({
            "summary": "  Fix mobile checklist  ",
            "empty_note": "   ",
            "password": "  secret  ",
            "description_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [
                            { "type": "text", "text": "Làm Checklist", "marks": [{ "type": "bold" }] },
                            { "type": "text", "text": " tính năng trên mobile" }
                        ]
                    },
                    {
                        "type": "paragraph",
                        "content": [
                            { "type": "text", "text": "Bold", "marks": [{ "type": "bold" }] },
                            { "type": "text", "text": " " },
                            { "type": "text", "text": "Italic", "marks": [{ "type": "italic" }] }
                        ]
                    },
                    {
                        "type": "codeBlock",
                        "content": [
                            { "type": "text", "text": "    fn main() {}\n" }
                        ]
                    }
                ]
            },
            "body_json": {
                "type": "doc",
                "content": [
                    {
                        "type": "paragraph",
                        "content": [
                            { "type": "text", "text": "List ", "marks": [{ "type": "bold" }] },
                            { "type": "text", "text": "các tính năng" }
                        ]
                    }
                ]
            }
        }) else {
            unreachable!()
        };

        normalize_object(&mut input, true);

        assert_eq!(input["summary"], json!("Fix mobile checklist"));
        assert_eq!(input["empty_note"], Value::Null);
        assert_eq!(input["password"], json!("  secret  "));
        assert_eq!(
            input["description_json"]["content"][0]["content"][1]["text"],
            json!(" tính năng trên mobile")
        );
        assert_eq!(
            input["description_json"]["content"][1]["content"][1]["text"],
            json!(" ")
        );
        assert_eq!(
            input["description_json"]["content"][2]["content"][0]["text"],
            json!("    fn main() {}\n")
        );
        assert_eq!(input["body_json"]["content"][0]["content"][0]["text"], json!("List "));
    }
}
