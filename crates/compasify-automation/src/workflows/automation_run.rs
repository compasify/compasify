use std::collections::{HashMap, HashSet};
use std::time::Instant;

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::client;
use laravel::mail;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::queue::Queueable;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use laravel::workflow::{self, Run, RunId, workflow};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_automation_subtask, create_issue};
use crate::actions::issues::update::{UpdateIssueParams, authorize_issue_edit, update_issue_from_automation};
use crate::events::IssueCommented;
use crate::listeners::automation_triggers::matches_trigger_config;
use crate::mail::IssueNotificationMail;
use crate::models::{
    ActivityAction, AutomationDelayedStep, AutomationRule, AutomationRulePolicy, AutomationRuleRun,
    AutomationRunStatus, ChatConnection, Comment, ConfluenceInstance, Group, GroupMember, Issue, IssueActivity,
    IssueLink, IssueLinkType, IssuePolicy, IssueType, IssueWatcher, OrganizationMember, Page, PagePolicy, Priority,
    Project, ProjectPermission, ProjectPolicy, ProjectRole, ProjectRoleAssignment, Resolution, Sprint, Status,
    StatusCategory, SubjectType, User, Version,
};
use crate::services::dev_mailbox;
use crate::services::docs_automation;
use crate::services::enterprise_integrations::{ChatOpsService, ConfluenceService, record_delivery_log};
use crate::services::jql_executor::JqlExecutor;
use crate::services::permissions::PermissionService;
use crate::services::plugin_registry::PluginService;
use crate::services::smart_values::SmartValueContext;
use crate::services::tiptap;
use crate::services::workflow_engine::{TransitionInput, WorkflowEngine};
use crate::support::provenance::{self, ActorType};

pub const MAX_AUTOMATION_DEPTH: u8 = 3;
pub(crate) const AUTHENTICATED_WEBHOOK_EVENT: &str = "incoming_webhook_v2";
const MAX_RULE_VALUES: usize = 4_096;
const MAX_RULE_DEPTH: usize = 12;
const MAX_RULE_TEXT_BYTES: usize = 64 * 1024;
const MAX_RELATED_ISSUES: usize = 200;
const MAX_PLANNED_ACTIONS: usize = 200;
const MAX_SUBTASKS_PER_ACTION: usize = 20;

fn action_cost(action: &Value) -> usize {
    if action.get("type").and_then(Value::as_str) == Some("create_subtasks") {
        return action
            .get("subtasks")
            .and_then(Value::as_array)
            .map_or(1, |specs| specs.len().max(1));
    }
    1
}

pub(crate) fn validate_rule_tree(rule_tree: &Value) -> laravel::Result<()> {
    if !AutomationRule::within_json_budget(rule_tree, MAX_RULE_DEPTH, MAX_RULE_VALUES, MAX_RULE_TEXT_BYTES) {
        invalid!(rule_tree => "The automation rule is too complex.");
    }

    if !rule_tree.is_object() {
        invalid!(rule_tree => "An automation rule must be an object.");
    }
    let mut actions = validate_rule_nodes(rule_tree)?;
    for branch in rule_nodes(rule_tree, "branches")? {
        if !branch.is_object() || !valid_relation(branch) {
            invalid!(rule_tree => "Unsupported automation branch.");
        }
        actions += validate_rule_nodes(branch)?;
    }
    if actions > MAX_PLANNED_ACTIONS {
        invalid!(rule_tree => "Too many actions in the automation rule.");
    }
    Ok(())
}

fn rule_nodes<'a>(tree: &'a Value, key: &str) -> laravel::Result<&'a [Value]> {
    match tree.get(key) {
        None => Ok(&[]),
        Some(Value::Array(nodes)) => Ok(nodes),
        _ => invalid!(rule_tree => format!("Automation {key} must be a list.")),
    }
}

fn valid_relation(node: &Value) -> bool {
    node.get("relation").is_none_or(|value| {
        matches!(
            value.as_str(),
            Some("parent" | "sub_tasks" | "epic_stories" | "linked_issues")
        )
    })
}

fn nonblank_text(value: &Value) -> bool {
    value.as_str().is_some_and(|text| !text.trim().is_empty())
}

fn positive_id(value: &Value) -> bool {
    value.as_u64().is_some_and(|id| id > 0)
}

fn valid_edit_fields(fields: &Value) -> bool {
    fields.is_object()
        && ["summary", "priority", "resolution"]
            .iter()
            .all(|key| fields.get(key).is_none_or(Value::is_string))
        && fields.get("priority_id").is_none_or(positive_id)
        && fields
            .get("resolution_id")
            .is_none_or(|value| value.is_null() || positive_id(value))
        && fields
            .get("story_points")
            .is_none_or(|value| value.is_null() || value.is_number())
        && fields
            .get("due_date")
            .is_none_or(|value| value.is_null() || value.as_str().is_some_and(|date| date.parse::<Date>().is_ok()))
        && fields.get("labels").is_none_or(|value| {
            value
                .as_array()
                .is_some_and(|labels| labels.iter().all(Value::is_string))
        })
        && fields.get("custom_fields").is_none_or(Value::is_object)
}

fn validate_rule_nodes(tree: &Value) -> laravel::Result<usize> {
    for condition in rule_nodes(tree, "conditions")? {
        validate_condition_node(condition)?;
    }
    let actions = rule_nodes(tree, "actions")?;
    let mut cost = 0;
    for action in actions {
        if !matches!(
            action.get("type").and_then(Value::as_str),
            Some(
                "edit_issue"
                    | "transition_issue"
                    | "assign"
                    | "create_subtasks"
                    | "add_comment"
                    | "send_email"
                    | "send_webhook"
                    | "send_chat_message"
                    | "create_confluence_page"
                    | "plugin_action"
                    | "invoke_app_tool"
                    | "create_doc_from_template"
                    | "attach_label"
                    | "move_to_archive"
                    | "request_approval"
                    | "send_notification"
                    | "sync_project_memory"
                    | "delay"
                    | "if_else"
                    | "lookup_issues"
                    | "create_issue"
                    | "ai_evaluate"
            )
        ) {
            invalid!(rule_tree => "Unsupported automation action.");
        }
        let action_type_name = action.get("type").and_then(Value::as_str).unwrap_or_default();
        if docs_automation::is_docs_action_type(action_type_name) {
            if let Err(msg) = docs_automation::validate_docs_action(action_type_name, action) {
                invalid!(rule_tree => msg);
            }
        }
        let valid_parameters = match action.get("type").and_then(Value::as_str) {
            Some("assign") => action.get("mode").is_none_or(|value| {
                matches!(
                    value.as_str(),
                    Some("specific" | "round_robin" | "balanced_workload" | "agent")
                )
            }),
            Some("edit_issue") => valid_edit_fields(action.get("fields").unwrap_or(action)),
            Some("send_webhook") => action.get("url").is_some_and(nonblank_text),
            Some("plugin_action") => {
                action.get("plugin_id").is_some_and(nonblank_text)
                    && action.get("action_id").is_some_and(nonblank_text)
                    && action.get("params").is_none_or(Value::is_object)
            }
            Some("invoke_app_tool") => {
                action.get("app_id").is_some_and(nonblank_text)
                    && action.get("tool_name").is_some_and(nonblank_text)
                    && action.get("arguments").is_none_or(Value::is_object)
            }
            Some("lookup_issues") => action.get("jql").is_some_and(nonblank_text),
            Some("create_issue") => action.get("summary").is_some_and(nonblank_text),
            Some("ai_evaluate") => action.get("prompt").is_some_and(nonblank_text),
            Some("delay") => {
                action.get("minutes").is_none_or(|v| v.as_i64().is_some_and(|n| n >= 0))
                    && action.get("hours").is_none_or(|v| v.as_i64().is_some_and(|n| n >= 0))
                    && action.get("days").is_none_or(|v| v.as_i64().is_some_and(|n| n >= 0))
            }
            Some("if_else") => {
                action.get("conditions").is_none_or(Value::is_array)
                    && action.get("then_actions").is_none_or(Value::is_array)
                    && action.get("else_actions").is_none_or(Value::is_array)
            }
            _ => true,
        };
        if !valid_parameters {
            invalid!(rule_tree => "Malformed automation action parameters.");
        }
        let units = action_cost(action);
        if action.get("type").and_then(Value::as_str) == Some("create_subtasks")
            && (units > MAX_SUBTASKS_PER_ACTION
                || action
                    .get("subtasks")
                    .is_some_and(|specs| !specs.as_array().is_some_and(|specs| specs.iter().all(Value::is_object))))
        {
            invalid!(rule_tree => "Invalid or oversized automation subtask list.");
        }
        cost += units;
    }
    Ok(cost)
}

