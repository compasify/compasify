//! Pure parser and catalog summarizer for staged Redmine issue JSON rows
//! (both list summaries from `/issues.json` and detailed rows from `/issues/{id}.json`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedId {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedJournal {
    pub id: i64,
    pub author: Option<NamedId>,
    pub notes: String,
    pub private_notes: bool,
    pub created_on: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedRelation {
    pub issue_id: i64,
    pub issue_to_id: i64,
    pub relation_type: String,
    pub delay: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedAttachment {
    pub id: i64,
    pub filename: String,
    pub filesize: Option<u64>,
    pub content_type: Option<String>,
    pub content_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct StagedIssue {
    pub id: i64,
    pub project_id: i64,
    pub project_name: Option<String>,
    pub tracker: NamedId,
    pub status: NamedId,
    pub priority: NamedId,
    pub author: Option<NamedId>,
    pub assigned_to: Option<NamedId>,
    pub parent_id: Option<i64>,
    pub subject: String,
    pub description: Option<String>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub estimated_hours: Option<f64>,
    pub done_ratio: Option<i32>,
    pub has_detail: bool,
    pub journals: Vec<StagedJournal>,
    pub relations: Vec<StagedRelation>,
    pub attachments: Vec<StagedAttachment>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct InventoryCatalog {
    pub projects: Vec<NamedId>,
    pub trackers: Vec<NamedId>,
    pub statuses: Vec<NamedId>,
    pub priorities: Vec<NamedId>,
    pub users: Vec<NamedId>,
    pub total_issues: usize,
    pub detailed_issues: usize,
}

fn named_ref(value: Option<&Value>, fallback_id: i64, fallback_name: &str) -> NamedId {
    let Some(obj) = value.and_then(Value::as_object) else {
        return NamedId {
            id: fallback_id,
            name: fallback_name.to_owned(),
        };
    };
    let id = obj
        .get("id")
        .and_then(Value::as_i64)
        .filter(|n| *n > 0)
        .unwrap_or(fallback_id);
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{fallback_name} #{id}"));
    NamedId { id, name }
}

fn opt_named_ref(value: Option<&Value>) -> Option<NamedId> {
    let obj = value?.as_object()?;
    let id = obj.get("id").and_then(Value::as_i64).filter(|n| *n > 0)?;
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("User #{id}"));
    Some(NamedId { id, name })
}

fn opt_non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn parse_staged_issue(body: &Value, fallback_project_id: i64, has_detail: bool) -> Result<StagedIssue, String> {
    let id = body
        .get("id")
        .and_then(Value::as_i64)
        .filter(|n| *n > 0)
        .ok_or_else(|| "Missing Redmine issue ID".to_owned())?;

    let project_id = body
        .pointer("/project/id")
        .and_then(Value::as_i64)
        .filter(|n| *n > 0)
        .unwrap_or(fallback_project_id);
    let project_name = opt_non_empty_str(body.pointer("/project/name"));

    let tracker = named_ref(body.get("tracker"), 0, "Tracker");
    let status = named_ref(body.get("status"), 0, "Status");
    let priority = named_ref(body.get("priority"), 0, "Priority");
    let author = opt_named_ref(body.get("author"));
    let assigned_to = opt_named_ref(body.get("assigned_to"));
    let parent_id = body.pointer("/parent/id").and_then(Value::as_i64).filter(|n| *n > 0);

    let subject = opt_non_empty_str(body.get("subject")).unwrap_or_else(|| format!("Redmine #{id}"));
    let description = body
        .get("description")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned);
    let start_date = opt_non_empty_str(body.get("start_date"));
    let due_date = opt_non_empty_str(body.get("due_date"));
    let estimated_hours = body
        .get("estimated_hours")
        .and_then(Value::as_f64)
        .filter(|h| h.is_finite() && *h >= 0.0);
    let done_ratio = body
        .get("done_ratio")
        .and_then(Value::as_i64)
        .and_then(|d| i32::try_from(d).ok())
        .filter(|d| (0..=100).contains(d));

    let mut journals = Vec::new();
    if let Some(items) = body.get("journals").and_then(Value::as_array) {
        for j in items {
            let Some(jid) = j.get("id").and_then(Value::as_i64).filter(|n| *n > 0) else {
                continue;
            };
            let notes = j.get("notes").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if notes.is_empty() {
                continue;
            }
            let private_notes = j.get("private_notes").and_then(Value::as_bool).unwrap_or(false);
            journals.push(StagedJournal {
                id: jid,
                author: opt_named_ref(j.get("user")),
                notes: notes.to_owned(),
                private_notes,
                created_on: opt_non_empty_str(j.get("created_on")),
            });
        }
    }

    let mut relations = Vec::new();
    if let Some(items) = body.get("relations").and_then(Value::as_array) {
        for rel in items {
            let Some(src) = rel.get("issue_id").and_then(Value::as_i64).filter(|n| *n > 0) else {
                continue;
            };
            let Some(dst) = rel.get("issue_to_id").and_then(Value::as_i64).filter(|n| *n > 0) else {
                continue;
            };
            if src == dst {
                continue;
            }
            let rtype = opt_non_empty_str(rel.get("relation_type")).unwrap_or_else(|| "relates".to_owned());
            let delay = rel
                .get("delay")
                .and_then(Value::as_i64)
                .and_then(|d| i32::try_from(d).ok())
                .filter(|d| *d >= 0);
            relations.push(StagedRelation {
                issue_id: src,
                issue_to_id: dst,
                relation_type: rtype,
                delay,
            });
        }
    }

    let mut attachments = Vec::new();
    if let Some(items) = body.get("attachments").and_then(Value::as_array) {
        for att in items.iter().take(200) {
            let Some(aid) = att.get("id").and_then(Value::as_i64).filter(|n| *n > 0) else {
                continue;
            };
            let Some(filename) = opt_non_empty_str(att.get("filename")) else {
                continue;
            };
            let filesize = att.get("filesize").and_then(Value::as_u64);
            let content_type = opt_non_empty_str(att.get("content_type"));
            let content_url = opt_non_empty_str(att.get("content_url"));
            attachments.push(StagedAttachment {
                id: aid,
                filename,
                filesize,
                content_type,
                content_url,
            });
        }
    }

    Ok(StagedIssue {
        id,
        project_id,
        project_name,
        tracker,
        status,
        priority,
        author,
        assigned_to,
        parent_id,
        subject,
        description,
        start_date,
        due_date,
        estimated_hours,
        done_ratio,
        has_detail,
        journals,
        relations,
        attachments,
    })
}

pub fn summarize_inventory(issues: &[StagedIssue], known_projects: &[(i64, String)]) -> InventoryCatalog {
    let mut projects: BTreeMap<i64, String> = known_projects.iter().cloned().collect();
    let mut trackers: BTreeMap<i64, String> = BTreeMap::new();
    let mut statuses: BTreeMap<i64, String> = BTreeMap::new();
    let mut priorities: BTreeMap<i64, String> = BTreeMap::new();
    let mut users: BTreeMap<i64, String> = BTreeMap::new();
    let mut detailed_issues = 0usize;

    for issue in issues {
        if issue.has_detail {
            detailed_issues += 1;
        }
        if let Some(name) = &issue.project_name {
            projects.entry(issue.project_id).or_insert_with(|| name.clone());
        } else {
            projects
                .entry(issue.project_id)
                .or_insert_with(|| format!("Project #{}", issue.project_id));
        }
        trackers
            .entry(issue.tracker.id)
            .or_insert_with(|| issue.tracker.name.clone());
        statuses
            .entry(issue.status.id)
            .or_insert_with(|| issue.status.name.clone());
        priorities
            .entry(issue.priority.id)
            .or_insert_with(|| issue.priority.name.clone());
        if let Some(u) = &issue.author {
            users.entry(u.id).or_insert_with(|| u.name.clone());
        }
        if let Some(u) = &issue.assigned_to {
            users.entry(u.id).or_insert_with(|| u.name.clone());
        }
        for j in &issue.journals {
            if let Some(u) = &j.author {
                users.entry(u.id).or_insert_with(|| u.name.clone());
            }
        }
    }

    let to_vec = |map: BTreeMap<i64, String>| {
        map.into_iter()
            .map(|(id, name)| NamedId { id, name })
            .collect::<Vec<_>>()
    };

    InventoryCatalog {
        projects: to_vec(projects),
        trackers: to_vec(trackers),
        statuses: to_vec(statuses),
        priorities: to_vec(priorities),
        users: to_vec(users),
        total_issues: issues.len(),
        detailed_issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_redmine_detail_and_summarizes_catalog() {
        let raw = json!({
            "id": 501,
            "project": { "id": 83, "name": "ACME Platform" },
            "tracker": { "id": 1, "name": "Bug" },
            "status": { "id": 2, "name": "In Progress" },
            "priority": { "id": 4, "name": "High" },
            "author": { "id": 10, "name": "Alice" },
            "assigned_to": { "id": 11, "name": "Bob" },
            "parent": { "id": 500 },
            "subject": "Fix timeout",
            "description": "Details here",
            "start_date": "2026-01-01",
            "due_date": "2026-01-10",
            "estimated_hours": 4.5,
            "journals": [
                { "id": 1, "user": { "id": 11, "name": "Bob" }, "notes": "Investigating", "private_notes": false },
                { "id": 2, "user": { "id": 11, "name": "Bob" }, "notes": "   ", "private_notes": false },
                { "id": 3, "user": { "id": 10, "name": "Alice" }, "notes": "Internal", "private_notes": true }
            ],
            "relations": [
                { "id": 9, "issue_id": 501, "issue_to_id": 502, "relation_type": "blocks", "delay": null }
            ]
        });

        let issue = parse_staged_issue(&raw, 83, true).expect("parse issue");
        assert_eq!(issue.id, 501);
        assert_eq!(issue.project_id, 83);
        assert_eq!(issue.parent_id, Some(500));
        assert_eq!(issue.journals.len(), 2);
        assert!(!issue.journals[0].private_notes);
        assert!(issue.journals[1].private_notes);
        assert_eq!(issue.relations.len(), 1);
        assert_eq!(issue.relations[0].relation_type, "blocks");

        let catalog = summarize_inventory(&[issue], &[(83, "ACME Platform".to_owned())]);
        assert_eq!(catalog.total_issues, 1);
        assert_eq!(catalog.detailed_issues, 1);
        assert_eq!(catalog.trackers.len(), 1);
        assert_eq!(catalog.statuses.len(), 1);
        assert_eq!(catalog.priorities.len(), 1);
        assert_eq!(catalog.users.len(), 2);
    }
}
