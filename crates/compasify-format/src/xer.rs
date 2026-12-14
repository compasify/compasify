//! Single-project P6 schedule interchange. Tables may appear in any order.
//! Dates are local. Column names follow Oracle's P6 XER Import/Export Data Map (Project).
use crate::{Error, Result, core::*};
use chrono::NaiveDateTime;
use plannercraft_mspdi::scalar::parse_decimal;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};
mod calendars;
mod wbs;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum XerWarning {
    Windows1252,
    UnsupportedResource { id: u32 },
    SkippedAssignment { id: u32 },
    SkippedActivity { id: u32, kind: String },
    SkippedLink { predecessor: u32, successor: u32 },
    CalendarFallback { id: u32 },
    CalendarExceptionsOmitted { id: u32 },
    RateSnapshot { id: u32 },
    StatusConflict { id: u32 },
}

#[derive(Debug, Clone)]
pub struct XerImport {
    pub project: Project,
    pub warnings: Vec<XerWarning>,
}

/// Parser budgets applied before CPM. Task, link, resource and assignment rows
/// count even when a later conversion skips them. Calendars include built-ins.
#[derive(Clone, Copy, Debug)]
pub struct XerLimits {
    pub max_tasks: usize,
    pub max_calendars: usize,
    pub max_work: usize,
}

impl Default for XerLimits {
    fn default() -> Self {
        Self {
            max_tasks: 50_000,
            max_calendars: 128,
            max_work: usize::MAX,
        }
    }
}

fn remember(extras: &mut Extras, key: &str, value: &str) {
    extras.0.push(ExtraEntry {
        origin: "xer".into(),
        key: key.into(),
        payload: value.into(),
    });
}

fn saved<'a>(extras: &'a Extras, key: &str) -> Option<&'a str> {
    extras
        .0
        .iter()
        .find(|e| e.origin == "xer" && e.key == key)
        .map(|e| e.payload.as_str())
}

struct Row<'fields, 'a> {
    fields: &'fields BTreeMap<&'a str, usize>,
    values: Vec<&'a str>,
}

impl<'a> Row<'_, 'a> {
    fn get(&self, key: &str) -> Option<&'a str> {
        self.values
            .get(*self.fields.get(key)?)
            .copied()
            .filter(|s| !s.is_empty())
    }

    fn required(&self, key: &str) -> Result<&'a str> {
        self.get(key).ok_or_else(|| Error::Xer(format!("missing {key}")))
    }

    fn id(&self, key: &str) -> Result<u32> {
        self.required(key)?
            .parse()
            .ok()
            .filter(|v| *v > 0)
            .ok_or_else(|| Error::Xer(format!("invalid {key}")))
    }

    fn scaled(&self, key: &str, factor: i64, fallback: i64) -> Result<i64> {
        scaled(self.get(key), key, factor, fallback)
    }

    fn date(&self, key: &str) -> Result<Option<Moment>> {
        self.get(key)
            .map(|s| {
                Moment::from_naive_floor(parse_date(s)?)
                    .map(|(date, _)| date)
                    .map_err(|_| invalid(format!("invalid {key}")))
            })
            .transpose()
    }

    fn constraint(&self) -> Result<Constraint> {
        let kind = match self.get("cstr_type") {
            None => return Ok(Constraint::AsSoonAsPossible),
            Some("CS_ALAP") => return Ok(Constraint::AsLateAsPossible),
            Some("CS_MSO" | "CS_MANDSTART") => ConstraintKind::MustStartOn,
            Some("CS_MEO" | "CS_MANDFIN") => ConstraintKind::MustFinishOn,
            Some("CS_MSOA") => ConstraintKind::StartNoEarlierThan,
            Some("CS_MSOB") => ConstraintKind::StartNoLaterThan,
            Some("CS_MEOA") => ConstraintKind::FinishNoEarlierThan,
            Some("CS_MEOB") => ConstraintKind::FinishNoLaterThan,
            _ => return Err(Error::Xer("unsupported activity constraint".into())),
        };
        Constraint::from_parts(kind, self.date("cstr_date")?)
            .ok_or_else(|| Error::Xer("missing constraint date".into()))
    }
}

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Xer(e.to_string())
}

fn parse_date(s: &str) -> Result<NaiveDateTime> {
    ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S"]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(s, format).ok())
        .ok_or_else(|| invalid("invalid P6 date"))
}

