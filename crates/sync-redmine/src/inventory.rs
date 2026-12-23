use std::collections::{BTreeMap, BTreeSet};

use integration_sync::Timestamp;
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::graph::Definition;
use crate::{Client, Failure, Result};

const MAX_WIKI_TEXT: usize = 512 * 1024;
const PAGE: usize = 100;
const MAX_PASSES: usize = 4;

/// How much one read may hold in memory before it has to be split.
#[derive(Clone, Copy)]
struct Bound {
    items: u64,
    bytes: usize,
}

const WINDOW: Bound = Bound {
    items: 10_000,
    bytes: 24 * 1024 * 1024,
};
/// Redmine filters by whole days, so a single busy day is the smallest window that exists.
const SINGLE_DAY: Bound = Bound {
    items: 100_000,
    bytes: 128 * 1024 * 1024,
};

/// Walks a date range from oldest to newest in windows small enough to read.
/// A row that changes during the walk only moves to a later date, so reading in
/// this order can return it twice but never skip it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DateWalk {
    next: Date,
    end: Date,
    days: i64,
}

impl DateWalk {
    pub fn new(first: Date, last: Date) -> Self {
        let end = last.max(first);
        Self {
            next: first,
            end,
            days: days_between(first, end),
        }
    }

    /// Time entries may be logged on any past or future day.
    pub fn all_time() -> Self {
        Self::new(date(1970, 1, 1), date(2199, 12, 31))
    }

    pub fn window(&self) -> (Date, Date) {
        (self.next, plus_days(self.next, self.days - 1).min(self.end))
    }

    /// Halves the current window. Returns `false` when it is already a single day.
    pub fn shrink(&mut self) -> bool {
        let (first, last) = self.window();
        let width = days_between(first, last);
        self.days = (width / 2).max(1);
        width > 1
    }

    /// Moves past the current window. Returns `false` when the range is finished.
    pub fn advance(&mut self) -> bool {
        let (first, last) = self.window();
        if last >= self.end {
            return false;
        }
        self.days = days_between(first, last) * 2;
        self.next = plus_days(last, 1);
        true
    }

    fn bound(&self) -> Bound {
        let (first, last) = self.window();
        if first == last { SINGLE_DAY } else { WINDOW }
    }
}

fn days_between(first: Date, last: Date) -> i64 {
    first.until(last).map_or(1, |span| i64::from(span.get_days()) + 1)
}

fn plus_days(from: Date, days: i64) -> Date {
    from.saturating_add(jiff::Span::new().days(days))
}

