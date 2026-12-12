use std::collections::{HashMap, HashSet};
use std::time::Instant;

use laravel::broadcast;
use laravel::db;
use laravel::http::client;
use laravel::mail;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::queue::Queueable;
use laravel::time::civil::Date;
use laravel::validation::Sometimes;
use laravel::workflow::{self, Run, workflow};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue_with_options};
use crate::actions::issues::update::{UpdateIssueParams, update_issue};
use crate::events::IssueCommented;
use crate::mail::IssueNotificationMail;
use crate::models::{
    ActivityAction, AutomationRule, AutomationRuleRun, AutomationRunStatus, ChatConnection, Comment,
    ConfluenceInstance, Group, GroupMember, Issue, IssueActivity, IssueLink, IssueType, IssueWatcher,
    OrganizationMember, Priority, Project, ProjectPermission, ProjectRole, ProjectRoleAssignment, Resolution, Status,
    StatusCategory, SubjectType, User,
};
use crate::services::dev_mailbox;
use crate::services::enterprise_integrations::{ChatOpsService, ConfluenceService, record_delivery_log};
use crate::services::jql_executor::JqlExecutor;
use crate::services::permissions::PermissionService;
use crate::services::plugin_registry::PluginService;
use crate::services::tiptap;
use crate::services::url_safety::{
    validate_outbound_url_for_delivery, validate_outbound_url_for_delivery_with_allowlist,
};
use crate::services::workflow_engine::{TransitionInput, WorkflowEngine};
use crate::support::provenance::{self, ActorType};

pub const MAX_AUTOMATION_DEPTH: u8 = 3;

