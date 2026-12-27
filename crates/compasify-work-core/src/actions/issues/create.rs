use std::collections::HashSet;

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::events::IssueCreated;
use crate::http::guards::{check_token_epic_project, check_token_inherited_epic};
use crate::models::{
    ActivityAction, Component, DefaultAssignee, Issue, IssueActivity, IssuePolicy, IssueSecurityLevel,
    IssueStatusHistory, IssueType, IssueWatcher, Label, OrganizationMember, Priority, Project, ProjectPolicy, Sprint,
    SprintEvent, SprintEventType, SprintState, Status, Team, TeamMember, User, Version,
};
use crate::services::custom_fields::CustomFieldService;
use crate::services::permissions::PermissionService;
use crate::services::tiptap;
use crate::support::{lexorank, provenance};

#[derive(Debug)]
pub struct CreateIssueParams {
    pub project: Project,
    pub reporter: User,
    pub issue_type_id: u64,
    pub status_id: Option<u64>,
    pub priority_id: Option<u64>,
    pub summary: String,
    pub description_json: Option<Value>,
    pub assignee_id: Option<u64>,
    pub team_id: Option<u64>,
    pub parent_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub story_points: Option<f64>,
    pub original_estimate_minutes: Option<i32>,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub labels: Vec<String>,
    pub component_ids: Vec<u64>,
    pub fix_version_ids: Vec<u64>,
    pub affects_version_ids: Vec<u64>,
    pub automation_depth: u8,
}

#[derive(db::FromRow)]
struct CounterRow {
    issue_counter: i64,
}

