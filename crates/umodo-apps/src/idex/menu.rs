//! The menu of a box, what fills an empty one, and all commands.

use super::wiring::Act;
use super::{Idex, STYLES, Surface};
use boxcore::canvasview::{Tool, What};
use boxcore::file::{Doc, Form, name_of};
use boxcore::flat::Goes;
use boxcore::page::{Block, Do, Kind, Sel, Spot};
use boxcore::space::{Sort, Space};
use boxcore::tile::Level;
use egui::{Id, Pos2, Ui, pos2, vec2};
use metalcore::pop::{Ended, Pop};
use metalcore::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use umodo_core::core;
use umodo_formats::types::common::Link;
use umodo_host::*;

/// What is looked for in a small window: a file, a part of an app, where a link goes.
struct Choose {
    area: Area,
    /// The line that it fills. None: a new one.
    key: Option<u64>,
    what: &'static str,
    at: Pos2,
    find: String,
    asked: Option<String>,
    rows: Vec<One>,
    fresh: bool,
}

#[derive(Clone)]
struct One {
    icon: String,
    title: String,
    about: String,
    path: Option<PathBuf>,
    /// A part of an app: which app, which area.
    part: Option<(String, String)>,
    /// A web address, or a box of this page.
    to: Option<Goes>,
}

#[derive(Default)]
pub(crate) struct Menu {
    fresh: Option<(Area, Option<String>, Pos2)>,
    open: Option<(Area, Option<String>)>,
    choose: Option<Choose>,
    /// The menu was asked for in a text.
    pub text: bool,
    /// Where on the canvas it goes.
    pub to: Option<Pos2>,
    /// Commands that need the window.
    wants: Vec<(Area, String)>,
    /// A question before something is deleted: how many boxes.
    sure: Option<(Area, usize)>,
}

impl Menu {
    pub fn open(&mut self, area: Area, name: Option<String>, at: Pos2) {
        self.fresh = Some((area, name, at));
        self.text = false;
    }
    pub fn choose(&mut self, area: Area, key: Option<u64>, what: &'static str, at: Pos2) {
        self.choose = Some(Choose { area, key, what, at, find: String::new(), asked: None, rows: vec![], fresh: true });
        self.to = None;
    }
}

const PICTURES: &str = "<ext:png | ext:jpg | ext:jpeg | ext:webp | ext:gif | ext:svg>";

impl Idex {
    /// What lies over the page or the canvas, and what commands left to do.
    pub(super) fn item_menu(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let l = std::mem::take(&mut self.menu.wants);
        for (a, w) in l {
            if a == area { self.want(ui, cx, area, &w) } else { self.menu.wants.push((a, w)) }
        }
        let fresh = self.menu.fresh.take_if(|f| f.0 == area);
        if let Some(f) = &fresh {
            self.menu.open = Some((f.0, f.1.clone()));
        }
        if let Some((_, name)) = self.menu.open.clone().filter(|m| m.0 == area) {
            let mut act = None;
            pop::menu_at(ui, Id::unique(("idex menu", area)), fresh.map(|f| f.2), |ui| act = self.menu_of(ui, area, name.as_deref()));
            if let Some(a) = act {
                self.menu.open = None;
                self.want(ui, cx, area, &a);
            }
        }
        if self.menu.choose.as_ref().is_some_and(|c| c.area == area) {
            self.chooser(ui, cx);
        }
        if let Some((_, n)) = self.menu.sure.filter(|s| s.0 == area)
            && let Some(yes) = pop::confirm(ui.ctx(), "delete boxes", &format!("Delete {n} boxes?"), "Their files go to the recycle bin, and Ctrl+Z brings them back.", "Delete")
        {
            self.menu.sure = None;
            if yes {
                self.delete(cx, area);
            }
        }
    }

