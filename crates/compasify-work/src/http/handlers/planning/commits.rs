use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use laravel::validation::{ValidRequest, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::models::{
    ActivityAction, Issue, IssueActivity, IssuePolicy, Project, ProjectPolicy, ScheduleCommitBatch,
    ScheduleCommitSource, Status, User,
};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[derive(Clone, Debug, Serialize)]
pub struct ScheduleCommitChangeInput {
    pub issue_id: u64,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub leveling_delay_minutes: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CommitScheduleInput {
    pub source_kind: ScheduleCommitSource,
    #[validate(max_length(240))]
    pub summary: Option<String>,
    pub changes: Vec<ScheduleCommitChangeInput>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct StoredCommitSnapshot {
    start_date: Option<Date>,
    due_date: Option<Date>,
    leveling_delay_minutes: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct StoredCommitChange {
    issue_id: u64,
    key: String,
    before: StoredCommitSnapshot,
    after: StoredCommitSnapshot,
}

fn generate_undo_token(project_id: u64, actor_id: u64) -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut hasher = Sha256::new();
    hasher.update(project_id.to_be_bytes());
    hasher.update(actor_id.to_be_bytes());
    hasher.update(laravel::now().to_string().as_bytes());
    hasher.update(seq.to_be_bytes());
    let digest = hasher.finalize();
    format!("scb_{}", hex::encode(&digest[..16]))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<CommitScheduleInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    if project.is_archived() {
        return Err(laravel::abort(403));
    }
    let (form, request) = input.into_parts();
    if form.changes.is_empty() {
        invalid!(changes => "Select at least one schedule change to apply.");
    }
    if form.changes.len() > 2_000 {
        invalid!(changes => "At most 2,000 changes can be applied in one schedule commit.");
    }

    let mut seen = HashSet::with_capacity(form.changes.len());
    for item in &form.changes {
        if !seen.insert(item.issue_id) {
            invalid!(changes => "Duplicate issue_id in schedule commit payload.");
        }
        if item.leveling_delay_minutes.is_some_and(|v| v < 0) {
            invalid!(changes => "Leveling delay cannot be negative.");
        }
        if let (Some(start), Some(end)) = (item.start_date, item.due_date)
            && end < start
        {
            invalid!(changes => "Due date cannot be earlier than start date.");
        }
    }

    let (batch, applied_count) = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        let ids: Vec<u64> = form.changes.iter().map(|c| c.issue_id).collect();
        let issues = Issue::query()
            .filter(
                Issue::id.is_in(&ids)
                    & Issue::project_id.eq(project.id)
                    & Issue::organization_id.eq(project.organization_id)
                    & Issue::deleted_at.is_null()
                    & Issue::archived_at.is_null(),
            )
            .get()
            .await?;

        let mut issue_map: HashMap<u64, Issue> = issues.into_iter().map(|i| (i.id, i)).collect();
        if issue_map.len() != ids.len() {
            invalid!(changes => "One or more selected issues do not belong to this active project.");
        }

        for issue in issue_map.values() {
            user.authorize(IssuePolicy::update, issue).await?;
        }

        let mut recorded_changes = Vec::new();
        for change in &form.changes {
            let mut issue = issue_map.remove(&change.issue_id).or_abort(404)?;
            let before = StoredCommitSnapshot {
                start_date: issue.start_date,
                due_date: issue.due_date,
                leveling_delay_minutes: issue.leveling_delay_minutes,
            };
            let next_start = change.start_date;
            let next_due = change.due_date;
            let next_delay = change.leveling_delay_minutes.unwrap_or(issue.leveling_delay_minutes);
            let after = StoredCommitSnapshot {
                start_date: next_start,
                due_date: next_due,
                leveling_delay_minutes: next_delay,
            };

            if before.start_date == after.start_date
                && before.due_date == after.due_date
                && before.leveling_delay_minutes == after.leveling_delay_minutes
            {
                continue;
            }

            let issue_key = issue.key.clone();
            update!(issue {
                start_date: next_start,
                due_date: next_due,
                leveling_delay_minutes: next_delay,
            })
            .await?;

            if before.start_date != after.start_date {
                create!(IssueActivity {
                    issue_id: issue.id,
                    actor_id: Some(user.id),
                    action: ActivityAction::Updated,
                    field_name: Some("start_date"),
                    old_value: before.start_date.map(|d| json!(d.to_string())),
                    new_value: after.start_date.map(|d| json!(d.to_string())),
                    old_display: before.start_date.map(|d| d.to_string()),
                    new_display: after.start_date.map(|d| d.to_string()),
                    created_at: laravel::now(),
                })
                .await?;
            }
            if before.due_date != after.due_date {
                create!(IssueActivity {
                    issue_id: issue.id,
                    actor_id: Some(user.id),
                    action: ActivityAction::Updated,
                    field_name: Some("due_date"),
                    old_value: before.due_date.map(|d| json!(d.to_string())),
                    new_value: after.due_date.map(|d| json!(d.to_string())),
                    old_display: before.due_date.map(|d| d.to_string()),
                    new_display: after.due_date.map(|d| d.to_string()),
                    created_at: laravel::now(),
                })
                .await?;
            }
            if before.leveling_delay_minutes != after.leveling_delay_minutes {
                create!(IssueActivity {
                    issue_id: issue.id,
                    actor_id: Some(user.id),
                    action: ActivityAction::Updated,
                    field_name: Some("leveling_delay_minutes"),
                    old_value: Some(json!(before.leveling_delay_minutes)),
                    new_value: Some(json!(after.leveling_delay_minutes)),
                    old_display: Some(format!("{}m", before.leveling_delay_minutes)),
                    new_display: Some(format!("{}m", after.leveling_delay_minutes)),
                    created_at: laravel::now(),
                })
                .await?;
            }

            recorded_changes.push(StoredCommitChange {
                issue_id: issue.id,
                key: issue_key,
                before,
                after,
            });
        }

        if recorded_changes.is_empty() {
            invalid!(changes => "Selected issues already match the proposed schedule dates.");
        }

        let undo_token = generate_undo_token(project.id, user.id);
        let summary = form
            .summary
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("Applied {} schedule updates", recorded_changes.len()));
        let applied_count = recorded_changes.len();

        let batch = create!(ScheduleCommitBatch {
            project_id: project.id,
            actor_id: user.id,
            source_kind: form.source_kind,
            undo_token: undo_token.clone(),
            changes_json: json!(recorded_changes),
            summary: Some(summary.clone()),
            created_at: laravel::now(),
        })
        .await?;

        AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "planning",
            "schedule_commit.applied",
            Some("project"),
            Some(project.id),
            summary,
            json!({
                "batch_id": batch.id,
                "source_kind": form.source_kind,
                "applied_count": applied_count,
                "undo_token": undo_token,
            }),
            None,
        )
        .await?;

        Ok::<(ScheduleCommitBatch, usize), laravel::Error>((batch, applied_count))
    })
    .await?;

    let payload = json!({
        "id": batch.id,
        "undoToken": batch.undo_token,
        "sourceKind": batch.source_kind,
        "appliedCount": applied_count,
        "summary": batch.summary,
        "createdAt": batch.created_at,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(payload).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn undo(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Params((_project_param, undo_token)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    if project.is_archived() {
        return Err(laravel::abort(403));
    }

    let reverted_count = db::transaction(async |_| {
        let project = project.lock_for_planning().await?;
        let Some(mut batch) = ScheduleCommitBatch::first_where(
            ScheduleCommitBatch::project_id.eq(project.id) & ScheduleCommitBatch::undo_token.eq(&undo_token),
        )
        .await?
        else {
            return Err(laravel::abort(404));
        };

        if batch.undone_at.is_some() {
            invalid!(undo_token => "This schedule commit has already been undone.");
        }

        let changes: Vec<StoredCommitChange> = serde_json::from_value(batch.changes_json.clone()).unwrap_or_default();
        let ids: Vec<u64> = changes.iter().map(|c| c.issue_id).collect();
        let issues = Issue::query()
            .filter(
                Issue::id.is_in(&ids)
                    & Issue::project_id.eq(project.id)
                    & Issue::deleted_at.is_null(),
            )
            .get()
            .await?;
        let mut issue_map: HashMap<u64, Issue> = issues.into_iter().map(|i| (i.id, i)).collect();

        for issue in issue_map.values() {
            user.authorize(IssuePolicy::update, issue).await?;
        }

        let mut reverted = 0usize;
        for change in &changes {
            let Some(mut issue) = issue_map.remove(&change.issue_id) else {
                continue;
            };
            let current_start = issue.start_date;
            let current_due = issue.due_date;
            let current_delay = issue.leveling_delay_minutes;
            update!(issue {
                start_date: change.before.start_date,
                due_date: change.before.due_date,
                leveling_delay_minutes: change.before.leveling_delay_minutes,
            })
            .await?;
            if current_start != change.before.start_date {
                create!(IssueActivity {
                    issue_id: issue.id,
                    actor_id: Some(user.id),
                    action: ActivityAction::Updated,
                    field_name: Some("start_date"),
                    old_value: current_start.map(|d| json!(d.to_string())),
                    new_value: change.before.start_date.map(|d| json!(d.to_string())),
                    old_display: current_start.map(|d| d.to_string()),
                    new_display: change.before.start_date.map(|d| d.to_string()),
                    created_at: laravel::now(),
                })
                .await?;
            }
            if current_due != change.before.due_date {
                create!(IssueActivity {
                    issue_id: issue.id,
                    actor_id: Some(user.id),
                    action: ActivityAction::Updated,
                    field_name: Some("due_date"),
                    old_value: current_due.map(|d| json!(d.to_string())),
                    new_value: change.before.due_date.map(|d| json!(d.to_string())),
                    old_display: current_due.map(|d| d.to_string()),
                    new_display: change.before.due_date.map(|d| d.to_string()),
                    created_at: laravel::now(),
                })
                .await?;
            }
            if current_delay != change.before.leveling_delay_minutes {
                create!(IssueActivity {
                    issue_id: issue.id,
                    actor_id: Some(user.id),
                    action: ActivityAction::Updated,
                    field_name: Some("leveling_delay_minutes"),
                    old_value: Some(json!(current_delay)),
                    new_value: Some(json!(change.before.leveling_delay_minutes)),
                    old_display: Some(format!("{current_delay}m")),
                    new_display: Some(format!("{}m", change.before.leveling_delay_minutes)),
                    created_at: laravel::now(),
                })
                .await?;
            }
            reverted += 1;
        }

        update!(batch {
            undone_at: Some(laravel::now()),
            undone_by: Some(user.id),
        })
        .await?;

        AuditLogger::record(
            project.organization_id,
            Some(user.id),
            "planning",
            "schedule_commit.undone",
            Some("project"),
            Some(project.id),
            format!("Undid schedule commit ({reverted} issues reverted)"),
            json!({
                "batch_id": batch.id,
                "undo_token": undo_token,
                "reverted_count": reverted,
            }),
            None,
        )
        .await?;

        Ok::<usize, laravel::Error>(reverted)
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "revertedCount": reverted_count, "undone": true })).into_response());
    }
    Ok(Redirect::back().into_response())
}

