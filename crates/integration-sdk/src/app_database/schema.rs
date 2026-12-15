//! Declarative schema only. No database URL, physical schema, DDL or tenant columns.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::DatabaseError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataType {
    Boolean,
    Int64,
    Decimal,
    Text,
    Uuid,
    Date,
    Utc,
    Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreReference {
    Issue,
    ProjectMember,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub name: String,
    pub data_type: DataType,
    pub nullable: bool,
    #[serde(default)]
    pub allowed_values: Vec<String>,
    pub reference: Option<CoreReference>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForeignKey {
    pub columns: Vec<String>,
    pub table: String,
    pub target: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub primary_key: Vec<String>,
    #[serde(default)]
    pub unique: Vec<Vec<String>>,
    #[serde(default)]
    pub indexes: Vec<Vec<String>>,
    #[serde(default)]
    pub foreign_keys: Vec<ForeignKey>,
}

/// Each migration references an immutable declarative revision in the package.
/// Execution and compatibility checks belong to deployment, never Install.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Migration {
    pub version: u32,
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatabaseSchema {
    pub sdk_version: u32,
    pub version: u32,
    pub tables: Vec<Table>,
    pub migrations: Vec<Migration>,
}

pub(crate) fn identifier(s: &str) -> bool {
    (1..=48).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !matches!(
            s,
            "app_id"
                | "app_version"
                | "organization_id"
                | "tenant_id"
                | "project_id"
                | "installation_id"
                | "scope"
                | "scope_id"
                | "scope_type"
                | "data_region_id"
                | "generation"
                | "actor_id"
                | "publisher_id"
        )
}

fn distinct<T: Ord>(values: &[T]) -> bool {
    values.iter().collect::<BTreeSet<_>>().len() == values.len()
}

impl Table {
    fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == name)
    }

    fn valid_key(&self, key: &[String]) -> bool {
        (1..=8).contains(&key.len()) && distinct(key) && key.iter().all(|n| self.column(n).is_some())
    }

    fn validate(&self) -> bool {
        identifier(&self.name)
            && (1..=64).contains(&self.columns.len())
            && self.columns.iter().map(|c| &c.name).collect::<BTreeSet<_>>().len() == self.columns.len()
            && self.columns.iter().all(|c| {
                identifier(&c.name)
                    && (c.reference.is_none() || c.data_type == DataType::Int64)
                    && (c.allowed_values.is_empty()
                        || (c.data_type == DataType::Text
                            && c.allowed_values.len() <= 64
                            && distinct(&c.allowed_values)
                            && c.allowed_values.iter().all(|s| !s.is_empty() && s.len() <= 128)))
            })
            && self.valid_key(&self.primary_key)
            && self
                .primary_key
                .iter()
                .all(|n| self.column(n).is_some_and(|c| !c.nullable))
            && self.unique.len() <= 16
            && self.indexes.len() <= 16
            && self.foreign_keys.len() <= 16
            && distinct(&self.unique)
            && distinct(&self.indexes)
            && self.unique.iter().chain(&self.indexes).all(|k| self.valid_key(k))
    }

    fn links_to(&self, link: &ForeignKey, parent: &Table) -> bool {
        self.valid_key(&link.columns)
            && (parent.primary_key == link.target || parent.unique.contains(&link.target))
            && link.columns.len() == link.target.len()
            && link.columns.iter().zip(&link.target).all(|(a, b)| {
                self.column(a)
                    .zip(parent.column(b))
                    .is_some_and(|(a, b)| a.data_type == b.data_type)
            })
    }
}

impl DatabaseSchema {
    pub fn validate(&self) -> Result<(), DatabaseError> {
        let bad = DatabaseError::InvalidQuery;
        if self.sdk_version != 1
            || self.version == 0
            || self.migrations.len() != self.version as usize
            || self.migrations.len() > 256
            || !(1..=32).contains(&self.tables.len())
            || self
                .migrations
                .iter()
                .enumerate()
                .any(|(i, m)| m.version as usize != i + 1 || !crate::app_manifest::valid_digest(&m.digest))
        {
            return Err(bad);
        }
        let tables: BTreeMap<_, _> = self.tables.iter().map(|t| (t.name.as_str(), t)).collect();
        if tables.len() != self.tables.len() || self.tables.iter().any(|t| !t.validate()) {
            return Err(bad);
        }
        for t in &self.tables {
            let mut seen = BTreeSet::new();
            for fk in &t.foreign_keys {
                let parent = tables.get(fk.table.as_str()).ok_or(bad)?;
                if !seen.insert(&fk.columns) || !t.links_to(fk, parent) {
                    return Err(bad);
                }
            }
        }
        // Count issue authorization paths in dependency order. No recursive
        // interpretation of app data; a cycle or two possible parents is ambiguous.
        let mut paths: BTreeMap<&str, usize> = BTreeMap::new();
        for _ in 0..self.tables.len() {
            for t in &self.tables {
                if paths.contains_key(t.name.as_str())
                    || t.foreign_keys.iter().any(|f| !paths.contains_key(f.table.as_str()))
                {
                    continue;
                }
                let mut count = 0;
                for col in &t.columns {
                    if col.reference == Some(CoreReference::Issue) {
                        if col.nullable {
                            return Err(bad);
                        }
                        count += 1;
                    }
                }
                for f in &t.foreign_keys {
                    if paths[f.table.as_str()] > 0 && f.columns.iter().any(|n| t.column(n).is_none_or(|c| c.nullable)) {
                        return Err(bad);
                    }
                    count += paths[f.table.as_str()];
                }
                if count > 1 {
                    return Err(bad);
                }
                paths.insert(&t.name, count);
            }
        }
        if paths.len() != tables.len() {
            return Err(bad);
        }
        Ok(())
    }
}