    /// The rows of the menu. What was clicked, as a command.
    fn menu_of(&mut self, ui: &mut Ui, area: Area, name: Option<&str>) -> Option<String> {
        let mut out = None;
        let nodes: Vec<u64> = self.nodes_at(area).into_iter().filter(|k| self.nodes.all.get(k).is_some_and(|n| n.doo.is_some())).collect();
        let busy = nodes.iter().any(|k| { let n = &self.nodes.all[k]; n.is_running() || n.waits });
        let keep = nodes.iter().all(|k| self.nodes.all[k].keeps);
        let mut row = |ui: &mut Ui, icon: &str, text: &str, hot: &str, what: &str| if pop::menu_item(ui, icon, text, hot).clicked() { out = Some(what.to_string()) };
        let Some(name) = name else {
            // On empty canvas.
            row(ui, "square-plus", "New box here", "", "box-here");
            row(ui, "plus", "Add…", "Shift+A", "add");
            row(ui, "clipboard-paste", "Paste", "Ctrl+V", "paste-here");
            pop::menu_line(ui);
            row(ui, "frame", "Frame", "G", "frame");
            row(ui, "box-select", "Select all", "Ctrl+A", "select-all");
            row(ui, "scan", "Fit", "Shift+Z", "fit");
            return out;
        };
        let (canvas, many, what, folder) = match self.all.get(&area) {
            Some(Surface::Canvas(b)) => (true, b.view.chosen().len(), b.view.item(name).map(|i| i.what).unwrap_or_default(), b.view.item(name).is_some_and(|i| i.parent.is_some() || i.under > 0)),
            _ => (false, 1, What::Box, false),
        };
        if many > 1 {
            pop::menu_title(ui, &format!("{many} boxes"));
            if nodes.len() > 1 {
                row(ui, "workflow", "Make doo group", "", "make-group");
            }
            row(ui, "merge", "Merge the selected boxes", "", "merge-all");
            row(ui, "frame", "Frame around them", "G", "frame");
            row(ui, "network", "Tidy up", "", "tidy");
            pop::menu_line(ui);
            if pop::menu_danger(ui, "trash-2", "Delete", "X").clicked() { out = Some("delete".into()) }
            return out;
        }
        if self.menu.text {
            let some = self.edit(area, |e, _| !e.sel.is_empty()).unwrap_or(false);
            if some {
                row(ui, "scissors", "Cut", "Ctrl+X", "cut-text");
                row(ui, "copy", "Copy", "Ctrl+C", "copy-text");
            }
            row(ui, "clipboard-paste", "Paste", "Ctrl+V", "paste-text");
            row(ui, "link", "Link…", "Ctrl+K", "link");
            pop::menu_line(ui);
        }
        if !nodes.is_empty() {
            row(ui, if busy { "square" } else { "play" }, if busy { "Stop" } else { "Run" }, "Ctrl+Enter", "run-node");
            row(ui, "list-start", "Run all up to here", "Ctrl+Shift+Enter", "run-to-here");
            row(ui, "snowflake", if keep { "Let the result go" } else { "Keep the result" }, "", "keep-result");
            if nodes.len() > 1 {
                row(ui, "workflow", "Make doo group", "", "make-group");
            }
            pop::menu_line(ui);
        }
        if what == What::Screen {
            row(ui, "pencil", "Draw on it", "", "dive");
            row(ui, "scan", "Fit", "Shift+Z", "fit");
        } else if what == What::Frame {
            row(ui, "pencil", "Rename", "F2", "rename");
            row(ui, "scan", "Fit", "Shift+Z", "fit");
        } else {
            row(ui, "log-in", "Dive in", "", "dive");
            row(ui, if canvas { "file-text" } else { "shapes" }, if canvas { "Slide to its page" } else { "Slide to the canvas" }, "Alt+Wheel", "slide");
        }
        pop::menu_line(ui);
        pop::submenu(ui, "brush", "Look", |ui| {
            for (h, n) in [(None, "No color"), (Some(5.0), "Red"), (Some(28.0), "Orange"), (Some(45.0), "Yellow"), (Some(150.0), "Green"), (Some(215.0), "Blue"), (Some(262.0), "Purple"), (Some(320.0), "Pink")] {
                let c = h.map_or(th(ui).c.muted, |h: f32| th(ui).hue(h));
                let r = pop::menu_item(ui, "square", n, "");
                ui.painter().rect_filled(egui::Rect::from_center_size(pos2(r.rect.min.x + 14.0, r.rect.center().y), vec2(11.0, 11.0)), 3.0, c);
                if r.clicked() {
                    out = Some(format!("tint {}", h.map_or(-1.0, |h| h)));
                }
            }
        });
        let mut row = |ui: &mut Ui, icon: &str, text: &str, hot: &str, what: &str| if pop::menu_item(ui, icon, text, hot).clicked() { out = Some(what.to_string()) };
        if what == What::Box {
            row(ui, "square-pen", "Title, tags and size", "", "box-panel");
            pop::menu_line(ui);
            if canvas {
                row(ui, "network", "New box under it", "Tab", "under");
            } else {
                row(ui, "square-plus", "New box below", "Ctrl+Enter", "new-box");
                row(ui, "columns-2", "New box beside", "Ctrl+Shift+Enter", "new-beside");
            }
            pop::submenu(ui, "layout-dashboard", "Slots and panes", |ui| {
                for (level, l) in [("slot", "Slot"), ("pane", "Pane")] {
                    for (side, icon, s) in [("left", "panel-left", "at the left"), ("right", "panel-right", "at the right"), ("top", "panel-top", "above"), ("bottom", "panel-bottom", "below")] {
                        if pop::menu_item(ui, icon, &format!("{l} {s}"), "").clicked() {
                            out = Some(format!("tile {level} {side}"));
                        }
                    }
                    pop::menu_line(ui);
                }
                for (icon, text, what) in [("equal", "Slots alike", "even"), ("fold-horizontal", "Slots as large as their content", "fit-slots")] {
                    if pop::menu_item(ui, icon, text, "").clicked() {
                        out = Some(what.into());
                    }
                }
            });
            let mut row = |ui: &mut Ui, icon: &str, text: &str, hot: &str, what: &str| if pop::menu_item(ui, icon, text, hot).clicked() { out = Some(what.to_string()) };
            row(ui, "copy", "Duplicate", "", "duplicate");
            if !canvas {
                row(ui, "merge", "Merge into the box above", "", "merge-up");
            }
            if folder {
                row(ui, "scissors", "Out of its stak", "", "unjoin");
            }
            row(ui, "file-output", "Convert to a file", "", "convert");
        }
        let mut row = |ui: &mut Ui, icon: &str, text: &str, hot: &str, what: &str| if pop::menu_item(ui, icon, text, hot).clicked() { out = Some(what.to_string()) };
        if canvas {
            row(ui, "pin", "Pin in place, or let go", "", "pin");
        }
        if canvas && !matches!(what, What::Frame | What::Screen) {
            row(ui, "chevrons-up-down", "Fold away, or open", "", "fold");
        }
        if matches!(what, What::Box | What::File) {
            row(ui, "folder-open", "Show in Explorer", "", "show");
        }
        pop::menu_line(ui);
        if pop::menu_danger(ui, "trash-2", "Delete", "X").clicked() { out = Some("delete".into()) }
        out
    }

