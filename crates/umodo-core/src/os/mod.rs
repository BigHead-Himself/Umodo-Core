//! The operating systems.

pub mod entries;
pub mod hot;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod load;
#[cfg(windows)]
pub mod shell;
#[cfg(windows)]
pub mod win;

use crate::core::Core;
#[cfg(not(any(windows, target_os = "linux")))]
use crate::sys::Nothing;
use crate::sys::Sys;
use std::sync::Arc;

/// What this system does for Umodo.
/// What the system needs once before everything works, or `away`: takes it away again. Says what it did.
pub fn set_up(home: &crate::Home, away: bool) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    return linux::setup::set_up(home, away);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (home, away);
        Ok("There is nothing to set up on this system.".into())
    }
}

pub fn sys() -> Arc<dyn Sys> {
    #[cfg(windows)]
    return Arc::new(win::Win);
    #[cfg(target_os = "linux")]
    return linux::sys();
    #[cfg(not(any(windows, target_os = "linux")))]
    Arc::new(Nothing)
}

/// Catches hotkeys and shows menus from now on, with an icon beside the clock if it is wanted.
pub fn start(core: &Arc<Core>, tray: bool) -> Result<(), String> {
    if tray {
        entries::start(core.clone());
    }
    #[cfg(windows)]
    return win::start(core, tray);
    #[cfg(target_os = "linux")]
    return linux::start(core, tray);
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (core, tray);
        Err("Hotkeys and menus in front of other programs aren't there on this system yet".into())
    }
}
