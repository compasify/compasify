pub mod apps;
pub mod docs_stale;
mod inspire;

use laravel::schedule::{self, Schedule};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::jobs::{PollMailIngestJob, SendFilterSubscription, SyncDirectoryJob};
use crate::listeners::automation_triggers::{dispatch_single_automation_rule, valid_trigger_config};
use crate::models::{AutomationRule, DirectoryConfig, FilterSubscription, MailIngestConfig};
use crate::services::jql_executor::JqlExecutor;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule
        .call(crate::actions::sync::exchange::dispatch_due)
        .name("process-rehearsal-sync-intents")
        .every_minute();
    schedule
        .call(crate::actions::sync::redmine::dispatch_due)
        .name("process-redmine-inventories")
        .every_minute();
    #[cfg(feature = "agent-runtime")]
    schedule
        .call(crate::services::agent_runner::tick)
        .name("agent-runner-deliveries")
        .every_minute();

    schedule
        .call(prune_agent_deliveries)
        .name("prune-agent-deliveries")
        .every_minute();
    schedule
        .call(process_filter_subscriptions)
        .name("process-filter-subscriptions")
        .every_five_minutes();
    schedule
        .call(process_scheduled_automations)
        .name("process-scheduled-automations")
        .every_minute();
    schedule
        .call(process_directory_syncs)
        .name("process-directory-syncs")
        .every_minute();
    schedule
        .call(process_mail_ingest_polls)
        .name("process-mail-ingest-polls")
        .every_minute();
    schedule
        .call(process_docs_verification_expiry)
        .name("expire-due-docs-verifications")
        .hourly();
    schedule
        .call(process_docs_retention_policies)
        .name("run-docs-retention-policies")
        .daily();
    schedule
        .call(process_docs_stale_pages)
        .name("process-docs-stale-pages")
        .hourly();
}

pub async fn process_docs_verification_expiry() -> laravel::Result<()> {
    let _ = crate::services::docs_governance::expire_due_verifications().await?;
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
        .filter(AutomationRule::trigger_type.eq("scheduled") & AutomationRule::is_enabled.eq(true))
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

        let jql = rule
            .trigger_config
            .get("jql")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if let Some(jql_str) = jql {
            let scoped = rule.project_id.map(|pid| vec![pid]);
            let (issue_ids, _) = JqlExecutor::search_ids(
                &rule.actor,
                rule.organization_id,
                scoped.as_deref(),
                jql_str,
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
        .filter(DirectoryConfig::is_active.eq(true))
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

pub fn is_valid_cron_expression(expr: &str) -> bool {
    let lower = expr.trim().to_ascii_lowercase();
    let normalized = match lower.as_str() {
        "@hourly" => "0 * * * *",
        "@daily" | "@midnight" => "0 0 * * *",
        "@weekly" => "0 0 * * 0",
        "@monthly" => "0 0 1 * *",
        other => other,
    };

    let parts: Vec<&str> = normalized.split_whitespace().collect();
    if parts.len() != 5 {
        return false;
    }

    is_valid_cron_field(parts[0], 0, 59)
        && is_valid_cron_field(parts[1], 0, 23)
        && is_valid_cron_field(parts[2], 1, 31)
        && is_valid_cron_field(parts[3], 1, 12)
        && is_valid_cron_field(parts[4], 0, 7)
}

fn is_valid_cron_field(spec: &str, min: i32, max: i32) -> bool {
    if spec.trim().is_empty() {
        return false;
    }
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return false;
        }
        if part == "*" {
            continue;
        }
        if let Some((range_str, step_str)) = part.split_once('/') {
            let Ok(step) = step_str.parse::<i32>() else {
                return false;
            };
            if step <= 0 {
                return false;
            }
            if range_str == "*" {
                continue;
            }
            if let Some((a, b)) = range_str.split_once('-') {
                let (Ok(sa), Ok(sb)) = (a.parse::<i32>(), b.parse::<i32>()) else {
                    return false;
                };
                if sa < min || sb > max || sa > sb {
                    return false;
                }
            } else if let Ok(sa) = range_str.parse::<i32>() {
                if sa < min || sa > max {
                    return false;
                }
            } else {
                return false;
            }
        } else if let Some((a, b)) = part.split_once('-') {
            let (Ok(sa), Ok(sb)) = (a.parse::<i32>(), b.parse::<i32>()) else {
                return false;
            };
            if sa < min || sb > max || sa > sb {
                return false;
            }
        } else if let Ok(v) = part.parse::<i32>() {
            if v < min || v > max {
                return false;
            }
        } else {
            return false;
        }
    }
    true
}

pub fn cron_matches_timestamp(expr: &str, dt: &laravel::time::ZonedDateTime) -> bool {
    if !is_valid_cron_expression(expr) {
        return false;
    }

    let lower = expr.trim().to_ascii_lowercase();
    let normalized = match lower.as_str() {
        "@hourly" => "0 * * * *",
        "@daily" | "@midnight" => "0 0 * * *",
        "@weekly" => "0 0 * * 0",
        "@monthly" => "0 0 1 * *",
        other => other,
    };

    let parts: Vec<&str> = normalized.split_whitespace().collect();
    if parts.len() != 5 {
        return false;
    }

    let minute = dt.minute() as i32;
    let hour = dt.hour() as i32;
    let day = dt.day() as i32;
    let month = dt.month() as i32;
    let weekday = dt.weekday().to_sunday_zero_offset() as i32;

    field_matches(parts[0], minute, 0, 59)
        && field_matches(parts[1], hour, 0, 23)
        && field_matches(parts[2], day, 1, 31)
        && field_matches(parts[3], month, 1, 12)
        && field_matches(parts[4], weekday, 0, 6)
}

fn field_matches(spec: &str, value: i32, min: i32, max: i32) -> bool {
    for part in spec.split(',') {
        let part = part.trim();
        if part == "*" {
            return true;
        }
        if let Some((range_str, step_str)) = part.split_once('/') {
            let Ok(step) = step_str.parse::<i32>() else {
                continue;
            };
            if step <= 0 {
                continue;
            }
            let (start, end) = if range_str == "*" {
                (min, max)
            } else if let Some((a, b)) = range_str.split_once('-') {
                let (Ok(sa), Ok(sb)) = (a.parse::<i32>(), b.parse::<i32>()) else {
                    continue;
                };
                (sa, sb)
            } else if let Ok(sa) = range_str.parse::<i32>() {
                (sa, max)
            } else {
                continue;
            };
            if value >= start && value <= end && (value - start) % step == 0 {
                return true;
            }
        } else if let Some((a, b)) = part.split_once('-') {
            if let (Ok(sa), Ok(sb)) = (a.parse::<i32>(), b.parse::<i32>())
                && value >= sa
                && value <= sb
            {
                return true;
            }
        } else if let Ok(v) = part.parse::<i32>() {
            // Allow Sunday as 0 or 7 in day-of-week
            if v == value || (min == 0 && max == 6 && v == 7 && value == 0) {
                return true;
            }
        }
    }
    false
}

mod redmine_acceptance;
mod redmine_snapshot;
