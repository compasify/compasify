use std::collections::HashSet;

use laravel::db;
use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::models::{
    Attachment, Comment, IntakeStatus, Issue, IssueLink, IssueLinkType, IssueType, Label, Priority, Project,
    ProjectPolicy, ProjectTriageRule, Sprint, User,
};
use crate::services::tiptap;

#[laravel::input]
#[validate(authenticated)]
pub struct IngestInboxItemInput {
    #[validate(required, max_length(255))]
    pub summary: String,
    pub description: Option<String>,
    pub issue_type_id: Option<u64>,
    pub priority_id: Option<u64>,
    #[validate(max_length(64))]
    pub intake_source: Option<String>,
    #[serde(default)]
    pub intake_metadata: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AcceptInboxItemInput {
    pub issue_type_id: Option<u64>,
    pub priority_id: Option<u64>,
    pub assignee_id: Option<u64>,
    pub sprint_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct MergeInboxItemInput {
    pub target_issue_id: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SnoozeInboxItemInput {
    pub snoozed_until: Option<Timestamp>,
    pub hours: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeclineInboxItemInput {
    #[validate(max_length(1000))]
    pub reason: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreTriageRuleInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[serde(default)]
    pub match_keywords: Value,
    #[validate(max_length(64))]
    pub match_source: Option<String>,
    pub default_assignee_id: Option<u64>,
    pub default_priority_id: Option<u64>,
    #[serde(default)]
    pub default_labels: Value,
    #[serde(default)]
    pub auto_accept: bool,
}

/// Applies matching active `ProjectTriageRule`s to an incoming intake issue
/// (setting default assignee, priority, labels, or auto-accepting into Backlog).
pub async fn apply_triage_rules_to_issue(project: &Project, issue: &mut Issue) -> laravel::Result<bool> {
    let rules = ProjectTriageRule::query()
        .filter(ProjectTriageRule::project_id.eq(project.id) & ProjectTriageRule::is_active.eq(true))
        .order_by(ProjectTriageRule::id.asc())
        .get()
        .await?;

    let haystack = format!(
        "{} {}",
        issue.summary.to_lowercase(),
        issue.description_text.as_deref().unwrap_or("").to_lowercase()
    );
    let mut auto_accepted = false;

    for rule in rules {
        if let Some(ref src) = rule.match_source
            && !src.trim().is_empty()
            && issue.intake_source.as_deref() != Some(src.trim())
        {
            continue;
        }
        let keywords: Vec<String> = rule
            .match_keywords
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if !keywords.is_empty() && !keywords.iter().any(|kw| haystack.contains(kw)) {
            continue;
        }

        if let Some(aid) = rule.default_assignee_id
            && issue.assignee_id.is_none()
        {
            update!(*issue { assignee_id: Some(aid) }).await?;
        }
        if let Some(pid) = rule.default_priority_id {
            update!(*issue { priority_id: pid }).await?;
        }
        if let Some(label_arr) = rule.default_labels.as_array() {
            for lbl in label_arr.iter().filter_map(Value::as_str) {
                let trimmed = lbl.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let label = match Label::first_where(
                    Label::organization_id.eq(project.organization_id) & Label::name.eq(trimmed),
                )
                .await?
                {
                    Some(l) => l,
                    None => {
                        create!(Label {
                            organization_id: project.organization_id,
                            name: trimmed,
                        })
                        .await?
                    }
                };
                let iid = issue.id as i64;
                let lid = label.id as i64;
                let _ = db::query!(
                    "INSERT INTO issue_labels (issue_id, label_id) VALUES ({iid}, {lid}) ON CONFLICT DO NOTHING"
                )
                .statement()
                .await;
            }
        }
        if rule.auto_accept {
            update!(*issue {
                intake_status: Some(IntakeStatus::Accepted),
                snoozed_until: None,
            })
            .await?;
            auto_accepted = true;
        }
    }

    Ok(auto_accepted)
}

fn suggest_duplicates(item: &Issue, active_issues: &[Issue]) -> Vec<Value> {
    let item_words: HashSet<String> = item
        .summary
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_owned)
        .collect();
    if item_words.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, &Issue)> = active_issues
        .iter()
        .filter(|a| a.id != item.id)
        .filter_map(|a| {
            let overlap = a
                .summary
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.len() >= 3 && item_words.contains(*w))
                .count();
            (overlap > 0).then_some((overlap, a))
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored
        .into_iter()
        .take(3)
        .map(|(score, iss)| {
            json!({
                "id": iss.id,
                "key": iss.key,
                "summary": iss.summary,
                "overlap_score": score,
            })
        })
        .collect()
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_create = user.can(ProjectPolicy::create_issues, &project).await?;
    let can_triage = user.can(ProjectPolicy::edit_issues, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let all_project_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_null() & Issue::archived_at.is_null())
        .order_by(Issue::created_at.desc())
        .get()
        .await?;

    let active_issues: Vec<Issue> = all_project_issues
        .iter()
        .filter(|i| i.is_active_work_item())
        .cloned()
        .collect();

    let inbox_items: Vec<Value> = all_project_issues
        .iter()
        .filter(|i| i.intake_status.is_some())
        .map(|i| {
            json!({
                "id": i.id,
                "key": i.key,
                "summary": i.summary,
                "description_text": i.description_text,
                "intake_status": i.intake_status,
                "intake_source": i.intake_source,
                "snoozed_until": i.snoozed_until,
                "declined_reason": i.declined_reason,
                "merged_into_issue_id": i.merged_into_issue_id,
                "intake_metadata": i.intake_metadata,
                "priority_id": i.priority_id,
                "assignee_id": i.assignee_id,
                "created_at": i.created_at,
                "duplicate_suggestions": suggest_duplicates(i, &active_issues),
            })
        })
        .collect();

    let triage_rules = ProjectTriageRule::query()
        .filter(ProjectTriageRule::project_id.eq(project.id))
        .order_by(ProjectTriageRule::id.asc())
        .get()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "items": inbox_items,
            "triage_rules": triage_rules,
            "pending_count": all_project_issues.iter().filter(|i| i.intake_status == Some(IntakeStatus::Pending)).count(),
        }))
        .into_response());
    }

    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank.asc())
        .get()
        .await?;
    let sprints = Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::id.desc())
        .get()
        .await?;
    let active_targets: Vec<Value> = active_issues
        .iter()
        .take(100)
        .map(|i| json!({ "id": i.id, "key": i.key, "summary": i.summary }))
        .collect();

    Ok(inertia::render(
        "Projects/Inbox",
        props! {
            "project" => project,
            "items" => inbox_items,
            "triageRules" => triage_rules,
            "activeTargets" => active_targets,
            "priorities" => priorities,
            "sprints" => sprints,
            "canCreate" => can_create,
            "canTriage" => can_triage,
            "canAdminister" => can_administer,
        },
    )
    .into_response())
}