#[derive(Clone, Copy)]
enum IssueCreationSource<'a> {
    PublicIntake,
    Internal,
    User { assignment_is_explicit: bool },
    UserSubtask,
    ChecklistSubtask { assignment_is_explicit: bool },
    AutomationSubtask(u64),
    Import(&'a User),
    Historical(&'a User),
}

pub async fn create_issue(params: CreateIssueParams) -> laravel::Result<Issue> {
    create_issue_with_options(params, None, serde_json::Map::new(), None).await
}

pub async fn create_issue_with_sprint(params: CreateIssueParams, sprint_id: Option<u64>) -> laravel::Result<Issue> {
    create_issue_with_options(params, sprint_id, serde_json::Map::new(), None).await
}

pub async fn create_issue_with_options(
    params: CreateIssueParams,
    sprint_id: Option<u64>,
    custom_fields: serde_json::Map<String, Value>,
    security_level_id: Option<u64>,
) -> laravel::Result<Issue> {
    Box::pin(create_issue_with_options_inner(
        params,
        sprint_id,
        custom_fields,
        security_level_id,
        IssueCreationSource::Internal,
    ))
    .await
}

pub async fn create_user_issue_with_options(
    params: CreateIssueParams,
    sprint_id: Option<u64>,
    custom_fields: serde_json::Map<String, Value>,
    security_level_id: Option<u64>,
) -> laravel::Result<Issue> {
    Box::pin(create_issue_with_options_inner(
        params,
        sprint_id,
        custom_fields,
        security_level_id,
        IssueCreationSource::User {
            assignment_is_explicit: true,
        },
    ))
    .await
}

pub async fn create_user_issue(params: CreateIssueParams) -> laravel::Result<Issue> {
    create_user_issue_with_options(params, None, serde_json::Map::new(), None).await
}

pub async fn create_user_subtask(params: CreateIssueParams) -> laravel::Result<Issue> {
    Box::pin(create_issue_with_options_inner(
        params,
        None,
        serde_json::Map::new(),
        None,
        IssueCreationSource::UserSubtask,
    ))
    .await
}

pub async fn create_automation_subtask(rule_id: u64, params: CreateIssueParams) -> laravel::Result<Issue> {
    Box::pin(create_issue_with_options_inner(
        params,
        None,
        serde_json::Map::new(),
        None,
        IssueCreationSource::AutomationSubtask(rule_id),
    ))
    .await
}

pub async fn create_checklist_subtask(
    params: CreateIssueParams,
    assignment_is_explicit: bool,
) -> laravel::Result<Issue> {
    Box::pin(create_issue_with_options_inner(
        params,
        None,
        serde_json::Map::new(),
        None,
        IssueCreationSource::ChecklistSubtask { assignment_is_explicit },
    ))
    .await
}

pub async fn create_user_issue_with_assignment_source(
    params: CreateIssueParams,
    custom_fields: serde_json::Map<String, Value>,
    assignment_is_explicit: bool,
) -> laravel::Result<Issue> {
    Box::pin(create_issue_with_options_inner(
        params,
        None,
        custom_fields,
        None,
        IssueCreationSource::User { assignment_is_explicit },
    ))
    .await
}

pub async fn create_public_intake_issue(
    params: CreateIssueParams,
    custom_fields: serde_json::Map<String, Value>,
) -> laravel::Result<Issue> {
    Box::pin(create_issue_with_options_inner(
        params,
        None,
        custom_fields,
        None,
        IssueCreationSource::PublicIntake,
    ))
    .await
}

pub async fn create_imported_issue(params: CreateIssueParams, starter: &User) -> laravel::Result<Issue> {
    Box::pin(create_issue_with_options_inner(
        params,
        None,
        serde_json::Map::new(),
        None,
        IssueCreationSource::Import(starter),
    ))
    .await
}

/// Only the scoped sync adapter calls this. Preserve domain validation, workflow
/// and history; do not turn an imported assignment into automation or notifications.
pub async fn create_historical_issue(
    params: CreateIssueParams,
    starter: &User,
    fields: serde_json::Map<String, Value>,
) -> laravel::Result<Issue> {
    create_historical_issue_in_sprint(params, starter, fields, None).await
}

pub async fn create_historical_issue_in_sprint(
    params: CreateIssueParams,
    starter: &User,
    fields: serde_json::Map<String, Value>,
    sprint_id: Option<u64>,
) -> laravel::Result<Issue> {
    if sprint_id.is_some() {
        starter
            .authorize(ProjectPolicy::manage_sprints, &params.project)
            .await?;
    }
    Box::pin(create_issue_with_options_inner(
        params,
        sprint_id,
        fields,
        None,
        IssueCreationSource::Historical(starter),
    ))
    .await
}

async fn authorize_user_creation(
    params: &CreateIssueParams,
    project: &Project,
    sprint_id: Option<u64>,
    assignment_is_explicit: bool,
) -> laravel::Result<()> {
    params.reporter.authorize(ProjectPolicy::create_issues, project).await?;
    if assignment_is_explicit && (params.assignee_id.is_some() || params.team_id.is_some()) {
        params.reporter.authorize(ProjectPolicy::assign_issues, project).await?;
    }
    if sprint_id.is_some() {
        params
            .reporter
            .authorize(ProjectPolicy::manage_sprints, project)
            .await?;
    }
    Ok(())
}

async fn create_issue_with_options_inner(
    params: CreateIssueParams,
    sprint_id: Option<u64>,
    custom_fields: serde_json::Map<String, Value>,
    security_level_id: Option<u64>,
    source: IssueCreationSource<'_>,
) -> laravel::Result<Issue> {
    let user_assignment = match source {
        IssueCreationSource::User { assignment_is_explicit }
        | IssueCreationSource::ChecklistSubtask { assignment_is_explicit } => Some(assignment_is_explicit),
        IssueCreationSource::UserSubtask => Some(true),
        _ => None,
    };
    if let Some(assignment_is_explicit) = user_assignment {
        authorize_user_creation(&params, &params.project, sprint_id, assignment_is_explicit).await?;
    }
    let org_id = params.project.organization_id;
    crate::host::current()
        .ensure_organization_metadata_defaults(org_id)
        .await?;

    let issue_type =
        IssueType::first_where(IssueType::id.eq(params.issue_type_id) & IssueType::organization_id.eq(org_id))
            .await?
            .or_abort(422)?;
    let is_subtask = issue_type.is_subtask || issue_type.hierarchy_level == 0;
    if matches!(
        source,
        IssueCreationSource::UserSubtask
            | IssueCreationSource::ChecklistSubtask { .. }
            | IssueCreationSource::AutomationSubtask(_)
    ) && !is_subtask
    {
        invalid!(issue_type_id => "Choose a sub-task issue type.");
    }
    if !params.project.allows_issue_type(issue_type.id) {
        invalid!(issue_type_id => "This issue type is not available in this project.");
    }

    let priority = if matches!(
        source,
        IssueCreationSource::AutomationSubtask(_) | IssueCreationSource::ChecklistSubtask { .. }
    ) {
        None
    } else if let Some(pid) = params.priority_id {
        Some(
            Priority::first_where(Priority::id.eq(pid) & Priority::organization_id.eq(org_id))
                .await?
                .or_abort(422)?,
        )
    } else {
        Some(
            Priority::first_where(Priority::organization_id.eq(org_id) & Priority::is_default.eq(true))
                .await?
                .unwrap_or(
                    Priority::query()
                        .filter(Priority::organization_id.eq(org_id))
                        .order_by(Priority::rank)
                        .first()
                        .await?
                        .or_abort(500)?,
                ),
        )
    };

    let mut valid_fix_version_ids = Vec::new();
    let mut seen_fix_versions = HashSet::new();
    if !params.fix_version_ids.is_empty() {
        let found: HashSet<u64> = Version::query()
            .filter(Version::project_id.eq(params.project.id) & Version::id.is_in(&params.fix_version_ids))
            .pluck(Version::id)
            .await?
            .into_iter()
            .collect();
        for &vid in &params.fix_version_ids {
            if !found.contains(&vid) {
                invalid!(fix_version_ids => "One or more fix versions do not belong to this project.");
            }
            if seen_fix_versions.insert(vid) {
                valid_fix_version_ids.push(vid);
            }
        }
    }

    let mut valid_affects_version_ids = Vec::new();
    let mut seen_affects_versions = HashSet::new();
    if !params.affects_version_ids.is_empty() {
        let found: HashSet<u64> = Version::query()
            .filter(Version::project_id.eq(params.project.id) & Version::id.is_in(&params.affects_version_ids))
            .pluck(Version::id)
            .await?
            .into_iter()
            .collect();
        for &vid in &params.affects_version_ids {
            if !found.contains(&vid) {
                invalid!(affects_version_ids => "One or more affects versions do not belong to this project.");
            }
            if seen_affects_versions.insert(vid) {
                valid_affects_version_ids.push(vid);
            }
        }
    }

    if let Some(aid) = params.assignee_id {
        let member = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(aid))
            .exists()
            .await?;
        if !member {
            invalid!(assignee_id => "Assignee must be a member of this organization.");
        }
    }

    if let Some(tid) = params.team_id {
        let valid_team = Team::query()
            .filter(Team::id.eq(tid) & Team::organization_id.eq(org_id))
            .exists()
            .await?;
        if !valid_team {
            invalid!(team_id => "Invalid team for this organization.");
        }
    }

    let prepared_custom_fields = CustomFieldService::prepare_create_values(
        org_id,
        &params.project,
        issue_type.id,
        &custom_fields,
        matches!(source, IssueCreationSource::PublicIntake),
    )
    .await?;

    let description_text = params
        .description_json
        .as_ref()
        .map(tiptap::extract_text)
        .filter(|s| !s.is_empty());

    let mentions = params
        .description_json
        .as_ref()
        .map(tiptap::extract_mentions)
        .unwrap_or_default();

    let (mentioned_user_ids, mentioned_team_ids) = resolve_mentioned_targets(org_id, &mentions).await?;

    let pid = params.project.id as i64;
    let summary = params.summary.trim().to_owned();

    let issue = db::transaction(async |_| {
        let automation_rule = if let IssueCreationSource::AutomationSubtask(rule_id) = source {
            Some(crate::host::current().lock_automation_rule(rule_id).await?)
        } else {
            None
        };
        // The counter write takes the same project lock used by reorder and sprint completion.
        let counter = db::query!(
            "UPDATE projects SET issue_counter = issue_counter + 1 WHERE id = {pid} RETURNING issue_counter"
        )
        .update_returning_as::<CounterRow>()
        .await?
        .or_abort(404)?;

        let issue_number = counter.issue_counter;
        let project = Project::find_or_fail(params.project.id).await?;
        laravel::abort_unless(project.organization_id == org_id && project.allows_issue_type(issue_type.id), 422)?;
        let importer = match source {
            IssueCreationSource::Import(starter) | IssueCreationSource::Historical(starter) => Some(starter),
            _ => None,
        };
        if let Some(starter) = importer {
            starter.authorize(ProjectPolicy::create_issues, &project).await?;
        }
        if let Some(assignment_is_explicit) = user_assignment {
            authorize_user_creation(&params, &project, sprint_id, assignment_is_explicit).await?;
        }
        let parent = if is_subtask && (user_assignment.is_some() || automation_rule.is_some()) {
            let Some(parent_id) = params.parent_id else {
                invalid!(parent_id => "Sub-tasks must belong to a parent issue.");
            };
            Some(lock_subtask_parent(&project, parent_id).await?)
        } else {
            None
        };
        let actor = user_assignment.map(|_| &params.reporter);
        let scheme_id = project.issue_security_scheme_id;
        if let Some(sid) = scheme_id {
            let sid = sid as i64;
            // Default-level edits take an exclusive lock on the scheme.
            db::query!("SELECT id FROM issue_security_schemes WHERE id = {sid} FOR SHARE")
                .scalar::<i64>()
                .await?
                .or_abort(404)?;
        }
        let automation_actor = if let Some(rule) = &automation_rule {
            let actor = crate::host::current().authorize_automation_actor(rule, params.reporter.id, project.organization_id).await?;
            actor.authorize(ProjectPolicy::create_issues, &project).await?;
            if params.assignee_id.is_some() {
                actor.authorize(ProjectPolicy::assign_issues, &project).await?;
            }
            Some(actor)
        } else {
            None
        };
        let (parent_id, epic_id) = if let Some(parent) = &parent {
            // Scheme edits can revoke visibility while creation waits for the scheme lock.
            if let Some(actor) = &automation_actor {
                laravel::abort_unless(parent.archived_at.is_none()
                    && IssuePolicy::view(actor, parent).await? == Access::allow(), 404)?;
            }
            if let Some(actor) = actor {
                laravel::abort_unless(IssuePolicy::view(actor, parent).await? == Access::allow(), 404)?;
                check_token_inherited_epic(org_id, parent.epic_id).await?;
            }
            if matches!(source, IssueCreationSource::ChecklistSubtask { .. }) {
                params.reporter.authorize(IssuePolicy::update, parent).await?;
            }
            subtask_hierarchy(parent).await?
        } else {
            resolve_hierarchy(org_id, actor, &issue_type, params.parent_id, params.epic_id).await?
        };

        let mut effective_sprint_id = sprint_id.or_else(|| parent.as_ref().and_then(|parent| parent.sprint_id));
        if let Some(sid) = effective_sprint_id {
            let Some(sprint) = Sprint::first_where(Sprint::id.eq(sid) & Sprint::project_id.eq(project.id)).await? else {
                invalid!(sprint_id => "Invalid sprint for this project.");
            };
            if sprint.state == SprintState::Closed {
                if sprint_id.is_some() {
                    invalid!(sprint_id => "Cannot create issues in a closed sprint.");
                }
                effective_sprint_id = None;
            }
        }
        let sprint_id = effective_sprint_id;
        let (priority, team_id) = if let Some(priority) = priority {
            (priority, params.team_id)
        } else {
            let parent = parent.as_ref().or_abort(404)?;
            (Priority::find_or_fail(parent.priority_id).await?, parent.team_id)
        };
        let inherited_level = parent.as_ref().and_then(|parent| parent.security_level_id);
        if let (Some(inherited), Some(selected)) = (inherited_level, security_level_id)
            && inherited != selected
        {
            invalid!(security_level_id => "Sub-tasks must retain their parent's security level.");
        }
        let security_level_id = inherited_level.or(security_level_id);
        let resolved_security_level_id = resolve_creation_security_level(scheme_id, security_level_id).await?;
        let (valid_component_ids, mut assignee_id) = if let IssueCreationSource::Historical(starter) = source {
            if let Some(assigned) = params.assignee_id {
                starter.authorize(ProjectPolicy::assign_issues, &project).await?;
                laravel::abort_unless(PermissionService::is_eligible_automation_assignee(&project, assigned).await?, 403)?;
            }
            // Validate explicit components without importing their default assignees.
            let (ids, _) = resolve_creation_assignment(&project, &params.component_ids, params.assignee_id).await?;
            (ids, params.assignee_id)
        } else {
            resolve_creation_assignment(&project, &params.component_ids, params.assignee_id).await?
        };
        if automation_rule.is_some()
            && let Some(user_id) = assignee_id
            && !PermissionService::is_eligible_automation_assignee(&project, user_id).await?
        {
            if params.assignee_id.is_some() {
                invalid!(assignee_id => "Choose an active, assignable user for this project.");
            }
            assignee_id = None;
        }
        let assignee_display = if let Some(aid) = assignee_id {
            User::find(aid).await?.map(|u| u.name)
        } else {
            None
        };
        let (initial, reachable) = crate::services::workflow_engine::WorkflowEngine::creation_statuses(
            &project, issue_type.id, params.status_id.is_some()).await?;
        let mut sid = params.status_id.unwrap_or(initial);
        if sid != initial {
            let actor = importer.unwrap_or(&params.reporter);
            if !actor.can(ProjectPolicy::transition_issues, &project).await? {
                laravel::abort_unless(importer.is_some(),403)?;
                sid = initial;
            } else if !reachable.contains(&sid) {
                if importer.is_none() {
                    invalid!(status_id => "No ungated workflow path to this status. Create in the initial status and transition separately.");
                }
                sid = initial;
            }
        }
        let status = Status::first_where(Status::id.eq(sid) & Status::organization_id.eq(org_id)).await?.or_abort(422)?;
        let key = format!("{}-{issue_number}", project.key);
        let last_issue = Issue::query()
            .filter(Issue::project_id.eq(project.id))
            .order_by(Issue::rank.desc())
            .first()
            .await?;
        let mut initial_rank = match last_issue {
            Some(last) => lexorank::after(&last.rank),
            None => lexorank::INITIAL_RANK.to_owned(),
        };
        if lexorank::needs_rebalance(&initial_rank) {
            #[derive(db::FromRow)]
            struct IdRow {
                id: i64,
            }
            let existing_ids: Vec<i64> = db::query!(
                "SELECT id FROM issues WHERE project_id = {pid} ORDER BY rank ASC, id ASC FOR UPDATE"
            )
            .select_as::<IdRow>()
            .await?
            .into_iter()
            .map(|r| r.id)
            .collect();
            let ranks = lexorank::rebalance(existing_ids.len() + 1);
            for (existing_id, new_rank) in existing_ids.into_iter().zip(ranks.iter()) {
                db::query!("UPDATE issues SET rank = {new_rank} WHERE id = {existing_id}")
                    .update()
                    .await?;
            }
            initial_rank = ranks
                .last()
                .cloned()
                .unwrap_or_else(|| lexorank::INITIAL_RANK.to_owned());
        }

        let mut issue = create!(Issue {
            organization_id: org_id,
            project_id: params.project.id,
            issue_type_id: issue_type.id,
            status_id: status.id,
            priority_id: priority.id,
            key: &key,
            issue_number,
            summary: &summary,
            description_json: params.description_json.clone(),
            description_text: description_text.clone(),
            description_version: 1,
            assignee_id,
            team_id,
            reporter_id: params.reporter.id,
            parent_id,
            epic_id,
            sprint_id,
            rank: &initial_rank,
            story_points: params.story_points,
            original_estimate_minutes: params.original_estimate_minutes,
            remaining_estimate_minutes: params.original_estimate_minutes,
            time_spent_minutes: 0,
            start_date: params.start_date,
            due_date: params.due_date,
            security_level_id: resolved_security_level_id,
        })
        .await?;

        if !prepared_custom_fields.is_empty() {
            let old_cf = issue.custom_fields.clone();
            let next_cf =
                CustomFieldService::sync_values_in_tx(issue.id, &issue.custom_fields, &prepared_custom_fields).await?;
            issue.custom_fields = next_cf;
            CustomFieldService::record_custom_field_activities_in_tx(
                issue.id,
                actor.map(|u| u.id),
                ActivityAction::Created,
                &old_cf,
                &prepared_custom_fields,
            )
            .await?;
        }

        if !params.labels.is_empty() {
            let normalized_labels = crate::services::quick_actions::normalize_scoped_labels(params.labels.clone());
            let mut label_ids = Vec::new();
            for name in &normalized_labels {
                let label = match Label::first_where(Label::organization_id.eq(org_id) & Label::name.eq(name)).await? {
                    Some(existing) => existing,
                    None => {
                        create!(Label {
                            organization_id: org_id,
                            name,
                            color: Some("#0C66E4"),
                        })
                        .await?
                    }
                };
                label_ids.push(label.id);
            }
            if !label_ids.is_empty() {
                issue.labels().sync(&label_ids).await?;
            }
        }

        if !valid_component_ids.is_empty() {
            issue.components().sync(&valid_component_ids).await?;
        }
        if !valid_fix_version_ids.is_empty() {
            issue.fix_versions().sync(&valid_fix_version_ids).await?;
        }
        if !valid_affects_version_ids.is_empty() {
            issue.affects_versions().sync(&valid_affects_version_ids).await?;
        }

        if !matches!(source, IssueCreationSource::Historical(_)) {
        // Auto-watch reporter, assignee, and mentioned users (only if they can view the issue)
        IssueWatcher::watch(issue.id, params.reporter.id).await?;
        if let Some(aid) = assignee_id {
            IssueWatcher::watch(issue.id, aid).await?;
        }
        for &uid in &mentioned_user_ids {
            if let Some(candidate) = User::find(uid).await?
                && IssuePolicy::view(&candidate, &issue).await? == Access::allow()
            {
                IssueWatcher::watch(issue.id, uid).await?;
            }
        }

        }

        let now = laravel::now();
        // Main created activity
        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(params.reporter.id),
            action: ActivityAction::Created,
            new_display: Some(format!("{} created", issue.key)),
            created_at: &now,
        })
        .await?;

        // Creation baseline rows for CQL WAS / CHANGED queries
        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(params.reporter.id),
            action: ActivityAction::Created,
            field_name: Some("status_id"),
            old_value: None,
            new_value: Some(json!(status.id)),
            old_display: None,
            new_display: Some(status.name.clone()),
            created_at: &now,
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(params.reporter.id),
            action: ActivityAction::Created,
            field_name: Some("priority_id"),
            old_value: None,
            new_value: Some(json!(priority.id)),
            old_display: None,
            new_display: Some(priority.name.clone()),
            created_at: &now,
        })
        .await?;

        let assignment = create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(params.reporter.id),
            action: ActivityAction::Created,
            field_name: Some("assignee_id"),
            old_value: None,
            new_value: assignee_id.map(|id| json!(id)),
            old_display: None,
            new_display: assignee_display.clone(),
            created_at: &now,
        })
        .await?;

        if matches!(source, IssueCreationSource::User { assignment_is_explicit: true } | IssueCreationSource::UserSubtask)
            && params.automation_depth == 0
            && params.assignee_id == assignee_id
            && let Some(assignee) = assignee_id
        {
            crate::host::current()
                .record_human_assignment(&assignment, &params.reporter, assignee)
                .await?;
        }
        if !matches!(source, IssueCreationSource::Historical(_)) {
            crate::host::current().enqueue_agent_delivery(&assignment).await?;
        }

        create!(IssueStatusHistory {
            issue_id: issue.id,
            from_status_id: None,
            to_status_id: status.id,
            entered_at: &now,
        })
        .await?;

        if let Some(sid) = sprint_id {
            create!(SprintEvent {
                sprint_id: sid,
                issue_id: issue.id,
                event_type: SprintEventType::Added,
                story_points: issue.story_points,
                occurred_at: &now,
            })
            .await?;
        }

        if let Some(pid) = issue.parent_id {
            crate::actions::issues::hierarchy::recalculate_ancestor_rollups(Some(pid)).await?;
        }

        let computed_cf = crate::services::formula_engine::recalculate_issue_computed_fields(&issue).await?;
        issue.custom_fields = computed_cf;
        if let Some(pid) = issue.parent_id
            && let Some(parent_issue) = Issue::find(pid).await?
        {
            let _ = crate::services::formula_engine::recalculate_issue_computed_fields(&parent_issue).await?;
        }

        // Auto-apply matching checklist templates for this organization / project / issue type
        let auto_templates = crate::models::ChecklistTemplate::query()
            .filter(
                crate::models::ChecklistTemplate::organization_id.eq(org_id)
                    & crate::models::ChecklistTemplate::auto_apply.eq(true),
            )
            .order_by(crate::models::ChecklistTemplate::id.asc())
            .get()
            .await?;
        let mut checklist_pos = 0_i32;
        for tpl in auto_templates {
            let proj_ok = tpl.project_id.is_none_or(|pid| pid == issue.project_id);
            let type_ok = tpl.issue_type_id.is_none_or(|tid| tid == issue.issue_type_id);
            if !proj_ok || !type_ok {
                continue;
            }
            if let Some(arr) = tpl.items.as_array() {
                for entry in arr {
                    let title = entry
                        .as_str()
                        .or_else(|| entry.get("title").and_then(Value::as_str))
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if let Some(t) = title {
                        create!(crate::models::IssueChecklistItem {
                            issue_id: issue.id,
                            title: t,
                            is_completed: false,
                            position: checklist_pos,
                            assignee_id: entry.get("assignee_id").and_then(Value::as_u64),
                            created_by: actor.map(|u| u.id),
                        })
                        .await?;
                        checklist_pos += 1;
                    }
                }
            }
        }

        Ok(issue)
    })
    .await?;

    if matches!(source, IssueCreationSource::Historical(_)) {
        laravel::abort_unless(params.status_id.is_none_or(|id| id == issue.status_id), 409)?;
        return Ok(issue);
    }

    let created = IssueCreated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        summary: issue.summary.clone(),
        actor_id: params.reporter.id,
        mentioned_user_ids,
        mentioned_team_ids,
        automation_depth: params.automation_depth,
    };
    let rollup_issue = issue.clone();
    let event_provenance = provenance::current();
    db::after_commit(async move || {
        provenance::with_provenance(
            event_provenance.actor_type,
            Some(event_provenance.correlation_id),
            event_provenance.origin_rule_id,
            async {
                let _ = broadcast::event(created).to_others().await;
            },
        )
        .await;
        if let Err(error) = crate::host::current()
            .recalculate_goal_rollups_for_issue(&rollup_issue)
            .await
        {
            tracing::warn!(issue_id = rollup_issue.id, %error, "Could not recalculate goals after issue creation");
        }
        Ok(())
    })
    .await?;

    Ok(issue)
}

