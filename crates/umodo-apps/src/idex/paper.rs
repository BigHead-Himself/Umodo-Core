//! The page: its view, and what a click in a text leads to, there and on the canvas.

use super::lend::Lent;
use super::{Idex, Surface};
use boxcore::edit::Out;
use boxcore::file::Form;
use boxcore::flat::Thing;
use boxcore::page::{Block, Do, Kind, Spot};
use boxcore::pageview::{BoxDid, LEVEL_IN, LEVEL_OUT};
use boxcore::space::Shared;
use egui::{Id, Ui, pos2, vec2};
use metalcore::*;
use serde_json::json;
use umodo_core::core;
use umodo_host::*;

/// A table to begin with.
pub fn small_table() -> Block {
    let mut t = Block::new(Kind::Table, "");
    t.cells = vec![vec!["".into(); 3]; 3];
    t.line.header = true;
    t
}

impl Idex {
    pub(super) fn paper_view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let room = ui.available_rect_before_wrap();
        // Alt and the wheel, down: to the canvas, with the box under the mouse.
        let slide = ui.rect_contains_pointer(room) && ui.input(|i| i.modifiers.alt && i.smooth_scroll_delta.y < 0.0);
        if slide {
            ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
            let mouse = ui.input(|i| i.pointer.hover_pos());
            if let Some(a) = self.paper(v.area)
                && let Some((k, _)) = a.view.at.iter().rev().find(|(_, r)| mouse.is_some_and(|m| r.contains(m)))
            {
                a.view.active = Some(*k);
            }
            self.wheeled(false);
            self.slide(cx, v.area, false);
        }
        self.home_of(v.area);
        let usual = self.usual(v.area);
        let Some(Surface::Page(a)) = self.all.get_mut(&v.area) else { return };
        a.view.wide = super::look::wide() as f32;
        a.view.usual = usual;
        a.view.numbers = core().settings.is_on("idex", "numbers");
        let page = a.page.clone();
        if a.view.only.is_some() {
            // Only a part of the page is shown: the way back is at the top.
            let title = page.borrow().doc.page.title();
            v.first_row(ui, |ui| {
                if ui.add(Btn::new(if title.is_empty() { "The whole page".to_string() } else { format!("All of {title}") }).icon("arrow-left").flat().tip("Out of this box (Esc)")).clicked() {
                    (a.view.to, a.view.only) = (a.view.only, None);
                }
            });
        }
        let (out, did) = {
            let mut l = page.borrow_mut();
            let l = &mut *l;
            let mut lend = Lent::new(&mut self.files, l.doc.folder(), &mut self.editors);
            (lend.area, lend.came) = (Some(v.area), a.came.clone());
            self.nodes.hand.begin();
            lend.nodes = Some(&mut self.nodes);
            let before = l.doc.page.version;
            let r = a.view.show(ui, Id::unique(("page", v.area)), &mut l.doc.page, &mut lend);
            if let Some(s) = a.view.tiler.said.take().or(a.view.first.said.take()) {
                cx.toast("circle-alert", s);
            }
            if a.view.edit.focus && a.view.edit.sel.to.block == l.doc.page.blocks[0].key {
                l.busy = true;
            }
            if l.doc.page.version != before {
                cx.changed(v.area);
            }
            if l.doc.is_changed() || l.doc.wants_name() || a.space.as_ref().is_some_and(|s| s.borrow().is_changed()) {
                ui.ctx().request_repaint_after_secs(0.9);
            }
            for s in std::mem::take(&mut lend.opens) {
                cx.open_in(&s.app, &s.kind, How::PopUp, Some(v.area), s.state);
            }
            r
        };
        self.contexts(cx, v);
        for d in did {
            let mouse = ui.input(|i| i.pointer.latest_pos()).unwrap_or_default();
            let Some(a) = self.paper(v.area) else { return };
            match d {
                BoxDid::Menu(k @ (LEVEL_OUT | LEVEL_IN)) => {
                    if let Some(b) = a.view.active {
                        page.borrow_mut().doc.page.does(Spot::new(b, 0).into(), Do::BoxLevel(if k == LEVEL_OUT { -1 } else { 1 }));
                    }
                }
                BoxDid::Menu(k) => {
                    a.view.active = Some(k);
                    self.menu.open(v.area, Some(k.to_string()), mouse);
                }
                BoxDid::Dive(k) => {
                    a.view.active = Some(k);
                    self.dive(cx, v.area);
                }
                BoxDid::Guest(n, what) => self.asked(ui, cx, v.area, &n, what),
                BoxDid::Slide(k) => {
                    a.view.active = Some(k);
                    return self.slide(cx, v.area, false);
                }
                _ => {}
            }
        }
        self.outs(ui, cx, v.area, &page, out);
        let r = ui.interact(room, Id::unique(("drop on page", v.area)), egui::Sense::hover());
        if cx.over(&r, DROPS).is_some() {
            ui.painter().rect_stroke(room.shrink(2.0), 4.0, egui::Stroke::new(2.0, th(ui).c.accent), egui::StrokeKind::Inside);
        }
        if let Some(l) = cx.dropped(&r, DROPS) {
            self.take(ui, cx, v.area, l, None);
        }
        self.nodes_after(ui, cx, v.area, room);
    }

    /// What clicks in texts lead to.
    pub(super) fn outs(&mut self, ui: &Ui, cx: &mut Cx, area: Area, page: &Shared, out: Vec<Out>) {
        let now = ui.input(|i| i.time);
        for x in out {
            match x {
                Out::Follow(g, new) => self.follow(cx, area, page, &g, new),
                Out::Tag(t) => cx.open_in("explorer", "contents", How::Tab, Some(area), json!({ "search": format!("#\"{}\"", t.trim_start_matches('#')) })),
                Out::Open(k) => {
                    let l = page.borrow();
                    let lend = Lent::new(&mut self.files, l.doc.folder(), &mut self.editors);
                    if let Some(p) = l.doc.page.get(k).and_then(|b| lend.path(b)) {
                        cx.open_file(&p.to_string_lossy(), How::Best, Some(area));
                    }
                }
                Out::Fill(k, what) => {
                    let mut change = |d: Do| {
                        self.edit(area, |e, p| {
                            e.go(Spot::new(k, 0), now);
                            e.does(p, d, now);
                        });
                    };
                    match what {
                        "table" => change(Do::Insert(vec![small_table()])),
                        "code" => change(Do::Turn(Kind::Code, 1)),
                        "text" => {
                            self.edit(area, |e, _| e.go(Spot::new(k, 0), now));
                        }
                        what => self.menu.choose(area, Some(k), what, ui.input(|i| i.pointer.latest_pos()).unwrap_or(pos2(0.0, 0.0))),
                    }
                }
                Out::Menu(k) => {
                    let mouse = ui.input(|i| i.pointer.latest_pos()).unwrap_or_default();
                    let name = match self.all.get_mut(&area) {
                        Some(Surface::Page(p)) => {
                            p.view.active = p.page.borrow().doc.page.box_of(k);
                            p.view.active.map(|k| k.to_string())
                        }
                        Some(Surface::Canvas(b)) => b.view.active.clone(),
                        None => None,
                    };
                    self.menu.open(area, name, mouse);
                    self.menu.text = true;
                }
                Out::Press(k, cell, n) => {
                    let l = page.borrow();
                    let part = l.doc.page.get(k).and_then(|b| b.words(cell)).and_then(|w| w.things().get(n));
                    if let Some(Thing::Part(p)) = part && let Some(d) = &p.more.does {
                        core().run(d, Default::default());
                    }
                }
            }
        }
    }

    /// What was let go over a page or a canvas.
    pub(super) fn take(&mut self, ui: &Ui, cx: &mut Cx, area: Area, l: Load, at: Option<egui::Pos2>) {
        match l.kind.as_str() {
            // Results that are files, or boxes of one.
            "items" => {
                let l: Vec<_> = l.items.iter().map(|i| umodo_core::index::path(i.split(['#', '~']).next().unwrap_or(i).trim_end_matches('/'))).filter(|p| p.exists()).collect();
                self.take_files(ui, cx, area, &l, at);
            }
            "files" => self.take_files(ui, cx, area, &l.items.iter().map(|p| umodo_core::index::path(p)).collect::<Vec<_>>(), at),
            "text" => {
                let mut b = Block::new(Kind::Text, "");
                b.text = l.text.as_str().into();
                self.add(ui, cx, area, Some(b), at);
            }
            "part" => self.add_part(ui, cx, area, l.with["app"].as_str().unwrap_or(""), l.with["kind"].as_str().unwrap_or(""), &l.with["state"], at),
            "add" => self.add_named(ui, cx, area, l.with["what"].as_str().unwrap_or(""), at),
            "doo" => for d in &l.items {
                if let Some(d) = core().doos.get(d) {
                    self.add_file(ui, cx, area, &d.path, at);
                }
            },
            _ => {}
        }
    }

    /// Files that are let go over a node go into it, and all others get a box.
    fn take_files(&mut self, ui: &Ui, cx: &mut Cx, area: Area, l: &[std::path::PathBuf], at: Option<egui::Pos2>) {
        let mouse = ui.input(|i| i.pointer.latest_pos());
        for (n, p) in l.iter().enumerate() {
            if !mouse.is_some_and(|m| self.node_drop(cx, area, m, p)) {
                self.add_file(ui, cx, area, p, at.map(|a| a + vec2(40.0, 40.0) * n as f32));
            }
        }
    }

    /// The contexts that hold while this area has the keyboard.
    pub(super) fn contexts(&mut self, cx: &mut Cx, v: &View) {
        if !v.focus {
            return;
        }
        let Some(s) = self.all.get(&v.area) else { return };
        let node = self.nodes_at(v.area).iter().any(|k| self.nodes.all.get(k).is_some_and(|n| n.doo.is_some()));
        let (caret, several, wire, active) = match s {
            // A node that is selected as a whole isn't text, although the caret stands there.
            Surface::Page(p) if node && self.nodes.all.contains_key(&p.view.edit.sel.to.block) => (false, false, self.nodes.hand.picked.is_some(), None),
            Surface::Page(p) => (p.view.edit.focus, false, false, None),
            Surface::Canvas(b) => {
                let a = b.view.active.as_deref().and_then(|n| b.view.item(n)).map(|i| {
                    use boxcore::canvasview::What::*;
                    match i.what { Box => "text", File | Other | Space | Screen => "file", Ui => "area", Frame => "nothing" }
                });
                (b.view.text_has_focus(), b.view.selected.len() > 1, b.view.wire.is_some() || self.nodes.hand.picked.is_some(), a)
            }
        };
        if caret {
            cx.context("boxcore:caret-in-stak");
        } else if let Some(a) = active {
            cx.context(&format!("boxcore:active/{a}"));
        }
        if node && !caret {
            cx.context("boxcore:active/node");
        }
        let (inside, tiles) = match s {
            Surface::Page(p) => (p.view.only.is_some(), p.view.tiler.hand.bullets || p.view.first.hand.bullets),
            Surface::Canvas(b) => (false, b.view.tiler.hand.bullets),
        };
        if inside {
            cx.context("in-box");
        }
        if tiles {
            cx.context("core:tiling");
        }
        if several {
            cx.context("several");
        }
        if wire {
            cx.context("boxcore:on-wire");
        }
    }

    /// What the page is made of, for the buttons that depend on it.
    pub(super) fn form(&self, a: Area) -> Option<Form> {
        self.at(a).map(|x| x.page.borrow().doc.form)
    }
}

pub const DROPS: &[&str] = &["files", "items", "text", "part", "add", "doo"];
