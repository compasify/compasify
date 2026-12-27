use std::collections::{HashMap, HashSet};

use laravel::db::{self, AssertSqlSafe, Value as DbValue, col};
use laravel::http::{Created, Response};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_user_issue_with_options};
use crate::actions::issues::update::{
    UpdateIssueParams, authorize_issue_edit, update_description_optimistic, update_issue_as_user,
};
use crate::actions::issues::worklog::{invalid_duration_message, parse_entered_duration};
use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::http::handlers::{issue_checklists, issue_templates, table_views};
use crate::models::{
    ActivityAction, Attachment, Comment, Component, ConfluenceInstance, CustomField, CustomFieldContext,
    CustomFieldType, DevDeployment, DevPipeline, GitLabInstance, GitLabRepoMapping, Issue, IssueActivity,
    IssueConfluenceLink, IssueDevLink, IssueKeyRedirect, IssueLink, IssueLinkType, IssuePolicy, IssueSecurityLevel,
    IssueType, IssueVote, IssueWatcher, IssueWebLink, Label, NotificationMute, OrganizationMember, Priority, Project,
    ProjectPermission, ProjectPolicy, Resolution, Sprint, SprintState, Status, StatusCategory, Team, User, UserSummary,
    Version, Worklog,
};
use crate::services::custom_fields::{CustomFieldService, ResolvedCustomFieldDto, parse_string_options};
use crate::services::enterprise_integrations::{confluence_instance_to_dto, gitlab_repo_mapping_to_dto};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;
use crate::services::plugin_registry::PluginService;
use crate::services::tiptap;
use crate::services::workflow_engine::WorkflowEngine;

#[derive(Clone, Debug, Serialize)]
pub struct TableIssueRowDto {
    pub id: u64,
    pub key: String,
    pub issue_number: i64,
    pub summary: String,
    pub issue_type_id: u64,
    pub issue_type: IssueType,
    pub status_id: u64,
    pub status: Status,
    pub priority_id: u64,
    pub priority: Priority,
    pub assignee_id: Option<u64>,
    pub assignee: Option<UserSummary>,
    pub team_id: Option<u64>,
    pub team: Option<Team>,
    pub sprint_id: Option<u64>,
    pub sprint: Option<Sprint>,
    pub parent_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub story_points: Option<f64>,
    pub original_estimate_minutes: Option<i32>,
    pub remaining_estimate_minutes: Option<i32>,
    pub time_spent_minutes: i32,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub labels: Vec<Label>,
    pub custom_fields: Value,
    pub rank: String,
    pub is_flagged: bool,
    pub is_watching: bool,
    pub has_voted: bool,
    pub archived_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, Serialize)]
pub struct TableCustomFieldDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
    pub description: Option<String>,
    pub options: Vec<String>,
    pub contexts: Vec<CustomFieldContext>,
}

#[derive(Serialize)]
pub struct IssueSummaryDto {
    pub id: u64,
    pub key: String,
    pub summary: String,
    pub issue_type: IssueType,
    pub status: Status,
    pub priority: Priority,
    pub assignee: Option<UserSummary>,
    pub story_points: Option<f64>,
    pub parent_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub archived_at: Option<Timestamp>,
    pub updated_at: Timestamp,
    pub reporter: Option<UserSummary>,
    pub sprint: Option<Sprint>,
    pub description_excerpt: Option<String>,
    pub rank: String,
    pub is_flagged: bool,
    pub due_date: Option<Date>,
    pub created_at: Timestamp,
    pub original_estimate_minutes: Option<i32>,
    pub remaining_estimate_minutes: Option<i32>,
    pub time_spent_minutes: i32,
    pub sigma_original_estimate_minutes: i64,
    pub sigma_remaining_estimate_minutes: i64,
    pub sigma_time_spent_minutes: i64,
    pub sigma_progress_pct: Option<u8>,
    pub subtask_count: usize,
    pub subtask_done_count: usize,
    pub comments_count: usize,
    pub confluence_count: usize,
    pub dev_links_count: usize,
    pub linked_issues_count: usize,
    pub agent_sessions_count: usize,
    pub components: Vec<Component>,
    pub fix_versions: Vec<Version>,
    pub labels: Vec<Label>,
}

#[derive(Serialize)]
pub struct CommentReactionGroupDto {
    pub emoji: String,
    pub count: usize,
    pub reacted_by_me: bool,
    pub user_names: Vec<String>,
}

#[derive(Serialize)]
pub struct CommentDto {
    pub id: u64,
    pub issue_id: u64,
    pub parent_comment_id: Option<u64>,
    pub is_internal: bool,
    pub resolved_at: Option<Timestamp>,
    pub resolved_by: Option<u64>,
    pub author: UserSummary,
    pub body_json: Value,
    pub body_text: String,
    pub edited_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub reactions: Vec<CommentReactionGroupDto>,
    pub can_edit: bool,
    pub can_delete: bool,
}

#[derive(Serialize)]
pub struct ActivityDto {
    pub id: u64,
    pub actor: Option<UserSummary>,
    pub action: ActivityAction,
    pub field_name: Option<String>,
    pub old_display: Option<String>,
    pub new_display: Option<String>,
    pub created_at: Timestamp,
}

