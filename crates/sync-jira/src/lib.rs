//! Read-only, project-scoped Jira acquisition. No archive-import identities,
//! remote writes or inference of acceptance from a successful scan.

pub mod archive;
mod graph;
mod scan;
mod transport;
mod wire;

pub use transport::{Client, Gate, Settings, normalize_site};

use integration_sync::Capabilities;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    Cloud,
    DataCenter,
    Server,
}

impl Variant {
    pub fn capabilities(self) -> Capabilities {
        Capabilities {
            read: true,
            write: false,
        }
    }

    fn api(self) -> &'static str {
        match self {
            Self::Cloud => "rest/api/3",
            Self::DataCenter | Self::Server => "rest/api/2",
        }
    }
}

/// Static errors only: a provider response, request URL, token, or principal must never reach logs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Configuration,
    Destination,
    Denied,
    Transport,
    Timeout,
    RetryLater,
    Unsupported,
    Invalid,
    Inconsistent,
    Limit,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Destination => "destination",
            Self::Denied => "permission",
            Self::Transport => "transport",
            Self::Timeout => "timeout",
            Self::RetryLater => "retry_later",
            Self::Unsupported => "unsupported_profile",
            Self::Invalid => "invalid_response",
            Self::Inconsistent => "unstable_inventory",
            Self::Limit => "source_limit",
        }
    }
}

type Result<T> = std::result::Result<T, Failure>;

#[cfg(test)]
mod tests;
