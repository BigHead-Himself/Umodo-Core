//! The core apps of Umodo. They run as threads of the core's process and ask [`umodo_core::core()`] directly.

pub mod bridges;
pub mod catalog;
pub use boxcore::code;
pub mod doos;
pub mod explorer;
pub mod hotkeys;
pub mod idex;
pub mod kit;
pub mod launcher;
pub mod menus;
pub mod moapps;
pub mod omni;
pub mod plugins;
pub mod settings;
pub mod themes;
pub mod triggers;

use umodo_host::App;

/// What makes each of them.
pub fn all() -> Vec<fn() -> Box<dyn App>> {
    umodo_core::pictures::also(&["draw"], |p, most| umodo_explore::pictures::read(&p.to_string_lossy(), most));
    vec![|| Box::new(launcher::Launcher::default()), || Box::new(settings::SettingsApp::default()), || Box::new(hotkeys::Hotkeys::default()), || Box::new(doos::Doos::default()), || Box::new(triggers::Triggers::default()), || Box::new(menus::Menus::default()), || Box::new(moapps::Moapps::default()), || Box::new(plugins::Plugins::default()), || Box::new(themes::Themes::default()), || Box::new(bridges::Bridges::default()), || Box::new(explorer::ExplorerApp::default()), || Box::new(omni::Omni::default()), || Box::new(idex::Idex::default())]
}
