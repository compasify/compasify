//! Plane Cloud REST v2 only. All reads are scoped to a verified workspace
//! UUID and a single project UUID, not a changeable display identifier.
#[cfg(test)]
mod tests;
mod wire;

use self::wire::{Group, Item, Permissions, Project, Viewer, Workspace, collect};
use crate::container::{Graph, credential};
use crate::{Adapter, Failure, Reader, Result, Site};
use integration_sync::{Key, Page};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub const KINDS: &[&str] = &["source_project", "cycle", "module", "issue"];
const SCOPES: [&str; 7] = [
    "profile:read",
    "projects:read",
    "projects.cycles:read",
    "projects.modules:read",
    "projects.work_items:read",
    "workspaces:read",
    "workspaces.permissions:read",
];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub user_id: String,
    pub application_id: String,
    pub workspace_id: String,
    pub workspace_slug: String,
    pub project_id: String,
    pub token: String,
}

pub struct Client(Settings);

fn valid(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|parsed| !parsed.is_nil() && parsed.to_string() == id)
}

impl Client {
    pub fn new(s: Settings) -> Result<Self> {
        let slug = &s.workspace_slug;
        if !credential(&s.token)
            || [&s.user_id, &s.application_id, &s.workspace_id, &s.project_id]
                .iter()
                .any(|id| !valid(id) || id.contains(&s.token))
            || !(1..=63).contains(&slug.len())
            || slug.starts_with('-')
            || slug.ends_with('-')
            || slug.contains(&s.token)
            || !slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(Failure::Configuration);
        }
        Ok(Self(s))
    }
    pub fn instance(&self) -> String {
        format!("plane:{}", self.0.workspace_id)
    }
    pub fn scope(&self) -> String {
        let s = &self.0;
        format!(
            "v2;user={};app={};slug={};project={}",
            s.user_id, s.application_id, s.workspace_slug, s.project_id
        )
    }

    async fn principal(&self, reader: &mut Reader<'_>) -> Result<String> {
        let s = &self.0;
        let viewer: Viewer = reader.get("/api/v2/users/me/", &[]).await?;
        if viewer.id != s.user_id
            || viewer.application.id != s.application_id
            || viewer.principal_kind != "oauth"
            || !viewer.on_behalf_of_user
            || viewer.scopes.len() != SCOPES.len()
            || viewer.scopes.iter().map(String::as_str).collect::<BTreeSet<_>>() != BTreeSet::from(SCOPES)
        {
            return Err(Failure::Permission);
        }
        let base = format!("/api/v2/workspaces/{}/", s.workspace_slug);
        let ws: Workspace = reader.get(&base, &[("fields", "id,slug")]).await?;
        if ws.id != s.workspace_id || ws.slug != s.workspace_slug {
            return Err(Failure::Permission);
        }
        Ok(format!("{base}projects/{}/", s.project_id))
    }

    async fn project(&self, reader: &mut Reader<'_>, base: &str, graph: &mut Graph) -> Result<()> {
        let p: Project = reader
            .get(
                base,
                &[(
                    "fields",
                    "id,name,updated_at,archived_at,network,cycle_view,module_view",
                )],
            )
            .await?;
        if p.id != self.0.project_id || p.network != 2 || !p.cycle_view || !p.module_view || p.archived_at.is_some() {
            return Err(Failure::Permission);
        }
        let acl: Permissions = reader.get(&format!("{base}permissions/me/"), &[]).await?;
        if !matches!(acl.relation.as_deref(), Some("admin" | "contributor" | "commenter"))
            || !["project:view", "workitem:view", "cycle:view", "module:view"]
                .iter()
                .all(|wanted| acl.permission_grants.iter().any(|grant| grant.as_str() == *wanted))
        {
            return Err(Failure::Permission);
        }
        graph.named("source_project", &p.id, p.name, Some(p.updated_at))?;
        Ok(())
    }
}

// Count every link against an independently returned total, including
// containers with no linked work. An unknown endpoint is never dropped.
fn groups(graph: &mut Graph, kind: &str, project: &str, rows: Vec<Group>) -> Result<BTreeMap<String, usize>> {
    let mut counts = BTreeMap::new();
    for row in rows {
        if row.archived_at.is_some() {
            return Err(Failure::Unsupported);
        }
        let key = graph.named(kind, &row.id, row.name, Some(row.updated_at))?;
        graph.link(&key, "project", "source_project", project)?;
        counts.insert(row.id, row.total_issues);
    }
    Ok(counts)
}

fn join(graph: &mut Graph, issue: &Key, kind: &str, id: &str, counts: &mut BTreeMap<String, usize>) -> Result<()> {
    let n = counts.get_mut(id).ok_or(Failure::Permission)?;
    *n = n.checked_sub(1).ok_or(Failure::Inconsistent)?;
    graph.link(issue, kind, kind, id)
}

#[async_trait::async_trait]
impl Adapter for Client {
    fn site(&self) -> Result<Site> {
        Site::new("https://api.plane.so")?.header("authorization", &format!("Bearer {}", self.0.token))
    }
    async fn acquire(&self, reader: &mut Reader<'_>) -> Result<Page> {
        let base = self.principal(reader).await?;
        let mut graph = Graph::default();
        self.project(reader, &base, &mut graph).await?;
        let project = &self.0.project_id;
        let mut cycles = groups(
            &mut graph,
            "cycle",
            project,
            collect::<Group>(reader, &format!("{base}cycles/")).await?,
        )?;
        let mut modules = groups(
            &mut graph,
            "module",
            project,
            collect::<Group>(reader, &format!("{base}modules/")).await?,
        )?;
        for item in collect::<Item>(reader, &format!("{base}work-items/")).await? {
            if item.project_id != *project || !valid(&item.state_id) {
                return Err(Failure::Permission);
            }
            if item.archived_at.is_some() || item.is_draft {
                return Err(Failure::Unsupported);
            }
            let key = graph.issue(&item.id, item.name, item.updated_at, &item.state_id)?;
            graph.link(&key, "project", "source_project", project)?;
            if let Some(parent) = item.parent_id {
                graph.link(&key, "parent", "issue", &parent)?;
            }
            if let Some(cycle) = item.cycle_id {
                join(&mut graph, &key, "cycle", &cycle, &mut cycles)?;
            }
            for module in item.module_ids {
                join(&mut graph, &key, "module", &module, &mut modules)?;
            }
        }
        if cycles.values().chain(modules.values()).any(|n| *n != 0) {
            return Err(Failure::Inconsistent);
        }
        graph.finish(&[&self.0.token])
    }
}
