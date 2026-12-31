//! What is in a space, as a tree: folders, pages with their boxes, what boxes show, titles, texts, other spaces and what is
//! drawn. Files are read once, a few at a time, and kept until they change.

use crate::explorer::files::look_of;
use boxcore::file::{Doc, Form, ending, name_of};
use boxcore::flat::OBJECT;
use boxcore::page::{Kind as Line, Page};
use boxcore::space::{Entry, Shared, Sort, Space};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Instant, SystemTime};
use umodo_core::core;
use umodo_explore::mini::key_of;
use umodo_explore::source::{Branch, Pack, sort};
use umodo_explore::*;
use umodo_formats::fold::fold;
use umodo_formats::time::{Now, utc_text};
use umodo_formats::types::draw::{Drawing, Kind as Drawn, Point};

/// What can be shown as one thing, or with everything that is in it: name, icon, what shows then, and why it can't be opened.
const PACKS: [(&str, &str, &str, &str); 6] = [
    ("Drawdoos", "pencil-line", "Each thing that is drawn is an item, under the box that it belongs to", "nothing is drawn in this space"),
    ("Staks", "layers", "The boxes of each stak are under it", "no page here has more than one box"),
    ("Boxes", "square-stack", "What boxes show is under them: pictures, tables, files", "no box here shows anything but its text"),
    ("Titles", "heading", "The titles in the texts are under what they belong to", "no text here has a title in it"),
    ("Spaces", "shapes", "What is in the spaces inside of this one is under them", "there is no other space in this one"),
    ("Content", "text", "The texts themselves: how they begin, or the places with what you search for", "there is no text here"),
];
pub(super) const DRAW: usize = 0;
pub(super) const STAKS: usize = 1;
pub(super) const BOXES: usize = 2;
pub(super) const TITLES: usize = 3;
pub(super) const SPACES: usize = 4;
pub(super) const CONTENT: usize = 5;

/// So long are texts and drawings at most that are looked into.
const MOST: u64 = 2_000_000;
/// So long, in milliseconds, it reads before the next frame is drawn.
const STEP: u128 = 10;

/// What a row stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    Folder,
    Space,
    /// A stak, or any other file: each is a page of its own.
    Page,
    Box,
    /// What a box shows.
    Embed,
    Title,
    Text,
    Object,
}

/// Where something is.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct To {
    pub what: What,
    /// The file or folder.
    pub path: PathBuf,
    /// The space that it is in.
    pub root: PathBuf,
    /// The box in that file, or the object.
    pub id: Option<String>,
    /// Which title or embed of that box it is, from 0; or which box of the page, if it has no id.
    pub nth: usize,
    /// The middle of something that is drawn.
    pub at: Option<[f64; 2]>,
}

/// A text as it is, and as it is compared.
type Words = Rc<(String, String)>;