#[derive(Serialize)]
pub struct AttachmentDto {
    pub id: u64,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub uploader: UserSummary,
    pub url: String,
    pub download_url: String,
    pub created_at: Timestamp,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueActivityPanel {
    comments: Vec<CommentDto>,
    activities: Vec<ActivityDto>,
    attachments: Vec<AttachmentDto>,
    worklogs: Vec<WorklogDto>,
    can_comment: bool,
    can_attach: bool,
}

#[derive(Serialize)]
pub struct IssueLinkDto {
    pub id: u64,
    pub direction: &'static str,
    pub link_type: IssueLinkType,
    pub delay_days: i32,
    pub dependency_type: crate::models::DependencyKind,
    pub lag_value: f64,
    pub lag_unit: crate::models::LagUnit,
    pub lag_basis: crate::models::TimeBasis,
    pub label: &'static str,
    pub related_issue: IssueSummaryDto,
}

#[derive(Serialize)]
pub struct WorklogDto {
    pub id: u64,
    pub author: UserSummary,
    pub time_spent_minutes: i32,
    pub started_at: Timestamp,
    pub description: Option<String>,
    pub created_at: Timestamp,
    pub can_delete: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIssueInput {
    pub issue_type_id: u64,
    pub status_id: Option<u64>,
    pub priority_id: Option<u64>,
    #[validate(required, max_length(500))]
    pub summary: String,
    pub description_json: Option<Value>,
    pub description_text: Option<String>,
    pub assignee_id: Option<u64>,
    pub team_id: Option<u64>,
    pub parent_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub sprint_id: Option<u64>,
    pub redirect_back: Option<bool>,
    pub story_points: Option<f64>,
    pub original_estimate: Option<String>,
    pub original_estimate_minutes: Option<i32>,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub component_ids: Vec<u64>,
    #[serde(default)]
    pub fix_version_ids: Vec<u64>,
    #[serde(default)]
    pub affects_version_ids: Vec<u64>,
    pub security_level_id: Option<u64>,
    #[serde(default)]
    pub custom_fields: serde_json::Map<String, Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateIssueInput {
    #[validate(required, max_length(500))]
    pub summary: Sometimes<String>,
    pub issue_type_id: Sometimes<u64>,
    pub status_id: Sometimes<u64>,
    pub priority_id: Sometimes<u64>,
    pub resolution_id: Sometimes<Option<u64>>,
    pub assignee_id: Sometimes<Option<u64>>,
    pub team_id: Sometimes<Option<u64>>,
    pub parent_id: Sometimes<Option<u64>>,
    pub epic_id: Sometimes<Option<u64>>,
    pub sprint_id: Sometimes<Option<u64>>,
    pub story_points: Sometimes<Option<f64>>,
    pub original_estimate_minutes: Sometimes<Option<i32>>,
    pub remaining_estimate_minutes: Sometimes<Option<i32>>,
    pub start_date: Sometimes<Option<Date>>,
    pub due_date: Sometimes<Option<Date>>,
    pub expected_start_date: Sometimes<Option<Date>>,
    pub expected_due_date: Sometimes<Option<Date>>,
    pub scheduling_mode: Sometimes<crate::models::SchedulingMode>,
    pub constraint_type: Sometimes<crate::models::ScheduleConstraintType>,
    pub constraint_date: Sometimes<Option<Date>>,
    pub deadline_date: Sometimes<Option<Date>>,
    pub task_type: Sometimes<crate::models::ScheduleTaskType>,
    pub effort_driven: Sometimes<bool>,
    pub is_inactive: Sometimes<bool>,
    pub percent_complete_mode: Sometimes<crate::models::PercentCompleteMode>,
    pub manual_percent_complete: Sometimes<Option<i32>>,
    pub duration_minutes: Sometimes<Option<i32>>,
    pub duration_unit: Sometimes<crate::models::DurationUnit>,
    pub duration_basis: Sometimes<crate::models::TimeBasis>,
    pub is_milestone: Sometimes<bool>,
    pub leveling_delay_minutes: Sometimes<i32>,
    pub rollup_progress_mode: Sometimes<crate::models::RollupProgressMode>,
    pub is_on_hold: Sometimes<bool>,
    pub on_hold_reason: Sometimes<Option<String>>,
    pub labels: Sometimes<Vec<String>>,
    pub component_ids: Sometimes<Vec<u64>>,
    pub fix_version_ids: Sometimes<Vec<u64>>,
    pub affects_version_ids: Sometimes<Vec<u64>>,
    pub security_level_id: Sometimes<Option<u64>>,
    #[serde(default)]
    pub custom_fields: Sometimes<serde_json::Map<String, Value>>,
    pub description_json: Option<Value>,
    pub expected_description_version: Option<i32>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<TableDataQuery>,
) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    const INITIAL_LIMIT: u64 = 2_000;
    let (issue_dtos, total_count) = query_project_table_rows(&user, &project, &query, INITIAL_LIMIT, 0).await?;
    let has_more = (issue_dtos.len() as u64) < total_count;
    let used_type_ids: Vec<u64> = issue_dtos
        .iter()
        .map(|i| i.issue_type_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let (
        can_create,
        can_edit,
        can_assign,
        can_transition,
        issue_types,
        statuses,
        priorities,
        resolutions,
        org_members,
        teams,
        sprints,
        labels,
        custom_fields_raw,
        saved_table_views,
    ) = tokio::try_join!(
        user.can(ProjectPolicy::create_issues, &project),
        user.can(ProjectPolicy::edit_issues, &project),
        user.can(ProjectPolicy::assign_issues, &project),
        user.can(ProjectPolicy::transition_issues, &project),
        IssueType::for_project(&project, &used_type_ids),
        Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .order_by(Status::id)
            .get(),
        Priority::query()
            .filter(Priority::organization_id.eq(project.organization_id))
            .order_by(Priority::rank)
            .get(),
        Resolution::query()
            .filter(Resolution::organization_id.eq(project.organization_id))
            .order_by(Resolution::id)
            .get(),
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(project.organization_id))
            .with(OrganizationMember::user)
            .get(),
        Team::query()
            .filter(Team::organization_id.eq(project.organization_id))
            .order_by(Team::name)
            .get(),
        Sprint::query()
            .filter(Sprint::project_id.eq(project.id))
            .order_by(Sprint::state.asc())
            .order_by(Sprint::position.asc())
            .order_by(Sprint::id.desc())
            .get(),
        Label::query()
            .filter(Label::organization_id.eq(project.organization_id))
            .order_by(Label::name)
            .get(),
        CustomField::query()
            .filter(CustomField::organization_id.eq(project.organization_id))
            .with(CustomField::contexts)
            .order_by(CustomField::id)
            .get(),
        table_views::list_visible_for_project(&user, &project),
    )?;

    let users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();
    let custom_fields: Vec<TableCustomFieldDto> = custom_fields_raw
        .into_iter()
        .map(|cf| TableCustomFieldDto {
            id: cf.id,
            organization_id: cf.organization_id,
            name: cf.name,
            field_key: cf.field_key,
            field_type: cf.field_type,
            description: cf.description,
            options: parse_string_options(&cf.options),
            contexts: cf.contexts.to_vec(),
        })
        .collect();

    let epic_type_ids: Vec<u64> = issue_types
        .iter()
        .filter(|t| t.hierarchy_level >= 2)
        .map(|t| t.id)
        .collect();
    let epics: Vec<Value> = if epic_type_ids.is_empty() {
        Vec::new()
    } else {
        let raw_epics = Issue::query()
            .filter(
                Issue::project_id.eq(project.id)
                    & Issue::issue_type_id.is_in(epic_type_ids)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
            .order_by(Issue::issue_number.desc())
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_epics)
            .await?
            .into_iter()
            .map(|e| json!({ "id": e.id, "key": e.key, "summary": e.summary }))
            .collect()
    };

    let can_delete = PermissionService::can_project(&user, &project, ProjectPermission::DeleteIssues).await?;
    let can_link = PermissionService::can_project(&user, &project, ProjectPermission::LinkIssues).await?;
    let can_manage_sprints = PermissionService::can_project(&user, &project, ProjectPermission::ManageSprints).await?;
    let can_comment = PermissionService::can_project(&user, &project, ProjectPermission::AddComments).await?;
    let can_work = PermissionService::can_project(&user, &project, ProjectPermission::WorkOnIssues).await?;
    let active_filter_label: Option<String> = if let Some(cid) = query.component_id {
        Component::query()
            .filter(Component::id.eq(cid) & Component::project_id.eq(project.id))
            .first()
            .await?
            .map(|c| c.name)
    } else if let Some(vid) = query.fix_version_id {
        Version::query()
            .filter(Version::id.eq(vid) & Version::project_id.eq(project.id))
            .first()
            .await?
            .map(|v| v.name)
    } else {
        None
    };

    Ok(inertia::render(
        "Projects/Issues",
        props! {
            "project" => project,
            "issues" => issue_dtos,
            "totalCount" => total_count,
            "hasMore" => has_more,
            "canCreate" => can_create,
            "canEdit" => can_edit,
            "canAssign" => can_assign,
            "canTransition" => can_transition,
            "canDelete" => can_delete,
            "canLink" => can_link,
            "canManageSprints" => can_manage_sprints,
            "canComment" => can_comment,
            "canWork" => can_work,
            "activeFilterLabel" => active_filter_label,
            "issueTypes" => issue_types,
            "statuses" => statuses,
            "priorities" => priorities,
            "resolutions" => resolutions,
            "users" => users,
            "teams" => teams,
            "sprints" => sprints,
            "labels" => labels,
            "epics" => epics,
            "customFields" => custom_fields,
            "savedTableViews" => saved_table_views,
        },
    ))
}

pub async fn create_meta(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    ensure_organization_metadata_defaults(org.id).await?;

    let all_browsable = PermissionService::browsable_projects(&user, org.id).await?;
    let mut creatable_projects = Vec::new();
    for p in all_browsable {
        if PermissionService::can_project(&user, &p, ProjectPermission::CreateIssues).await? {
            creatable_projects.push(p);
        }
    }

    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id))
        .order_by(IssueType::hierarchy_level.desc())
        .order_by(IssueType::id)
        .get()
        .await?;
    let statuses = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .order_by(Status::id)
        .get()
        .await?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(org.id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let labels = Label::query()
        .filter(Label::organization_id.eq(org.id))
        .order_by(Label::name)
        .get()
        .await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let teams = Team::query()
        .filter(Team::organization_id.eq(org.id))
        .order_by(Team::name)
        .get()
        .await?;

    let epic_type_ids: Vec<u64> = issue_types
        .iter()
        .filter(|t| t.hierarchy_level >= 2)
        .map(|t| t.id)
        .collect();
    let subtask_type_ids: Vec<u64> = issue_types
        .iter()
        .filter(|t| t.is_subtask || t.hierarchy_level == 0)
        .map(|t| t.id)
        .collect();

    let project_ids: Vec<u64> = creatable_projects.iter().map(|p| p.id).collect();
    let project_issues = if project_ids.is_empty() {
        Vec::new()
    } else {
        let raw = Issue::query()
            .filter(Issue::project_id.is_in(&project_ids) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
            .order_by(Issue::issue_number.desc())
            .limit(200)
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(&user, org.id, raw).await?
    };

    let custom_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org.id))
        .with(CustomField::contexts)
        .order_by(CustomField::id)
        .get()
        .await?;
    let scheme_ids: Vec<u64> = creatable_projects
        .iter()
        .filter_map(|p| p.issue_security_scheme_id)
        .collect();
    let security_levels = if scheme_ids.is_empty() {
        Vec::new()
    } else {
        IssueSecurityLevel::query()
            .filter(IssueSecurityLevel::issue_security_scheme_id.is_in(scheme_ids))
            .order_by(IssueSecurityLevel::id)
            .get()
            .await?
    };

    let epics: Vec<Value> = project_issues
        .iter()
        .filter(|i| epic_type_ids.contains(&i.issue_type_id))
        .map(|i| json!({ "id": i.id, "project_id": i.project_id, "key": i.key, "summary": i.summary }))
        .collect();

    let parent_candidates: Vec<Value> = project_issues
        .iter()
        .filter(|i| !subtask_type_ids.contains(&i.issue_type_id))
        .map(|i| json!({ "id": i.id, "project_id": i.project_id, "key": i.key, "summary": i.summary }))
        .collect();

    let templates = issue_templates::templates_for_projects(org.id, &project_ids).await?;

    Ok(Json(json!({
        "projects": creatable_projects,
        "issueTypes": issue_types,
        "statuses": statuses,
        "priorities": priorities,
        "users": users,
        "teams": teams,
        "labels": labels,
        "epics": epics,
        "parentCandidates": parent_candidates,
        "customFields": custom_fields,
        "securityLevels": security_levels,
        "issueTemplates": templates,
        "aiEnabled": crate::services::page_ai::is_ai_enabled_for_org(org.id).await.unwrap_or(false),
    })))
}

#[laravel::query]
pub struct CreateFieldsQuery {
    pub issue_type_id: u64,
}

pub async fn create_fields(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<CreateFieldsQuery>,
) -> laravel::Result<Json<Vec<ResolvedCustomFieldDto>>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    if !PermissionService::can_project(&user, &project, ProjectPermission::CreateIssues).await? {
        return Err(laravel::abort(403));
    }
    if !project.allows_issue_type(query.issue_type_id)
        || !IssueType::query()
            .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::id.eq(query.issue_type_id))
            .exists()
            .await?
    {
        return Err(laravel::abort(404));
    }
    Ok(Json(
        CustomFieldService::issue_fields(&project, query.issue_type_id, "create").await?,
    ))
}

/// Only accept a connection-qualified alias. The ledger and the original target
/// must agree; issue keys are mutable and are read only from the live issue.
pub async fn legacy_redmine(
    Authenticated(user): Authenticated<User>,
    Params((connection, source)): Params<(i64, i64)>,
) -> laravel::Result<Response> {
    laravel::abort_unless(connection > 0 && source > 0 && user.suspended_at.is_none(), 404)?;
    let org = crate::actions::organizations::bootstrap::find_user_active_organization(&user)
        .await?
        .or_abort(404)?
        .id as i64;
    let source = source.to_string();
    let issue = db::query!(
        "SELECT i.* FROM sync_redmine_issue_redirects r
         JOIN sync_connections c ON c.id=r.connection_id AND c.organization_id={org} AND c.provider='redmine'
         JOIN issues i ON i.id=r.issue_id AND i.organization_id=c.organization_id
         JOIN projects p ON p.id=i.project_id AND p.organization_id=c.organization_id
         WHERE r.connection_id={connection} AND r.source_id={source} AND i.deleted_at IS NULL
           AND (
               EXISTS(
                   SELECT 1 FROM external_entity_mappings m
                   WHERE m.connection_id=c.id AND m.organization_id=c.organization_id
                     AND m.source_entity_type='issue' AND m.source_id=r.source_id
                     AND m.compasify_entity_type='issue' AND m.compasify_entity_id=r.issue_id
               )
               OR EXISTS(
                   SELECT 1 FROM sync_issue_origins o
                   WHERE o.connection_id=c.id AND o.source_id=r.source_id AND o.issue_id=r.issue_id
               )
           )"
    )
    .select_one_as::<Issue>()
    .await?
    .or_abort(404)?;
    laravel::abort_unless(
        IssuePolicy::view(&user, &issue).await? == laravel::auth::Access::allow(),
        404,
    )?;
    Ok(Redirect::to(format!("/browse/{}", issue.key))
        .into_response()
        .with_header("cache-control", "private, no-store"))
}

