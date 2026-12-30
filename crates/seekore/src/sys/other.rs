//! Systems without a way of their own: only what Rust itself can ask.

use super::{Fail, Item, Look, Place};
use crate::disk::{About, Meta, attr};
use std::fs::Metadata;
use std::io::ErrorKind;
use std::time::{SystemTime, UNIX_EPOCH};

/// A folder that can be read.
pub struct Dir {
    pub path: Vec<u8>,
}

/// Opens further folders of the same disk.
#[derive(Clone)]
pub struct Opener;

impl Opener {
    pub fn open(&self, path: &[u8], _: u32) -> Result<Dir, Fail> {
        Dir::open(path)
    }

    /// Does what is in this folder belong to the same index? None: it isn't at this path any more.
    pub fn belongs(&self, _: &[u8]) -> Option<bool> {
        Some(true)
    }
}

/// A folder in which single names are looked at.
pub struct At(Vec<u8>);

impl At {
    pub fn open(path: &[u8], _: u32) -> Result<At, Fail> {
        Ok(At(path.to_vec()))
    }

    pub fn look(&self, name: &[u8]) -> Look {
        look(&crate::join(&self.0, name))
    }

    /// Was it that folder all the time?
    pub fn still(&self) -> bool {
        matches!(look(&self.0), Look::There(m) if m.attr & attr::FOLDER != 0)
    }
}

fn why(e: std::io::Error) -> Fail {
    if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) { Fail::Gone } else { Fail::Closed }
}

fn meta(m: &Metadata, name: &[u8]) -> Meta {
    let secs =
        |t: std::io::Result<SystemTime>| t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs().min(u32::MAX as u64 - 1) as u32);
    let mut a = u16::from(name.first() == Some(&b'.')) * attr::HIDDEN | u16::from(m.permissions().readonly()) * attr::READ_ONLY;
    a |= if m.is_symlink() { attr::LINK } else { u16::from(m.is_dir()) * attr::FOLDER };
    Meta { size: if m.is_dir() { 0 } else { m.len() }, time: secs(m.modified()), made: secs(m.created()), attr: a, id: 0 }
}

impl Dir {
    pub fn open(path: &[u8]) -> Result<Dir, Fail> {
        match std::fs::metadata(crate::os_path(path)) {
            Ok(m) if m.is_dir() => Ok(Dir { path: path.to_vec() }),
            Ok(_) => Err(Fail::Gone),
            Err(e) => Err(why(e)),
        }
    }

    pub fn opener(&self) -> Opener {
        Opener
    }

    pub fn meta(&self) -> Meta {
        match look(&self.path) {
            Look::There(m) => m,
            _ => Meta { attr: attr::FOLDER, ..Default::default() },
        }
    }

    /// Everything that is directly in it.
    pub fn list(&self, each: &mut dyn FnMut(Item)) -> Result<(), Fail> {
        for e in std::fs::read_dir(crate::os_path(&self.path)).map_err(why)?.flatten() {
            let name = e.file_name();
            let name = name.as_encoded_bytes();
            if let Ok(m) = std::fs::symlink_metadata(e.path()) {
                each(Item { name, meta: meta(&m, name), enter: m.is_dir() && !m.is_symlink() });
            }
        }
        Ok(())
    }
}

pub fn look(path: &[u8]) -> Look {
    match std::fs::symlink_metadata(crate::os_path(path)) {
        Ok(m) => Look::There(meta(&m, path.rsplit(|c| *c == b'/').next().unwrap_or(b""))),
        Err(e) => match why(e) {
            Fail::Gone => Look::Gone,
            Fail::Closed => Look::Closed,
        },
    }
}

/// Not known here.
pub fn number_of(_: &str) -> Option<super::Number> {
    None
}

pub fn short(_: &super::Number) -> Option<u32> {
    None
}

pub fn path_of(_: &str, _: u64) -> Option<String> {
    None
}

/// What is known about the disk that a folder is on.
pub fn about(root: &str) -> About {
    About { root: root.into(), system: "unknown".into(), ..Default::default() }
}

/// All disks.
pub fn disks() -> Vec<Place> {
    vec![Place { root: "/".into(), system: "unknown".into(), label: String::new(), number: String::new(), loose: false, far: false }]
}

/// Another number when disks have come or gone.
pub fn stamp() -> u64 {
    0
}

/// Bytes of memory that this program takes, and at most took: not known here.
pub fn memory() -> (u64, u64) {
    (0, 0)
}
