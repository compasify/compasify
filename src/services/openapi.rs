use serde_json::{Value, json};

pub fn build_openapi_spec(server_url: &str) -> Value {
    let base = server_url.trim_end_matches('/');
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Compasify REST API v1",
            "version": "1.0.0",
            "description": "Multi-tenant project management, JQL search, agile boards, automation, and webhook REST API for Compasify."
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
                    "bearerFormat": "Personal API Token"
                }
            },
            "schemas": {
                "Error": {
                    "type": "object",
                    "properties": {
                        "message": { "type": "string" }
                    }
                },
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
        "paths": {
            "/me": {
                "get": {
                    "summary": "Get authenticated user and organizations",
                    "tags": ["Identity"],
                    "responses": { "200": { "description": "Current user profile and workspace memberships" } }
                }
            },
            "/projects": {
                "get": {
                    "summary": "List browsable projects in active organization",
                    "tags": ["Projects"],
                    "responses": { "200": { "description": "Array of projects" } }
                },
                "post": {
                    "summary": "Create a new project",
                    "tags": ["Projects"],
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
                    "responses": { "201": { "description": "Project created" } }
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
                    "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                    "responses": { "200": { "description": "Project updated" } }
                },
                "delete": {
                    "summary": "Archive or delete project",
                    "tags": ["Projects"],
                    "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
                    "responses": { "200": { "description": "Project archived" } }
                }
            },
            "/issues/search": {
                "get": {
                    "summary": "Search issues with JQL",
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
                    "responses": { "201": { "description": "Issue created" } }
                }
            },
            "/issues/{key}": {
                "get": {
                    "summary": "Get issue by key (e.g. KAN-1)",
                    "tags": ["Issues"],
                    "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Issue details" }, "404": { "description": "Not found" } }
                },
                "patch": {
                    "summary": "Update issue fields",
                    "tags": ["Issues"],
                    "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Issue updated" } }
                },
                "delete": {
                    "summary": "Delete issue",
                    "tags": ["Issues"],
                    "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Issue deleted" } }
                }
            },
            "/issues/{key}/transitions": {
                "post": {
                    "summary": "Transition issue status",
                    "tags": ["Issues"],
                    "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Issue transitioned" } }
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
                    "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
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
                    "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "201": { "description": "Worklog created" } }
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
                    "parameters": [{ "name": "project", "in": "path", "required": true, "schema": { "type": "integer" } }],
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
                "post": { "summary": "Create a saved filter", "tags": ["Filters"], "responses": { "201": { "description": "Filter created" } } }
            },
            "/dashboards": {
                "get": { "summary": "List visible dashboards", "tags": ["Dashboards"], "responses": { "200": { "description": "Dashboards list" } } },
                "post": { "summary": "Create a dashboard", "tags": ["Dashboards"], "responses": { "201": { "description": "Dashboard created" } } }
            },
            "/webhooks": {
                "get": { "summary": "List outbound webhooks", "tags": ["Webhooks"], "responses": { "200": { "description": "Webhooks list" } } },
                "post": { "summary": "Create an outbound webhook", "tags": ["Webhooks"], "responses": { "201": { "description": "Webhook created" } } }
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
                    "responses": { "202": { "description": "Automation run queued" } }
                }
            }
        }
    })
}
