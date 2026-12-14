//! Asana API 1.0. The task GID is the identity, even if the task appears
//! in several project lists and its parent's subtask list.
mod inventory;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use integration_sync::{Page, Timestamp};
use serde::Deserialize;

use self::inventory::{Inventory, Task};
use crate::container::{Graph, credential, required};
use crate::{Adapter, Failure, Reader, Result, Site};

pub const KINDS: &[&str] = &["source_project", "issue"];
const FIELDS: &str = concat!(
    "name,completed,modified_at,resource_subtype,workspace.gid,parent.gid,num_subtasks,",
    "projects.gid,effective_memberships.project.gid,effective_memberships.is_inherited"
);

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub user_gid: String,
    pub workspace_gid: String,
    pub project_gids: Vec<String>,
    pub token: String,
}

pub struct Client(Settings);

fn valid(gid: &str) -> bool {
    (1..=32).contains(&gid.len()) && !gid.starts_with('0') && gid.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct One<T> {
    data: T,
}

#[derive(Deserialize, Eq, PartialEq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Ref {
    gid: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Viewer {
    gid: String,
    workspaces: Vec<Ref>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    gid: String,
    workspace: Ref,
    name: String,
    modified_at: Timestamp,
    archived: bool,
    members: Vec<Ref>,
    privacy_setting: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Counts {
    num_tasks: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    data: Vec<Task>,
    #[serde(deserialize_with = "required")]
    next_page: Option<Next>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Next {
    offset: String,
    // Keep the original route; only the opaque offset is an input.
    #[serde(rename = "path")]
    _path: String,
    #[serde(rename = "uri")]
    _uri: String,
}

enum Collection<'a> {
    Project(&'a str),
    Subtasks(&'a str),
}

impl Client {
    pub fn new(mut s: Settings) -> Result<Self> {
        s.project_gids.sort_unstable();
        if !credential(&s.token)
            || !(1..=8).contains(&s.project_gids.len())
            || s.project_gids.windows(2).any(|v| v[0] == v[1])
            || s.project_gids
                .iter()
                .chain([&s.workspace_gid, &s.user_gid])
                .any(|gid| !valid(gid) || gid.contains(&s.token))
        {
            return Err(Failure::Configuration);
        }
        Ok(Self(s))
    }
    pub fn instance(&self) -> String {
        format!("asana:{}", self.0.workspace_gid)
    }
    pub fn scope(&self) -> String {
        format!("v1;user={};projects={}", self.0.user_gid, self.0.project_gids.join(","))
    }

    async fn project(&self, reader: &mut Reader<'_>, id: &str, graph: &mut Graph) -> Result<usize> {
        let path = format!("/api/1.0/projects/{id}");
        let One { data: p }: One<Project> = reader
            .get(
                &path,
                &[(
                    "opt_fields",
                    "name,archived,privacy_setting,workspace.gid,members.gid,modified_at",
                )],
            )
            .await?;
        if p.gid != id
            || p.workspace.gid != self.0.workspace_gid
            || p.archived
            || p.privacy_setting != "public_to_workspace"
            || p.members.iter().filter(|m| m.gid == self.0.user_gid).count() != 1
        {
            return Err(Failure::Permission);
        }
        graph.named("source_project", id, p.name, Some(p.modified_at))?;
        let One { data: counts }: One<Counts> = reader
            .get(&format!("{path}/task_counts"), &[("opt_fields", "num_tasks")])
            .await?;
        Ok(counts.num_tasks)
    }

    async fn collect(
        &self,
        reader: &mut Reader<'_>,
        inventory: &mut Inventory,
        collection: Collection<'_>,
        expected: usize,
    ) -> Result<()> {
        if expected > 10_000 {
            return Err(Failure::Limit);
        }
        let path = match collection {
            Collection::Project(id) => format!("/api/1.0/projects/{id}/tasks"),
            Collection::Subtasks(id) => format!("/api/1.0/tasks/{id}/subtasks"),
        };
        let mut offsets = BTreeSet::new();
        let mut offset: Option<String> = None;
        let mut count = 0;
        loop {
            let mut params = vec![("limit", "50"), ("opt_fields", FIELDS)];
            if let Some(value) = offset.as_deref() {
                params.push(("offset", value));
            }
            let batch: Batch = reader.get(&path, &params).await?;
            if batch.data.len() > 50 || (batch.data.is_empty() && expected != 0) {
                return Err(Failure::Inconsistent);
            }
            count += batch.data.len();
            if count > expected || batch.next_page.is_some() != (count < expected) {
                return Err(Failure::Inconsistent);
            }
            for row in batch.data {
                inventory.observe(&self.0, &collection, row)?;
            }
            let Some(next) = batch.next_page else {
                return Ok(());
            };
            if !(1..=1024).contains(&next.offset.len())
                || !next.offset.bytes().all(|b| b.is_ascii_graphic())
                || next.offset.contains(&self.0.token)
                || !offsets.insert(next.offset.clone())
            {
                return Err(Failure::Inconsistent);
            }
            offset = Some(next.offset);
        }
    }
}

#[async_trait::async_trait]
impl Adapter for Client {
    fn site(&self) -> Result<Site> {
        Site::new("https://app.asana.com")?.header("authorization", &format!("Bearer {}", self.0.token))
    }
    async fn acquire(&self, reader: &mut Reader<'_>) -> Result<Page> {
        let One { data: viewer }: One<Viewer> = reader
            .get("/api/1.0/users/me", &[("opt_fields", "workspaces.gid")])
            .await?;
        if viewer.gid != self.0.user_gid
            || viewer
                .workspaces
                .iter()
                .filter(|w| w.gid == self.0.workspace_gid)
                .count()
                != 1
        {
            return Err(Failure::Permission);
        }
        let mut graph = Graph::default();
        let mut projects = vec![];
        for id in &self.0.project_gids {
            projects.push((id, self.project(reader, id, &mut graph).await?));
        }
        let mut inventory = Inventory::default();
        for (id, count) in projects {
            self.collect(reader, &mut inventory, Collection::Project(id), count)
                .await?;
        }
        while let Some((gid, count)) = inventory.next_parent() {
            self.collect(reader, &mut inventory, Collection::Subtasks(&gid), count)
                .await?;
        }
        inventory.complete(&mut graph)?;
        graph.finish(&[&self.0.token])
    }
}
