use std::collections::HashSet;

use laravel::auth::Access;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::listeners::automation_triggers::{
    dispatch_docs_outbound_webhook_for_page, dispatch_single_automation_rule, valid_trigger_config,
};
use crate::models::{
    AutomationRule, AutomationRuleRun, Page, PageLabel, PageLabelAssignment, PagePolicy, PageSpace, ProjectPage,
};
use crate::services::docs_automation::resolve_page_project_id;
use crate::support::provenance::{self, ActorType};

pub const DEFAULT_STALE_DAYS: i64 = 90;
pub const DEFAULT_STALE_COOLDOWN_DAYS: i64 = 7;

pub async fn evaluate_stale_page_rules() -> laravel::Result<usize> {
    let now_ts: Timestamp = laravel::now().into();
    let now_secs = now_ts.as_second();

    let rules = AutomationRule::query()
        .filter(
            AutomationRule::trigger_type.eq("page.stale")
                & AutomationRule::is_enabled.eq(true)
                & AutomationRule::organization_id
                    .is_not_in(compasify_core::services::organization_lifecycle::disabled_ids().await?),
        )
        .with(AutomationRule::actor)
        .order_by(AutomationRule::id.asc())
        .get()
        .await?;

    let mut dispatched = 0_usize;

    for rule in rules {
        if !valid_trigger_config(&rule.trigger_type, &rule.trigger_config) {
            continue;
        }

        let days = rule
            .trigger_config
            .get("days")
            .and_then(Value::as_i64)
            .unwrap_or(DEFAULT_STALE_DAYS)
            .clamp(1, 3650);
        let cooldown_days = rule
            .trigger_config
            .get("cooldown_days")
            .and_then(Value::as_i64)
            .unwrap_or(DEFAULT_STALE_COOLDOWN_DAYS)
            .clamp(1, 365);
        let filter_space_id = rule
            .trigger_config
            .get("space_id")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0);

        let stale_cutoff = Timestamp::from_second(now_secs - days * 86_400).unwrap_or(now_ts);
        let cooldown_cutoff = Timestamp::from_second(now_secs - cooldown_days * 86_400).unwrap_or(now_ts);

        let target_attach_labels = collect_attach_label_targets(&rule.rule_tree);
        let mut last_id = 0_u64;

        loop {
            let mut query = Page::query()
                .filter(
                    Page::organization_id.eq(rule.organization_id)
                        & Page::deleted_at.is_null()
                        & Page::archived_at.is_null()
                        & Page::updated_at.le(stale_cutoff)
                        & Page::id.gt(last_id),
                )
                .order_by(Page::id.asc())
                .limit(200);

            if let Some(space_id) = filter_space_id {
                query = query.filter(Page::space_id.eq(space_id));
            }

            let pages = query.get().await?;
            if pages.is_empty() {
                break;
            }
            last_id = pages.last().map_or(last_id, |p| p.id);

            for page in pages {
                if let Some(rule_project_id) = rule.project_id {
                    let page_project_id = resolve_page_project_id(&page).await?;
                    if page_project_id != Some(rule_project_id) {
                        continue;
                    }
                }

                if PagePolicy::view(&rule.actor, &page).await? != Access::allow() {
                    continue;
                }

                // Skip if an automation run already fired for this (rule, page) within cooldown
                // AND after the page was last updated.
                let min_started_at = if page.updated_at > cooldown_cutoff {
                    page.updated_at
                } else {
                    cooldown_cutoff
                };
                let already_ran_recently = AutomationRuleRun::query()
                    .filter(
                        AutomationRuleRun::automation_rule_id.eq(rule.id)
                            & AutomationRuleRun::trigger_page_id.eq(page.id)
                            & AutomationRuleRun::started_at.ge(min_started_at),
                    )
                    .exists()
                    .await?;
                if already_ran_recently {
                    continue;
                }

                // Also avoid re-firing if the rule attaches a specific label that is already present.
                if !target_attach_labels.is_empty() && page_already_has_any_label(&page, &target_attach_labels).await? {
                    continue;
                }

                let project_id = resolve_page_project_id(&page).await?;
                let days_since_updated = ((now_secs - page.updated_at.as_second()).max(0)) / 86_400;
                let corr = provenance::generate_correlation_id();
                let payload = json!({
                    "event": "page.stale",
                    "page_id": page.id,
                    "organization_id": page.organization_id,
                    "space_id": page.space_id,
                    "project_id": project_id,
                    "title": page.title,
                    "slug": page.slug,
                    "days_since_updated": days_since_updated,
                    "stale_threshold_days": days,
                    "actor_id": page.owned_by_id,
                    "actor_type": ActorType::Human.as_str(),
                    "correlation_id": corr,
                    "rule_id": rule.id,
                });

                dispatch_single_automation_rule(&rule, None, "page.stale", payload.clone(), 0).await?;
                let _ = dispatch_docs_outbound_webhook_for_page(
                    &page,
                    "page.stale",
                    page.owned_by_id,
                    ActorType::Human,
                    Some(&corr),
                    0,
                    json!({
                        "days_since_updated": days_since_updated,
                        "stale_threshold_days": days,
                    }),
                )
                .await;

                dispatched += 1;
            }
        }
    }

    let _ = (ProjectPage::id, PageSpace::id);
    Ok(dispatched)
}

