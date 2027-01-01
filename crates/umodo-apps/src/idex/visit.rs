//! What jumps to a page or a canvas: which of them it gets to, the box that it has there as long as nobody keeps it, and the
//! way back into the box that it has dived out of.

use super::parts::{self, Shown};
use super::{Idex, Paper, Surface};
use boxcore::guest::{Asked, Guest};
use boxcore::page::{Block, Do, Kind};
use boxcore::space::Shared;
use egui::{Pos2, Ui, Vec2, pos2, vec2};
use metalcore::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use umodo_core::core;
use umodo_formats::types::metal::Tiles;
use umodo_formats::types::work::{self, Ui as Uis};
use umodo_host::*;

/// A page or a canvas that was used, the last one first, with how it was looked at.
#[derive(Clone)]
pub(crate) struct Was {
    pub area: Area,
    pub at: Place,
    /// On a page: the box in the middle.
    near: Option<u64>,
    middle: Pos2,
    zoom: f32,
}

#[derive(Clone)]
pub(crate) enum Place {
    Page(Shared),
    Canvas(PathBuf),
}

impl Place {
    fn is(&self, o: &Place) -> bool {
        match (self, o) {
            (Place::Page(a), Place::Page(b)) => Rc::ptr_eq(a, b),
            (Place::Canvas(a), Place::Canvas(b)) => a == b,
            _ => false,
        }
    }
    fn is_canvas(&self) -> bool {
        matches!(self, Place::Canvas(_))
    }
}

/// The box that an area has come out of.
#[derive(Clone)]
pub(crate) struct Came {
    at: Place,
    name: String,
    /// It was only there for now.
    guest: Option<Guest>,
}

/// How large a box is that nobody has sized: with one area, and with those of a whole app.
const ONE: Vec2 = vec2(640.0, 430.0);
const ALL: Vec2 = vec2(860.0, 560.0);

/// The areas of a box, with addresses that hold everywhere.
fn absolute(u: &mut Uis, at: &Path) {
    let mut l = vec![];
    parts::leaves_mut(u, &mut l);
    for a in l {
        let s = parts::read(a, at);
        write_whole(a, &s);
    }
}

/// Writes down what an area shows without a folder that its address could begin at.
pub(super) fn write_whole(a: &mut work::Area, s: &Shown) {
    parts::write(a, &Shown { state: Value::Null, ..s.clone() }, Path::new(""));
    let a = if a.tabs.is_empty() { a } else { let n = (a.tab.unwrap_or(0) as usize).min(a.tabs.len() - 1); &mut a.tabs[n] };
    a.state = s.state.as_object().cloned().unwrap_or_default();
}

/// The app area that a box holds, as the shell opens it.
pub(super) fn whole(t: &Tiles<Uis>, at: &Path) -> Value {
    let Tiles::Slot(u @ Uis::App(_)) = t else { return Value::Null };
    let mut u = u.clone();
    absolute(&mut u, at);
    serde_json::to_value(&u).unwrap_or_default()
}

fn ui_of(v: &Value, whole: bool) -> Option<Uis> {
    if whole { serde_json::from_value(v.clone()).ok().map(|a| Uis::App(Box::new(a))) } else { serde_json::from_value(v.clone()).ok().map(|a| Uis::Area(Box::new(a))) }
}

impl Idex {
    /// What an area shows, for a jump to come.
    fn place_of(&self, a: Area) -> Option<Place> {
        Some(match self.all.get(&a)? {
            Surface::Page(p) => Place::Page(p.page.clone()),
            Surface::Canvas(b) => Place::Canvas(b.space.borrow().root.clone()),
        })
    }

    /// Somebody is on this page or canvas: it is the last one that was used.
    pub(super) fn used(&mut self, a: Area, first: bool) {
        let Some(at) = self.place_of(a) else { return };
        let (near, middle, zoom) = match &self.all[&a] {
            Surface::Page(p) => (p.view.near, Pos2::ZERO, 1.0),
            Surface::Canvas(b) => (None, b.view.middle, b.view.zoom),
        };
        let had = self.was.iter().position(|w| w.area == a && w.at.is_canvas() == at.is_canvas());
        let n = if first || had.is_none() { had.map(|n| self.was.remove(n)); 0 } else { let n = had.unwrap(); self.was.remove(n); n };
        self.was.insert(n.min(self.was.len()), Was { area: a, at, near, middle, zoom });
        self.was.truncate(12);
    }

