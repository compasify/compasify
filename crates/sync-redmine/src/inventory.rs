use std::collections::{BTreeMap, BTreeSet};

use integration_sync::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Client, Failure, Result};

const MAX_ITEMS: usize = 10_000;
const MAX_BYTES: usize = 24 * 1024 * 1024;
const PAGE: usize = 100;
const MAX_PASSES: usize = 4;

#[derive(Deserialize, Serialize, Eq, PartialEq)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    #[serde(default)]
    pub is_public: Option<bool>,
}

#[derive(Deserialize, Serialize)]
pub struct Discovery {
    pub version: Option<String>,
    pub capabilities: BTreeMap<String, String>,
    pub projects: Vec<Project>,
    pub plaintext: bool,
}

impl Discovery {
    /// Flattening a selected subtree is a preview operation. Only the explicit,
    /// deduplicated IDs confirmed by the operator are used for subsequent scans.
    pub fn approve(&self, requested: &[i64]) -> Result<Vec<i64>> {
        let ids: BTreeSet<_> = requested.iter().copied().collect();
        if ids.is_empty()
            || ids.len() > 100
            || requested.len() > 1000
            || !ids.iter().all(|id| self.projects.iter().any(|p| p.id == *id))
        {
            return Err(Failure::Configuration);
        }
        Ok(ids.into_iter().collect())
    }
}

#[derive(Clone, Copy)]
pub struct Window {
    pub previous: Option<Timestamp>,
    pub upper: Timestamp,
}

impl Window {
    fn lower(self) -> Result<Option<Timestamp>> {
        if self.previous.is_some_and(|p| p > self.upper) {
            return Err(Failure::Configuration);
        }
        self.previous
            .map(|p| Timestamp::from_second(p.as_second().saturating_sub(120)).map_err(|_| Failure::Configuration))
            .transpose()
    }
}