    // ---- Choosing.

    fn chooser(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(mut c) = self.menu.choose.take() else { return };
        let mut chosen = None;
        let area = c.area;
        if c.asked.as_ref() != Some(&c.find) {
            c.rows = self.found(&c);
            c.asked = Some(c.find.clone());
        }
        let faint = match c.what { "picture" => "Search a picture", "area" => "Search a part of an app", "link" => "Search, or type an address", _ => "Search a file" };
        let room = ui.ctx().content_rect();
        let at = pos2(c.at.x.min(room.max.x - 340.0).max(4.0), c.at.y.min(room.max.y - 330.0).max(4.0));
        let p = Pop::quick(("choose", area)).at(at).wide(330.0).show(ui.ctx(), |ui| {
            let fresh = std::mem::take(&mut c.fresh);
            let f = Field::new(&mut c.find).icon("search").faint(faint).wide(ui.available_width()).focus(fresh).show(ui);
            egui::ScrollArea::vertical().max_height(280.0).auto_shrink([false, true]).show(ui, |ui| {
                let mut last = "";
                for (n, r) in c.rows.iter().enumerate() {
                    if r.about != last && c.what == "area" {
                        last = &r.about;
                        pop::menu_title(ui, last);
                    }
                    let resp = ui.add(Btn::new(r.title.as_str()).icon(r.icon.as_str()).flat().left().on(n == 0 && !c.find.is_empty()).wide(ui.available_width()).tip(r.about.as_str()));
                    if resp.clicked() {
                        chosen = Some(n);
                    }
                }
                if c.rows.is_empty() {
                    ui.faint(if core().index().is_none() { "The index is still being read" } else { "Nothing is called that" });
                }
            });
            if f.entered && !c.rows.is_empty() {
                chosen = Some(0);
            }
        });
        if c.rows.is_empty() && !c.find.is_empty() && core().index().is_none() {
            ui.ctx().request_repaint_after_secs(0.3);
            c.asked = None;
        }
        match chosen.and_then(|n| c.rows.get(n).cloned()) {
            Some(r) => self.chose(ui, cx, &c, r),
            None if p.ended == Some(Ended::Left) => {}
            None => self.menu.choose = Some(c),
        }
    }

    /// What fits what was typed: first what is in this space.
    fn found(&mut self, c: &Choose) -> Vec<One> {
        let words: Vec<String> = umodo_formats::fold::fold(&c.find).split_whitespace().map(str::to_string).collect();
        let fits = |s: &str| { let s = umodo_formats::fold::fold(s); words.iter().all(|w| s.contains(w.as_str())) };
        let one = |icon: &str, title: String, about: String| One { icon: icon.into(), title, about, path: None, part: None, to: None };
        let mut out = vec![];
        if c.what == "area" {
            for m in core().apps.read().unwrap().iter().filter(|m| !matches!(m.name.as_str(), "umodo" | "launcher" | "omni")) {
                for a in m.areas.iter().filter(|a| !a.hidden && fits(&format!("{} {}", m.title, a.title))) {
                    out.push(One { part: Some((m.name.clone(), a.name.clone())), ..one(&a.icon, a.title.clone(), m.title.clone()) });
                }
            }
            return out;
        }
        if c.what == "link" {
            let f = c.find.trim();
            if f.contains("://") || f.starts_with("www.") || f.contains('.') && !f.contains(' ') && f.rsplit('.').next().is_some_and(|e| matches!(e, "com" | "org" | "net" | "io" | "dev" | "eu" | "de" | "es" | "it" | "fr" | "uk")) {
                let u = if f.contains("://") { f.to_string() } else { format!("https://{f}") };
                out.push(One { to: Some(Goes { to: Some(Link::At(u.clone())), part: None }), ..one("globe", u, "Opens in the browser".into()) });
            }
            // The boxes of this page.
            if let Some(at) = self.at(c.area) {
                let l = at.page.borrow();
                for b in l.doc.page.blocks.iter().filter(|b| b.kind == Kind::Box && !b.text.is_empty() && fits(b.text.text())).take(8) {
                    if let Some(id) = &b.line.id {
                        out.push(One { to: Some(Goes { to: None, part: Some(format!("box={id}")) }), ..one("square", b.text.text().into(), "A box of this page".into()) });
                    }
                }
            }
        }
        let picture = |p: &std::path::Path| umodo_core::pictures::is_picture(p);
        if let Some(root) = self.space_of(c.area)
            && let Ok(s) = self.space(&root)
        {
            for e in s.borrow().entries.iter().filter(|e| (c.what != "picture" || picture(&e.path)) && e.what == Sort::Page || c.what == "link") {
                if fits(&name_of(&e.path)) && out.len() < 60 {
                    out.push(One { path: Some(e.path.clone()), ..one(if picture(&e.path) { "image" } else if e.what == Sort::Space { "shapes" } else { "file-text" }, name_of(&e.path), format!("In this space: {}", e.name)) });
                }
            }
        }
        if let Some(u) = core().index() {
            let all = if c.what == "picture" { PICTURES } else { "@file" };
            let ask = format!("{} {all} !is:hidden !is:system {}", c.find, if c.find.trim().is_empty() { "sort:modified" } else { "" });
            for f in u.search(ask.as_str(), 0..40).rows.into_iter().filter_map(|r| r.file).filter(|f| !f.is_folder()) {
                let p = umodo_core::index::path(&f.path);
                if !out.iter().any(|o| o.path.as_ref() == Some(&p)) {
                    out.push(One { about: core().home.short(&p), path: Some(p), ..one(if c.what == "picture" { "image" } else { "file" }, f.name.clone(), String::new()) });
                }
            }
        }
        out
    }

