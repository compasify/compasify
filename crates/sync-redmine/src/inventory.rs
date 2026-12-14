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
