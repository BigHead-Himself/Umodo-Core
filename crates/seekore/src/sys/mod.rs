//! What each system has to offer: which disks there are, what is in a folder, what one file is like.
//!
//! Paths are bytes here, with `/` between the parts, as the index keeps them.

use crate::disk::Meta;

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(any(target_os = "linux", target_os = "android"), path = "linux.rs")]
#[cfg_attr(any(target_os = "macos", target_os = "ios"), path = "apple.rs")]
#[cfg_attr(not(any(windows, target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios")), path = "other.rs")]
mod here;

#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios"))]
mod unix;

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios")))]
pub use here::{At, Dir, Opener, look};
pub use here::{about, disks, memory, stamp};
#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios"))]
pub use unix::{At, Dir, Opener, look};
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) use unix::id_of;
#[cfg(windows)]
pub(crate) use here::{Handle, NtfsFile, by_number, ioctl, last_error, open, read_at, secs, u16_at, u32_at, u64_at, what};

/// What came out of looking at one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    There(Meta),
    Gone,
    /// Nobody can say: it isn't allowed, or the disk doesn't answer.
    Closed,
}

/// Why a folder can't be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    Gone,
    Closed,
}

/// Something in a folder.
pub struct Item<'a> {
    pub name: &'a [u8],
    pub meta: Meta,
    /// Its contents belong to the same disk: it is a folder, and not a link or the place of another disk.
    pub enter: bool,
}

/// A disk, or a part of one, that can be indexed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// `C:/`, `/`, `/run/media/ana/stick`.
    pub root: String,
    pub system: String,
    pub label: String,
    /// By which it is known again under another letter.
    pub number: String,
    /// It can be taken away while the computer runs.
    pub loose: bool,
    /// It is on another computer.
    pub far: bool,
}

/// One number for some texts.
#[allow(dead_code)]
fn code<'a>(l: impl Iterator<Item = &'a [u8]>) -> u64 {
    l.fold(0xcbf2_9ce4_8422_2325, |h, t| t.iter().chain(&[0]).fold(h, |h: u64, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)))
}
