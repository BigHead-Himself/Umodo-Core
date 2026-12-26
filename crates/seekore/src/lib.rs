//! Finds files by their names while one types, on every system that Umodo runs on.

pub mod bits;
pub mod build;
pub mod disk;
pub mod find;
pub mod found;
pub mod live;
pub mod names;
pub mod plan;
pub mod store;

/// The path that the system opens, from the bytes that the index keeps.
#[cfg(unix)]
pub fn os_path(b: &[u8]) -> std::path::PathBuf {
    use std::os::unix::ffi::OsStringExt;
    std::ffi::OsString::from_vec(b.to_vec()).into()
}

#[cfg(windows)]
pub fn os_path(b: &[u8]) -> std::path::PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let mut w = names::to_wide(b);
    w.iter_mut().filter(|c| **c == u16::from(b'/')).for_each(|c| *c = u16::from(b'\\'));
    std::ffi::OsString::from_wide(&w).into()
}

#[cfg(not(any(unix, windows)))]
pub fn os_path(b: &[u8]) -> std::path::PathBuf {
    String::from_utf8_lossy(b).into_owned().into()
}
