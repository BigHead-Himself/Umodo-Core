//! Jumping and diving. A key is held and the mouse dragged: down or to the left, the area under it shrinks into a box on a
//! page or a canvas; up or to the right, what is in a box grows until it takes the place of the area around it. Whoever is
//! in it lays itself out anew at every size on the way, so nothing is stretched. The drag can be turned around at any point.

use crate::guests::Key;
use crate::layout::{Geo, Plan};
use crate::model::*;
use crate::shell::{Live, Shell};
use egui::{Context, PointerButton, Pos2, Rect, Shape, Stroke, Ui, Vec2};
use epaint::Mesh;
use metalcore::{Theme, theme::mix};
use serde_json::json;
use std::sync::Arc;
use tmec::Id;
use umodo_formats::types::work;
use umodo_host::*;

/// So many points of a drag are the whole way.
const WAY: f32 = 420.0;
/// From here on it is a drag.
const BEGIN: f32 = 6.0;

/// A button went down while the key was held.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pull {
    pub at: Pos2,
    pub button: PointerButton,
    /// Esc: it is about the whole app area.
    pub whole: bool,
    /// It has become a jump or a dive, or something that needs no hand.
    pub on: bool,
}

/// What flies: an area, and the box that it is in or gets into.
struct Part {
    area: Area,
    app: String,
    title: String,
    icon: String,
    /// The guest that shows it, once its box is there.
    key: Option<Key>,
    /// Where it is when it has all of its room.
    full: Rect,
    /// Where it is in its box, how large a point is there, and what of it is seen.
    small: Option<(Rect, f32, Rect)>,
}

pub struct Fly {
    pub win: Win,
    /// The page or the canvas.
    pub(crate) host: Area,
    group: Id,
    /// The areas that jump off, for whoever has the page or the canvas: which of its boxes is theirs.
    from: Area,
    parts: Vec<Part>,
    /// The workspace as it is when what flies has all of its room. None: the page or canvas shows it in full.
    large: Option<Box<Work>>,
    /// All of its room, and the part of the window that it is seen in.
    ground: Rect,
    /// It began in the box.
    dive: bool,
    /// Where the drag began, and with which button. None: it goes by itself.
    pull: Option<Pull>,
    /// 0: in its box. 1: as large as the area.
    want: f32,
    shown: f32,
    trail: Vec<(f64, f32)>,
    since: f64,
    /// The last picture of the area, until its box is there.
    hold: Vec<(Rect, Arc<Mesh>)>,
}

/// Eases both ends.
fn ease(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

fn between(a: Rect, b: Rect, k: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * k, a.max + (b.max - a.max) * k)
}

/// The areas of an app area, from the first to the last, as they are written down.
fn slots(k: &Work, group: Id) -> Vec<Id> {
    k.surface.group.get(&group).map_or(vec![], |g| g.panes.leaves().into_iter().filter_map(|p| k.surface.pane.get(&p)?.line.leaves().first().copied()).collect())
}

/// Another app tab in place of the one that is shown.
fn swap_app(k: &mut Work, group: Id, tab: AppTab, inner: Option<Inner>) {
    let Some(was) = k.apps.get(&group).map(|a| a.active.min(a.tabs.len() - 1)) else { return };
    match inner {
        Some(i) => k.add_app(group, tab, i),
        None => k.put_app(group, tab),
    }
    k.take_app(group, was);
    if let Some(a) = k.apps.get_mut(&group) {
        let t = a.tabs.remove(a.active);
        a.tabs.insert(was, t);
        a.active = was;
    }
}

impl Fly {
    /// Whether the hand is still on it.
    pub fn held(&self) -> bool {
        self.pull.is_some()
    }

