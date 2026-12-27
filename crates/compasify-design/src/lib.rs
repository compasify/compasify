//! Design pages: what they are made of, how they are edited, laid out, drawn, checked and exported.
//! The server and the browser run this same code, so a design looks the same to everyone.

mod chart;
mod check;
#[cfg(feature = "export")]
pub mod export;
mod fonts;
mod model;
mod ops;
mod render;
mod resize;
mod shapes;
mod svg;
mod text;
mod tidy;

pub use chart::PALETTE as CHART_COLORS;
pub use check::{Problem, check, contrast};
pub use fonts::Fonts;
pub use model::*;
pub use ops::{Axis, Context, Edge, Layer, Op, PageRef, apply, diff, parse};
pub use render::{CELL_PADDING, Options, background, element, is_curved, page, table_grid, text_of};
pub use shapes::{names as shape_names, outline as shape_outline, text_margins};
pub use svg::{clean as clean_svg, is_color, rgba};
pub use text::{Base as TextBase, INDENT};
pub use tidy::{image_size, tidy_element};

/// What an assistant needs to know to make a good design.
pub const GUIDE: &str = include_str!("guide.md");
