//! Offline parity of two independently enumerated inventories in one frozen scope.
//! Neither inventory is a ledger. The adapter owns canonical evidence generation;
//! parity alone cannot establish coverage, provenance, replay safety or acceptance.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

const MAX_KINDS: usize = 128;
/// Reject an oversized inventory outright. Never truncate it to fit a comparison.
pub const MAX_RECORDS: usize = 250_000;

/// Sensitive input. Bound bytes before deserializing and do not publish the manifest.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    /// Explicit, including empty kinds. Omission is not evidence of zero records.
    pub kinds: Vec<String>,
    pub records: Vec<Record>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub kind: String,
    /// Canonical scoped identity, e.g. [`crate::Key::source_id`]. Compared byte-for-byte.
    pub id: String,
    /// Lowercase SHA-256 of complete, typed evidence, including applicable parent,
    /// author, clock, ordered history, relation direction/delay and file identity.
    pub digest: String,
}

impl fmt::Debug for Inventory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inventory")
            .field("kinds", &self.kinds.len())
            .field("records", &self.records.len())
            .finish()
    }
}

impl fmt::Debug for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Record(<redacted>)")
    }
}

/// Counts are by distinct identity. Duplicate counts are excess occurrences;
/// an identity repeated on either side is never a match, even for equal digests.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Counts {
    pub expected: usize,
    pub actual: usize,
    pub matched: usize,
    pub missing: usize,
    pub extra: usize,
    /// Different digests for identities occurring exactly once on each side.
    pub mismatched: usize,
    pub duplicate_expected: usize,
    pub duplicate_actual: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Report {
    /// Structural equality only. Never authorizes acceptance or rollout.
    pub matched: bool,
    pub by_kind: BTreeMap<String, Counts>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidKinds,
    InvalidRecord,
    TooManyRecords,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidKinds => "incomplete or invalid inventory kinds",
            Self::InvalidRecord => "invalid inventory record",
            Self::TooManyRecords => "inventory exceeds record limit",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Default)]
struct Index<'a> {
    // None means ambiguous: do not pick a winner by encounter order.
    entries: BTreeMap<&'a str, Option<&'a str>>,
    duplicates: usize,
}

fn index<'a>(required: &BTreeSet<&str>, inventory: &'a Inventory) -> Result<BTreeMap<&'a str, Index<'a>>, Error> {
    if inventory.records.len() > MAX_RECORDS {
        return Err(Error::TooManyRecords);
    }
    if inventory.kinds.len() != required.len() {
        return Err(Error::InvalidKinds);
    }
    let mut kinds = BTreeMap::new();
    for kind in &inventory.kinds {
        if !required.contains(kind.as_str()) || kinds.insert(kind.as_str(), Index::default()).is_some() {
            return Err(Error::InvalidKinds);
        }
    }
    for Record { kind, id, digest } in &inventory.records {
        let index = kinds.get_mut(kind.as_str()).ok_or(Error::InvalidKinds)?;
        if !(1..=1024).contains(&id.len())
            || id.trim() != id.as_str()
            || id.chars().any(char::is_control)
            || digest.len() != 64
            || !digest.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(Error::InvalidRecord);
        }
        index
            .entries
            .entry(id.as_str())
            .and_modify(|value| {
                *value = None;
                index.duplicates += 1;
            })
            .or_insert(Some(digest.as_str()));
    }
    Ok(kinds)
}

fn counts(expected: &Index<'_>, actual: &Index<'_>) -> Counts {
    let mut result = Counts {
        expected: expected.entries.len(),
        actual: actual.entries.len(),
        duplicate_expected: expected.duplicates,
        duplicate_actual: actual.duplicates,
        ..Counts::default()
    };
    for (id, source) in &expected.entries {
        match (source, actual.entries.get(id)) {
            (_, None) => result.missing += 1,
            (Some(a), Some(Some(b))) if a == b => result.matched += 1,
            (Some(_), Some(Some(_))) => result.mismatched += 1,
            _ => {} // Ambiguous; counted as duplicates instead.
        }
    }
    let shared = result.expected - result.missing;
    result.extra = result.actual - shared;
    result
}

