//! A canvas: the boxes of a space, spread out, with the wires between them. Texts are edited where they lie. What is moved,
//! wired or deleted here is moved, wired and deleted on disk (see [`crate::space`]).

use crate::draw;
use crate::edit::{Editor, Lend, Out};
use crate::file::{Doc, Form, name_of};
use crate::page::{Block, Boxed, Do, Kind, Page, Sel, Spot};
use crate::slide::{self, Pose, Shapes};
use crate::space::{Docs, Entry, Place, Shared, Sort, Space};
use egui::epaint::{CubicBezierShape, RectShape};
use egui::{Color32, CursorIcon, FontId, Id, Key, Painter, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use metalcore::theme::{Theme, mix, th};
use metalcore::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::cell::RefCell;
use umodo_formats::address::Address;
use umodo_formats::types::canvas::{Arrow, Canvas, Grows, LineType, Thing};
use umodo_formats::types::metal::Fold;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    /// Text and whatever else a page holds.
    #[default]
    Box,
    /// A file that isn't a page.
    File,
    Space,
    /// Parts of apps, without a file.
    Ui,
    Frame,
    /// The screen, with what was drawn over it.
    Screen,
    Other,
}

/// Something on the canvas, where it was in the last picture.
#[derive(Clone, Debug)]
pub struct Item {
    /// Its name while it is open: no two have the same.
    pub name: String,
    /// What wires call it.
    pub wire: String,
    pub what: What,
    /// Its file as the canvas says it, and its number in there.
    pub file: String,
    pub id: Option<String>,
    pub path: PathBuf,
    pub title: String,
    sheet: usize,
    nth: usize,
    /// The key of its line in the page.
    pub key: u64,
    pub parent: Option<usize>,
    /// How many are under it.
    pub under: usize,
    pub number: String,
    pub r: Rect,
    pub placed: bool,
    pub locked: bool,
    /// Its height, if it was set.
    fixed: f32,
    grows: Option<Grows>,
    pub tint: Option<f32>,
    /// Only its title shows.
    pub folded: bool,
    order: usize,
    /// It isn't in a file yet.
    new: bool,
}

impl Item {
    /// Other things lie in it, and a click between them isn't one on it.
    pub fn is_around(&self) -> bool {
        matches!(self.what, What::Frame | What::Screen)
    }
    /// Its height was set, so it isn't as high as what is in it.
    pub fn is_fixed(&self) -> bool {
        self.fixed > 0.0
    }
}

impl Default for Item {
    fn default() -> Self {
        Item {
            name: String::new(), wire: String::new(), what: What::Box, file: String::new(), id: None, path: PathBuf::new(), title: String::new(), sheet: usize::MAX, nth: 0, key: 0, parent: None, under: 0, number: String::new(), r: Rect::ZERO,
            placed: false, locked: false, fixed: 0.0, grows: None, tint: None, folded: false, order: 0, new: false,
        }
    }
}

/// What the canvas can't do itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    Text(String, Out),
    Open(String),
    Dive(String),
    /// To the page that it is on.
    Slide(Option<String>),
    /// A click with the right mouse button, on a box or on the canvas.
    Menu(Option<String>, Pos2),
    Enter(PathBuf),
    /// A box that is only there for now.
    Guest(String, crate::guest::Asked),
    /// A wire from one to the other, and at least one of them is only there for now.
    Wire(String, String),
    /// Something can't be done: why.
    No(String),
    Changed,
    /// A drawdoo of the screen is to be drawn on over the screen itself.
    Free(PathBuf),
}

/// What dragging from a box makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wires {
    #[default]
    Tree,
    Link,
    Plain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Box,
    Wire,
    Frame,
}

#[derive(Default)]
enum Act {
    #[default]
    None,
    Pan,
    /// Everything that the rectangle touches.
    Lasso(Pos2, Vec<String>),
    /// Where the mouse was, and what moves from where.
    Move(Pos2, Vec<(String, Rect)>),
    Size(String, Rect, [i8; 2]),
    Wire(String),
    Cut(Vec<Pos2>),
    New(Pos2, Tool),
}

/// A page of the space, with its own caret.
struct Sheet {
    /// Its file, as the canvas says it. Empty while it has none.
    name: String,
    path: PathBuf,
    page: Option<Shared>,
    wrong: Option<String>,
    edit: Editor,
    boxes: (u64, Vec<Boxed>),
    high: HashMap<u64, (u64, u32, f32)>,
    /// Which boxes link to which files.
    links: (u64, Vec<(u64, PathBuf, Option<String>)>),
    steps: usize,
    id: u64,
    /// Where a box lies that has no file yet.
    new: Option<Rect>,
}

enum Which {
    Space,
    Page(Weak<RefCell<crate::space::Live>>),
    /// What was done at once is taken back at once.
    Many(Vec<Which>),
}

pub struct CanvasView {
    /// The place in the middle, and how much larger than life all is.
    pub middle: Pos2,
    pub zoom: f32,
    pub selected: Vec<String>,
    pub active: Option<String>,
    /// The wire that was clicked: its id, or of an hwire the name of the box at its end.
    pub wire: Option<Picked>,
    /// Two boxes that get a wire as soon as both are there.
    pub ties: Option<(String, String)>,
    pub tool: Tool,
    pub kind: Wires,
    pub trees: bool,
    pub links: bool,
    pub flows: bool,
    pub plain: bool,
    pub numbers: bool,
    pub snap: bool,
    pub only_read: bool,
    /// Below this scale, boxes turn into their icon and name.
    pub far: f32,
    pub items: Vec<Item>,
    /// Branches that are folded away.
    pub shut: HashSet<String>,
    pub room: Rect,
    sheets: Vec<Sheet>,
    act: Act,
    goal: Option<(Pos2, f32)>,
    fit: Option<bool>,
    /// Who scrolls inside.
    pub inside: Option<String>,
    scroll: HashMap<String, f32>,
    log: Vec<Which>,
    back: Vec<Which>,
    steps: usize,
    next: u64,
    seen: HashSet<String>,
    over: Option<String>,
    /// Bullets and edges of the box that is active.
    pub tiler: crate::tile::Tiler,
    /// Boxes that aren't part of the canvas.
    pub guests: Vec<crate::guest::Guest>,
    /// The frame that gets another name: which one, how it is called now, and whether that has only begun.
    naming: Option<(String, String, bool)>,
    /// The line on the screen that wires were cut along just now, for those that aren't the canvas's own.
    pub cut: Vec<Pos2>,
    /// Which shapes belong to which item.
    drawn: HashMap<usize, Shapes>,
    /// What is drawn on now: a screen, by its name, or the canvas itself: "".
    pub drawing: Option<String>,
    /// A drawdoo of the screen that is to be drawn on here, and how large that screen is.
    pub comes: Option<(String, Vec2)>,
    /// What fills the window, also when that gets another size, until somebody looks elsewhere.
    holds: Option<String>,
    /// The screen that was drawn on in the last picture.
    drew: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Picked {
    Tree(String),
    Line(usize),
}

impl Default for CanvasView {
    fn default() -> Self {
        CanvasView {
            middle: Pos2::ZERO, zoom: 1.0, selected: vec![], active: None, wire: None, ties: None, tool: Tool::Select, kind: Wires::Tree, trees: true, links: true, flows: true, plain: true, numbers: true, snap: false, only_read: false, far: 0.3,
            items: vec![], shut: HashSet::new(), room: Rect::ZERO, sheets: vec![], act: Act::None, goal: None, fit: Some(true), inside: None, scroll: HashMap::new(), log: vec![], back: vec![], steps: 0, next: 1, seen: HashSet::new(), over: None, tiler: Default::default(), guests: vec![], naming: None, cut: vec![], drawn: HashMap::new(), drawing: None, comes: None, holds: None, drew: None,
        }
    }
}

const PAD: f32 = 12.0;
const BESIDE: f32 = 70.0;
const BELOW: f32 = 24.0;
/// As high as a note or a code gets by itself. More of it is scrolled.
const MOST: f32 = 420.0;

fn grid(c: &Canvas) -> f32 {
    c.grid.map_or(24.0, |g| g as f32).max(4.0)
}

impl CanvasView {
    pub fn to_screen(&self, p: Pos2) -> Pos2 {
        self.room.center() + (p - self.middle) * self.zoom
    }
    pub fn to_canvas(&self, p: Pos2) -> Pos2 {
        self.middle + (p - self.room.center()) / self.zoom
    }
    pub fn on_screen(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(r.min), self.to_screen(r.max))
    }

