#![allow(
    clippy::cloned_ref_to_slice_refs,
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::too_many_arguments,
    clippy::trim_split_whitespace,
    clippy::type_complexity
)]

pub mod asset_text;
pub mod docx;
pub mod openapi;
pub mod pdf;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ExportError(pub String);

pub type ExportResult<T> = Result<T, ExportError>;
