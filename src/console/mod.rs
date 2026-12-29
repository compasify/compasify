pub use compasify_apps::console::apps;
pub use compasify_automation::console::docs_stale;
mod inspire;

use laravel::schedule::{self, Schedule};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::jobs::{PollMailIngestJob, SendFilterSubscription, SyncDirectoryJob};
use crate::listeners::automation_triggers::{dispatch_single_automation_rule, valid_trigger_config};
use crate::models::{AutomationRule, DirectoryConfig, FilterSubscription, MailIngestConfig};
use crate::services::cql_executor::CqlExecutor;

// `on_one_runner` claims each run in the shared cache, so a second scheduler never repeats it.
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule
        .call(crate::actions::organizations::purge::purge_due)
        .name("purge-deleted-organizations")
        .daily()
        .on_one_runner();
    schedule
        .call(crate::actions::sync::exchange::dispatch_due)
        .name("process-rehearsal-sync-intents")
        .every_minute()
        .on_one_runner();
    schedule
        .call(crate::actions::sync::redmine::dispatch_due)
        .name("process-redmine-inventories")
        .every_minute()
        .on_one_runner();
    #[cfg(feature = "agent-runtime")]
    schedule
        .call(crate::services::agent_runner::tick)
        .name("agent-runner-deliveries")
        .every_minute()
        .on_one_runner();

    schedule
        .call(prune_agent_deliveries)
        .name("prune-agent-deliveries")
        .every_minute()
        .on_one_runner();
    schedule
        .call(process_filter_subscriptions)
        .name("process-filter-subscriptions")
        .every_five_minutes()
        .on_one_runner();
    schedule
        .call(process_scheduled_automations)
        .name("process-scheduled-automations")
        .every_minute()
        .on_one_runner();
    schedule
        .call(process_directory_syncs)
        .name("process-directory-syncs")
        .every_minute()
        .on_one_runner();
    schedule
        .call(process_mail_ingest_polls)
        .name("process-mail-ingest-polls")
        .every_minute()
        .on_one_runner();
    schedule
        .call(process_docs_verification_expiry)
        .name("expire-due-docs-verifications")
        .hourly()
        .on_one_runner();
    schedule
        .call(send_approval_reminders)
        .name("send-approval-reminders")
        .hourly()
        .on_one_runner();
    schedule
        .call(compasify_chat::http::handlers::attachments::prune_unsent)
        .name("prune-unsent-chat-files")
        .daily()
        .on_one_runner();
    schedule
        .call(process_docs_retention_policies)
        .name("run-docs-retention-policies")
        .daily()
        .on_one_runner();
    schedule
        .call(process_docs_stale_pages)
        .name("process-docs-stale-pages")
        .hourly()
        .on_one_runner();
    schedule
        .call(process_automated_cycle_cadences)
        .name("process-automated-cycle-cadences")
        .hourly()
        .on_one_runner();
    schedule
        .call(process_deferred_notifications)
        .name("process-deferred-notifications")
        .every_five_minutes()
        .on_one_runner();
    schedule
        .call(process_delayed_automation_steps)
        .name("process-delayed-automation-steps")
        .every_minute()
        .on_one_runner();
    schedule
        .call(process_recurring_tasks)
        .name("process-recurring-tasks")
        .every_minute()
        .on_one_runner();
    schedule
        .call(process_snoozed_inbox_items)
        .name("process-snoozed-inbox-items")
        .every_minute()
        .on_one_runner();
}

pub async fn process_snoozed_inbox_items() -> laravel::Result<()> {
    let _ = crate::http::handlers::project_inbox::process_due_snoozed_inbox_items(None).await?;
    Ok(())
}

pub async fn process_delayed_automation_steps() -> laravel::Result<()> {
    let _ = crate::workflows::automation_run::process_due_delayed_automation_steps().await?;
    Ok(())
}

pub async fn process_recurring_tasks() -> laravel::Result<()> {
    let _ = crate::actions::issues::recurring::process_due_recurring_tasks(None).await?;
    Ok(())
}

pub async fn process_deferred_notifications() -> laravel::Result<()> {
    let _ = crate::services::work_hours::flush_due_deferred_notifications().await?;
    Ok(())
}

pub async fn process_automated_cycle_cadences() -> laravel::Result<()> {
    let _ = crate::actions::sprints::cadence::process_cycle_cadences(None).await?;
    Ok(())
}

pub async fn process_docs_verification_expiry() -> laravel::Result<()> {
    let _ = crate::services::docs_governance::expire_due_verifications().await?;
    Ok(())
}

pub async fn send_approval_reminders() -> laravel::Result<()> {
    let _ = compasify_approvals::reminders::send_due().await?;
    Ok(())
}

pub async fn process_docs_stale_pages() -> laravel::Result<()> {
    let _ = docs_stale::evaluate_stale_page_rules().await?;
    Ok(())
}

pub async fn process_docs_retention_policies() -> laravel::Result<()> {
    let _ = crate::services::docs_governance::run_retention_policies().await?;
    Ok(())
}

async fn prune_agent_deliveries() -> laravel::Result<()> {
    crate::models::AgentDelivery::sweep_exhausted().await?;
    crate::services::agent_limits::settle_unknown_batch().await?;
    #[cfg(feature = "agent-runtime")]
    {
        crate::actions::agent_approvals::sweep_stale().await?;
        crate::actions::agent_continuations::sweep_exhausted().await?;
    }
    crate::models::AgentDelivery::prune_batch().await?;
    Ok(())
}