    pub fn item(&self, name: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.name == name)
    }

    /// The page of a box, and which line in it the box is.
    pub fn place(&self, name: &str) -> Option<Place> {
        let i = self.item(name).filter(|i| matches!(i.what, What::Box | What::File))?;
        Some(Place { page: self.sheets.get(i.sheet)?.page.clone()?, key: i.key })
    }

    /// All pages here, with their carets.
    pub fn sheets(&mut self) -> impl Iterator<Item = (&str, &Shared, &mut Editor)> {
        self.sheets.iter_mut().filter_map(|s| Some((s.name.as_str(), s.page.as_ref()?, &mut s.edit)))
    }

    /// The item of a box in a page.
    pub fn item_of(&self, page: &Shared, key: u64) -> Option<&Item> {
        let n = self.sheets.iter().position(|s| s.page.as_ref().is_some_and(|p| Rc::ptr_eq(p, page)))?;
        self.items.iter().find(|i| i.sheet == n && i.key == key)
    }

    /// Where a box of a page lies, by the key of its line, or else the one that it is folded away into.
    pub fn shown(&self, key: u64) -> Option<&Item> {
        let mut n = self.items.iter().position(|i| i.key == key && matches!(i.what, What::Box | What::File))?;
        while self.is_hidden(n) {
            n = self.items[n].parent?;
        }
        self.items.get(n)
    }

    /// Whether the mouse draws, moves or wires something on the canvas right now.
    pub fn is_busy(&self) -> bool {
        !matches!(self.act, Act::None)
    }

    pub fn text_has_focus(&self) -> bool {
        self.sheets.iter().any(|s| s.edit.focus)
    }

    /// The editor that has the caret, or the one of the active box.
    pub fn editor(&mut self) -> Option<(&mut Editor, Shared)> {
        let n = self.sheets.iter().position(|s| s.edit.focus).or_else(|| self.active.as_ref().and_then(|a| self.items.iter().find(|i| i.name == *a)).filter(|i| i.what == What::Box).map(|i| i.sheet))?;
        let s = &mut self.sheets[n];
        let p = s.page.clone()?;
        Some((&mut s.edit, p))
    }

    /// Those that a command is about: what is selected, or the active one.
    pub fn chosen(&self) -> Vec<String> {
        if self.selected.is_empty() { self.active.iter().cloned().collect() } else { self.selected.clone() }
    }

    /// Goes somewhere, gently.
    pub fn go(&mut self, to: Pos2, zoom: f32) {
        self.holds = None;
        self.goal = Some((to, zoom.clamp(0.04, 4.0)));
    }

    /// Goes closer to where something is written, if it couldn't be read from here.
    fn near(&mut self, r: Rect) {
        if self.zoom < self.far.max(0.45) {
            self.go(r.center(), (self.room.height() * 0.9 / r.height().max(1.0)).clamp(0.5, 1.0));
        }
    }

    /// Moves the canvas no more than it takes to have a part of it in sight.
    fn bring(&mut self, r: Rect) {
        let (r, room) = (self.on_screen(r), self.room.shrink(24.0));
        let by = |a: f32, b: f32, from: f32, to: f32| if a < from { a - from } else if b > to { (b - to).min(a - from) } else { 0.0 };
        let d = vec2(by(r.min.x, r.max.x, room.min.x, room.max.x), by(r.min.y, r.max.y, room.min.y, room.max.y));
        if d != Vec2::ZERO {
            self.go(self.middle + d / self.zoom, self.zoom);
        }
    }

    pub fn show_item(&mut self, name: &str) {
        if let Some(r) = self.item(name).map(|i| i.r) {
            let z = if self.zoom < 0.6 { 1.0 } else { self.zoom };
            self.go(r.center(), z.min(self.room.height() * 0.9 / r.height().max(1.0)).max(0.5));
            self.pick(name);
        }
    }

    pub fn pick(&mut self, name: &str) {
        self.active = Some(name.into());
        self.selected = vec![name.into()];
        self.wire = None;
    }

    /// All of it in sight, or what is selected.
    pub fn fit(&mut self) {
        let of: Vec<Rect> = self.items.iter().filter(|i| self.selected.contains(&i.name)).map(|i| i.r).collect();
        let l = if of.is_empty() { self.items.iter().map(|i| i.r).collect() } else { of };
        let Some(b) = l.into_iter().reduce(|a, b| a.union(b)) else { return };
        let z = (self.room.width() / (b.width() + 80.0)).min(self.room.height() / (b.height() + 80.0));
        self.go(b.center(), z.min(1.0));
    }

    // ---- What there is.

    /// Pages for all files, and none for those that are gone.
    fn sync(&mut self, space: &mut Space, docs: &mut Docs) {
        // A page that has got its file, or another name for it.
        for s in &mut self.sheets {
            let Some(p) = s.page.clone() else { continue };
            let Ok(l) = p.try_borrow() else { continue };
            if l.doc.dead {
                s.page = None;
                s.name = "\u{0}".into();
                continue;
            }
            let Some(at) = &l.doc.path else { continue };
            if *at == s.path {
                continue;
            }
            let now = space.called(at);
            if let Some(r) = s.new.take() {
                space.quietly(|c| Space::place(c, &now, None, |t| {
                    t.at = Some([r.min.x.round() as f64, r.min.y.round() as f64]);
                    t.size = Some([r.width().round() as f64, 0.0]);
                    t.placed = true;
                }));
            } else {
                space.renamed(&s.name.clone(), &now);
            }
            let swap = |l: &mut Vec<String>| l.iter_mut().for_each(|n| if let Some(rest) = n.strip_prefix(s.name.as_str()).filter(|r| r.is_empty() || r.starts_with('#')) { *n = format!("{now}{rest}") });
            swap(&mut self.selected);
            let mut a: Vec<String> = self.active.take().into_iter().collect();
            swap(&mut a);
            self.active = a.pop();
            (s.name, s.path) = (now, at.clone());
            space.look(true);
        }
        // What was drawn over the screen lies around its frame, and isn't a box besides.
        let drawn: HashSet<String> = space.canvas().things.good().filter_map(|t| t.screen.clone()).collect();
        let there = |s: &Sheet| s.new.is_some() || space.entries.iter().any(|e| e.name == s.name) && !drawn.contains(&s.name);
        self.sheets.retain(there);
        // An empty box that nobody writes in goes away again.
        self.sheets.retain(|s| s.new.is_none() || s.edit.focus || s.steps == usize::MAX || s.page.as_ref().is_some_and(|p| !p.borrow().doc.page.is_empty()));
        for e in space.entries.iter().filter(|e| e.what == Sort::Page && !drawn.contains(&e.name)) {
            if !self.sheets.iter().any(|s| s.name == e.name) {
                self.sheets.push(sheet(e, self.next));
                self.next += 1;
            }
        }
        let start = std::time::Instant::now();
        for s in self.sheets.iter_mut().filter(|s| s.page.is_none() && s.wrong.is_none()) {
            match docs.get(&s.path) {
                Ok(p) => { s.steps = p.borrow().doc.page.steps(); s.page = Some(p) }
                Err(e) => s.wrong = Some(e),
            }
            // The rest comes with the next pictures.
            if start.elapsed().as_millis() > 60 {
                break;
            }
        }
        for s in &mut self.sheets {
            if let Some(p) = &s.page {
                let l = p.borrow();
                let v = l.doc.page.version;
                if s.boxes.0 != v || s.boxes.1.is_empty() {
                    s.boxes = (v, l.doc.page.boxes());
                }
                if s.links.0 != v {
                    s.links = (v, links(&l.doc, &space.entries));
                }
            }
        }
    }

    /// Everything on the canvas, with the size that it has, but not yet with its place.
    fn list(&mut self, ui: &mut Ui, space: &Space, lend: &mut dyn Lend) {
        self.items.clear();
        let c = space.canvas();
        let order: HashMap<(&str, Option<&str>), (usize, &Thing)> = c.things.each().filter_map(|(n, t)| Some(((t.r#box.as_deref()?, t.id.as_deref()), (n, t)))).collect();
        let put = |i: &mut Item, t: &Thing| {
            if let Some([x, y]) = t.at {
                i.r.min = pos2(x as f32, y as f32);
                i.placed = t.placed;
            }
            if let Some([w, h]) = t.size {
                i.r.max.x = if w > 0.0 { w as f32 } else { i.r.max.x };
                i.fixed = h as f32;
            }
            i.locked = t.locked;
            i.tint = t.tint.map(|h| h as f32);
            i.folded = t.fold == Some(Fold::Closed);
            i.grows = t.grows;
        };
        for (n, t) in c.things.each().filter(|t| t.1.r#box.is_none()) {
            let id = t.id.clone().unwrap_or_else(|| format!("thing {n}"));
            let mut i = Item { name: id.clone(), wire: id.clone(), id: Some(id), title: t.title.clone().or(t.frame.clone()).or_else(|| t.ui.as_ref().map(shows)).unwrap_or_default(), order: n + 1, ..Default::default() };
            i.what = if t.frame.is_some() { What::Frame } else if t.screen.is_some() { What::Screen } else if t.ui.is_some() { What::Ui } else { What::Other };
            if !t.draws.is_empty() {
                continue;
            }
            if let Some(f) = &t.screen {
                i.path = space.root.join(f);
                i.title = t.title.clone().unwrap_or_else(|| name_of(&i.path));
            }
            i.r = Rect::from_min_size(pos2(f32::NAN, 0.0), vec2(if i.what == What::Ui { 420.0 } else { 300.0 }, 0.0));
            put(&mut i, t);
            let w = i.r.max.x;
            let at = if i.r.min.x.is_nan() { Pos2::ZERO } else { i.r.min };
            let h = if i.fixed > 0.0 { i.fixed } else if i.what == What::Ui { 300.0 } else { 200.0 };
            i.r = Rect::from_min_size(at, vec2(w, h));
            i.placed = true;
            self.items.push(i);
        }
        for e in space.entries.iter().filter(|e| e.what == Sort::Space) {
            let mut i = Item { name: e.name.clone(), wire: e.name.clone(), file: e.name.clone(), path: e.path.clone(), title: name_of(&e.path), what: What::Space, order: usize::MAX, r: Rect::from_min_max(pos2(f32::NAN, 0.0), pos2(150.0, 0.0)), ..Default::default() };
            if let Some((n, t)) = order.get(&(e.name.as_str(), None)) {
                put(&mut i, t);
                i.order = n + 1;
            }
            i.r = Rect { min: i.r.min, max: pos2(i.r.max.x, 116.0) };
            self.items.push(i);
        }
        let start = std::time::Instant::now();
        let all = space.pages();
        for (n, s) in self.sheets.iter_mut().enumerate() {
            let first = self.items.len();
            let Some(page) = s.page.clone() else {
                // Not read yet, or it can't be.
                let mut i = Item { name: s.name.clone(), wire: s.name.clone(), file: s.name.clone(), path: s.path.clone(), title: name_of(&s.path), what: What::Other, sheet: n, r: Rect::from_min_max(pos2(f32::NAN, 0.0), pos2(230.0, 60.0)), order: usize::MAX, ..Default::default() };
                if let Some((o, t)) = order.get(&(s.name.as_str(), None)) {
                    put(&mut i, t);
                    i.order = o + 1;
                }
                self.items.push(i);
                continue;
            };
            let l = page.borrow();
            let doc = &l.doc;
            let base = order.get(&(s.name.as_str(), None)).map_or(usize::MAX, |o| o.0 + 1);
            let fonts = crate::pageview::worn(&doc.page.head, &all).fonts;
            if s.edit.wear(fonts.map(|f| fonts::faces(ui.ctx(), &f)).unwrap_or_default()) {
                s.high.clear();
            }
            // What can be run looks the same once something was set for it.
            let form = if doc.around().is_some() && { lend.from(doc.folder()); lend.ends(&doc.page.blocks[1]) } { Form::Shown } else { doc.form };
            for (k, b) in s.boxes.1.iter().enumerate() {
                let x = &doc.page.blocks[b.own.start];
                let id = if k == 0 { None } else { x.line.id.clone() };
                let mut i = Item {
                    name: match &id { Some(id) => format!("{}#{id}", s.name), None if s.new.is_some() => format!("new {}", s.id), None => s.name.clone() },
                    wire: id.clone().unwrap_or(s.name.clone()),
                    file: s.name.clone(),
                    id,
                    path: s.path.clone(),
                    title: x.text.text().into(),
                    what: if form == Form::Shown { What::File } else { What::Box },
                    sheet: n,
                    nth: k,
                    key: b.key,
                    parent: b.parent.map(|p| first + p),
                    number: b.number.iter().map(usize::to_string).collect::<Vec<_>>().join("."),
                    under: s.boxes.1[k + 1..].iter().take_while(|o| o.own.start < b.end).count(),
                    order: base,
                    new: s.new.is_some(),
                    ..Default::default()
                };
                let own = &doc.page.blocks[b.own.start + 1..b.own.end];
                let wide = match own {
                    [e] if e.kind == Kind::Embed => { lend.from(doc.folder()); lend.wide(e) }
                    _ if matches!(doc.form, Form::Markdown | Form::Code) => 360.0,
                    l if l.iter().any(|b| matches!(b.kind, Kind::Table | Kind::Embed | Kind::Panes)) => 380.0,
                    _ => 280.0,
                };
                i.r = Rect::from_min_max(pos2(f32::NAN, 0.0), pos2(wide, 0.0));
                let line = &x.line;
                i.tint = line.tint.map(|h| h as f32);
                if let Some(r) = s.new {
                    i.r = Rect::from_min_max(r.min, pos2(r.width(), 0.0));
                    i.placed = true;
                } else if let Some((o, t)) = order.get(&(s.name.as_str(), i.id.clone().as_deref())) {
                    let tint = i.tint;
                    put(&mut i, t);
                    i.tint = i.tint.or(tint);
                    i.order = i.order.min(o + 1);
                }
                let w = i.r.max.x;
                // Measured again only if something in it has changed. Not all of them at once.
                let known = s.high.get(&b.key).copied();
                let marks = own.iter().filter(|b| matches!(b.kind, Kind::Embed | Kind::Metal)).fold(0u64, |n, b| { lend.from(doc.folder()); n.wrapping_mul(31).wrapping_add(lend.mark(b)) });
                let key = (doc.page.version ^ marks.rotate_left(32), w.to_bits());
                let h = match known {
                    Some(k) if (k.0, k.1) == key => k.2,
                    Some(k) if start.elapsed().as_millis() > 40 => {
                        ui.ctx().request_repaint();
                        k.2
                    }
                    _ => {
                        lend.from(doc.folder());
                        let h = measure(ui, &mut s.edit, &doc.page, b, w, form, lend);
                        s.high.insert(b.key, (key.0, key.1, h));
                        h
                    }
                };
                let most = if matches!(doc.form, Form::Markdown | Form::Code) { MOST } else { 2000.0 };
                let h = if i.folded { title_height(ui, &s.edit, &doc.page, b, w) } else if i.fixed > 0.0 && i.what != What::File { i.fixed } else { h.min(most) };
                i.r.max.y = h;
                self.items.push(i);
            }
            if s.boxes.1.len() > 40 && self.seen.insert(s.name.clone()) {
                // A large one opens folded to its top level.
                for i in first + 1..self.items.len() {
                    if self.items[i].parent == Some(first) && self.items[i].under > 0 {
                        self.shut.insert(self.items[i].name.clone());
                    }
                }
            }
        }
    }

    /// Gives everything its place that has none: branches grow to the right of their box, or in a line, and all else goes
    /// below what is there.
    fn lay(&mut self, space: &mut Space) {
        let n = self.items.len();
        let mut kids: Vec<Vec<usize>> = vec![vec![]; n];
        for i in 0..n {
            if let Some(p) = self.items[i].parent {
                kids[p].push(i);
            }
        }
        // So far, r.max is only a size.
        let size: Vec<Vec2> = self.items.iter().map(|i| if i.r.min.x.is_nan() || matches!(i.what, What::Box | What::File | What::Space) || i.what == What::Other && !i.file.is_empty() { vec2(i.r.max.x, i.r.max.y) } else { i.r.size() }).collect();
        let shut: Vec<bool> = self.items.iter().map(|i| self.shut.contains(&i.name)).collect();
        struct Tree<'a> {
            kids: &'a [Vec<usize>],
            size: &'a [Vec2],
            free: Vec<bool>,
            shut: &'a [bool],
        }
        impl Tree<'_> {
            fn all(&self, i: usize) -> Vec<usize> {
                if self.shut[i] { vec![] } else { self.kids[i].iter().copied().filter(|k| self.free[*k]).collect() }
            }
            /// How much room a branch takes.
            fn span(&self, i: usize, line: bool) -> Vec2 {
                let s = self.size[i];
                let l: Vec<Vec2> = self.all(i).into_iter().map(|k| self.span(k, line)).collect();
                if l.is_empty() {
                    return s;
                }
                if line {
                    return vec2(s.x.max(30.0 + l.iter().map(|k| k.x).fold(0.0, f32::max)), s.y + l.iter().map(|k| k.y + BELOW).sum::<f32>());
                }
                vec2(s.x + BESIDE + l.iter().map(|k| k.x).fold(0.0, f32::max), s.y.max(l.iter().map(|k| k.y).sum::<f32>() + BELOW * (l.len() - 1) as f32))
            }
        }
        let tree = Tree { kids: &kids, size: &size, free: self.items.iter().map(|i| i.r.min.x.is_nan()).collect(), shut: &shut };
        let mut at: Vec<Option<Pos2>> = self.items.iter().map(|i| (!i.r.min.x.is_nan()).then_some(i.r.min)).collect();
        fn put(t: &Tree, i: usize, at: &mut Vec<Option<Pos2>>, line: bool, top: bool) {
            let p = at[i].unwrap();
            let s = t.size[i];
            let l = t.all(i);
            if line && top {
                // One after the other to the right, and what is under each below it.
                let mut x = p.x + s.x + BESIDE;
                for k in l {
                    at[k] = Some(pos2(x, p.y));
                    x += t.span(k, true).x + BESIDE * 0.7;
                }
            } else if line {
                let mut y = p.y + s.y + BELOW;
                for k in l {
                    at[k] = Some(pos2(p.x + 30.0, y));
                    y += t.span(k, true).y + BELOW;
                }
            } else {
                let mut y = p.y;
                for k in l {
                    at[k] = Some(pos2(p.x + s.x + BESIDE, y));
                    y += t.span(k, false).y + BELOW;
                }
            }
            for k in t.kids[i].clone() {
                // A branch that is folded away waits in its box.
                if at[k].is_none() {
                    at[k] = Some(p);
                }
                put(t, k, at, line, false);
            }
        }
        // The first ones of all trees, where nothing says it yet.
        let new: Vec<usize> = (0..n).filter(|i| self.items[*i].parent.is_none() && at[*i].is_none()).collect();
        if !new.is_empty() {
            let line = |i: usize| self.items[i].grows == Some(Grows::Line);
            let spans: Vec<Vec2> = new.iter().map(|i| if line(*i) { let l: Vec<Vec2> = tree.all(*i).into_iter().map(|k| tree.span(k, true)).collect(); vec2(size[*i].x + l.iter().map(|k| k.x + BESIDE).sum::<f32>(), size[*i].y.max(l.iter().map(|k| k.y).fold(0.0, f32::max))) } else { tree.span(*i, false) }).collect();
            let there = (0..n).filter(|i| at[*i].is_some()).map(|i| Rect::from_min_size(at[i].unwrap(), size[i])).reduce(|a, b| a.union(b));
            let area: f32 = spans.iter().map(|s| (s.x + 60.0) * (s.y + 60.0)).sum();
            let room = there.map_or(0.0, |r| r.width()).max((area * 1.8).sqrt()).max(1200.0);
            let from = there.map_or(pos2(0.0, 0.0), |r| pos2(r.min.x, r.max.y + 90.0));
            let (mut x, mut y, mut high) = (from.x, from.y, 0.0f32);
            for (i, s) in new.iter().zip(&spans) {
                if x > from.x && x + s.x > from.x + room {
                    (x, y, high) = (from.x, y + high + 60.0, 0.0);
                }
                at[*i] = Some(pos2(x, y));
                x += s.x + 60.0;
                high = high.max(s.y);
            }
            // They stay there from now on, even if others come.
            if self.sheets.iter().all(|s| s.page.is_some() || s.wrong.is_some()) {
                let l: Vec<(String, Pos2)> = new.iter().filter(|i| !self.items[**i].new).map(|i| (self.items[*i].file.clone(), at[*i].unwrap())).collect();
                space.quietly(|c| l.iter().for_each(|(f, p)| Space::place(c, f, None, |t| t.at = Some([p.x.round() as f64, p.y.round() as f64]))));
            }
        }
        for i in 0..n {
            if self.items[i].parent.is_none() {
                put(&tree, i, &mut at, self.items[i].grows == Some(Grows::Line), true);
            }
        }
        for i in 0..n {
            self.items[i].r = Rect::from_min_size(at[i].unwrap_or_default(), size[i]);
        }
    }

    /// Whether it waits in a branch that is folded away.
    fn is_hidden(&self, i: usize) -> bool {
        let mut p = self.items[i].parent;
        while let Some(x) = p {
            if self.shut.contains(&self.items[x].name) {
                return true;
            }
            p = self.items[x].parent;
        }
        false
    }

    // ---- The picture.

    pub fn show(&mut self, ui: &mut Ui, id: Id, space: &mut Space, docs: &mut Docs, lend: &mut dyn Lend) -> Vec<Did> {
        let t = th(ui);
        let mut did = vec![];
        let room = ui.available_rect_before_wrap();
        // What is in sight stays where it is when a panel opens beside it.
        if self.room.is_positive() && self.fit.is_none() && room != self.room {
            self.middle += (room.center() - self.room.center()) / self.zoom;
        }
        self.room = room;
        let clip = ui.clip_rect().intersect(self.room);
        ui.set_clip_rect(clip);
        ui.allocate_rect(self.room, Sense::hover());
        space.look(false);
        self.sync(space, docs);
        self.drawn.clear();
        // Letters go in before anything is drawn.
        for s in self.sheets.iter_mut() {
            s.edit.small = true;
            s.edit.only_read = self.only_read;
            s.edit.still = self.tiler.hand.bullets;
            if let Some(p) = &s.page {
                let mut l = p.borrow_mut();
                let v = l.doc.page.version;
                s.edit.keys(ui, &mut l.doc.page);
                if l.doc.page.version != v {
                    did.push(Did::Changed);
                    s.boxes = (l.doc.page.version, l.doc.page.boxes());
                }
                if s.edit.focus && s.edit.sel.to.block == l.doc.page.blocks[0].key {
                    l.busy = true;
                }
            }
            s.edit.begin();
        }
        self.list(ui, space, lend);
        self.lay(space);
        if let Some((a, b)) = self.ties.take()
            && let (Some(a), Some(b)) = (self.item(&a).cloned(), self.item(&b).cloned())
        {
            did.push(match self.tie(space, docs, &a, &b) { Ok(()) => Did::Changed, Err(e) => Did::No(e) });
        }
        if self.fit.is_some() && self.items.iter().any(|i| i.r.is_finite()) && self.room.width() > 10.0 {
            // The first look: all of it, or what the file says.
            self.fit = None;
            match space.canvas().view {
                Some([x, y, z]) if z > 0.0 => (self.middle, self.zoom) = (pos2(x as f32, y as f32), z as f32),
                _ => {
                    self.fit();
                    if let Some((m, z)) = self.goal.take() {
                        (self.middle, self.zoom) = (m, z);
                    }
                }
            }
        }
        if self.room.width() > 10.0
            && let Some((file, size)) = self.comes.take()
        {
            self.screen_comes(space, &file, size);
            self.sync(space, docs);
            self.list(ui, space, lend);
            self.lay(space);
            did.push(Did::Changed);
        }
        // Another tool is for boxes again.
        if self.only_read || self.tool != Tool::Select || self.drawing.as_ref().is_some_and(|n| !n.is_empty() && !self.is_screen(n)) {
            self.drawing = None;
        }
        if self.drew != self.drawing {
            self.drew = self.drawing.clone();
            if self.drawing.is_some() {
                // What is drawn from now on lies over everything, and the keys are for it.
                ui.memory_mut(|m| m.stop_text_input());
                self.inside = None;
            }
            if let Some(i) = self.drawing.as_ref().and_then(|n| self.item(n)).cloned()
                && i.order < space.canvas().things.0.len()
            {
                space.quietly(|c| raise(c, &i));
                self.list(ui, space, lend);
                self.lay(space);
                did.push(Did::Changed);
            }
        }
        if let Some(r) = self.holds.as_ref().and_then(|n| self.item(n)).map(|i| i.r) {
            let (m, z) = self.filled(r);
            if self.goal.is_some() { self.goal = Some((m, z)) } else { (self.middle, self.zoom) = (m, z) }
        }
        self.travel(ui);
        self.wheel(ui, &mut did);
        self.dots(ui, &t, space);
        let back = ui.interact(self.room, id, Sense::click_and_drag());
        let mouse = ui.input(|i| i.pointer.latest_pos()).filter(|m| clip.contains(*m));
        self.over = None;
        let far = self.zoom < self.far;
        for n in 0..self.items.len() {
            match self.items[n].what {
                What::Frame => self.frame(ui, &t, n, space, &mut did),
                What::Screen => self.screen(ui, &t, n, lend, &mut did),
                _ => (),
            }
        }
        self.wires(ui, &t, space, &back, mouse.filter(|_| self.drawing.is_none()), lend);
        let mut all: Vec<usize> = (0..self.items.len()).filter(|i| self.items[*i].what != What::Frame && !self.is_hidden(*i)).collect();
        let on = |s: &Self, i: usize| s.drawing.as_ref() == Some(&s.items[i].name);
        all.sort_by_key(|i| (on(self, *i), self.items[*i].order));
        let mut taken = false;
        // What is drawn on the canvas itself lies over everything on it, but under a screen that is drawn on now.
        let under = all.iter().position(|i| on(self, *i)).unwrap_or(all.len());
        for (k, n) in all.iter().enumerate() {
            if k == under {
                self.own(ui, space, lend, &mut taken);
            }
            self.one(ui, &t, *n, space, lend, far, &mut taken, &mut did);
        }
        if under == all.len() {
            self.own(ui, space, lend, &mut taken);
        }
        self.guests(ui, lend, &mut taken, &mut did);
        if self.drawing.is_some() {
            // Whatever is done now is done on the drawing, which lies over all of this.
            let over = ui.interact(self.room, id.with("drawn on"), Sense::click_and_drag());
            if over.contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
                ui.memory_mut(|m| m.stop_text_input());
                self.inside = None;
            }
        }
        for s in &mut self.sheets {
            // Whoever has the keyboard says so in every picture.
            let me = Id::unique(("sheet", s.id));
            let took = std::mem::take(&mut s.edit.took);
            if ui.memory(|m| m.has_focus(me)) {
                ui.interact(Rect::from_min_size(self.room.min, Vec2::ZERO), me, Sense::focusable_noninteractive());
                if took {
                    // A press takes the keyboard from all that it isn't on, and this has no place. But it was in this text.
                    ui.memory_mut(|m| m.request_focus(me));
                }
            }
            s.edit.focus = ui.memory(|m| m.has_focus(me));
            s.edit.reveal = false;
            s.edit.end(ui);
        }
        // The box with the caret is the active one.
        if let Some(n) = self.sheets.iter().position(|s| s.edit.focus) {
            let b = self.sheets[n].page.as_ref().and_then(|p| p.borrow().doc.page.box_of(self.sheets[n].edit.sel.to.block));
            if let Some(i) = self.items.iter().find(|i| i.sheet == n && Some(i.key) == b && matches!(i.what, What::Box | What::File)) {
                let name = i.name.clone();
                if self.active.as_ref() != Some(&name) {
                    self.pick(&name);
                }
                self.inside = Some(name);
            }
        }
        let from = slide::drawn(ui);
        if let Some(s) = self.tools(ui, &t, &mut did).and_then(|n| self.drawn.get_mut(&n)) {
            s.more[0] = from..slide::drawn(ui);
        }
        self.back(ui, &back, space, docs, &mut did);
        self.acts(ui, &t, space, docs, mouse, &mut did);
        self.note(space);
        did
    }

    /// The screen: marks at its corners, and above it its name and what can be done with it.
    fn screen(&mut self, ui: &mut Ui, t: &Theme, n: usize, lend: &mut dyn Lend, did: &mut Vec<Did>) {
        let i = self.items[n].clone();
        let r = self.on_screen(i.r);
        let draws = self.drawing.as_deref() == Some(&i.name);
        let on = draws || self.selected.contains(&i.name);
        let c = t.hue(i.tint.unwrap_or(262.0)).gamma_multiply(if on { 1.0 } else { 0.65 });
        let long = (r.size().min_elem() * 0.08).clamp(6.0, 46.0);
        let line = Stroke::new(if on { 2.6 } else { 1.8 }, c);
        // Around it, so that a picture that fills it doesn't cover them.
        let out = r.expand(line.width);
        for (at, x, y) in [(out.left_top(), 1.0, 1.0), (out.right_top(), -1.0, 1.0), (out.left_bottom(), 1.0, -1.0), (out.right_bottom(), -1.0, -1.0)] {
            ui.painter().add(Shape::line(vec![at + vec2(0.0, y * long), at, at + vec2(x * long, 0.0)], line));
        }
        let clip = ui.clip_rect();
        // Whoever draws finds the way out of it wherever they look.
        if !draws && (r.width() < 90.0 || !r.expand(36.0).intersects(clip)) {
            return;
        }
        let half = 150.0f32.min(clip.width() / 2.0);
        let at = pos2(r.center().x.clamp(clip.min.x + half, clip.max.x - half), (r.min.y - 35.0).clamp(clip.min.y + 3.0, (clip.max.y - 34.0).max(clip.min.y + 3.0)));
        egui::Area::new(Id::unique(("screen", &i.name))).order(egui::Order::Middle).pivot(egui::Align2::CENTER_TOP).fixed_pos(at).constrain(false).show(ui.ctx(), |ui| {
            ui.set_clip_rect(clip);
            ui.horizontal(|ui| {
                let g = metalcore::draw::line(ui, &i.title, FontId::new(15.0, fonts::title()), c, (r.width() - 190.0).clamp(60.0, 320.0));
                let (q, resp) = ui.allocate_exact_size(vec2(g.size().x + 10.0, 28.0), Sense::click_and_drag());
                ui.painter().galley(pos2(q.min.x + 2.0, q.center().y - g.size().y / 2.0), g, c);
                self.grabbed(ui, &resp, n, did);
                resp.tip("The screen, and what was drawn over it. Drag its name to move both");
                let (on, tip) = if draws { (true, "Stop drawing, to use the boxes again (Esc)") } else { (false, "Draw here, also beyond the edges of the screen") };
                if !self.only_read && ui.add(Btn::new("Draw").icon("pencil").on(on).tip(tip)).clicked() {
                    self.pick(&i.name);
                    self.tool = Tool::Select;
                    self.drawing = (!draws).then(|| i.name.clone());
                }
                if lend.over_screen() && ui.add(Btn::new("Free mode").icon("monitor").tip("Draw on over the screen itself. What lies beyond its edges stays here")).clicked() {
                    self.drawing = None;
                    did.push(Did::Free(i.path.clone()));
                }
            });
        });
    }

    /// The screen of a drawdoo comes onto the canvas, if it isn't there yet. It fills the window, and is drawn on.
    fn screen_comes(&mut self, space: &mut Space, file: &str, size: Vec2) {
        let had = space.canvas().things.good().find(|t| t.screen.as_deref() == Some(file)).and_then(|t| Some((t.id.clone()?, t.size)));
        let wide = Some([size.x as f64, size.y as f64]);
        let id = match had {
            Some((id, was)) => {
                if was != wide {
                    // The screen is another one now.
                    space.quietly(|c| if let Some(t) = c.things.good_mut().find(|t| t.id.as_deref() == Some(&id)) { t.size = wide });
                }
                id
            }
            None => {
                let (id, path) = (space.new_id(), space.root.join(file));
                // Where nothing lies yet.
                let all: Vec<Rect> = self.items.iter().filter(|i| i.path != path && i.what != What::Frame).map(|i| i.r).collect();
                let r = Rect::from_min_size(Pos2::ZERO, size);
                let at = match all.iter().copied().reduce(|a, b| a.union(b)) {
                    Some(b) if all.iter().any(|i| i.intersects(r.expand(60.0))) => pos2(b.min.x, b.max.y + 160.0).round(),
                    _ => r.min,
                };
                let th = Thing { screen: Some(file.into()), id: Some(id.clone()), at: Some([at.x as f64, at.y as f64]), size: wide, placed: true, ..Default::default() };
                space.change("Screen", |c| c.things.0.push(umodo_formats::types::common::Thing::Good(th)));
                id
            }
        };
        self.pick(&id);
        self.tool = Tool::Select;
        (self.drawing, self.holds, self.fit, self.goal) = (Some(id.clone()), Some(id), None, None);
    }

    /// Where the canvas looks when this nearly fills the window. There is room for a name above it.
    fn filled(&self, r: Rect) -> (Pos2, f32) {
        let z = ((self.room.width() - 32.0) / r.width().max(1.0)).min((self.room.height() - 64.0) / r.height().max(1.0)).clamp(0.04, 4.0);
        (r.center() - vec2(0.0, 12.0 / z), z)
    }

    fn is_screen(&self, name: &str) -> bool {
        self.item(name).is_some_and(|i| i.what == What::Screen)
    }

    /// What is drawn on the canvas itself, in its own units.
    fn own(&mut self, ui: &mut Ui, space: &Space, lend: &mut dyn Lend, taken: &mut bool) {
        let here = self.drawing.as_deref() == Some("");
        if here || space.drawn {
            let r = self.on_screen(Rect::from_min_size(Pos2::ZERO, Vec2::ZERO));
            *taken |= lend.screen(ui, "", &Space::drawing(&space.root), r, self.zoom, !here);
        }
    }

    /// Draws on the screen that is chosen, else on the canvas itself. If that is done already: no more.
    pub fn draw(&mut self) {
        let on = self.active.clone().filter(|n| self.is_screen(n)).unwrap_or_default();
        self.drawing = (self.drawing.is_none() && !self.only_read).then_some(on);
        self.tool = Tool::Select;
    }

    /// Goes to a screen, and draws on it.
    pub fn draw_on(&mut self, name: &str) {
        let Some(r) = self.item(name).filter(|i| i.what == What::Screen).map(|i| i.r) else { return };
        self.pick(name);
        let (m, z) = self.filled(r);
        self.go(m, z);
        self.tool = Tool::Select;
        (self.drawing, self.holds) = (Some(name.into()), Some(name.into()));
    }

    /// What isn't part of the canvas lies over all that is.
    fn guests(&mut self, ui: &mut Ui, lend: &mut dyn Lend, taken: &mut bool, did: &mut Vec<Did>) {
        for mut g in std::mem::take(&mut self.guests) {
            if g.at.is_none() {
                // As near to the middle as there is room, and all of it in sight.
                self.holds = None;
                // On a phone's page it is no wider than that, so that it can be read.
                g.size = g.size.min(vec2(self.room.width() * 0.92, self.room.height() * 0.8).max(vec2(280.0, 220.0)));
                let size = g.size;
                self.zoom = self.zoom.max(0.3).min(self.room.width() * 0.92 / size.x).min(self.room.height() * 0.92 / size.y);
                g.at = Some(self.free(Rect::from_center_size(self.middle, size)).min.round());
                let seen = self.room.shrink(16.0);
                let q = self.on_screen(g.rect());
                let by = |a: f32, b: f32, from: f32, to: f32| if a < from { a - from } else if b > to { b - to } else { 0.0 };
                self.middle += vec2(by(q.min.x, q.max.x, seen.min.x, seen.max.x), by(q.min.y, q.max.y, seen.min.y, seen.max.y)) / self.zoom;
            }
            let r = self.on_screen(g.rect());
            let wires = self.held(ui).0 || self.tool == Tool::Wire;
            let still = !matches!(self.act, Act::None) || self.tool != Tool::Select || self.held(ui) != (false, false) || self.drawing.is_some();
            if r.intersects(self.room)
                && let Some(a) = crate::guest::show(ui, lend, &g, r, self.zoom, still, taken)
                && !matches!(self.act, Act::Wire(_))
            {
                if let crate::guest::Asked::Move(by) = &a {
                    if wires {
                        self.act = Act::Wire(g.name.clone());
                    } else {
                        g.at = g.at.map(|p| p + *by / self.zoom);
                    }
                } else {
                    did.push(Did::Guest(g.name.clone(), a));
                }
            }
            self.guests.push(g);
        }
    }

    /// Joins two boxes with a wire of the kind that is chosen.
    fn tie(&mut self, space: &mut Space, docs: &mut Docs, a: &Item, b: &Item) -> Result<(), String> {
        match self.kind {
            // A part of an app has no file, so it isn't in a tree. The wire is a plain one.
            Wires::Tree if a.what != What::Ui && b.what != What::Ui => self.join(space, docs, &a.name, &b.name),
            Wires::Link => space.wire(&a.wire, &b.wire, LineType::Link),
            _ => space.wire(&a.wire, &b.wire, LineType::Relation),
        }
    }

    /// Looks at a place, at once.
    pub fn look_at(&mut self, middle: Pos2, zoom: f32) {
        (self.middle, self.zoom, self.fit, self.goal, self.holds) = (middle, zoom.clamp(0.04, 4.0), None, None, None);
    }

    /// What lies at a place of the screen, the topmost.
    pub fn item_at(&self, at: Pos2) -> Option<String> {
        self.items.iter().enumerate().filter(|(n, i)| !i.is_around() && !self.is_hidden(*n) && self.on_screen(i.r).contains(at)).max_by_key(|(_, i)| i.order).map(|(_, i)| i.name.clone())
    }

    /// Steps of the canvas and of its pages, in the order that they were done.
    fn note(&mut self, space: &Space) {
        let mut new = vec![];
        if space.steps() > self.steps {
            new.push(Which::Space);
        }
        self.steps = space.steps();
        for s in &mut self.sheets {
            let Some(p) = &s.page else { continue };
            let n = p.borrow().doc.page.steps();
            if s.steps != usize::MAX && n > s.steps {
                new.push(Which::Page(Rc::downgrade(p)));
            }
            s.steps = n;
        }
        if !new.is_empty() {
            self.log.push(if new.len() == 1 { new.remove(0) } else { Which::Many(new) });
            self.back.clear();
        }
    }

    /// After something that changed files and pages in one step.
    fn noted(&mut self, space: &Space) {
        for s in &mut self.sheets {
            if let Some(p) = &s.page {
                s.steps = p.borrow().doc.page.steps();
            }
        }
        if space.steps() != self.steps {
            self.log.push(Which::Space);
            self.back.clear();
        }
        self.steps = space.steps();
    }

    /// Takes back what was done last, on the canvas or in a text.
    pub fn undo(&mut self, space: &mut Space, docs: &mut Docs, forth: bool) -> Option<String> {
        loop {
            let w = if forth { self.back.pop() } else { self.log.pop() }?;
            let r = self.go_back(&w, space, docs, forth);
            if r.is_some() {
                if forth { self.log.push(w) } else { self.back.push(w) }
                self.steps = space.steps();
                for s in &mut self.sheets {
                    if let Some(p) = &s.page {
                        s.steps = p.borrow().doc.page.steps();
                    }
                }
                return r;
            }
        }
    }

    fn go_back(&mut self, w: &Which, space: &mut Space, docs: &mut Docs, forth: bool) -> Option<String> {
        match w {
            Which::Space => space.go_back(forth, docs),
            Which::Page(p) => p.upgrade().and_then(|p| {
                let sel = self.sheets.iter().find(|s| s.page.as_ref().is_some_and(|q| Rc::ptr_eq(q, &p))).map_or(Sel::default(), |s| s.edit.sel);
                let r = p.borrow_mut().doc.page.go_back(forth, sel);
                if let (Some((_, sel)), Some(s)) = (&r, self.sheets.iter_mut().find(|s| s.page.as_ref().is_some_and(|q| Rc::ptr_eq(q, &p)))) {
                    s.edit.go(*sel, 0.0);
                }
                r.map(|r| r.0)
            }),
            Which::Many(l) => l.iter().filter_map(|w| self.go_back(w, space, docs, forth)).last(),
        }
    }

    fn travel(&mut self, ui: &Ui) {
        let Some((m, z)) = self.goal else { return };
        let k = if metalcore::theme::is_still(ui.ctx()) { 1.0 } else { 1.0 - (-ui.input(|i| i.stable_dt).min(0.05) * 14.0).exp() };
        self.middle += (m - self.middle) * k;
        self.zoom *= (z / self.zoom).powf(k);
        if (m - self.middle).length() * self.zoom < 0.5 && (z / self.zoom).ln().abs() < 0.002 {
            (self.middle, self.zoom) = (m, z);
            self.goal = None;
        }
        ui.ctx().request_repaint();
    }

    /// The box that lies under the mouse.
    fn under(&self, m: Pos2) -> Option<String> {
        self.items.iter().filter(|i| !i.is_around()).filter(|i| self.on_screen(i.r).contains(m)).max_by_key(|i| i.order).map(|i| i.name.clone())
    }

    /// What was entered scrolls inside, if there is more of it than is seen.
    fn scroll_inside(&mut self, m: Pos2, by: f32) -> bool {
        let Some(i) = self.under(m).filter(|o| self.inside.as_ref() == Some(o)).and_then(|o| self.item(&o)) else { return false };
        let more = self.sheets.get(i.sheet).and_then(|s| s.high.get(&i.key)).map_or(0.0, |h| h.2 - i.r.height());
        if more <= 1.0 {
            return false;
        }
        let name = i.name.clone();
        let at = self.scroll.entry(name).or_default();
        *at = (*at - by / self.zoom).clamp(0.0, more);
        true
    }

    fn wheel(&mut self, ui: &Ui, did: &mut Vec<Did>) {
        let Some(m) = ui.input(|i| i.pointer.latest_pos()).filter(|m| self.room.contains(*m)) else { return };
        if !ui.rect_contains_pointer(self.room) {
            return;
        }
        // A drag with the right button moves all of it, or what is in the box that was entered.
        let pull = metalcore::pan::take(ui, self.room);
        if pull != Vec2::ZERO {
            if ui.input(|i| i.modifiers.ctrl) || !self.scroll_inside(m, pull.y) {
                (self.goal, self.holds) = (None, None);
                self.middle -= pull / self.zoom;
            }
            return;
        }
        let (by, pinch, alt, shift) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.alt, i.modifiers.shift));
        if by == Vec2::ZERO && pinch == 1.0 {
            return;
        }
        let over = self.under(m);
        ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        if alt && by.y > 0.0 {
            did.push(Did::Slide(over));
            return;
        }
        if pinch == 1.0 && self.scroll_inside(m, by.y) {
            return;
        }
        (self.goal, self.holds) = (None, None);
        if shift && pinch == 1.0 {
            self.middle -= vec2(by.x + by.y, 0.0) / self.zoom;
            return;
        }
        let at = self.to_canvas(m);
        let k = if pinch != 1.0 { pinch } else { (by.y * 0.0035).exp() };
        self.zoom = (self.zoom * k).clamp(0.04, 4.0);
        self.middle = at - (m - self.room.center()) / self.zoom;
    }

    fn dots(&self, ui: &Ui, t: &Theme, space: &Space) {
        let p = ui.painter();
        p.rect_filled(self.room, 0.0, t.c.main);
        let g = grid(space.canvas());
        let mut step = g;
        while step * self.zoom < 15.0 {
            step *= 2.0;
        }
        let c = mix(t.c.main, t.c.border_strong, 0.55);
        let (a, b) = (self.to_canvas(self.room.min), self.to_canvas(self.room.max));
        let mut mesh = egui::Mesh::default();
        let s = (1.1 * self.zoom.sqrt()).clamp(0.7, 1.6);
        let mut y = (a.y / step).ceil() * step;
        while y < b.y {
            let mut x = (a.x / step).ceil() * step;
            while x < b.x {
                mesh.add_colored_rect(Rect::from_center_size(self.to_screen(pos2(x, y)), vec2(s, s) * 1.6), c);
                x += step;
            }
            y += step;
        }
        p.add(Shape::mesh(mesh));
    }

    fn frame(&mut self, ui: &mut Ui, t: &Theme, n: usize, space: &mut Space, did: &mut Vec<Did>) {
        let i = self.items[n].clone();
        let r = self.on_screen(i.r);
        let hue = i.tint.unwrap_or(210.0);
        let on = self.selected.contains(&i.name);
        let c = t.hue(hue);
        let p = ui.painter().clone();
        let z = self.zoom.max(0.35);
        p.rect(r, 8.0 * self.zoom, c.gamma_multiply(if t.dark { 0.07 } else { 0.10 }), Stroke::new(if on { 2.0 } else { 1.2 }, c.gamma_multiply(if on { 1.0 } else { 0.55 })), StrokeKind::Inside);
        let g = metalcore::draw::line(ui, if i.title.is_empty() { "Frame" } else { &i.title }, FontId::new((17.0 * z).clamp(9.0, 40.0), fonts::title()), c, r.width().max(40.0));
        let head = Rect::from_min_size(r.min - vec2(0.0, g.size().y + 5.0), vec2(g.size().x + 14.0, g.size().y + 5.0));
        let id = Id::unique(("frame", &i.name));
        if let Some((_, mut text, fresh)) = self.naming.take_if(|n| n.0 == i.name) {
            // Its name is written where it stands.
            let font = FontId::new((17.0 * z).clamp(12.0, 40.0), fonts::title());
            let wide = metalcore::draw::line(ui, &text, font.clone(), c, f32::INFINITY).size().x + 34.0;
            let at = Rect::from_min_size(pos2(r.min.x, r.min.y - font.size * 1.5 - 9.0), vec2(wide.max(160.0), font.size * 1.5 + 6.0));
            let f = flow::within(ui, at, id.with("name"), |ui| Field::new(&mut text).id(id.with("text")).faint("Name of the frame").font(font).wide(at.width()).high(at.height()).enter_ends().focus(fresh).show(ui));
            if fresh {
                metalcore::widgets::number::select_all(ui, f.response.id, text.chars().count());
            }
            let left = !fresh && !f.has_focus();
            if left && !ui.input(|i| i.key_pressed(Key::Escape)) || f.entered {
                let name = text.trim().to_string();
                if name != i.title {
                    space.change("Name", |k| set(k, &i, |t| t.frame = Some(name)));
                    did.push(Did::Changed);
                }
            } else if !left {
                self.naming = Some((i.name.clone(), text, false));
                ui.ctx().request_repaint();
            }
        } else {
            p.galley(head.min + vec2(4.0, 1.0), g, c);
        }
        let band = 7.0;
        let sides = [head, Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + band)), Rect::from_min_max(pos2(r.min.x, r.max.y - band), r.max), Rect::from_min_max(r.min, pos2(r.min.x + band, r.max.y)), Rect::from_min_max(pos2(r.max.x - band, r.min.y), r.max)];
        for (k, s) in sides.into_iter().enumerate() {
            if k == 0 && self.naming.as_ref().is_some_and(|n| n.0 == i.name) {
                continue;
            }
            let resp = ui.interact(s, id.with(k), Sense::click_and_drag());
            self.grabbed(ui, &resp, n, did);
            if k == 0 && resp.double_clicked() {
                self.rename(ui);
            }
        }
        if on {
            self.corners(ui, t, n, r);
        }
    }

    /// Writes another name for what is active: a frame has it above it, a box in its title. False: it has none of its own.
    pub fn rename(&mut self, ui: &Ui) -> bool {
        let Some(i) = self.active.as_ref().and_then(|a| self.item(a)).cloned() else { return false };
        if self.only_read {
            return false;
        }
        if i.what == What::Frame {
            self.naming = Some((i.name.clone(), i.title.clone(), true));
            // Its name stands above its corner.
            self.bring(Rect::from_min_max(i.r.min - vec2(0.0, 44.0) / self.zoom, i.r.min + vec2(240.0, 0.0) / self.zoom));
            ui.ctx().request_repaint();
            return true;
        }
        if i.what != What::Box {
            return false;
        }
        self.enter(ui);
        let s = &mut self.sheets[i.sheet];
        let Some(p) = &s.page else { return false };
        let l = p.borrow();
        let Some(b) = l.doc.page.get(i.key) else { return false };
        s.edit.go(Spot::new(i.key, 0), ui.input(|i| i.time));
        s.edit.sel.to = Spot::new(i.key, b.text.len());
        true
    }

    /// Whether V (for wires) and B (for boxes) are held, by somebody who isn't writing.
    fn held(&self, ui: &Ui) -> (bool, bool) {
        if ui.ctx().text_edit_focused() || self.sheets.iter().any(|s| s.edit.focus) {
            return (false, false);
        }
        ui.input(|i| (i.key_down(Key::V), i.key_down(Key::B)))
    }

    /// What a click or a drag on something does that isn't one in its text.
    fn grabbed(&mut self, ui: &Ui, r: &Response, n: usize, did: &mut Vec<Did>) {
        let name = self.items[n].name.clone();
        let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl, i.modifiers.shift));
        let (v, b) = self.held(ui);
        if r.hovered() && matches!(self.act, Act::None) {
            self.over = Some(name.clone());
            ui.ctx().set_cursor_icon(if v || self.tool == Tool::Wire { CursorIcon::Crosshair } else { CursorIcon::Grab });
        }
        if r.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) {
            ui.memory_mut(|m| m.stop_text_input());
            if ctrl || shift {
                if self.selected.contains(&name) { self.selected.retain(|x| *x != name) } else { self.selected.push(name.clone()) }
                self.active = self.selected.last().cloned();
            } else if !self.selected.contains(&name) {
                self.pick(&name);
            } else {
                self.active = Some(name.clone());
            }
            self.wire = None;
        }
        if r.clicked() && !ctrl && !shift {
            self.pick(&name);
        }
        if r.secondary_clicked() {
            if !self.selected.contains(&name) {
                self.pick(&name);
            }
            did.push(Did::Menu(Some(name.clone()), r.interact_pointer_pos().unwrap_or_default()));
        }
        if r.double_clicked() && matches!(self.items[n].what, What::File | What::Other | What::Space) {
            did.push(if self.items[n].what == What::Space { Did::Enter(self.items[n].path.clone()) } else { Did::Open(name.clone()) });
        }
        if r.drag_started_by(PointerButton::Primary) && !self.only_read && matches!(self.act, Act::None) {
            let at = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
            if b {
                self.act = Act::Cut(vec![self.to_canvas(at)]);
            } else if v || self.tool == Tool::Wire {
                self.act = Act::Wire(name);
            } else if !self.items[n].locked {
                self.act = Act::Move(self.to_canvas(at), self.moving(&name));
            }
        }
    }

    /// All that goes along when this is moved: what is selected, what is under it, and what is in a frame.
    fn moving(&self, name: &str) -> Vec<(String, Rect)> {
        let mut l: Vec<usize> = (0..self.items.len()).filter(|i| if self.selected.iter().any(|s| s == name) { self.selected.contains(&self.items[*i].name) } else { self.items[*i].name == name }).collect();
        let mut k = 0;
        while k < l.len() {
            let me = &self.items[l[k]];
            for (i, x) in self.items.iter().enumerate() {
                let inside = me.is_around() && x.parent.is_none() && i != l[k] && me.r.contains(x.r.center()) && x.r.width() < me.r.width();
                if !l.contains(&i) && (x.parent == Some(l[k]) || inside) {
                    l.push(i);
                }
            }
            k += 1;
        }
        l.into_iter().map(|i| (self.items[i].name.clone(), self.items[i].r)).collect()
    }

    fn corners(&mut self, ui: &Ui, t: &Theme, n: usize, r: Rect) {
        if self.only_read {
            return;
        }
        let name = self.items[n].name.clone();
        for (k, at) in [([-1, -1], r.left_top()), ([1, -1], r.right_top()), ([-1, 1], r.left_bottom()), ([1, 1], r.right_bottom())] {
            let q = Rect::from_center_size(at, vec2(11.0, 11.0));
            let resp = ui.interact(q, Id::unique(("corner", &name, k)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(if k[0] == k[1] { CursorIcon::ResizeNwSe } else { CursorIcon::ResizeNeSw });
            }
            ui.painter().rect(Rect::from_center_size(at, vec2(7.0, 7.0)), 1.5, t.c.main, Stroke::new(1.5, t.c.accent), StrokeKind::Middle);
            if resp.drag_started_by(PointerButton::Primary) {
                self.act = Act::Size(name.clone(), self.items[n].r, k);
            }
        }
    }

    /// A box with what is in it.
    #[allow(clippy::too_many_arguments)]
    fn one(&mut self, ui: &mut Ui, t: &Theme, n: usize, space: &mut Space, lend: &mut dyn Lend, far: bool, taken: &mut bool, did: &mut Vec<Did>) {
        let i = self.items[n].clone();
        let r = self.on_screen(i.r);
        let z = self.zoom;
        if i.what == What::Screen {
            // There may be something beyond its edges too.
            let still = self.drawing.as_deref() != Some(&i.name);
            *taken |= lend.screen(ui, &i.name, &i.path, r, z, still);
            return;
        }
        if !r.expand(30.0).intersects(self.room) {
            return;
        }
        let first = slide::drawn(ui);
        let on = self.selected.contains(&i.name);
        let id = Id::unique(("on canvas", &i.name));
        let p = ui.painter().clone();
        let whole = ui.interact(r.expand(4.0), id, Sense::click_and_drag());
        let round = (t.round().nw as f32 * z).clamp(1.0, 14.0);
        let ground = i.tint.map_or(t.c.panel, |h| t.tinted(t.c.panel, h));
        let edge = i.tint.map_or(t.c.border_strong, |h| mix(t.c.border_strong, t.hue(h), 0.6));
        let hot = whole.hovered() || self.over.as_deref() == Some(&i.name);
        let picture = i.what == What::File && i.r.height() > 0.0;
        if t.dark {
            p.rect_filled(r.translate(vec2(0.0, 2.0 * z)).expand(1.0), round, Color32::from_black_alpha(60));
        }
        p.add(RectShape::new(r, round, ground, Stroke::new(if hot { 1.4 } else { 1.0 }, if hot { mix(edge, t.c.text, 0.35) } else { edge }), StrokeKind::Outside));
        let (icon, title) = self.said(&i);
        let mut ends = false;
        let mut sign = 0..0;
        if far || matches!(i.what, What::Other | What::Space) {
            let from = slide::drawn(ui);
            self.sign(ui, t, &p, &i, r, icon, &title, far);
            sign = from..slide::drawn(ui);
            self.grabbed(ui, &whole, n, did);
        } else if i.what == What::Ui {
            let shown = space.canvas().things.good().find(|x| x.id == i.id).and_then(|x| x.ui.clone());
            self.grabbed(ui, &whole, n, did);
            // Its edges and the strip above it belong to the canvas, and all of it while something is drawn or wired there.
            let q = Rect::from_min_max(r.min + vec2(5.0, 11.0) * z, r.max - vec2(5.0, 5.0) * z);
            let still = !matches!(self.act, Act::None) || self.tool != Tool::Select || self.held(ui) != (false, false) || self.drawing.is_some();
            lend.from(&space.root);
            if let Some(u) = shown.filter(|_| q.is_positive()) {
                if !still {
                    let g = ui.interact(q, id.with("part"), Sense::click_and_drag());
                    if g.contains_pointer() && ui.input(|x| x.pointer.any_pressed()) {
                        self.pick(&i.name);
                        self.inside = Some(i.name.clone());
                    }
                }
                ui.scope_builder(egui::UiBuilder::new().max_rect(q), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(q));
                    *taken |= lend.parts(ui, &i.name, &u, q, z, still);
                });
            }
        } else {
            // While something is drawn or wired, the mouse isn't for what is in the box.
            let moving = !matches!(self.act, Act::None) || self.held(ui) != (false, false) || self.tool == Tool::Wire || self.drawing.is_some();
            self.grabbed(ui, &whole, n, did);
            let Some(page) = self.sheets[i.sheet].page.clone() else { return };
            let mut l = page.borrow_mut();
            let folder = l.doc.folder().to_path_buf();
            let form = l.doc.form;
            lend.from(&folder);
            let s = &mut self.sheets[i.sheet];
            let Some(b) = s.boxes.1.get(i.nth).cloned() else { return };
            if b.own.end > l.doc.page.blocks.len() {
                return;
            }
            let p = &l.doc.page;
            let mut out = vec![];
            let clip = ui.clip_rect();
            let own: Vec<Block> = p.blocks[b.own.start + 1..b.own.end].iter().map(|b| (**b).clone()).collect();
            ends = own.iter().any(|b| matches!(b.kind, Kind::Embed | Kind::Metal) && lend.ends(b));
            // A node that is all there is in its box has no text around it: what isn't a control moves the box.
            let lone = ends && p.blocks[b.own.start].text.is_empty() && own.iter().filter(|b| b.kind != Kind::Wire).count() == 1;
            let mut used = false;
            if picture && let [e] = &own[..] {
                // The file fills its box.
                ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                    ui.set_clip_rect(clip.intersect(r));
                    if !i.folded {
                        used = lend.draw(ui, e, r, z, self.inside.as_deref() == Some(&i.name));
                    }
                });
                if i.folded {
                    self.sign(ui, t, &ui.painter().clone(), &i, r, icon, &title, false);
                }
            } else {
            let down = self.scroll.get(&i.name).copied().unwrap_or(0.0);
            let full = s.high.get(&b.key).map_or(0.0, |h| h.2);
            let down = down.min((full - i.r.height()).max(0.0));
            s.edit.mark();
            // All boxes of a page share their editor.
            let before = s.edit.over.take();
            let inner = r.shrink(3.0 * z);
            let text = Rect::from_min_max(pos2(inner.min.x, inner.min.y + 5.0), inner.max);
            let ground = (!moving && !lone).then(|| Editor::ground(ui, id.with("text"), text.intersect(clip)));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                ui.set_clip_rect(clip.intersect(r));
                contents(ui, t, &mut s.edit, p, &b, r.min - vec2(0.0, down * z), i.r.width(), z, form, i.folded, lend, &mut used, &mut out);
            });
            if full > i.r.height() + 2.0 && !i.folded {
                // There is more of it.
                let k = i.r.height() / full;
                let bar = Rect::from_min_size(pos2(r.max.x - 5.0, r.min.y + down / full * r.height()), vec2(3.0, r.height() * k));
                ui.painter().rect_filled(bar, 1.5, t.c.border_strong.gamma_multiply(if self.inside.as_deref() == Some(&i.name) { 1.0 } else { 0.5 }));
            }
            let me = Id::unique(("sheet", s.id));
            if !moving {
                if on && self.selected.len() == 1 && form == Form::Own && !i.folded && !self.only_read {
                    let frames = HashMap::from([(b.key, [PAD, s.edit.top, PAD, 11.0])]);
                    let q = crate::tile::Where { kind: tmec::Kind::IdexBox, boxes: std::slice::from_ref(&b), origin: r.min - vec2(0.0, down * z), z, wide: i.r.width(), frames: &frames, shut: &|_| false, room: r.expand(26.0).intersect(clip) };
                    if let Some(g) = self.tiler.run(ui, &mut l.doc.page, &mut s.edit, q, &mut used) {
                        let mut r = i.r;
                        if g.left { r.min.x = r.max.x - g.wide } else { r.max.x = r.min.x + g.wide }
                        space.quietly(|c| set(c, &i, |t| {
                            t.at = Some([r.min.x as f64, r.min.y as f64]);
                            t.size = Some([r.width() as f64, i.fixed as f64]);
                            t.placed = true;
                        }));
                        if i.new {
                            s.new = Some(r);
                        }
                        did.push(Did::Changed);
                    }
                }
                if let Some(ground) = ground {
                    s.edit.mouse(ui, &mut l.doc.page, me, &ground, used, &mut out);
                }
            }
            if s.edit.over.is_some() {
                self.over = Some(i.name.clone());
            } else {
                s.edit.over = before;
            }
            }
            *taken |= used;
            did.extend(out.into_iter().map(|o| Did::Text(i.name.clone(), o)));
            drop(l);
            if moving && ends {
                let g = ui.interact(r, id.with("still"), Sense::click_and_drag());
                self.grabbed(ui, &g, n, did);
            } else if used {
                // A control in it was pressed, and it is what is worked with now.
                self.over = Some(i.name.clone());
                if !on && ui.input(|x| x.pointer.any_pressed()) {
                    self.pick(&i.name);
                }
            }
        }
        let more = slide::drawn(ui);
        // The strip to take hold of it, above its text.
        let strip = Rect::from_min_size(r.min, vec2(r.width(), 8.0));
        if i.what != What::Other && !far {
            let g = ui.interact(strip, id.with("strip"), Sense::click_and_drag());
            self.grabbed(ui, &g, n, did);
            if g.hovered() || on {
                ui.painter().rect_filled(Rect::from_center_size(strip.center_top() + vec2(0.0, 4.0), vec2(40.0f32.min(r.width() * 0.4), 3.5)), 2.0, t.c.accent.gamma_multiply(if g.hovered() { 1.0 } else { 0.5 }));
            }
        }
        if on {
            ui.painter().rect_stroke(r.expand(1.0), round, Stroke::new(1.6, t.c.accent), StrokeKind::Outside);
        }
        if self.numbers && !i.number.is_empty() && !far {
            let g = metalcore::draw::line(ui, &i.number, FontId::new((t.small().size * z).clamp(8.0, 14.0), t.small().family), t.c.text_2, 90.0);
            let q = Rect::from_min_size(pos2(r.min.x + 6.0 * z, r.min.y - g.size().y * 0.5 - 1.0), g.size() + vec2(8.0, 2.0));
            ui.painter().rect(q, 3.0, t.c.raised_2, Stroke::new(1.0, edge), StrokeKind::Inside);
            ui.painter().galley(q.min + vec2(4.0, 1.0), g, t.c.text_2);
        }
        // Its branch, folded away or not.
        if i.under > 0 && !far {
            let shut = self.shut.contains(&i.name);
            if shut || hot || on {
                let q = Rect::from_center_size(pos2(r.max.x + 14.0, r.center().y), vec2(if shut { 26.0 } else { 16.0 }, 16.0));
                let resp = ui.interact(q, id.with("branch"), Sense::click());
                ui.painter().rect(q, 8.0, if resp.hovered() { t.c.hover } else { t.c.raised_2 }, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
                let said = if shut { format!("+{}", i.under) } else { "−".into() };
                let g = metalcore::draw::line(ui, &said, t.small(), t.c.text, 40.0);
                ui.painter().galley(q.center() - g.size() / 2.0, g, t.c.text);
                if resp.clicked() && !self.shut.remove(&i.name) {
                    self.shut.insert(i.name.clone());
                }
                resp.tip(if shut { "Show what is under it" } else { "Fold away what is under it" });
            }
        }
        if on && self.selected.len() == 1 && !far {
            self.corners(ui, t, n, r);
        }
        if (hot || on) && !far && !self.only_read && matches!(self.act, Act::None) {
            // Dots at its edges, to drag wires from.
            for (k, at) in [r.left_center(), r.right_center() + vec2(if i.under > 0 { 30.0 } else { 0.0 }, 0.0), r.center_top(), r.center_bottom()].into_iter().enumerate().skip(if ends { 2 } else { 0 }) {
                let q = Rect::from_center_size(at, vec2(13.0, 13.0));
                let resp = ui.interact(q, id.with(("dot", k)), Sense::drag());
                if hot || resp.hovered() || resp.dragged() {
                    ui.painter().circle(at, if resp.hovered() { 5.5 } else { 4.0 }, if resp.hovered() { t.c.accent } else { t.c.raised_2 }, Stroke::new(1.2, t.c.accent));
                }
                if resp.hovered() {
                    self.over = Some(i.name.clone());
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                }
                if resp.drag_started_by(PointerButton::Primary) {
                    self.act = Act::Wire(i.name.clone());
                }
                resp.tip("Drag it to another box to wire them, or to an empty place for a new one");
            }
        }
        let end = slide::drawn(ui);
        self.drawn.insert(n, Shapes { all: first..end, sign, more: [0..0, more..end] });
    }

    /// How the boxes of a page lie here, for their way to it or from it.
    pub fn poses(&self, t: &Theme, page: &Shared) -> Vec<Pose> {
        let Some(sheet) = self.sheets.iter().position(|s| s.page.as_ref().is_some_and(|p| Rc::ptr_eq(p, page))) else { return vec![] };
        let (s, l, z) = (&self.sheets[sheet], page.borrow(), self.zoom);
        let named = matches!(l.doc.form, Form::Markdown | Form::Code);
        let mut out = vec![];
        let mut all: Vec<(usize, &Item)> = self.items.iter().enumerate().filter(|(_, i)| i.sheet == sheet && matches!(i.what, What::Box | What::File)).collect();
        all.sort_by_key(|(_, i)| i.order);
        for (n, i) in all {
            // What is folded away comes out of the box that it is in.
            let mut up = n;
            while self.is_hidden(up) && let Some(p) = self.items[up].parent {
                up = p;
            }
            let Some(b) = s.boxes.1.get(i.nth) else { continue };
            let Some(x) = l.doc.page.blocks.get(b.own.start) else { continue };
            let full = s.high.get(&i.key).map_or(0.0, |h| h.2);
            let r = self.on_screen(self.items[up].r);
            out.push(Pose {
                key: i.key,
                r,
                z,
                title: if named { vec2(PAD + 17.0, 10.0) } else { vec2(PAD, 10.0) },
                gap: if named { 6.0 } else { 5.0 },
                side: PAD,
                top: 10.0,
                size: if named { t.small().size } else { s.edit.title_size(t, x.level()) },
                file: (i.what == What::File && b.own.len() == 2 && !i.folded).then_some(r),
                down: self.scroll.get(&i.name).copied().unwrap_or(0.0).min((full - i.r.height()).max(0.0)),
                open: !i.folded,
                there: up == n,
                ground: i.tint.map_or(t.c.panel, |h| t.tinted(t.c.panel, h)),
                edge: i.tint.map_or(t.c.border_strong, |h| mix(t.c.border_strong, t.hue(h), 0.6)),
                head: Color32::TRANSPARENT,
                round: (t.round().nw as f32 * z).clamp(1.0, 14.0),
                shadow: t.dark,
                shapes: self.drawn.get(&n).cloned().unwrap_or_default(),
            });
        }
        out
    }

    /// Every page has been read, or can't be.
    pub fn is_whole(&self) -> bool {
        !self.items.is_empty() && self.sheets.iter().all(|s| s.page.is_some() || s.wrong.is_some())
    }

    fn said(&self, i: &Item) -> (&'static str, String) {
        let icon = match i.what {
            What::Space => "shapes",
            What::Ui => "panels-top-left",
            What::Frame => "frame",
            What::Screen => "monitor",
            _ => match i.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default().as_str() {
                "boxy" | "" => "square-pen",
                "stak" => if i.parent.is_none() { "layers" } else { "square" },
                "md" | "markdown" => "file-text",
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" => "image",
                "mp4" | "mov" | "mkv" | "webm" | "avi" => "film",
                "wav" | "mp3" | "flac" | "ogg" | "m4a" => "audio-lines",
                "csv" | "tsv" | "xlsx" | "xls" | "xlsm" | "ods" => "table",
                "draw" => "brush",
                "udoo" => "zap",
                "seek" => "search",
                "pdf" | "docx" | "odt" => "file-text",
                "py" | "rs" | "js" | "ts" | "c" | "cpp" | "h" | "json" | "toml" | "yaml" | "html" | "css" | "sh" | "ps1" => "file-code",
                _ => "file",
            },
        };
        let title = if !i.title.is_empty() { i.title.clone() } else if i.parent.is_some() || i.new { self.first_words(i) } else { name_of(&i.path) };
        (icon, title)
    }

    fn first_words(&self, i: &Item) -> String {
        let Some(p) = self.sheets.get(i.sheet).and_then(|s| s.page.as_ref()) else { return String::new() };
        let Ok(l) = p.try_borrow() else { return String::new() };
        let p = &l.doc.page;
        let Some(at) = p.index(i.key) else { return String::new() };
        p.blocks[at + 1..].iter().take_while(|b| b.kind != Kind::Box).find(|b| !b.text.is_empty()).map(|b| b.text.text().chars().take(40).collect()).unwrap_or_default()
    }

    /// Its icon and its name: from far away, and for files that nothing here can show.
    #[allow(clippy::too_many_arguments)]
    fn sign(&self, ui: &Ui, t: &Theme, p: &Painter, i: &Item, r: Rect, icon: &str, title: &str, far: bool) {
        let c = i.tint.map_or(t.c.text_2, |h| t.hue(h));
        let p = p.with_clip_rect(r.intersect(p.clip_rect()));
        let size = if far { (r.height() * 0.3).min(r.width() * 0.16).clamp(6.0, 26.0) } else { 13.0 * self.zoom };
        let font = FontId::new(size, fonts::title());
        let g = metalcore::draw::line(ui, title, font, t.c.text_strong, (r.width() - 6.0).max(4.0));
        if i.what == What::Space && !far {
            let s = 52.0 * self.zoom;
            icons::paint(&p, pos2(r.center().x, r.min.y + r.height() * 0.4), "folder", s, t.hue(38.0));
            icons::paint(&p, pos2(r.center().x, r.min.y + r.height() * 0.43), "shapes", s * 0.36, t.c.bg);
            p.galley(pos2(r.center().x - g.size().x / 2.0, r.max.y - g.size().y - 8.0 * self.zoom), g, t.c.text_strong);
            return;
        }
        let s = size * 1.35;
        if r.height() > (s + g.size().y) * 1.25 && far {
            let y = r.center().y - (s + g.size().y + 2.0) / 2.0;
            icons::paint(&p, pos2(r.center().x, y + s / 2.0), icon, s, c);
            p.galley(pos2(r.center().x - g.size().x / 2.0, y + s + 2.0), g, t.c.text_strong);
        } else if g.size().y > 3.0 {
            let w = s + 5.0 + g.size().x;
            let x = if far { r.center().x - w.min(r.width() - 4.0) / 2.0 } else { r.min.x + 14.0 * self.zoom };
            icons::paint(&p, pos2(x + s / 2.0, r.center().y), icon, s, c);
            p.galley(pos2(x + s + 5.0, r.center().y - g.size().y / 2.0), g, t.c.text_strong);
        }
    }

    // ---- Wires.

    fn curve(&self, a: Rect, b: Rect) -> [Pos2; 4] {
        // From the side that is nearest to the other one.
        let (dx, dy) = ((b.min.x - a.max.x).max(a.min.x - b.max.x), (b.min.y - a.max.y).max(a.min.y - b.max.y));
        let across = dx >= dy;
        let (p, q, d) = if across {
            let right = b.center().x >= a.center().x;
            let y = |r: Rect| r.center().y;
            let (p, q) = if right { (pos2(a.max.x, y(a)), pos2(b.min.x, y(b))) } else { (pos2(a.min.x, y(a)), pos2(b.max.x, y(b))) };
            let k = ((q.x - p.x).abs() * 0.5).clamp(18.0, 160.0);
            (p, q, vec2(if right { k } else { -k }, 0.0))
        } else {
            let down = b.center().y >= a.center().y;
            let (p, q) = if down { (a.center_bottom(), b.center_top()) } else { (a.center_top(), b.center_bottom()) };
            let k = ((q.y - p.y).abs() * 0.5).clamp(14.0, 160.0);
            (p, q, vec2(0.0, if down { k } else { -k }))
        };
        [p, p + d, q - d, q].map(|p| self.to_screen(p))
    }

    fn wires(&mut self, ui: &mut Ui, t: &Theme, space: &Space, back: &Response, mouse: Option<Pos2>, lend: &mut dyn Lend) {
        let p = ui.painter().clone();
        let near = |c: &[Pos2; 4]| mouse.filter(|_| back.hovered() || back.contains_pointer()).map_or(f32::MAX, |m| along(c).windows(2).map(|w| distance(m, w[0], w[1])).fold(f32::MAX, f32::min));
        let mut hit: Option<(f32, Picked)> = None;
        let lit = |w: &Picked, me: &Self| me.wire.as_ref() == Some(w);
        // The trees.
        if self.trees {
            for n in 0..self.items.len() {
                let i = &self.items[n];
                let Some(up) = i.parent.filter(|_| !self.is_hidden(n)) else { continue };
                let root = { let mut r = up; while let Some(x) = self.items[r].parent { r = x } r };
                // In a line, each is wired to the one before it.
                let from = if self.items[root].grows == Some(Grows::Line) { self.items[..n].iter().rposition(|o| o.parent == Some(up) && o.sheet == i.sheet).unwrap_or(up) } else { up };
                let c = self.curve(self.items[from].r, i.r);
                let me = Picked::Tree(i.name.clone());
                let d = near(&c);
                if d < 6.0 && hit.as_ref().is_none_or(|h| d < h.0) {
                    hit = Some((d, me.clone()));
                }
                let color = i.tint.or(self.items[up].tint).map_or(mix(t.c.accent, t.c.text_2, 0.35), |h| t.hue(h));
                let on = lit(&me, self);
                p.add(CubicBezierShape::from_points_stroke(c, false, Color32::TRANSPARENT, Stroke::new(if on { 3.2 } else { 2.0 } * self.zoom.clamp(0.5, 1.5), if on { t.c.accent_light } else { color.gamma_multiply(0.85) })));
            }
        }
        let find = |e: &str| {
            let whole = self.items.iter().position(|i| i.wire == e);
            whole.or_else(|| e.rsplit_once('.').and_then(|(n, _)| self.items.iter().position(|i| i.wire == n))).map(|n| { let mut n = n; while self.is_hidden(n) { n = self.items[n].parent.unwrap() } n })
        };
        // What texts link to.
        if self.links {
            let mut drawn: HashSet<(usize, usize)> = HashSet::new();
            for (n, s) in self.sheets.iter().enumerate() {
                for (key, to, part) in &s.links.1 {
                    let Some(a) = self.items.iter().position(|i| i.sheet == n && i.key == *key && matches!(i.what, What::Box | What::File)) else { continue };
                    let id = part.as_deref().and_then(|p| p.strip_prefix("box="));
                    let hits = |i: &Item| (i.path == *to || i.path.parent() == Some(to) && i.path.file_name().is_some_and(|f| f.to_string_lossy().starts_with("_."))) && i.id.as_deref() == id;
                    let Some(b) = self.items.iter().position(hits).or_else(|| self.items.iter().position(|i| i.path == *to && i.parent.is_none())) else { continue };
                    let seen = |mut n: usize| { while self.is_hidden(n) { n = self.items[n].parent.unwrap() } n };
                    let (a, b) = (seen(a), seen(b));
                    if a == b || self.items[b].parent == Some(a) || !drawn.insert((a, b)) {
                        continue;
                    }
                    let c = self.curve(self.items[a].r, self.items[b].r);
                    dashes(&p, &along(&c), Stroke::new(1.3, t.c.minor.gamma_multiply(0.8)), 7.0, 5.0);
                    tip(&p, &c, t.c.minor.gamma_multiply(0.8), 7.0);
                }
            }
        }
        for (n, w) in space.canvas().wires.each() {
            let kind = w.r#type.unwrap_or(LineType::Relation);
            if !match kind { LineType::Relation => self.plain, LineType::Link => self.links, LineType::Flow => self.flows } || lend.mine(w) {
                continue;
            }
            let (Some(a), Some(b)) = (find(&w.from), find(&w.to)) else { continue };
            if a == b {
                continue;
            }
            let c = self.curve(self.items[a].r, self.items[b].r);
            let me = Picked::Line(n);
            let d = near(&c);
            if d < 6.0 && hit.as_ref().is_none_or(|h| d < h.0) {
                hit = Some((d, me.clone()));
            }
            let on = lit(&me, self);
            let color = w.tint.map_or(match kind { LineType::Relation => t.c.text_2, LineType::Link => t.hue(270.0), LineType::Flow => t.hue(95.0) }, |h| t.hue(h as f32));
            let s = Stroke::new(if on { 2.8 } else { 1.6 } * self.zoom.clamp(0.6, 1.5), if on { t.c.accent_light } else { color });
            if w.dashed || kind == LineType::Link { dashes(&p, &along(&c), s, 8.0, 4.0) } else { p.add(CubicBezierShape::from_points_stroke(c, false, Color32::TRANSPARENT, s)); }
            let arrow = w.arrow.unwrap_or(if kind == LineType::Link { Arrow::None } else { Arrow::End });
            if matches!(arrow, Arrow::End | Arrow::Both) {
                tip(&p, &c, s.color, 9.0 * self.zoom.clamp(0.6, 1.5));
            }
            if matches!(arrow, Arrow::Start | Arrow::Both) {
                tip(&p, &[c[3], c[2], c[1], c[0]], s.color, 9.0 * self.zoom.clamp(0.6, 1.5));
            }
            if let Some(l) = w.title.as_deref().filter(|l| !l.is_empty()) {
                let g = metalcore::draw::line(ui, l, FontId::new((t.font().size * self.zoom).clamp(8.0, 22.0), t.font().family), t.c.text, 260.0);
                let m = middle(&c);
                let q = Rect::from_center_size(m, g.size() + vec2(10.0, 4.0));
                p.rect(q, 4.0, t.c.bg, Stroke::new(1.0, color.gamma_multiply(0.5)), StrokeKind::Inside);
                p.galley(q.min + vec2(5.0, 2.0), g, t.c.text);
            }
        }
        lend.under(ui);
        if let Some((_, w)) = hit {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if ui.input(|i| i.pointer.primary_pressed()) {
                ui.memory_mut(|m| m.stop_text_input());
                (self.selected, self.active) = (vec![], None);
                self.wire = Some(w);
            }
        }
    }

    // ---- What the header offers.

    /// The buttons above an item. Returns which item that is.
    fn tools(&mut self, ui: &Ui, t: &Theme, did: &mut Vec<Did>) -> Option<usize> {
        if !matches!(self.act, Act::None) || self.zoom < self.far || self.drawing.is_some() {
            return None;
        }
        // The one under the mouse, and as long as the mouse is on its buttons.
        let key = Id::unique(("canvas tools", self.room.min.x as i32));
        let kept: Option<(String, Rect)> = ui.data(|d| d.get_temp(key));
        let mouse = ui.input(|i| i.pointer.latest_pos());
        let still = kept.filter(|k| mouse.is_some_and(|m| k.1.contains(m))).map(|k| k.0);
        let name = still.or(self.over.clone()).or(self.active.clone().filter(|_| self.selected.len() == 1))?;
        let n = self.items.iter().position(|i| i.name == name)?;
        let i = self.items[n].clone();
        if i.is_around() {
            return None;
        }
        let r = self.on_screen(i.r);
        let mut all: Vec<(&str, &str)> = vec![];
        if matches!(i.what, What::Box | What::File) {
            all.push(if i.folded { ("chevron-down", "Open") } else { ("chevron-up", "Fold away") });
        }
        if !i.file.is_empty() && i.what != What::Space {
            all.push(("square-arrow-out-up-right", "Open in the program for it"));
            all.push(("file-text", "Slide to its page (Alt+wheel up)"));
        }
        all.extend([("log-in", if i.what == What::Space { "Go into this space" } else { "Dive in" }), ("ellipsis", "More actions")]);
        let w = all.len() as f32 * 21.0 + 4.0;
        let y = (r.min.y - 25.0).max(self.room.min.y + 2.0);
        let q = Rect::from_min_size(pos2(r.max.x - w, y), vec2(w, 22.0));
        ui.data_mut(|d| d.insert_temp(key, (name.clone(), q.expand2(vec2(3.0, 6.0)))));
        ui.painter().rect(q, 5.0, t.c.raised, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
        ui.interact(q, key.with("plate"), Sense::click_and_drag());
        for (k, (icon, tip)) in all.into_iter().enumerate() {
            let b = Rect::from_min_size(q.min + vec2(2.0 + k as f32 * 21.0, 1.0), vec2(20.0, 20.0));
            let resp = ui.interact(b, key.with(icon), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(b, 4.0, t.c.hover);
            }
            icons::paint(ui.painter(), b.center(), icon, 13.0, if resp.hovered() { t.c.text_strong } else { t.c.text_2 });
            if resp.clicked() {
                self.pick(&name);
                match icon {
                    "chevron-up" | "chevron-down" => did.push(Did::Menu(Some(format!("fold {name}")), Pos2::ZERO)),
                    "square-arrow-out-up-right" => did.push(Did::Open(name.clone())),
                    "file-text" => did.push(Did::Slide(Some(name.clone()))),
                    "log-in" => did.push(if i.what == What::Space { Did::Enter(i.path.clone()) } else { Did::Dive(name.clone()) }),
                    _ => did.push(Did::Menu(Some(name.clone()), b.left_bottom())),
                }
            }
            resp.tip(tip);
        }
        Some(n)
    }

    // ---- What the mouse does.

    fn back(&mut self, ui: &Ui, r: &Response, space: &mut Space, docs: &mut Docs, did: &mut Vec<Did>) {
        let (press, b) = (ui.input(|i| i.pointer.press_origin()), self.held(ui).1);
        if r.contains_pointer() && ui.input(|i| i.pointer.button_pressed(PointerButton::Middle)) || r.drag_started_by(PointerButton::Middle) {
            self.act = Act::Pan;
        }
        // The middle button moves the canvas wherever it is pressed.
        if matches!(self.act, Act::None) && ui.input(|i| i.pointer.button_pressed(PointerButton::Middle)) && press.or(ui.input(|i| i.pointer.latest_pos())).is_some_and(|p| self.room.contains(p)) && ui.rect_contains_pointer(self.room) {
            self.act = Act::Pan;
        }
        if self.wire.is_some() && r.clicked() && self.over.is_none() {
            return;
        }
        if r.contains_pointer() && r.hovered() && ui.input(|i| i.pointer.primary_pressed()) && self.over.is_none() {
            ui.memory_mut(|m| m.stop_text_input());
            self.inside = None;
            if !ui.input(|i| i.modifiers.shift || i.modifiers.ctrl) && self.wire.is_none() {
                (self.selected, self.active) = (vec![], None);
            }
        }
        if r.double_clicked() && !self.only_read && self.over.is_none() {
            let at = self.to_canvas(r.interact_pointer_pos().unwrap_or_default());
            self.new_box(ui, space, docs, Rect::from_min_size(at - vec2(20.0, 14.0), vec2(280.0, 0.0)));
        }
        if r.secondary_clicked() {
            did.push(Did::Menu(None, r.interact_pointer_pos().unwrap_or_default()));
        }
        if r.drag_started_by(PointerButton::Primary) && matches!(self.act, Act::None) {
            let at = self.to_canvas(press.unwrap_or_default());
            self.act = if b && !self.only_read { Act::Cut(vec![at]) } else if matches!(self.tool, Tool::Box | Tool::Frame) && !self.only_read { Act::New(at, self.tool) } else { Act::Lasso(at, if ui.input(|i| i.modifiers.shift || i.modifiers.ctrl) { self.selected.clone() } else { vec![] }) };
        }
    }

    /// The place nearest to this one where nothing lies yet.
    pub fn free(&self, r: Rect) -> Rect {
        let full = |r: Rect| self.items.iter().enumerate().any(|(n, i)| i.what != What::Frame && !self.is_hidden(n) && i.r.intersects(r.expand(10.0)));
        let size = vec2(r.width(), r.height().max(120.0));
        let r = Rect::from_min_size(r.min, size);
        let step = 32.0;
        let steps = (0..60i32).flat_map(|k| (-k..=k).flat_map(move |a| [(a, -k), (a, k), (-k, a), (k, a)]));
        let mut best: Option<(f32, Rect)> = None;
        for (x, y) in steps {
            let by = vec2(x as f32, y as f32) * step;
            // Rings are squares: once one has a place, the next few may still have a nearer one.
            if best.is_some_and(|b| x.abs().max(y.abs()) as f32 * step > b.0) {
                break;
            }
            if best.is_none_or(|b| by.length() < b.0) && !full(r.translate(by)) {
                best = Some((by.length(), r.translate(by)));
            }
        }
        best.map_or(r, |b| b.1)
    }

    /// A box for text. It gets its file with the first letter.
    pub fn new_box(&mut self, ui: &Ui, space: &Space, docs: &mut Docs, r: Rect) -> String {
        let p = docs.put(Doc::new(&space.root));
        let id = self.next;
        self.next += 1;
        let key = p.borrow().doc.page.blocks[1].key;
        let mut s = Sheet { name: format!("new {id}"), path: PathBuf::new(), wrong: None, edit: Editor::default(), boxes: (0, vec![]), high: HashMap::new(), links: (0, vec![]), steps: usize::MAX, id, new: Some(r), page: Some(p) };
        s.edit.go(Spot::new(key, 0), ui.input(|i| i.time));
        s.edit.focus = true;
        ui.memory_mut(|m| m.request_focus(Id::unique(("sheet", id))));
        ui.ctx().request_repaint();
        self.sheets.push(s);
        let name = format!("new {id}");
        self.pick(&name);
        self.tool = Tool::Select;
        self.near(Rect::from_min_size(r.min, vec2(r.width(), r.height().max(120.0))));
        name
    }

    fn snapped(&self, ui: &Ui, space: &Space, v: f32) -> f32 {
        let g = grid(space.canvas());
        if ui.input(|i| i.modifiers.ctrl) != self.snap { (v / g).round() * g } else { v.round() }
    }

    fn acts(&mut self, ui: &Ui, t: &Theme, space: &mut Space, docs: &mut Docs, mouse: Option<Pos2>, did: &mut Vec<Did>) {
        let Some(m) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let up = ui.input(|i| i.pointer.any_released() || !i.pointer.any_down());
        let at = self.to_canvas(m);
        let p = ui.painter().clone();
        if !matches!(self.act, Act::None) {
            self.holds = None;
        }
        match std::mem::take(&mut self.act) {
            Act::None => return,
            Act::Pan => {
                let d = ui.input(|i| i.pointer.delta());
                self.middle -= d / self.zoom;
                self.goal = None;
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if ui.input(|i| i.pointer.middle_down()) {
                    self.act = Act::Pan;
                }
                return;
            }
            Act::Lasso(from, had) => {
                let r = Rect::from_two_pos(from, at);
                p.rect(self.on_screen(r), 0.0, t.c.accent.gamma_multiply(0.12), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
                self.selected = had.clone();
                for n in 0..self.items.len() {
                    let i = &self.items[n];
                    let hit = if i.is_around() { r.contains_rect(i.r) } else { r.intersects(i.r) };
                    if hit && !self.selected.contains(&i.name) && !self.is_hidden(n) {
                        self.selected.push(i.name.clone());
                    }
                }
                self.active = self.selected.last().cloned();
                if !up {
                    self.act = Act::Lasso(from, had);
                }
            }
            Act::Move(from, all) => {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                let first = all[0].1.min;
                let by = vec2(self.snapped(ui, space, first.x + at.x - from.x) - first.x, self.snapped(ui, space, first.y + at.y - from.y) - first.y);
                let moved: Vec<(Item, Pos2)> = all.iter().filter_map(|(n, r)| Some((self.item(n)?.clone(), r.min + by))).collect();
                let put = |c: &mut Canvas| {
                    for (i, p) in &moved {
                        // What follows its parent by itself needs no place of its own.
                        if i.parent.is_some() && !i.placed && moved.iter().any(|(o, _)| Some(&o.name) == i.parent.map(|p| &self.items[p].name)) {
                            continue;
                        }
                        set(c, i, |t| { t.at = Some([p.x as f64, p.y as f64]); t.placed = true; });
                    }
                };
                if up {
                    if by != Vec2::ZERO {
                        // As it was before the drag is what comes back.
                        let was: Vec<(Item, Pos2)> = all.iter().filter_map(|(n, r)| Some((self.item(n)?.clone(), r.min))).collect();
                        let had: Vec<bool> = was.iter().map(|(i, _)| i.placed).collect();
                        space.quietly(|c| was.iter().zip(&had).for_each(|((i, p), h)| if *h { set(c, i, |t| t.at = Some([p.x as f64, p.y as f64])) }));
                        let new: Vec<(usize, Rect)> = moved.iter().filter(|m| m.0.new).map(|(i, p)| (i.sheet, Rect::from_min_size(*p, i.r.size()))).collect();
                        for (s, r) in new {
                            self.sheets[s].new = Some(r);
                        }
                        space.change(if moved.len() == 1 { "Move box" } else { "Move boxes" }, |c| {
                            put(c);
                            // What was moved last lies on top.
                            for (i, _) in moved.iter().filter(|(i, _)| i.what != What::Frame && i.parent.is_none()) {
                                raise(c, i);
                            }
                        });
                        did.push(Did::Changed);
                    }
                } else {
                    for (i, p) in moved.iter().filter(|m| m.0.new) {
                        self.sheets[i.sheet].new = Some(Rect::from_min_size(*p, i.r.size()));
                    }
                    if by != Vec2::ZERO {
                        space.quietly(put);
                    }
                    self.act = Act::Move(from, all);
                }
            }
            Act::Size(name, was, k) => {
                let Some(i) = self.item(&name).cloned() else { return };
                let c = pos2(self.snapped(ui, space, at.x), self.snapped(ui, space, at.y));
                let mut r = was;
                if k[0] < 0 { r.min.x = c.x.min(was.max.x - 60.0) } else { r.max.x = c.x.max(was.min.x + 60.0) }
                if k[1] < 0 { r.min.y = c.y.min(was.max.y - 30.0) } else { r.max.y = c.y.max(was.min.y + 30.0) }
                // A picture keeps its shape, and a text whose height wasn't touched is as high as what is in it.
                let auto = i.what == What::File || (r.height() - was.height()).abs() < 8.0 && i.fixed == 0.0;
                if auto && k[1] < 0 {
                    r.min.y = was.max.y - was.height() * if i.what == What::File { r.width() / was.width() } else { 1.0 };
                }
                let put = |c: &mut Canvas| set(c, &i, |t| {
                    t.at = Some([r.min.x as f64, r.min.y as f64]);
                    t.size = Some([r.width() as f64, if auto { 0.0 } else { r.height() as f64 }]);
                    t.placed = true;
                });
                if i.new {
                    self.sheets[i.sheet].new = Some(r);
                }
                if up {
                    space.quietly(|c| set(c, &i, |t| { t.at = Some([was.min.x as f64, was.min.y as f64]); t.size = Some([was.width() as f64, i.fixed as f64]); }));
                    space.change("Size of a box", put);
                    did.push(Did::Changed);
                } else {
                    space.quietly(put);
                    self.act = Act::Size(name, was, k);
                }
            }
            Act::Wire(from) => {
                // Those that are only there for now lie over all others.
                let guest = |g: &crate::guest::Guest| Item { name: g.name.clone(), wire: g.name.clone(), what: What::Ui, r: g.rect(), ..Default::default() };
                let guests: Vec<Item> = self.guests.iter().filter(|g| g.at.is_some()).map(guest).collect();
                let Some(a) = self.item(&from).cloned().or(guests.iter().find(|g| g.name == from).cloned()) else { return };
                let to = guests.iter().rev().find(|g| g.name != from && g.r.expand(6.0).contains(at)).cloned();
                let to = to.or_else(|| self.items.iter().enumerate().filter(|(n, i)| i.name != from && !i.is_around() && i.r.expand(6.0).contains(at) && !self.is_hidden(*n)).max_by_key(|(_, i)| i.order).map(|(_, i)| i.clone()));
                let c = match &to {
                    Some(b) => { p.rect_stroke(self.on_screen(b.r).expand(3.0), 6.0, Stroke::new(2.5, t.c.accent), StrokeKind::Outside); self.curve(a.r, b.r) }
                    None => self.curve(a.r, Rect::from_center_size(at, vec2(2.0, 2.0))),
                };
                p.add(CubicBezierShape::from_points_stroke(c, false, Color32::TRANSPARENT, Stroke::new(2.5, t.c.accent)));
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                if !up {
                    self.act = Act::Wire(from);
                    return;
                }
                if mouse.is_none() {
                    return;
                }
                let r = match to {
                    Some(b) if [&a, &b].iter().any(|i| guests.iter().any(|g| g.name == i.name)) => {
                        did.push(Did::Wire(a.name, b.name));
                        return;
                    }
                    Some(b) => self.tie(space, docs, &a, &b),
                    None if a.r.expand(20.0).contains(at) || a.name.starts_with("guest ") => Ok(()),
                    None => self.new_under(ui, space, &a.name, Some(at)).map(|_| ()),
                };
                match r {
                    Ok(()) => did.push(Did::Changed),
                    Err(e) => did.push(Did::No(e)),
                }
            }
            Act::Cut(mut l) => {
                l.push(at);
                p.add(Shape::line(l.iter().map(|p| self.to_screen(*p)).collect(), Stroke::new(2.0, t.c.danger)));
                if !up {
                    self.act = Act::Cut(l);
                    return;
                }
                let line: Vec<Pos2> = l.iter().map(|p| self.to_screen(*p)).collect();
                self.cut = line.clone();
                let hit = |c: &[Pos2; 4]| along(c).windows(2).any(|w| line.windows(2).any(|v| crosses(w[0], w[1], v[0], v[1])));
                let mut trees = vec![];
                for (n, i) in self.items.iter().enumerate() {
                    if let Some(up) = i.parent.filter(|_| !self.is_hidden(n)) {
                        if hit(&self.curve(self.items[up].r, i.r)) {
                            trees.push(i.name.clone());
                        }
                    }
                }
                let lines: Vec<usize> = space.canvas().wires.each().filter(|(_, w)| {
                    let f = |e: &str| self.items.iter().find(|i| i.wire == e).map(|i| i.r);
                    f(&w.from).zip(f(&w.to)).is_some_and(|(a, b)| hit(&self.curve(a, b)))
                }).map(|w| w.0).collect();
                if !lines.is_empty() {
                    space.change("Cut wires", |c| { let mut n = 0; c.wires.0.retain(|_| { n += 1; !lines.contains(&(n - 1)) }) });
                }
                for n in trees {
                    if let Err(e) = self.unjoin(space, docs, &n) {
                        did.push(Did::No(e));
                    }
                }
                did.push(Did::Changed);
            }
            Act::New(from, tool) => {
                let r = Rect::from_two_pos(from, at);
                p.rect(self.on_screen(r), 4.0, t.c.accent.gamma_multiply(0.08), Stroke::new(1.5, t.c.accent), StrokeKind::Inside);
                if !up {
                    self.act = Act::New(from, tool);
                    return;
                }
                let r = Rect::from_min_size(r.min.round(), r.size().round());
                if tool == Tool::Frame {
                    if r.width() > 20.0 {
                        self.new_frame(space, r);
                    }
                } else {
                    self.new_box(ui, space, docs, Rect::from_min_size(r.min, vec2(r.width().max(120.0), 0.0)));
                }
                self.tool = Tool::Select;
                did.push(Did::Changed);
            }
        }
        ui.ctx().request_repaint();
    }

    // ---- Commands.

    pub fn new_frame(&mut self, space: &mut Space, r: Rect) {
        let id = space.new_id();
        let th = Thing { frame: Some("Frame".into()), id: Some(id.clone()), at: Some([r.min.x as f64, r.min.y as f64]), size: Some([r.width() as f64, r.height() as f64]), placed: true, tint: Some(210.0), ..Default::default() };
        space.change("Frame", |c| c.things.0.insert(0, umodo_formats::types::common::Thing::Good(th)));
        self.pick(&id);
    }

    /// A frame around what is selected.
    pub fn frame_chosen(&mut self, space: &mut Space) -> bool {
        let l = self.chosen();
        let Some(r) = self.items.iter().filter(|i| l.contains(&i.name)).map(|i| i.r).reduce(|a, b| a.union(b)) else { return false };
        self.new_frame(space, r.expand(26.0));
        true
    }

    /// Puts a part of an app on the canvas.
    pub fn new_parts(&mut self, space: &mut Space, u: umodo_formats::types::work::Ui, r: Rect) -> String {
        let id = space.new_id();
        let th = Thing { ui: Some(umodo_formats::types::metal::Tiles::Slot(u)), id: Some(id.clone()), at: Some([r.min.x as f64, r.min.y as f64]), size: Some([r.width() as f64, r.height() as f64]), placed: true, ..Default::default() };
        space.change("New box", |c| c.things.0.push(umodo_formats::types::common::Thing::Good(th)));
        self.pick(&id);
        id
    }

    /// Keeps things where they are, although they belong to another tree from now on.
    fn pin(&self, space: &mut Space, names: &[&str]) {
        let l: Vec<Item> = names.iter().filter_map(|n| self.item(n)).cloned().collect();
        space.quietly(|c| {
            for i in l.iter().filter(|i| !i.file.is_empty() && !i.new) {
                set(c, i, |t| {
                    t.at = Some([i.r.min.x as f64, i.r.min.y as f64]);
                    t.size = t.size.or(Some([i.r.width() as f64, 0.0]));
                    t.placed = true;
                });
            }
        });
    }

    pub fn join(&mut self, space: &mut Space, docs: &mut Docs, parent: &str, child: &str) -> Result<(), String> {
        let no = |i: Option<&Item>| match i.map(|i| i.what) {
            Some(What::Space) => "A space can't be part of a stak yet",
            Some(What::Ui) => "Parts of apps have no file yet, so they can't be part of a stak here. Use a Link or a Plain wire",
            _ => "Only boxes can be wired into a tree",
        };
        let a = self.place(parent).ok_or_else(|| no(self.item(parent)))?;
        let b = self.place(child).ok_or_else(|| no(self.item(child)))?;
        // What is new gets its file now.
        for p in [&a, &b] {
            let mut l = p.page.borrow_mut();
            if l.doc.path.is_none() {
                l.doc.save()?;
            }
        }
        self.sync(space, docs);
        self.pin(space, &[parent, child]);
        let r = space.join(&a, &b);
        self.sync(space, docs);
        self.noted(space);
        r
    }

    /// Cuts a box out of its tree.
    pub fn unjoin(&mut self, space: &mut Space, docs: &mut Docs, child: &str) -> Result<(), String> {
        let c = self.place(child).ok_or("It isn't there any more")?;
        self.pin(space, &[child]);
        let r = space.cut(docs, &c);
        self.sync(space, docs);
        self.noted(space);
        self.pick(&r?);
        Ok(())
    }

    /// A new box under another one, with the caret in it.
    pub fn new_under(&mut self, ui: &Ui, space: &mut Space, parent: &str, at: Option<Pos2>) -> Result<String, String> {
        let a = self.place(parent).ok_or("Only boxes with a file can have others under them")?;
        let i = self.item(parent).cloned().ok_or("It isn't there any more")?;
        let mut l = a.page.borrow_mut();
        if let Some(why) = &l.doc.page.locked {
            return Err(why.clone());
        }
        if matches!(l.doc.form, Form::Markdown | Form::Code)
            && let Some(f) = l.doc.path.clone()
        {
            l.doc.become_of(Doc::shown(&f));
        }
        let up = if l.doc.page.get(a.key).is_some() { a.key } else { l.doc.page.blocks[0].key };
        let mut new = (0, 0);
        l.doc.page.change("New box", Sel::default(), |p| {
            let boxes = p.boxes();
            let Some(b) = boxes.iter().find(|b| b.key == up) else { return };
            let mut x = Block::new(Kind::Box, "");
            x.line.level = Some(b.level + 1);
            let k = p.put(b.end, x);
            new = (k, p.put(b.end + 1, Block::new(Kind::Text, "")));
        });
        let id = l.doc.page.get(new.0).and_then(|b| b.line.id.clone()).unwrap_or_default();
        drop(l);
        self.shut.remove(parent);
        let name = format!("{}#{id}", i.file);
        if let Some(p) = at {
            space.quietly(|c| Space::place(c, &i.file, Some(&id), |t| {
                t.at = Some([(p.x - 10.0).round() as f64, (p.y - 10.0).round() as f64]);
                t.placed = true;
            }));
        }
        let s = &mut self.sheets[i.sheet];
        s.edit.go(Spot::new(new.1, 0), ui.input(|i| i.time));
        s.edit.focus = true;
        ui.memory_mut(|m| m.request_focus(Id::unique(("sheet", s.id))));
        ui.ctx().request_repaint();
        self.pick(&name);
        Ok(name)
    }

    /// Deletes what is selected: a wire, or boxes with their files.
    pub fn delete(&mut self, space: &mut Space, docs: &mut Docs, trash: &dyn Fn(&Path) -> Result<(), String>) -> Result<usize, String> {
        match self.wire.take() {
            Some(Picked::Tree(n)) => return self.unjoin(space, docs, &n).map(|_| 1),
            Some(Picked::Line(n)) => {
                space.change("Delete wire", |c| { if n < c.wires.0.len() { c.wires.0.remove(n); } });
                return Ok(1);
            }
            None => {}
        }
        let l = self.chosen();
        let (files, things): (Vec<&String>, Vec<&String>) = l.iter().partition(|n| self.item(n).is_some_and(|i| !i.file.is_empty() && i.what != What::Space));
        let mut places: Vec<Place> = files.iter().filter_map(|n| self.place(n)).collect();
        // A screen goes with the file of what was drawn over it.
        let mut screens: Vec<&String> = vec![];
        for n in &things {
            if let Some(i) = self.item(n).filter(|i| i.what == What::Screen) && let Ok(page) = docs.get(&i.path) {
                let key = page.borrow().doc.page.blocks.first().map_or(0, |b| b.key);
                places.push(Place { page, key });
                screens.push(n);
            }
        }
        let ids: Vec<String> = things.iter().filter(|n| !screens.contains(n) && self.item(n).is_some_and(|i| i.what != What::Space)).map(|n| n.to_string()).collect();
        if let Some(d) = things.iter().filter_map(|n| self.item(n)).find(|i| i.what == What::Space) {
            return Err(format!("\"{}\" is a space of its own. Delete it in Explorer.", d.title));
        }
        if !ids.is_empty() {
            space.delete_things(&ids);
        }
        let mut r = Ok(());
        if !places.is_empty() {
            r = space.delete(&places, trash);
        }
        (self.selected, self.active, self.inside) = (vec![], None, None);
        self.sync(space, docs);
        self.noted(space);
        r.map(|_| l.len())
    }

    pub fn fold(&mut self, space: &mut Space, names: &[String]) {
        let l: Vec<Item> = names.iter().filter_map(|n| self.item(n)).cloned().collect();
        let on = l.iter().any(|i| !i.folded);
        space.change(if on { "Fold away" } else { "Open" }, |c| l.iter().for_each(|i| set(c, i, |t| t.fold = on.then_some(Fold::Closed))));
    }

    pub fn tint(&mut self, space: &mut Space, names: &[String], hue: Option<f32>) {
        let l: Vec<Item> = names.iter().filter_map(|n| self.item(n)).cloned().collect();
        let hue = hue.map(|h| h as f64);
        // The color of a box is in its page, so that it shows there too. That of anything else is only on the canvas.
        let (mut pages, mut rest): (Vec<(Shared, Vec<u64>)>, Vec<Item>) = (vec![], vec![]);
        for i in l {
            let page = self.sheets.get(i.sheet).and_then(|s| s.page.clone()).filter(|p| i.what == What::Box && p.borrow().doc.form == Form::Own && p.borrow().doc.page.locked.is_none());
            match page {
                Some(p) => {
                    if space.thing(&i.file, i.id.as_deref()).is_some_and(|t| t.tint.is_some()) {
                        rest.push(i.clone());
                    }
                    match pages.iter_mut().find(|x| Rc::ptr_eq(&x.0, &p)) { Some(x) => x.1.push(i.key), None => pages.push((p, vec![i.key])) }
                }
                None => rest.push(i),
            }
        }
        let in_page: Vec<&str> = rest.iter().filter(|i| pages.iter().any(|p| self.sheets.get(i.sheet).is_some_and(|s| s.page.as_ref().is_some_and(|q| Rc::ptr_eq(q, &p.0))))).map(|i| i.name.as_str()).collect();
        if !rest.is_empty() {
            space.change("Color", |c| rest.iter().for_each(|i| set(c, i, |t| t.tint = hue.filter(|_| !in_page.contains(&i.name.as_str())))));
        }
        for (p, keys) in pages {
            p.borrow_mut().doc.page.change("Color", Sel::default(), |p| p.blocks.iter_mut().filter(|b| keys.contains(&b.key)).for_each(|b| std::sync::Arc::make_mut(b).line.tint = hue));
        }
    }

    /// Another place or size for several at once.
    pub fn arrange(&mut self, space: &mut Space, what: &str, f: impl Fn(usize, &[Rect]) -> Rect) {
        let names = self.chosen();
        let l: Vec<Item> = names.iter().filter_map(|n| self.item(n)).cloned().collect();
        let r: Vec<Rect> = l.iter().map(|i| i.r).collect();
        space.change(what, |c| {
            for (n, i) in l.iter().enumerate() {
                let q = f(n, &r);
                set(c, i, |t| {
                    t.at = Some([q.min.x.round() as f64, q.min.y.round() as f64]);
                    t.placed = true;
                    if q.size() != i.r.size() {
                        t.size = Some([q.width().round() as f64, if i.what == What::File { 0.0 } else { q.height().round() as f64 }]);
                    }
                });
            }
        });
    }

    /// Lays a branch out anew: Umodo decides again where its boxes are.
    pub fn tidy(&mut self, space: &mut Space) {
        let names = self.chosen();
        let mut l: Vec<usize> = (0..self.items.len()).filter(|i| names.contains(&self.items[*i].name)).collect();
        let first = l.clone();
        let mut k = 0;
        while k < l.len() {
            let more: Vec<usize> = (0..self.items.len()).filter(|i| self.items[*i].parent == Some(l[k]) && !l.contains(i)).collect();
            l.extend(more);
            k += 1;
        }
        let l: Vec<Item> = l.into_iter().filter(|i| !first.contains(i) || self.items[*i].parent.is_some_and(|p| first.contains(&p))).map(|i| self.items[i].clone()).collect();
        space.change("Tidy up", |c| l.iter().filter(|i| i.id.is_some()).for_each(|i| set(c, i, |t| { t.at = None; t.placed = false; })));
    }

    /// Around the box, or one after the other.
    pub fn turn_growth(&mut self, space: &mut Space) {
        let Some(i) = self.active.as_ref().and_then(|a| self.item(a)) else { return };
        let mut i = i.clone();
        while let Some(p) = i.parent {
            i = self.items[p].clone();
        }
        let line = i.grows != Some(Grows::Line);
        let kids: Vec<Item> = self.items.iter().filter(|o| o.file == i.file && o.id.is_some()).cloned().collect();
        space.change(if line { "In a line" } else { "Around the box" }, |c| {
            set(c, &i, |t| t.grows = Some(if line { Grows::Line } else { Grows::Radial }));
            kids.iter().for_each(|k| set(c, k, |t| { t.at = None; t.placed = false; }));
        });
    }

    /// The next box in a direction.
    pub fn step(&mut self, dir: Vec2) {
        let from = self.active.as_ref().and_then(|a| self.item(a)).map_or(self.middle, |i| i.r.center());
        let me = self.active.clone();
        let score = |r: Rect| {
            let d = r.center() - from;
            let along = d.dot(dir);
            (along > 1.0).then(|| along + 2.2 * (d - dir * along).length())
        };
        let best = (0..self.items.len()).filter(|i| Some(&self.items[*i].name) != me.as_ref() && !self.items[*i].is_around() && !self.is_hidden(*i)).filter_map(|i| Some((score(self.items[i].r)?, i))).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, i)) = best {
            let (name, r) = (self.items[i].name.clone(), self.items[i].r);
            self.pick(&name);
            if !self.room.shrink(40.0).contains_rect(self.on_screen(r)) {
                self.go(r.center(), self.zoom);
            }
        }
    }

    /// The caret goes into the active box.
    pub fn enter(&mut self, ui: &Ui) {
        let Some(i) = self.active.as_ref().and_then(|a| self.item(a)).cloned() else { return };
        self.inside = Some(i.name.clone());
        if i.what != What::Box {
            return;
        }
        self.near(i.r);
        let s = &mut self.sheets[i.sheet];
        let Some(p) = &s.page else { return };
        let l = p.borrow();
        let page = &l.doc.page;
        let Some(b) = s.boxes.1.get(i.nth) else { return };
        let spot = page.blocks[b.own.clone()].iter().rev().find(|b| b.kind.is_text()).map_or(Spot::new(i.key, 0), |b| Spot { block: b.key, cell: b.cell_count() - 1, at: b.words(b.cell_count() - 1).map_or(0, |w| w.len()) });
        s.edit.go(spot, ui.input(|i| i.time));
        s.edit.focus = true;
        ui.memory_mut(|m| m.request_focus(Id::unique(("sheet", s.id))));
    }

    pub fn select_all(&mut self) {
        self.selected = (0..self.items.len()).filter(|i| !self.is_hidden(*i)).map(|i| self.items[i].name.clone()).collect();
        self.active = self.selected.last().cloned();
    }

    /// Does something to the text of the active box.
    pub fn text_does(&mut self, what: Do, now: f64) {
        if let Some((e, p)) = self.editor() {
            e.does(&mut p.borrow_mut().doc.page, what, now);
        }
    }
}

