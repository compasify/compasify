//! YouTrack Cloud REST, single-project public-field projection.
mod custom;
mod links;
#[cfg(test)]
mod tests;

use crate::hierarchy::{Graph, fields, guard, settings, summary, text};
use crate::{Adapter, Failure, Reader, Result, Site};
use integration_sync::{Field, Key, Page, Timestamp};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const KINDS: &[&str] = &["source_project", "issue"];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    tenant: String,
    token: String,
    viewer_id: String,
    project_id: String,
    state_field_id: String,
}

pub struct Client(Settings);

/// Database IDs only. Project short names, issue numbers and translated
/// field labels are presentation, never path components or identity.
fn valid(id: &str) -> bool {
    id.split_once('-').is_some_and(|(a, b)| {
        [a, b]
            .into_iter()
            .all(|p| p.parse::<u64>().is_ok_and(|n| n.to_string() == p))
    })
}

fn id(row: &Value) -> Result<&str> {
    guard(row)?;
    row["id"].as_str().filter(|s| valid(s)).ok_or(Failure::Invalid)
}

fn expect(row: &Value, kind: &str) -> Result<()> {
    guard(row)?;
    if row["$type"] != kind {
        return Err(Failure::Unsupported);
    }
    if row.get("visibility").is_some() && kind != "Issue" {
        return Err(Failure::Permission);
    }
    Ok(())
}

/// YouTrack collection limits can be lower than requested. Advance by
/// actual length and require the explicit empty tail even after short pages.
async fn collect(reader: &mut Reader<'_>, path: &str, fields: &str, limit: usize) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    loop {
        let batch: Vec<Value> = reader
            .get(
                path,
                &[("fields", fields), ("$top", "42"), ("$skip", &out.len().to_string())],
            )
            .await?;
        if batch.is_empty() {
            return Ok(out);
        }
        if batch.len() > 42 || out.len() + batch.len() > limit {
            return Err(Failure::Limit);
        }
        for row in batch {
            guard(&row)?;
            let key = row["id"].as_str().filter(|s| s.len() <= 48).ok_or(Failure::Invalid)?;
            if !seen.insert(key.to_owned()) {
                return Err(Failure::Inconsistent);
            }
            out.push(row);
        }
    }
}

const PERSON: &str = "id,banned,guest,isAnonymized";

fn active(row: &Value) -> bool {
    row["guest"] == false && row["banned"] == false && row["isAnonymized"] == false
}

impl Client {
    pub fn new(s: Settings) -> Result<Self> {
        settings(&s.tenant, &s.token)?;
        if ![&s.viewer_id, &s.project_id, &s.state_field_id]
            .iter()
            .all(|x| valid(x))
        {
            return Err(Failure::Configuration);
        }
        let client = Self(s);
        client.site()?;
        Ok(client)
    }

    pub fn instance(&self) -> String {
        format!("https://{}.youtrack.cloud", self.0.tenant)
    }
    pub fn scope(&self) -> String {
        format!(
            "viewer:{}:project:{}:state:{}",
            self.0.viewer_id, self.0.project_id, self.0.state_field_id
        )
    }

    async fn members(&self, reader: &mut Reader<'_>, base: &str) -> Result<BTreeSet<String>> {
        let me: Value = reader.get("/api/users/me", &[("fields", PERSON)]).await?;
        expect(&me, "Me")?;
        if id(&me)? != self.0.viewer_id || !active(&me) {
            return Err(Failure::Permission);
        }
        let mut users = BTreeSet::new();
        for row in collect(reader, &format!("{base}/team/users"), PERSON, 1024).await? {
            expect(&row, "User")?;
            let key = id(&row)?;
            if active(&row) {
                users.insert(key.to_owned());
            }
        }
        if !users.contains(&self.0.viewer_id) {
            return Err(Failure::Permission);
        }
        Ok(users)
    }
}

fn clock(v: &Value) -> Result<Timestamp> {
    Timestamp::from_millisecond(v.as_i64().filter(|n| *n >= 0).ok_or(Failure::Invalid)?).map_err(|_| Failure::Invalid)
}

fn issue_id<'a>(row: &'a Value, project: &str) -> Result<&'a str> {
    expect(row, "Issue")?;
    expect(&row["project"], "Project")?;
    let visibility = row["visibility"].as_object().ok_or(Failure::Permission)?;
    if row["isDraft"] != false
        || id(&row["project"])? != project
        || visibility.len() != 1
        || row["visibility"]["$type"] != "UnlimitedVisibility"
    {
        return Err(Failure::Permission);
    }
    id(row)
}

const REFERENCE: &str = "id,project(id),isDraft,visibility($type)";

#[async_trait::async_trait]
impl Adapter for Client {
    fn site(&self) -> Result<Site> {
        Site::new(&self.instance())?.header("authorization", &format!("Bearer {}", self.0.token))
    }

    async fn acquire(&self, reader: &mut Reader<'_>) -> Result<Page> {
        let mut graph = Graph::default();
        let project = &self.0.project_id;
        let base = format!("/api/admin/projects/{project}");
        let users = self.members(reader, &base).await?;
        let row: Value = reader.get(&base, &[("fields", "id,name,shortName,archived")]).await?;
        expect(&row, "Project")?;
        if id(&row)? != project || row["archived"] != false {
            return Err(Failure::Permission);
        }
        let short = text(&row["shortName"])?;
        let definitions = custom::definitions(reader, project, &self.0.state_field_id).await?;
        let project_key = Key::global("source_project", project);
        graph.add(
            project_key.clone(),
            None,
            fields([
                ("name", Field::Text(text(&row["name"])?.to_owned())),
                ("short_name", Field::Text(short.to_owned())),
                ("fields", custom::metadata(&definitions)),
            ]),
        )?;
        let mut issues = BTreeMap::new();
        let mut readable = BTreeSet::new();
        let columns = format!("{REFERENCE},idReadable,summary,updated");
        for issue in collect(reader, &format!("{base}/issues"), &columns, 48).await? {
            let key = issue_id(&issue, project)?.to_owned();
            let label = text(&issue["idReadable"])?;
            if !label
                .rsplit_once('-')
                .is_some_and(|(prefix, n)| prefix == short && n.parse::<u64>().is_ok_and(|n| n > 0))
                || !readable.insert(label.to_owned())
            {
                return Err(Failure::Inconsistent);
            }
            issues.insert(key, issue);
        }
        let mut links = links::Links::default();
        for (key, issue) in &issues {
            let (status, values) = custom::values(reader, key, &definitions, &users, &self.0.state_field_id).await?;
            let node = Key::global("issue", key);
            graph.add(
                node.clone(),
                Some(clock(&issue["updated"])?),
                fields([
                    ("summary", summary(&issue["summary"])?),
                    ("status", Field::Text(status)),
                    ("epic", Field::Bool(false)),
                    ("readable", Field::Text(text(&issue["idReadable"])?.to_owned())),
                    ("custom", values),
                ]),
            )?;
            graph.edge(node, "project", project_key.clone(), fields([]))?;
            links.read(reader, project, key, &issues).await?;
        }
        links.finish(&mut graph)?;
        graph.finish(&self.0.token)
    }
}