pub async fn show_by_key(
    Authenticated(mut user): Authenticated<User>,
    Params(key): Params<String>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let upper_key = key.trim().to_uppercase();

    if let Some(issue) = Issue::first_where(Issue::organization_id.eq(org.id) & Issue::key.eq(&upper_key)).await? {
        user.authorize(IssuePolicy::view, &issue).await?;
        let page = render_issue_show(&user, issue).await?;
        return Ok(page.into_response());
    }

    if let Some(redir) = IssueKeyRedirect::first_where(
        IssueKeyRedirect::organization_id.eq(org.id) & IssueKeyRedirect::old_key.eq(&upper_key),
    )
    .await?
        && let Some(target) = Issue::find(redir.issue_id).await?
    {
        user.authorize(IssuePolicy::view, &target).await?;
        return Ok(Redirect::to(format!("/browse/{}", target.key)).into_response());
    }

    // Search across all organizations the user belongs to (never an unfiltered global lookup)
    let member_org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;

    if !member_org_ids.is_empty() {
        if let Some(member_issue) =
            Issue::first_where(Issue::organization_id.is_in(&member_org_ids) & Issue::key.eq(&upper_key)).await?
        {
            user.authorize(IssuePolicy::view, &member_issue).await?;
            let page = render_issue_show(&user, member_issue).await?;
            return Ok(page.into_response());
        }

        if let Some(redir) = IssueKeyRedirect::query()
            .filter(IssueKeyRedirect::organization_id.is_in(&member_org_ids) & IssueKeyRedirect::old_key.eq(&upper_key))
            .order_by(IssueKeyRedirect::id.desc())
            .first()
            .await?
            && let Some(target) = Issue::find(redir.issue_id).await?
        {
            user.authorize(IssuePolicy::view, &target).await?;
            return Ok(Redirect::to(format!("/browse/{}", target.key)).into_response());
        }
    }

    Err(laravel::abort(404))
}

// A second-pass import can attach a child or a link in another project.
// Security levels alone do not establish BrowseProjects in that project.
async fn visible_related(user: &User, org: u64, candidates: Vec<Issue>) -> laravel::Result<Vec<Issue>> {
    let mut visible = Vec::new();
    for candidate in candidates {
        if candidate.organization_id == org
            && IssuePolicy::view(user, &candidate).await? == laravel::auth::Access::allow()
        {
            visible.push(candidate);
        }
    }
    Ok(visible)
}

pub(crate) async fn render_issue_show(user: &User, issue: Issue) -> laravel::Result<Page> {
    Box::pin(render_issue_show_inner(user, issue)).await
}

async fn render_issue_show_inner(user: &User, mut issue: Issue) -> laravel::Result<Page> {
    issue
        .load((
            Issue::project,
            Issue::issue_type,
            Issue::status,
            Issue::priority,
            Issue::resolution,
            Issue::assignee,
        ))
        .await?;
    issue
        .load((
            Issue::team,
            Issue::reporter,
            Issue::sprint,
            Issue::labels,
            Issue::components,
            Issue::fix_versions,
            Issue::affects_versions,
        ))
        .await?;

    let parent_dto = if let Some(pid) = issue.parent_id {
        if let Some(parent_issue) = Issue::query()
            .filter(Issue::id.eq(pid))
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
            .first()
            .await?
            && user.can(IssuePolicy::view, &parent_issue).await?
        {
            Some(to_summary_dto(parent_issue))
        } else {
            None
        }
    } else {
        None
    };

    let epic_dto = if let Some(eid) = issue.epic_id {
        if Some(eid) == issue.parent_id {
            parent_dto
                .as_ref()
                .map(|p| json!({ "id": p.id, "key": p.key, "summary": p.summary }))
        } else if let Some(epic_issue) = Issue::find(eid).await?
            && user.can(IssuePolicy::view, &epic_issue).await?
        {
            Some(json!({ "id": epic_issue.id, "key": epic_issue.key, "summary": epic_issue.summary }))
        } else {
            None
        }
    } else {
        None
    };

    let subtasks_raw = visible_related(
        user,
        issue.organization_id,
        Issue::query()
            .filter(Issue::parent_id.eq(issue.id) & Issue::deleted_at.is_null())
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
            .order_by(Issue::issue_number)
            .get()
            .await?,
    )
    .await?;
    let subtasks = build_child_summary_dtos(subtasks_raw, issue.organization_id).await?;

    let epic_children_raw = visible_related(
        user,
        issue.organization_id,
        Issue::query()
            .filter(Issue::epic_id.eq(issue.id) & Issue::id.ne(issue.id) & Issue::deleted_at.is_null())
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
            .order_by(Issue::issue_number)
            .get()
            .await?,
    )
    .await?;
    let epic_children_filtered: Vec<Issue> = epic_children_raw
        .into_iter()
        .filter(|child| child.parent_id != Some(issue.id) || child.issue_type.hierarchy_level >= 1)
        .collect();
    let epic_children = build_child_summary_dtos(epic_children_filtered, issue.organization_id).await?;

    render_issue_relations(user, issue, subtasks, epic_children, parent_dto, epic_dto).await
}

pub async fn activity(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
) -> laravel::Result<Json<IssueActivityPanel>> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let project = Project::find(issue.project_id).await?.or_abort(404)?;
    Ok(Json(load_issue_activity(&user, &issue, &project).await?))
}

async fn load_issue_activity(user: &User, issue: &Issue, project: &Project) -> laravel::Result<IssueActivityPanel> {
    let imported = crate::actions::sync::graph::content::Authors::for_issue(issue).await?;
    let can_view_internal = user.can(ProjectPolicy::view_internal_notes, project).await?;
    let mut raw_comments = Comment::query()
        .filter(Comment::issue_id.eq(issue.id))
        .with((Comment::author, Comment::reactions))
        .order_by(Comment::created_at)
        .order_by(Comment::id)
        .get()
        .await?;
    if !can_view_internal {
        raw_comments.retain(|c| !c.is_internal);
    }

    if imported.has_journals() {
        raw_comments.sort_by_cached_key(|c| (c.created_at, imported.source_order("comment", c.id)));
    }
    let mut reaction_user_ids = Vec::new();
    for c in &raw_comments {
        for r in c.reactions.iter() {
            if !reaction_user_ids.contains(&r.user_id) {
                reaction_user_ids.push(r.user_id);
            }
        }
    }
    let reaction_users_map: HashMap<u64, String> = if reaction_user_ids.is_empty() {
        HashMap::new()
    } else {
        User::find_many(reaction_user_ids)
            .await?
            .into_iter()
            .map(|u| (u.id, u.name))
            .collect()
    };

    let can_edit_all_comments = user.can(ProjectPolicy::edit_all_comments, project).await?;
    let can_edit_own_comments = user.can(ProjectPolicy::edit_own_comments, project).await?;
    let can_delete_all_comments = user.can(ProjectPolicy::delete_all_comments, project).await?;
    let can_delete_own_comments = user.can(ProjectPolicy::delete_own_comments, project).await?;

    let comments: Vec<CommentDto> = raw_comments
        .into_iter()
        .map(|c| {
            let mut groups: Vec<(String, Vec<u64>)> = Vec::new();
            for r in c.reactions.iter() {
                if let Some(entry) = groups.iter_mut().find(|(emoji, _)| emoji == &r.emoji) {
                    entry.1.push(r.user_id);
                } else {
                    groups.push((r.emoji.clone(), vec![r.user_id]));
                }
            }
            let reactions = groups
                .into_iter()
                .map(|(emoji, uids)| CommentReactionGroupDto {
                    emoji,
                    count: uids.len(),
                    reacted_by_me: uids.contains(&user.id),
                    user_names: uids
                        .iter()
                        .filter_map(|uid| reaction_users_map.get(uid).cloned())
                        .collect(),
                })
                .collect();

            let is_owner = c.author_id == user.id;
            CommentDto {
                id: c.id,
                issue_id: c.issue_id,
                parent_comment_id: c.parent_comment_id,
                is_internal: c.is_internal,
                resolved_at: c.resolved_at,
                resolved_by: c.resolved_by,
                author: imported.display("comment", c.id, &c.author),
                body_json: c.body_json,
                body_text: c.body_text,
                edited_at: c.edited_at,
                created_at: c.created_at,
                updated_at: c.updated_at,
                reactions,
                can_edit: can_edit_all_comments || (is_owner && can_edit_own_comments),
                can_delete: can_delete_all_comments || (is_owner && can_delete_own_comments),
            }
        })
        .collect();

    let mut raw_activities = IssueActivity::query()
        .filter(IssueActivity::issue_id.eq(issue.id))
        .with(IssueActivity::actor)
        .order_by(IssueActivity::created_at.desc())
        .order_by(IssueActivity::id.desc())
        .get()
        .await?;
    if imported.has_journals() {
        raw_activities.sort_by_cached_key(|a| std::cmp::Reverse((a.created_at, imported.source_order("detail", a.id))));
    }
    let activities: Vec<ActivityDto> = raw_activities
        .into_iter()
        .map(|a| ActivityDto {
            id: a.id,
            actor: a.actor.as_ref().map(|u| imported.display("detail", a.id, u)),
            action: a.action,
            field_name: a.field_name,
            old_display: a.old_display,
            new_display: a.new_display,
            created_at: a.created_at,
        })
        .collect();

    let raw_attachments = Attachment::query()
        .filter(Attachment::issue_id.eq(issue.id) & Attachment::deleted_at.is_null())
        .with(Attachment::uploader)
        .order_by(Attachment::created_at.desc())
        .get()
        .await?;
    let attachments: Vec<AttachmentDto> = raw_attachments
        .into_iter()
        .map(|att| AttachmentDto {
            id: att.id,
            filename: att.filename,
            mime_type: att.mime_type,
            size_bytes: att.size_bytes,
            uploader: imported.display("attachment", att.id, &att.uploader),
            url: format!("/attachments/{}", att.id),
            download_url: format!("/attachments/{}?download=1", att.id),
            created_at: att.created_at,
        })
        .collect();

    let can_administer = user.can(ProjectPolicy::administer, project).await?;
    let can_work = user.can(IssuePolicy::work, issue).await?;
    let raw_worklogs = Worklog::query()
        .filter(Worklog::issue_id.eq(issue.id))
        .with(Worklog::author)
        .order_by(Worklog::started_at.desc())
        .get()
        .await?;
    let worklogs: Vec<WorklogDto> = raw_worklogs
        .into_iter()
        .map(|w| {
            let can_del = can_administer || (w.author_id == user.id && can_work);
            WorklogDto {
                id: w.id,
                author: imported.display("worklog", w.id, &w.author),
                time_spent_minutes: w.time_spent_minutes,
                started_at: w.started_at,
                description: w.description,
                created_at: w.created_at,
                can_delete: can_del,
            }
        })
        .collect();

    Ok(IssueActivityPanel {
        comments,
        activities,
        attachments,
        worklogs,
        can_comment: user.can(IssuePolicy::comment, issue).await?,
        can_attach: user.can(IssuePolicy::update, issue).await?,
    })
}