/// Changes what the canvas says about an item.
pub fn set(c: &mut Canvas, i: &Item, f: impl FnOnce(&mut Thing)) {
    if i.new {
        return;
    }
    if i.file.is_empty() {
        if let Some(t) = c.things.good_mut().find(|t| t.id == i.id && t.r#box.is_none()) {
            f(t);
        }
        return;
    }
    Space::place(c, &i.file, i.id.as_deref(), f);
}

fn raise(c: &mut Canvas, i: &Item) {
    let at = c.things.0.iter().position(|t| matches!(t, umodo_formats::types::common::Thing::Good(t) if if i.file.is_empty() { t.id == i.id && t.r#box.is_none() } else { crate::space::is(t, &i.file, i.id.as_deref()) }));
    if let Some(at) = at {
        let t = c.things.0.remove(at);
        c.things.0.push(t);
    }
}

fn sheet(e: &Entry, id: u64) -> Sheet {
    Sheet { name: e.name.clone(), path: e.path.clone(), page: None, wrong: None, edit: Editor::default(), boxes: (0, vec![]), high: HashMap::new(), links: (0, vec![]), steps: 0, id, new: None }
}

/// Which boxes of a page link to which files, and to which part of them.
pub fn links(d: &Doc, all: &[Entry]) -> Vec<(u64, PathBuf, Option<String>)> {
    let mut out = vec![];
    let mut key = 0;
    for b in &d.page.blocks {
        if b.kind == Kind::Box {
            key = b.key;
        }
        let texts = std::iter::once(&b.text).chain(b.cells.iter().flatten());
        for f in texts {
            for l in f.runs().iter().filter_map(|r| r.1.link.as_ref()) {
                let a = l.to.as_ref().and_then(|t| t.address()).unwrap_or("");
                let p = if let Some(n) = a.strip_prefix("name:") {
                    let n = n.rsplit('/').next().unwrap_or(n);
                    all.iter().find(|e| name_of(&e.path).eq_ignore_ascii_case(n) || e.path.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(n))).map(|e| e.path.clone())
                } else if a.is_empty() {
                    d.path.clone()
                } else {
                    match Address::read(a) {
                        Address::Web(_) | Address::Item(_) => None,
                        x => x.path(d.folder(), &|_: &str| None::<PathBuf>).and_then(|p| crate::file::same_page(&p)),
                    }
                };
                if let Some(p) = p {
                    out.push((key, p, l.part.clone()));
                }
            }
        }
    }
    out
}

/// How high a box is at that width.
fn measure(ui: &mut Ui, e: &mut Editor, p: &Page, b: &Boxed, wide: f32, form: Form, lend: &mut dyn Lend) -> f32 {
    if form == Form::Shown && b.own.len() == 2 {
        return lend.height(ui, &p.blocks[b.own.start + 1], wide);
    }
    let t = th(ui);
    let mut h = 0.0;
    e.mark();
    ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(-90000.0, -90000.0), vec2(wide, 10.0))).invisible(), |ui| {
        ui.set_clip_rect(Rect::NOTHING);
        h = contents(ui, &t, e, p, b, pos2(-90000.0, -90000.0), wide, 1.0, form, false, lend, &mut false, &mut vec![]);
    });
    e.begin();
    h
}