fn validate_condition_node(condition: &Value) -> laravel::Result<()> {
    match condition.get("type").and_then(Value::as_str) {
        Some("jql") => {
            if !condition
                .get("jql")
                .and_then(Value::as_str)
                .is_some_and(|query| !query.trim().is_empty() && jql::parse_jql(query).is_ok())
            {
                invalid!(rule_tree => "Invalid automation JQL condition.");
            }
        }
        Some("issue_fields") => {
            let field = condition.get("field").and_then(Value::as_str).unwrap_or_default();
            if !matches!(
                field,
                "summary"
                    | "status_id"
                    | "status"
                    | "status_category"
                    | "priority_id"
                    | "priority"
                    | "issue_type_id"
                    | "issue_type"
                    | "issuetype"
                    | "assignee_id"
                    | "assignee"
                    | "story_points"
                    | "labels"
            ) && !field
                .strip_prefix("cf_")
                .is_some_and(|id| id.parse::<u64>().is_ok_and(|id| id > 0))
            {
                invalid!(rule_tree => "Unsupported automation issue field.");
            }
            if !condition.get("operator").is_none_or(|value| {
                matches!(
                    value.as_str(),
                    Some("eq" | "ne" | "in" | "contains" | "gt" | "gte" | "lt" | "lte" | "is_empty" | "not_empty")
                )
            }) || condition.get("operator").and_then(Value::as_str) == Some("in")
                && !condition.get("value").is_some_and(Value::is_array)
            {
                invalid!(rule_tree => "Invalid automation issue field comparison.");
            }
        }
        Some("user_condition") => {
            if !condition
                .get("user_field")
                .is_none_or(|value| matches!(value.as_str(), Some("actor" | "assignee" | "reporter")))
                || !condition.get("check").is_none_or(|value| {
                    matches!(
                        value.as_str(),
                        Some("is_empty" | "not_empty" | "is_user" | "in_group" | "in_role")
                    )
                })
                || matches!(
                    condition.get("check").and_then(Value::as_str),
                    Some("is_user" | "in_group" | "in_role")
                ) && !condition
                    .get("target_id")
                    .and_then(Value::as_u64)
                    .is_some_and(|id| id > 0)
            {
                invalid!(rule_tree => "Unsupported automation user check.");
            }
        }
        Some("related_issues") if valid_relation(condition) => {
            if !condition
                .get("match")
                .is_none_or(|value| matches!(value.as_str(), Some("exists" | "none" | "all" | "any")))
            {
                invalid!(rule_tree => "Unsupported related issue match mode.");
            }
            if !condition.get("jql").is_none_or(|value| {
                value
                    .as_str()
                    .is_some_and(|query| query.trim().is_empty() || jql::parse_jql(query).is_ok())
            }) {
                invalid!(rule_tree => "Invalid related issue JQL condition.");
            }
            if let Some(nested) = condition.get("condition") {
                validate_condition_node(nested)?;
            }
        }
        Some(cond_type) if docs_automation::is_docs_condition_type(cond_type) => {
            if let Err(msg) = docs_automation::validate_docs_condition(cond_type, condition) {
                invalid!(rule_tree => msg);
            }
        }
        _ => invalid!(rule_tree => "Unsupported automation condition."),
    }
    Ok(())
}

#[derive(Default)]
struct RelatedIssueScope {
    inspected: usize,
    conditions: usize,
    ids: HashSet<u64>,
}

impl RelatedIssueScope {
    fn attach_to(&self, trigger_log: &mut Value) {
        let mut ids: Vec<_> = self.ids.iter().copied().collect();
        ids.sort_unstable();
        trigger_log["related_issue_ids"] = json!(ids);
    }
}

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
    #[serde(default)]
    target_issue_key: Option<String>,
    #[serde(default)]
    target_page_id: Option<u64>,
    action: Value,
}

enum AutomationSubject {
    Issue(Issue),
    Page(Page),
    Sprint,
    Release,
    None,
}

impl AutomationSubject {
    fn as_issue(&self) -> Option<&Issue> {
        match self {
            Self::Issue(issue) => Some(issue),
            _ => None,
        }
    }

    fn as_page(&self) -> Option<&Page> {
        match self {
            Self::Page(page) => Some(page),
            _ => None,
        }
    }
}

struct FailedAction<'a> {
    item: &'a PlannedAction,
    step_name: &'a str,
    action_type: &'a str,
    error: &'a laravel::Error,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target_page_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_page_ids: Option<Vec<u64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lookup_issues: Option<Vec<Value>>,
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
        if plan.steps.iter().map(|step| action_cost(&step.action)).sum::<usize>() > MAX_PLANNED_ACTIONS {
            return Err(laravel::Error::msg("Too many automation actions would run"));
        }

        let mut logs = plan.initial_logs;
        let mut had_failure = false;
        let mut max_attempts = 1_i32;
        let mut active_created_page_id: Option<u64> = None;
        let mut lookup_issues_ctx: Vec<Value> = Vec::new();
        let all_steps = plan.steps;

        for (step_pos, item) in all_steps.iter().enumerate() {
            let mut step_item = item.clone();
            if step_item.target_page_id.is_none() && active_created_page_id.is_some() {
                step_item.target_page_id = active_created_page_id;
            }
            if !lookup_issues_ctx.is_empty()
                && let Some(obj) = step_item.action.as_object_mut()
            {
                obj.insert("_lookup_issues".to_owned(), Value::Array(lookup_issues_ctx.clone()));
            }
            let action_type = step_item
                .action
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let step_name = format!("action_{}_{}", step_item.index, action_type);

            if action_type == "delay" {
                let remaining: Vec<PlannedAction> = all_steps[step_pos + 1..].to_vec();
                let delay_log = run
                    .step(
                        &step_name,
                        Box::pin(self.schedule_delay_step(&step_item, remaining, lookup_issues_ctx.clone())),
                    )
                    .await?;
                logs.push(serde_json::to_value(delay_log).unwrap_or_else(|_| json!({})));
                break;
            }

            let res = run
                .step(&step_name, Box::pin(self.execute_action_step(&step_item)))
                .tries(3)
                .backoff([1.seconds(), 5.seconds()])
                .await;

            match res {
                Ok(log) => {
                    max_attempts = max_attempts.max(log.attempts);
                    if log.status == "failed" {
                        had_failure = true;
                    }
                    if let Some(found) = log.lookup_issues.clone() {
                        lookup_issues_ctx = found;
                    }
                    if let Some(created_id) = log
                        .created_page_ids
                        .as_ref()
                        .and_then(|ids| ids.last().copied())
                        .or_else(|| {
                            if action_type == "create_doc_from_template" {
                                log.target_page_id
                            } else {
                                None
                            }
                        })
                    {
                        active_created_page_id = Some(created_id);
                    }
                    logs.push(serde_json::to_value(log).unwrap_or_else(|_| json!({})));
                }
                Err(err) => {
                    let _ = run
                        .step(
                            format!("record_error_{}", step_item.index),
                            Box::pin(self.record_action_error(
                                run.id(),
                                started_epoch,
                                logs,
                                max_attempts,
                                FailedAction {
                                    item: &step_item,
                                    step_name: &step_name,
                                    action_type: &action_type,
                                    error: &err,
                                },
                            )),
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
            let attempts = run_rec.attempts.max(1);
            update!(run_rec {
                status: AutomationRunStatus::Failed,
                duration_ms: Some(elapsed),
                attempts,
                error_message: Some(error.to_string()),
                finished_at: Some(now),
            })
            .await?;
        }
        Ok(())
    }
}

impl AutomationRunWorkflow {
    async fn record_action_error(
        &self,
        run_id: RunId,
        started_epoch: i64,
        mut logs: Vec<Value>,
        max_attempts: i32,
        failure: FailedAction<'_>,
    ) -> laravel::Result<()> {
        let FailedAction {
            item,
            step_name,
            action_type,
            error,
        } = failure;
        let attempts = workflow::find(run_id).await?.and_then(|run| {
            run.steps()
                .iter()
                .find(|step| step.name() == step_name)
                .map(|step| step.tries() as i32)
        });
        let detail = error.to_string();
        logs.push(json!({
            "step": step_name,
            "branch": item.branch_label,
            "action_type": action_type,
            "target_issue_id": item.target_issue_id,
            "status": "failed",
            "duration_ms": 0,
            "attempts": attempts,
            "detail": detail,
        }));
        self.finalize_run(
            started_epoch,
            logs,
            true,
            Some(detail),
            max_attempts.max(attempts.unwrap_or(0)),
        )
        .await
    }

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
                "trigger_issue_id": self.trigger_issue_id,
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

        let actor = User::find_or_fail(rule.actor_user_id)
            .await
            .map_err(fatal_if_non_retryable)?;
        laravel::abort_unless(rule.is_enabled && actor.suspended_at.is_none(), 403).map_err(workflow::fatal)?;
        actor
            .authorize(AutomationRulePolicy::manage, &rule)
            .await
            .map_err(fatal_if_non_retryable)?;

        let now = laravel::now();
        update!(rule {
            last_triggered_at: Some(now),
        })
        .await?;

        let subject = self
            .authorize_trigger(&actor, &rule)
            .await
            .map_err(fatal_if_non_retryable)?;
        let trigger_issue = subject.as_issue();
        let trigger_page = subject.as_page();

        let plan = build_plan(
            &actor,
            rule.organization_id,
            trigger_issue,
            trigger_page,
            self.trigger_type(),
            &self.trigger_payload,
            &rule.rule_tree,
        )
        .await
        .map_err(fatal_if_non_retryable)?;
        if self.trigger_type() == "scheduled"
            && let Some(project_id) = rule.project_id
        {
            let _ = crate::host::current()
                .enqueue_scheduled_agent_signal(
                    rule.organization_id,
                    project_id,
                    format!("schedule:{}:{}", rule.id, self.run_record_id),
                    trigger_issue.map(|i| i.id),
                    trigger_page.map(|p| p.id),
                    json!({
                        "rule_id": rule.id,
                        "rule_name": rule.name,
                        "run_id": self.run_record_id,
                        "trigger_payload": self.trigger_payload,
                    }),
                )
                .await;
        }
        if !plan.should_execute {
            let finish = laravel::now();
            let elapsed = (finish.timestamp().as_millisecond() - run_rec.started_at.as_millisecond()).max(0) as i32;
            update!(run_rec {
                status: AutomationRunStatus::Success,
                duration_ms: Some(elapsed),
                steps_log: Value::Array(plan.initial_logs.clone()),
                finished_at: Some(finish),
            })
            .await?;
        } else {
            update!(run_rec {
                steps_log: Value::Array(plan.initial_logs.clone())
            })
            .await?;
        }
        Ok(plan)
    }
}

