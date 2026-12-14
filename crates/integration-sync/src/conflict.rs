//! Pure, per-field reconciliation for live, mapped records. Absence, lost access,
//! deletion and unsupported writes require reconciliation outside this module.
//! Choosing a value never authorizes a write.
use std::collections::BTreeSet;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    #[default]
    Queue,
    SourceWins,
    CompasifyWins,
    LastWriteWins,
}

/// The side whose field to retain, or no write (`Equal`) or manual review.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resolution {
    Equal,
    Source,
    Compasify,
    Review,
}

/// Compare one canonical field to its last acknowledged value. Strategies decide
/// only conflicting edits, never an independent edit on another field.
pub fn choose<T: Eq>(
    strategy: Strategy,
    base: &T,
    source: &T,
    local: &T,
    source_at: Option<Timestamp>,
    local_at: Option<Timestamp>,
    clock_trusted: bool,
) -> Resolution {
    if source == local {
        return Resolution::Equal;
    }
    if source == base {
        return Resolution::Compasify;
    }
    if local == base {
        return Resolution::Source;
    }
    match strategy {
        Strategy::Queue => Resolution::Review,
        Strategy::SourceWins => Resolution::Source,
        Strategy::CompasifyWins => Resolution::Compasify,
        Strategy::LastWriteWins => match (clock_trusted, source_at, local_at) {
            (true, Some(s), Some(l)) if s > l => Resolution::Source,
            (true, Some(s), Some(l)) if s < l => Resolution::Compasify,
            _ => Resolution::Review,
        },
    }
}

/// Require a fresh source clock sample within two seconds of the observation
/// and reject missing edits or edits in the future on their respective clocks.
pub fn clocks_trusted(
    source_now: Timestamp,
    observed_now: Timestamp,
    source_at: Option<Timestamp>,
    local_at: Option<Timestamp>,
) -> bool {
    const MAX_SKEW_NANOS: u128 = 2_000_000_000;
    source_now.as_nanosecond().abs_diff(observed_now.as_nanosecond()) <= MAX_SKEW_NANOS
        && source_at.is_some_and(|at| at <= source_now)
        && local_at.is_some_and(|at| at <= observed_now)
}

/// Use complete, freshly resolved audiences in the same principal namespace.
/// A missing or empty set is not proof of a private destination.
pub fn permits(origin: &BTreeSet<i64>, receivers: Option<&BTreeSet<i64>>) -> bool {
    let Some(receivers) = receivers else {
        return false;
    };
    !origin.is_empty() && !receivers.is_empty() && origin.iter().all(|id| *id > 0) && receivers.is_subset(origin)
}
