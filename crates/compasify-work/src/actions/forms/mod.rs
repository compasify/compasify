pub mod submit;

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    FormChannel, FormSubmissionRoute, IssueType, OrganizationMember, Project, ProjectForm, ProjectPolicy, User,
};
use crate::services::custom_fields::{
    CustomFieldService, ResolvedCustomFieldDto, is_people_field, is_usable_non_people_default,
};
use crate::services::issue_security::IssueSecurityService;

pub const STANDARD_FORM_FIELD_KEYS: &[&str] = &[
    "summary",
    "description",
    "priority_id",
    "assignee_id",
    "start_date",
    "due_date",
    "story_points",
    "labels",
    "component_ids",
    "fix_version_ids",
    "reporter_name",
    "reporter_email",
];

const CONDITION_SOURCE_KEYS: &[&str] = &[
    "summary",
    "description",
    "priority_id",
    "start_date",
    "due_date",
    "story_points",
    "labels",
    "reporter_name",
    "reporter_email",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormFieldCondition {
    pub field_key: String,
    pub equals: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormFieldConfig {
    #[serde(default)]
    pub id: String,
    pub source: String,
    pub field_key: String,
    #[serde(default)]
    pub custom_field_id: Option<u64>,
    pub label: String,
    #[serde(default)]
    pub help_text: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub default_value: Option<Value>,
    #[serde(default)]
    pub order: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_when: Option<FormFieldCondition>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProjectFormDto {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub created_by: u64,
    pub default_reporter_id: Option<u64>,
    pub issue_type_id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue_type: Option<IssueType>,
    pub title: String,
    pub description: Option<String>,
    pub slug: String,
    pub public_token: String,
    pub fields_config: Vec<FormFieldConfig>,
    pub allow_attachments: bool,
    pub internal_enabled: bool,
    pub public_enabled: bool,
    pub route_to_inbox: bool,
    pub blueprint_id: Option<u64>,
    pub blueprint_launch_date_field: Option<String>,
    pub allowed_email_domains: Value,
    pub branding_config: Value,
    pub branching_rules: Value,
    pub is_active: bool,
    pub confirmation_message: Option<String>,
    pub submission_count: usize,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Serialize, db::FromRow)]
pub struct FormSubmissionDto {
    pub id: u64,
    pub organization_id: u64,
    pub project_id: u64,
    pub project_form_id: u64,
    pub issue_id: Option<u64>,
    pub issue_key: Option<String>,
    pub submitted_by: Option<u64>,
    pub channel: FormChannel,
    pub submitter_name: Option<String>,
    pub submitter_email: Option<String>,
    pub routed_to: FormSubmissionRoute,
    pub payload: Value,
    pub attachment_count: i32,
    pub created_at: Timestamp,
}

pub fn project_form_to_dto(
    form: ProjectForm,
    issue_type: Option<IssueType>,
    submission_count: usize,
) -> ProjectFormDto {
    let fields_config = parse_fields_config(&form.fields_config);
    ProjectFormDto {
        id: form.id,
        organization_id: form.organization_id,
        project_id: form.project_id,
        created_by: form.created_by,
        default_reporter_id: form.default_reporter_id,
        issue_type_id: form.issue_type_id,
        issue_type,
        title: form.title,
        description: form.description,
        slug: form.slug,
        public_token: form.public_token,
        fields_config,
        allow_attachments: form.allow_attachments,
        internal_enabled: form.internal_enabled,
        public_enabled: form.public_enabled,
        route_to_inbox: form.route_to_inbox,
        blueprint_id: form.blueprint_id,
        blueprint_launch_date_field: form.blueprint_launch_date_field,
        allowed_email_domains: form.allowed_email_domains,
        branding_config: form.branding_config,
        branching_rules: form.branching_rules,
        is_active: form.is_active,
        confirmation_message: form.confirmation_message,
        submission_count,
        created_at: form.created_at,
        updated_at: form.updated_at,
    }
}

#[derive(db::FromRow)]
struct SubmissionCount {
    project_form_id: i64,
    count: i64,
}

pub async fn visible_submissions(
    user: &User,
    project: &Project,
    include_recent: bool,
) -> laravel::Result<(HashMap<u64, usize>, Vec<FormSubmissionDto>)> {
    if !user.can(ProjectPolicy::administer, project).await? || !user.can(ProjectPolicy::browse, project).await? {
        return Ok((HashMap::new(), Vec::new()));
    }

    let mut next_parameter = 3;
    let (security, bindings) = IssueSecurityService::sql_filter_for_user(
        user.id,
        project.organization_id,
        std::slice::from_ref(project),
        &mut next_parameter,
    )
    .await?;
    let scope = format!(
        "FROM form_submissions s
         JOIN issues i ON i.id = s.issue_id AND i.project_id = s.project_id AND i.organization_id = s.organization_id
         WHERE s.project_id = $1 AND s.organization_id = $2 AND i.deleted_at IS NULL AND {security}"
    );
    let connection = db::default_connection()?;
    let mut counts_query = connection
        .query(db::AssertSqlSafe(format!(
            "SELECT s.project_form_id, COUNT(*) AS count {scope} GROUP BY s.project_form_id"
        )))
        .bind(project.id)
        .bind(project.organization_id);
    for binding in &bindings {
        counts_query = counts_query.bind(binding.clone());
    }
    let counts = counts_query
        .select_as::<SubmissionCount>()
        .await?
        .into_iter()
        .map(|row| (row.project_form_id as u64, row.count as usize))
        .collect();
    if !include_recent {
        return Ok((counts, Vec::new()));
    }

    let mut recent_query = connection
        .query(db::AssertSqlSafe(format!(
            "SELECT s.*, i.key AS issue_key {scope} ORDER BY s.id DESC LIMIT 250"
        )))
        .bind(project.id)
        .bind(project.organization_id);
    for binding in bindings {
        recent_query = recent_query.bind(binding);
    }
    let recent = recent_query.select_as::<FormSubmissionDto>().await?;
    Ok((counts, recent))
}

pub fn parse_fields_config(raw: &Value) -> Vec<FormFieldConfig> {
    let Some(arr) = raw.as_array() else {
        return Vec::new();
    };
    let mut items: Vec<FormFieldConfig> = arr
        .iter()
        .filter_map(|v| serde_json::from_value::<FormFieldConfig>(v.clone()).ok())
        .collect();
    items.sort_by_key(|f| f.order);
    items
}

impl FormFieldConfig {
    pub fn custom_id(&self) -> Option<u64> {
        self.custom_field_id
            .or_else(|| CustomFieldService::parse_custom_field_id_from_key(&self.field_key))
    }
}

pub fn intake_fields(
    raw: &Value,
    custom_fields: &[ResolvedCustomFieldDto],
    channel: FormChannel,
) -> Vec<FormFieldConfig> {
    parse_fields_config(raw)
        .into_iter()
        .filter(|field| match field.source.as_str() {
            "standard" => channel != FormChannel::Public || field.field_key != "assignee_id",
            "custom" => custom_fields.iter().any(|custom| {
                Some(custom.id) == field.custom_id()
                    && (channel != FormChannel::Public || !is_people_field(custom.field_type))
            }),
            _ => false,
        })
        .collect()
}

pub fn missing_required_intake_field<'a>(
    fields: &[FormFieldConfig],
    custom_fields: &'a [ResolvedCustomFieldDto],
    channel: FormChannel,
) -> Option<&'a ResolvedCustomFieldDto> {
    custom_fields.iter().filter(|field| field.is_required).find(|custom| {
        if is_people_field(custom.field_type) {
            return channel == FormChannel::Public;
        }
        let config = fields
            .iter()
            .find(|field| field.source == "custom" && field.custom_id() == Some(custom.id));
        let context_default = custom
            .default_value
            .as_ref()
            .is_some_and(|value| is_usable_non_people_default(custom, value));
        let Some(config) = config else {
            return !context_default;
        };
        let form_default = config
            .default_value
            .as_ref()
            .filter(|value| !submit::is_empty_value(value));
        if config.hidden {
            return !form_default.map_or(context_default, |value| is_usable_non_people_default(custom, value));
        }
        config.show_when.is_some() && !context_default
    })
}