    /// How a canvas was looked at last.
    pub(super) fn looked_at(&self, root: &Path) -> Option<(Pos2, f32)> {
        self.was.iter().find(|w| matches!(&w.at, Place::Canvas(r) if r == root)).map(|w| (w.middle, w.zoom))
    }

    fn guests(&mut self, a: Area) -> Option<&mut Vec<Guest>> {
        match self.all.get_mut(&a)? {
            Surface::Page(p) => Some(&mut p.view.guests),
            Surface::Canvas(b) => Some(&mut b.view.guests),
        }
    }

    /// An area jumps here: into the box that it came out of, or into one that is only there for now.
    pub(super) fn jumped(&mut self, cx: &mut Cx, area: Area, canvas: bool, j: &Value) {
        let from = j["from"].as_u64().unwrap_or(0);
        let all = j["whole"] == json!(true);
        let Some(mut ui) = ui_of(&j["holds"], all) else { return cx.toast("circle-alert", "This area can't be in a box") };
        absolute(&mut ui, Path::new(""));
        let new = j["new"] == json!(true);
        let mine = self.place_of(from);
        let back = self.came.get(&from).filter(|c| !new && c.at.is_canvas() == canvas && !mine.as_ref().is_some_and(|m| m.is(&c.at))).cloned();
        let was = self.was.iter().filter(|w| !new && w.at.is_canvas() == canvas && w.area != from && !mine.as_ref().is_some_and(|m| m.is(&w.at)));
        let was = match &back {
            Some(b) => was.clone().find(|w| w.at.is(&b.at)).cloned(),
            None => was.clone().next().cloned(),
        };
        let at = back.as_ref().map(|b| b.at.clone()).or(was.as_ref().map(|w| w.at.clone()));
        let made = match (&at, canvas) {
            (Some(Place::Canvas(r)), _) => { self.show_canvas(cx, area, Some(&r.clone()), None); true }
            (None, true) => { self.show_canvas(cx, area, None, None); true }
            (Some(Place::Page(p)), _) => { self.paper_of(cx, area, p.clone()); true }
            (None, false) => { let p = self.docs.put(boxcore::file::Doc::new(&core().home.spaces())); self.paper_of(cx, area, p); true }
        };
        if !made || !self.all.contains_key(&area) {
            return;
        }
        // Its title: that of the area, or of the app.
        let mut one = ui.clone();
        let mut l = vec![];
        parts::leaves_mut(&mut one, &mut l);
        let shown: Vec<Shown> = l.iter().map(|a| parts::read(a, Path::new(""))).collect();
        let m = shown.first().and_then(|s| core().app(&s.app));
        let title = m.map_or(String::new(), |m| if all { m.title.clone() } else { m.area(&shown[0].kind).map_or(m.title.clone(), |a| a.title.clone()) });
        let name = match &back {
            Some(b) if b.guest.is_none() && self.has_box(area, &b.name) => {
                // What it shows by now is written into its box.
                for (n, s) in shown.into_iter().enumerate() {
                    self.part_is(cx, area, &format!("{}/{n}", b.name), s);
                }
                b.name.clone()
            }
            _ => {
                self.count += 1;
                let name = format!("guest {}", self.count);
                let old = back.and_then(|b| b.guest);
                let size = old.as_ref().map_or(if all { ALL } else { ONE }, |g| g.size);
                let place = old.as_ref().and_then(|g| g.at);
                let near = was.as_ref().and_then(|w| w.near).filter(|_| core().settings.get("idex", "remember-scroll") != json!(false));
                let after = old.map_or(near, |g| g.after);
                if let Some(l) = self.guests(area) {
                    l.push(Guest { name: name.clone(), title, ui: Tiles::Slot(ui), at: place, size, after });
                }
                name
            }
        };
        match self.all.get_mut(&area) {
            Some(Surface::Page(p)) => {
                p.came = Some((name.clone(), from));
                match name.strip_prefix("line ").and_then(|k| k.parse().ok()) {
                    Some(k) => p.view.to = p.page.borrow().doc.page.box_of(k),
                    None => p.view.to_guest = Some(name),
                }
            }
            Some(Surface::Canvas(b)) => {
                if let Some(w) = &was {
                    b.view.look_at(w.middle, w.zoom);
                }
                b.came = Some((name, from));
            }
            None => {}
        }
        self.used(area, true);
        cx.changed(area);
    }

