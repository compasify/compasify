use std::collections::HashSet;

use laravel::mail;
use laravel::model::update;
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use laravel::time::{Timestamp, ToSpan};

use crate::mail::{FilterSubscriptionIssueRow, FilterSubscriptionMail};
use crate::models::{
    FilterSubscription, Group, GroupMember, OrganizationMember, SavedFilter, SavedFilterPolicy, SubscriptionFrequency,
    SubscriptionRecipientType, User,
};
use crate::services::cql_executor::CqlExecutor;

#[derive(Queueable)]
pub struct SendFilterSubscription {
    pub subscription_id: u64,
}

#[job(tries = 3)]
impl SendFilterSubscription {
    pub async fn handle(self) -> laravel::Result<()> {
        let Some(mut subscription) = FilterSubscription::find(self.subscription_id).await? else {
            return Ok(());
        };
        if !subscription.is_active {
            return Ok(());
        }

        let Some(filter) = SavedFilter::find(subscription.saved_filter_id).await? else {
            return Ok(());
        };
        // The check below turns the subscription off for good; a disabled organization may come back.
        if !compasify_core::services::organization_lifecycle::is_active(filter.organization_id).await? {
            return Ok(());
        }
        let Some(subscriber) = User::find(subscription.created_by).await? else {
            return Ok(());
        };
        if !subscriber.can(SavedFilterPolicy::view, &filter).await? {
            update!(subscription { is_active: false }).await?;
            return Ok(());
        }

        let recipients = resolve_recipients(&subscription, &filter).await?;
        let cfg = laravel::config();
        let app_url = cfg.app.url.trim_end_matches('/');
        let filter_url = format!("{app_url}/issues?filter={}", filter.id);

        for recipient in recipients {
            if !recipient.can(SavedFilterPolicy::view, &filter).await? {
                continue;
            }
            let page = match CqlExecutor::search_paginated(&recipient, filter.organization_id, &filter.cql, 1, 25).await
            {
                Ok(p) => p,
                Err(_) => continue,
            };

            let total_count = page.total();
            if total_count == 0 && !subscription.email_when_empty {
                continue;
            }

            let is_vietnamese = recipient.locale.starts_with("vi");
            let unassigned = if is_vietnamese { "Chưa giao" } else { "Unassigned" };
            let issues: Vec<FilterSubscriptionIssueRow> = page
                .into_items()
                .into_iter()
                .map(|dto| FilterSubscriptionIssueRow {
                    url: format!("{app_url}/browse/{}", dto.key),
                    key: dto.key,
                    summary: dto.summary,
                    status_name: dto.status.name,
                    priority_name: dto.priority.name,
                    assignee_name: dto.assignee.map(|u| u.name).unwrap_or_else(|| unassigned.to_owned()),
                })
                .collect();

            mail::to(&recipient)
                .send(FilterSubscriptionMail {
                    subject: if is_vietnamese {
                        format!("[Compasify] Báo cáo bộ lọc: {} ({total_count} issue)", filter.name)
                    } else {
                        format!(
                            "[Compasify] Filter Subscription: {} ({total_count} issues)",
                            filter.name
                        )
                    },
                    is_vietnamese,
                    filter_name: filter.name.clone(),
                    cql: filter.cql.clone(),
                    total_count,
                    filter_url: filter_url.clone(),
                    issues,
                })
                .await?;
        }

        let now = laravel::now();
        let next_run = compute_next_run_at(
            subscription.frequency,
            subscription.cron_expr.as_deref(),
            now.timestamp(),
        );
        update!(subscription {
            last_run_at: Some(now.timestamp()),
            next_run_at: Some(next_run),
        })
        .await?;

        Ok(())
    }
}

