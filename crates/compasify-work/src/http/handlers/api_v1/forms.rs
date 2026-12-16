use std::collections::HashSet;

use laravel::db;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan, civil::Date};
use laravel::validation::{Sometimes, Valid};
use serde_json::{Value, json};

use crate::actions::forms::{
    ProjectFormDto, fields_config_to_json, generate_public_token, generate_unique_slug,
    parse_and_validate_fields_config, project_form_to_dto, validate_default_reporter, validate_form_issue_type,
    visible_submissions,
};
use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::models::{
    FormChannel, FormSubmissionRoute, Issue, IssueType, Label, OrganizationMember, Priority, Project, ProjectForm,
    ProjectFormPolicy, ProjectPolicy, Sprint, SprintState, Status, User, UserSummary, Version, VersionStatus,
};
use crate::services::issue_security::IssueSecurityService;

#[laravel::input]
#[validate(authenticated)]
pub struct ApiStoreProjectFormInput {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(max_length(2000))]
    pub description: Option<String>,
    pub issue_type_id: u64,
    pub default_reporter_id: Option<u64>,
    #[serde(default = "empty_array")]
    pub fields_config: Value,
    #[serde(default = "default_true")]
    pub allow_attachments: bool,
    #[serde(default = "default_true")]
    pub internal_enabled: bool,
    #[serde(default)]
    pub public_enabled: bool,
    #[serde(default)]
    pub route_to_inbox: bool,
    #[serde(default = "default_true")]
    pub is_active: bool,
    #[validate(max_length(2000))]
    pub confirmation_message: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApiUpdateProjectFormInput {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    #[validate(max_length(2000))]
    pub description: Sometimes<Option<String>>,
    pub issue_type_id: Sometimes<u64>,
    pub default_reporter_id: Sometimes<Option<u64>>,
    pub fields_config: Sometimes<Value>,
    pub allow_attachments: Sometimes<bool>,
    pub internal_enabled: Sometimes<bool>,
    pub public_enabled: Sometimes<bool>,
    pub route_to_inbox: Sometimes<bool>,
    pub is_active: Sometimes<bool>,
    #[validate(max_length(2000))]
    pub confirmation_message: Sometimes<Option<String>>,
}

#[laravel::query]
pub struct ApiCalendarQuery {
    pub view: Option<String>,
    pub date: Option<String>,
    pub q: Option<String>,
    pub assignee: Option<String>,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
    pub priority: Option<String>,
    pub label: Option<String>,
    pub epic: Option<String>,
    pub status: Option<String>,
}

fn empty_array() -> Value {
    json!([])
}

fn default_true() -> bool {
    true
}

pub async fn index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let forms = ProjectForm::query()
        .filter(ProjectForm::project_id.eq(project.id) & ProjectForm::organization_id.eq(project.organization_id))
        .with(ProjectForm::issue_type)
        .order_by(ProjectForm::id.desc())
        .get()
        .await?;

    let (counts_map, submission_dtos) = visible_submissions(&user, &project, true).await?;

    let form_dtos: Vec<ProjectFormDto> = forms
        .into_iter()
        .map(|f| {
            let cnt = counts_map.get(&f.id).copied().unwrap_or(0);
            let it = Some((*f.issue_type).clone());
            let mut form = project_form_to_dto(f, it, cnt);
            if !can_administer {
                for field in &mut form.fields_config {
                    field.default_value = None;
                }
            }
            form
        })
        .collect();

    Ok(Json(json!({
        "forms": form_dtos,
        "submissions": submission_dtos,
    })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<ApiStoreProjectFormInput>,
) -> laravel::Result<Created<ProjectFormDto>> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    let issue_type = validate_form_issue_type(&project, input.issue_type_id).await?;
    validate_default_reporter(project.organization_id, input.default_reporter_id).await?;
    let validated_fields = parse_and_validate_fields_config(
        &project,
        issue_type.id,
        input.is_active && input.internal_enabled,
        input.is_active && input.public_enabled,
        &input.fields_config,
    )
    .await?;

    let title = input.title.trim().to_owned();
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let confirmation_message = input
        .confirmation_message
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let slug = generate_unique_slug(project.id, &title, None).await?;
    let public_token = generate_public_token();
    let fields_json = fields_config_to_json(&validated_fields);

    let created = create!(ProjectForm {
        organization_id: project.organization_id,
        project_id: project.id,
        created_by: user.id,
        default_reporter_id: input.default_reporter_id,
        issue_type_id: issue_type.id,
        title: &title,
        description,
        slug: &slug,
        public_token: &public_token,
        fields_config: fields_json,
        allow_attachments: input.allow_attachments,
        internal_enabled: input.internal_enabled,
        public_enabled: input.public_enabled,
        route_to_inbox: input.route_to_inbox,
        is_active: input.is_active,
        confirmation_message,
    })
    .await?;

    Ok(Created(project_form_to_dto(created, Some(issue_type), 0)))
}

