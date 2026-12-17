use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_user_issue_with_options};
use crate::actions::issues::dependencies::closes_cycle;
use crate::models::{
    Issue, IssueLink, IssueLinkType, IssuePolicy, IssueType, IssueWebLink, Project, ProjectPolicy, User,
};
use crate::services::issue_security::IssueSecurityService;

const MAX_SUMMARY_LEN: usize = 500;
const MAX_CLONED_SUBTASKS: usize = 50;

#[laravel::input]
#[validate(authenticated)]
pub struct CloneIssueInput {
    #[validate(max_length(500))]
    pub summary: Option<String>,
    pub include_subtasks: Option<bool>,
    pub include_links: Option<bool>,
    pub link_to_source: Option<bool>,
    pub redirect_back: Option<bool>,
}

#[derive(db::FromRow)]
struct NameRow {
    name: String,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        input.to_owned()
    } else {
        input.chars().take(max_chars).collect()
    }
}

async fn load_label_names(issue_id: u64) -> laravel::Result<Vec<String>> {
    let iid = issue_id as i64;
    let rows = db::query!(
        "SELECT l.name
         FROM labels l
         JOIN issue_labels il ON il.label_id = l.id
         WHERE il.issue_id = {iid}
         ORDER BY l.name ASC"
    )
    .select_as::<NameRow>()
    .await?;
    Ok(rows.into_iter().map(|r| r.name).collect())
}