async fn resolve_creation_assignment(
    project: &Project,
    component_ids: &[u64],
    explicit_assignee: Option<u64>,
) -> laravel::Result<(Vec<u64>, Option<u64>)> {
    let mut seen = HashSet::new();
    let component_ids: Vec<_> = component_ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    let components = if component_ids.is_empty() {
        Vec::new()
    } else {
        Component::query()
            .filter(Component::project_id.eq(project.id) & Component::id.is_in(&component_ids))
            .order_by(Component::id.asc())
            .shared_lock()
            .get()
            .await?
    };
    if components.len() != component_ids.len() {
        invalid!(component_ids => "One or more components do not belong to this project.");
    }
    if explicit_assignee.is_some() {
        return Ok((component_ids, explicit_assignee));
    }

    let lead_ids: Vec<u64> = components
        .iter()
        .filter(|component| component.default_assignee_type == "component_lead")
        .filter_map(|component| component.lead_id)
        .collect();
    let member_leads: HashSet<u64> = if lead_ids.is_empty() {
        HashSet::new()
    } else {
        OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(project.organization_id)
                    & OrganizationMember::user_id.is_in(&lead_ids),
            )
            .pluck(OrganizationMember::user_id)
            .await?
            .into_iter()
            .collect()
    };
    let mut force_unassigned = false;
    let mut use_project_lead = project.default_assignee == DefaultAssignee::ProjectLead;
    for id in &component_ids {
        let component = &components[components
            .binary_search_by_key(id, |component| component.id)
            .expect("component was locked")];
        match component.default_assignee_type.as_str() {
            "component_lead" => {
                if let Some(lead_id) = component.lead_id
                    && member_leads.contains(&lead_id)
                {
                    return Ok((component_ids, Some(lead_id)));
                }
            }
            "unassigned" => force_unassigned = true,
            "project_lead" => use_project_lead = true,
            _ => {}
        }
    }
    let assignee = if use_project_lead && !force_unassigned {
        project.lead_id
    } else {
        None
    };
    Ok((component_ids, assignee))
}