async fn render_issue_relations(
    user: &User,
    issue: Issue,
    subtasks: Vec<IssueSummaryDto>,
    epic_children: Vec<IssueSummaryDto>,
    parent_dto: Option<IssueSummaryDto>,
    epic_dto: Option<Value>,
) -> laravel::Result<Page> {
    let IssueActivityPanel {
        comments,
        activities,
        attachments,
        worklogs,
        can_comment,
        ..
    } = load_issue_activity(user, &issue, &issue.project).await?;

    let outgoing_links = IssueLink::query()
        .filter(IssueLink::source_issue_id.eq(issue.id))
        .get()
        .await?;
    let incoming_links = IssueLink::query()
        .filter(IssueLink::target_issue_id.eq(issue.id))
        .get()
        .await?;

    let mut link_issue_ids = Vec::new();
    for l in &outgoing_links {
        link_issue_ids.push(l.target_issue_id);
    }
    for l in &incoming_links {
        link_issue_ids.push(l.source_issue_id);
    }
    let linked_map: HashMap<u64, Issue> = if link_issue_ids.is_empty() {
        HashMap::new()
    } else {
        let raw_linked = Issue::query()
            .filter(Issue::id.is_in(link_issue_ids))
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
            .get()
            .await?;
        visible_related(user, issue.organization_id, raw_linked)
            .await?
            .into_iter()
            .map(|i| (i.id, i))
            .collect()
    };

    let mut links = Vec::new();
    for l in outgoing_links {
        if let Some(target) = linked_map.get(&l.target_issue_id).cloned() {
            let label = l.link_type.outward_label();
            links.push(IssueLinkDto {
                id: l.id,
                direction: "outward",
                link_type: l.link_type,
                delay_days: l.delay_days,
                dependency_type: l.dependency_type,
                lag_value: l.lag_value,
                lag_unit: l.lag_unit,
                lag_basis: l.lag_basis,
                label,
                related_issue: to_summary_dto(target),
            });
        }
    }
    for l in incoming_links {
        if let Some(source) = linked_map.get(&l.source_issue_id).cloned() {
            let label = l.link_type.inward_label();
            links.push(IssueLinkDto {
                id: l.id,
                direction: "inward",
                link_type: l.link_type,
                delay_days: l.delay_days,
                dependency_type: l.dependency_type,
                lag_value: l.lag_value,
                lag_unit: l.lag_unit,
                lag_basis: l.lag_basis,
                label,
                related_issue: to_summary_dto(source),
            });
        }
    }

    let can_work = user.can(IssuePolicy::work, &issue).await?;

    let watcher_ids = IssueWatcher::watcher_ids(issue.id).await?;
    let watchers: Vec<UserSummary> = if watcher_ids.is_empty() {
        Vec::new()
    } else {
        User::find_many(watcher_ids)
            .await?
            .into_iter()
            .map(|u| u.to_summary())
            .collect()
    };

    let voter_ids = IssueVote::voter_ids(issue.id).await?;
    let voters: Vec<UserSummary> = if voter_ids.is_empty() {
        Vec::new()
    } else {
        User::find_many(voter_ids)
            .await?
            .into_iter()
            .map(|u| u.to_summary())
            .collect()
    };

    let org_id = issue.organization_id;
    let org_issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id))
        .order_by(IssueType::hierarchy_level.desc())
        .order_by(IssueType::id)
        .get()
        .await?;
    let epic_type_ids: Vec<u64> = org_issue_types
        .iter()
        .filter(|t| t.hierarchy_level >= 2)
        .map(|t| t.id)
        .collect();
    let issue_types: Vec<IssueType> = org_issue_types
        .into_iter()
        .filter(|t| issue.project.allows_issue_type(t.id) || t.id == issue.issue_type_id)
        .collect();
    let statuses = Status::query()
        .filter(Status::organization_id.eq(org_id))
        .order_by(Status::id)
        .get()
        .await?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(org_id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let resolutions = Resolution::query()
        .filter(Resolution::organization_id.eq(org_id))
        .order_by(Resolution::id)
        .get()
        .await?;
    let org_labels = Label::query()
        .filter(Label::organization_id.eq(org_id))
        .order_by(Label::name)
        .get()
        .await?;
    let project_components = Component::query()
        .filter(Component::project_id.eq(issue.project_id))
        .order_by(Component::name)
        .get()
        .await?;
    let project_versions = Version::query()
        .filter(Version::project_id.eq(issue.project_id))
        .order_by(Version::id.desc())
        .get()
        .await?;
    let project_sprints = Sprint::query()
        .filter(Sprint::project_id.eq(issue.project_id) & Sprint::state.ne(SprintState::Closed))
        .order_by(Sprint::state.asc())
        .order_by(Sprint::position.asc())
        .get()
        .await?;
    let available_transitions = WorkflowEngine::available_transitions(user, &issue.project, &issue).await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let teams = Team::query()
        .filter(Team::organization_id.eq(org_id))
        .order_by(Team::name)
        .get()
        .await?;

    let movable_projects = PermissionService::browsable_projects(user, org_id).await?;

    let project_epics = if epic_type_ids.is_empty() {
        Vec::new()
    } else {
        let raw_epics = Issue::query()
            .filter(
                Issue::project_id.eq(issue.project_id)
                    & Issue::issue_type_id.is_in(epic_type_ids)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
            .order_by(Issue::issue_number.desc())
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(user, org_id, raw_epics)
            .await?
            .into_iter()
            .map(|e| json!({ "id": e.id, "key": e.key, "summary": e.summary }))
            .collect()
    };

    let permissions = json!({
        "canCreate": user.can(ProjectPolicy::create_issues, &*issue.project).await?,
        "canEdit": user.can(IssuePolicy::update, &issue).await?,
        "canAssign": user.can(IssuePolicy::assign, &issue).await?,
        "canTransition": user.can(IssuePolicy::transition, &issue).await?,
        "canDelete": user.can(IssuePolicy::delete, &issue).await?,
        "canComment": can_comment,
        "canWork": can_work,
        "canLink": user.can(IssuePolicy::link, &issue).await?,
        "canManageWatchers": user.can(IssuePolicy::manage_watchers, &issue).await?,
        "canAdminister": user.can(ProjectPolicy::administer, &*issue.project).await?,
    });

    let custom_fields_applicable =
        CustomFieldService::issue_fields(&issue.project, issue.issue_type_id, "edit").await?;
    let all_org_custom_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org_id))
        .order_by(CustomField::id)
        .get()
        .await?;
    let security_levels = if let Some(scheme_id) = issue.project.issue_security_scheme_id {
        IssueSecurityLevel::query()
            .filter(IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id))
            .order_by(IssueSecurityLevel::id)
            .get()
            .await?
    } else {
        Vec::new()
    };
    let edit_screen_fields = CustomFieldService::resolve_project_screen_fields(&issue.project, "edit").await?;
    let view_screen_fields = CustomFieldService::resolve_project_screen_fields(&issue.project, "view").await?;

    let mut issue_dto = json!({
        "id": issue.id,
        "organization_id": issue.organization_id,
        "project_id": issue.project_id,
        "key": issue.key,
        "issue_number": issue.issue_number,
        "summary": issue.summary,
        "description_json": issue.description_json,
        "description_text": issue.description_text,
        "description_version": issue.description_version,
        "issue_type_id": issue.issue_type_id,
        "status_id": issue.status_id,
        "priority_id": issue.priority_id,
        "resolution_id": issue.resolution_id,
        "assignee_id": issue.assignee_id,
        "team_id": issue.team_id,
        "reporter_id": issue.reporter_id,
        "parent_id": parent_dto.as_ref().map(|p| p.id),
        "epic_id": issue.epic_id,
        "story_points": issue.story_points,
        "original_estimate_minutes": issue.original_estimate_minutes,
        "remaining_estimate_minutes": issue.remaining_estimate_minutes,
        "time_spent_minutes": issue.time_spent_minutes,
        "start_date": issue.start_date,
        "due_date": issue.due_date,
        "resolved_at": issue.resolved_at,
        "created_at": issue.created_at,
        "updated_at": issue.updated_at,
        "project": *issue.project,
        "issue_type": *issue.issue_type,
        "status": *issue.status,
        "priority": *issue.priority,
        "resolution": *issue.resolution,
        "assignee": issue.assignee.as_ref().map(User::to_summary),
        "team": *issue.team,
        "reporter": issue.reporter.to_summary(),
        "parent": parent_dto,
        "epic": epic_dto,
        "labels": *issue.labels,
        "components": *issue.components,
        "fix_versions": *issue.fix_versions,
        "affects_versions": *issue.affects_versions,
    });
    let hierarchy_levels = crate::models::OrganizationHierarchyLevel::ensure_defaults(org_id).await?;
    let placement_rows = crate::models::IssueProjectPlacement::query()
        .filter(crate::models::IssueProjectPlacement::issue_id.eq(issue.id))
        .with(crate::models::IssueProjectPlacement::project)
        .order_by(crate::models::IssueProjectPlacement::id.asc())
        .get()
        .await?;
    let mut placements_dto = Vec::new();
    for pr in placement_rows {
        if user.can(ProjectPolicy::browse, &pr.project).await? {
            placements_dto.push(json!({
                "id": pr.id,
                "project_id": pr.project_id,
                "project_key": pr.project.key,
                "project_name": pr.project.name,
                "board_column_override": pr.board_column_override,
            }));
        }
    }

    if let Some(obj) = issue_dto.as_object_mut() {
        obj.insert("sprint_id".to_owned(), json!(issue.sprint_id));
        obj.insert("sprint".to_owned(), json!(*issue.sprint));
        obj.insert("archived_at".to_owned(), json!(issue.archived_at));
        obj.insert("archived_by".to_owned(), json!(issue.archived_by));
        obj.insert("is_flagged".to_owned(), json!(issue.is_flagged));
        obj.insert("custom_fields".to_owned(), issue.custom_fields.clone());
        obj.insert("security_level_id".to_owned(), json!(issue.security_level_id));
        obj.insert(
            "security_level".to_owned(),
            json!(
                issue
                    .security_level_id
                    .and_then(|lid| security_levels.iter().find(|l| l.id == lid).cloned())
            ),
        );
        obj.insert("scheduling_mode".to_owned(), json!(issue.scheduling_mode));
        obj.insert("constraint_type".to_owned(), json!(issue.constraint_type));
        obj.insert("constraint_date".to_owned(), json!(issue.constraint_date));
        obj.insert("deadline_date".to_owned(), json!(issue.deadline_date));
        obj.insert("task_type".to_owned(), json!(issue.task_type));
        obj.insert("effort_driven".to_owned(), json!(issue.effort_driven));
        obj.insert("is_inactive".to_owned(), json!(issue.is_inactive));
        obj.insert("percent_complete_mode".to_owned(), json!(issue.percent_complete_mode));
        obj.insert(
            "manual_percent_complete".to_owned(),
            json!(issue.manual_percent_complete),
        );
        obj.insert("duration_minutes".to_owned(), json!(issue.duration_minutes));
        obj.insert("duration_unit".to_owned(), json!(issue.duration_unit));
        obj.insert("duration_basis".to_owned(), json!(issue.duration_basis));
        obj.insert("is_milestone".to_owned(), json!(issue.is_milestone));
        obj.insert("leveling_delay_minutes".to_owned(), json!(issue.leveling_delay_minutes));
        obj.insert("rolled_up_start_date".to_owned(), json!(issue.rolled_up_start_date));
        obj.insert("rolled_up_due_date".to_owned(), json!(issue.rolled_up_due_date));
        obj.insert(
            "rolled_up_estimate_minutes".to_owned(),
            json!(issue.rolled_up_estimate_minutes),
        );
        obj.insert(
            "rolled_up_spent_minutes".to_owned(),
            json!(issue.rolled_up_spent_minutes),
        );
        obj.insert("rolled_up_percent_done".to_owned(), json!(issue.rolled_up_percent_done));
        obj.insert("rollup_children_total".to_owned(), json!(issue.rollup_children_total));
        obj.insert("rollup_children_done".to_owned(), json!(issue.rollup_children_done));
        obj.insert("rollup_progress_mode".to_owned(), json!(issue.rollup_progress_mode));
        obj.insert("is_on_hold".to_owned(), json!(issue.is_on_hold));
        obj.insert("on_hold_reason".to_owned(), json!(issue.on_hold_reason));
        obj.insert("placements".to_owned(), json!(placements_dto));
        obj.insert("hierarchy_levels".to_owned(), json!(hierarchy_levels));
    }

    let is_watching = watchers.iter().any(|w| w.id == user.id);
    let has_voted = voters.iter().any(|v| v.id == user.id);
    let dev_links = IssueDevLink::query()
        .filter(IssueDevLink::issue_id.eq(issue.id) & IssueDevLink::verified_source_association())
        .with(IssueDevLink::dev_integration)
        .order_by(IssueDevLink::occurred_at.desc())
        .get()
        .await?;
    let plugin_slots = PluginService::resolve_ui_slots_for_issue(user, &issue).await?;

    let confluence_links = IssueConfluenceLink::query()
        .filter(IssueConfluenceLink::issue_id.eq(issue.id))
        .order_by(IssueConfluenceLink::created_at.desc())
        .get()
        .await?;
    let confluence_instances_raw = ConfluenceInstance::query()
        .filter(ConfluenceInstance::organization_id.eq(issue.organization_id) & ConfluenceInstance::is_active.eq(true))
        .order_by(ConfluenceInstance::name.asc())
        .get()
        .await?;
    let confluence_instances: Vec<Value> = confluence_instances_raw
        .iter()
        .map(confluence_instance_to_dto)
        .collect();
    let gitlab_instances_raw = GitLabInstance::query()
        .filter(GitLabInstance::organization_id.eq(issue.organization_id))
        .get()
        .await?;
    let gitlab_mappings_raw = GitLabRepoMapping::query()
        .filter(GitLabRepoMapping::project_id.eq(issue.project_id))
        .order_by(GitLabRepoMapping::path_with_namespace.asc())
        .get()
        .await?;
    let gitlab_mappings: Vec<Value> = gitlab_mappings_raw
        .iter()
        .map(|m| {
            let inst_name = gitlab_instances_raw
                .iter()
                .find(|i| i.id == m.gitlab_instance_id)
                .map(|i| i.name.as_str());
            gitlab_repo_mapping_to_dto(m, inst_name)
        })
        .collect();
    let dev_pipelines = DevPipeline::query()
        .filter(
            DevPipeline::issue_id.eq(issue.id)
                & DevPipeline::project_id.eq(issue.project_id)
                & DevPipeline::organization_id.eq(issue.organization_id)
                & crate::services::enterprise_integrations::verified_ci_association("dev_pipelines"),
        )
        .order_by(DevPipeline::occurred_at.desc())
        .limit(20)
        .get()
        .await?;
    let dev_deployments = DevDeployment::query()
        .filter(
            DevDeployment::issue_id.eq(issue.id)
                & DevDeployment::project_id.eq(issue.project_id)
                & DevDeployment::organization_id.eq(issue.organization_id)
                & crate::services::enterprise_integrations::verified_ci_association("dev_deployments"),
        )
        .order_by(DevDeployment::occurred_at.desc())
        .limit(20)
        .get()
        .await?;
    let linked_docs = crate::services::docs::linked_docs_for_issue(user, &issue).await?;
    let designs = compasify_docs::services::design_library::on_issue(user, issue.organization_id, issue.id).await?;
    let web_links = IssueWebLink::query()
        .filter(IssueWebLink::issue_id.eq(issue.id))
        .order_by(IssueWebLink::id.asc())
        .get()
        .await?;
    let checklist_items = issue_checklists::items_for_issue(user, issue.organization_id, issue.id).await?;
    let is_muted = NotificationMute::is_issue_muted(user.id, issue.id).await?;
    let ai_enabled = crate::services::page_ai::is_ai_enabled_for_org(issue.organization_id)
        .await
        .unwrap_or(false);
    let max_upload_bytes = crate::services::file_storage::resolve_settings()
        .await?
        .max_upload_file_bytes;

    Ok(inertia::render(
        "Issues/Show",
        props! {
            "issue" => issue_dto,
            "linkedDocs" => linked_docs,
            "designs" => designs,
            "checklistItems" => checklist_items,
            "isMuted" => is_muted,
            "aiEnabled" => ai_enabled,
            "maxUploadBytes" => max_upload_bytes,
            "subtasks" => subtasks,
            "epicChildren" => epic_children,
            "comments" => comments,
            "activities" => activities,
            "attachments" => attachments,
            "links" => links,
            "webLinks" => web_links,
            "worklogs" => worklogs,
            "watchers" => watchers,
            "voters" => voters,
            "devLinks" => dev_links,
            "pluginSlots" => plugin_slots,
            "confluenceLinks" => confluence_links,
            "confluenceInstances" => confluence_instances,
            "gitlabMappings" => gitlab_mappings,
            "devPipelines" => dev_pipelines,
            "devDeployments" => dev_deployments,
            "isWatching" => is_watching,
            "hasVoted" => has_voted,
            "permissions" => permissions,
            "availableTransitions" => available_transitions,
            "metadata" => json!({
                "issueTypes": issue_types,
                "statuses": statuses,
                "priorities": priorities,
                "resolutions": resolutions,
                "labels": org_labels,
                "components": project_components,
                "versions": project_versions,
                "sprints": project_sprints,
                "users": users,
                "teams": teams,
                "projects": movable_projects,
                "epics": project_epics,
                "customFields": custom_fields_applicable,
                "allCustomFields": all_org_custom_fields,
                "securityLevels": security_levels,
                "editScreenFields": edit_screen_fields,
                "viewScreenFields": view_screen_fields,
            }),
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreIssueInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    let (form, request) = input.into_parts();
    validate_date_order(form.start_date, form.due_date)?;

    let description_json = match (form.description_json, form.description_text) {
        (Some(doc), _) => Some(doc),
        (None, Some(text)) if !text.trim().is_empty() => Some(tiptap::plain_text_to_doc(&text)),
        _ => None,
    };

    let entered_estimate = form.original_estimate.as_deref().map(str::trim).unwrap_or_default();
    let orig_minutes = match form.original_estimate_minutes {
        Some(minutes) => Some(minutes),
        None if entered_estimate.is_empty() => None,
        None => match parse_entered_duration(entered_estimate) {
            Some(minutes) => Some(minutes),
            None => invalid!(original_estimate => invalid_duration_message(&user.locale)),
        },
    };

    let issue = create_user_issue_with_options(
        CreateIssueParams {
            project,
            reporter: user,
            issue_type_id: form.issue_type_id,
            status_id: form.status_id,
            priority_id: form.priority_id,
            summary: form.summary,
            description_json,
            assignee_id: form.assignee_id,
            team_id: form.team_id,
            parent_id: form.parent_id,
            epic_id: form.epic_id,
            story_points: form.story_points,
            original_estimate_minutes: orig_minutes,
            start_date: form.start_date,
            due_date: form.due_date,
            labels: form.labels,
            component_ids: form.component_ids,
            fix_version_ids: form.fix_version_ids,
            affects_version_ids: form.affects_version_ids,
            automation_depth: 0,
        },
        form.sprint_id,
        form.custom_fields,
        form.security_level_id,
    )
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "id": issue.id,
            "key": issue.key,
            "url": format!("/browse/{}", issue.key),
        }))
        .into_response());
    }

    inertia::flash("toast", format!("Issue {} created.", issue.key))?;
    inertia::flash("createdIssueId", issue.id)?;
    if form.redirect_back == Some(true) {
        return Ok(Redirect::back().into_response());
    }
    Ok(Redirect::to(format!("/browse/{}", issue.key)).into_response())
}

