use serde_json::{Map, Value, json};

fn insert_paths(paths: &mut Map<String, Value>, section: Value) {
    if let Value::Object(map) = section {
        for (k, v) in map {
            paths.insert(k, v);
        }
    }
}

/// Method, path, tag and summary of routes that need no further description.
const OPERATIONS: &[(&str, &str, &str, &str)] = &[
    ("get", "/issues/{key}/activity", "Issues", "Read an issue's history"),
    (
        "patch",
        "/issues/{key}/comments/{comment}",
        "Issues",
        "Edit a comment (body_json, body_text or body_markdown)",
    ),
    (
        "delete",
        "/issues/{key}/comments/{comment}",
        "Issues",
        "Delete a comment",
    ),
    (
        "post",
        "/issues/{key}/comments/{comment}/resolve",
        "Issues",
        "Resolve a comment thread",
    ),
    (
        "delete",
        "/issues/{key}/comments/{comment}/resolve",
        "Issues",
        "Reopen a comment thread",
    ),
    (
        "delete",
        "/issues/{key}/worklogs/{worklog}",
        "Issues",
        "Remove a time log",
    ),
    ("get", "/issues/{key}/checklists", "Issues", "List checklist items"),
    ("post", "/issues/{key}/checklists", "Issues", "Add a checklist item"),
    (
        "patch",
        "/issues/{key}/checklists/{checklist_item}",
        "Issues",
        "Change a checklist item",
    ),
    (
        "delete",
        "/issues/{key}/checklists/{checklist_item}",
        "Issues",
        "Delete a checklist item",
    ),
    (
        "post",
        "/issues/{key}/checklists/{checklist_item}/convert",
        "Issues",
        "Turn a checklist item into a subtask",
    ),
    ("post", "/issues/{key}/clone", "Issues", "Copy an issue"),
    (
        "post",
        "/issues/{key}/move",
        "Issues",
        "Move an issue to another project",
    ),
    ("post", "/issues/{key}/archive", "Issues", "Archive an issue"),
    ("delete", "/issues/{key}/archive", "Issues", "Restore an archived issue"),
    ("post", "/issues/{key}/flag", "Issues", "Flag an issue"),
    (
        "delete",
        "/issues/{key}/flag",
        "Issues",
        "Remove the flag from an issue",
    ),
    ("get", "/issues/{key}/web-links", "Issues", "List web links"),
    ("post", "/issues/{key}/web-links", "Issues", "Add a web link"),
    (
        "delete",
        "/issues/{key}/web-links/{issue_web_link}",
        "Issues",
        "Remove a web link",
    ),
    ("post", "/projects/{project}/sprints", "Agile", "Create a sprint"),
    ("patch", "/sprints/{sprint}", "Agile", "Change a sprint"),
    ("delete", "/sprints/{sprint}", "Agile", "Delete a sprint"),
    ("post", "/sprints/{sprint}/start", "Agile", "Start a sprint"),
    ("post", "/sprints/{sprint}/complete", "Agile", "Complete a sprint"),
    ("get", "/projects/{project}/components", "Projects", "List components"),
    (
        "post",
        "/projects/{project}/components",
        "Projects",
        "Create a component",
    ),
    (
        "patch",
        "/projects/{project}/components/{component}",
        "Projects",
        "Change a component",
    ),
    (
        "delete",
        "/projects/{project}/components/{component}",
        "Projects",
        "Delete a component",
    ),
    ("get", "/projects/{project}/releases", "Projects", "List releases"),
    ("post", "/projects/{project}/releases", "Projects", "Create a release"),
    (
        "patch",
        "/projects/{project}/releases/{version}",
        "Projects",
        "Change or publish a release",
    ),
    (
        "delete",
        "/projects/{project}/releases/{version}",
        "Projects",
        "Delete a release",
    ),
];

fn insert_operations(paths: &mut Map<String, Value>) {
    for &(method, path, tag, summary) in OPERATIONS {
        let mut parameters: Vec<Value> = path
            .split('/')
            .filter_map(|part| part.strip_prefix('{')?.strip_suffix('}'))
            .map(|name| {
                let kind = if name == "key" { "string" } else { "integer" };
                json!({ "name": name, "in": "path", "required": true, "schema": { "type": kind } })
            })
            .collect();
        if method == "post" {
            parameters.push(json!({ "$ref": "#/components/parameters/IdempotencyKey" }));
        }
        paths.entry(path).or_insert_with(|| json!({}))[method] = json!({
            "summary": summary,
            "tags": [tag],
            "parameters": parameters,
            "responses": { "2XX": { "description": "Success" }, "404": { "description": "Not found" } }
        });
    }
}

fn agent_event_paths() -> Value {
    json!({
        "/agent-events/subscriptions": {
            "get":{"summary":"List own subscriptions (verified agent with work:events and read:issues)","responses":{"200":{"description":"Subscribed event kinds"}}},
            "post":{"summary":"Set own subscription", "description":"Disabling immediately deletes the entire backlog for this event kind, including active claims and acknowledged deliveries. Re-enabling starts empty. No backfill: imports, direct database edits and writes bypassing the issue activity hooks may not emit events.",
                "requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"object","required":["event_kind","enabled"],"properties":{"event_kind":{"type":"string","enum":["issue.assigned","issue.transitioned","comment.mentioned","doc.updated","approval.resolved","schedule.triggered","deal.won"]},"enabled":{"type":"boolean"}}}}}},
                "responses":{"200":{"description":"Subscription state"}}}
        },
        "/agent-events/ready":{"get":{"summary":"Pull up to 25 visible ready events below their attempt cap; parked and dead rows are excluded", "responses":{"200":{"description":"data: delivery_id, event_kind, optional issue_key/page_id/payload, and attempts"}}}},
        "/agent-events/stream":{"get":{"summary":"Authenticated Server-Sent Events stream of visible ready agent events",
            "parameters":[
                {"name":"once","in":"query","required":false,"schema":{"type":"boolean"}},
                {"name":"last_event_id","in":"query","required":false,"schema":{"type":"integer"}}
            ],
            "responses":{"200":{"description":"text/event-stream frames with id, event, and JSON data"}}}},
        "/agent-events/webhook":{
            "get":{"summary":"Get the agent's signed push webhook configuration (secret redacted)","responses":{"200":{"description":"Webhook configuration or null"}}},
            "put":{"summary":"Create or update the agent's signed push webhook endpoint (requires write:projects)","responses":{"200":{"description":"Saved webhook configuration (signing_secret returned once on creation)"},"422":{"description":"Validation or SSRF policy error"}}},
            "delete":{"summary":"Remove the agent's signed push webhook endpoint (requires write:projects)","responses":{"200":{"description":"Deleted"}}}
        },
        "/agent-events/webhook/test":{"post":{"summary":"Send a signed ping delivery to the agent's push webhook (requires write:projects)","responses":{"200":{"description":"Delivery outcome"},"404":{"description":"No enabled webhook configured"}}}},
        "/agent-events/claim":{"post":{"summary":"Claim one delivery for 120 seconds using observed attempts; five claims by default",
            "requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"object","required":["delivery_id","attempts"],"properties":{"delivery_id":{"type":"integer"},"attempts":{"type":"integer","minimum":0}}}}}},
            "responses":{"200":{"description":"Receipt and expiry; does not acquire an issue lease"},"404":{"description":"Unavailable delivery"},"409":{"description":"Already claimed, settled, stale, parked, or attempts exhausted"}}}},
        "/agent-events/settle":{"post":{"summary":"Acknowledge or defer a claimed delivery; the last retry dead-letters it", "description":"Repeat ack with the same receipt while accessible. Acknowledged deliveries are eligible for scheduled deletion after 168 hours; missing deliveries return 404.",
            "requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"object","required":["delivery_id","receipt","outcome"],"properties":{"delivery_id":{"type":"integer"},"receipt":{"type":"string","writeOnly":true},"outcome":{"type":"string","enum":["ack","retry"]}}}}}},
            "responses":{"200":{"description":"Settled"},"404":{"description":"Unavailable delivery"},"409":{"description":"Stale receipt or attempts exhausted"}}}}
    })
}

