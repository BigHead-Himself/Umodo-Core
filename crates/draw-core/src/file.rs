//! Drawdoos on disk. They live in idexes: an idex is a folder holding the files of one piece of work, its
//! drawdoos and its pictures (`pictures\`), with `idex.json` naming the drawdoo open in it. A drawdoo is two
//! files:
//! - `<name>.json`, the snapshot: the drawdoo now (`Doc`). Drawdoo adds what each object looks like, in words,
//!   for an AI reading it (`layer`, `derived`); readers here ignore those, and a snapshot written here has none
//!   until Drawdoo saves it again.
//! - `<name>.ops.jsonl`, the log: every operation, append-only, one JSON object a line (`ops::Op`).
//!
//! Nothing is kept open: a snapshot is written to a temporary file and moved over the old one (other programs
//! can read it at any time; if one holds it open so it cannot be replaced, it is written in place), and the log
//! is opened, appended to and closed.
//!
//! Numbering (drawdoo-#####, idex-#####), where the drawdoos folder is and when Drawdoo was active are
//! Drawdoo's business, not the format's.

use crate::model::Doc;
use crate::ops::Op;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The snapshot format this crate writes (`Doc::format`) and the newest it reads. It goes up when the meaning
/// of existing data changes (old data would read or draw differently), not when a field is added that older
/// readers can skip.
pub const FORMAT: u32 = 1;

/// The format of `idex.json`.
pub const IDEX_FORMAT: u32 = 1;

/// `<idex>\<name>.json`
pub fn snapshot_path(idex: &Path, name: &str) -> PathBuf {
    idex.join(format!("{name}.json"))
}

/// `<idex>\<name>.ops.jsonl`
pub fn log_path(idex: &Path, name: &str) -> PathBuf {
    idex.join(format!("{name}.ops.jsonl"))
}

/// Whether a file name is a drawdoo's snapshot (not its log, not a manifest or state file).
pub fn is_snapshot(file_name: &str) -> bool {
    file_name.ends_with(".json") && !file_name.ends_with(".ops.json") && file_name != "state.json" && file_name != "idex.json"
}

/// A snapshot. Refused when it was written in a newer format than this crate knows.
pub fn read(path: &Path) -> Result<Doc, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: Doc = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if doc.format > FORMAT {
        return Err(format!("{}: format {} is newer than this draw-core reads ({FORMAT}); update draw-core", path.display(), doc.format));
    }
    Ok(doc)
}

/// A log: its operations, in order (lines that don't read are skipped). No file: none.
pub fn read_log(path: &Path) -> Vec<Op> {
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    text.lines().filter_map(|l| serde_json::from_str::<Op>(l).ok()).collect()
}

/// A drawdoo and its log (`<name>.ops.jsonl` beside the snapshot).
pub fn load(snapshot: &Path) -> Result<(Doc, Vec<Op>), String> {
    let doc = read(snapshot)?;
    let folder = snapshot.parent().unwrap_or(Path::new("."));
    let ops = read_log(&log_path(folder, &doc.name));
    Ok((doc, ops))
}

/// Writes a snapshot of `doc` (plain: no derived fields).
pub fn write(path: &Path, doc: &Doc) -> Result<(), String> {
    write_json(path, &serde_json::to_value(doc).map_err(|e| e.to_string())?)
}

/// Writes a snapshot given as JSON (a `Doc` with fields of the host's own added, as Drawdoo's `derived`):
/// to a temporary file moved over the old one, or in place when another program holds the old one open.
pub fn write_json(path: &Path, snapshot: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(snapshot).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        fs::write(path, &text).map_err(|e2| format!("{}: {e}; {e2}", path.display()))?;
    }
    Ok(())
}

/// Appends operations to a log (made if missing).
pub fn append_log(path: &Path, ops: &[Op]) -> Result<(), String> {
    if ops.is_empty() {
        return Ok(());
    }
    let mut buf = String::new();
    for op in ops {
        buf.push_str(&serde_json::to_string(op).map_err(|e| e.to_string())?);
        buf.push('\n');
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(buf.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))
}

/// A drawdoo found in an idex.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub number: u64,
    pub name: String,
    pub path: PathBuf,
}

/// The drawdoos in an idex, in the order they were made.
pub fn drawdoos(idex: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(idex) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else { continue };
        if !is_snapshot(fname) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&p) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
        if let (Some(number), Some(name)) = (v.get("number").and_then(|n| n.as_u64()), v.get("name").and_then(|n| n.as_str())) {
            out.push(Found { number, name: name.to_string(), path: p });
        }
    }
    out.sort_by_key(|e| e.number);
    out
}

