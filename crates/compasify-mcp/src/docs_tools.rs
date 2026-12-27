use reqwest::{Method, Url};
use serde_json::{Map, Value, json};

pub(crate) type Result<T> = std::result::Result<T, &'static str>;

pub(crate) struct DocsRequest {
    pub method: Method,
    pub url: Url,
    pub accept: &'static str,
    pub body: Option<Value>,
    pub idempotency_key: Option<String>,
    pub agent_run_id: Option<String>,
    pub correlation_id: Option<String>,
}

pub(crate) fn is_docs_tool(name: &str) -> bool {
    let is_read = matches!(
        name,
        "docs_search" | "docs_tree" | "docs_read" | "docs_comments" | "docs_versions" | "docs_diff"
    );
    #[cfg(feature = "agent-runtime")]
    {
        is_read
            || matches!(
                name,
                "docs_create" | "docs_update_section" | "docs_comment" | "docs_propose_change_request"
            )
    }
    #[cfg(not(feature = "agent-runtime"))]
    {
        is_read
    }
}

pub(crate) fn tool_definitions() -> Vec<Value> {
    let id = json!({"type":"integer","minimum":1});
    let dry_run = json!({"type":"boolean","description":"Preview the request locally without contacting the server"});

    #[cfg_attr(not(feature = "agent-runtime"), allow(unused_mut))]
    let mut list = vec![
        tool_entry(
            "docs_search",
            "Search visible Docs pages using text or CQL queries (read:docs)",
            &[],
            json!({
                "q": {"type":"string","minLength":1,"maxLength":500},
                "cql": {"type":"string","minLength":1,"maxLength":2000},
                "project": {"type":"string","minLength":1,"maxLength":64,"description":"Key or ID of a project, or GENERAL for pages outside any project"},
                "project_id": id,
                "label": {"type":"string","minLength":1,"maxLength":80},
                "status": {"type":"string","minLength":1,"maxLength":32},
                "verified": {"type":"boolean"},
                "limit": {"type":"integer","minimum":1,"maximum":50},
                "dry_run": dry_run
            }),
        ),
        tool_entry(
            "docs_tree",
            "List the visible Docs hierarchy tree for a project, or for pages outside any project with project GENERAL (read:docs)",
            &[],
            json!({
                "project_id": id,
                "project": {"type":"string","minLength":1,"maxLength":64,"description":"Key or ID of a project, or GENERAL for pages outside any project"},
                "dry_run": dry_run
            }),
        ),
        tool_entry(
            "docs_read",
            "Read a visible Docs page as JSON or Markdown (read:docs)",
            &["page_id"],
            json!({
                "page_id": id,
                "format": {"type":"string","enum":["json","markdown"]},
                "dry_run": dry_run
            }),
        ),
        tool_entry(
            "docs_comments",
            "List comments on a visible Docs page (read:docs)",
            &["page_id"],
            json!({
                "page_id": id,
                "dry_run": dry_run
            }),
        ),
        tool_entry(
            "docs_versions",
            "List version snapshots for a visible Docs page (read:docs)",
            &["page_id"],
            json!({
                "page_id": id,
                "dry_run": dry_run
            }),
        ),
        tool_entry(
            "docs_diff",
            "Compare two saved versions of a visible Docs page (read:docs). from_version and to_version take the version `id` from docs_versions, not `version_number`. An edit saves the content it replaces, so the live page may differ from the newest version; use docs_read for the live content.",
            &["page_id", "from_version", "to_version"],
            json!({
                "page_id": id,
                "from_version": id,
                "to_version": id,
                "dry_run": dry_run
            }),
        ),
    ];

    #[cfg(feature = "agent-runtime")]
    {
        let corr = json!({"type":"string","minLength":1,"maxLength":128});
        let idem = json!({"type":"string","minLength":1,"maxLength":128});
        list.extend([
            tool_entry(
                "docs_create",
                "Create a new Docs page from Markdown (write:docs)",
                &["title", "content_markdown"],
                json!({
                    "project_id": id,
                    "project_key": {"type":"string","minLength":1,"maxLength":64,"description":"Key of a project, or GENERAL for a page outside any project"},
                    "parent_id": id,
                    "title": {"type":"string","minLength":1,"maxLength":500},
                    "content_markdown": {"type":"string","minLength":0,"maxLength":262144},
                    "agent_run_id": id,
                    "correlation_id": corr,
                    "idempotency_key": idem,
                    "dry_run": dry_run
                }),
            ),
            tool_entry(
                "docs_update_section",
                "Update or create a heading section of a Docs page from Markdown; creates a Change Request when HITL approval is required (write:docs)",
                &["page_id", "heading", "content_markdown"],
                json!({
                    "page_id": id,
                    "heading": {"type":"string","minLength":1,"maxLength":500},
                    "content_markdown": {"type":"string","minLength":0,"maxLength":262144},
                    "create_if_missing": {"type":"boolean"},
                    "agent_run_id": id,
                    "correlation_id": corr,
                    "idempotency_key": idem,
                    "dry_run": dry_run
                }),
            ),
            tool_entry(
                "docs_comment",
                "Post a Markdown comment on a Docs page (write:docs)",
                &["page_id", "body_markdown"],
                json!({
                    "page_id": id,
                    "body_markdown": {"type":"string","minLength":1,"maxLength":10000},
                    "parent_comment_id": id,
                    "anchor_id": {"type":"string","minLength":1,"maxLength":120},
                    "agent_run_id": id,
                    "correlation_id": corr,
                    "idempotency_key": idem,
                    "dry_run": dry_run
                }),
            ),
            tool_entry(
                "docs_propose_change_request",
                "Propose a Change Request for a Docs page (write:docs)",
                &["page_id", "title"],
                json!({
                    "page_id": id,
                    "title": {"type":"string","minLength":1,"maxLength":240},
                    "description": {"type":"string","minLength":0,"maxLength":5000},
                    "content_markdown": {"type":"string","minLength":0,"maxLength":262144},
                    "heading": {"type":"string","minLength":1,"maxLength":500},
                    "section_markdown": {"type":"string","minLength":0,"maxLength":262144},
                    "agent_run_id": id,
                    "correlation_id": corr,
                    "idempotency_key": idem,
                    "dry_run": dry_run
                }),
            ),
        ]);
    }

    list
}