#[cfg(feature = "agent-runtime")]
fn agent_run_paths() -> Value {
    let run_id = json!({"name":"run_id","in":"path","required":true,"schema":{"type":"integer","minimum":1}});
    let doc_id = json!({"name":"doc_id","in":"path","required":true,"schema":{"type":"integer","minimum":1}});
    let memory_id = json!({"name":"memory_id","in":"path","required":true,"schema":{"type":"integer","minimum":1}});
    json!({
        "/agent-runs": {"post": {
            "summary":"Start or retrieve the run for a current issue lease",
            "description":"Agent bearer only, with explicit work:runs and read:issues scopes. Requires an explicit current human assignment recorded after migration or a current claimed delivery with trusted lineage. A new lease on the same assignment preserves the original run root. Issue writes require write:issues (and write:comments for comments) plus project/agent action policy admission.",
            "requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"object","additionalProperties":false,
                "required":["issue_id","lease_id"],"properties":{"issue_id":{"type":"integer","minimum":1},"lease_id":{"type":"integer","minimum":1},
                "delivery":{"type":"object","additionalProperties":false,"required":["id","receipt"],"properties":{
                    "id":{"type":"integer","minimum":1},"receipt":{"type":"string","writeOnly":true,"minLength":52,"maxLength":52}
                }}}
            }}}},
            "responses":{"200":{"description":"Redacted run, issue_revision, and up to 50 latest events"},"403":{"description":"Denied"},"409":{"description":"Assignment or lease is no longer eligible"}}
        }},
        "/agent-runs/continuations": {"get": {
            "summary":"Discover scoped, available continuation claims",
            "description":"Ready rows belong to the current agent and credential; claim and later dispatch recheck current authority and settings.",
            "responses":{"200":{"description":"Visible run_id, issue_id and observed_claims"}}
        }},
        "/agent-runs/{run_id}/continuation": {"post": {
            "summary":"Claim a continuation with a fresh issue lease so the run or approved command can execute",
            "parameters":[run_id.clone()],
            "requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"object","additionalProperties":false,
                "required":["lease_id","observed_claims"],"properties":{"lease_id":{"type":"integer","minimum":1},
                    "observed_claims":{"type":"integer","minimum":0,"maximum":5}}
            }}}},
            "responses":{"200":{"description":"Short-lived receipt; execution_enabled is true"},
              "409":{"description":"Stale, competing, exhausted, or ineligible claim"},"429":{"description":"Budget or circuit blocks admission"}}
        }},
        "/agent-runs/{run_id}": {"get": {
            "summary":"Read your run ledger", "parameters":[run_id.clone()],
            "responses":{"200":{"description":"Redacted run and latest events"},"404":{"description":"Run or issue is not visible"}}
        }},
        "/agent-runs/{run_id}/docs/{doc_id}": {"get": {
            "summary":"Read and record an authorized document reference for a current run", "parameters":[run_id.clone(),doc_id],
            "description":"Requires explicit read:projects and read:docs in addition to work:runs and read:issues. Same-project documents only; private access policy still applies.",
            "responses":{"200":{"description":"Redacted document"},"404":{"description":"Document or run is not visible"},"409":{"description":"Run or lease is stale"}}
        }},
        "/agent-runs/{run_id}/memories/{memory_id}": {"get": {
            "summary":"Read and record an approved memory reference for a current run", "parameters":[run_id.clone(),memory_id],
            "description":"Requires explicit read:projects in addition to work:runs and read:issues. Only approved, unexpired memory in the run project is readable.",
            "responses":{"200":{"description":"Authorized memory content"},"404":{"description":"Memory or run is not visible"},"409":{"description":"Run or lease is stale"}}
        }},
        "/agent-runs/{run_id}/commands": {"post": {
            "summary":"Preview, request approval for, or execute a fenced command",
            "description":"Requires explicit write:issues and, for comments, write:comments, in addition to the run scopes. Preview has no domain effect. Under Approval mode, submits a pending proposal or executes an approved claimed continuation under a fresh lease. Under Automatic mode, applies atomically within lease and budget limits.",
            "parameters":[run_id],
            "requestBody":{"required":true,"content":{"application/json":{"schema":{
                "type":"object","additionalProperties":false,"required":["operation_key","expected_revision","action"],
                "properties":{"operation_key":{"type":"string","pattern":"^[a-zA-Z0-9._-]{1,96}$"},
                    "expected_revision":{"type":"string","pattern":"^[0-9a-f]{64}$"},
                    "action":{"oneOf":[
                        {"type":"object","additionalProperties":false,"required":["kind","summary"],"properties":{"kind":{"const":"summary"},"summary":{"type":"string","maxLength":255}}},
                        {"type":"object","additionalProperties":false,"required":["kind","body"],"properties":{"kind":{"const":"comment"},"body":{"type":"string","maxLength":8000}}},
                        {"type":"object","additionalProperties":false,"required":["kind","transition_id"],"properties":{"kind":{"const":"transition"},"transition_id":{"type":"integer","minimum":1}}}
                    ]}
                }
            }}}},
            "responses":{"200":{"description":"Server preview or applied command"},"202":{"description":"Review required; proposal is pending or awaiting continuation claim"},"423":{"description":"Execution is disabled; no issue was changed"},"409":{"description":"Stale authority or revision, or operation key already used with different content"},"422":{"description":"Invalid command"},"429":{"description":"Run command limit or budget/circuit reached"}}
        }}
    })
}

fn core_and_issue_paths() -> Value {
    let idem = json!({ "$ref": "#/components/parameters/IdempotencyKey" });
    let corr = json!({ "$ref": "#/components/parameters/CorrelationId" });

    json!({
        "/me": {
            "get": {
                "summary": "Get authenticated user and organizations",
                "tags": ["Identity"],
                "responses": { "200": { "description": "Current user profile and workspace memberships" }, "429": { "description": "Rate limit exceeded" } }
            }
        },
        "/users": {
            "get": {
                "summary": "List organization members for @mention and reviewer lookup",
                "tags": ["Identity"],
                "responses": { "200": { "description": "Organization members list" }, "403": { "description": "Forbidden for external guests" }, "429": { "description": "Rate limit exceeded" } }
            }
        },
        "/projects": {
            "get": {
                "summary": "List browsable projects in active organization",
                "tags": ["Projects"],
                "responses": { "200": { "description": "Array of projects" }, "429": { "description": "Rate limit exceeded" } }
            },
            "post": {
                "summary": "Create a new project",
                "tags": ["Projects"],
                "parameters": [idem.clone(), corr.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["key", "name"],
                                "properties": {
                                    "key": { "type": "string" },
                                    "name": { "type": "string" },
                                    "template": { "type": "string", "enum": ["scrum", "kanban"] },
                                    "description": { "type": "string" }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Project created" }, "409": { "description": "Idempotency conflict" }, "429": { "description": "Rate limit exceeded" } }
            }
        },
        "/projects/{project}": {
            "get": {
                "summary": "Get a project by ID",
                "tags": ["Projects"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Project details" }, "404": { "description": "Not found" } }
            },
            "patch": {
                "summary": "Update project settings",
                "tags": ["Projects"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "200": { "description": "Project updated" } }
            },
            "delete": {
                "summary": "Archive project",
                "tags": ["Projects"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Project archived" } }
            }
        },
        "/issues/work-queue": {
            "get": {
                "summary": "Pull visible unresolved issues assigned to the authenticated agent (read:issues)",
                "tags": ["Issues"],
                "parameters": [
                    {"name":"page","in":"query","schema":{"type":"integer","minimum":1,"maximum":100000000}},
                    {"name":"after_id","in":"query","description":"Start at 0 for ascending issue ID scans. Use next_after_id until null; omit page. Not an event stream or snapshot.","schema":{"type":"integer","minimum":0}},
                    {"name":"per_page","in":"query","schema":{"type":"integer","minimum":1,"maximum":100,"default":25}}
                ],
                "responses": {"200":{"description":"Live paginated assignments, oldest update first by default; after_id returns data and next_after_id in ID order. Does not claim a lease."},"403":{"description":"Requires an agent with read:issues"},"409":{"description":"Assignments changed during the scan. Retry the same cursor."}}
            }
        },
        "/issues/search": {
            "get": {
                "summary": "Search issues with JQL",
                "description": "Agent searches reject description, text and all custom fields (422); use summary for visible text. Agent user operands accept positive IDs, currentUser() and EMPTY only. Project restrictions apply before counting and pagination.",
                "tags": ["Issues"],
                "parameters": [
                    { "name": "jql", "in": "query", "schema": { "type": "string" } },
                    { "name": "page", "in": "query", "schema": { "type": "integer" } },
                    { "name": "per_page", "in": "query", "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Paginated JQL search results" } }
            }
        },
        "/issues": {
            "post": {
                "summary": "Create a new issue",
                "tags": ["Issues"],
                "parameters": [idem.clone(), corr],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["project_id", "summary"],
                                "properties": {
                                    "project_id": { "type": "integer" },
                                    "issue_type_id": { "type": "integer" },
                                    "priority_id": { "type": "integer" },
                                    "summary": { "type": "string" },
                                    "description": { "type": "string" },
                                    "assignee_id": { "type": ["integer", "null"] },
                                    "story_points": { "type": ["number", "null"] }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Issue created" }, "409": { "description": "Idempotency conflict" } }
            }
        },
        "/issues/{key}": {
            "get": {
                "summary": "Get issue by key or ID",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Issue details" }, "404": { "description": "Not found" } }
            },
            "patch": {
                "summary": "Update issue fields",
                "description": "description is plain text and replaces the whole description. Send expected_description_version to refuse the change with 409 when someone edited it since you read it; no other field is saved then.",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }, idem.clone()],
                "responses": { "200": { "description": "Issue updated" }, "409": { "description": "The description changed since it was read" } }
            },
            "delete": {
                "summary": "Delete issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Issue deleted" } }
            }
        },
        "/issues/{key}/transitions": {
            "get": {
                "summary": "List available workflow transitions and required screen/field metadata",
                "description":"When present, handoff.version=1 and handoff.outputs specify the required evidence names. This metadata grants no attachment access or transition authority.",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Available transitions metadata" } }
            },
            "post": {
                "summary": "Transition issue status",
                "description":"For a handoff, supply fields.handoff mapping each required output name to a distinct, non-deleted attachment ID on this issue. The server records references, not file contents. Agent credentials cannot execute transitions.",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }, idem.clone()],
                "responses": { "200": { "description": "Issue transitioned" }, "422":{"description":"Invalid transition or missing or invalid evidence"} }
            }
        },
        "/issues/{key}/comments": {
            "get": {
                "summary": "List comments on an issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Comments list" } }
            },
            "post": {
                "summary": "Add comment to an issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }, idem.clone()],
                "responses": { "201": { "description": "Comment created" } }
            }
        },
        "/issues/{key}/worklogs": {
            "get": {
                "summary": "List worklogs on an issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Worklogs list" } }
            },
            "post": {
                "summary": "Log time on an issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }, idem],
                "responses": { "201": { "description": "Worklog created" } }
            }
        }
    })
}