#[derive(Clone, Debug, Queueable)]
pub struct AutomationRunWorkflow {
    pub rule_id: u64,
    pub run_record_id: u64,
    pub trigger_issue_id: Option<u64>,
    pub trigger_event: String,
    pub trigger_payload: Value,
    pub automation_depth: u8,
    pub actor_type: String,
    pub correlation_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PlannedAction {
    index: usize,
    branch_label: String,
    target_issue_id: Option<u64>,
    action: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PreparedPlan {
    should_execute: bool,
    initial_logs: Vec<Value>,
    steps: Vec<PlannedAction>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StepResultLog {
    step: String,
    branch: String,
    action_type: String,
    target_issue_id: Option<u64>,
    status: String,
    duration_ms: i64,
    attempts: i32,
    detail: String,
}

#[workflow(name = "automation.run")]
impl AutomationRunWorkflow {
    pub async fn handle(self, run: &Run) -> laravel::Result<()> {
        let workflow_run_id = run.id().to_string();
        let started_epoch = run.started_at().as_millisecond();

        let plan = run
            .step("prepare_execution", Box::pin(self.prepare(&workflow_run_id)))
            .await?;

        if !plan.should_execute {
            return Ok(());
        }

        let mut logs = plan.initial_logs;
        let mut had_failure = false;
        let mut max_attempts = 1_i32;

        for item in plan.steps {
            let action_type = item
                .action
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let step_name = format!("action_{}_{}", item.index, action_type);

            let res = run
                .step(&step_name, Box::pin(self.execute_action_step(&item)))
                .tries(3)
                .backoff([1.seconds(), 5.seconds()])
                .await;

            match res {
                Ok(log) => {
                    max_attempts = max_attempts.max(log.attempts);
                    if log.status == "failed" {
                        had_failure = true;
                    }
                    logs.push(serde_json::to_value(log).unwrap_or_else(|_| json!({})));
                }
                Err(err) => {
                    logs.push(json!({
                        "step": step_name,
                        "branch": item.branch_label,
                        "action_type": action_type,
                        "target_issue_id": item.target_issue_id,
                        "status": "failed",
                        "duration_ms": 0,
                        "attempts": 3,
                        "detail": err.to_string(),
                    }));
                    // Persist failure details before propagating error
                    let _ = run
                        .step(
                            format!("record_error_{}", item.index),
                            Box::pin(self.finalize_run(started_epoch, logs.clone(), true, Some(err.to_string()), 3)),
                        )
                        .await;
                    return Err(err);
                }
            }
        }

        run.step(
            "finalize_run",
            Box::pin(self.finalize_run(started_epoch, logs, had_failure, None, max_attempts)),
        )
        .await?;

        Ok(())
    }

    pub async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        if let Some(mut run_rec) = AutomationRuleRun::find(self.run_record_id).await? {
            let now = laravel::now();
            let elapsed = (now.timestamp().as_millisecond() - run_rec.started_at.as_millisecond()).max(0) as i32;
            update!(run_rec {
                status: AutomationRunStatus::Failed,
                duration_ms: Some(elapsed),
                error_message: Some(error.to_string()),
                finished_at: Some(now),
            })
            .await?;
        }
        Ok(())
    }
}

impl AutomationRunWorkflow {
    async fn prepare(&self, workflow_run_id: &str) -> laravel::Result<PreparedPlan> {
        let Some(mut rule) = AutomationRule::find(self.rule_id).await? else {
            return Ok(PreparedPlan {
                should_execute: false,
                initial_logs: Vec::new(),
                steps: Vec::new(),
            });
        };

        let Some(mut run_rec) = AutomationRuleRun::find(self.run_record_id).await? else {
            return Ok(PreparedPlan {
                should_execute: false,
                initial_logs: Vec::new(),
                steps: Vec::new(),
            });
        };

        if self.automation_depth >= MAX_AUTOMATION_DEPTH {
            let now = laravel::now();
            let logs = vec![json!({
                "step": "cycle_guard",
                "status": "skipped_cycle_guard",
                "detail": format!("Stopped at automation_depth {} (max {})", self.automation_depth, MAX_AUTOMATION_DEPTH),
            })];
            update!(run_rec {
                workflow_run_id: Some(workflow_run_id),
                status: AutomationRunStatus::SkippedCycleGuard,
                duration_ms: Some(0),
                steps_log: Value::Array(logs.clone()),
                finished_at: Some(now),
            })
            .await?;
            return Ok(PreparedPlan {
                should_execute: false,
                initial_logs: logs,
                steps: Vec::new(),
            });
        }

        update!(run_rec {
            workflow_run_id: Some(workflow_run_id),
            status: AutomationRunStatus::Running,
        })
        .await?;

        let now = laravel::now();
        update!(rule {
            last_triggered_at: Some(now),
        })
        .await?;

        let actor = User::find_or_fail(rule.actor_user_id).await?;
        let trigger_issue = match self.trigger_issue_id {
            Some(iid) => Issue::find(iid).await?,
            None => None,
        };

        let mut initial_logs = vec![json!({
            "step": "trigger",
            "status": "matched",
            "detail": format!("Trigger '{}' fired", self.trigger_event),
        })];

        // Evaluate top-level conditions
        let conditions = rule
            .rule_tree
            .get("conditions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        if !conditions.is_empty() {
            let mut all_ok = true;
            for (idx, cond) in conditions.iter().enumerate() {
                let matched = evaluate_condition(&actor, trigger_issue.as_ref(), &self.trigger_payload, cond).await?;
                let ctype = cond.get("type").and_then(Value::as_str).unwrap_or("condition");
                initial_logs.push(json!({
                    "step": format!("condition_{idx}_{ctype}"),
                    "status": if matched { "passed" } else { "not_matched" },
                    "detail": format!("Condition '{ctype}' evaluated to {matched}"),
                }));
                if !matched {
                    all_ok = false;
                    break;
                }
            }

            if !all_ok {
                let finish = laravel::now();
                let elapsed = (finish.timestamp().as_millisecond() - run_rec.started_at.as_millisecond()).max(0) as i32;
                update!(run_rec {
                    status: AutomationRunStatus::Success,
                    duration_ms: Some(elapsed),
                    steps_log: Value::Array(initial_logs.clone()),
                    finished_at: Some(finish),
                })
                .await?;
                return Ok(PreparedPlan {
                    should_execute: false,
                    initial_logs,
                    steps: Vec::new(),
                });
            }
        }

        let mut steps = Vec::new();
        let mut next_idx = 0_usize;

        // Top-level actions
        if let Some(actions) = rule.rule_tree.get("actions").and_then(Value::as_array) {
            for act in actions {
                steps.push(PlannedAction {
                    index: next_idx,
                    branch_label: "trigger_issue".to_owned(),
                    target_issue_id: trigger_issue.as_ref().map(|i| i.id),
                    action: act.clone(),
                });
                next_idx += 1;
            }
        }

        // Related-issue branches
        if let Some(branches) = rule.rule_tree.get("branches").and_then(Value::as_array)
            && let Some(ref base_issue) = trigger_issue
        {
            for (b_idx, branch) in branches.iter().enumerate() {
                let relation = branch.get("relation").and_then(Value::as_str).unwrap_or("sub_tasks");
                let link_type = branch.get("link_type").and_then(Value::as_str);
                let related = resolve_related_issues(base_issue, relation, link_type).await?;
                initial_logs.push(json!({
                    "step": format!("branch_{b_idx}_{relation}"),
                    "status": "resolved",
                    "detail": format!("Resolved {} related issue(s) for '{relation}'", related.len()),
                }));

                let branch_conditions = branch
                    .get("conditions")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let branch_actions = branch
                    .get("actions")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();

                for rel_issue in related {
                    let mut cond_ok = true;
                    for cond in &branch_conditions {
                        if !evaluate_condition(&actor, Some(&rel_issue), &self.trigger_payload, cond).await? {
                            cond_ok = false;
                            break;
                        }
                    }
                    if !cond_ok {
                        continue;
                    }
                    for act in &branch_actions {
                        steps.push(PlannedAction {
                            index: next_idx,
                            branch_label: format!("branch:{relation}"),
                            target_issue_id: Some(rel_issue.id),
                            action: act.clone(),
                        });
                        next_idx += 1;
                    }
                }
            }
        }

        if steps.is_empty() {
            let finish = laravel::now();
            let elapsed = (finish.timestamp().as_millisecond() - run_rec.started_at.as_millisecond()).max(0) as i32;
            update!(run_rec {
                status: AutomationRunStatus::Success,
                duration_ms: Some(elapsed),
                steps_log: Value::Array(initial_logs.clone()),
                finished_at: Some(finish),
            })
            .await?;
            return Ok(PreparedPlan {
                should_execute: false,
                initial_logs,
                steps: Vec::new(),
            });
        }

        Ok(PreparedPlan {
            should_execute: true,
            initial_logs,
            steps,
        })
    }

    async fn execute_action_step(&self, planned: &PlannedAction) -> laravel::Result<StepResultLog> {
        let timer = Instant::now();
        let attempt = workflow::current_step().attempt() as i32;
        let action_type = planned
            .action
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();

        let rule = AutomationRule::find_or_fail(self.rule_id).await?;
        let actor = User::find_or_fail(rule.actor_user_id).await?;
        let target_issue = match planned.target_issue_id {
            Some(iid) => Issue::find(iid).await?,
            None => None,
        };
        let next_depth = self.automation_depth.saturating_add(1);
        let correlation_id = (!self.correlation_id.trim().is_empty()).then(|| self.correlation_id.clone());
        let origin_rule_id = Some(self.rule_id);
        let action_type_for_step = action_type.clone();

        let detail = provenance::with_provenance(ActorType::Automation, correlation_id, origin_rule_id, async {
            match action_type_for_step.as_str() {
                "edit_issue" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_edit_issue(issue, &actor, &planned.action, next_depth)).await
                }
                "transition_issue" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_transition_issue(issue, &actor, &planned.action, next_depth)).await
                }
                "assign" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_assign_issue(rule, issue, &actor, &planned.action, next_depth)).await
                }
                "create_subtasks" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_create_subtasks(issue, &actor, &planned.action, next_depth)).await
                }
                "add_comment" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_add_comment(
                        issue,
                        &actor,
                        &planned.action,
                        &self.trigger_payload,
                        next_depth,
                    ))
                    .await
                }
                "send_email" => {
                    Box::pin(execute_send_email(
                        rule.organization_id,
                        target_issue.as_ref(),
                        &actor,
                        &planned.action,
                        &self.trigger_payload,
                    ))
                    .await
                }
                "send_webhook" => {
                    Box::pin(execute_send_webhook(
                        target_issue.as_ref(),
                        &planned.action,
                        &self.trigger_payload,
                    ))
                    .await
                }
                "send_chat_message" => {
                    Box::pin(execute_send_chat_message(&rule, target_issue.as_ref(), &planned.action)).await
                }
                "create_confluence_page" => {
                    Box::pin(execute_create_confluence_page(
                        &rule,
                        target_issue.as_ref(),
                        &planned.action,
                    ))
                    .await
                }
                "plugin_action" => Box::pin(execute_plugin_action(&rule, target_issue.as_ref(), &planned.action)).await,
                other => Ok(format!("Ignored unknown action '{other}'")),
            }
        })
        .await?;

        let elapsed = timer.elapsed().as_millis() as i64;
        Ok(StepResultLog {
            step: format!("action_{}_{}", planned.index, action_type),
            branch: planned.branch_label.clone(),
            action_type,
            target_issue_id: planned.target_issue_id,
            status: "success".to_owned(),
            duration_ms: elapsed,
            attempts: attempt,
            detail,
        })
    }

    async fn finalize_run(
        &self,
        started_epoch_ms: i64,
        logs: Vec<Value>,
        had_failure: bool,
        error_message: Option<String>,
        attempts: i32,
    ) -> laravel::Result<()> {
        if let Some(mut run_rec) = AutomationRuleRun::find(self.run_record_id).await? {
            let now = laravel::now();
            let duration_ms = (now.timestamp().as_millisecond() - started_epoch_ms).max(0) as i32;
            let status = if had_failure && error_message.is_some() {
                AutomationRunStatus::Failed
            } else if had_failure {
                AutomationRunStatus::Partial
            } else {
                AutomationRunStatus::Success
            };
            update!(run_rec {
                status,
                duration_ms: Some(duration_ms),
                attempts,
                steps_log: Value::Array(logs),
                error_message,
                finished_at: Some(now),
            })
            .await?;
        }
        Ok(())
    }
}

