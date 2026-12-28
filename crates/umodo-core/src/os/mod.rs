//! The operating systems.

#[cfg(windows)]
pub mod win;

use crate::core::Core;
use crate::sys::{Nothing, Sys};
use std::sync::Arc;

/// What this system does for Umodo.
pub fn sys() -> Arc<dyn Sys> {
    #[cfg(windows)]
    return Arc::new(win::Win);
    #[cfg(not(windows))]
    Arc::new(Nothing)
}

/// Catches hotkeys and shows menus from now on.
pub fn start(core: &Arc<Core>) -> Result<(), String> {
    #[cfg(windows)]
    return win::start(core);
    #[cfg(not(windows))]
    {
        let _ = core;
        Err("Hotkeys and menus in front of other programs aren't there on this system yet".into())
    }
}

#[cfg(windows)]
#[allow(dead_code)]
type Unused = Nothing;