fn issue_extras_paths() -> Value {
    let idem = json!({ "$ref": "#/components/parameters/IdempotencyKey" });
    json!({
        "/issues/{key}/attachments": {
            "get": {
                "summary": "List attachments on an issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Attachments list" } }
            },
            "post": {
                "summary": "Upload attachment to an issue (multipart/form-data)",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "201": { "description": "Attachment uploaded" } }
            }
        },
        "/issues/{key}/attachments/{attachment}": {
            "get": {
                "summary": "Download or view an issue attachment",
                "tags": ["Issues"],
                "parameters": [
                    { "name": "key", "in": "path", "required": true, "schema": { "type": "string" } },
                    { "name": "attachment", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Attachment content" }, "404": { "description": "Not found" } }
            },
            "delete": {
                "summary": "Delete an issue attachment",
                "tags": ["Issues"],
                "parameters": [
                    { "name": "key", "in": "path", "required": true, "schema": { "type": "string" } },
                    { "name": "attachment", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Attachment deleted" } }
            }
        },
        "/issues/{key}/dev-links": {
            "get": {
                "summary": "List verified DevPanel Git links, pipelines, deployments, Confluence links, GitLab sync links, and visible Native Docs linked to an issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Linked development and documentation artifacts" } }
            }
        },
        "/issues/{key}/links": {
            "get": {
                "summary": "List visible outward and inward issue links",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Outward and inward links" } }
            },
            "post": {
                "summary": "Create a dependency/relationship link between issues",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }, idem.clone()],
                "responses": { "201": { "description": "Link created" }, "422": { "description": "Cycle or validation error" } }
            }
        },
        "/issues/{key}/links/{issue_link}": {
            "delete": {
                "summary": "Delete an issue link",
                "tags": ["Issues"],
                "parameters": [
                    { "name": "key", "in": "path", "required": true, "schema": { "type": "string" } },
                    { "name": "issue_link", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Link deleted" } }
            }
        },
        "/issues/{key}/lease": {
            "parameters": [{"name":"key", "in":"path", "required":true, "schema":{"type":"string"}}],
            "description":"Advisory coordination only. An active lease blocks competing lease claims, not Issue edits, transitions, comments, or other writes. The lease ID is checked only for renewal and release, not as a write fence.",
            "post": {"summary":"Request an advisory lease for lease_ttl seconds (1–3600)", "responses":{"200":{"description":"Lease ID and expiry for this credential. An idempotent replay returns the original expiry, not a new grant."},"409":{"description":"Already claimed"}}},
            "patch": {"summary":"Renew lease_id with lease_ttl seconds or release with zero using the original credential", "responses":{"200":{"description":"Updated lease"},"409":{"description":"Stale or foreign lease"}}}
        },
        "/projects/{project}/memories": {
            "parameters": [{"name":"project", "in":"path", "required":true, "schema":{"type":"integer"}}],
            "get":{"summary":"List approved, unexpired project memories", "parameters":[{"name":"q","in":"query","schema":{"type":"string","maxLength":200}},{"name":"page","in":"query","schema":{"type":"integer","minimum":1,"maximum":100000000,"default":1}}], "responses":{"200":{"description":"Up to 100 matching entries ordered by last update then ID, newest first"}}},
            "post":{"summary":"Propose a project memory for review", "responses":{"201":{"description":"Pending proposal"}}}
        },
        "/projects/{project}/memories/{project_memory}": {
            "parameters": [{"name":"project", "in":"path", "required":true, "schema":{"type":"integer"}},{"name":"project_memory", "in":"path", "required":true, "schema":{"type":"integer"}}],
            "patch":{"summary":"Change the text of a pending or approved memory, which returns it to review", "responses":{"200":{"description":"Pending memory"},"409":{"description":"expected_version is no longer current"}}},
            "delete":{"summary":"Delete a project memory", "responses":{"200":{"description":"Memory deleted"}}}
        },
        "/projects/{project}/memories/{project_memory}/approval": {
            "parameters": [{"name":"project", "in":"path", "required":true, "schema":{"type":"integer"}},{"name":"project_memory", "in":"path", "required":true, "schema":{"type":"integer"}}],
            "post":{"summary":"Approve the pending memory at expected_version", "responses":{"200":{"description":"Approved memory"},"409":{"description":"expected_version is no longer current"}}}
        },
        "/projects/{project}/context": {
            "parameters": [{"name":"project", "in":"path", "required":true, "schema":{"type":"integer"}}],
            "get":{"summary":"Read visible Docs tree and pinned project memories", "responses":{"200":{"description":"Up to 100 approved active pins with memories_total and memories_truncated. Page through /memories to find additional pins."}}}
        },
        "/issues/{key}/watchers": {
            "get": {
                "summary": "List issue watchers",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Watchers list" } }
            },
            "post": {
                "summary": "Watch an issue or add a watcher",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Watcher added" } }
            },
            "delete": {
                "summary": "Unwatch an issue or remove a watcher",
                "tags": ["Issues"],
                "parameters": [
                    { "name": "key", "in": "path", "required": true, "schema": { "type": "string" } },
                    { "name": "user_id", "in": "query", "required": false, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Watcher removed" } }
            }
        },
        "/issues/{key}/subtasks": {
            "get": {
                "summary": "List visible sub-tasks of an issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Sub-tasks array" } }
            },
            "post": {
                "summary": "Create a sub-task under an issue",
                "tags": ["Issues"],
                "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }, idem],
                "responses": { "201": { "description": "Sub-task created" } }
            }
        }
    })
}