fn utc_day(at: Timestamp) -> Date {
    at.to_zoned_datetime(TimeZone::UTC).date()
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WikiEntry {
    pub title: String,
    pub parent_title: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WikiIndex {
    pub pages: Vec<WikiEntry>,
    /// Pages whose title cannot be requested safely.
    pub unsupported: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionRow {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub closed: bool,
    pub due_date: Option<Date>,
    pub updated_on: Option<Timestamp>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimeEntries {
    pub rows: Vec<TimeEntryRow>,
    /// Entries without a usable number of hours.
    pub invalid: usize,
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

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn select(rows: impl IntoIterator<Item = Value>, project: i64, window: Window) -> Result<Vec<SourceRow>> {
    let lower = window.lower()?;
    let mut result = Vec::new();
    for body in rows {
        let row = issue(body, project)?;
        if row.updated_at <= window.upper && lower.is_none_or(|t| row.updated_at >= t) {
            result.push(row);
        }
    }
    result.sort_unstable_by_key(|row| (row.updated_at, row.id));
    Ok(result)
}

fn issue_params(project: i64) -> Result<Vec<(&'static str, String)>> {
    if project <= 0 {
        return Err(Failure::Configuration);
    }
    Ok(vec![
        ("project_id", project.to_string()),
        ("subproject_id", "!*".into()),
        ("status_id", "*".into()),
        ("sort", "updated_on:asc,id:asc".into()),
    ])
}

impl Client {
    pub async fn discover(&self) -> Result<Discovery> {
        let (current, version) = self.json("users/current.json", &[]).await?;
        positive(&current["user"]["id"])?;
        let rows = self.stable_pages("projects", &[], WINDOW).await?;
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

    /// Reads every matching issue at once. Returns `Failure::Limit` when there are too
    /// many; the caller then reads them with `issue_walk` and `issues_within`.
    pub async fn issues(&self, project: i64, window: Window) -> Result<Vec<SourceRow>> {
        let mut params = issue_params(project)?;
        if let Some(start) = window.lower()? {
            // Redmine versions differ in datetime filter precision. Request a
            // conservative day boundary and enforce the exact UTC interval locally.
            params.push(("updated_on", format!(">={}", plus_days(utc_day(start), -1))));
        }
        let rows = self.stable_pages("issues", &params, WINDOW).await?;
        select(rows.into_values(), project, window)
    }

    /// The source filters by its own time zone, so the range is one day wider on both ends.
    pub fn issue_walk(window: Window) -> Result<DateWalk> {
        let first = match window.lower()? {
            Some(start) => plus_days(utc_day(start), -1),
            None => date(1970, 1, 1),
        };
        Ok(DateWalk::new(first, plus_days(utc_day(window.upper), 1)))
    }

    pub async fn issues_within(&self, project: i64, window: Window, walk: &DateWalk) -> Result<Vec<SourceRow>> {
        let mut params = issue_params(project)?;
        let (first, last) = walk.window();
        params.push(("updated_on", format!("><{first}|{last}")));
        let rows = self.stable_pages("issues", &params, walk.bound()).await?;
        select(rows.into_values(), project, window)
    }

    pub async fn detail(&self, project: i64, id: i64) -> Result<SourceRow> {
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
        if row.id != id {
            return Err(Failure::Inconsistent);
        }
        Ok(row)
    }

    pub async fn live_issue(&self, issue_id: i64) -> Result<LiveIssue> {
        if issue_id <= 0 {
            return Err(Failure::Configuration);
        }
        let (body, _) = self
            .json(&format!("issues/{issue_id}.json"), &[("include", "journals".into())])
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

    pub async fn wiki_index(&self, project_id: i64) -> Result<WikiIndex> {
        if project_id <= 0 {
            return Err(Failure::Configuration);
        }
        let (body, _) = self
            .json(&format!("projects/{project_id}/wiki/index.json"), &[])
            .await?;
        let entries = body
            .get("wiki_pages")
            .and_then(Value::as_array)
            .ok_or(Failure::InvalidResponse)?;
        let mut index = WikiIndex::default();
        for entry in entries {
            match text(entry.get("title")).filter(|title| safe_wiki_title(title)) {
                Some(title) => index.pages.push(WikiEntry {
                    title,
                    parent_title: text(entry.pointer("/parent/title")),
                }),
                None => index.unsupported += 1,
            }
        }
        Ok(index)
    }

    pub async fn wiki_page(&self, project_id: i64, title: &str) -> Result<WikiPageRow> {
        if project_id <= 0 || !safe_wiki_title(title) {
            return Err(Failure::Configuration);
        }
        let encoded = encode_path_segment(title);
        let (body, _) = self
            .json(&format!("projects/{project_id}/wiki/{encoded}.json"), &[])
            .await?;
        let page = body.get("wiki_page").ok_or(Failure::InvalidResponse)?;
        let content = page["text"].as_str().unwrap_or_default();
        if content.len() > MAX_WIKI_TEXT {
            return Err(Failure::Limit);
        }
        Ok(WikiPageRow {
            title: title.to_owned(),
            parent_title: text(page.pointer("/parent/title")),
            text: content.to_owned(),
            author_id: page.pointer("/author/id").and_then(Value::as_i64).filter(|n| *n > 0),
            author_name: text(page.pointer("/author/name")),
            updated_on: page.get("updated_on").and_then(|v| source_clock(v).ok()),
        })
    }

    /// Versions a project can use, including those shared by other projects.
    pub async fn versions(&self, project_id: i64) -> Result<Vec<VersionRow>> {
        if project_id <= 0 {
            return Err(Failure::Configuration);
        }
        let (body, _) = self.json(&format!("projects/{project_id}/versions.json"), &[]).await?;
        let items = body
            .get("versions")
            .and_then(Value::as_array)
            .ok_or(Failure::InvalidResponse)?;
        items
            .iter()
            .map(|row| {
                Ok(VersionRow {
                    id: positive(&row["id"])?,
                    project_id: row.pointer("/project/id").and_then(Value::as_i64).unwrap_or(project_id),
                    name: text(row.get("name")).ok_or(Failure::InvalidResponse)?,
                    description: text(row.get("description")),
                    closed: row["status"].as_str() == Some("closed"),
                    due_date: row["due_date"].as_str().and_then(|raw| raw.parse().ok()),
                    updated_on: row.get("updated_on").and_then(|v| source_clock(v).ok()),
                })
            })
            .collect()
    }

    /// Issue field definitions. Redmine only answers an administrator key.
    pub async fn issue_fields(&self) -> Result<Vec<Definition>> {
        let (body, _) = self.json("custom_fields.json", &[]).await?;
        let items = body
            .get("custom_fields")
            .and_then(Value::as_array)
            .ok_or(Failure::InvalidResponse)?;
        Ok(items
            .iter()
            .filter_map(|row| serde_json::from_value::<Definition>(row.clone()).ok())
            .filter(|field| field.customized_type == "issue")
            .collect())
    }

    /// Reads all entries, or only those spent within the current window of `walk`.
    pub async fn time_entries(&self, project_id: i64, walk: Option<&DateWalk>) -> Result<TimeEntries> {
        if project_id <= 0 {
            return Err(Failure::Configuration);
        }
        let mut params = vec![("project_id", project_id.to_string())];
        let mut bound = WINDOW;
        if let Some(walk) = walk {
            let (first, last) = walk.window();
            params.extend([("from", first.to_string()), ("to", last.to_string())]);
            bound = walk.bound();
        }
        let rows = self.stable_pages("time_entries", &params, bound).await?;
        let mut invalid = 0;
        let mut out = Vec::with_capacity(rows.len());
        for (id, row) in rows {
            let Some(hours) = row["hours"]
                .as_f64()
                .filter(|h| h.is_finite() && *h > 0.0 && *h <= 10_000.0)
            else {
                invalid += 1;
                continue;
            };
            let issue_id = row.pointer("/issue/id").and_then(Value::as_i64).filter(|n| *n > 0);
            let row_project = row
                .pointer("/project/id")
                .and_then(Value::as_i64)
                .filter(|n| *n > 0)
                .unwrap_or(project_id);
            let user_id = row.pointer("/user/id").and_then(Value::as_i64).filter(|n| *n > 0);
            let user_name = text(row.pointer("/user/name"));
            let activity_name = text(row.pointer("/activity/name"));
            let comments = text(row.get("comments"));
            let spent_on = text(row.get("spent_on"));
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
        Ok(TimeEntries { rows: out, invalid })
    }

    async fn stable_pages(
        &self,
        resource: &str,
        params: &[(&str, String)],
        bound: Bound,
    ) -> Result<BTreeMap<i64, Value>> {
        let mut previous = None;
        for _ in 0..MAX_PASSES {
            match self.pages(resource, params, bound).await {
                Ok(rows) if previous.as_ref() == Some(&rows) => return Ok(rows),
                Ok(rows) => previous = Some(rows),
                Err(Failure::Inconsistent) => previous = None,
                Err(e) => return Err(e),
            }
        }
        Err(Failure::Inconsistent)
    }

    async fn pages(&self, resource: &str, params: &[(&str, String)], bound: Bound) -> Result<BTreeMap<i64, Value>> {
        let mut rows = BTreeMap::new();
        let mut offset = 0;
        let mut total = None;
        let mut bytes = 0;
        loop {
            let mut query = params.to_vec();
            query.extend([("limit", PAGE.to_string()), ("offset", offset.to_string())]);
            let (mut page, _) = self.json(&format!("{resource}.json"), &query).await?;
            let count = page["total_count"].as_u64().ok_or(Failure::InvalidResponse)?;
            if count > bound.items {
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
                if bytes > bound.bytes {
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

fn safe_wiki_title(title: &str) -> bool {
    !title.trim().is_empty()
        && title.len() <= 255
        && !title.contains('/')
        && !title.contains('\\')
        && !title.contains("..")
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

/// Simulates a source that refuses windows above the row limit.
#[cfg(test)]
fn read_all(mut walk: DateWalk, rows: &[(Date, u32)]) -> Vec<(Date, u32)> {
    let mut seen = Vec::new();
    loop {
        let (first, last) = walk.window();
        let hits: Vec<_> = rows.iter().filter(|(day, _)| *day >= first && *day <= last).collect();
        if hits.len() as u64 > walk.bound().items {
            assert!(walk.shrink());
            continue;
        }
        seen.extend(hits.into_iter().copied());
        if !walk.advance() {
            return seen;
        }
    }
}

#[test]
fn date_windows_read_every_row_exactly_once_above_the_single_read_limit() {
    let start = date(2015, 3, 1);
    let mut rows: Vec<(Date, u32)> = (0..35_000).map(|n| (plus_days(start, i64::from(n) / 12), n)).collect();
    // A bulk edit puts more rows on one day than a normal window accepts.
    rows.extend((35_000..50_000).map(|n| (date(2020, 6, 6), n)));
    let mut seen = read_all(DateWalk::new(date(1970, 1, 1), date(2030, 1, 1)), &rows);
    assert_eq!(seen.len(), rows.len());
    seen.sort_unstable();
    rows.sort_unstable();
    assert_eq!(seen, rows);
}

#[test]
fn date_windows_move_from_old_to_new_without_gaps_or_overlaps() {
    let mut walk = DateWalk::new(date(2024, 2, 27), date(2024, 3, 9));
    assert!(walk.shrink());
    let mut expected = date(2024, 2, 27);
    loop {
        let (first, last) = walk.window();
        assert_eq!(first, expected);
        assert!(last >= first && last <= date(2024, 3, 9));
        expected = plus_days(last, 1);
        if !walk.advance() {
            break;
        }
    }
    assert_eq!(expected, date(2024, 3, 10));
    let mut single = DateWalk::new(date(2024, 1, 1), date(2024, 1, 1));
    assert!(!single.shrink());
    assert!(!single.advance());
}