async fn load_pivot_ids(table: &str, issue_id: u64) -> laravel::Result<Vec<u64>> {
    let iid = issue_id as i64;
    let rows = match table {
        "issue_components" => {
            db::query!("SELECT component_id AS id FROM issue_components WHERE issue_id = {iid}")
                .select_as::<IdRow>()
                .await?
        }
        "issue_fix_versions" => {
            db::query!("SELECT version_id AS id FROM issue_fix_versions WHERE issue_id = {iid}")
                .select_as::<IdRow>()
                .await?
        }
        "issue_affects_versions" => {
            db::query!("SELECT version_id AS id FROM issue_affects_versions WHERE issue_id = {iid}")
                .select_as::<IdRow>()
                .await?
        }
        _ => Vec::new(),
    };
    Ok(rows.into_iter().map(|r| r.id as u64).collect())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<CloneIssueInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let project = Project::find_or_fail(issue.project_id).await?;
    user.authorize(ProjectPolicy::create_issues, &project).await?;

    let (form, request) = input.into_parts();
    let summary = match form.summary {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                invalid!(summary => "Summary is required.");
            }
            truncate_chars(trimmed, MAX_SUMMARY_LEN)
        }
        None => truncate_chars(&format!("CLONE - {}", issue.summary.trim()), MAX_SUMMARY_LEN),
    };

    let source_type = IssueType::find_or_fail(issue.issue_type_id).await?;
    let is_subtask = source_type.is_subtask || source_type.hierarchy_level == 0;
    let can_assign = user.can(ProjectPolicy::assign_issues, &project).await?;
    let can_link = user.can(IssuePolicy::link, &issue).await?;

    let labels = load_label_names(issue.id).await?;
    let component_ids = load_pivot_ids("issue_components", issue.id).await?;
    let fix_version_ids = load_pivot_ids("issue_fix_versions", issue.id).await?;
    let affects_version_ids = load_pivot_ids("issue_affects_versions", issue.id).await?;
    let custom_fields = match &issue.custom_fields {
        Value::Object(map) => map.clone(),
        _ => serde_json::Map::new(),
    };

    let cloned = create_user_issue_with_options(
        CreateIssueParams {
            project: project.clone(),
            reporter: user.clone(),
            issue_type_id: issue.issue_type_id,
            status_id: None,
            priority_id: Some(issue.priority_id),
            summary,
            description_json: issue.description_json.clone(),
            assignee_id: if can_assign { issue.assignee_id } else { None },
            team_id: issue.team_id,
            parent_id: if is_subtask { issue.parent_id } else { None },
            epic_id: issue.epic_id,
            story_points: issue.story_points,
            original_estimate_minutes: issue.original_estimate_minutes,
            start_date: issue.start_date,
            due_date: issue.due_date,
            labels,
            component_ids,
            fix_version_ids,
            affects_version_ids,
            automation_depth: 0,
        },
        None,
        custom_fields,
        issue.security_level_id,
    )
    .await?;

    let link_to_source = form.link_to_source.unwrap_or(true);
    let include_links = form.include_links.unwrap_or(false);
    let include_subtasks = form.include_subtasks.unwrap_or(false);

    if can_link && link_to_source {
        let _ = create!(IssueLink {
            source_issue_id: cloned.id,
            target_issue_id: issue.id,
            link_type: IssueLinkType::Clones,
            created_by: user.id,
            created_at: laravel::now(),
        })
        .await;
    }

    if can_link && include_links {
        let existing_links = IssueLink::query()
            .filter(IssueLink::source_issue_id.eq(issue.id) | IssueLink::target_issue_id.eq(issue.id))
            .get()
            .await?;
        let mut seen: HashSet<(u64, u64, &'static str)> = HashSet::new();
        if link_to_source {
            seen.insert((cloned.id, issue.id, "clones"));
        }
        for link in existing_links {
            let (src_id, dst_id, other_id) = if link.source_issue_id == issue.id {
                (cloned.id, link.target_issue_id, link.target_issue_id)
            } else {
                (link.source_issue_id, cloned.id, link.source_issue_id)
            };
            if src_id == dst_id || other_id == issue.id || other_id == cloned.id {
                continue;
            }
            let Some(other) = Issue::find(other_id).await? else {
                continue;
            };
            if other.organization_id != issue.organization_id
                || other.deleted_at.is_some()
                || !user.can(IssuePolicy::view, &other).await?
            {
                continue;
            }
            let kind_key = match link.link_type {
                IssueLinkType::Blocks => "blocks",
                IssueLinkType::Precedes => "precedes",
                IssueLinkType::CopiedTo => "copied_to",
                IssueLinkType::Clones => "clones",
                IssueLinkType::Duplicates => "duplicates",
                IssueLinkType::RelatesTo => "relates_to",
                IssueLinkType::Causes => "causes",
            };
            if !seen.insert((src_id, dst_id, kind_key)) {
                continue;
            }
            if matches!(link.link_type, IssueLinkType::Blocks | IssueLinkType::Precedes) {
                let (src_issue, dst_issue) = if src_id == cloned.id {
                    (&cloned, &other)
                } else {
                    (&other, &cloned)
                };
                if closes_cycle(src_issue, dst_issue, false).await.unwrap_or(true) {
                    continue;
                }
            }
            let _ = create!(IssueLink {
                source_issue_id: src_id,
                target_issue_id: dst_id,
                link_type: link.link_type,
                delay_days: link.delay_days,
                created_by: user.id,
                created_at: laravel::now(),
            })
            .await;
        }

        let web_links = IssueWebLink::query()
            .filter(IssueWebLink::issue_id.eq(issue.id))
            .order_by(IssueWebLink::id.asc())
            .get()
            .await?;
        for wl in web_links {
            let _ = create!(IssueWebLink {
                issue_id: cloned.id,
                url: &wl.url,
                title: &wl.title,
                created_by: user.id,
                created_at: laravel::now(),
            })
            .await;
        }
    }

    let mut subtasks_cloned = 0usize;
    if include_subtasks && !is_subtask {
        let raw_children = Issue::query()
            .filter(
                Issue::project_id.eq(issue.project_id)
                    & Issue::parent_id.eq(issue.id)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
            .order_by(Issue::rank.asc())
            .order_by(Issue::id.asc())
            .limit(MAX_CLONED_SUBTASKS as u64)
            .get()
            .await?;
        let visible_children =
            IssueSecurityService::filter_visible_issues(&user, issue.organization_id, raw_children).await?;
        let org_types: HashMap<u64, IssueType> = IssueType::query()
            .filter(IssueType::organization_id.eq(issue.organization_id))
            .get()
            .await?
            .into_iter()
            .map(|t| (t.id, t))
            .collect();
        for child in visible_children {
            let Some(child_type) = org_types.get(&child.issue_type_id) else {
                continue;
            };
            if !child_type.is_subtask && child_type.hierarchy_level != 0 {
                continue;
            }
            let child_labels = load_label_names(child.id).await?;
            let child_cf = match &child.custom_fields {
                Value::Object(map) => map.clone(),
                _ => serde_json::Map::new(),
            };
            if create_user_issue_with_options(
                CreateIssueParams {
                    project: project.clone(),
                    reporter: user.clone(),
                    issue_type_id: child.issue_type_id,
                    status_id: None,
                    priority_id: Some(child.priority_id),
                    summary: child.summary,
                    description_json: child.description_json,
                    assignee_id: if can_assign { child.assignee_id } else { None },
                    team_id: child.team_id,
                    parent_id: Some(cloned.id),
                    epic_id: cloned.epic_id,
                    story_points: child.story_points,
                    original_estimate_minutes: child.original_estimate_minutes,
                    start_date: child.start_date,
                    due_date: child.due_date,
                    labels: child_labels,
                    component_ids: Vec::new(),
                    fix_version_ids: Vec::new(),
                    affects_version_ids: Vec::new(),
                    automation_depth: 0,
                },
                None,
                child_cf,
                child.security_level_id,
            )
            .await
            .is_ok()
            {
                subtasks_cloned += 1;
            }
        }
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({
            "id": cloned.id,
            "key": cloned.key,
            "summary": cloned.summary,
            "url": format!("/browse/{}", cloned.key),
            "subtasks_cloned": subtasks_cloned,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("Cloned {} to {}.", issue.key, cloned.key))?;
    if form.redirect_back == Some(true) {
        return Ok(Redirect::back().into_response());
    }
    Ok(Redirect::to(format!("/browse/{}", cloned.key)).into_response())
}