fn parse_form_date(text: &str) -> Option<Date> {
    let text = text.trim();
    let date = text.parse::<Date>().ok()?;
    (text.len() == 10 && date.to_string() == text).then_some(date)
}

pub async fn parse_and_validate_fields_config(
    project: &Project,
    issue_type_id: u64,
    internal_enabled: bool,
    public_enabled: bool,
    raw: &Value,
) -> laravel::Result<Vec<FormFieldConfig>> {
    let Some(arr) = raw.as_array() else {
        invalid!(fields_config => "Form fields configuration must be a JSON array.");
    };

    let mut parsed = Vec::with_capacity(arr.len());
    let mut custom_field_ids = Vec::new();
    let mut seen_keys = HashSet::new();

    for (idx, item) in arr.iter().enumerate() {
        let Ok(mut cfg) = serde_json::from_value::<FormFieldConfig>(item.clone()) else {
            invalid!(fields_config => format!("Invalid field configuration at index {idx}."));
        };

        cfg.source = cfg.source.trim().to_ascii_lowercase();
        cfg.field_key = cfg.field_key.trim().to_owned();
        cfg.label = cfg.label.trim().to_owned();
        cfg.help_text = cfg
            .help_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        if cfg.label.is_empty() {
            invalid!(fields_config => "Every form field must have a non-empty label.");
        }
        if cfg.id.trim().is_empty() {
            cfg.id = format!("field_{}", idx + 1);
        } else {
            cfg.id = cfg.id.trim().to_owned();
        }

        match cfg.source.as_str() {
            "standard" => {
                if !STANDARD_FORM_FIELD_KEYS.contains(&cfg.field_key.as_str()) {
                    invalid!(fields_config => format!("Unknown standard form field '{}'.", cfg.field_key));
                }
                cfg.custom_field_id = None;
            }
            "custom" => {
                let cf_id = cfg.custom_id();
                let Some(cf_id) = cf_id else {
                    invalid!(fields_config => "Custom form fields must specify a valid custom_field_id.");
                };
                cfg.custom_field_id = Some(cf_id);
                cfg.field_key = format!("cf_{cf_id}");
                custom_field_ids.push(cf_id);
            }
            other => {
                invalid!(fields_config => format!("Invalid field source '{other}'. Expected 'standard' or 'custom'."));
            }
        }

        if !seen_keys.insert(cfg.field_key.clone()) {
            invalid!(fields_config => format!("Duplicate field '{}' in form configuration.", cfg.field_key));
        }

        if matches!(cfg.field_key.as_str(), "start_date" | "due_date")
            && cfg
                .default_value
                .as_ref()
                .is_some_and(|value| !value.is_null() && value.as_str().and_then(parse_form_date).is_none())
        {
            invalid!(fields_config => "Date defaults must use YYYY-MM-DD.");
        }

        parsed.push(cfg);
    }

    let Some(summary) = parsed
        .iter_mut()
        .find(|field| field.source == "standard" && field.field_key == "summary")
    else {
        invalid!(fields_config => "A summary field is required.");
    };
    if summary.hidden
        && !summary
            .default_value
            .as_ref()
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty() && value.trim().chars().count() <= 500)
    {
        invalid!(fields_config => "A hidden summary field requires a non-empty default of up to 500 characters.");
    }
    summary.required = true;

    for field in &parsed {
        let Some(condition) = &field.show_when else { continue };
        let source_field = parsed
            .iter()
            .find(|source| source.field_key == condition.field_key && !source.hidden && source.show_when.is_none());
        let valid_source = source_field.is_some_and(|source| {
            source.source == "custom" || CONDITION_SOURCE_KEYS.contains(&source.field_key.as_str())
        });
        if field.hidden
            || field.field_key == "summary"
            || !valid_source
            || condition.equals.trim().is_empty()
            || condition.equals.chars().count() > 500
            || (condition.field_key == "priority_id" && condition.equals.trim().parse::<u64>().is_err())
            || (matches!(condition.field_key.as_str(), "start_date" | "due_date")
                && parse_form_date(&condition.equals).is_none())
        {
            invalid!(fields_config => "A visibility condition must compare another always-visible field to a non-empty value (up to 500 characters). Summary and hidden fields cannot be conditional.");
        }
    }

    if !custom_field_ids.is_empty() || internal_enabled || public_enabled {
        let applicable = CustomFieldService::issue_fields(project, issue_type_id, "create").await?;
        for cf_id in custom_field_ids {
            if !applicable.iter().any(|field| field.id == cf_id) {
                invalid!(fields_config => format!("Custom field #{cf_id} is not available for this project and issue type."));
            }
        }
        let channel = if public_enabled {
            Some(FormChannel::Public)
        } else if internal_enabled {
            Some(FormChannel::Internal)
        } else {
            None
        };
        if let Some(channel) = channel
            && let Some(field) = missing_required_intake_field(&parsed, &applicable, channel)
        {
            if is_people_field(field.field_type) {
                invalid!(fields_config => "Public intake cannot create this issue type because it requires a user picker field.");
            }
            invalid!(fields_config => format!("Required custom field '{}' must be visible without conditions or have a valid default available on every submission.", field.name));
        }
    }

    parsed.sort_by_key(|f| f.order);
    Ok(parsed)
}

