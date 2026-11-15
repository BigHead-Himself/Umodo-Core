//! Gate 2 of the prototype: the building blocks of the daemon that the rest
//! of Umodo depends on. One global hotkey through the keyboard hook, a menu
//! at the cursor in a window that never takes the focus, a doo run with an
//! input and an output, and reading the active window.
//!
//! `hotkey`, `doo` and `draw` hold no operating-system code; `win` is the
//! Windows side. Linux (Gate 3) gets a module of its own beside it.

pub mod doo;
pub mod draw;
pub mod hotkey;
#[cfg(windows)]
pub mod win;
