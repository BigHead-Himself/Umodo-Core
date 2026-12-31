//! What stands in files of other programs: who sings a song and how long it is, how large a picture is and when it was
//! taken, the titles in a note (what Markdown calls headings) and its properties.
//!
//! Only as much of a file is read as that needs, never all of a film. What becomes of it is in [`crate::facts`].

mod film;
mod mpeg;
mod note;
mod picture;
mod sound;

use rustc_hash::FxHashSet;
use serde_json::Value as Json;
use std::fs::File;
use std::io::{BufReader, Read};
use umodo_formats::types::info::Act;
use umodo_formats::value::Value;

/// Another number whenever something is read in another way: what was kept from before is read again then.
pub const VERSION: u32 = 3;

/// Files in which something stands that is read here.
pub struct Sort {
    pub name: &'static str,
    pub ext: &'static [&'static str],
    /// The infos that they can have by it.
    pub infos: &'static [&'static str],
    read: fn(&str, &str, &mut Act) -> Result<(), String>,
}

pub const SORTS: &[Sort] = &[
    Sort {
        name: "sound",
        ext: &["aac", "aif", "aifc", "aiff", "ape", "dsf", "flac", "m4a", "m4b", "m4r", "mp2", "mp3", "mpc", "oga", "ogg", "opus", "spx", "wav", "wv"],
        infos: &[
            "title",
            "artist",
            "album",
            "album-artist",
            "composer",
            "genre",
            "year",
            "track",
            "disc",
            "comment",
            "length",
            "bitrate",
            "sample-rate",
            "channels",
        ],
        read: sound::read,
    },
    Sort {
        name: "pictures",
        ext: &[
            "avif", "bmp", "dds", "exr", "gif", "heic", "heif", "ico", "jfif", "jpe", "jpeg", "jpg", "jxl", "pgm", "png", "pnm", "ppm", "psd", "qoi", "tga",
            "tif", "tiff", "webp",
        ],
        infos: &["width", "height", "taken", "camera"],
        read: picture::read,
    },
    Sort {
        name: "films",
        ext: &["3g2", "3gp", "3gpp", "avi", "f4v", "m4v", "mka", "mkv", "mov", "mp4", "qt", "webm"],
        infos: &["width", "height", "length", "title", "taken"],
        read: film::read,
    },
    Sort { name: "notes", ext: &["markdown", "md"], infos: &["titles", "links-to", "tag", "its properties"], read: note::file },
];

/// What a file of this name is, if something can stand in it that is read here, and its extension in small letters.
fn sort_of(name: &str) -> Option<(&'static Sort, String)> {
    let ext = name.rsplit('/').next()?.rsplit_once('.').filter(|x| !x.0.is_empty())?.1;
    let sort = SORTS.iter().find(|s| s.ext.iter().any(|e| e.eq_ignore_ascii_case(ext)))?;
    Some((sort, ext.to_ascii_lowercase()))
}

pub fn can(name: &str) -> bool {
    sort_of(name).is_some()
}

/// Do its infos count as if somebody had said them when the file was last written? People write notes by hand.
pub fn is_said(name: &str) -> bool {
    sort_of(name).is_some_and(|s| s.0.name == "notes")
}

/// What stands in this file. `Err`: it can't be read, or isn't what its extension says.
pub fn read(path: &str) -> Result<Act, String> {
    let (sort, ext) = sort_of(path).ok_or("nothing is read of files like this")?;
    // Opening one that is only in the cloud would fetch it.
    if crate::anchor::is_elsewhere(&std::fs::metadata(path).map_err(|e| e.to_string())?) {
        return Err("it isn't on this device".into());
    }
    let mut a = Act { by: Some("file".into()), ..Default::default() };
    // There is nothing that damaged files don't do.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (sort.read)(path, &ext, &mut a))).unwrap_or_else(|_| Err("it can't be read".into()))?;
    Ok(a)
}

fn open(path: &str) -> Result<BufReader<File>, String> {
    File::open(path).map(|f| BufReader::with_capacity(16 << 10, f)).map_err(|e| e.to_string())
}

fn bytes<const N: usize>(f: &mut impl Read) -> Option<[u8; N]> {
    let mut b = [0; N];
    f.read_exact(&mut b).ok()?;
    Some(b)
}

/// A text without what doesn't belong to it, and not a whole book. Nothing if it is empty.
fn text(s: &str) -> Option<String> {
    let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!s.is_empty()).then(|| s.chars().take(4000).collect())
}

/// Puts these values into the infos, each of them once.
fn put(a: &mut Act, key: &str, mut l: Vec<Json>) {
    if l.len() > 1 {
        let mut seen = FxHashSet::default();
        l.retain(|v| seen.insert(v.to_string()));
    }
    match l.len() {
        0 => {}
        1 => a.set.put(key, l.remove(0)),
        _ => a.set.put(key, l),
    }
}

fn length(micros: i64) -> Option<Json> {
    // Thousandths of a second are enough.
    (micros >= 1000).then(|| Value::Duration(micros / 1000 * 1000).write())
}
