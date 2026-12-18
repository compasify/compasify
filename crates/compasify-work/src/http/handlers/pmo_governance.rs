use std::collections::HashMap;

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use laravel::validation::Sometimes;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    ApprovalDecision, ApprovalRequest, ApprovalStage, Dashboard, DashboardGadget, DashboardPolicy, Issue, IssueType,
    MeetingAgendaItem, OrganizationMember, Priority, Project, ProjectLifecycleStage, ProjectMeeting, ProjectPolicy,
    RaidItem, Status, User, UserSummary,
};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;
use crate::services::tiptap;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreLifecycleStageInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[serde(default)]
    pub stage_order: i32,
    #[serde(default)]
    pub is_gate: bool,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub owner_id: Option<u64>,
    #[validate(max_length(2000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateLifecycleStageInput {
    pub status: Sometimes<String>,      // not_started | in_progress | completed | blocked
    pub gate_status: Sometimes<String>, // pending | go | no_go
    pub notes: Sometimes<Option<String>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreRaidItemInput {
    #[validate(required, max_length(24))]
    pub kind: String, // risk | assumption | issue | dependency
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(max_length(4000))]
    pub description: Option<String>,
    #[serde(default = "default_three")]
    pub probability: i32,
    #[serde(default = "default_three")]
    pub impact: i32,
    #[validate(max_length(2000))]
    pub mitigation_plan: Option<String>,
    #[validate(max_length(2000))]
    pub contingency_plan: Option<String>,
    pub owner_id: Option<u64>,
    pub linked_issue_id: Option<u64>,
    pub due_date: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateRaidItemInput {
    pub probability: Sometimes<i32>,
    pub impact: Sometimes<i32>,
    pub status: Sometimes<String>,
    pub mitigation_plan: Sometimes<Option<String>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreMeetingInput {
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(max_length(80))]
    pub series_key: Option<String>,
    pub scheduled_at: Option<Timestamp>,
    #[serde(default = "default_thirty")]
    pub duration_minutes: i32,
    #[validate(max_length(500))]
    pub location_url: Option<String>,
    #[validate(max_length(4000))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreAgendaItemInput {
    #[validate(required, max_length(240))]
    pub title: String,
    #[serde(default = "default_ten")]
    pub duration_minutes: i32,
    #[validate(max_length(24))]
    pub item_kind: Option<String>, // topic | decision | action_item | backlog
    #[validate(max_length(4000))]
    pub notes: Option<String>,
    pub linked_issue_id: Option<u64>,
    pub linked_page_id: Option<u64>,
    pub assignee_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CarryoverMeetingInput {
    pub target_meeting_id: u64,
}

#[laravel::input]
pub struct GadgetGridPosition {
    pub gadget_id: u64,
    pub grid_x: i32,
    pub grid_y: i32,
    pub grid_w: i32,
    pub grid_h: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDashboardGridInput {
    #[validate(required, max_length(16))]
    pub grid_mode: String, // columns | freeform
    #[serde(default)]
    pub items: Vec<GadgetGridPosition>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PivotReportInput {
    pub project_id: Option<u64>,
    #[validate(required, max_length(32))]
    pub x_field: String, // status | priority | issue_type | assignee
    #[validate(max_length(32))]
    pub y_field: Option<String>,
    #[validate(max_length(24))]
    pub aggregation: Option<String>, // count | story_points | time_spent_minutes
}

fn default_three() -> i32 {
    3
}
fn default_thirty() -> i32 {
    30
}
fn default_ten() -> i32 {
    10
}

fn parse_opt_date(raw: Option<&str>) -> laravel::Result<Option<Date>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s
            .parse::<Date>()
            .map(Some)
            .map_err(|_| laravel::abort_with(422, "Invalid date format (expected YYYY-MM-DD).")),
        None => Ok(None),
    }
}

#[derive(db::FromRow)]
struct StageDwellRow {
    status_id: i64,
    avg_seconds: Option<f64>,
    transitions: i64,
}

#[derive(db::FromRow)]
struct DeployStatsRow {
    total_deploys: i64,
    failed_deploys: i64,
}

#[derive(db::FromRow)]
struct IncidentMttrRow {
    resolved_count: i64,
    avg_mttr_seconds: Option<f64>,
}

#[derive(db::FromRow)]
struct LeadTimeRow {
    avg_lead_seconds: Option<f64>,
}

/// Computes VSA stage dwell times + DORA 4 Metrics (Deployment Frequency, Lead Time for Changes,
/// Change Failure Rate, MTTR) directly from existing IssueStatusHistory, dev_deployments,
/// issue_dev_links, and alert_incidents tables.
async fn compute_vsa_dora(project: &Project) -> laravel::Result<Value> {
    let pid = project.id as i64;
    let statuses = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .get()
        .await?;
    let status_names: HashMap<u64, &str> = statuses.iter().map(|s| (s.id, s.name.as_str())).collect();

    let stage_rows: Vec<StageDwellRow> = db::query!(
        "SELECT h.to_status_id AS status_id,
                AVG(COALESCE(h.duration_seconds, 0))::double precision AS avg_seconds,
                COUNT(*)::bigint AS transitions
         FROM issue_status_history h
         INNER JOIN issues i ON i.id = h.issue_id
         WHERE i.project_id = {pid} AND i.deleted_at IS NULL
         GROUP BY h.to_status_id"
    )
    .select_as()
    .await
    .unwrap_or_default();

    let vsa_stages: Vec<Value> = stage_rows
        .into_iter()
        .map(|r| {
            let secs = r.avg_seconds.unwrap_or(0.0);
            json!({
                "status_id": r.status_id,
                "status_name": status_names.get(&(r.status_id as u64)).copied().unwrap_or("Unknown"),
                "avg_hours": ((secs / 3600.0) * 100.0).round() / 100.0,
                "transitions": r.transitions,
            })
        })
        .collect();

    let deploy_row: Option<DeployStatsRow> = db::query!(
        "SELECT COUNT(*)::bigint AS total_deploys,
                COUNT(*) FILTER (WHERE LOWER(status) IN ('failed', 'failure', 'error', 'rolled_back'))::bigint AS failed_deploys
         FROM dev_deployments
         WHERE project_id = {pid}
           AND occurred_at >= clock_timestamp() - interval '30 days'"
    )
    .select_as()
    .await
    .ok()
    .and_then(|v| v.into_iter().next());

    let total_deploys = deploy_row.as_ref().map(|r| r.total_deploys).unwrap_or(0);
    let failed_deploys = deploy_row.as_ref().map(|r| r.failed_deploys).unwrap_or(0);
    let deployment_frequency_per_day = ((total_deploys as f64 / 30.0) * 100.0).round() / 100.0;
    let change_failure_rate_pct = if total_deploys > 0 {
        (((failed_deploys as f64 * 100.0) / total_deploys as f64) * 10.0).round() / 10.0
    } else {
        0.0
    };

    let lead_row: Option<LeadTimeRow> = db::query!(
        "SELECT AVG(EXTRACT(EPOCH FROM (d.occurred_at - l.occurred_at)))::double precision AS avg_lead_seconds
         FROM dev_deployments d
         INNER JOIN issue_dev_links l ON l.issue_id = d.issue_id
         WHERE d.project_id = {pid}
           AND d.occurred_at >= l.occurred_at"
    )
    .select_as()
    .await
    .ok()
    .and_then(|v| v.into_iter().next());
    let lead_time_hours = ((lead_row.and_then(|r| r.avg_lead_seconds).unwrap_or(0.0) / 3600.0) * 100.0).round() / 100.0;

    let mttr_row: Option<IncidentMttrRow> = db::query!(
        "SELECT COUNT(*)::bigint AS resolved_count,
                AVG(EXTRACT(EPOCH FROM (resolved_at - first_seen_at)))::double precision AS avg_mttr_seconds
         FROM alert_incidents
         WHERE project_id = {pid} AND resolved_at IS NOT NULL"
    )
    .select_as()
    .await
    .ok()
    .and_then(|v| v.into_iter().next());
    let mttr_hours =
        ((mttr_row.as_ref().and_then(|r| r.avg_mttr_seconds).unwrap_or(0.0) / 3600.0) * 100.0).round() / 100.0;

    let issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null() & Issue::resolved_at.is_not_null())
        .get()
        .await?;
    let avg_issue_lead_hours = if issues.is_empty() {
        0.0
    } else {
        let total_secs: i64 = issues
            .iter()
            .filter_map(|i| {
                i.resolved_at
                    .map(|res| (res.as_second() - i.created_at.as_second()).max(0))
            })
            .sum();
        (((total_secs as f64 / issues.len() as f64) / 3600.0) * 100.0).round() / 100.0
    };

    Ok(json!({
        "vsa": {
            "avg_issue_lead_time_hours": avg_issue_lead_hours,
            "stages": vsa_stages,
        },
        "dora": {
            "window_days": 30,
            "deployments_count": total_deploys,
            "failed_deployments_count": failed_deploys,
            "deployment_frequency_per_day": deployment_frequency_per_day,
            "lead_time_for_changes_hours": lead_time_hours,
            "change_failure_rate_pct": change_failure_rate_pct,
            "mttr_hours": mttr_hours,
            "resolved_incidents_count": mttr_row.map(|r| r.resolved_count).unwrap_or(0),
        }
    }))
}

