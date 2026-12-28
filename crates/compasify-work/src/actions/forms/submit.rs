use std::collections::HashMap;

use laravel::db;
use laravel::http::{Created, Response, UploadedFile};
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{InvalidInput, invalid};
use serde_json::{Map, Value, json};

use crate::actions::forms::{FormFieldConfig, intake_fields, missing_required_intake_field, parse_form_date};
use crate::actions::issues::create::{
    CreateIssueParams, create_public_intake_issue, create_user_issue_with_assignment_source,
};
use crate::models::{
    ActivityAction, Attachment, FormChannel, FormSubmission, FormSubmissionRoute, Issue, IssueActivity,
    OrganizationMember, Project, ProjectForm, User,
};
use crate::services::custom_fields::CustomFieldService;
use crate::services::{file_storage, tiptap};

#[laravel::input]
#[validate(anyone)]
pub struct SubmitFormInput {
    pub values: Option<Value>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub priority_id: Option<Value>,
    pub assignee_id: Option<Value>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub story_points: Option<Value>,
    pub labels: Option<Value>,
    pub component_ids: Option<Value>,
    pub fix_version_ids: Option<Value>,
    pub reporter_name: Option<String>,
    pub reporter_email: Option<String>,
    pub submitter_name: Option<String>,
    pub submitter_email: Option<String>,
    pub custom_fields: Option<Value>,
    #[serde(default)]
    #[validate(file, max_kilobytes(16384))]
    pub attachments: Option<Vec<UploadedFile>>,
    #[validate(file, max_kilobytes(16384))]
    pub attachment: Option<UploadedFile>,
}

pub struct FormSubmitOutcome {
    pub issue: Issue,
    pub submission: FormSubmission,
    pub routed_to: FormSubmissionRoute,
    pub confirmation_message: Option<String>,
    pub launched_issue_keys: Vec<String>,
}

/// Resolves whether a form submission routes to the Project Inbox Triage Queue or Backlog.
pub fn resolve_submission_route(form: &ProjectForm) -> FormSubmissionRoute {
    if form.route_to_inbox {
        FormSubmissionRoute::Inbox
    } else {
        FormSubmissionRoute::Backlog
    }
}

fn evaluate_branching_rules(
    rules: &Value,
    payload: &Map<String, Value>,
    priority_id: &mut Option<u64>,
    labels: &mut Vec<String>,
    route_to_inbox: &mut bool,
) {
    let Some(arr) = rules.as_array() else {
        return;
    };
    for rule in arr {
        let match_mode = rule.get("match_mode").and_then(Value::as_str).unwrap_or("all");
        let Some(conds) = rule.get("conditions").and_then(Value::as_array) else {
            continue;
        };
        if conds.is_empty() {
            continue;
        }
        let check = |c: &Value| -> bool {
            let field = c.get("field").and_then(Value::as_str).unwrap_or("");
            let op = c.get("operator").and_then(Value::as_str).unwrap_or("eq");
            let expected = c.get("value").and_then(Value::as_str).unwrap_or("");
            let actual_val = payload.get(field);
            let actual = actual_val
                .and_then(|v| v.as_str().map(str::to_owned).or_else(|| Some(v.to_string())))
                .unwrap_or_default();
            match op {
                "eq" => actual.eq_ignore_ascii_case(expected),
                "ne" => !actual.eq_ignore_ascii_case(expected),
                "contains" => actual.to_lowercase().contains(&expected.to_lowercase()),
                "not_empty" => !actual.trim().is_empty(),
                "is_empty" => actual.trim().is_empty(),
                _ => false,
            }
        };
        let matched = if match_mode == "any" {
            conds.iter().any(check)
        } else {
            conds.iter().all(check)
        };
        if !matched {
            continue;
        }
        if let Some(pid) = rule.get("set_priority_id").and_then(Value::as_u64) {
            *priority_id = Some(pid);
        }
        if let Some(lbls) = rule.get("set_labels").and_then(Value::as_array) {
            for l in lbls.iter().filter_map(Value::as_str) {
                let s = l.trim().to_owned();
                if !s.is_empty() && !labels.contains(&s) {
                    labels.push(s);
                }
            }
        }
        if let Some(r) = rule.get("route_to_inbox").and_then(Value::as_bool) {
            *route_to_inbox = r;
        }
    }
}

