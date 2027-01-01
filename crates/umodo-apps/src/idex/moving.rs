//! Sliding: a page becomes the canvas that its boxes are on, or a canvas the page of one of them. In a quarter of a second,
//! the boxes that are on both move from their place on one to their place on the other. Turning the wheel back turns it around.

use super::lend::Lent;
use super::{Idex, Surface, overview};
use boxcore::page::{Kind, Page};
use boxcore::slide::{self, Shot, Way};
use boxcore::space::Shared;
use egui::{Pos2, Rect, Ui, pos2};
use metalcore::theme::{is_still, th};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;
use umodo_host::*;

/// How long it takes, in seconds.
const TIME: f32 = 0.25;
/// What an area left longer ago isn't for the one that opens now.
const KEPT: f32 = 1.0;
/// So many pictures at most to find out where everything lies.
const TRIES: usize = 12;

/// A slide that was asked for. It begins once its area has been drawn.
struct Wish {
    area: Area,
    kind: &'static str,
    state: Value,
    /// The page that is on both sides, and the box in it that this is about.
    about: Option<(Shared, u64)>,
    /// So many pictures were drawn since, but none of its area.
    waits: usize,
}

/// The line that stays where it is: so far down in its box, and where that is on the screen. `mouse`: the mouse is on it.
#[derive(Clone, Copy)]
struct Hold {
    part: f32,
    y: f32,
    mouse: bool,
}

/// What an area that closes leaves to the one that takes its place.
struct Left {
    area: Area,
    made: Instant,
    surface: Option<Surface>,
    /// What it looked like. None: it turned around, and what it came from is there again.
    shot: Option<Sets>,
}

/// A page or a canvas as it was when it set out.
struct Sets {
    page: Shared,
    key: u64,
    hold: Option<Hold>,
    shot: Shot,
}

/// An area on its way.
struct Moves {
    /// What was there before. None: it is given back already.
    old: Option<Surface>,
    page: Shared,
    key: u64,
    hold: Option<Hold>,
    to_page: bool,
    /// How the canvas that opens was looked at last.
    looked: Option<(Pos2, f32)>,
    /// A title in the box, if the page is to open at that.
    line: Option<u64>,
    /// What was there before, until both ends are known.
    from: Shot,
    way: Option<Way>,
    /// The box lies where it should.
    placed: bool,
    tries: usize,
    k: f32,
    turned: bool,
}

#[derive(Default)]
pub(crate) struct Moving {
    wish: Option<Wish>,
    left: Option<Left>,
    on: HashMap<Area, Moves>,
    /// The wheel that turned it goes on for a moment: upwards or not, and when that was felt last. None: only now.
    rest: Option<(bool, Option<f64>)>,
}

/// The box that a part of a page is in, as a link names it.
pub(super) fn box_in(p: &Page, part: &str) -> Option<u64> {
    let b = &p.blocks;
    let k = match part.strip_prefix("title-of=") {
        Some(t) => overview::title_at(p, t)?,
        None => part.strip_prefix("box=").and_then(|id| b.iter().find(|b| b.line.id.as_deref() == Some(id))).or_else(|| part.strip_prefix("title=").and_then(|t| b.iter().find(|b| matches!(b.kind, Kind::Box | Kind::Title) && b.text.text().trim() == t.trim())))?.key,
    };
    p.box_of(k)
}

impl Idex {
    /// Lets the page of a box slide in, or the canvas of a page out.
    pub(super) fn sets(&mut self, cx: &mut Cx, area: Area, kind: &'static str, state: Value, about: Option<(Shared, u64)>) {
        self.moving.wish = Some(Wish { area, kind, state, about, waits: 0 });
        cx.waker.wake();
    }

    /// The wheel was turned up or down for a slide. What is left of this turn isn't for anything else.
    pub(super) fn wheeled(&mut self, up: bool) {
        self.moving.rest = Some((up, None));
    }

    /// Nobody sees the area: it slides without a movement.
    pub(super) fn sets_unseen(&mut self, cx: &mut Cx) {
        if let Some(w) = &mut self.moving.wish {
            w.waits += 1;
            if w.waits < 4 {
                return cx.waker.wake();
            }
            let w = self.moving.wish.take().unwrap();
            cx.say(Say::Become { area: w.area, kind: w.kind.into(), state: w.state });
        }
    }