/// Unified PMO Governance & Engineering Analytics Hub for a Project.
pub async fn show_governance(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let lifecycles = ProjectLifecycleStage::query()
        .filter(ProjectLifecycleStage::project_id.eq(project.id))
        .order_by(ProjectLifecycleStage::stage_order.asc())
        .get()
        .await?;

    let raid = RaidItem::query()
        .filter(RaidItem::project_id.eq(project.id))
        .order_by(RaidItem::risk_score.desc())
        .get()
        .await?;

    let meetings = ProjectMeeting::query()
        .filter(ProjectMeeting::project_id.eq(project.id))
        .order_by(ProjectMeeting::scheduled_at.desc())
        .get()
        .await?;

    let mut meeting_dtos = Vec::new();
    for m in meetings {
        let items = MeetingAgendaItem::query()
            .filter(MeetingAgendaItem::meeting_id.eq(m.id))
            .order_by(MeetingAgendaItem::position.asc())
            .get()
            .await?;
        meeting_dtos.push(json!({ "meeting": m, "agenda_items": items }));
    }

    let vsa_dora = compute_vsa_dora(&project).await?;

    let payload = json!({
        "lifecycles": lifecycles,
        "raid": raid,
        "meetings": meeting_dtos,
        "vsa_dora": vsa_dora,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }

    let can_edit = user.can(ProjectPolicy::edit_issues, &project).await?;
    let can_admin = user.can(ProjectPolicy::administer, &project).await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let members: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let approval_requests = ApprovalRequest::query()
        .filter(ApprovalRequest::project_id.eq(project.id))
        .order_by(ApprovalRequest::id.desc())
        .limit(50)
        .get()
        .await?;
    let mut approvals = Vec::with_capacity(approval_requests.len());
    for r in approval_requests {
        let stages = ApprovalStage::query()
            .filter(ApprovalStage::approval_request_id.eq(r.id))
            .order_by(ApprovalStage::stage_order.asc())
            .get()
            .await?;
        let mut stage_dtos = Vec::with_capacity(stages.len());
        for s in stages {
            let decisions = ApprovalDecision::query()
                .filter(ApprovalDecision::approval_stage_id.eq(s.id))
                .order_by(ApprovalDecision::id.asc())
                .get()
                .await?;
            stage_dtos.push(json!({ "stage": s, "decisions": decisions }));
        }
        approvals.push(json!({ "request": r, "stages": stage_dtos }));
    }

    Ok(inertia::render(
        "Projects/Governance",
        props! {
            "project" => project,
            "governance" => payload,
            "canEdit" => can_edit,
            "canAdminister" => can_admin,
            "members" => members,
            "approvals" => approvals,
        },
    )
    .into_response())
}

pub async fn store_lifecycle_stage(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreLifecycleStageInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let stage = create!(ProjectLifecycleStage {
        organization_id: project.organization_id,
        project_id: project.id,
        name: input.name.trim(),
        stage_order: input.stage_order,
        is_gate: input.is_gate,
        status: "not_started",
        gate_status: "pending",
        start_date: parse_opt_date(input.start_date.as_deref())?,
        end_date: parse_opt_date(input.end_date.as_deref())?,
        owner_id: input.owner_id.or(Some(user.id)),
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    })
    .await?;

    Ok(Created(json!({ "stage": stage })))
}

pub async fn update_lifecycle_stage(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut stage: ProjectLifecycleStage,
    Valid(input): Valid<UpdateLifecycleStageInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    laravel::abort_unless(stage.project_id == project.id, 404)?;

    if let Sometimes::Present(st) = input.status {
        let valid = match st.as_str() {
            "in_progress" => "in_progress",
            "completed" => "completed",
            "blocked" => "blocked",
            _ => "not_started",
        };
        update!(stage { status: valid }).await?;
    }
    if let Sometimes::Present(gs) = input.gate_status {
        let valid = match gs.as_str() {
            "go" => "go",
            "no_go" => "no_go",
            _ => "pending",
        };
        update!(stage { gate_status: valid }).await?;
    }
    if let Sometimes::Present(notes) = input.notes {
        update!(stage { notes }).await?;
    }

    Ok(Json(json!({ "stage": stage })))
}

pub async fn store_raid_item(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreRaidItemInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let kind = match input.kind.as_str() {
        "assumption" => "assumption",
        "issue" => "issue",
        "dependency" => "dependency",
        _ => "risk",
    };
    let p = input.probability.clamp(1, 5);
    let i = input.impact.clamp(1, 5);
    let item = create!(RaidItem {
        organization_id: project.organization_id,
        project_id: project.id,
        kind,
        title: input.title.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        probability: p,
        impact: i,
        risk_score: p * i,
        status: "open",
        mitigation_plan: input
            .mitigation_plan
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        contingency_plan: input
            .contingency_plan
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        owner_id: input.owner_id.or(Some(user.id)),
        linked_issue_id: input.linked_issue_id,
        due_date: parse_opt_date(input.due_date.as_deref())?,
    })
    .await?;

    Ok(Created(json!({ "raid_item": item })))
}

pub async fn update_raid_item(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut item: RaidItem,
    Valid(input): Valid<UpdateRaidItemInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(item.project_id == project.id, 404)?;

    let mut p = item.probability;
    let mut i = item.impact;
    if let Sometimes::Present(prob) = input.probability {
        p = prob.clamp(1, 5);
    }
    if let Sometimes::Present(imp) = input.impact {
        i = imp.clamp(1, 5);
    }
    update!(item {
        probability: p,
        impact: i,
        risk_score: p * i,
    })
    .await?;

    if let Sometimes::Present(st) = input.status {
        let valid = match st.as_str() {
            "mitigating" => "mitigating",
            "accepted" => "accepted",
            "closed" => "closed",
            _ => "open",
        };
        update!(item { status: valid }).await?;
    }
    if let Sometimes::Present(plan) = input.mitigation_plan {
        update!(item { mitigation_plan: plan }).await?;
    }

    Ok(Json(json!({ "raid_item": item })))
}

pub async fn store_meeting(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreMeetingInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let meeting = create!(ProjectMeeting {
        organization_id: project.organization_id,
        project_id: project.id,
        title: input.title.trim(),
        series_key: input.series_key.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        scheduled_at: input.scheduled_at.unwrap_or_else(|| laravel::now().into()),
        duration_minutes: input.duration_minutes.clamp(5, 480),
        status: "planned",
        location_url: input.location_url.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "meeting": meeting })))
}