async fn resolve_creation_security_level(
    scheme_id: Option<u64>,
    level_id: Option<u64>,
) -> laravel::Result<Option<u64>> {
    match (scheme_id, level_id) {
        (Some(scheme_id), Some(lid)) => {
            let valid = IssueSecurityLevel::query()
                .filter(IssueSecurityLevel::id.eq(lid) & IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id))
                .exists()
                .await?;
            if !valid {
                invalid!(security_level_id => "Security level does not belong to this project's security scheme.");
            }
            Ok(Some(lid))
        }
        (Some(scheme_id), None) => Ok(IssueSecurityLevel::first_where(
            IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id) & IssueSecurityLevel::is_default.eq(true),
        )
        .await?
        .map(|level| level.id)),
        (None, Some(_)) => {
            invalid!(security_level_id => "Project has no issue security scheme configured.");
        }
        (None, None) => Ok(None),
    }
}

pub async fn resolve_hierarchy(
    org_id: u64,
    actor: Option<&User>,
    issue_type: &IssueType,
    parent_id: Option<u64>,
    epic_id: Option<u64>,
) -> laravel::Result<(Option<u64>, Option<u64>)> {
    if issue_type.is_subtask || issue_type.hierarchy_level == 0 {
        let Some(pid) = parent_id else {
            invalid!(parent_id => "Sub-tasks must belong to a parent issue.");
        };
        let Some(parent) = Issue::first_where(Issue::id.eq(pid) & Issue::organization_id.eq(org_id)).await? else {
            invalid!(parent_id => "Parent issue not found in this organization.");
        };
        crate::actions::issues::hierarchy::check_new_child_depth(parent.id, org_id).await?;
        return subtask_hierarchy(&parent).await;
    }

    // N-level work item hierarchy (levels 1..=7):
    // For standard level-1 items (Story/Task/Bug), prefer explicit `epic_id` over stale `parent_id`
    // so workflow/board transitions moving an issue between Epics always update both fields.
    let target_parent = if issue_type.hierarchy_level == 1 {
        epic_id.or(parent_id)
    } else {
        parent_id.or(epic_id)
    };
    if let Some(pid) = target_parent {
        let parent = if let Some(actor) = actor {
            lock_visible_epic(org_id, actor, pid).await?
        } else {
            let Some(parent) = Issue::first_where(Issue::id.eq(pid) & Issue::organization_id.eq(org_id)).await? else {
                invalid!(epic_id => "Parent issue not found in this organization.");
            };
            parent
        };
        let parent_type = IssueType::find(parent.issue_type_id).await?;
        let parent_level = parent_type.as_ref().map_or(0, |t| t.hierarchy_level);
        if parent_level <= issue_type.hierarchy_level {
            if issue_type.hierarchy_level == 1 {
                invalid!(epic_id => "Target parent/epic must be a higher hierarchy level.");
            }
            invalid!(parent_id => "Target parent must be at a strictly higher hierarchy level.");
        }
        crate::actions::issues::hierarchy::check_new_child_depth(parent.id, org_id).await?;
        let resolved_epic_id = if issue_type.hierarchy_level == 1 && parent_level >= 2 {
            Some(parent.id)
        } else {
            None
        };
        return Ok((Some(parent.id), resolved_epic_id));
    }

    Ok((None, None))
}