async fn evaluate_condition(
    actor: &User,
    issue: Option<&Issue>,
    trigger_payload: &Value,
    cond: &Value,
) -> laravel::Result<bool> {
    let cond_type = cond.get("type").and_then(Value::as_str).unwrap_or("");
    match cond_type {
        "jql" => {
            let Some(issue) = issue else {
                return Ok(false);
            };
            let jql_str = cond.get("jql").and_then(Value::as_str).unwrap_or("");
            match JqlExecutor::issue_matches_jql(actor, issue, jql_str).await {
                Ok(m) => Ok(m),
                Err(_) => Ok(false),
            }
        }
        "issue_fields" => {
            let Some(issue) = issue else {
                return Ok(false);
            };
            evaluate_issue_field_condition(issue, cond).await
        }
        "user_condition" => evaluate_user_condition(issue, trigger_payload, actor, cond).await,
        "related_issues" => {
            let Some(issue) = issue else {
                return Ok(false);
            };
            let relation = cond.get("relation").and_then(Value::as_str).unwrap_or("sub_tasks");
            let match_mode = cond.get("match").and_then(Value::as_str).unwrap_or("exists");
            let related = resolve_related_issues(issue, relation, None).await?;

            if match_mode == "exists" {
                return Ok(!related.is_empty());
            }
            if match_mode == "none" && cond.get("jql").and_then(Value::as_str).is_none() {
                return Ok(related.is_empty());
            }
            if related.is_empty() {
                return Ok(match_mode == "none");
            }

            let jql_opt = cond.get("jql").and_then(Value::as_str).filter(|s| !s.trim().is_empty());
            let sub_cond = cond.get("condition");

            let mut match_count = 0_usize;
            for rel in &related {
                let ok = if let Some(jql_str) = jql_opt {
                    JqlExecutor::issue_matches_jql(actor, rel, jql_str)
                        .await
                        .unwrap_or(false)
                } else if let Some(sc) = sub_cond {
                    Box::pin(evaluate_condition(actor, Some(rel), trigger_payload, sc)).await?
                } else {
                    true
                };
                if ok {
                    match_count += 1;
                }
            }

            Ok(match match_mode {
                "all" => match_count == related.len(),
                "any" => match_count > 0,
                "none" => match_count == 0,
                _ => match_count > 0,
            })
        }
        _ => Ok(true),
    }
}

async fn evaluate_issue_field_condition(issue: &Issue, cond: &Value) -> laravel::Result<bool> {
    let field = cond.get("field").and_then(Value::as_str).unwrap_or("");
    let op = cond.get("operator").and_then(Value::as_str).unwrap_or("eq");
    let expected = cond.get("value").cloned().unwrap_or(Value::Null);

    let actual: Value = match field {
        "summary" => json!(issue.summary),
        "status_id" => json!(issue.status_id),
        "status" => {
            let name = Status::find(issue.status_id).await?.map(|s| s.name).unwrap_or_default();
            json!(name)
        }
        "status_category" => {
            let cat = Status::find(issue.status_id)
                .await?
                .map(|s| match s.category {
                    StatusCategory::ToDo => "to_do",
                    StatusCategory::InProgress => "in_progress",
                    StatusCategory::Done => "done",
                })
                .unwrap_or("");
            json!(cat)
        }
        "priority_id" => json!(issue.priority_id),
        "priority" => {
            let name = Priority::find(issue.priority_id)
                .await?
                .map(|p| p.name)
                .unwrap_or_default();
            json!(name)
        }
        "issue_type_id" => json!(issue.issue_type_id),
        "issue_type" | "issuetype" => {
            let name = IssueType::find(issue.issue_type_id)
                .await?
                .map(|t| t.name)
                .unwrap_or_default();
            json!(name)
        }
        "assignee_id" | "assignee" => match issue.assignee_id {
            Some(id) => json!(id),
            None => Value::Null,
        },
        "story_points" => match issue.story_points {
            Some(sp) => json!(sp),
            None => Value::Null,
        },
        "labels" => {
            let mut clone = issue.clone();
            clone.load(Issue::labels).await?;
            json!(clone.labels.iter().map(|l| l.name.clone()).collect::<Vec<_>>())
        }
        other if other.starts_with("cf_") => issue.custom_fields.get(other).cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };

    Ok(compare_field_values(&actual, op, &expected))
}

