//! draw-core: drawdoos as data, a core service of Umodo. The minimum for any app to read and write drawdoos
//! programmatically: the data (`model`), the log of changes (`ops`) and the files (`file`). Drawdoo, the app
//! for drawing and editing them by hand (the Umodo-Drawdoo repository), builds on it, as other apps can.
//!
//! Versioned twice (see README.md): the crate (semver, a git tag `draw-core-v<version>` in Umodo-Core, so an app
//! pins the version it was written for) and the file format (`file::FORMAT`, in every snapshot).
//!
//! Coordinates are in the drawdoo's space (`model::Space`): for `screen`, physical pixels of the desktop.

pub mod curve;
pub mod field;
pub mod file;
pub mod mesh;
pub mod model;
pub mod ops;
pub mod service;
pub mod shape;
pub mod tess;
pub mod theme;

/// This crate's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
