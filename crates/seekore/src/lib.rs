//! Finds files by their names while one types, on every system that Umodo runs on.

// Each system needs only some of the ways to find out what has changed.
#![cfg_attr(not(any(windows, target_os = "linux", target_os = "android")), allow(dead_code))]

pub mod bits;
pub mod build;
pub mod disk;
pub mod find;
pub mod found;
pub mod hurry;
pub mod live;
pub mod names;
#[cfg(windows)]
pub mod ntfs;
pub mod plan;
pub mod scan;
pub mod seeker;
pub mod store;
pub mod sys;
pub mod watch;

/// The path of something in a folder.
pub fn join(folder: &[u8], name: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(folder.len() + name.len() + 1);
    p.extend_from_slice(folder);
    if !p.ends_with(b"/") {
        p.push(b'/');
    }
    p.extend_from_slice(name);
    p
}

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

/// The examples in the README are compiled with the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