    /// Carries out what was asked for, after the area was drawn. `from`: how many shapes there were before.
    pub(super) fn sets_out(&mut self, ui: &Ui, cx: &mut Cx, area: Area, from: usize) {
        let Some(w) = self.moving.wish.take_if(|w| w.area == area) else { return };
        let t = th(ui);
        let about = w.about.filter(|_| !is_still(ui.ctx()));
        if let Some((page, key)) = about {
            let poses = match self.all.get(&area) {
                Some(Surface::Canvas(b)) => b.view.poses(&t, &page),
                Some(Surface::Page(p)) => p.view.poses.clone(),
                None => vec![],
            };
            let room = ui.clip_rect();
            let mouse = ui.input(|i| i.pointer.hover_pos()).filter(|m| room.contains(*m));
            let hold = poses.iter().find(|p| p.key == key && p.there && p.r.intersects(room)).map(|p| {
                let on = mouse.filter(|m| p.r.contains(*m));
                let y = on.map_or(p.r.min.y.max(room.min.y + 12.0), |m| m.y);
                Hold { part: ((y - p.r.min.y) / p.r.height().max(1.0)).clamp(0.0, 1.0), y, mouse: on.is_some() }
            });
            let shot = Shot::take(ui, from, poses, false);
            self.moving.left = Some(Left { area, made: Instant::now(), surface: None, shot: Some(Sets { page, key, hold, shot }) });
        }
        cx.say(Say::Become { area, kind: w.kind.into(), state: w.state });
    }

    /// An area closes. True: what it showed is kept for the one that takes its place.
    pub(super) fn leaves(&mut self, area: Area) -> bool {
        self.moving.on.remove(&area);
        let Some(l) = self.moving.left.as_mut().filter(|l| l.area == area && l.surface.is_none()) else { return false };
        l.surface = self.all.remove(&area);
        l.surface.is_some()
    }

    /// An area opens in place of one that slid. True: it goes on with what was there before.
    pub(super) fn comes(&mut self, cx: &mut Cx, area: Area) -> bool {
        // A box that shows one keeps its area.
        self.leaves(area);
        let fits = |l: &Left| l.surface.is_some() && l.made.elapsed().as_secs_f32() < KEPT;
        if self.moving.left.as_ref().is_some_and(|l| !fits(l)) {
            self.moving.left = None;
        }
        let Some(l) = self.moving.left.take_if(|l| l.shot.is_none()) else { return false };
        let mut s = l.surface.unwrap();
        match &mut s {
            Surface::Page(p) => {
                p.view.scroll_to = Some(p.view.scroll);
                p.said.clear();
            }
            Surface::Canvas(b) => b.said.clear(),
        }
        self.all.insert(area, s);
        self.said(cx, area);
        cx.changed(area);
        true
    }

    /// What has opened is on its way from what was there before.
    pub(super) fn begins(&mut self, area: Area) {
        let Some(l) = self.moving.left.take() else { return };
        let (Some(old), Some(s)) = (l.surface, l.shot) else { return };
        let (to_page, looked, line) = match self.all.get_mut(&area) {
            Some(Surface::Page(p)) => {
                p.view.active = Some(s.key);
                (true, None, p.view.to.take().filter(|k| *k != s.key))
            }
            Some(Surface::Canvas(b)) => {
                b.to = None;
                let root = b.space.borrow().root.clone();
                (false, self.looked_at(&root), None)
            }
            None => {
                // It can't be opened: nothing has changed.
                self.all.insert(area, old);
                return;
            }
        };
        self.moving.on.insert(area, Moves { old: Some(old), page: s.page, key: s.key, hold: s.hold, to_page, looked, line, from: s.shot, way: None, placed: false, tries: 0, k: 0.0, turned: false });
    }

