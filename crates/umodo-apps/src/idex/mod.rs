//! Idex: text, files of any type and parts of any app, all in boxes. A page stacks them and reads as one document; a canvas
//! spreads them out.

pub mod lend;
mod board;
mod group;
mod look;
mod menu;
mod moving;
mod nodes;
mod overview;
mod paper;
mod parts;
mod side;
mod space_tree;
mod visit;
mod wiring;

use boxcore::canvasview::CanvasView;
use boxcore::edit::Editor;
use boxcore::file::{Doc, file_name, free, name_of, same_page};
use boxcore::flat::Goes;
use boxcore::page::{Block, Do, Kind, Page};
use boxcore::pageview::PageView;
use boxcore::space::{Docs, Kept, Shared, Space};
use egui::Ui;
use lend::Files;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use umodo_core::core;
use umodo_formats::types::text::Style;
use umodo_host::*;

pub(crate) struct Paper {
    pub page: Shared,
    pub view: PageView,
    /// Where it was before, and where it came back from.
    pub back: Vec<PathBuf>,
    pub forth: Vec<PathBuf>,
    said: String,
    /// The box that an area has jumped into, and the area; and the one whose part of an app has all the room.
    pub came: Option<(String, Area)>,
    pub full: Option<String>,
    /// The space that it is in, and the path that it was looked for with.
    pub space: Option<Rc<RefCell<Space>>>,
    at: Option<PathBuf>,
    /// Whose look is set in "Page View", and what was set there for the whole space.
    pub whose: look::Whose,
    looks: Vec<look::Dressed>,
    again: Vec<look::Dressed>,
}

impl Paper {
    fn new(page: Shared) -> Paper {
        Paper { page, view: PageView::default(), back: vec![], forth: vec![], said: String::new(), came: None, full: None, space: None, at: None, whose: Default::default(), looks: vec![], again: vec![] }
    }
}

pub(crate) struct Board {
    pub space: Rc<RefCell<Space>>,
    pub view: CanvasView,
    /// Its folder was made just now. It gets the name of the first box, or goes away again.
    pub fresh: bool,
    said: String,
    /// Go to this box as soon as it is there: a file, and a box in it.
    pub to: Option<(PathBuf, Option<String>)>,
    pub came: Option<(String, Area)>,
    pub full: Option<String>,
}

pub(crate) enum Surface {
    Page(Paper),
    Canvas(Box<Board>),
}

/// What the panels are about: a page, and the box in it that is active.
#[derive(Clone)]
pub(crate) struct At {
    pub page: Shared,
    pub key: u64,
}

#[derive(Default)]
pub struct Idex {
    pub(crate) docs: Docs,
    pub(crate) spaces: Vec<Weak<RefCell<Space>>>,
    pub(crate) all: HashMap<Area, Surface>,
    pub(crate) files: Files,
    pub(crate) editors: HashMap<u64, Editor>,
    pub(crate) menu: menu::Menu,
    pub(crate) side: side::Side,
    pub(crate) over: overview::Overview,
    /// The page or canvas that was used last.
    pub(crate) last: Option<Area>,
    /// What was used, the last one first, and the boxes that areas have dived out of.
    was: Vec<visit::Was>,
    came: HashMap<Area, visit::Came>,
    /// How many boxes there were that were only there for now.
    count: usize,
    /// Doos and controls in boxes, and what flows between them.
    pub(crate) nodes: nodes::Nodes,
    /// Pages and canvases on their way to each other.
    moving: moving::Moving,
    /// The files that pages went to last because they were chosen in a list.
    follows: HashMap<Area, String>,
}

pub(crate) const STYLES: [(&str, &str, &str, &str, Style); 6] = [
    ("bold", "bold", "Bold", "Ctrl+B", Style::Bold),
    ("italic", "italic", "Italic", "Ctrl+I", Style::Italic),
    ("underline", "underline", "Underline", "Ctrl+U", Style::Underlined),
    ("strike", "strikethrough", "Strikethrough", "Ctrl+Shift+X", Style::Struck),
    ("highlight", "highlighter", "Highlight", "Ctrl+Shift+H", Style::Marked),
    ("code-style", "code", "Code", "Ctrl+E", Style::Code),
];

impl Idex {
    pub(crate) fn board(&mut self, a: Area) -> Option<&mut Board> {
        match self.all.get_mut(&a) { Some(Surface::Canvas(b)) => Some(b), _ => None }
    }
    pub(crate) fn paper(&mut self, a: Area) -> Option<&mut Paper> {
        match self.all.get_mut(&a) { Some(Surface::Page(b)) => Some(b), _ => None }
    }

    /// The active box of an area.
    pub(crate) fn at(&self, a: Area) -> Option<At> {
        match self.all.get(&a)? {
            Surface::Page(p) => {
                let key = p.view.active.unwrap_or_else(|| p.page.borrow().doc.page.blocks.first().map_or(0, |b| b.key));
                Some(At { page: p.page.clone(), key })
            }
            Surface::Canvas(b) => {
                let p = b.view.place(b.view.active.as_deref()?)?;
                Some(At { page: p.page, key: p.key })
            }
        }
    }

