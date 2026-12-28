//! metalcore: what Umodo's interface is made of.
//!
//! - [`theme`]: colors, shapes and fonts, from the built-in themes and from `.ulook` files.
//! - [`icons`] and [`fonts`].
//! - [`widgets`]: default metal, the controls and what holds them together.
//! - [`tiles`]: what tiling shows: bullets, edges, cuts.
//! - [`render`]: draws without a GPU.

pub mod files;
pub mod fonts;
pub mod icons;
pub mod render;
pub mod theme;
pub mod tiles;
pub mod widgets;

pub use render::logo;
pub use theme::{Theme, th};
pub use widgets::*;