fn docs_paths() -> Value {
    let idem = json!({ "$ref": "#/components/parameters/IdempotencyKey" });
    let page_create_body = json!({
        "required": false,
        "content": {
            "application/json": {
                "schema": {
                    "type": "object",
                    "description": "Provide at most one of content_json, content_markdown, content_html, or content_text.",
                    "properties": {
                        "title": { "type": "string", "maxLength": 500 },
                        "parent_id": { "type": ["integer", "null"] },
                        "space_id": { "type": ["integer", "null"] },
                        "space_key": { "type": ["string", "null"], "maxLength": 32 },
                        "content_type": { "type": "string", "enum": ["page", "blog_post"] },
                        "template_id": { "type": ["integer", "null"] },
                        "template_inputs": { "type": "object", "additionalProperties": { "type": "string" } },
                        "icon_emoji": { "type": ["string", "null"], "maxLength": 64 },
                        "cover_color": { "type": ["string", "null"], "maxLength": 32 },
                        "access": { "type": "string", "enum": ["public", "private"] },
                        "content_json": { "type": "object" },
                        "content_markdown": { "type": "string" },
                        "content_html": { "type": "string" },
                        "content_text": { "type": "string" },
                        "properties": { "$ref": "#/components/schemas/PageProperties" }
                    }
                }
            }
        }
    });
    let page_update_body = json!({
        "required": false,
        "content": {
            "application/json": {
                "schema": {
                    "type": "object",
                    "description": "Provide at most one of content_json, content_markdown, content_html, or content_text.",
                    "properties": {
                        "title": { "type": "string", "maxLength": 500 },
                        "icon_emoji": { "type": ["string", "null"], "maxLength": 64 },
                        "cover_color": { "type": ["string", "null"], "maxLength": 32 },
                        "access": { "type": "string", "enum": ["public", "private"] },
                        "content_json": { "type": "object" },
                        "content_markdown": { "type": "string" },
                        "content_html": { "type": "string" },
                        "content_text": { "type": "string" },
                        "properties": { "$ref": "#/components/schemas/PageProperties" },
                        "expected_version": { "type": "integer" }
                    }
                }
            }
        }
    });
    let import_multipart_body = json!({
        "required": true,
        "content": {
            "multipart/form-data": {
                "schema": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string", "format": "binary", "description": "Import file (.md, .markdown, .html, .htm, .docx, .drawio, or .zip)" },
                        "batch_id": { "type": "integer", "description": "Optional staged preview batch ID" },
                        "parent_id": { "type": ["integer", "null"] },
                        "conflict_strategy": { "type": "string", "enum": ["create_copy", "overwrite", "skip"] },
                        "mirror_remote_images": { "type": "boolean" }
                    }
                }
            }
        }
    });
    let mut base = json!({
        "/pages": {
            "get": {
                "summary": "List visible workspace docs pages",
                "tags": ["Docs"],
                "parameters": [{ "name": "archived", "in": "query", "schema": { "type": "boolean" } }],
                "responses": { "200": { "description": "Workspace pages list" } }
            },
            "post": {
                "summary": "Create a workspace docs page",
                "tags": ["Docs"],
                "parameters": [idem.clone()],
                "requestBody": page_create_body.clone(),
                "responses": { "201": { "description": "Page created" }, "403": { "description": "Forbidden for project-scoped tokens" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/pages": {
            "get": {
                "summary": "List visible workspace docs pages",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "archived", "in": "query", "schema": { "type": "boolean" } },
                    { "name": "space", "in": "query", "schema": { "type": "string" } }
                ],
                "responses": { "200": { "description": "Workspace pages list" } }
            },
            "post": {
                "summary": "Create a workspace docs page",
                "tags": ["Docs"],
                "parameters": [idem.clone()],
                "requestBody": page_create_body.clone(),
                "responses": { "201": { "description": "Page created" }, "403": { "description": "Forbidden for project-scoped tokens" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/search": {
            "get": {
                "summary": "Search visible docs pages (full-text, structured filters, or CQL)",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "q", "in": "query", "required": false, "schema": { "type": "string" } },
                    { "name": "cql", "in": "query", "required": false, "schema": { "type": "string" } },
                    { "name": "space", "in": "query", "required": false, "schema": { "type": "string" } },
                    { "name": "label", "in": "query", "required": false, "schema": { "type": "string" } },
                    { "name": "status", "in": "query", "required": false, "schema": { "type": "string" } },
                    { "name": "verified", "in": "query", "required": false, "schema": { "type": "string" } },
                    { "name": "access", "in": "query", "required": false, "schema": { "type": "string" } },
                    { "name": "type", "in": "query", "required": false, "schema": { "type": "string", "enum": ["page", "blog_post"] } },
                    { "name": "limit", "in": "query", "required": false, "schema": { "type": "integer", "minimum": 1, "maximum": 50, "default": 10 } },
                    { "name": "archived", "in": "query", "required": false, "schema": { "type": "boolean", "default": false } },
                    { "name": "project_id", "in": "query", "required": false, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Matching docs pages" }, "422": { "description": "Invalid CQL syntax or field" } }
            }
        },
        "/docs/spaces": {
            "get": {
                "summary": "List visible docs spaces",
                "tags": ["Docs"],
                "parameters": [{ "name": "archived", "in": "query", "schema": { "type": "boolean" } }],
                "responses": { "200": { "description": "Spaces list" } }
            },
            "post": {
                "summary": "Create a docs space",
                "tags": ["Docs"],
                "parameters": [idem.clone()],
                "responses": { "201": { "description": "Space created" }, "403": { "description": "Forbidden" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/spaces/{space}": {
            "get": {
                "summary": "Get a docs space by key or ID",
                "tags": ["Docs"],
                "parameters": [{ "name": "space", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Space details" }, "404": { "description": "Space not found" } }
            },
            "patch": {
                "summary": "Update docs space settings or metadata",
                "tags": ["Docs"],
                "parameters": [{ "name": "space", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Space updated" }, "403": { "description": "Forbidden" } }
            },
            "delete": {
                "summary": "Archive a custom docs space",
                "tags": ["Docs"],
                "parameters": [{ "name": "space", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Space archived" }, "403": { "description": "Forbidden" }, "422": { "description": "Cannot archive default or project space" } }
            }
        },
        "/docs/labels": {
            "get": {
                "summary": "List docs labels with visibility-scoped page counts",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "space", "in": "query", "schema": { "type": "string" } },
                    { "name": "q", "in": "query", "schema": { "type": "string" } }
                ],
                "responses": { "200": { "description": "Labels list" }, "403": { "description": "Forbidden for external guests" } }
            }
        },
        "/docs/templates": {
            "get": {
                "summary": "List available page templates (optionally filtered by space)",
                "tags": ["Docs"],
                "parameters": [{ "name": "space", "in": "query", "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Templates list" }, "403": { "description": "Forbidden for external guests" } }
            },
            "post": {
                "summary": "Create a docs page template directly",
                "tags": ["Docs"],
                "parameters": [idem.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["name"],
                                "properties": {
                                    "name": { "type": "string", "maxLength": 200 },
                                    "description": { "type": ["string", "null"], "maxLength": 500 },
                                    "category": { "type": ["string", "null"], "maxLength": 64 },
                                    "space_id": { "type": ["integer", "null"] },
                                    "project_id": { "type": ["integer", "null"] },
                                    "icon_emoji": { "type": ["string", "null"], "maxLength": 64 },
                                    "cover_color": { "type": ["string", "null"], "maxLength": 32 },
                                    "content_json": { "type": "object" },
                                    "content_markdown": { "type": "string" }
                                }
                            }
                        }
                    }
                },
                "responses": {
                    "201": { "description": "Template created", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/PageTemplate" } } } },
                    "403": { "description": "Forbidden" },
                    "422": { "description": "Validation error" }
                }
            }
        },
        "/docs/templates/{page_template}": {
            "get": {
                "summary": "Get a page template by ID",
                "tags": ["Docs"],
                "parameters": [{ "name": "page_template", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Template details" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" } }
            },
            "delete": {
                "summary": "Delete a custom page template",
                "tags": ["Docs"],
                "parameters": [{ "name": "page_template", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Template deleted" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" } }
            }
        },
        "/docs/spaces/{space}/tree": {
            "get": {
                "summary": "List full visible page hierarchy tree for a docs space",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "space", "in": "path", "required": true, "schema": { "type": "string" } },
                    { "name": "archived", "in": "query", "schema": { "type": "boolean", "default": false } }
                ],
                "responses": { "200": { "description": "Space hierarchy tree" }, "403": { "description": "Forbidden" }, "404": { "description": "Space not found" } }
            }
        },
        "/projects/{project}/docs/tree": {
            "get": {
                "summary": "List full visible page hierarchy tree for a project's docs space",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "project", "in": "path", "required": true, "schema": { "type": "string" } },
                    { "name": "archived", "in": "query", "schema": { "type": "boolean", "default": false } }
                ],
                "responses": { "200": { "description": "Project docs tree" }, "403": { "description": "Forbidden" }, "404": { "description": "Project not found" } }
            }
        },
        "/docs/import/preview": {
            "post": {
                "summary": "Stage and preview a workspace docs import (.md, .html, .docx, .drawio, .zip)",
                "tags": ["Docs"],
                "requestBody": import_multipart_body.clone(),
                "responses": { "200": { "description": "Import preview tree and batch ID" }, "403": { "description": "Forbidden" }, "422": { "description": "Invalid archive or format" } }
            }
        },
        "/docs/import": {
            "post": {
                "summary": "Import docs (.md, .html, .docx, .drawio, .zip) into workspace",
                "tags": ["Docs"],
                "parameters": [idem.clone()],
                "requestBody": import_multipart_body.clone(),
                "responses": {
                    "201": { "description": "Synchronous import completed (<= 10 pages)" },
                    "202": { "description": "Asynchronous import queued (> 10 pages)" },
                    "403": { "description": "Forbidden" },
                    "422": { "description": "Validation or security error" }
                }
            }
        },
        "/docs/import/{page_import_batch}": {
            "get": {
                "summary": "Get docs import batch progress and summary",
                "tags": ["Docs"],
                "parameters": [{ "name": "page_import_batch", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Import batch status" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" } }
            }
        },
        "/projects/{project}/workflows": {
            "get": {
                "summary": "List issue types, priorities, active workflows, statuses, transitions, and handoff schemas configured for a project",
                "tags": ["Projects"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Project workflow definitions and handoff contracts" } }
            }
        },
        "/projects/{project}/apps/tools": {
            "get": {
                "summary": "Discover active managed apps and integration plugins available in a project",
                "tags": ["Projects"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Enabled app capabilities, slots, contracts, and integrations" } }
            }
        },
        "/projects/{project}/docs": {
            "get": {
                "summary": "List visible docs pages in a project",
                "tags": ["Docs"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Project pages list" } }
            },
            "post": {
                "summary": "Create a docs page in a project",
                "tags": ["Docs"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": page_create_body,
                "responses": { "201": { "description": "Project page created" }, "422": { "description": "Validation error" } }
            }
        },
        "/projects/{project}/docs/import/preview": {
            "post": {
                "summary": "Stage and preview a project docs import (.md, .html, .docx, .drawio, .zip)",
                "tags": ["Docs"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "requestBody": import_multipart_body.clone(),
                "responses": { "200": { "description": "Import preview tree and batch ID" }, "403": { "description": "Forbidden" }, "422": { "description": "Invalid archive or format" } }
            }
        },
        "/projects/{project}/docs/import": {
            "post": {
                "summary": "Import docs (.md, .html, .docx, .drawio, .zip) into a project",
                "tags": ["Docs"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": import_multipart_body,
                "responses": {
                    "201": { "description": "Synchronous import completed (<= 10 pages)" },
                    "202": { "description": "Asynchronous import queued (> 10 pages)" },
                    "403": { "description": "Forbidden" },
                    "422": { "description": "Validation or security error" }
                }
            }
        },
        "/docs/{page}": {
            "get": {
                "summary": "Get a docs page (JSON or Markdown via .md suffix, ?format=markdown|md, or Accept: text/markdown)",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "string" }, "description": "Numeric page ID, optionally suffixed with .md" },
                    { "name": "format", "in": "query", "required": false, "schema": { "type": "string", "enum": ["json", "markdown", "md"] } }
                ],
                "responses": {
                    "200": {
                        "description": "Page details (JSON) or YAML-frontmattered Markdown",
                        "content": {
                            "application/json": { "schema": { "$ref": "#/components/schemas/Page" } },
                            "text/markdown": { "schema": { "type": "string" } }
                        }
                    },
                    "404": { "description": "Not found" }
                }
            },
            "patch": {
                "summary": "Update docs page metadata and/or content (with optimistic version locking)",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": page_update_body,
                "responses": { "200": { "description": "Page updated" }, "409": { "description": "Version conflict" }, "422": { "description": "Validation error" } }
            },
            "delete": {
                "summary": "Soft-delete a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page deleted" } }
            }
        },
        "/docs/{page}/duplicate": {
            "post": {
                "summary": "Duplicate a docs page (single page or full visible subtree with cloned assets)",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": false,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "properties": {
                                    "include_subpages": { "type": "boolean", "default": false },
                                    "parent_id": { "type": ["integer", "null"] },
                                    "title": { "type": "string", "maxLength": 500 }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Page duplicated" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/watchers": {
            "get": {
                "summary": "List watchers and current user watch/mute state for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Watchers list and current user watch/mute flags" }, "404": { "description": "Not found" } }
            },
            "post": {
                "summary": "Watch a docs page (or subtree) or add a watcher",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": false,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "properties": {
                                    "user_id": { "type": "integer", "description": "Optional target user ID (requires manage access when adding another user)" },
                                    "include_subpages": { "type": "boolean", "default": false }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Watcher saved" }, "403": { "description": "Forbidden" }, "422": { "description": "Validation error" } }
            },
            "delete": {
                "summary": "Unwatch a docs page or remove a watcher",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "user_id", "in": "query", "required": false, "schema": { "type": "integer" } }
                ],
                "requestBody": {
                    "required": false,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "properties": {
                                    "user_id": { "type": "integer" }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Watcher removed" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" } }
            }
        },
        "/docs/{page}/versions/diff": {
            "get": {
                "summary": "Compute block-by-block and inline diff between two versions of a docs page",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "from", "in": "query", "required": true, "description": "Version id (not version_number)", "schema": { "type": "integer" } },
                    { "name": "to", "in": "query", "required": true, "description": "Version id (not version_number)", "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Visual diff blocks between from and to versions" }, "404": { "description": "Page or version not found" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/versions/{page_version}": {
            "get": {
                "summary": "Get a specific version snapshot of a docs page",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_version", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Version content" } }
            }
        },
        "/docs/{page}/versions/{page_version}/restore": {
            "post": {
                "summary": "Restore a docs page to a prior version snapshot",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_version", "in": "path", "required": true, "schema": { "type": "integer" } },
                    idem.clone()
                ],
                "responses": { "200": { "description": "Page restored" } }
            }
        },
        "/docs/{page}/comments": {
            "get": {
                "summary": "List comments on a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page comments list" } }
            },
            "post": {
                "summary": "Add a comment to a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "201": { "description": "Comment created" } }
            }
        },
        "/docs/{page}/comments/{page_comment}": {
            "patch": {
                "summary": "Update a docs page comment",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_comment", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Comment updated" } }
            },
            "delete": {
                "summary": "Delete a docs page comment",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_comment", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Comment deleted" } }
            }
        },
        "/docs/{page}/links": {
            "get": {
                "summary": "List security-filtered issue links and page backlinks",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Issue links, backlinks, and forward links" } }
            }
        },
        "/docs/{page}/convert-to-issue": {
            "post": {
                "summary": "Create an issue linked from a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "201": { "description": "Issue created and linked to page" } }
            }
        }
    });
    let approval_step = json!({ "type": "object", "required": ["rule", "sources"], "properties": {
        "name": { "type": "string", "maxLength": 120 },
        "action": { "type": "string", "enum": ["approve"] },
        "rule": { "type": "object", "required": ["mode"], "properties": {
            "mode": { "type": "string", "enum": ["all", "any", "quorum"] },
            "count": { "type": "integer", "minimum": 1, "maximum": 25 }
        } },
        "sources": { "type": "array", "minItems": 1, "items": { "type": "object", "required": ["type"], "properties": {
            "type": { "type": "string", "enum": ["users", "groups", "submitter_team_lead", "subject_admins", "submitter_choice"] },
            "ids": { "type": "array", "items": { "type": "integer" } }
        } } }
    } });
    let approval_flows = json!({
        "/approvals/inbox": {
            "get": {
                "summary": "List your approvals across docs pages and project items: waiting for you, sent by you, or done",
                "description": "Needs both read:docs and read:issues. Refused to tokens limited to some projects. Items you can no longer view are left out.",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "tab", "in": "query", "schema": { "type": "string", "enum": ["waiting", "sent", "done"], "default": "waiting" } },
                    { "name": "cursor", "in": "query", "description": "The next_cursor of the previous page", "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Requests, newest first, with next_cursor while there are more" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/spaces/{space}/approval-flow": {
            "get": {
                "summary": "Get the approval flow of a docs space (space administrators)",
                "tags": ["Docs"],
                "parameters": [{ "name": "space", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "The flow in use, and the people and groups it can name" }, "403": { "description": "Forbidden" }, "404": { "description": "Space not found" } }
            },
            "put": {
                "summary": "Choose the approval flow of a docs space; open requests keep their reviewers",
                "tags": ["Docs"],
                "parameters": [{ "name": "space", "in": "path", "required": true, "schema": { "type": "string" } }],
                "requestBody": { "required": true, "content": { "application/json": { "schema": { "type": "object", "required": ["preset"], "properties": {
                    "preset": { "type": "string", "enum": ["submitter_choice", "team_lead", "team_lead_then_admins", "fixed_approvers", "custom"] },
                    "steps": { "type": "array", "minItems": 1, "maxItems": 5, "description": "Required by fixed_approvers (one step) and custom; other presets ignore it", "items": approval_step }
                } } } } },
                "responses": { "200": { "description": "Flow saved" }, "403": { "description": "Forbidden" }, "422": { "description": "Validation error" } }
            },
            "delete": {
                "summary": "Return a docs space to the default: whoever sends a page picks its reviewers",
                "tags": ["Docs"],
                "parameters": [{ "name": "space", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "200": { "description": "Default flow restored" }, "403": { "description": "Forbidden" } }
            }
        }
    });
    let extra = json!({
        "/docs/{page}/export": {
            "get": {
                "summary": "Export a docs page in Markdown, HTML, DOCX, PDF, or archive bundle",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "format", "in": "query", "schema": { "type": "string", "enum": ["md", "html", "docx", "pdf", "zip"] } },
                    { "name": "scope", "in": "query", "schema": { "type": "string", "enum": ["single", "subtree"] } }
                ],
                "responses": { "200": { "description": "Exported document bytes" }, "403": { "description": "Export disallowed by space policy or permission" } }
            }
        },
        "/docs/{page}/approvals": {
            "get": {
                "summary": "Get approval state and review history for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Approval state and history" } }
            },
            "post": {
                "summary": "Request approval from reviewers for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": { "content": { "application/json": { "schema": { "type": "object", "properties": {
                    "reviewer_ids": { "type": "array", "items": { "type": "integer" }, "description": "Reviewers you pick. They review the steps the space's approval flow leaves to you, or a first step of their own when it leaves none. The other steps of the flow always follow" },
                    "approver_choices": { "type": "object", "additionalProperties": { "type": "array", "items": { "type": "integer" } }, "description": "Reviewers for one step of the flow, by step number from 1, when the flow finds nobody or too few people for it" },
                    "preview_token": { "type": "string", "description": "Refuse with 409 when the flow no longer finds the approvers this token stands for" },
                    "due_at": { "type": ["string", "null"], "format": "date-time" },
                    "note": { "type": ["string", "null"], "maxLength": 2000 },
                    "publish": { "type": ["object", "null"], "description": "Publish the sent version once it is approved. Only in a space that requires approval before publishing", "properties": {
                        "version_name": { "type": ["string", "null"], "maxLength": 160 },
                        "version_note": { "type": ["string", "null"], "maxLength": 2000 },
                        "notify_watchers": { "type": "boolean", "default": true }
                    } }
                } } } } },
                "responses": { "201": { "description": "Approval requested" }, "409": { "description": "The approvers have changed; the body carries the new preview" }, "422": { "description": "Validation error, or a step of the flow needs you to choose its reviewers (approver_choices.<step>)" } }
            },
            "delete": {
                "summary": "Cancel the open approval request of a docs page (requester or space administrator)",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "requestBody": { "required": false, "content": { "application/json": { "schema": { "type": "object", "properties": {
                    "approval_id": { "type": "integer", "description": "The request being cancelled; refused with 409 when it is no longer the open one" }
                } } } } },
                "responses": { "200": { "description": "Request cancelled" }, "403": { "description": "Forbidden" }, "409": { "description": "Another request is open" }, "422": { "description": "No open request" } }
            }
        },
        "/docs/{page}/approvals/decide": {
            "post": {
                "summary": "Record an approval decision on a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "requestBody": { "content": { "application/json": { "schema": { "type": "object", "required": ["decision"], "properties": {
                    "decision": { "type": "string", "enum": ["approved", "changes_requested"] },
                    "comment": { "type": "string", "maxLength": 2000 },
                    "approval_id": { "type": "integer", "description": "The request being decided; refused with 409 when it is no longer the open one" },
                    "override": { "type": "boolean", "description": "true decides as a space administrator, false as an assigned reviewer (409 when no longer one); omitted, the server picks whichever applies" }
                } } } } },
                "responses": { "200": { "description": "Decision recorded" }, "403": { "description": "Forbidden" }, "409": { "description": "The request is no longer open, or the caller is no longer a reviewer of it" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/verify": {
            "post": {
                "summary": "Mark a docs page as verified with an expiration TTL",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page verified" }, "403": { "description": "Forbidden" }, "422": { "description": "Invalid TTL" } }
            },
            "delete": {
                "summary": "Clear verification status from a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page unverified" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/{page}/public-links": {
            "get": {
                "summary": "List active public share links for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Public links list" }, "403": { "description": "Forbidden" } }
            },
            "post": {
                "summary": "Create a public share link for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem],
                "responses": { "201": { "description": "Public link created" }, "403": { "description": "Public links disabled or forbidden" }, "409": { "description": "The space requires approval first and no version of the page is approved; the body carries approval_required: true" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/public-links/{page_public_link}": {
            "delete": {
                "summary": "Revoke a public share link for a docs page",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_public_link", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Public link revoked" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" } }
            }
        },
        "/docs/{page}/lock": {
            "post": {
                "summary": "Lock a docs page against content edits",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "200": { "description": "Page locked" }, "403": { "description": "Forbidden" } }
            },
            "delete": {
                "summary": "Unlock a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page unlocked" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/{page}/unlock": {
            "post": {
                "summary": "Unlock a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "200": { "description": "Page unlocked" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/{page}/archive": {
            "post": {
                "summary": "Archive a docs page and its subtree",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "200": { "description": "Page archived" }, "403": { "description": "Forbidden" } }
            },
            "delete": {
                "summary": "Restore an archived docs page and its subtree",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page restored" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/{page}/restore": {
            "post": {
                "summary": "Restore an archived docs page and its subtree",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "200": { "description": "Page restored" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/{page}/shares": {
            "get": {
                "summary": "List access mode and explicit shares for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Access level and shares list" }, "403": { "description": "Forbidden" } }
            },
            "post": {
                "summary": "Grant or update a user, group, or project role share on a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["subject_type", "subject_id"],
                                "properties": {
                                    "subject_type": { "type": "string", "enum": ["user", "group", "project_role"] },
                                    "subject_id": { "type": "integer" },
                                    "role": { "type": "string", "enum": ["viewer", "editor"], "default": "viewer" }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Share saved" }, "403": { "description": "Forbidden" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/shares/{page_share}": {
            "delete": {
                "summary": "Remove an explicit share from a docs page",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_share", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Share removed" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" } }
            }
        },
        "/docs/{page}/access": {
            "patch": {
                "summary": "Update docs page access visibility (public or private)",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["access"],
                                "properties": {
                                    "access": { "type": "string", "enum": ["public", "private"] }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Access updated" }, "403": { "description": "Forbidden" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/labels": {
            "get": {
                "summary": "List labels attached to a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page labels list" } }
            },
            "post": {
                "summary": "Attach an existing label or create and attach a new label on a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "properties": {
                                    "page_label_id": { "type": ["integer", "null"] },
                                    "name": { "type": ["string", "null"], "maxLength": 80 },
                                    "color": { "type": ["string", "null"], "maxLength": 24 }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Label attached" }, "403": { "description": "Forbidden" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/labels/{page_label}": {
            "delete": {
                "summary": "Detach a label from a docs page",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_label", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Label detached" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" } }
            }
        },
        "/docs/{page}/assets": {
            "get": {
                "summary": "List media/file assets attached to a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page assets list" } }
            },
            "post": {
                "summary": "Upload a file asset to a docs page (multipart/form-data; Idempotency-Key returns 415)",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "requestBody": {
                    "required": true,
                    "content": {
                        "multipart/form-data": {
                            "schema": {
                                "type": "object",
                                "required": ["file"],
                                "properties": {
                                    "file": { "type": "string", "format": "binary" }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Asset uploaded" }, "403": { "description": "Forbidden" }, "415": { "description": "Idempotency-Key is unsupported for multipart uploads" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/assets/{page_asset}": {
            "get": {
                "summary": "Download or stream a docs page asset",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_asset", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "download", "in": "query", "required": false, "schema": { "type": "string", "enum": ["1", "true"] } }
                ],
                "responses": { "200": { "description": "Asset bytes" }, "404": { "description": "Not found" } }
            },
            "delete": {
                "summary": "Delete a docs page asset",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_asset", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Asset deleted" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" } }
            }
        }
    });
    let extra_more = json!({
        "/docs/{page}/save-as-template": {
            "post": {
                "summary": "Save an existing docs page as a reusable template",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": false,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "properties": {
                                    "name": { "type": ["string", "null"], "maxLength": 160 },
                                    "description": { "type": ["string", "null"], "maxLength": 500 },
                                    "category": { "type": ["string", "null"], "maxLength": 64 },
                                    "space_id": { "type": ["integer", "null"] },
                                    "project_id": { "type": ["integer", "null"] }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Template created from page" }, "403": { "description": "Forbidden" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/change-requests": {
            "get": {
                "summary": "List change requests for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Change requests list" } }
            },
            "post": {
                "summary": "Create a change request proposal for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["title"],
                                "properties": {
                                    "title": { "type": "string", "maxLength": 240 },
                                    "description": { "type": ["string", "null"], "maxLength": 5000 },
                                    "draft_title": { "type": ["string", "null"], "maxLength": 500 },
                                    "draft_content_json": { "type": "object" },
                                    "draft_content_markdown": { "type": "string" }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Change request created" }, "403": { "description": "Forbidden" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/change-requests/{page_change_request}": {
            "get": {
                "summary": "Get change request detail and diff for a docs page",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_change_request", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Change request detail" }, "404": { "description": "Not found" } }
            }
        },
        "/docs/{page}/change-requests/{page_change_request}/approve": {
            "post": {
                "summary": "Approve an open change request",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_change_request", "in": "path", "required": true, "schema": { "type": "integer" } },
                    idem.clone()
                ],
                "responses": { "200": { "description": "Change request approved" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/{page}/change-requests/{page_change_request}/merge": {
            "post": {
                "summary": "Merge an open or approved change request into the live page",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_change_request", "in": "path", "required": true, "schema": { "type": "integer" } },
                    idem.clone()
                ],
                "requestBody": {
                    "required": false,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "properties": {
                                    "force_overwrite": { "type": "boolean" },
                                    "rebase": { "type": "boolean" }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Change request merged" }, "403": { "description": "Forbidden" }, "409": { "description": "Stale base version conflict" } }
            }
        },
        "/docs/{page}/change-requests/{page_change_request}/close": {
            "post": {
                "summary": "Close an open or approved change request without merging",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "page_change_request", "in": "path", "required": true, "schema": { "type": "integer" } },
                    idem
                ],
                "responses": { "200": { "description": "Change request closed" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/{page}/sections": {
            "post": {
                "summary": "Update or propose a markdown section patch on a docs page (routes to a change request when HITL governance applies)",
                "tags": ["Docs"],
                "parameters": [
                    { "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } },
                    idem.clone()
                ],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["heading", "content_markdown"],
                                "properties": {
                                    "heading": { "type": "string" },
                                    "content_markdown": { "type": "string" },
                                    "create_if_missing": { "type": "boolean" },
                                    "agent_run_id": { "type": ["integer", "null"] },
                                    "correlation_id": { "type": ["string", "null"] }
                                }
                            }
                        }
                    }
                },
                "responses": {
                    "200": { "description": "Section updated directly" },
                    "202": { "description": "Section update queued as a change request for approval" },
                    "403": { "description": "Forbidden" },
                    "404": { "description": "Page or target heading not found" },
                    "409": { "description": "Ambiguous heading or page conflict" },
                    "422": { "description": "Validation error" }
                }
            }
        },
        "/docs/ai/ask": {
            "post": {
                "summary": "Ask a grounded AI question across accessible docs pages",
                "tags": ["Docs"],
                "parameters": [idem.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["question"],
                                "properties": {
                                    "question": { "type": "string" },
                                    "space_id": { "type": ["integer", "null"] }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Grounded answer and citations" }, "403": { "description": "Forbidden" }, "422": { "description": "AI not configured or validation error" } }
            }
        },
        "/docs/ai/deflect": {
            "post": {
                "summary": "Suggest accessible docs pages to deflect an issue or support request",
                "tags": ["Docs"],
                "parameters": [idem.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["query"],
                                "properties": {
                                    "query": { "type": "string" },
                                    "project_id": { "type": ["integer", "null"] },
                                    "limit": { "type": ["integer", "null"] }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Suggested knowledge base pages" }, "403": { "description": "Forbidden" } }
            }
        },
        "/docs/{page}/ai/summarize": {
            "post": {
                "summary": "Summarize a docs page using configured AI provider",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "200": { "description": "Page summary" }, "403": { "description": "Forbidden" }, "422": { "description": "AI not configured" } }
            }
        },
        "/docs/{page}/ai/summarize-diff": {
            "post": {
                "summary": "Summarize differences between two versions of a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["from_version_id", "to_version_id"],
                                "properties": {
                                    "from_version_id": { "type": "integer" },
                                    "to_version_id": { "type": "integer" }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Version diff summary" }, "403": { "description": "Forbidden" }, "422": { "description": "AI not configured or validation error" } }
            }
        },
        "/docs/{page}/ai/context-pack": {
            "post": {
                "summary": "Extract a Project Memory Context Pack from a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "required": ["project_id"],
                                "properties": {
                                    "project_id": { "type": "integer" },
                                    "category": { "type": "string", "enum": ["domain_facts", "runbook", "architecture", "conventions"] }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Saved Project Memory Context Pack" }, "403": { "description": "Forbidden" }, "422": { "description": "AI not configured or validation error" } }
            }
        }
    });
    for chunk in [approval_flows, docs_approval_change_paths(), extra, extra_more] {
        if let (Some(dst), Some(src)) = (base.as_object_mut(), chunk.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
    base
}

/// Changes to an open approval request.
fn docs_approval_change_paths() -> Value {
    json!({
        "/docs/{page}/approvals/approvers": {
            "patch": {
                "summary": "Add or remove reviewers of the open approval request of a docs page, or change its due date",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "requestBody": { "content": { "application/json": { "schema": { "type": "object", "properties": {
                    "add": { "type": "array", "items": { "type": "integer" } },
                    "remove": { "type": "array", "items": { "type": "integer" } },
                    "stage_order": { "type": "integer", "description": "Step to change; defaults to the current step" },
                    "due_at": { "type": ["string", "null"], "format": "date-time", "description": "New due date, or null for none; left out, the date stays. Reviewers get a reminder for the new date" },
                    "approval_id": { "type": "integer", "description": "The request being changed; refused with 409 when it is no longer the open one" }
                } } } } },
                "responses": { "200": { "description": "Request changed" }, "403": { "description": "Forbidden" }, "409": { "description": "Another request is open" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/move": {
            "post": {
                "summary": "Move a docs page across spaces, projects, parents, or sibling positions",
                "description": "Moving to another space cancels the open approval requests of the page and its subpages, and approvals given in the old space no longer count.",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, { "$ref": "#/components/parameters/IdempotencyKey" }],
                "requestBody": {
                    "required": true,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "properties": {
                                    "space_id": { "type": ["integer", "null"] },
                                    "space_key": { "type": ["string", "null"], "maxLength": 32 },
                                    "scope": { "type": ["string", "null"], "enum": ["workspace", "project"] },
                                    "project_id": { "type": ["integer", "null"] },
                                    "parent_id": { "type": ["integer", "null"] },
                                    "before_page_id": { "type": ["integer", "null"] },
                                    "after_page_id": { "type": ["integer", "null"] },
                                    "confirm_public_links": { "type": "boolean", "default": false, "description": "Accept that working public links go along out of a space that requires approval" }
                                }
                            }
                        }
                    }
                },
                "responses": { "200": { "description": "Page moved" }, "403": { "description": "Forbidden" }, "404": { "description": "Not found" }, "409": { "description": "Public links would leave a space that requires approval; send `confirm_public_links: true` to go ahead" }, "422": { "description": "Validation error" } }
            }
        },
        "/docs/{page}/approvals/hand-over": {
            "post": {
                "summary": "Pass your own unanswered review of a docs page to someone else",
                "description": "The step keeps its number of reviewers. The new reviewer must be able to view the page, must not review the step already, and cannot be the person who sent the request.",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "requestBody": { "required": true, "content": { "application/json": { "schema": { "type": "object", "required": ["approval_id", "user_id"], "properties": {
                    "approval_id": { "type": "integer", "description": "The request you are looking at; refused with 409 when it is no longer the open one" },
                    "user_id": { "type": "integer", "description": "Who takes over" },
                    "stage_order": { "type": "integer", "description": "The step to pass on, current or later; defaults to the current step" },
                    "comment": { "type": ["string", "null"], "maxLength": 2000 }
                } } } } },
                "responses": { "200": { "description": "Review handed over" }, "403": { "description": "You are not a reviewer of this step" }, "409": { "description": "The request is no longer open, the step is over, or you have already answered" }, "422": { "description": "This person cannot take over" } }
            }
        }
    })
}

fn docs_version_paths() -> Value {
    let idem = json!({ "$ref": "#/components/parameters/IdempotencyKey" });
    json!({
        "/docs/{page}/versions": {
            "get": {
                "summary": "List version history snapshots for a docs page",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Page versions list" } }
            },
            "post": {
                "summary": "Publish the page as it stands as a (optionally named) version",
                "description": "In a space that requires approval before publishing, only content covered by an approval still in force can be published. Otherwise send the page for approval with `publish`.",
                "tags": ["Docs"],
                "parameters": [{ "name": "page", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "requestBody": {
                    "required": false,
                    "content": {
                        "application/json": {
                            "schema": {
                                "type": "object",
                                "properties": {
                                    "version_name": { "type": ["string", "null"], "maxLength": 160 },
                                    "version_note": { "type": ["string", "null"], "maxLength": 2000 }
                                }
                            }
                        }
                    }
                },
                "responses": { "201": { "description": "Snapshot created" }, "409": { "description": "The space requires approval first; the body carries approval_required: true" }, "422": { "description": "Validation error" } }
            }
        }
    })
}

fn goals_forms_calendar_paths() -> Value {
    let idem = json!({ "$ref": "#/components/parameters/IdempotencyKey" });
    json!({
        "/goals": {
            "get": {
                "summary": "List visible goals/OKRs in active organization",
                "tags": ["Goals"],
                "parameters": [
                    { "name": "timeframe", "in": "query", "schema": { "type": "string" } },
                    { "name": "level", "in": "query", "schema": { "type": "string" } },
                    { "name": "status", "in": "query", "schema": { "type": "string" } },
                    { "name": "project_id", "in": "query", "schema": { "type": "integer" } },
                    { "name": "q", "in": "query", "schema": { "type": "string" } }
                ],
                "responses": { "200": { "description": "Goals array" } }
            },
            "post": {
                "summary": "Create a goal/OKR",
                "tags": ["Goals"],
                "parameters": [idem.clone()],
                "responses": { "201": { "description": "Goal created" } }
            }
        },
        "/goals/{goal}": {
            "get": {
                "summary": "Get a goal with key results and linked entities",
                "tags": ["Goals"],
                "parameters": [{ "name": "goal", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Goal details" } }
            },
            "patch": {
                "summary": "Update a goal",
                "tags": ["Goals"],
                "parameters": [{ "name": "goal", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "200": { "description": "Goal updated" } }
            },
            "delete": {
                "summary": "Delete a goal",
                "tags": ["Goals"],
                "parameters": [{ "name": "goal", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Goal deleted" } }
            }
        },
        "/goals/{goal}/recalculate": {
            "post": {
                "summary": "Recalculate goal rollup progress",
                "tags": ["Goals"],
                "parameters": [{ "name": "goal", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Recalculated goal" } }
            }
        },
        "/goals/{goal}/key-results": {
            "get": {
                "summary": "List key results for a goal",
                "tags": ["Goals"],
                "parameters": [{ "name": "goal", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Key results array" } }
            },
            "post": {
                "summary": "Add a key result to a goal",
                "tags": ["Goals"],
                "parameters": [{ "name": "goal", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "201": { "description": "Key result created" } }
            }
        },
        "/goals/{goal}/key-results/{key_result}": {
            "patch": {
                "summary": "Update a key result",
                "tags": ["Goals"],
                "parameters": [
                    { "name": "goal", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "key_result", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Key result updated" } }
            },
            "delete": {
                "summary": "Delete a key result",
                "tags": ["Goals"],
                "parameters": [
                    { "name": "goal", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "key_result", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Key result deleted" } }
            }
        },
        "/projects/{project}/forms": {
            "get": {
                "summary": "List project intake forms and recent submissions",
                "tags": ["Forms"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Project forms and submissions" } }
            },
            "post": {
                "summary": "Create a project intake form",
                "tags": ["Forms"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "201": { "description": "Form created" } }
            }
        },
        "/projects/{project}/forms/{project_form}": {
            "patch": {
                "summary": "Update a project intake form",
                "tags": ["Forms"],
                "parameters": [
                    { "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "project_form", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Form updated" } }
            },
            "delete": {
                "summary": "Delete a project intake form",
                "tags": ["Forms"],
                "parameters": [
                    { "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "project_form", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Form deleted" } }
            }
        },
        "/projects/{project}/forms/{project_form}/submit": {
            "post": {
                "summary": "Submit an internal project intake form to create an issue",
                "tags": ["Forms"],
                "parameters": [
                    { "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "project_form", "in": "path", "required": true, "schema": { "type": "integer" } },
                    idem
                ],
                "responses": { "201": { "description": "Issue created from form submission" } }
            }
        },
        "/projects/{project}/calendar": {
            "get": {
                "summary": "Get project calendar issues, sprints, and releases for a date window",
                "tags": ["Calendar"],
                "parameters": [
                    { "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "view", "in": "query", "schema": { "type": "string", "enum": ["month", "week"] } },
                    { "name": "date", "in": "query", "schema": { "type": "string", "format": "date" } }
                ],
                "responses": { "200": { "description": "Calendar payload" } }
            }
        }
    })
}

fn planning_and_workspace_paths() -> Value {
    let idem = json!({ "$ref": "#/components/parameters/IdempotencyKey" });
    json!({
        "/projects/{project}/timeline": {
            "get": {
                "summary": "Get project timeline tasks, blocking dependencies, releases, and baselines",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Timeline schedule payload" } }
            }
        },
        "/projects/{project}/plans": {
            "get": {
                "summary": "List visible portfolio plans for a project",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Portfolio plans list" } }
            },
            "post": {
                "summary": "Create a portfolio plan or attach this project to an existing plan",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "201": { "description": "Portfolio plan created or updated" } }
            }
        },
        "/projects/{project}/plans/{portfolio_plan}": {
            "get": {
                "summary": "Get a cross-project portfolio plan timeline",
                "tags": ["Planning"],
                "parameters": [
                    { "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "portfolio_plan", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Portfolio plan timeline payload" } }
            },
            "patch": {
                "summary": "Update portfolio plan sharing and filters",
                "tags": ["Planning"],
                "parameters": [
                    { "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "portfolio_plan", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Portfolio plan updated" } }
            },
            "delete": {
                "summary": "Delete a portfolio plan",
                "tags": ["Planning"],
                "parameters": [
                    { "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } },
                    { "name": "portfolio_plan", "in": "path", "required": true, "schema": { "type": "integer" } }
                ],
                "responses": { "200": { "description": "Portfolio plan deleted" } }
            }
        },
        "/projects/{project}/baselines": {
            "get": {
                "summary": "List captured schedule baselines (filtered by issue security)",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Schedule baselines array" } }
            },
            "post": {
                "summary": "Capture or overwrite a schedule baseline slot (0-10)",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "201": { "description": "Baseline captured" } }
            }
        },
        "/projects/{project}/capacity": {
            "get": {
                "summary": "Get project resource capacity roster, rates, tasks, and sprints",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Capacity payload" } }
            }
        },
        "/projects/{project}/capacity/rates": {
            "post": {
                "summary": "Upsert a member or team capacity rate",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "201": { "description": "Capacity rate saved" } }
            }
        },
        "/projects/{project}/schedule/what-if": {
            "post": {
                "summary": "Compare a baseline schedule document against a candidate what-if scenario",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "What-if schedule delta report" } }
            }
        },
        "/projects/{project}/schedule/explain-date": {
            "post": {
                "summary": "Explain the scheduling constraints driving a task's dates",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Date explanation details" } }
            }
        },
        "/projects/{project}/schedule/preview": {
            "post": {
                "summary": "Run stateless scheduling operations (schedule, what_if, level_resources, explain_date)",
                "tags": ["Planning"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Schedule calculation result" } }
            }
        },
        "/projects/{project}/sprints": {
            "get": {
                "summary": "List sprints for a project",
                "tags": ["Agile"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Sprints list" } }
            },
            "post": {
                "summary": "Create a sprint",
                "tags": ["Agile"],
                "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }, idem.clone()],
                "responses": { "201": { "description": "Sprint created" } }
            }
        },
        "/boards/{board}": {
            "get": {
                "summary": "Get board columns, swimlanes, and quick filters",
                "tags": ["Agile"],
                "parameters": [{ "name": "board", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Board payload" } }
            }
        },
        "/filters": {
            "get": { "summary": "List visible saved filters", "tags": ["Filters"], "responses": { "200": { "description": "Filters list" } } },
            "post": { "summary": "Create a saved filter", "tags": ["Filters"], "parameters": [idem.clone()], "responses": { "201": { "description": "Filter created" } } }
        },
        "/dashboards": {
            "get": { "summary": "List visible dashboards", "tags": ["Dashboards"], "responses": { "200": { "description": "Dashboards list" } } },
            "post": { "summary": "Create a dashboard", "tags": ["Dashboards"], "parameters": [idem.clone()], "responses": { "201": { "description": "Dashboard created" } } }
        },
        "/webhooks": {
            "get": { "summary": "List outbound webhooks", "tags": ["Webhooks"], "responses": { "200": { "description": "Webhooks list" } } },
            "post": { "summary": "Create an outbound webhook", "tags": ["Webhooks"], "parameters": [idem], "responses": { "201": { "description": "Webhook created" } } }
        },
        "/webhooks/{webhook}": {
            "delete": {
                "summary": "Delete an outbound webhook",
                "tags": ["Webhooks"],
                "parameters": [{ "name": "webhook", "in": "path", "required": true, "schema": { "type": "integer" } }],
                "responses": { "200": { "description": "Webhook deleted" } }
            }
        },
        "/automation/webhooks/{token}": {
            "post": {
                "summary": "Trigger incoming webhook automation rule",
                "tags": ["Automation"],
                "security": [],
                "parameters": [{ "name": "token", "in": "path", "required": true, "schema": { "type": "string" } }],
                "responses": { "202": { "description": "Automation run queued" }, "429": { "description": "Rate limit exceeded" } }
            }
        }
    })
}

pub fn build_openapi_spec(server_url: &str) -> Value {
    let base = server_url.trim_end_matches('/');
    let mut paths = Map::new();
    insert_paths(&mut paths, core_and_issue_paths());
    insert_paths(&mut paths, agent_event_paths());
    insert_paths(
        &mut paths,
        json!({
            "/system/apps/dev":{"post":{
                "summary":"Replace a local, org-scoped unsigned development build",
                "description":"Explicit system:apps PAT of a System Admin only. Debug and local/testing, runtime and system opt-in required. Reset affects the named development schema only.",
                "requestBody":{"required":true,"content":{"application/json":{"schema":{
                    "type":"object","additionalProperties":false,"required":["organization_id","cpk","version","reset_data"],
                    "properties":{"organization_id":{"type":"integer","minimum":1},"version":{"type":"string"},
                    "cpk":{"type":"string","contentEncoding":"base64"},"reset_data":{"type":"boolean"}}}}}},
                "responses":{"200":{"description":"Development digest and version; no release or automatic installation"},"403":{"description":"Disabled or forbidden"},"409":{"description":"Stale build or migration mismatch"}}
            }},
            "/system/apps/dev/forget":{"post":{
                "summary":"Forget one noninstalled dev archive by exact digest; retain dev data",
                "description":"Explicit system:apps PAT of a System Admin on a debug local/testing server only.",
                "requestBody":{"required":true,"content":{"application/json":{"schema":{
                    "type":"object","additionalProperties":false,"required":["organization_id","app","digest"],"properties":{
                        "organization_id":{"type":"integer","minimum":1},"app":{"type":"string"},"digest":{"type":"string","pattern":"^sha256:[0-9a-f]{64}$"}}}}}},
                "responses":{"200":{"description":"Noninstalled dev archive forgotten"},"409":{"description":"Already installed or unknown digest"}}
            }},
            "/system/apps/publish":{"post":{
                "summary":"Submit a signed CPK1 for private review",
                "description":"Explicit system:apps PAT of a System Admin only. Does not approve, deploy, install or distribute.",
                "requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"object","additionalProperties":false,"required":["cpk"],"properties":{"cpk":{"type":"string","contentEncoding":"base64"}}}}}},
                "responses":{"200":{"description":"Digest, scanner state and review URL"},"403":{"description":"Forbidden"},"422":{"description":"Invalid package"}}
            }}
        }),
    );
    #[cfg(feature = "agent-runtime")]
    insert_paths(&mut paths, agent_run_paths());
    insert_paths(&mut paths, issue_extras_paths());
    insert_paths(&mut paths, docs_paths());
    insert_paths(&mut paths, docs_version_paths());
    insert_paths(&mut paths, goals_forms_calendar_paths());
    insert_paths(&mut paths, planning_and_workspace_paths());
    insert_operations(&mut paths);

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Compasify REST API v1",
            "version": "1.1.0",
            "description": "Multi-tenant project management, JQL search, agile boards, native docs, goals/OKRs, intake forms, calendar, portfolio planning & scheduling, automation, and webhook REST API for Compasify."
        },
        "servers": [
            { "url": format!("{base}/api/v1"), "description": "Compasify API v1" }
        ],
        "security": [
            { "bearerAuth": [] }
        ],
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "bearerFormat": "Personal API Token, sponsored Agent Token or OAuth 2.0 Access Token",
                    "description": "Sponsored agent tokens are bound to a single project and a separate actor. Only identity, project, issue, document and memory reads and advisory leases and memory proposals are supported. Ordinary issue mutations are denied for agent tokens."
                }
            },
            "parameters": {
                "IdempotencyKey": {
                    "name": "Idempotency-Key",
                    "in": "header",
                    "required": false,
                    "description": "Optional unique key (1-128 printable chars) enabling safe replay of mutating POST/PATCH requests. Reusing a key with a different payload returns 409 Conflict.",
                    "schema": { "type": "string", "minLength": 1, "maxLength": 128 }
                },
                "CorrelationId": {
                    "name": "X-Correlation-Id",
                    "in": "header",
                    "required": false,
                    "description": "Optional correlation identifier propagated across audit logs, automation runs, and event provenance.",
                    "schema": { "type": "string", "maxLength": 128 }
                }
            },
            "headers": {
                "X-RateLimit-Limit": { "description": "Maximum requests allowed in the current window", "schema": { "type": "integer" } },
                "X-RateLimit-Remaining": { "description": "Remaining requests in the current window", "schema": { "type": "integer" } },
                "Retry-After": { "description": "Seconds until the caller may retry after a 429 response", "schema": { "type": "integer" } },
                "Idempotency-Replayed": { "description": "Set to 'true' when the response was replayed from an idempotency record", "schema": { "type": "string", "enum": ["true", "false"] } },
                "X-Correlation-Id": { "description": "Correlation ID attached to this request", "schema": { "type": "string" } }
            },
            "schemas": {
                "Error": { "type": "object", "properties": { "message": { "type": "string" } } },
                "Project": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "organization_id": { "type": "integer" },
                        "key": { "type": "string" },
                        "name": { "type": "string" },
                        "description": { "type": ["string", "null"] },
                        "template": { "type": "string", "enum": ["scrum", "kanban"] }
                    }
                },
                "Issue": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "key": { "type": "string" },
                        "summary": { "type": "string" },
                        "status_id": { "type": "integer" },
                        "priority_id": { "type": "integer" },
                        "issue_type_id": { "type": "integer" },
                        "assignee_id": { "type": ["integer", "null"] },
                        "story_points": { "type": ["number", "null"] }
                    }
                },
                "PageProperties": {
                    "type": "object",
                    "properties": {
                        "summary": { "type": ["string", "null"], "maxLength": 1000 },
                        "owner": { "type": ["string", "null"], "maxLength": 160 },
                        "custom": {
                            "type": "object",
                            "maxProperties": 20,
                            "additionalProperties": { "type": "string", "maxLength": 500 }
                        }
                    }
                },
                "Page": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "space_id": { "type": ["integer", "null"] },
                        "title": { "type": "string" },
                        "scope": { "type": "string", "enum": ["workspace", "project"] },
                        "content_type": { "type": "string", "enum": ["page", "blog_post"] },
                        "access": { "type": "string", "enum": ["public", "private"] },
                        "approval_status": { "type": "string", "enum": ["draft", "in_review", "approved", "changes_requested"] },
                        "verification_status": { "type": "string", "enum": ["unverified", "verified", "needs_review"] },
                        "content_version": { "type": "integer" },
                        "content_json": { "type": "object" },
                        "properties": { "$ref": "#/components/schemas/PageProperties" }
                    }
                },
                "PageSpace": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "key": { "type": "string" },
                        "name": { "type": "string" },
                        "kind": { "type": "string", "enum": ["workspace", "project", "team", "personal"] },
                        "is_default": { "type": "boolean" },
                        "home_page_id": { "type": ["integer", "null"] },
                        "project_id": { "type": ["integer", "null"] }
                    }
                },
                "PageShare": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "subject_type": { "type": "string", "enum": ["user", "group", "project_role"] },
                        "subject_id": { "type": "integer" },
                        "role": { "type": "string", "enum": ["viewer", "editor"] },
                        "label": { "type": ["string", "null"] }
                    }
                },
                "PageLabel": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "organization_id": { "type": "integer" },
                        "name": { "type": "string" },
                        "color": { "type": "string" }
                    }
                },
                "PageAsset": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "page_id": { "type": "integer" },
                        "filename": { "type": "string" },
                        "mime_type": { "type": "string" },
                        "size_bytes": { "type": "integer" },
                        "kind": { "type": "string", "enum": ["image", "video", "file"] },
                        "url": { "type": "string" },
                        "download_url": { "type": "string" }
                    }
                },
                "PageTemplate": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "organization_id": { "type": ["integer", "null"] },
                        "space_id": { "type": ["integer", "null"] },
                        "project_id": { "type": ["integer", "null"] },
                        "slug": { "type": "string" },
                        "name": { "type": "string" },
                        "description": { "type": ["string", "null"] },
                        "category": { "type": "string" },
                        "icon_emoji": { "type": ["string", "null"] },
                        "cover_color": { "type": ["string", "null"] },
                        "content_json": { "type": "object" },
                        "variables_schema": { "type": "array", "items": { "type": "object" } },
                        "is_system": { "type": "boolean" },
                        "can_delete": { "type": "boolean" }
                    }
                },
                "PageChangeRequest": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "page_id": { "type": "integer" },
                        "space_id": { "type": "integer" },
                        "title": { "type": "string" },
                        "description": { "type": ["string", "null"] },
                        "status": { "type": "string", "enum": ["open", "approved", "merged", "closed"] },
                        "base_content_version": { "type": "integer" },
                        "stale_base": { "type": "boolean" },
                        "draft_title": { "type": "string" },
                        "draft_version": { "type": "integer" },
                        "draft_content_json": { "type": "object" }
                    }
                },
                "Goal": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "title": { "type": "string" },
                        "timeframe": { "type": "string" },
                        "level": { "type": "string", "enum": ["organization", "portfolio", "quarterly", "project"] },
                        "status": { "type": "string", "enum": ["on_track", "at_risk", "behind", "completed", "paused"] },
                        "progress_percent": { "type": "number" }
                    }
                },
                "KeyResult": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "goal_id": { "type": "integer" },
                        "title": { "type": "string" },
                        "metric_type": { "type": "string" },
                        "start_value": { "type": "number" },
                        "target_value": { "type": "number" },
                        "current_value": { "type": "number" },
                        "progress_percent": { "type": "number" }
                    }
                },
                "ProjectForm": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "project_id": { "type": "integer" },
                        "title": { "type": "string" },
                        "issue_type_id": { "type": "integer" },
                        "internal_enabled": { "type": "boolean" },
                        "public_enabled": { "type": "boolean" },
                        "is_active": { "type": "boolean" }
                    }
                },
                "PortfolioPlan": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "name": { "type": "string" },
                        "shared": { "type": "boolean" },
                        "project_ids": { "type": "array", "items": { "type": "integer" } }
                    }
                },
                "Webhook": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "name": { "type": "string" },
                        "url": { "type": "string", "format": "uri" },
                        "events": { "type": "array", "items": { "type": "string" } },
                        "is_active": { "type": "boolean" }
                    }
                }
            }
        },
        "paths": Value::Object(paths)
    })
}