    /// Does something with the caret of an area and the page that it is in.
    pub(crate) fn edit<R>(&mut self, a: Area, f: impl FnOnce(&mut Editor, &mut Page) -> R) -> Option<R> {
        match self.all.get_mut(&a)? {
            Surface::Page(p) => Some(f(&mut p.view.edit, &mut p.page.borrow_mut().doc.page)),
            Surface::Canvas(b) => {
                let (e, p) = b.view.editor()?;
                let r = f(e, &mut p.borrow_mut().doc.page);
                Some(r)
            }
        }
    }

    /// The space that an area shows, or that its page is in.
    pub(crate) fn space_of(&self, a: Area) -> Option<PathBuf> {
        match self.all.get(&a)? {
            Surface::Page(p) => { let l = p.page.borrow(); Space::of(l.doc.path.as_deref().unwrap_or(&l.doc.home)) }
            Surface::Canvas(b) => Some(b.space.borrow().root.clone()),
        }
    }

    pub(crate) fn space(&mut self, root: &Path) -> Result<Rc<RefCell<Space>>, String> {
        let s = self.known(root)?;
        if s.try_borrow().is_ok_and(|s| s.looked().is_none()) {
            s.borrow_mut().look(true);
        }
        Ok(s)
    }

    /// The same without a look at what is in its folder.
    fn known(&mut self, root: &Path) -> Result<Rc<RefCell<Space>>, String> {
        self.spaces.retain(|s| s.strong_count() > 0);
        if let Some(s) = self.spaces.iter().filter_map(Weak::upgrade).find(|s| s.borrow().root == root) {
            return Ok(s);
        }
        let s = Rc::new(RefCell::new(Space::begin(root)?));
        self.spaces.push(Rc::downgrade(&s));
        Ok(s)
    }

    // ---- Opening.

    pub(crate) fn show_page(&mut self, cx: &mut Cx, area: Area, p: &Path) -> bool {
        match self.docs.get(p) {
            Ok(page) => {
                self.all.insert(area, Surface::Page(Paper::new(page)));
                self.said(cx, area);
                cx.changed(area);
                true
            }
            Err(e) => {
                cx.toast("file-x", e);
                false
            }
        }
    }

    fn show_canvas(&mut self, cx: &mut Cx, area: Area, root: Option<&Path>, to: Option<(PathBuf, Option<String>)>) {
        let (root, fresh) = match root {
            Some(r) => (r.to_path_buf(), false),
            None => {
                let r = (1..).map(|n| core().home.spaces().join(format!("space-{n}"))).find(|p| !p.exists()).unwrap();
                if let Err(e) = Space::make(&r) {
                    cx.toast("folder-x", e);
                    return;
                }
                (r, true)
            }
        };
        if !root.join("_space").is_dir() && let Err(e) = Space::make(&root) {
            cx.toast("folder-x", e);
            return;
        }
        match self.space(&root) {
            Ok(space) => {
                self.all.insert(area, Surface::Canvas(Box::new(Board { space, view: CanvasView::default(), fresh, said: String::new(), to, came: None, full: None })));
                self.said(cx, area);
                cx.changed(area);
            }
            Err(e) => cx.toast("folder-x", e),
        }
    }

    /// Draws on a drawdoo of the screen, on the canvas of this area.
    fn screen_on(&mut self, cx: &mut Cx, area: Area, file: &Path) {
        let Some(b) = self.board(area) else { return };
        let name = b.space.borrow().called(file);
        b.view.comes = Some((name, screen_of(file)));
        cx.say(Say::Focus(area));
    }

    /// The same, on the canvas of its space, wherever that is.
    pub(crate) fn draw_on(&mut self, cx: &mut Cx, file: &Path) {
        let root = Space::of(file).or_else(|| file.parent().map(Path::to_path_buf)).unwrap_or_default();
        let there = self.all.iter().find_map(|(a, s)| matches!(s, Surface::Canvas(b) if b.space.borrow().root == root).then_some(*a));
        match there {
            Some(a) => self.screen_on(cx, a, file),
            None => cx.open("canvas", How::Best, None, json!({ "path": root, "screen": file })),
        }
    }

    /// What the tab of an area says.
    fn said(&mut self, cx: &mut Cx, area: Area) {
        let Some(s) = self.all.get_mut(&area) else { return };
        let (new, icon, was) = match s {
            Surface::Page(p) => {
                let l = p.page.borrow();
                let n = l.doc.path.as_ref().map_or("Page".to_string(), |f| if l.doc.page.title().is_empty() { name_of(f) } else { l.doc.page.title() });
                (n, "file-text", &mut p.said)
            }
            Surface::Canvas(b) => (if b.fresh { "Canvas".to_string() } else { b.space.borrow().name() }, "shapes", &mut b.said),
        };
        if *was != new {
            *was = new.clone();
            cx.title(area, new, icon);
        }
    }

    // ---- Keeping.

