//! The core apps of Umodo. They run as threads of the core's process and ask [`umodo_core::core()`] directly.

pub mod kit;
pub mod launcher;
pub mod settings;

use umodo_sdk::App;

/// What makes each of them.
pub fn all() -> Vec<fn() -> Box<dyn App>> {
    vec![|| Box::new(launcher::Launcher::default()), || Box::new(settings::SettingsApp::default())]
}