pub async fn ingest(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<IngestInboxItemInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::create_issues, &project).await?;
    let issue_type_id = match input.issue_type_id {
        Some(id) => id,
        None => {
            IssueType::query()
                .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::is_subtask.eq(false))
                .order_by(IssueType::id.asc())
                .first()
                .await?
                .or_abort(404)?
                .id
        }
    };
    let description_json = input.description.as_deref().map(tiptap::plain_text_to_doc);
    let mut issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: user,
        issue_type_id,
        status_id: None,
        priority_id: input.priority_id,
        summary: input.summary.trim().to_owned(),
        description_json,
        assignee_id: None,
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

    let src = input
        .intake_source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("manual");
    let meta = if input.intake_metadata.is_null() {
        json!({})
    } else {
        input.intake_metadata
    };
    update!(issue {
        intake_status: Some(IntakeStatus::Pending),
        intake_source: Some(src),
        intake_metadata: meta,
    })
    .await?;

    let auto_accepted = apply_triage_rules_to_issue(&project, &mut issue).await?;

    Ok(Created(json!({
        "issue": issue,
        "auto_accepted": auto_accepted,
    })))
}

pub async fn accept(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut issue: Issue,
    Valid(input): Valid<AcceptInboxItemInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(issue.project_id == project.id, 404)?;

    update!(issue {
        intake_status: Some(IntakeStatus::Accepted),
        snoozed_until: None,
        declined_reason: None,
    })
    .await?;
    if let Some(it) = input.issue_type_id {
        update!(issue { issue_type_id: it }).await?;
    }
    if let Some(p) = input.priority_id {
        update!(issue { priority_id: p }).await?;
    }
    if let Some(a) = input.assignee_id {
        update!(issue { assignee_id: Some(a) }).await?;
    }
    if let Some(s) = input.sprint_id {
        update!(issue { sprint_id: Some(s) }).await?;
    }

    Ok(Json(json!({ "issue": issue })))
}