fn compare_field_values(actual: &Value, op: &str, expected: &Value) -> bool {
    match op {
        "is_empty" => match actual {
            Value::Null => true,
            Value::String(s) => s.trim().is_empty(),
            Value::Array(a) => a.is_empty(),
            _ => false,
        },
        "not_empty" => !compare_field_values(actual, "is_empty", expected),
        "eq" => value_equals(actual, expected),
        "ne" => !value_equals(actual, expected),
        "in" => expected
            .as_array()
            .is_some_and(|arr| arr.iter().any(|item| value_equals(actual, item))),
        "contains" => match (actual, expected.as_str()) {
            (Value::String(s), Some(sub)) => s.to_lowercase().contains(&sub.to_lowercase()),
            (Value::Array(arr), _) => arr.iter().any(|item| value_equals(item, expected)),
            _ => false,
        },
        "gt" => as_num(actual).zip(as_num(expected)).is_some_and(|(a, b)| a > b),
        "gte" => as_num(actual).zip(as_num(expected)).is_some_and(|(a, b)| a >= b),
        "lt" => as_num(actual).zip(as_num(expected)).is_some_and(|(a, b)| a < b),
        "lte" => as_num(actual).zip(as_num(expected)).is_some_and(|(a, b)| a <= b),
        _ => false,
    }
}

fn value_equals(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::String(sa), Value::String(sb)) => sa.eq_ignore_ascii_case(sb),
        (Value::Number(na), Value::Number(nb)) => na.as_f64() == nb.as_f64(),
        (Value::Number(n), Value::String(s)) | (Value::String(s), Value::Number(n)) => {
            s.parse::<f64>().ok() == n.as_f64()
        }
        _ => false,
    }
}

fn as_num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

async fn evaluate_user_condition(
    issue: Option<&Issue>,
    trigger_payload: &Value,
    rule_actor: &User,
    cond: &Value,
) -> laravel::Result<bool> {
    let user_field = cond.get("user_field").and_then(Value::as_str).unwrap_or("actor");
    let check = cond.get("check").and_then(Value::as_str).unwrap_or("not_empty");
    let target_id = cond.get("target_id").and_then(Value::as_u64);

    let uid = match user_field {
        "assignee" => issue.and_then(|i| i.assignee_id),
        "reporter" => issue.map(|i| i.reporter_id),
        _ => trigger_payload
            .get("actor_id")
            .and_then(Value::as_u64)
            .or(Some(rule_actor.id)),
    };

    match check {
        "is_empty" => Ok(uid.is_none()),
        "not_empty" => Ok(uid.is_some()),
        "is_user" => Ok(uid.is_some() && uid == target_id),
        "in_group" => {
            let (Some(u), Some(gid)) = (uid, target_id) else {
                return Ok(false);
            };
            GroupMember::query()
                .filter(GroupMember::group_id.eq(gid) & GroupMember::user_id.eq(u))
                .exists()
                .await
        }
        "in_role" => {
            let (Some(u), Some(rid), Some(iss)) = (uid, target_id, issue) else {
                return Ok(false);
            };
            ProjectRoleAssignment::query()
                .filter(
                    ProjectRoleAssignment::project_id.eq(iss.project_id)
                        & ProjectRoleAssignment::project_role_id.eq(rid)
                        & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                        & ProjectRoleAssignment::subject_id.eq(u),
                )
                .exists()
                .await
        }
        _ => Ok(true),
    }
}

async fn resolve_related_issues(issue: &Issue, relation: &str, link_type: Option<&str>) -> laravel::Result<Vec<Issue>> {
    match relation {
        "parent" => {
            if let Some(pid) = issue.parent_id {
                Ok(Issue::find(pid).await?.into_iter().collect())
            } else {
                Ok(Vec::new())
            }
        }
        "sub_tasks" => {
            Issue::query()
                .filter(Issue::parent_id.eq(issue.id))
                .order_by(Issue::id.asc())
                .get()
                .await
        }
        "epic_stories" => {
            Issue::query()
                .filter(Issue::epic_id.eq(issue.id))
                .order_by(Issue::id.asc())
                .get()
                .await
        }
        "linked_issues" => {
            let out = IssueLink::query()
                .filter(IssueLink::source_issue_id.eq(issue.id))
                .get()
                .await?;
            let inc = IssueLink::query()
                .filter(IssueLink::target_issue_id.eq(issue.id))
                .get()
                .await?;
            let mut ids = HashSet::new();
            for l in out {
                if link_type.is_none_or(|lt| {
                    format!("{:?}", l.link_type).eq_ignore_ascii_case(lt)
                        || lt.eq_ignore_ascii_case(link_type_wire(l.link_type))
                }) {
                    ids.insert(l.target_issue_id);
                }
            }
            for l in inc {
                if link_type.is_none_or(|lt| {
                    format!("{:?}", l.link_type).eq_ignore_ascii_case(lt)
                        || lt.eq_ignore_ascii_case(link_type_wire(l.link_type))
                }) {
                    ids.insert(l.source_issue_id);
                }
            }
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            let id_vec: Vec<u64> = ids.into_iter().collect();
            Issue::find_many(id_vec).await
        }
        _ => Ok(Vec::new()),
    }
}

fn link_type_wire(t: crate::models::IssueLinkType) -> &'static str {
    match t {
        crate::models::IssueLinkType::Blocks => "blocks",
        crate::models::IssueLinkType::Clones => "clones",
        crate::models::IssueLinkType::Duplicates => "duplicates",
        crate::models::IssueLinkType::RelatesTo => "relates_to",
        crate::models::IssueLinkType::Causes => "causes",
    }
}

