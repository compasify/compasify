use std::collections::HashMap;

use laravel::model::create;
use laravel::storage;
use serde_json::{Value, json};

use crate::actions::importer::{
    ImportSummary, ensure_project_allows_issue_type, import_issue, insert_issue_link_if_missing, parse_link_type,
    resolve_or_create_issue_type, resolve_or_create_org_user, resolve_or_create_priority, resolve_or_create_project,
    update_import_progress,
};
use crate::actions::issues::create::CreateIssueParams;
use crate::models::{
    ActivityAction, Attachment, Comment, ImportJob, Issue, IssueActivity, Project, ProjectTemplate, User,
};
use crate::services::tiptap;

struct PendingLink {
    source_issue_id: u64,
    target_key: String,
    link_type: String,
}

const MAX_ATTACHMENT_BYTES: usize = 16 * 1024 * 1024;
const MAX_ATTACHMENTS_PER_ISSUE: usize = 50;

pub async fn run_jira_json_import(job: &mut ImportJob, raw_bytes: &[u8]) -> laravel::Result<ImportSummary> {
    let root: Value = serde_json::from_slice(raw_bytes)
        .map_err(|e| laravel::Error::msg(format!("Invalid Jira JSON payload: {e}")))?;

    let unique_fields = super::jira_provenance::unique_fields(raw_bytes);
    let org_id = job.organization_id;
    let starter = User::find_or_fail(job.started_by).await?;
    let mut summary = ImportSummary::default();
    let mut errors: Vec<String> = Vec::new();
    let mut users_cache: HashMap<String, User> = HashMap::new();
    let mut projects_cache: HashMap<String, Project> = HashMap::new();
    let mut imported_issues_by_old_key: HashMap<String, Issue> = HashMap::new();
    let mut pending_links: Vec<PendingLink> = Vec::new();

    // 1. Pre-create users if present
    if let Some(users) = root.get("users").and_then(Value::as_array) {
        for u in users {
            let ident = u
                .get("email")
                .or_else(|| u.get("emailAddress"))
                .or_else(|| u.get("name"))
                .or_else(|| u.get("accountId"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let display = u
                .get("displayName")
                .or_else(|| u.get("fullname"))
                .or_else(|| u.get("name"))
                .and_then(Value::as_str);
            if let Err(e) = resolve_or_create_org_user(org_id, ident, display, &mut users_cache, &mut summary).await {
                errors.push(format!("User '{ident}': {e}"));
            }
        }
    }
    update_import_progress(job, 15, &summary, &errors).await?;

    // 2. Collect projects and issues (supporting both Jira Backup JSON & Jira REST Search JSON)
    let mut issue_records: Vec<(Option<&Value>, &Value)> = Vec::new();
    if let Some(projects) = root.get("projects").and_then(Value::as_array) {
        for proj in projects {
            let pkey = proj.get("key").and_then(Value::as_str).unwrap_or("IMP");
            let pname = proj.get("name").and_then(Value::as_str);
            let tpl = match proj
                .get("template")
                .or_else(|| proj.get("type"))
                .and_then(Value::as_str)
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
            {
                Some("kanban") => ProjectTemplate::Kanban,
                _ => ProjectTemplate::Scrum,
            };
            let lead = if let Some(lead_ident) = proj.get("lead").and_then(Value::as_str) {
                resolve_or_create_org_user(org_id, lead_ident, None, &mut users_cache, &mut summary)
                    .await?
                    .unwrap_or_else(|| starter.clone())
            } else {
                starter.clone()
            };

            if let Err(e) =
                resolve_or_create_project(org_id, pkey, pname, tpl, &lead, &mut projects_cache, &mut summary).await
            {
                errors.push(format!("Project '{pkey}': {e}"));
            }

            if let Some(nested_issues) = proj.get("issues").and_then(Value::as_array) {
                for iss in nested_issues {
                    issue_records.push((Some(proj), iss));
                }
            }
        }
    }

    if let Some(top_issues) = root.get("issues").and_then(Value::as_array) {
        for iss in top_issues {
            issue_records.push((None, iss));
        }
    } else if let Some(arr) = root.as_array() {
        for iss in arr {
            issue_records.push((None, iss));
        }
    }

    update_import_progress(job, 30, &summary, &errors).await?;

    let default_proj_key = job
        .mapping_config
        .get("default_project_key")
        .and_then(Value::as_str)
        .unwrap_or("IMP")
        .to_owned();
    let default_proj_name = job
        .mapping_config
        .get("default_project_name")
        .and_then(Value::as_str)
        .map(str::to_owned);

    let total = issue_records.len().max(1);
    for (idx, (parent, raw_issue)) in issue_records.into_iter().enumerate() {
        let fallback_pkey = parent.map(|proj| proj.get("key").and_then(Value::as_str).unwrap_or("IMP"));
        let fields = raw_issue.get("fields").unwrap_or(raw_issue);
        let old_key = raw_issue
            .get("key")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("IMP-{}", idx + 1));

        let pkey = fields
            .pointer("/project/key")
            .and_then(Value::as_str)
            .or_else(|| fields.get("project").and_then(Value::as_str))
            .or(fallback_pkey)
            .or_else(|| old_key.split('-').next())
            .unwrap_or(&default_proj_key);

        let pname = fields
            .pointer("/project/name")
            .and_then(Value::as_str)
            .or(default_proj_name.as_deref());

        let project = match resolve_or_create_project(
            org_id,
            pkey,
            pname,
            ProjectTemplate::Scrum,
            &starter,
            &mut projects_cache,
            &mut summary,
        )
        .await
        {
            Ok(p) => p,
            Err(e) => {
                errors.push(format!("Issue '{old_key}' project error: {e}"));
                continue;
            }
        };

        let summary_text = fields
            .get("summary")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Imported Issue")
            .to_owned();

        let issue_type_name = fields
            .pointer("/issuetype/name")
            .and_then(Value::as_str)
            .or_else(|| fields.get("issueType").and_then(Value::as_str))
            .or_else(|| fields.get("type").and_then(Value::as_str))
            .unwrap_or("Task");
        let issue_type = resolve_or_create_issue_type(org_id, issue_type_name).await?;
        let project = ensure_project_allows_issue_type(project, issue_type.id, &mut projects_cache).await?;

        let status_name = fields
            .pointer("/status/name")
            .and_then(Value::as_str)
            .or_else(|| fields.get("status").and_then(Value::as_str));

        let priority_name = fields
            .pointer("/priority/name")
            .and_then(Value::as_str)
            .or_else(|| fields.get("priority").and_then(Value::as_str))
            .unwrap_or("Medium");
        let priority = resolve_or_create_priority(org_id, priority_name).await?;

        let reporter = if let Some(rep_ident) = fields
            .pointer("/reporter/emailAddress")
            .and_then(Value::as_str)
            .or_else(|| fields.pointer("/reporter/name").and_then(Value::as_str))
            .or_else(|| fields.get("reporter").and_then(Value::as_str))
        {
            resolve_or_create_org_user(
                org_id,
                rep_ident,
                fields.pointer("/reporter/displayName").and_then(Value::as_str),
                &mut users_cache,
                &mut summary,
            )
            .await?
            .unwrap_or_else(|| starter.clone())
        } else {
            starter.clone()
        };

        let assignee_id = if let Some(ass_ident) = fields
            .pointer("/assignee/emailAddress")
            .and_then(Value::as_str)
            .or_else(|| fields.pointer("/assignee/name").and_then(Value::as_str))
            .or_else(|| fields.get("assignee").and_then(Value::as_str))
        {
            resolve_or_create_org_user(
                org_id,
                ass_ident,
                fields.pointer("/assignee/displayName").and_then(Value::as_str),
                &mut users_cache,
                &mut summary,
            )
            .await?
            .map(|u| u.id)
        } else {
            None
        };

        let description_json = fields.get("description").and_then(|d| {
            if let Some(s) = d.as_str() {
                if s.trim().is_empty() {
                    None
                } else {
                    Some(tiptap::plain_text_to_doc(s))
                }
            } else if d.is_object() {
                let text = tiptap::extract_text(d);
                if text.is_empty() {
                    None
                } else {
                    Some(tiptap::plain_text_to_doc(&text))
                }
            } else {
                None
            }
        });

        let labels: Vec<String> = fields
            .get("labels")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();

        let story_points = fields
            .get("storyPoints")
            .or_else(|| fields.get("story_points"))
            .and_then(Value::as_f64);

        let parent_id = fields
            .pointer("/parent/key")
            .and_then(Value::as_str)
            .or_else(|| fields.get("parentKey").and_then(Value::as_str))
            .and_then(|pk| imported_issues_by_old_key.get(pk))
            .map(|p| p.id);

        let Some(created) = import_issue(
            CreateIssueParams {
                project,
                reporter: reporter.clone(),
                issue_type_id: issue_type.id,
                status_id: None,
                priority_id: Some(priority.id),
                summary: summary_text,
                description_json,
                assignee_id,
                team_id: None,
                parent_id,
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
            &starter,
            job.id,
            if unique_fields {
                super::jira_provenance::json(raw_issue, parent)
            } else {
                None
            },
            &old_key,
            status_name,
            &mut errors,
        )
        .await?
        else {
            continue;
        };

        summary.issues_imported += 1;
        summary.key_map.insert(old_key.clone(), created.key.clone());

        // Import comments
        let comment_arr = raw_issue
            .get("comments")
            .and_then(Value::as_array)
            .or_else(|| fields.pointer("/comment/comments").and_then(Value::as_array));
        if let Some(comments) = comment_arr {
            for c in comments {
                let body_text = c.get("body").and_then(Value::as_str).map(str::trim).unwrap_or("");
                if body_text.is_empty() {
                    continue;
                }
                let c_author = if let Some(ca) = c
                    .pointer("/author/emailAddress")
                    .and_then(Value::as_str)
                    .or_else(|| c.get("author").and_then(Value::as_str))
                {
                    resolve_or_create_org_user(org_id, ca, None, &mut users_cache, &mut summary)
                        .await?
                        .unwrap_or_else(|| reporter.clone())
                } else {
                    reporter.clone()
                };
                let doc = tiptap::plain_text_to_doc(body_text);
                create!(Comment {
                    issue_id: created.id,
                    author_id: c_author.id,
                    body_json: doc,
                    body_text,
                })
                .await?;
                create!(IssueActivity {
                    issue_id: created.id,
                    actor_id: Some(c_author.id),
                    action: ActivityAction::Commented,
                    field_name: Some("comment"),
                    new_display: Some(body_text.chars().take(180).collect::<String>()),
                    created_at: laravel::now(),
                })
                .await?;
                summary.comments_imported += 1;
            }
        }

        // Import attachments (sanitized filenames, bounded per-issue count and byte size)
        let att_arr = raw_issue
            .get("attachments")
            .and_then(Value::as_array)
            .or_else(|| fields.get("attachment").and_then(Value::as_array));
        if let Some(atts) = att_arr {
            for att in atts.iter().take(MAX_ATTACHMENTS_PER_ISSUE) {
                let raw_filename = att
                    .get("filename")
                    .or_else(|| att.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("attachment.txt");
                let filename = sanitize_attachment_filename(raw_filename);
                let mime_type = att
                    .get("mimeType")
                    .or_else(|| att.get("mime_type"))
                    .and_then(Value::as_str)
                    .unwrap_or("application/octet-stream");
                let content_bytes: Vec<u8> = if let Some(b64) = att.get("contentBase64").and_then(Value::as_str) {
                    match decode_base64_capped(b64, MAX_ATTACHMENT_BYTES) {
                        Ok(decoded) => decoded,
                        Err(msg) => {
                            errors.push(format!("Attachment '{filename}' on {old_key}: {msg}"));
                            continue;
                        }
                    }
                } else if let Some(raw_text) = att.get("content").and_then(Value::as_str) {
                    if raw_text.len() > MAX_ATTACHMENT_BYTES {
                        errors.push(format!("Attachment '{filename}' on {old_key} exceeds 16 MB size limit"));
                        continue;
                    }
                    raw_text.as_bytes().to_vec()
                } else {
                    format!(
                        "Imported Jira attachment reference: {filename} ({})",
                        att.get("url").and_then(Value::as_str).unwrap_or("no-url")
                    )
                    .into_bytes()
                };
                let size_bytes = content_bytes.len() as i64;
                let path = format!(
                    "attachments/{}/imported_{}_{}",
                    created.id,
                    summary.attachments_imported + 1,
                    filename
                );
                let stored = laravel::db::transaction(async |_| {
                    crate::actions::sync::snapshot::fence::issue_file(&created).await?;
                    if storage::disk("local")?.put(&path, &content_bytes).await.is_err() {
                        return Ok(false);
                    }
                    create!(Attachment {
                        issue_id: created.id,
                        uploader_id: reporter.id,
                        filename: &filename,
                        storage_disk: "local",
                        storage_path: &path,
                        mime_type,
                        size_bytes,
                        created_at: laravel::now(),
                    })
                    .await?;
                    Ok(true)
                })
                .await?;
                if stored {
                    summary.attachments_imported += 1;
                }
            }
        }

        // Collect issue links
        if let Some(links) = raw_issue.get("links").and_then(Value::as_array) {
            for l in links {
                if let Some(target_key) = l.get("targetKey").or_else(|| l.get("target")).and_then(Value::as_str) {
                    let lt = l.get("type").and_then(Value::as_str).unwrap_or("relates_to");
                    pending_links.push(PendingLink {
                        source_issue_id: created.id,
                        target_key: target_key.to_owned(),
                        link_type: lt.to_owned(),
                    });
                }
            }
        }
        if let Some(ilinks) = fields.get("issuelinks").and_then(Value::as_array) {
            for l in ilinks {
                if let Some(target_key) = l.pointer("/outwardIssue/key").and_then(Value::as_str) {
                    let lt = l.pointer("/type/name").and_then(Value::as_str).unwrap_or("relates_to");
                    pending_links.push(PendingLink {
                        source_issue_id: created.id,
                        target_key: target_key.to_owned(),
                        link_type: lt.to_owned(),
                    });
                }
            }
        }

        imported_issues_by_old_key.insert(old_key, created);

        if idx % 5 == 0 || idx + 1 == total {
            let pct = 30 + (((idx + 1) * 55) / total) as i32;
            update_import_progress(job, pct.min(85), &summary, &errors).await?;
        }
    }

    // 3. Top-level links array + pending issue links
    if let Some(top_links) = root.get("links").and_then(Value::as_array) {
        for l in top_links {
            let Some(sk) = l.get("sourceKey").and_then(Value::as_str) else {
                continue;
            };
            let Some(tk) = l.get("targetKey").and_then(Value::as_str) else {
                continue;
            };
            let lt = l.get("type").and_then(Value::as_str).unwrap_or("relates_to");
            if let Some(src) = imported_issues_by_old_key.get(sk) {
                pending_links.push(PendingLink {
                    source_issue_id: src.id,
                    target_key: tk.to_owned(),
                    link_type: lt.to_owned(),
                });
            }
        }
    }

    for pl in pending_links {
        if let Some(target) = imported_issues_by_old_key.get(&pl.target_key)
            && insert_issue_link_if_missing(
                pl.source_issue_id,
                target.id,
                parse_link_type(&pl.link_type),
                starter.id,
            )
            .await?
        {
            summary.links_imported += 1;
        }
    }

    update_import_progress(job, 100, &summary, &errors).await?;
    let _ = json!(null);
    Ok(summary)
}

fn sanitize_attachment_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("attachment.bin").trim();
    let cleaned: String = base
        .replace("..", "_")
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .take(180)
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        "attachment.bin".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn decode_base64_capped(input: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let compact: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if compact.len() > max_bytes.div_ceil(3) * 4 {
        return Err(format!(
            "Attachment exceeds {} MB decoded limit",
            max_bytes / (1024 * 1024)
        ));
    }
    if !compact.len().is_multiple_of(4) {
        return Err("Invalid base64 attachment payload".to_owned());
    }
    let mut out = Vec::with_capacity((compact.len() / 4) * 3);
    for chunk in compact.as_chunks::<4>().0 {
        let mut vals = [0_u8; 4];
        let mut pad = 0_usize;
        for (idx, &b) in chunk.iter().enumerate() {
            if b == b'=' {
                if idx < 2 || (idx == 2 && chunk[3] != b'=') {
                    return Err("Invalid base64 padding".to_owned());
                }
                pad += 1;
                vals[idx] = 0;
            } else {
                vals[idx] = match b {
                    b'A'..=b'Z' => b - b'A',
                    b'a'..=b'z' => b - b'a' + 26,
                    b'0'..=b'9' => b - b'0' + 52,
                    b'+' | b'-' => 62,
                    b'/' | b'_' => 63,
                    _ => return Err("Invalid base64 character".to_owned()),
                };
            }
        }
        out.push((vals[0] << 2) | (vals[1] >> 4));
        if pad < 2 {
            out.push((vals[1] << 4) | (vals[2] >> 2));
        }
        if pad == 0 {
            out.push((vals[2] << 6) | vals[3]);
        }
        if out.len() > max_bytes {
            return Err(format!(
                "Attachment exceeds {} MB decoded limit",
                max_bytes / (1024 * 1024)
            ));
        }
    }
    Ok(out)
}
