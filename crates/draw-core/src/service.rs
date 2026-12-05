//! draw-core as a core service (research, 2026-12-04): the core owns the drawings; apps (Drawdoo, Ideator,
//! Curator, a theme editor) send it shapes, and it validates them, keeps them, writes them, draws them (meshes,
//! cached per shape) and tells the other apps what changed. An app never waits for the core on its input path
//! and the core never waits for an app on its: every message is one way, and an answer is just another
//! message.
//!
//! - `Put`: shapes as they are now (durable; with `commit` a line goes to the log and the file is written).
//! - `Preview`: shapes while a gesture is under way (drawn, not kept: an app that ends mid-gesture leaves the
//!   drawing as it was before the gesture).
//! - `Overlay`: the app's own drawing over the drawing (Drawdoo's point marks, menus it draws itself, its
//!   glitch and scribble looks), as meshes: the core paints them and never looks inside.
//! - Ids: shape ids are the app's, made unique per drawing by the core with the app's number in the top 16
//!   bits (`app_id`), so two apps can never give out the same id.

use crate::mesh::Mesh;
use crate::model::Id;
use crate::shape::{self, Drawing, Limits, Shape};
use crate::tess::{self, Options, Out};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Version of the messages below.
pub const PROTOCOL: u32 = 1;

/// An input event the core hands to the app that owns the input now (keys as Windows virtual-key codes,
/// positions in the drawing's space).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum InputEv {
    Key { vk: u16, down: bool },
    /// 0 left, 1 right, 2 middle, 3 and 4 the side buttons.
    Button { b: u8, down: bool },
    Move { x: f64, y: f64 },
    Wheel { notches: f64 },
    Char(char),
}

/// App to core.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum FromApp {
    Hello { protocol: u32, app: String },
    Open { doc: String },
    Put {
        doc: String,
        shapes: Vec<Shape>,
        #[serde(default)]
        removed: Vec<Id>,
        /// The layer order (bottom first) when it changed.
        #[serde(default)]
        order: Option<Vec<Id>>,
        /// A note for the log: the change is one step of the drawing's history, and the file is written.
        #[serde(default)]
        commit: Option<String>,
    },
    Preview { doc: String, shapes: Vec<Shape> },
    /// The app's drawing over the drawing, replacing its last one.
    Overlay { meshes: Vec<Mesh> },
    /// Input event `seq` is fully handled (everything it caused has been sent); `us`: how long the app took.
    Done {
        seq: u64,
        #[serde(default)]
        us: f64,
    },
    /// Keys the app takes while it owns the input, and whether it wants characters (a text field is open).
    Keys { vks: Vec<u16>, text: bool },
    /// A menu the core's Menus app shows for the app (drawn with the theme, opened without asking the app);
    /// choosing an item sends its command back (`ToApp::Command`).
    Menu { id: String, items: Vec<MenuItem> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuItem {
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub key: Option<char>,
}

/// Core to app.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToApp {
    Welcome { protocol: u32, core: String, app_id: u16 },
    Snapshot { doc: String, drawing: Drawing, seq: u64 },
    Input { seq: u64, ev: InputEv },
    /// Another app changed the drawing.
    Changed { doc: String, shapes: Vec<Shape>, removed: Vec<Id>, seq: u64 },
    Rejected { what: String },
    /// A command chosen in one of the app's menus, or bound to a hotkey in the Hotkeys app; answered by `Done`.
    Command { seq: u64, name: String },
}

/// One drawing the core keeps.
#[derive(Debug, Default)]
pub struct DocState {
    pub drawing: Drawing,
    /// Shapes shown while a gesture is under way, by the app that sent them.
    pub previews: HashMap<Id, (u16, Shape)>,
    /// Goes up with every change; each shape remembers the one it was last changed at.
    pub seq: u64,
    pub changed_at: HashMap<Id, u64>,
    pub file: Option<PathBuf>,
    pub log: Option<PathBuf>,
}

/// What the core did with a message.
#[derive(Debug, Default, Clone)]
pub struct Applied {
    /// Shapes and removals for the other apps.
    pub changed: Vec<Shape>,
    pub removed: Vec<Id>,
    pub rejected: Vec<String>,
    pub wrote_file: bool,
}

/// Mesh cache per shape: the version it was made from.
struct Cached {
    seq: u64,
    preview: bool,
    out: Out,
}

#[derive(Default)]
pub struct Service {
    pub docs: HashMap<String, DocState>,
    pub limits: Limits,
    pub opts: Options,
    cache: HashMap<(String, Id), Cached>,
    /// Shapes the tessellator gave up on (a panic caught): drawn as nothing, kept for the log.
    pub broken: Vec<(String, Id, String)>,
    pub stats: Stats,
    /// Files written by a thread of their own (`with_writer`), never on the core's loop.
    writer: Option<std::sync::mpsc::Sender<Write>>,
}

