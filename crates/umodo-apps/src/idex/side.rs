//! The panels that page and canvas share: they are about the active box, wherever it shows.

use super::look::{self, Dress, Whose};
use super::{Idex, STYLES, Surface};
use crate::kit::{Leaf, Twig, tree};
use boxcore::canvasview::links as links_of;
use boxcore::file::{Doc, Form, name_of};
use boxcore::page::{Block, Do, Kind, Page, Sel, Spot, TableDo};
use boxcore::pageview::Style;
use boxcore::space::{Shared, Sort};
use egui::{Rect, Sense, Ui, vec2};
use metalcore::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;
use umodo_core::core;
use umodo_formats::fold::Exact;
use umodo_formats::types::metal::Fold;
use umodo_host::*;

#[derive(Default)]
pub(crate) struct Side {
    find: String,
    with: String,
    exact: bool,
    words: bool,
    /// Which of the places that were found is the one now.
    hit: usize,
    /// The search field gets the keyboard.
    pub go: bool,
    pub adds: String,
    pub go_add: bool,
    folds: BTreeMap<String, bool>,
    whole: bool,
    links: Option<Links>,
    wanted: String,
    version: Option<u64>,
    differs: bool,
    /// The name for a version, while it is typed.
    pub name: Option<String>,
    /// The fonts of this device.
    pub fonts: Option<Rc<Vec<String>>>,
}

impl Side {
    /// The search strip opens, with these words if there are some.
    pub fn search(&mut self, words: Option<String>) {
        if let Some(w) = words.filter(|w| !w.is_empty()) {
            self.find = w;
        }
        (self.go, self.hit) = (true, 0);
    }
}

struct Links {
    of: (Option<PathBuf>, u64, bool, u64),
    at: Instant,
    rows: Vec<Row>,
}

/// One link: the group that it is in, the file and the box that it leads to, and the words around it.
#[derive(Clone)]
struct Row {
    group: &'static str,
    title: String,
    path: PathBuf,
    id: Option<String>,
    words: String,
}

/// Hues to choose from, and none.
pub(crate) fn hues(ui: &mut Ui, hue: &mut Option<f32>) -> bool {
    let t = th(ui);
    let mut did = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for h in [None, Some(5.0), Some(28.0), Some(45.0), Some(95.0), Some(150.0), Some(190.0), Some(215.0), Some(262.0), Some(320.0)] {
            let (r, resp) = ui.allocate_exact_size(vec2(17.0, 17.0), Sense::click());
            let on = *hue == h;
            let c = h.map_or(t.c.inset, |h| t.hue(h));
            ui.painter().rect(r.shrink(if resp.hovered() { 0.0 } else { 1.5 }), 4.0, c, egui::Stroke::new(if on { 2.0 } else { 1.0 }, if on { t.c.text_strong } else { t.c.border }), egui::StrokeKind::Inside);
            if h.is_none() {
                ui.painter().line_segment([r.left_bottom() + vec2(4.0, -4.0), r.right_top() + vec2(-4.0, 4.0)], egui::Stroke::new(1.5, t.c.danger));
            }
            if resp.clicked() {
                *hue = h;
                did = true;
            }
            resp.tip(if h.is_none() { "No color" } else { "Tints it" });
        }
    });
    did
}

impl Idex {
    pub(super) fn section(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        match v.section() {
            "search" => self.search(ui, cx, v),
            "text" => self.text(ui, cx, v),
            "outline" => self.outline(ui, v.area),
            "add" => self.adds(ui, cx, v.area),
            "wires" => self.wires(ui, v.area),
            "box" => if !self.several(ui, cx, v.area) {
                self.boxes(ui, cx, v.area);
                self.node_box(ui, cx, v.area);
            },
            "links" => self.links(ui, cx, v.area),
            "history" => self.history(ui, cx, v.area),
            "tools" => self.tools(ui, cx, v.area),
            "canvas-view" => self.canvas_view(ui, cx, v.area),
            _ => self.page_view(ui, cx, v.area),
        }
    }

    // ---- Search and Replace.

    fn search(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let s = &mut self.side;
        let mut step = 0i32;
        let (mut one, mut all, mut close) = (false, false, false);
        let mut fresh = false;
        let n = hits(self.all.get_mut(&v.area), &s.find, s.exact, s.words);
        let go = std::mem::take(&mut s.go);
        v.first_row(ui, |ui| {
            let was = s.find.clone();
            let f = Field::new(&mut s.find).faint("Search").icon("search").wide(170.0).clear().focus(go).show(ui);
            if f.entered {
                step = if ui.input(|i| i.modifiers.shift) { -1 } else { 1 };
                f.response.request_focus();
            }
            close = f.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
            fresh = s.find != was;
            ui.faint(&if s.find.is_empty() { String::new() } else if n.is_empty() { "None".into() } else { format!("{} of {}", s.hit.min(n.len() - 1) + 1, n.len()) });
            if ui.ico("chevron-up", "The one before (Shift+Enter)").clicked() { step = -1 }
            if ui.ico("chevron-down", "The next one (Enter)").clicked() { step = 1 }
            ui.lit(&mut s.exact, "case-sensitive", "", "Capitals and accents count");
            ui.lit(&mut s.words, "whole-word", "", "Whole words only");
            Field::new(&mut s.with).faint("Replace with").icon("replace").wide(150.0).show(ui);
            one = ui.btn("replace", "", "Replace this one").clicked();
            all = ui.btn("replace-all", "", "Replace all of them").clicked();
            close |= ui.ico("x", "Close (Esc)").clicked();
        });
        if fresh {
            s.hit = 0;
            step = 0;
        }
        if n.is_empty() || close {
            if close {
                self.unmark();
                cx.say(Say::Section { area: v.area, name: "search".into(), show: Some(false) });
            }
            return;
        }
        s.hit = (s.hit.min(n.len() - 1) as i32 + step).rem_euclid(n.len() as i32) as usize;
        let (hit, with) = (s.hit, s.with.clone());
        if one || all {
            // From the last to the first, so that the places before stay right.
            let l: Vec<&Hit> = if one { vec![&n[hit]] } else { n.iter().rev().collect() };
            for h in l {
                let to = Spot { at: h.at.at + h.len, ..h.at };
                h.page.borrow_mut().doc.page.does(Sel { from: h.at, to }, Do::Type(with.clone(), None));
            }
            if all {
                cx.toast("replace-all", format!("{} replaced", n.len()));
            }
            cx.changed(v.area);
        } else if step != 0 || fresh {
            let h = &n[hit];
            let sel = Sel { from: h.at, to: Spot { at: h.at.at + h.len, ..h.at } };
            match self.all.get_mut(&v.area) {
                Some(Surface::Page(p)) => {
                    p.view.edit.go(sel, ui.input(|i| i.time));
                    p.view.edit.reveal = true;
                }
                Some(Surface::Canvas(b)) => {
                    let key = h.page.borrow().doc.page.box_of(h.at.block);
                    if let Some(n) = key.and_then(|k| b.view.item_of(&h.page, k)).map(|i| i.name.clone()) {
                        b.view.show_item(&n);
                    }
                }
                None => {}
            }
        }
    }