/// Context-Preserving Merge Duplicate: moves Attachments, Watchers, and Comments
/// from the duplicate intake item onto `target_issue_id`, posts the duplicate summary
/// & description as a context comment, links as Duplicates, and marks the intake item Merged.
pub async fn merge(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut issue: Issue,
    Valid(input): Valid<MergeInboxItemInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(issue.project_id == project.id && issue.id != input.target_issue_id, 422)?;
    let target = Issue::find_or_fail(input.target_issue_id).await?;
    laravel::abort_unless(target.project_id == project.id && target.is_active_work_item(), 404)?;

    // 1. Move attachments
    let attachments = Attachment::query()
        .filter(Attachment::issue_id.eq(issue.id))
        .get()
        .await?;
    let moved_attachments = attachments.len();
    for mut att in attachments {
        update!(att { issue_id: target.id }).await?;
    }

    // 2. Move watchers (deduped via SQL)
    let sid = issue.id as i64;
    let tid = target.id as i64;
    let moved_watchers = db::query!(
        "INSERT INTO issue_watchers (issue_id, user_id) SELECT {tid}, user_id FROM issue_watchers WHERE issue_id = {sid} ON CONFLICT DO NOTHING"
    )
    .statement()
    .await?
    .rows_affected() as usize;

    // 3. Move comments
    let comments = Comment::query().filter(Comment::issue_id.eq(issue.id)).get().await?;
    let moved_comments = comments.len();
    for mut c in comments {
        update!(c { issue_id: target.id }).await?;
    }

    // 4. Append merged intake summary/description as a context note on target
    let merge_note = format!(
        "Merged duplicate from Inbox ({}): {}\n\n{}",
        issue.key,
        issue.summary,
        issue.description_text.as_deref().unwrap_or("")
    );
    let _ = create!(Comment {
        issue_id: target.id,
        author_id: user.id,
        body_json: tiptap::plain_text_to_doc(&merge_note),
        body_text: &merge_note,
    })
    .await;

    // 5. Link as Duplicates & mark merged
    let _ = create!(IssueLink {
        source_issue_id: issue.id,
        target_issue_id: target.id,
        link_type: IssueLinkType::Duplicates,
        created_by: user.id,
        created_at: laravel::now(),
    })
    .await;

    update!(issue {
        intake_status: Some(IntakeStatus::Merged),
        merged_into_issue_id: Some(target.id),
        snoozed_until: None,
    })
    .await?;

    Ok(Json(json!({
        "issue": issue,
        "target_issue_id": target.id,
        "moved_attachments": moved_attachments,
        "moved_watchers": moved_watchers,
        "moved_comments": moved_comments,
    })))
}

pub async fn snooze(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut issue: Issue,
    Valid(input): Valid<SnoozeInboxItemInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(issue.project_id == project.id, 404)?;

    let until = input.snoozed_until.unwrap_or_else(|| {
        let hrs = input.hours.unwrap_or(24).max(1);
        laravel::now()
            .timestamp()
            .checked_add(hrs.hours())
            .unwrap_or_else(|_| laravel::now().timestamp())
    });

    update!(issue {
        intake_status: Some(IntakeStatus::Snoozed),
        snoozed_until: Some(until),
    })
    .await?;

    Ok(Json(json!({ "issue": issue })))
}

pub async fn decline(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut issue: Issue,
    Valid(input): Valid<DeclineInboxItemInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(issue.project_id == project.id, 404)?;

    let reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    update!(issue {
        intake_status: Some(IntakeStatus::Declined),
        declined_reason: reason,
        snoozed_until: None,
    })
    .await?;

    Ok(Json(json!({ "issue": issue })))
}

/// Wakes up snoozed inbox items whose `snoozed_until <= now` back to `Pending`.
pub async fn process_due_snoozed_inbox_items(project_id_filter: Option<u64>) -> laravel::Result<usize> {
    let now_ts = laravel::now().timestamp();
    let mut q = Issue::query().filter(
        Issue::intake_status.eq(IntakeStatus::Snoozed)
            & Issue::snoozed_until.is_not_null()
            & Issue::snoozed_until.le(now_ts)
            & Issue::organization_id.is_not_in(compasify_core::services::organization_lifecycle::disabled_ids().await?),
    );
    if let Some(pid) = project_id_filter {
        q = q.filter(Issue::project_id.eq(pid));
    }
    let due = q.get().await?;
    let count = due.len();
    for mut item in due {
        update!(item {
            intake_status: Some(IntakeStatus::Pending),
            snoozed_until: None,
        })
        .await?;
    }
    Ok(count)
}

pub async fn unsnooze_due(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let count = process_due_snoozed_inbox_items(Some(project.id)).await?;
    Ok(Json(json!({ "unsnoozed_count": count })))
}

pub async fn store_rule(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreTriageRuleInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let rule = create!(ProjectTriageRule {
        organization_id: project.organization_id,
        project_id: project.id,
        name: input.name.trim(),
        is_active: true,
        match_keywords: if input.match_keywords.is_array() {
            input.match_keywords
        } else {
            json!([])
        },
        match_source: input.match_source.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        default_assignee_id: input.default_assignee_id,
        default_priority_id: input.default_priority_id,
        default_labels: if input.default_labels.is_array() {
            input.default_labels
        } else {
            json!([])
        },
        auto_accept: input.auto_accept,
    })
    .await?;
    Ok(Created(json!({ "rule": rule })))
}

pub async fn destroy_rule(
    Authenticated(user): Authenticated<User>,
    project: Project,
    rule: ProjectTriageRule,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    laravel::abort_unless(rule.project_id == project.id, 404)?;
    rule.delete().await?;
    Ok(Json(json!({ "deleted": true })))
}