/// A drawing to write and a line for its log.
pub struct Write {
    pub file: PathBuf,
    pub log: Option<PathBuf>,
    pub drawing: Drawing,
    pub line: String,
}

impl Write {
    pub fn run(self) {
        let _ = write_atomic(&self.file, &serde_json::to_vec(&self.drawing).unwrap_or_default());
        if let Some(l) = &self.log {
            use std::io::Write as _;
            if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(l) {
                let _ = writeln!(fh, "{}", self.line);
            }
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Stats {
    /// Time the core's loop spent on commits (writing, or handing over to the writer thread).
    pub write_us: f64,
    pub writes: u64,
    pub tessellated: u64,
    pub cache_hits: u64,
    pub tess_us: f64,
}

/// Makes an app's local id unique in the drawing: the app's number in the top 16 bits.
pub fn global_id(app_id: u16, local: Id) -> Id {
    ((app_id as u64) << 48) | (local & 0x0000_FFFF_FFFF_FFFF)
}

impl Service {
    pub fn new(opts: Options) -> Service {
        Service { opts, ..Service::default() }
    }

    /// Commits are written by a thread of their own; the returned handle ends when the service is dropped.
    pub fn with_writer(mut self) -> (Service, std::thread::JoinHandle<()>) {
        let (tx, rx) = std::sync::mpsc::channel::<Write>();
        let h = std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                // Only the latest drawing of a burst needs writing.
                let mut last = job;
                while let Ok(next) = rx.try_recv() {
                    if let Some(l) = &last.log {
                        use std::io::Write as _;
                        if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(l) {
                            let _ = writeln!(fh, "{}", last.line);
                        }
                    }
                    last = next;
                }
                last.run();
            }
        });
        self.writer = Some(tx);
        (self, h)
    }

    pub fn open(&mut self, doc: &str, file: Option<PathBuf>) -> &DocState {
        let d = self.docs.entry(doc.to_string()).or_default();
        if d.file.is_none()
            && let Some(f) = file
        {
            if let Ok(bytes) = std::fs::read(&f)
                && let Ok(dr) = serde_json::from_slice::<Drawing>(&bytes)
            {
                d.drawing = dr;
            }
            d.log = Some(f.with_extension("log.jsonl"));
            d.file = Some(f);
        }
        d
    }

    /// Takes shapes as they are now. Invalid shapes are refused one by one (the others are taken).
    pub fn put(&mut self, app_id: u16, doc: &str, shapes: Vec<Shape>, removed: &[Id], order: Option<&[Id]>, commit: Option<&str>) -> Applied {
        let mut ap = Applied::default();
        let d = self.docs.entry(doc.to_string()).or_default();
        for mut s in shapes {
            if let Err(e) = shape::validate(&s, &self.limits) {
                ap.rejected.push(format!("shape {}: {e}", s.id));
                continue;
            }
            s.id = global_id(app_id, s.id);
            d.seq += 1;
            d.changed_at.insert(s.id, d.seq);
            d.previews.remove(&s.id);
            match d.drawing.shapes.iter_mut().find(|x| x.id == s.id) {
                Some(x) => *x = s.clone(),
                None => d.drawing.shapes.push(s.clone()),
            }
            ap.changed.push(s);
        }
        for id in removed {
            let gid = global_id(app_id, *id);
            d.drawing.shapes.retain(|x| x.id != gid);
            d.previews.remove(&gid);
            d.changed_at.remove(&gid);
            ap.removed.push(gid);
        }
        if let Some(order) = order {
            let ids: Vec<Id> = order.iter().map(|i| global_id(app_id, *i)).collect();
            let mut sorted = Vec::with_capacity(d.drawing.shapes.len());
            for id in &ids {
                if let Some(i) = d.drawing.shapes.iter().position(|x| x.id == *id) {
                    sorted.push(d.drawing.shapes.remove(i));
                }
            }
            // Shapes the order did not name (another app's) keep their place on top.
            sorted.append(&mut d.drawing.shapes);
            d.drawing.shapes = sorted;
            d.seq += 1;
        }
        if let Some(note) = commit
            && let Some(f) = d.file.clone()
        {
            let t = std::time::Instant::now();
            let line = serde_json::json!({ "seq": d.seq, "app": app_id, "note": note, "changed": ap.changed.iter().map(|s| s.id).collect::<Vec<_>>(), "removed": ap.removed }).to_string();
            let job = Write { file: f, log: d.log.clone(), drawing: d.drawing.clone(), line };
            match &self.writer {
                // The writer thread serializes and writes: the core only clones the drawing.
                Some(tx) => {
                    let _ = tx.send(job);
                }
                None => job.run(),
            }
            ap.wrote_file = true;
            self.stats.write_us += t.elapsed().as_secs_f64() * 1e6;
            self.stats.writes += 1;
        }
        ap
    }