#[derive(Clone, Debug)]
enum AttachLabelTarget {
    Id(u64),
    Name(String),
}

fn collect_attach_label_targets(rule_tree: &Value) -> Vec<AttachLabelTarget> {
    let mut out = Vec::new();
    walk_nodes_for_attach_label(rule_tree, &mut out);
    out
}

fn walk_nodes_for_attach_label(node: &Value, out: &mut Vec<AttachLabelTarget>) {
    if let Some(arr) = node.as_array() {
        for item in arr {
            walk_nodes_for_attach_label(item, out);
        }
        return;
    }
    let Some(obj) = node.as_object() else {
        return;
    };
    let is_attach_label = obj.get("action_type").and_then(Value::as_str) == Some("attach_label")
        || obj.get("type").and_then(Value::as_str) == Some("attach_label");
    if is_attach_label {
        let config = obj.get("config").or_else(|| obj.get("params")).unwrap_or(node);
        if let Some(lid) = config.get("label_id").and_then(Value::as_u64).filter(|id| *id > 0) {
            out.push(AttachLabelTarget::Id(lid));
        } else if let Some(name) = config
            .get("label_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.push(AttachLabelTarget::Name(name.to_owned()));
        }
    }
    for key in ["actions", "nodes", "then", "else", "children"] {
        if let Some(child) = obj.get(key) {
            walk_nodes_for_attach_label(child, out);
        }
    }
}

async fn page_already_has_any_label(page: &Page, targets: &[AttachLabelTarget]) -> laravel::Result<bool> {
    let assigned_ids: HashSet<u64> = PageLabelAssignment::query()
        .filter(
            PageLabelAssignment::organization_id.eq(page.organization_id) & PageLabelAssignment::page_id.eq(page.id),
        )
        .pluck(PageLabelAssignment::page_label_id)
        .await?
        .into_iter()
        .collect();

    if assigned_ids.is_empty() {
        return Ok(false);
    }

    for target in targets {
        match target {
            AttachLabelTarget::Id(lid) => {
                if assigned_ids.contains(lid) {
                    return Ok(true);
                }
            }
            AttachLabelTarget::Name(name) => {
                let ids: Vec<u64> = assigned_ids.iter().copied().collect();
                let labels = PageLabel::query()
                    .filter(PageLabel::organization_id.eq(page.organization_id) & PageLabel::id.is_in(ids))
                    .get()
                    .await?;
                if labels.into_iter().any(|l| l.name.eq_ignore_ascii_case(name)) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