    /// The mouse is so far from where the drag began.
    fn pulls(&mut self, by: Vec2, time: f64) {
        if self.pull.is_none() {
            return;
        }
        let from = if self.dive { 0.0 } else { 1.0 };
        self.want = (from + (by.x - by.y) / WAY).clamp(0.0, 1.0);
        self.trail.push((time, self.want));
        self.trail.retain(|x| time - x.0 < 0.3);
    }

    /// The button is let go: on from half of the way, from a quarter if the hand held still, or after a flick. Else back.
    fn let_go(&mut self, time: f64) {
        self.pull = None;
        let done = if self.dive { self.want } else { 1.0 - self.want };
        let before = |s: f64| self.trail.iter().find(|x| time - x.0 <= s).map_or(self.want, |x| x.1);
        let by = (self.want - before(0.09)) * if self.dive { 1.0 } else { -1.0 };
        let still = (self.want - before(0.16)).abs() < 0.01;
        let on = if by.abs() > 0.09 { by > 0.0 } else { done > 0.5 || done > 0.25 && still };
        self.want = if on == self.dive { 1.0 } else { 0.0 };
    }

    /// Its areas belong to nobody who could be closed as long as it flies.
    pub(crate) fn tabs(&self) -> impl Iterator<Item = &InnerTab> {
        self.large.iter().flat_map(|k| k.tabs())
    }

    pub(crate) fn tabs_mut(&mut self) -> impl Iterator<Item = &mut InnerTab> {
        self.large.iter_mut().flat_map(|k| k.tabs_mut())
    }

    pub(crate) fn has(&self, k: &Key) -> bool {
        self.parts.iter().any(|p| p.key.as_ref() == Some(k))
    }

    /// The area that a new box takes in instead of opening one of its own.
    pub(crate) fn adopts(&mut self, k: &Key, e: &Embed) -> Option<(Area, String, String)> {
        if e.area != self.host || e.from == 0 || e.from != self.from {
            return None;
        }
        let n: usize = k.2.rsplit_once('/')?.1.parse().ok()?;
        let p = self.parts.get_mut(n).filter(|p| p.key.is_none() && p.app == e.app)?;
        p.key = Some(k.clone());
        Some((p.area, p.title.clone(), p.icon.clone()))
    }

    /// Where a guest is on its way, from where it is in its box.
    pub(crate) fn place(&mut self, k: &Key, rect: Rect, clip: Rect, scale: f32) -> Option<(Rect, Rect, f32)> {
        let way = ease(self.shown);
        let p = self.parts.iter_mut().find(|p| p.key.as_ref() == Some(k))?;
        p.small = Some((rect, scale, clip));
        let now = between(rect, p.full, way);
        Some((now, between(clip.intersect(rect), p.full, way), scale.max(0.02).powf(1.0 - way)))
    }

    /// 1: as strong as what is there to stay.
    pub(crate) fn strong(&self) -> f32 {
        ease(self.shown)
    }

    /// What flies, over everything in its area.
    pub(crate) fn paint(&self, s: &Shell, ui: &Ui, t: &Theme) {
        let p = ui.painter().with_clip_rect(self.ground.expand(2.0));
        let boxes = self.parts.iter().filter_map(|x| x.small.map(|s| s.0)).reduce(|a, b| a.union(b));
        let way = if boxes.is_some() { ease(self.shown) } else { 1.0 };
        let r = between(boxes.unwrap_or(self.ground).expand(6.0), self.ground, way);
        let round = 9.0 * (1.0 - way);
        for n in 1..=4 {
            p.rect_filled(r.expand(n as f32 * 3.0 * (1.0 - way * 0.8)), round + n as f32 * 3.0, t.c.backdrop.gamma_multiply(0.07));
        }
        p.rect(r, round, t.c.panel, Stroke::new(1.0, mix(t.c.border_strong, t.c.accent, 0.5 * (1.0 - way))), egui::StrokeKind::Inside);
        let there: Vec<_> = self.parts.iter().filter_map(|x| s.guests.get(x.key.as_ref()?)).filter(|g| !g.base.is_empty()).collect();
        if there.is_empty() {
            for (clip, mesh) in &self.hold {
                p.with_clip_rect(*clip).add(Shape::Mesh(mesh.clone()));
            }
        }
        for (clip, mesh) in there.iter().flat_map(|g| &g.base) {
            p.with_clip_rect(*clip).add(Shape::Mesh(mesh.clone()));
        }
    }
}

