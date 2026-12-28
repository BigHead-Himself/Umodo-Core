//! Idex: text, files of any type and parts of any app, all in boxes. A page stacks them and reads as one document; a canvas
//! spreads them out.

pub mod lend;

use boxcore::edit::Out;
use boxcore::file::{Doc, name_of, page_at};
use boxcore::flat::Goes;
use boxcore::page::{Block, Do, Kind, Spot, TableDo};
use boxcore::pageview::{BoxDid, LEVEL_IN, LEVEL_OUT, PageView};
use egui::{Id, Ui};
use lend::{Files, Lent};
use metalcore::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;
use umodo_core::core;
use umodo_formats::types::text::Style;
use umodo_sdk::*;

/// A page that is open, in one area or in several.
struct Open {
    doc: Doc,
    /// When it was changed last, and which change that was.
    changed: (u64, Instant),
    looked: Instant,
    trouble: Option<String>,
}

type Shared = Rc<RefCell<Open>>;

struct PageArea {
    open: Shared,
    view: PageView,
    editors: HashMap<u64, boxcore::edit::Editor>,
    /// Where it was before, for the mouse's back button.
    back: Vec<PathBuf>,
}

#[derive(Default)]
pub struct Idex {
    pages: HashMap<Area, PageArea>,
    files: Files,
}

fn open(doc: Doc) -> Shared {
    Rc::new(RefCell::new(Open { changed: (doc.page.version, Instant::now()), doc, looked: Instant::now(), trouble: None }))
}

impl Idex {
    /// The page of a file. One that is open already is the same one.
    fn page(&self, p: &std::path::Path) -> Result<Shared, String> {
        let at = page_at(p);
        if let Some(a) = self.pages.values().find(|a| a.open.borrow().doc.path.as_deref() == Some(&at)) {
            return Ok(a.open.clone());
        }
        Doc::open(p).map(open)
    }

    fn show(&mut self, cx: &mut Cx, area: Area, p: &std::path::Path) {
        match self.page(p) {
            Ok(o) => {
                let title = name_of(&o.borrow().doc.path.clone().unwrap_or_default());
                cx.title(area, title, "file-text");
                self.pages.insert(area, PageArea { open: o, view: PageView::default(), editors: HashMap::new(), back: vec![] });
                cx.changed(area);
            }
            Err(e) => cx.toast("file-x", e),
        }
    }

    /// Writes down what has been still for a moment, and takes in what others wrote.
    fn keep(&mut self, cx: &mut Cx, all: bool) {
        for (area, a) in &self.pages {
            let mut o = a.open.borrow_mut();
            let v = o.doc.page.version;
            if o.changed.0 != v {
                o.changed = (v, Instant::now());
            }
            if o.doc.is_changed() && (all || o.changed.1.elapsed().as_secs_f32() > 0.8) {
                let was = o.doc.path.clone();
                let r = o.doc.save();
                let in_title = a.view.edit.focus && o.doc.page.blocks.first().is_some_and(|b| b.key == a.view.edit.sel.to.block);
                let r = r.and_then(|_| if in_title && !all { Ok(false) } else { o.doc.name_after_title() });
                if let Err(e) = &r
                    && o.trouble.as_ref() != Some(e)
                {
                    cx.toast("triangle-alert", e.clone());
                }
                o.trouble = r.err();
                // Not again and again, if it can't be written.
                o.changed.1 = Instant::now();
                if o.doc.path != was {
                    cx.title(*area, o.doc.name().unwrap_or_else(|| "Page".into()), "file-text");
                    cx.changed(*area);
                }
            } else if o.looked.elapsed().as_secs_f32() > 1.0 {
                o.looked = Instant::now();
                if o.doc.is_old() && o.doc.look_again().is_ok() {
                    cx.changed(*area);
                }
            }
        }
    }

