//! The whole of Umodo without a window and with made-up data, for tests of apps and for pictures of them. Main apps, which are
//! programs of their own, are tried here like the core's own.

mod pictures;
mod world;

pub use pictures::pictures;
pub use umodo_shell::quiet::Quiet;
pub use world::{Bare, World, clash, icon, look, rest, run, until};

/// What makes an app.
pub type Make = fn() -> Box<dyn umodo_host::App>;