pub fn parse_cron_expr(expr: &str) -> Result<Vec<cronexpr::Crontab>, String> {
    let parts: Vec<String> = expr.split_whitespace().map(str::to_owned).collect();
    if parts.len() != 5 {
        return Err("Cron expression must have exactly 5 fields (minute hour day month weekday).".to_owned());
    }
    let parse_one =
        |fields: &[String]| cronexpr::parse_crontab(&format!("{} UTC", fields.join(" "))).map_err(|e| e.to_string());
    if parts[2] != "*" && parts[4] != "*" {
        let mut month_days = parts.clone();
        "*".clone_into(&mut month_days[4]);
        let mut week_days = parts;
        "*".clone_into(&mut week_days[2]);
        Ok(vec![parse_one(&month_days)?, parse_one(&week_days)?])
    } else {
        Ok(vec![parse_one(&parts)?])
    }
}

pub fn compute_next_run_at(frequency: SubscriptionFrequency, cron_expr: Option<&str>, from: Timestamp) -> Timestamp {
    match frequency {
        SubscriptionFrequency::Hourly => from.checked_add(1.hour()).unwrap_or(from),
        SubscriptionFrequency::Daily => from.checked_add(24.hours()).unwrap_or(from),
        SubscriptionFrequency::Weekly => from.checked_add(7.days()).unwrap_or(from),
        SubscriptionFrequency::Cron => {
            if let Some(expr) = cron_expr.map(str::trim).filter(|s| !s.is_empty())
                && let Ok(tabs) = parse_cron_expr(expr)
                && let Ok(cron_ts) = cronexpr::jiff::Timestamp::from_second(from.as_second())
                && let Some(next_secs) = tabs
                    .iter()
                    .filter_map(|t| t.find_next(cron_ts).ok())
                    .map(|z| z.timestamp().as_second())
                    .min()
                && let Ok(ts) = Timestamp::from_second(next_secs)
            {
                return ts;
            }
            from.checked_add(1.hour()).unwrap_or(from)
        }
    }
}

async fn resolve_recipients(subscription: &FilterSubscription, filter: &SavedFilter) -> laravel::Result<Vec<User>> {
    let rtype = SubscriptionRecipientType::from_wire(&subscription.recipient_type)
        .unwrap_or(SubscriptionRecipientType::SelfOnly);

    let mut target_ids: HashSet<u64> = HashSet::new();
    let configured_ids: Vec<u64> = subscription
        .recipient_ids
        .as_array()
        .map(|arr| arr.iter().filter_map(serde_json::Value::as_u64).collect())
        .unwrap_or_default();

    match rtype {
        SubscriptionRecipientType::SelfOnly => {
            target_ids.insert(subscription.created_by);
        }
        SubscriptionRecipientType::Users => {
            if configured_ids.is_empty() {
                target_ids.insert(subscription.created_by);
            } else {
                target_ids.extend(configured_ids);
            }
        }
        SubscriptionRecipientType::Group => {
            if !configured_ids.is_empty() {
                let valid_gids = Group::query()
                    .filter(Group::organization_id.eq(filter.organization_id) & Group::id.is_in(configured_ids))
                    .pluck(Group::id)
                    .await?;
                if !valid_gids.is_empty() {
                    let member_uids = GroupMember::query()
                        .filter(GroupMember::group_id.is_in(valid_gids))
                        .pluck(GroupMember::user_id)
                        .await?;
                    target_ids.extend(member_uids);
                }
            }
        }
    }

    if target_ids.is_empty() {
        return Ok(Vec::new());
    }

    let id_vec: Vec<u64> = target_ids.into_iter().collect();
    let org_member_ids: HashSet<u64> = OrganizationMember::query()
        .filter(
            OrganizationMember::organization_id.eq(filter.organization_id) & OrganizationMember::user_id.is_in(&id_vec),
        )
        .pluck(OrganizationMember::user_id)
        .await?
        .into_iter()
        .collect();

    let valid_ids: Vec<u64> = id_vec.into_iter().filter(|id| org_member_ids.contains(id)).collect();
    if valid_ids.is_empty() {
        return Ok(Vec::new());
    }

    User::find_many(valid_ids).await
}