    fn chose(&mut self, ui: &Ui, cx: &mut Cx, c: &Choose, r: One) {
        let now = ui.input(|i| i.time);
        let area = c.area;
        if c.what == "link" {
            let folder = self.at(area).map(|a| a.page.borrow().doc.folder().to_path_buf()).unwrap_or_default();
            let g = r.to.unwrap_or_else(|| Goes { to: r.path.as_ref().map(|p| Link::At(umodo_formats::address::Address::from_to(&folder, p).to_string())), part: None });
            self.edit(area, |e, p| {
                if e.sel.is_empty() {
                    e.does(p, Do::Type(r.title.clone(), Some(boxcore::flat::Look { link: Some(g.clone()), ..Default::default() })), now);
                } else {
                    e.does(p, Do::Look(Box::new(move |l| l.link = Some(g.clone()))), now);
                }
            });
            cx.changed(area);
            return;
        }
        if let Some((app, kind)) = r.part {
            let to = self.menu.to.take();
            let Some(k) = c.key else { return self.add_part(ui, cx, area, &app, &kind, &Value::Null, to) };
            let u = umodo_formats::types::work::Ui::Area(Box::new(umodo_formats::types::work::Area { app: Some(app), area: Some(kind), ..Default::default() }));
            self.edit(area, |e, p| p.set(k, "Part of an app", e.sel, |b| (b.kind, b.text, b.line.ui, b.line.height) = (Kind::Embed, r.title.as_str().into(), Some(u), Some(340.0))));
            cx.changed(area);
            return;
        }
        let Some(p) = r.path else { return };
        match c.key {
            // In the place of an empty one, or of another file.
            Some(k) => {
                let new = self.embed(area, &p);
                self.edit(area, |e, page| page.set(k, "Embed", e.sel, |b| {
                    b.kind = Kind::Embed;
                    b.line.file = new.line.file.clone();
                    b.text = new.text.clone();
                }));
                cx.changed(area);
            }
            None => {
                let b = self.embed(area, &p);
                let inside = self.edit(area, |e, _| e.focus).unwrap_or(false);
                let to = self.menu.to.take();
                if inside && to.is_none() {
                    self.edit(area, |e, page| e.does(page, Do::Insert(vec![b]), now));
                    cx.changed(area);
                } else {
                    self.add_file(ui, cx, area, &p, to);
                }
            }
        }
    }

    // ---- Commands.