async fn execute_edit_issue(issue: Issue, actor: &User, action: &Value, next_depth: u8) -> laravel::Result<String> {
    let fields = action.get("fields").unwrap_or(action);
    let mut params = UpdateIssueParams::default();

    if let Some(summary) = fields.get("summary").and_then(Value::as_str) {
        params.summary = Sometimes::Present(render_template(summary, &issue));
    }
    if let Some(pid) = fields.get("priority_id").and_then(Value::as_u64) {
        params.priority_id = Sometimes::Present(pid);
    } else if let Some(pname) = fields.get("priority").and_then(Value::as_str)
        && let Some(p) =
            Priority::first_where(Priority::organization_id.eq(issue.organization_id) & Priority::name.eq(pname))
                .await?
    {
        params.priority_id = Sometimes::Present(p.id);
    }
    if let Some(rid) = fields.get("resolution_id") {
        params.resolution_id = Sometimes::Present(rid.as_u64());
    } else if let Some(rname) = fields.get("resolution").and_then(Value::as_str)
        && let Some(r) =
            Resolution::first_where(Resolution::organization_id.eq(issue.organization_id) & Resolution::name.eq(rname))
                .await?
    {
        params.resolution_id = Sometimes::Present(Some(r.id));
    }
    if let Some(sp) = fields.get("story_points") {
        params.story_points = Sometimes::Present(sp.as_f64());
    }
    if let Some(dd) = fields.get("due_date") {
        let parsed = dd.as_str().and_then(|s| s.parse::<Date>().ok());
        params.due_date = Sometimes::Present(parsed);
    }
    if let Some(labels) = fields.get("labels").and_then(Value::as_array) {
        let list: Vec<String> = labels.iter().filter_map(Value::as_str).map(str::to_owned).collect();
        params.labels = Sometimes::Present(list);
    }
    if let Some(cfs) = fields.get("custom_fields").and_then(Value::as_object) {
        params.custom_fields = Sometimes::Present(cfs.clone());
    }

    let key = issue.key.clone();
    update_issue(issue, actor, params, next_depth).await?;
    Ok(format!("Edited issue {key}"))
}

async fn execute_transition_issue(
    issue: Issue,
    actor: &User,
    action: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
    let transition_id = action.get("transition_id").and_then(Value::as_u64);
    let mut to_status_id = action.get("to_status_id").and_then(Value::as_u64);

    if to_status_id.is_none()
        && let Some(status_name) = action.get("status_name").and_then(Value::as_str)
    {
        let statuses = Status::query()
            .filter(Status::organization_id.eq(issue.organization_id))
            .get()
            .await?;
        to_status_id = statuses
            .into_iter()
            .find(|s| s.name.eq_ignore_ascii_case(status_name) || s.slug.eq_ignore_ascii_case(status_name))
            .map(|s| s.id);
    }

    let key = issue.key.clone();
    let updated = WorkflowEngine::execute_transition(
        issue,
        actor,
        TransitionInput {
            transition_id,
            to_status_id,
            ..Default::default()
        },
        next_depth,
    )
    .await
    .map_err(|err| laravel::Error::msg(format!("Transition failed on {key}: {err:?}")))?;

    Ok(format!("Transitioned {key} to status {}", updated.status_id))
}

async fn execute_assign_issue(
    mut rule: AutomationRule,
    issue: Issue,
    actor: &User,
    action: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
    let mode = action.get("mode").and_then(Value::as_str).unwrap_or("specific");

    let target_user_id: Option<u64> = match mode {
        "specific" => action.get("user_id").and_then(Value::as_u64),
        "round_robin" => {
            let candidates = resolve_candidate_users(&rule, &issue, action).await?;
            if candidates.is_empty() {
                None
            } else {
                let cursor = rule
                    .trigger_config
                    .get("round_robin_cursor")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                let chosen = candidates[cursor % candidates.len()];
                let next_cursor = (cursor + 1) % candidates.len();
                let mut cfg = rule.trigger_config.as_object().cloned().unwrap_or_default();
                cfg.insert("round_robin_cursor".to_owned(), json!(next_cursor));
                update!(rule {
                    trigger_config: Value::Object(cfg),
                })
                .await?;
                Some(chosen)
            }
        }
        "balanced_workload" => {
            let candidates = resolve_candidate_users(&rule, &issue, action).await?;
            if candidates.is_empty() {
                None
            } else {
                let done_status_ids: HashSet<u64> = Status::query()
                    .filter(
                        Status::organization_id.eq(issue.organization_id) & Status::category.eq(StatusCategory::Done),
                    )
                    .pluck(Status::id)
                    .await?
                    .into_iter()
                    .collect();

                let org_issues = Issue::query()
                    .filter(Issue::organization_id.eq(issue.organization_id) & Issue::assignee_id.is_in(&candidates))
                    .get()
                    .await?;
                let mut open_counts: HashMap<u64, usize> = candidates.iter().map(|&id| (id, 0)).collect();
                for iss in org_issues {
                    if !done_status_ids.contains(&iss.status_id)
                        && let Some(aid) = iss.assignee_id
                        && let Some(cnt) = open_counts.get_mut(&aid)
                    {
                        *cnt += 1;
                    }
                }
                candidates
                    .into_iter()
                    .min_by_key(|uid| open_counts.get(uid).copied().unwrap_or(0))
            }
        }
        _ => action.get("user_id").and_then(Value::as_u64),
    };

    let key = issue.key.clone();
    let Some(chosen_id) = target_user_id else {
        return Ok(format!("Skipped assign on {key}: no eligible assignable candidate"));
    };

    update_issue(
        issue,
        actor,
        UpdateIssueParams {
            assignee_id: Sometimes::Present(Some(chosen_id)),
            ..Default::default()
        },
        next_depth,
    )
    .await?;

    Ok(format!("Assigned {key} to user {chosen_id}"))
}

