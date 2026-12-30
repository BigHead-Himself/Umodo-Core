//! How long an MP3 is. Most of them say so in their first frame. Of the others, all frames are counted, if these aren't all
//! alike: to go by the first one alone can be wrong by several times.

use std::io::{Read, Seek, SeekFrom};

/// So much of the file is looked through for the beginning of the next frame.
const NEAR: usize = 64 << 10;

/// What the first four bytes of a frame say.
#[derive(Clone, Copy)]
struct Frame {
    /// What all frames of a file have in common: version, layer and sample rate.
    kind: u32,
    bytes: usize,
    samples: u64,
    rate: u64,
    /// Thousands of bits in a second.
    bits: u64,
    /// Where it may say something of the whole file.
    note: usize,
}

fn frame(b: &[u8]) -> Option<Frame> {
    let h = u32::from_be_bytes(b.get(..4)?.try_into().unwrap());
    let part = |at: u32, n: u32| (h >> at & ((1 << n) - 1)) as usize;
    let (version, layer, bits, rate, mono) = (part(19, 2), 4 - part(17, 2), part(12, 4), part(10, 2), part(6, 2) == 3);
    if h >> 21 != 0x7FF || version == 1 || layer == 4 || bits == 0 || bits == 15 || rate == 3 {
        return None;
    }
    let first = version == 3;
    let bits = match (first, layer) {
        (true, 1) => [32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
        (true, 2) => [32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
        (true, _) => [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
        (false, 1) => [32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
        (false, _) => [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    }[bits - 1];
    let rate = [44_100, 48_000, 32_000][rate] >> [2, 0, 1, 0][version];
    let samples = if layer == 1 { 384 } else { 1152 >> u32::from(layer == 3 && !first) };
    // Whole pieces of four bytes, or of one.
    let piece = if layer == 1 { 4 } else { 1 };
    Some(Frame {
        kind: h & 0xFFFE_0C00,
        bytes: (samples / 8 * bits * 1000 / rate / piece + part(9, 1) as u64) as usize * piece as usize,
        samples,
        rate,
        bits,
        note: 4 + if first { [32, 17] } else { [17, 9] }[usize::from(mono)],
    })
}

/// The first frame in here that another one of the same kind follows, and where it is. Anything may look like one.
fn find(b: &[u8], kind: Option<u32>) -> Option<(usize, Frame)> {
    (0..b.len().saturating_sub(3)).filter(|i| b[*i] == 0xFF).find_map(|i| {
        let f = frame(&b[i..]).filter(|f| kind.is_none_or(|k| k == f.kind))?;
        frame(b.get(i + f.bytes..)?).is_some_and(|n| n.kind == f.kind).then_some((i, f))
    })
}

fn near(f: &mut (impl Read + Seek), at: u64) -> Option<Vec<u8>> {
    let mut b = vec![];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.take(NEAR as u64).read_to_end(&mut b).ok()?;
    Some(b)
}

fn number(b: &[u8], at: usize) -> Option<u64> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().unwrap()).into())
}

/// How long it is, in microseconds, and how many thousands of bits a second of it takes. Nothing if this isn't known.
pub fn length(f: &mut (impl Read + Seek)) -> Option<(i64, u64)> {
    let end = f.seek(SeekFrom::End(0)).ok()?;
    let mut at = 0;
    // Its tags stand before it. There can be several.
    let mut b = near(f, at)?;
    while b.starts_with(b"ID3") && b.len() > 9 {
        at += 10 + b[6..10].iter().fold(0, |n, x| n << 7 | u64::from(x & 127)) + 10 * u64::from(b[5] >> 4 & 1);
        b = near(f, at)?;
    }
    let (i, first) = find(&b, None)?;
    (at, b) = (at + i as u64, b.split_off(i));
    let all = end - at;
    let done = |samples: u64, bytes: u64| {
        let micros = (samples as u128 * 1_000_000 / first.rate as u128) as i64;
        (micros > 0).then(|| (micros, (bytes as f64 * 8000. / micros as f64).round() as u64))
    };
    // What the first frame says of all of them. Some have been put together from several files since: then it is only about the
    // first of these.
    let is_whole = |bytes: u64| bytes == 0 || all < bytes + bytes / 8 + (1 << 20);
    let says = match b.get(first.note..first.note + 4) {
        Some(b"Xing" | b"Info") => {
            let has = number(&b, first.note + 4)?;
            let count = number(&b, first.note + 8).filter(|_| has & 1 != 0);
            let bytes = number(&b, first.note + 8 + 4 * (has & 1) as usize).filter(|_| has & 2 != 0);
            count.map(|n| (n, bytes.unwrap_or(0)))
        }
        _ if b.get(36..40) == Some(b"VBRI") => number(&b, 50).zip(number(&b, 46)),
        _ => None,
    };
    if let Some((n, bytes)) = says.filter(|x| x.0 > 0 && is_whole(x.1)) {
        return done(n * first.samples, if bytes > 0 { bytes } else { all });
    }
    // Are they all alike? As many programs did it before there was anything else.
    let alike = (1..=16).all(|n| {
        let part = near(f, at + all * n / 17);
        part.is_some_and(|b| find(&b, Some(first.kind)).is_none_or(|x| x.1.bits == first.bits))
    });
    if alike {
        return Some(((all * 8000 / first.bits) as i64, first.bits));
    }
    let (mut samples, mut bytes) = (0, 0);
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut f = std::io::BufReader::with_capacity(256 << 10, f);
    let mut head = [0; 4];
    while f.read_exact(&mut head).is_ok() {
        match frame(&head).filter(|x| x.kind == first.kind) {
            Some(x) => {
                (samples, bytes) = (samples + x.samples, bytes + x.bytes as u64);
                f.seek_relative(x.bytes as i64 - 4).ok()?;
            }
            // Something else in between: the next one is close, byte by byte.
            None => f.seek_relative(-3).ok()?,
        }
    }
    done(samples, bytes)
}