pub async fn submit_form(
    project: &Project,
    project_form: &ProjectForm,
    channel: FormChannel,
    auth_user: Option<&User>,
    request: Request,
) -> laravel::Result<Response> {
    let outcome = execute_form_submission(project, project_form, channel, auth_user, &request).await?;

    let issue_url = format!("/browse/{}", outcome.issue.key);
    let routed_str = match outcome.routed_to {
        FormSubmissionRoute::Backlog => "backlog",
        FormSubmissionRoute::Inbox => "inbox",
    };

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "issue": {
                "id": outcome.issue.id,
                "key": outcome.issue.key,
                "url": issue_url,
            },
            "submission_id": outcome.submission.id,
            "routed_to": routed_str,
            "launched_issue_keys": outcome.launched_issue_keys,
            "confirmation_message": outcome.confirmation_message,
        }))
        .into_response());
    }

    inertia::flash(
        "form_submission",
        json!({
            "issue": {
                "id": outcome.issue.id,
                "key": outcome.issue.key,
                "url": issue_url,
            },
            "submission_id": outcome.submission.id,
            "routed_to": routed_str,
            "confirmation_message": outcome.confirmation_message,
        }),
    )?;
    inertia::flash(
        "toast",
        outcome
            .confirmation_message
            .unwrap_or_else(|| format!("Created issue {}", outcome.issue.key)),
    )?;

    Ok(Redirect::back().into_response())
}

