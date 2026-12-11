use async_trait::async_trait;
use integration_sdk::{
    AutomationActionDescriptor, AutomationActionResult, CreateWikiPageInput, HealthStatus, IntegrationPlugin,
    PluginCategory, PluginContext, PluginDescriptor, PluginHealthState, RemoteIssueLinkInput, SdkError, SdkResult,
    UiExtensionSlotDescriptor, UiExtensionSlotKind, UiSlotItem, UiSlotPayload, UiSlotTarget, WikiPage, WikiPageSummary,
    WikiProvider,
};
use serde_json::{Value, json};

use crate::client::ConfluenceClient;

pub const CONFLUENCE_PLUGIN_ID: &str = "confluence-wiki";
pub const SLOT_CONFLUENCE_ISSUE_PANEL: &str = "confluence-issue-panel";
pub const SLOT_CONFLUENCE_CREATE_PAGE: &str = "confluence-create-page";
pub const SLOT_CONFLUENCE_PROJECT_TAB: &str = "confluence-project-tab";
pub const ACTION_CREATE_CONFLUENCE_PAGE: &str = "create_confluence_page";
pub const ACTION_CREATE_WIKI_PAGE_LEGACY: &str = "create_wiki_page";

/// Compasify Confluence Data Center & Cloud integration plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConfluencePlugin {
    client: ConfluenceClient,
}

impl ConfluencePlugin {
    /// Creates a new `ConfluencePlugin`.
    pub fn new() -> Self {
        Self {
            client: ConfluenceClient::new(),
        }
    }

    /// Returns a reference to the underlying [`ConfluenceClient`].
    pub fn client(&self) -> &ConfluenceClient {
        &self.client
    }
}