/// Something in a box.
#[derive(Clone, Debug)]
enum Bit {
    Title(u32, String),
    Embed { icon: &'static str, title: String, file: Option<PathBuf> },
    Text(Words),
}

#[derive(Clone, Debug, Default)]
struct Boxed {
    id: Option<String>,
    level: u32,
    title: String,
    tags: Vec<String>,
    rating: f64,
    letters: usize,
    bits: Vec<Bit>,
}

/// A page, as it was read.
#[derive(Default)]
struct Seen {
    time: Option<SystemTime>,
    /// Of a page that is open: its version.
    live: Option<u64>,
    boxes: Rc<Vec<Boxed>>,
}

struct Object {
    id: String,
    name: String,
    icon: &'static str,
    of: Option<String>,
    middle: Option<[f64; 2]>,
}

struct Node {
    item: Item,
    to: To,
    words: Option<Words>,
    /// It only shows while this one of the packs is open. What is in it is under the one above it otherwise.
    pack: Option<usize>,
    /// Its place among the others in the same one, the first or topmost before the others.
    z: Option<i64>,
    kids: Vec<usize>,
}

type Asked = (Ask, Vec<bool>, HashSet<String>, u64, i64);

/// Everything in a space.
pub(super) struct Things {
    pub root: PathBuf,
    list: Listed,
    nodes: Vec<Node>,
    top: Vec<usize>,
    by: HashMap<String, usize>,
    seen: HashMap<PathBuf, Seen>,
    drawn: HashMap<PathBuf, (Option<SystemTime>, Rc<Vec<Object>>)>,
    /// The spaces in this one, and in those.
    inner: HashMap<PathBuf, Space>,
    has: [bool; 6],
    mark: u64,
    /// What it was looked for the last time, and what it was made of.
    looked: u64,
    of: u64,
    made: Option<Instant>,
    /// There is more to read.
    pub more: bool,
    /// Something has changed that doesn't show yet: somebody is typing.
    pub later: bool,
    rows: Vec<(Asked, Rc<Vec<Branch>>)>,
}

/// A text that is read for its titles.
fn is_text(p: &Path) -> bool {
    matches!(ending(p).as_str(), "stak" | "boxy" | "md" | "txt")
}

fn words_of(s: &str) -> Words {
    Rc::new((s.to_string(), fold(s)))
}

/// What is in the boxes of a page. `at`: its folder.
fn read(p: &Page, at: &Path) -> Vec<Boxed> {
    let mut out = vec![];
    for b in p.boxes() {
        let first = &p.blocks[b.own.start];
        let clean = |s: &str| s.replace(OBJECT, "").trim().to_string();
        let mut x = Boxed { id: first.line.id.clone(), level: b.level, title: clean(first.text.text()), tags: first.line.tags.clone(), rating: first.line.infos.0.get("rating").and_then(Value::as_f64).unwrap_or(0.0), ..Default::default() };
        let mut text = String::new();
        let put = |x: &mut Boxed, text: &mut String| if !text.is_empty() { x.bits.push(Bit::Text(words_of(&std::mem::take(text)))) };
        for l in &p.blocks[b.own.start + 1..b.own.end] {
            match l.kind {
                Line::Title => {
                    put(&mut x, &mut text);
                    x.bits.push(Bit::Title(l.level(), clean(l.text.text())));
                }
                Line::Embed => {
                    let of = l.line.file.as_ref().and_then(|f| f.address()).unwrap_or("");
                    let file = (!of.is_empty()).then(|| umodo_formats::address::Address::read(of).path(at, &super::lend::places)).flatten();
                    let icon = if l.line.ui.is_some() { "panels-top-left" } else { look_of(of, false).1 };
                    let title = if l.text.is_empty() { name_of(Path::new(of)) } else { clean(l.text.text()) };
                    x.bits.push(Bit::Embed { icon, title, file });
                }
                Line::Table => x.bits.push(Bit::Embed { icon: "table", title: "Table".into(), file: None }),
                k if k.is_words() => {
                    let t = clean(l.text.text());
                    x.letters += t.chars().count();
                    if !t.is_empty() && text.len() < 100_000 {
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        text.push_str(&t);
                    }
                }
                _ => {}
            }
            // Tags in the text count like those of the box.
            let mut from = 0;
            for (n, look) in l.text.runs() {
                if look.tag {
                    let t = l.text.slice(from..from + n).text().trim_start_matches('#').to_string();
                    if !t.is_empty() && !x.tags.contains(&t) {
                        x.tags.push(t);
                    }
                }
                from += n;
            }
        }
        put(&mut x, &mut text);
        out.push(x);
    }
    out
}

fn objects(d: &Drawing) -> Vec<Object> {
    let mut l: Vec<Object> = vec![];
    for (n, o) in d.objects.good().enumerate() {
        let icon = match o.object {
            Drawn::Free => "pencil-line",
            Drawn::Point => "dot",
            Drawn::Line => "minus",
            Drawn::Arrow => "arrow-up-right",
            Drawn::Rectangle | Drawn::Square => "square",
            Drawn::Ellipse | Drawn::Circle => "circle",
            Drawn::Triangle => "triangle",
            Drawn::Pentagon => "pentagon",
            Drawn::Hexagon => "hexagon",
            Drawn::Picture => "image",
            _ => "shapes",
        };
        let kind = json!(o.object).as_str().unwrap_or("object").to_string();
        let mut points = o.points.iter().map(|p| match p { Point::At(a) => *a, Point::More(f) => f.at });
        let first = points.next();
        let middle = first.map(|f| {
            let (a, b) = points.fold((f, f), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
            [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
        });
        l.push(Object { id: o.id.clone().unwrap_or_else(|| format!("={n}")), name: o.name.clone().unwrap_or(kind), icon, of: o.r#in.clone(), middle });
    }
    l
}

/// Pieces of a text around the words that are looked for, or how it begins. `None`: the words aren't in it.
fn pieces(text: &str, words: &[String]) -> Option<Vec<String>> {
    let cut = |c: &[char], a: usize, b: usize| {
        // Whole words, as far as that costs little.
        let a = if a == 0 { 0 } else { (a..(a + 12).min(b)).find(|i| c[*i - 1].is_whitespace()).unwrap_or(a) };
        let b = if b >= c.len() { c.len() } else { (b.saturating_sub(12).max(a)..=b).rev().find(|i| c[*i].is_whitespace()).unwrap_or(b) };
        format!("{}{}{}", if a > 0 { "…" } else { "" }, c[a..b].iter().collect::<String>().trim(), if b < c.len() { "…" } else { "" })
    };
    let c: Vec<char> = text.chars().collect();
    if words.is_empty() {
        return Some(vec![cut(&c, 0, 150.min(c.len()))]);
    }
    // Letter by letter, so that places are the same in both.
    let low: Vec<char> = c.iter().map(|x| if x.is_ascii() { x.to_ascii_lowercase() } else { fold(&x.to_string()).chars().next().unwrap_or(*x) }).collect();
    let mut hits: Vec<(usize, usize)> = vec![];
    for w in words {
        let w: Vec<char> = w.chars().collect();
        let mut i = 0;
        while !w.is_empty() && i + w.len() <= low.len() && hits.len() < 400 {
            if low[i..i + w.len()] == w[..] {
                hits.push((i, i + w.len()));
                i += w.len();
            } else {
                i += 1;
            }
        }
    }
    hits.sort_unstable();
    let mut out: Vec<(usize, usize)> = vec![];
    for (a, b) in hits {
        let (from, to) = (a.saturating_sub(45), (b + 55).min(c.len()));
        match out.last_mut() {
            // What is close together is one piece, as long as it doesn't get too long.
            Some(l) if from <= l.1 && to - l.0 <= 150 => l.1 = to,
            Some(l) if a < l.1 => {}
            _ => out.push((from, to)),
        }
    }
    (!out.is_empty()).then(|| out.iter().take(12).map(|(a, b)| cut(&c, *a, *b)).collect())
}

/// How a path is written as the name of a thing.
pub(super) fn text_of(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// The kinds of things that a space has, besides kinds of files.
const KINDS: &[(&str, &str, &str, f32)] = &[
    ("stak", "Staks", "layers", 265.0),
    ("box", "Boxes", "box", 230.0),
    ("space", "Spaces", "shapes", 200.0),
    ("embed", "Shown in a box", "picture-in-picture-2", 160.0),
    ("title", "Titles", "heading", 215.0),
    ("drawing", "Drawings", "pencil-line", 25.0),
    ("object", "Drawn", "pencil-line", 25.0),
];

fn kinds() -> Vec<(&'static str, &'static str, &'static str, f32)> {
    let files = crate::explorer::files::FILES[1..].iter().filter(|k| k.0 != "file").copied();
    KINDS.iter().copied().chain(files).chain([("file", "Other files", "file", -1.0)]).collect()
}

/// While the tree is made.
struct Maker<'a> {
    of: &'a Things,
    spaces: &'a HashMap<&'a Path, &'a Space>,
    nodes: Vec<Node>,
    /// The index can say more about files.
    given: bool,
}

impl Maker<'_> {
    fn node(&mut self, item: Item, to: To, pack: Option<usize>, z: Option<i64>, up: Option<usize>, top: &mut Vec<usize>) -> usize {
        let n = self.nodes.len();
        self.nodes.push(Node { item, to, words: None, pack, z, kids: vec![] });
        match up { Some(u) => self.nodes[u].kids.push(n), None => top.push(n) }
        n
    }

    /// Everything in a space. The names that boxes have on its canvas lead to their rows.
    fn space(&mut self, root: &Path, up: Option<usize>) -> Vec<usize> {
        let Some(s) = self.spaces.get(root).copied() else { return vec![] };
        let mut top = vec![];
        let mut at: HashMap<&str, usize> = HashMap::new();
        let above = |at: &HashMap<&str, usize>, name: &str| name.rsplit_once('/').and_then(|d| at.get(d.0).copied()).or(up);
        for f in &s.folders {
            let p = root.join(f);
            let mut i = Item::new("folder", format!("{}/", text_of(&p)), f.rsplit('/').next().unwrap_or(f), "folder").hue(45.0).at(f.rsplit_once('/').map_or("", |d| d.0));
            i.folder = true;
            let n = self.node(i, To { what: What::Folder, path: p, root: root.into(), id: None, nth: 0, at: None }, None, None, above(&at, f), &mut top);
            at.insert(f, n);
        }
        // What lies on top of a canvas is the first. Between two boxes there is room for many things that are drawn.
        let things: Vec<_> = s.canvas().things.good().collect();
        let height: HashMap<&str, i64> = things.iter().enumerate().filter_map(|(n, t)| Some((t.r#box.as_deref()?, -(n as i64) * 10_000))).collect();
        let mut boxes: HashMap<String, usize> = HashMap::new();
        for e in &s.entries {
            let folder = e.name.strip_suffix("/_.stak").or(e.name.strip_suffix("/_.boxy")).unwrap_or(&e.name);
            let up = above(&at, folder);
            let z = height.get(e.name.as_str()).copied();
            if e.what == Sort::Space {
                let i = Item::new("space", format!("{}/", text_of(&e.path)), e.path.file_name().unwrap_or_default().to_string_lossy(), "shapes").hue(200.0);
                let i = self.known(i, e, folder);
                let n = self.node(i, To { what: What::Space, path: e.path.clone(), root: root.into(), id: None, nth: 0, at: None }, None, z, up, &mut top);
                self.space(&e.path, Some(n));
                continue;
            }
            let n = self.page(root, e, folder, z, up, &mut top);
            boxes.insert(e.name.clone(), n);
        }
        // Boxes of a stak are called by their ids.
        let ids: HashMap<String, usize> = self.nodes.iter().enumerate().filter(|(_, n)| n.to.what == What::Box && n.to.root == root).filter_map(|(k, n)| Some((n.to.id.clone()?, k))).collect();
        // All that is drawn on the canvas is in one file. While it is open, what is in it is shown instead of it.
        let d = Space::drawing(root);
        if let Some((time, l)) = self.of.drawn.get(&d) && !l.is_empty() {
            let size = std::fs::metadata(&d).map_or(0, |m| m.len());
            let mut i = Item::new("drawing", text_of(&d), "Drawdoos", "pencil-line").hue(25.0).info("size", size).info("objects", l.len());
            if let Some(t) = time.and_then(micros) {
                i = i.info("modified", utc_text(t));
            }
            let on: HashMap<&str, (&str, i64)> = things.iter().enumerate().flat_map(|(n, t)| t.draws.iter().map(move |id| (id.as_str(), (t.r#in.as_deref().unwrap_or(""), -(n as i64))))).collect();
            let n = self.node(i, To { what: What::Page, path: d.clone(), root: root.into(), id: None, nth: 0, at: None }, None, Some(i64::MIN / 2), up, &mut top);
            let l = l.clone();
            self.drawn(&d, root, &l, n, |id| on.get(id).map(|(of, z)| (boxes.get(*of).or(ids.get(*of)).copied(), *z)));
        }
        top
    }

    /// What is drawn, under the drawing, under another object, or under the box that it is attached to.
    fn drawn(&mut self, file: &Path, root: &Path, l: &[Object], up: usize, on: impl Fn(&str) -> Option<(Option<usize>, i64)>) {
        let mut at: HashMap<&str, usize> = HashMap::new();
        let mut todo: Vec<(usize, &Object)> = l.iter().enumerate().collect();
        // Those that others are in come first. What names one that isn't there is no worse for it.
        while !todo.is_empty() {
            let before = todo.len();
            let ready = |o: &Object| o.of.as_deref().is_none_or(|of| at.contains_key(of) || !l.iter().any(|x| x.id == of));
            let (now, rest): (Vec<_>, Vec<_>) = todo.into_iter().partition(|(_, o)| ready(o));
            let (now, rest) = if now.len() == 0 && rest.len() == before { (rest, vec![]) } else { (now, rest) };
            for (n, o) in now {
                let said = on(&o.id);
                let parent = o.of.as_deref().and_then(|of| at.get(of).copied()).or(said.and_then(|s| s.0)).unwrap_or(up);
                let i = Item::new("object", format!("{}#{}", text_of(file), o.id), o.name.as_str(), o.icon).hue(25.0);
                let to = To { what: What::Object, path: file.into(), root: root.into(), id: Some(o.id.clone()), nth: n, at: o.middle };
                // The last one lies on top.
                let z = said.map_or(-(1 << 30), |s| s.1) * 10_000 - n as i64;
                let k = self.node(i, to, Some(DRAW), Some(z), Some(parent), &mut vec![]);
                at.insert(o.id.as_str(), k);
            }
            todo = rest;
        }
    }

    /// What the file system and the index know about a file.
    fn known(&self, mut i: Item, e: &Entry, folder: &str) -> Item {
        i.at = folder.rsplit_once('/').map_or("", |d| d.0).into();
        if e.what != Sort::Space {
            i = i.info("size", e.size);
        }
        if let Some(t) = e.time.and_then(micros) {
            i = i.info("modified", utc_text(t));
        }
        if self.given && let Some(r) = core().index().and_then(|u| u.row_of(&text_of(&e.path))) {
            for (k, v) in r.infos {
                match k.as_str() {
                    "title" | "size" | "modified" | "name" | "path" => {}
                    "tag" => i = i.info("tags", if v.is_array() { v } else { json!([v]) }),
                    k => i = i.info(k, v),
                }
            }
        }
        i
    }

    fn page(&mut self, root: &Path, e: &Entry, folder: &str, z: Option<i64>, up: Option<usize>, top: &mut Vec<usize>) -> usize {
        let end = ending(&e.path);
        let seen = self.of.seen.get(&e.path).map(|s| s.boxes.clone()).unwrap_or_default();
        let own = matches!(end.as_str(), "stak" | "boxy");
        let id = text_of(&e.path);
        let to = To { what: What::Page, path: e.path.clone(), root: root.into(), id: None, nth: 0, at: None };
        let mut i = if own {
            let many = seen.len() > 1 || seen.is_empty() && end == "stak";
            Item::new(if many { "stak" } else { "box" }, id, name_of(&e.path), if many { "layers" } else { "box" }).hue(if many { 265.0 } else { 230.0 })
        } else if end == "draw" {
            Item::new("drawing", id, name_of(&e.path), "pencil-line").hue(25.0)
        } else {
            let name = e.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let (kind, icon, hue, ext) = look_of(&name, false);
            let i = Item::new(kind, id.clone(), name, icon).info("ext", ext.clone());
            let i = if hue >= 0.0 { i.hue(hue) } else { i };
            if crate::explorer::files::is_picture(&ext) && e.size < 200 << 20 { i.picture(id) } else { i }
        };
        i = self.known(i, e, folder);
        if let Some(b) = seen.first() {
            i = whole(i, &seen, b);
        }
        let n = self.node(i, to.clone(), None, z, up, top);
        if end == "draw" && let Some((_, l)) = self.of.drawn.get(&e.path) {
            let l = l.clone();
            self.drawn(&e.path, root, &l, n, |_| None);
        }
        // Its boxes, each under the one that it is in.
        let mut open: Vec<(u32, usize)> = vec![(0, n)];
        for (k, b) in seen.iter().enumerate() {
            let at = if k == 0 { n } else {
                while open.len() > 1 && open.last().is_some_and(|o| o.0 >= b.level) {
                    open.pop();
                }
                let id = b.id.clone().unwrap_or_else(|| format!("={k}"));
                let title = if !b.title.is_empty() { b.title.clone() } else { b.bits.iter().find_map(|x| match x { Bit::Text(w) => Some(short(&w.0)), Bit::Embed { title, .. } => Some(title.clone()), Bit::Title(_, t) => Some(t.clone()) }).unwrap_or("Box".into()) };
                let i = said(Item::new("box", format!("{}#{id}", text_of(&e.path)), title, "box").hue(230.0).at(folder), b);
                let at = self.node(i, To { what: What::Box, id: b.id.clone(), nth: k, ..to.clone() }, Some(STAKS), Some(k as i64), Some(open.last().unwrap().1), &mut vec![]);
                open.push((b.level, at));
                at
            };
            self.bits(b, at, &To { id: b.id.clone(), nth: k, ..to.clone() }, true, 0);
        }
        n
    }

    /// What is in a box: titles with what is under them, what it shows, and its text.
    fn bits(&mut self, b: &Boxed, up: usize, to: &To, embeds: bool, from: i64) {
        let base = self.nodes[up].item.id.clone();
        let folder = self.nodes[up].item.at.clone();
        let mut titles: Vec<(u32, usize)> = vec![];
        let (mut t, mut s) = (0, 0);
        for (n, x) in b.bits.iter().enumerate() {
            // Boxes in a box come after what is in the box itself.
            let z = Some(from + n as i64 - (1 << 20));
            match x {
                Bit::Title(level, text) => {
                    while titles.last().is_some_and(|l| l.0 >= *level) {
                        titles.pop();
                    }
                    let i = Item::new("title", format!("{base}~t{from}.{t}"), if text.is_empty() { "Untitled" } else { text }, "heading").hue(215.0).at(folder.clone());
                    let k = self.node(i, To { what: What::Title, nth: t, ..to.clone() }, Some(TITLES), z, Some(titles.last().map_or(up, |l| l.1)), &mut vec![]);
                    titles.push((*level, k));
                    t += 1;
                }
                Bit::Text(w) => {
                    let i = Item::new("text", format!("{base}~c{from}.{n}"), "", "text");
                    let k = self.node(i, To { what: What::Text, nth: n, ..to.clone() }, Some(CONTENT), z, Some(titles.last().map_or(up, |l| l.1)), &mut vec![]);
                    self.nodes[k].words = Some(w.clone());
                }
                Bit::Embed { icon, title, file } => {
                    let i = Item::new("embed", format!("{base}~e{from}.{s}"), title.as_str(), icon).at(folder.clone()).info("shows", file.as_deref().map(text_of).unwrap_or_default());
                    let k = self.node(i, To { what: What::Embed, nth: s, ..to.clone() }, Some(BOXES), z, Some(up), &mut vec![]);
                    s += 1;
                    // What a file that is shown has in it, but not what that one shows again.
                    if embeds && let Some(l) = file.as_ref().and_then(|f| self.of.seen.get(f)).map(|s| s.boxes.clone()) {
                        for (n, b) in l.iter().enumerate() {
                            self.bits(b, k, &To { what: What::Page, path: file.clone().unwrap(), root: to.root.clone(), id: b.id.clone(), nth: n, at: None }, false, (n as i64 + 1) * 1000);
                        }
                    }
                }
            }
        }
    }
}

/// The time of a file, in microseconds.
fn micros(t: SystemTime) -> Option<i64> {
    t.duration_since(SystemTime::UNIX_EPOCH).ok().map(|d| d.as_micros() as i64)
}

/// The first words of a text.
fn short(s: &str) -> String {
    let c: Vec<char> = s.chars().take(41).collect();
    if c.len() <= 40 { return s.to_string() }
    let end = (20..=40).rev().find(|i| c[*i].is_whitespace()).unwrap_or(40);
    format!("{}…", c[..end].iter().collect::<String>().trim_end())
}

/// Infos that a box has.
fn said(i: Item, b: &Boxed) -> Item {
    let i = i.info("tags", json!(b.tags)).info("letters", b.letters);
    if b.rating > 0.0 { i.info("rating", b.rating) } else { i }
}

/// Infos of a whole page: its tags are those of its boxes too.
fn whole(i: Item, l: &[Boxed], first: &Boxed) -> Item {
    let mut tags = i.list("tags");
    for t in l.iter().flat_map(|b| &b.tags) {
        if !tags.contains(t) {
            tags.push(t.clone());
        }
    }
    let i = i.info("tags", json!(tags)).info("letters", l.iter().map(|b| b.letters).sum::<usize>());
    let i = if first.rating > 0.0 { i.info("rating", first.rating) } else { i };
    if l.len() > 1 { i.info("boxes", l.len() - 1) } else { i }
}

impl Things {
    pub fn new(root: &Path) -> Things {
        let number = |n: &str, t: &str, i: &str| InfoKind::new(n, t, i, Shown::Number(String::new())).unseen();
        let time = |n: &str, t: &str| InfoKind::new(n, t, "clock", Shown::Time).unseen();
        let kinds = kinds();
        let infos = vec![
            number("layer", "Layer", "layers-2").about("Its place among those beside it: 1 is on top of the canvas, or the first on its page"),
            InfoKind { edit: false, ..InfoKind::choice("kind", "Kind", "shapes", &kinds) }.unseen(),
            InfoKind::new("size", "Size", "weight", Shown::Size).unseen(),
            time("modified", "Changed"),
            InfoKind::tags().filter().unseen(),
            InfoKind::stars().unseen(),
            number("boxes", "Boxes", "box").about("How many boxes are in a stak"),
            number("letters", "Letters", "text").about("How long its text is"),
            number("objects", "Objects", "pencil-line").about("How much is drawn"),
            InfoKind::text("folder", "Folder", "folder").unseen(),
            InfoKind::text("ext", "Ending", "file-type").wide(60.0).filter().unseen(),
        ];
        let mut list = Listed::new(kinds.iter().map(|k| Kind::new(k.0, k.1, k.2, "Things")).collect(), infos, &[]);
        list.names = true;
        Things { root: root.into(), list, nodes: vec![], top: vec![], by: HashMap::new(), seen: HashMap::new(), drawn: HashMap::new(), inner: HashMap::new(), has: [false; 6], mark: 0, looked: 0, of: 0, made: None, more: false, later: false, rows: vec![] }
    }

    pub fn to(&self, id: &str) -> Option<&To> {
        self.by.get(id.split_once('\u{1f}').map_or(id, |x| x.0)).map(|n| &self.nodes[*n].to)
    }

    /// The row of a file, or of a box in it.
    pub fn id_of(&self, p: &Path, id: Option<&str>) -> Option<String> {
        let at = text_of(p);
        let whole = id.map(|i| format!("{at}#{i}"));
        whole.filter(|w| self.by.contains_key(w)).or_else(|| [at.clone(), format!("{at}/")].into_iter().find(|x| self.by.contains_key(x)))
    }

    /// Looks what has changed, and reads it, a little at a time. `live`: pages that are open. True: the tree is another one.
    pub fn look(&mut self, space: &Space, live: &HashMap<PathBuf, Shared>, searching: bool) -> bool {
        let versions = live.values().filter_map(|l| l.try_borrow().ok().map(|l| l.doc.page.version)).fold(live.len() as u64, |a, v| a.wrapping_mul(31).wrapping_add(v));
        let mut h = DefaultHasher::new();
        (space.version, space.looked(), versions).hash(&mut h);
        let looked = h.finish();
        if looked == self.looked && !self.more && !self.later {
            return false;
        }
        // While somebody types, it follows a little later.
        let wait = if searching { 2.0 } else { 1.0 };
        if !self.more && self.made.is_some_and(|m| m.elapsed().as_secs_f32() < wait) && self.root == space.root {
            self.later = true;
            return false;
        }
        (self.looked, self.later, self.more) = (looked, false, false);
        let begun = Instant::now();
        // The spaces in it, and in those.
        let mut there: HashSet<PathBuf> = HashSet::new();
        let mut todo: Vec<PathBuf> = inside(space);
        while let Some(p) = todo.pop() {
            if there.len() >= 200 || !there.insert(p.clone()) {
                continue;
            }
            match self.inner.get_mut(&p) {
                Some(s) => drop(s.look(false)),
                None if begun.elapsed().as_millis() > STEP => {
                    self.more = true;
                    continue;
                }
                None => match Space::open(&p) {
                    Ok(s) => drop(self.inner.insert(p.clone(), s)),
                    Err(_) => continue,
                },
            }
            todo.extend(inside(&self.inner[&p]));
        }
        self.inner.retain(|p, _| there.contains(p));
        // The texts, and what they show; and what is drawn.
        let mut texts: Vec<(PathBuf, Option<SystemTime>, u64)> = vec![];
        let mut drawn = vec![];
        for s in std::iter::once(space).chain(self.inner.values()) {
            for e in s.entries.iter().filter(|e| e.what == Sort::Page) {
                if is_text(&e.path) {
                    texts.push((e.path.clone(), e.time, e.size));
                } else if ending(&e.path) == "draw" {
                    drawn.push((e.path.clone(), e.time, e.size));
                }
            }
            let d = Space::drawing(&s.root);
            if let Ok(m) = std::fs::metadata(&d) {
                drawn.push((d, m.modified().ok(), m.len()));
            }
        }
        let mut kept: HashSet<PathBuf> = texts.iter().map(|t| t.0.clone()).collect();
        let mut n = 0;
        while n < texts.len() {
            let (p, time, size) = texts[n].clone();
            n += 1;
            let now = live.get(&p).and_then(|l| l.try_borrow().ok().map(|l| (l.doc.page.version, l.doc.form == Form::Shown)));
            let old = self.seen.get(&p).is_none_or(|x| match now { Some(v) => x.live != Some(v.0), None => x.live.is_some() || x.time != time });
            if old && size <= MOST {
                if begun.elapsed().as_millis() > STEP {
                    self.more = true;
                    continue;
                }
                let at = p.parent().unwrap_or(&p);
                let boxes = match now {
                    Some((_, true)) => vec![],
                    Some(_) => live[&p].try_borrow().map(|l| read(&l.doc.page, at)).unwrap_or_default(),
                    None => Doc::open(&p).ok().filter(|d| d.form != Form::Shown).map(|d| read(&d.page, at)).unwrap_or_default(),
                };
                self.seen.insert(p.clone(), Seen { time, live: now.map(|v| v.0), boxes: Rc::new(boxes) });
            }
            // Files that its boxes show are looked into as well, wherever they are.
            for x in self.seen.get(&p).map(|s| s.boxes.clone()).iter().flat_map(|l| l.iter()).flat_map(|b| &b.bits) {
                if let Bit::Embed { file: Some(f), .. } = x && is_text(f) && texts.len() < 10_000 && kept.insert(f.clone()) && let Ok(m) = std::fs::metadata(f) {
                    texts.push((f.clone(), m.modified().ok(), m.len()));
                }
            }
        }
        self.seen.retain(|p, _| kept.contains(p));
        self.drawn.retain(|p, _| drawn.iter().any(|d| d.0 == *p));
        for (p, time, size) in drawn {
            if size <= MOST * 4 && self.drawn.get(&p).is_none_or(|d| d.0 != time) {
                let l = umodo_formats::doc::File::<Drawing>::load(&p).map(|f| objects(&f.data)).unwrap_or_default();
                self.drawn.insert(p, (time, Rc::new(l)));
            }
        }
        // Made anew only if something in it is another now.
        let mut h = DefaultHasher::new();
        for s in std::iter::once(space).chain(self.inner.values()) {
            (s.root.as_path(), s.version, &s.folders).hash(&mut h);
            s.entries.iter().for_each(|e| (&e.name, e.size, e.time).hash(&mut h));
        }
        let mut l: Vec<_> = self.seen.iter().map(|(p, s)| (p, s.time, s.live)).collect();
        l.sort();
        l.hash(&mut h);
        let mut l: Vec<_> = self.drawn.iter().map(|(p, d)| (p, d.0)).collect();
        l.sort();
        l.hash(&mut h);
        core().index.mark().hash(&mut h);
        let of = h.finish();
        // A few times while it reads, not after each file.
        if of == self.of || self.more && self.made.is_some_and(|m| m.elapsed().as_millis() < 250) {
            return false;
        }
        (self.of, self.made) = (of, Some(Instant::now()));
        self.make(space);
        true
    }

    fn make(&mut self, space: &Space) {
        let spaces: HashMap<&Path, &Space> = std::iter::once(space).chain(self.inner.values()).map(|s| (s.root.as_path(), s)).collect();
        let mut m = Maker { of: self, spaces: &spaces, nodes: vec![], given: core().index().is_some() };
        let top = m.space(&space.root, None);
        let mut nodes = std::mem::take(&mut m.nodes);
        drop(spaces);
        // Their places among each other.
        let all: Vec<Vec<usize>> = std::iter::once(top.clone()).chain(nodes.iter().map(|n| n.kids.clone())).collect();
        for mut l in all {
            l.retain(|k| nodes[*k].z.is_some());
            l.sort_by_key(|k| nodes[*k].z);
            for (n, k) in l.into_iter().enumerate() {
                if nodes[k].to.what != What::Text {
                    nodes[k].item.infos.insert("layer".into(), json!(n + 1));
                }
            }
        }
        let any = |w: What| nodes.iter().any(|n| n.to.what == w);
        self.has = [any(What::Object), nodes.iter().any(|n| n.item.kind == "stak"), any(What::Embed), any(What::Title), any(What::Space), any(What::Text)];
        self.by = nodes.iter().enumerate().map(|(k, n)| (n.item.id.clone(), k)).collect();
        // Infos that somebody or a plugin gave them have columns too.
        let mut more: Vec<&String> = nodes.iter().flat_map(|n| n.item.infos.keys()).filter(|k| !self.list.infos.iter().any(|i| i.name == **k) && !matches!(k.as_str(), "shows" | "is" | "part")).collect();
        more.sort();
        more.dedup();
        let more: Vec<InfoKind> = more.into_iter().take(60).map(|k| InfoKind::text(k, &umodo_explore::explorer::pretty(k), "dot").unseen()).collect();
        self.list.infos.extend(more);
        self.list.set(nodes.iter().filter(|n| n.to.what != What::Text).map(|n| n.item.clone()).collect());
        (self.nodes, self.top) = (nodes, top);
        self.mark += 1;
        self.rows.clear();
    }

    /// The rows right under something, or the topmost ones: those of what is packed stand for it.
    fn under(&self, n: Option<usize>, on: &[bool]) -> Vec<(Vec<i64>, usize)> {
        fn go(t: &Things, l: &[usize], on: &[bool], key: &[i64], out: &mut Vec<(Vec<i64>, usize)>) {
            for k in l {
                let n = &t.nodes[*k];
                // The drawing of a space makes room for what is drawn, each at the height where it lies.
                if n.item.kind == "drawing" && on[DRAW] && n.to.path == Space::drawing(&n.to.root) {
                    go(t, &n.kids, on, key, out);
                    continue;
                }
                let key: Vec<i64> = key.iter().copied().chain([n.z.unwrap_or(i64::MAX)]).collect();
                if n.pack.is_some_and(|p| !on[p]) {
                    go(t, &n.kids, on, &key, out);
                } else {
                    out.push((key, *k));
                }
            }
        }
        let mut out = vec![];
        match n {
            None => go(self, &self.top, on, &[], &mut out),
            Some(n) if self.nodes[n].to.what == What::Space && !on[SPACES] => {}
            Some(n) => go(self, &self.nodes[n].kids, on, &[], &mut out),
        }
        out
    }

    fn tree(&self, ask: &Ask, on: &[bool], turned: &HashSet<String>, now: &Now) -> Vec<Branch> {
        struct Way<'a> {
            t: &'a Things,
            on: &'a [bool],
            turned: &'a HashSet<String>,
            now: &'a Now,
            fits: &'a dyn Fn(&Item, (&str, &str)) -> bool,
            searching: bool,
            words: &'a [String],
            by: &'a [String],
        }
        /// `hit`: the one above it is among what was looked for.
        fn go(w: &Way, n: Option<usize>, depth: usize, hit: bool, out: &mut Vec<Branch>) {
            let mut l = w.t.under(n, w.on);
            let layers = w.by.first().is_none_or(|s| s.split(' ').next() == Some("layer"));
            // In the order of the layers first: those that are the same otherwise stay in it.
            l.sort_by(|a, b| {
                let f = |k: usize| w.t.nodes[k].item.folder;
                let o = a.0.cmp(&b.0).then_with(|| umodo_formats::query::natural(&w.t.nodes[a.1].item.title.to_lowercase(), &w.t.nodes[b.1].item.title.to_lowercase()));
                f(b.1).cmp(&f(a.1)).then(if layers && w.by.first().is_some_and(|s| s.ends_with(" desc")) && !f(a.1) { o.reverse() } else { o })
            });
            if !layers {
                let mut m: Vec<usize> = l.iter().map(|x| x.1).collect();
                // How a text goes on is its order.
                m.sort_by_key(|k| w.t.nodes[*k].to.what == What::Text);
                let texts = m.iter().position(|k| w.t.nodes[*k].to.what == What::Text).unwrap_or(m.len());
                sort(&mut m[..texts], w.by, w.now, |k| &w.t.nodes[*k].item);
                l = m.into_iter().map(|k| (vec![], k)).collect();
            }
            let mut said = false;
            for (_, k) in l {
                let n = &w.t.nodes[k];
                if let Some(t) = &n.words {
                    // Without words to look for, how it begins is enough.
                    let plain = !w.searching || w.words.is_empty();
                    if plain && (said || !hit) || !plain && !(w.fits)(&n.item, (&t.0, &t.1)) {
                        continue;
                    }
                    said = true;
                    for (x, s) in pieces(&t.0, if plain { &[] } else { w.words }).unwrap_or_default().into_iter().enumerate() {
                        let mut i = n.item.clone();
                        i.id = format!("{}\u{1f}{x}", i.id);
                        i.title = s;
                        out.push(Branch { depth, item: i, open: None });
                    }
                    continue;
                }
                let hit = !w.searching || (w.fits)(&n.item, ("", ""));
                let has = !w.t.under(Some(k), w.on).is_empty();
                let open = has.then(|| w.searching || !w.turned.contains(&key_of(&n.item)));
                let at = out.len();
                out.push(Branch { depth, item: n.item.clone(), open });
                if open == Some(true) {
                    go(w, Some(k), depth + 1, hit, out);
                }
                if out.len() == at + 1 {
                    if !hit {
                        out.pop();
                    } else if w.searching {
                        out[at].open = None;
                    }
                }
            }
        }
        let fits = self.list.text_tester(ask, now);
        let words = Finder::new(&ask.find, now).words;
        let searching = !ask.find.trim().is_empty() || !ask.tags.is_empty() || !ask.kind.is_empty() || ask.wants.iter().any(|w| !w.1.is_nothing());
        let mut out = vec![];
        go(&Way { t: self, on, turned, now, fits: &fits, searching, words: &words, by: &ask.sort }, None, 0, !searching, &mut out);
        out
    }
}

/// The spaces right in one.
fn inside(s: &Space) -> Vec<PathBuf> {
    s.entries.iter().filter(|e| e.what == Sort::Space).map(|e| e.path.clone()).collect()
}

/// One tree for all the Overviews that are open.
#[derive(Clone)]
pub(super) struct All(pub Rc<RefCell<Things>>);

impl Source for All {
    fn kinds(&self) -> Vec<Kind> {
        self.0.borrow().list.kinds()
    }
    fn infos(&self, _: &str) -> Vec<InfoKind> {
        self.0.borrow().list.infos.clone()
    }
    fn mark(&self) -> u64 {
        self.0.borrow().mark
    }
    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        self.0.borrow_mut().list.find(&Ask { group: vec![], ..ask.clone() }, now)
    }
    fn trees(&self) -> Vec<Tree> {
        vec![]
    }
    fn below(&mut self, _: Tree, _: &str) -> Vec<Fold> {
        vec![]
    }
    fn values(&mut self, ask: &Ask, info: &str) -> Vec<(Value, usize)> {
        self.0.borrow_mut().list.values(ask, info)
    }
    fn get(&self, id: &str) -> Option<Item> {
        let t = self.0.borrow();
        t.by.get(id.split_once('\u{1f}').map_or(id, |x| x.0)).map(|n| Item { id: id.into(), ..t.nodes[*n].item.clone() })
    }
    fn twin(&self) -> Option<Box<dyn Source>> {
        Some(Box::new(self.clone()))
    }
    fn outline(&mut self, ask: &Ask, on: &[bool], turned: &HashSet<String>, now: &Now) -> Option<Rc<Vec<Branch>>> {
        let mut t = self.0.borrow_mut();
        let key: Asked = (ask.clone(), on.to_vec(), turned.clone(), t.mark, now.at / 86_400_000_000);
        if let Some(r) = t.rows.iter().find(|r| r.0 == key) {
            return Some(r.1.clone());
        }
        let l = Rc::new(t.tree(ask, on, turned, now));
        if t.rows.len() > 6 {
            t.rows.remove(0);
        }
        t.rows.push((key, l.clone()));
        Some(l)
    }
    fn packs(&self) -> Vec<Pack> {
        let t = self.0.borrow();
        // Until it has been read, nothing is known to be missing.
        let known = !t.more && t.made.is_some();
        PACKS.iter().enumerate().map(|(n, p)| Pack { name: p.0.into(), icon: p.1.into(), about: p.2.into(), open: n == STAKS, none: if t.has[n] || !known { String::new() } else { p.3.into() } }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use umodo_core::{Core, Home, sys::Nothing};

    /// A space with a bit of everything, in a folder of its own.
    fn trip(root: &Path) {
        let w = |p: &str, s: &str| {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        };
        w("_space/id.json", "{\"umodo\":\"id/1\",\"id\":\"tr1p00000001\"}\n");
        w("Trip/_.stak", concat!("{\"umodo\":\"stak/1\",\"title\":\"Trip\",\"tags\":[\"travel\"]}\n", "{\"text\":\"Three weeks, and the last ones for the river.\"}\n",
            "{\"box\":\"Costs\",\"id\":\"c0st\",\"level\":1,\"tags\":[\"money\"]}\n", "{\"text\":\"Mostly for hotels.\"}\n", "{\"title\":\"What was left\",\"level\":1}\n", "{\"text\":\"The rest was a hotel in Porto.\"}\n", "{\"embed\":\"Budget\",\"file\":\"budget.csv\"}\n",
            "{\"box\":\"Flights\",\"id\":\"fl1g\",\"level\":2}\n", "{\"text\":\"Three of them.\"}\n",
            "{\"box\":\"Photos\",\"id\":\"p2x9\",\"level\":1}\n", "{\"embed\":\"The notes\",\"file\":\"../Old/2019.md\"}\n"));
        w("Trip/budget.csv", "hotels,820\n");
        w("Packing.boxy", "{\"umodo\":\"boxy/1\",\"title\":\"Packing\",\"tags\":[\"list\"]}\n{\"title\":\"Papers\",\"level\":1}\n{\"text\":\"The address of the hotel.\"}\n");
        w("Old/2019.md", "# Two days\n\nBy the river.\n");
        w("Next/_space/id.json", "{\"umodo\":\"id/1\",\"id\":\"n3xt00000001\"}\n");
        w("Next/Madeira.boxy", "{\"umodo\":\"boxy/1\",\"title\":\"Madeira\"}\n{\"text\":\"In spring, for the flowers.\"}\n");
        w("_space/idex/_.draw", r##"{"umodo":"draw/1","space":{"on":"canvas"},"objects":[{"object":"ellipse","id":"a1b2","name":"the best part","named":true,"points":[[0,0],[100,40]]},{"object":"arrow","id":"k3f9","name":"arrow-2","points":[[400,60],[560,20]]}]}"##);
        w("_space/idex/_.ican", r#"{"umodo":"ican/1","things":[{"box":"Trip/_.stak","at":[0,0]},{"draws":["k3f9"]},{"box":"Packing.boxy","at":[500,0]},{"draws":["a1b2"],"in":"Trip/_.stak"}]}"#);
    }

    /// The rows as text: two spaces for each level.
    fn rows(t: &Things, find: &str, on: &[usize], closed: &[&str]) -> Vec<String> {
        let ask = Ask { find: find.into(), sort: vec!["layer".into()], ..Default::default() };
        let on: Vec<bool> = (0..PACKS.len()).map(|n| on.contains(&n)).collect();
        let turned = t.nodes.iter().filter(|n| closed.contains(&n.item.title.as_str())).map(|n| key_of(&n.item)).collect();
        t.tree(&ask, &on, &turned, &Now::here()).into_iter().map(|b| format!("{}{}", "  ".repeat(b.depth), b.item.title)).collect()
    }

    #[test]
    fn a_space_as_a_tree() {
        let dir = std::env::temp_dir().join(format!("umodo-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Core::open(Home::open(dir.join("umodo")).unwrap(), Arc::new(Nothing), vec![]).share();
        let root = dir.join("Portugal");
        trip(&root);
        let mut s = Space::open(&root).unwrap();
        s.look(true);
        let mut t = Things::new(&root);
        let read = |t: &mut Things, s: &Space, live: &HashMap<PathBuf, Shared>| for _ in 0..400 {
            t.look(s, live, false);
            if !t.more && !t.later {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        read(&mut t, &s, &HashMap::new());
        // Folders first, then what lies on top of the canvas. A folder with a page is one thing.
        assert_eq!(rows(&t, "", &[], &[]), ["Old", "  2019.md", "Drawdoos", "Packing", "Trip", "Next"]);
        assert_eq!(rows(&t, "", &[STAKS], &["Old", "Photos"]), ["Old", "Drawdoos", "Packing", "Trip", "  Costs", "    Flights", "  Photos", "Next"]);
        // What is drawn is under what it is attached to, instead of the drawing. The others are where they lie on the canvas.
        assert_eq!(rows(&t, "", &[DRAW], &["Old"]), ["Old", "Packing", "arrow-2", "Trip", "  the best part", "Next"]);
        // What belongs to something that is packed is under the next one that shows.
        assert_eq!(rows(&t, "", &[TITLES], &["Old"]), ["Old", "Drawdoos", "Packing", "  Papers", "Trip", "  What was left", "  Two days", "Next"]);
        assert_eq!(rows(&t, "", &[STAKS, TITLES, BOXES, SPACES], &[]), [
            "Old", "  2019.md", "    Two days", "Drawdoos", "Packing", "  Papers", "Trip", "  Costs", "    What was left", "    Budget", "    Flights", "  Photos", "    The notes", "      Two days", "Next", "  Madeira",
        ]);
        // Texts only show when they are open: how each begins, or the places with what is looked for.
        assert_eq!(rows(&t, "hotel", &[STAKS], &[]), Vec::<String>::new());
        assert_eq!(rows(&t, "hotel", &[STAKS, CONTENT], &[]), ["Packing", "  The address of the hotel.", "Trip", "  Costs", "    Mostly for hotels.", "    The rest was a hotel in Porto."]);
        assert_eq!(rows(&t, "", &[CONTENT], &["Old"]), ["Old", "Drawdoos", "Packing", "  The address of the hotel.", "Trip", "  Three weeks, and the last ones for the river.", "Next"]);
        assert_eq!(rows(&t, "flowers", &[CONTENT], &[]), Vec::<String>::new());
        assert_eq!(rows(&t, "flowers", &[CONTENT, SPACES], &[]), ["Next", "  Madeira", "    In spring, for the flowers."]);
        // Names and tags count, but not the names of the folders that something is in.
        assert_eq!(rows(&t, "fli", &[STAKS], &[]), ["Trip", "  Costs", "    Flights"]);
        assert_eq!(rows(&t, "#money", &[STAKS], &[]), ["Trip", "  Costs", "    Flights"].map(|s| s.to_string())[..2].to_vec());
        assert_eq!(rows(&t, "old", &[], &[]), ["Old"]);
        // Where each of them is.
        let id = t.id_of(&root.join("Trip/_.stak"), Some("fl1g")).unwrap();
        assert_eq!(t.to(&id).map(|t| (t.what, t.id.clone())), Some((What::Box, Some("fl1g".into()))));
        assert_eq!(t.to(&t.id_of(&root.join("Next"), None).unwrap()).unwrap().what, What::Space);
        assert_eq!(t.has, [true; 6]);
        // A page that is open is as it is there, before it is written down.
        let mut docs = boxcore::space::Docs::default();
        let page = docs.get(&root.join("Packing.boxy")).unwrap();
        let key = page.borrow().doc.page.blocks[0].key;
        page.borrow_mut().doc.page.set(key, "Title", boxcore::page::Sel::from(boxcore::page::Spot::new(key, 0)), |b| b.text = "What to take".into());
        let live = HashMap::from([(root.join("Packing.boxy"), page)]);
        std::thread::sleep(std::time::Duration::from_millis(1050));
        read(&mut t, &s, &live);
        assert!(t.nodes.iter().any(|n| n.item.kind == "box" && n.to.path.ends_with("Packing.boxy")), "{:?}", rows(&t, "", &[], &[]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pieces_of_texts() {
        let none: [String; 0] = [];
        let long = "One two three four five six seven eight nine ten ".repeat(8);
        let l = pieces(&long, &none).unwrap();
        assert!(l.len() == 1 && l[0].ends_with('…') && l[0].chars().count() <= 151, "{l:?}");
        assert_eq!(pieces("Short.", &none).unwrap(), ["Short."]);
        let s = format!("{long}The Müller house. {long}");
        let l = pieces(&s, &["muller".to_string()]).unwrap();
        assert!(l.len() == 1 && l[0].contains("The Müller house.") && l[0].starts_with('…') && l[0].ends_with('…'), "{l:?}");
        assert!(pieces(&s, &["nowhere".to_string()]).is_none());
        // What is close together is one piece.
        assert_eq!(pieces("a hotel, and another hotel", &["hotel".to_string()]).unwrap().len(), 1);
        assert!(pieces(&long, &["one".to_string()]).unwrap().len() > 2);
    }
}
