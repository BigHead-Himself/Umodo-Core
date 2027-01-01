//! Nodes: doos and controls that stand in boxes, what flows from one to the other along wires, and what came out.
//!
//! What was set for a node and what is wired is in the files of the boxes. What came out is kept on this device only, so that
//! it is there again after a restart. A node that nobody has run on this device never runs by itself: a page that came from
//! elsewhere does nothing when it is opened.

use super::lend::places;
use super::{Idex, Surface};
use boxcore::page::{Block, Kind};
use boxcore::space::{Docs, Live, Shared, Space, rel};
use metalcore::{files, theme};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use umodo_core::core;
use umodo_core::doos::{Doo, Ran};
use umodo_formats::address::Address;
use umodo_formats::types::canvas::LineType;
use umodo_formats::types::metal::{Control, Part, Tiles};
use umodo_formats::types::run::ValueSpec;
use umodo_formats::value::Kind as Of;
use umodo_host::{Cx, Waker};

/// An output or an input: the line of a page that it belongs to, by its key, and its name.
pub type End = (u64, String);

/// What starts a node that a button is wired to.
pub const RUN: &str = "run";

/// How the only slot of a line of controls is called that has no name.
pub const FIRST: &str = "c";

#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub from: End,
    pub to: End,
    pub at: Written,
}

/// Where a wire is written down.
#[derive(Clone, Debug, PartialEq)]
pub enum Written {
    /// In a line of a page, by its key.
    Page(u64),
    /// On the canvas of a space, with both ends as they stand there.
    Canvas(PathBuf, String, String),
}

/// An input or an output, as others see it.
#[derive(Clone, Debug)]
pub struct Port {
    pub name: String,
    pub title: String,
    pub of: ValueSpec,
}

struct Job {
    stop: AtomicBool,
    done: Mutex<Option<Result<Ran, String>>>,
    since: Instant,
    /// What it had run with before.
    before: Option<Map<String, Value>>,
}

/// A doo or a line of controls in a box.
#[derive(Default)]
pub struct Node {
    /// None: controls.
    pub doo: Option<Doo>,
    path: PathBuf,
    pub metal: Option<Tiles<Part>>,
    /// The controls by their names. Of a doo: those of its inputs.
    pub parts: Vec<(String, Part)>,
    pub title: String,
    pub with: Map<String, Value>,
    pub keeps: bool,
    pub id: Option<String>,
    /// The folder that its addresses begin at.
    pub folder: PathBuf,
    /// Nothing else is in the page that holds it: it stands for the file itself.
    pub alone: bool,
    /// Nothing else is in its box, which is its frame on a canvas.
    pub lone: bool,
    /// When its file and what describes it were written.
    stamp: [Option<SystemTime>; 2],
    pub out: Map<String, Value>,
    pub trouble: Option<String>,
    pub took: Duration,
    job: Option<Arc<Job>>,
    /// What it ran with the last time.
    pub ran: Option<Map<String, Value>>,
    /// What went in when that was looked at last.
    last: Option<Map<String, Value>>,
    due: Option<Instant>,
    /// Something went in while it ran.
    again: bool,
    /// It runs as soon as those before it are done.
    pub waits: bool,
    /// Whether a yes was there the last time, at the input that starts it.
    yes: bool,
    /// Where what came out is kept, on this device.
    store: Option<PathBuf>,
    /// Its ends: the name, whether something comes out there, and how far below the top of what is in it, at its real size.
    pub rows: Vec<(String, bool, f32)>,
    /// Another number whenever it may look different.
    pub version: u64,
    /// How high what is in it is, and at which width and version.
    pub high: Option<((u32, u32, u64), f32)>,
}

/// A page, as it was looked at last.
pub struct Seen {
    page: Weak<RefCell<Live>>,
    version: u64,
    path: Option<PathBuf>,
    pub space: Option<PathBuf>,
    /// What the canvas calls it, if it only shows a file.
    file: Option<String>,
    /// Its boxes: key, ID, and the nodes in each.
    pub boxes: Vec<(u64, Option<String>, Vec<u64>)>,
    wires: Vec<(u64, String, String)>,
}

impl Seen {
    pub fn is(&self, p: &Shared) -> bool {
        self.page.upgrade().is_some_and(|x| Rc::ptr_eq(&x, p))
    }
    pub fn page(&self) -> Option<Shared> {
        self.page.upgrade()
    }
}

/// All nodes of all pages that are open, and the wires between them.
#[derive(Default)]
pub struct Nodes {
    pub all: HashMap<u64, Node>,
    pub wires: Vec<Wire>,
    pub pages: Vec<Seen>,
    /// The lines of canvases along which something flows, as they were looked at last.
    flows: Vec<(PathBuf, Vec<(String, String)>)>,
    /// What a wire goes to, although nobody looks at it.
    held: Vec<Shared>,
    pub spaces: Vec<Rc<RefCell<Space>>>,
    /// Spaces whose pages were all looked through for the ends of wires.
    tried: HashSet<PathBuf>,
    /// Nodes that have just vanished. They may come back in another page.
    gone: Vec<(Instant, Node)>,
    /// Another number whenever something can have changed that flows.
    pub version: u64,
    checked: u64,
    /// Somebody is told to wake the app at that time.
    alarm: Option<Instant>,
    swept: bool,
    /// What is drawn and done with the mouse.
    pub hand: super::wiring::Hand,
}