pub(crate) async fn preview_rule_tree(
    actor: &User,
    issue: &Issue,
    trigger_type: &str,
    trigger_payload: &Value,
    rule_tree: &Value,
) -> laravel::Result<Value> {
    let plan = build_plan(
        actor,
        issue.organization_id,
        Some(issue),
        None,
        trigger_type,
        trigger_payload,
        rule_tree,
    )
    .await?;
    let mut actions = Vec::with_capacity(plan.steps.len());
    let mut issues = HashMap::from([(issue.id, (*issue).clone())]);
    let mut has_created_doc = false;
    for step in &plan.steps {
        if let Some(id) = step.target_issue_id
            && let std::collections::hash_map::Entry::Vacant(entry) = issues.entry(id)
        {
            entry.insert(Issue::find_or_fail(id).await?);
        }
        let target = step.target_issue_id.and_then(|id| issues.get(&id));
        if let Some(target) = target
            && IssuePolicy::view(actor, target).await? != Access::allow()
        {
            continue;
        }
        let step_action_type = step.action.get("type").and_then(Value::as_str).unwrap_or("");
        let deferred_created_page =
            step.target_page_id.is_none() && has_created_doc && docs_automation::is_docs_action_type(step_action_type);
        let blocked = if deferred_created_page {
            false
        } else {
            match authorize_action(
                issue.organization_id,
                Some(issue.project_id),
                actor,
                target,
                None,
                &step.action,
            )
            .await
            {
                Ok(()) => false,
                Err(error) if matches!(error.status().as_u16(), 403 | 404) => true,
                Err(error) => return Err(error),
            }
        };
        if step_action_type == "create_doc_from_template" && !blocked {
            has_created_doc = true;
        }
        actions.push(json!({
                "type": step.action.get("type"),
                "branch": step.branch_label,
                "target_issue_id": step.target_issue_id,
                "target_issue_key": step.target_issue_key,
                "target_page_id": step.target_page_id,
                "blocked": blocked,
        }));
    }
    let mut steps = plan.initial_logs;
    if let Some(trigger) = steps[0].as_object_mut() {
        trigger.remove("trigger_issue_id");
        trigger.remove("related_issue_ids");
    }
    Ok(json!({ "trigger_matched": true, "steps": steps, "actions": actions }))
}

pub(crate) async fn preview_rule_tree_for_page(
    actor: &User,
    page: &Page,
    trigger_type: &str,
    trigger_payload: &Value,
    rule_tree: &Value,
) -> laravel::Result<Value> {
    let project_id = docs_automation::resolve_page_project_id(page).await?;
    let plan = build_plan(
        actor,
        page.organization_id,
        None,
        Some(page),
        trigger_type,
        trigger_payload,
        rule_tree,
    )
    .await?;
    let mut actions = Vec::with_capacity(plan.steps.len());
    for step in &plan.steps {
        let target_page = match step.target_page_id {
            Some(pid) if pid != page.id => Page::find(pid)
                .await?
                .filter(|p| !p.is_deleted() && p.organization_id == page.organization_id),
            _ => Some(page.clone()),
        };
        if let Some(ref tp) = target_page
            && PagePolicy::view(actor, tp).await? != Access::allow()
        {
            continue;
        }
        let blocked = match authorize_action(
            page.organization_id,
            project_id,
            actor,
            None,
            target_page.as_ref(),
            &step.action,
        )
        .await
        {
            Ok(()) => false,
            Err(error) if matches!(error.status().as_u16(), 403 | 404) => true,
            Err(error) => return Err(error),
        };
        actions.push(json!({
            "type": step.action.get("type"),
            "branch": step.branch_label,
            "target_issue_id": Value::Null,
            "target_issue_key": Value::Null,
            "target_page_id": target_page.as_ref().map(|p| p.id),
            "blocked": blocked,
        }));
    }
    let mut steps = plan.initial_logs;
    if let Some(trigger) = steps[0].as_object_mut() {
        trigger.remove("trigger_issue_id");
        trigger.remove("trigger_page_id");
        trigger.remove("related_issue_ids");
    }
    Ok(json!({ "trigger_matched": true, "steps": steps, "actions": actions }))
}

