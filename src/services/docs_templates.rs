use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{PageSpace, Project, User};
use crate::services::tiptap;

const MAX_INPUT_VALUE_CHARS: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateVariableDescriptor {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub required: bool,
    pub default_value: Option<String>,
}

pub fn extract_template_variables(doc: &Value, title: &str) -> Vec<TemplateVariableDescriptor> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    scan_text_for_variables(title, &mut out, &mut seen);
    walk_doc_for_variables(doc, &mut out, &mut seen);
    out
}

fn walk_doc_for_variables(node: &Value, out: &mut Vec<TemplateVariableDescriptor>, seen: &mut HashSet<String>) {
    let Some(obj) = node.as_object() else {
        return;
    };

    if obj.get("type").and_then(Value::as_str) == Some("text")
        && let Some(text) = obj.get("text").and_then(Value::as_str)
    {
        scan_text_for_variables(text, out, seen);
    }

    if let Some(attrs) = obj.get("attrs").and_then(Value::as_object) {
        for attr_key in [
            "title",
            "label",
            "description",
            "alt",
            "filename",
            "date",
            "code",
            "latex",
        ] {
            if let Some(val) = attrs.get(attr_key).and_then(Value::as_str) {
                scan_text_for_variables(val, out, seen);
            }
        }
    }

    if let Some(children) = obj.get("content").and_then(Value::as_array) {
        for child in children {
            walk_doc_for_variables(child, out, seen);
        }
    }
}

fn scan_text_for_variables(text: &str, out: &mut Vec<TemplateVariableDescriptor>, seen: &mut HashSet<String>) {
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            break;
        };
        let raw_expr = after_open[..end].trim();
        if let Some(desc) = classify_variable_expr(raw_expr)
            && seen.insert(desc.key.clone())
        {
            out.push(desc);
        }
        rest = &after_open[end + 2..];
    }
}

fn classify_variable_expr(raw: &str) -> Option<TemplateVariableDescriptor> {
    if let Some(field) = raw.strip_prefix("input:") {
        let name = field.trim();
        if name.is_empty() {
            return None;
        }
        return Some(TemplateVariableDescriptor {
            key: format!("input:{name}"),
            name: name.to_owned(),
            kind: "input".to_owned(),
            required: true,
            default_value: None,
        });
    }

    let lower = raw.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "date"
            | "datetime"
            | "year"
            | "user.name"
            | "user.email"
            | "project.key"
            | "project.name"
            | "space.key"
            | "space.name"
    ) {
        return Some(TemplateVariableDescriptor {
            key: lower.clone(),
            name: lower,
            kind: "builtin".to_owned(),
            required: false,
            default_value: None,
        });
    }

    None
}

pub struct TemplateVariableResolver {
    builtins: HashMap<String, String>,
    inputs: HashMap<String, String>,
    pub custom_namespaces: HashMap<String, String>,
}

impl TemplateVariableResolver {
    pub fn new(
        user: &User,
        space: Option<&PageSpace>,
        project: Option<&Project>,
        inputs: Option<HashMap<String, String>>,
    ) -> Self {
        let now_dt = laravel::now();
        let date_str = format!("{:04}-{:02}-{:02}", now_dt.year(), now_dt.month(), now_dt.day());
        let datetime_str = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            now_dt.year(),
            now_dt.month(),
            now_dt.day(),
            now_dt.hour(),
            now_dt.minute()
        );
        let year_str = format!("{:04}", now_dt.year());

        let mut builtins = HashMap::new();
        builtins.insert("date".to_owned(), date_str);
        builtins.insert("datetime".to_owned(), datetime_str);
        builtins.insert("year".to_owned(), year_str);
        builtins.insert("user.name".to_owned(), sanitize_input_value(&user.name));
        builtins.insert("user.email".to_owned(), sanitize_input_value(&user.email));
        builtins.insert(
            "project.key".to_owned(),
            project.map_or_else(String::new, |p| sanitize_input_value(&p.key)),
        );
        builtins.insert(
            "project.name".to_owned(),
            project.map_or_else(String::new, |p| sanitize_input_value(&p.name)),
        );
        builtins.insert(
            "space.key".to_owned(),
            space.map_or_else(String::new, |s| sanitize_input_value(&s.key)),
        );
        builtins.insert(
            "space.name".to_owned(),
            space.map_or_else(String::new, |s| sanitize_input_value(&s.name)),
        );