    pub(super) fn does(&mut self, cx: &mut Cx, r: &Run) -> bool {
        if self.over_key(cx, r) {
            return true;
        }
        match r.command.as_str() {
            "new-page" => {
                let s = r.area.or(self.last).and_then(|a| self.space_of(a));
                cx.open("page", How::Tab, r.area, s.map_or(Value::Null, |s| json!({ "in": s })));
                return true;
            }
            "new-canvas" => {
                cx.open("canvas", How::Tab, r.area, Value::Null);
                return true;
            }
            "draw-on" => {
                if let Some(p) = r.args.0["path"].as_str() {
                    self.draw_on(cx, std::path::Path::new(p));
                }
                return true;
            }
            _ => {}
        }
        let Some(area) = r.area.filter(|a| self.all.contains_key(a)).or(self.last).filter(|a| self.all.contains_key(a)) else { return false };
        match r.command.as_str() {
            "undo" | "redo" => self.back(cx, area, r.command == "redo"),
            "draw" => {
                if core().app("drawdoo").is_none() {
                    cx.toast("pencil", "Drawdoo isn't here: it is what draws");
                } else if let Some(b) = self.board(area) {
                    b.view.draw();
                }
            }
            "search" => {
                let words = self.edit(area, |e, p| p.copy(e.sel).first().filter(|_| !e.sel.is_empty()).map(|b| b.text.text().to_string())).flatten();
                self.side.search(words);
                cx.say(Say::Section { area, name: "search".into(), show: Some(true) });
            }
            "add" => {
                self.side.go_add = true;
                self.side.adds.clear();
                cx.say(Say::Section { area, name: "add".into(), show: Some(true) });
            }
            "name-version" => {
                self.side.name = Some(String::new());
                cx.say(Say::Section { area, name: "history".into(), show: Some(true) });
            }
            "tiling" => match self.all.get_mut(&area) {
                Some(Surface::Page(p)) => {
                    let on = !p.view.tiler.hand.bullets && !p.view.first.hand.bullets;
                    (p.view.tiler.hand.bullets, p.view.first.hand.bullets) = (on, on);
                    cx.changed(area);
                }
                Some(Surface::Canvas(b)) => {
                    b.view.tiler.hand.bullets = !b.view.tiler.hand.bullets;
                    if b.view.tiler.hand.bullets && b.view.selected.len() != 1 {
                        b.view.tiler.hand.bullets = false;
                        cx.toast("layout-dashboard", "Click a box first: tiling mode adds slots and panes to it");
                    }
                    cx.changed(area);
                }
                None => {}
            },
            "slide" => self.slide(cx, area, false),
            "dive" => match (r.args.0["at"][0].as_f64(), r.args.0["at"][1].as_f64()) {
                (Some(x), Some(y)) => self.dive_at(cx, area, egui::pos2(x as f32, y as f32)),
                _ => self.dive(cx, area),
            },
            "out" => drop(self.out(cx, area)),
            "fill" => self.fill(cx, area, r.args.0["key"].as_str().unwrap_or("")),
            "pin-area" => self.pin(cx, r.args.0["from"].as_u64().unwrap_or(0)),
            "back" | "forth" => {
                let Some(p) = self.paper(area) else { return false };
                let Some(to) = (if r.command == "back" { p.back.pop() } else { p.forth.pop() }) else { return true };
                let here = p.page.borrow().doc.path.clone();
                let (mut b, mut f) = (std::mem::take(&mut p.back), std::mem::take(&mut p.forth));
                if r.command == "back" { f.extend(here) } else { b.extend(here) }
                self.show_page(cx, area, &to);
                if let Some(p) = self.paper(area) {
                    (p.back, p.forth) = (b, f);
                }
            }
            // The others need the window, for the keyboard and the time.
            w => self.menu.wants.push((area, w.into())),
        }
        cx.waker.wake();
        true
    }

    fn back(&mut self, cx: &mut Cx, area: Area, forth: bool) {
        if self.undress(cx, area, forth) {
            return;
        }
        match self.all.get_mut(&area) {
            Some(Surface::Page(p)) => {
                let mut l = p.page.borrow_mut();
                if let Some((_, s)) = l.doc.page.go_back(forth, p.view.edit.sel) {
                    p.view.edit.go(s, 0.0);
                    p.view.edit.reveal = true;
                }
            }
            Some(Surface::Canvas(b)) => {
                b.view.undo(&mut b.space.borrow_mut(), &mut self.docs, forth);
            }
            None => {}
        }
        cx.changed(area);
    }

    fn delete(&mut self, cx: &mut Cx, area: Area) {
        let trash = |p: &std::path::Path| core().sys.trash(p);
        match self.all.get_mut(&area) {
            Some(Surface::Canvas(b)) => {
                if let Err(e) = b.view.delete(&mut b.space.borrow_mut(), &mut self.docs, &trash) {
                    cx.toast("circle-alert", e);
                }
            }
            Some(Surface::Page(p)) => {
                let Some(k) = p.view.active else { return };
                let mut l = p.page.borrow_mut();
                let page = &mut l.doc.page;
                if page.blocks[0].key == k {
                    return cx.toast("circle-alert", "This box is the whole page. Delete it on the canvas or in the Overview");
                }
                // The next one is active then.
                let boxes = page.boxes();
                let i = boxes.iter().position(|b| b.key == k).unwrap_or(1);
                let s = page.does(Spot::new(k, 0).into(), Do::RemoveBox);
                p.view.edit.go(s, 0.0);
                p.view.active = page.boxes().get(i.min(page.boxes().len() - 1)).map(|b| b.key);
            }
            None => {}
        }
        cx.changed(area);
    }

