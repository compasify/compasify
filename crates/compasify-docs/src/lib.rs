#![recursion_limit = "256"]
#![allow(
    clippy::cloned_ref_to_slice_refs,
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::large_enum_variant,
    clippy::manual_map,
    clippy::manual_pattern_char_comparison,
    clippy::manual_unwrap_or,
    clippy::map_entry,
    clippy::needless_borrows_for_generic_args,
    clippy::same_item_push,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::unnecessary_lazy_evaluations
)]

pub mod events;
pub mod host;
pub mod http;
pub mod jobs;
pub mod mail;
pub mod models;
pub mod services;

pub use compasify_core::config;
pub use compasify_core::support;

pub use host::{
    CommentMentionSignal, CreateIssueFromDocRequest, CreatedIssueSummary, DocsHost, ResolvedIssueRef,
    register as register_host,
};
