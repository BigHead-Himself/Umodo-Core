//! draw-core: drawdoos as data, a core service of Umodo. The minimum for any app to read and write drawdoos
//! programmatically: the data (`model`), the steps of its history (`ops`) and the files (`file`), which have the
//! formats that all of Umodo uses (`umodo_formats`, `form`); and how they look: their curves (`geom`, `shape`), the looks that
//! lines can have (`look`, `glitch`, `scribble`), where they lie (`place`) and, with
//! the feature `egui`, drawing them (`paint`), or, with `raster`, small pictures of them. Drawdoo, the app for drawing and editing them by hand
//! (the Umodo-Drawdoo repository), builds on it, as other apps can.
//!
//! Versioned twice (see README.md): the crate (semver, a git tag `draw-core-v<version>` in Umodo-Core, so an app
//! pins the version it was written for) and the file format (`draw/1`, in the first line of every file).
//!
//! Coordinates are in the drawdoo's space (`model::Space`): for `screen`, physical pixels of the desktop.

pub mod file;
pub mod form;
pub mod geom;
pub mod glitch;
pub mod look;
pub mod model;
pub mod ops;
#[cfg(feature = "egui")]
pub mod paint;
pub mod place;
#[cfg(feature = "raster")]
pub mod raster;
pub mod scribble;
pub mod shape;

/// This crate's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
