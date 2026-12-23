use reqwest::{Method, Url};
use serde_json::{Map, Value, json};

use crate::Result;

pub struct WorkToolRequest {
    pub method: Method,
    pub url: Url,
    pub body: Option<Value>,
    pub idempotency_key: Option<String>,
}

const READ_TOOLS: &[&str] = &[
    "project_docs",
    "schedule_compute",
    "schedule_what_if",
    "schedule_explain_date",
    "schedule_level_resources",
    "schedule_monte_carlo",
    "agent_webhook",
];

#[cfg(not(feature = "agent-runtime"))]
const NO_RUNTIME_DISCOVERY_TOOLS: &[&str] = &[
    "project_workflows",
    "issue_dev_links",
    "project_app_tools",
    "schedule_evm",
];

#[cfg(feature = "agent-runtime")]
const RUNTIME_TOOLS: &[&str] = &[
    "create_issue",
    "issue_comments",
    "update_issue",
    "log_work",
    "create_subtask",
    "comment_issue",
    "transition_issue",
    "update_doc",
    "set_agent_webhook",
    "delete_agent_webhook",
    "test_agent_webhook",
];

pub fn is_work_tool(name: &str) -> bool {
    if READ_TOOLS.contains(&name) {
        return true;
    }
    #[cfg(not(feature = "agent-runtime"))]
    if NO_RUNTIME_DISCOVERY_TOOLS.contains(&name) {
        return true;
    }
    #[cfg(feature = "agent-runtime")]
    if RUNTIME_TOOLS.contains(&name) {
        return true;
    }
    false
}

