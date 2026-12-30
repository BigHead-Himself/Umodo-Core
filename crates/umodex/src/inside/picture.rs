//! Pictures: how large they are, and what the camera has noted.

use super::{open, put, text};
use serde_json::Value as Json;
use std::io::{Cursor, Read};
use umodo_formats::time::Time;
use umodo_formats::types::info::Act;

pub fn read(path: &str, ext: &str, a: &mut Act) -> Result<(), String> {
    let size = imagesize::reader_size(open(path)?).map_err(|e| e.to_string());
    let exif = photo(path, ext).unwrap_or_default();
    let (mut w, mut h) = match size {
        // In a BMP, a height below 0 means that it begins at the top.
        Ok(s) => (s.width, if s.height > i32::MAX as usize { (s.height as u32 as i32).unsigned_abs() as usize } else { s.height }),
        Err(e) if exif.is_empty() => return Err(e),
        Err(_) => (0, 0),
    };
    let get = |k: &str| exif.iter().find(|x| x.0 == k).map(|x| x.1.clone());
    // Lying on its side, as the camera held it. In HEIF, that is part of the size.
    if !matches!(ext, "heic" | "heif" | "avif") && get("turned").is_some() {
        std::mem::swap(&mut w, &mut h);
    }
    if w > 0 && h > 0 {
        a.set.put("width", w as u64);
        a.set.put("height", h as u64);
    }
    for k in ["taken", "camera"] {
        put(a, k, get(k).map(Json::String).into_iter().collect());
    }
    Ok(())
}

/// What the camera has noted.
fn photo(path: &str, ext: &str) -> Option<Vec<(&'static str, String)>> {
    use exif::{In, Tag, Value as Raw};
    let mut r = exif::Reader::new();
    r.continue_on_error(true);
    let mut f = open(path).ok()?;
    let size = f.get_ref().metadata().ok()?.len();
    let read = match ext {
        // It stands before the picture.
        "jpg" | "jpeg" | "jpe" | "jfif" | "png" => {
            let mut b = vec![];
            f.take(512 << 10).read_to_end(&mut b).ok()?;
            r.read_from_container(&mut Cursor::new(b))
        }
        "heic" | "heif" | "avif" => r.read_from_container(&mut f),
        "tif" | "tiff" | "webp" if size < 32 << 20 => r.read_from_container(&mut f),
        _ => return None,
    };
    let e = read.or_else(|e| e.distill_partial_result(|_| {})).ok()?;
    let ascii = |t: Tag| match &e.get_field(t, In::PRIMARY)?.value {
        Raw::Ascii(l) => text(&String::from_utf8_lossy(l.first()?)),
        _ => None,
    };
    let mut out = vec![];
    // `2026:07-15 18:30:12` is what clocks showed there.
    let taken = [Tag::DateTimeOriginal, Tag::DateTimeDigitized].into_iter().find_map(|t| {
        let s = ascii(t)?;
        let s = format!("{}T{}", s.get(..10)?.replace([':', '/'], "-"), s.get(11..19)?);
        Time::read(&s).filter(|_| !s.starts_with("0000")).map(|_| s)
    });
    out.extend(taken.map(|t| ("taken", t)));
    // `NIKON CORPORATION`, `NIKON D750`
    let camera = match (ascii(Tag::Make), ascii(Tag::Model)) {
        (Some(by), Some(m)) if !m.to_lowercase().starts_with(&by.split([' ', ',']).next().unwrap_or("").to_lowercase()) => Some(format!("{by} {m}")),
        (by, m) => m.or(by),
    };
    out.extend(camera.map(|c| ("camera", c)));
    if e.get_field(Tag::Orientation, In::PRIMARY).and_then(|f| f.value.get_uint(0)).is_some_and(|o| (5..=8).contains(&o)) {
        out.push(("turned", String::new()));
    }
    Some(out)
}
