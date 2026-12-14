//! Connector-independent types. No database, networking, user provisioning or deletion.
use std::collections::{BTreeMap, BTreeSet};

pub use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub mod acceptance;
pub mod conflict;

/// A source clock used for ordering must survive the ledger's microsecond
/// precision unchanged. Never round two different observations into one.
pub fn exact_microseconds(stamp: Timestamp) -> bool {
    stamp.subsec_nanosecond() % 1_000 == 0
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Key {
    pub kind: String,
    pub id: String,
    parents: Vec<(String, String)>,
}

impl Key {
    pub fn global(kind: impl Into<String>, id: impl ToString) -> Self {
        Self {
            kind: kind.into(),
            id: id.to_string(),
            parents: Vec::new(),
        }
    }

    pub fn child(&self, kind: impl Into<String>, id: impl ToString) -> Self {
        let mut child = Self::global(kind, id);
        child.parents.clone_from(&self.parents);
        child.parents.push((self.kind.clone(), self.id.clone()));
        child
    }

    /// Preserve ordinary remote IDs; reserve '~' for collision-free local paths and escapes.
    pub fn source_id(&self) -> String {
        if self.parents.is_empty() {
            return if self.id.starts_with('~') {
                format!("~{}", self.id)
            } else {
                self.id.clone()
            };
        }
        format!(
            "~{}",
            serde_json::to_string(&(&self.parents, &self.id)).expect("string path")
        )
    }

    pub fn valid(&self) -> bool {
        let valid = |s: &str| !s.trim().is_empty() && !s.contains('\0');
        valid(&self.kind)
            && self.kind.len() <= 64
            && valid(&self.id)
            && self.source_id().len() <= 1024
            && self.parents.iter().all(|(k, id)| valid(k) && valid(id))
    }
}

/// Canonical fields are typed by the adapter, not guessed from strings. Set order and
/// duplicate members are irrelevant; arrays of journal edits, for example, keep their order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Null,
    Bool(bool),
    Integer(i64),
    Text(String),
    Time(Timestamp),
    List(Vec<Field>),
    Set(BTreeSet<Field>),
    Object(BTreeMap<String, Field>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Public,
    Restricted(BTreeSet<Key>),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub key: Key,
    pub version: String,
    pub updated_at: Option<Timestamp>,
    pub fields: BTreeMap<String, Field>,
    pub visibility: Visibility,
}

impl Node {
    /// Versions and transport metadata (page cursor, request time, URL, etc.) aren't content.
    pub fn checksum(&self) -> String {
        digest(&(&self.fields, &self.visibility))
    }
}

fn digest(value: &impl Serialize) -> String {
    hex::encode(Sha256::digest(
        serde_json::to_vec(value).expect("canonical graph values"),
    ))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub from: Key,
    pub relation: String,
    pub to: Key,
    pub attributes: BTreeMap<String, Field>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnresolvedReference {
    pub edge: Edge,
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub unresolved: Vec<UnresolvedReference>,
    pub next_cursor: Option<String>,
    /// True only if the connector verified this page, including permission and pagination limits.
    pub complete: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub read: bool,
    pub write: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Cutover,
    Mirror,
    Bidirectional,
}

impl Mode {
    pub fn allowed(self, capabilities: Capabilities) -> bool {
        capabilities.read && (self != Self::Bidirectional || capabilities.write)
    }

    pub fn outbound(self, capabilities: Capabilities) -> bool {
        self == Self::Bidirectional && self.allowed(capabilities)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cutover => "cutover",
            Self::Mirror => "mirror",
            Self::Bidirectional => "bidirectional",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Create,
    Update,
    Unchanged,
    Conflict,
    Error,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Unchanged => "unchanged",
            Self::Conflict => "conflict",
            Self::Error => "error",
        }
    }

    pub fn advances(self) -> bool {
        matches!(self, Self::Create | Self::Update | Self::Unchanged)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Baseline<'a> {
    pub checksum: &'a str,
    pub target_version: &'a str,
    pub source_updated_at: Option<Timestamp>,
}

/// Identical decision in dry-run and locked execution. An unmapped but already occupied
/// destination needs explicit reconciliation, not an implicit overwrite or adoption.
pub fn decide(node: &Node, baseline: Option<Baseline<'_>>, target_version: Option<&str>, permitted: bool) -> Decision {
    if !permitted
        || !node.key.valid()
        || node.version.trim().is_empty()
        || node.version.contains('\0')
        || node.visibility == Visibility::Unknown
    {
        return Decision::Error;
    }
    match (baseline, target_version) {
        (None, None) => Decision::Create,
        (Some(last), Some(current)) if current == last.target_version => {
            if node.checksum() == last.checksum {
                Decision::Unchanged
            } else if last.source_updated_at.is_some() && node.updated_at <= last.source_updated_at {
                Decision::Conflict
            } else {
                Decision::Update
            }
        }
        _ => Decision::Conflict,
    }
}

#[cfg(test)]
mod tests;