pub async fn store_agenda_item(
    Authenticated(user): Authenticated<User>,
    project: Project,
    meeting: ProjectMeeting,
    Valid(input): Valid<StoreAgendaItemInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(meeting.project_id == project.id, 404)?;

    let existing_count = MeetingAgendaItem::query()
        .filter(MeetingAgendaItem::meeting_id.eq(meeting.id))
        .get()
        .await?
        .len() as i32;

    let item_kind = match input.item_kind.as_deref() {
        Some("decision") => "decision",
        Some("action_item") => "action_item",
        Some("backlog") => "backlog",
        _ => "topic",
    };

    let item = create!(MeetingAgendaItem {
        meeting_id: meeting.id,
        position: existing_count + 1,
        title: input.title.trim(),
        duration_minutes: input.duration_minutes.clamp(1, 240),
        item_kind,
        notes: input.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        linked_issue_id: input.linked_issue_id,
        linked_page_id: input.linked_page_id,
        assignee_id: input.assignee_id,
        is_completed: false,
    })
    .await?;

    Ok(Created(json!({ "agenda_item": item })))
}

/// Series Backlog Carryover: copies uncompleted `backlog` / `topic` items from `meeting` into `target_meeting_id`.
pub async fn carryover_meeting_backlog(
    Authenticated(user): Authenticated<User>,
    project: Project,
    meeting: ProjectMeeting,
    Valid(input): Valid<CarryoverMeetingInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let target = ProjectMeeting::find_or_fail(input.target_meeting_id).await?;
    laravel::abort_unless(meeting.project_id == project.id && target.project_id == project.id, 404)?;

    let open_items = MeetingAgendaItem::query()
        .filter(MeetingAgendaItem::meeting_id.eq(meeting.id) & MeetingAgendaItem::is_completed.eq(false))
        .order_by(MeetingAgendaItem::position.asc())
        .get()
        .await?;

    let mut carried = Vec::new();
    for (idx, src) in open_items.into_iter().enumerate() {
        let cloned = create!(MeetingAgendaItem {
            meeting_id: target.id,
            position: (idx + 1) as i32,
            title: &src.title,
            duration_minutes: src.duration_minutes,
            item_kind: &src.item_kind,
            notes: src.notes.as_deref(),
            linked_issue_id: src.linked_issue_id,
            linked_page_id: src.linked_page_id,
            assignee_id: src.assignee_id,
            is_completed: false,
            carried_over_from_id: Some(src.id),
        })
        .await?;
        carried.push(cloned);
    }

    Ok(Json(json!({
        "carried_count": carried.len(),
        "carried_items": carried,
    })))
}