async fn lock_visible_epic(org_id: u64, actor: &User, epic_id: u64) -> laravel::Result<Issue> {
    let id = epic_id as i64;
    let org = org_id as i64;
    // An epic can be in another project whose writer is already waiting on our issue.
    let epic = db::query!(
        "SELECT * FROM issues WHERE id = {id} AND organization_id = {org} AND deleted_at IS NULL FOR SHARE SKIP LOCKED"
    )
    .select_one_as::<Issue>()
    .await?;
    if let Some(epic) = epic {
        check_token_epic_project(epic.project_id)?;
        laravel::abort_unless(IssuePolicy::view(actor, &epic).await? == Access::allow(), 404)?;
        return Ok(epic);
    }
    let Some(current) = Issue::first_where(Issue::id.eq(epic_id) & Issue::organization_id.eq(org_id)).await? else {
        invalid!(epic_id => "Epic not found in this organization.");
    };
    check_token_epic_project(current.project_id)?;
    laravel::abort_unless(IssuePolicy::view(actor, &current).await? == Access::allow(), 404)?;
    Err(laravel::abort_with(
        409,
        "Epic changed or is being edited. Refresh and retry.",
    ))
}

pub async fn lock_visible_subtask_parent(project: &Project, actor: &User, parent_id: u64) -> laravel::Result<Issue> {
    let parent = lock_subtask_parent(project, parent_id).await?;
    laravel::abort_unless(IssuePolicy::view(actor, &parent).await? == Access::allow(), 404)?;
    Ok(parent)
}

