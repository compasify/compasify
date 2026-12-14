//! OpenProject Cloud, API v3. One active public root Project, not a Program or Portfolio.
mod hal;
#[cfg(test)]
mod tests;

use crate::hierarchy::{Graph, fields, settings, summary, text};
use crate::{Adapter, Failure, Reader, Result, Site};
use hal::{collect, entity, link, root, wp_ids};
use integration_sync::{Field, Key, Page, Timestamp};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const KINDS: &[&str] = &["source_project", "issue"];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    tenant: String,
    token: String,
    viewer_id: i64,
    project_id: i64,
}

pub struct Client(Settings);

impl Client {
    pub fn new(s: Settings) -> Result<Self> {
        settings(&s.tenant, &s.token)?;
        if s.viewer_id <= 0 || s.project_id <= 0 {
            return Err(Failure::Configuration);
        }
        let client = Self(s);
        client.site()?;
        Ok(client)
    }

    pub fn instance(&self) -> String {
        format!("https://{}.openproject.com", self.0.tenant)
    }
    pub fn scope(&self) -> String {
        format!("viewer:{}:project:{}:all", self.0.viewer_id, self.0.project_id)
    }

    async fn project(&self, reader: &mut Reader<'_>, graph: &mut Graph) -> Result<()> {
        let user = self.0.viewer_id;
        let project = self.0.project_id;
        let me: Value = reader.get("/api/v3/users/me", &[]).await?;
        if entity(&me, "User", "users")? != user
            || me["status"] != "active"
            || me.get("admin").is_some_and(|x| x != false)
        {
            return Err(Failure::Permission);
        }
        let row: Value = reader.get(&format!("/api/v3/projects/{project}"), &[]).await?;
        if entity(&row, "Project", "projects")? != project
            || row["active"] != true
            || row["public"] != true
            || !root(&row["_links"]["parent"])?
            || !row["_links"]["ancestors"].as_array().is_some_and(Vec::is_empty)
        {
            return Err(Failure::Permission);
        }
        let memberships = collect(
            reader,
            "/api/v3/memberships",
            json!([
                {"project":{"operator":"=","values":[project.to_string()]}},
                {"principal":{"operator":"=","values":[user.to_string()]}},
                {"blocked":{"operator":"=","values":["f"]}}
            ]),
            1,
        )
        .await?;
        let member = memberships.first().ok_or(Failure::Permission)?;
        entity(member, "Membership", "memberships")?;
        let links = &member["_links"];
        if member.get("blocked").is_some_and(|x| x != false)
            || member.get("blockedUntil").is_some_and(|x| !x.is_null())
            || link(&links["project"], "projects")? != project
            || link(&links["principal"], "users")? != user
            || !links["roles"]
                .as_array()
                .is_some_and(|roles| !roles.is_empty() && roles.iter().all(|r| link(r, "roles").is_ok()))
        {
            return Err(Failure::Permission);
        }
        graph.add(
            Key::global("source_project", project),
            Some(clock(&row)?),
            fields([
                ("identifier", Field::Text(text(&row["identifier"])?.to_owned())),
                ("name", Field::Text(text(&row["name"])?.to_owned())),
            ]),
        )
    }
}

fn clock(row: &Value) -> Result<Timestamp> {
    let stamp = text(&row["updatedAt"])?
        .parse::<Timestamp>()
        .map_err(|_| Failure::Invalid)?;
    if stamp.as_millisecond() < 0 || stamp.subsec_nanosecond() % 1000 != 0 {
        return Err(Failure::Invalid);
    }
    Ok(stamp)
}

struct Family {
    parent: Option<i64>,
    ancestors: Vec<i64>,
    children: BTreeSet<i64>,
}

fn package(row: &Value, project: i64, graph: &mut Graph) -> Result<(i64, Family)> {
    let id = entity(row, "WorkPackage", "work_packages")?;
    let links = &row["_links"];
    if link(&links["project"], "projects")? != project {
        return Err(Failure::Permission);
    }
    let parent = if root(&links["parent"])? {
        None
    } else {
        Some(link(&links["parent"], "work_packages")?)
    };
    let ancestors = wp_ids(&links["ancestors"])?;
    let children = wp_ids(&links["children"])?;
    let count = children.len();
    let children: BTreeSet<_> = children.into_iter().collect();
    if children.len() != count || ancestors.len() > 128 {
        return Err(Failure::Inconsistent);
    }
    let key = Key::global("issue", id);
    graph.add(
        key.clone(),
        Some(clock(row)?),
        fields([
            ("summary", summary(&row["subject"])?),
            ("status", Field::Text(link(&links["status"], "statuses")?.to_string())),
            ("epic", Field::Bool(false)),
            ("type", Field::Integer(link(&links["type"], "types")?)),
            ("parent", parent.map_or(Field::Null, Field::Integer)),
        ]),
    )?;
    graph.edge(
        key.clone(),
        "project",
        Key::global("source_project", project),
        fields([]),
    )?;
    if let Some(p) = parent {
        graph.edge(key, "parent", Key::global("issue", p), fields([]))?;
    }
    Ok((
        id,
        Family {
            parent,
            ancestors,
            children,
        },
    ))
}

