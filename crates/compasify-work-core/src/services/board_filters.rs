use std::collections::HashSet;

use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{Issue, IssueLink, IssueLinkType, User};
use crate::services::cql_executor::CqlExecutor;

pub async fn eval_cql_matching_ids(
    user: &User,
    organization_id: u64,
    project_id: u64,
    cql: &str,
) -> laravel::Result<Option<HashSet<u64>>> {
    match CqlExecutor::matching_issue_ids_in_set(user, organization_id, project_id, cql).await {
        Ok(ids) => Ok(Some(ids)),
        Err(crate::services::cql_executor::CqlExecError::Framework(e)) => Err(e),
        Err(crate::services::cql_executor::CqlExecError::Cql(_)) => Ok(None),
    }
}

pub struct BoardFilterContext {
    pub current_user_id: u64,
    pub now: Timestamp,
    pub blocked_issue_ids: HashSet<u64>,
}

impl BoardFilterContext {
    pub async fn load_for_issues(current_user_id: u64, issue_ids: &[u64]) -> laravel::Result<Self> {
        let blocked_issue_ids = if issue_ids.is_empty() {
            HashSet::new()
        } else {
            let links = IssueLink::query()
                .filter(IssueLink::target_issue_id.is_in(issue_ids) & IssueLink::link_type.eq(IssueLinkType::Blocks))
                .get()
                .await?;
            links.into_iter().map(|l| l.target_issue_id).collect()
        };

        Ok(Self {
            current_user_id,
            now: laravel::now().into(),
            blocked_issue_ids,
        })
    }
}

pub fn matches_filter_spec(issue: &Issue, filter_spec: &Value, ctx: &BoardFilterContext) -> bool {
    let Some(obj) = filter_spec.as_object() else {
        return true;
    };
    if obj.is_empty() {
        return true;
    }

    if let Some(preset) = obj.get("preset").and_then(Value::as_str)
        && !matches_preset(issue, preset, ctx)
    {
        return false;
    }

    if let Some(priority_val) = obj.get("priority")
        && !matches_priority(issue, priority_val)
    {
        return false;
    }
    if let Some(label_val) = obj.get("label")
        && !matches_label(issue, label_val)
    {
        return false;
    }
    if let Some(assignee_val) = obj.get("assignee")
        && !matches_assignee(issue, assignee_val, ctx)
    {
        return false;
    }
    if let Some(type_val) = obj.get("issue_type")
        && !matches_issue_type(issue, type_val)
    {
        return false;
    }
    if let Some(epic_val) = obj.get("epic")
        && !matches_epic(issue, epic_val)
    {
        return false;
    }
    if let Some(text_val) = obj.get("text").and_then(Value::as_str)
        && !matches_text(issue, text_val)
    {
        return false;
    }

    if let Some(conditions) = obj.get("conditions").and_then(Value::as_array) {
        let match_mode = obj.get("match").and_then(Value::as_str).unwrap_or("all");
        if match_mode == "any" {
            if !conditions.is_empty() && !conditions.iter().any(|c| matches_condition(issue, c, ctx)) {
                return false;
            }
        } else if !conditions.iter().all(|c| matches_condition(issue, c, ctx)) {
            return false;
        }
    }

    true
}

fn matches_preset(issue: &Issue, preset: &str, ctx: &BoardFilterContext) -> bool {
    match preset {
        "only_my_issues" => issue.assignee_id == Some(ctx.current_user_id),
        "recently_updated" => {
            let cutoff = ctx.now.as_second() - 24 * 3600;
            issue.updated_at.as_second() >= cutoff
        }
        "blocked" => {
            ctx.blocked_issue_ids.contains(&issue.id)
                || issue.labels.iter().any(|l| l.name.eq_ignore_ascii_case("blocked"))
        }
        _ => true,
    }
}

