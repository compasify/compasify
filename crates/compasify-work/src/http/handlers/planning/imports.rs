use std::collections::{BTreeMap, BTreeSet, HashMap};

use compasify_format::core::{
    Constraint, DurationUnit as CoreDurationUnit, LagValue, LinkType, Moment, SchedulingMode as CoreMode,
    TaskType as CoreTaskType, TimeBasis as CoreTimeBasis, calendar::DaySetting,
};
use laravel::db;
use laravel::http::Created;
use laravel::model::{create, row, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_imported_issue};
use crate::actions::issues::dependencies::closes_cycle_for_kind;
use crate::models::{
    DependencyKind, DurationUnit, Issue, IssueLink, IssueLinkType, IssueType, LagUnit, OrganizationMember,
    PercentCompleteMode, Priority, Project, ProjectPolicy, ProjectSchedulingConfig, ScheduleBaseline,
    ScheduleConstraintType, ScheduleImportRun, ScheduleTaskType, SchedulingMode, Status, TimeBasis, User,
};
use crate::services::audit_logger::AuditLogger;

use super::config::{CalendarHoliday, load_or_default};
use super::exchange::reconstruct_for_import;

static IMPORT_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

#[laravel::input]
#[validate(authenticated)]
pub struct CommitScheduleImportInput {
    #[validate(required, max_length(16))]
    pub format: String,
    #[validate(required, max_length(4000000))]
    pub document: String,
    #[validate(max_length(240))]
    pub filename: Option<String>,
    pub day_first: Option<bool>,
    pub strict: Option<bool>,
    pub import_baselines: Option<bool>,
    pub import_calendar: Option<bool>,
    #[serde(default)]
    pub wbs_type_map: HashMap<String, u64>,
}

fn moment_to_date(moment: Moment) -> Option<Date> {
    let text = moment.to_string();
    text.get(..10)?.parse::<Date>().ok()
}

fn map_constraint(constraint: &Constraint) -> (ScheduleConstraintType, Option<Date>) {
    match constraint {
        Constraint::AsSoonAsPossible => (ScheduleConstraintType::Asap, None),
        Constraint::AsLateAsPossible => (ScheduleConstraintType::Alap, None),
        Constraint::MustStartOn { date } => (ScheduleConstraintType::Mso, moment_to_date(*date)),
        Constraint::MustFinishOn { date } => (ScheduleConstraintType::Mfo, moment_to_date(*date)),
        Constraint::StartNoEarlierThan { date } => (ScheduleConstraintType::Snet, moment_to_date(*date)),
        Constraint::StartNoLaterThan { date } => (ScheduleConstraintType::Snlt, moment_to_date(*date)),
        Constraint::FinishNoEarlierThan { date } => (ScheduleConstraintType::Fnet, moment_to_date(*date)),
        Constraint::FinishNoLaterThan { date } => (ScheduleConstraintType::Fnlt, moment_to_date(*date)),
    }
}

fn map_duration_unit(unit: CoreDurationUnit) -> DurationUnit {
    match unit {
        CoreDurationUnit::Minute => DurationUnit::Minute,
        CoreDurationUnit::Hour => DurationUnit::Hour,
        CoreDurationUnit::Day => DurationUnit::Day,
        CoreDurationUnit::Week => DurationUnit::Week,
        CoreDurationUnit::Month => DurationUnit::Month,
    }
}

fn map_time_basis(basis: CoreTimeBasis) -> TimeBasis {
    match basis {
        CoreTimeBasis::Working => TimeBasis::Working,
        CoreTimeBasis::Elapsed => TimeBasis::Elapsed,
    }
}

fn map_task_type(kind: CoreTaskType) -> ScheduleTaskType {
    match kind {
        CoreTaskType::FixedUnits => ScheduleTaskType::FixedUnits,
        CoreTaskType::FixedDuration => ScheduleTaskType::FixedDuration,
        CoreTaskType::FixedWork => ScheduleTaskType::FixedWork,
    }
}