pub async fn update_form(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut project_form: ProjectForm,
    Valid(input): Valid<ApiUpdateProjectFormInput>,
) -> laravel::Result<Json<ProjectFormDto>> {
    if project_form.project_id != project.id || project_form.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;

    let next_issue_type_id = if let Sometimes::Present(issue_type_id) = input.issue_type_id {
        Some(validate_form_issue_type(&project, issue_type_id).await?.id)
    } else {
        None
    };
    if let Sometimes::Present(default_reporter_id) = input.default_reporter_id {
        validate_default_reporter(project.organization_id, default_reporter_id).await?;
    }
    let issue_type_id = next_issue_type_id.unwrap_or(project_form.issue_type_id);
    let active = match input.is_active {
        Sometimes::Present(active) => active,
        Sometimes::Missing => project_form.is_active,
    };
    let internal_enabled = active
        && match input.internal_enabled {
            Sometimes::Present(enabled) => enabled,
            Sometimes::Missing => project_form.internal_enabled,
        };
    let public_enabled = active
        && match input.public_enabled {
            Sometimes::Present(enabled) => enabled,
            Sometimes::Missing => project_form.public_enabled,
        };
    let next_fields_json = if let Sometimes::Present(ref fields_val) = input.fields_config {
        let validated_fields =
            parse_and_validate_fields_config(&project, issue_type_id, internal_enabled, public_enabled, fields_val)
                .await?;
        Some(fields_config_to_json(&validated_fields))
    } else {
        if next_issue_type_id.is_some()
            || matches!(input.is_active, Sometimes::Present(true))
            || matches!(input.internal_enabled, Sometimes::Present(true))
            || matches!(input.public_enabled, Sometimes::Present(true))
        {
            parse_and_validate_fields_config(
                &project,
                issue_type_id,
                internal_enabled,
                public_enabled,
                &project_form.fields_config,
            )
            .await?;
        }
        None
    };
    let next_title_slug = if let Sometimes::Present(ref raw_title) = input.title {
        let title = raw_title.trim().to_owned();
        let slug = generate_unique_slug(project.id, &title, Some(project_form.id)).await?;
        Some((title, slug))
    } else {
        None
    };
    let next_description = match input.description {
        Sometimes::Present(ref desc) => Some(
            desc.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        ),
        Sometimes::Missing => None,
    };
    let next_confirmation_message = match input.confirmation_message {
        Sometimes::Present(ref msg) => Some(
            msg.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        ),
        Sometimes::Missing => None,
    };

    db::transaction(async |_| {
        if let Some(issue_type_id) = next_issue_type_id {
            update!(project_form { issue_type_id }).await?;
        }
        if let Sometimes::Present(default_reporter_id) = input.default_reporter_id {
            update!(project_form { default_reporter_id }).await?;
        }
        if let Some(fields_config) = next_fields_json {
            update!(project_form { fields_config }).await?;
        }
        if let Some((ref title, ref slug)) = next_title_slug {
            update!(project_form {
                title: title.as_str(),
                slug: slug.as_str(),
            })
            .await?;
        }
        if let Some(description) = next_description {
            update!(project_form { description }).await?;
        }
        if let Some(confirmation_message) = next_confirmation_message {
            update!(project_form { confirmation_message }).await?;
        }
        if let Sometimes::Present(allow_attachments) = input.allow_attachments {
            update!(project_form { allow_attachments }).await?;
        }
        if let Sometimes::Present(internal_enabled) = input.internal_enabled {
            update!(project_form { internal_enabled }).await?;
        }
        if let Sometimes::Present(public_enabled) = input.public_enabled {
            update!(project_form { public_enabled }).await?;
        }
        if let Sometimes::Present(route_to_inbox) = input.route_to_inbox {
            update!(project_form { route_to_inbox }).await?;
        }
        if let Sometimes::Present(is_active) = input.is_active {
            update!(project_form { is_active }).await?;
        }
        Ok(())
    })
    .await?;

    let issue_type = IssueType::find(project_form.issue_type_id).await?;
    let (counts, _) = visible_submissions(&user, &project, false).await?;
    let sub_count = counts.get(&project_form.id).copied().unwrap_or_default();
    Ok(Json(project_form_to_dto(project_form, issue_type, sub_count)))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_form: ProjectForm,
) -> laravel::Result<Json<Value>> {
    if project_form.project_id != project.id || project_form.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    let id = project_form.id;
    project_form.delete().await?;
    Ok(Json(json!({ "deleted": true, "id": id })))
}

