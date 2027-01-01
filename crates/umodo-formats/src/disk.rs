//! Writing files so that a crash or a full disk never leaves half of one.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Writes the whole file: first beside it, then in its place. Whoever reads meanwhile sees the old or the new one.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let say = |e: std::io::Error| format!("{}: {e}", path.display());
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(folder).map_err(say)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    // A name that no two writers share, and that every search of Umodo leaves out.
    let temp = folder.join(format!(".{name}.{}-{:x}.tmp", std::process::id(), crate::time::now()));
    let done = (|| {
        let mut f = File::create(&temp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        if let Ok(m) = fs::metadata(path) {
            let _ = fs::set_permissions(&temp, m.permissions());
        }
        replace(&temp, path)
    })();
    if done.is_err() {
        let _ = fs::remove_file(&temp);
        // Where there is no file yet, none can be lost: it is written at its place, whoever holds the other one.
        if let Ok(mut f) = OpenOptions::new().write(true).create_new(true).open(path) {
            let wrote = f.write_all(text.as_bytes()).and_then(|()| f.sync_all());
            drop(f);
            if wrote.is_err() {
                let _ = fs::remove_file(path);
            }
            return wrote.map_err(say);
        }
        // Somebody keeps it open in a way that it can't be replaced, but perhaps it can be written into.
        if path.exists() && fs::metadata(path).is_ok_and(|m| !m.permissions().readonly()) {
            let old = fs::read(path).map_err(say)?;
            let mut f = OpenOptions::new().write(true).open(path).map_err(say)?;
            let wrote = f.write_all(text.as_bytes()).and_then(|()| f.set_len(text.len() as u64)).and_then(|()| f.sync_all());
            if wrote.is_err() {
                let _ = f.seek(SeekFrom::Start(0)).and_then(|_| f.write_all(&old)).and_then(|()| f.set_len(old.len() as u64));
            }
            return wrote.map_err(say);
        }
    }
    done.map_err(say)
}

/// Puts a file that has just been written in the place of another one. Another program can have one of the two open for a
/// moment (an indexer, a virus scanner, an editor): then it is tried again, for a bit more than half a second.
pub fn replace(new: &Path, path: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(new, path) {
            Ok(()) => return Ok(()),
            Err(e) if tries < 5 && (path.exists() || e.kind() == std::io::ErrorKind::PermissionDenied) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(10 << tries));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Adds lines to a log. A last line that was cut short by a crash gets its end first, so that it loses only itself.
pub fn append(path: &Path, lines: &str) -> Result<(), String> {
    let say = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(say)?;
    }
    let mut f = OpenOptions::new().create(true).read(true).append(true).open(path).map_err(say)?;
    let mut text = String::new();
    if f.metadata().map_err(say)?.len() > 0 {
        let mut last = [0];
        f.seek(SeekFrom::End(-1)).and_then(|_| f.read_exact(&mut last)).map_err(say)?;
        if last[0] != b'\n' {
            text.push('\n');
        }
    }
    text.push_str(lines);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    // One write, so that lines of two writers can't end up inside each other.
    f.write_all(text.as_bytes()).map_err(say)
}

/// Reads a text file: UTF-8, with or without a mark at its beginning, or UTF-16 as Windows' Notepad once wrote it.
pub fn read(path: &Path) -> Result<String, String> {
    let b = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode(&b).map_err(|e| format!("{}: {e}", path.display()))
}

/// The same for a file that another program may be writing right now, without doing it in one step as `write` does. It is
/// read again until nothing has happened to it for a moment: `doubt` says for how many times 50 ms, 0 if it surely is whole.
/// It is told the text, and whether the file was written in the last few seconds.
pub fn read_whole(path: &Path, doubt: impl Fn(&str, bool) -> u32) -> Result<String, String> {
    let mut text = read(path)?;
    let mut quiet = 0;
    for _ in 0..50 {
        let new = std::fs::metadata(path).and_then(|m| m.modified()).map_or(true, |t| t.elapsed().map_or(true, |t| t.as_secs() < 3));
        if quiet >= doubt(&text, new) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        let now = read(path)?;
        quiet = if now == text { quiet + 1 } else { 0 };
        text = now;
    }
    Ok(text)
}

pub fn decode(b: &[u8]) -> Result<String, String> {
    let wide = |le: bool| {
        let u: Vec<u16> =
            b[2..].as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16(&u).map_err(|_| "isn't text".to_string())
    };
    match b.get(..2) {
        Some([0xFF, 0xFE]) => return wide(true),
        Some([0xFE, 0xFF]) => return wide(false),
        _ => {}
    }
    let from = if b.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    String::from_utf8(b[from..].to_vec()).map_err(|e| format!("isn't UTF-8 text (byte {})", e.utf8_error().valid_up_to()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_files_and_logs() {
        let d = std::env::temp_dir().join(format!("umodo-disk-{}", std::process::id()));
        let p = d.join("a").join("x.json");
        write(&p, "one\n").unwrap();
        write(&p, "two\n").unwrap();
        assert_eq!(read(&p).unwrap(), "two\n");
        assert_eq!(fs::read_dir(p.parent().unwrap()).unwrap().count(), 1, "nothing is left beside it");
        let log = d.join("log.jsonl");
        append(&log, "{\"a\":1}").unwrap();
        fs::write(&log, "{\"a\":1}\n{\"b\":").unwrap();
        append(&log, "{\"c\":1}\n").unwrap();
        assert_eq!(read(&log).unwrap(), "{\"a\":1}\n{\"b\":\n{\"c\":1}\n");
        fs::write(&log, [0xFF, 0xFE, b'h', 0, 0xE9, 0]).unwrap();
        assert_eq!(read(&log).unwrap(), "hé");
        fs::write(&log, [0xEF, 0xBB, 0xBF, b'h']).unwrap();
        assert_eq!(read(&log).unwrap(), "h");
        fs::write(&log, [b'h', 0xE9]).unwrap();
        assert!(read(&log).unwrap_err().contains("isn't UTF-8 text (byte 1)"));
        #[cfg(windows)]
        {
            // Another program has it open and doesn't let anybody replace it.
            use std::os::windows::fs::OpenOptionsExt;
            let _held = OpenOptions::new().read(true).share_mode(1 | 2).open(&p).unwrap();
            write(&p, "three, which is longer\n").unwrap();
            write(&p, "4\n").unwrap();
            assert_eq!(read(&p).unwrap(), "4\n");
            drop(_held);
            // One that only looks into it for a moment, as a virus scanner does, is waited for.
            let held = OpenOptions::new().read(true).share_mode(1 | 2).open(&p).unwrap();
            let new = p.with_extension("new");
            fs::write(&new, "five\n").unwrap();
            assert!(fs::rename(&new, &p).is_err(), "it is held");
            let lets_go = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(90));
                drop(held);
            });
            replace(&new, &p).unwrap();
            lets_go.join().unwrap();
            assert_eq!(read(&p).unwrap(), "five\n");
        }
        fs::remove_dir_all(&d).unwrap();
    }
}