fn title_height(ui: &Ui, e: &Editor, p: &Page, b: &Boxed, wide: f32) -> f32 {
    let t = th(ui);
    let x = &p.blocks[b.own.start];
    draw::lay(ui, draw::job(&t, &e.ty(&t), Kind::Box, (b.level + 2).min(4), &x.text, wide - 2.0 * PAD)).size().y + 18.0
}

/// The title and the lines of a box. How high all of it is, at its real size.
#[allow(clippy::too_many_arguments)]
fn contents(ui: &mut Ui, t: &Theme, e: &mut Editor, p: &Page, b: &Boxed, at: Pos2, wide: f32, z: f32, form: Form, folded: bool, lend: &mut dyn Lend, taken: &mut bool, out: &mut Vec<Out>) -> f32 {
    let inner = wide - 2.0 * PAD;
    let mut y = at.y + 10.0 * z;
    let x = &p.blocks[b.own.start];
    let has = !x.text.is_empty() || e.sel.to.block == x.key && e.focus || folded;
    if matches!(form, Form::Markdown | Form::Code) {
        // The name of the file, small: what is in it has titles of its own.
        let g = metalcore::draw::line(ui, x.text.text(), FontId::new(t.small().size * z, t.small().family), t.c.text_2, (inner - 18.0) * z);
        icons::paint(ui.painter(), pos2(at.x + (PAD + 6.0) * z, y + g.size().y / 2.0), if form == Form::Code { "file-code" } else { "file-text" }, 12.0 * z, t.c.muted);
        let h = g.size().y;
        ui.painter().galley(pos2(at.x + (PAD + 17.0) * z, y), g, t.c.text_2);
        y += h + 6.0 * z;
    } else if has {
        y += e.title(ui, p, b, pos2(at.x + PAD * z, y), inner, z) + 5.0 * z;
    }
    e.top = (y - at.y) / z;
    if !folded && b.own.len() > 1 {
        y += e.body(ui, p, b, pos2(at.x + PAD * z, y), inner, z, lend, taken, out) + 5.0 * z;
    }
    ((y - at.y) / z + 6.0).max(38.0)
}