async fn resolve_candidate_users(rule: &AutomationRule, issue: &Issue, action: &Value) -> laravel::Result<Vec<u64>> {
    let project = Project::find_or_fail(issue.project_id).await?;

    let mut raw_ids: Vec<u64> = if let Some(arr) = action.get("candidate_user_ids").and_then(Value::as_array)
        && !arr.is_empty()
    {
        arr.iter().filter_map(Value::as_u64).collect()
    } else if let Some(gid) = action.get("group_id").and_then(Value::as_u64) {
        let valid_group = Group::query()
            .filter(Group::id.eq(gid) & Group::organization_id.eq(rule.organization_id))
            .exists()
            .await?;
        if !valid_group {
            return Ok(Vec::new());
        }
        GroupMember::query()
            .filter(GroupMember::group_id.eq(gid))
            .order_by(GroupMember::user_id.asc())
            .pluck(GroupMember::user_id)
            .await?
    } else if let Some(rid) = action.get("role_id").and_then(Value::as_u64) {
        let valid_role = ProjectRole::query()
            .filter(ProjectRole::id.eq(rid) & ProjectRole::organization_id.eq(rule.organization_id))
            .exists()
            .await?;
        if !valid_role {
            return Ok(Vec::new());
        }
        ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(issue.project_id)
                    & ProjectRoleAssignment::project_role_id.eq(rid)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::User),
            )
            .order_by(ProjectRoleAssignment::subject_id.asc())
            .pluck(ProjectRoleAssignment::subject_id)
            .await?
    } else {
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(rule.organization_id))
            .order_by(OrganizationMember::user_id.asc())
            .pluck(OrganizationMember::user_id)
            .await?
    };

    raw_ids.sort_unstable();
    raw_ids.dedup();
    if raw_ids.is_empty() {
        return Ok(Vec::new());
    }

    let users = User::find_many(raw_ids).await?;
    let mut by_id: HashMap<u64, User> = users.into_iter().map(|u| (u.id, u)).collect();
    let mut sorted_ids: Vec<u64> = by_id.keys().copied().collect();
    sorted_ids.sort_unstable();

    let mut assignable = Vec::new();
    for uid in sorted_ids {
        if let Some(u) = by_id.remove(&uid)
            && u.suspended_at.is_none()
            && PermissionService::can_project(&u, &project, ProjectPermission::AssignableUser).await?
        {
            assignable.push(uid);
        }
    }

    Ok(assignable)
}

async fn execute_create_subtasks(
    parent: Issue,
    actor: &User,
    action: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
    let project = Project::find_or_fail(parent.project_id).await?;
    let subtask_type = IssueType::subtask_for_project(&project).await?.or_abort(422)?;

    let specs = action
        .get("subtasks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_else(|| {
            action
                .get("summary")
                .and_then(Value::as_str)
                .map(|s| vec![json!({ "summary": s })])
                .unwrap_or_default()
        });

    let mut created_keys = Vec::new();
    for spec in specs {
        let raw_sum = spec
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("Automated Sub-task");
        let summary = render_template(raw_sum, &parent);
        let type_id = spec
            .get("issue_type_id")
            .and_then(Value::as_u64)
            .unwrap_or(subtask_type.id);
        let assignee_id = spec.get("assignee_id").and_then(Value::as_u64);

        let created = create_issue_with_options(
            CreateIssueParams {
                project: project.clone(),
                reporter: actor.clone(),
                issue_type_id: type_id,
                status_id: None,
                priority_id: Some(parent.priority_id),
                summary,
                description_json: None,
                assignee_id,
                team_id: parent.team_id,
                parent_id: Some(parent.id),
                epic_id: parent.epic_id,
                story_points: None,
                original_estimate_minutes: None,
                start_date: None,
                due_date: None,
                labels: Vec::new(),
                component_ids: Vec::new(),
                fix_version_ids: Vec::new(),
                affects_version_ids: Vec::new(),
                automation_depth: next_depth,
            },
            parent.sprint_id,
            serde_json::Map::new(),
            parent.security_level_id,
        )
        .await?;
        created_keys.push(created.key);
    }

    Ok(format!("Created sub-tasks: {}", created_keys.join(", ")))
}

async fn execute_add_comment(
    issue: Issue,
    actor: &User,
    action: &Value,
    trigger_payload: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
    let raw_body = action.get("body").and_then(Value::as_str).unwrap_or("Automated update");
    let mut rendered = render_template(raw_body, &issue);
    if let Some(ev) = trigger_payload.get("event").and_then(Value::as_str) {
        rendered = rendered.replace("{{trigger.event}}", ev);
    }
    let body_json = tiptap::plain_text_to_doc(&rendered);
    let excerpt: String = rendered.chars().take(180).collect();

    let comment = db::transaction(async |_| {
        let c = create!(Comment {
            issue_id: issue.id,
            author_id: actor.id,
            body_json,
            body_text: &rendered,
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(actor.id),
            action: ActivityAction::Commented,
            field_name: Some("comment"),
            new_value: Some(json!(c.id)),
            new_display: Some(excerpt.clone()),
            created_at: laravel::now(),
        })
        .await?;

        Ok(c)
    })
    .await?;

    let _ = broadcast::event(IssueCommented {
        issue_id: issue.id,
        comment_id: comment.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id: actor.id,
        excerpt,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: next_depth,
    })
    .await;

    Ok(format!("Added comment #{} on {}", comment.id, issue.key))
}

async fn execute_send_email(
    organization_id: u64,
    issue: Option<&Issue>,
    actor: &User,
    action: &Value,
    _trigger_payload: &Value,
) -> laravel::Result<String> {
    let to_spec = action.get("to").and_then(Value::as_str).unwrap_or("assignee");
    let raw_subject = action
        .get("subject")
        .and_then(Value::as_str)
        .unwrap_or("Automation Alert");
    let raw_body = action
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("An automation rule executed.");

    let (issue_key, subject, body, issue_url) = if let Some(iss) = issue {
        let base_url = laravel::config().app.url.trim_end_matches('/').to_owned();
        (
            iss.key.clone(),
            render_template(raw_subject, iss),
            render_template(raw_body, iss),
            format!("{base_url}/browse/{}", iss.key),
        )
    } else {
        (
            "AUTOMATION".to_owned(),
            raw_subject.to_owned(),
            raw_body.to_owned(),
            laravel::config().app.url.clone(),
        )
    };

    let mut recipients: Vec<String> = Vec::new();
    match to_spec {
        "assignee" => {
            if let Some(aid) = issue.and_then(|i| i.assignee_id)
                && let Some(u) = User::find(aid).await?
            {
                recipients.push(u.email);
            }
        }
        "reporter" => {
            if let Some(rid) = issue.map(|i| i.reporter_id)
                && let Some(u) = User::find(rid).await?
            {
                recipients.push(u.email);
            }
        }
        "watchers" => {
            if let Some(iss) = issue {
                let ids = IssueWatcher::watcher_ids(iss.id).await?;
                if !ids.is_empty() {
                    for u in User::find_many(ids).await? {
                        recipients.push(u.email);
                    }
                }
            }
        }
        "project_lead" => {
            if let Some(iss) = issue
                && let Some(proj) = Project::find(iss.project_id).await?
                && let Some(lid) = proj.lead_id
                && let Some(u) = User::find(lid).await?
            {
                recipients.push(u.email);
            }
        }
        email_addr if email_addr.contains('@') => {
            for part in email_addr.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                recipients.push(part.to_owned());
            }
        }
        _ => {
            let _ = organization_id;
        }
    }

    for email in &recipients {
        mail::to(email.as_str())
            .send(IssueNotificationMail {
                issue_key: issue_key.clone(),
                title: subject.clone(),
                actor_name: actor.name.clone(),
                body: body.clone(),
                issue_url: issue_url.clone(),
                message_id: None,
                reply_to: None,
            })
            .await?;

        dev_mailbox::record(
            email,
            format!("[Compasify] {issue_key}: {subject}"),
            "automation_email",
            Some(issue_url.clone()),
            None,
            body.clone(),
        );
    }

    Ok(format!("Sent automation email to {} recipient(s)", recipients.len()))
}