pub async fn validate_form_issue_type(project: &Project, issue_type_id: u64) -> laravel::Result<IssueType> {
    let Some(issue_type) = IssueType::first_where(
        IssueType::id.eq(issue_type_id) & IssueType::organization_id.eq(project.organization_id),
    )
    .await?
    else {
        invalid!(issue_type_id => "Selected issue type does not belong to this organization.");
    };

    if !project.allows_issue_type(issue_type.id) {
        invalid!(issue_type_id => "Selected issue type is not enabled for this project.");
    }

    if issue_type.is_subtask || issue_type.hierarchy_level <= 0 {
        invalid!(issue_type_id => "Forms cannot target sub-task issue types.");
    }

    Ok(issue_type)
}

pub async fn validate_default_reporter(organization_id: u64, default_reporter_id: Option<u64>) -> laravel::Result<()> {
    if let Some(uid) = default_reporter_id {
        let is_member = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(uid))
            .exists()
            .await?;
        if !is_member {
            invalid!(default_reporter_id => "Default reporter must be a member of this organization.");
        }
    }
    Ok(())
}

pub async fn generate_unique_slug(
    project_id: u64,
    title: &str,
    exclude_form_id: Option<u64>,
) -> laravel::Result<String> {
    let mut base = String::new();
    let mut prev_dash = false;
    for ch in title.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            base.push(ch);
            prev_dash = false;
        } else if !prev_dash && !base.is_empty() {
            base.push('-');
            prev_dash = true;
        }
        if base.len() >= 80 {
            break;
        }
    }
    let base = base.trim_matches('-').to_owned();
    let base = if base.is_empty() { "form".to_owned() } else { base };

    let mut candidate = base.clone();
    let mut suffix = 2_usize;
    loop {
        let existing =
            ProjectForm::first_where(ProjectForm::project_id.eq(project_id) & ProjectForm::slug.eq(&candidate)).await?;
        match existing {
            Some(f) if Some(f.id) != exclude_form_id => {
                candidate = format!("{base}-{suffix}");
                suffix += 1;
            }
            _ => return Ok(candidate),
        }
    }
}

pub fn generate_public_token() -> String {
    laravel::str::random(40).to_lowercase()
}

pub fn fields_config_to_json(fields: &[FormFieldConfig]) -> Value {
    json!(fields)
}
