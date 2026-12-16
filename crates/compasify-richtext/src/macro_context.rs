use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExcerptResolution {
    pub restricted: bool,
    pub page_id: u64,
    pub page_title: Option<String>,
    pub page_url: Option<String>,
    pub excerpt_name: Option<String>,
    pub content_doc: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContentByLabelEntry {
    pub id: u64,
    pub title: String,
    pub icon_emoji: Option<String>,
    pub url: String,
    pub excerpt_text: Option<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PagePropertiesReportEntry {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub properties: Value,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InlineTaskReportEntry {
    pub id: u64,
    pub page_id: u64,
    pub page_title: String,
    pub page_url: String,
    pub task_key: String,
    pub body_text: String,
    pub checked: bool,
    pub assignee_id: Option<u64>,
    pub assignee_name: Option<String>,
    pub due_date: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MacroRenderContext {
    pub excerpts: HashMap<(u64, String), ExcerptResolution>,
    pub content_by_label: HashMap<String, Vec<ContentByLabelEntry>>,
    pub page_properties_reports: HashMap<String, Vec<PagePropertiesReportEntry>>,
    pub inline_tasks_reports: HashMap<String, Vec<InlineTaskReportEntry>>,
}

impl MacroRenderContext {
    pub fn excerpt_key(page_id: u64, excerpt_name: Option<&str>) -> (u64, String) {
        (page_id, excerpt_name.unwrap_or_default().trim().to_ascii_lowercase())
    }

    pub fn content_by_label_key(node: &Value) -> String {
        let attrs = node.get("attrs");
        let labels = attrs
            .and_then(|a| a.get("labels"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let scope = attrs
            .and_then(|a| a.get("scope"))
            .and_then(Value::as_str)
            .unwrap_or("space");
        let parent_id = attrs
            .and_then(|a| a.get("parent_page_id"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(20);
        let show_excerpt = attrs
            .and_then(|a| a.get("show_excerpt"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let cql = attrs
            .and_then(|a| a.get("cql"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if cql.is_empty() {
            format!("cbl:{labels}|{scope}|{parent_id}|{limit}|{show_excerpt}")
        } else {
            format!("cbl:{labels}|{scope}|{parent_id}|{limit}|{show_excerpt}|{cql}")
        }
    }

    pub fn page_properties_report_key(node: &Value) -> String {
        let attrs = node.get("attrs");
        let labels = attrs
            .and_then(|a| a.get("labels"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let parent_id = attrs
            .and_then(|a| a.get("parent_page_id"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let columns = attrs
            .and_then(|a| a.get("columns"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_owned())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(20);
        format!("ppr:{labels}|{parent_id}|{columns}|{limit}")
    }

    pub fn inline_tasks_report_key(node: &Value) -> String {
        let attrs = node.get("attrs");
        let scope = attrs
            .and_then(|a| a.get("scope"))
            .and_then(Value::as_str)
            .unwrap_or("space");
        let status = attrs
            .and_then(|a| a.get("status"))
            .and_then(Value::as_str)
            .unwrap_or("pending");
        let assignee_id = attrs
            .and_then(|a| a.get("assignee_id"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let limit = attrs.and_then(|a| a.get("limit")).and_then(Value::as_u64).unwrap_or(50);
        format!("itr:{scope}|{status}|{assignee_id}|{limit}")
    }
}