async fn execute_send_webhook(
    issue: Option<&Issue>,
    action: &Value,
    trigger_payload: &Value,
) -> laravel::Result<String> {
    let url = action
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| workflow::fatal(laravel::Error::msg("Missing webhook URL")))?;

    if let Err(msg) = validate_outbound_url_for_delivery(url).await {
        return Err(workflow::fatal(laravel::Error::msg(msg)));
    }

    let channel_type = action.get("channel_type").and_then(Value::as_str).unwrap_or("http");
    let raw_msg = action
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("Compasify automation rule triggered for {{issue.key}}: {{issue.summary}}");
    let rendered_msg = match issue {
        Some(iss) => render_template(raw_msg, iss),
        None => raw_msg.to_owned(),
    };

    let body = match channel_type {
        "slack" => json!({ "text": rendered_msg }),
        "discord" => json!({ "content": rendered_msg }),
        _ => {
            if let Some(custom) = action.get("payload").filter(|v| !v.is_null()) {
                custom.clone()
            } else {
                json!({
                    "message": rendered_msg,
                    "issue": issue.map(|i| json!({ "id": i.id, "key": i.key, "summary": i.summary })),
                    "trigger": trigger_payload,
                })
            }
        }
    };

    let resp = client::post(url).redact_url().json(body).ensure_successful().await?;

    Ok(format!("Sent {channel_type} webhook (HTTP {})", resp.status().as_u16()))
}

