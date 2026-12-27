//! Turns the attribute changes of a Redmine journal into activity entries.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use sync_redmine::staged::{StagedDetail, StagedIssue};

use super::import::{ImportMapping, truncate_chars};

const MAX_DISPLAY: usize = 500;

pub(super) struct Sources<'a> {
    pub mapping: &'a ImportMapping,
    pub names: &'a BTreeMap<String, BTreeMap<i64, String>>,
    /// Local names by kind and local id.
    pub targets: &'a BTreeMap<String, BTreeMap<i64, String>>,
    pub issues: &'a HashMap<i64, u64>,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Change {
    pub field: String,
    pub old_value: Option<Value>,
    pub new_value: Option<Value>,
    pub old_display: Option<String>,
    pub new_display: Option<String>,
}

type Side = (Option<Value>, Option<String>);

impl Sources<'_> {
    fn name(&self, kind: &str, id: i64) -> String {
        self.names
            .get(kind)
            .and_then(|known| known.get(&id))
            .cloned()
            .unwrap_or_else(|| format!("#{id}"))
    }

    /// A value that has a counterpart here keeps the link, others stay readable text.
    fn mapped(&self, kind: &str, map: &BTreeMap<i64, i64>, raw: &str) -> Side {
        let Ok(id) = raw.parse::<i64>() else {
            return text(raw);
        };
        match map.get(&id) {
            Some(target) => {
                let name = self.targets.get(kind).and_then(|known| known.get(target)).cloned();
                (Some(json!(target)), Some(name.unwrap_or_else(|| self.name(kind, id))))
            }
            None => (None, Some(self.name(kind, id))),
        }
    }

    fn named(&self, kind: &str, raw: &str) -> Side {
        raw.parse::<i64>()
            .map_or_else(|_| text(raw), |id| (None, Some(self.name(kind, id))))
    }

    /// Returns `None` for a custom field that this import does not show to everyone.
    pub fn change(&self, detail: &StagedDetail) -> Option<Change> {
        let sides = |convert: &dyn Fn(&str) -> Side| {
            let (old_value, old_display) = detail.old_value.as_deref().map(convert).unwrap_or_default();
            let (new_value, new_display) = detail.new_value.as_deref().map(convert).unwrap_or_default();
            Change {
                field: String::new(),
                old_value,
                new_value,
                old_display,
                new_display,
            }
        };
        let (field, change) = match (detail.property.as_str(), detail.name.as_str()) {
            ("attr", "status_id") => (
                "status_id".to_owned(),
                sides(&|raw| self.mapped("status", &self.mapping.statuses, raw)),
            ),
            ("attr", "tracker_id") => (
                "issue_type_id".to_owned(),
                sides(&|raw| self.mapped("tracker", &self.mapping.trackers, raw)),
            ),
            ("attr", "priority_id") => (
                "priority_id".to_owned(),
                sides(&|raw| self.mapped("priority", &self.mapping.priorities, raw)),
            ),
            ("attr", "assigned_to_id") => (
                "assignee_id".to_owned(),
                sides(&|raw| self.mapped("user", &self.mapping.users, raw)),
            ),
            ("attr", "subject") => ("summary".to_owned(), sides(&text)),
            ("attr", "description") => ("description".to_owned(), Change::default()),
            ("attr", "start_date" | "due_date") => (detail.name.clone(), sides(&text)),
            ("attr", "estimated_hours") => (
                "original_estimate_minutes".to_owned(),
                sides(&|raw| {
                    let minutes = raw.parse::<f64>().ok().map(|hours| json!((hours * 60.0).round()));
                    (minutes, Some(format!("{raw}h")))
                }),
            ),
            ("attr", "done_ratio") => (
                "percent_complete".to_owned(),
                sides(&|raw| (None, Some(format!("{raw}%")))),
            ),
            ("attr", "parent_id") => (
                "parent_id".to_owned(),
                sides(&|raw| {
                    let local = raw.parse::<i64>().ok().and_then(|id| self.issues.get(&id));
                    (local.map(|id| json!(id)), Some(format!("Redmine #{raw}")))
                }),
            ),
            ("attr", "fixed_version_id") => ("fix_versions".to_owned(), sides(&|raw| self.named("version", raw))),
            ("attr", "category_id") => ("components".to_owned(), sides(&|raw| self.named("category", raw))),
            ("cf", id) => {
                let id = id.parse::<i64>().ok()?;
                let field = self.names.get("field")?.get(&id)?;
                (field.clone(), sides(&text))
            }
            ("attachment", _) => ("attachment".to_owned(), sides(&text)),
            ("relation", kind) => (
                "link".to_owned(),
                sides(&|raw| (None, Some(format!("{} Redmine #{raw}", kind.replace('_', " "))))),
            ),
            (_, name) => (name.trim_end_matches("_id").to_owned(), sides(&text)),
        };
        Some(Change {
            field: truncate_chars(&field, 255),
            ..change
        })
    }
}

fn text(raw: &str) -> Side {
    (None, Some(truncate_chars(raw, MAX_DISPLAY)))
}

/// When the issue last changed its status, if the source recorded it.
pub(super) fn last_status_change(issue: &StagedIssue) -> Option<&str> {
    issue
        .journals
        .iter()
        .rev()
        .find(|journal| {
            journal
                .details
                .iter()
                .any(|detail| detail.property == "attr" && detail.name == "status_id")
        })
        .and_then(|journal| journal.created_on.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detail(property: &str, name: &str, old: Option<&str>, new: Option<&str>) -> StagedDetail {
        StagedDetail {
            property: property.into(),
            name: name.into(),
            old_value: old.map(str::to_owned),
            new_value: new.map(str::to_owned),
        }
    }

    #[test]
    fn journal_details_link_to_local_values_or_stay_readable() {
        let mapping: ImportMapping = serde_json::from_value(json!({
            "projects": {"7": 1}, "trackers": {}, "statuses": {"5": 50}, "priorities": {}
        }))
        .unwrap();
        let names = BTreeMap::from([
            ("status".to_owned(), BTreeMap::from([(4, "Old state".to_owned())])),
            ("field".to_owned(), BTreeMap::from([(3, "Customer".to_owned())])),
        ]);
        let targets = BTreeMap::from([("status".to_owned(), BTreeMap::from([(50, "Done".to_owned())]))]);
        let sources = Sources {
            mapping: &mapping,
            names: &names,
            targets: &targets,
            issues: &HashMap::new(),
        };

        let status = sources
            .change(&detail("attr", "status_id", Some("4"), Some("5")))
            .unwrap();
        assert_eq!(status.field, "status_id");
        assert_eq!(
            (status.old_value, status.old_display.as_deref()),
            (None, Some("Old state"))
        );
        assert_eq!(
            (status.new_value, status.new_display.as_deref()),
            (Some(json!(50)), Some("Done"))
        );

        let ratio = sources
            .change(&detail("attr", "done_ratio", Some("0"), Some("40")))
            .unwrap();
        assert_eq!(ratio.new_display.as_deref(), Some("40%"));
        let custom = sources.change(&detail("cf", "3", None, Some("ACME"))).unwrap();
        assert_eq!((custom.field.as_str(), custom.old_display), ("Customer", None));
        assert!(sources.change(&detail("cf", "8", None, Some("secret"))).is_none());
    }
}
