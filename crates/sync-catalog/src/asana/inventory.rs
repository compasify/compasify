use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use super::{Collection, Ref, Settings, valid};
use crate::container::{Graph, required};
use crate::{Failure, Result};
use integration_sync::Timestamp;
use serde::Deserialize;

#[derive(Deserialize, Eq, PartialEq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Membership {
    project: Ref,
    is_inherited: bool,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Task {
    gid: String,
    name: String,
    completed: bool,
    modified_at: Timestamp,
    resource_subtype: String,
    workspace: Ref,
    #[serde(deserialize_with = "required")]
    parent: Option<Ref>,
    num_subtasks: usize,
    projects: Vec<Ref>,
    effective_memberships: Vec<Membership>,
}

struct Observation {
    row: Task,
    listed_in: BTreeSet<String>,
    seen_as_child: bool,
}

#[derive(Default)]
pub(super) struct Inventory {
    tasks: BTreeMap<String, Observation>,
    pending: BTreeSet<String>,
}

impl Inventory {
    pub(super) fn observe(&mut self, s: &Settings, collection: &Collection<'_>, mut row: Task) -> Result<()> {
        if !valid(&row.gid)
            || row.gid.contains(&s.token)
            || row.workspace.gid != s.workspace_gid
            || row.parent.as_ref().is_some_and(|p| !valid(&p.gid) || p.gid == row.gid)
            || row.effective_memberships.is_empty()
            || row.effective_memberships.len() > s.project_gids.len()
            || row
                .effective_memberships
                .iter()
                .any(|m| !s.project_gids.contains(&m.project.gid))
        {
            return Err(Failure::Permission);
        }
        if row.resource_subtype != "default_task" {
            return Err(Failure::Unsupported);
        }
        row.projects.sort_unstable();
        row.effective_memberships.sort_unstable();
        // Each explicit membership must appear exactly once in "projects"
        // and the full effective set. Inherited memberships are not direct.
        if row
            .effective_memberships
            .windows(2)
            .any(|p| p[0].project == p[1].project)
            || !row.projects.iter().eq(row
                .effective_memberships
                .iter()
                .filter(|m| !m.is_inherited)
                .map(|m| &m.project))
        {
            return Err(Failure::Inconsistent);
        }
        let len = self.tasks.len();
        let observed = match self.tasks.entry(row.gid.clone()) {
            Entry::Vacant(slot) => {
                if len >= 10_000 {
                    return Err(Failure::Limit);
                }
                if row.num_subtasks > 0 {
                    self.pending.insert(row.gid.clone());
                }
                slot.insert(Observation {
                    row,
                    listed_in: BTreeSet::new(),
                    seen_as_child: false,
                })
            }
            Entry::Occupied(slot) => {
                if slot.get().row != row {
                    return Err(Failure::Inconsistent);
                }
                slot.into_mut()
            }
        };
        match collection {
            Collection::Project(id) => {
                if !observed.row.projects.iter().any(|p| p.gid == *id) || !observed.listed_in.insert((*id).to_owned()) {
                    return Err(Failure::Inconsistent);
                }
            }
            Collection::Subtasks(parent) => {
                if observed.row.parent.as_ref().is_none_or(|p| p.gid != *parent) || observed.seen_as_child {
                    return Err(Failure::Inconsistent);
                }
                observed.seen_as_child = true;
            }
        }
        Ok(())
    }

    pub(super) fn next_parent(&mut self) -> Option<(String, usize)> {
        let id = self.pending.pop_first()?;
        let count = self.tasks[&id].row.num_subtasks;
        Some((id, count))
    }

    pub(super) fn complete(self, graph: &mut Graph) -> Result<()> {
        for observation in self.tasks.values() {
            let row = &observation.row;
            if observation.listed_in.len() != row.projects.len() || observation.seen_as_child != row.parent.is_some() {
                return Err(Failure::Inconsistent);
            }
            let mut expected: BTreeSet<_> = row.projects.iter().collect();
            let issue = graph.issue(
                &row.gid,
                row.name.clone(),
                row.modified_at,
                if row.completed { "completed" } else { "open" },
            )?;
            if let Some(parent) = &row.parent {
                let p = self.tasks.get(&parent.gid).ok_or(Failure::Permission)?;
                expected.extend(p.row.effective_memberships.iter().map(|m| &m.project));
                graph.link(&issue, "parent", "issue", &parent.gid)?;
            }
            if !expected
                .into_iter()
                .eq(row.effective_memberships.iter().map(|m| &m.project))
            {
                return Err(Failure::Inconsistent);
            }
            for m in &row.effective_memberships {
                graph.link(
                    &issue,
                    if m.is_inherited { "inherited_project" } else { "project" },
                    "source_project",
                    &m.project.gid,
                )?;
            }
        }
        Ok(())
    }
}