    fn follow(&mut self, cx: &mut Cx, area: Area, g: &Goes, new: bool) {
        let Some(a) = self.pages.get_mut(&area) else { return };
        let (at, key) = {
            let o = a.open.borrow();
            let part = g.part.clone().unwrap_or_default();
            let b = &o.doc.page.blocks;
            let key = part.strip_prefix("box=").and_then(|id| b.iter().find(|b| b.line.id.as_deref() == Some(id))).or_else(|| part.strip_prefix("title=").and_then(|t| b.iter().find(|b| matches!(b.kind, Kind::Box | Kind::Title) && b.text.text().trim() == t.trim()))).map(|b| b.key);
            (o.doc.folder().to_path_buf(), key)
        };
        let to = g.to.as_ref().and_then(|t| t.address()).unwrap_or("").to_string();
        if to.is_empty() {
            match key {
                Some(k) => a.view.to = a.open.borrow().doc.page.box_of(k),
                None => cx.toast("link-2-off", "What it points to isn't there any more"),
            }
            return;
        }
        if to.starts_with("http") || to.contains("://") {
            if let Err(e) = core().sys.open(&to) {
                cx.toast("triangle-alert", e);
            }
            return;
        }
        let p = match to.strip_prefix("name:") {
            Some(n) => lend::find(&at, n),
            None => umodo_formats::address::Address::read(&to).path(&at, &|_: &str| None::<PathBuf>).filter(|p| p.exists()),
        };
        match p {
            Some(p) if new => cx.open("page", How::Tab, Some(area), json!({"path": p.to_string_lossy()})),
            Some(p) => {
                let was = a.open.borrow().doc.path.clone();
                self.show(cx, area, &p);
                if let (Some(w), Some(a)) = (was, self.pages.get_mut(&area)) {
                    a.back.push(w);
                }
            }
            None => cx.toast("file-question", format!("{} isn't there", to.trim_start_matches("name:"))),
        }
    }

    fn does(&mut self, area: Area, f: impl FnOnce(&mut PageView, &mut boxcore::page::Page)) {
        if let Some(a) = self.pages.get_mut(&area) {
            f(&mut a.view, &mut a.open.borrow_mut().doc.page);
        }
    }
}

const STYLES: [(&str, &str, &str, &str, Style); 6] = [
    ("bold", "bold", "Bold", "Ctrl+B", Style::Bold),
    ("italic", "italic", "Italic", "Ctrl+I", Style::Italic),
    ("underline", "underline", "Underline", "Ctrl+U", Style::Underlined),
    ("strike", "strikethrough", "Strikethrough", "Ctrl+Shift+X", Style::Struck),
    ("highlight", "highlighter", "Highlight", "Ctrl+Shift+H", Style::Marked),
    ("code-style", "code", "Code", "Ctrl+E", Style::Code),
];

