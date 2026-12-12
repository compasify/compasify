use super::{Row, clean, invalid, remember};
use crate::{
    Result,
    core::{Project, TaskUid},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

const MAX_DEPTH: usize = 64;
const MAX_PATH: usize = 1024;

struct Node {
    parent: Option<u32>,
    code: String,
    name: String,
}

#[derive(Default)]
pub(super) struct Hierarchy {
    root: Option<u32>,
    nodes: BTreeMap<u32, Node>,
}

impl Hierarchy {
    pub(super) fn insert(&mut self, row: &Row<'_, '_>) -> Result<()> {
        let id = row.required("wbs_id")?.parse::<u32>().map_err(invalid)?;
        // A P6 project root may point to its external EPS, absent from the export.
        let root = row.get("proj_node_flag") == Some("Y");
        if root && self.root.replace(id).is_some() {
            return Err(invalid("multiple WBS project roots"));
        }
        let parent = match row.get("parent_wbs_id") {
            None | Some("0") => None,
            _ => Some(row.id("parent_wbs_id")?),
        };
        let code = row
            .get("wbs_short_name")
            .map(str::to_owned)
            .unwrap_or_else(|| id.to_string());
        let name = row.get("wbs_name").unwrap_or(&code).to_owned();
        if code.len() > 256
            || self.nodes.len() >= 50_000
            || self.nodes.insert(id, Node { parent, code, name }).is_some()
        {
            return Err(invalid("oversize or duplicate WBS node"));
        }
        Ok(())
    }

    fn path(&self, id: u32) -> Result<String> {
        let mut parts = Vec::new();
        let mut visited = BTreeSet::new();
        let mut current = Some(id);
        while let Some(key) = current {
            if !visited.insert(key) {
                return Err(invalid("cyclic WBS hierarchy"));
            }
            let node = self.nodes.get(&key).ok_or_else(|| invalid("unknown WBS node"))?;
            if self.root == Some(key) {
                if node.parent.is_some_and(|p| self.nodes.contains_key(&p)) {
                    return Err(invalid("WBS project root has an internal parent"));
                }
                break;
            }
            if parts.len() >= MAX_DEPTH {
                return Err(invalid("WBS depth limit exceeded"));
            }
            parts.push(node.code.as_str());
            current = node.parent;
        }
        parts.reverse();
        let mut path = String::new();
        for part in parts {
            if path.is_empty() || part.strip_prefix(&path).is_some_and(|suffix| suffix.starts_with('.')) {
                path = part.to_owned();
            } else {
                path.push('.');
                path.push_str(part);
            }
        }
        if path.len() > MAX_PATH {
            return Err(invalid("WBS path too long"));
        }
        Ok(path)
    }

    pub(super) fn apply(self, project: &mut Project, activities: Vec<(TaskUid, u32)>) -> Result<()> {
        let mut paths = BTreeMap::new();
        for (&id, node) in &self.nodes {
            let path = self.path(id)?;
            if Some(id) == self.root {
                project.info.name.clone_from(&node.name);
            } else {
                remember(&mut project.extras, &format!("wbs:{path}"), &node.name);
            }
            paths.insert(id, path);
        }
        for (uid, id) in activities {
            let path = paths.get(&id).ok_or_else(|| invalid("unknown activity WBS"))?;
            let task = project
                .tasks
                .get_mut(uid)
                .ok_or_else(|| invalid("unknown WBS activity"))?;
            if !path.is_empty() {
                task.wbs = Some(path.clone());
            }
        }
        Ok(())
    }
}

/// Plan the export once. Only activity IDs in this map may appear in TASKPRED or TASKRSRC.
pub(super) fn write(project: &Project, out: &mut String) -> Result<BTreeMap<TaskUid, usize>> {
    let mut activities = BTreeMap::new();
    let mut parents: Vec<(u16, usize, String)> = Vec::new();
    let mut codes = BTreeMap::new();
    let mut summaries = BTreeSet::new();
    let names: BTreeMap<_, _> = project
        .extras
        .0
        .iter()
        .filter(|e| e.origin == "xer")
        .filter_map(|e| e.key.strip_prefix("wbs:").map(|path| (path, e.payload.as_str())))
        .collect();
    let mut rows = project
        .tasks
        .iter()
        .filter(|t| !t.is_null && t.uid().get() != 0)
        .peekable();
    let mut inactive_level = None;
    while let Some(task) = rows.next() {
        let level = task.outline_level.get();
        if inactive_level.is_some_and(|l| level > l) {
            continue;
        }
        inactive_level = None;
        while parents.last().is_some_and(|(l, _, _)| *l >= level) {
            parents.pop();
        }
        if !task.active {
            inactive_level = Some(level);
            continue;
        }
        let uid = task.uid();
        let mut parent = parents.last().map_or(1, |p| p.1);
        // As in the CPM engine, the next non-null row determines the role. Do
        // this before scheduling so an invalid summary edge gets a precise error.
        if rows.peek().is_some_and(|next| next.outline_level.get() > level) {
            if parents.len() >= MAX_DEPTH {
                return Err(invalid("WBS depth limit exceeded"));
            }
            let code = task
                .wbs
                .as_deref()
                .and_then(|s| s.rsplit('.').next())
                .filter(|s| !s.is_empty())
                .map(clean)
                .unwrap_or_else(|| format!("W{}", uid.get()));
            let path = parents
                .last()
                .map_or_else(|| code.clone(), |p| format!("{}.{code}", p.2));
            let id = codes.len() + 2;
            if code.len() > 256 || path.len() > MAX_PATH || codes.insert((parent, code.clone()), id).is_some() {
                return Err(invalid("duplicate or oversize summary WBS"));
            }
            let _ = write!(out, "%R\t{id}\t1\t{parent}\tN\t{code}\t{}\r\n", clean(&task.name));
            parents.push((level, id, path));
            summaries.insert(uid);
            continue;
        }
        // Imported P6 paths are carried by flat leaves. In an outlined MSPDI
        // project the leaf's own code identifies an activity, not another WBS.
        if parents.is_empty()
            && let Some(path) = task.wbs.as_deref().filter(|s| !s.is_empty())
        {
            if path.len() > MAX_PATH {
                return Err(invalid("WBS path too long"));
            }
            let mut prefix = String::new();
            for (depth, part) in path.split('.').enumerate() {
                if depth >= MAX_DEPTH || part.is_empty() || part.len() > 256 {
                    return Err(invalid("invalid WBS path"));
                }
                if !prefix.is_empty() {
                    prefix.push('.');
                }
                prefix.push_str(part);
                let code = clean(part);
                let id = codes.len() + 2;
                parent = *codes.entry((parent, code.clone())).or_insert_with(|| {
                    let name = clean(names.get(prefix.as_str()).copied().unwrap_or(part));
                    let _ = write!(out, "%R\t{id}\t1\t{parent}\tN\t{code}\t{name}\r\n");
                    id
                });
            }
        }
        activities.insert(uid, parent);
    }
    for task in project
        .tasks
        .iter()
        .chain(project.summary_task.iter())
        .filter(|t| t.uid().get() == 0 || activities.contains_key(&t.uid()) || summaries.contains(&t.uid()))
    {
        if (!task.predecessors.is_empty() && (task.uid().get() == 0 || summaries.contains(&task.uid())))
            || task
                .predecessors
                .iter()
                .any(|l| l.predecessor.get() == 0 || summaries.contains(&l.predecessor))
        {
            return Err(invalid("P6 cannot represent links to or from summary tasks"));
        }
    }
    Ok(activities)
}