    /// Shapes shown during a gesture (not kept).
    pub fn preview(&mut self, app_id: u16, doc: &str, shapes: Vec<Shape>) -> Applied {
        let mut ap = Applied::default();
        let d = self.docs.entry(doc.to_string()).or_default();
        for mut s in shapes {
            if let Err(e) = shape::validate(&s, &self.limits) {
                ap.rejected.push(format!("shape {}: {e}", s.id));
                continue;
            }
            s.id = global_id(app_id, s.id);
            d.seq += 1;
            d.changed_at.insert(s.id, d.seq);
            d.previews.insert(s.id, (app_id, s));
        }
        ap
    }

    /// An app went away: its previews go (the drawing is as it was before its gesture).
    pub fn drop_app(&mut self, app_id: u16) -> usize {
        let mut n = 0;
        for d in self.docs.values_mut() {
            let before = d.previews.len();
            d.previews.retain(|_, (a, _)| *a != app_id);
            n += before - d.previews.len();
            d.seq += 1;
            for s in &d.drawing.shapes {
                d.changed_at.insert(s.id, d.seq);
            }
        }
        n
    }

    /// The meshes of a drawing, bottom first (previews in place of their shapes, new ones on top), tessellating
    /// only what changed since it was last drawn. A shape that makes the tessellator panic is drawn as nothing.
    pub fn compose<'a>(&'a mut self, doc: &str) -> Vec<&'a Out> {
        let Some(d) = self.docs.get(doc) else { return Vec::new() };
        let mut list: Vec<(&Shape, bool)> = d.drawing.shapes.iter().map(|s| match d.previews.get(&s.id) {
            Some((_, p)) => (p, true),
            None => (s, false),
        }).collect();
        for (id, (_, p)) in &d.previews {
            if !d.drawing.shapes.iter().any(|s| s.id == *id) {
                list.push((p, true));
            }
        }
        let mut keys = Vec::with_capacity(list.len());
        for (s, preview) in list {
            let key = (doc.to_string(), s.id);
            let seq = d.changed_at.get(&s.id).copied().unwrap_or(0);
            let fresh = self.cache.get(&key).is_some_and(|c| c.seq == seq && c.preview == preview);
            if fresh {
                self.stats.cache_hits += 1;
            } else {
                let t = std::time::Instant::now();
                let o = self.opts;
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tess::tessellate(s, &o)));
                self.stats.tess_us += t.elapsed().as_secs_f64() * 1e6;
                self.stats.tessellated += 1;
                let out = match out {
                    Ok(o) => o,
                    Err(_) => {
                        self.broken.push((doc.to_string(), s.id, "tessellator panicked".into()));
                        Out::default()
                    }
                };
                self.cache.insert(key.clone(), Cached { seq, preview, out });
            }
            keys.push(key);
        }
        // Forget the meshes of shapes that are gone.
        let live: std::collections::HashSet<&(String, Id)> = keys.iter().collect();
        let stale: Vec<(String, Id)> = self.cache.keys().filter(|k| k.0 == doc && !live.contains(k)).cloned().collect();
        for k in stale {
            self.cache.remove(&k);
        }
        keys.iter().filter_map(|k| self.cache.get(k).map(|c| &c.out)).collect()
    }
}

/// Writes a file through a temporary one moved over it (readers never see half a file).
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Length-prefixed frames on a byte stream, in JSON or postcard-like binary (see `Codec`).
pub mod wire {
    use serde::{Serialize, de::DeserializeOwned};
    use std::io::{self, Read, Write};

    /// Largest frame the core reads (a hostile length is refused, not allocated).
    pub const MAX_FRAME: usize = 64 << 20;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Codec {
        Json,
    }

    pub fn write<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<usize> {
        let body = serde_json::to_vec(msg).map_err(io::Error::other)?;
        w.write_all(&(body.len() as u32).to_le_bytes())?;
        w.write_all(&body)?;
        w.flush()?;
        Ok(body.len() + 4)
    }

    pub fn read<R: Read, T: DeserializeOwned>(r: &mut R) -> io::Result<(T, usize)> {
        let mut len = [0u8; 4];
        r.read_exact(&mut len)?;
        let n = u32::from_le_bytes(len) as usize;
        if n > MAX_FRAME {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("frame of {n} bytes refused")));
        }
        let mut body = vec![0u8; n];
        r.read_exact(&mut body)?;
        let msg = serde_json::from_slice(&body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok((msg, n + 4))
    }
}
