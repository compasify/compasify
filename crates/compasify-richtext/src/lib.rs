#![allow(
    clippy::collapsible_if,
    clippy::manual_strip,
    clippy::manual_unwrap_or,
    clippy::needless_bool,
    clippy::needless_borrow,
    clippy::ptr_arg,
    clippy::question_mark,
    clippy::type_complexity
)]

pub mod diff;
pub mod drawio;
mod issue_markdown;
pub mod macro_context;
pub mod tiptap;

pub use macro_context::{
    ContentByLabelEntry, ExcerptResolution, InlineTaskReportEntry, MacroRenderContext, PagePropertiesReportEntry,
};