pub async fn execute_form_submission(
    project: &Project,
    project_form: &ProjectForm,
    channel: FormChannel,
    auth_user: Option<&User>,
    request: &Request,
) -> laravel::Result<FormSubmitOutcome> {
    let applicable = CustomFieldService::issue_fields(project, project_form.issue_type_id, "create").await?;
    let fields = intake_fields(&project_form.fields_config, &applicable, channel);
    if missing_required_intake_field(&fields, &applicable, channel).is_some() {
        return Err(laravel::abort(404));
    }
    let mut input = request.validate::<SubmitFormInput>().await?;
    let raw_body: Map<String, Value> = request.parse::<Map<String, Value>>().unwrap_or_default();

    let mut files = input.attachments.take().unwrap_or_default();
    if let Some(single) = input.attachment.take() {
        files.push(single);
    }

    if !project_form.allow_attachments && !files.is_empty() {
        invalid!(attachments => "Attachments are not allowed on this form.");
    }

    let supplied_map = collect_supplied_values(&input, &raw_body);
    let custom_field_key_map = applicable
        .into_iter()
        .map(|field| (field.id, field.field_key))
        .collect();

    let ResolvedFields {
        standard: resolved_standard,
        custom: whitelisted_custom_fields,
        payload: sanitized_payload,
        assignment_is_explicit,
    } = resolve_whitelisted_fields(channel, &fields, &supplied_map, &custom_field_key_map)?;

    let summary = resolved_standard
        .get("summary")
        .and_then(value_as_trimmed_string)
        .unwrap_or_default();
    if summary.is_empty() {
        invalid!(summary => "The summary field is required.");
    }
    if summary.chars().count() > 500 {
        invalid!(summary => "The summary may not be greater than 500 characters.");
    }

    let submitter_name = resolved_standard.get("reporter_name").and_then(value_as_trimmed_string);
    let submitter_email = resolved_standard
        .get("reporter_email")
        .and_then(value_as_trimmed_string);

    if let Some(ref email) = submitter_email
        && !is_valid_email(email)
    {
        invalid!(reporter_email => "The reporter email must be a valid email address.");
    }

    if channel == FormChannel::Public
        && let Some(domains) = project_form.allowed_email_domains.as_array()
        && !domains.is_empty()
    {
        let allowed: Vec<String> = domains
            .iter()
            .filter_map(Value::as_str)
            .map(|d| d.trim().trim_start_matches('@').to_lowercase())
            .filter(|d| !d.is_empty())
            .collect();
        if !allowed.is_empty() {
            let email_domain = submitter_email
                .as_deref()
                .and_then(|e| e.rsplit_once('@').map(|(_, d)| d.trim().to_lowercase()));
            if !email_domain.is_some_and(|d| allowed.contains(&d)) {
                invalid!(reporter_email => "Your email domain is not allowed to submit this form.");
            }
        }
    }

    let mut priority_id = parse_optional_u64(resolved_standard.get("priority_id"), "priority_id")?;
    let assignee_id = if channel == FormChannel::Internal {
        parse_optional_u64(resolved_standard.get("assignee_id"), "assignee_id")?
    } else {
        None
    };
    let start_date = parse_optional_date(resolved_standard.get("start_date"), "start_date")?;
    let due_date = parse_optional_date(resolved_standard.get("due_date"), "due_date")?;
    let story_points = parse_optional_story_points(resolved_standard.get("story_points"))?;
    let mut labels = parse_string_list(resolved_standard.get("labels"));
    let component_ids = parse_u64_list(resolved_standard.get("component_ids"), "component_ids")?;
    let fix_version_ids = parse_u64_list(resolved_standard.get("fix_version_ids"), "fix_version_ids")?;
    let mut effective_route_to_inbox = project_form.route_to_inbox;
    evaluate_branching_rules(
        &project_form.branching_rules,
        &sanitized_payload,
        &mut priority_id,
        &mut labels,
        &mut effective_route_to_inbox,
    );

    let reporter = match channel {
        FormChannel::Internal => match auth_user {
            Some(u) => u.clone(),
            None => return Err(laravel::abort(401)),
        },
        FormChannel::Public => resolve_public_reporter(project, project_form).await?,
    };

    let raw_description = resolved_standard.get("description").and_then(value_as_trimmed_string);

    let combined_description = build_description_text(
        channel,
        project_form,
        submitter_name.as_deref(),
        submitter_email.as_deref(),
        raw_description.as_deref(),
    );
    let description_json = combined_description.as_deref().map(tiptap::plain_text_to_doc);

    let mut stored_files = Vec::with_capacity(files.len());
    let result = db::transaction(async |_| {
        let params = CreateIssueParams {
            project: project.clone(),
            reporter: reporter.clone(),
            issue_type_id: project_form.issue_type_id,
            status_id: None,
            priority_id,
            summary,
            description_json,
            assignee_id,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points,
            original_estimate_minutes: None,
            start_date,
            due_date,
            labels,
            component_ids,
            fix_version_ids,
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        };
        let mut issue = if channel == FormChannel::Public {
            create_public_intake_issue(params, whitelisted_custom_fields).await?
        } else {
            create_user_issue_with_assignment_source(params, whitelisted_custom_fields, assignment_is_explicit).await?
        };

        persist_attachments(&issue, &reporter, &files, &mut stored_files).await?;

        let routed_to = if effective_route_to_inbox {
            FormSubmissionRoute::Inbox
        } else {
            FormSubmissionRoute::Backlog
        };
        if routed_to == FormSubmissionRoute::Inbox {
            let src = if channel == FormChannel::Public {
                "public_form"
            } else {
                "form"
            };
            laravel::model::update!(issue {
                intake_status: Some(crate::models::IntakeStatus::Pending),
                intake_source: Some(src),
            })
            .await?;
            let _ = crate::http::handlers::project_inbox::apply_triage_rules_to_issue(project, &mut issue).await?;
        }

        let mut launched_issue_keys = Vec::new();
        if let Some(bp_id) = project_form.blueprint_id
            && let Some(bp) = crate::models::ProjectBlueprint::find(bp_id).await?
            && bp.organization_id == project.organization_id
        {
            let launch_date = project_form
                .blueprint_launch_date_field
                .as_deref()
                .and_then(|field| sanitized_payload.get(field))
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<laravel::time::civil::Date>().ok())
                .or(start_date)
                .unwrap_or_else(|| laravel::now().date());
            launched_issue_keys = crate::http::handlers::project_blueprints::deploy_blueprint_into_project(
                &bp,
                project,
                &reporter,
                launch_date,
                &std::collections::HashMap::new(),
            )
            .await?;
        }
        let (recorded_name, recorded_email) = match channel {
            FormChannel::Internal => (
                submitter_name.or_else(|| Some(reporter.name.clone())),
                submitter_email.or_else(|| Some(reporter.email.clone())),
            ),
            FormChannel::Public => (submitter_name, submitter_email),
        };

        let submission = create!(FormSubmission {
            organization_id: project.organization_id,
            project_id: project.id,
            project_form_id: project_form.id,
            issue_id: Some(issue.id),
            submitted_by: match channel {
                FormChannel::Internal => Some(reporter.id),
                FormChannel::Public => None,
            },
            channel,
            submitter_name: recorded_name,
            submitter_email: recorded_email,
            routed_to,
            payload: Value::Object(sanitized_payload),
            attachment_count: files.len() as i32,
            created_at: laravel::now(),
        })
        .await?;

        Ok(FormSubmitOutcome {
            issue,
            submission,
            routed_to,
            confirmation_message: project_form.confirmation_message.clone(),
            launched_issue_keys,
        })
    })
    .await;
    if result.is_err() {
        for (disk_name, path) in stored_files {
            let _ = file_storage::delete_stored(&disk_name, &path).await;
        }
    }
    result
}