/// What a control takes and gives: what kind of value, whether one can go in, and whether one comes out.
pub fn spec_of(p: &Part) -> Option<(ValueSpec, bool, bool)> {
    use Control::*;
    let m = &p.more;
    let (kind, takes, gives) = match p.what.as_ref()?.0 {
        Slider | Number | Dial => (Of::Number, true, true),
        Checkbox | Switch | Toggle | Padlock | Eye => (Of::YesNo, true, true),
        Dropdown | Radio | Buttons | Cycle => (Of::Choice, true, true),
        ColorPicker | ColorBox => (Of::Color, true, true),
        Calendar => (Of::Time, true, true),
        Field | HotkeyPicker => (Of::Text, true, true),
        Button => (Of::YesNo, false, true),
        Label => (Of::Text, true, false),
        Picture | Video => (Of::File, true, false),
        Progress | Graph => (Of::Number, true, false),
        _ => return None,
    };
    Some((ValueSpec { r#type: Some(kind), min: m.min, max: m.max, step: m.step, unit: m.unit.clone(), choices: m.choices.clone(), many: p.is(Graph).is_some(), ..Default::default() }, takes, gives))
}

pub fn kind(s: &ValueSpec) -> Of {
    if s.choices.is_empty() || s.r#type.is_some() { s.r#type.unwrap_or(Of::Text) } else { Of::Choice }
}

/// Whether what comes out of one can go into the other.
pub fn fits(from: &ValueSpec, to: &ValueSpec) -> bool {
    let (a, b) = (kind(from), kind(to));
    let good = match (a, b) {
        (Of::File, Of::File) => from.files.is_empty() || to.files.is_empty() || from.files.iter().any(|f| to.files.iter().any(|g| f.eq_ignore_ascii_case(g))),
        (Of::Json, b) => b == Of::Json || to.many,
        (a, b) if a == b => true,
        (_, Of::Text | Of::Json) => true,
        (Of::Text | Of::Number, Of::Choice) | (Of::Size, Of::Number) | (Of::Number, Of::Size) => true,
        _ => false,
    };
    good && (!from.many || to.many || b == Of::Json)
}

/// What comes in along the wires, as the input wants it.
fn fit(l: Vec<Value>, to: &ValueSpec) -> Value {
    let one = |v: Value| if kind(to) == Of::Text && matches!(v, Value::Number(_) | Value::Bool(_)) { json!(files::say_value(&v)) } else { v };
    if to.many {
        Value::Array(l.into_iter().flat_map(|v| if let Value::Array(a) = v { a } else { vec![v] }).map(one).collect())
    } else {
        one(l.into_iter().next().unwrap_or(Value::Null))
    }
}

/// What kind of value something is that nobody has declared.
fn guess(v: &Value) -> ValueSpec {
    let kind = match v {
        Value::Number(_) => Of::Number,
        Value::Bool(_) => Of::YesNo,
        Value::Array(_) | Value::Object(_) => Of::Json,
        Value::String(s) if s.starts_with('#') && theme::parse(s).is_some() => Of::Color,
        _ => Of::Text,
    };
    ValueSpec { r#type: Some(kind), ..Default::default() }
}

/// Goes through the controls, each with the name that it has or else with where it stands.
pub fn parts_mut(t: &mut Tiles<Part>, path: &str, f: &mut dyn FnMut(&str, &mut Part)) {
    let mut row = |word: &str, l: &mut Vec<Part>| l.iter_mut().enumerate().for_each(|(i, p)| { let n = p.more.name.clone().unwrap_or_else(|| format!("{path}/{word}/{i}")); f(&n, p) });
    match t {
        Tiles::Slot(p) => { let n = p.more.name.clone().unwrap_or(path.into()); f(&n, p) }
        Tiles::Row(r) => row("row", &mut r.row),
        Tiles::Column(c) => row("column", &mut c.column),
        Tiles::Stacked(s) => s.stacked.iter_mut().enumerate().for_each(|(i, t)| parts_mut(t, &format!("{path}/stacked/{i}"), f)),
        Tiles::Beside(s) => s.beside.iter_mut().enumerate().for_each(|(i, t)| parts_mut(t, &format!("{path}/beside/{i}"), f)),
    }
}

/// The same number for the same text, on any day.
pub fn number_of(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn time(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok()?.modified().ok()
}

fn stamp(p: &Path) -> [Option<SystemTime>; 2] {
    [time(p), time(&umodo_core::doos::sidecar(p))]
}

impl Node {
    /// How much room there is around what is in it.
    pub fn pad(&self, canvas: bool) -> f32 {
        if canvas && self.lone && !self.alone { 0.0 } else { 9.0 }
    }
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }
    pub fn since(&self) -> Duration {
        self.job.as_ref().map_or(Duration::ZERO, |j| j.since.elapsed())
    }
    /// Somebody has run it on this device.
    pub fn has_run(&self) -> bool {
        self.ran.is_some()
    }

    fn take_doo(&mut self) {
        let p = &self.path;
        let d = core().doos.get(&p.to_string_lossy()).unwrap_or_else(|| Doo::read(p, p.parent().unwrap_or(p), ""));
        self.stamp = stamp(p);
        self.parts = d.inputs.iter().map(|i| (i.input.clone(), files::part_for(i))).collect();
        self.metal = d.doc.metal.clone();
        self.title = d.title.clone();
        self.doo = Some(d);
        self.version += 1;
    }

    pub fn inputs(&self) -> Vec<Port> {
        let Some(d) = &self.doo else {
            return self.parts.iter().filter_map(|(n, p)| spec_of(p).filter(|s| s.1).map(|s| self.port_of(n, p, s.0))).collect();
        };
        let mut l: Vec<Port> = d.inputs.iter().map(|i| Port { name: i.input.clone(), title: i.value.title.clone().unwrap_or_else(|| theme::pretty(&i.input)), of: i.value.clone() }).collect();
        if !l.iter().any(|p| p.name == RUN) {
            l.push(Port { name: RUN.into(), title: "Run".into(), of: ValueSpec { r#type: Some(Of::YesNo), ..Default::default() } });
        }
        l
    }

    pub fn outputs(&self) -> Vec<Port> {
        let Some(d) = &self.doo else {
            return self.parts.iter().filter_map(|(n, p)| spec_of(p).filter(|s| s.2).map(|s| self.port_of(n, p, s.0))).collect();
        };
        let mut l: Vec<Port> = d.outputs.iter().map(|o| Port { name: o.output.clone(), title: o.value.title.clone().unwrap_or_else(|| theme::pretty(&o.output)), of: o.value.clone() }).collect();
        l.extend(self.out.iter().filter(|o| !d.outputs.iter().any(|x| x.output == *o.0)).map(|(n, v)| Port { name: n.clone(), title: theme::pretty(n), of: guess(v) }).collect::<Vec<_>>());
        if l.is_empty() {
            l.push(Port { name: "out".into(), title: "Out".into(), of: ValueSpec::default() });
        }
        l
    }

    fn port_of(&self, name: &str, p: &Part, of: ValueSpec) -> Port {
        let word = p.what.as_ref().map_or("", |w| w.0.word());
        let text = p.is(Control::Button).and_then(Value::as_str).map(str::to_string);
        Port { name: name.into(), title: p.more.title.clone().or(text).filter(|t| !t.is_empty()).unwrap_or_else(|| theme::pretty(if name.contains('/') || name == FIRST { word } else { name })), of }
    }

    /// What a control stands at.
    fn stands(&self, name: &str) -> Option<Value> {
        let (_, p) = self.parts.iter().find(|p| p.0 == name)?;
        let (c, v) = p.what.as_ref()?;
        let lo = p.more.min.unwrap_or(0.0).max(0.0);
        match c {
            Control::Button => None,
            Control::Slider | Control::Number | Control::Dial if v.is_null() => Some(json!(lo)),
            Control::Checkbox | Control::Switch | Control::Toggle | Control::Padlock | Control::Eye if v.is_null() => Some(json!(false)),
            _ => Some(v.clone()).filter(|v| !v.is_null()),
        }
    }

    /// Reads what came out here before.
    fn remember(&mut self) {
        let Some(v) = self.store.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
        // Another doo may stand there since.
        if v["of"].as_str() != Some(&self.of_whom()) {
            return;
        }
        self.out = v["out"].as_object().cloned().unwrap_or_default();
        self.ran = Some(v["with"].as_object().cloned().unwrap_or_default());
        self.took = Duration::from_secs_f64(v["took"].as_f64().unwrap_or(0.0).clamp(0.0, 1e6));
        self.trouble = v["trouble"].as_str().map(Into::into);
        self.version += 1;
        // What is looked at isn't old.
        if let Some(p) = &self.store && let Ok(f) = std::fs::File::options().write(true).open(p) {
            let _ = f.set_modified(SystemTime::now());
        }
    }

    pub fn of_path(&self) -> String {
        self.path.to_string_lossy().into()
    }

    fn of_whom(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into()
    }

    /// Keeps what came out for the next start.
    fn note(&self) {
        let (Some(p), Some(with)) = (&self.store, &self.ran) else { return };
        let mut v = json!({ "of": self.of_whom(), "out": self.out, "with": with, "took": self.took.as_secs_f64() });
        if let Some(t) = &self.trouble {
            v["trouble"] = json!(t);
        }
        let t = v.to_string();
        if t.len() < 1_000_000 {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(p));
            let _ = umodo_formats::disk::write(p, &t);
        }
    }
}

impl Nodes {
    /// The node of a line, new or as it is now. None: it is something else.
    pub fn of(&mut self, b: &Block, folder: &Path) -> Option<&mut Node> {
        let path = match b.kind {
            Kind::Metal => None,
            Kind::Embed => {
                let a = b.line.file.as_ref()?.address()?;
                // The usual case first: nothing has changed.
                let known = self.all.get(&b.key).filter(|n| n.folder == folder && n.doo.is_some()).map(|n| n.path.clone());
                let p = known.filter(|p| Address::read(a).name() == p.file_name().unwrap_or_default().to_string_lossy()).or_else(|| Address::read(a).path(folder, &places))?;
                if !umodo_core::doos::is_one(&p) || !p.is_file() {
                    return None;
                }
                Some(p)
            }
            _ => return None,
        };
        let same = self.all.get(&b.key).is_some_and(|n| n.doo.is_some() == path.is_some() && path.as_ref().is_none_or(|p| *p == n.path));
        if !same {
            // One that was in another page a moment ago brings along what it had.
            let was = self.gone.iter().position(|(_, g)| path.as_ref().is_some_and(|p| *p == g.path) && (g.id.is_some() && g.id == b.line.id || g.id.is_none() && b.line.id.is_none() && g.with == b.line.with));
            let mut n = was.map(|i| self.gone.remove(i).1).unwrap_or_default();
            if let Some(p) = &path && n.doo.is_none() {
                n.path = p.clone();
                n.take_doo();
            }
            (n.with, n.keeps, n.id, n.folder) = (b.line.with.clone(), b.line.keeps, b.line.id.clone(), folder.into());
            self.all.insert(b.key, n);
            self.version += 1;
        }
        let n = self.all.get_mut(&b.key)?;
        if n.folder != folder {
            n.folder = folder.into();
        }
        if n.id != b.line.id {
            n.id = b.line.id.clone();
        }
        if n.with != b.line.with {
            n.with = b.line.with.clone();
            n.version += 1;
            self.version += 1;
        }
        if n.keeps != b.line.keeps {
            n.keeps = b.line.keeps;
            n.version += 1;
            // What it has missed.
            if !n.keeps && n.has_run() && n.last.is_some() && n.last != n.ran {
                n.due = Some(Instant::now());
            }
        }
        if path.is_none() && n.metal != b.line.metal {
            n.metal = b.line.metal.clone();
            n.parts.clear();
            if let Some(mut m) = n.metal.clone() {
                parts_mut(&mut m, FIRST, &mut |name, p| n.parts.push((name.into(), p.clone())));
            }
            n.title = "Controls".into();
            n.version += 1;
            self.version += 1;
        }
        self.all.get_mut(&b.key)
    }

    /// Looks through what has changed: which nodes there are, and the wires between them.
    pub fn look(&mut self, docs: &mut Docs, spaces: &[Rc<RefCell<Space>>]) {
        let all = docs.all();
        let mut new = self.pages.iter().filter(|s| !all.iter().any(|p| s.is(p))).count() > 0;
        self.pages.retain(|s| all.iter().any(|p| s.is(p)));
        for p in &all {
            let Ok(l) = p.try_borrow() else { continue };
            let i = self.pages.iter().position(|s| s.is(p));
            if i.is_some_and(|i| self.pages[i].version == l.doc.page.version && self.pages[i].path == l.doc.path) {
                continue;
            }
            new = true;
            let folder = l.doc.folder().to_path_buf();
            let file = l.doc.around();
            let space = Space::of(l.doc.path.as_deref().unwrap_or(&l.doc.home));
            let mut s = Seen { page: Rc::downgrade(p), version: l.doc.page.version, path: l.doc.path.clone(), file: space.as_ref().and_then(|r| file.as_ref().map(|f| rel(r, f))), space, boxes: vec![], wires: vec![] };
            let blocks = &l.doc.page.blocks;
            for (i, b) in blocks.iter().enumerate().filter(|_| !l.doc.dead) {
                match b.kind {
                    Kind::Box => s.boxes.push((b.key, b.line.id.clone(), vec![])),
                    Kind::Wire => if let (Some(a), Some(z)) = (&b.line.wire, &b.line.to) { s.wires.push((b.key, a.clone(), z.clone())) },
                    Kind::Embed | Kind::Metal => if let Some(n) = self.of(b, &folder) {
                        let lone = i > 0 && blocks[i - 1].kind == Kind::Box && blocks[i - 1].text.is_empty() && blocks[i + 1..].iter().find(|b| b.kind != Kind::Wire).is_none_or(|b| b.kind == Kind::Box);
                        if (n.alone, n.lone) != (file.is_some(), lone) {
                            (n.alone, n.lone) = (file.is_some(), lone);
                            n.version += 1;
                        }
                        if let Some(x) = s.boxes.last_mut() { x.2.push(b.key) }
                    },
                    _ => {}
                }
            }
            match i { Some(i) => self.pages[i] = s, None => self.pages.push(s) }
        }
        let flows: Vec<(PathBuf, Vec<(String, String)>)> = spaces.iter().filter_map(|s| s.try_borrow().ok().map(|s| (s.root.clone(), s.canvas().wires.good().filter(|w| w.r#type == Some(LineType::Flow)).map(|w| (w.from.clone(), w.to.clone())).collect()))).collect();
        if !new && flows == self.flows {
            return;
        }
        self.flows = flows;
        self.version += 1;
        // Those that are nowhere any more. They are kept for a moment: a box that goes to another page is there again at once.
        let there: HashSet<u64> = self.pages.iter().flat_map(|s| s.boxes.iter().flat_map(|b| b.2.iter().copied())).collect();
        for k in self.all.keys().copied().filter(|k| !there.contains(k)).collect::<Vec<_>>() {
            if let Some(n) = self.all.remove(&k).filter(|n| n.doo.is_some()) {
                self.gone.push((Instant::now(), n));
            }
        }
        // Where what came out is kept, by the space and the ID of the line.
        for s in &self.pages {
            for k in s.boxes.iter().flat_map(|b| &b.2) {
                let Some(n) = self.all.get_mut(k).filter(|n| n.doo.is_some()) else { continue };
                let root = s.space.as_ref().unwrap_or(&n.folder).to_string_lossy().replace('\\', "/");
                let name = match (n.alone, &n.id) {
                    (true, _) => format!("{root}|{}", n.of_whom()),
                    (_, Some(id)) => format!("{root}#{id}"),
                    _ => continue,
                };
                let p = core().home.local("nodes").join(format!("{:016x}.json", number_of(&name)));
                if n.store.as_ref() == Some(&p) {
                    continue;
                }
                let was = n.store.replace(p);
                if n.has_run() {
                    n.note();
                    if let Some(w) = was { let _ = std::fs::remove_file(w); }
                } else {
                    n.remember();
                }
            }
        }
        self.wires.clear();
        for (i, s) in self.pages.iter().enumerate() {
            for (k, a, z) in &s.wires {
                if let (Some(from), Some(to)) = (self.end(a, Some(i), s.space.as_deref()), self.end(z, Some(i), s.space.as_deref())) {
                    self.wires.push(Wire { from, to, at: Written::Page(*k) });
                }
            }
        }
        for (root, l) in &self.flows {
            for (a, z) in l {
                if let (Some(from), Some(to)) = (self.end(a, None, Some(root)), self.end(z, None, Some(root))) {
                    self.wires.push(Wire { from, to, at: Written::Canvas(root.clone(), a.clone(), z.clone()) });
                }
            }
        }
    }

    /// The end of a wire, by what is written: "k3f9.text", "upper.py.text".
    fn end(&self, s: &str, page: Option<usize>, space: Option<&Path>) -> Option<End> {
        let (what, name) = s.rsplit_once('.')?;
        Some((self.find(what, page, space)?, name.into()))
    }

    /// The node that is meant: a line of this page, or a file or a box of the space, or a line anywhere in it.
    fn find(&self, what: &str, page: Option<usize>, space: Option<&Path>) -> Option<u64> {
        let line = |s: &Seen| s.boxes.iter().flat_map(|b| &b.2).copied().find(|k| self.all.get(k).is_some_and(|n| n.id.as_deref() == Some(what)));
        if let Some(k) = page.and_then(|p| line(&self.pages[p])) {
            return Some(k);
        }
        let root = space?;
        let of = || self.pages.iter().filter(|s| s.space.as_deref() == Some(root));
        let first = |s: &Seen| if s.file.as_deref() == Some(what) { s.boxes.first()?.2.first().copied() } else { s.boxes.iter().skip(1).find(|b| b.1.as_deref() == Some(what))?.2.first().copied() };
        of().find_map(first).or_else(|| of().find_map(line))
    }

    /// Whether a line of a canvas is a wire between nodes.
    pub fn is_drawn(&self, l: &umodo_formats::types::canvas::Line) -> bool {
        l.r#type == Some(LineType::Flow) && self.wires.iter().any(|w| matches!(&w.at, Written::Canvas(_, a, z) if *a == l.from && *z == l.to))
    }

    /// The page that a node is in.
    pub fn seen(&self, key: u64) -> Option<&Seen> {
        self.pages.iter().find(|s| s.boxes.iter().any(|b| b.2.contains(&key)))
    }

    /// What a canvas calls a node that stands for a file.
    pub fn file_name(&self, key: u64) -> Option<String> {
        self.seen(key)?.file.clone()
    }

    pub fn port(&self, e: &End, out: bool) -> Option<Port> {
        let n = self.all.get(&e.0)?;
        if out { n.outputs() } else { n.inputs() }.into_iter().find(|p| p.name == e.1)
    }

    pub fn wires_to<'a>(&'a self, e: &End) -> impl Iterator<Item = &'a Wire> {
        let e = e.clone();
        self.wires.iter().filter(move |w| w.to == e)
    }

    /// What comes out of an end now.
    pub fn value(&self, e: &End, deep: usize) -> Option<Value> {
        let n = self.all.get(&e.0)?;
        if n.doo.is_some() {
            return n.out.get(&e.1).cloned();
        }
        // What goes into a control goes on from there.
        match self.wires.iter().find(|w| w.to == *e) {
            Some(w) if deep < 40 => { let v = self.value(&w.from, deep + 1)?; Some(fit(vec![v], &self.port(e, false)?.of)) }
            Some(_) => None,
            None => n.stands(&e.1),
        }
    }

    /// What goes into a node, and whether all that is wired to it has something.
    pub fn given(&self, key: u64) -> (Map<String, Value>, bool) {
        let (mut out, mut ready) = (Map::new(), true);
        let Some(n) = self.all.get(&key) else { return (out, false) };
        for p in n.inputs() {
            let to = (key, p.name.clone());
            let l: Vec<&Wire> = self.wires_to(&to).collect();
            if p.name == RUN && n.doo.as_ref().is_some_and(|d| !d.inputs.iter().any(|i| i.input == RUN)) {
                continue;
            }
            if l.is_empty() {
                let v = if n.doo.is_some() { n.with.get(&p.name).cloned().or(p.of.default.clone()) } else { n.stands(&p.name) };
                if let Some(v) = v {
                    out.insert(p.name, v);
                }
                continue;
            }
            let got: Vec<Value> = l.iter().filter_map(|w| self.value(&w.from, 0)).collect();
            ready &= got.len() == l.len();
            if !got.is_empty() {
                out.insert(p.name, fit(got, &p.of));
            }
        }
        (out, ready)
    }

    /// Where a value begins that comes out here: controls only pass on what goes into them.
    pub fn source(&self, e: &End) -> End {
        let mut e = e.clone();
        for _ in 0..40 {
            match self.wires.iter().find(|x| x.to == e && self.all.get(&e.0).is_some_and(|n| n.doo.is_none())) { Some(x) => e = x.from.clone(), None => break }
        }
        e
    }

    /// The nodes that something flows from into this one, right before it.
    pub fn before(&self, key: u64) -> Vec<u64> {
        let mut l: Vec<u64> = self.wires.iter().filter(|w| w.to.0 == key && w.to.1 != RUN).map(|w| self.source(&w.from).0).filter(|k| self.all.get(k).is_some_and(|n| n.doo.is_some())).collect();
        l.sort();
        l.dedup();
        l
    }

    /// Whether a wire would make a circle: the names along the way, from the first one back to it.
    pub fn circle(&self, from: &End, to: &End, without: Option<&Wire>) -> Option<Vec<String>> {
        let said = |k: u64| self.all.get(&k).map_or(String::new(), |n| n.title.clone());
        // From the new input on: what each doo gives goes further, and controls pass on what goes into them.
        let mut ways: Vec<(End, Vec<u64>)> = vec![(to.clone(), vec![to.0])];
        let mut done: HashSet<End> = HashSet::new();
        while let Some((e, way)) = ways.pop() {
            let doo = self.all.get(&e.0).is_some_and(|n| n.doo.is_some());
            if e.0 == from.0 && (doo || e.1 == from.1) {
                let mut l: Vec<String> = way.into_iter().map(said).collect();
                l.push(said(to.0));
                return Some(l);
            }
            if !done.insert(e.clone()) {
                continue;
            }
            for w in self.wires.iter().filter(|w| w.from.0 == e.0 && (doo || w.from.1 == e.1) && Some(*w) != without) {
                let mut way = way.clone();
                way.push(w.to.0);
                ways.push((w.to.clone(), way));
            }
        }
        None
    }

    // ---- Running.

    /// Runs a node, after those before it that have nothing yet; `anew`: after all before it, but for those that keep what
    /// they have. Says which ones that are.
    pub fn want(&mut self, key: u64, anew: bool) -> Vec<u64> {
        let mut l = vec![key];
        let mut i = 0;
        while i < l.len() {
            for k in self.before(l[i]) {
                let n = &self.all[&k];
                let has = !n.out.is_empty();
                if !l.contains(&k) && !(has && (n.keeps || !anew)) {
                    l.push(k);
                }
            }
            i += 1;
        }
        for k in &l {
            if let Some(n) = self.all.get_mut(k).filter(|n| n.doo.is_some()) {
                (n.waits, n.trouble, n.due) = (true, None, None);
                n.again |= n.job.is_some();
                n.version += 1;
            }
        }
        l
    }

    /// Ends a node, and those before it that only wait.
    pub fn stop(&mut self, key: u64) {
        let mut l = vec![key];
        let mut i = 0;
        while i < l.len() {
            for k in self.before(l[i]) {
                if !l.contains(&k) && self.all[&k].waits {
                    l.push(k);
                }
            }
            i += 1;
        }
        for k in l {
            let Some(n) = self.all.get_mut(&k) else { continue };
            (n.waits, n.again, n.due) = (false, false, None);
            n.version += 1;
            if let Some(j) = &n.job {
                j.stop.store(true, Relaxed);
            }
        }
    }

    fn start(&mut self, key: u64, waker: &Waker) {
        let (with, _) = self.given(key);
        let Some(n) = self.all.get_mut(&key) else { return };
        let Some(d) = &n.doo else { return };
        // Files are said from the folder of the page.
        let mut w = with.clone();
        for i in d.inputs.iter().filter(|i| i.value.r#type == Some(Of::File)) {
            let whole = |v: &mut Value| if let Value::String(s) = v && !s.is_empty() && let Some(p) = Address::read(s).path(&n.folder, &places) { *s = p.to_string_lossy().into_owned() };
            match w.get_mut(&i.input) { Some(Value::Array(l)) => l.iter_mut().for_each(whole), Some(v) => whole(v), None => {} }
        }
        let j = Arc::new(Job { stop: AtomicBool::new(false), done: Mutex::new(None), since: Instant::now(), before: n.ran.clone() });
        let (me, name, waker) = (j.clone(), n.path.to_string_lossy().into_owned(), waker.clone());
        std::thread::spawn(move || {
            let r = core().try_doo(&name, &w, &|| me.stop.load(Relaxed));
            *me.done.lock().unwrap() = Some(r);
            waker.wake();
        });
        (n.job, n.ran, n.last) = (Some(j), Some(with.clone()), Some(with));
        (n.waits, n.again, n.due, n.trouble) = (false, false, None, None);
        n.version += 1;
    }

    pub fn is_busy(&self) -> bool {
        self.all.values().any(|n| n.job.is_some() || n.waits || n.due.is_some())
    }

    /// Takes what has come out, and runs what has to run now.
    pub fn work(&mut self, waker: &Waker) {
        let now = Instant::now();
        // What nobody has taken up again ends.
        self.gone.retain(|(at, n)| {
            let stays = at.elapsed().as_secs_f32() < 1.0;
            if !stays && let Some(j) = &n.job {
                j.stop.store(true, Relaxed);
            }
            stays
        });
        for n in self.all.values_mut() {
            let Some(r) = n.job.as_ref().and_then(|j| j.done.lock().unwrap().take()) else { continue };
            let j = n.job.take().unwrap();
            n.version += 1;
            match r {
                Ok(r) => (n.out, n.took, n.trouble) = (r.out, r.took, None),
                // Whoever stops it keeps what there was before.
                Err(_) if j.stop.load(Relaxed) => {
                    n.ran = j.before.clone();
                    continue;
                }
                Err(e) => n.trouble = Some(e),
            }
            self.version += 1;
            n.note();
            if std::mem::take(&mut n.again) {
                n.waits = true;
            }
        }
        let doos: Vec<u64> = self.all.iter().filter(|n| n.1.doo.is_some()).map(|n| *n.0).collect();
        if self.version != self.checked {
            self.checked = self.version;
            for k in &doos {
                let yes = self.wires_to(&(*k, RUN.into())).any(|w| self.value(&w.from, 0) == Some(json!(true)));
                let (with, ready) = self.given(*k);
                let n = self.all.get_mut(k).unwrap();
                let turned = yes && !std::mem::replace(&mut n.yes, yes);
                if !ready {
                    continue;
                }
                // The first look only learns what is there.
                let first = n.last.is_none();
                if n.last.as_ref() != Some(&with) || turned && !first {
                    n.last = Some(with);
                    if !first && !n.keeps && n.has_run() {
                        n.due = Some(now + Duration::from_millis(400));
                    }
                }
            }
        }
        for k in &doos {
            let n = self.all.get_mut(k).unwrap();
            if n.due.is_some_and(|d| d <= now) {
                n.due = None;
                if n.job.is_some() { n.again = true } else { n.waits = true }
            }
        }
        for k in &doos {
            let running = self.all.values().filter(|n| n.job.is_some()).count();
            if !self.all[k].waits || self.all[k].job.is_some() || running >= 4 {
                continue;
            }
            let l = self.before(*k);
            if l.iter().any(|s| { let s = &self.all[s]; s.waits || s.job.is_some() || s.due.is_some() }) {
                continue;
            }
            if let Some(s) = l.iter().map(|s| &self.all[s]).find(|s| s.out.is_empty()) {
                let said = format!("Nothing came out of \"{}\"", s.title);
                let n = self.all.get_mut(k).unwrap();
                (n.waits, n.trouble) = (false, Some(said));
                n.version += 1;
                continue;
            }
            self.start(*k, waker);
        }
        // Somebody has to be there when it is time, also if nothing is drawn until then.
        if let Some(d) = self.all.values().filter_map(|n| n.due).max() && self.alarm.is_none_or(|a| a <= now) {
            self.alarm = Some(d);
            let waker = waker.clone();
            std::thread::spawn(move || {
                std::thread::sleep(d.saturating_duration_since(Instant::now()) + Duration::from_millis(10));
                waker.wake();
            });
        }
    }

    /// Doos whose files have changed since.
    fn reread(&mut self) {
        if self.hand.looked.is_some_and(|l| l.elapsed().as_secs_f32() < 1.0) {
            return;
        }
        self.hand.looked = Some(Instant::now());
        for n in self.all.values_mut().filter(|n| n.doo.is_some()) {
            if stamp(&n.path) != n.stamp && n.path.is_file() {
                n.take_doo();
                self.version += 1;
            }
        }
    }

    /// What came out half a year ago and was never looked at since goes away.
    fn sweep(&mut self) {
        if std::mem::replace(&mut self.swept, true) {
            return;
        }
        let dir = core().home.local("nodes");
        std::thread::spawn(move || {
            for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 180 * 86400)) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        });
    }
}

impl Idex {
    /// Before anything is drawn: looks at what has changed, also in pages that nobody sees.
    pub(super) fn nodes_tick(&mut self, cx: &mut Cx) {
        let mut l: Vec<Rc<RefCell<Space>>> = self.spaces.iter().filter_map(Weak::upgrade).collect();
        self.nodes.look(&mut self.docs, &l);
        if self.nodes.all.is_empty() {
            return;
        }
        self.nodes.sweep();
        self.nodes.reread();
        // Nodes on a page can be wired to others in its space. Whoever is at the other end has to be there.
        let used: HashSet<PathBuf> = self.all.values().filter_map(|s| match s {
            Surface::Page(p) => { let l = p.page.try_borrow().ok()?; Space::of(l.doc.path.as_deref().unwrap_or(&l.doc.home)) }
            Surface::Canvas(b) => Some(b.space.borrow().root.clone()),
        }).collect();
        self.nodes.spaces.retain(|s| s.try_borrow().map_or(true, |s| used.contains(&s.root)));
        self.nodes.held.retain(|p| p.try_borrow().map_or(true, |p| p.doc.path.as_ref().is_some_and(|p| used.iter().any(|u| p.starts_with(u)))));
        self.nodes.tried.retain(|r| used.contains(r));
        let roots: HashSet<PathBuf> = self.nodes.pages.iter().filter(|s| s.boxes.iter().any(|b| !b.2.is_empty())).filter_map(|s| s.space.clone()).filter(|r| used.contains(r)).collect();
        let mut more = false;
        for r in &roots {
            if !l.iter().any(|s| s.try_borrow().is_ok_and(|s| s.root == *r)) && let Ok(s) = self.space(r) {
                l.push(s.clone());
                self.nodes.spaces.push(s);
                more = true;
            }
        }
        if more {
            self.nodes.look(&mut self.docs, &l);
        }
        for s in &l {
            let Ok(s) = s.try_borrow() else { continue };
            let lost = |n: &Nodes| s.canvas().wires.good().filter(|w| w.r#type == Some(LineType::Flow)).any(|w| [&w.from, &w.to].iter().any(|e| n.end(e, None, Some(&s.root)).is_none()));
            if !roots.contains(&s.root) || !lost(&self.nodes) || !self.nodes.tried.insert(s.root.clone()) {
                continue;
            }
            for e in s.entries.iter().filter(|e| e.what == boxcore::space::Sort::Page).take(300) {
                let end = boxcore::file::ending(&boxcore::file::page_at(&e.path));
                if !matches!(end.as_str(), "boxy" | "stak") && !umodo_core::doos::is_one(&e.path) {
                    continue;
                }
                if let Ok(p) = self.docs.get(&e.path) && p.borrow().doc.page.blocks.iter().any(|b| matches!(b.kind, Kind::Embed | Kind::Metal)) {
                    self.nodes.held.push(p);
                }
            }
            more = true;
        }
        if more {
            self.nodes.look(&mut self.docs, &l);
        }
        self.nodes.work(&cx.waker);
    }

    /// The page that holds a line.
    pub(super) fn page_with(&mut self, key: u64) -> Option<Shared> {
        self.docs.all().into_iter().find(|p| p.try_borrow().is_ok_and(|p| p.doc.page.get(key).is_some()))
    }

    /// The ID of a node's line, which gets one if it has none.
    pub(super) fn node_id(&mut self, n: &mut Nodes, key: u64) -> Option<String> {
        if let Some(id) = n.all.get(&key)?.id.clone() {
            return Some(id);
        }
        let p = self.page_with(key)?;
        let taken = |s: &str| n.all.values().any(|x| x.id.as_deref() == Some(s)) || n.pages.iter().any(|p| p.boxes.iter().any(|b| b.1.as_deref() == Some(s)));
        let id = p.borrow_mut().doc.page.id_of(key, taken)?;
        n.all.get_mut(&key)?.id = Some(id.clone());
        Some(id)
    }
}
