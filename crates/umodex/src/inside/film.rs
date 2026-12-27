//! Films: how large and how long they are. Only their beginning and their table of contents are read.

use super::{bytes, length, open, put, text};
use serde_json::Value as Json;
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use umodo_formats::time::utc_text;
use umodo_formats::types::info::Act;

#[derive(Default)]
struct Film {
    width: u64,
    height: u64,
    /// In microseconds.
    length: i64,
    title: Option<String>,
    /// Microseconds since 1970.
    made: Option<i64>,
    /// Of the track that is being read: it has pictures, and they are turned by 90 degrees.
    pictures: bool,
    turned: bool,
}

pub fn read(path: &str, _: &str, a: &mut Act) -> Result<(), String> {
    let mut f = open(path)?;
    let mut head = [0; 12];
    f.read_exact(&mut head).map_err(|e| e.to_string())?;
    f.rewind().map_err(|e| e.to_string())?;
    let end = f.get_ref().metadata().map_err(|e| e.to_string())?.len();
    let mut m = Film::default();
    let known = match &head {
        [0x1A, 0x45, 0xDF, 0xA3, ..] => matroska(&mut f, end, &mut m),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'A', b'V', b'I', b' '] => avi(&mut f, &mut m),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] | [_, _, _, _, b'm', b'o', b'o', b'v', ..] | [_, _, _, _, b'w', b'i', b'd', b'e', ..] => {
            boxes(&mut f, 0, end, &mut m, 0)
        }
        [_, _, _, _, b'm', b'd', b'a', b't', ..] | [_, _, _, _, b'f', b'r', b'e', b'e', ..] | [_, _, _, _, b's', b'k', b'i', b'p', ..] => {
            boxes(&mut f, 0, end, &mut m, 0)
        }
        _ => return Err("this isn't a film that can be read".into()),
    };
    // What was found before something is wrong is right.
    if known.is_none() && m.width == 0 && m.length == 0 {
        return Err("the film is damaged".into());
    }
    if m.width > 0 && m.height > 0 {
        a.set.put("width", m.width);
        a.set.put("height", m.height);
    }
    put(a, "length", length(m.length).into_iter().collect());
    put(a, "title", m.title.as_deref().and_then(text).map(Json::String).into_iter().collect());
    put(a, "taken", m.made.map(|t| Json::String(utc_text(t / 1_000_000 * 1_000_000))).into_iter().collect());
    Ok(())
}

fn u16s(f: &mut impl Read) -> Option<u64> {
    bytes::<2>(f).map(|b| u16::from_be_bytes(b) as u64)
}

fn u32s(f: &mut impl Read) -> Option<u64> {
    bytes::<4>(f).map(|b| u32::from_be_bytes(b) as u64)
}

fn u64s(f: &mut impl Read) -> Option<u64> {
    bytes::<8>(f).map(u64::from_be_bytes)
}

fn at(f: &mut BufReader<File>, to: u64) -> Option<()> {
    let now = f.stream_position().ok()?;
    // What was read already is kept.
    f.seek_relative(to as i64 - now as i64).ok()
}

/// MP4 and MOV: boxes in boxes, each with its size and its name.
fn boxes(f: &mut BufReader<File>, from: u64, end: u64, m: &mut Film, deep: u32) -> Option<()> {
    let mut here = from;
    while here + 8 <= end {
        at(f, here)?;
        let (mut size, name) = (u32s(f)?, bytes::<4>(f)?);
        let mut start = here + 8;
        if size == 1 {
            size = u64s(f)?;
            start += 8;
        } else if size == 0 {
            size = end - here;
        }
        let next = here.checked_add(size).filter(|n| *n >= start)?;
        match &name {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"udta" | b"ilst" if deep < 8 => boxes(f, start, next.min(end), m, deep + 1)?,
            // In MP4 it begins with a version, in MOV it doesn't.
            b"meta" if deep < 8 => {
                at(f, start + 4)?;
                let plain = &bytes::<4>(f)? == b"hdlr";
                boxes(f, start + if plain { 0 } else { 4 }, next.min(end), m, deep + 1)?
            }
            b"mvhd" => {
                let long = bytes::<4>(f)?[0] == 1;
                let made = if long { (u64s(f)?, u64s(f)?).0 } else { (u32s(f)?, u32s(f)?).0 };
                let scale = u32s(f)?;
                let n = if long { u64s(f)? } else { u32s(f)? };
                if scale > 0 && n != u64::MAX && (long || n != u32::MAX as u64) {
                    m.length = m.length.max((n as f64 / scale as f64 * 1e6) as i64);
                }
                // Seconds since 1904. Many programs write 0, or 1970.
                m.made = Some(made as i64 - 2_082_844_800).filter(|s| *s > 86400 && *s < 1 << 33).map(|s| s * 1_000_000);
            }
            b"tkhd" => {
                let long = bytes::<4>(f)?[0] == 1;
                at(f, start + if long { 52 } else { 40 })?;
                // How it is turned: if the first and the fifth number are 0, it lies on its side.
                let turn: Vec<u64> = (0..5).map(|_| u32s(f)).collect::<Option<_>>()?;
                m.turned = turn[0] == 0 && turn[4] == 0 && turn[1] != 0;
                m.pictures = false;
            }
            // moov, trak, mdia, and this. Further in there is another one, about something else.
            b"hdlr" if deep == 3 => m.pictures = &bytes::<12>(f)?[8..] == b"vide",
            b"stsd" if m.pictures => {
                at(f, start + 40)?;
                let (mut w, mut h) = (u16s(f)?, u16s(f)?);
                if m.turned {
                    std::mem::swap(&mut w, &mut h);
                }
                // The largest one: a cover can be a track too.
                if w * h > m.width * m.height {
                    (m.width, m.height) = (w, h);
                }
            }
            b"\xA9nam" => {
                let size = u32s(f)?;
                if &bytes::<4>(f)? == b"data" && size > 16 && size < 1 << 16 {
                    at(f, start + 16)?;
                    let mut b = vec![0; size as usize - 16];
                    f.read_exact(&mut b).ok()?;
                    m.title = Some(String::from_utf8_lossy(&b).into_owned());
                }
            }
            _ => {}
        }
        here = next;
        // All that is needed is in one place.
        if deep == 0 && &name == b"moov" {
            break;
        }
    }
    Some(())
}