// ---- Lines.

fn along(c: &[Pos2; 4]) -> Vec<Pos2> {
    (0..=24)
        .map(|n| {
            let t = n as f32 / 24.0;
            let u = 1.0 - t;
            (c[0].to_vec2() * u * u * u + c[1].to_vec2() * 3.0 * u * u * t + c[2].to_vec2() * 3.0 * u * t * t + c[3].to_vec2() * t * t * t).to_pos2()
        })
        .collect()
}

fn middle(c: &[Pos2; 4]) -> Pos2 {
    along(c)[12]
}

fn distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let t = if d.length_sq() > 0.0 { ((p - a).dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + d * t)
}

fn crosses(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let side = |p: Pos2, q: Pos2, r: Pos2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

fn dashes(p: &Painter, l: &[Pos2], s: Stroke, on: f32, off: f32) {
    p.extend(Shape::dashed_line(l, s, on, off));
}

fn tip(p: &Painter, c: &[Pos2; 4], color: Color32, size: f32) {
    let l = along(c);
    let d = (c[3] - l[21]).normalized();
    if !d.is_finite() {
        return;
    }
    let n = vec2(-d.y, d.x);
    p.add(Shape::convex_polygon(vec![c[3], c[3] - d * size + n * size * 0.42, c[3] - d * size - n * size * 0.42], color, Stroke::NONE));
}

/// What a part of an app shows, in a word: the file or folder that it has open, or else its area.
fn shows(t: &umodo_formats::types::metal::Tiles<umodo_formats::types::work::Ui>) -> String {
    use umodo_formats::types::metal::Tiles::*;
    use umodo_formats::types::work::Ui;
    match t {
        Row(x) => x.row.first().map(|u| shows(&Slot(u.clone()))).unwrap_or_default(),
        Column(x) => x.column.first().map(|u| shows(&Slot(u.clone()))).unwrap_or_default(),
        Beside(x) => x.beside.first().map(shows).unwrap_or_default(),
        Stacked(x) => x.stacked.first().map(shows).unwrap_or_default(),
        Slot(Ui::App(a)) => metalcore::theme::pretty(a.app.as_deref().unwrap_or_default()),
        Slot(Ui::Area(a)) => {
            let named = |p: &str| umodo_formats::address::Address::read(p).name().to_string();
            a.opens.as_ref().and_then(|l| l.address()).map(named).unwrap_or_else(|| metalcore::theme::pretty(a.area.as_deref().unwrap_or_default()))
        }
    }
}