fn validate_date_order(start: Option<Date>, due: Option<Date>) -> laravel::Result<()> {
    if let (Some(start), Some(due)) = (start, due)
        && start > due
    {
        invalid!(due_date => "The due date cannot be before the start date.");
    }
    Ok(())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<UpdateIssueInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    // Keep the full update future out of both the route and the date transaction's stack frames.
    let updates_description = form.description_json.is_some() && form.expected_description_version.is_some();
    if !updates_description
        && form.start_date.is_missing()
        && form.due_date.is_missing()
        && form.issue_type_id.is_missing()
    {
        return Box::pin(apply_update(user, issue, form, request)).await;
    }

    // Hold the same row lock as update_issue through validation and its nested write.
    Box::pin(db::transaction(async |_| {
        if !form.issue_type_id.is_missing()
            || !form.sprint_id.is_missing()
            || !form.parent_id.is_missing()
            || !form.epic_id.is_missing()
            || !form.security_level_id.is_missing()
            || (!form.status_id.is_missing()
                && form
                    .custom_fields
                    .present()
                    .is_some_and(|fields| fields.contains_key("parent_id") || fields.contains_key("epic_id")))
        {
            crate::actions::issues::create::lock_issue_write_project(issue.project_id).await?;
        }
        let id = issue.id as i64;
        db::query!("SELECT id FROM issues WHERE id = {id} FOR UPDATE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        let current = Issue::find_or_fail(issue.id).await?;
        laravel::abort_unless(current.organization_id == issue.organization_id, 404)?;
        if current.project_id != issue.project_id
            || (!form.issue_type_id.is_missing()
                && (current.issue_type_id, current.status_id) != (issue.issue_type_id, issue.status_id))
        {
            authorize_issue_edit(
                &user,
                &current,
                !form.assignee_id.is_missing() || !form.team_id.is_missing(),
            )
            .await?;
            return Err(laravel::abort(409));
        }
        Box::pin(apply_update(user, current, form, request)).await
    }))
    .await
}

async fn apply_update(user: User, issue: Issue, form: UpdateIssueInput, request: Request) -> laravel::Result<Response> {
    authorize_issue_edit(
        &user,
        &issue,
        !form.assignee_id.is_missing() || !form.team_id.is_missing(),
    )
    .await?;
    if form.status_id.present().is_some_and(|&sid| sid != issue.status_id) {
        user.authorize(IssuePolicy::transition, &issue).await?;
    }

    if !form.start_date.is_missing() || !form.due_date.is_missing() {
        if form
            .expected_start_date
            .present()
            .is_some_and(|&d| d != issue.start_date)
            || form.expected_due_date.present().is_some_and(|&d| d != issue.due_date)
        {
            let conflict = json!({
                "conflict": true,
                "message": "Issue dates have changed. Refresh the issue and retry.",
                "current_start_date": issue.start_date,
                "current_due_date": issue.due_date,
            });
            return Ok((StatusCode::CONFLICT, Json(conflict)).into_response());
        }
        validate_date_order(
            form.start_date.present().copied().unwrap_or(issue.start_date),
            form.due_date.present().copied().unwrap_or(issue.due_date),
        )?;
    }

    let mut current_issue = issue;

    if let (Some(desc_json), Some(expected_ver)) = (form.description_json, form.expected_description_version) {
        match Box::pin(update_description_optimistic(
            current_issue,
            &user,
            Some(desc_json),
            expected_ver,
        ))
        .await?
        {
            Ok(updated) => current_issue = updated,
            Err(conflict) => {
                return Ok((StatusCode::CONFLICT, Json(conflict)).into_response());
            }
        }
    }

    let updated = Box::pin(update_issue_as_user(
        current_issue,
        &user,
        UpdateIssueParams {
            summary: form.summary,
            issue_type_id: form.issue_type_id,
            status_id: form.status_id,
            priority_id: form.priority_id,
            resolution_id: form.resolution_id,
            assignee_id: form.assignee_id,
            team_id: form.team_id,
            parent_id: form.parent_id,
            epic_id: form.epic_id,
            sprint_id: form.sprint_id,
            story_points: form.story_points,
            original_estimate_minutes: form.original_estimate_minutes,
            remaining_estimate_minutes: form.remaining_estimate_minutes,
            start_date: form.start_date,
            due_date: form.due_date,
            scheduling_mode: form.scheduling_mode,
            constraint_type: form.constraint_type,
            constraint_date: form.constraint_date,
            deadline_date: form.deadline_date,
            task_type: form.task_type,
            effort_driven: form.effort_driven,
            is_inactive: form.is_inactive,
            percent_complete_mode: form.percent_complete_mode,
            manual_percent_complete: form.manual_percent_complete,
            duration_minutes: form.duration_minutes,
            duration_unit: form.duration_unit,
            duration_basis: form.duration_basis,
            is_milestone: form.is_milestone,
            leveling_delay_minutes: form.leveling_delay_minutes,
            rollup_progress_mode: form.rollup_progress_mode,
            is_on_hold: form.is_on_hold,
            on_hold_reason: form.on_hold_reason,
            labels: form.labels,
            component_ids: form.component_ids,
            fix_version_ids: form.fix_version_ids,
            affects_version_ids: form.affects_version_ids,
            security_level_id: form.security_level_id,
            custom_fields: form.custom_fields,
        },
    ))
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(updated).into_response());
    }

    Ok(Redirect::back().into_response())
}