    /// Draws an area that is on its way. False: it isn't, or not any more.
    pub(super) fn moves(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) -> bool {
        let room = ui.available_rect_before_wrap();
        let now = ui.input(|i| i.time);
        if let Some((up, at)) = self.moving.rest {
            let by = ui.input(|i| i.smooth_scroll_delta.y);
            if at.is_some_and(|at| now - at > 0.15) || by != 0.0 && (by > 0.0) != up {
                self.moving.rest = None;
            } else if by != 0.0 || at.is_none() {
                self.moving.rest = Some((up, Some(now)));
                ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
            }
        }
        let Some(mut m) = self.moving.on.remove(&v.area) else { return false };
        let goes_on = match self.all.get(&v.area) {
            Some(Surface::Page(p)) => m.to_page && Rc::ptr_eq(&p.page, &m.page),
            Some(Surface::Canvas(_)) => !m.to_page,
            None => false,
        };
        if !goes_on || is_still(ui.ctx()) {
            return false;
        }
        if ui.rect_contains_pointer(room) {
            // All of the wheel is for this.
            let by = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta)).y;
            if by != 0.0 {
                self.moving.rest = Some((by > 0.0, Some(now)));
                m.turned = (by > 0.0) != m.to_page;
            }
        }
        ui.ctx().request_repaint();
        // What is on its way doesn't answer to the mouse.
        let mouse = ui.input_mut(|i| std::mem::take(&mut i.pointer));
        let goes_on = self.goes(ui, cx, v, &mut m, room);
        ui.input_mut(|i| i.pointer = mouse);
        if goes_on {
            self.moving.on.insert(v.area, m);
        }
        goes_on
    }

    fn goes(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, m: &mut Moves, room: Rect) -> bool {
        if m.way.is_none() || m.old.is_none() {
            m.from.parts(ui, &HashSet::new());
        }
        if m.old.is_none() {
            m.from.all(ui);
            return true;
        }
        let ground = th(ui).c.main;
        let Some(way) = &mut m.way else {
            // It is only looked where everything lies. What was there before is still shown.
            let from = slide::drawn(ui);
            if m.to_page { self.paper_view(ui, cx, v) } else { self.board_view(ui, cx, v) }
            let (poses, whole) = match self.all.get(&v.area) {
                Some(Surface::Page(p)) => (p.view.poses.clone(), true),
                Some(Surface::Canvas(b)) => (b.view.poses(&th(ui), &m.page), b.view.is_whole()),
                None => return false,
            };
            let shot = Shot::take(ui, from, poses, true);
            shot.parts(ui, &HashSet::new());
            ui.painter().rect_filled(room, 0.0, ground);
            m.from.all(ui);
            m.tries += 1;
            if m.placed && whole || m.tries > TRIES {
                let from = std::mem::take(&mut m.from);
                m.way = Some(if m.to_page { Way::new(from, shot) } else { Way::new(shot, from) });
            } else if whole {
                self.places(v.area, m, room);
                m.placed = true;
            }
            return true;
        };
        let dt = ui.input(|i| i.stable_dt).min(1.0 / 30.0);
        m.k = (m.k + if m.turned { -dt } else { dt } / TIME).clamp(0.0, 1.0);
        if m.k >= 1.0 {
            return false;
        }
        if m.turned && m.k <= 0.0 {
            // Back where it came from, as it was.
            m.from = std::mem::take(if m.to_page { &mut way.canvas } else { &mut way.page });
            m.from.all(ui);
            let Some(old) = m.old.take() else { return true };
            let (kind, path) = match &old {
                Surface::Page(p) => ("page", p.page.borrow().doc.path.clone()),
                Surface::Canvas(b) => ("canvas", Some(b.space.borrow().root.clone())),
            };
            self.moving.left = Some(Left { area: v.area, made: Instant::now(), surface: Some(old), shot: None });
            cx.say(Say::Become { area: v.area, kind: kind.into(), state: json!({ "path": path, "slid": true }) });
            return true;
        }
        // The page draws them, also where it is the one that leaves.
        let e = match (&mut m.old, self.all.get_mut(&v.area)) {
            (Some(Surface::Page(p)), _) | (_, Some(Surface::Page(p))) => &mut p.view.edit,
            _ => return false,
        };
        let far = if m.to_page { m.k } else { 1.0 - m.k };
        let l = m.page.borrow();
        let mut lend = Lent::new(&mut self.files, l.doc.folder(), &mut self.editors);
        (lend.area, lend.canvas) = (Some(v.area), far < 0.5);
        self.nodes.hand.begin();
        lend.nodes = Some(&mut self.nodes);
        way.show(ui, e, &l.doc.page, far, m.to_page, &mut lend);
        drop(l);
        self.contexts(cx, v);
        true
    }

    /// Brings the box to the height that it had, and the line under the mouse to the mouse.
    fn places(&mut self, area: Area, m: &Moves, room: Rect) {
        match self.all.get_mut(&area) {
            Some(Surface::Page(p)) => {
                let v = &mut p.view;
                let line = m.line.and_then(|k| v.edit.place(k));
                let Some(r) = line.or(v.poses.iter().find(|p| p.key == m.key).map(|p| p.r)) else { return };
                let h = m.hold.filter(|_| line.is_none()).unwrap_or(Hold { part: 0.0, y: room.min.y + 12.0, mouse: false });
                let by = r.min.y + h.part * r.height() - h.y;
                v.scroll_to = Some((v.scroll + by).clamp(0.0, (v.high - room.height()).max(0.0)));
            }
            Some(Surface::Canvas(b)) => {
                let v = &mut b.view;
                if let Some(n) = v.item_of(&m.page, m.key).map(|i| i.name.clone()) {
                    v.pick(&n);
                }
                let Some(r) = v.shown(m.key).map(|i| i.r) else { return };
                let (mid, z) = m.looked.unwrap_or_else(|| (v.middle, (if v.zoom < 0.6 { 1.0 } else { v.zoom }).min(v.room.height() * 0.9 / r.height().max(1.0)).max(0.5)));
                // It stays where it was from left to right, if the box can be seen there.
                let seen = ((r.center().x - mid.x) * z).abs() < v.room.width() / 2.0 - 24.0;
                let x = if seen { mid.x } else { r.center().x };
                // So it does from top to bottom, unless the mouse holds a line of it.
                let top = (r.min.y - mid.y) * z + v.room.height() / 2.0;
                let seen = m.looked.is_some() && top > 12.0 && top < v.room.height() - 48.0;
                let y = match m.hold {
                    Some(h) if h.mouse || !seen => r.min.y + h.part * r.height() + (v.room.center().y - h.y) / z,
                    _ if seen => mid.y,
                    _ => r.center().y,
                };
                v.look_at(pos2(x, y), z);
            }
            None => {}
        }
    }
}