fn tool_entry(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }
    })
}

pub(crate) fn validate_docs_args(name: &str, args: &Value) -> Result<()> {
    match name {
        "docs_tree" => {
            if args.get("project_id").is_none() && args.get("project").is_none() {
                return Err("Provide project_id or project");
            }
            if let Some(project) = args.get("project").and_then(Value::as_str)
                && !valid_path_segment(project)
            {
                return Err("Invalid project");
            }
        }
        #[cfg(feature = "agent-runtime")]
        "docs_create" => {
            if args.get("project_id").is_none() && args.get("project_key").is_none() {
                return Err("Provide project_id or project_key");
            }
            if let Some(project_key) = args.get("project_key").and_then(Value::as_str)
                && !valid_path_segment(project_key)
            {
                return Err("Invalid project_key");
            }
        }
        #[cfg(feature = "agent-runtime")]
        "docs_propose_change_request" => {
            let has_content = args.get("content_markdown").is_some();
            let has_heading = args.get("heading").is_some();
            let has_section = args.get("section_markdown").is_some();
            if has_heading != has_section || (has_content && has_heading) {
                return Err("Provide either content_markdown or heading with section_markdown");
            }
        }
        _ => {}
    }

    if let Some(corr) = args.get("correlation_id").and_then(Value::as_str)
        && !valid_correlation_id(corr)
    {
        return Err("Invalid correlation_id");
    }

    Ok(())
}