#[laravel::query]
pub struct DestroyIssueQuery {
    pub redirect_back: Option<String>,
    pub redirect_to: Option<String>,
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    mut issue: Issue,
    Query(query): Query<DestroyIssueQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::delete, &issue).await?;
    let project_id = issue.project_id;
    let issue_id = issue.id;
    let epic_id = issue.epic_id;
    let parent_id = issue.parent_id;
    let key = issue.key.clone();
    let uid = user.id;

    let affected_goal_ids = db::transaction(async |_| {
        let goal_ids = crate::actions::goals::rollup::cleanup_links_for_issues(&[issue_id]).await?;
        let now = laravel::now();
        laravel::model::update!(issue {
            deleted_at: Some(now),
            deleted_by: Some(uid),
        })
        .await?;
        Ok(goal_ids)
    })
    .await?;

    let mut parent_targets = Vec::new();
    if let Some(pid) = parent_id {
        parent_targets.push(pid);
    }
    if let Some(eid) = epic_id
        && !parent_targets.contains(&eid)
    {
        parent_targets.push(eid);
    }

    crate::actions::goals::rollup::recalculate_goal_ids(&affected_goal_ids).await?;
    crate::actions::goals::rollup::recalculate_for_issue_ids_and_projects(&parent_targets, &[project_id]).await?;

    compasify_work_core::listeners::project_issues::announce_project_issues(project_id).await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true, "trashed": true, "id": issue_id, "key": key })).into_response());
    }

    inertia::flash("toast", format!("Issue {key} moved to trash."))?;
    if let Some(ref target) = query.redirect_to {
        let trimmed = target.trim();
        if trimmed.starts_with('/') && !trimmed.starts_with("//") {
            return Ok(Redirect::to(trimmed.to_owned()).into_response());
        }
    }
    if matches!(query.redirect_back.as_deref(), Some("1" | "true")) {
        return Ok(Redirect::back().into_response());
    }
    Ok(Redirect::to(format!("/projects/{project_id}/issues")).into_response())
}

#[laravel::query]
pub struct TableDataQuery {
    pub q: Option<String>,
    pub component_id: Option<u64>,
    pub fix_version_id: Option<u64>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

pub async fn table_data(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<TableDataQuery>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let limit = query.limit.unwrap_or(15_000).clamp(1, 50_000);
    let offset = query.offset.unwrap_or(0);
    let (rows, total) = query_project_table_rows(&user, &project, &query, limit, offset).await?;
    let has_more = offset.saturating_add(rows.len() as u64) < total;

    Ok(Json(json!({
        "total": total,
        "offset": offset,
        "limit": limit,
        "has_more": has_more,
        "rows": rows,
    }))
    .into_response())
}

#[derive(db::FromRow)]
struct LightweightTableIssueRow {
    id: i64,
    key: String,
    issue_number: i64,
    summary: String,
    issue_type_id: i64,
    status_id: i64,
    priority_id: i64,
    assignee_id: Option<i64>,
    team_id: Option<i64>,
    sprint_id: Option<i64>,
    parent_id: Option<i64>,
    epic_id: Option<i64>,
    story_points: Option<f64>,
    original_estimate_minutes: Option<i32>,
    remaining_estimate_minutes: Option<i32>,
    time_spent_minutes: i32,
    start_date: Option<Date>,
    due_date: Option<Date>,
    custom_fields: Value,
    rank: String,
    is_flagged: bool,
    archived_at: Option<Timestamp>,
    created_at: Timestamp,
    updated_at: Timestamp,
}

#[derive(db::FromRow)]
struct TableIssueLabelRow {
    issue_id: i64,
    label_id: i64,
}

#[derive(db::FromRow)]
struct TableIssueIdRow {
    issue_id: i64,
}

async fn query_project_table_rows(
    user: &User,
    project: &Project,
    filters: &TableDataQuery,
    limit: u64,
    offset: u64,
) -> laravel::Result<(Vec<TableIssueRowDto>, u64)> {
    let placed_ids = crate::actions::issues::placements::placed_issue_ids_for_project(project.id).await?;
    let mut prefix_binds: Vec<DbValue<'static>> = Vec::new();
    prefix_binds.push(DbValue::UnsignedInteger(Some(project.id)));
    prefix_binds.push(DbValue::UnsignedInteger(Some(project.organization_id)));

    let mut next_idx = 3_usize;
    let (project_scope_sql, sec_projects) = if placed_ids.is_empty() {
        ("i.project_id = $1".to_owned(), vec![project.clone()])
    } else {
        let browsable = PermissionService::browsable_projects(user, project.organization_id).await?;
        let mut placeholders = Vec::with_capacity(browsable.len());
        for p in &browsable {
            placeholders.push(format!("${next_idx}"));
            prefix_binds.push(DbValue::UnsignedInteger(Some(p.id)));
            next_idx += 1;
        }
        let csv = placeholders.join(", ");
        let sql = if placeholders.is_empty() {
            "FALSE".to_owned()
        } else {
            format!(
                "(i.project_id = $1 OR (i.project_id IN ({csv}) AND EXISTS (SELECT 1 FROM issue_project_placements ipp WHERE ipp.issue_id = i.id AND ipp.project_id = $1)))"
            )
        };
        (sql, browsable)
    };
    let (sec_sql, sec_binds) =
        IssueSecurityService::sql_filter_for_user(user.id, project.organization_id, &sec_projects, &mut next_idx)
            .await?;
    prefix_binds.extend(sec_binds);

    let mut where_sql = format!(
        "{project_scope_sql} AND i.organization_id = $2 AND i.archived_at IS NULL AND i.deleted_at IS NULL AND (i.intake_status IS NULL OR i.intake_status = 'accepted') AND {sec_sql}"
    );
    if let Some(component_id) = filters.component_id {
        where_sql.push_str(&format!(" AND EXISTS (SELECT 1 FROM issue_components ic JOIN components c ON c.id = ic.component_id WHERE ic.issue_id = i.id AND c.project_id = i.project_id AND c.id = ${next_idx})"));
        prefix_binds.push(DbValue::UnsignedInteger(Some(component_id)));
        next_idx += 1;
    }
    if let Some(version_id) = filters.fix_version_id {
        where_sql.push_str(&format!(" AND EXISTS (SELECT 1 FROM issue_fix_versions iv JOIN versions v ON v.id = iv.version_id WHERE iv.issue_id = i.id AND v.project_id = i.project_id AND v.id = ${next_idx})"));
        prefix_binds.push(DbValue::UnsignedInteger(Some(version_id)));
        next_idx += 1;
    }
    let search_pattern = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|trimmed| {
            let escaped = trimmed.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            let q_idx = next_idx;
            next_idx += 1;
            where_sql.push_str(&format!(" AND (i.key ILIKE ${q_idx} OR i.summary ILIKE ${q_idx})"));
            format!("%{escaped}%")
        });

    let limit_idx = next_idx;
    let offset_idx = next_idx + 1;