async fn lock_subtask_parent(project: &Project, parent_id: u64) -> laravel::Result<Issue> {
    let pid = project.id as i64;
    let parent_id = parent_id as i64;
    let parent = db::query!(
        "SELECT * FROM issues WHERE id = {parent_id} AND project_id = {pid} AND deleted_at IS NULL FOR SHARE"
    )
    .select_one_as::<Issue>()
    .await?
    .or_abort(404)?;
    laravel::abort_unless(parent.organization_id == project.organization_id, 404)?;
    Ok(parent)
}

pub async fn resolve_user_subtask_hierarchy(
    project: &Project,
    issue: &Issue,
    actor: &User,
    parent_id: Option<u64>,
    security_level_id: Option<u64>,
) -> laravel::Result<(Option<u64>, Option<u64>)> {
    let Some(parent_id) = parent_id else {
        invalid!(parent_id => "Sub-tasks must belong to a parent issue.");
    };
    if parent_id == issue.id {
        invalid!(parent_id => "An issue cannot be its own parent.");
    }
    let parent = lock_visible_subtask_parent(project, actor, parent_id).await?;
    let hierarchy = subtask_hierarchy(&parent).await?;
    check_token_inherited_epic(project.organization_id, hierarchy.1).await?;
    if parent.security_level_id.is_some() && parent.security_level_id != security_level_id {
        invalid!(security_level_id => "Sub-tasks must retain their parent's security level.");
    }
    Ok(hierarchy)
}

