//! Small files as other programs write them, with something in them.

fn be(n: u32) -> [u8; 4] {
    n.to_be_bytes()
}

fn le(n: u32) -> [u8; 4] {
    n.to_le_bytes()
}

fn all(l: &[&[u8]]) -> Vec<u8> {
    l.concat()
}

/// A WAV with silence, and `INAM`, `IART` and so on.
pub fn wav(infos: &[(&str, &str)], millis: u32) -> Vec<u8> {
    let rate = 8000;
    let data = vec![0u8; (rate * 2 * millis / 1000) as usize];
    let info: Vec<u8> = infos
        .iter()
        .flat_map(|(k, v)| {
            let mut t = v.as_bytes().to_vec();
            t.push(0);
            let size = t.len() as u32;
            t.resize(t.len().next_multiple_of(2), 0);
            all(&[k.as_bytes(), &le(size), &t])
        })
        .collect();
    let fmt = all(&[&[1, 0, 1, 0], &le(rate), &le(rate * 2), &[2, 0, 16, 0]]);
    let body = all(&[b"WAVEfmt ", &le(16), &fmt, b"LIST", &le(info.len() as u32 + 4), b"INFO", &info, b"data", &le(data.len() as u32), &data]);
    all(&[b"RIFF", &le(body.len() as u32), &body])
}

/// The beginning of a FLAC, with its comments, and no sound.
pub fn flac(infos: &[(&str, &str)], seconds: u32) -> Vec<u8> {
    let rate = 44100u64;
    let bits = rate << 44 | 1 << 41 | 15 << 36 | (rate * seconds as u64);
    let stream = all(&[&[16, 0, 16, 0, 0, 0, 0, 0, 0, 0], &bits.to_be_bytes(), &[0; 16]]);
    let mut c = all(&[&le(4), b"test", &le(infos.len() as u32)]);
    for (k, v) in infos {
        let t = format!("{k}={v}");
        c.extend(all(&[&le(t.len() as u32), t.as_bytes()]));
    }
    all(&[b"fLaC", &[0, 0, 0, 34], &stream, &[0x84], &be(c.len() as u32)[1..], &c, &[0xFF, 0xF8, 0, 0], &[0; 64]])
}

/// An MP3 with an ID3 tag as many programs still write it, and some frames of silence.
pub fn mp3(infos: &[(&str, &str)], frames: usize) -> Vec<u8> {
    let tag: Vec<u8> = infos
        .iter()
        .flat_map(|(k, v)| {
            // UTF-16, as they needed it for all that isn't English.
            let t: Vec<u8> = [1, 0xFF, 0xFE].into_iter().chain(v.encode_utf16().flat_map(u16::to_le_bytes)).collect();
            all(&[k.as_bytes(), &be(t.len() as u32), &[0, 0], &t])
        })
        .collect();
    let n = tag.len() as u32;
    let size = [(n >> 21) as u8 & 127, (n >> 14) as u8 & 127, (n >> 7) as u8 & 127, n as u8 & 127];
    all(&[b"ID3\x03\x00\x00", &size, &tag, &mp3_frame(9, b"").repeat(frames)])
}

/// One frame, 1152 samples at 44100 Hz, with this at its beginning. `bits`: 1 is 32 kbit/s, 9 is 128, 14 is 320.
pub fn mp3_frame(bits: u8, says: &[u8]) -> Vec<u8> {
    let kbits = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][bits as usize - 1];
    let mut frame = all(&[&[0xFF, 0xFB, bits << 4, 0], &[0; 32], says]);
    frame.resize(144_000 * kbits / 44_100, 0);
    frame
}

/// Frames of all sizes, as most programs write them. `says`: the first one says how many there are, and how many bytes.
pub fn mp3_varied(frames: u32, says: bool) -> Vec<u8> {
    let rest: Vec<u8> = (0..frames).flat_map(|n| mp3_frame(1 + (n / 7 % 14) as u8, b"")).collect();
    if says { all(&[&mp3_frame(9, &all(&[b"Xing", &be(3), &be(frames), &be(rest.len() as u32)])), &rest]) } else { rest }
}