    pub(super) fn want(&mut self, ui: &Ui, cx: &mut Cx, area: Area, w: &str) {
        let now = ui.input(|i| i.time);
        if let Some(s) = STYLES.iter().find(|s| s.0 == w) {
            self.edit(area, |e, p| e.toggle(p, s.4, now));
            return cx.changed(area);
        }
        let caret = match self.all.get(&area) { Some(Surface::Page(p)) => p.view.edit.focus, Some(Surface::Canvas(b)) => b.view.text_has_focus(), None => return };
        let mouse = ui.input(|i| i.pointer.latest_pos()).unwrap_or_default();
        match w {
            "slide" => return self.slide(cx, area, false),
            "dive" => return self.dive(cx, area),
            "merge-all" => return self.merge(cx, area),
            "run-node" | "run-to-here" | "keep-result" => {
                let l: Vec<u64> = self.nodes_at(area).into_iter().filter(|k| self.nodes.all.get(k).is_some_and(|n| n.doo.is_some())).collect();
                let busy = l.iter().any(|k| { let n = &self.nodes.all[k]; n.is_running() || n.waits });
                let keep = !l.iter().all(|k| self.nodes.all[k].keeps);
                for k in l {
                    self.node_does(cx, area, match w { "run-node" if busy => Act::Stop(k), "run-node" => Act::Run(k), "run-to-here" => Act::UpTo(k), _ => Act::Keep(k, keep) });
                }
                return ui.ctx().request_repaint();
            }
            "make-group" => return self.node_group(ui, cx, area),
            "delete" if self.nodes.hand.picked.is_some() => {
                let w = self.nodes.hand.picked.take().into_iter().collect();
                return self.node_does(cx, area, Act::Cut(w));
            }
            "box-panel" => return cx.say(Say::Section { area, name: "box".into(), show: Some(true) }),
            "add" => {
                self.side.go_add = true;
                return cx.say(Say::Section { area, name: "add".into(), show: Some(true) });
            }
            "link" => return self.menu.choose(area, None, "link", mouse),
            "show" => {
                if let Some(p) = self.at(area).and_then(|a| a.page.borrow().doc.path.clone()) {
                    cx.open_in("explorer", "contents", How::Best, Some(area), json!({ "path": p }));
                }
                return;
            }
            "delete" => {
                let n = self.board(area).map_or(1, |b| if b.view.wire.is_some() { 1 } else { b.view.chosen().len() });
                if n > 3 { self.menu.sure = Some((area, n)) } else { self.delete(cx, area) }
                return;
            }
            "cut-text" | "copy-text" => {
                self.edit(area, |e, p| {
                    e.copy(ui, p);
                    if w == "cut-text" { e.does(p, Do::Remove, now) }
                });
                return cx.changed(area);
            }
            "paste-text" | "paste-here" => {
                let t = core().clips.all.read().unwrap().iter().max_by_key(|e| e.at).map(|e| e.text.clone()).filter(|t| !t.is_empty());
                let Some(t) = t else { return cx.toast("clipboard", "There is no text on the clipboard") };
                if w == "paste-here" {
                    self.add(ui, cx, area, None, None);
                }
                self.edit(area, |e, p| e.paste(p, &t, now));
                return cx.changed(area);
            }
            "convert" => return self.convert(cx, area),
            "duplicate" => return self.duplicate(ui, cx, area),
            _ => {}
        }
        if let Some(h) = w.strip_prefix("tint ").and_then(|h| h.parse::<f32>().ok()) {
            let hue = (h >= 0.0).then_some(h);
            match self.all.get_mut(&area) {
                Some(Surface::Canvas(b)) => {
                    let l = b.view.chosen();
                    b.view.tint(&mut b.space.borrow_mut(), &l, hue);
                }
                Some(Surface::Page(p)) => if let Some(k) = p.view.active {
                    p.page.borrow_mut().doc.page.set(k, "Color", Sel::default(), |b| b.line.tint = hue.map(|h| h as f64));
                },
                None => {}
            }
            return cx.changed(area);
        }
        match self.all.get_mut(&area) {
            Some(Surface::Page(p)) => {
                let mut l = p.page.borrow_mut();
                let page = &mut l.doc.page;
                let e = &mut p.view.edit;
                let active = p.view.active.or(page.box_of(e.sel.to.block)).unwrap_or(page.blocks[0].key);
                if !caret {
                    e.go(Spot::new(active, 0), now);
                }
                let boxes = page.boxes();
                let i = boxes.iter().position(|b| b.key == active).unwrap_or(0);
                let mut to = |n: usize| if let Some(b) = boxes.get(n) { (p.view.active, p.view.to) = (Some(b.key), Some(b.key)) };
                match w {
                    "leave" if p.view.tiler.is_busy() || p.view.first.is_busy() => {
                        (p.view.tiler.hand, p.view.first.hand) = Default::default();
                    }
                    "leave" => {
                        if caret {
                            p.view.active = page.box_of(e.sel.to.block);
                            e.focus = false;
                            ui.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
                        } else if p.view.only.is_some() {
                            (p.view.to, p.view.only) = (p.view.only, None);
                        } else {
                            p.view.active = None;
                        }
                    }
                    "enter" => {
                        let b = &boxes[i];
                        let s = page.blocks[b.own.clone()].iter().rev().find(|b| b.kind.is_text()).map_or(Spot::new(active, 0), |b| Spot { block: b.key, cell: b.cell_count() - 1, at: b.words(b.cell_count() - 1).map_or(0, |w| w.len()) });
                        e.go(s, now);
                        (e.focus, e.reveal) = (true, true);
                        ui.memory_mut(|m| m.request_focus(Id::unique(("page", area)).with("text")));
                    }
                    // The title of the box is written anew.
                    "rename" => {
                        e.go(Spot::new(active, 0), now);
                        e.sel.to = Spot::new(active, page.get(active).map_or(0, |b| b.text.len()));
                        (e.focus, e.reveal) = (true, true);
                        ui.memory_mut(|m| m.request_focus(Id::unique(("page", area)).with("text")));
                    }
                    "new-beside" if i > 0 => {
                        p.view.tiler.wants = Some((Level::Box, tmec::Edge::Right));
                        ui.memory_mut(|m| m.request_focus(Id::unique(("page", area)).with("text")));
                        ui.ctx().request_repaint();
                    }
                    w if w.starts_with("tile ") => {
                        let one = if i == 0 { &mut p.view.first } else { &mut p.view.tiler };
                        one.wants = side_of(w);
                        ui.ctx().request_repaint();
                    }
                    "even" | "fit-slots" => {
                        p.view.size(i == 0, sizing(w));
                        ui.ctx().request_repaint();
                    }
                    "new-box" | "new-beside" => {
                        e.does(page, Do::NewBox(Box::new(Block::new(Kind::Box, ""))), now);
                        e.focus = true;
                        ui.memory_mut(|m| m.request_focus(Id::unique(("page", area)).with("text")));
                    }
                    "divide" if caret => e.does(page, Do::Divide, now),
                    "box-up" => e.does(page, Do::MoveBox { up: true }, now),
                    "box-down" => e.does(page, Do::MoveBox { up: false }, now),
                    "box-out" => e.does(page, Do::BoxLevel(-1), now),
                    "box-in" => e.does(page, Do::BoxLevel(1), now),
                    "go-up" => to(i.saturating_sub(1)),
                    "go-down" => to(i + 1),
                    "go-left" => to(boxes[..i].iter().rposition(|b| b.level < boxes[i].level).unwrap_or(i)),
                    "go-right" => if boxes.get(i + 1).is_some_and(|b| b.level > boxes[i].level) { to(i + 1) },
                    "merge-up" => if let Some(up) = boxes[..i].last() {
                        page.merge_into(active, up.key);
                        p.view.active = Some(up.key);
                    },
                    _ => {}
                }
            }
            Some(Surface::Canvas(b)) => {
                let v = &mut b.view;
                let space = b.space.clone();
                let mut s = space.borrow_mut();
                let active = v.active.as_deref().and_then(|n| v.item(n)).cloned();
                let l = v.chosen();
                let mut wrong = Ok(());
                match w {
                    "leave" if v.tiler.is_busy() => v.tiler.hand = Default::default(),
                    "even" | "fit-slots" => if v.selected.len() == 1 {
                        v.tiler.sizes = Some(sizing(w));
                        ui.ctx().request_repaint();
                    },
                    w if w.starts_with("tile ") => {
                        v.tiler.wants = side_of(w);
                        ui.ctx().request_repaint();
                    }
                    "leave" => {
                        if caret {
                            ui.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
                            v.sheets().for_each(|s| s.2.focus = false);
                        } else if v.inside.take().is_some() || v.wire.take().is_some() {
                        } else if v.tool != Tool::Select {
                            v.tool = Tool::Select;
                        } else {
                            (v.selected, v.active) = (vec![], None);
                        }
                    }
                    "enter" => v.enter(ui),
                    "rename" => if !v.rename(ui) && active.as_ref().is_some_and(|i| i.what != What::Frame) {
                        cx.toast("pencil", "The name of its file can be changed in the Overview");
                    },
                    "new-box" | "new-beside" => {
                        let r = active.as_ref().map(|i| i.r);
                        let below = w == "new-box";
                        match (&active, r) {
                            // In a tree, it grows the tree.
                            (Some(i), _) if i.parent.is_some() && below => {
                                let up = v.items[i.parent.unwrap()].name.clone();
                                wrong = v.new_under(ui, &mut s, &up, None).map(|_| ());
                            }
                            (_, Some(r)) => {
                                let at = if below { pos2(r.min.x, r.max.y + 24.0) } else { pos2(r.max.x + 24.0, r.min.y) };
                                v.new_box(ui, &s, &mut self.docs, egui::Rect::from_min_size(at, vec2(r.width().clamp(220.0, 480.0), 0.0)));
                            }
                            _ => {
                                let r = v.free(egui::Rect::from_min_size(v.middle - vec2(140.0, 30.0), vec2(280.0, 0.0)));
                                v.new_box(ui, &s, &mut self.docs, egui::Rect::from_min_size(r.min, vec2(280.0, 0.0)));
                            }
                        }
                    }
                    "box-here" => {
                        let at = self.menu.to.take().unwrap_or(v.to_canvas(mouse));
                        v.new_box(ui, &s, &mut self.docs, egui::Rect::from_min_size(at, vec2(280.0, 0.0)));
                    }
                    "under" => if let Some(i) = &active { wrong = v.new_under(ui, &mut s, &i.name, None).map(|_| ()) },
                    "unjoin" => if let Some(i) = &active { wrong = v.unjoin(&mut s, &mut self.docs, &i.name) },
                    "divide" if caret => v.text_does(Do::Divide, now),
                    "box-up" => v.text_does(Do::MoveBox { up: true }, now),
                    "box-down" => v.text_does(Do::MoveBox { up: false }, now),
                    "box-out" => v.text_does(Do::BoxLevel(-1), now),
                    "box-in" => v.text_does(Do::BoxLevel(1), now),
                    "go-up" => v.step(vec2(0.0, -1.0)),
                    "go-down" => v.step(vec2(0.0, 1.0)),
                    "go-left" => v.step(vec2(-1.0, 0.0)),
                    "go-right" => v.step(vec2(1.0, 0.0)),
                    "fit" => v.fit(),
                    "frame" => if !v.frame_chosen(&mut s) { v.tool = Tool::Frame },
                    "select-all" => v.select_all(),
                    "tidy" => v.tidy(&mut s),
                    "fold" => v.fold(&mut s, &l),
                    "pin" => {
                        let l: Vec<_> = l.iter().filter_map(|n| v.item(n)).cloned().collect();
                        let on = l.iter().any(|i| !i.locked);
                        s.change(if on { "Pin" } else { "Let go" }, |c| l.iter().for_each(|i| boxcore::canvasview::set(c, i, |t| t.locked = on)));
                    }
                    "lock" => {
                        v.only_read = !v.only_read;
                        cx.toast(if v.only_read { "pin" } else { "pin-off" }, if v.only_read { "Locked in place: nothing moves by mistake" } else { "Free again" });
                    }
                    _ => {}
                }
                if let Err(e) = wrong {
                    cx.toast("circle-alert", e);
                }
            }
            None => {}
        }
        cx.changed(area);
    }