fn collect_supplied_values(input: &SubmitFormInput, raw_body: &Map<String, Value>) -> Map<String, Value> {
    let mut map = Map::new();

    if let Some(ref vals) = input.values {
        merge_json_or_object(&mut map, vals);
    }

    if let Some(nested_cf) = map.get("custom_fields").cloned() {
        merge_json_or_object(&mut map, &nested_cf);
    }

    if let Some(ref cf) = input.custom_fields {
        merge_json_or_object(&mut map, cf);
    }

    for (key, val) in raw_body {
        if matches!(
            key.as_str(),
            "values" | "custom_fields" | "attachments" | "attachment" | "_token" | "_form"
        ) {
            continue;
        }
        let parsed_val = normalize_multipart_value(key, val);
        map.insert(key.clone(), parsed_val);
    }

    map
}

fn merge_json_or_object(target: &mut Map<String, Value>, val: &Value) {
    match val {
        Value::Object(obj) => {
            for (k, v) in obj {
                target.insert(k.clone(), v.clone());
            }
        }
        Value::String(s) => {
            if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(s.trim()) {
                for (k, v) in obj {
                    target.insert(k, v);
                }
            }
        }
        _ => {}
    }
}

fn normalize_multipart_value(key: &str, val: &Value) -> Value {
    if let Value::String(s) = val {
        let trimmed = s.trim();
        if (key == "labels"
            || key == "component_ids"
            || key == "fix_version_ids"
            || key.starts_with("cf_")
            || key.starts_with("cf["))
            && (trimmed.starts_with('[') || trimmed.starts_with('{'))
            && let Ok(parsed) = serde_json::from_str::<Value>(trimmed)
        {
            return parsed;
        }
    }
    val.clone()
}

struct ResolvedFields {
    standard: Map<String, Value>,
    custom: Map<String, Value>,
    payload: Map<String, Value>,
    assignment_is_explicit: bool,
}

