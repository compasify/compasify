pub mod asset_text;
pub mod docx;
pub mod openapi;
pub mod pdf;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ExportError(pub String);

pub type ExportResult<T> = Result<T, ExportError>;
