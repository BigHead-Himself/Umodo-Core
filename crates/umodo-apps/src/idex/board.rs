//! The canvas: its view, its tools, and its wires.

use super::lend::Lent;
use super::look::Dress;
use super::paper::DROPS;
use super::{Idex, Surface};
use boxcore::canvasview::{Did, Picked, Tool, What, Wires};
use egui::{Id, Rect, Ui, pos2, vec2};
use metalcore::*;
use serde_json::json;
use umodo_core::core;
use umodo_formats::types::canvas::LineType;
use umodo_formats::types::text::Style;
use umodo_host::*;

impl Idex {
    pub(super) fn board_view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let set = &core().settings;
        let Some(Surface::Canvas(b)) = self.all.get_mut(&v.area) else { return };
        b.view.numbers = set.is_on("idex", "canvas-numbers");
        b.view.snap = set.is_on("idex", "snap");
        b.view.far = set.get("idex", "far").as_f64().unwrap_or(30.0) as f32 / 100.0;
        let space = b.space.clone();
        let mut held = space.borrow_mut();
        let s = &mut *held;
        if let Some((p, id)) = &b.to {
            let name = s.called(p);
            let n = id.as_ref().map_or(name.clone(), |i| format!("{name}#{i}"));
            if b.view.item(&n).is_some_and(|i| i.what != What::Other) {
                b.view.show_item(&n);
                b.to = None;
            } else if b.view.items.iter().any(|i| i.path == *p) {
                ui.ctx().request_repaint();
            }
        }
        let room = ui.available_rect_before_wrap();
        let mut lend = Lent::new(&mut self.files, &s.root.clone(), &mut self.editors);
        (lend.area, lend.came) = (Some(v.area), b.came.clone());
        lend.follows = super::parts::follows(s.canvas(), &s.root);
        self.nodes.hand.begin();
        (lend.nodes, lend.canvas) = (Some(&mut self.nodes), true);
        let did = b.view.show(ui, Id::unique(("canvas", v.area)), s, &mut self.docs, &mut lend);
        if let Some(s) = b.view.tiler.said.take() {
            cx.toast("circle-alert", s);
        }
        for s in std::mem::take(&mut lend.opens) {
            cx.open_in(&s.app, &s.kind, How::PopUp, Some(v.area), s.state);
        }
        // What is written down soon, and what others do to the folder.
        ui.ctx().request_repaint_after_secs(if s.is_changed() || did.contains(&Did::Changed) || b.view.text_has_focus() { 0.9 } else { 2.0 });
        if b.view.items.is_empty() && b.view.guests.is_empty() {
            let mut one = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(room.center(), vec2(360.0, 120.0))));
            show::nothing(&mut one, "shapes", "An empty canvas", "Click twice to write a box. Files that are dragged in become boxes too.");
        }
        let mut later = vec![];
        let mut asked = None;
        let mut wire = None;
        for d in did {
            match d {
                Did::Menu(Some(n), _) if n.starts_with("fold ") => b.view.fold(s, &[n[5..].to_string()]),
                Did::Menu(n, at) => self.menu.open(v.area, n, at),
                Did::Text(n, boxcore::edit::Out::Menu(_)) => {
                    b.view.pick(&n);
                    self.menu.open(v.area, Some(n), ui.input(|i| i.pointer.latest_pos()).unwrap_or_default());
                    self.menu.text = true;
                }
                Did::Text(n, o) => later.push((b.view.place(&n), o)),
                Did::Open(n) => if let Some(i) = b.view.item(&n) {
                    cx.open_file(&i.path.to_string_lossy(), How::Best, Some(v.area));
                },
                Did::Enter(p) => cx.say(Say::Become { area: v.area, kind: "canvas".into(), state: json!({ "path": p }) }),
                Did::No(e) => cx.toast("circle-alert", e),
                Did::Guest(n, what) => asked = Some((n, what)),
                Did::Wire(from, to) => wire = Some((from, to)),
                Did::Changed => cx.changed(v.area),
                Did::Free(p) => cx.say(Say::Run { app: "drawdoo".into(), command: "canvas".into(), args: Args(json!({ "path": p, "from": v.area })) }),
                Did::Slide(n) => {
                    if let Some(n) = n { b.view.pick(&n) }
                    later.push((None, boxcore::edit::Out::Fill(0, "slide")));
                }
                Did::Dive(n) => {
                    b.view.pick(&n);
                    later.push((None, boxcore::edit::Out::Fill(0, "dive")));
                }
            }
        }
        drop(lend);
        drop(held);
        if let Some((n, what)) = asked {
            self.asked(ui, cx, v.area, &n, what);
        }
        if let Some((from, to)) = wire {
            self.tie(ui, cx, v.area, from, to);
        }
        for (p, o) in later {
            match (p, o) {
                (None, boxcore::edit::Out::Fill(0, "slide")) => {
                    self.wheeled(true);
                    return self.slide(cx, v.area, false);
                }
                (None, boxcore::edit::Out::Fill(0, "dive")) => return self.dive(cx, v.area),
                (Some(p), o) => self.outs(ui, cx, v.area, &p.page, vec![o]),
                _ => {}
            }
        }
        self.contexts(cx, v);
        let r = ui.interact(room, Id::unique(("drop on canvas", v.area)), egui::Sense::hover());
        if cx.over(&r, DROPS).is_some() {
            ui.painter().rect_stroke(room.shrink(2.0), 4.0, egui::Stroke::new(2.0, th(ui).c.accent), egui::StrokeKind::Inside);
        }
        if let Some(l) = cx.dropped(&r, DROPS) {
            let at = ui.input(|i| i.pointer.latest_pos()).and_then(|m| self.board(v.area).map(|b| b.view.to_canvas(m)));
            self.take(ui, cx, v.area, l, at);
        }
        self.nodes_after(ui, cx, v.area, room);
    }

    /// Only this box, as large as the area.
    pub(super) fn dive(&mut self, cx: &mut Cx, area: Area) {
        if let Some(b) = self.board(area) {
            let Some(i) = b.view.active.as_deref().and_then(|n| b.view.item(n)).cloned() else { return };
            match i.what {
                What::Space => cx.say(Say::Become { area, kind: "canvas".into(), state: json!({ "path": i.path }) }),
                What::Box => self.slide(cx, area, true),
                What::File | What::Other => cx.open_file(&i.path.to_string_lossy(), How::Best, Some(area)),
                What::Ui => cx.say(Say::Run { app: String::new(), command: "dive-into".into(), args: Args(json!({ "area": area, "key": i.name })) }),
                What::Screen => b.view.draw_on(&i.name),
                What::Frame => {
                    b.view.go(i.r.center(), (b.view.room.width() / i.r.width()).min(b.view.room.height() / i.r.height()));
                    b.view.inside = Some(i.name);
                }
            }
            return;
        }
        let Some(p) = self.paper(area) else { return };
        let Some(k) = p.view.active else { return };
        // A box with nothing but a part of an app: into that.
        let l = p.page.borrow();
        let page = &l.doc.page;
        let part = page.boxes().iter().find(|b| b.key == k).map(|b| &page.blocks[b.own.start + 1..b.own.end]).and_then(|l| if let [b] = l { b.line.ui.as_ref().map(|_| b.key) } else { None });
        drop(l);
        match part {
            Some(b) => cx.say(Say::Run { app: String::new(), command: "dive-into".into(), args: Args(json!({ "area": area, "key": format!("line {b}") })) }),
            None => p.view.only = Some(k),
        }
        cx.changed(area);
    }

    pub(super) fn tools(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = ui.input(|i| i.time);
        let mut merge = false;
        let mut text = false;
        let nodes: Vec<u64> = self.nodes_at(area).into_iter().filter(|k| self.nodes.all.get(k).is_some_and(|n| n.doo.is_some())).collect();
        let mut group = false;
        let mut acts = vec![];
        let Some(Surface::Canvas(b)) = self.all.get_mut(&area) else { return };
        let v = &mut b.view;
        let mut s = b.space.borrow_mut();
        flow::row(ui, |ui| {
            for (t, icon, tip) in [(Tool::Select, "mouse-pointer-2", "Select and move (Esc)"), (Tool::Box, "text-select", "New box, as large as it is dragged"), (Tool::Wire, "waypoints", "Wire boxes (V held)"), (Tool::Frame, "frame", "Frame around boxes (G)")] {
                if ui.hbtn(v.tool == t && v.drawing.is_none(), icon, "", tip).clicked() {
                    (v.tool, v.drawing) = (t, None);
                }
            }
            if core().app("drawdoo").is_some() && ui.hbtn(v.drawing.is_some(), "pencil", "", "Draw (CapsLock+F)").clicked() {
                v.draw();
            }
            let l = v.chosen();
            // Where there isn't room for all names, what lays boxes out does without.
            let tight = flow::tight(ui, if l.len() > 1 { if nodes.is_empty() { 560.0 } else { 1080.0 } } else { 0.0 });
            let btn = |ui: &mut Ui, icon: &str, name: &str, tip: &str| if tight { ui.btn(icon, "", &format!("{name}: {tip}")) } else { ui.btn(icon, name, tip) };
            if l.len() > 1 {
                ui.separator();
                let m = ui.add(Btn::new(if tight { "" } else { "Align" }).icon("align-start-vertical").arrow().tip("Brings the selected boxes in line"));
                pop::menu(&m, |ui| {
                    let mut go = |ui: &mut Ui, icon: &str, name: &str, f: fn(Rect, Rect) -> egui::Vec2| {
                        if pop::menu_item(ui, icon, name, "").clicked() {
                            v.arrange(&mut s, "Align", |n, r| {
                                let all = r.iter().copied().reduce(|a, b| a.union(b)).unwrap();
                                r[n].translate(f(r[n], all))
                            });
                        }
                    };
                    go(ui, "align-start-vertical", "Left", |r, a| vec2(a.min.x - r.min.x, 0.0));
                    go(ui, "align-center-vertical", "Center", |r, a| vec2(a.center().x - r.center().x, 0.0));
                    go(ui, "align-end-vertical", "Right", |r, a| vec2(a.max.x - r.max.x, 0.0));
                    pop::menu_line(ui);
                    go(ui, "align-start-horizontal", "Top", |r, a| vec2(0.0, a.min.y - r.min.y));
                    go(ui, "align-center-horizontal", "Middle", |r, a| vec2(0.0, a.center().y - r.center().y));
                    go(ui, "align-end-horizontal", "Bottom", |r, a| vec2(0.0, a.max.y - r.max.y));
                });
                if btn(ui, "align-horizontal-space-between", "Same gaps", "The boxes in the middle move, so that all gaps are the same").clicked() {
                    v.arrange(&mut s, "Same gaps", gaps);
                }
                if btn(ui, "square-equal", "Same size", "As the box that was clicked last").clicked() {
                    v.arrange(&mut s, "Same size", |n, r| Rect::from_min_size(r[n].min, r[r.len() - 1].size()));
                }
                merge = btn(ui, "merge", "Merge", "All of it into the first one").clicked();
            }
            if !l.is_empty() && btn(ui, "network", "Tidy up", "Lays what is under it out anew").clicked() {
                v.tidy(&mut s);
            }
            if !nodes.is_empty() {
                ui.separator();
                acts = super::wiring::run_buttons(ui, &nodes, &self.nodes);
                group = nodes.len() > 1 && ui.btn("workflow", "Make doo group", "One doo out of these, with the wires between them").clicked();
            }
            if v.text_has_focus()
                && let Some((e, p)) = v.editor()
            {
                ui.separator();
                let mut p = p.borrow_mut();
                let p = &mut p.doc.page;
                let looks = e.looks(p);
                for (st, icon, tip) in [(Style::Bold, "bold", "Bold (Ctrl+B)"), (Style::Marked, "highlighter", "Highlight (Ctrl+Shift+H)")] {
                    let mut on = looks.has(st);
                    if ui.lit(&mut on, icon, "", tip).clicked() {
                        e.toggle(p, st, now);
                    }
                }
                let mut on = p.get(e.sel.to.block).is_some_and(|b| b.kind == boxcore::page::Kind::Bullet);
                if ui.lit(&mut on, "list", "", "Bullets").clicked() {
                    e.does(p, boxcore::page::Do::Turn(if on { boxcore::page::Kind::Bullet } else { boxcore::page::Kind::Text }, 1), now);
                }
                text = ui.btn("type", "Text", "All that can be done to text").clicked();
            }
        });
        drop(s);
        if text {
            cx.say(Say::Section { area, name: "text".into(), show: None });
        }
        if merge {
            self.merge(cx, area);
        }
        for a in acts {
            self.node_does(cx, area, a);
        }
        if group {
            self.node_group(ui, cx, area);
        }
    }

    /// Several boxes become one: the texts of all go below that of the first.
    pub(super) fn merge(&mut self, cx: &mut Cx, area: Area) {
        let Some(Surface::Canvas(b)) = self.all.get_mut(&area) else { return };
        let mut l = b.view.chosen();
        // From top to bottom, as they are read.
        l.sort_by(|x, y| { let at = |n: &str| b.view.item(n).map_or((0.0, 0.0), |i| (i.r.min.y, i.r.min.x)); at(x).partial_cmp(&at(y)).unwrap_or(std::cmp::Ordering::Equal) });
        let Some(first) = l.first().and_then(|n| b.view.place(n)) else { return };
        let rest: Vec<_> = l[1..].iter().filter_map(|n| b.view.place(n)).collect();
        let mut s = b.space.borrow_mut();
        for c in rest {
            // On disk they are one page then; in the page they are one box.
            let id = { let l = c.page.borrow(); (l.doc.page.get(c.key).map(|b| b.text.text().to_string()), l.doc.page.version) };
            if let Err(e) = s.join(&first, &c) {
                return cx.toast("circle-alert", e);
            }
            let mut p = first.page.borrow_mut();
            let page = &mut p.doc.page;
            let key = page.boxes().iter().find(|b| b.key == first.key).map(|b| (b.own.start, b.end));
            let Some((start, end)) = key else { continue };
            // The one that came last below it.
            let last = page.boxes().iter().filter(|b| b.own.start > start && b.own.start < end && Some(page.blocks[b.own.start].text.text()) == id.0.as_deref()).map(|b| b.key).next_back();
            if let Some(k) = last {
                page.merge_into(k, first.key);
            }
            let _ = p.doc.save();
        }
        drop(s);
        b.view.selected.clear();
        cx.changed(area);
    }

    pub(super) fn canvas_view(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let fonts = self.faces();
        let Some(Surface::Canvas(b)) = self.all.get_mut(&area) else { return };
        let space = b.space.clone();
        let mut look = None;
        let v = &mut b.view;
        flow::row(ui, |ui| {
            if ui.btn("scan", "Fit", "All of it, or what is selected (Shift+Z)").clicked() {
                v.fit();
            }
            let mut z = v.zoom * 100.0;
            let was = z;
            ui.add(Slide::new(&mut z, 5.0, 400.0).step(1.0).log().long(110.0).tip("Zoom (wheel)"));
            if z != was {
                v.look_at(v.middle, z / 100.0);
            }
            ui.faint(&format!("{:.0} %", v.zoom * 100.0));
            let frames: Vec<(String, String)> = v.items.iter().filter(|i| i.is_around()).map(|i| (i.name.clone(), if i.title.is_empty() { "Frame".into() } else { i.title.clone() })).collect();
            let mut n = None;
            ui.only_if(!frames.is_empty(), |ui| {
                if Drop::new(frames.iter().map(|f| Choice::new("frame", f.1.as_str())).collect::<Vec<Choice>>()).faint("Frames").tip(if frames.is_empty() { "There is no frame yet: select boxes and press G" } else { "Goes to a frame" }).wide(110.0).show(ui, &mut n).changed()
                    && let Some(f) = n
                {
                    v.show_item(&frames[f].0);
                }
            });
            let mut on = core().settings.is_on("idex", "snap");
            if ui.lit(&mut on, "grid-3x3", "Snap to dots", "Ctrl while dragging does the opposite").clicked() {
                let _ = core().settings.set("idex", "snap", Some(json!(on)));
            }
            let mut on = core().settings.is_on("idex", "canvas-numbers");
            if ui.lit(&mut on, "list-ordered", "", "Numbers on boxes: 1.2.3").clicked() {
                let _ = core().settings.set("idex", "canvas-numbers", Some(json!(on)));
            }
            ui.lit(&mut v.only_read, "book", "", "Only look: nothing can be changed by mistake");
            let r = ui.add(Btn::new("Pages").icon("brush").arrow().tip("How all pages of this space look: their theme, their width and their fonts"));
            pop::panel(&r, |ui| {
                let own = space.borrow().pages();
                let mut d = Dress { own: own.clone(), under: Default::default(), back: "Back to default", menu: true };
                d.all(ui, &fonts);
                look = Some(d.own).filter(|n| *n != own);
            });
        });
        if let Some(l) = look {
            self.dress_space(cx, &space, l);
        }
    }

    pub(super) fn wires(&mut self, ui: &mut Ui, area: Area) {
        let Some(Surface::Canvas(b)) = self.all.get_mut(&area) else { return };
        let v = &mut b.view;
        let mut s = b.space.borrow_mut();
        ui.horizontal_wrapped(|ui| {
            for (k, icon, name, tip) in [(Wires::Tree, "network", "Hwire", "Parent, child or sibling. Makes a stak"), (Wires::Link, "link", "Link", "Makes one part follow another"), (Wires::Plain, "move-right", "Plain", "Only drawn, means nothing to Umodo")] {
                if ui.hbtn(v.kind == k, icon, name, tip).clicked() {
                    v.kind = k;
                }
            }
        });
        let line = v.active.as_deref().and_then(|n| v.item(n)).map(|i| s.thing(&i.file, None).is_some_and(|t| t.grows == Some(umodo_formats::types::canvas::Grows::Line)));
        ui.only_if(line.is_some(), |ui| {
            let on = line.unwrap_or_default();
            if ui.add(Btn::new(if on { "Line" } else { "Radial" }).icon(if on { "arrow-right-left" } else { "network" }).wide(ui.available_width()).tip("How the branch of the active box is drawn: around it, or one after the other")).clicked() {
                v.turn_growth(&mut s);
            }
        });
        seg().badge("eye", "Show").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.lit(&mut v.trees, "", "Hwires", "Parents and children");
                ui.lit(&mut v.links, "", "Links", "What texts link to, and what follows what");
                ui.lit(&mut v.flows, "", "Inputs and outputs", "What flows from node to node");
                ui.lit(&mut v.plain, "", "Plain ones", "Those that are only drawn");
            });
        });
        match v.wire.clone() {
            Some(Picked::Line(n)) => {
                let Some(w) = s.canvas().wires.each().find(|w| w.0 == n).map(|w| w.1.clone()) else { return };
                seg().badge("waypoints", "This wire").show(ui, |ui| {
                    let id = ui.scope_id().with(("label", n));
                    let mut l: String = ui.data(|d| d.get_temp(id)).unwrap_or(w.title.clone().unwrap_or_default());
                    let f = Field::new(&mut l).faint("Label").wide(ui.available_width()).show(ui);
                    if f.done {
                        ui.data_mut(|d| d.remove::<String>(id));
                        if Some(&l) != w.title.as_ref() {
                            s.change("Label of a wire", |c| if let Some(w) = c.wires.good_mut().nth(n) { w.title = Some(l).filter(|l| !l.is_empty()) });
                        }
                    } else if f.has_focus() {
                        ui.data_mut(|d| d.insert_temp(id, l));
                    }
                    ui.horizontal(|ui| {
                        if ui.btn("arrow-left-right", "Turn around", "").clicked() {
                            s.change("Turn a wire around", |c| if let Some(w) = c.wires.good_mut().nth(n) { std::mem::swap(&mut w.from, &mut w.to) });
                        }
                        let mut on = w.dashed;
                        if ui.lit(&mut on, "ellipsis", "Dashed", "").clicked() {
                            s.change("Dashed wire", |c| if let Some(w) = c.wires.good_mut().nth(n) { w.dashed = on });
                        }
                        if ui.ico("trash-2", "Delete this wire (X)").clicked() {
                            s.change("Delete wire", |c| { c.wires.0.remove(n); });
                            v.wire = None;
                        }
                    });
                    let mut hue = w.tint.map(|t| t as f32);
                    if super::side::hues(ui, &mut hue) {
                        s.change("Color of a wire", |c| if let Some(w) = c.wires.good_mut().nth(n) { w.tint = hue.map(|h| h as f64) });
                    }
                    let _ = LineType::Relation;
                });
            }
            Some(Picked::Tree(n)) => {
                ui.faint("This one makes a stak. Cut it, and the box is a file of its own again.");
                if ui.btn("scissors", "Cut", "Hold B and drag across wires for the same").clicked() {
                    drop(s);
                    let mut s = b.space.borrow_mut();
                    let _ = b.view.unjoin(&mut s, &mut self.docs, &n);
                    b.view.wire = None;
                }
            }
            None => {}
        }
    }
}

/// The boxes between the first and the last move, along the way that they are spread most.
fn gaps(n: usize, r: &[Rect]) -> Rect {
    let all = r.iter().copied().reduce(|a, b| a.union(b)).unwrap();
    let across = all.width() > all.height();
    let len = |r: &Rect| if across { r.width() } else { r.height() };
    let at = |r: &Rect| if across { r.min.x } else { r.min.y };
    let mut order: Vec<usize> = (0..r.len()).collect();
    order.sort_by(|a, b| at(&r[*a]).total_cmp(&at(&r[*b])));
    let free = (if across { all.width() } else { all.height() }) - r.iter().map(len).sum::<f32>();
    let gap = free / (r.len() - 1).max(1) as f32;
    let mut x = if across { all.min.x } else { all.min.y };
    for i in order {
        if i == n {
            break;
        }
        x += len(&r[i]) + gap;
    }
    Rect::from_min_size(if across { pos2(x, r[n].min.y) } else { pos2(r[n].min.x, x) }, r[n].size())
}
