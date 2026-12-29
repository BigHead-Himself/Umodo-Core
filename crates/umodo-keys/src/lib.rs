//! What Umodo and its keyboard helper on Linux tell each other, a line of JSON at a time.
//!
//! Wayland gives no program the keys of another one, so the helper takes them from the kernel before the desktop gets them.
//! It decides nothing: Umodo says of each key whether it goes on.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Added to an axis (8: the wheel, 6: the wheel turned sideways), so that a turn is told like a key.
pub const AXIS: u16 = 0x1000;
pub const WHEEL: u16 = AXIS + 8;
pub const WHEEL_ASIDE: u16 = AXIS + 6;

/// Where it is once it was installed. The desktop starts it from there without asking for the password.
pub const PLACE: &str = "/usr/local/libexec/umodo/umodo-keys";

/// To the helper.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum To {
    /// About a key by its number: whether it goes on to the programs, and what goes before it.
    Answer {
        n: u32,
        pass: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        first: Vec<(u16, i32)>,
    },
    /// Keys, buttons and turns of the wheel as if somebody had made them.
    Send(Vec<(u16, i32)>),
    /// The mice are taken too, as long as one of their buttons could be a hotkey.
    Mice(bool),
}

/// From the helper.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum From {
    Ready { keyboards: usize },
    /// The kernel's code of the key, and 0 for up, 1 for down, 2 for again. It waits for the answer to number `n`.
    Key { n: u32, code: u16, value: i32 },
    /// A button or the wheel of a mouse that isn't taken: the programs have it already.
    Seen { code: u16, value: i32 },
}

/// The helper that belongs to this program: the one that was installed, or the one beside it.
pub fn program() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().map(|e| e.with_file_name("umodo-keys"));
    [Some(PathBuf::from(PLACE)), beside].into_iter().flatten().find(|p| p.is_file())
}

pub fn is_installed() -> bool {
    Path::new(PLACE).is_file()
}
