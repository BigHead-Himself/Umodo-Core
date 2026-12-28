//! The operating systems.

#[cfg(windows)]
pub mod win;

use crate::core::Core;
#[cfg(not(windows))]
use crate::sys::Nothing;
use crate::sys::Sys;
use std::sync::Arc;

/// What this system does for Umodo.
pub fn sys() -> Arc<dyn Sys> {
    #[cfg(windows)]
    return Arc::new(win::Win);
    #[cfg(not(windows))]
    Arc::new(Nothing)
}

/// Catches hotkeys and shows menus from now on, with an icon beside the clock if it is wanted.
pub fn start(core: &Arc<Core>, tray: bool) -> Result<(), String> {
    #[cfg(windows)]
    return win::start(core, tray);
    #[cfg(not(windows))]
    {
        let _ = (core, tray);
        Err("Hotkeys and menus in front of other programs aren't there on this system yet".into())
    }
}
