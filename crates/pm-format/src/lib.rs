//! In-memory schedule exchange. Project-local dates and UIDs stay in the engine's model.
#![forbid(unsafe_code)]

pub mod evm;
mod microsoft;
mod report;
pub mod risk;
pub mod xer;

pub use evm::{EarnedValue, Measurement, Posting, earned_value, from_baseline};
pub use microsoft::*;
pub use plannercraft_core as core;
pub use plannercraft_core::{Moment, Project};
pub use plannercraft_pdf::PdfReport;
pub use plannercraft_pdfimport::{Converted, ImportOptions, NumericOrder};
pub use plannercraft_render::RenderReport;
pub use report::*;
pub use risk::{Estimate, RiskReport, monte_carlo};
pub use xer::{XerImport, XerLimits, XerWarning, read_xer, read_xer_with_limits, read_xer_with_warnings, write_xer};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("MPP/MPT: {0}")]
    Binary(#[from] plannercraft_mpp::MppError),
    #[error("MSPDI: {0}")]
    Xml(#[from] plannercraft_mspdi::MspdiError),
    #[error("XSD: {0}")]
    Schema(String),
    #[error("PDF table: {0}")]
    Table(#[from] plannercraft_pdfimport::ImportError),
    #[error("PDF conversion: {0}")]
    Conversion(#[from] plannercraft_pdfimport::ConvertError),
    #[error("Gantt: {0}")]
    Render(String),
    #[error("XER: {0}")]
    Xer(String),
    #[error("{0}")]
    Invalid(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;