pub async fn submit(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_form: ProjectForm,
    request: Request,
) -> laravel::Result<Created<Value>> {
    if project_form.project_id != project.id || project_form.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectFormPolicy::submit_internal, &project_form)
        .await?;
    if !project_form.is_active || project.is_archived() {
        return Err(laravel::abort(404));
    }
    if !project_form.internal_enabled {
        return Err(laravel::abort(403));
    }

    let outcome = crate::actions::forms::submit::execute_form_submission(
        &project,
        &project_form,
        FormChannel::Internal,
        Some(&user),
        &request,
    )
    .await?;

    let routed_str = match outcome.routed_to {
        FormSubmissionRoute::Backlog => "backlog",
        FormSubmissionRoute::Inbox => "inbox",
    };

    Ok(Created(json!({
        "issue": {
            "id": outcome.issue.id,
            "key": outcome.issue.key,
            "summary": outcome.issue.summary,
            "url": format!("/browse/{}", outcome.issue.key),
        },
        "submission_id": outcome.submission.id,
        "routed_to": routed_str,
        "confirmation_message": outcome.confirmation_message,
    })))
}

fn compute_calendar_range(view: &str, anchor: Date) -> (Date, Date) {
    if view == "week" {
        let offset = anchor.weekday().to_monday_zero_offset() as i64;
        let start = anchor.minus(offset.days());
        let end = start.plus(6.days());
        (start, end)
    } else {
        let first_of_month = anchor.first_of_month();
        let last_of_month = anchor.last_of_month();
        let start_offset = first_of_month.weekday().to_monday_zero_offset() as i64;
        let end_offset = (6 - last_of_month.weekday().to_monday_zero_offset()) as i64;
        (
            first_of_month.minus(start_offset.days()),
            last_of_month.plus(end_offset.days()),
        )
    }
}

fn sprint_date_str(ts: Option<Timestamp>) -> Option<String> {
    ts.map(|t| t.format("%Y-%m-%d"))
}

fn date_ranges_overlap(a_start: Date, a_end: Date, b_start: Date, b_end: Date) -> bool {
    a_start <= b_end && a_end >= b_start
}

fn parse_id_set(raw: Option<&str>) -> Option<HashSet<u64>> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let set: HashSet<u64> = raw.split(',').filter_map(|s| s.trim().parse::<u64>().ok()).collect();
    if set.is_empty() { None } else { Some(set) }
}