    let count_sql = format!("SELECT COUNT(*) FROM issues i WHERE {where_sql}");
    let select_sql = format!(
        "SELECT i.id, i.key, i.issue_number, i.summary, i.issue_type_id, i.status_id, i.priority_id, \
         i.assignee_id, i.team_id, i.sprint_id, i.parent_id, i.epic_id, i.story_points, \
         i.original_estimate_minutes, i.remaining_estimate_minutes, i.time_spent_minutes, \
         i.start_date, i.due_date, i.custom_fields, i.rank, i.is_flagged, i.archived_at, i.created_at, i.updated_at \
         FROM issues i WHERE {where_sql} ORDER BY i.issue_number DESC, i.id DESC LIMIT ${limit_idx} OFFSET ${offset_idx}"
    );

    let conn = db::default_connection()?;
    let count_fut = async {
        let mut query = conn.query(AssertSqlSafe(count_sql));
        for b in &prefix_binds {
            query = query.bind(b.clone());
        }
        if let Some(ref pat) = search_pattern {
            query = query.bind(pat.clone());
        }
        Ok::<u64, laravel::Error>(query.scalar::<i64>().await?.unwrap_or(0) as u64)
    };
    let rows_fut = async {
        let mut query = conn.query(AssertSqlSafe(select_sql));
        for b in &prefix_binds {
            query = query.bind(b.clone());
        }
        if let Some(ref pat) = search_pattern {
            query = query.bind(pat.clone());
        }
        query = query.bind(limit as i64).bind(offset as i64);
        query.select_as::<LightweightTableIssueRow>().await
    };

    let (total, raw_rows) = tokio::try_join!(count_fut, rows_fut)?;
    if raw_rows.is_empty() {
        return Ok((Vec::new(), total));
    }

    let (issue_types, statuses, priorities, org_members, teams, sprints, labels) = tokio::try_join!(
        IssueType::query()
            .filter(IssueType::organization_id.eq(project.organization_id))
            .get(),
        Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .get(),
        Priority::query()
            .filter(Priority::organization_id.eq(project.organization_id))
            .get(),
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(project.organization_id))
            .with(OrganizationMember::user)
            .get(),
        Team::query()
            .filter(Team::organization_id.eq(project.organization_id))
            .get(),
        Sprint::query().filter(Sprint::project_id.eq(project.id)).get(),
        Label::query()
            .filter(Label::organization_id.eq(project.organization_id))
            .get(),
    )?;

    let type_map: HashMap<u64, IssueType> = issue_types.into_iter().map(|t| (t.id, t)).collect();
    let status_map: HashMap<u64, Status> = statuses.into_iter().map(|s| (s.id, s)).collect();
    let priority_map: HashMap<u64, Priority> = priorities.into_iter().map(|p| (p.id, p)).collect();
    let mut user_map: HashMap<u64, UserSummary> = org_members
        .into_iter()
        .map(|m| (m.user_id, m.user.to_summary()))
        .collect();
    let team_map: HashMap<u64, Team> = teams.into_iter().map(|t| (t.id, t)).collect();
    let sprint_map: HashMap<u64, Sprint> = sprints.into_iter().map(|s| (s.id, s)).collect();
    let label_map: HashMap<u64, Label> = labels.into_iter().map(|l| (l.id, l)).collect();

    let mut missing_assignee_ids: Vec<u64> = Vec::new();
    let mut issue_ids: Vec<u64> = Vec::with_capacity(raw_rows.len());
    for row in &raw_rows {
        issue_ids.push(row.id as u64);
        if let Some(aid) = row.assignee_id.map(|id| id as u64)
            && !user_map.contains_key(&aid)
            && !missing_assignee_ids.contains(&aid)
        {
            missing_assignee_ids.push(aid);
        }
    }

    if !missing_assignee_ids.is_empty() {
        for u in User::find_many(missing_assignee_ids).await? {
            user_map.insert(u.id, u.to_summary());
        }
    }

    let mut labels_by_issue: HashMap<u64, Vec<Label>> = HashMap::new();
    if !label_map.is_empty() {
        for chunk in issue_ids.chunks(5_000) {
            let chunk_i64: Vec<i64> = chunk.iter().map(|&id| id as i64).collect();
            let link_rows = db::table("issue_labels")
                .select(["issue_id", "label_id"])
                .filter(col("issue_id").is_in(chunk_i64))
                .get::<TableIssueLabelRow>()
                .await?;
            for lr in link_rows {
                if let Some(lbl) = label_map.get(&(lr.label_id as u64)) {
                    labels_by_issue.entry(lr.issue_id as u64).or_default().push(lbl.clone());
                }
            }
        }
    }

    let mut watched_ids: HashSet<u64> = HashSet::new();
    let mut voted_ids: HashSet<u64> = HashSet::new();
    let viewer_id = user.id as i64;
    for chunk in issue_ids.chunks(5_000) {
        let chunk_i64: Vec<i64> = chunk.iter().map(|&id| id as i64).collect();
        let (watchers_chunk, votes_chunk) = tokio::try_join!(
            db::table("issue_watchers")
                .select(["issue_id"])
                .filter(col("user_id").eq(viewer_id) & col("issue_id").is_in(chunk_i64.clone()))
                .get::<TableIssueIdRow>(),
            db::table("issue_votes")
                .select(["issue_id"])
                .filter(col("user_id").eq(viewer_id) & col("issue_id").is_in(chunk_i64))
                .get::<TableIssueIdRow>(),
        )?;
        watched_ids.extend(watchers_chunk.into_iter().map(|r| r.issue_id as u64));
        voted_ids.extend(votes_chunk.into_iter().map(|r| r.issue_id as u64));
    }

    let mut dtos = Vec::with_capacity(raw_rows.len());
    for row in raw_rows {
        let id = row.id as u64;
        let issue_type_id = row.issue_type_id as u64;
        let status_id = row.status_id as u64;
        let priority_id = row.priority_id as u64;

        let Some(issue_type) = type_map.get(&issue_type_id).cloned() else {
            continue;
        };
        let Some(status) = status_map.get(&status_id).cloned() else {
            continue;
        };
        let Some(priority) = priority_map.get(&priority_id).cloned() else {
            continue;
        };

        let assignee_id = row.assignee_id.map(|v| v as u64);
        let team_id = row.team_id.map(|v| v as u64);
        let sprint_id = row.sprint_id.map(|v| v as u64);

        dtos.push(TableIssueRowDto {
            id,
            key: row.key,
            issue_number: row.issue_number,
            summary: row.summary,
            issue_type_id,
            issue_type,
            status_id,
            status,
            priority_id,
            priority,
            assignee_id,
            assignee: assignee_id.and_then(|aid| user_map.get(&aid).cloned()),
            team_id,
            team: team_id.and_then(|tid| team_map.get(&tid).cloned()),
            sprint_id,
            sprint: sprint_id.and_then(|sid| sprint_map.get(&sid).cloned()),
            parent_id: row.parent_id.map(|v| v as u64),
            epic_id: row.epic_id.map(|v| v as u64),
            story_points: row.story_points,
            original_estimate_minutes: row.original_estimate_minutes,
            remaining_estimate_minutes: row.remaining_estimate_minutes,
            time_spent_minutes: row.time_spent_minutes,
            start_date: row.start_date,
            due_date: row.due_date,
            labels: labels_by_issue.remove(&id).unwrap_or_default(),
            custom_fields: row.custom_fields,
            rank: row.rank,
            is_flagged: row.is_flagged,
            is_watching: watched_ids.contains(&id),
            has_voted: voted_ids.contains(&id),
            archived_at: row.archived_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        });
    }

    Ok((dtos, total))
}

#[derive(db::FromRow)]
struct ChildRollupRow {
    parent_id: Option<i64>,
    status_id: i64,
    original_estimate_minutes: Option<i32>,
    remaining_estimate_minutes: Option<i32>,
    time_spent_minutes: i32,
}

#[derive(db::FromRow)]
struct IssueComponentLinkRow {
    issue_id: i64,
    component_id: i64,
}

#[derive(db::FromRow)]
struct IssueVersionLinkRow {
    issue_id: i64,
    version_id: i64,
}

#[derive(db::FromRow)]
struct SourceIssueIdRow {
    source_issue_id: i64,
}

#[derive(db::FromRow)]
struct TargetIssueIdRow {
    target_issue_id: i64,
}

fn excerpt_from_text(text: Option<&str>) -> Option<String> {
    let trimmed = text?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let single_line = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.chars().count() > 160 {
        let mut s: String = single_line.chars().take(157).collect();
        s.push_str("...");
        Some(s)
    } else {
        Some(single_line)
    }
}