pub fn png(width: u32, height: u32) -> Vec<u8> {
    all(&[b"\x89PNG\r\n\x1a\n", &be(13), b"IHDR", &be(width), &be(height), &[8, 2, 0, 0, 0], &[0; 4], &be(0), b"IEND", &[0xAE, 0x42, 0x60, 0x82]])
}

pub fn bmp(width: i32, height: i32) -> Vec<u8> {
    all(&[b"BM", &le(54), &[0; 4], &le(54), &le(40), &width.to_le_bytes(), &height.to_le_bytes(), &[1, 0, 24, 0], &[0; 24]])
}

/// A photo as a camera writes it. `turned`: 1 is upright, 6 and 8 lie on their side.
pub fn jpg(width: u16, height: u16, maker: &str, model: &str, taken: &str, turned: u16) -> Vec<u8> {
    let text = |s: &str| [s.as_bytes(), &[0]].concat();
    let (by, m, t) = (text(maker), text(model), text(taken));
    // The texts stand behind both tables.
    let first = 8 + 2 + 4 * 12 + 4;
    let second = first + 2 + 12 + 4;
    let entry = |tag: u16, kind: u16, n: usize, v: [u8; 4]| all(&[&tag.to_le_bytes(), &kind.to_le_bytes(), &le(n as u32), &v]);
    let place = |s: &[u8], at: usize| {
        let mut v = [0; 4];
        if s.len() <= 4 {
            v[..s.len()].copy_from_slice(s)
        } else {
            v = le(at as u32)
        }
        v
    };
    let tiff = all(&[
        b"II*\0",
        &le(8),
        &[4, 0],
        &entry(0x10F, 2, by.len(), place(&by, second)),
        &entry(0x110, 2, m.len(), place(&m, second + by.len())),
        &entry(0x112, 3, 1, le(turned as u32)),
        &entry(0x8769, 4, 1, le(first as u32)),
        &le(0),
        &[1, 0],
        &entry(0x9003, 2, t.len(), place(&t, second + by.len() + m.len())),
        &le(0),
        &by,
        &m,
        &t,
    ]);
    let size = |n: usize| (n as u16 + 2).to_be_bytes();
    let sof = all(&[&[8], &height.to_be_bytes(), &width.to_be_bytes(), &[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]]);
    all(&[&[0xFF, 0xD8, 0xFF, 0xE1], &size(tiff.len() + 6), b"Exif\0\0", &tiff, &[0xFF, 0xC0], &size(sof.len()), &sof, &[0xFF, 0xD9]])
}

fn boxed(name: &[u8; 4], l: &[&[u8]]) -> Vec<u8> {
    let b = all(l);
    all(&[&be(b.len() as u32 + 8), name, &b])
}