fn resolve_whitelisted_fields(
    channel: FormChannel,
    fields: &[FormFieldConfig],
    supplied_map: &Map<String, Value>,
    custom_field_keys: &HashMap<u64, String>,
) -> laravel::Result<ResolvedFields> {
    let mut standard_values = Map::new();
    let mut custom_values = Map::new();
    let mut payload = Map::new();
    let mut errors = InvalidInput::new();
    let mut assignment_is_explicit = false;

    for field in fields {
        let is_public_assignee =
            channel == FormChannel::Public && field.source == "standard" && field.field_key == "assignee_id";

        if is_public_assignee {
            // Strip/ignore assignee_id on unauthenticated public intake forms.
            continue;
        }

        if let Some(condition) = &field.show_when {
            let matches = fields
                .iter()
                .find(|source| source.field_key == condition.field_key)
                .filter(|source| !source.hidden && source.show_when.is_none() && source.field_key != "assignee_id")
                .and_then(|source| {
                    find_supplied_for_field(source, supplied_map, custom_field_keys)
                        .filter(|value| !is_empty_value(value))
                        .or(source.default_value.as_ref())
                })
                .is_some_and(|value| {
                    if condition.field_key == "priority_id" {
                        let actual = parse_optional_u64(Some(value), "priority_id").ok().flatten();
                        return actual.is_some() && actual == condition.equals.trim().parse::<u64>().ok();
                    }
                    if matches!(condition.field_key.as_str(), "start_date" | "due_date") {
                        let actual = value.as_str().and_then(parse_form_date);
                        return actual.is_some() && actual == parse_form_date(&condition.equals);
                    }
                    match value {
                        Value::String(text) => text.trim() == condition.equals.trim(),
                        Value::Number(number) => number.to_string() == condition.equals.trim(),
                        Value::Bool(flag) => flag.to_string() == condition.equals.trim().to_ascii_lowercase(),
                        Value::Array(items) => items.iter().any(|item| match item {
                            Value::String(text) => text.trim() == condition.equals.trim(),
                            Value::Number(number) => number.to_string() == condition.equals.trim(),
                            _ => false,
                        }),
                        _ => false,
                    }
                });
            if !matches {
                continue;
            }
        }

        let effective = if field.hidden {
            field.default_value.clone().filter(|v| !is_empty_value(v))
        } else {
            let supplied = find_supplied_for_field(field, supplied_map, custom_field_keys);
            match supplied {
                Some(Value::Null) if field.source == "custom" => Some(Value::Null),
                Some(v) if !is_empty_value(v) => {
                    if field.source == "standard" && field.field_key == "assignee_id" {
                        // The form renderer submits its prefilled default along with user edits.
                        let selected = parse_optional_u64(Some(v), "assignee_id")?;
                        let default = parse_optional_u64(field.default_value.as_ref(), "assignee_id");
                        assignment_is_explicit = !default.is_ok_and(|default| default == selected);
                    }
                    Some(v.clone())
                }
                _ => field.default_value.clone().filter(|v| !is_empty_value(v)),
            }
        };

        if field.required && !field.hidden && effective.as_ref().is_none_or(Value::is_null) {
            errors.add(field.field_key.clone(), format!("{} is required.", field.label));
            continue;
        }

        if let Some(val) = effective {
            payload.insert(field.field_key.clone(), val.clone());
            if field.source == "custom" {
                if let Some(cf_id) = field
                    .custom_field_id
                    .or_else(|| CustomFieldService::parse_custom_field_id_from_key(&field.field_key))
                {
                    custom_values.insert(format!("cf_{cf_id}"), val);
                }
            } else {
                standard_values.insert(field.field_key.clone(), val);
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors.into());
    }

    Ok(ResolvedFields {
        standard: standard_values,
        custom: custom_values,
        payload,
        assignment_is_explicit,
    })
}

fn find_supplied_for_field<'a>(
    field: &FormFieldConfig,
    supplied_map: &'a Map<String, Value>,
    custom_field_keys: &HashMap<u64, String>,
) -> Option<&'a Value> {
    if field.source == "custom" {
        let cf_id = field
            .custom_field_id
            .or_else(|| CustomFieldService::parse_custom_field_id_from_key(&field.field_key))?;
        let cf_under = format!("cf_{cf_id}");
        let cf_bracket = format!("cf[{cf_id}]");
        return supplied_map
            .get(&cf_under)
            .or_else(|| supplied_map.get(&cf_bracket))
            .or_else(|| supplied_map.get(&field.field_key))
            .or_else(|| custom_field_keys.get(&cf_id).and_then(|key| supplied_map.get(key)))
            .or_else(|| supplied_map.get(&cf_id.to_string()));
    }

    match field.field_key.as_str() {
        "reporter_name" => supplied_map
            .get("reporter_name")
            .filter(|v| !is_empty_value(v))
            .or_else(|| supplied_map.get("submitter_name").filter(|v| !is_empty_value(v))),
        "reporter_email" => supplied_map
            .get("reporter_email")
            .filter(|v| !is_empty_value(v))
            .or_else(|| supplied_map.get("submitter_email").filter(|v| !is_empty_value(v))),
        _ => supplied_map.get(&field.field_key),
    }
}