pub struct SourceRow {
    pub id: i64,
    pub updated_at: Timestamp,
    pub body: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveJournal {
    pub id: i64,
    pub author_id: Option<i64>,
    pub author_name: Option<String>,
    pub notes: String,
    pub private_notes: bool,
    pub created_on: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveIssue {
    pub id: i64,
    pub project_id: i64,
    pub subject: String,
    pub status_id: i64,
    pub lock_version: Option<i64>,
    pub updated_on: Timestamp,
    pub journals: Vec<LiveJournal>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveIssueUpdate {
    pub subject: Option<String>,
    pub status_id: Option<i64>,
    pub notes: Option<String>,
    pub lock_version: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WikiPageRow {
    pub title: String,
    pub parent_title: Option<String>,
    pub text: String,
    pub author_id: Option<i64>,
    pub author_name: Option<String>,
    pub updated_on: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimeEntryRow {
    pub id: i64,
    pub issue_id: Option<i64>,
    pub project_id: i64,
    pub user_id: Option<i64>,
    pub user_name: Option<String>,
    pub activity_name: Option<String>,
    pub hours: f64,
    pub comments: Option<String>,
    pub spent_on: Option<String>,
}

fn positive(v: &Value) -> Result<i64> {
    v.as_i64().filter(|n| *n > 0).ok_or(Failure::InvalidResponse)
}

fn source_clock(value: &Value) -> Result<Timestamp> {
    value
        .as_str()
        .and_then(|raw| raw.parse::<Timestamp>().ok())
        .filter(|at| integration_sync::exact_microseconds(*at))
        .ok_or(Failure::InvalidResponse)
}

fn issue(body: Value, project: i64) -> Result<SourceRow> {
    if positive(&body["project"]["id"])? != project {
        return Err(Failure::Inconsistent);
    }
    let id = positive(&body["id"])?;
    let updated_at = source_clock(&body["updated_on"])?;
    if let Some(created) = body.get("created_on") {
        source_clock(created)?;
    }
    Ok(SourceRow { id, updated_at, body })
}

impl Client {
    pub async fn discover(&self) -> Result<Discovery> {
        let (current, version) = self.json("users/current.json", &[]).await?;
        positive(&current["user"]["id"])?;
        let rows = self.stable_pages("projects", &[]).await?;
        let mut projects = Vec::new();
        for (id, row) in rows {
            let name = row["name"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 512)
                .ok_or(Failure::InvalidResponse)?;
            let parent_id = match row.get("parent") {
                Some(v) if !v.is_null() => Some(positive(&v["id"])?),
                _ => None,
            };
            // A browser confirms these exact IDs, so they must round-trip through JS.
            const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
            if id > MAX_SAFE_INTEGER || parent_id.is_some_and(|n| n > MAX_SAFE_INTEGER) {
                return Err(Failure::InvalidResponse);
            }
            projects.push(Project {
                is_public: row["is_public"].as_bool(),
                id,
                name: name.to_owned(),
                parent_id,
            });
        }
        let mut capabilities = BTreeMap::from([
            ("current_user".into(), "read".into()),
            ("projects".into(), "read".into()),
        ]);
        for resource in ["trackers", "issue_statuses"] {
            let capability = match self.json(&format!("{resource}.json"), &[]).await {
                Ok((body, _)) if body[resource].is_array() => "read",
                Ok(_) | Err(Failure::Missing) => "unknown",
                Err(e) => return Err(e),
            };
            capabilities.insert(resource.into(), capability.into());
        }
        // Do not read unapproved projects to guess resource access. No stock
        // Redmine header is assumed, and absence never implies permission.
        for resource in ["issues", "issue_details", "attachments", "time_entries"] {
            capabilities.insert(resource.into(), "unknown".into());
        }
        Ok(Discovery {
            version,
            capabilities,
            projects,
            plaintext: self.plaintext(),
        })
    }

    pub async fn issues(&self, project: i64, window: Window) -> Result<Vec<SourceRow>> {
        if project <= 0 {
            return Err(Failure::Configuration);
        }
        let lower = window.lower()?;
        let mut params = vec![
            ("project_id", project.to_string()),
            ("subproject_id", "!*".into()),
            ("status_id", "*".into()),
            ("sort", "updated_on:asc,id:asc".into()),
        ];
        if let Some(start) = lower {
            // Redmine versions differ in datetime filter precision. Request a
            // conservative day boundary and enforce the exact UTC interval locally.
            let day =
                Timestamp::from_second(start.as_second().saturating_sub(86_400)).map_err(|_| Failure::Configuration)?;
            params.push((
                "updated_on",
                format!(">={}", day.to_string().get(..10).ok_or(Failure::Configuration)?),
            ));
        }
        let mut result = Vec::new();
        for body in self.stable_pages("issues", &params).await?.into_values() {
            let row = issue(body, project)?;
            if row.updated_at <= window.upper && lower.is_none_or(|t| row.updated_at >= t) {
                result.push(row);
            }
        }
        result.sort_unstable_by_key(|row| (row.updated_at, row.id));
        Ok(result)
    }

    pub async fn detail(&self, project: i64, id: i64, upper: Timestamp) -> Result<SourceRow> {
        if project <= 0 || id <= 0 {
            return Err(Failure::Configuration);
        }
        let (mut body, _) = self
            .json(
                &format!("issues/{id}.json"),
                &[("include", "journals,attachments,relations,watchers".into())],
            )
            .await?;
        let row = issue(body.get_mut("issue").ok_or(Failure::InvalidResponse)?.take(), project)?;
        if row.id != id || row.updated_at > upper {
            return Err(Failure::Inconsistent);
        }
        Ok(row)
    }

    pub async fn live_issue(&self, issue_id: i64) -> Result<LiveIssue> {
        if issue_id <= 0 {
            return Err(Failure::Configuration);
        }
        let (body, _) = self
            .json(
                &format!("issues/{issue_id}.json"),
                &[("include", "journals".into())],
            )
            .await?;
        let raw = body.get("issue").ok_or(Failure::InvalidResponse)?;
        let id = positive(&raw["id"])?;
        if id != issue_id {
            return Err(Failure::Inconsistent);
        }
        let project_id = positive(&raw["project"]["id"])?;
        let status_id = positive(&raw["status"]["id"])?;
        let subject = raw["subject"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().count() <= 500)
            .ok_or(Failure::InvalidResponse)?
            .to_owned();
        let updated_on = source_clock(&raw["updated_on"])?;
        let lock_version = raw.get("lock_version").and_then(Value::as_i64);
        let mut journals = Vec::new();
        if let Some(items) = raw.get("journals").and_then(Value::as_array) {
            for j in items.iter().take(1000) {
                let Ok(jid) = positive(&j["id"]) else {
                    continue;
                };
                let notes = j["notes"].as_str().map(str::trim).unwrap_or("").to_owned();
                if notes.is_empty() {
                    continue;
                }
                let private_notes = j["private_notes"].as_bool().unwrap_or(false);
                let author_id = j.pointer("/user/id").and_then(Value::as_i64).filter(|n| *n > 0);
                let author_name = j
                    .pointer("/user/name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let created_on = j.get("created_on").and_then(|v| source_clock(v).ok());
                journals.push(LiveJournal {
                    id: jid,
                    author_id,
                    author_name,
                    notes,
                    private_notes,
                    created_on,
                });
            }
        }
        Ok(LiveIssue {
            id,
            project_id,
            subject,
            status_id,
            lock_version,
            updated_on,
            journals,
        })
    }

    pub async fn update_issue(&self, issue_id: i64, update: &LiveIssueUpdate) -> Result<()> {
        if issue_id <= 0 {
            return Err(Failure::Configuration);
        }
        let mut issue_obj = serde_json::Map::new();
        if let Some(subject) = &update.subject {
            let trimmed = subject.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 255 || trimmed.chars().any(char::is_control) {
                return Err(Failure::Configuration);
            }
            issue_obj.insert("subject".into(), Value::String(trimmed.to_owned()));
        }
        if let Some(status_id) = update.status_id {
            if status_id <= 0 {
                return Err(Failure::Configuration);
            }
            issue_obj.insert("status_id".into(), Value::Number(status_id.into()));
        }
        if let Some(notes) = &update.notes {
            if notes.trim().is_empty() || notes.len() > 65_536 || notes.contains('\0') {
                return Err(Failure::Configuration);
            }
            issue_obj.insert("notes".into(), Value::String(notes.clone()));
        }
        if issue_obj.is_empty() {
            return Err(Failure::Configuration);
        }
        if let Some(lock_version) = update.lock_version {
            issue_obj.insert("lock_version".into(), Value::Number(lock_version.into()));
        }
        self.put_json(
            &format!("issues/{issue_id}.json"),
            &serde_json::json!({ "issue": Value::Object(issue_obj) }),
        )
        .await
    }

    pub async fn wiki_pages(&self, project_id: i64) -> Result<Vec<WikiPageRow>> {
        if project_id <= 0 {
            return Err(Failure::Configuration);
        }
        let index = match self.json(&format!("projects/{project_id}/wiki/index.json"), &[]).await {
            Ok((body, _)) => body,
            Err(Failure::Missing | Failure::Denied) => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        let Some(entries) = index.get("wiki_pages").and_then(Value::as_array) else {
            return Ok(Vec::new());
        };
        let mut pages = Vec::new();
        for entry in entries.iter().take(500) {
            let Some(title) = entry["title"]
                .as_str()
                .map(str::trim)
                .filter(|t| !t.is_empty() && t.len() <= 255 && !t.contains('/') && !t.contains('\\') && !t.contains(".."))
            else {
                continue;
            };
            let encoded = encode_path_segment(title);
            let Ok((detail, _)) = self
                .json(&format!("projects/{project_id}/wiki/{encoded}.json"), &[])
                .await
            else {
                continue;
            };
            let Some(page) = detail.get("wiki_page") else {
                continue;
            };
            let text = page["text"].as_str().unwrap_or_default();
            if text.len() > 512 * 1024 {
                continue;
            }
            let parent_title = page
                .pointer("/parent/title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let author_id = page.pointer("/author/id").and_then(Value::as_i64).filter(|n| *n > 0);
            let author_name = page
                .pointer("/author/name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let updated_on = page.get("updated_on").and_then(|v| source_clock(v).ok());
            pages.push(WikiPageRow {
                title: title.to_owned(),
                parent_title,
                text: text.to_owned(),
                author_id,
                author_name,
                updated_on,
            });
        }
        Ok(pages)
    }

    pub async fn time_entries(&self, project_id: i64) -> Result<Vec<TimeEntryRow>> {
        if project_id <= 0 {
            return Err(Failure::Configuration);
        }
        let rows = match self
            .stable_pages("time_entries", &[("project_id", project_id.to_string())])
            .await
        {
            Ok(rows) => rows,
            Err(Failure::Missing | Failure::Denied) => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        let mut out = Vec::with_capacity(rows.len());
        for (id, row) in rows {
            let Some(hours) = row["hours"].as_f64().filter(|h| h.is_finite() && *h > 0.0 && *h <= 10_000.0) else {
                continue;
            };
            let issue_id = row.pointer("/issue/id").and_then(Value::as_i64).filter(|n| *n > 0);
            let row_project = row
                .pointer("/project/id")
                .and_then(Value::as_i64)
                .filter(|n| *n > 0)
                .unwrap_or(project_id);
            let user_id = row.pointer("/user/id").and_then(Value::as_i64).filter(|n| *n > 0);
            let user_name = row
                .pointer("/user/name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let activity_name = row
                .pointer("/activity/name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let comments = row["comments"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let spent_on = row["spent_on"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            out.push(TimeEntryRow {
                id,
                issue_id,
                project_id: row_project,
                user_id,
                user_name,
                activity_name,
                hours,
                comments,
                spent_on,
            });
        }
        Ok(out)
    }

    async fn stable_pages(&self, resource: &str, params: &[(&str, String)]) -> Result<BTreeMap<i64, Value>> {
        let mut previous = None;
        for _ in 0..MAX_PASSES {
            match self.pages(resource, params).await {
                Ok(rows) if previous.as_ref() == Some(&rows) => return Ok(rows),
                Ok(rows) => previous = Some(rows),
                Err(Failure::Inconsistent) => previous = None,
                Err(e) => return Err(e),
            }
        }
        Err(Failure::Inconsistent)
    }

    async fn pages(&self, resource: &str, params: &[(&str, String)]) -> Result<BTreeMap<i64, Value>> {
        let mut rows = BTreeMap::new();
        let mut offset = 0;
        let mut total = None;
        let mut bytes = 0;
        loop {
            let mut query = params.to_vec();
            query.extend([("limit", PAGE.to_string()), ("offset", offset.to_string())]);
            let (mut page, _) = self.json(&format!("{resource}.json"), &query).await?;
            let count = page["total_count"].as_u64().ok_or(Failure::InvalidResponse)?;
            if count > MAX_ITEMS as u64 {
                return Err(Failure::Limit);
            }
            if total.replace(count).is_some_and(|n| n != count) || page["offset"].as_u64() != Some(offset) {
                return Err(Failure::Inconsistent);
            }
            let limit = page["limit"].as_u64().ok_or(Failure::InvalidResponse)?;
            let items = page
                .get_mut(resource)
                .and_then(Value::as_array_mut)
                .ok_or(Failure::InvalidResponse)?;
            if limit == 0
                || items.len() > PAGE
                || items.len() as u64 > limit
                || (items.is_empty() && offset < count)
                || offset + items.len() as u64 > count
            {
                return Err(Failure::Inconsistent);
            }
            offset += items.len() as u64;
            for item in items.drain(..) {
                bytes += item.to_string().len();
                if bytes > MAX_BYTES {
                    return Err(Failure::Limit);
                }
                let id = positive(&item["id"])?;
                if rows.insert(id, item).is_some() {
                    return Err(Failure::Inconsistent);
                }
            }
            if offset == count {
                return Ok(rows);
            }
        }
    }
}

fn encode_path_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[test]
fn list_and_detail_parser_requires_exact_microsecond_clocks() {
    let exact = "2026-12-13T09:00:00.123456Z";
    let row = serde_json::json!({"project":{"id":7},"id":81,"created_on":exact,"updated_on":exact});
    assert_eq!(
        issue(row.clone(), 7).unwrap().updated_at,
        exact.parse::<Timestamp>().unwrap()
    );
    for field in ["created_on", "updated_on"] {
        let mut bad = row.clone();
        bad[field] = serde_json::json!("2026-12-13T09:00:00.123456001Z");
        assert!(matches!(issue(bad, 7), Err(Failure::InvalidResponse)));
    }
}
