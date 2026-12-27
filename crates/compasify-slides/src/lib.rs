//! PowerPoint files of presentation pages. A presentation is a document of the design engine, so
//! this crate only translates between the two; drawing, editing and other exports stay with the engine.

mod chart;
mod color;
mod path;
mod read;
mod text;
mod write;
mod xml;

pub use read::{Deck, Loss, Picture, read};
pub use write::write;

/// Lengths in a file against pixels at 96 per inch.
pub(crate) const EMU: f64 = 9525.0;
/// Pixels against points.
pub(crate) const POINT: f64 = 96.0 / 72.0;
