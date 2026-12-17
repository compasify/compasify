//! Offline Jira archive (Backup JSON, REST Search JSON, CSV) parsing and
//! provenance extraction. Produces normalized records for the host importer
//! without touching any database or host framework types.

use serde::{Deserialize, de::IgnoredAny};
use serde_json::Value;

use crate::normalize_site;

pub const MAX_ATTACHMENT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ATTACHMENTS_PER_ISSUE: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArchiveTemplate {
    Scrum,
    Kanban,
}

#[derive(Clone, Debug)]
pub enum ArchiveDescription {
    PlainText(String),
    RichDoc(Value),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveProvenance {
    pub site: String,
    pub project: i64,
    pub issue: i64,
}

#[derive(Clone, Debug)]
pub struct ArchiveUser {
    pub identifier: String,
    pub display_name: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArchiveProject {
    pub key: String,
    pub name: Option<String>,
    pub template: ArchiveTemplate,
    pub lead_identifier: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArchiveComment {
    pub author_identifier: Option<String>,
    pub body: String,
}

#[derive(Clone, Debug)]
pub struct ArchiveAttachment {
    pub filename: String,
    pub mime_type: String,
    pub content: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ArchiveLink {
    pub source_key: String,
    pub target_key: String,
    pub link_type: String,
}

#[derive(Clone, Debug)]
pub struct ArchiveIssue {
    pub old_key: String,
    pub project_key: String,
    pub project_name: Option<String>,
    pub summary: String,
    pub issue_type: String,
    pub status: Option<String>,
    pub priority: String,
    pub reporter_identifier: Option<String>,
    pub reporter_display_name: Option<String>,
    pub assignee_identifier: Option<String>,
    pub assignee_display_name: Option<String>,
    pub description: Option<ArchiveDescription>,
    pub labels: Vec<String>,
    pub story_points: Option<f64>,
    pub parent_old_key: Option<String>,
    pub provenance: Option<ArchiveProvenance>,
    pub comments: Vec<ArchiveComment>,
    pub attachments: Vec<ArchiveAttachment>,
    pub links: Vec<ArchiveLink>,
}

#[derive(Clone, Debug, Default)]
pub struct JiraArchive {
    pub users: Vec<ArchiveUser>,
    pub projects: Vec<ArchiveProject>,
    pub issues: Vec<ArchiveIssue>,
    pub top_links: Vec<ArchiveLink>,
    pub parse_errors: Vec<String>,
}

pub fn parse_jira_json(
    raw_bytes: &[u8],
    default_project_key: &str,
    default_project_name: Option<&str>,
) -> Result<JiraArchive, String> {
    let root: Value = serde_json::from_slice(raw_bytes).map_err(|e| format!("Invalid Jira JSON payload: {e}"))?;
    let unique = unique_fields(raw_bytes);

    let mut archive = JiraArchive::default();

    if let Some(users) = root.get("users").and_then(Value::as_array) {
        for u in users {
            let identifier = u
                .get("email")
                .or_else(|| u.get("emailAddress"))
                .or_else(|| u.get("name"))
                .or_else(|| u.get("accountId"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let display_name = u
                .get("displayName")
                .or_else(|| u.get("fullname"))
                .or_else(|| u.get("name"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            archive.users.push(ArchiveUser {
                identifier,
                display_name,
            });
        }
    }

    let mut issue_records: Vec<(Option<&Value>, &Value)> = Vec::new();
    if let Some(projects) = root.get("projects").and_then(Value::as_array) {
        for proj in projects {
            let key = proj.get("key").and_then(Value::as_str).unwrap_or("IMP").to_owned();
            let name = proj.get("name").and_then(Value::as_str).map(str::to_owned);
            let template = match proj
                .get("template")
                .or_else(|| proj.get("type"))
                .and_then(Value::as_str)
                .map(|s| s.to_ascii_lowercase())
                .as_deref()
            {
                Some("kanban") => ArchiveTemplate::Kanban,
                _ => ArchiveTemplate::Scrum,
            };
            let lead_identifier = proj.get("lead").and_then(Value::as_str).map(str::to_owned);
            archive.projects.push(ArchiveProject {
                key,
                name,
                template,
                lead_identifier,
            });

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

    for (idx, (parent, raw_issue)) in issue_records.into_iter().enumerate() {
        let fallback_pkey = parent.map(|proj| proj.get("key").and_then(Value::as_str).unwrap_or("IMP"));
        let fields = raw_issue.get("fields").unwrap_or(raw_issue);
        let old_key = raw_issue
            .get("key")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("IMP-{}", idx + 1));

        let project_key = fields
            .pointer("/project/key")
            .and_then(Value::as_str)
            .or_else(|| fields.get("project").and_then(Value::as_str))
            .or(fallback_pkey)
            .or_else(|| old_key.split('-').next())
            .unwrap_or(default_project_key)
            .to_owned();

        let project_name = fields
            .pointer("/project/name")
            .and_then(Value::as_str)
            .or(default_project_name)
            .map(str::to_owned);

        let summary = fields
            .get("summary")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Imported Issue")
            .to_owned();

        let issue_type = fields
            .pointer("/issuetype/name")
            .and_then(Value::as_str)
            .or_else(|| fields.get("issueType").and_then(Value::as_str))
            .or_else(|| fields.get("type").and_then(Value::as_str))
            .unwrap_or("Task")
            .to_owned();

        let status = fields
            .pointer("/status/name")
            .and_then(Value::as_str)
            .or_else(|| fields.get("status").and_then(Value::as_str))
            .map(str::to_owned);

        let priority = fields
            .pointer("/priority/name")
            .and_then(Value::as_str)
            .or_else(|| fields.get("priority").and_then(Value::as_str))
            .unwrap_or("Medium")
            .to_owned();

        let reporter_identifier = fields
            .pointer("/reporter/emailAddress")
            .and_then(Value::as_str)
            .or_else(|| fields.pointer("/reporter/name").and_then(Value::as_str))
            .or_else(|| fields.get("reporter").and_then(Value::as_str))
            .map(str::to_owned);
        let reporter_display_name = fields
            .pointer("/reporter/displayName")
            .and_then(Value::as_str)
            .map(str::to_owned);

        let assignee_identifier = fields
            .pointer("/assignee/emailAddress")
            .and_then(Value::as_str)
            .or_else(|| fields.pointer("/assignee/name").and_then(Value::as_str))
            .or_else(|| fields.get("assignee").and_then(Value::as_str))
            .map(str::to_owned);
        let assignee_display_name = fields
            .pointer("/assignee/displayName")
            .and_then(Value::as_str)
            .map(str::to_owned);

        let description = fields.get("description").and_then(|d| {
            if let Some(s) = d.as_str() {
                if s.trim().is_empty() {
                    None
                } else {
                    Some(ArchiveDescription::PlainText(s.to_owned()))
                }
            } else if d.is_object() {
                Some(ArchiveDescription::RichDoc(d.clone()))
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

        let parent_old_key = fields
            .pointer("/parent/key")
            .and_then(Value::as_str)
            .or_else(|| fields.get("parentKey").and_then(Value::as_str))
            .map(str::to_owned);

        let provenance = if unique {
            json_provenance(raw_issue, parent)
        } else {
            None
        };

        let mut comments = Vec::new();
        let comment_arr = raw_issue
            .get("comments")
            .and_then(Value::as_array)
            .or_else(|| fields.pointer("/comment/comments").and_then(Value::as_array));
        if let Some(items) = comment_arr {
            for c in items {
                let body = c.get("body").and_then(Value::as_str).map(str::trim).unwrap_or("");
                if body.is_empty() {
                    continue;
                }
                let author_identifier = c
                    .pointer("/author/emailAddress")
                    .and_then(Value::as_str)
                    .or_else(|| c.get("author").and_then(Value::as_str))
                    .map(str::to_owned);
                comments.push(ArchiveComment {
                    author_identifier,
                    body: body.to_owned(),
                });
            }
        }

        let mut attachments = Vec::new();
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
                    .unwrap_or("application/octet-stream")
                    .to_owned();
                let content: Vec<u8> = if let Some(b64) = att.get("contentBase64").and_then(Value::as_str) {
                    match decode_base64_capped(b64, MAX_ATTACHMENT_BYTES) {
                        Ok(decoded) => decoded,
                        Err(msg) => {
                            archive
                                .parse_errors
                                .push(format!("Attachment '{filename}' on {old_key}: {msg}"));
                            continue;
                        }
                    }
                } else if let Some(raw_text) = att.get("content").and_then(Value::as_str) {
                    if raw_text.len() > MAX_ATTACHMENT_BYTES {
                        archive
                            .parse_errors
                            .push(format!("Attachment '{filename}' on {old_key} exceeds 16 MB size limit"));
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
                attachments.push(ArchiveAttachment {
                    filename,
                    mime_type,
                    content,
                });
            }
        }

        let mut links = Vec::new();
        if let Some(raw_links) = raw_issue.get("links").and_then(Value::as_array) {
            for l in raw_links {
                if let Some(target_key) = l.get("targetKey").or_else(|| l.get("target")).and_then(Value::as_str) {
                    let link_type = l.get("type").and_then(Value::as_str).unwrap_or("relates_to").to_owned();
                    links.push(ArchiveLink {
                        source_key: old_key.clone(),
                        target_key: target_key.to_owned(),
                        link_type,
                    });
                }
            }
        }
        if let Some(ilinks) = fields.get("issuelinks").and_then(Value::as_array) {
            for l in ilinks {
                if let Some(target_key) = l.pointer("/outwardIssue/key").and_then(Value::as_str) {
                    let link_type = l
                        .pointer("/type/name")
                        .and_then(Value::as_str)
                        .unwrap_or("relates_to")
                        .to_owned();
                    links.push(ArchiveLink {
                        source_key: old_key.clone(),
                        target_key: target_key.to_owned(),
                        link_type,
                    });
                }
            }
        }

        archive.issues.push(ArchiveIssue {
            old_key,
            project_key,
            project_name,
            summary,
            issue_type,
            status,
            priority,
            reporter_identifier,
            reporter_display_name,
            assignee_identifier,
            assignee_display_name,
            description,
            labels,
            story_points,
            parent_old_key,
            provenance,
            comments,
            attachments,
            links,
        });
    }

    if let Some(top_links) = root.get("links").and_then(Value::as_array) {
        for l in top_links {
            let Some(sk) = l.get("sourceKey").and_then(Value::as_str) else {
                continue;
            };
            let Some(tk) = l.get("targetKey").and_then(Value::as_str) else {
                continue;
            };
            let lt = l.get("type").and_then(Value::as_str).unwrap_or("relates_to");
            archive.top_links.push(ArchiveLink {
                source_key: sk.to_owned(),
                target_key: tk.to_owned(),
                link_type: lt.to_owned(),
            });
        }
    }

    Ok(archive)
}

pub fn parse_jira_csv(
    raw_bytes: &[u8],
    default_project_key: &str,
    default_project_name: Option<&str>,
) -> Result<JiraArchive, String> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::Headers)
        .from_reader(raw_bytes);

    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| format!("Invalid CSV headers: {e}"))?
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();

    let records: Vec<csv::StringRecord> = reader
        .records()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed parsing CSV rows: {e}"))?;

    let mut archive = JiraArchive::default();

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

        let Some(summary) = get_first(&["summary", "title"]) else {
            archive.parse_errors.push(format!("Row {}: missing Summary", idx + 2));
            continue;
        };

        let old_key = get_first(&["issue key", "issue_key", "key"]).unwrap_or_else(|| format!("CSV-{}", idx + 1));
        let project_key = get_first(&["project key", "project_key"])
            .or_else(|| old_key.split('-').next().map(str::to_owned))
            .unwrap_or_else(|| default_project_key.to_owned());
        let project_name =
            get_first(&["project name", "project_name"]).or_else(|| default_project_name.map(str::to_owned));

        let issue_type = get_first(&["issue type", "issuetype", "type"]).unwrap_or_else(|| "Task".to_owned());
        let status = get_first(&["status"]);
        let priority = get_first(&["priority"]).unwrap_or_else(|| "Medium".to_owned());
        let reporter_identifier = get_first(&["reporter"]);
        let assignee_identifier = get_first(&["assignee"]);
        let description = get_first(&["description"]).map(ArchiveDescription::PlainText);

        let mut labels = Vec::new();
        for lval in get_all(&["labels", "label"]) {
            for part in lval.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()) {
                labels.push(part.to_owned());
            }
        }
        let story_points = get_first(&["story points", "story_points", "custom field (story points)"])
            .and_then(|s| s.parse::<f64>().ok());

        let provenance = csv_provenance(&headers, &row);

        let mut comments = Vec::new();
        for raw_comment in get_all(&["comment", "comments"]) {
            let (author_identifier, body) = parse_jira_csv_comment(&raw_comment);
            if !body.is_empty() {
                comments.push(ArchiveComment {
                    author_identifier,
                    body,
                });
            }
        }

        let mut links = Vec::new();
        for (pos, h) in headers.iter().enumerate() {
            if h.contains("issue link")
                && let Some(target_key) = row.get(pos).map(str::trim).filter(|s| !s.is_empty())
            {
                links.push(ArchiveLink {
                    source_key: old_key.clone(),
                    target_key: target_key.to_owned(),
                    link_type: h.clone(),
                });
            }
        }

        archive.issues.push(ArchiveIssue {
            old_key,
            project_key,
            project_name,
            summary,
            issue_type,
            status,
            priority,
            reporter_identifier,
            reporter_display_name: None,
            assignee_identifier,
            assignee_display_name: None,
            description,
            labels,
            story_points,
            parent_old_key: None,
            provenance,
            comments,
            attachments: Vec::new(),
            links,
        });
    }

    Ok(archive)
}

fn parse_jira_csv_comment(raw: &str) -> (Option<String>, String) {
    let parts: Vec<&str> = raw.splitn(3, ';').collect();
    if parts.len() == 3 && !parts[1].trim().is_empty() && !parts[2].trim().is_empty() {
        return (Some(parts[1].trim().to_owned()), parts[2].trim().to_owned());
    }
    (None, raw.trim().to_owned())
}

fn id(input: &str) -> Option<i64> {
    let value = input.parse::<i64>().ok()?;
    (value > 0 && input == value.to_string()).then_some(value)
}

fn json_id(input: &Value) -> Option<i64> {
    input.as_i64().filter(|n| *n > 0).or_else(|| id(input.as_str()?))
}

fn site(url: &str, kind: &str, id: i64) -> Option<String> {
    // Match the entire REST resource, not an arbitrary occurrence of the ID.
    // Normalize only after separating the exact suffix; never request the URL.
    let (base, path) = url.rsplit_once("/rest/api/")?;
    let (api, resource) = path.split_once('/')?;
    if !matches!(api, "2" | "3")
        || resource != format!("{kind}/{id}")
        || base.ends_with('/')
        || base.contains("/rest/api/")
    {
        return None;
    }
    normalize_site(base).ok()
}

// Value keeps only the last duplicate object field. Check the identity-bearing
// structure independently, ignoring issue contents; on ambiguity only the
// receipts lose their identity, not the legacy import itself.
fn unique_fields(raw: &[u8]) -> bool {
    #[derive(Deserialize)]
    struct Shape {
        #[serde(rename = "id")]
        _id: Option<IgnoredAny>,
        #[serde(rename = "self")]
        _url: Option<IgnoredAny>,
        #[serde(rename = "key")]
        _key: Option<IgnoredAny>,
        #[serde(rename = "fields")]
        _fields: Option<Box<Shape>>,
        #[serde(rename = "project")]
        _project: Option<Box<Shape>>,
        #[serde(rename = "issues")]
        _issues: Option<Vec<Shape>>,
        #[serde(rename = "projects")]
        _projects: Option<Vec<Shape>>,
    }
    match raw.iter().find(|b| !b.is_ascii_whitespace()).copied() {
        Some(b'[') => serde_json::from_slice::<Vec<Shape>>(raw).is_ok(),
        _ => serde_json::from_slice::<Shape>(raw).is_ok(),
    }
}

fn json_provenance(row: &Value, parent: Option<&Value>) -> Option<ArchiveProvenance> {
    if row.get("key")?.as_str()?.trim().is_empty() {
        return None;
    }
    let issue = json_id(row.get("id")?)?;
    let origin = site(row.get("self")?.as_str()?, "issue", issue)?;
    let mut project = None;
    for p in [row.pointer("/fields/project"), row.get("project"), parent]
        .into_iter()
        .flatten()
    {
        if let Some(value) = p.get("id") {
            let current = json_id(value)?;
            if project.is_some_and(|previous| previous != current) {
                return None;
            }
            project = Some(current);
        }
        if let Some(url) = p.get("self")
            && site(url.as_str()?, "project", project?)? != origin
        {
            return None;
        }
    }
    Some(ArchiveProvenance {
        site: origin,
        project: project?,
        issue,
    })
}

fn csv_provenance(headers: &[String], row: &csv::StringRecord) -> Option<ArchiveProvenance> {
    let one = |names: &[&str]| {
        let mut indices = headers.iter().enumerate().filter(|(_, h)| names.contains(&h.as_str()));
        let value = row.get(indices.next()?.0)?.trim();
        (indices.next().is_none() && !value.is_empty()).then_some(value)
    };
    one(&["issue key", "issue_key", "key"])?;
    let issue = id(one(&["issue id", "issue_id"])?)?;
    Some(ArchiveProvenance {
        site: site(one(&["self", "issue self", "issue_self"])?, "issue", issue)?,
        project: id(one(&["project id", "project_id"])?)?,
        issue,
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jira_json_with_provenance_comments_and_links() {
        let raw = br#"{
            "projects": [{
                "id": 700,
                "key": "LEG",
                "name": "Legacy",
                "issues": [{
                    "id": 91,
                    "key": "LEG-1",
                    "self": "https://example.atlassian.net/rest/api/3/issue/91",
                    "fields": {
                        "summary": "Migrate board",
                        "priority": { "name": "High" },
                        "labels": ["core"]
                    },
                    "comments": [{ "author": "alice@example.com", "body": "Ready" }],
                    "links": [{ "targetKey": "LEG-2", "type": "blocks" }]
                }]
            }]
        }"#;
        let archive = parse_jira_json(raw, "IMP", None).expect("parse json");
        assert_eq!(archive.projects.len(), 1);
        assert_eq!(archive.issues.len(), 1);
        let issue = &archive.issues[0];
        assert_eq!(issue.old_key, "LEG-1");
        assert_eq!(issue.summary, "Migrate board");
        assert_eq!(issue.comments.len(), 1);
        assert_eq!(issue.links.len(), 1);
        assert_eq!(
            issue.provenance,
            Some(ArchiveProvenance {
                site: "https://example.atlassian.net/".to_owned(),
                project: 700,
                issue: 91,
            })
        );
    }

    #[test]
    fn parses_jira_csv_comments_and_missing_summary() {
        let csv = b"Issue key,Summary,Comment,Issue id,Project id,Self\nLEG-1,First,2026-01-01;alice@example.com;Hello,91,700,https://example.atlassian.net/rest/api/2/issue/91\nLEG-2,,ignored,,,\n";
        let archive = parse_jira_csv(csv, "CSV", None).expect("parse csv");
        assert_eq!(archive.issues.len(), 1);
        assert_eq!(archive.parse_errors.len(), 1);
        assert_eq!(
            archive.issues[0].comments[0].author_identifier.as_deref(),
            Some("alice@example.com")
        );
        assert_eq!(archive.issues[0].comments[0].body, "Hello");
        assert!(archive.issues[0].provenance.is_some());
    }
}