    fn unmark(&mut self) {
        for s in self.all.values_mut() {
            match s {
                Surface::Page(p) => p.view.edit.marks.clear(),
                Surface::Canvas(b) => b.view.sheets().for_each(|s| s.2.marks.clear()),
            }
        }
    }

    // ---- Text.

    fn text(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let now = ui.input(|i| i.time);
        let mut link = None;
        let mut insert = None;
        let mut add = false;
        let on = match self.all.get(&v.area) { Some(Surface::Page(_)) => true, Some(Surface::Canvas(b)) => b.view.active.is_some(), None => false };
        let md = self.form(v.area) == Some(Form::Markdown);
        v.first_row(ui, |ui| {
            // What has no room is one button further.
            let room = ui.available_width();
            let shown = self.edit(v.area, |e, p| {
                let kind = p.get(e.sel.to.block).map(|b| (b.kind, b.level())).unwrap_or_default();
                const KINDS: [(Kind, u32, &str, &str); 9] = [
                    (Kind::Text, 1, "pilcrow", "Text"), (Kind::Title, 1, "heading-1", "Title 1"), (Kind::Title, 2, "heading-2", "Title 2"), (Kind::Title, 3, "heading-3", "Title 3"), (Kind::Title, 4, "heading-4", "Title 4"),
                    (Kind::Title, 5, "heading-5", "Title 5"), (Kind::Title, 6, "heading-6", "Title 6"), (Kind::Quote, 1, "quote", "Quote"), (Kind::Code, 1, "code-xml", "Code"),
                ];
                let mut at = KINDS.iter().position(|k| k.0 == kind.0 && (k.0 != Kind::Title || k.1 == kind.1)).or(matches!(kind.0, Kind::Bullet | Kind::Numbered).then_some(0));
                if Drop::new(KINDS.iter().map(|k| Choice::new(k.2, k.3)).collect::<Vec<Choice>>()).faint(if kind.0 == Kind::Box { "Title of the box" } else { "Kind of line" }).tip("Kind of line").wide(104.0).show(ui, &mut at).changed()
                    && let Some(i) = at
                {
                    e.does(p, Do::Turn(KINDS[i].0, KINDS[i].1), now);
                }
                let looks = e.looks(p);
                for s in STYLES.iter().take(if room < 270.0 { 0 } else if room < 385.0 { 2 } else { 6 }) {
                    let mut on = looks.has(s.4);
                    if ui.lit(&mut on, s.1, "", &format!("{} ({})", s.2, s.3)).clicked() {
                        e.toggle(p, s.4, now);
                    }
                }
                let r = ui.ico("link", "Link (Ctrl+K)");
                if r.clicked() {
                    link = Some(r.rect.left_bottom());
                }
                if room > 450.0 {
                    ui.separator();
                    for (k, icon, tip) in [(Kind::Bullet, "list", "Bullets"), (Kind::Numbered, "list-ordered", "Numbers")] {
                        let mut on = kind.0 == k;
                        if ui.lit(&mut on, icon, "", tip).clicked() {
                            e.does(p, Do::Turn(if on { k } else { Kind::Text }, 1), now);
                        }
                    }
                }
                if room > 535.0 {
                    if ui.ico("list-checks", "Checkboxes").clicked() {
                        tick(p, e.sel, now);
                    }
                    if ui.ico("indent-decrease", "Out (Shift+Tab)").clicked() { e.does(p, Do::Indent(-1), now) }
                    if ui.ico("indent-increase", "In (Tab)").clicked() { e.does(p, Do::Indent(1), now) }
                }
                if kind.0 == Kind::Table && room > 630.0 {
                    ui.separator();
                    for (icon, tip, what) in [("between-horizontal-end", "A row below", TableDo::Row { after: true }), ("between-vertical-end", "A column to the right", TableDo::Column { after: true }), ("trash-2", "Delete this row", TableDo::RemoveRow)] {
                        if ui.ico(icon, tip).clicked() { e.does(p, Do::Table(what), now) }
                    }
                }
                ui.separator();
                add = ui.add(Btn::new(if room > 460.0 { "Add box" } else { "" }).icon("square-plus").main().tip("A new box below the one with the caret").hot("Ctrl+Enter")).clicked();
                let m = ui.add(Btn::new(if room > 860.0 { "Insert" } else { "" }).icon("plus").arrow().tip("A small table, a line, a date, a control"));
                pop::menu(&m, |ui| {
                    if pop::menu_item(ui, "table", "Small table", "").clicked() { e.does(p, Do::Insert(vec![super::paper::small_table()]), now) }
                    if pop::menu_item(ui, "minus", "Divider", "---").clicked() { e.does(p, Do::Insert(vec![Block::new(Kind::Divider, "")]), now) }
                    if pop::menu_item(ui, "list-checks", "Checkbox", "[]").clicked() { tick(p, e.sel, now) }
                    if pop::menu_item(ui, "calendar", "Today's date", "").clicked() {
                        let d = cx.now().local();
                        e.does(p, Do::Type(format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day()), None), now);
                    }
                    pop::menu_line(ui);
                    for (w, icon, name) in [("picture", "image", "Picture…"), ("file", "file", "File…"), ("area", "panels-top-left", "Part of an app…")] {
                        if pop::menu_item(ui, icon, name, "").clicked() { insert = Some((w, m.rect.left_bottom())) }
                    }
                });
                if ui.btn("scissors", if room > 860.0 { "Divide here" } else { "" }, "What follows the caret becomes a box of its own (Ctrl+Shift+D)").clicked() { e.does(p, Do::Divide, now) }
            });
            if shown.is_none() {
                ui.faint(if on { "There is no text in it" } else { "Click a text to change how it looks" });
            }
            let _ = md;
        });
        if add {
            self.want(ui, cx, v.area, "new-box");
        }
        if let Some(p) = link {
            self.menu.choose(v.area, None, "link", p);
        }
        if let Some((w, p)) = insert {
            self.menu.choose(v.area, None, w, p);
        }
    }

    // ---- Outline.

    fn outline(&mut self, ui: &mut Ui, area: Area) {
        let Some(a) = self.paper(area) else { return };
        let l = a.page.borrow();
        let p = &l.doc.page;
        flow::scroll_y(ui, "outline", |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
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

    // ---- Add.

    fn adds(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let canvas = self.board(area).is_some();
        let mut l: Vec<Leaf> = vec![];
        let mut add = |at: &str, id: String, title: &str, icon: &str, tip: &str| l.push(Leaf { at: at.into(), id, title: title.into(), icon: icon.into(), tip: tip.into(), end: String::new(), on: false, dim: false });
        for (w, n, i, t) in [("text", "Text", "pilcrow", "A box to write in"), ("table", "Table", "table", "Rows and columns"), ("picture", "Picture…", "image", ""), ("code", "Code", "code-xml", ""), ("file", "Any file…", "file", "It stays where it is"), ("area", "Part of an app…", "panels-top-left", "An area of any app, alive in its box")] {
            add("New", format!("new/{w}"), n, i, t);
        }
        if canvas {
            add("New", "new/frame".into(), "Frame", "frame", "A colored rectangle that holds boxes together");
        }
        if let Some(root) = self.space_of(area)
            && let Ok(s) = self.space(&root)
        {
            for e in &s.borrow().entries {
                let (at, _) = e.name.rsplit_once('/').unwrap_or(("", ""));
                let at = at.strip_suffix(&format!("/{}", name_of(&e.path))).unwrap_or(if at == name_of(&e.path) { "" } else { at });
                add(&if at.is_empty() { "Files of this space".to_string() } else { format!("Files of this space/{at}") }, format!("file/{}", e.path.display()), &name_of(&e.path), if e.what == Sort::Space { "shapes" } else { "file-text" }, "");
            }
        }
        for m in core().apps.read().unwrap().iter().filter(|m| !matches!(m.name.as_str(), "umodo" | "launcher" | "omni")) {
            for a in m.areas.iter().filter(|a| !a.hidden) {
                add(&format!("Parts of apps/{}", m.title), format!("part/{}/{}", m.name, a.name), &a.title, &a.icon, &a.about);
            }
        }
        for d in core().doos.all.read().unwrap().iter().filter(|d| d.good_for.contains(&umodo_formats::types::doo::GoodFor::Node)) {
            add(&format!("Nodes/{}", d.at), format!("doo/{}", d.name), &d.title, &d.icon, &d.about);
        }
        for (c, title, icon, tip) in super::wiring::CONTROLS {
            add("Controls", format!("control/{}", c.word()), title, icon, tip);
        }
        for (p, _) in core().home.all("templates/box") {
            add("Templates", format!("template/{}", p.display()), &name_of(&p), "layout-template", "");
        }
        let go = std::mem::take(&mut self.side.go_add);
        let f = Field::new(&mut self.side.adds).faint("Search what to add").icon("search").clear().focus(go).wide(ui.available_width()).show(ui);
        let (find, entered) = (self.side.adds.clone(), f.entered);
        let mut chosen = None;
        let mut first = None;
        flow::scroll_y(ui, "adds", |ui| {
            tree(ui, "adds", &find, &l, &[], &mut self.side.folds, |p| p == "New" || p == "Files of this space", |_, t, r| {
                if let Twig::Leaf(x) = t {
                    first.get_or_insert(x.id.clone());
                    if r.double_clicked() || !find.is_empty() && r.clicked() || x.id.starts_with("new/") && r.clicked() {
                        chosen = Some(x.id.clone());
                    }
                    let load = || {
                        let (k, rest) = x.id.split_once('/').unwrap_or_default();
                        match k {
                            "file" => Load { kind: "files".into(), icon: x.icon.clone(), text: x.title.clone(), items: vec![rest.into()], ..Default::default() },
                            "part" => { let (a, k) = rest.split_once('/').unwrap_or_default(); Load { kind: "part".into(), icon: x.icon.clone(), text: x.title.clone(), with: json!({ "app": a, "kind": k }), ..Default::default() } }
                            _ => Load { kind: "add".into(), icon: x.icon.clone(), text: x.title.clone(), with: json!({ "what": x.id }), ..Default::default() },
                        }
                    };
                    cx.drag(&r, load);
                }
            });
        });
        if let Some(id) = chosen.or(first.filter(|_| entered)) {
            self.add_named(ui, cx, area, &id, None);
        }
    }

    /// Adds what the Add section calls so: "new/table", "part/explorer/contents".
    pub(super) fn add_named(&mut self, ui: &Ui, cx: &mut Cx, area: Area, id: &str, at: Option<egui::Pos2>) {
        let (k, rest) = id.split_once('/').unwrap_or((id, ""));
        let mouse = ui.input(|i| i.pointer.latest_pos()).unwrap_or_default();
        match (k, rest) {
            ("new", "text") => self.add(ui, cx, area, None, at),
            ("new", "table") => self.add(ui, cx, area, Some(super::paper::small_table()), at),
            ("new", "code") => self.add(ui, cx, area, Some(Block::new(Kind::Code, "")), at),
            ("new", "frame") => if let Some(b) = self.board(area) {
                let mut s = b.space.borrow_mut();
                if at.is_some() || !b.view.frame_chosen(&mut s) {
                    let c = at.unwrap_or(b.view.middle - vec2(200.0, 150.0));
                    b.view.new_frame(&mut s, Rect::from_min_size(c.round(), vec2(400.0, 300.0)));
                }
            },
            ("new", w) => {
                let w: &'static str = ["picture", "file", "area"].into_iter().find(|x| *x == w).unwrap_or("file");
                self.menu.choose(area, None, w, mouse);
                self.menu.to = at;
            }
            ("file", p) => self.add_file(ui, cx, area, Path::new(p), at),
            ("part", p) => {
                let (app, kind) = p.split_once('/').unwrap_or((p, ""));
                self.add_part(ui, cx, area, app, kind, &Value::Null, at);
            }
            ("doo", n) => if let Some(d) = core().doos.get(n) {
                self.add_file(ui, cx, area, &d.path, at);
            },
            ("control", c) => if let Some(c) = umodo_formats::types::metal::Control::read(c) {
                self.add(ui, cx, area, Some(super::wiring::new_control(c)), at);
            },
            ("template", p) => self.template(ui, cx, area, Path::new(p), at),
            _ => {}
        }
    }

    /// The boxes of a template, as new ones.
    fn template(&mut self, ui: &Ui, cx: &mut Cx, area: Area, p: &Path, at: Option<egui::Pos2>) {
        let Ok(d) = Doc::open(p) else { return cx.toast("file-x", "This template can't be read") };
        let l: Vec<Block> = d.page.blocks.iter().map(|b| { let mut b = (**b).clone(); b.key = 0; b }).collect();
        self.add(ui, cx, area, None, at);
        let now = ui.input(|i| i.time);
        self.edit(area, |e, p| e.does(p, Do::Paste(l), now));
    }

    // ---- Box.

    fn boxes(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(at) = self.at(area) else {
            // Frames and parts of apps are only on the canvas.
            let Some(Surface::Canvas(b)) = self.all.get_mut(&area) else { return };
            let Some(i) = b.view.active.as_deref().and_then(|n| b.view.item(n)).cloned() else {
                return show::nothing(ui, "square-pen", "No box is active", "Click one to see what it is made of.");
            };
            let mut s = b.space.borrow_mut();
            let Some(t) = s.canvas().things.good().find(|t| t.id == i.id && i.id.is_some()).cloned() else { return ui.ent("shapes", &i.title).tip("A space of its own").clicked().then_some(()).unwrap_or_default() };
            let mut name = t.frame.clone().or(t.title.clone()).unwrap_or_default();
            if crate::kit::typed(ui, ("frame name", &i.name), &mut name, "Title", 1, ui.available_width()) {
                s.change("Title", |c| boxcore::canvasview::set(c, &i, |t| if t.frame.is_some() { t.frame = Some(name) } else { t.title = Some(name).filter(|n| !n.is_empty()) }));
            }
            let mut hue = t.tint.map(|h| h as f32);
            if hues(ui, &mut hue) {
                b.view.tint(&mut s, &[i.name.clone()], hue);
            }
            return;
        };
        let page = at.page.clone();
        let usual = self.usual(area);
        let back = if self.space_of(area).is_some() { "Like the other pages of the space" } else { "Back to default" };
        let mut l = page.borrow_mut();
        let p = &mut l.doc.page;
        let Some(b) = p.get(at.key).cloned() else { return };
        let root = p.blocks[0].key == at.key;
        let mut title = b.text.text().to_string();
        let mut new = (*b).clone();
        let head = p.head.clone();
        let mut h = head.clone();
        if crate::kit::typed(ui, ("box title", at.key), &mut title, "Title", 1, ui.available_width()) {
            new.text = title.as_str().into();
        }
        let (mut tags, mut stars) = if root { (h.head.tags.clone(), h.head.infos.0.get("rating").and_then(Value::as_u64).unwrap_or(0) as u32) } else { (new.line.tags.clone(), new.line.infos.0.get("rating").and_then(Value::as_u64).unwrap_or(0) as u32) };
        if (Tags { faint: "Tags", known: &[], hue: None }).show(ui, &mut tags) {
            if root { h.head.tags = tags } else { new.line.tags = tags }
        }
        let was = stars;
        toggle::rate(ui, &mut stars, 5).tip("Rating");
        if stars != was {
            let i = if root { &mut h.head.infos } else { &mut new.line.infos };
            i.put("rating", if stars == 0 { Value::Null } else { json!(stars) });
        }
        nest("brush", "Look").show(ui, |ui| {
            if root {
                let of = Style::of(usual.theme.as_deref());
                let was = h.theme.as_deref().map_or(of, |n| Style::of(Some(n)));
                let mut s = was;
                Setv::new("", "Theme").back(back).choose(ui, &mut s, &[(Style::Titles, "Titles"), (Style::Panels, "Panels")], Some(of));
                if s != was {
                    h.theme = (s != of).then(|| s.word().to_string());
                }
            }
            let mut hue = new.line.tint.map(|t| t as f32);
            if hues(ui, &mut hue) {
                new.line.tint = hue.map(|h| h as f64);
            }
            if !root {
                let mut shut = new.line.fold == Some(Fold::Closed);
                if toggle::check(ui, &mut shut, "Folded away at first").clicked() {
                    new.line.fold = shut.then_some(Fold::Closed);
                }
            }
        });
        // The first thing in it that has a size.
        let own = p.boxes().iter().find(|x| x.key == at.key).map(|x| x.own.clone()).unwrap_or(0..0);
        let embed = p.blocks[own.clone()].iter().find(|b| b.kind == Kind::Embed).cloned();
        let mut e2 = embed.as_deref().cloned();
        // On a page, only the page itself and what isn't text have a size of their own.
        let sized = root || embed.is_some() || self.board(area).is_some();
        if sized { nest("ruler", "Size").show(ui, |ui| {
            if let Some(Surface::Canvas(c)) = self.all.get_mut(&area) {
                if let Some(i) = c.view.active.as_deref().and_then(|n| c.view.item(n)).cloned() {
                    let mut s = c.space.borrow_mut();
                    let (mut w, was) = (i.r.width().round(), s.thing(&i.file, i.id.as_deref()).and_then(|t| t.size));
                    let first = w;
                    Setv::new("", "Width").number(ui, &mut w, 60.0..=4000.0, 10.0, "");
                    let mut fixed = was.is_some_and(|s| s[1] > 0.0);
                    let mut h = i.r.height().round();
                    let hf = h;
                    let mut fit = !fixed;
                    toggle::check(ui, &mut fit, "As high as what is in it");
                    if fit != !fixed {
                        fixed = !fit;
                    }
                    if fixed {
                        Setv::new("", "Height").number(ui, &mut h, 30.0..=4000.0, 10.0, "");
                    }
                    let now = [w as f64, if fixed { h as f64 } else { 0.0 }];
                    if w != first || h != hf || fixed != was.is_some_and(|s| s[1] > 0.0) {
                        s.slide("Size of a box", |c| boxcore::canvasview::set(c, &i, |t| t.size = Some(now)));
                    }
                }
            } else if root {
                let of = usual.width.unwrap_or_else(super::look::wide);
                let mut w = h.width.unwrap_or(of);
                let (first, mut away) = (w, false);
                let mut undo = || away = true;
                Setv::new("", "Width of the text").back(back).resets(true).show(ui, h.width.is_some().then_some(&mut undo as &mut dyn FnMut()), |ui, room| ui.add(Num::new(&mut w).range(300.0, 2400.0).step(20.0).wide(room.min(110.0))).changed());
                if away || w != first {
                    h.width = Some(w).filter(|w| !away && *w != of);
                }
            }
            if let Some(x) = &mut e2 {
                let mut high = x.line.height.unwrap_or(0.0);
                let first = high;
                Setv::new("", "Height of what it shows").tip("0: as high as it is").number(ui, &mut high, 0.0..=4000.0, 20.0, "");
                if high != first {
                    x.line.height = (high > 0.0).then_some(high);
                }
            }
        }); }
        let mut act = None;
        if let Some(x) = &mut e2 {
            nest("image", "Embed").show(ui, |ui| {
                let a = x.line.file.as_ref().and_then(|f| f.address()).unwrap_or("").to_string();
                if !a.is_empty() && ui.add(Btn::new(a.as_str()).icon("file").flat().left().wide(ui.available_width()).tip("Shows the file in Explorer")).clicked() {
                    act = Some("show");
                }
                let mut part = x.line.part.clone().unwrap_or_default();
                if crate::kit::typed(ui, ("part", x.key), &mut part, "Part: a sheet, a page, a time", 1, ui.available_width()) {
                    x.line.part = Some(part).filter(|p| !p.is_empty());
                }
                ui.horizontal(|ui| {
                    if ui.btn("replace", "Replace", "Another file in its place").clicked() { act = Some("replace") }
                    if own.len() > 2 && ui.btn("square-arrow-out-up-right", "Into a box of its own", "").clicked() { act = Some("own") }
                });
            });
        }
        let sel = Sel::default();
        if new != *b || h != head {
            let wide = h.width != head.width;
            let put = |p: &mut Page| {
                p.head = h;
                if let Some(i) = p.index(at.key) {
                    p.blocks[i] = new.into();
                }
            };
            if wide { p.slides("Width of the text", at.key, put) } else { p.change("Box", sel, put) }
            cx.changed(area);
        }
        if let (Some(was), Some(now)) = (&embed, &e2)
            && **was != *now
        {
            let (k, now) = (was.key, now.clone());
            p.set(k, "Embed", sel, |b| *b = now);
            cx.changed(area);
        }
        let Some(x) = embed else { return };
        match act {
            Some("show") => {
                let lend = super::lend::Lent::new(&mut self.files, l.doc.folder(), &mut self.editors);
                if let Some(f) = lend.path(&x) {
                    cx.open_in("explorer", "contents", How::Best, Some(area), json!({ "path": f }));
                }
            }
            Some("replace") => {
                let at = ui.input(|i| i.pointer.latest_pos()).unwrap_or_default();
                self.menu.choose(area, Some(x.key), "replace", at);
            }
            Some("own") => {
                p.change("Into a box of its own", sel, |p| {
                    let Some(i) = p.index(x.key) else { return };
                    let e = p.blocks.remove(i);
                    let boxes = p.boxes();
                    let Some(b) = boxes.iter().find(|b| b.key == at.key) else { return };
                    let (level, end) = ((b.level + 1).max(1), b.own.end);
                    let mut t = Block::new(Kind::Box, e.text.text());
                    t.line.level = Some(level);
                    let mut e = (*e).clone();
                    e.line.slot = None;
                    p.put(end, t);
                    p.put(end + 1, e);
                });
                cx.changed(area);
            }
            _ => {}
        }
    }

    // ---- Links.

    fn links(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(at) = self.at(area) else {
            return show::nothing(ui, "link", "No box is active", "Click one to see what points to it.");
        };
        let whole = self.side.whole;
        let (path, version) = { let l = at.page.borrow(); (l.doc.path.clone(), l.doc.page.version) };
        let of = (path.clone(), at.key, whole, version);
        if self.side.links.as_ref().is_none_or(|l| l.of != of || l.at.elapsed().as_secs() > 5) {
            let rows = self.find_links(area, &at.page, at.key, whole);
            self.side.links = Some(Links { of, at: Instant::now(), rows });
        }
        ui.horizontal(|ui| {
            let mut w = self.side.whole;
            let text = if w { "Of this page" } else { "Of this box" };
            if ui.lit(&mut w, "", text, "This box alone, or all of its page").clicked() {
                self.side.whole = w;
            }
            Field::new(&mut self.side.wanted).faint("Search").icon("search").clear().wide(ui.available_width()).show(ui);
        });
        let find = self.side.wanted.to_lowercase();
        let rows: Vec<Row> = self.side.links.iter().flat_map(|l| &l.rows).filter(|r| find.is_empty() || r.title.to_lowercase().contains(&find) || r.words.to_lowercase().contains(&find)).cloned().collect();
        let mut go = None;
        let mut make = None;
        flow::scroll_y(ui, "links", |ui| {
            for g in ["Points here", "Points from here", "Wired to it", "Mentions it"] {
                let l: Vec<&Row> = rows.iter().filter(|r| r.group == g).collect();
                nest(match g { "Points here" => "arrow-down-to-dot", "Points from here" => "arrow-up-from-dot", "Wired to it" => "waypoints", _ => "text-search" }, g).id(("links", g)).info(&l.len().to_string()).show(ui, |ui| {
                    if l.is_empty() {
                        ui.faint("Nothing");
                    }
                    for r in l {
                        ui.horizontal(|ui| {
                            let wide = ui.available_width() - if g == "Mentions it" { 26.0 } else { 0.0 };
                            let b = ui.add(Btn::new(r.title.as_str()).icon(if r.path.extension().is_some_and(|e| e == "png" || e == "jpg") { "image" } else { "file-text" }).flat().left().wide(wide));
                            if b.clicked() {
                                go = Some((r.clone(), ui.input(|i| i.modifiers.ctrl)));
                            }
                            if g == "Mentions it" && ui.ico("link", "Makes a link of it").clicked() {
                                make = Some(r.clone());
                            }
                        });
                        if !r.words.is_empty() {
                            ui.faint(&r.words);
                        }
                    }
                });
            }
        });
        if let Some((r, new)) = go {
            let part = r.id.map_or(String::new(), |i| format!("box={i}"));
            self.go(cx, area, &r.path, &part, new);
        }
        if let (Some(r), Some(to)) = (make, path) {
            let title = at.page.borrow().doc.page.title();
            if let Ok(d) = self.docs.get(&r.path) {
                let mut l = d.borrow_mut();
                let folder = l.doc.folder().to_path_buf();
                let a = umodo_formats::address::Address::from_to(&folder, &to).to_string();
                if let Some((s, n)) = l.doc.page.find(&title, Exact::default(), true).into_iter().next() {
                    let g = boxcore::flat::Goes { to: Some(umodo_formats::types::common::Link::At(a)), part: None };
                    l.doc.page.does(Sel { from: s, to: Spot { at: s.at + n, ..s } }, Do::Look(Box::new(move |l| l.link = Some(g.clone()))));
                }
            }
            self.side.links = None;
        }
    }

    fn find_links(&mut self, area: Area, page: &Shared, key: u64, whole: bool) -> Vec<Row> {
        let mut out = vec![];
        let Some(root) = self.space_of(area) else { return out };
        let Ok(space) = self.space(&root) else { return out };
        let s = space.borrow();
        let (mine, id, title) = {
            let l = page.borrow();
            let b = l.doc.page.get(key);
            let id = b.and_then(|b| b.line.id.clone());
            (l.doc.path.clone(), id, if whole || key == l.doc.page.blocks[0].key { l.doc.page.title() } else { b.map(|b| b.text.text().to_string()).unwrap_or_default() })
        };
        let Some(mine) = mine else { return out };
        let top = whole || id.is_none();
        let row = |group, l: &Doc, b: u64, path: &Path, id: Option<String>, word: &str| {
            let title = if group == "Points from here" { name_of(path) } else { let t = l.page.get(b).map(|b| b.text.text().to_string()).unwrap_or_default(); if t.is_empty() { name_of(path) } else { t } };
            Row { group, title, path: path.into(), id, words: around(&l.page, b, word) }
        };
        for (n, e) in s.entries.iter().enumerate().filter(|e| e.1.what == Sort::Page) {
            // A look into the first few hundred. The index knows the others.
            if n > 600 {
                break;
            }
            let Ok(d) = self.docs.get(&e.path) else { continue };
            let Ok(l) = d.try_borrow() else { continue };
            if l.doc.form == Form::Shown {
                continue;
            }
            let own = Rc::ptr_eq(&d, page);
            for (b, to, part) in links_of(&l.doc, &s.entries) {
                let part = part.and_then(|p| p.strip_prefix("box=").map(str::to_string));
                let from = l.doc.page.get(b).and_then(|b| b.line.id.clone());
                if own && (whole || b == key) && (to != mine || part.is_some()) {
                    out.push(row("Points from here", &l.doc, b, &to, part.clone(), &name_of(&to)));
                }
                if to == mine && (top || part == id) && !(own && b == key) {
                    out.push(row("Points here", &l.doc, b, &e.path, from, &title));
                }
            }
            if title.chars().count() > 2 && !own {
                for (sp, _) in l.doc.page.find(&title, Exact::default(), true).into_iter().take(3) {
                    let linked = l.doc.page.get(sp.block).and_then(|b| b.words(sp.cell).map(|w| w.look_at(sp.at + 1).link.is_some())).unwrap_or(true);
                    let b = l.doc.page.box_of(sp.block).unwrap_or(0);
                    if !linked {
                        out.push(row("Mentions it", &l.doc, b, &e.path, l.doc.page.get(b).and_then(|b| b.line.id.clone()), &title));
                    }
                }
            }
        }
        let name = s.called(&mine);
        let me = id.clone().filter(|_| !whole).unwrap_or(name);
        for w in s.canvas().wires.good() {
            let other = if w.from == me { &w.to } else if w.to == me { &w.from } else { continue };
            let e = s.entries.iter().find(|e| e.name == *other);
            let t = s.canvas().things.good().find(|t| t.id.as_deref() == Some(other));
            let path = e.map(|e| e.path.clone()).or(t.and_then(|t| t.r#box.as_ref()).map(|b| s.root.join(b)));
            if let Some(p) = path {
                out.push(Row { group: "Wired to it", title: e.map_or_else(|| other.clone(), |e| name_of(&e.path)), path: p, id: e.is_none().then(|| other.clone()), words: w.title.clone().unwrap_or_default() });
            }
        }
        out
    }

    // ---- History.

    fn history(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(at) = self.at(area) else {
            return show::nothing(ui, "history", "No box is active", "Click one to see how its page was before.");
        };
        let mut l = at.page.borrow_mut();
        if l.doc.form != Form::Own {
            return show::nothing(ui, "history", "No history here", "Pages and boxes of Umodo keep one. This is a file of another kind.");
        }
        let now = cx.now();
        ui.horizontal(|ui| {
            if ui.btn("flag", "Name this version", "Ctrl+S").clicked() {
                self.side.name = Some(String::new());
            }
        });
        if let Some(n) = &mut self.side.name {
            let f = Field::new(n).faint("Name of this version").focus(true).wide(ui.available_width()).show(ui);
            if f.entered {
                let n = std::mem::take(n);
                self.side.name = None;
                if let Err(e) = l.doc.name_version(n.trim()) {
                    cx.toast("triangle-alert", e);
                }
            } else if f.done {
                self.side.name = None;
            }
        }
        // One entry for each time that somebody worked on it, not for each letter.
        struct Work { seq: u64, t: i64, by: String, name: Option<String>, changes: usize }
        let mut all: Vec<Work> = vec![];
        for r in &l.doc.history().steps {
            let (Some(seq), Some(t)) = (r.seq, r.t.micros()) else { continue };
            let by = r.by.clone().unwrap_or_default();
            let named = (r.did.as_deref() == Some("named")).then(|| r.note.clone().unwrap_or_default());
            match all.last_mut() {
                Some(w) if w.by == by && t - w.t < 1_800_000_000 && w.name.is_none() => {
                    (w.seq, w.t, w.name) = (seq, t, named);
                    w.changes += r.changes.len();
                }
                _ => all.push(Work { seq, t, by, name: named, changes: r.changes.len() }),
            }
        }
        if all.is_empty() {
            return show::nothing(ui, "history", "Nothing yet", "What you change from now on can be brought back here.");
        }
        let chosen = self.side.version.filter(|v| all.iter().any(|w| w.seq == *v));
        let high = (ui.available_height() - if chosen.is_some() { 150.0 } else { 0.0 }).max(80.0);
        ui.allocate_ui(vec2(ui.available_width(), high), |ui| flow::scroll_y(ui, "versions", |ui| {
            for w in all.iter().rev() {
                let title = w.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| umodo_core::ago(w.t, &now));
                if ui.add(Btn::new(title.as_str()).icon(if w.name.is_some() { "flag" } else { "clock" }).flat().left().on(chosen == Some(w.seq)).wide(ui.available_width())).clicked() {
                    self.side.version = if chosen == Some(w.seq) { None } else { Some(w.seq) };
                }
                let who = match w.by.split_once(':') { Some(("agent", n)) => format!("{}, an AI", theme::pretty(n)), Some((_, n)) => theme::pretty(n), None if w.by == "user" => "You".into(), None => w.by.clone() };
                ui.faint(&format!("      {who}, {}{}", if w.changes == 1 { "1 change".to_string() } else { format!("{} changes", w.changes) }, if w.name.is_some() { format!(", {}", umodo_core::ago(w.t, &now)) } else { String::new() }));
            }
        }));
        let Some(seq) = chosen else { return };
        let was = l.doc.as_it_was(seq);
        ui.horizontal(|ui| {
            ui.lit(&mut self.side.differs, "diff", "Show what changed", "What is gone since then, and what is new");
            if ui.btn("undo-2", "Bring it back", "A change like any other: nothing after it is lost").clicked() {
                l.doc.bring_back(seq);
                cx.changed(area);
            }
        });
        let t = th(ui);
        flow::scroll_y(ui, "as it was", |ui| {
            let text = |p: &Page| p.blocks.iter().map(|b| plain(b)).filter(|s| !s.is_empty()).collect::<Vec<_>>();
            let (a, b) = (text(&was), text(&l.doc.page));
            if self.side.differs {
                for s in a.iter().filter(|s| !b.contains(s)) {
                    ui.colored(&format!("− {s}"), t.c.danger_text);
                }
                for s in b.iter().filter(|s| !a.contains(s)) {
                    ui.colored(&format!("+ {s}"), t.c.accent_light);
                }
                if a == b {
                    ui.faint("It is the same as now.");
                }
            } else {
                for s in &a {
                    ui.ent("", s);
                }
            }
        });
    }

    // ---- Page View.

    fn page_view(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let mut convert = false;
        let (fonts, usual) = (self.faces(), self.usual(area));
        let mut all = None;
        let Some(Surface::Page(a)) = self.all.get_mut(&area) else { return };
        let page = a.page.clone();
        let mut l = page.borrow_mut();
        let form = l.doc.form;
        let p = &mut l.doc.page;
        // Names give way to controls.
        let k = th(ui).size.zoom;
        let (tight, small) = (flow::tight(ui, 790.0 * k), flow::tight(ui, 500.0 * k));
        let name = |s: &'static str| if tight { "" } else { s };
        flow::row(ui, |ui| {
            if !matches!(form, Form::Markdown | Form::Code) {
                // A page that isn't in a space only has its own look.
                if a.space.is_some() {
                    toggle::segments(ui, &mut a.whose, &[(Whose::Page, "file-text", "", "What follows is set for this page"), (Whose::Space, "shapes", "", "What follows is set for all pages of the space that don't have their own")]);
                } else {
                    a.whose = Whose::Page;
                }
                let mine = a.whose == Whose::Page;
                let was = if mine { look::said(&p.head) } else { usual.clone() };
                let mut d = Dress { own: was.clone(), under: if mine { usual } else { Default::default() }, back: if mine && a.space.is_some() { "Like the other pages of the space" } else { "Back to default" }, menu: false };
                d.theme(ui, small);
                d.width(ui, if small { 0.0 } else { 80.0 });
                let r = ui.add(Btn::new(name("Fonts")).icon("a-large-small").arrow().tip("The fonts of texts, titles and code"));
                pop::panel(&r, |ui| {
                    ui.set_width(330.0 * th(ui).size.zoom);
                    d.menu = true;
                    d.fonts(ui, &fonts);
                });
                if d.own != was {
                    if mine { look::dress(p, &was, d.own, a.view.edit.sel) } else { all = Some(d.own) }
                    cx.changed(area);
                }
            } else if form == Form::Markdown {
                convert = ui.btn("wand-sparkles", "Convert", "Makes a page of Umodo of this Markdown note, with everything that boxes can do").clicked();
            }
            let mut on = core().settings.is_on("idex", "numbers");
            if ui.lit(&mut on, "list-ordered", name("Numbers"), "Numbers on boxes: 1.2.3").clicked() {
                let _ = core().settings.set("idex", "numbers", Some(json!(on)));
            }
            ui.lit(&mut a.view.edit.only_read, "book", name("Only read"), "Only read: nothing can be changed by mistake");
            let n = p.word_count(Some(a.view.edit.sel).filter(|s| !s.is_empty()));
            ui.faint(&format!("{} words, {} min", number::write(n as f64, 1.0), (n as f32 / 220.0).ceil().max(1.0)));
        });
        if convert {
            let was = l.doc.path.clone();
            let mut d = Doc::new(l.doc.folder());
            d.page.blocks = l.doc.page.blocks.clone();
            d.page.version += 1;
            if d.page.title().is_empty() && let Some(w) = &was {
                let name = name_of(w);
                d.page.change("Title", Sel::default(), |p| std::sync::Arc::make_mut(&mut p.blocks[0]).text = name.as_str().into());
            }
            match d.save() {
                Ok(()) => {
                    let new = d.path.clone().unwrap_or_default();
                    if let Some(w) = was {
                        core().step("The note is as before", &[w.clone(), new]);
                        let _ = core().sys.trash(&w);
                    }
                    l.doc.become_of(d);
                    cx.toast("wand-sparkles", "It is a page of Umodo now. The note is in the recycle bin.");
                    cx.changed(area);
                }
                Err(e) => cx.toast("triangle-alert", e),
            }
        }
        drop(l);
        if let Some(l) = all {
            self.dress_all(cx, area, l);
        }
    }
}

/// Makes a point with a box to tick of a line, or an ordinary line again.
fn tick(p: &mut Page, s: Sel, _now: f64) {
    let Some(b) = p.get(s.to.block) else { return };
    let on = b.text.things().iter().any(|t| matches!(t, boxcore::flat::Thing::Part(_)));
    p.set(s.to.block, "Checkbox", s, |b| {
        if on {
            b.text.remove(0..1);
        } else {
            b.kind = Kind::Bullet;
            b.line.level.get_or_insert(1);
            b.text.insert_flat(0, boxcore::page::checkbox(false));
        }
    });
}

fn plain(b: &Block) -> String {
    match b.kind {
        Kind::Table => b.cells.iter().map(|r| r.iter().map(|c| c.text()).collect::<Vec<_>>().join(" | ")).collect::<Vec<_>>().join("\n"),
        _ => b.text.text().into(),
    }
}

/// The words around a text, in a box.
fn around(p: &Page, key: u64, word: &str) -> String {
    let Some(i) = p.index(key) else { return String::new() };
    let low = word.to_lowercase();
    for b in p.blocks[i + 1..].iter().take_while(|b| b.kind != Kind::Box) {
        let t = plain(b).replace(boxcore::flat::OBJECT, "").replace('\n', " ");
        let l = t.to_lowercase();
        if let Some(at) = l.find(&low) {
            let c: Vec<char> = t.chars().collect();
            let at = l[..at].chars().count();
            let (from, to) = (at.saturating_sub(40), (at + 60).min(c.len()));
            return format!("{}{}{}", if from > 0 { "…" } else { "" }, c[from..to].iter().collect::<String>().trim(), if to < c.len() { "…" } else { "" });
        }
    }
    String::new()
}

struct Hit {
    page: Shared,
    at: Spot,
    len: usize,
}

/// All places with these words, which light up from now on.
fn hits(s: Option<&mut Surface>, find: &str, exact: bool, words: bool) -> Vec<Hit> {
    let mut out = vec![];
    let ex = if exact { Exact { case: true, accents: true } } else { Exact::default() };
    let mut one = |page: &Shared, marks: &mut Vec<(Spot, usize)>| {
        let Ok(l) = page.try_borrow() else { return };
        *marks = l.doc.page.find(find, ex, words);
        out.extend(marks.iter().map(|m| Hit { page: page.clone(), at: m.0, len: m.1 }));
    };
    match s {
        Some(Surface::Page(p)) => one(&p.page, &mut p.view.edit.marks),
        Some(Surface::Canvas(b)) => b.view.sheets().for_each(|(_, p, e)| one(p, &mut e.marks)),
        None => {}
    }
    out
}
