//! The side of an app that draws by itself, with egui and default metal: Umodo's core apps, which are a part of it, and the
//! core's stand-in for an app that only describes its views (`umodo-thin`).
//!
//! Such an app says what it is ([`Manifest`]), and draws the parts that the shell asks for ([`App`]), on a thread of its own
//! ([`start`]) or in a process of its own ([`serve`] and [`spawn`]); the shell can't tell the difference. It never sees a
//! window. It gets the rectangles that its inner areas and panel sections have in one, with the input that is meant for
//! them, and gives back triangles. So a slow or broken app can't stop the others, and everything around the areas looks and
//! works the same in all of them.

pub mod app;
pub mod host;
pub mod input;
pub mod link;
pub mod pulse;
pub mod say;

pub use app::{App, Carry, View};
pub use host::{Host, dress, embed};
pub use link::{LINK, Link, serve, spawn, start};
pub use pulse::Pulse;
pub use say::*;
pub use umodo_sdk::*;