impl Shell {
    /// A button goes down while the key left of 1 or Esc is held.
    pub(crate) fn takes_hold(&self, geo: &Geo, live: &Live, at: Pos2, button: PointerButton) -> Option<Pull> {
        let free = self.fly.is_none() && matches!(button, PointerButton::Primary | PointerButton::Secondary) && (live.held.vkc0 || live.held.esc) && self.apps.known.contains_key("idex");
        let on = geo.at(at).filter(|_| free && !live.covers.iter().any(|c| c.contains(at)) && !self.own_contexts(geo.win).1.contains("core:tiling"))?;
        (!on.kind.is_empty()).then_some(Pull { at, button, whole: live.held.esc, on: false })
    }

    /// The mouse moves with it. `alt`: to a new page or canvas.
    pub(crate) fn pulled(&mut self, geo: &Geo, p: &mut Pull, at: Pos2, alt: bool, time: f64) {
        let by = at - p.at;
        if !p.on {
            if by.length() < BEGIN {
                return;
            }
            p.on = true;
            let (geo, p) = (geo.clone(), *p);
            // This frame still shows what was there.
            self.later(move |s| {
                if by.x - by.y > 0.0 {
                    s.dive_at(&geo, p, time);
                } else {
                    s.jump_off(&geo, p, alt, time);
                }
                s.fly.iter_mut().for_each(|f| f.pulls(by, time));
            });
        }
        self.fly.iter_mut().for_each(|f| f.pulls(by, time));
    }

    /// From an area to a page or a canvas.
    fn jump_off(&mut self, geo: &Geo, p: Pull, alt: bool, time: f64) {
        let Some(i) = geo.at(p.at).cloned() else { return };
        // What a page or a canvas shows in full goes back into its box first.
        let inside = self.apps.running.get(&i.app).and_then(|r| r.pictures.get(&geo.win)).is_some_and(|x| x.contexts.iter().any(|c| c == "idex:in-box"));
        if i.app == "idex" && inside && !p.whole {
            return self.apps.say("idex", ToApp::Run(Run { command: "out".into(), args: Args::default(), area: Some(i.area) }));
        }
        let to = if p.button == PointerButton::Primary { "page" } else { "canvas" };
        self.leap(geo, i.group, (!p.whole).then_some(i.slot), to, alt, Some(p), time);
    }

