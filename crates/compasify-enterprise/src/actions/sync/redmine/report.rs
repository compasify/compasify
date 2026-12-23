//! What an import run did, counted per source project so nothing is dropped silently.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const SAMPLES_PER_CODE: usize = 10;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Report {
    pub totals: BTreeMap<String, usize>,
    pub projects: BTreeMap<i64, BTreeMap<String, usize>>,
    pub warnings: Vec<Warning>,
}

/// An example of a counted problem. The interface translates `code`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Warning {
    pub code: String,
    pub project: i64,
    pub item: String,
    pub detail: String,
}

impl Report {
    pub fn add(&mut self, project: i64, counter: &str, count: usize) {
        if count == 0 {
            return;
        }
        *self.totals.entry(counter.to_owned()).or_default() += count;
        *self
            .projects
            .entry(project)
            .or_default()
            .entry(counter.to_owned())
            .or_default() += count;
    }

    /// Counts every problem and keeps the first few of each kind as examples.
    pub fn warn(&mut self, project: i64, code: &str, item: impl Into<String>, detail: impl Into<String>) {
        self.add(project, code, 1);
        if self.warnings.iter().filter(|w| w.code == code).count() < SAMPLES_PER_CODE {
            self.warnings.push(Warning {
                code: code.to_owned(),
                project,
                item: item.into(),
                detail: detail.into(),
            });
        }
    }

    pub fn total(&self, counter: &str) -> usize {
        self.totals.get(counter).copied().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_is_counted_even_when_only_a_few_are_kept_as_examples() {
        let mut report = Report::default();
        for n in 0..40 {
            report.warn(7, "status_fallbacks", format!("#{n}"), "Closed");
        }
        report.warn(8, "status_fallbacks", "#99", "Closed");
        report.warn(8, "attachments_failed", "a.png", "timeout");
        assert_eq!(report.total("status_fallbacks"), 41);
        assert_eq!(report.projects[&7]["status_fallbacks"], 40);
        assert_eq!(report.warnings.len(), SAMPLES_PER_CODE + 1);

        let saved = serde_json::to_value(&report).unwrap();
        let loaded: Report = serde_json::from_value(saved).unwrap();
        assert_eq!(loaded.projects[&8]["attachments_failed"], 1);
        assert_eq!(loaded.warnings, report.warnings);
    }
}