#[laravel::query]
pub struct JournalSnapshotQuery {
    pub at: Option<String>,
}

fn parse_snapshot_timestamp(raw: &str) -> Result<Timestamp, &'static str> {
    let trimmed = raw.trim();
    if let Ok(ts) = trimmed.parse::<Timestamp>() {
        return Ok(ts);
    }
    if let Ok(date) = trimmed.parse::<Date>() {
        let iso = format!("{date}T23:59:59Z");
        return iso.parse::<Timestamp>().map_err(|_| "Invalid snapshot timestamp.");
    }
    Err("Provide a valid ISO timestamp or YYYY-MM-DD date.")
}

fn extract_date_str(val: Option<&Value>) -> Option<String> {
    val.and_then(|v| v.as_str()).map(ToOwned::to_owned)
}

fn extract_u64(val: Option<&Value>) -> Option<u64> {
    val.and_then(|v| v.as_u64())
}

/// Reconstructs each visible issue's `start_date`, `due_date`, and `status` at
/// any historical timestamp by rewinding `issue_activities` recorded after `at`.
pub async fn journal_snapshot(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<JournalSnapshotQuery>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let raw_at = query.at.as_deref().unwrap_or_default();
    let target_ts = match parse_snapshot_timestamp(raw_at) {
        Ok(ts) => ts,
        Err(message) => invalid!(at => message),
    };

    let issues = super::visible(&user, &project).await?;
    let ids: Vec<u64> = issues.iter().map(|i| i.id).collect();

    let mut activities_by_issue: HashMap<u64, Vec<IssueActivity>> = HashMap::new();
    if !ids.is_empty() {
        let activities = IssueActivity::query()
            .filter(
                IssueActivity::issue_id.is_in(&ids)
                    & IssueActivity::created_at.gt(target_ts)
                    & IssueActivity::field_name.is_in(["start_date", "due_date", "status_id"]),
            )
            .order_by(IssueActivity::created_at.desc())
            .order_by(IssueActivity::id.desc())
            .get()
            .await?;
        for act in activities {
            activities_by_issue.entry(act.issue_id).or_default().push(act);
        }
    }

    let statuses: HashMap<u64, String> = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .get()
        .await?
        .into_iter()
        .map(|s| (s.id, s.name))
        .collect();

    let mut snapshots = Vec::with_capacity(issues.len());
    for issue in &issues {
        if issue.created_at > target_ts {
            snapshots.push(json!({
                "id": issue.id,
                "existed": false,
                "start": Value::Null,
                "end": Value::Null,
                "statusId": Value::Null,
                "statusName": Value::Null,
            }));
            continue;
        }
        let mut start = issue.start_date.map(|d| d.to_string());
        let mut end = issue.due_date.map(|d| d.to_string());
        let mut status_id = issue.status_id;

        if let Some(acts) = activities_by_issue.get(&issue.id) {
            for act in acts {
                match act.field_name.as_deref() {
                    Some("start_date") => {
                        start = extract_date_str(act.old_value.as_ref());
                    }
                    Some("due_date") => {
                        end = extract_date_str(act.old_value.as_ref());
                    }
                    Some("status_id") => {
                        if let Some(prev_status) = extract_u64(act.old_value.as_ref()) {
                            status_id = prev_status;
                        }
                    }
                    _ => {}
                }
            }
        }

        snapshots.push(json!({
            "id": issue.id,
            "existed": true,
            "start": start,
            "end": end,
            "statusId": status_id,
            "statusName": statuses.get(&status_id).cloned(),
        }));
    }

    Ok(Json(json!({
        "at": target_ts,
        "snapshots": snapshots,
    }))
    .into_response())
}