/// A child's ancestor chain must be exactly its parent's chain plus its
/// parent. The strict decrease in length toward roots also rules out cycles.
fn hierarchy(families: &BTreeMap<i64, Family>) -> Result<()> {
    for (&id, family) in families {
        if let Some(parent) = family.parent {
            let p = families.get(&parent).ok_or(Failure::Permission)?;
            if !p.children.contains(&id) || family.ancestors.split_last() != Some((&parent, p.ancestors.as_slice())) {
                return Err(Failure::Inconsistent);
            }
        } else if !family.ancestors.is_empty() {
            return Err(Failure::Inconsistent);
        }
        for child in &family.children {
            if families.get(child).ok_or(Failure::Permission)?.parent != Some(id) {
                return Err(Failure::Inconsistent);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Eq, PartialEq)]
struct Relation {
    from: i64,
    to: i64,
    kind: String,
    lag: Field,
}

impl Relation {
    fn parse(v: &Value) -> Result<Self> {
        let kind = text(&v["type"])?;
        let reverse = match kind {
            "relates" => "relates",
            "duplicates" => "duplicated",
            "duplicated" => "duplicates",
            "blocks" => "blocked",
            "blocked" => "blocks",
            "precedes" => "follows",
            "follows" => "precedes",
            "includes" => "partof",
            "partof" => "includes",
            "requires" => "required",
            "required" => "requires",
            _ => return Err(Failure::Unsupported),
        };
        if v["reverseType"] != reverse {
            return Err(Failure::Inconsistent);
        }
        let lag = match &v["lag"] {
            Value::Null => Field::Null,
            n if matches!(kind, "precedes" | "follows") => {
                Field::Integer(n.as_i64().filter(|x| *x >= 0).ok_or(Failure::Invalid)?)
            }
            _ => return Err(Failure::Unsupported),
        };
        Ok(Self {
            from: link(&v["_links"]["from"], "work_packages")?,
            to: link(&v["_links"]["to"], "work_packages")?,
            kind: kind.to_owned(),
            lag,
        })
    }
}

async fn relations(reader: &mut Reader<'_>, families: &BTreeMap<i64, Family>, graph: &mut Graph) -> Result<()> {
    let mut index = BTreeMap::<i64, (Relation, BTreeSet<i64>)>::new();
    for &id in families.keys() {
        let rows = collect(
            reader,
            "/api/v3/relations",
            json!([{"involved":{"operator":"=","values":[id.to_string()]}}]),
            512,
        )
        .await?;
        for row in rows {
            let rid = entity(&row, "Relation", "relations")?;
            let relation = Relation::parse(&row)?;
            let (r, seen) = index.entry(rid).or_insert_with(|| (relation.clone(), BTreeSet::new()));
            if *r != relation || r.from == r.to || ![r.from, r.to].contains(&id) || !seen.insert(id) {
                return Err(Failure::Inconsistent);
            }
            if !families.contains_key(&r.from) || !families.contains_key(&r.to) {
                return Err(Failure::Permission);
            }
        }
    }
    for (id, (r, seen)) in index {
        if seen.len() != 2 {
            return Err(Failure::Inconsistent);
        }
        graph.edge(
            Key::global("issue", r.from),
            &r.kind,
            Key::global("issue", r.to),
            fields([("id", Field::Integer(id)), ("lag", r.lag)]),
        )?;
    }
    Ok(())
}

#[async_trait::async_trait]
impl Adapter for Client {
    fn site(&self) -> Result<Site> {
        Site::new(&self.instance())?.basic("apikey", &self.0.token)
    }

    async fn acquire(&self, reader: &mut Reader<'_>) -> Result<Page> {
        let mut graph = Graph::default();
        self.project(reader, &mut graph).await?;
        let project = self.0.project_id;
        // Omitting filters would silently drop closed packages.
        let rows = collect(
            reader,
            &format!("/api/v3/workspaces/{project}/work_packages"),
            json!([]),
            200,
        )
        .await?;
        let mut families = BTreeMap::new();
        for row in rows {
            let (id, family) = package(&row, project, &mut graph)?;
            if families.insert(id, family).is_some() {
                return Err(Failure::Inconsistent);
            }
        }
        hierarchy(&families)?;
        relations(reader, &families, &mut graph).await?;
        graph.finish(&self.0.token)
    }
}