    /// Jumps to the last page or canvas, or to a new one, with an area in a box there, or with all areas of an app area.
    pub(crate) fn leap(&mut self, geo: &Geo, group: Id, slot: Option<Id>, to: &str, new: bool, pull: Option<Pull>, time: f64) {
        let win = geo.win;
        let Some(k) = self.window(win).map(|w| w.now()) else { return };
        let known = |n: &str| self.apps.manifest(n);
        let all = match slot {
            Some(s) => vec![s],
            None => slots(k, group),
        };
        let tabs: Vec<(&InnerTab, Rect)> = all.iter().filter_map(|s| Some((k.inner.get(s)?.now(), geo.slot(*s)?.main))).collect();
        let Some(first) = tabs.first().map(|t| t.0.area) else { return };
        if tabs.len() != all.len() || tabs.iter().any(|(t, _)| t.kind.is_empty() || t.app == LAUNCHER) {
            return;
        }
        let holds = match slot {
            Some(_) => serde_json::to_value(write_one(tabs[0].0, &known)),
            None => serde_json::to_value(write_app_n(k, group, k.apps[&group].active, &known)),
        };
        let from = k.apps[&group].now().last.filter(|s| slot.is_none() && all.contains(s)).map_or(first, |s| k.inner[&s].now().area);
        let parts: Vec<Part> = tabs.iter().map(|(t, r)| Part { area: t.area, app: t.app.clone(), title: t.title.clone(), icon: t.icon.clone(), key: None, full: *r, small: None }).collect();
        let ground = match slot {
            Some(s) => geo.slot(s).map(|i| i.main),
            None => geo.group(group).map(|g| g.inside),
        };
        let Some(ground) = ground else { return };
        let hold = parts.iter().filter_map(|p| Some((p, self.apps.running.get(&p.app)?.pictures.get(&win)?))).flat_map(|(p, x)| x.base.iter().map(|(c, m)| (c.intersect(p.full), m.clone())).filter(|x| x.0.is_positive())).collect();
        let large = Box::new(k.clone());
        let state = json!({ "jump": { "holds": holds.unwrap_or_default(), "whole": slot.is_none(), "new": new, "from": from } });
        let (app, tab) = self.make(|m| (m.app("idex"), m.tab("idex", to, state)));
        let host = tab.area;
        let Some(k) = self.work(win) else { return };
        match slot {
            Some(s) => {
                let Some(i) = k.inner.get_mut(&s) else { return };
                *i.now_mut() = tab;
                k.focus = Some(s);
            }
            None => swap_app(k, group, app, Some(Inner { tabs: vec![tab], ..Default::default() })),
        }
        let want = if pull.is_some() { 1.0 } else { 0.0 };
        self.fly = Some(Fly { win, host, group, from, parts, large: Some(large), ground, dive: false, pull, want, shown: 1.0, trail: vec![], since: time, hold });
        self.changed();
    }

    /// Into what was under the mouse when the drag began.
    fn dive_at(&mut self, geo: &Geo, p: Pull, time: f64) {
        let win = geo.win;
        let Some(i) = geo.at(p.at) else { return };
        let on = self.guests.iter().filter(|(k, g)| k.0 == win && k.1 == i.area && g.here && g.rect.intersect(g.clip).contains(p.at)).max_by_key(|(_, g)| g.order).map(|(k, _)| k.clone());
        match on {
            Some(k) => self.dive(geo, k, Some(p), time),
            // Text or a file fills the page or canvas that it is on.
            None if i.app == "idex" => self.apps.say("idex", ToApp::Run(Run { command: "dive".into(), args: Args(json!({ "at": [p.at.x, p.at.y] })), area: Some(i.area) })),
            None => (),
        }
    }