    /// Writes down what has been still for a moment, and takes in what others wrote.
    pub(crate) fn keep(&mut self, cx: &mut Cx, all: bool) {
        for l in self.docs.all() {
            let Ok(mut l) = l.try_borrow_mut() else { continue };
            // The first box of a new page makes a space for it.
            if l.doc.path.is_none() && !l.doc.dead && !l.doc.page.is_empty() && l.doc.home == core().home.spaces() {
                let words = file_name(&l.doc.page.title()).or_else(|| l.doc.page.blocks.iter().map(|b| b.text.text()).find_map(file_name));
                let root = free(&core().home.spaces(), &words.unwrap_or("space-1".into()), "");
                match Space::make(&root) {
                    Ok(()) => l.doc.home = root,
                    Err(e) => cx.toast("folder-x", e),
                }
            }
            let was = l.doc.path.clone();
            match l.keep(all) {
                Kept::Trouble(e) => cx.toast("triangle-alert", e),
                Kept::Renamed => {
                    let now = l.doc.path.clone();
                    drop(l);
                    // Whoever has it open says its new name.
                    let l: Vec<Area> = self.all.iter().filter(|(_, s)| matches!(s, Surface::Page(p) if p.page.try_borrow().is_ok_and(|p| p.doc.path == now))).map(|a| *a.0).collect();
                    l.into_iter().for_each(|a| cx.changed(a));
                    if let (Some(a), Some(b)) = (was, now) {
                        for s in self.spaces.iter().filter_map(Weak::upgrade) {
                            let Ok(mut s) = s.try_borrow_mut() else { continue };
                            if a.starts_with(&s.root) {
                                let (x, y) = (s.called(&a), s.called(&b));
                                s.renamed(&x, &y);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        for s in self.spaces.iter().filter_map(Weak::upgrade) {
            let Ok(mut s) = s.try_borrow_mut() else { continue };
            if let Err(e) = s.save(all) {
                cx.toast("triangle-alert", e);
            }
            if s.freshen() {
                cx.waker.wake();
            }
        }
        let l: Vec<Area> = self.all.keys().copied().collect();
        for a in l {
            self.settle(a);
            self.said(cx, a);
        }
    }

    /// A new space gets the name of the first thing in it.
    fn settle(&mut self, a: Area) {
        let Some(Surface::Canvas(b)) = self.all.get_mut(&a) else { return };
        if !b.fresh || b.view.text_has_focus() {
            return;
        }
        let mut s = b.space.borrow_mut();
        let Some(name) = s.entries.first().map(|e| name_of(&e.path)) else { return };
        b.fresh = false;
        let to = free(&core().home.spaces(), &name, "");
        if s.save(true).is_ok() && std::fs::rename(&s.root, &to).is_ok() {
            let was = s.root.clone();
            s.moved_to(&to);
            for l in self.docs.all() {
                if let Ok(mut l) = l.try_borrow_mut() {
                    l.doc.moved_to(&was, &to);
                }
            }
        }
    }

    // ---- Links.

    pub(crate) fn follow(&mut self, cx: &mut Cx, area: Area, from: &Shared, g: &Goes, new: bool) {
        let folder = from.borrow().doc.folder().to_path_buf();
        let to = g.to.as_ref().and_then(|t| t.address()).unwrap_or("").to_string();
        let part = g.part.clone().unwrap_or_default();
        if to.starts_with("http") || to.contains("://") {
            if let Err(e) = core().sys.open(&to) {
                cx.toast("triangle-alert", e);
            }
            return;
        }
        let p = match to.strip_prefix("name:") {
            _ if to.is_empty() => from.borrow().doc.path.clone(),
            Some(n) => lend::find(&folder, n),
            None => umodo_formats::address::Address::read(&to).path(&folder, &lend::places).and_then(|p| same_page(&p)),
        };
        match p {
            Some(p) => self.go(cx, area, &p, &part, new),
            None => cx.toast("file-question", format!("{} isn't there", to.trim_start_matches("name:"))),
        }
    }

    /// Goes to a file, or a part of it, here or in a tab of its own.
    pub(crate) fn go(&mut self, cx: &mut Cx, area: Area, p: &Path, part: &str, new: bool) {
        if p.is_dir() && p.join("_space").is_dir() {
            return cx.open("canvas", if new { How::Tab } else { How::Best }, Some(area), json!({ "path": p }));
        }
        let page = !matches!(self.docs.get(p).map(|d| d.borrow().doc.form), Ok(boxcore::file::Form::Shown) | Err(_));
        let id = part.strip_prefix("box=").map(str::to_string);
        if new {
            if page { cx.open("page", How::Tab, Some(area), json!({ "path": p, "part": part })) } else { cx.open_file(&p.to_string_lossy(), How::Tab, Some(area)) }
            return;
        }
        match self.all.get_mut(&area) {
            Some(Surface::Canvas(b)) => {
                let s = b.space.borrow();
                if p.starts_with(&s.root) {
                    drop(s);
                    b.to = Some((p.into(), id));
                } else if page {
                    drop(s);
                    cx.open("page", How::Best, Some(area), json!({ "path": p, "part": part }));
                } else {
                    cx.open_file(&p.to_string_lossy(), How::Best, Some(area));
                }
            }
            Some(Surface::Page(a)) => {
                let was = a.page.borrow().doc.path.clone();
                if was.as_deref() != Some(p) {
                    if !page {
                        return cx.open_file(&p.to_string_lossy(), How::Best, Some(area));
                    }
                    let (back, forth) = (std::mem::take(&mut a.back), std::mem::take(&mut a.forth));
                    if !self.show_page(cx, area, p) {
                        return;
                    }
                    if let Some(a) = self.paper(area) {
                        a.back = back;
                        a.back.extend(was);
                        drop(forth);
                    }
                }
                self.to_part(cx, area, part);
            }
            None => {}
        }
    }

    pub(crate) fn to_part(&mut self, cx: &mut Cx, area: Area, part: &str) {
        if part.is_empty() {
            return;
        }
        let Some(a) = self.paper(area) else { return };
        let l = a.page.borrow();
        if let Some(k) = part.strip_prefix("title-of=").and_then(|t| overview::title_at(&l.doc.page, t)) {
            (a.view.to, a.view.active) = (Some(k), l.doc.page.box_of(k));
            return;
        }
        match moving::box_in(&l.doc.page, part) {
            Some(k) => (a.view.to, a.view.active) = (Some(k), Some(k)),
            None => cx.toast("link-2-off", "What it points to isn't there any more"),
        }
    }

    /// Page to canvas, or canvas to page.
    pub(crate) fn slide(&mut self, cx: &mut Cx, area: Area, only: bool) {
        self.keep(cx, true);
        match self.all.get(&area) {
            Some(Surface::Canvas(b)) => {
                let Some(i) = b.view.active.as_deref().and_then(|n| b.view.item(n)) else { return cx.toast("file-text", "Click a box first: its page comes in") };
                if i.what == boxcore::canvasview::What::Space {
                    return cx.open("canvas", How::Best, Some(area), json!({ "path": i.path }));
                }
                if i.file.is_empty() {
                    return cx.toast("file-text", "This has no page: it is only on the canvas");
                }
                let part = i.id.as_ref().map_or(String::new(), |id| format!("box={id}"));
                let state = json!({ "path": i.path, "part": part, "only": only, "slid": true });
                let about = b.view.place(&i.name).map(|p| (p.page, p.key));
                self.sets(cx, area, "page", state, about);
            }
            Some(Surface::Page(p)) => {
                let l = p.page.borrow();
                let Some(at) = l.doc.path.clone() else { return cx.toast("shapes", "An empty page has no canvas yet") };
                let root = Space::of(&at).unwrap_or_else(|| l.doc.home.clone());
                let key = p.view.active.unwrap_or(l.doc.page.blocks[0].key);
                let id = l.doc.page.get(key).and_then(|b| b.line.id.clone());
                let about = Some((p.page.clone(), key));
                drop(l);
                self.sets(cx, area, "canvas", json!({ "path": root, "show": at, "box": id, "slid": true }), about);
            }
            None => {}
        }
    }

    // ---- Adding.

    /// Puts a new line, or a new box with it, where things are added: below the active box of a page, or in the middle of the
    /// canvas.
    pub(crate) fn add(&mut self, ui: &Ui, cx: &mut Cx, area: Area, b: Option<Block>, at: Option<egui::Pos2>) {
        let now = ui.input(|i| i.time);
        // A node is all that its box holds.
        let node = b.as_ref().is_some_and(|b| b.kind == Kind::Metal || b.line.file.as_ref().and_then(|f| f.address()).is_some_and(|a| b.kind == Kind::Embed && umodo_core::doos::is_one(Path::new(&umodo_formats::address::Address::read(a).name()))));
        let does = |b: Block| if node { Do::Alone(Box::new(b)) } else { Do::Insert(vec![b]) };
        match self.all.get_mut(&area) {
            Some(Surface::Page(p)) => {
                let mut l = p.page.borrow_mut();
                let page = &mut l.doc.page;
                let e = &mut p.view.edit;
                // Into an empty box, else into a new one.
                let key = p.view.active.unwrap_or(page.blocks[0].key);
                let empty = page.boxes().iter().find(|x| x.key == key).is_some_and(|x| page.blocks[x.own.start + 1..x.own.end].iter().all(|b| b.text.is_empty() && matches!(b.kind, Kind::Text | Kind::Empty)));
                if !empty {
                    e.go(boxcore::page::Spot::new(key, 0), now);
                    e.does(page, Do::NewBox(Box::new(Block::new(Kind::Box, ""))), now);
                } else if let Some(x) = page.boxes().iter().find(|x| x.key == key).filter(|x| x.own.len() > 1) {
                    e.go(boxcore::page::Spot::new(page.blocks[x.own.start + 1].key, 0), now);
                }
                if let Some(b) = b {
                    e.does(page, does(b), now);
                }
            }
            Some(Surface::Canvas(c)) => {
                let wide = match b.as_ref().map(|b| b.kind) { Some(Kind::Embed) if node => 320.0, Some(Kind::Table | Kind::Embed) => 380.0, _ => 280.0 };
                let mid = at.unwrap_or_else(|| c.view.free(egui::Rect::from_min_size(c.view.middle - egui::vec2(wide / 2.0, 40.0), egui::vec2(wide, 0.0))).min);
                c.view.new_box(ui, &c.space.borrow(), &mut self.docs, egui::Rect::from_min_size(mid, egui::vec2(wide, 0.0)));
                if let (Some(b), Some((e, p))) = (b, c.view.editor()) {
                    e.does(&mut p.borrow_mut().doc.page, does(b), now);
                    if node {
                        e.focus = false;
                        ui.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
                    }
                }
            }
            None => {}
        }
        cx.changed(area);
    }

    /// A box that shows a file.
    pub(crate) fn embed(&self, area: Area, p: &Path) -> Block {
        let mut b = Block::new(Kind::Embed, name_of(p).as_str());
        let from = match self.all.get(&area) {
            Some(Surface::Page(a)) => a.page.borrow().doc.folder().to_path_buf(),
            Some(Surface::Canvas(c)) => c.space.borrow().root.clone(),
            None => PathBuf::new(),
        };
        b.line.file = Some(umodo_formats::types::common::Link::At(umodo_formats::address::Address::from_to(&from, p).to_string()));
        b
    }

    pub(crate) fn add_file(&mut self, ui: &Ui, cx: &mut Cx, area: Area, p: &Path, at: Option<egui::Pos2>) {
        // What is in the space already is shown, not added once more.
        if let Some(c) = self.board(area)
            && p.starts_with(&c.space.borrow().root)
        {
            c.to = Some((p.into(), None));
            return;
        }
        let b = self.embed(area, p);
        self.add(ui, cx, area, Some(b), at);
    }

    pub(crate) fn add_part(&mut self, ui: &Ui, cx: &mut Cx, area: Area, app: &str, kind: &str, state: &Value, at: Option<egui::Pos2>) {
        use umodo_formats::types::work::{Area as Part, Ui as Uis};
        let title = core().app(app).map_or(app.to_string(), |m| m.area(kind.split('/').next().unwrap_or("")).map_or(m.title.clone(), |a| a.title.clone()));
        let from = match self.all.get(&area) {
            Some(Surface::Page(a)) => a.page.borrow().doc.folder().to_path_buf(),
            Some(Surface::Canvas(c)) => c.space.borrow().root.clone(),
            None => return,
        };
        let mut part = Part::default();
        let (k, s) = kind.split_once('/').unwrap_or((kind, ""));
        parts::write(&mut part, &parts::Shown { app: app.into(), kind: k.into(), section: s.into(), state: state.clone() }, &from);
        let part = Uis::Area(Box::new(part));
        match self.all.get_mut(&area) {
            Some(Surface::Canvas(c)) => {
                let size = egui::vec2(520.0, 340.0);
                let mid = at.unwrap_or_else(|| c.view.free(egui::Rect::from_min_size(c.view.middle - size / 2.0, size)).min).round();
                c.view.new_parts(&mut c.space.borrow_mut(), part, egui::Rect::from_min_size(mid, size));
            }
            Some(Surface::Page(_)) => {
                let mut b = Block::new(Kind::Embed, title.as_str());
                b.line.ui = Some(part);
                b.line.height = Some(340.0);
                self.add(ui, cx, area, Some(b), None);
            }
            None => {}
        }
        cx.changed(area);
    }
}

impl App for Idex {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("idex", "Idex", "notebook-pen", 262.0, "Text, files and parts of apps in boxes, as a page or on a canvas");
        m.areas = vec![
            AreaKind::new("page", "Page", "file-text", "Boxes one below the other, read as one document")
                .panel(Panel::at(Edge::Top).with(Division::bar("search").off()).with(Division::bar("text")))
                .panel(Panel::at(Edge::Left).with(Division::new(210.0, &["add"]).inactive(&["outline"])).closed())
                .panel(Panel::at(Edge::Right).with(Division::new(230.0, &["box", "links"]).inactive(&["history"])).closed())
                .panel(Panel::at(Edge::Bottom).with(Division::bar("page-view")))
                .takes(&["file"])
                .tiles(),
            AreaKind::new("canvas", "Canvas", "shapes", "Boxes spread out, with wires between them")
                .bare()
                .panel(Panel::at(Edge::Top).with(Division::bar("search").off()).with(Division::bar("text").off()))
                .panel(Panel::at(Edge::Left).with(Division::new(210.0, &["add", "wires"])).closed())
                .panel(Panel::at(Edge::Right).with(Division::new(230.0, &["box", "links"]).inactive(&["history"])).closed())
                .panel(Panel::at(Edge::Bottom).with(Division::bar("tools")).with(Division::bar("canvas-view").off()))
                .tiles(),
        ];
        m.panels = vec![Panel::at(Edge::Right).with(Division::new(270.0, &["overview"]).hidden(&["infos"]))];
        m.sections = vec![
            Section::new("search", "Search and Replace", "search", "Finds words in all boxes").bare(),
            Section::new("text", "Text", "type", "How words and lines look").bare(),
            Section::new("outline", "Outline", "list-tree", "The boxes and titles of this page").fills(),
            Section::new("add", "Add", "plus", "Everything that a box can hold").fills(),
            Section::new("wires", "Wires", "waypoints", "Which wire a drag from the edge of a box makes"),
            Section::new("box", "Box", "square-pen", "What the active box is, and how it looks"),
            Section::new("links", "Links", "link", "What points here, and where this points to").fills(),
            Section::new("history", "History", "history", "How the page was before").fills(),
            Section::new("page-view", "Page View", "file-sliders", "How the page looks").bare(),
            Section::new("tools", "Tools", "wrench", "What is needed most for what is selected").bare(),
            Section::new("canvas-view", "Canvas View", "grid-3x3", "How the canvas is looked at").bare(),
            Section::new("overview", "Overview", "folder-tree", "Everything in the space, as a tree").fills().many(),
            Section::new("infos", "Info Selector", "list-checks", "Which infos the Overview shows, and where").fills(),
        ];
        m.start = "page".into();
        m.accepts = Accepts::Any;
        m.contexts = vec![
            Context::new("in-box", "Inside a box", "Only one box is shown, as large as the area"),
            Context::new("several", "Several boxes", "More than one box is selected"),
            Context::new("caret-in-stak", "Caret in a text", "The caret is in the text of a page or a box"),
            Context::new("on-wire", "On a wire", "A wire is selected"),
            Context::new("active", "A box is active", "A box is active, but its text isn't: text, file, area, app, node or nothing"),
        ];
        let c = |n: &str, t: &str, i: &str, k: &[&str]| Command::new(n, t, i, k);
        m.commands = vec![
            c("undo", "Undo", "undo-2", &["Ctrl+Z"]).group("Edit"),
            c("redo", "Redo", "redo-2", &["Ctrl+Y", "Ctrl+Shift+Z"]).group("Edit"),
            c("search", "Search", "search", &["Ctrl+F"]).group("Edit"),
            c("leave", "Leave the text", "log-out", &["Escape"]).group("Boxes").quiet(),
            c("enter", "Into the active box", "text-cursor-input", &["Enter", "E"]).group("Boxes").when("!core:tiling"),
            c("new-box", "New box below", "square-plus", &["Ctrl+Enter"]).group("Boxes"),
            c("new-beside", "New box beside", "columns-2", &["Ctrl+Shift+Enter"]).group("Boxes"),
            c("divide", "Divide the box here", "scissors", &["Ctrl+Shift+D"]).group("Boxes"),
            c("box-up", "Move the box up", "arrow-up", &["Alt+Up", "Alt+W"]).group("Boxes"),
            c("box-down", "Move the box down", "arrow-down", &["Alt+Down", "Alt+S"]).group("Boxes"),
            c("box-out", "Out of its parent", "chevron-left", &["Alt+Shift+Left", "Alt+A"]).group("Boxes"),
            c("box-in", "Into the box before it", "chevron-right", &["Alt+Shift+Right", "Alt+D"]).group("Boxes"),
            c("go-up", "To the box above", "arrow-big-up", &["W"]).group("Boxes").quiet(),
            c("go-left", "To the box on the left, on a page to its parent", "arrow-big-left", &["A"]).group("Boxes").quiet(),
            c("go-down", "To the box below", "arrow-big-down", &["S"]).group("Boxes").quiet(),
            c("go-right", "To the box on the right, on a page to its first child", "arrow-big-right", &["D"]).group("Boxes").quiet(),
            c("rename", "Rename", "pencil", &["F2"]).group("Boxes").when("!core:tiling").about("What is selected in the Overview, or on the canvas"),
            c("delete", "Delete", "trash-2", &["Delete", "X"]).group("Boxes").when("!core:tiling").about("Boxes with their files, or the wire that is selected"),
            c("slide", "Slide to the canvas or to its page", "panel-bottom-open", &[]).group("View"),
            c("dive", "Dive into the box", "log-in", &[]).group("View"),
            c("back", "Back", "arrow-left", &["Alt+Left"]).group("View").area("page"),
            c("forth", "Forth", "arrow-right", &["Alt+Right"]).group("View").area("page"),
            c("link", "Link", "link", &["Ctrl+K"]).group("Text"),
            c("add", "Add anything", "plus", &["Shift+A"]).group("Boxes").when("!core:tiling"),
            c("name-version", "Name this version", "flag", &["Ctrl+S"]).group("Edit"),
            c("tiling", "Tiling mode", "layout-dashboard", &[]).group("View").about("Bullets that add slots, panes and boxes, or divide them. A tap on Shift does the same"),
            // Nothing is typed meanwhile, so these two take no letter away from a text. Menus has the same keys.
            c("even", "Slots alike", "equal", &["E"]).group("Tiling").when("core:tiling").about("All slots of the active pane are as wide, or as high"),
            c("fit-slots", "Slots as large as their content", "fold-horizontal", &["F"]).group("Tiling").when("core:tiling").about("Each slot of the active pane gets as much room as what is in it needs"),
            c("fit", "Fit", "scan", &["Shift+Z"]).group("View").area("canvas").about("All of it, or what is selected"),
            c("frame", "Frame around the selection", "frame", &["G"]).group("Boxes").area("canvas").when("!core:tiling"),
            // Umodo's own hotkeys have CapsLock+F for it: assets/hotkeys/umodo.ukeys.
            c("draw", "Draw on the canvas", "pencil", &["P"]).group("Boxes").area("canvas").when("!core:tiling").about("As over the desktop, with Drawdoo. Esc: no more"),
            c("lock", "Lock in Place", "pin", &["L"]).group("View").area("canvas").when("!core:tiling"),
            c("select-all", "Select all", "box-select", &["Ctrl+A"]).group("Edit").area("canvas"),
            c("tidy", "Tidy up", "network", &[]).group("Boxes").area("canvas"),
            c("run-node", "Run or stop the node", "play", &["Ctrl+Enter"]).group("Nodes").when("boxcore:active/node"),
            c("run-to-here", "Run all up to here", "list-start", &["Ctrl+Shift+Enter"]).group("Nodes").when("boxcore:active/node").about("All that something flows from into this node, and then the node"),
            c("keep-result", "Keep the result", "snowflake", &[]).group("Nodes").when("boxcore:active/node").about("Runs it no more by itself, even if its inputs change"),
            c("make-group", "Make doo group", "workflow", &[]).group("Nodes").when("boxcore:active/node").about("One doo out of all that are selected"),
            c("new-page", "New page", "file-plus-2", &["Ctrl+N"]).group("New"),
            c("new-canvas", "New canvas", "square-plus", &["Ctrl+Shift+N"]).group("New").about("A new space with nothing in it"),
            c("draw-on", "Draw on a screen", "monitor", &[]).group("New").about("What was drawn over the screen goes on on a canvas").quiet(),
        ];
        m.commands.extend(STYLES.iter().map(|s| Command::new(s.0, s.2, s.1, &[s.3]).group("Text")));
        m.settings = vec![
            Setting::new("Pages", "numbers", "Numbers on boxes", "1.2.3 before each title, as far as the boxes go", SetBy::Switch, json!(false)),
            Setting::new("Pages", "wide", "Width of the text", "How wide a page is at most", SetBy::Number { min: 400.0, max: 1600.0, step: 20.0, unit: "px".into() }, json!(760)),
            Setting::new("Pages", "remember-scroll", "Remember scroll", "What jumps to a page gets its box where the page was read last. Without it, at the end", SetBy::Switch, json!(true)),
            Setting::new("Canvas", "canvas-numbers", "Numbers on boxes", "1.2.3 at the corner of boxes that belong together", SetBy::Switch, json!(true)),
            Setting::new("Canvas", "snap", "Snap to dots", "Boxes keep to the dots while they are dragged. Ctrl does the opposite", SetBy::Switch, json!(false)),
            Setting::new("Canvas", "far", "Icons from far away", "Below this zoom, all boxes together become an icon with a name", SetBy::Number { min: 5.0, max: 80.0, step: 5.0, unit: "%".into() }, json!(30)),
        ];
        m.tips = vec!["Ctrl+Enter: new box".into(), "# and a space: a box with a title".into(), "Alt and the wheel: page or canvas".into()];
        m
    }

    fn open(&mut self, cx: &mut Cx, area: Area, kind: &str, state: &Value) {
        let get = |k: &str| state[k].as_str().filter(|s| !s.is_empty());
        // What a workspace names is told from your-stuff, so it is found on another device too.
        let p = ["path", "file", "opens"].iter().find_map(|k| get(k)).map(|p| core().home.stuff().join(p));
        self.last = Some(area);
        if let Some(s) = get("follows") {
            self.follows.insert(area, s.into());
        }
        self.over.load(&state["overview"]);
        let slid = state["slid"] == json!(true);
        if slid {
            self.slid(kind == "canvas");
            if self.comes(cx, area) {
                return;
            }
        }
        if state["jump"].is_object() {
            return self.jumped(cx, area, kind == "canvas", &state["jump"]);
        }
        if kind == "canvas" {
            // A file stands for the space around it.
            let root = p.as_ref().and_then(|p| Space::of(p).or_else(|| if p.is_dir() { Some(p.clone()) } else { p.parent().map(Path::to_path_buf) }));
            let to = get("show").map(PathBuf::from).or(p.filter(|p| p.is_file()));
            self.show_canvas(cx, area, root.as_deref(), to.map(|t| (t, get("box").map(str::to_string))));
            let at = &state["at"];
            if let (Some(x), Some(y), Some(z), Some(b)) = (at["middle"][0].as_f64(), at["middle"][1].as_f64(), at["zoom"].as_f64(), self.board(area)) {
                b.view.look_at(egui::pos2(x as f32, y as f32), z as f32);
            }
            self.guests_from_json(area, &state["guests"]);
            // A drawdoo of the screen is drawn on here.
            if let Some(f) = get("screen") {
                self.screen_on(cx, area, &core().home.stuff().join(f));
            }
            if slid {
                self.begins(area);
            }
            return;
        }
        match p {
            Some(p) => {
                if self.show_page(cx, area, &p) {
                    self.to_part(cx, area, get("part").unwrap_or(""));
                    if state["only"] == json!(true) && let Some(a) = self.paper(area) {
                        a.view.only = a.view.active;
                    }
                }
                if slid {
                    self.begins(area);
                }
            }
            None => {
                let page = self.docs.put(Doc::new(&get("in").map_or(core().home.spaces(), PathBuf::from)));
                cx.title(area, "Page", "file-text");
                self.all.insert(area, Surface::Page(Paper { said: "Page".into(), ..Paper::new(page) }));
            }
        }
    }

    fn close(&mut self, cx: &mut Cx, area: Area) {
        self.keep(cx, true);
        self.used(area, false);
        if !self.leaves(area)
            && let Some(Surface::Canvas(b)) = self.all.remove(&area)
            && b.fresh
        {
            // Nothing came of it.
            let root = b.space.borrow().root.clone();
            if b.space.borrow().entries.is_empty() && b.space.borrow().canvas().things.good().next().is_none() {
                let _ = std::fs::remove_dir_all(root.join("_space"));
                let _ = std::fs::remove_dir(root);
            }
        }
        if self.last == Some(area) {
            self.last = None;
        }
        self.follows.remove(&area);
    }

    fn save(&self, area: Area) -> Value {
        let short = |p: &Path| p.strip_prefix(core().home.stuff()).map_or_else(|_| p.to_string_lossy().into_owned(), |s| s.to_string_lossy().replace('\\', "/"));
        let mut v = match self.all.get(&area) {
            Some(Surface::Page(a)) => a.page.borrow().doc.path.as_deref().map_or(Value::Null, |p| json!({ "path": short(p) })),
            Some(Surface::Canvas(b)) => json!({ "path": short(&b.space.borrow().root) }),
            None => Value::Null,
        };
        if let Some(s) = self.follows.get(&area).filter(|_| v.is_object()) {
            v["follows"] = s.as_str().into();
        }
        // Boxes that are only there for now are kept with the window.
        if let Some(l) = self.guests_as_json(area) {
            if !v.is_object() {
                v = json!({});
            }
            v["guests"] = l;
        }
        if !self.over.is_empty() && self.last == Some(area) {
            if !v.is_object() {
                v = json!({});
            }
            v["overview"] = self.over.save();
        }
        v
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.keep(cx, false);
        self.nodes_tick(cx);
        self.sets_unseen(cx);
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        if v.focus || self.last.is_none_or(|l| !self.all.contains_key(&l)) && self.all.contains_key(&v.area) {
            self.last = Some(v.area);
        }
        match v.section().split('~').next().unwrap_or("") {
            "overview" => return self.overview(ui, cx, v),
            "infos" => return self.over_infos(ui, cx, v),
            _ => {}
        }
        if !self.all.contains_key(&v.area) {
            return;
        }
        if v.is_main() {
            self.used(v.area, v.focus);
            if self.in_full(ui, cx, v) || self.moves(ui, cx, v) {
                return;
            }
            let from = boxcore::slide::drawn(ui);
            match self.all.get(&v.area) {
                Some(Surface::Page(_)) => self.paper_view(ui, cx, v),
                Some(Surface::Canvas(_)) => self.board_view(ui, cx, v),
                None => {}
            }
            self.sets_out(ui, cx, v.area, from);
            self.item_menu(ui, cx, v.area);
            return;
        }
        self.section(ui, cx, v);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        self.does(cx, r)
    }

    /// A page that is linked with a list goes to the file that is chosen there, if it can be read as a page.
    fn follow(&mut self, cx: &mut Cx, area: Area, what: &Follow) {
        let Follow::Area { what, .. } = what else {
            self.follows.remove(&area);
            return;
        };
        // After a restart, what was chosen before is nothing new: the page stays where somebody has gone since.
        let Some(c) = what.first().filter(|c| self.follows.get(&area) != Some(&c.id)) else { return };
        self.follows.insert(area, c.id.clone());
        let Some(p) = Some(umodo_core::index::path(&c.id)).filter(|p| p.is_absolute() && p.is_file()) else { return };
        if self.docs.get(&p).is_ok_and(|d| d.borrow().doc.form != boxcore::file::Form::Shown) {
            self.go(cx, area, &p, "", false);
            cx.changed(area);
        }
    }

    fn event(&mut self, cx: &mut Cx, name: &str, with: &Value) {
        let area = with["area"].as_u64().unwrap_or(0);
        let of = with["key"].as_str().and_then(|k| k.rsplit_once('/')).map_or("", |k| k.0);
        match name {
            "dived" => self.dived(area, of, with["into"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect()),
            "typed" => drop(self.keep_guest(None, cx, area, of)),
            // Nobody draws there any more.
            "embed-close" if of.starts_with("screen ") => if let Some(b) = self.board(area) { b.view.drawing = None },
            _ => {}
        }
        if name == "embed" {
            let get = |k: &str| with[k].as_str().unwrap_or("").to_string();
            let kind = get("kind");
            let (kind, section) = kind.split_once('/').map_or((kind.clone(), get("section")), |(k, s)| (k.into(), s.into()));
            self.part_is(cx, with["area"].as_u64().unwrap_or(0), &get("key"), parts::Shown { app: get("app"), kind, section, state: with["state"].clone() });
        }
    }
}

/// How large the screen of a drawdoo is, or the picture that it is on.
fn screen_of(p: &Path) -> egui::Vec2 {
    use umodo_formats::types::draw::Drawing;
    let d = std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<Drawing>(&s).ok()).map(|d| d.space);
    let main = d.as_ref().and_then(|s| s.monitors.iter().find(|m| m.main).or(s.monitors.first())).map(|m| [m.area[2], m.area[3]]);
    let [w, h] = main.or(d.and_then(|s| s.size)).filter(|s| s[0] > 1.0 && s[1] > 1.0).unwrap_or([1920.0, 1080.0]);
    egui::vec2(w as f32, h as f32)
}