/// The number of an element of Matroska (with its first bit), or a size (without).
fn vint(f: &mut impl Read, whole: bool) -> Option<(u64, u32)> {
    let first = bytes::<1>(f)?[0];
    let n = first.leading_zeros();
    if n > 7 {
        return None;
    }
    let mut v = if whole { first as u64 } else { first as u64 & (0x7F >> n) };
    for _ in 0..n {
        v = v << 8 | bytes::<1>(f)?[0] as u64;
    }
    Some((v, n + 1))
}

/// MKV and WebM.
fn matroska(f: &mut BufReader<File>, end: u64, m: &mut Film) -> Option<()> {
    let mut scale = 1_000_000u64;
    let mut open = vec![(0u64, end)];
    let mut ticks = 0f64;
    let (mut info, mut tracks) = (false, false);
    while let Some((here, end)) = open.pop() {
        if here >= end {
            continue;
        }
        at(f, here)?;
        let (id, _) = vint(f, true)?;
        let (mut n, bits) = vint(f, false)?;
        let start = f.stream_position().ok()?;
        // Not known: until the end.
        if n == (1u64 << (7 * bits)) - 1 {
            n = end - start;
        }
        let next = start.saturating_add(n);
        // The film itself. What is needed stands before it, nearly always.
        if id == 0x1F43_B675 && (info || tracks) {
            break;
        }
        open.push((next, end));
        match id {
            0x1854_9A66 | 0x1853_8067 | 0xAE | 0xE0 => open.push((start, next.min(end))),
            0x1549_A966 => {
                info = true;
                open.push((start, next.min(end)));
            }
            0x1654_AE6B => {
                tracks = true;
                open.push((start, next.min(end)));
            }
            0x2AD7B1 | 0xB0 | 0xBA | 0x4461 if (1..=8).contains(&n) => {
                let mut v = 0u64;
                for _ in 0..n {
                    v = v << 8 | bytes::<1>(f)?[0] as u64;
                }
                match id {
                    0x2AD7B1 => scale = v,
                    0xB0 => m.width = m.width.max(v),
                    0xBA => m.height = m.height.max(v),
                    // Billionths of a second since 2001.
                    _ => m.made = Some(v as i64 / 1000 + 978_307_200_000_000),
                }
            }
            0x4489 if n == 4 => ticks = f32::from_be_bytes(bytes(f)?) as f64,
            0x4489 if n == 8 => ticks = f64::from_be_bytes(bytes(f)?),
            0x7BA9 if n < 1 << 16 => {
                let mut b = vec![0; n as usize];
                f.read_exact(&mut b).ok()?;
                m.title = Some(String::from_utf8_lossy(&b).into_owned());
            }
            _ => {}
        }
    }
    m.length = (ticks * scale as f64 / 1000.) as i64;
    Some(())
}

fn avi(f: &mut BufReader<File>, m: &mut Film) -> Option<()> {
    let mut b = vec![];
    f.take(64 << 10).read_to_end(&mut b).ok()?;
    let word = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as u64);
    let h = b.windows(4).position(|w| w == b"avih")? + 8;
    (m.width, m.height) = (word(h + 32)?, word(h + 36)?);
    // The number of pictures in large files stands elsewhere.
    let n = b.windows(4).position(|w| w == b"dmlh").and_then(|p| word(p + 8)).unwrap_or(0).max(word(h + 16)?);
    m.length = (n * word(h)?) as i64;
    Some(())
}