    /// The box becomes a page of its own beside its page, and a link stays.
    fn convert(&mut self, cx: &mut Cx, area: Area) {
        let Some(at) = self.at(area) else { return };
        let mut l = at.page.borrow_mut();
        let page = &mut l.doc.page;
        if page.blocks[0].key == at.key {
            return cx.toast("file-text", "It is a file already");
        }
        let Some(b) = page.boxes().into_iter().find(|b| b.key == at.key) else { return };
        let mut blocks: Vec<Block> = page.blocks[b.own.start..b.end].iter().map(|b| (**b).clone()).collect();
        for x in blocks.iter_mut().filter(|x| x.kind == Kind::Box) {
            x.line.level = Some(x.level().saturating_sub(b.level)).filter(|l| *l > 0);
        }
        let title = blocks[0].text.text().to_string();
        let folder = l.doc.folder().to_path_buf();
        let mut d = Doc::new(&Space::of(&folder).unwrap_or(folder.clone()));
        let from = folder.clone();
        let to = d.home.clone();
        blocks.iter_mut().for_each(|b| boxcore::space::rebase(b, &from, &to));
        d.page = boxcore::page::Page::new(d.page.head.clone(), blocks);
        d.page.version += 1;
        if let Err(e) = d.save() {
            return cx.toast("triangle-alert", e);
        }
        let Some(new) = d.path.clone() else { return };
        let link = Goes { to: Some(Link::At(umodo_formats::address::Address::from_to(&folder, &new).to_string())), part: None };
        l.doc.page.change("Convert to a file", Sel::default(), |p| {
            let Some(b) = p.boxes().into_iter().find(|b| b.key == at.key) else { return };
            p.blocks.drain(b.own.start + 1..b.end);
            let mut t = Block::new(Kind::Text, "");
            t.text.insert(0, if title.is_empty() { "Page" } else { &title }, Some(boxcore::flat::Look { link: Some(link), ..Default::default() }));
            p.put(b.own.start + 1, t);
        });
        drop(l);
        self.docs.put(d);
        cx.toast("file-output", format!("{} is a page of its own now", name_of(&new)));
        cx.changed(area);
    }