pub async fn process_filter_subscriptions() -> laravel::Result<()> {
    let _ = dispatch_due_filter_subscriptions().await?;
    Ok(())
}

pub async fn dispatch_due_filter_subscriptions() -> laravel::Result<usize> {
    let now = laravel::now().timestamp();
    let active = FilterSubscription::query()
        .filter(FilterSubscription::is_active.eq(true))
        .get()
        .await?;

    let mut dispatched = 0_usize;
    for sub in active {
        let is_due = sub.next_run_at.is_none_or(|t| t <= now);
        if is_due {
            SendFilterSubscription {
                subscription_id: sub.id,
            }
            .dispatch()
            .await?;
            dispatched += 1;
        }
    }

    Ok(dispatched)
}

pub async fn process_scheduled_automations() -> laravel::Result<()> {
    let _ = dispatch_due_scheduled_automations().await?;
    Ok(())
}

pub async fn dispatch_due_scheduled_automations() -> laravel::Result<usize> {
    let now_dt = laravel::now();
    let now_ts: Timestamp = now_dt.clone().into();
    let current_minute = now_ts.as_second().div_euclid(60);

    let rules = AutomationRule::query()
        .filter(
            AutomationRule::trigger_type.eq("scheduled")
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
        if let Some(last) = rule.last_triggered_at
            && last.as_second().div_euclid(60) >= current_minute
        {
            continue;
        }

        let cron_expr = rule
            .trigger_config
            .get("cron")
            .and_then(Value::as_str)
            .unwrap_or("0 * * * *");
        if !cron_matches_timestamp(cron_expr, &now_dt) {
            continue;
        }

        let cql = rule
            .trigger_config
            .get("cql")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if let Some(cql_str) = cql {
            let scoped = rule.project_id.map(|pid| vec![pid]);
            let (issue_ids, _) = CqlExecutor::search_ids(
                &rule.actor,
                rule.organization_id,
                scoped.as_deref(),
                cql_str,
                100,
                0,
                false,
            )
            .await
            .unwrap_or_default();
            for iid in issue_ids {
                dispatch_single_automation_rule(
                    &rule,
                    Some(iid),
                    "scheduled",
                    json!({ "event": "scheduled", "cron": cron_expr }),
                    0,
                )
                .await?;
                dispatched += 1;
            }
        } else {
            dispatch_single_automation_rule(
                &rule,
                None,
                "scheduled",
                json!({ "event": "scheduled", "cron": cron_expr }),
                0,
            )
            .await?;
            dispatched += 1;
        }
    }

    Ok(dispatched)
}

pub async fn process_directory_syncs() -> laravel::Result<()> {
    let _ = dispatch_due_directory_syncs().await?;
    Ok(())
}

pub async fn dispatch_due_directory_syncs() -> laravel::Result<usize> {
    let now_dt = laravel::now();
    let now_ts: Timestamp = now_dt.clone().into();
    let current_minute = now_ts.as_second().div_euclid(60);

    let configs = DirectoryConfig::query()
        .filter(
            DirectoryConfig::is_active.eq(true)
                & DirectoryConfig::organization_id
                    .is_not_in(compasify_core::services::organization_lifecycle::disabled_ids().await?),
        )
        .order_by(DirectoryConfig::id.asc())
        .get()
        .await?;

    let mut dispatched = 0_usize;
    for cfg in configs {
        if let Some(last) = cfg.last_synced_at
            && last.as_second().div_euclid(60) >= current_minute
        {
            continue;
        }
        if cfg.sync_cron.trim().is_empty() || !cron_matches_timestamp(&cfg.sync_cron, &now_dt) {
            continue;
        }

        SyncDirectoryJob {
            directory_config_id: cfg.id,
            trigger_mode: "scheduled".to_owned(),
        }
        .dispatch()
        .await?;
        dispatched += 1;
    }

    Ok(dispatched)
}

pub async fn process_mail_ingest_polls() -> laravel::Result<()> {
    let _ = dispatch_due_mail_polls().await?;
    Ok(())
}

pub async fn dispatch_due_mail_polls() -> laravel::Result<usize> {
    let now_dt = laravel::now();
    let now_ts: Timestamp = now_dt.clone().into();
    let current_minute = now_ts.as_second().div_euclid(60);

    let configs = MailIngestConfig::query()
        .filter(
            MailIngestConfig::is_active.eq(true)
                & MailIngestConfig::organization_id
                    .is_not_in(compasify_core::services::organization_lifecycle::disabled_ids().await?)
                & (MailIngestConfig::mode.eq("imap") | MailIngestConfig::mode.eq("both")),
        )
        .order_by(MailIngestConfig::id.asc())
        .get()
        .await?;

    let mut dispatched = 0_usize;
    for cfg in configs {
        if let Some(last) = cfg.last_polled_at
            && last.as_second().div_euclid(60) >= current_minute
        {
            continue;
        }
        if !cron_matches_timestamp(&cfg.poll_cron, &now_dt) {
            continue;
        }

        PollMailIngestJob {
            mail_ingest_config_id: cfg.id,
            max_messages: 25,
        }
        .dispatch()
        .await?;
        dispatched += 1;
    }

    Ok(dispatched)
}

pub use compasify_core::support::cron::{cron_matches_timestamp, is_valid_cron_expression};
pub use compasify_integrations::console::{redmine_acceptance, redmine_snapshot};