/// 1-click Meeting Action Item -> Issue with backlink (`linked_issue_id`).
pub async fn convert_agenda_to_issue(
    Authenticated(user): Authenticated<User>,
    mut item: MeetingAgendaItem,
) -> laravel::Result<Created<Value>> {
    let meeting = ProjectMeeting::find_or_fail(item.meeting_id).await?;
    let project = Project::find_or_fail(meeting.project_id).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;

    if let Some(eid) = item.linked_issue_id
        && let Some(existing) = Issue::find(eid).await?
    {
        return Ok(Created(json!({ "issue": existing, "agenda_item": item })));
    }

    let issue_type = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::is_subtask.eq(false))
        .order_by(IssueType::id.asc())
        .first()
        .await?
        .or_abort(422)?;

    let desc = format!(
        "Action item from meeting '{}': {}",
        meeting.title,
        item.notes.as_deref().unwrap_or(&item.title)
    );
    let issue = create_issue(CreateIssueParams {
        project,
        reporter: user,
        issue_type_id: issue_type.id,
        status_id: None,
        priority_id: None,
        summary: item.title.clone(),
        description_json: Some(tiptap::plain_text_to_doc(&desc)),
        assignee_id: item.assignee_id,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    update!(item {
        linked_issue_id: Some(issue.id),
    })
    .await?;

    Ok(Created(json!({
        "issue": issue,
        "agenda_item": item,
    })))
}

pub async fn show_vsa_dora(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    Ok(Json(compute_vsa_dora(&project).await?))
}

/// Freeform Dashboard drag-and-resize grid layout persistence.
pub async fn update_dashboard_grid(
    Authenticated(user): Authenticated<User>,
    mut dashboard: Dashboard,
    Valid(input): Valid<UpdateDashboardGridInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(DashboardPolicy::update, &dashboard).await?;
    let mode = if input.grid_mode == "freeform" {
        "freeform"
    } else {
        "columns"
    };
    update!(dashboard { grid_mode: mode }).await?;

    let mut updated_gadgets = Vec::new();
    for pos in input.items {
        if let Some(mut g) = DashboardGadget::first_where(
            DashboardGadget::id.eq(pos.gadget_id) & DashboardGadget::dashboard_id.eq(dashboard.id),
        )
        .await?
        {
            update!(g {
                grid_x: pos.grid_x.clamp(0, 12),
                grid_y: pos.grid_y.max(0),
                grid_w: pos.grid_w.clamp(1, 12),
                grid_h: pos.grid_h.clamp(1, 24),
            })
            .await?;
            updated_gadgets.push(g);
        }
    }

    Ok(Json(json!({
        "dashboard": dashboard,
        "gadgets": updated_gadgets,
    })))
}

/// Custom Pivot Report Builder (X-axis × optional Y-axis with count / story_points / time_spent_minutes).
pub async fn build_pivot_report(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<PivotReportInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let raw_issues = if let Some(pid) = input.project_id {
        let project = Project::find_or_fail(pid).await?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        Issue::query()
            .filter(Issue::project_id.eq(pid) & Issue::deleted_at.is_null() & Issue::archived_at.is_null())
            .get()
            .await?
    } else {
        let browsable_ids: Vec<u64> = PermissionService::browsable_projects(&user, org.id)
            .await?
            .into_iter()
            .map(|p| p.id)
            .collect();
        if browsable_ids.is_empty() {
            Vec::new()
        } else {
            Issue::query()
                .filter(
                    Issue::organization_id.eq(org.id)
                        & Issue::project_id.is_in(browsable_ids)
                        & Issue::deleted_at.is_null()
                        & Issue::archived_at.is_null(),
                )
                .get()
                .await?
        }
    };
    let mut issues = Vec::with_capacity(raw_issues.len());
    for iss in raw_issues {
        if IssueSecurityService::can_view(&user, &iss).await? {
            issues.push(iss);
        }
    }

    let statuses: HashMap<u64, String> = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .get()
        .await?
        .into_iter()
        .map(|s| (s.id, s.name))
        .collect();
    let priorities: HashMap<u64, String> = Priority::query()
        .filter(Priority::organization_id.eq(org.id))
        .get()
        .await?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();
    let types: HashMap<u64, String> = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id))
        .get()
        .await?
        .into_iter()
        .map(|t| (t.id, t.name))
        .collect();

    let extract = |iss: &Issue, field: &str| -> String {
        match field {
            "status" => statuses
                .get(&iss.status_id)
                .cloned()
                .unwrap_or_else(|| "Unknown".into()),
            "priority" => priorities
                .get(&iss.priority_id)
                .cloned()
                .unwrap_or_else(|| "None".into()),
            "issue_type" => types.get(&iss.issue_type_id).cloned().unwrap_or_else(|| "Task".into()),
            "assignee" => iss
                .assignee_id
                .map(|id| format!("user:{id}"))
                .unwrap_or_else(|| "Unassigned".into()),
            _ => "All".into(),
        }
    };

    let agg = input.aggregation.as_deref().unwrap_or("count");
    let mut matrix: HashMap<(String, String), f64> = HashMap::new();
    for iss in &issues {
        let x = extract(iss, &input.x_field);
        let y = input
            .y_field
            .as_deref()
            .map(|yf| extract(iss, yf))
            .unwrap_or_else(|| "Total".into());
        let val = match agg {
            "story_points" => iss.story_points.unwrap_or(0.0),
            "time_spent_minutes" => f64::from(iss.time_spent_minutes),
            _ => 1.0,
        };
        *matrix.entry((x, y)).or_insert(0.0) += val;
    }

    let mut cells: Vec<Value> = matrix
        .into_iter()
        .map(|((x, y), value)| json!({ "x": x, "y": y, "value": value }))
        .collect();
    cells.sort_by(|a, b| a["x"].as_str().cmp(&b["x"].as_str()));

    Ok(Json(json!({
        "x_field": input.x_field,
        "y_field": input.y_field,
        "aggregation": agg,
        "cells": cells,
    })))
}