        let mut clean_inputs = HashMap::new();
        if let Some(raw_inputs) = inputs {
            for (k, v) in raw_inputs {
                let clean_key = k.trim().to_owned();
                if !clean_key.is_empty() {
                    clean_inputs.insert(clean_key, sanitize_input_value(&v));
                }
            }
        }

        Self {
            builtins,
            inputs: clean_inputs,
            custom_namespaces: HashMap::new(),
        }
    }

    pub fn with_custom_namespaces(mut self, custom: HashMap<String, String>) -> Self {
        for (k, v) in custom {
            let key = k.trim().to_ascii_lowercase();
            if !key.is_empty() {
                self.custom_namespaces.insert(key, sanitize_input_value(&v));
            }
        }
        self
    }

    pub fn resolve_title(&self, title: &str) -> String {
        self.resolve_text(title)
    }

    pub fn resolve_doc(&self, doc: &Value) -> Value {
        let mut cloned = doc.clone();
        self.walk_and_resolve(&mut cloned);
        tiptap::sanitize_doc_for_page(&cloned)
    }

    pub fn resolve_text(&self, input: &str) -> String {
        if !input.contains("{{") {
            return input.to_owned();
        }
        let mut out = String::with_capacity(input.len());
        let mut rest = input;
        while let Some(start) = rest.find("{{") {
            out.push_str(&rest[..start]);
            let after_open = &rest[start + 2..];
            let Some(end) = after_open.find("}}") else {
                out.push_str(&rest[start..]);
                return out;
            };
            let raw_expr = after_open[..end].trim();
            if let Some(replacement) = self.lookup_expr(raw_expr) {
                out.push_str(&replacement);
            } else {
                out.push_str("{{");
                out.push_str(&after_open[..end]);
                out.push_str("}}");
            }
            rest = &after_open[end + 2..];
        }
        out.push_str(rest);
        out
    }

    fn lookup_expr(&self, raw_expr: &str) -> Option<String> {
        if let Some(field) = raw_expr.strip_prefix("input:") {
            let name = field.trim();
            if name.is_empty() {
                return None;
            }
            if let Some(val) = self.inputs.get(name) {
                return Some(val.clone());
            }
            // Fallback: case-insensitive match if caller differed in casing.
            for (k, v) in &self.inputs {
                if k.eq_ignore_ascii_case(name) {
                    return Some(v.clone());
                }
            }
            return Some(String::new());
        }

        let lower = raw_expr.to_ascii_lowercase();
        if let Some(val) = self.builtins.get(&lower) {
            return Some(val.clone());
        }
        if let Some(val) = self.custom_namespaces.get(&lower) {
            return Some(val.clone());
        }
        None
    }

    fn walk_and_resolve(&self, node: &mut Value) {
        let Some(obj) = node.as_object_mut() else {
            return;
        };

        let is_text_node = obj.get("type").and_then(Value::as_str) == Some("text");
        if is_text_node && let Some(Value::String(text)) = obj.get_mut("text") {
            *text = self.resolve_text(text);
        }

        if let Some(Value::Object(attrs)) = obj.get_mut("attrs") {
            for attr_key in [
                "title",
                "label",
                "description",
                "alt",
                "filename",
                "date",
                "code",
                "latex",
            ] {
                if let Some(Value::String(val)) = attrs.get_mut(attr_key) {
                    *val = self.resolve_text(val);
                }
            }
        }

        if let Some(Value::Array(children)) = obj.get_mut("content") {
            for child in children {
                self.walk_and_resolve(child);
            }
        }
    }
}

fn sanitize_input_value(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(MAX_INPUT_VALUE_CHARS)
        .collect()
}