pub fn tool_definitions() -> Vec<Value> {
    let id = json!({"type":"integer","minimum":1});
    let dry_run = json!({"type":"boolean","description":"Preview the request locally without contacting the server"});
    #[cfg(feature = "agent-runtime")]
    let idem = json!({"type":"string","minLength":1,"maxLength":128});

    let mut defs = vec![
        json!({
            "name": "project_docs",
            "description": "List visible Native Docs pages in a project (read:projects)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": id,
                    "dry_run": dry_run
                },
                "required": ["project"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "schedule_compute",
            "description": "Compute deterministic CPM schedule dates and critical path for a project (read:projects)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": id,
                    "dry_run": dry_run
                },
                "required": ["project"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "schedule_level_resources",
            "description": "Run deterministic resource leveling simulation without hallucinated dates (read:projects)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": id,
                    "dry_run": dry_run
                },
                "required": ["project"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "schedule_monte_carlo",
            "description": "Compute Monte Carlo PERT P10/P50/P80/P90 schedule risk forecast (read:projects)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": id,
                    "dry_run": dry_run
                },
                "required": ["project"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "schedule_what_if",
            "description": "Run a CPM What-If schedule comparison against a candidate schedule document (read:projects)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": id,
                    "document": {"type": "object"},
                    "candidate": {"type": "object"},
                    "dry_run": dry_run
                },
                "required": ["project", "document", "candidate"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "schedule_explain_date",
            "description": "Explain the driving predecessors and constraints determining a task's scheduled dates (read:projects)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project": id,
                    "document": {"type": "object"},
                    "task": id,
                    "dry_run": dry_run
                },
                "required": ["project", "document", "task"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "agent_webhook",
            "description": "Inspect this agent's signed push webhook configuration (work:events and read:issues)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dry_run": dry_run
                },
                "required": [],
                "additionalProperties": false
            }
        }),
    ];

    #[cfg(not(feature = "agent-runtime"))]
    {
        defs.extend([
            json!({
                "name": "project_workflows",
                "description": "Inspect active project workflows, statuses, transitions, and handoff schemas",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project_id": id,
                        "dry_run": dry_run
                    },
                    "required": ["project_id"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "issue_dev_links",
                "description": "Inspect verified Git links, CI pipelines/deployments, Confluence links, GitLab sync links, and visible Native Docs linked to an issue",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": {"type": "string", "minLength": 1, "maxLength": 64},
                        "dry_run": dry_run
                    },
                    "required": ["key"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "project_app_tools",
                "description": "Discover active managed apps, slots, capabilities, contracts, and integration plugins installed in a project",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project_id": id,
                        "dry_run": dry_run
                    },
                    "required": ["project_id"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "schedule_evm",
                "description": "Compute project ANSI/EIA-748 Earned Value Management metrics (PV, EV, AC, SPI, CPI, EAC, VAC)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project_id": id,
                        "dry_run": dry_run
                    },
                    "required": ["project_id"],
                    "additionalProperties": false
                }
            }),
        ]);
    }

    #[cfg(feature = "agent-runtime")]
    {
        defs.extend([
            json!({
                "name": "create_issue",
                "description": "Create an issue in a visible project (write:issues)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project_id": id,
                        "summary": {"type": "string", "minLength": 1, "maxLength": 500},
                        "issue_type_id": id,
                        "priority_id": id,
                        "assignee_id": id,
                        "parent_id": id,
                        "description": {"type": "string", "minLength": 1, "maxLength": 65536},
                        "story_points": {"type": "number"},
                        "start_date": {"type": "string", "minLength": 10, "maxLength": 10},
                        "due_date": {"type": "string", "minLength": 10, "maxLength": 10},
                        "idempotency_key": idem,
                        "dry_run": dry_run
                    },
                    "required": ["project_id", "summary"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "create_subtask",
                "description": "Create a subtask under a parent issue (write:issues)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": {"type": "string", "minLength": 1, "maxLength": 64},
                        "summary": {"type": "string", "minLength": 1, "maxLength": 500},
                        "issue_type_id": id,
                        "priority_id": id,
                        "assignee_id": id,
                        "description": {"type": "string", "minLength": 1, "maxLength": 65536},
                        "story_points": {"type": "number"},
                        "start_date": {"type": "string", "minLength": 10, "maxLength": 10},
                        "due_date": {"type": "string", "minLength": 10, "maxLength": 10},
                        "idempotency_key": idem,
                        "dry_run": dry_run
                    },
                    "required": ["key", "summary"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "comment_issue",
                "description": "Add a comment to a visible issue (write:issues)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": {"type": "string", "minLength": 1, "maxLength": 64},
                        "body": {"type": "string", "minLength": 1, "maxLength": 8000},
                        "idempotency_key": idem,
                        "dry_run": dry_run
                    },
                    "required": ["key", "body"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "issue_comments",
                "description": "List comments on a visible issue (read:issues)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": {"type": "string", "minLength": 1, "maxLength": 64},
                        "dry_run": dry_run
                    },
                    "required": ["key"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "update_issue",
                "description": "Change fields of a visible issue; send only the fields to change. Use transition_issue for the status (write:issues)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": {"type": "string", "minLength": 1, "maxLength": 64},
                        "summary": {"type": "string", "minLength": 1, "maxLength": 500},
                        "issue_type_id": id,
                        "priority_id": id,
                        "assignee_id": id,
                        "parent_id": id,
                        "sprint_id": id,
                        "story_points": {"type": "number"},
                        "start_date": {"type": "string", "minLength": 10, "maxLength": 10},
                        "due_date": {"type": "string", "minLength": 10, "maxLength": 10},
                        "labels": {"type": "array", "items": {"type": "string"}},
                        "custom_fields": {"type": "object"},
                        "idempotency_key": idem,
                        "dry_run": dry_run
                    },
                    "required": ["key"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "log_work",
                "description": "Log time spent on a visible issue, for example 1h 30m (write:issues)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": {"type": "string", "minLength": 1, "maxLength": 64},
                        "time_spent": {"type": "string", "minLength": 1, "maxLength": 32},
                        "description": {"type": "string", "minLength": 1, "maxLength": 8000},
                        "idempotency_key": idem,
                        "dry_run": dry_run
                    },
                    "required": ["key", "time_spent"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "transition_issue",
                "description": "Transition an issue through its workflow, optionally supplying comment and fields.handoff evidence (write:issues)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": {"type": "string", "minLength": 1, "maxLength": 64},
                        "transition_id": id,
                        "to_status_id": id,
                        "status_name": {"type": "string", "minLength": 1, "maxLength": 120},
                        "resolution_id": id,
                        "assignee_id": id,
                        "comment": {"type": "string", "minLength": 1, "maxLength": 8000},
                        "fields": {"type": "object"},
                        "idempotency_key": idem,
                        "dry_run": dry_run
                    },
                    "required": ["key"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "update_doc",
                "description": "Update an existing Native Docs page by ID (write:docs)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "page": id,
                        "title": {"type": "string", "minLength": 1, "maxLength": 500},
                        "content_markdown": {"type": "string", "minLength": 1, "maxLength": 65536},
                        "access": {"type": "string", "enum": ["public", "private"]},
                        "expected_version": id,
                        "idempotency_key": idem,
                        "dry_run": dry_run
                    },
                    "required": ["page"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "set_agent_webhook",
                "description": "Configure or update this agent's signed push webhook endpoint (work:events, read:issues, and write:projects)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "url": {"type": "string", "minLength": 1, "maxLength": 1024},
                        "secret": {"type": "string", "minLength": 16, "maxLength": 256},
                        "enabled": {"type": "boolean"},
                        "dry_run": dry_run
                    },
                    "required": ["url"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "delete_agent_webhook",
                "description": "Delete this agent's signed push webhook endpoint (work:events, read:issues, and write:projects)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "dry_run": dry_run
                    },
                    "required": [],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": "test_agent_webhook",
                "description": "Send a signed ping delivery to this agent's configured push webhook (work:events, read:issues, and write:projects)",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "dry_run": dry_run
                    },
                    "required": [],
                    "additionalProperties": false
                }
            }),
        ]);
    }

    defs
}

fn validate_issue_key(raw: &str) -> Result<&str> {
    if raw.is_empty()
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("Invalid issue key");
    }
    Ok(raw)
}

