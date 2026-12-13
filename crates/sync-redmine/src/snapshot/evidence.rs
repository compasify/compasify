//! The evidence digest is supplied independently of the export. A retained
//! identity is attached to individual records, not inferred from a shared
//! anonymous placeholder, a display name, or the operator running the job.
use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{Error, Manifest, Result, Trust};

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Inventory {
    pub active: usize,
    pub deleted: usize,
    pub anonymized: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Evidence {
    instance_fingerprint: String,
    frozen_at: Timestamp,
    users: Vec<User>,
    attributions: Vec<Attribution>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct User {
    id: i64,
    name: String,
    state: State,
    authority: Authority,
    evidence_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Active,
    Deleted,
    Anonymized,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Authority {
    Directory,
    RetainedArchive,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Attribution {
    kind: String,
    id: i64,
    author_id: i64,
}

impl Evidence {
    pub(super) fn verify(&self, trust: &Trust, graph: &Manifest) -> Result<(Inventory, BTreeSet<i64>)> {
        if self.instance_fingerprint != trust.instance_fingerprint
            || self.frozen_at != trust.frozen_at
            || self.users.len() != graph.users.len()
            || self.attributions.len() != graph.issues.len() + graph.content.len()
        {
            return Err(Error::Identity);
        }
        let mut inventory = Inventory::default();
        let mut inactive_users = BTreeSet::new();
        let mut references = BTreeSet::new();
        let mut users = BTreeMap::new();
        for row in &self.users {
            if row.evidence_id.is_empty()
                || row.evidence_id.len() > 128
                || !row
                    .evidence_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b))
                || !references.insert(&row.evidence_id)
                || users.insert(row.id, &row.name).is_some()
            {
                return Err(Error::Identity);
            }
            match (&row.state, &row.authority) {
                (State::Active, Authority::Directory) => inventory.active += 1,
                (State::Deleted, Authority::RetainedArchive) => {
                    inventory.deleted += 1;
                    inactive_users.insert(row.id);
                }
                (State::Anonymized, Authority::RetainedArchive) => {
                    inventory.anonymized += 1;
                    inactive_users.insert(row.id);
                }
                _ => return Err(Error::Identity),
            }
        }
        if graph.users.iter().any(|u| users.get(&u.id).copied() != Some(&u.name)) {
            return Err(Error::Identity);
        }
        let mut links = BTreeMap::new();
        for event in &self.attributions {
            if links.insert((event.kind.as_str(), event.id), event.author_id).is_some() {
                return Err(Error::Identity);
            }
        }
        for issue in &graph.issues {
            if links.remove(&("issue", issue.id)) != Some(issue.author_id) {
                return Err(Error::Identity);
            }
        }
        for event in &graph.content {
            let kind = event["kind"].as_str().ok_or(Error::Graph)?;
            let id = event["id"].as_i64().ok_or(Error::Graph)?;
            let author = event["author_id"].as_i64().ok_or(Error::Graph)?;
            if links.remove(&(kind, id)) != Some(author) {
                return Err(Error::Identity);
            }
        }
        Ok((inventory, inactive_users))
    }
}