fn matches_condition(issue: &Issue, cond: &Value, ctx: &BoardFilterContext) -> bool {
    let Some(obj) = cond.as_object() else {
        return true;
    };
    let field = obj.get("field").and_then(Value::as_str).unwrap_or_default();
    let op = obj.get("op").and_then(Value::as_str).unwrap_or("eq");
    let val = obj.get("value").unwrap_or(&Value::Null);

    let matched = match field {
        "only_my_issues" => issue.assignee_id == Some(ctx.current_user_id),
        "recently_updated" => {
            let hours = val.as_i64().unwrap_or(24);
            let cutoff = ctx.now.as_second() - hours * 3600;
            issue.updated_at.as_second() >= cutoff
        }
        "blocked" => matches_preset(issue, "blocked", ctx),
        "assignee" | "assignee_id" => matches_assignee(issue, val, ctx),
        "priority" | "priority_id" => matches_priority(issue, val),
        "label" | "labels" => matches_label(issue, val),
        "issue_type" | "issue_type_id" => matches_issue_type(issue, val),
        "epic" | "epic_id" => matches_epic(issue, val),
        "status" | "status_id" => {
            if let Some(id) = val.as_u64() {
                issue.status_id == id
            } else if let Some(s) = val.as_str() {
                issue.status.slug.eq_ignore_ascii_case(s) || issue.status.name.eq_ignore_ascii_case(s)
            } else {
                false
            }
        }
        "text" | "summary" => val.as_str().is_none_or(|t| matches_text(issue, t)),
        _ => true,
    };

    if op == "neq" || op == "not_in" {
        !matched
    } else {
        matched
    }
}

fn matches_assignee(issue: &Issue, val: &Value, ctx: &BoardFilterContext) -> bool {
    if let Some(id) = val.as_u64() {
        return issue.assignee_id == Some(id);
    }
    if let Some(arr) = val.as_array() {
        return arr.iter().any(|item| matches_assignee(issue, item, ctx));
    }
    match val.as_str() {
        Some("currentUser") | Some("current_user") | Some("me") => issue.assignee_id == Some(ctx.current_user_id),
        Some("unassigned") | Some("none") => issue.assignee_id.is_none(),
        Some(s) => s.parse::<u64>().ok().is_some_and(|id| issue.assignee_id == Some(id)),
        None => issue.assignee_id.is_none(),
    }
}

fn matches_priority(issue: &Issue, val: &Value) -> bool {
    if let Some(id) = val.as_u64() {
        return issue.priority_id == id;
    }
    if let Some(arr) = val.as_array() {
        return arr.iter().any(|item| matches_priority(issue, item));
    }
    if let Some(s) = val.as_str() {
        return issue.priority.slug.eq_ignore_ascii_case(s) || issue.priority.name.eq_ignore_ascii_case(s);
    }
    false
}

fn matches_label(issue: &Issue, val: &Value) -> bool {
    if let Some(id) = val.as_u64() {
        return issue.labels.iter().any(|l| l.id == id);
    }
    if let Some(arr) = val.as_array() {
        return arr.iter().any(|item| matches_label(issue, item));
    }
    if let Some(s) = val.as_str() {
        return issue.labels.iter().any(|l| l.name.eq_ignore_ascii_case(s));
    }
    false
}

fn matches_issue_type(issue: &Issue, val: &Value) -> bool {
    if let Some(id) = val.as_u64() {
        return issue.issue_type_id == id;
    }
    if let Some(arr) = val.as_array() {
        return arr.iter().any(|item| matches_issue_type(issue, item));
    }
    if let Some(s) = val.as_str() {
        return issue.issue_type.slug.eq_ignore_ascii_case(s) || issue.issue_type.name.eq_ignore_ascii_case(s);
    }
    false
}

fn matches_epic(issue: &Issue, val: &Value) -> bool {
    if let Some(id) = val.as_u64() {
        return issue.epic_id == Some(id);
    }
    if let Some(arr) = val.as_array() {
        return arr.iter().any(|item| matches_epic(issue, item));
    }
    match val.as_str() {
        Some("none") | Some("unassigned") => issue.epic_id.is_none(),
        Some(s) => s.parse::<u64>().ok().is_some_and(|id| issue.epic_id == Some(id)),
        None => issue.epic_id.is_none(),
    }
}

fn matches_text(issue: &Issue, needle: &str) -> bool {
    let q = needle.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    issue.key.to_lowercase().contains(&q)
        || issue.summary.to_lowercase().contains(&q)
        || issue
            .description_text
            .as_deref()
            .is_some_and(|d| d.to_lowercase().contains(&q))
}