    fn paper_of(&mut self, cx: &mut Cx, area: Area, page: Shared) {
        self.all.insert(area, Surface::Page(Paper::new(page)));
        self.said(cx, area);
    }

    fn has_box(&self, a: Area, name: &str) -> bool {
        match self.all.get(&a) {
            Some(Surface::Page(p)) => name.strip_prefix("line ").and_then(|k| k.parse().ok()).is_some_and(|k| p.page.borrow().doc.page.index(k).is_some()),
            Some(Surface::Canvas(b)) => b.space.borrow().canvas().things.good().any(|t| t.id.as_deref() == Some(name)),
            None => false,
        }
    }

    /// An area has taken over the place of this page or canvas, out of one of its boxes.
    pub(super) fn dived(&mut self, area: Area, name: &str, into: Vec<Area>) {
        let Some(at) = self.place_of(area) else { return };
        let guest = self.guests(area).and_then(|l| l.iter().find(|g| g.name == name).cloned());
        for a in into {
            self.came.insert(a, Came { at: at.clone(), name: name.into(), guest: guest.clone() });
        }
    }

    /// A box that was only there for now becomes one like the others. What it is called then.
    pub(super) fn keep_guest(&mut self, ui: Option<&Ui>, cx: &mut Cx, area: Area, name: &str) -> Option<String> {
        let l = self.guests(area)?;
        let g = l.iter().position(|g| g.name == name).map(|n| l.remove(n))?;
        let Tiles::Slot(own) = g.ui.clone() else { return None };
        let new = match self.all.get_mut(&area) {
            Some(Surface::Canvas(b)) => {
                let mut s = b.space.borrow_mut();
                let own = relative(own, &s.root);
                b.view.new_parts(&mut s, own, g.rect())
            }
            Some(Surface::Page(p)) => {
                let mut l = p.page.borrow_mut();
                let own = relative(own, l.doc.folder());
                let b = block(&g, own);
                let page = &mut l.doc.page;
                let now = ui.map_or(0.0, |ui| ui.input(|i| i.time));
                // In a box of its own, below the one that it is below already.
                let last = page.boxes().iter().filter(|b| b.level > 0).map(|b| b.key).next_back();
                let key = g.after.filter(|k| page.index(*k).is_some()).or(last).unwrap_or(page.blocks[0].key);
                let e = &mut p.view.edit;
                let had: Vec<u64> = page.blocks.iter().map(|b| b.key).collect();
                e.go(boxcore::page::Spot::new(key, 0), now);
                e.does(page, Do::NewBox(Box::new(Block::new(Kind::Box, ""))), now);
                e.does(page, Do::Insert(vec![b]), now);
                e.focus = false;
                page.blocks.iter().find(|b| b.line.ui.is_some() && !had.contains(&b.key)).map_or(String::new(), |b| format!("line {}", b.key))
            }
            None => return None,
        };
        let at = self.place_of(area);
        for c in self.came.values_mut().filter(|c| c.name == name && at.as_ref().is_some_and(|a| a.is(&c.at))) {
            (c.name, c.guest) = (new.clone(), None);
        }
        let came = match self.all.get_mut(&area) {
            Some(Surface::Page(p)) => &mut p.came,
            Some(Surface::Canvas(b)) => &mut b.came,
            None => return None,
        };
        if let Some(c) = came.as_mut().filter(|c| c.0 == name) {
            c.0 = new.clone();
        }
        cx.changed(area);
        Some(new)
    }

    /// A wire was drawn between two boxes that are not both kept yet. Now they are, and get their wire.
    pub(super) fn tie(&mut self, ui: &Ui, cx: &mut Cx, area: Area, from: String, to: String) {
        let mut own = |n: String| match self.guests(area).is_some_and(|l| l.iter().any(|g| g.name == n)) { true => self.keep_guest(Some(ui), cx, area, &n), false => Some(n) };
        if let (Some(a), Some(b)) = (own(from), own(to))
            && let Some(o) = self.board(area)
        {
            o.view.ties = Some((a, b));
        }
    }