#[async_trait]
impl IntegrationPlugin for ConfluencePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor {
            id: CONFLUENCE_PLUGIN_ID.to_owned(),
            name: "Confluence / Wiki Pages".to_owned(),
            category: PluginCategory::Wiki,
            version: "2.0.0".to_owned(),
            description: "Link Confluence Data Center / Cloud pages, create sprint retro & release notes pages, and import docs into Compasify.".to_owned(),
            supports_org_scope: true,
            supports_project_scope: true,
            config_schema: json!({
                "type": "object",
                "required": ["base_url"],
                "properties": {
                    "base_url": { "type": "string", "title": "Confluence Base URL" },
                    "auth_mode": { "type": "string", "enum": ["pat_bearer", "basic_auth", "pat", "basic"], "default": "pat_bearer" },
                    "username": { "type": ["string", "null"], "title": "Username (for Basic Auth)" },
                    "default_space_key": { "type": ["string", "null"], "title": "Default Space Key" }
                }
            }),
            secret_fields: vec!["api_token".to_owned()],
            ui_slots: vec![
                UiExtensionSlotDescriptor {
                    slot_id: SLOT_CONFLUENCE_ISSUE_PANEL.to_owned(),
                    plugin_id: CONFLUENCE_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::IssueDetailPanel,
                    title: "Wiki Pages".to_owned(),
                    icon: "book-open".to_owned(),
                    order: 20,
                    requires_project_config: false,
                },
                UiExtensionSlotDescriptor {
                    slot_id: SLOT_CONFLUENCE_CREATE_PAGE.to_owned(),
                    plugin_id: CONFLUENCE_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::IssueActionItem,
                    title: "Link Wiki Page".to_owned(),
                    icon: "book-open".to_owned(),
                    order: 20,
                    requires_project_config: false,
                },
                UiExtensionSlotDescriptor {
                    slot_id: SLOT_CONFLUENCE_PROJECT_TAB.to_owned(),
                    plugin_id: CONFLUENCE_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::ProjectSidebarTab,
                    title: "Project Pages".to_owned(),
                    icon: "book-open".to_owned(),
                    order: 30,
                    requires_project_config: false,
                },
            ],
            automation_actions: vec![AutomationActionDescriptor {
                action_id: ACTION_CREATE_CONFLUENCE_PAGE.to_owned(),
                plugin_id: CONFLUENCE_PLUGIN_ID.to_owned(),
                label: "Confluence: Create Page".to_owned(),
                description: "Creates a Confluence page using Markdown converted to Confluence Storage XHTML.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "required": ["space_key", "title"],
                    "properties": {
                        "space_key": { "type": "string", "title": "Space Key" },
                        "title": { "type": "string", "title": "Page Title" },
                        "parent_id": { "type": ["string", "null"], "title": "Parent Page ID" },
                        "content_markdown": { "type": "string", "title": "Markdown Content" }
                    }
                }),
            }],
        }
    }

    async fn health_check(&self, ctx: &PluginContext) -> SdkResult<HealthStatus> {
        let report = self.client.test_connection(ctx).await?;
        let state = if report.reachable && report.authenticated {
            PluginHealthState::Healthy
        } else if report.reachable {
            PluginHealthState::Degraded
        } else {
            PluginHealthState::Unhealthy
        };
        Ok(HealthStatus::new(state, Some(report.message), Some(report.latency_ms)))
    }

    async fn render_ui_slot(
        &self,
        ctx: &PluginContext,
        slot_id: &str,
        target: UiSlotTarget,
    ) -> SdkResult<Option<UiSlotPayload>> {
        let base_url = ctx
            .config
            .get("base_url")
            .and_then(Value::as_str)
            .map(|s| s.trim().trim_end_matches('/').to_owned())
            .filter(|s| !s.is_empty());
        let space_key = ctx
            .config
            .get("default_space_key")
            .or_else(|| ctx.config.get("space_key"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("ENG");

        match (slot_id, target) {
            (SLOT_CONFLUENCE_ISSUE_PANEL, UiSlotTarget::Issue { issue_key, .. }) => {
                let items = base_url
                    .as_ref()
                    .map(|url| {
                        vec![UiSlotItem {
                            id: format!("wiki-{issue_key}"),
                            label: format!("{space_key} Specs for {issue_key}"),
                            sublabel: Some("Confluence documentation space".to_owned()),
                            url: Some(format!("{url}/display/{space_key}")),
                            badge: Some(space_key.to_owned()),
                            badge_variant: Some("outline".to_owned()),
                        }]
                    })
                    .unwrap_or_default();

                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: CONFLUENCE_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::IssueDetailPanel,
                    title: "Wiki Pages".to_owned(),
                    icon: "book-open".to_owned(),
                    badge: Some(items.len().to_string()),
                    items,
                    action_url: base_url.as_ref().map(|u| format!("{u}/display/{space_key}")),
                    empty_message: Some("Configure Confluence Base URL to view linked documentation.".to_owned()),
                    metadata: json!({ "space_key": space_key, "issue_key": issue_key }),
                }))
            }
            (SLOT_CONFLUENCE_CREATE_PAGE, UiSlotTarget::Issue { issue_key, .. }) => Ok(Some(UiSlotPayload {
                slot_id: slot_id.to_owned(),
                plugin_id: CONFLUENCE_PLUGIN_ID.to_owned(),
                kind: UiExtensionSlotKind::IssueActionItem,
                title: "Link Wiki Page".to_owned(),
                icon: "book-open".to_owned(),
                badge: Some(space_key.to_owned()),
                items: vec![],
                action_url: base_url
                    .as_ref()
                    .map(|u| format!("{u}/display/{space_key}?issue={issue_key}")),
                empty_message: None,
                metadata: json!({ "space_key": space_key }),
            })),
            (
                SLOT_CONFLUENCE_PROJECT_TAB,
                UiSlotTarget::Project {
                    project_id,
                    project_key,
                },
            ) => {
                let items = base_url
                    .as_ref()
                    .map(|url| {
                        vec![UiSlotItem {
                            id: format!("wiki-space-{project_key}"),
                            label: format!("Space {space_key}"),
                            sublabel: Some(format!("Linked to project {project_key}")),
                            url: Some(format!("{url}/display/{space_key}")),
                            badge: Some("confluence".to_owned()),
                            badge_variant: Some("secondary".to_owned()),
                        }]
                    })
                    .unwrap_or_default();
                Ok(Some(UiSlotPayload {
                    slot_id: slot_id.to_owned(),
                    plugin_id: CONFLUENCE_PLUGIN_ID.to_owned(),
                    kind: UiExtensionSlotKind::ProjectSidebarTab,
                    title: "Project Pages".to_owned(),
                    icon: "book-open".to_owned(),
                    badge: Some(items.len().to_string()),
                    items,
                    action_url: Some(format!("/projects/{project_id}/confluence")),
                    empty_message: Some("Configure Confluence Base URL in plugin settings.".to_owned()),
                    metadata: json!({ "space_key": space_key }),
                }))
            }
            _ => Ok(None),
        }
    }

    async fn execute_automation_action(
        &self,
        ctx: &PluginContext,
        action_id: &str,
        payload: Value,
    ) -> SdkResult<AutomationActionResult> {
        if !matches!(
            action_id,
            ACTION_CREATE_CONFLUENCE_PAGE | ACTION_CREATE_WIKI_PAGE_LEGACY
        ) {
            return Err(SdkError::UnsupportedAction {
                plugin_id: CONFLUENCE_PLUGIN_ID.to_owned(),
                action_id: action_id.to_owned(),
            });
        }

        let space_key = payload
            .get("space_key")
            .and_then(Value::as_str)
            .or_else(|| ctx.config.get("default_space_key").and_then(Value::as_str))
            .or_else(|| ctx.config.get("space_key").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| SdkError::InvalidConfig("space_key is required for Confluence page creation".to_owned()))?
            .to_owned();

        let title = payload
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Automated Documentation Page")
            .to_owned();

        let parent_id = payload
            .get("parent_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let content_markdown = payload
            .get("content_markdown")
            .or_else(|| payload.get("content"))
            .or_else(|| payload.get("body"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        let page = self
            .client
            .create_page(
                ctx,
                CreateWikiPageInput {
                    space_key,
                    parent_id,
                    title,
                    content_markdown,
                },
            )
            .await?;

        Ok(AutomationActionResult {
            status: "success".to_owned(),
            detail: format!("Created Confluence page '{}' (id {})", page.title, page.id),
            output: serde_json::to_value(&page)
                .map_err(|err| SdkError::Transport(format!("failed to serialize created page: {err}")))?,
        })
    }
}

#[async_trait]
impl WikiProvider for ConfluencePlugin {
    async fn search_pages(&self, ctx: &PluginContext, query: &str, limit: usize) -> SdkResult<Vec<WikiPageSummary>> {
        self.client.search_cql(ctx, query, limit).await
    }

    async fn get_page(&self, ctx: &PluginContext, page_id: &str) -> SdkResult<WikiPage> {
        self.client.get_page(ctx, page_id).await
    }

    async fn create_page(&self, ctx: &PluginContext, input: CreateWikiPageInput) -> SdkResult<WikiPage> {
        self.client.create_page(ctx, input).await
    }

    async fn add_remote_issue_link(&self, ctx: &PluginContext, input: RemoteIssueLinkInput) -> SdkResult<()> {
        self.client.add_remote_issue_link(ctx, input).await
    }
}
