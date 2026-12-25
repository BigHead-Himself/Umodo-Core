//! Gates 2 and 3 of the prototype: the building blocks of the daemon that the
//! rest of Umodo depends on, on Windows and on Linux. One global hotkey through the keyboard hook, a menu
//! at the cursor in a window that never takes the focus, a doo run with an
//! input and an output, and reading the active window.
//!
//! `hotkey`, `doo`, `draw` and `parts` hold no operating-system code; `win` is
//! the Windows side, `linux` the Linux side. Both offer the same functions to
//! the loop, which calls them as `os`.

pub mod doo;
pub mod draw;
pub mod hotkey;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod parts;
#[cfg(windows)]
pub mod win;

#[cfg(target_os = "linux")]
pub use linux as os;
#[cfg(windows)]
pub use win as os;