pub(super) fn is_empty_value(val: &Value) -> bool {
    match val {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(arr) => arr.is_empty(),
        Value::Object(obj) => obj.is_empty(),
        Value::Bool(_) | Value::Number(_) => false,
    }
}

fn value_as_trimmed_string(val: &Value) -> Option<String> {
    match val {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn field_invalid(field: &str, msg: impl Into<String>) -> laravel::Error {
    let mut errors = InvalidInput::new();
    errors.add(field.to_owned(), msg.into());
    errors.into()
}

fn parse_optional_u64(val: Option<&Value>, field: &str) -> laravel::Result<Option<u64>> {
    let Some(v) = val else {
        return Ok(None);
    };
    if is_empty_value(v) {
        return Ok(None);
    }
    let parsed = match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    };
    let Some(id) = parsed else {
        return Err(field_invalid(field, format!("Invalid {field} value.")));
    };
    Ok(Some(id))
}

fn parse_optional_story_points(val: Option<&Value>) -> laravel::Result<Option<f64>> {
    let Some(v) = val else {
        return Ok(None);
    };
    if is_empty_value(v) {
        return Ok(None);
    }
    let parsed = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    let Some(points) = parsed.filter(|n| n.is_finite() && *n >= 0.0) else {
        invalid!(story_points => "Story points must be a non-negative number.");
    };
    Ok(Some(points))
}

fn parse_optional_date(val: Option<&Value>, field: &str) -> laravel::Result<Option<Date>> {
    let Some(v) = val else {
        return Ok(None);
    };
    if is_empty_value(v) {
        return Ok(None);
    }
    let Some(s) = v.as_str().map(str::trim) else {
        return Err(field_invalid(field, format!("Invalid date format for {field}.")));
    };
    let Some(date) = parse_form_date(s) else {
        return Err(field_invalid(field, format!("Expected YYYY-MM-DD date for {field}.")));
    };
    Ok(Some(date))
}

fn parse_string_list(val: Option<&Value>) -> Vec<String> {
    let Some(v) = val else {
        return Vec::new();
    };
    match v {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|item| {
                item.as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .collect(),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('[')
                && let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(trimmed)
            {
                return arr
                    .iter()
                    .filter_map(|item| {
                        item.as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                    })
                    .collect();
            }
            trimmed
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        }
        _ => Vec::new(),
    }
}

fn parse_u64_list(val: Option<&Value>, field: &str) -> laravel::Result<Vec<u64>> {
    let Some(v) = val else {
        return Ok(Vec::new());
    };
    if is_empty_value(v) {
        return Ok(Vec::new());
    }
    match v {
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let parsed = item
                    .as_u64()
                    .or_else(|| item.as_str().and_then(|s| s.trim().parse::<u64>().ok()));
                let Some(id) = parsed else {
                    return Err(field_invalid(field, format!("Invalid ID in {field}.")));
                };
                out.push(id);
            }
            Ok(out)
        }
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('[')
                && let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(trimmed)
            {
                return parse_u64_list(Some(&Value::Array(arr)), field);
            }
            let mut out = Vec::new();
            for part in trimmed.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                let Ok(id) = part.parse::<u64>() else {
                    return Err(field_invalid(field, format!("Invalid ID in {field}.")));
                };
                out.push(id);
            }
            Ok(out)
        }
        Value::Number(n) => {
            let Some(id) = n.as_u64() else {
                return Err(field_invalid(field, format!("Invalid ID in {field}.")));
            };
            Ok(vec![id])
        }
        _ => Err(field_invalid(field, format!("Invalid list for {field}."))),
    }
}