async fn build_plan(
    actor: &User,
    organization_id: u64,
    trigger_issue: Option<&Issue>,
    trigger_page: Option<&Page>,
    trigger_event: &str,
    trigger_payload: &Value,
    rule_tree: &Value,
) -> laravel::Result<PreparedPlan> {
    validate_rule_tree(rule_tree)?;
    let mut related_scope = RelatedIssueScope::default();
    let mut trigger_entry = json!({
        "step": "trigger",
        "trigger_issue_id": trigger_issue.map(|issue| issue.id),
        "status": "matched",
        "detail": format!("Trigger '{trigger_event}' fired"),
    });
    if let Some(page) = trigger_page {
        trigger_entry["trigger_page_id"] = json!(page.id);
    }
    let mut initial_logs = vec![trigger_entry];

    if let Some(conditions) = rule_tree.get("conditions").and_then(Value::as_array) {
        for (idx, cond) in conditions.iter().enumerate() {
            let matched = evaluate_condition(
                actor,
                organization_id,
                trigger_issue,
                trigger_page,
                trigger_payload,
                cond,
                &mut related_scope,
            )
            .await?;
            let ctype = cond.get("type").and_then(Value::as_str).unwrap_or("condition");
            initial_logs.push(json!({
                "step": format!("condition_{idx}_{ctype}"),
                "condition_type": ctype,
                "status": if matched { "passed" } else { "not_matched" },
                "detail": format!("Condition '{ctype}' evaluated to {matched}"),
            }));
            if !matched {
                related_scope.attach_to(&mut initial_logs[0]);
                return Ok(PreparedPlan {
                    should_execute: false,
                    initial_logs,
                    steps: Vec::new(),
                });
            }
        }
    }

    let mut steps = Vec::new();
    let mut next_idx = 0_usize;
    let mut cost = 0;

    // Top-level actions
    if let Some(actions) = rule_tree.get("actions").and_then(Value::as_array) {
        for act in actions {
            cost += action_cost(act);
            if cost > MAX_PLANNED_ACTIONS {
                invalid!(rule_tree => "Too many automation actions would run.");
            }
            let default_branch = if trigger_page.is_some() {
                "trigger_page"
            } else {
                "trigger_issue"
            };
            let target_page_id = act
                .get("target_page_id")
                .and_then(Value::as_u64)
                .filter(|id| *id > 0)
                .or_else(|| trigger_page.map(|p| p.id));
            steps.push(PlannedAction {
                index: next_idx,
                branch_label: default_branch.to_owned(),
                target_issue_id: trigger_issue.map(|i| i.id),
                target_issue_key: trigger_issue.map(|i| i.key.clone()),
                target_page_id,
                action: act.clone(),
            });
            next_idx += 1;
        }
    }

    // Related-issue branches
    if let Some(branches) = rule_tree.get("branches").and_then(Value::as_array)
        && let Some(base_issue) = trigger_issue
    {
        for (b_idx, branch) in branches.iter().enumerate() {
            let relation = branch.get("relation").and_then(Value::as_str).unwrap_or("sub_tasks");
            let link_type = branch.get("link_type").and_then(Value::as_str);
            let related = visible_related_issues(actor, base_issue, relation, link_type, &mut related_scope).await?;
            initial_logs.push(json!({
                "step": format!("branch_{b_idx}_{relation}"),
                "relation": relation,
                "related_count": related.len(),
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
                    if !evaluate_condition(
                        actor,
                        organization_id,
                        Some(&rel_issue),
                        trigger_page,
                        trigger_payload,
                        cond,
                        &mut related_scope,
                    )
                    .await?
                    {
                        cond_ok = false;
                        break;
                    }
                }
                if !cond_ok {
                    continue;
                }
                for act in &branch_actions {
                    cost += action_cost(act);
                    if cost > MAX_PLANNED_ACTIONS {
                        invalid!(rule_tree => "Too many automation actions would run.");
                    }
                    steps.push(PlannedAction {
                        index: next_idx,
                        branch_label: format!("branch:{relation}"),
                        target_issue_id: Some(rel_issue.id),
                        target_issue_key: Some(rel_issue.key.clone()),
                        target_page_id: act
                            .get("target_page_id")
                            .and_then(Value::as_u64)
                            .filter(|id| *id > 0)
                            .or_else(|| trigger_page.map(|p| p.id)),
                        action: act.clone(),
                    });
                    next_idx += 1;
                }
            }
        }
    }

    related_scope.attach_to(&mut initial_logs[0]);
    Ok(PreparedPlan {
        should_execute: !steps.is_empty(),
        initial_logs,
        steps,
    })
}

impl AutomationRunWorkflow {
    fn trigger_type(&self) -> &str {
        if self.trigger_event == AUTHENTICATED_WEBHOOK_EVENT {
            "incoming_webhook"
        } else {
            &self.trigger_event
        }
    }

    async fn authorize_trigger(&self, actor: &User, rule: &AutomationRule) -> laravel::Result<AutomationSubject> {
        let status_id = self.trigger_payload.get("to_status_id").and_then(Value::as_u64);
        laravel::abort_unless(
            self.trigger_event != "incoming_webhook"
                && rule.trigger_type == self.trigger_type()
                && matches_trigger_config(
                    &rule.trigger_type,
                    &rule.trigger_config,
                    &self.trigger_payload,
                    status_id,
                ),
            403,
        )?;
        if let Some(id) = self.trigger_issue_id {
            let issue = Issue::find(id).await?.or_abort(404)?;
            laravel::abort_unless(
                issue.organization_id == rule.organization_id
                    && rule.project_id.is_none_or(|project_id| project_id == issue.project_id)
                    && self
                        .trigger_payload
                        .get("project_id")
                        .and_then(Value::as_u64)
                        .is_none_or(|id| id == issue.project_id)
                    && IssuePolicy::view(actor, &issue).await? == Access::allow(),
                404,
            )?;
            return Ok(AutomationSubject::Issue(issue));
        }

        if let Some(page_id) = self
            .trigger_payload
            .get("page_id")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
        {
            let page = Page::find(page_id).await?.or_abort(404)?;
            laravel::abort_unless(!page.is_deleted() && page.organization_id == rule.organization_id, 404)?;
            let page_project_id = docs_automation::resolve_page_project_id(&page).await?;
            laravel::abort_unless(
                rule.project_id.is_none_or(|pid| page_project_id == Some(pid))
                    && PagePolicy::view(actor, &page).await? == Access::allow(),
                404,
            )?;
            return Ok(AutomationSubject::Page(page));
        }

        if let Some(version_id) = self
            .trigger_payload
            .get("version_id")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
        {
            let version = Version::find(version_id).await?.or_abort(404)?;
            let project = Project::find(version.project_id).await?.or_abort(404)?;
            laravel::abort_unless(
                project.organization_id == rule.organization_id
                    && rule.project_id.is_none_or(|pid| pid == project.id)
                    && actor.can(ProjectPolicy::browse, &project).await?,
                404,
            )?;
            return Ok(AutomationSubject::Release);
        }

        if let Some(sprint_id) = self
            .trigger_payload
            .get("sprint_id")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
        {
            let sprint = Sprint::find(sprint_id).await?.or_abort(404)?;
            let project = Project::find(sprint.project_id).await?.or_abort(404)?;
            laravel::abort_unless(
                project.organization_id == rule.organization_id
                    && rule.project_id.is_none_or(|pid| pid == project.id)
                    && actor.can(ProjectPolicy::browse, &project).await?,
                404,
            )?;
            return Ok(AutomationSubject::Sprint);
        }

        Ok(AutomationSubject::None)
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

        let rule = AutomationRule::find_or_fail(self.rule_id)
            .await
            .map_err(fatal_if_non_retryable)?;
        let actor = User::find_or_fail(rule.actor_user_id)
            .await
            .map_err(fatal_if_non_retryable)?;
        laravel::abort_unless(rule.is_enabled && actor.suspended_at.is_none(), 403).map_err(workflow::fatal)?;
        actor
            .authorize(AutomationRulePolicy::manage, &rule)
            .await
            .map_err(workflow::fatal)?;
        let subject = self.authorize_trigger(&actor, &rule).await.map_err(workflow::fatal)?;
        let target_issue = match planned.target_issue_id {
            Some(iid) => {
                let issue = Issue::find(iid)
                    .await?
                    .ok_or_else(|| workflow::fatal(laravel::abort(404)))?;
                if issue.organization_id != rule.organization_id {
                    return Err(workflow::fatal(laravel::abort(404)));
                }
                Some(issue)
            }
            None => None,
        };
        let target_page = match planned.target_page_id {
            Some(pid) => {
                let page = Page::find(pid)
                    .await?
                    .filter(|p| !p.is_deleted() && p.organization_id == rule.organization_id)
                    .ok_or_else(|| workflow::fatal(laravel::abort(404)))?;
                Some(page)
            }
            None => subject.as_page().cloned(),
        };
        authorize_action(
            rule.organization_id,
            rule.project_id,
            &actor,
            target_issue.as_ref(),
            target_page.as_ref(),
            &planned.action,
        )
        .await
        .map_err(workflow::fatal)?;
        let next_depth = self.automation_depth.saturating_add(1);
        let correlation_id = (!self.correlation_id.trim().is_empty()).then(|| self.correlation_id.clone());
        let origin_rule_id = Some(self.rule_id);
        let action_type_for_step = action_type.clone();
        let prev_depth = laravel::context::get::<u8>("automation.depth");
        laravel::context::add("automation.depth", next_depth);

        let corr_for_docs = (!self.correlation_id.trim().is_empty())
            .then(|| self.correlation_id.clone())
            .unwrap_or_else(provenance::generate_correlation_id);
        let mut step_target_page_id = target_page.as_ref().map(|p| p.id);
        let mut step_created_page_ids: Option<Vec<u64>> = None;
        let mut step_lookup_issues: Option<Vec<Value>> = None;
        let lookup_ctx: Vec<Value> = planned
            .action
            .get("_lookup_issues")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let step_result = provenance::with_provenance(ActorType::Automation, correlation_id, origin_rule_id, async {
            if docs_automation::is_docs_action_type(action_type_for_step.as_str()) {
                let res = Box::pin(docs_automation::execute_docs_action(
                    &rule,
                    &actor,
                    action_type_for_step.as_str(),
                    &planned.action,
                    target_page.as_ref(),
                    target_issue.as_ref(),
                    &self.trigger_payload,
                    &corr_for_docs,
                ))
                .await?;
                if let Some(tid) = res
                    .get("target_page_id")
                    .or_else(|| res.get("created_page_id"))
                    .and_then(Value::as_u64)
                {
                    step_target_page_id = Some(tid);
                }
                if let Some(arr) = res.get("created_page_ids").and_then(Value::as_array) {
                    let ids: Vec<u64> = arr.iter().filter_map(Value::as_u64).collect();
                    if !ids.is_empty() {
                        step_created_page_ids = Some(ids);
                    }
                }
                return Ok(res.to_string());
            }
            match action_type_for_step.as_str() {
                "edit_issue" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_edit_issue(rule.id, issue, &actor, &planned.action, next_depth)).await
                }
                "transition_issue" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_transition_issue(
                        rule.id,
                        issue,
                        &actor,
                        &planned.action,
                        next_depth,
                    ))
                    .await
                }
                "assign" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_assign_issue(
                        self.run_record_id,
                        rule,
                        issue,
                        &actor,
                        &planned.action,
                        next_depth,
                    ))
                    .await
                }
                "create_subtasks" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    let step_key = workflow::current_step().key().to_owned();
                    Box::pin(execute_create_subtasks(
                        self.run_record_id,
                        &step_key,
                        issue,
                        &actor,
                        &planned.action,
                        next_depth,
                    ))
                    .await
                }
                "add_comment" => {
                    let issue = target_issue.ok_or_else(|| workflow::fatal(laravel::Error::msg("No target issue")))?;
                    Box::pin(execute_add_comment(
                        rule.id,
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
                    Box::pin(execute_send_chat_message(
                        &rule,
                        &actor,
                        target_issue.as_ref(),
                        target_page.as_ref(),
                        &self.trigger_payload,
                        &planned.action,
                    ))
                    .await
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
                "invoke_app_tool" => {
                    let app_id = planned
                        .action
                        .get("app_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let tool_name = planned
                        .action
                        .get("tool_name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let arguments = planned
                        .action
                        .get("arguments")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    let project_id = target_issue
                        .as_ref()
                        .map(|i| i.project_id)
                        .or(rule.project_id)
                        .ok_or_else(|| workflow::fatal(laravel::Error::msg("Missing project_id for invoke_app_tool")))?;
                    let res = crate::host::current()
                        .invoke_app_tool(
                            actor.id,
                            project_id,
                            app_id.clone(),
                            tool_name.clone(),
                            arguments,
                            target_issue.as_ref().map(|i| i.id),
                        )
                        .await?;
                    Ok(format!(
                        "Invoked app tool {app_id}:{tool_name} ({})",
                        res.get("runtime").and_then(Value::as_str).unwrap_or("app")
                    ))
                }
                "lookup_issues" => {
                    let (detail, found) = Box::pin(execute_lookup_issues(
                        rule.organization_id,
                        &actor,
                        target_issue.as_ref(),
                        &planned.action,
                        &self.trigger_payload,
                        &lookup_ctx,
                    ))
                    .await?;
                    step_lookup_issues = Some(found);
                    Ok(detail)
                }
                "create_issue" => {
                    Box::pin(execute_create_issue(
                        &rule,
                        &actor,
                        target_issue.as_ref(),
                        &planned.action,
                        &self.trigger_payload,
                        &lookup_ctx,
                        next_depth,
                    ))
                    .await
                }
                "if_else" => {
                    Box::pin(execute_if_else(
                        &rule,
                        &actor,
                        target_issue.as_ref(),
                        target_page.as_ref(),
                        &planned.action,
                        &self.trigger_payload,
                        &lookup_ctx,
                        next_depth,
                    ))
                    .await
                }
                "delay" => Ok("Delayed step queued".to_owned()),
                "ai_evaluate" => {
                    let prompt_raw = planned.action.get("prompt").and_then(Value::as_str).unwrap_or("");
                    let ctx_text = target_issue
                        .as_ref()
                        .map(|i| format!("{}: {}", i.key, i.summary))
                        .unwrap_or_default();
                    let rendered_prompt = SmartValueContext::from_issue(
                        target_issue.as_ref(),
                        None,
                        &lookup_ctx,
                        Some(&self.trigger_payload),
                        laravel::now().date(),
                    )
                    .render(prompt_raw);
                    let mut result_text = String::new();
                    if let Ok(Some(ai_cfg)) = compasify_docs::services::page_ai::load_effective_config(rule.organization_id).await
                        && ai_cfg.enabled
                        && ai_cfg.chat_model.as_deref().is_some_and(|m| !m.trim().is_empty())
                        && let Ok(raw) = compasify_docs::services::page_ai::chat_complete(
                            &ai_cfg,
                            "You are a concise project automation evaluator. Return a short plain-text assessment.",
                            &format!("{rendered_prompt}\nContext: {ctx_text}"),
                        )
                        .await
                    {
                        result_text = raw.trim().chars().take(600).collect();
                    }
                    if result_text.is_empty() {
                        let lower = format!("{rendered_prompt} {ctx_text}").to_lowercase();
                        let sev = if lower.contains("outage") || lower.contains("critical") || lower.contains("security") {
                            "critical"
                        } else if lower.contains("bug") || lower.contains("error") {
                            "high"
                        } else {
                            "medium"
                        };
                        result_text = format!("AI evaluation: severity={sev}, action=triage");
                    }
                    if planned.action.get("post_comment").and_then(Value::as_bool).unwrap_or(false)
                        && let Some(ref iss) = target_issue
                    {
                        let _ = create!(Comment {
                            issue_id: iss.id,
                            author_id: actor.id,
                            body_json: tiptap::plain_text_to_doc(&result_text),
                            body_text: &result_text,
                        })
                        .await;
                    }
                    Ok(result_text)
                }
                _ => Err(workflow::fatal(laravel::Error::msg("Unsupported automation action"))),
            }
        })
        .await;

        match prev_depth {
            Some(v) => laravel::context::add("automation.depth", v),
            None => laravel::context::forget("automation.depth"),
        }
        let detail = step_result.map_err(fatal_if_non_retryable)?;

        let elapsed = timer.elapsed().as_millis() as i64;
        Ok(StepResultLog {
            step: format!("action_{}_{}", planned.index, action_type),
            branch: planned.branch_label.clone(),
            action_type,
            target_issue_id: planned.target_issue_id,
            target_page_id: step_target_page_id,
            created_page_ids: step_created_page_ids,
            lookup_issues: step_lookup_issues,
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
        db::transaction(async |_| {
            if let Some(mut run_rec) = AutomationRuleRun::query()
                .filter(AutomationRuleRun::id.eq(self.run_record_id))
                .lock_for_update()
                .first()
                .await?
            {
                let now = laravel::now();
                let duration_ms = (now.timestamp().as_millisecond() - started_epoch_ms).max(0) as i32;
                let status = if had_failure && error_message.is_some() {
                    AutomationRunStatus::Failed
                } else if had_failure {
                    AutomationRunStatus::Partial
                } else {
                    AutomationRunStatus::Success
                };
                let mut logs = logs;
                if let Some(entries) = run_rec.steps_log.as_array() {
                    logs.extend(
                        entries
                            .iter()
                            .filter(|entry| {
                                entry.get("subtask_step_key").is_some() || entry.get("round_robin_step_key").is_some()
                            })
                            .cloned(),
                    );
                }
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
        })
        .await
    }
}

fn is_non_retryable_client_error(error: &laravel::Error) -> bool {
    let status = error.status().as_u16();
    (400..500).contains(&status) && !matches!(status, 408 | 409 | 429)
}

fn fatal_if_non_retryable(error: laravel::Error) -> laravel::Error {
    if is_non_retryable_client_error(&error) {
        workflow::fatal(error)
    } else {
        error
    }
}

async fn evaluate_condition(
    actor: &User,
    organization_id: u64,
    issue: Option<&Issue>,
    page: Option<&Page>,
    trigger_payload: &Value,
    cond: &Value,
    scope: &mut RelatedIssueScope,
) -> laravel::Result<bool> {
    scope.conditions += 1;
    if scope.conditions > MAX_RULE_VALUES {
        invalid!(rule_tree => "Too many automation conditions to evaluate.");
    }
    let cond_type = cond.get("type").and_then(Value::as_str).unwrap_or("");
    if docs_automation::is_docs_condition_type(cond_type) {
        return docs_automation::evaluate_docs_condition(cond_type, cond, actor, page, trigger_payload).await;
    }
    match cond_type {
        "jql" => {
            let Some(issue) = issue else {
                return Ok(false);
            };
            let jql_str = cond.get("jql").and_then(Value::as_str).unwrap_or("");
            let Ok(matches) = JqlExecutor::issue_matches_jql(actor, issue, jql_str).await else {
                invalid!(rule_tree => "Could not evaluate automation JQL.");
            };
            Ok(matches)
        }
        "issue_fields" => {
            let Some(issue) = issue else {
                return Ok(false);
            };
            evaluate_issue_field_condition(issue, cond).await
        }
        "user_condition" => evaluate_user_condition(issue, trigger_payload, actor, organization_id, cond).await,
        "related_issues" => {
            let Some(issue) = issue else {
                return Ok(false);
            };
            let relation = cond.get("relation").and_then(Value::as_str).unwrap_or("sub_tasks");
            let match_mode = cond.get("match").and_then(Value::as_str).unwrap_or("exists");
            let related = visible_related_issues(actor, issue, relation, None, scope).await?;

            if match_mode == "exists" {
                return Ok(!related.is_empty());
            }
            if related.is_empty() {
                return Ok(match_mode == "none");
            }

            let jql_opt = cond.get("jql").and_then(Value::as_str).filter(|s| !s.trim().is_empty());
            let sub_cond = cond.get("condition");

            let mut match_count = 0_usize;
            for rel in &related {
                let ok = if let Some(jql_str) = jql_opt {
                    let Ok(matches) = JqlExecutor::issue_matches_jql(actor, rel, jql_str).await else {
                        invalid!(rule_tree => "Could not evaluate related issue JQL.");
                    };
                    matches
                } else if let Some(sc) = sub_cond {
                    Box::pin(evaluate_condition(
                        actor,
                        organization_id,
                        Some(rel),
                        page,
                        trigger_payload,
                        sc,
                        scope,
                    ))
                    .await?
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
                _ => false,
            })
        }
        _ => Ok(false),
    }
}

async fn authorize_action(
    organization_id: u64,
    project_id: Option<u64>,
    actor: &User,
    issue: Option<&Issue>,
    page: Option<&Page>,
    action: &Value,
) -> laravel::Result<()> {
    if let Some(issue) = issue {
        laravel::abort_unless(IssuePolicy::view(actor, issue).await? == Access::allow(), 404)?;
    }
    let kind = action.get("type").and_then(Value::as_str).unwrap_or("");
    if docs_automation::is_docs_action_type(kind) {
        return docs_automation::authorize_docs_action(organization_id, project_id, actor, kind, action, page).await;
    }
    match kind {
        "send_email"
        | "send_webhook"
        | "send_chat_message"
        | "create_confluence_page"
        | "plugin_action"
        | "invoke_app_tool"
        | "delay"
        | "lookup_issues"
        | "if_else"
        | "ai_evaluate" => Ok(()),
        "create_issue" => {
            let target_pid = action
                .get("project_id")
                .and_then(Value::as_u64)
                .or_else(|| issue.map(|i| i.project_id))
                .or(project_id)
                .or_abort(404)?;
            let target_project = Project::find_or_fail(target_pid).await?;
            laravel::abort_unless(target_project.organization_id == organization_id, 404)?;
            actor.authorize(ProjectPolicy::create_issues, &target_project).await
        }
        _ => {
            let issue = issue.or_abort(404)?;
            match kind {
                "edit_issue" => authorize_issue_edit(actor, issue, false).await,
                "assign" => authorize_issue_edit(actor, issue, true).await,
                "transition_issue" => actor.authorize(IssuePolicy::transition, issue).await,
                "add_comment" => actor.authorize(IssuePolicy::comment, issue).await,
                "create_subtasks" => {
                    let project = Project::find_or_fail(issue.project_id).await?;
                    actor.authorize(ProjectPolicy::create_issues, &project).await?;
                    if action.get("subtasks").and_then(Value::as_array).is_some_and(|specs| {
                        specs
                            .iter()
                            .any(|spec| spec.get("assignee_id").and_then(Value::as_u64).is_some())
                    }) {
                        actor.authorize(ProjectPolicy::assign_issues, &project).await?;
                    }
                    Ok(())
                }
                _ => Err(laravel::Error::msg("Unsupported automation action")),
            }
        }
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
        _ => return Ok(false),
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
    organization_id: u64,
    cond: &Value,
) -> laravel::Result<bool> {
    let user_field = cond.get("user_field").and_then(Value::as_str).unwrap_or("actor");
    let check = cond.get("check").and_then(Value::as_str).unwrap_or("not_empty");
    let target_id = cond.get("target_id").and_then(Value::as_u64);

    let uid = match user_field {
        "assignee" => issue.and_then(|i| i.assignee_id),
        "reporter" => issue.map(|i| i.reporter_id),
        _ if trigger_payload.get("event").and_then(Value::as_str) == Some("incoming_webhook") => None,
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
            if !Group::query()
                .filter(Group::id.eq(gid) & Group::organization_id.eq(organization_id))
                .exists()
                .await?
            {
                return Ok(false);
            }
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
        _ => Ok(false),
    }
}

async fn visible_related_issues(
    actor: &User,
    issue: &Issue,
    relation: &str,
    link_type: Option<&str>,
    scope: &mut RelatedIssueScope,
) -> laravel::Result<Vec<Issue>> {
    let mut visible = Vec::new();
    for related in resolve_related_issues(issue, relation, link_type).await? {
        scope.inspected += 1;
        if scope.inspected > MAX_RELATED_ISSUES {
            invalid!(rule_tree => "Too many related issues to evaluate this automation rule.");
        }
        if related.organization_id == issue.organization_id
            && IssuePolicy::view(actor, &related).await? == Access::allow()
        {
            scope.ids.insert(related.id);
            visible.push(related);
        }
    }
    visible.sort_unstable_by_key(|issue| issue.id);
    Ok(visible)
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
                .limit((MAX_RELATED_ISSUES + 1) as u64)
                .get()
                .await
        }
        "epic_stories" => {
            Issue::query()
                .filter(Issue::epic_id.eq(issue.id))
                .order_by(Issue::id.asc())
                .limit((MAX_RELATED_ISSUES + 1) as u64)
                .get()
                .await
        }
        "linked_issues" => {
            let out = IssueLink::query()
                .filter(IssueLink::source_issue_id.eq(issue.id))
                .limit((MAX_RELATED_ISSUES + 1) as u64)
                .get()
                .await?;
            let inc = IssueLink::query()
                .filter(IssueLink::target_issue_id.eq(issue.id))
                .limit((MAX_RELATED_ISSUES + 1) as u64)
                .get()
                .await?;
            if out.len() > MAX_RELATED_ISSUES || inc.len() > MAX_RELATED_ISSUES {
                invalid!(rule_tree => "Too many related issues to evaluate this automation rule.");
            }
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
        crate::models::IssueLinkType::Precedes => "precedes",
        crate::models::IssueLinkType::CopiedTo => "copied_to",
        crate::models::IssueLinkType::Clones => "clones",
        crate::models::IssueLinkType::Duplicates => "duplicates",
        crate::models::IssueLinkType::RelatesTo => "relates_to",
        crate::models::IssueLinkType::Causes => "causes",
    }
}

#[doc(hidden)]
pub async fn execute_edit_issue(
    rule_id: u64,
    issue: Issue,
    actor: &User,
    action: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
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
    update_issue_from_automation(rule_id, issue, actor, params, next_depth).await?;
    Ok(format!("Edited issue {key}"))
}

async fn execute_transition_issue(
    rule_id: u64,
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
    let updated = db::transaction(async |_| {
        let rule = AutomationRule::lock_for_execution(rule_id).await?;
        let locked = lock_automation_target(&issue).await?;
        let actor = rule.authorize_execution_actor(actor.id, locked.organization_id).await?;
        laravel::abort_unless(IssuePolicy::view(&actor, &locked).await? == Access::allow(), 404)?;
        WorkflowEngine::execute_internal_transition(
            issue,
            &actor,
            TransitionInput {
                transition_id,
                to_status_id,
                ..Default::default()
            },
            next_depth,
        )
        .await
        .map_err(|err| match err {
            crate::services::workflow_engine::TransitionError::Internal(inner) => inner,
            other => {
                let status = other.clone().into_laravel_error().status();
                workflow::fatal(laravel::abort_with(
                    status,
                    format!("Transition failed on {key}: {other:?}"),
                ))
            }
        })
    })
    .await?;

    Ok(format!("Transitioned {key} to status {}", updated.status_id))
}

async fn execute_assign_issue(
    run_record_id: u64,
    rule: AutomationRule,
    issue: Issue,
    actor: &User,
    action: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
    let mode = action.get("mode").and_then(Value::as_str).unwrap_or("specific");

    if mode == "round_robin" {
        let step_key = workflow::current_step().key().to_owned();
        return execute_round_robin(run_record_id, &step_key, rule.id, issue, actor, action, next_depth).await;
    }

    let target_user_id: Option<u64> = match mode {
        "specific" => action.get("user_id").and_then(Value::as_u64),
        "agent" => {
            let project = Project::find_or_fail(issue.project_id).await?;
            let agent_account_id = action.get("agent_account_id").and_then(Value::as_u64);
            let user_id = action.get("user_id").and_then(Value::as_u64);
            let skill = action.get("skill").and_then(Value::as_str);
            compasify_work_core::host::current()
                .resolve_assignable_agent_user(
                    issue.organization_id,
                    &project,
                    agent_account_id,
                    user_id,
                    skill,
                )
                .await?
                .map(|u| u.id)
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

    assign_issue_to_candidate(rule.id, issue, actor, target_user_id, next_depth).await
}

#[doc(hidden)]
pub async fn execute_round_robin(
    run_record_id: u64,
    step_key: &str,
    rule_id: u64,
    issue: Issue,
    actor: &User,
    action: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
    let target_issue_id = issue.id;
    db::transaction(async |_| {
        let mut run = AutomationRuleRun::query()
            .filter(AutomationRuleRun::id.eq(run_record_id) & AutomationRuleRun::automation_rule_id.eq(rule_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        let mut logs = run.steps_log.as_array().cloned().unwrap_or_default();
        if let Some(result) = logs
            .iter()
            .find(|entry| entry.get("round_robin_step_key").and_then(Value::as_str) == Some(step_key))
        {
            return Ok(result
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned());
        }
        let mut rule = AutomationRule::lock_for_execution(rule_id).await?;
        rule.authorize_execution_actor(actor.id, issue.organization_id)
            .await
            .map_err(workflow::fatal)?;
        let candidates = resolve_candidate_users(&rule, &issue, action).await?;
        let detail = if candidates.is_empty() {
            assign_issue_to_candidate(rule_id, issue, actor, None, next_depth).await?
        } else {
            let cursor = rule
                .trigger_config
                .get("round_robin_cursor")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let position = (cursor % candidates.len() as u64) as usize;
            let detail =
                assign_issue_to_candidate(rule_id, issue, actor, Some(candidates[position]), next_depth).await?;
            let mut config = rule.trigger_config.as_object().cloned().unwrap_or_default();
            config.insert(
                "round_robin_cursor".to_owned(),
                json!((position + 1) % candidates.len()),
            );
            update!(rule {
                trigger_config: Value::Object(config)
            })
            .await?;
            detail
        };
        logs.push(json!({ "round_robin_step_key": step_key, "target_issue_id": target_issue_id, "detail": detail }));
        update!(run {
            steps_log: Value::Array(logs)
        })
        .await?;
        Ok(detail)
    })
    .await
}

#[doc(hidden)]
pub async fn assign_issue_to_candidate(
    rule_id: u64,
    issue: Issue,
    actor: &User,
    target_user_id: Option<u64>,
    next_depth: u8,
) -> laravel::Result<String> {
    let key = issue.key.clone();
    let Some(chosen_id) = target_user_id else {
        return Ok(format!("Skipped assign on {key}: no eligible assignable candidate"));
    };

    update_issue_from_automation(
        rule_id,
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
            if u.is_agent()
                && compasify_work_core::host::current()
                    .resolve_assignable_agent_user(
                        issue.organization_id,
                        &project,
                        None,
                        Some(u.id),
                        None,
                    )
                    .await?
                    .is_none()
            {
                continue;
            }
            assignable.push(uid);
        }
    }

    Ok(assignable)
}

#[doc(hidden)]
pub async fn execute_create_subtasks(
    run_record_id: u64,
    step_key: &str,
    parent: Issue,
    actor: &User,
    action: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
    laravel::abort_unless(action_cost(action) <= MAX_SUBTASKS_PER_ACTION, 422).map_err(workflow::fatal)?;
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

    db::transaction(async |_| {
        let mut run = AutomationRuleRun::query()
            .filter(AutomationRuleRun::id.eq(run_record_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        let mut logs = run.steps_log.as_array().cloned().unwrap_or_default();
        if let Some(result) = logs
            .iter()
            .find(|entry| entry.get("subtask_step_key").and_then(Value::as_str) == Some(step_key))
        {
            return Ok(result
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned());
        }

        let mut created_keys = Vec::new();
        let mut created_ids = Vec::new();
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

            let created = create_automation_subtask(
                run.automation_rule_id,
                CreateIssueParams {
                    project: project.clone(),
                    reporter: actor.clone(),
                    issue_type_id: type_id,
                    status_id: None,
                    priority_id: None,
                    summary,
                    description_json: None,
                    assignee_id,
                    team_id: None,
                    parent_id: Some(parent.id),
                    epic_id: None,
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
            )
            .await?;
            created_keys.push(created.key);
            created_ids.push(created.id);
        }

        let detail = format!("Created sub-tasks: {}", created_keys.join(", "));
        logs.push(
            json!({ "step": "subtask_creation", "subtask_step_key": step_key, "target_issue_id": parent.id,
            "status": "success", "created_issue_ids": created_ids, "detail": detail }),
        );
        update!(run {
            steps_log: Value::Array(logs)
        })
        .await?;
        Ok(detail)
    })
    .await
}

async fn execute_add_comment(
    rule_id: u64,
    issue: Issue,
    actor: &User,
    action: &Value,
    trigger_payload: &Value,
    next_depth: u8,
) -> laravel::Result<String> {
    let raw_body = action.get("body").and_then(Value::as_str).unwrap_or("Automated update");
    let lookup = action
        .get("_lookup_issues")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut rendered = render_template_with_ctx(raw_body, Some(&issue), trigger_payload, lookup);
    if let Some(ev) = trigger_payload.get("event").and_then(Value::as_str) {
        rendered = rendered.replace("{{trigger.event}}", ev);
    }
    let body_json = tiptap::plain_text_to_doc(&rendered);
    let excerpt: String = rendered.chars().take(180).collect();

    let comment = db::transaction(async |_| {
        let rule = AutomationRule::lock_for_execution(rule_id).await?;
        let locked = lock_automation_target(&issue).await?;
        let actor = rule.authorize_execution_actor(actor.id, locked.organization_id).await?;
        laravel::abort_unless(IssuePolicy::view(&actor, &locked).await? == Access::allow(), 404)?;
        actor.authorize(IssuePolicy::comment, &locked).await?;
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

async fn lock_automation_target(snapshot: &Issue) -> laravel::Result<Issue> {
    Issue::query()
        .filter(
            Issue::id.eq(snapshot.id)
                & Issue::organization_id.eq(snapshot.organization_id)
                & Issue::project_id.eq(snapshot.project_id)
                & Issue::deleted_at.is_null()
                & Issue::archived_at.is_null(),
        )
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)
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

    let lookup = action
        .get("_lookup_issues")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let (issue_key, subject, body, issue_url) = if let Some(iss) = issue {
        let base_url = laravel::config().app.url.trim_end_matches('/').to_owned();
        (
            iss.key.clone(),
            render_template_with_ctx(raw_subject, Some(iss), _trigger_payload, lookup),
            render_template_with_ctx(raw_body, Some(iss), _trigger_payload, lookup),
            format!("{base_url}/browse/{}", iss.key),
        )
    } else {
        (
            "AUTOMATION".to_owned(),
            render_template_with_ctx(raw_subject, None, _trigger_payload, lookup),
            render_template_with_ctx(raw_body, None, _trigger_payload, lookup),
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

    let target = resolve_direct_webhook_target(url).await?;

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

    let resp = send_pinned_webhook(target, body).await?;
    if resp.redirect() {
        return Err(workflow::fatal(laravel::Error::msg(
            "Webhook redirects are not allowed",
        )));
    }
    let resp = resp.ensure_successful()?;

    Ok(format!("Sent {channel_type} webhook (HTTP {})", resp.status().as_u16()))
}

async fn resolve_direct_webhook_target(url: &str) -> laravel::Result<integration_sdk::ValidatedTarget> {
    integration_sdk::SsrfPolicy::strict()
        .validate_http_url_with_dns(url)
        .await
        .map_err(|err| match err {
            integration_sdk::SdkError::Transport(_) => laravel::Error::msg("Webhook DNS resolution failed"),
            _ => workflow::fatal(laravel::Error::msg("Webhook destination could not be verified")),
        })
}

async fn send_pinned_webhook(
    target: integration_sdk::ValidatedTarget,
    body: Value,
) -> laravel::Result<client::Response> {
    let invalid_destination = || workflow::fatal(laravel::Error::msg("Webhook destination could not be verified"));
    let parsed = url::Url::parse(&target.url).map_err(|_| invalid_destination())?;
    // Pin the exact hostname used by the HTTP client, including a trailing DNS root dot.
    let host = parsed.host_str().ok_or_else(invalid_destination)?.to_owned();
    laravel::abort_unless(!target.resolved_addrs.is_empty(), 422).map_err(workflow::fatal)?;
    Ok(client::post(target.url)
        .configure_transport(move |transport| {
            transport
                .no_proxy()
                .redirect(client::reqwest::redirect::Policy::none())
                .resolve_to_addrs(&host, &target.resolved_addrs)
        })
        .redact_url()
        .json(body)
        .send()
        .await?)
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
            .await
            .map_err(|_| laravel::Error::msg("Plugin automation action failed"))?;

    if result.status == "failed" {
        return Err(laravel::Error::msg("Plugin automation action failed"));
    }

    Ok("Plugin automation action completed".to_owned())
}

async fn execute_send_chat_message(
    rule: &AutomationRule,
    actor: &User,
    issue: Option<&Issue>,
    page: Option<&Page>,
    trigger_payload: &Value,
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
        .unwrap_or(match (issue, page) {
            (Some(_), _) => "Compasify automation notification for {{issue.key}}: {{issue.summary}}",
            (None, Some(_)) => "Compasify Docs automation notification for {{page.title}}: {{page.url}}",
            _ => "Compasify automation notification",
        });
    let raw_title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(match (issue, page) {
            (Some(_), _) => "Automation Alert: {{issue.key}}",
            (None, Some(_)) => "Docs Automation: {{page.title}}",
            _ => "Automation Alert",
        });

    let custom_ns = docs_automation::build_doc_template_context(page, None, issue, trigger_payload).await;
    let (channel, text, title, issue_key, issue_url) = if let Some(iss) = issue {
        let base_url = laravel::config().app.url.trim_end_matches('/').to_owned();
        (
            render_template(raw_channel, iss),
            docs_automation::render_template_text(&render_template(raw_text, iss), actor, page, Some(iss), &custom_ns),
            docs_automation::render_template_text(&render_template(raw_title, iss), actor, page, Some(iss), &custom_ns),
            Some(iss.key.clone()),
            Some(format!("{base_url}/browse/{}", iss.key)),
        )
    } else if let Some(pg) = page {
        let base_url = laravel::config().app.url.trim_end_matches('/').to_owned();
        let pid = docs_automation::resolve_page_project_id(pg).await.ok().flatten();
        (
            docs_automation::render_template_text(raw_channel, actor, Some(pg), None, &custom_ns),
            docs_automation::render_template_text(raw_text, actor, Some(pg), None, &custom_ns),
            docs_automation::render_template_text(raw_title, actor, Some(pg), None, &custom_ns),
            None,
            Some(format!("{base_url}{}", pg.url_for(pid))),
        )
    } else {
        (
            docs_automation::render_template_text(raw_channel, actor, None, None, &custom_ns),
            docs_automation::render_template_text(raw_text, actor, None, None, &custom_ns),
            docs_automation::render_template_text(raw_title, actor, None, None, &custom_ns),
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
            Ok(_) => {
                record_delivery_log(
                    rule.organization_id,
                    "slack-chatops",
                    "outbound",
                    "automation.send_chat_message",
                    None,
                    Some(200),
                    Some(duration_ms),
                    json!({}),
                    None,
                )
                .await;
                Ok("ChatOps message sent".to_owned())
            }
            Err(_) => {
                let msg = "ChatOps automation delivery failed".to_owned();
                record_delivery_log(
                    rule.organization_id,
                    "slack-chatops",
                    "outbound",
                    "automation.send_chat_message",
                    None,
                    Some(502),
                    Some(duration_ms),
                    json!({}),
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
    if PluginService::active_installations_for_scope(rule.organization_id, project_id)
        .await?
        .iter()
        .any(|installation| installation.plugin_id == "slack-chatops")
    {
        let result = PluginService::execute_automation_action(
            rule.organization_id,
            project_id,
            "slack-chatops",
            "send_chat_message",
            plugin_params,
        )
        .await
        .map_err(|_| laravel::Error::msg("ChatOps automation delivery failed"))?;
        if result.status == "failed" {
            return Err(laravel::Error::msg("ChatOps automation delivery failed"));
        }
        return Ok("ChatOps message sent".to_owned());
    }

    // Fallback: direct SSRF-validated webhook URL via SelfHostedHttpClient (DNS-pinned, no redirects)
    let target_url = plugin_params
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| workflow::fatal(laravel::Error::msg("Missing chat_connection_id or webhook url")))?;
    let validated = resolve_direct_webhook_target(target_url).await?;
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
        .map_err(|_| laravel::Error::msg("ChatOps webhook request failed"))?;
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
            Ok(_) => {
                record_delivery_log(
                    rule.organization_id,
                    "confluence-wiki",
                    "outbound",
                    "automation.create_confluence_page",
                    None,
                    Some(201),
                    Some(duration_ms),
                    json!({}),
                    None,
                )
                .await;
                Ok("Confluence page created".to_owned())
            }
            Err(_) => {
                let msg = "Confluence automation delivery failed".to_owned();
                record_delivery_log(
                    rule.organization_id,
                    "confluence-wiki",
                    "outbound",
                    "automation.create_confluence_page",
                    None,
                    Some(502),
                    Some(duration_ms),
                    json!({}),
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
    .await
    .map_err(|_| laravel::Error::msg("Confluence automation delivery failed"))?;

    if result.status == "failed" {
        return Err(laravel::Error::msg("Confluence automation delivery failed"));
    }
    Ok("Confluence page created".to_owned())
}

fn render_template(template: &str, issue: &Issue) -> String {
    render_template_with_ctx(template, Some(issue), &json!({}), &[])
}

fn render_template_with_ctx(
    template: &str,
    issue: Option<&Issue>,
    trigger_payload: &Value,
    lookup_issues: &[Value],
) -> String {
    let now_date = laravel::now().date();
    let webhook_data = trigger_payload.get("webhook_data").unwrap_or(trigger_payload);
    let ctx = SmartValueContext::from_issue(issue, None, lookup_issues, Some(webhook_data), now_date);
    ctx.render(template)
}

impl AutomationRunWorkflow {
    async fn schedule_delay_step(
        &self,
        planned: &PlannedAction,
        remaining_steps: Vec<PlannedAction>,
        lookup_issues: Vec<Value>,
    ) -> laravel::Result<StepResultLog> {
        let rule = AutomationRule::find_or_fail(self.rule_id).await?;
        let minutes = planned.action.get("minutes").and_then(Value::as_i64).unwrap_or(0);
        let hours = planned.action.get("hours").and_then(Value::as_i64).unwrap_or(0);
        let days = planned.action.get("days").and_then(Value::as_i64).unwrap_or(0);
        let total_minutes = (minutes + hours * 60 + days * 24 * 60).max(0);
        let resume_at = laravel::now()
            .timestamp()
            .checked_add(total_minutes.minutes())
            .unwrap_or_else(|_| laravel::now().timestamp());

        let delayed = create!(AutomationDelayedStep {
            automation_rule_id: rule.id,
            automation_rule_run_id: Some(self.run_record_id),
            organization_id: rule.organization_id,
            issue_id: planned.target_issue_id.or(self.trigger_issue_id),
            resume_at,
            remaining_steps: serde_json::to_value(&remaining_steps).unwrap_or_else(|_| json!([])),
            context_json: json!({
                "lookup_issues": lookup_issues,
                "trigger_payload": self.trigger_payload,
                "trigger_event": self.trigger_event,
                "automation_depth": self.automation_depth,
                "correlation_id": self.correlation_id,
            }),
            status: "pending",
            created_at: laravel::now(),
        })
        .await?;

        Ok(StepResultLog {
            step: format!("action_{}_delay", planned.index),
            branch: planned.branch_label.clone(),
            action_type: "delay".to_owned(),
            target_issue_id: planned.target_issue_id,
            target_page_id: planned.target_page_id,
            created_page_ids: None,
            lookup_issues: None,
            status: "delayed".to_owned(),
            duration_ms: 0,
            attempts: 1,
            detail: format!("Paused execution (delayed step #{}) until {}", delayed.id, resume_at),
        })
    }
}

async fn execute_lookup_issues(
    organization_id: u64,
    actor: &User,
    issue: Option<&Issue>,
    action: &Value,
    trigger_payload: &Value,
    existing_lookup: &[Value],
) -> laravel::Result<(String, Vec<Value>)> {
    let raw_jql = action.get("jql").and_then(Value::as_str).unwrap_or("");
    let rendered_jql = render_template_with_ctx(raw_jql, issue, trigger_payload, existing_lookup);
    let max_items = action.get("limit").and_then(Value::as_u64).unwrap_or(50).clamp(1, 200);
    let page = JqlExecutor::search_paginated(actor, organization_id, &rendered_jql, 1, max_items)
        .await
        .map_err(|err| laravel::Error::msg(format!("JQL lookup error: {err:?}")))?;
    let rows: Vec<Value> = page
        .items()
        .iter()
        .map(|iss| {
            json!({
                "id": iss.id,
                "key": iss.key,
                "summary": iss.summary,
                "project_id": iss.project_id,
                "story_points": iss.story_points,
                "due_date": iss.due_date.map(|d| d.to_string()),
            })
        })
        .collect();
    let count = rows.len();
    Ok((format!("Lookup JQL matched {count} issue(s)"), rows))
}

async fn execute_create_issue(
    rule: &AutomationRule,
    actor: &User,
    source_issue: Option<&Issue>,
    action: &Value,
    trigger_payload: &Value,
    lookup_ctx: &[Value],
    next_depth: u8,
) -> laravel::Result<String> {
    let target_project_id = action
        .get("project_id")
        .and_then(Value::as_u64)
        .or_else(|| source_issue.map(|i| i.project_id))
        .or(rule.project_id)
        .or_abort(404)?;
    let target_project = Project::find_or_fail(target_project_id).await?;
    laravel::abort_unless(target_project.organization_id == rule.organization_id, 404)?;
    actor.authorize(ProjectPolicy::create_issues, &target_project).await?;

    let raw_summary = action.get("summary").and_then(Value::as_str).unwrap_or("Automated Task");
    let summary = render_template_with_ctx(raw_summary, source_issue, trigger_payload, lookup_ctx);
    let description_json = action.get("description").and_then(Value::as_str).map(|d| {
        let rendered = render_template_with_ctx(d, source_issue, trigger_payload, lookup_ctx);
        tiptap::plain_text_to_doc(&rendered)
    });
    let due_date = action.get("due_date").and_then(Value::as_str).and_then(|raw| {
        let rendered = render_template_with_ctx(raw, source_issue, trigger_payload, lookup_ctx);
        rendered.trim().parse::<Date>().ok()
    });
    let issue_type_id = match action.get("issue_type_id").and_then(Value::as_u64) {
        Some(id) => id,
        None => IssueType::query()
            .filter(IssueType::organization_id.eq(rule.organization_id) & IssueType::is_subtask.eq(false))
            .order_by(IssueType::id.asc())
            .first()
            .await?
            .or_abort(404)?
            .id,
    };
    let priority_id = action.get("priority_id").and_then(Value::as_u64);
    let assignee_id = action.get("assignee_id").and_then(Value::as_u64);
    let labels: Vec<String> = action
        .get("labels")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| render_template_with_ctx(s, source_issue, trigger_payload, lookup_ctx))
                .collect()
        })
        .unwrap_or_default();

    let created = create_issue(CreateIssueParams {
        project: target_project,
        reporter: actor.clone(),
        issue_type_id,
        status_id: None,
        priority_id,
        summary,
        description_json,
        assignee_id,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: action.get("story_points").and_then(Value::as_f64),
        original_estimate_minutes: None,
        start_date: None,
        due_date,
        labels,
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: next_depth,
    })
    .await?;

    if let (Some(src), Some(lt_str)) = (source_issue, action.get("link_type").and_then(Value::as_str)) {
        let link_type = match lt_str {
            "blocks" => IssueLinkType::Blocks,
            "precedes" => IssueLinkType::Precedes,
            "duplicates" => IssueLinkType::Duplicates,
            "clones" => IssueLinkType::Clones,
            "causes" => IssueLinkType::Causes,
            _ => IssueLinkType::RelatesTo,
        };
        let _ = create!(IssueLink {
            source_issue_id: src.id,
            target_issue_id: created.id,
            link_type,
            created_by: actor.id,
            created_at: laravel::now(),
        })
        .await;
    }

    Ok(format!("Created cross-project issue {}", created.key))
}

#[allow(clippy::too_many_arguments)]
async fn execute_if_else(
    rule: &AutomationRule,
    actor: &User,
    target_issue: Option<&Issue>,
    target_page: Option<&Page>,
    action: &Value,
    trigger_payload: &Value,
    lookup_ctx: &[Value],
    next_depth: u8,
) -> laravel::Result<String> {
    let mut scope = RelatedIssueScope::default();
    let mut matched = true;
    if let Some(conds) = action.get("conditions").and_then(Value::as_array) {
        for cond in conds {
            if !evaluate_condition(
                actor,
                rule.organization_id,
                target_issue,
                target_page,
                trigger_payload,
                cond,
                &mut scope,
            )
            .await?
            {
                matched = false;
                break;
            }
        }
    }
    let chosen_key = if matched { "then_actions" } else { "else_actions" };
    let chosen = action
        .get(chosen_key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut executed = 0_usize;
    for mut sub_act in chosen {
        if !lookup_ctx.is_empty()
            && let Some(obj) = sub_act.as_object_mut()
        {
            obj.insert("_lookup_issues".to_owned(), Value::Array(lookup_ctx.to_vec()));
        }
        let kind = sub_act.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "add_comment" => {
                if let Some(iss) = target_issue {
                    Box::pin(execute_add_comment(
                        rule.id,
                        iss.clone(),
                        actor,
                        &sub_act,
                        trigger_payload,
                        next_depth,
                    ))
                    .await?;
                    executed += 1;
                }
            }
            "edit_issue" => {
                if let Some(iss) = target_issue {
                    Box::pin(execute_edit_issue(rule.id, iss.clone(), actor, &sub_act, next_depth)).await?;
                    executed += 1;
                }
            }
            "create_issue" => {
                Box::pin(execute_create_issue(
                    rule,
                    actor,
                    target_issue,
                    &sub_act,
                    trigger_payload,
                    lookup_ctx,
                    next_depth,
                ))
                .await?;
                executed += 1;
            }
            "send_email" => {
                Box::pin(execute_send_email(
                    rule.organization_id,
                    target_issue,
                    actor,
                    &sub_act,
                    trigger_payload,
                ))
                .await?;
                executed += 1;
            }
            _ => {}
        }
    }

    Ok(format!("If/Else branch '{}' executed {} action(s)", chosen_key, executed))
}

/// Resumes due `automation_delayed_steps` rows (`status = 'pending' AND resume_at <= now`).
pub async fn process_due_delayed_automation_steps() -> laravel::Result<usize> {
    let now = laravel::now().timestamp();
    let due = AutomationDelayedStep::query()
        .filter(AutomationDelayedStep::status.eq("pending") & AutomationDelayedStep::resume_at.le(now))
        .order_by(AutomationDelayedStep::resume_at.asc())
        .limit(50)
        .get()
        .await?;

    let mut processed = 0_usize;
    for mut step_row in due {
        let result: laravel::Result<()> = async {
            let rule = AutomationRule::find_or_fail(step_row.automation_rule_id).await?;
            let actor = User::find_or_fail(rule.actor_user_id).await?;
            let remaining: Vec<PlannedAction> =
                serde_json::from_value(step_row.remaining_steps.clone()).unwrap_or_default();
            let mut lookup_ctx: Vec<Value> = step_row
                .context_json
                .get("lookup_issues")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let trigger_payload = step_row
                .context_json
                .get("trigger_payload")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let next_depth = step_row
                .context_json
                .get("automation_depth")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u8
                + 1;

            for mut planned in remaining {
                if !lookup_ctx.is_empty()
                    && let Some(obj) = planned.action.as_object_mut()
                {
                    obj.insert("_lookup_issues".to_owned(), Value::Array(lookup_ctx.clone()));
                }
                let issue = match planned.target_issue_id.or(step_row.issue_id) {
                    Some(id) => Issue::find(id).await?,
                    None => None,
                };
                let kind = planned.action.get("type").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "lookup_issues" => {
                        let (_, found) = execute_lookup_issues(
                            rule.organization_id,
                            &actor,
                            issue.as_ref(),
                            &planned.action,
                            &trigger_payload,
                            &lookup_ctx,
                        )
                        .await?;
                        lookup_ctx = found;
                    }
                    "add_comment" => {
                        if let Some(iss) = issue {
                            execute_add_comment(rule.id, iss, &actor, &planned.action, &trigger_payload, next_depth)
                                .await?;
                        }
                    }
                    "edit_issue" => {
                        if let Some(iss) = issue {
                            execute_edit_issue(rule.id, iss, &actor, &planned.action, next_depth).await?;
                        }
                    }
                    "create_issue" => {
                        execute_create_issue(
                            &rule,
                            &actor,
                            issue.as_ref(),
                            &planned.action,
                            &trigger_payload,
                            &lookup_ctx,
                            next_depth,
                        )
                        .await?;
                    }
                    "if_else" => {
                        execute_if_else(
                            &rule,
                            &actor,
                            issue.as_ref(),
                            None,
                            &planned.action,
                            &trigger_payload,
                            &lookup_ctx,
                            next_depth,
                        )
                        .await?;
                    }
                    "send_email" => {
                        execute_send_email(
                            rule.organization_id,
                            issue.as_ref(),
                            &actor,
                            &planned.action,
                            &trigger_payload,
                        )
                        .await?;
                    }
                    _ => {}
                }
            }
            Ok(())
        }
        .await;

        match result {
            Ok(()) => {
                update!(step_row {
                    status: "executed",
                    executed_at: Some(laravel::now()),
                })
                .await?;
                processed += 1;
            }
            Err(err) => {
                let msg = err.to_string();
                update!(step_row {
                    status: "failed",
                    executed_at: Some(laravel::now()),
                    error_message: Some(msg.as_str()),
                })
                .await?;
            }
        }
    }

    Ok(processed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn direct_webhook_transport_uses_pinned_address_and_does_not_follow_redirects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            assert!(request.starts_with(b"POST /hook HTTP/1.1\r\n"));
            let mut body = [0; 2];
            socket.read_exact(&mut body).await.unwrap();
            assert_eq!(&body, b"{}");
            socket
                .write_all(b"HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
        });
        let target = integration_sdk::ValidatedTarget {
            scheme: "http".to_owned(),
            host: "pin-fixture.invalid".to_owned(),
            port: address.port(),
            url: format!("http://pin-fixture.invalid.:{}/hook", address.port()),
            resolved_addrs: vec![address],
        };
        let app = laravel::Application::configure().create();
        let response = app
            .scope(async || {
                tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    send_pinned_webhook(target, json!({})),
                )
                .await
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(response.status().as_u16(), 302);
        server.await.unwrap();
    }
}
