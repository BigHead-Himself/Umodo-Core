//! Umodo's windows. They hold workspaces, those hold the areas of apps, and those hold inner areas with their tabs and
//! panels. Apps only draw what is inside of all that; see [`umodo_host`].
//!
//! - [`shell`]: the windows, what is opened and closed in them, and who gets which input.
//! - [`model`]: what is open, and how it is written as a workspace file.
//! - [`layout`]: where everything is.
//! - [`view`]: how it looks.
//! - [`commands`], [`palette`], [`sheet`], [`keys`]: what can be done, how it is found, and with which keys.
//! - [`guests`], [`lent`], [`fly`]: parts of apps in boxes, their sections, and the way into them and out of them.
//! - [`links`]: areas that follow others.
//! - [`apps`]: the apps that run, and their pictures.
//! - [`quiet`]: all of it without a window, for tests and pictures.

pub mod apps;
pub mod commands;
pub mod fly;
pub mod guests;
pub mod keys;
pub mod layout;
pub mod lent;
pub mod links;
pub mod menus;
pub mod model;
pub mod palette;
pub mod quiet;
pub mod sheet;
pub mod shell;
pub mod view;

pub use shell::{Ask, Carry, Desk, NoDesk, Noted, Shell};