fn is_valid_email(email: &str) -> bool {
    let trimmed = email.trim();
    if trimmed.contains(char::is_whitespace) || trimmed.len() > 255 {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

async fn resolve_public_reporter(project: &Project, form: &ProjectForm) -> laravel::Result<User> {
    let mut candidates = Vec::new();
    if let Some(uid) = form.default_reporter_id {
        candidates.push(uid);
    }
    if let Some(uid) = project.lead_id
        && !candidates.contains(&uid)
    {
        candidates.push(uid);
    }

    for uid in candidates {
        let is_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(uid),
            )
            .exists()
            .await?;
        if is_member && let Some(user) = User::find(uid).await? {
            return Ok(user);
        }
    }

    User::find_or_fail(form.created_by).await
}

fn build_description_text(
    channel: FormChannel,
    form: &ProjectForm,
    submitter_name: Option<&str>,
    submitter_email: Option<&str>,
    raw_description: Option<&str>,
) -> Option<String> {
    let attribution = match channel {
        FormChannel::Public => {
            let who = match (submitter_name, submitter_email) {
                (Some(name), Some(email)) => format!(" by {name} <{email}>"),
                (Some(name), None) => format!(" by {name}"),
                (None, Some(email)) => format!(" by <{email}>"),
                (None, None) => String::new(),
            };
            Some(format!("Submitted via form \"{}\"{who}", form.title))
        }
        FormChannel::Internal => match (submitter_name, submitter_email) {
            (Some(name), Some(email)) => Some(format!("Submitted via form \"{}\": {name} <{email}>", form.title)),
            (Some(name), None) => Some(format!("Submitted via form \"{}\": {name}", form.title)),
            (None, Some(email)) => Some(format!("Submitted via form \"{}\": <{email}>", form.title)),
            (None, None) => None,
        },
    };

    match (attribution, raw_description) {
        (Some(attr), Some(desc)) => Some(format!("{attr}\n\n{desc}")),
        (Some(attr), None) => Some(attr),
        (None, Some(desc)) => Some(desc.to_owned()),
        (None, None) => None,
    }
}

async fn persist_attachments(
    issue: &Issue,
    reporter: &User,
    files: &[UploadedFile],
    stored_files: &mut Vec<(String, String)>,
) -> laravel::Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let (storage_disk, disk) = file_storage::current_disk().await?;
    let dir = format!("attachments/{}", issue.id);
    for file in files {
        let filename = file.client_name().to_owned();
        let mime_type = file
            .content_type()
            .map(str::to_owned)
            .unwrap_or_else(|| "application/octet-stream".to_owned());
        let size_bytes = file.size() as i64;
        let storage_path = disk.put_file(&dir, file).await?;
        stored_files.push((storage_disk.clone(), storage_path.clone()));
        let attachment = create!(Attachment {
            issue_id: issue.id,
            uploader_id: reporter.id,
            filename: filename.clone(),
            storage_disk: &storage_disk,
            storage_path,
            mime_type,
            size_bytes,
            created_at: laravel::now(),
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(reporter.id),
            action: ActivityAction::Attached,
            field_name: Some("attachment"),
            new_value: Some(json!(attachment.id)),
            new_display: Some(filename),
            created_at: laravel::now(),
        })
        .await?;
    }
    Ok(())
}
