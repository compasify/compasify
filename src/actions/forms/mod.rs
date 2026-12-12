pub mod submit;

use std::collections::HashSet;

use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    CustomField, FormChannel, FormSubmission, FormSubmissionRoute, IssueType, OrganizationMember, Project, ProjectForm,
};
use crate::services::custom_fields::CustomFieldService;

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
    pub is_active: bool,
    pub confirmation_message: Option<String>,
    pub submission_count: usize,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Serialize)]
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
        is_active: form.is_active,
        confirmation_message: form.confirmation_message,
        submission_count,
        created_at: form.created_at,
        updated_at: form.updated_at,
    }
}

pub fn submission_to_dto(sub: FormSubmission, issue_key: Option<String>) -> FormSubmissionDto {
    FormSubmissionDto {
        id: sub.id,
        organization_id: sub.organization_id,
        project_id: sub.project_id,
        project_form_id: sub.project_form_id,
        issue_id: sub.issue_id,
        issue_key,
        submitted_by: sub.submitted_by,
        channel: sub.channel,
        submitter_name: sub.submitter_name,
        submitter_email: sub.submitter_email,
        routed_to: sub.routed_to,
        payload: sub.payload,
        attachment_count: sub.attachment_count,
        created_at: sub.created_at,
    }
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

pub async fn parse_and_validate_fields_config(
    organization_id: u64,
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
                let cf_id = cfg
                    .custom_field_id
                    .or_else(|| CustomFieldService::parse_custom_field_id_from_key(&cfg.field_key));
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

        parsed.push(cfg);
    }

    if !custom_field_ids.is_empty() {
        let valid_ids: HashSet<u64> = CustomField::query()
            .filter(CustomField::organization_id.eq(organization_id) & CustomField::id.is_in(&custom_field_ids))
            .pluck(CustomField::id)
            .await?
            .into_iter()
            .collect();
        for cf_id in custom_field_ids {
            if !valid_ids.contains(&cf_id) {
                invalid!(fields_config => format!("Custom field #{cf_id} does not belong to this organization."));
            }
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