pub async fn refresh_restored_subtask_hierarchy(
    issue: &mut Issue,
    project: &Project,
    actor: &User,
) -> laravel::Result<bool> {
    let issue_type = IssueType::find_or_fail(issue.issue_type_id).await?;
    if !issue_type.is_subtask && issue_type.hierarchy_level != 0 {
        return Ok(false);
    }
    let (parent_id, epic_id) =
        resolve_user_subtask_hierarchy(project, issue, actor, issue.parent_id, issue.security_level_id).await?;
    if let Some(epic_id) = epic_id {
        lock_visible_epic(project.organization_id, actor, epic_id).await?;
    }
    if (parent_id, epic_id) == (issue.parent_id, issue.epic_id) {
        return Ok(false);
    }
    update!(issue { parent_id, epic_id }).await?;
    Ok(true)
}

async fn subtask_hierarchy(parent: &Issue) -> laravel::Result<(Option<u64>, Option<u64>)> {
    let parent_type = IssueType::find_or_fail(parent.issue_type_id).await?;
    if parent_type.is_subtask || parent_type.hierarchy_level == 0 {
        invalid!(parent_id => "A sub-task cannot be the parent of another sub-task.");
    }
    Ok((Some(parent.id), parent.epic_id))
}

pub async fn lock_issue_write_project(project_id: u64) -> laravel::Result<Project> {
    // Serialize writes that can lock multiple issues in different roles (parent, child, sprint member).
    let pid = project_id as i64;
    db::query!("SELECT * FROM projects WHERE id = {pid} FOR NO KEY UPDATE")
        .select_one_as::<Project>()
        .await?
        .or_abort(404)
}