/// The drawdoo an idex has open: the one its manifest names, else the one changed last.
pub fn current(idex: &Path) -> Option<PathBuf> {
    if let Some(p) = read_idex(idex).map(|m| snapshot_path(idex, &m.drawdoo)).filter(|p| p.exists()) {
        return Some(p);
    }
    drawdoos(idex).into_iter().max_by_key(|e| fs::metadata(&e.path).and_then(|m| m.modified()).ok()).map(|e| e.path)
}

/// `idex.json`: the idex's name, when it was made (Unix ms), the drawdoo open in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Idex {
    pub format: u32,
    pub name: String,
    pub created: i64,
    pub drawdoo: String,
}

pub fn read_idex(idex: &Path) -> Option<Idex> {
    fs::read_to_string(idex.join("idex.json")).ok().and_then(|t| serde_json::from_str(&t).ok())
}

pub fn write_idex(idex: &Path, manifest: &Idex) -> Result<(), String> {
    let path = idex.join("idex.json");
    fs::write(&path, serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Object, Picture, Point, Space};
    use crate::ops::record;

    #[test]
    fn a_drawdoo_written_here_reads_back_with_its_log() {
        let dir = std::env::temp_dir().join(format!("draw-core-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut doc = Doc::new(7, "drawdoo-00007".into(), 1, Space::default());
        let before = doc.objects.clone();
        let mut o = Object::new(doc.ids.object(), Kind::Rectangle, 2);
        o.closed = true;
        o.points = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)].iter().map(|&(x, y)| Point::new(doc.ids.point(), x, y, 3.0, 0.0, 2)).collect();
        doc.objects.push(o);
        let op = record(&mut doc, &before, "added", "added rectangle-1", 2).unwrap();
        append_log(&log_path(&dir, &doc.name), &[op]).unwrap();
        write(&snapshot_path(&dir, &doc.name), &doc).unwrap();
        write_idex(&dir, &Idex { format: IDEX_FORMAT, name: "test".into(), created: 1, drawdoo: doc.name.clone() }).unwrap();

        let (back, ops) = load(&current(&dir).unwrap()).unwrap();
        assert_eq!(back, doc);
        assert_eq!((ops.len(), ops[0].seq), (1, 1));
        assert_eq!(drawdoos(&dir).iter().map(|f| f.number).collect::<Vec<_>>(), vec![7]);

        let mut newer = serde_json::to_value(&doc).unwrap();
        newer["format"] = (FORMAT + 1).into();
        write_json(&snapshot_path(&dir, "newer"), &newer).unwrap();
        assert!(read(&snapshot_path(&dir, "newer")).unwrap_err().contains("newer"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn drawdoos_snapshot_fields_are_skipped() {
        // An object as Drawdoo writes it, with its layer and what it derives for readers.
        let o: Object = serde_json::from_str(include_str!("../tests/pinched_polygon.json")).unwrap();
        assert_eq!((o.kind, o.closed, o.name.as_str()), (Kind::Polygon, true, "polygon-6"));
        // A file older than 0.2.0: no "Parent new objects here", no padlock.
        assert!(!o.parent_here && !o.lock_aspect);
    }

    #[test]
    fn an_objects_options_and_a_pinned_picture_read_back_and_are_left_out_when_off() {
        let mut o = Object::new(3, Kind::Square, 0);
        let plain = serde_json::to_string(&o).unwrap();
        assert!(!plain.contains("parent_here") && !plain.contains("lock_aspect"));
        o.parent_here = true;
        o.lock_aspect = true;
        let mut pic = Picture::new("pictures/a.png".into(), 10, 10);
        pic.pinned = true;
        o.picture = Some(pic);
        let back: Object = serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert!(back.parent_here && back.lock_aspect && back.picture.unwrap().pinned);
        let old: Picture = serde_json::from_str(r#"{"file": "pictures/a.png", "w": 10, "h": 10}"#).unwrap();
        assert!(!old.pinned && old.lock_aspect);
    }

    #[test]
    fn sticky_is_any_objects_and_pinned_pictures_read_as_sticky() {
        let mut o = Object::new(4, Kind::Line, 0);
        assert!(!o.is_sticky() && !serde_json::to_string(&o).unwrap().contains("sticky"));
        o.set_sticky(true);
        let back: Object = serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert!(back.sticky && back.is_sticky());
        // A pinned picture of an older file is sticky; turned off, `pinned` goes too and is no longer written.
        let mut pin = Object::new(5, Kind::Picture, 0);
        let mut pic = Picture::new("pictures/snip.png".into(), 10, 10);
        pic.pinned = true;
        pin.picture = Some(pic);
        let read: Object = serde_json::from_str(&serde_json::to_string(&pin).unwrap()).unwrap();
        assert!(read.is_sticky() && !read.sticky);
        let mut off = read.clone();
        off.set_sticky(false);
        assert!(!off.is_sticky());
        let text = serde_json::to_string(&off).unwrap();
        assert!(!text.contains("pinned") && !text.contains("sticky"));
    }
}