fn compute_sigma_progress_pct(
    orig: i64,
    rem: i64,
    spent: i64,
    subtask_count: usize,
    subtask_done_count: usize,
) -> Option<u8> {
    let budget = spent + rem;
    if budget > 0 {
        Some(((spent as f64 / budget as f64) * 100.0).round().clamp(0.0, 100.0) as u8)
    } else if orig > 0 {
        Some(((spent as f64 / orig as f64) * 100.0).round().clamp(0.0, 100.0) as u8)
    } else if subtask_count > 0 {
        Some(
            ((subtask_done_count as f64 / subtask_count as f64) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8,
        )
    } else {
        None
    }
}

async fn build_child_summary_dtos(issues: Vec<Issue>, org_id: u64) -> laravel::Result<Vec<IssueSummaryDto>> {
    if issues.is_empty() {
        return Ok(Vec::new());
    }

    let child_ids_i64: Vec<i64> = issues.iter().map(|i| i.id as i64).collect();
    let reporter_ids: Vec<u64> = issues
        .iter()
        .map(|i| i.reporter_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let sprint_ids: Vec<u64> = issues
        .iter()
        .filter_map(|i| i.sprint_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let (
        org_statuses,
        reporters,
        sprints,
        grandchildren,
        comment_rows,
        confluence_rows,
        dev_link_rows,
        agent_run_rows,
        outgoing_link_rows,
        incoming_link_rows,
        comp_link_rows,
        ver_link_rows,
        label_link_rows,
    ) = tokio::try_join!(
        Status::query().filter(Status::organization_id.eq(org_id)).get(),
        async {
            if reporter_ids.is_empty() {
                Ok(Vec::new())
            } else {
                User::find_many(reporter_ids).await
            }
        },
        async {
            if sprint_ids.is_empty() {
                Ok(Vec::new())
            } else {
                Sprint::find_many(sprint_ids).await
            }
        },
        db::table("issues")
            .select([
                "parent_id",
                "status_id",
                "original_estimate_minutes",
                "remaining_estimate_minutes",
                "time_spent_minutes",
            ])
            .filter(col("parent_id").is_in(child_ids_i64.clone()) & col("deleted_at").is_null())
            .get::<ChildRollupRow>(),
        db::table("comments")
            .select(["issue_id"])
            .filter(col("issue_id").is_in(child_ids_i64.clone()))
            .get::<TableIssueIdRow>(),
        db::table("issue_confluence_links")
            .select(["issue_id"])
            .filter(col("issue_id").is_in(child_ids_i64.clone()))
            .get::<TableIssueIdRow>(),
        db::table("issue_dev_links")
            .select(["issue_id"])
            .filter(col("issue_id").is_in(child_ids_i64.clone()) & col("dismissed_at").is_null())
            .get::<TableIssueIdRow>(),
        db::table("agent_runs")
            .select(["issue_id"])
            .filter(col("issue_id").is_in(child_ids_i64.clone()))
            .get::<TableIssueIdRow>(),
        db::table("issue_links")
            .select(["source_issue_id"])
            .filter(col("source_issue_id").is_in(child_ids_i64.clone()))
            .get::<SourceIssueIdRow>(),
        db::table("issue_links")
            .select(["target_issue_id"])
            .filter(col("target_issue_id").is_in(child_ids_i64.clone()))
            .get::<TargetIssueIdRow>(),
        db::table("issue_components")
            .select(["issue_id", "component_id"])
            .filter(col("issue_id").is_in(child_ids_i64.clone()))
            .get::<IssueComponentLinkRow>(),
        db::table("issue_fix_versions")
            .select(["issue_id", "version_id"])
            .filter(col("issue_id").is_in(child_ids_i64.clone()))
            .get::<IssueVersionLinkRow>(),
        db::table("issue_labels")
            .select(["issue_id", "label_id"])
            .filter(col("issue_id").is_in(child_ids_i64))
            .get::<TableIssueLabelRow>(),
    )?;

    let done_status_ids: HashSet<u64> = org_statuses
        .into_iter()
        .filter(|s| s.category == StatusCategory::Done)
        .map(|s| s.id)
        .collect();
    let reporter_map: HashMap<u64, UserSummary> = reporters.into_iter().map(|u| (u.id, u.to_summary())).collect();
    let sprint_map: HashMap<u64, Sprint> = sprints.into_iter().map(|s| (s.id, s)).collect();

    let comp_ids: Vec<u64> = comp_link_rows
        .iter()
        .map(|r| r.component_id as u64)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let ver_ids: Vec<u64> = ver_link_rows
        .iter()
        .map(|r| r.version_id as u64)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let lbl_ids: Vec<u64> = label_link_rows
        .iter()
        .map(|r| r.label_id as u64)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let (comp_list, ver_list, lbl_list) = tokio::try_join!(
        async {
            if comp_ids.is_empty() {
                Ok(Vec::new())
            } else {
                Component::find_many(comp_ids).await
            }
        },
        async {
            if ver_ids.is_empty() {
                Ok(Vec::new())
            } else {
                Version::find_many(ver_ids).await
            }
        },
        async {
            if lbl_ids.is_empty() {
                Ok(Vec::new())
            } else {
                Label::find_many(lbl_ids).await
            }
        },
    )?;

    let comp_map: HashMap<u64, Component> = comp_list.into_iter().map(|c| (c.id, c)).collect();
    let ver_map: HashMap<u64, Version> = ver_list.into_iter().map(|v| (v.id, v)).collect();
    let lbl_map: HashMap<u64, Label> = lbl_list.into_iter().map(|l| (l.id, l)).collect();

    let mut comps_by_issue: HashMap<u64, Vec<Component>> = HashMap::new();
    for r in comp_link_rows {
        if let Some(c) = comp_map.get(&(r.component_id as u64)) {
            comps_by_issue.entry(r.issue_id as u64).or_default().push(c.clone());
        }
    }
    let mut vers_by_issue: HashMap<u64, Vec<Version>> = HashMap::new();
    for r in ver_link_rows {
        if let Some(v) = ver_map.get(&(r.version_id as u64)) {
            vers_by_issue.entry(r.issue_id as u64).or_default().push(v.clone());
        }
    }
    let mut lbls_by_issue: HashMap<u64, Vec<Label>> = HashMap::new();
    for r in label_link_rows {
        if let Some(l) = lbl_map.get(&(r.label_id as u64)) {
            lbls_by_issue.entry(r.issue_id as u64).or_default().push(l.clone());
        }
    }

    let mut comments_by_issue: HashMap<u64, usize> = HashMap::new();
    for r in comment_rows {
        *comments_by_issue.entry(r.issue_id as u64).or_default() += 1;
    }
    let mut confluence_by_issue: HashMap<u64, usize> = HashMap::new();
    for r in confluence_rows {
        *confluence_by_issue.entry(r.issue_id as u64).or_default() += 1;
    }
    let mut dev_links_by_issue: HashMap<u64, usize> = HashMap::new();
    for r in dev_link_rows {
        *dev_links_by_issue.entry(r.issue_id as u64).or_default() += 1;
    }
    let mut agent_sessions_by_issue: HashMap<u64, usize> = HashMap::new();
    for r in agent_run_rows {
        *agent_sessions_by_issue.entry(r.issue_id as u64).or_default() += 1;
    }
    let mut links_by_issue: HashMap<u64, usize> = HashMap::new();
    for r in outgoing_link_rows {
        *links_by_issue.entry(r.source_issue_id as u64).or_default() += 1;
    }
    for r in incoming_link_rows {
        *links_by_issue.entry(r.target_issue_id as u64).or_default() += 1;
    }

    // (orig_sum, rem_sum, spent_sum, count, done_count)
    let mut rollup_by_parent: HashMap<u64, (i64, i64, i64, usize, usize)> = HashMap::new();
    for gc in grandchildren {
        let Some(pid) = gc.parent_id.map(|v| v as u64) else {
            continue;
        };
        let entry = rollup_by_parent.entry(pid).or_insert((0, 0, 0, 0, 0));
        entry.0 += i64::from(gc.original_estimate_minutes.unwrap_or(0));
        entry.1 += i64::from(gc.remaining_estimate_minutes.unwrap_or(0));
        entry.2 += i64::from(gc.time_spent_minutes);
        entry.3 += 1;
        if done_status_ids.contains(&(gc.status_id as u64)) {
            entry.4 += 1;
        }
    }

    let mut out = Vec::with_capacity(issues.len());
    for i in issues {
        let id = i.id;
        let (gc_orig, gc_rem, gc_spent, subtask_count, subtask_done_count) =
            rollup_by_parent.remove(&id).unwrap_or((0, 0, 0, 0, 0));
        let sigma_orig = i64::from(i.original_estimate_minutes.unwrap_or(0)) + gc_orig;
        let sigma_rem = i64::from(i.remaining_estimate_minutes.unwrap_or(0)) + gc_rem;
        let sigma_spent = i64::from(i.time_spent_minutes) + gc_spent;
        let sigma_progress_pct =
            compute_sigma_progress_pct(sigma_orig, sigma_rem, sigma_spent, subtask_count, subtask_done_count);

        out.push(IssueSummaryDto {
            id,
            key: i.key,
            summary: i.summary,
            issue_type: (*i.issue_type).clone(),
            status: (*i.status).clone(),
            priority: (*i.priority).clone(),
            assignee: i.assignee.as_ref().map(User::to_summary),
            story_points: i.story_points,
            parent_id: i.parent_id,
            epic_id: i.epic_id,
            archived_at: i.archived_at,
            updated_at: i.updated_at,
            reporter: reporter_map.get(&i.reporter_id).cloned(),
            sprint: i.sprint_id.and_then(|sid| sprint_map.get(&sid).cloned()),
            description_excerpt: excerpt_from_text(i.description_text.as_deref()),
            rank: i.rank,
            is_flagged: i.is_flagged,
            due_date: i.due_date,
            created_at: i.created_at,
            original_estimate_minutes: i.original_estimate_minutes,
            remaining_estimate_minutes: i.remaining_estimate_minutes,
            time_spent_minutes: i.time_spent_minutes,
            sigma_original_estimate_minutes: sigma_orig,
            sigma_remaining_estimate_minutes: sigma_rem,
            sigma_time_spent_minutes: sigma_spent,
            sigma_progress_pct,
            subtask_count,
            subtask_done_count,
            comments_count: comments_by_issue.get(&id).copied().unwrap_or(0),
            confluence_count: confluence_by_issue.get(&id).copied().unwrap_or(0),
            dev_links_count: dev_links_by_issue.get(&id).copied().unwrap_or(0),
            linked_issues_count: links_by_issue.get(&id).copied().unwrap_or(0),
            agent_sessions_count: agent_sessions_by_issue.get(&id).copied().unwrap_or(0),
            components: comps_by_issue.remove(&id).unwrap_or_default(),
            fix_versions: vers_by_issue.remove(&id).unwrap_or_default(),
            labels: lbls_by_issue.remove(&id).unwrap_or_default(),
        });
    }

    Ok(out)
}

fn to_summary_dto(i: Issue) -> IssueSummaryDto {
    let sigma_orig = i64::from(i.original_estimate_minutes.unwrap_or(0));
    let sigma_rem = i64::from(i.remaining_estimate_minutes.unwrap_or(0));
    let sigma_spent = i64::from(i.time_spent_minutes);
    IssueSummaryDto {
        id: i.id,
        key: i.key,
        summary: i.summary,
        issue_type: (*i.issue_type).clone(),
        status: (*i.status).clone(),
        priority: (*i.priority).clone(),
        assignee: i.assignee.as_ref().map(User::to_summary),
        story_points: i.story_points,
        parent_id: i.parent_id,
        epic_id: i.epic_id,
        archived_at: i.archived_at,
        updated_at: i.updated_at,
        reporter: None,
        sprint: None,
        description_excerpt: excerpt_from_text(i.description_text.as_deref()),
        rank: i.rank,
        is_flagged: i.is_flagged,
        due_date: i.due_date,
        created_at: i.created_at,
        original_estimate_minutes: i.original_estimate_minutes,
        remaining_estimate_minutes: i.remaining_estimate_minutes,
        time_spent_minutes: i.time_spent_minutes,
        sigma_original_estimate_minutes: sigma_orig,
        sigma_remaining_estimate_minutes: sigma_rem,
        sigma_time_spent_minutes: sigma_spent,
        sigma_progress_pct: compute_sigma_progress_pct(sigma_orig, sigma_rem, sigma_spent, 0, 0),
        subtask_count: 0,
        subtask_done_count: 0,
        comments_count: 0,
        confluence_count: 0,
        dev_links_count: 0,
        linked_issues_count: 0,
        agent_sessions_count: 0,
        components: Vec::new(),
        fix_versions: Vec::new(),
        labels: Vec::new(),
    }
}
