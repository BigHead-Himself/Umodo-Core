//! What an Umodo app is built with.
//!
//! An app never owns a window. The shell tells it which rectangles ("views")
//! it has and what the user did in them; the app answers with triangles. The
//! same app can run on a thread of the shell or as a separate program: only
//! the link differs.
//!
//! - `protocol`: the messages. Plain data, tied to no drawing library.
//! - `link`: carries the messages between the shell and a thread or a process.
//! - `egui_app`: lets an app draw its views with egui and turns the result
//!   into the protocol's triangles.

pub mod egui_app;
pub mod link;
pub mod protocol;

pub use egui_app::{App, ViewInfo, run};
pub use link::{AppLink, Closed, ShellLink, Wake};
pub use protocol::*;
