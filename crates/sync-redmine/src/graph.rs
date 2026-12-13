//! Typed, transport-independent graph. Normalization is deliberately strict:
//! an incomplete API response is not an empty list or proof of public visibility.
mod fields;

use crate::{Failure, Result};
pub use fields::{Definition, FieldValue, formats};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

fn require(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(Failure::InvalidResponse) }
}

macro_rules! record {
    ($name:ident { $($field:ident:$kind:ty),* $(,)? }) => {
        #[derive(Clone,Debug,Serialize,Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name { $(pub $field:$kind),* }
    }
}

record!(Named { id: i64, name: String });
record!(Project { id:i64,name:String,parent_id:Option<i64>,is_public:bool });
record!(Group { id:i64,name:String,user_ids:Vec<i64> });
record!(Membership {
    id:i64,project_id:i64,user_id:Option<i64>,group_id:Option<i64>,role_ids:Vec<i64>
});
record!(Scoped {
    id: i64,
    name: String,
    project_id: i64
});
record!(Issue {
    id:i64,project_id:i64,author_id:i64,assigned_to_id:Option<i64>,tracker_id:i64,
    status_id:i64,priority_id:i64,category_id:Option<i64>,fixed_version_id:Option<i64>,
    subject:String,description:Option<String>,is_private:bool,
    start_date:Option<Date>,due_date:Option<Date>,done_ratio:u8,estimate_minutes:Option<i32>,
    watchers:Vec<i64>,custom_fields:Vec<FieldValue>
});

// Explicitly supplied supplemental inventories (including field definitions and
// full format registry). They cannot be inferred from the fields on one issue.
record!(Manifest {
    version:String, formats:Vec<String>, definitions:Vec<Definition>,
    projects:Vec<Project>,users:Vec<Named>,groups:Vec<Group>,roles:Vec<Named>,
    memberships:Vec<Membership>,trackers:Vec<Named>,statuses:Vec<Named>,
    priorities:Vec<Named>,activities:Vec<Named>,versions:Vec<Scoped>,categories:Vec<Scoped>,
    issues:Vec<Issue>,relations:Vec<Value>,content:Vec<Value>
});

fn unique(ids: impl IntoIterator<Item = i64>) -> Result<BTreeSet<i64>> {
    let mut known = BTreeSet::new();
    for id in ids {
        require(id > 0 && known.insert(id))?;
    }
    Ok(known)
}

fn valid_label(label: &str) -> bool {
    !label.trim().is_empty() && label.chars().count() <= 255 && !label.chars().any(char::is_control)
}

fn named(labels: &[Named]) -> Result<BTreeSet<i64>> {
    require(labels.iter().all(|n| valid_label(&n.name)))?;
    unique(labels.iter().map(|n| n.id))
}

fn scoped(entries: &[Scoped], projects: &BTreeSet<i64>) -> Result<BTreeMap<i64, i64>> {
    unique(entries.iter().map(|n| n.id))?;
    require(
        entries
            .iter()
            .all(|n| valid_label(&n.name) && projects.contains(&n.project_id)),
    )?;
    Ok(entries.iter().map(|n| (n.id, n.project_id)).collect())
}

impl Manifest {
    /// JSON objects do not have a semantic key order. REST, snapshots and
    /// PostgreSQL JSONB need not serialize the same object in the same order,
    /// and serde_json/preserve_order can be enabled by another crate. Normalize
    /// all untyped objects in place before hashing the seal, rows and receipts.
    /// Arrays (including multi-select values and journal positions), numeric
    /// types and original string lexemes remain untouched.
    pub fn canonicalize_objects(&mut self) {
        for value in self
            .relations
            .iter_mut()
            .chain(&mut self.content)
            .chain(self.definitions.iter_mut().flat_map(|d| d.config.values_mut()))
            .chain(
                self.issues
                    .iter_mut()
                    .flat_map(|i| &mut i.custom_fields)
                    .map(|f| &mut f.value),
            )
        {
            value.sort_all_objects();
        }
    }

    /// Materialize parent projects before children. External parents are not
    /// silently discarded; the operator must decide and rebuild the manifest.
    pub fn ordered_projects(&self) -> Result<Vec<&Project>> {
        let mut left = self.projects.iter().collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        let mut out = vec![];
        require(!left.is_empty() && left.len() <= 100)?;
        while !left.is_empty() {
            let next = left
                .iter()
                .position(|row| row.parent_id.is_none_or(|id| seen.contains(&id)))
                .ok_or(Failure::Inconsistent)?;
            let row = left.remove(next);
            require(row.id > 0 && seen.insert(row.id) && valid_label(&row.name))?;
            if !row.is_public {
                return Err(Failure::Denied);
            }
            out.push(row);
        }
        Ok(out)
    }

