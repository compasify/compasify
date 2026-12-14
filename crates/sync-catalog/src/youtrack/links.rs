//! A link row represents a direction of a link type, not one relationship.
//! Page *each* row's targets separately, never rely on a nested preview.
use super::{REFERENCE, collect, expect, id, issue_id};
use crate::{
    Failure, Reader, Result,
    hierarchy::{Fields, Graph, fields, text},
};
use integration_sync::{Field, Key};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const GROUPS: &str = "id,direction,linkType(id,name,directed,aggregation,sourceToTarget,targetToSource)";

#[derive(Default)]
pub(super) struct Links {
    groups: Option<BTreeSet<String>>,
    types: BTreeMap<String, Fields>,
    // Observations keyed by (type, logical source, logical target).
    witnesses: BTreeMap<(String, String, String), BTreeSet<String>>,
}

impl Links {
    pub async fn read(
        &mut self,
        reader: &mut Reader<'_>,
        project: &str,
        source: &str,
        issues: &BTreeMap<String, Value>,
    ) -> Result<()> {
        let base = format!("/api/issues/{source}/links");
        let mut groups = BTreeSet::new();
        for row in collect(reader, &base, GROUPS, 32).await? {
            expect(&row, "IssueLink")?;
            let kind = &row["linkType"];
            expect(kind, "IssueLinkType")?;
            let type_id = id(kind)?;
            let directed = kind["directed"].as_bool().ok_or(Failure::Invalid)?;
            let suffix = match (directed, row["direction"].as_str()) {
                (true, Some("OUTWARD")) => "s",
                (true, Some("INWARD")) => "t",
                (false, Some("BOTH")) => "",
                _ => return Err(Failure::Inconsistent),
            };
            let group = format!("{type_id}{suffix}");
            if row["id"] != group {
                return Err(Failure::Inconsistent);
            }
            groups.insert(group.clone());
            let attributes = fields([
                ("id", Field::Text(type_id.to_owned())),
                ("name", Field::Text(text(&kind["name"])?.to_owned())),
                ("directed", Field::Bool(directed)),
                (
                    "aggregation",
                    Field::Bool(kind["aggregation"].as_bool().ok_or(Failure::Invalid)?),
                ),
                ("forward", Field::Text(text(&kind["sourceToTarget"])?.to_owned())),
                (
                    "reverse",
                    if directed {
                        Field::Text(text(&kind["targetToSource"])?.to_owned())
                    } else {
                        Field::Null
                    },
                ),
            ]);
            if *self
                .types
                .entry(type_id.to_owned())
                .or_insert_with(|| attributes.clone())
                != attributes
            {
                return Err(Failure::Inconsistent);
            }
            for item in collect(reader, &format!("{base}/{group}/issues"), REFERENCE, 48).await? {
                let target = issue_id(&item, project)?;
                if !issues.contains_key(target) {
                    return Err(Failure::Permission);
                }
                let (from, to) = if suffix == "t" || (!directed && source > target) {
                    (target, source)
                } else {
                    (source, target)
                };
                let key = (type_id.to_owned(), from.to_owned(), to.to_owned());
                if from == to || !self.witnesses.entry(key).or_default().insert(source.to_owned()) {
                    return Err(Failure::Inconsistent);
                }
            }
        }
        for (type_id, meta) in &self.types {
            if meta["directed"] == Field::Bool(true)
                && (!groups.contains(&format!("{type_id}s")) || !groups.contains(&format!("{type_id}t")))
            {
                return Err(Failure::Inconsistent);
            }
        }
        if *self.groups.get_or_insert_with(|| groups.clone()) != groups {
            return Err(Failure::Inconsistent);
        }
        Ok(())
    }

    pub fn finish(self, graph: &mut Graph) -> Result<()> {
        for ((kind, from, to), ends) in self.witnesses {
            if !ends.contains(&from) || !ends.contains(&to) {
                return Err(Failure::Inconsistent);
            }
            graph.edge(
                Key::global("issue", from),
                "link",
                Key::global("issue", to),
                self.types[&kind].clone(),
            )?;
        }
        Ok(())
    }
}
