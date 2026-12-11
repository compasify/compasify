use std::collections::HashMap;

use laravel::model::create;
use serde_json::Value;

use crate::actions::importer::{
    ImportSummary, ensure_project_allows_issue_type, insert_issue_link_if_missing, parse_link_type,
    resolve_or_create_issue_type, resolve_or_create_org_user, resolve_or_create_priority, resolve_or_create_project,
    resolve_or_create_status, update_import_progress,
};
use crate::actions::issues::create::{CreateIssueParams, create_issue_with_options};
use crate::models::{ActivityAction, Comment, ImportJob, Issue, IssueActivity, Project, ProjectTemplate, User};
use crate::services::tiptap;

pub async fn run_jira_csv_import(job: &mut ImportJob, raw_bytes: &[u8]) -> laravel::Result<ImportSummary> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::Headers)
        .from_reader(raw_bytes);

    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| laravel::Error::msg(format!("Invalid CSV headers: {e}")))?
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();

    let records: Vec<csv::StringRecord> = reader
        .records()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| laravel::Error::msg(format!("Failed parsing CSV rows: {e}")))?;

    let org_id = job.organization_id;
    let starter = User::find_or_fail(job.started_by).await?;
    let mut summary = ImportSummary::default();
    let mut errors: Vec<String> = Vec::new();
    let mut users_cache: HashMap<String, User> = HashMap::new();
    let mut projects_cache: HashMap<String, Project> = HashMap::new();
    let mut imported_by_key: HashMap<String, Issue> = HashMap::new();
    let mut pending_links: Vec<(u64, String, String)> = Vec::new();

    let default_proj_key = job
        .mapping_config
        .get("default_project_key")
        .and_then(Value::as_str)
        .unwrap_or("CSV")
        .to_owned();
    let default_proj_name = job
        .mapping_config
        .get("default_project_name")
        .and_then(Value::as_str)
        .map(str::to_owned);

    let total = records.len().max(1);
    for (idx, row) in records.into_iter().enumerate() {
        let get_first = |candidates: &[&str]| -> Option<String> {
            for c in candidates {
                if let Some(pos) = headers.iter().position(|h| h == c)
                    && let Some(val) = row.get(pos)
                {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_owned());
                    }
                }
            }
            None
        };

        let get_all = |candidates: &[&str]| -> Vec<String> {
            let mut out = Vec::new();
            for (pos, h) in headers.iter().enumerate() {
                if candidates.contains(&h.as_str())
                    && let Some(val) = row.get(pos)
                {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        out.push(trimmed.to_owned());
                    }
                }
            }
            out
        };

        let summary_text = match get_first(&["summary", "title"]) {
            Some(s) => s,
            None => {
                errors.push(format!("Row {}: missing Summary", idx + 2));
                continue;
            }
        };

        let old_key = get_first(&["issue key", "issue_key", "key"]).unwrap_or_else(|| format!("CSV-{}", idx + 1));
        let pkey = get_first(&["project key", "project_key"])
            .or_else(|| old_key.split('-').next().map(str::to_owned))
            .unwrap_or_else(|| default_proj_key.clone());
        let pname = get_first(&["project name", "project_name"]).or_else(|| default_proj_name.clone());

        let project = resolve_or_create_project(
            org_id,
            &pkey,
            pname.as_deref(),
            ProjectTemplate::Scrum,
            &starter,
            &mut projects_cache,
            &mut summary,
        )
        .await?;

        let issue_type_name = get_first(&["issue type", "issuetype", "type"]).unwrap_or_else(|| "Task".to_owned());
        let issue_type = resolve_or_create_issue_type(org_id, &issue_type_name).await?;
        let project = ensure_project_allows_issue_type(project, issue_type.id, &mut projects_cache).await?;

        let status_name = get_first(&["status"]).unwrap_or_else(|| "To Do".to_owned());
        let status = resolve_or_create_status(org_id, &status_name).await?;

        let priority_name = get_first(&["priority"]).unwrap_or_else(|| "Medium".to_owned());
        let priority = resolve_or_create_priority(org_id, &priority_name).await?;

        let reporter = if let Some(rep) = get_first(&["reporter"]) {
            resolve_or_create_org_user(org_id, &rep, None, &mut users_cache, &mut summary)
                .await?
                .unwrap_or_else(|| starter.clone())
        } else {
            starter.clone()
        };

        let assignee_id = if let Some(ass) = get_first(&["assignee"]) {
            resolve_or_create_org_user(org_id, &ass, None, &mut users_cache, &mut summary)
                .await?
                .map(|u| u.id)
        } else {
            None
        };

        let description_json = get_first(&["description"]).map(|d| tiptap::plain_text_to_doc(&d));
        let mut labels = Vec::new();
        for lval in get_all(&["labels", "label"]) {
            for part in lval.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()) {
                labels.push(part.to_owned());
            }
        }
        let story_points = get_first(&["story points", "story_points", "custom field (story points)"])
            .and_then(|s| s.parse::<f64>().ok());

        let created = create_issue_with_options(
            CreateIssueParams {
                project,
                reporter: reporter.clone(),
                issue_type_id: issue_type.id,
                status_id: Some(status.id),
                priority_id: Some(priority.id),
                summary: summary_text,
                description_json,
                assignee_id,
                team_id: None,
                parent_id: None,
                epic_id: None,
                story_points,
                original_estimate_minutes: None,
                start_date: None,
                due_date: None,
                labels,
                component_ids: Vec::new(),
                fix_version_ids: Vec::new(),
                affects_version_ids: Vec::new(),
                automation_depth: 1,
            },
            None,
            serde_json::Map::new(),
            None,
        )
        .await?;

        summary.issues_imported += 1;
        summary.key_map.insert(old_key.clone(), created.key.clone());

        for raw_comment in get_all(&["comment", "comments"]) {
            // Jira CSV comments sometimes look like "2026-01-01;author;Comment body"
            let (author_opt, body_text) = parse_jira_csv_comment(&raw_comment);
            if body_text.is_empty() {
                continue;
            }
            let comment_author = if let Some(ao) = author_opt {
                resolve_or_create_org_user(org_id, &ao, None, &mut users_cache, &mut summary)
                    .await?
                    .unwrap_or_else(|| reporter.clone())
            } else {
                reporter.clone()
            };
            let doc = tiptap::plain_text_to_doc(&body_text);
            create!(Comment {
                issue_id: created.id,
                author_id: comment_author.id,
                body_json: doc,
                body_text: &body_text,
            })
            .await?;
            create!(IssueActivity {
                issue_id: created.id,
                actor_id: Some(comment_author.id),
                action: ActivityAction::Commented,
                field_name: Some("comment"),
                new_display: Some(body_text.chars().take(180).collect::<String>()),
                created_at: laravel::now(),
            })
            .await?;
            summary.comments_imported += 1;
        }

        for (pos, h) in headers.iter().enumerate() {
            if h.contains("issue link")
                && let Some(target_key) = row.get(pos).map(str::trim).filter(|s| !s.is_empty())
            {
                pending_links.push((created.id, target_key.to_owned(), h.clone()));
            }
        }

        imported_by_key.insert(old_key, created);

        if idx % 5 == 0 || idx + 1 == total {
            let pct = 20 + (((idx + 1) * 70) / total) as i32;
            update_import_progress(job, pct.min(90), &summary, &errors).await?;
        }
    }

    for (src_id, target_key, link_col) in pending_links {
        if let Some(target) = imported_by_key.get(&target_key)
            && insert_issue_link_if_missing(src_id, target.id, parse_link_type(&link_col), starter.id).await?
        {
            summary.links_imported += 1;
        }
    }

    update_import_progress(job, 100, &summary, &errors).await?;
    Ok(summary)
}

fn parse_jira_csv_comment(raw: &str) -> (Option<String>, String) {
    let parts: Vec<&str> = raw.splitn(3, ';').collect();
    if parts.len() == 3 && !parts[1].trim().is_empty() && !parts[2].trim().is_empty() {
        return (Some(parts[1].trim().to_owned()), parts[2].trim().to_owned());
    }
    (None, raw.trim().to_owned())
}