    /// A caller cannot assert public visibility using an untrusted supplement.
    pub fn verify_scope(&self, catalog: &[crate::Project]) -> Result<()> {
        for project in &self.projects {
            let source = catalog.iter().find(|p| p.id == project.id).ok_or(Failure::Denied)?;
            if source.is_public != Some(true)
                || !project.is_public
                || source.parent_id != project.parent_id
                || source.name != project.name
            {
                return Err(Failure::Denied);
            }
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        let project_ids = self
            .ordered_projects()?
            .into_iter()
            .map(|p| p.id)
            .collect::<BTreeSet<_>>();
        let users = named(&self.users)?;
        let roles = named(&self.roles)?;
        let trackers = named(&self.trackers)?;
        let statuses = named(&self.statuses)?;
        let priorities = named(&self.priorities)?;
        let activities = named(&self.activities)?;
        let groups = unique(self.groups.iter().map(|g| g.id))?;
        for g in &self.groups {
            require(valid_label(&g.name) && unique(g.user_ids.iter().copied())?.is_subset(&users))?;
        }
        unique(self.memberships.iter().map(|m| m.id))?;
        for m in &self.memberships {
            require(
                project_ids.contains(&m.project_id)
                    && !m.role_ids.is_empty()
                    && unique(m.role_ids.iter().copied())?.is_subset(&roles)
                    && match (m.user_id, m.group_id) {
                        (Some(u), None) => users.contains(&u),
                        (None, Some(g)) => groups.contains(&g),
                        _ => false,
                    },
            )?;
        }
        let versions = scoped(&self.versions, &project_ids)?;
        let categories = scoped(&self.categories, &project_ids)?;
        let ids = unique(self.issues.iter().map(|i| i.id))?;
        require(ids.len() <= 10_000)?;
        for i in &self.issues {
            if i.is_private {
                return Err(Failure::Denied);
            }
            require(
                project_ids.contains(&i.project_id)
                    && users.contains(&i.author_id)
                    && i.assigned_to_id.is_none_or(|id| users.contains(&id))
                    && trackers.contains(&i.tracker_id)
                    && statuses.contains(&i.status_id)
                    && priorities.contains(&i.priority_id)
                    && valid_label(&i.subject)
                    && i.category_id
                        .is_none_or(|id| categories.get(&id) == Some(&i.project_id))
                    && i.fixed_version_id
                        .is_none_or(|id| versions.get(&id) == Some(&i.project_id))
                    && i.start_date.zip(i.due_date).is_none_or(|(a, b)| a <= b)
                    && i.done_ratio <= 100
                    && i.estimate_minutes.is_none_or(|n| n >= 0)
                    && unique(i.watchers.iter().copied())?.is_subset(&users),
            )?;
        }
        let mut files = BTreeMap::new();
        let mut keys = BTreeSet::new();
        for row in &self.content {
            let kind = row["kind"].as_str().ok_or(Failure::InvalidResponse)?;
            let id = number(&row["id"])?;
            require(keys.insert((kind, id)) && users.contains(&number(&row["author_id"])?))?;
            match kind {
                "time_entry" => require(
                    activities.contains(&number(&row["activity_id"])?) && ids.contains(&number(&row["issue_id"])?),
                )?,
                "journal" => {
                    require(ids.contains(&number(&row["issue_id"])?))?;
                    if !row["private_notes"].as_bool().ok_or(Failure::Denied)? {
                        for edit in array(row, "details")? {
                            if edit["property"] == "cf" {
                                let field = edit["name"]
                                    .as_str()
                                    .and_then(|s| s.parse::<i64>().ok())
                                    .ok_or(Failure::Denied)?;
                                if !self.definitions.iter().any(|d| d.id == field && d.visible) {
                                    return Err(Failure::Denied);
                                }
                            }
                        }
                    }
                }
                "wiki" => require(project_ids.contains(&number(&row["project_id"])?))?,
                "attachment" => {
                    let owner = number(&row["owner_id"])?;
                    if row["owner_kind"] == "issue" {
                        require(ids.contains(&owner))?;
                        files.insert(id, owner);
                    }
                }
                _ => return Err(Failure::InvalidResponse),
            }
        }
        fields::validate(self, &users, &versions, &files)
    }
}

fn number(value: &Value) -> Result<i64> {
    value.as_i64().filter(|id| *id > 0).ok_or(Failure::InvalidResponse)
}

fn optional_id(value: &Value) -> Result<Option<i64>> {
    if value.is_null() {
        Ok(None)
    } else {
        number(&value["id"]).map(Some)
    }
}

fn array<'a>(value: &'a Value, key: &str) -> Result<&'a [Value]> {
    value[key].as_array().map(Vec::as_slice).ok_or(Failure::InvalidResponse)
}