    /// Into the part of an app in a box, or into all of them if it holds a whole app.
    pub(crate) fn dive(&mut self, geo: &Geo, key: Key, pull: Option<Pull>, time: f64) {
        let win = geo.win;
        if self.fly.is_some() {
            return;
        }
        let Some(i) = geo.inner.iter().find(|i| i.area == key.1).cloned() else { return };
        let name = key.2.rsplit_once('/').map_or("", |x| x.0).to_string();
        // All parts of the box, in their order.
        let mut all: Vec<(usize, Key)> = self.guests.iter().filter(|(k, g)| k.0 == win && k.1 == key.1 && g.here).filter_map(|(k, _)| k.2.rsplit_once('/').filter(|x| x.0 == name).and_then(|x| x.1.parse().ok()).map(|n| (n, k.clone()))).collect();
        all.sort();
        let whole = all.first().and_then(|(_, k)| self.guests.get(k)).map(|g| g.whole.clone()).filter(|w| w.is_object());
        let whole: Option<work::App> = whole.and_then(|w| serde_json::from_value(w).ok());
        let Some(mut large) = self.window(win).map(|w| w.now().clone()) else { return };
        let home = large.apps.get(&i.group).map(|a| a.now().app.clone()).unwrap_or_default();
        let keys: Vec<Key> = if whole.is_some() { all.into_iter().map(|x| x.1).collect() } else { vec![key] };
        let parts: Vec<Part> = keys.iter().filter_map(|k| Some((k, self.guests.get(k)?))).map(|(k, g)| Part { area: g.area, app: g.app.clone(), title: g.title.clone(), icon: g.icon.clone(), key: Some(k.clone()), full: Rect::NOTHING, small: None }).collect();
        let one = |s: &mut Shell, k: &Key| {
            let g = &s.guests[k];
            let (app, area, state) = (g.app.clone(), g.area, g.state.clone());
            let kind = if g.section.is_empty() { g.kind.clone() } else { format!("{}/{}", g.kind, g.section) };
            let (title, icon) = (g.title.clone(), g.icon.clone());
            let mut t = s.make(|m| m.tab(&app, &kind, state));
            (t.area, t.leads) = (area, area);
            if !title.is_empty() {
                (t.title, t.icon) = (title, icon);
            }
            t
        };
        let mut lands = true;
        match whole {
            Some(w) => {
                let mut new = self.make(|m| m.read(&work::Areas::One(w)));
                Self::own_words(&self.words(), new.tabs_mut());
                let Some(g) = new.apps.keys().next().copied() else { return };
                let l = slots(&new, g);
                if l.len() != keys.len() {
                    return;
                }
                for (s, k) in l.into_iter().zip(&keys) {
                    let t = one(self, k);
                    if let Some(i) = new.inner.get_mut(&s) {
                        let panels = std::mem::take(&mut i.now_mut().panels);
                        *i.now_mut() = InnerTab { panels, ..t };
                    }
                }
                if let Some(t) = new.take_app(g, 0) {
                    swap_app(&mut large, i.group, t, None);
                }
            }
            None if home == parts[0].app || self.accepts(&home, &parts[0].app) => {
                let t = one(self, &keys[0]);
                if let Some(i) = large.inner.get_mut(&i.slot) {
                    *i.now_mut() = t;
                }
                large.focus = Some(i.slot);
            }
            // The app around it doesn't take it in, so the page or canvas shows it in full.
            None => lands = false,
        }
        if lands {
            for p in &parts {
                self.told.insert(p.area, p.app.clone());
            }
        }
        let from = 0;
        let ground = if lands { Rect::NOTHING } else { i.main };
        let mut f = Fly { win, host: i.area, group: i.group, from, parts, large: lands.then(|| Box::new(large)), ground, dive: true, pull, want: if pull.is_some() { 0.0 } else { 1.0 }, shown: 0.0, trail: vec![], since: time, hold: vec![] };
        if !lands {
            f.parts[0].full = i.main;
        }
        self.fly = Some(f);
    }