pub async fn calendar_show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ApiCalendarQuery>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let view = match query.view.as_deref().map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("week") => "week",
        _ => "month",
    };

    let today = laravel::now().date();
    let anchor_date = query
        .date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<Date>().ok())
        .unwrap_or(today);
    let (range_start, range_end) = compute_calendar_range(view, anchor_date);

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
        .with((
            Issue::issue_type,
            Issue::status,
            Issue::priority,
            Issue::assignee,
            Issue::labels,
        ))
        .order_by(Issue::due_date.asc())
        .order_by(Issue::id.asc())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;

    let search_q = query.q.as_deref().map(str::trim).unwrap_or("").to_lowercase();
    let type_filter = parse_id_set(query.issue_type.as_deref());
    let priority_filter = parse_id_set(query.priority.as_deref());
    let label_filter = parse_id_set(query.label.as_deref());
    let status_filter = parse_id_set(query.status.as_deref());
    let assignee_filter = parse_id_set(query.assignee.as_deref());
    let epic_filter = parse_id_set(query.epic.as_deref());

    let issues: Vec<Value> = visible_issues
        .into_iter()
        .filter(|iss| {
            if !search_q.is_empty()
                && !iss.key.to_lowercase().contains(&search_q)
                && !iss.summary.to_lowercase().contains(&search_q)
            {
                return false;
            }
            if let Some(ref tf) = type_filter
                && !tf.contains(&iss.issue_type_id)
            {
                return false;
            }
            if let Some(ref pf) = priority_filter
                && !pf.contains(&iss.priority_id)
            {
                return false;
            }
            if let Some(ref lf) = label_filter
                && !iss.labels.iter().any(|l| lf.contains(&l.id))
            {
                return false;
            }
            if let Some(ref sf) = status_filter
                && !sf.contains(&iss.status_id)
            {
                return false;
            }
            if let Some(ref af) = assignee_filter
                && !iss.assignee_id.is_some_and(|id| af.contains(&id))
            {
                return false;
            }
            if let Some(ref ef) = epic_filter
                && !iss.epic_id.is_some_and(|id| ef.contains(&id))
            {
                return false;
            }
            true
        })
        .map(|iss| {
            json!({
                "id": iss.id,
                "project_id": iss.project_id,
                "key": iss.key,
                "summary": iss.summary,
                "issue_type_id": iss.issue_type_id,
                "status_id": iss.status_id,
                "priority_id": iss.priority_id,
                "assignee_id": iss.assignee_id,
                "epic_id": iss.epic_id,
                "start_date": iss.start_date,
                "due_date": iss.due_date,
                "story_points": iss.story_points,
                "issue_type": *iss.issue_type,
                "status": *iss.status,
                "priority": *iss.priority,
                "assignee": iss.assignee.as_ref().map(User::to_summary),
                "labels": iss.labels.to_vec(),
            })
        })
        .collect();

    let sprints: Vec<Value> = Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.asc())
        .order_by(Sprint::id.asc())
        .get()
        .await?
        .into_iter()
        .filter(|sp| {
            if sp.state != SprintState::Closed {
                return true;
            }
            let start = sp.start_date.and_then(|t| t.format("%Y-%m-%d").parse::<Date>().ok());
            let end = sp.end_date.and_then(|t| t.format("%Y-%m-%d").parse::<Date>().ok());
            match (start, end) {
                (Some(s), Some(e)) => date_ranges_overlap(s, e, range_start, range_end),
                (Some(s), None) => s >= range_start && s <= range_end,
                (None, Some(e)) => e >= range_start && e <= range_end,
                (None, None) => false,
            }
        })
        .map(|sp| {
            json!({
                "id": sp.id,
                "project_id": sp.project_id,
                "name": sp.name,
                "goal": sp.goal,
                "state": sp.state,
                "position": sp.position,
                "start_date": sprint_date_str(sp.start_date),
                "end_date": sprint_date_str(sp.end_date),
            })
        })
        .collect();

    let releases = Version::query()
        .filter(Version::project_id.eq(project.id) & Version::status.ne(VersionStatus::Archived))
        .order_by(Version::release_date.asc())
        .order_by(Version::id.desc())
        .get()
        .await?;

    let statuses = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .order_by(Status::id)
        .get()
        .await?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let labels = Label::query()
        .filter(Label::organization_id.eq(project.organization_id))
        .order_by(Label::name)
        .get()
        .await?;
    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();
    let issue_types = IssueType::for_project(&project, &[]).await?;

    Ok(Json(json!({
        "project_id": project.id,
        "view": view,
        "anchor_date": anchor_date,
        "range_start": range_start,
        "range_end": range_end,
        "issues": issues,
        "sprints": sprints,
        "releases": releases,
        "metadata": {
            "issue_types": issue_types,
            "statuses": statuses,
            "priorities": priorities,
            "labels": labels,
            "users": users,
        },
    })))
}