fn parse<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T> {
    serde_json::from_value(value.clone()).map_err(|_| Failure::InvalidResponse)
}

impl Manifest {
    /// The API supplies issue bodies. The caller supplies the separately verified
    /// project catalog, schema, time entries, wiki and bounded binary payloads.
    pub fn with_rest(mut self, rows: Vec<Value>) -> Result<Self> {
        require(
            self.issues.is_empty() && self.relations.is_empty() && !self.content.iter().any(|v| v["kind"] == "journal"),
        )?;
        let mut relations = BTreeMap::new();
        let mut files = BTreeSet::new();
        for row in rows {
            let id = number(&row["id"])?;
            let minutes = match &row["estimated_hours"] {
                Value::Null => None,
                raw => {
                    let n = raw.as_f64().ok_or(Failure::InvalidResponse)? * 60.0;
                    require((0.0..=i32::MAX as f64).contains(&n) && (n - n.round()).abs() < 1e-7)?;
                    Some(n.round() as i32)
                }
            };
            self.issues.push(Issue {
                id,
                project_id: number(&row["project"]["id"])?,
                author_id: number(&row["author"]["id"])?,
                assigned_to_id: optional_id(&row["assigned_to"])?,
                tracker_id: number(&row["tracker"]["id"])?,
                status_id: number(&row["status"]["id"])?,
                priority_id: number(&row["priority"]["id"])?,
                category_id: optional_id(&row["category"])?,
                fixed_version_id: optional_id(&row["fixed_version"])?,
                subject: parse(&row["subject"])?,
                description: parse(&row["description"])?,
                is_private: parse(&row["is_private"])?,
                done_ratio: parse(&row["done_ratio"])?,
                start_date: parse(&row["start_date"])?,
                due_date: parse(&row["due_date"])?,
                estimate_minutes: minutes,
                watchers: array(&row, "watchers")?
                    .iter()
                    .map(|v| number(&v["id"]))
                    .collect::<Result<_>>()?,
                custom_fields: array(&row, "custom_fields")?
                    .iter()
                    .map(|v| {
                        require(v.get("value").is_some())?;
                        Ok(FieldValue {
                            id: number(&v["id"])?,
                            value: v["value"].clone(),
                        })
                    })
                    .collect::<Result<_>>()?,
            });
            if let Some(parent) = optional_id(&row["parent"])? {
                self.relations
                    .push(json!({"issue_id":id,"issue_to_id":parent,"relation_type":"parent"}));
            }
            for edge in array(&row, "relations")? {
                let key = number(&edge["id"])?;
                require(edge["issue_id"] == id || edge["issue_to_id"] == id)?;
                if let Some(prior) = relations.insert(key, edge.clone()) {
                    require(&prior == edge)?;
                }
            }
            for (position, journal) in array(&row, "journals")?.iter().enumerate() {
                let edits = array(journal, "details")?
                    .iter()
                    .map(|e| {
                        json!({"property":e["property"],"name":e["name"],
                    "old_value":e["old_value"],"new_value":e["new_value"]})
                    })
                    .collect::<Vec<_>>();
                self.content.push(json!({"kind":"journal","id":journal["id"],"issue_id":id,"position":position,
                    "author_id":journal["user"]["id"],"created_on":journal["created_on"],"private_notes":journal["private_notes"],
                    "notes":journal["notes"],"details":edits}));
            }
            for meta in array(&row, "attachments")? {
                let file = number(&meta["id"])?;
                // A digest supplied only by the payload itself is not independent
                // integrity evidence. Older providers without SHA-256 fail closed.
                let hash = meta
                    .get("sha256")
                    .or_else(|| meta.get("digest"))
                    .and_then(Value::as_str)
                    .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or(Failure::Inconsistent)?;
                if let Some(other) = meta.get("digest") {
                    require(other == hash)?;
                }
                require(
                    files.insert(file)
                        && self.content.iter().any(|row| {
                            row["kind"] == "attachment"
                                && row["owner_kind"] == "issue"
                                && row["owner_id"] == id
                                && row["id"] == file
                                && row["sha256"] == hash
                                && row["filename"] == meta["filename"]
                                && row["size"] == meta["filesize"]
                                && row["author_id"] == meta["author"]["id"]
                                && row["created_on"] == meta["created_on"]
                        }),
                )?;
            }
        }
        for item in &self.content {
            if item["kind"] == "attachment" && item["owner_kind"] == "issue" {
                require(files.contains(&number(&item["id"])?))?;
            }
        }
        self.relations.extend(relations.into_values());
        self.validate()?;
        Ok(self)
    }
}
