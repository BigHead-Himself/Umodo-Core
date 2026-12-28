//! The core apps of Umodo. They run as threads of the core's process and ask [`umodo_core::core()`] directly.

pub mod code;
pub mod doos;
pub mod hotkeys;
pub mod kit;
pub mod launcher;
pub mod menus;
pub mod settings;
pub mod triggers;

use umodo_sdk::App;

/// What makes each of them.
pub fn all() -> Vec<fn() -> Box<dyn App>> {
    vec![|| Box::new(launcher::Launcher::default()), || Box::new(settings::SettingsApp::default()), || Box::new(hotkeys::Hotkeys::default()), || Box::new(doos::Doos::default()), || Box::new(triggers::Triggers::default()), || Box::new(menus::Menus::default())]
}