    pub(super) fn asked(&mut self, ui: &Ui, cx: &mut Cx, area: Area, name: &str, a: Asked) {
        match a {
            Asked::Keep => drop(self.keep_guest(Some(ui), cx, area, name)),
            Asked::Away => {
                if let Some(l) = self.guests(area) {
                    l.retain(|g| g.name != name);
                }
                cx.changed(area);
            }
            Asked::Dive => cx.say(Say::Run { app: String::new(), command: "dive-into".into(), args: Args(json!({ "area": area, "key": name })) }),
            Asked::Move(_) => {}
        }
    }

    /// The box that an area came out of stays, and it doesn't go back into it.
    pub(super) fn pin(&mut self, cx: &mut Cx, from: Area) {
        let Some(c) = self.came.remove(&from) else { return cx.toast("pin", "This area has no box yet. It gets one when it jumps to a page or a canvas") };
        if let Some(g) = c.guest {
            let Tiles::Slot(own) = g.ui.clone() else { return };
            match &c.at {
                Place::Page(p) => {
                    let mut l = p.borrow_mut();
                    let own = relative(own, l.doc.folder());
                    let b = block(&g, own);
                    let page = &mut l.doc.page;
                    let sel = page.last().into();
                    page.change("New box", sel, |p| {
                        p.put(usize::MAX, Block::new(Kind::Box, ""));
                        p.put(usize::MAX, b);
                    });
                }
                Place::Canvas(root) => {
                    if let Ok(s) = self.space(&root.clone()) {
                        let mut s = s.borrow_mut();
                        let own = relative(own, root);
                        boxcore::canvasview::CanvasView::default().new_parts(&mut s, own, g.rect());
                    }
                }
            }
        }
        cx.toast("pin", "Its box stays. The next jump makes another one");
    }

    // ---- In full.

    /// The part of an app in one of the boxes, by the name of the box.
    fn parts_of(&self, area: Area, name: &str) -> Option<(Tiles<Uis>, PathBuf)> {
        Some(match self.all.get(&area)? {
            Surface::Page(p) => match p.view.guests.iter().find(|g| g.name == name) {
                Some(g) => (g.ui.clone(), PathBuf::new()),
                None => {
                    let l = p.page.borrow();
                    let k = name.strip_prefix("line ")?.parse().ok()?;
                    (Tiles::Slot(l.doc.page.get(k)?.line.ui.clone()?), l.doc.folder().to_path_buf())
                }
            },
            Surface::Canvas(b) => match b.view.guests.iter().find(|g| g.name == name) {
                Some(g) => (g.ui.clone(), PathBuf::new()),
                None => {
                    let s = b.space.borrow();
                    let ui = s.canvas().things.good().find(|t| t.id.as_deref() == Some(name))?.ui.clone()?;
                    (ui, s.root.clone())
                }
            },
        })
    }

    fn full(&mut self, area: Area) -> Option<&mut Option<String>> {
        match self.all.get_mut(&area)? {
            Surface::Page(p) => Some(&mut p.full),
            Surface::Canvas(b) => Some(&mut b.full),
        }
    }

    /// A part of an app that the app around it doesn't take in has all the room of the page or canvas.
    pub(super) fn fill(&mut self, cx: &mut Cx, area: Area, key: &str) {
        let name = key.rsplit_once('/').map_or(key, |k| k.0).to_string();
        if let Some(f) = self.full(area) {
            *f = Some(name);
            cx.changed(area);
        }
    }

    /// Back into its slot: what is shown in full, or the only box that is shown of a page. False: there is none.
    pub(super) fn out(&mut self, cx: &mut Cx, area: Area) -> bool {
        let mut did = self.full(area).is_some_and(|f| f.take().is_some());
        if let Some(p) = self.paper(area)
            && p.view.only.is_some()
        {
            (p.view.to, p.view.only) = (p.view.only, None);
            did = true;
        }
        if did {
            cx.changed(area);
        }
        did
    }