/// An MP4 of a phone. `turned`: it was held upright.
pub fn mp4(width: u16, height: u16, millis: u32, made: i64, turned: bool, title: &str) -> Vec<u8> {
    let made = be((made + 2_082_844_800) as u32);
    let one = be(0x10000);
    let matrix = |t: bool| {
        let (a, b) = if t { (be(0), one) } else { (one, be(0)) };
        let c = if t { be(0xFFFF_0000) } else { be(0) };
        all(&[&a, &b, &be(0), &c, &a, &be(0), &be(0), &be(0), &be(0x4000_0000)])
    };
    let mvhd = boxed(b"mvhd", &[&be(0), &made, &made, &be(1000), &be(millis), &one, &[1, 0, 0, 0], &[0; 8], &matrix(false), &[0; 24], &be(3)]);
    let track = |kind: &[u8; 4], entry: &[u8]| {
        let tkhd = boxed(b"tkhd", &[&be(7), &made, &made, &be(1), &be(0), &be(millis), &[0; 16], &matrix(turned), &[0; 8]]);
        let hdlr = boxed(b"hdlr", &[&be(0), &be(0), kind, &[0; 13]]);
        // QuickTime has another one here.
        let other = boxed(b"hdlr", &[&be(0), b"dhlr", b"alis", &[0; 13]]);
        let stsd = boxed(b"stsd", &[&be(0), &be(1), entry]);
        let minf = boxed(b"minf", &[&other, &boxed(b"stbl", &[&stsd])]);
        boxed(b"trak", &[&tkhd, &boxed(b"mdia", &[&hdlr, &minf])])
    };
    let film = boxed(b"avc1", &[&[0; 6], &[0, 1], &[0; 16], &width.to_be_bytes(), &height.to_be_bytes(), &[0; 50]]);
    let sound = boxed(b"mp4a", &[&[0; 6], &[0, 1], &[0; 8], &[0, 2, 0, 16], &[0; 4], &[0xAC, 0x44, 0, 0]]);
    let name = boxed(b"\xA9nam", &[&boxed(b"data", &[&be(1), &be(0), title.as_bytes()])]);
    let meta = boxed(b"meta", &[&be(0), &boxed(b"hdlr", &[&be(0), &be(0), b"mdirappl", &[0; 9]]), &boxed(b"ilst", &[&name])]);
    let moov = boxed(b"moov", &[&mvhd, &track(b"soun", &sound), &track(b"vide", &film), &boxed(b"udta", &[&meta])]);
    // The film itself stands first, as in most that a camera has written.
    all(&[&boxed(b"ftyp", &[b"isom", &be(0), b"isom"]), &boxed(b"mdat", &[&[7; 5000]]), &moov])
}

fn ebml(id: &[u8], l: &[&[u8]]) -> Vec<u8> {
    let b = all(l);
    // The size in 4 bytes.
    all(&[id, &be(b.len() as u32 | 0x1000_0000), &b])
}

pub fn mkv(width: u16, height: u16, millis: f64, title: &str) -> Vec<u8> {
    let info = ebml(
        &[0x15, 0x49, 0xA9, 0x66],
        &[&ebml(&[0x2A, 0xD7, 0xB1], &[&be(1_000_000)]), &ebml(&[0x44, 0x89], &[&millis.to_be_bytes()]), &ebml(&[0x7B, 0xA9], &[title.as_bytes()])],
    );
    let video = ebml(&[0xE0], &[&ebml(&[0xB0], &[&width.to_be_bytes()]), &ebml(&[0xBA], &[&height.to_be_bytes()])]);
    let tracks = ebml(&[0x16, 0x54, 0xAE, 0x6B], &[&ebml(&[0xAE], &[&ebml(&[0x83], &[&[1]]), &video])]);
    let head = ebml(&[0x1A, 0x45, 0xDF, 0xA3], &[&ebml(&[0x42, 0x82], &[b"matroska"])]);
    // As a program writes it that doesn't know yet how long it will be.
    all(&[&head, &[0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], &info, &tracks, &ebml(&[0x1F, 0x43, 0xB6, 0x75], &[&[0; 3000]])])
}

pub fn avi(width: u32, height: u32, pictures: u32, micros: u32) -> Vec<u8> {
    let avih = all(&[b"avih", &le(56), &le(micros), &[0; 12], &le(pictures), &[0; 12], &le(width), &le(height), &[0; 16]]);
    let body = all(&[b"AVI LIST", &le(avih.len() as u32 + 4), b"hdrl", &avih]);
    all(&[b"RIFF", &le(body.len() as u32), &body])
}

pub const NOTE: &str = "---
time: 2026-12-26T21:37:19
project: UMOD
tags: [research/ai/task, umodex]
abstract: \"What it is: an index\"
people:
  - \"[[Nina Simone|Nina]]\"
  - Kurt
done: false
nested:
  a: 1
---
# Umodo Apps
Text with a #tag/below, #1 that is none, `#code` and an [address](https://a.b/#none).
## **Core** Apps [![badge](https://a.b/c.svg)](https://a.b)
```c
# not a heading
#include <a>
```
## User Apps ##
- a point
    - one below it #deep
### Menu [[Editor#Panels|Editor]]
Seven

    #include \"that is code\"
# Files
";