fn valid_path_segment(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn valid_correlation_id(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 128
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

pub(crate) fn build_request(name: &str, base: &Url, args: &mut Map<String, Value>) -> Result<DocsRequest> {
    let idempotency_key = args
        .remove("idempotency_key")
        .and_then(|v| v.as_str().map(str::to_owned));
    let agent_run_id = args.remove("agent_run_id").map(|v| v.to_string());
    let correlation_id = args
        .remove("correlation_id")
        .and_then(|v| v.as_str().map(|s| s.trim().to_owned()));

    let mut url = base.clone();
    let mut accept = "application/json";

    match name {
        "docs_search" => {
            url.set_path("/api/v1/docs/search");
            {
                let mut pairs = url.query_pairs_mut();
                for field in ["q", "cql", "project", "label", "status"] {
                    if let Some(val) = args.remove(field).and_then(|v| v.as_str().map(str::to_owned)) {
                        pairs.append_pair(field, &val);
                    }
                }
                for field in ["project_id", "limit"] {
                    if let Some(val) = args.remove(field) {
                        pairs.append_pair(field, &val.to_string());
                    }
                }
                if let Some(verified) = args.remove("verified").and_then(|v| v.as_bool()) {
                    pairs.append_pair("verified", if verified { "true" } else { "false" });
                }
            }
            Ok(DocsRequest {
                method: Method::GET,
                url,
                accept,
                body: None,
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        "docs_tree" => {
            if let Some(project_id) = args.remove("project_id") {
                url.set_path(&format!("/api/v1/projects/{project_id}/docs/tree"));
            } else if let Some(project) = args.remove("project").and_then(|v| v.as_str().map(str::to_owned)) {
                url.set_path(&format!("/api/v1/docs/projects/{}/tree", project.trim()));
            } else {
                return Err("Provide project_id or project");
            }
            Ok(DocsRequest {
                method: Method::GET,
                url,
                accept,
                body: None,
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        "docs_read" => {
            let page_id = args.remove("page_id").ok_or("Missing page_id")?;
            let format = args
                .remove("format")
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "json".to_owned());
            if format == "markdown" {
                accept = "text/markdown";
            }
            url.set_path(&format!("/api/v1/docs/{page_id}"));
            Ok(DocsRequest {
                method: Method::GET,
                url,
                accept,
                body: None,
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        "docs_comments" => {
            let page_id = args.remove("page_id").ok_or("Missing page_id")?;
            url.set_path(&format!("/api/v1/docs/{page_id}/comments"));
            Ok(DocsRequest {
                method: Method::GET,
                url,
                accept,
                body: None,
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        "docs_versions" => {
            let page_id = args.remove("page_id").ok_or("Missing page_id")?;
            url.set_path(&format!("/api/v1/docs/{page_id}/versions"));
            Ok(DocsRequest {
                method: Method::GET,
                url,
                accept,
                body: None,
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        "docs_diff" => {
            let page_id = args.remove("page_id").ok_or("Missing page_id")?;
            let from_version = args.remove("from_version").ok_or("Missing from_version")?;
            let to_version = args.remove("to_version").ok_or("Missing to_version")?;
            url.set_path(&format!("/api/v1/docs/{page_id}/versions/diff"));
            {
                let mut pairs = url.query_pairs_mut();
                pairs.append_pair("from", &from_version.to_string());
                pairs.append_pair("to", &to_version.to_string());
            }
            Ok(DocsRequest {
                method: Method::GET,
                url,
                accept,
                body: None,
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        #[cfg(feature = "agent-runtime")]
        "docs_create" => {
            if let Some(project_id) = args.remove("project_id") {
                args.remove("project_key");
                url.set_path(&format!("/api/v1/projects/{project_id}/docs"));
            } else if args.get("project_key").is_some() {
                url.set_path("/api/v1/docs/pages");
            } else {
                return Err("Provide project_id or project_key");
            }
            Ok(DocsRequest {
                method: Method::POST,
                url,
                accept,
                body: Some(Value::Object(std::mem::take(args))),
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        #[cfg(feature = "agent-runtime")]
        "docs_update_section" => {
            let page_id = args.remove("page_id").ok_or("Missing page_id")?;
            url.set_path(&format!("/api/v1/docs/{page_id}/sections"));
            Ok(DocsRequest {
                method: Method::POST,
                url,
                accept,
                body: Some(Value::Object(std::mem::take(args))),
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        #[cfg(feature = "agent-runtime")]
        "docs_comment" => {
            let page_id = args.remove("page_id").ok_or("Missing page_id")?;
            url.set_path(&format!("/api/v1/docs/{page_id}/comments"));
            Ok(DocsRequest {
                method: Method::POST,
                url,
                accept,
                body: Some(Value::Object(std::mem::take(args))),
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        #[cfg(feature = "agent-runtime")]
        "docs_propose_change_request" => {
            let page_id = args.remove("page_id").ok_or("Missing page_id")?;
            url.set_path(&format!("/api/v1/docs/{page_id}/change-requests"));
            Ok(DocsRequest {
                method: Method::POST,
                url,
                accept,
                body: Some(Value::Object(std::mem::take(args))),
                idempotency_key,
                agent_run_id,
                correlation_id,
            })
        }
        _ => Err("Unknown tool"),
    }
}