    /// Draws it. False: there is nothing to show in full.
    pub(super) fn in_full(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) -> bool {
        let Some(name) = self.full(v.area).and_then(|f| f.clone()) else { return false };
        let Some((parts, at)) = self.parts_of(v.area, &name) else {
            self.out(cx, v.area);
            return false;
        };
        let mut back = false;
        v.first_row(ui, |ui| {
            back = ui.add(Btn::new("Back to its box").icon("arrow-left").flat().tip("This is an inner area of another app, which the app around it doesn't take in. `+drag down does the same")).clicked();
        });
        let room = ui.available_rect_before_wrap();
        let mut lend = super::lend::Lent::new(&mut self.files, &at, &mut self.editors);
        lend.area = Some(v.area);
        lend.shell(ui, &name, &parts, room, 1.0, false);
        if back {
            self.out(cx, v.area);
        }
        if v.focus {
            cx.context("in-box");
        }
        true
    }

    /// Into the box at a place of the window.
    pub(super) fn dive_at(&mut self, cx: &mut Cx, area: Area, at: Pos2) {
        match self.all.get_mut(&area) {
            Some(Surface::Page(p)) => {
                let on = p.view.at.iter().filter(|b| b.1.contains(at)).min_by(|a, b| a.1.area().total_cmp(&b.1.area())).map(|b| b.0);
                let first = p.page.borrow().doc.page.blocks.first().map(|b| b.key);
                if let Some(k) = on.filter(|k| Some(*k) != first) {
                    p.view.active = Some(k);
                    self.dive(cx, area);
                }
            }
            Some(Surface::Canvas(b)) => {
                if let Some(n) = b.view.item_at(at) {
                    b.view.pick(&n);
                    self.dive(cx, area);
                }
            }
            None => {}
        }
    }

    // ---- What is written down of it.

    pub(super) fn guests_as_json(&self, a: Area) -> Option<Value> {
        let l = match self.all.get(&a)? {
            Surface::Page(p) => &p.view.guests,
            Surface::Canvas(b) => &b.view.guests,
        };
        let one = |g: &Guest| {
            let Tiles::Slot(u) = &g.ui else { return Value::Null };
            json!({ "name": g.name, "title": g.title, "whole": matches!(u, Uis::App(_)), "holds": serde_json::to_value(u).unwrap_or_default(), "at": g.at.map(|p| [p.x, p.y]), "size": [g.size.x, g.size.y] })
        };
        (!l.is_empty()).then(|| Value::Array(l.iter().map(one).collect()))
    }

    pub(super) fn guests_from_json(&mut self, area: Area, v: &Value) {
        let mut l = vec![];
        for g in v.as_array().into_iter().flatten() {
            let Some(u) = ui_of(&g["holds"], g["whole"] == json!(true)) else { continue };
            let name = g["name"].as_str().unwrap_or("guest 0").to_string();
            self.count = self.count.max(name.strip_prefix("guest ").and_then(|n| n.parse().ok()).unwrap_or(0));
            let two = |k: &str| Some((g[k][0].as_f64()? as f32, g[k][1].as_f64()? as f32));
            let size = two("size").map_or(ONE, |(x, y)| vec2(x, y));
            l.push(Guest { name, title: g["title"].as_str().unwrap_or("").into(), ui: Tiles::Slot(u), at: two("at").map(|(x, y)| pos2(x, y)), size, after: None });
        }
        if let Some(x) = self.guests(area) {
            *x = l;
        }
    }

    /// What a guest shows has changed.
    pub(super) fn guest_shows(&mut self, area: Area, name: &str, n: usize, s: &Shown) {
        let Some(g) = self.guests(area).and_then(|l| l.iter_mut().find(|g| g.name == name)) else { return };
        let Tiles::Slot(u) = &mut g.ui else { return };
        let mut l = vec![];
        parts::leaves_mut(u, &mut l);
        if let Some(a) = l.get_mut(n) {
            write_whole(a, s);
        }
    }
}

/// With addresses from the folder on.
fn relative(mut u: Uis, at: &Path) -> Uis {
    let mut l = vec![];
    parts::leaves_mut(&mut u, &mut l);
    for a in l {
        let s = parts::read(a, Path::new(""));
        parts::write(a, &s, at);
    }
    u
}

fn block(g: &Guest, own: Uis) -> Block {
    let mut b = Block::new(Kind::Embed, g.title.as_str());
    b.line.ui = Some(own);
    b.line.height = Some(g.size.y.clamp(120.0, 900.0) as f64);
    b
}