fn map_link_kind(kind: LinkType) -> DependencyKind {
    match kind {
        LinkType::FinishToStart => DependencyKind::Fs,
        LinkType::StartToStart => DependencyKind::Ss,
        LinkType::FinishToFinish => DependencyKind::Ff,
        LinkType::StartToFinish => DependencyKind::Sf,
    }
}

fn map_lag(lag: compasify_format::core::Lag, minutes_per_day: i32) -> (f64, LagUnit, TimeBasis, i32) {
    let basis = map_time_basis(lag.basis);
    let day_mins = if basis == TimeBasis::Elapsed {
        1_440.0
    } else {
        f64::from(minutes_per_day.clamp(1, 24) * 60)
    };
    match lag.value {
        LagValue::Percent { percent } => {
            let pct_val = f64::from(percent.get() as i32) / 100.0;
            (pct_val, LagUnit::Percent, basis, 0)
        }
        LagValue::Time { minutes, unit } => {
            let raw_mins = minutes.whole_minutes_round() as f64;
            match unit {
                CoreDurationUnit::Minute => (raw_mins, LagUnit::Minute, basis, 0),
                CoreDurationUnit::Hour => (raw_mins / 60.0, LagUnit::Hour, basis, 0),
                CoreDurationUnit::Week => {
                    let days_per_week = if basis == TimeBasis::Elapsed { 7.0 } else { 5.0 };
                    let weeks = raw_mins / (day_mins * days_per_week);
                    (weeks, LagUnit::Week, basis, (weeks * 5.0).round() as i32)
                }
                _ => {
                    let days = raw_mins / day_mins;
                    (days, LagUnit::Day, basis, days.round() as i32)
                }
            }
        }
    }
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<CommitScheduleImportInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    if project.is_archived() {
        return Err(laravel::abort(403));
    }

    let (form, request) = input.into_parts();
    if request.content().is_some_and(|raw| raw.len() > 5_000_000) || form.document.len() > 4_000_000 {
        return Err(laravel::abort(413));
    }
    let normalized_format = form.format.trim().to_ascii_lowercase();
    if !matches!(normalized_format.as_str(), "mpp" | "mpt" | "xml" | "xer" | "pdf") {
        invalid!(format => "Expected mpp, mpt, xml, xer, or pdf.");
    }
    let stored_format = if normalized_format == "xml" {
        "mspdi".to_owned()
    } else {
        normalized_format.clone()
    };

    let now_moment: Moment = format!("{}T08:00", laravel::now().date())
        .parse()
        .map_err(|_| laravel::abort(500))?;
    let format_for_parse = normalized_format.clone();
    let doc_b64 = form.document.clone();
    let day_first = form.day_first;
    let strict = form.strict.unwrap_or(false);

    let permit = IMPORT_SLOTS.try_acquire().map_err(|_| laravel::abort(429))?;
    let parsed = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let (sched, warnings) = reconstruct_for_import(&format_for_parse, &doc_b64, day_first, strict, now_moment)?;
        let plan = compasify_format::core::schedule(&sched);
        Ok::<_, &'static str>((sched, plan, warnings))
    })
    .await
    .map_err(|_| laravel::abort(500))?;

    let (sched, plan, warnings) = match parsed {
        Ok(res) => res,
        Err(message) => invalid!(document => message),
    };

    if sched.tasks.is_empty() {
        invalid!(document => "The uploaded schedule does not contain any tasks to import.");
    }

    let import_baselines = form.import_baselines.unwrap_or(true);
    let import_calendar = form.import_calendar.unwrap_or(true);
    let filename = form
        .filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("schedule.{normalized_format}"));

    let (run, report) = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        let issue_types = IssueType::for_project(&project, &[]).await?;
        let epic_type = issue_types.iter().find(|t| t.hierarchy_level >= 2).cloned();
        let standard_type = issue_types
            .iter()
            .find(|t| t.hierarchy_level == 1 && !t.is_subtask)
            .cloned()
            .or_else(|| issue_types.first().cloned())
            .or_abort(422)?;
        let subtask_type = issue_types
            .iter()
            .find(|t| t.is_subtask || t.hierarchy_level == 0)
            .cloned();
        let valid_type_ids: HashMap<u64, &IssueType> = issue_types.iter().map(|t| (t.id, t)).collect();

        let default_priority = Priority::query()
            .filter(Priority::organization_id.eq(project.organization_id))
            .order_by(Priority::rank.asc())
            .first()
            .await?;
        let default_status = Status::query()
            .filter(Status::organization_id.eq(project.organization_id))
            .order_by(Status::id.asc())
            .first()
            .await?;

        let member_rows = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(project.organization_id))
            .with(OrganizationMember::user)
            .get()
            .await?;
        let mut users_by_email: HashMap<String, u64> = HashMap::new();
        let mut users_by_name: HashMap<String, u64> = HashMap::new();
        for member in &member_rows {
            users_by_email.insert(member.user.email.to_lowercase(), member.user.id);
            users_by_name.insert(member.user.name.to_lowercase(), member.user.id);
        }

        // Map schedule resource UIDs to Compasify project member IDs.
        let mut resource_user_map: HashMap<u32, u64> = HashMap::new();
        let mut unmapped_resources = Vec::new();
        for resource in &sched.resources {
            let name_lower = resource.name.trim().to_lowercase();
            let matched = users_by_email
                .get(&name_lower)
                .copied()
                .or_else(|| users_by_name.get(&name_lower).copied());
            if let Some(uid) = matched {
                resource_user_map.insert(resource.uid().get(), uid);
            } else if !resource.name.trim().is_empty() {
                unmapped_resources.push(resource.name.clone());
            }
        }
        let mut first_assignee_for_task: HashMap<u32, u64> = HashMap::new();
        for assignment in &sched.assignments {
            if let Some(res_uid) = assignment.resource
                && let Some(&user_id) = resource_user_map.get(&res_uid.get())
            {
                first_assignee_for_task.entry(assignment.task.get()).or_insert(user_id);
            }
        }

        // Detect which tasks have WBS children (next task has greater outline_level).
        let tasks_list: Vec<_> = sched.tasks.iter().collect();
        let mut has_children = vec![false; tasks_list.len()];
        for idx in 0..tasks_list.len() {
            if idx + 1 < tasks_list.len() && tasks_list[idx + 1].outline_level > tasks_list[idx].outline_level {
                has_children[idx] = true;
            }
        }

        let mut uid_to_issue_id: HashMap<u32, u64> = HashMap::new();
        let mut uid_to_key: HashMap<u32, String> = HashMap::new();
        // Stack entries: (outline_level, issue_id, hierarchy_level)
        let mut wbs_stack: Vec<(u16, u64, i32)> = Vec::new();
        let mut created_issue_keys = Vec::with_capacity(sched.tasks.len());
        let mut imported_baselines: BTreeMap<i32, Vec<Value>> = BTreeMap::new();

        for (idx, task) in sched.tasks.iter().enumerate() {
            let outline = task.outline_level.get();
            while let Some(&(top_outline, _, _)) = wbs_stack.last() {
                if top_outline >= outline {
                    wbs_stack.pop();
                } else {
                    break;
                }
            }

            let parent_entry = wbs_stack.last().copied();
            let mapped_type_id = form
                .wbs_type_map
                .get(&outline.to_string())
                .copied()
                .filter(|id| valid_type_ids.contains_key(id));

            let chosen_type = if let Some(tid) = mapped_type_id {
                (*valid_type_ids.get(&tid).unwrap()).clone()
            } else if has_children[idx] && parent_entry.is_none() {
                epic_type.clone().unwrap_or_else(|| standard_type.clone())
            } else if let Some((_, _, parent_hlevel)) = parent_entry {
                if parent_hlevel == 1 {
                    subtask_type.clone().unwrap_or_else(|| standard_type.clone())
                } else {
                    standard_type.clone()
                }
            } else {
                standard_type.clone()
            };

            let (parent_id, epic_id) = if chosen_type.is_subtask || chosen_type.hierarchy_level == 0 {
                let valid_parent = parent_entry
                    .filter(|(_, _, ph)| *ph >= 1)
                    .map(|(_, pid, _)| pid);
                (valid_parent, None)
            } else if chosen_type.hierarchy_level >= 2 {
                (None, None)
            } else {
                let valid_epic = wbs_stack
                    .iter()
                    .rev()
                    .find(|(_, _, ph)| *ph >= 2)
                    .map(|(_, pid, _)| *pid);
                (None, valid_epic)
            };

            // If a subtask ended up without a valid parent, fall back to standard type.
            let final_type = if (chosen_type.is_subtask || chosen_type.hierarchy_level == 0) && parent_id.is_none() {
                standard_type.clone()
            } else {
                chosen_type
            };

            let scheduled_row = plan.scheduled(task.uid());
            let (start_date, due_date) = match &task.mode {
                CoreMode::Manual { start, finish, .. } => (
                    start
                        .and_then(moment_to_date)
                        .or_else(|| scheduled_row.and_then(|s| moment_to_date(s.start))),
                    finish
                        .and_then(moment_to_date)
                        .or_else(|| scheduled_row.and_then(|s| moment_to_date(s.finish))),
                ),
                CoreMode::Auto => (
                    scheduled_row.and_then(|s| moment_to_date(s.start)),
                    scheduled_row.and_then(|s| moment_to_date(s.finish)),
                ),
            };
            let summary = if task.name.trim().is_empty() {
                format!("Task {}", task.uid().get())
            } else {
                task.name.trim().chars().take(500).collect()
            };
            let work_minutes = (task.work.milli() / 1_000).clamp(0, i64::from(i32::MAX)) as i32;
            let original_estimate = if work_minutes > 0 { Some(work_minutes) } else { None };

            let mut issue = create_imported_issue(
                CreateIssueParams {
                    project: project.clone(),
                    reporter: user.clone(),
                    issue_type_id: final_type.id,
                    status_id: default_status.as_ref().map(|s| s.id),
                    priority_id: default_priority.as_ref().map(|p| p.id),
                    summary,
                    description_json: None,
                    assignee_id: first_assignee_for_task.get(&task.uid().get()).copied(),
                    team_id: None,
                    parent_id,
                    epic_id,
                    story_points: None,
                    original_estimate_minutes: original_estimate,
                    start_date,
                    due_date,
                    labels: Vec::new(),
                    component_ids: Vec::new(),
                    fix_version_ids: Vec::new(),
                    affects_version_ids: Vec::new(),
                    automation_depth: 0,
                },
                &user,
            )
            .await?;

            let (constraint_type, constraint_date) = map_constraint(&task.constraint);
            let scheduling_mode = match task.mode {
                CoreMode::Auto => SchedulingMode::Auto,
                CoreMode::Manual { .. } => SchedulingMode::Manual,
            };
            let duration_mins = task
                .duration
                .minutes()
                .whole_minutes_round()
                .clamp(0, i64::from(i32::MAX)) as i32;
            let leveling_delay_mins = task
                .leveling_delay
                .map_or(0, |d| d.minutes.whole_minutes_round().clamp(0, i64::from(i32::MAX)) as i32);
            let pct_val = (task.progress.percent_complete.get() / 100).clamp(0, 100) as i32;
            let manual_pct = if pct_val > 0 { Some(pct_val) } else { None };
            let pct_mode = if manual_pct.is_some() {
                PercentCompleteMode::Manual
            } else {
                PercentCompleteMode::StatusBased
            };

            update!(issue {
                scheduling_mode,
                constraint_type,
                constraint_date,
                deadline_date: task.deadline.and_then(moment_to_date),
                task_type: map_task_type(task.task_type),
                effort_driven: task.effort_driven,
                is_inactive: !task.active,
                percent_complete_mode: pct_mode,
                manual_percent_complete: manual_pct,
                duration_minutes: Some(duration_mins),
                duration_unit: map_duration_unit(task.duration.unit()),
                duration_basis: map_time_basis(task.duration.basis()),
                is_milestone: task.milestone,
                leveling_delay_minutes: leveling_delay_mins,
            })
            .await?;

            if import_baselines {
                for (slot_num, tb) in &task.baselines {
                    let slot = i32::from(slot_num.get());
                    if (0..=10).contains(&slot) {
                        imported_baselines.entry(slot).or_default().push(json!({
                            "id": issue.id,
                            "start": tb.start.and_then(moment_to_date),
                            "end": tb.finish.and_then(moment_to_date),
                            "duration_minutes": tb.duration.map(|d| d.minutes().whole_minutes_round()),
                            "work_minutes": tb.work.map(|w| w.milli() / 1_000),
                            "cost_cents": tb.cost.map(|c| c.get()),
                        }));
                    }
                }
            }

            uid_to_issue_id.insert(task.uid().get(), issue.id);
            uid_to_key.insert(task.uid().get(), issue.key.clone());
            created_issue_keys.push(issue.key.clone());
            wbs_stack.push((outline, issue.id, final_type.hierarchy_level));
        }

        // Import 4-type dependencies with lag/lead.
        let config = load_or_default(project.id).await?;
        let mut links_created = 0usize;
        let mut links_skipped = 0usize;
        for task in &sched.tasks {
            let Some(&target_id) = uid_to_issue_id.get(&task.uid().get()) else {
                continue;
            };
            let target_issue = Issue::find(target_id).await?.or_abort(404)?;
            for pred in &task.predecessors {
                let Some(&source_id) = uid_to_issue_id.get(&pred.predecessor.get()) else {
                    links_skipped += 1;
                    continue;
                };
                if source_id == target_id {
                    links_skipped += 1;
                    continue;
                }
                let dep_kind = map_link_kind(pred.kind);
                let (lag_value, lag_unit, lag_basis, delay_days) = map_lag(pred.lag, config.hours_per_day);
                let exists = IssueLink::query()
                    .filter(
                        IssueLink::source_issue_id.eq(source_id)
                            & IssueLink::target_issue_id.eq(target_id)
                            & IssueLink::link_type.eq(IssueLinkType::Precedes),
                    )
                    .exists()
                    .await?;
                if exists {
                    links_skipped += 1;
                    continue;
                }
                let source_issue = Issue::find(source_id).await?.or_abort(404)?;
                if closes_cycle_for_kind(&source_issue, &target_issue, false, dep_kind, None).await? {
                    links_skipped += 1;
                    continue;
                }
                create!(IssueLink {
                    source_issue_id: source_id,
                    target_issue_id: target_id,
                    link_type: IssueLinkType::Precedes,
                    delay_days,
                    dependency_type: dep_kind,
                    lag_value,
                    lag_unit,
                    lag_basis,
                    created_by: user.id,
                    created_at: laravel::now(),
                })
                .await?;
                links_created += 1;
            }
        }

        // Import baselines captured in the source file.
        let mut baselines_captured = 0usize;
        if import_baselines {
            for (slot, rows) in imported_baselines {
                if rows.is_empty() {
                    continue;
                }
                let summary_json = json!({
                    "task_count": rows.len(),
                    "imported_from": filename,
                    "captured_at": laravel::now(),
                });
                ScheduleBaseline::upsert(
                    row!([ScheduleBaseline {
                        project_id: project.id,
                        slot,
                        name: Some(format!("Imported Baseline {slot}")),
                        captured_by: Some(user.id),
                        summary_json,
                        dates: json!(rows),
                    }]),
                    (ScheduleBaseline::project_id, ScheduleBaseline::slot),
                    (
                        ScheduleBaseline::name,
                        ScheduleBaseline::captured_by,
                        ScheduleBaseline::summary_json,
                        ScheduleBaseline::dates,
                    ),
                )
                .await?;
                baselines_captured += 1;
            }
        }

        // Import calendar non-working exceptions into project_scheduling_configs.
        let mut calendar_holidays_imported = 0usize;
        if import_calendar && !sched.calendars.is_empty() {
            let mut merged = config.holidays.clone();
            let mut seen_dates: BTreeSet<String> = merged.iter().map(|h| h.date.clone()).collect();
            for cal in sched.calendars.iter().take(4) {
                for exc in cal.exceptions() {
                    if !matches!(exc.setting, DaySetting::NonWorking) {
                        continue;
                    }
                    let mut cursor = exc.period.first().to_string().parse::<Date>().ok();
                    let last = exc.period.last().to_string().parse::<Date>().ok();
                    let mut day_guard = 0;
                    while let (Some(d), Some(end)) = (cursor, last) {
                        if d > end || day_guard > 60 || merged.len() >= 500 {
                            break;
                        }
                        let key = d.to_string();
                        if seen_dates.insert(key.clone()) {
                            merged.push(CalendarHoliday {
                                date: key,
                                name: exc.name.trim().chars().take(120).collect(),
                            });
                            calendar_holidays_imported += 1;
                        }
                        cursor = d.tomorrow().ok();
                        day_guard += 1;
                    }
                }
            }
            if calendar_holidays_imported > 0 {
                ProjectSchedulingConfig::upsert(
                    row!([ProjectSchedulingConfig {
                        project_id: project.id,
                        auto_shift_mode: config.auto_shift_mode,
                        working_days: json!(config.working_days),
                        hours_per_day: config.hours_per_day,
                        holidays: json!(merged),
                        advanced_controls_enabled: true,
                        updated_by: Some(user.id),
                    }]),
                    [ProjectSchedulingConfig::project_id],
                    (
                        ProjectSchedulingConfig::holidays,
                        ProjectSchedulingConfig::advanced_controls_enabled,
                        ProjectSchedulingConfig::updated_by,
                    ),
                )
                .await?;
            }
        }

        let report = json!({
            "format": stored_format,
            "filename": filename,
            "issuesCreated": created_issue_keys.len(),
            "linksCreated": links_created,
            "linksSkipped": links_skipped,
            "baselinesCaptured": baselines_captured,
            "calendarHolidaysImported": calendar_holidays_imported,
            "unmappedResources": unmapped_resources,
            "warnings": warnings.items,
            "warningCount": warnings.count,
            "createdIssueKeys": created_issue_keys.iter().take(100).cloned().collect::<Vec<_>>(),
        });

        let run = create!(ScheduleImportRun {
            organization_id: project.organization_id,
            project_id: project.id,
            actor_id: user.id,
            source_format: stored_format.clone(),
            filename: filename.clone(),
            mode: "append_to_project".to_owned(),
            status: "completed".to_owned(),
            report_json: report.clone(),
            created_at: laravel::now(),
            completed_at: Some(laravel::now()),
        })
        .await?;

        AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "planning",
            "schedule_import.committed",
            Some("project"),
            Some(project.id),
            format!("Imported {} issues from {filename}", created_issue_keys.len()),
            report.clone(),
            None,
        )
        .await?;

        Ok::<(ScheduleImportRun, Value), laravel::Error>((run, report))
    })
    .await?;

    let payload = json!({
        "id": run.id,
        "status": run.status,
        "report": report,
        "createdAt": run.created_at,
        "completedAt": run.completed_at,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(payload).into_response());
    }
    Ok(Redirect::back().into_response())
}