impl App for Idex {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("idex", "Idex", "notebook-pen", 262.0, "Text, files and parts of apps in boxes, as a page or on a canvas");
        m.areas = vec![
            AreaKind::new("page", "Page", "file-text", "Boxes one below the other, read as one document")
                .panel(Panel::at(Edge::Top).with(Division::bar("text")))
                .panel(Panel::at(Edge::Left).with(Division::new(210.0, &["outline"])).closed())
                .panel(Panel::at(Edge::Bottom).with(Division::bar("page-view"))),
        ];
        m.sections = vec![
            Section::new("text", "Text", "type", "How words and lines look").bare(),
            Section::new("outline", "Outline", "list-tree", "The boxes and titles of this page").fills(),
            Section::new("page-view", "Page View", "file-sliders", "How the page looks").bare(),
        ];
        m.start = "page".into();
        m.accepts = Accepts::Any;
        m.commands = vec![
            Command::new("undo", "Undo", "undo-2", &["Ctrl+Z"]).area("page"),
            Command::new("redo", "Redo", "redo-2", &["Ctrl+Y", "Ctrl+Shift+Z"]).area("page"),
            Command::new("new-box", "New box below", "square-plus", &["Ctrl+Enter"]).area("page"),
            Command::new("divide", "Divide the box here", "scissors", &["Ctrl+Shift+D"]).area("page"),
            Command::new("box-up", "Move the box up", "arrow-up", &["Alt+Up"]).area("page"),
            Command::new("box-down", "Move the box down", "arrow-down", &["Alt+Down"]).area("page"),
            Command::new("box-out", "Out of its parent", "chevron-left", &["Alt+Shift+Left"]).area("page"),
            Command::new("box-in", "Into the box before it", "chevron-right", &["Alt+Shift+Right"]).area("page"),
            Command::new("new-page", "New page", "file-plus-2", &["Ctrl+N"]),
        ];
        m.commands.extend(STYLES.iter().map(|s| Command::new(s.0, s.2, s.1, &[s.3]).area("page")));
        m.settings = vec![
            Setting::new("Pages", "numbers", "Numbers on boxes", "1.2.3 before each title, as far as the boxes go", SetBy::Switch, json!(false)),
            Setting::new("Pages", "wide", "Width of the text", "How wide a page is at most", SetBy::Number { min: 400.0, max: 1600.0, step: 20.0, unit: "px".into() }, json!(760)),
        ];
        m
    }

    fn open(&mut self, cx: &mut Cx, area: Area, _kind: &str, state: &Value) {
        let p = ["path", "file", "opens"].iter().find_map(|k| state[*k].as_str()).map(PathBuf::from);
        match p {
            Some(p) => self.show(cx, area, &p),
            None => {
                let d = Doc::new(&core().home.spaces());
                cx.title(area, "Page", "file-text");
                self.pages.insert(area, PageArea { open: open(d), view: PageView::default(), editors: HashMap::new(), back: vec![] });
            }
        }
    }

    fn close(&mut self, cx: &mut Cx, area: Area) {
        self.keep(cx, true);
        self.pages.remove(&area);
    }

    fn save(&self, area: Area) -> Value {
        self.pages.get(&area).and_then(|a| a.open.borrow().doc.path.clone()).map_or(Value::Null, |p| json!({"path": p.to_string_lossy()}))
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.keep(cx, false);
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let Some(a) = self.pages.get_mut(&v.area) else { return };
        let now = ui.input(|i| i.time);
        if v.is_main() {
            a.view.wide = core().settings.get("idex", "wide").as_f64().unwrap_or(760.0) as f32;
            a.view.numbers = core().settings.is_on("idex", "numbers");
            let o = a.open.clone();
            let mut o = o.borrow_mut();
            let mut lend = Lent { files: &mut self.files, at: o.doc.folder().to_path_buf(), editors: &mut a.editors };
            let before = o.doc.page.version;
            let (out, did) = a.view.show(ui, Id::unique(("page", v.area)), &mut o.doc.page, &mut lend);
            if o.doc.page.version != before {
                cx.changed(v.area);
                ui.ctx().request_repaint_after_secs(0.9);
            }
            if o.doc.is_changed() {
                ui.ctx().request_repaint_after_secs(0.9);
            }
            drop(o);
            for d in did {
                let by = match d { BoxDid::Menu(LEVEL_OUT) => -1, BoxDid::Menu(LEVEL_IN) => 1, _ => 0 };
                if by != 0 && let Some(k) = a.view.active {
                    a.open.borrow_mut().doc.page.does(Spot::new(k, 0).into(), Do::BoxLevel(by));
                }
            }
            for x in out {
                match x {
                    Out::Follow(g, new) => self.follow(cx, v.area, &g, new),
                    Out::Open(k) => {
                        let Some(a) = self.pages.get_mut(&v.area) else { return };
                        let o = a.open.borrow();
                        let lend = Lent { files: &mut self.files, at: o.doc.folder().to_path_buf(), editors: &mut a.editors };
                        if let Some(p) = o.doc.page.get(k).and_then(|b| lend.path(b)) {
                            cx.open_file(&p.to_string_lossy(), How::Best, Some(v.area));
                        }
                    }
                    Out::Fill(k, "table") => self.does(v.area, |w, p| {
                        let mut t = Block::new(Kind::Table, "");
                        t.cells = vec![vec!["".into(); 3]; 3];
                        t.line.header = true;
                        w.edit.go(Spot::new(k, 0), now);
                        w.edit.does(p, Do::Insert(vec![t]), now);
                    }),
                    _ => {}
                }
            }
            return;
        }
        let mut o = a.open.borrow_mut();
        let p = &mut o.doc.page;
        match v.section() {
            "text" => {
                ui.horizontal(|ui| {
                    let e = &mut a.view.edit;
                    let kind = p.get(e.sel.to.block).map(|b| (b.kind, b.level())).unwrap_or_default();
                    const KINDS: [(Kind, u32, &str, &str); 7] = [(Kind::Text, 1, "pilcrow", "Text"), (Kind::Title, 1, "heading-1", "Title 1"), (Kind::Title, 2, "heading-2", "Title 2"), (Kind::Title, 3, "heading-3", "Title 3"), (Kind::Quote, 1, "quote", "Quote"), (Kind::Code, 1, "code-xml", "Code"), (Kind::Bullet, 1, "list", "Point")];
                    let mut at = KINDS.iter().position(|k| k.0 == kind.0 && (k.0 != Kind::Title || k.1 == kind.1));
                    if Drop::new(KINDS.iter().map(|k| Choice::new(k.2, k.3)).collect::<Vec<Choice>>()).faint("Kind of line").tip("Kind of line").show(ui, &mut at).changed() && let Some(i) = at {
                        e.does(p, Do::Turn(KINDS[i].0, KINDS[i].1), now);
                    }
                    let l = e.looks(p);
                    for s in STYLES {
                        let mut on = l.has(s.4);
                        if ui.lit(&mut on, s.1, "", &format!("{} ({})", s.2, s.3)).clicked() {
                            e.toggle(p, s.4, now);
                        }
                    }
                    for (k, icon, tip) in [(Kind::Bullet, "list", "Bullets"), (Kind::Numbered, "list-ordered", "Numbers")] {
                        let mut on = kind.0 == k;
                        if ui.lit(&mut on, icon, "", tip).clicked() {
                            e.does(p, Do::Turn(if on { k } else { Kind::Text }, 1), now);
                        }
                    }
                    if ui.ico("indent-decrease", "Out (Shift+Tab)").clicked() { e.does(p, Do::Indent(-1), now) }
                    if ui.ico("indent-increase", "In (Tab)").clicked() { e.does(p, Do::Indent(1), now) }
                    if ui.btn("scissors", "Divide here", "What follows the caret becomes a box of its own (Ctrl+Shift+D)").clicked() { e.does(p, Do::Divide, now) }
                    if kind.0 == Kind::Table {
                        for (icon, tip, what) in [("between-horizontal-end", "A row below", TableDo::Row { after: true }), ("between-vertical-end", "A column to the right", TableDo::Column { after: true }), ("trash-2", "Delete this row", TableDo::RemoveRow)] {
                            if ui.ico(icon, tip).clicked() { e.does(p, Do::Table(what), now) }
                        }
                    }
                });
            }
            "outline" => {
                flow::scroll_y(ui, "outline", |ui| {
                    for b in p.boxes() {
                        for i in b.own.clone() {
                            let x = &p.blocks[i];
                            if !matches!(x.kind, Kind::Box | Kind::Title) || x.text.is_empty() {
                                continue;
                            }
                            let deep = if x.kind == Kind::Box { b.level } else { b.level + x.level() };
                            ui.horizontal(|ui| {
                                ui.add_space(deep.saturating_sub(1) as f32 * 14.0);
                                let on = a.view.active == Some(x.key);
                                if ui.add(Btn::new(x.text.text()).flat().left().on(on).icon(if x.kind == Kind::Box { "square" } else { "heading" }).wide(ui.available_width())).clicked() {
                                    a.view.to = Some(b.key);
                                    a.view.active = Some(b.key);
                                }
                            });
                        }
                    }
                });
            }
            _ => {
                ui.horizontal(|ui| {
                    let mut style = boxcore::pageview::Style::of(p.head.theme.as_deref());
                    let was = style;
                    toggle::segments(ui, &mut style, &[(boxcore::pageview::Style::Titles, "heading", "Titles", "Boxes look like the parts of a document"), (boxcore::pageview::Style::Panels, "panels-top-left", "Panels", "Each box is a panel with a header")]);
                    if style != was {
                        let name = boxcore::pageview::Style::ALL.iter().find(|s| s.0 == style).map(|s| s.1.to_string());
                        p.change("Theme", a.view.edit.sel, |p| p.head.theme = name);
                    }
                    let mut on = core().settings.is_on("idex", "numbers");
                    if ui.lit(&mut on, "list-tree", "Numbers", "Numbers on boxes: 1.2.3").clicked() {
                        let _ = core().settings.set("idex", "numbers", Some(json!(on)));
                    }
                    ui.lit(&mut a.view.edit.only_read, "book", "Only read", "Nothing can be changed by mistake");
                    let n = p.word_count(Some(a.view.edit.sel).filter(|s| !s.is_empty()));
                    ui.faint(&format!("{n} words, {} min", (n as f32 / 220.0).ceil().max(1.0)));
                });
            }
        }
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        if r.command == "new-page" {
            cx.open("page", How::Tab, r.area, Value::Null);
            return true;
        }
        let Some(area) = r.area.filter(|a| self.pages.contains_key(a)) else { return false };
        if let Some(s) = STYLES.iter().find(|s| s.0 == r.command) {
            self.does(area, |v, p| v.edit.toggle(p, s.4, 0.0));
            cx.changed(area);
            return true;
        }
        let what = match r.command.as_str() {
            "undo" | "redo" => {
                let forth = r.command == "redo";
                self.does(area, |v, p| if let Some((_, s)) = p.go_back(forth, v.edit.sel) { v.edit.go(s, 0.0); v.edit.reveal = true; });
                cx.changed(area);
                return true;
            }
            "new-box" => Do::NewBox(Box::new(Block::new(Kind::Box, ""))),
            "divide" => Do::Divide,
            "box-up" => Do::MoveBox { up: true },
            "box-down" => Do::MoveBox { up: false },
            "box-out" => Do::BoxLevel(-1),
            "box-in" => Do::BoxLevel(1),
            _ => return false,
        };
        self.does(area, |v, p| v.edit.does(p, what, 0.0));
        cx.changed(area);
        true
    }
}
