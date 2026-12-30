//! What is known about a file besides its path, so that it is found again wherever it goes.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use umodo_formats::time::utc_text;
use umodo_formats::types::common::Target;

/// So much is read at the beginning, in the middle and at the end.
const PIECE: u64 = 64 * 1024;

/// A fast fingerprint: `qf1:` and the first 16 bytes of the BLAKE3 hash of
/// - the size, as 8 bytes, the lowest first,
/// - the whole content if it has no more than 192 KiB; otherwise its first 64 KiB, the 64 KiB from half the size minus
///   32 KiB on, and its last 64 KiB.
///
/// Two files with the same one are the same in all likelihood, except for files that are written in place and only differ
/// somewhere between, like disk images.
pub fn quick(path: &str) -> std::io::Result<String> {
    if is_elsewhere(&std::fs::metadata(path)?) {
        return Err(std::io::Error::other("the content isn't on this device"));
    }
    let mut f = File::open(path)?;
    let size = f.metadata()?.len();
    let mut h = blake3::Hasher::new();
    h.update(&size.to_le_bytes());
    let mut buf = vec![];
    if size <= 3 * PIECE {
        f.take(3 * PIECE).read_to_end(&mut buf)?;
    } else {
        for at in [0, size / 2 - PIECE / 2, size - PIECE] {
            f.seek(SeekFrom::Start(at))?;
            (&mut f).take(PIECE).read_to_end(&mut buf)?;
        }
    }
    h.update(&buf);
    let hex = h.finalize().to_hex();
    Ok(format!("qf1:{}", &hex[..32]))
}

/// The file of a cloud, whose content would have to be fetched first: Umodex never reads one of these by itself.
pub(crate) fn is_elsewhere(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    return {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_OFFLINE, _RECALL_ON_OPEN, _RECALL_ON_DATA_ACCESS.
        m.file_attributes() & (0x1000 | 0x4_0000 | 0x40_0000) != 0
    };
    #[cfg(target_vendor = "apple")]
    return {
        use std::os::darwin::fs::MetadataExt;
        // SF_DATALESS.
        m.st_flags() & 0x4000_0000 != 0
    };
    #[cfg(not(any(windows, target_vendor = "apple")))]
    {
        _ = m;
        false
    }
}

/// The fingerprint of the whole content.
pub fn whole(path: &str) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(format!("blake3:{}", h.finalize().to_hex())),
            n => drop(h.update(&buf[..n])),
        }
    }
}

/// The shared storage of Android sometimes says that a file isn't there while others beside it are being renamed.
fn look_twice<T>(look: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    look().or_else(|e| {
        if cfg!(target_os = "android") {
            std::thread::sleep(std::time::Duration::from_millis(10));
            return look();
        }
        Err(e)
    })
}

/// Nothing is at this path.
pub(crate) fn is_gone(path: &str) -> bool {
    look_twice(|| std::fs::symlink_metadata(path)).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// Everything by which this file or folder is found again. None: there is nothing at this path. `read`: its content too.
/// That takes by far the longest for a file that wasn't opened for a while: virus scanners look at the whole of it first.
pub fn target(path: &str, read: bool) -> Option<Target> {
    let m = look_twice(|| std::fs::metadata(path)).ok()?;
    let mut t = Target { ids: seekore::sys::number_of(path).map(|n| n.to_string()).into_iter().collect(), ..Default::default() };
    // Rust doesn't ask every system for it that knows it.
    let made = || match seekore::sys::look(path.as_bytes()) {
        seekore::sys::Look::There(m) if m.made != 0 => Some(m.made as i64 * 1_000_000),
        _ => None,
    };
    t.created = m.created().ok().map(micros).or_else(made).map(utc_text);
    if m.is_dir() {
        t.folder = Some(path.into());
        return Some(t);
    }
    t.file = Some(path.into());
    t.size = Some(m.len());
    t.changed = changed(&m).map(utc_text);
    t.quick = if read { quick(path).ok() } else { None };
    Some(t)
}

/// When a file was last changed, in microseconds since 1970.
pub fn changed(m: &std::fs::Metadata) -> Option<i64> {
    m.modified().ok().map(micros)
}

fn micros(t: std::time::SystemTime) -> i64 {
    match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_micros() as i64,
        Err(e) => -(e.duration().as_micros() as i64),
    }
}