pub async fn resolve_mentioned_targets(
    org_id: u64,
    mentions: &tiptap::ExtractedMentions,
) -> laravel::Result<(Vec<u64>, Vec<u64>)> {
    let mut user_ids = Vec::new();
    if !mentions.user_ids.is_empty() {
        user_ids = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.is_in(&mentions.user_ids),
            )
            .pluck(OrganizationMember::user_id)
            .await?;
    }

    let mut team_ids = Vec::new();
    if !mentions.team_ids.is_empty() {
        let valid_teams = Team::query()
            .filter(Team::organization_id.eq(org_id) & Team::id.is_in(&mentions.team_ids))
            .pluck(Team::id)
            .await?;
        team_ids.extend(valid_teams);
    }
    if !mentions.team_handles.is_empty() {
        let by_handle = Team::query()
            .filter(Team::organization_id.eq(org_id) & Team::handle.is_in(&mentions.team_handles))
            .pluck(Team::id)
            .await?;
        for tid in by_handle {
            if !team_ids.contains(&tid) {
                team_ids.push(tid);
            }
        }
    }

    if !team_ids.is_empty() {
        let team_member_ids = TeamMember::query()
            .filter(TeamMember::team_id.is_in(&team_ids))
            .pluck(TeamMember::user_id)
            .await?;
        for uid in team_member_ids {
            if !user_ids.contains(&uid) {
                user_ids.push(uid);
            }
        }
    }

    Ok((user_ids, team_ids))
}