    /// Where everything is at the end of the way, and one step on it. True: something has landed.
    pub(crate) fn fly_on(&mut self, ui: &Ui, area: Rect) -> bool {
        let ctx: &Context = ui.ctx();
        let Some(mut f) = self.fly.take() else { return false };
        let win = f.win;
        if self.window(win).is_none_or(|w| !w.now().tabs().any(|t| t.area == f.host)) {
            // The page is gone, or another workspace is in front.
            self.lands(f, true);
            return true;
        }
        if f.ground == Rect::NOTHING
            && let Some(k) = f.large.as_deref()
        {
            let t = Theme::of(ctx);
            let w = self.window(win).unwrap();
            let plan = Plan { ui, t: &t, apps: &self.apps, desk: &*self.desk, bare: w.bare, popup: w.popup, over: None, touch: self.touch };
            let (groups, inner, _) = plan.work(&mut k.clone(), area);
            for p in &mut f.parts {
                p.full = inner.iter().find(|i| i.area == p.area).map_or(area, |i| i.main);
            }
            let one = f.parts.len() == 1 && inner.iter().filter(|i| i.group == f.group).count() == 1;
            f.ground = match groups.iter().find(|g| g.id == f.group).filter(|_| f.parts.len() > 1 || one && k.apps[&f.group].now().app != "idex") {
                Some(g) if f.parts.len() > 1 => g.inside,
                _ => f.parts[0].full,
            };
        }
        let (time, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.05)));
        if f.pull.is_some() && self.live.get(&win).is_none_or(|l| l.pull.is_none()) {
            f.let_go(time);
        }
        // It waits until its box is there. If that takes too long, it stays where it was.
        let there = f.dive || f.parts.iter().all(|p| p.small.is_some());
        if !there && time - f.since > 3.0 {
            f.want = 1.0;
            f.pull = None;
        } else if !there && f.want < 1.0 {
            ctx.request_repaint();
            self.fly = Some(f);
            return false;
        }
        // With the hand on it, it follows the hand, whatever is set.
        let k = if f.pull.is_none() && metalcore::theme::is_still(ctx) { 1.0 } else { 1.0 - (-dt * if f.pull.is_some() { 34.0 } else { 13.0 }).exp() };
        f.shown += (f.want - f.shown) * k;
        if f.pull.is_none() && (f.want - f.shown).abs() < 0.004 {
            let up = f.want > 0.5;
            f.shown = f.want;
            self.lands(f, up);
            ctx.request_repaint();
            return true;
        }
        if f.pull.is_none() || (f.want - f.shown).abs() > 0.0005 {
            ctx.request_repaint();
        }
        self.fly = Some(f);
        false
    }

    /// At one end: `up`: it has all the room, else it is in its box.
    fn lands(&mut self, f: Fly, up: bool) {
        if !up {
            // The box has the area from now on. Whatever else was there is closed.
            if f.large.is_some() {
                for p in f.parts.iter().filter(|p| p.key.is_some()) {
                    self.told.remove(&p.area);
                }
            }
            return self.changed();
        }
        let Some(large) = f.large else {
            if let Some(k) = f.parts.first().and_then(|p| p.key.clone()) {
                self.apps.say("idex", ToApp::Run(Run { command: "fill".into(), args: Args(json!({ "key": k.2 })), area: Some(k.1) }));
            }
            return;
        };
        if f.dive && let Some(p) = f.parts.first() {
            let key = p.key.as_ref().map_or("", |k| k.2.as_str());
            self.apps.say("idex", ToApp::Event { name: "dived".into(), with: json!({ "area": f.host, "key": key, "into": f.parts.iter().map(|p| p.area).collect::<Vec<_>>() }) });
        }
        for p in &f.parts {
            if let Some(g) = p.key.as_ref().and_then(|k| self.guests.remove(k)) {
                self.apps.forget(g.win);
                if let Some(t) = self.told.get_mut(&p.area) {
                    *t = g.app;
                }
            }
        }
        let n = self.windows.iter().find(|w| w.id == f.win).and_then(|w| w.works.iter().position(|k| k.tabs().any(|t| t.area == f.host)));
        if let (Some(n), Some(w)) = (n, self.window_mut(f.win)) {
            w.works[n] = *large;
        }
        if let Some(l) = self.live.get_mut(&f.win) {
            l.guest = None;
        }
        self.changed();
    }

    /// Dives into a box without a drag, as from its button.
    pub(crate) fn dive_into(&mut self, area: Area, key: &str) {
        let Some((win, ..)) = self.find(area) else { return };
        let Some((geo, time)) = self.live.get(&win).map(|l| (l.geo.clone(), l.time)) else { return };
        let Some(k) = self.guests.iter().find(|(k, g)| k.1 == area && g.here && k.2.rsplit_once('/').is_some_and(|x| x.0 == key)).map(|x| x.0.clone()) else { return };
        self.dive(&geo, k, None, time);
    }

    /// The guests that are on their way, for whoever paints the others.
    pub(crate) fn flies(&self, k: &Key) -> bool {
        self.fly.as_ref().is_some_and(|f| f.has(k))
    }
}

