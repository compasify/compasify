use std::sync::Arc;

use async_trait::async_trait;
use integration_sdk::{
    AutomationActionDescriptor, HealthStatus, IntegrationPlugin, PluginCategory, PluginContext, PluginDescriptor,
    PluginHealthState, PluginRegistry, SdkError, SdkResult, SecretMap, SelfHostedTlsConfig, SsrfPolicy,
    UiExtensionSlotDescriptor, UiExtensionSlotKind, UiSlotTarget,
};
use serde_json::json;

struct StubPlugin {
    descriptor: PluginDescriptor,
}

#[async_trait]
impl IntegrationPlugin for StubPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        self.descriptor.clone()
    }

    async fn health_check(&self, _ctx: &PluginContext) -> SdkResult<HealthStatus> {
        Ok(HealthStatus::new(
            PluginHealthState::Healthy,
            Some("ok".to_owned()),
            Some(4),
        ))
    }
}

fn make_plugin(
    id: &str,
    category: PluginCategory,
    slots: Vec<UiExtensionSlotDescriptor>,
    actions: Vec<AutomationActionDescriptor>,
) -> Arc<dyn IntegrationPlugin> {
    Arc::new(StubPlugin {
        descriptor: PluginDescriptor {
            id: id.to_owned(),
            name: id.to_owned(),
            category,
            version: "1.0.0".to_owned(),
            description: "Test plugin".to_owned(),
            supports_org_scope: true,
            supports_project_scope: false,
            config_schema: json!({"type": "object"}),
            secret_fields: vec!["api_token".to_owned()],
            ui_slots: slots,
            automation_actions: actions,
        },
    })
}

#[tokio::test]
async fn plugin_registry_lists_descriptors_slots_and_actions() {
    let registry = PluginRegistry::new();

    registry.register(make_plugin("ldap-directory", PluginCategory::Identity, vec![], vec![]));
    registry.register(make_plugin(
        "slack-chatops",
        PluginCategory::ChatOps,
        vec![
            UiExtensionSlotDescriptor {
                slot_id: "issue-thread".to_owned(),
                plugin_id: "slack-chatops".to_owned(),
                kind: UiExtensionSlotKind::IssueDetailPanel,
                title: "Slack Thread".to_owned(),
                icon: "message-square".to_owned(),
                order: 20,
                requires_project_config: true,
            },
            UiExtensionSlotDescriptor {
                slot_id: "share-issue".to_owned(),
                plugin_id: "slack-chatops".to_owned(),
                kind: UiExtensionSlotKind::IssueActionItem,
                title: "Share to Slack".to_owned(),
                icon: "send".to_owned(),
                order: 10,
                requires_project_config: false,
            },
        ],
        vec![AutomationActionDescriptor {
            action_id: "send_channel_message".to_owned(),
            plugin_id: "slack-chatops".to_owned(),
            label: "Send Slack Message".to_owned(),
            description: "Posts a message to a Slack channel".to_owned(),
            input_schema: json!({"type": "object"}),
        }],
    ));

    assert!(registry.get("ldap-directory").is_some());
    assert!(registry.get("missing").is_none());

    let all = registry.list_descriptors(None);
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].id, "ldap-directory");
    assert_eq!(all[1].id, "slack-chatops");

    let identity_only = registry.list_descriptors(Some(PluginCategory::Identity));
    assert_eq!(identity_only.len(), 1);
    assert_eq!(identity_only[0].id, "ldap-directory");

    let all_slots = registry.all_ui_slots(None);
    assert_eq!(all_slots.len(), 2);
    assert_eq!(all_slots[0].slot_id, "share-issue");
    assert_eq!(all_slots[1].slot_id, "issue-thread");

    let panels = registry.all_ui_slots(Some(UiExtensionSlotKind::IssueDetailPanel));
    assert_eq!(panels.len(), 1);
    assert_eq!(panels[0].slot_id, "issue-thread");

    let actions = registry.all_automation_actions();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].action_id, "send_channel_message");

    // Verify default trait implementations on StubPlugin.
    let slack = registry.get("slack-chatops").unwrap();
    let ctx = PluginContext {
        organization_id: 1,
        project_id: None,
        config: json!({}),
        secrets: SecretMap::new(),
        ssrf_policy: SsrfPolicy::strict(),
        tls: SelfHostedTlsConfig::default(),
    };

    let health = slack.health_check(&ctx).await.unwrap();
    assert_eq!(health.state, PluginHealthState::Healthy);

    let slot_res = slack
        .render_ui_slot(
            &ctx,
            "issue-thread",
            UiSlotTarget::Issue {
                issue_id: 1,
                issue_key: "JC-1".to_owned(),
                project_id: 1,
                project_key: "JC".to_owned(),
            },
        )
        .await
        .unwrap();
    assert!(slot_res.is_none());

    let action_res = slack.execute_automation_action(&ctx, "unknown", json!({})).await;
    assert!(matches!(action_res, Err(SdkError::UnsupportedAction { .. })));
}