    fn duplicate(&mut self, ui: &Ui, cx: &mut Cx, area: Area) {
        let Some(at) = self.at(area) else { return };
        let mut l = at.page.borrow_mut();
        let whole = l.doc.page.blocks[0].key == at.key;
        if !whole {
            let page = &mut l.doc.page;
            let Some(b) = page.boxes().into_iter().find(|b| b.key == at.key) else { return };
            let copy: Vec<Block> = page.blocks[b.own.start..b.end].iter().map(|b| { let mut b = (**b).clone(); (b.key, b.line.id) = (0, None); b }).collect();
            page.change("Duplicate", Sel::default(), |p| {
                for (n, x) in copy.into_iter().enumerate() {
                    p.put(b.end + n, x);
                }
            });
            return cx.changed(area);
        }
        // A page with all that is in its folder.
        let Some(path) = l.doc.path.clone() else { return };
        if let Err(e) = l.doc.save() {
            return cx.toast("triangle-alert", e);
        }
        let form = l.doc.form;
        drop(l);
        let from = if path.file_stem().is_some_and(|s| s == "_") { path.parent().unwrap_or(&path).to_path_buf() } else { path.clone() };
        match core().duplicate_files(&[from]) {
            Ok(new) => if let Some(Surface::Canvas(b)) = self.all.get_mut(&area) {
                b.space.borrow_mut().look(true);
                b.to = new.into_iter().next().map(|n| (boxcore::file::same_page(&n).unwrap_or(n), None));
            },
            Err(e) => cx.toast("triangle-alert", e),
        }
        let _ = (form == Form::Own, ui);
    }
}

/// "tile slot left": what is added, and where.
fn sizing(w: &str) -> tmec::Sizing {
    if w == "even" { tmec::Sizing::Even } else { tmec::Sizing::Fit }
}

fn side_of(w: &str) -> Option<(Level, tmec::Edge)> {
    let mut l = w.split(' ').skip(1);
    let level = match l.next()? { "slot" => Level::Slot, "pane" => Level::Pane, _ => Level::Box };
    Some((level, match l.next()? { "left" => tmec::Edge::Left, "top" => tmec::Edge::Top, "bottom" => tmec::Edge::Bottom, _ => tmec::Edge::Right }))
}