pub fn build_request(name: &str, base: &Url, args: &mut Map<String, Value>) -> Result<WorkToolRequest> {
    let idempotency_key = args
        .remove("idempotency_key")
        .and_then(|v| v.as_str().map(ToOwned::to_owned));

    let (method, path, has_body) = match name {
        "project_docs" => {
            let project = args.remove("project").ok_or("Missing project")?;
            (Method::GET, format!("projects/{project}/docs"), false)
        }
        "schedule_compute" => {
            let project = args.remove("project").ok_or("Missing project")?;
            (Method::POST, format!("projects/{project}/schedule/compute"), true)
        }
        "schedule_level_resources" => {
            let project = args.remove("project").ok_or("Missing project")?;
            (Method::POST, format!("projects/{project}/schedule/level"), true)
        }
        "schedule_monte_carlo" => {
            let project = args.remove("project").ok_or("Missing project")?;
            (Method::GET, format!("projects/{project}/schedule/monte-carlo"), false)
        }
        "schedule_what_if" => {
            let project = args.remove("project").ok_or("Missing project")?;
            (Method::POST, format!("projects/{project}/schedule/what-if"), true)
        }
        "schedule_explain_date" => {
            let project = args.remove("project").ok_or("Missing project")?;
            (Method::POST, format!("projects/{project}/schedule/explain-date"), true)
        }
        "agent_webhook" => (Method::GET, "agent-events/webhook".to_owned(), false),
        #[cfg(not(feature = "agent-runtime"))]
        "project_workflows" => {
            let project = args.remove("project_id").ok_or("Missing project_id")?;
            (Method::GET, format!("projects/{project}/workflows"), false)
        }
        #[cfg(not(feature = "agent-runtime"))]
        "issue_dev_links" => {
            let raw = args.remove("key").ok_or("Missing key")?;
            let key = validate_issue_key(raw.as_str().ok_or("Invalid issue key")?)?;
            (Method::GET, format!("issues/{key}/dev-links"), false)
        }
        #[cfg(not(feature = "agent-runtime"))]
        "project_app_tools" => {
            let project = args.remove("project_id").ok_or("Missing project_id")?;
            (Method::GET, format!("projects/{project}/apps/tools"), false)
        }
        #[cfg(not(feature = "agent-runtime"))]
        "schedule_evm" => {
            let project = args.remove("project_id").ok_or("Missing project_id")?;
            (Method::GET, format!("projects/{project}/schedule/evm"), false)
        }
        #[cfg(feature = "agent-runtime")]
        "create_issue" => (Method::POST, "issues".to_owned(), true),
        #[cfg(feature = "agent-runtime")]
        "create_subtask" => {
            let raw = args.remove("key").ok_or("Missing key")?;
            let key = validate_issue_key(raw.as_str().ok_or("Invalid issue key")?)?;
            (Method::POST, format!("issues/{key}/subtasks"), true)
        }
        #[cfg(feature = "agent-runtime")]
        "comment_issue" => {
            let raw = args.remove("key").ok_or("Missing key")?;
            let key = validate_issue_key(raw.as_str().ok_or("Invalid issue key")?)?;
            (Method::POST, format!("issues/{key}/comments"), true)
        }
        #[cfg(feature = "agent-runtime")]
        "issue_comments" => {
            let raw = args.remove("key").ok_or("Missing key")?;
            let key = validate_issue_key(raw.as_str().ok_or("Invalid issue key")?)?;
            (Method::GET, format!("issues/{key}/comments"), false)
        }
        #[cfg(feature = "agent-runtime")]
        "update_issue" => {
            let raw = args.remove("key").ok_or("Missing key")?;
            let key = validate_issue_key(raw.as_str().ok_or("Invalid issue key")?)?;
            (Method::PATCH, format!("issues/{key}"), true)
        }
        #[cfg(feature = "agent-runtime")]
        "log_work" => {
            let raw = args.remove("key").ok_or("Missing key")?;
            let key = validate_issue_key(raw.as_str().ok_or("Invalid issue key")?)?;
            (Method::POST, format!("issues/{key}/worklogs"), true)
        }
        #[cfg(feature = "agent-runtime")]
        "transition_issue" => {
            let raw = args.remove("key").ok_or("Missing key")?;
            let key = validate_issue_key(raw.as_str().ok_or("Invalid issue key")?)?;
            (Method::POST, format!("issues/{key}/transitions"), true)
        }
        #[cfg(feature = "agent-runtime")]
        "update_doc" => {
            let page = args.remove("page").ok_or("Missing page")?;
            (Method::PATCH, format!("docs/{page}"), true)
        }
        #[cfg(feature = "agent-runtime")]
        "set_agent_webhook" => (Method::PUT, "agent-events/webhook".to_owned(), true),
        #[cfg(feature = "agent-runtime")]
        "delete_agent_webhook" => (Method::DELETE, "agent-events/webhook".to_owned(), false),
        #[cfg(feature = "agent-runtime")]
        "test_agent_webhook" => (Method::POST, "agent-events/webhook/test".to_owned(), false),
        _ => return Err("Unknown tool"),
    };

    let mut url = base.clone();
    url.set_path(&format!("/api/v1/{path}"));
    let body = has_body.then(|| Value::Object(std::mem::take(args)));
    Ok(WorkToolRequest {
        method,
        url,
        body,
        idempotency_key,
    })
}
