//! Read-only REST connector. URLs and transport errors never leave the
//! authenticated boundary; inventory is not equivalent to migration acceptance.
pub mod acceptance;
pub mod bridge;
pub mod graph;
mod inventory;
pub mod snapshot;
pub mod staged;
mod transport;

pub use inventory::{
    DateWalk, Discovery, LiveIssue, LiveIssueUpdate, LiveJournal, Project, SourceRow, TimeEntries, TimeEntryRow,
    VersionRow, WikiEntry, WikiIndex, WikiPageRow, Window,
};
pub use transport::{Auth, Client, Gate, Operator, Settings};

/// Deliberately static classifications: never log upstream bodies, URLs or headers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Configuration,
    Destination,
    Transport,
    Timeout,
    Redirect,
    Denied,
    Missing,
    RetryAfter(u64),
    InvalidResponse,
    Inconsistent,
    Limit,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Destination => "destination",
            Self::Transport => "transport",
            Self::Timeout => "timeout",
            Self::Redirect => "redirect",
            Self::Denied => "permission",
            Self::Missing => "missing",
            Self::RetryAfter(_) => "retry_later",
            Self::InvalidResponse => "invalid_response",
            Self::Inconsistent => "unstable_inventory",
            Self::Limit => "source_limit",
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;

#[cfg(test)]
mod tests;