fn scaled(raw: Option<&str>, key: &str, factor: i64, fallback: i64) -> Result<i64> {
    let Some(raw) = raw else { return Ok(fallback) };
    parse_decimal(raw)
        .and_then(|d| d.value.scale_to_integer(factor).ok())
        .ok_or_else(|| invalid(format!("invalid {key}")))
}

/// Compatibility adapter. Use `read_xer_with_warnings` to surface lossy conversions.
pub fn read_xer(bytes: &[u8], now: Moment) -> Result<Project> {
    Ok(read_xer_with_warnings(bytes, now)?.project)
}

pub fn read_xer_with_warnings(bytes: &[u8], now: Moment) -> Result<XerImport> {
    read_xer_with_limits(bytes, now, XerLimits::default())
}

/// A caller may lower, but cannot raise, the parser's hard limits.
pub fn read_xer_with_limits(bytes: &[u8], now: Moment, limits: XerLimits) -> Result<XerImport> {
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(invalid("file too large"));
    }
    let mut warnings = Vec::new();
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => Cow::Borrowed(s),
        Err(_) if !bytes.starts_with(b"\xef\xbb\xbf") => {
            warnings.push(XerWarning::Windows1252);
            encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0
        }
        Err(e) => return Err(invalid(e)),
    };
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if !lines.next().is_some_and(|line| line.starts_with("ERMHDR\t")) || text.contains('\0') {
        return Err(invalid("invalid ERMHDR or binary input"));
    }
    let mut project = Project::new(ProjectInit {
        name: String::new(),
        anchor: ScheduleAnchor::FromStart(now),
        current_date: now,
        calendar_names: Default::default(),
    });
    let mut projects = None;
    let mut task_project = None;
    let mut table = "";
    let mut fields = BTreeMap::new();
    let mut links = Vec::new();
    let mut finished = false;
    let mut hierarchy = wbs::Hierarchy::default();
    let mut tasks_wbs = Vec::new();
    let mut skipped_tasks = BTreeSet::new();
    let mut skipped_resources = BTreeSet::new();
    let mut assignments = Vec::new();
    let mut rates = BTreeMap::new();
    let mut calendar_ids = BTreeMap::new();
    let mut task_calendars = Vec::new();
    let mut project_calendar = None;
    let max_tasks = limits.max_tasks.min(XerLimits::default().max_tasks);
    let mut work_rows = 0usize;
    let check_budget = |rows: usize, calendars: usize| {
        if calendars > limits.max_calendars || rows + calendars > limits.max_work {
            return Err(invalid("schedule work limit exceeded"));
        }
        Ok(())
    };
    check_budget(work_rows, project.calendars.len())?;
    for (index, line) in lines.enumerate() {
        if index >= 250_000 || line.len() > 1_048_576 {
            return Err(invalid("row limit exceeded"));
        }
        if line.is_empty() {
            continue;
        }
        let mut cells = line.trim_end_matches('\t').split('\t');
        match cells.next() {
            Some("%E") => {
                finished = true;
                break;
            }
            Some("%T") => {
                table = cells.next().ok_or_else(|| invalid("missing table"))?;
                fields.clear();
                continue;
            }
            Some("%F") if !table.is_empty() => {
                fields.clear();
                for (pos, key) in cells.enumerate() {
                    if pos >= 512 || key.is_empty() || fields.insert(key, pos).is_some() {
                        return Err(invalid("invalid column list"));
                    }
                }
                continue;
            }
            Some("%R") if !fields.is_empty() => {}
            _ => return Err(invalid(format!("malformed record at line {}", index + 2))),
        }
        if !matches!(
            table,
            "PROJECT" | "PROJWBS" | "TASK" | "TASKPRED" | "RSRC" | "RSRCRATE" | "TASKRSRC" | "CALENDAR"
        ) {
            continue;
        }
        if table == "TASK" && project.tasks.len() + skipped_tasks.len() >= max_tasks {
            return Err(invalid("activity limit exceeded"));
        }
        if matches!(table, "TASK" | "TASKPRED" | "RSRC" | "TASKRSRC") {
            work_rows += 1;
            check_budget(work_rows, project.calendars.len())?;
        }
        let row = Row {
            fields: &fields,
            values: cells.take(fields.len() + 1).collect(),
        };
        if row.values.len() > fields.len() {
            return Err(invalid("too many columns"));
        }
        if let Some(id) = row
            .get("proj_id")
            .filter(|_| matches!(table, "PROJWBS" | "TASK" | "TASKPRED" | "TASKRSRC"))
            && task_project.replace(id).is_some_and(|old| old != id)
        {
            return Err(invalid("multiple projects"));
        }
        match table {
            "PROJECT" => {
                if projects.replace(row.get("proj_id").unwrap_or("")).is_some() {
                    return Err(invalid("multiple projects"));
                }
                project.info.name = row
                    .get("proj_name")
                    .or_else(|| row.get("proj_short_name"))
                    .unwrap_or_default()
                    .into();
                project.anchor = ScheduleAnchor::FromStart(row.date("plan_start_date")?.unwrap_or(now));
                project.status_date = row.date("last_recalc_date")?;
                project_calendar = row.get("clndr_id").map(|_| row.id("clndr_id")).transpose()?;
            }
            "PROJWBS" => hierarchy.insert(&row)?,
            "CALENDAR" => {
                let id = row.id("clndr_id")?;
                if calendars::has_exceptions(&row) {
                    warnings.push(XerWarning::CalendarExceptionsOmitted { id });
                }
                if calendar_ids.insert(id, calendars::read(&row, &mut project)?).is_some() {
                    return Err(invalid("duplicate calendar"));
                }
                check_budget(work_rows, project.calendars.len())?;
            }
            "TASK" => {
                let uid = TaskUid::new(row.id("task_id")?);
                if skipped_tasks.contains(&uid) || project.tasks.contains(uid) {
                    return Err(invalid("duplicate task"));
                }
                let kind = row.get("task_type").unwrap_or("TT_Task");
                if !matches!(kind, "TT_Task" | "TT_Rsrc" | "TT_Mile" | "TT_FinMile") {
                    // LOE and WBS summaries derive dates from other work. Never invent a fixed-duration activity.
                    skipped_tasks.insert(uid);
                    warnings.push(XerWarning::SkippedActivity {
                        id: uid.get(),
                        kind: kind.into(),
                    });
                    continue;
                }
                let mut task = Task::new(uid, row.required("task_name")?.into(), &project.options);
                remember(&mut task.extras, "task_type", kind);
                if let Some(code) = row.get("task_code") {
                    remember(&mut task.extras, "task_code", code);
                }
                task.ignore_resource_calendar = kind != "TT_Rsrc";
                if row.get("clndr_id").is_some() {
                    task_calendars.push((uid, row.id("clndr_id")?));
                }
                let milestone = matches!(row.get("task_type"), Some("TT_Mile" | "TT_FinMile"));
                if !milestone {
                    row.required("target_drtn_hr_cnt")?;
                }
                let duration = if milestone {
                    0
                } else {
                    row.scaled("target_drtn_hr_cnt", 600, 0)?
                };
                task.duration = Duration::new(
                    Minutes::from_tenths(duration),
                    DurationUnit::Hour,
                    TimeBasis::Working,
                    false,
                )
                .map_err(invalid)?;
                task.milestone = milestone || (duration == 0 && row.get("task_type").is_none());
                task.constraint = row.constraint()?;
                task.wbs = row.get("wbs_code").map(str::to_owned);
                if let Some(wbs) = row.get("wbs_id") {
                    tasks_wbs.push((uid, wbs.parse().map_err(invalid)?));
                }
                let physical = Percent::new(row.scaled("phys_complete_pct", 100, 0)?).map_err(invalid)?;
                task.progress.physical_percent_complete = physical;
                let remaining = row.scaled("remain_drtn_hr_cnt", 600, duration)?;
                if remaining < 0 {
                    return Err(invalid("negative remaining duration"));
                }
                task.progress.actual_start = row.date("act_start_date")?;
                task.progress.actual_finish = row.date("act_end_date")?;
                let status = row.get("status_code");
                if !matches!(status, None | Some("TK_Complete" | "TK_NotStart" | "TK_Active")) {
                    return Err(invalid("unknown activity status"));
                }
                if status == Some("TK_NotStart")
                    && (task.progress.actual_start.is_some()
                        || task.progress.actual_finish.is_some()
                        || physical != Percent::ZERO)
                {
                    warnings.push(XerWarning::StatusConflict { id: uid.get() });
                    task.progress.actual_start = None;
                    task.progress.actual_finish = None;
                    task.progress.physical_percent_complete = Percent::ZERO;
                }
                task.progress.percent_complete = if status == Some("TK_NotStart") {
                    Percent::ZERO
                } else if status == Some("TK_Complete") || task.progress.actual_finish.is_some() {
                    Percent::FULL
                } else if duration > 0 && row.get("remain_drtn_hr_cnt").is_some() {
                    let done = duration - remaining.min(duration);
                    Percent::new(
                        round_div(i128::from(done) * 10_000, i128::from(duration))
                            .ok_or_else(|| invalid("progress overflow"))?,
                    )
                    .map_err(invalid)?
                } else {
                    physical
                };
                task.progress.remaining_duration =
                    Minutes::from_tenths(if task.progress.percent_complete == Percent::FULL {
                        0
                    } else {
                        remaining
                    });
                if let Some(status) = status {
                    remember(&mut task.extras, "status_code", status);
                }
                project.tasks.push(task).map_err(invalid)?;
            }
            "TASKPRED" => {
                if let Some(id) = row.get("pred_proj_id")
                    && task_project.replace(id).is_some_and(|old| old != id)
                {
                    return Err(invalid("cross-project predecessor"));
                }
                let kind = match row.required("pred_type")? {
                    "PR_FS" => LinkType::FinishToStart,
                    "PR_SS" => LinkType::StartToStart,
                    "PR_FF" => LinkType::FinishToFinish,
                    "PR_SF" => LinkType::StartToFinish,
                    _ => return Err(invalid("invalid predecessor type")),
                };
                let minutes = Minutes::from_tenths(row.scaled("lag_hr_cnt", 600, 0)?);
                let lag = Lag::new(
                    TimeBasis::Working,
                    LagValue::Time {
                        minutes,
                        unit: DurationUnit::Hour,
                    },
                )
                .map_err(invalid)?;
                links.push((
                    TaskUid::new(row.id("task_id")?),
                    Link {
                        predecessor: TaskUid::new(row.id("pred_task_id")?),
                        kind,
                        lag,
                    },
                ));
            }
            "RSRC" => {
                let id = ResourceUid::new(row.id("rsrc_id")?);
                if project.resources.contains(id) || skipped_resources.contains(&id) {
                    return Err(invalid("duplicate resource"));
                }
                if !matches!(row.get("rsrc_type"), None | Some("RT_Labor" | "RT_Equip")) {
                    skipped_resources.insert(id);
                    warnings.push(XerWarning::UnsupportedResource { id: id.get() });
                    continue;
                }
                let mut resource = Resource::new(id, row.required("rsrc_name")?.into());
                if row.get("rsrc_type") == Some("RT_Equip") {
                    remember(&mut resource.extras, "rsrc_type", "RT_Equip");
                }
                resource.max_units = Units::new(row.scaled("max_qty_per_hr", 10_000, 10_000)?).map_err(invalid)?;
                project.resources.push(resource).map_err(invalid)?;
            }
            "RSRCRATE" => {
                let uid = ResourceUid::new(row.id("rsrc_id")?);
                rates.entry(uid).or_insert_with(Vec::new).push((
                    row.get("start_date"),
                    row.get("cost_per_qty"),
                    row.get("max_qty_per_hr"),
                ));
            }
            "TASKRSRC" => {
                let resource = row
                    .get("rsrc_id")
                    .map(|_| row.id("rsrc_id").map(ResourceUid::new))
                    .transpose()?;
                let id = row.id("taskrsrc_id")?;
                if matches!(row.get("rsrc_type"), Some("RT_Mat" | "RT_Material")) {
                    warnings.push(XerWarning::SkippedAssignment { id });
                    continue;
                }
                assignments.push((
                    id,
                    TaskUid::new(row.id("task_id")?),
                    resource,
                    row.get("target_qty_per_hr"),
                    row.get("target_qty"),
                ));
            }
            _ => {}
        }
    }
    if !finished || projects.is_none() || (task_project.is_some() && task_project != projects) {
        return Err(invalid("incomplete or mismatched project"));
    }
    hierarchy.apply(&mut project, tasks_wbs)?;
    let mut missing = BTreeSet::new();
    let mut resolve = |id| {
        calendar_ids.get(&id).copied().flatten().or_else(|| {
            missing.insert(id);
            None
        })
    };
    if let Some(uid) = project_calendar.and_then(&mut resolve) {
        project.calendar = uid;
    }
    for (uid, id) in task_calendars {
        if let Some(task) = project.tasks.get_mut(uid) {
            task.calendar = resolve(id);
        }
    }
    warnings.extend(missing.into_iter().map(|id| XerWarning::CalendarFallback { id }));
    let as_of = project.effective_status_date().to_naive();
    for (id, rows) in rates {
        if skipped_resources.contains(&id) {
            continue;
        }
        let resource = project
            .resources
            .get_mut(id)
            .ok_or_else(|| invalid("unknown rate resource"))?;
        // Effective dates may predate the scheduling engine's 1984 lower bound.
        let mut entries = BTreeMap::new();
        let count = rows.len();
        for (start, price, units) in rows {
            let start = start.map(parse_date).transpose()?.unwrap_or(Moment::MIN.to_naive());
            entries.insert(start, (price, units));
        }
        if count > 1 || entries.range(..=as_of).next_back().is_none() {
            warnings.push(XerWarning::RateSnapshot { id: id.get() });
        }
        if let Some((start, &(price, units))) = entries.range(..=as_of).next_back() {
            resource.standard_rate = Rate {
                amount: Money::new(scaled(price, "cost_per_qty", 100, 0)?).map_err(invalid)?,
                per: RateUnit::Hour,
            };
            resource.max_units =
                Units::new(scaled(units, "max_qty_per_hr", 10_000, resource.max_units.get())?).map_err(invalid)?;
            remember(
                &mut resource.extras,
                "start_date",
                &start.format("%Y-%m-%d %H:%M").to_string(),
            );
        }
    }
    for (id, task, resource, units, work) in assignments {
        if skipped_tasks.contains(&task) || resource.is_some_and(|r| skipped_resources.contains(&r)) {
            warnings.push(XerWarning::SkippedAssignment { id });
            continue;
        }
        let mut assignment = Assignment::new(AssignmentUid::new(id), task, resource);
        assignment.units = Units::new(scaled(units, "target_qty_per_hr", 10_000, 10_000)?).map_err(invalid)?;
        assignment.work = Work::from_milli(scaled(work, "target_qty", 60_000, 0)?).map_err(invalid)?;
        project.assignments.push(assignment).map_err(invalid)?;
    }
    for (uid, link) in links {
        if skipped_tasks.contains(&uid) || skipped_tasks.contains(&link.predecessor) {
            warnings.push(XerWarning::SkippedLink {
                predecessor: link.predecessor.get(),
                successor: uid.get(),
            });
            continue;
        }
        project
            .tasks
            .get_mut(uid)
            .ok_or_else(|| invalid("unknown successor"))?
            .predecessors
            .push(link);
    }
    if project.validate().has_errors()
        || schedule(&project)
            .diagnostics
            .iter()
            .any(|d| d.severity() == Severity::Error)
    {
        return Err(invalid("invalid project references or task data"));
    }
    Ok(XerImport { project, warnings })
}