/// `required` must be fixed, trusted, public kind names from the adapter, never
/// inferred from the supplied manifests. Only these names and counts are emitted.
/// Missing declarations or malformed records fail closed, not as partial reports.
pub fn compare(required: &[&str], expected: &Inventory, actual: &Inventory) -> Result<Report, Error> {
    if !(1..=MAX_KINDS).contains(&required.len()) {
        return Err(Error::InvalidKinds);
    }
    let mut names = BTreeSet::new();
    for &kind in required {
        if !(1..=64).contains(&kind.len())
            || !kind.as_bytes()[0].is_ascii_lowercase()
            || !kind
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
            || !names.insert(kind)
        {
            return Err(Error::InvalidKinds);
        }
    }
    let source = index(&names, expected)?;
    let target = index(&names, actual)?;
    let mut by_kind = BTreeMap::new();
    for kind in names {
        by_kind.insert(kind.to_owned(), counts(&source[kind], &target[kind]));
    }
    let matched = by_kind.values().all(|c| {
        c.expected == c.matched && c.actual == c.matched && c.duplicate_expected == 0 && c.duplicate_actual == 0
    });
    Ok(Report { matched, by_kind })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REQUIRED: &[&str] = &["issue", "journal"];

    fn row(kind: &str, id: &str, byte: &str) -> Record {
        Record {
            kind: kind.into(),
            id: id.into(),
            digest: byte.repeat(64),
        }
    }

    fn inventory(records: Vec<Record>) -> Inventory {
        Inventory {
            kinds: REQUIRED.iter().map(|&name| name.to_owned()).collect(),
            records,
        }
    }

    #[test]
    fn empty_means_explicitly_empty_on_both_sides() {
        let empty = inventory(vec![]);
        let report = compare(REQUIRED, &empty, &empty).unwrap();
        assert!(report.matched);
        assert_eq!(report.by_kind["issue"], Counts::default());

        let one = inventory(vec![row("issue", "1", "a")]);
        let report = compare(REQUIRED, &empty, &one).unwrap();
        assert!(!report.matched);
        assert_eq!(report.by_kind["issue"].extra, 1);
        let report = compare(REQUIRED, &one, &empty).unwrap();
        assert!(!report.matched);
        assert_eq!(report.by_kind["issue"].missing, 1);
    }

    #[test]
    fn equal_totals_cannot_hide_substituted_ids_or_swapped_content() {
        let source = inventory(vec![row("issue", "1", "a"), row("issue", "2", "b")]);
        let substituted = inventory(vec![row("issue", "1", "a"), row("issue", "3", "b")]);
        let report = compare(REQUIRED, &source, &substituted).unwrap();
        assert!(!report.matched);
        assert_eq!(
            report.by_kind["issue"],
            Counts {
                expected: 2,
                actual: 2,
                matched: 1,
                missing: 1,
                extra: 1,
                ..Counts::default()
            }
        );
        let swapped = inventory(vec![row("issue", "1", "b"), row("issue", "2", "a")]);
        let report = compare(REQUIRED, &source, &swapped).unwrap();
        assert!(!report.matched);
        assert_eq!(report.by_kind["issue"].mismatched, 2);
    }

    #[test]
    fn scoped_ids_and_kinds_are_distinct_and_input_order_does_not_matter() {
        let child = |parent| crate::Key::global("issue", parent).child("journal", 7).source_id();
        let source = inventory(vec![
            row("issue", "1", "a"),
            row("journal", "1", "a"),
            row("journal", &child(1), "b"),
            row("journal", &child(2), "c"),
        ]);
        let mut target = source.clone();
        target.records.reverse();
        target.kinds.reverse();
        let report = compare(REQUIRED, &source, &target).unwrap();
        assert!(report.matched);
        assert_eq!(report.by_kind["journal"].matched, 3);
        target.records[0].id = child(3);
        let report = compare(REQUIRED, &source, &target).unwrap();
        assert!(!report.matched);
        assert_eq!(report.by_kind["journal"].missing, 1);
        assert_eq!(report.by_kind["journal"].extra, 1);
    }

    #[test]
    fn repeated_id_never_counts_even_when_same_on_both_sides() {
        let single = inventory(vec![row("issue", "1", "a")]);
        let mut repeated = single.clone();
        repeated.records.push(row("issue", "1", "a"));
        for (source, target, left, right) in [
            (&single, &repeated, 0, 1),
            (&repeated, &single, 1, 0),
            (&repeated, &repeated, 1, 1),
        ] {
            let report = compare(REQUIRED, source, target).unwrap();
            assert!(!report.matched);
            assert_eq!(
                report.by_kind["issue"],
                Counts {
                    expected: 1,
                    actual: 1,
                    duplicate_expected: left,
                    duplicate_actual: right,
                    ..Counts::default()
                }
            );
        }
        repeated.records.push(row("issue", "1", "b"));
        let report = compare(REQUIRED, &single, &repeated).unwrap();
        assert_eq!(report.by_kind["issue"].duplicate_actual, 2);
        repeated.records.reverse();
        assert_eq!(compare(REQUIRED, &single, &repeated).unwrap(), report);
    }

    #[test]
    fn malformed_scope_and_opaque_inputs_fail_without_echoing_them() {
        let empty = inventory(vec![]);
        for required in [&[][..], &["issue", "issue"], &["issue", "private@example.com"]] {
            assert_eq!(compare(required, &empty, &empty), Err(Error::InvalidKinds));
        }
        for kinds in [
            vec!["issue"],
            vec!["issue", "issue"],
            vec!["issue", "other"],
            vec!["journal", "issue", "other"],
        ] {
            let bad = Inventory {
                kinds: kinds.into_iter().map(String::from).collect(),
                records: vec![],
            };
            assert_eq!(compare(REQUIRED, &bad, &empty), Err(Error::InvalidKinds));
            assert_eq!(compare(REQUIRED, &empty, &bad), Err(Error::InvalidKinds));
        }
        let unknown = inventory(vec![row("private@example.com", "1", "a")]);
        assert_eq!(compare(REQUIRED, &unknown, &empty), Err(Error::InvalidKinds));
        for id in ["", " ", " leading", "trailing ", "line\nbreak", &"a".repeat(1025)] {
            let bad = inventory(vec![row("issue", id, "a")]);
            assert_eq!(compare(REQUIRED, &empty, &bad), Err(Error::InvalidRecord));
        }
        for digest in ["", "A", "g", "aa"] {
            let bad = inventory(vec![row("issue", "1", digest)]);
            assert_eq!(compare(REQUIRED, &bad, &empty), Err(Error::InvalidRecord));
        }
        assert!(serde_json::from_str::<Inventory>(r#"{"kinds":[],"records":[],"other":1}"#).is_err());
        assert!(serde_json::from_str::<Record>(r#"{"kind":"","id":"","digest":"","other":1}"#).is_err());
    }

    #[test]
    fn only_counts_and_public_kind_names_leave_the_comparison() {
        let private = inventory(vec![row("issue", "alice@example.com", "b")]);
        let report = compare(REQUIRED, &private, &inventory(vec![])).unwrap();
        let serialized = serde_json::to_string(&report).unwrap();
        for output in [serialized, format!("{report:?} {private:?} {:?}", private.records)] {
            assert!(!output.contains("alice"));
            assert!(!output.contains(&"b".repeat(64)));
        }
    }
}