async fn execute_plugin_action(
    rule: &AutomationRule,
    issue: Option<&Issue>,
    action: &Value,
) -> laravel::Result<String> {
    let plugin_id = action
        .get("plugin_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| workflow::fatal(laravel::Error::msg("Missing plugin_id on plugin_action step")))?;
    let action_id = action
        .get("action_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| workflow::fatal(laravel::Error::msg("Missing action_id on plugin_action step")))?;

    let mut params = action.get("params").cloned().unwrap_or_else(|| json!({}));
    if let (Some(iss), Some(obj)) = (issue, params.as_object_mut()) {
        for val in obj.values_mut() {
            if let Some(s) = val.as_str() {
                *val = Value::String(render_template(s, iss));
            }
        }
        obj.entry("issue_key").or_insert_with(|| json!(iss.key));
        obj.entry("issue_id").or_insert_with(|| json!(iss.id));
    }

    let project_id = issue.map(|i| i.project_id).or(rule.project_id);
    let result =
        PluginService::execute_automation_action(rule.organization_id, project_id, plugin_id, action_id, params)
            .await?;

    if result.status == "failed" {
        return Err(laravel::Error::msg(result.detail));
    }

    Ok(result.detail)
}

async fn execute_send_chat_message(
    rule: &AutomationRule,
    issue: Option<&Issue>,
    action: &Value,
) -> laravel::Result<String> {
    let params = action.get("params").unwrap_or(action);
    let raw_channel = params
        .get("channel")
        .or_else(|| params.get("channel_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("#general");
    let raw_text = params
        .get("text")
        .or_else(|| params.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("Compasify automation notification for {{issue.key}}: {{issue.summary}}");
    let raw_title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Automation Alert: {{issue.key}}");

    let (channel, text, title, issue_key, issue_url) = if let Some(iss) = issue {
        let base_url = laravel::config().app.url.trim_end_matches('/').to_owned();
        (
            render_template(raw_channel, iss),
            render_template(raw_text, iss),
            render_template(raw_title, iss),
            Some(iss.key.clone()),
            Some(format!("{base_url}/browse/{}", iss.key)),
        )
    } else {
        (
            raw_channel.to_owned(),
            raw_text.to_owned(),
            raw_title.to_owned(),
            None,
            None,
        )
    };

    if let Some(conn_id) = params.get("chat_connection_id").and_then(Value::as_u64) {
        let conn = ChatConnection::first_where(
            ChatConnection::id.eq(conn_id)
                & ChatConnection::organization_id.eq(rule.organization_id)
                & ChatConnection::is_active.eq(true),
        )
        .await?
        .ok_or_else(|| workflow::fatal(laravel::Error::msg("Active ChatConnection not found in organization")))?;

        let ctx = ChatOpsService::build_context(&conn)?;
        let started = Instant::now();
        let notif = integration_chat::ChatNotificationPayload {
            event_type: "automation".to_owned(),
            title,
            body: text,
            issue_key,
            issue_url,
            status: None,
            priority: None,
            assignee: None,
            actor: Some("Automation".to_owned()),
            color: Some("#0C66E4".to_owned()),
        };
        let res = integration_chat::ChatOpsPlugin::new()
            .send_notification(&ctx, &channel, &notif)
            .await;
        let duration_ms = started.elapsed().as_millis() as i32;
        return match res {
            Ok(receipt) => {
                record_delivery_log(
                    rule.organization_id,
                    "slack-chatops",
                    "outbound",
                    "automation.send_chat_message",
                    None,
                    Some(200),
                    Some(duration_ms),
                    json!({ "channel": channel, "message_id": receipt.message_id }),
                    None,
                )
                .await;
                Ok(format!("Sent ChatOps message to {channel} ({})", receipt.message_id))
            }
            Err(err) => {
                let msg = err.to_string();
                record_delivery_log(
                    rule.organization_id,
                    "slack-chatops",
                    "outbound",
                    "automation.send_chat_message",
                    None,
                    Some(502),
                    Some(duration_ms),
                    json!({ "channel": channel }),
                    Some(msg.clone()),
                )
                .await;
                Err(laravel::Error::msg(msg))
            }
        };
    }

    let mut plugin_params = json!({
        "channel": channel,
        "text": text,
        "title": title,
    });
    if let Some(url) = params
        .get("url")
        .or_else(|| params.get("webhook_url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        plugin_params["url"] = Value::String(url.to_owned());
    }
    if let Some(ik) = issue_key {
        plugin_params["issue_key"] = Value::String(ik);
    }
    if let Some(iu) = issue_url {
        plugin_params["issue_url"] = Value::String(iu);
    }

    let project_id = issue.map(|i| i.project_id).or(rule.project_id);
    if let Ok(result) = PluginService::execute_automation_action(
        rule.organization_id,
        project_id,
        "slack-chatops",
        "send_chat_message",
        plugin_params.clone(),
    )
    .await
    {
        if result.status == "failed" {
            return Err(laravel::Error::msg(result.detail));
        }
        return Ok(result.detail);
    }

    // Fallback: direct SSRF-validated webhook URL via SelfHostedHttpClient (DNS-pinned, no redirects)
    let target_url = plugin_params
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| workflow::fatal(laravel::Error::msg("Missing chat_connection_id or webhook url")))?;
    let validated = validate_outbound_url_for_delivery_with_allowlist(target_url, &[])
        .await
        .map_err(|msg| workflow::fatal(laravel::Error::msg(msg)))?;
    let http_client = integration_sdk::SelfHostedHttpClient::build_client(
        &integration_sdk::SelfHostedTlsConfig::default(),
        Some(&validated),
    )
    .map_err(|err| workflow::fatal(laravel::Error::msg(err.to_string())))?;
    let resp = http_client
        .post(&validated.url)
        .json(&json!({ "channel": channel, "text": text }))
        .send()
        .await
        .map_err(|err| laravel::Error::msg(format!("ChatOps webhook request failed: {err}")))?;
    let status_code = resp.status().as_u16();
    if !resp.status().is_success() {
        return Err(laravel::Error::msg(format!(
            "ChatOps webhook returned HTTP {status_code}"
        )));
    }
    Ok(format!("Sent ChatOps message (HTTP {status_code})"))
}

async fn execute_create_confluence_page(
    rule: &AutomationRule,
    issue: Option<&Issue>,
    action: &Value,
) -> laravel::Result<String> {
    let params = action.get("params").unwrap_or(action);
    let raw_space = params.get("space_key").and_then(Value::as_str).unwrap_or("ENG");
    let raw_title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("{{issue.key}}: {{issue.summary}}");
    let raw_md = params
        .get("content_markdown")
        .or_else(|| params.get("content"))
        .or_else(|| params.get("body"))
        .and_then(Value::as_str)
        .unwrap_or("Automated documentation page for {{issue.key}}.");
    let parent_id = params
        .get("parent_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let (space_key, title, content_markdown) = if let Some(iss) = issue {
        (
            render_template(raw_space, iss),
            render_template(raw_title, iss),
            render_template(raw_md, iss),
        )
    } else {
        (raw_space.to_owned(), raw_title.to_owned(), raw_md.to_owned())
    };

    let inst = if let Some(cid) = params.get("confluence_instance_id").and_then(Value::as_u64) {
        let found = ConfluenceInstance::first_where(
            ConfluenceInstance::id.eq(cid)
                & ConfluenceInstance::organization_id.eq(rule.organization_id)
                & ConfluenceInstance::is_active.eq(true),
        )
        .await?
        .ok_or_else(|| {
            workflow::fatal(laravel::Error::msg(format!(
                "Active ConfluenceInstance #{cid} not found in organization"
            )))
        })?;
        Some(found)
    } else {
        ConfluenceInstance::query()
            .filter(
                ConfluenceInstance::organization_id.eq(rule.organization_id) & ConfluenceInstance::is_active.eq(true),
            )
            .order_by(ConfluenceInstance::id.asc())
            .first()
            .await?
    };

    if let Some(instance) = inst {
        let ctx = ConfluenceService::build_context(&instance)?;
        let started = Instant::now();
        let res = integration_confluence::ConfluenceClient::new()
            .create_page(
                &ctx,
                integration_sdk::CreateWikiPageInput {
                    space_key: space_key.clone(),
                    parent_id: parent_id.clone(),
                    title: title.clone(),
                    content_markdown: content_markdown.clone(),
                },
            )
            .await;
        let duration_ms = started.elapsed().as_millis() as i32;
        return match res {
            Ok(page) => {
                record_delivery_log(
                    rule.organization_id,
                    "confluence-wiki",
                    "outbound",
                    "automation.create_confluence_page",
                    Some(page.url.clone()),
                    Some(201),
                    Some(duration_ms),
                    json!({ "page_id": page.id, "space_key": page.space_key, "title": page.title }),
                    None,
                )
                .await;
                Ok(format!("Created Confluence page '{}' (id {})", page.title, page.id))
            }
            Err(err) => {
                let msg = err.to_string();
                record_delivery_log(
                    rule.organization_id,
                    "confluence-wiki",
                    "outbound",
                    "automation.create_confluence_page",
                    Some(instance.base_url.clone()),
                    Some(502),
                    Some(duration_ms),
                    json!({ "space_key": space_key, "title": title }),
                    Some(msg.clone()),
                )
                .await;
                Err(laravel::Error::msg(msg))
            }
        };
    }

    let project_id = issue.map(|i| i.project_id).or(rule.project_id);
    let result = PluginService::execute_automation_action(
        rule.organization_id,
        project_id,
        "confluence-wiki",
        "create_confluence_page",
        json!({
            "space_key": space_key,
            "parent_id": parent_id,
            "title": title,
            "content_markdown": content_markdown,
        }),
    )
    .await?;

    if result.status == "failed" {
        return Err(laravel::Error::msg(result.detail));
    }
    Ok(result.detail)
}

fn render_template(template: &str, issue: &Issue) -> String {
    template
        .replace("{{issue.key}}", &issue.key)
        .replace("{{issue.summary}}", &issue.summary)
        .replace("{{issue.id}}", &issue.id.to_string())
        .replace(
            "{{issue.story_points}}",
            &issue.story_points.map(|p| p.to_string()).unwrap_or_default(),
        )
}