fn clean(text: &str) -> String {
    text.replace(['\r', '\n', '\t', '\0'], " ")
}

fn date(moment: Moment) -> String {
    moment.to_naive().format("%Y-%m-%d %H:%M").to_string()
}

fn hours(value: i64, scale: i64) -> Result<String> {
    let micros = round_div(i128::from(value) * 1_000_000, i128::from(scale)).ok_or_else(|| invalid("hour overflow"))?;
    Ok(number::to_text(micros, 6))
}

/// Emit a single P6 project. Only active leaves participate in the network;
/// summary links cannot be represented without changing CPM semantics. Calendar
/// export uses weekly shifts only; dated exceptions and work weeks are omitted.
pub fn write_xer(project: &Project) -> Result<String> {
    // The native model stores UID 0 separately. Tolerate importers that put
    // it in the arena instead, without mutating the caller's schedule.
    let mut normalized;
    let project = if project.tasks.contains(TaskUid::PROJECT_SUMMARY) {
        normalized = project.clone();
        let root = normalized.tasks.remove(TaskUid::PROJECT_SUMMARY);
        if normalized.summary_task.is_some() {
            return Err(invalid("duplicate project summary"));
        }
        normalized.summary_task = root;
        &normalized
    } else {
        project
    };
    let mut hierarchy = String::new();
    let activities = wbs::write(project, &mut hierarchy)?;
    let plan = schedule(project);
    let name = clean(&project.info.name);
    let mut out = format!(
        "ERMHDR\t20.12\t{}\tProject\tCompasify\tCompasify\tdbxDatabaseNoName\tProject Management\tUSD\r\n",
        project.current_date.to_naive().date()
    );
    out.push_str("%T\tPROJECT\r\n%F\tproj_id\tproj_short_name\tplan_start_date\tlast_recalc_date\tclndr_id\r\n");
    let _ = write!(
        out,
        "%R\t1\tJC\t{}\t{}\t{}\r\n",
        date(plan.project_start),
        date(project.effective_status_date()),
        project.calendar.get()
    );
    out.push_str("%T\tPROJWBS\r\n%F\twbs_id\tproj_id\tparent_wbs_id\tproj_node_flag\twbs_short_name\twbs_name\r\n");
    let _ = write!(out, "%R\t1\t1\t\tY\tJC\t{name}\r\n");
    out.push_str(&hierarchy);
    if plan.diagnostics.iter().any(|d| d.severity() == Severity::Error) {
        return Err(invalid("project has scheduling errors"));
    }
    calendars::write(project, &activities, &mut out)?;
    out.push_str("%T\tTASK\r\n%F\ttask_id\tproj_id\twbs_id\ttask_code\ttask_name\ttask_type\tstatus_code\ttarget_drtn_hr_cnt\tremain_drtn_hr_cnt\tphys_complete_pct\ttarget_start_date\ttarget_end_date\tact_start_date\tact_end_date\tcstr_type\tcstr_date\tclndr_id\r\n");
    let mut milestones = BTreeSet::new();
    for t in project.tasks.iter() {
        let Some(wbs) = activities.get(&t.uid()) else { continue };
        if t.duration.basis() == TimeBasis::Elapsed || t.name.is_empty() {
            return Err(invalid("expected named activities with working durations"));
        }
        let id = t.uid().get();
        let row = plan.scheduled(t.uid()).ok_or_else(|| invalid("unscheduled activity"))?;
        let code = saved(&t.extras, "task_code")
            .map(clean)
            .unwrap_or_else(|| format!("A{id}"));
        // A fixed-units activity with a zero-work assignment can have a zero
        // scheduled span. Keep its planned duration and assignment, not a milestone.
        let duration = t.duration.minutes().tenths();
        let kind = if t.milestone && duration == 0 {
            milestones.insert(t.uid());
            if saved(&t.extras, "task_type") == Some("TT_FinMile") {
                "TT_FinMile"
            } else {
                "TT_Mile"
            }
        } else if saved(&t.extras, "task_type") == Some("TT_Rsrc") {
            "TT_Rsrc"
        } else {
            "TT_Task"
        };
        let facts = progress::facts(t);
        let physical = t.progress.physical_percent_complete.get();
        let status = if facts.state == ProgressState::Complete || t.progress.percent_complete == Percent::FULL {
            "TK_Complete"
        } else if facts.state == ProgressState::Started
            || physical > 0
            || saved(&t.extras, "status_code") == Some("TK_Active")
        {
            "TK_Active"
        } else {
            "TK_NotStart"
        };
        let remaining = if status == "TK_Complete" {
            0
        } else if status == "TK_NotStart" && saved(&t.extras, "status_code") == Some("TK_NotStart") {
            t.progress.remaining_duration.tenths()
        } else {
            progress::remaining_duration(t).tenths()
        };
        // Planned dates are not evidence of actual work.
        let actual_start = t.progress.actual_start;
        let actual_finish = t.progress.actual_finish;
        if matches!((actual_start,actual_finish),(Some(a),Some(b)) if b<a) {
            return Err(invalid("actual finish before start"));
        }
        let constraint = match t.constraint.kind() {
            ConstraintKind::AsSoonAsPossible => "",
            ConstraintKind::AsLateAsPossible => "CS_ALAP",
            ConstraintKind::MustStartOn => "CS_MSO",
            ConstraintKind::MustFinishOn => "CS_MEO",
            ConstraintKind::StartNoEarlierThan => "CS_MSOA",
            ConstraintKind::StartNoLaterThan => "CS_MSOB",
            ConstraintKind::FinishNoEarlierThan => "CS_MEOA",
            ConstraintKind::FinishNoLaterThan => "CS_MEOB",
        };
        let _ = write!(
            out,
            "%R\t{id}\t1\t{wbs}\t{code}\t{}\t{kind}\t{status}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{constraint}\t{}\t{}\r\n",
            clean(&t.name),
            hours(duration, 600)?,
            hours(remaining, 600)?,
            number::to_text(if status == "TK_Complete" { 10_000 } else { physical }, 2),
            date(row.start),
            date(row.finish),
            actual_start.map(date).unwrap_or_default(),
            actual_finish.map(date).unwrap_or_default(),
            t.constraint.date().map(date).unwrap_or_default(),
            t.calendar.unwrap_or(project.calendar).get()
        );
    }
    out.push_str(
        "%T\tTASKPRED\r\n%F\ttask_pred_id\tproj_id\tpred_proj_id\ttask_id\tpred_task_id\tpred_type\tlag_hr_cnt\r\n",
    );
    let mut index = 0usize;
    for t in project.tasks.iter().filter(|t| activities.contains_key(&t.uid())) {
        for link in &t.predecessors {
            if !activities.contains_key(&link.predecessor) {
                continue;
            }
            index += 1;
            let kind = match link.kind {
                LinkType::FinishToStart => "PR_FS",
                LinkType::StartToStart => "PR_SS",
                LinkType::FinishToFinish => "PR_FF",
                LinkType::StartToFinish => "PR_SF",
            };
            let LagValue::Time { minutes, .. } = link.lag.value else {
                return Err(invalid("percentage lag"));
            };
            if link.lag.basis == TimeBasis::Elapsed {
                return Err(invalid("elapsed lag"));
            }
            let _ = write!(
                out,
                "%R\t{index}\t1\t1\t{}\t{}\t{kind}\t{}\r\n",
                t.uid().get(),
                link.predecessor.get(),
                hours(minutes.tenths(), 600)?
            );
        }
    }
    out.push_str("%T\tRSRC\r\n%F\trsrc_id\trsrc_short_name\trsrc_name\trsrc_type\r\n");
    let resources: BTreeSet<_> = project
        .resources
        .iter()
        .filter(|r| r.uid().get() != 0 && matches!(r.kind, ResourceKind::Work) && !r.name.is_empty())
        .map(Resource::uid)
        .collect();
    for r in project.resources.iter().filter(|r| resources.contains(&r.uid())) {
        let id = r.uid().get();
        let kind = if saved(&r.extras, "rsrc_type") == Some("RT_Equip") {
            "RT_Equip"
        } else {
            "RT_Labor"
        };
        let _ = write!(out, "%R\t{id}\tR{id}\t{}\t{kind}\r\n", clean(&r.name));
    }
    out.push_str("%T\tRSRCRATE\r\n%F\trsrc_rate_id\trsrc_id\tstart_date\tmax_qty_per_hr\tcost_per_qty\r\n");
    for r in project.resources.iter().filter(|r| resources.contains(&r.uid())) {
        let id = r.uid().get();
        let start = saved(&r.extras, "start_date")
            .map(clean)
            .unwrap_or_else(|| date(plan.project_start.min(project.effective_status_date())));
        let rate = r.standard_rate;
        let price = if rate.per == RateUnit::Hour || rate.amount == Money::ZERO {
            number::to_text(rate.amount.get(), 2)
        } else {
            return Err(invalid("P6 requires hourly rates"));
        };
        let _ = write!(
            out,
            "%R\t{id}\t{id}\t{start}\t{}\t{price}\r\n",
            number::to_text(r.max_units.get(), 4)
        );
    }
    out.push_str("%T\tTASKRSRC\r\n%F\ttaskrsrc_id\tproj_id\ttask_id\trsrc_id\ttarget_qty_per_hr\ttarget_qty\r\n");
    let mut next_id = project.assignments.max_uid().map_or(0, |id| id.get());
    for a in project.assignments.iter().filter(|a| activities.contains_key(&a.task)) {
        let Some(resource) = a.resource.filter(|r| resources.contains(r)).map(|r| r.get()) else {
            continue;
        };
        if milestones.contains(&a.task) {
            continue;
        }
        let id = if a.uid().get() == 0 {
            next_id = next_id
                .checked_add(1)
                .ok_or_else(|| invalid("assignment id overflow"))?;
            next_id
        } else {
            a.uid().get()
        };
        let _ = write!(
            out,
            "%R\t{}\t1\t{}\t{resource}\t{}\t{}\r\n",
            id,
            a.task.get(),
            number::to_text(a.units.get(), 4),
            hours(a.work.milli(), 60000)?
        );
    }
    out.push_str("%E\r\n");
    Ok(out)
}
