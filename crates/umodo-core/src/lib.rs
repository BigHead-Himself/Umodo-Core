//! What is behind all apps of Umodo: the main folder, settings, doos, hotkeys, menus, automenus, triggers, bridges, the
//! clipboard's history, packages.
//!
//! [`Core::open`] opens it; [`core()`] is the one that the apps of this process ask. What only an operating system can do
//! is behind [`sys::Sys`].

pub mod autos;
pub mod bridges;
mod brings;
pub mod clips;
pub mod counts;
mod core;
pub mod desk;
pub mod doos;
pub mod files;
pub mod finds;
mod guard;
pub mod helpers;
pub mod home;
pub mod index;
pub mod keys;
pub mod lasts;
pub mod launch;
pub mod launcher;
pub mod log;
mod meanwhile;
pub mod menus;
pub mod os;
pub mod items;
pub mod packages;
pub mod pictures;
pub mod services;
pub mod settings;
pub mod sound;
pub mod sys;
pub mod tracks;
pub mod triggers;
pub mod versions;
pub mod undo;
pub mod uses;

pub use crate::core::{BUILT, Built, Core, More, built_input, core, has_core};
pub use home::Home;

/// "3 min ago", "yesterday, 14:05", "12 Mar 2026".
pub fn ago(at: i64, now: &umodo_formats::time::Now) -> String {
    let s = (now.at - at) / 1_000_000;
    let d = umodo_formats::time::Now { at, ..now.clone() }.local();
    let today = now.local();
    let clock = format!("{:02}:{:02}", d.hour(), d.minute());
    match s {
        ..0 => umodo_formats::time::say(at, &now.zone),
        0..50 => "just now".into(),
        50..3600 => format!("{} min ago", (s + 30) / 60),
        3600..21600 => format!("{} h ago", (s + 1800) / 3600),
        _ if d.date() == today.date() => format!("today, {clock}"),
        _ if d.date() == today.date().yesterday().unwrap_or(d.date()) => format!("yesterday, {clock}"),
        _ => {
            const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            format!("{} {}{}", d.day(), M[d.month() as usize - 1], if d.year() == today.year() { format!(", {clock}") } else { format!(" {}", d.year()) })
        }
    }
}
