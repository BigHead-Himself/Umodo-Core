//! Guests: parts of apps in boxes of other apps, such as a folder of Explorer on a canvas of Idex. Each has a small window
//! of its own that nobody sees; its picture is painted where its host has left room for it, larger or smaller as the host
//! shows it.

use crate::layout::Geo;
use crate::shell::Shell;
use egui::{Context, Event, Pos2, Rect, Vec2};
use epaint::Mesh;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use umodo_host::*;

/// The window it is in, the area that shows it, and its name there.
pub type Key = (Win, Area, String);

pub struct Guest {
    pub area: Area,
    pub app: String,
    pub kind: String,
    pub section: String,
    /// The app that shows it.
    pub host: String,
    /// The window that its pictures go by.
    pub win: Win,
    pub rect: Rect,
    pub clip: Rect,
    pub scale: f32,
    /// It lies on all of a canvas: where that looks.
    pub eye: Option<[f64; 3]>,
    /// The host has shown it in the last picture.
    pub here: bool,
    /// The names of those beside it that it follows.
    pub(crate) follows: Vec<String>,
    /// It has gone just now.
    left: bool,
    still: bool,
    /// Among all guests of the window, the later one is on top.
    pub(crate) order: usize,
    /// Before which of its host's meshes it is painted.
    at: usize,
    pub(crate) state: Value,
    /// The kind and the state that its host said last.
    told: (String, Value),
    /// What its tab says, once it has one.
    pub(crate) title: String,
    pub(crate) icon: String,
    /// The app area that it is part of, as it is written down, and whether it is only there for now.
    pub(crate) whole: Value,
    faint: bool,
    /// Its host knows that somebody has written in it.
    typed: bool,
    /// It is asked for its state then.
    save: Option<f64>,
    /// When it was last seen.
    seen: f64,
    pub(crate) events: Vec<Event>,
    /// Its last picture, at its place in the window.
    shown: Shown,
    pub(crate) base: Vec<(Rect, Arc<Mesh>)>,
    pub(crate) over: Vec<(Rect, Arc<Mesh>)>,
}

/// Whether two states show the same thing. An app may say where a file is from the folder "your-stuff" on, and its host from
/// the root of the disk.
fn is_same(a: &Value, b: &Value) -> bool {
    let (Some(x), Some(y)) = (a.as_object(), b.as_object()) else { return a == b };
    let same = |k: &str, v: &Value, w: &Value| {
        v == w || k == "path" && v.as_str().zip(w.as_str()).is_some_and(|(v, w)| {
            let (v, w) = (v.replace('\\', "/"), w.replace('\\', "/"));
            let (long, short) = if v.len() > w.len() { (v, w) } else { (w, v) };
            !short.is_empty() && long.strip_suffix(&short).is_some_and(|l| l.is_empty() || l.ends_with('/'))
        })
    };
    x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(k, v, w)))
}

/// Which picture it was, and where.
#[derive(Clone, Copy, Default, PartialEq)]
struct Shown {
    n: u64,
    at: Pos2,
    scale: f32,
    strong: f32,
    clip: Option<Rect>,
}

impl Guest {
    /// From the window to the guest.
    pub fn inside(&self, p: Pos2) -> Pos2 {
        ((p - self.rect.min) / self.scale).to_pos2()
    }
    pub fn outside(&self, r: Rect) -> Rect {
        let to = |p: Pos2| self.rect.min + p.to_vec2() * self.scale;
        if r.is_finite() { Rect::from_min_max(to(r.min), to(r.max)) } else { r }
    }
    /// When it is asked for what it is saved with.
    pub(crate) fn saves(&self) -> Option<f64> {
        self.save
    }
    pub fn has(&self, p: Pos2) -> bool {
        self.here && !self.still && self.rect.intersect(self.clip).contains(p)
    }
    /// It lies on all of a canvas, and is drawn on.
    pub fn is_drawn_on(&self) -> bool {
        self.here && !self.still && self.eye.is_some()
    }
    /// The name that it has where input is handed out: no app is called like that.
    pub fn name(&self) -> String {
        format!("\0{}", self.area)
    }
}

impl Shell {
    /// The guest under the mouse.
    pub(crate) fn guest_at(&self, win: Win, host: &str, p: Pos2) -> Option<Key> {
        // Not under what the host has popped up.
        if self.apps.running.get(host).and_then(|r| r.pictures.get(&win)).is_some_and(|x| x.over_at.iter().any(|o| o.contains(p))) {
            return None;
        }
        self.guests.iter().filter(|(k, g)| k.0 == win && g.host == host && g.has(p)).max_by_key(|(_, g)| (g.eye.is_some(), g.order)).map(|(k, _)| k.clone())
    }

    /// The guest that has the keyboard.
    pub fn guest(&self, win: Win) -> Option<&Guest> {
        self.live.get(&win)?.guest.as_ref().and_then(|k| self.guests.get(k)).filter(|g| g.here)
    }

    pub(crate) fn guest_of(&self, area: Area) -> Option<(&Key, &Guest)> {
        self.guests.iter().find(|(_, g)| g.area == area)
    }

    /// What the hosts have shown in this window, and pictures of it.
    pub(crate) fn guests(&mut self, ctx: &Context, geo: &Geo, frame: &Frame) -> Vec<(String, FromApp)> {
        let win = geo.win;
        let time = frame.time;
        let mut said = vec![];
        let mut all: Vec<(String, Embed)> = vec![];
        for (name, r) in &self.apps.running {
            if let Some(p) = r.pictures.get(&win) {
                all.extend(p.embeds.iter().map(|e| (name.clone(), e.clone())));
            }
        }
        for (k, g) in self.guests.iter_mut().filter(|(k, _)| k.0 == win) {
            let here = all.iter().any(|(_, e)| e.area == k.1 && e.key == k.2);
            g.left = g.here && !here;
            if g.here && !here {
                // What it shows is remembered before it goes.
                g.save = Some(time);
            }
            g.here = here;
        }
        for (order, (host, e)) in all.into_iter().enumerate() {
            if e.scale <= 0.0 || !e.rect.is_positive() || !self.apps.known.contains_key(&e.app) {
                continue;
            }
            let k = (win, e.area, e.key.clone());
            let same = self.guests.get(&k).is_some_and(|g| g.app == e.app && g.section == e.section);
            if !same {
                if let Some(old) = self.guests.remove(&k) {
                    self.leave(&old);
                }
                // It has another name now, because it was kept: it is still the same one.
                let same = self.guests.iter().find(|(o, g)| o.0 == win && o.1 == e.area && g.left && g.app == e.app && g.kind == e.kind && g.section == e.section).map(|x| x.0.clone());
                if let Some(mut g) = same.and_then(|o| self.guests.remove(&o)) {
                    (g.left, g.save, g.state, g.told) = (false, None, e.state.clone(), (e.kind.clone(), e.state.clone()));
                    self.guests.insert(k.clone(), g);
                }
            }
            if !self.guests.contains_key(&k) {
                // What has jumped into it goes on in it. Anything else is opened.
                let from = self.fly.as_mut().and_then(|f| f.adopts(&k, &e));
                let new = from.is_none();
                let (area, title, icon) = from.unwrap_or_else(|| {
                    self.next_area += 1;
                    (self.next_area, String::new(), String::new())
                });
                self.next_guest += 1;
                let g = Guest {
                    follows: vec![], left: false, title, icon, whole: serde_json::Value::Null, faint: e.faint, typed: false,
                    area, app: e.app.clone(), kind: e.kind.clone(), section: e.section.clone(), host: host.clone(), win: self.next_guest, rect: e.rect, clip: e.clip, scale: e.scale, eye: e.eye, here: true, still: e.still, order, at: e.at,
                    state: e.state.clone(), told: (e.kind.clone(), e.state.clone()), save: None, seen: time, events: vec![], shown: Default::default(), base: vec![], over: vec![],
                };
                if new {
                    self.apps.say(&e.app, ToApp::Open(Opened { area: g.area, kind: e.kind.clone(), state: e.state.clone() }));
                }
                self.guests.insert(k.clone(), g);
            }
            let g = self.guests.get_mut(&k).unwrap();
            (g.rect, g.clip, g.scale, g.here, g.still, g.order, g.at, g.seen) = (e.rect, e.clip, e.scale, true, e.still, order, e.at, time);
            (g.faint, g.whole, g.eye, g.follows) = (e.faint, e.whole.clone(), e.eye, e.follows.clone());
            if let Some((r, c, s)) = self.fly.as_mut().and_then(|f| f.place(&k, e.rect, e.clip, e.scale)) {
                (g.rect, g.clip, g.scale) = (r, c, s);
            }
            if (&g.told.0, &g.told.1) == (&e.kind, &e.state) {
                continue;
            }
            if g.kind == e.kind && is_same(&g.state, &e.state) {
                // It is what the area itself has said.
                g.told = (e.kind, e.state);
            } else if g.kind != e.kind || g.save.is_none() {
                // The host shows something else in it: another folder, or what undo brought back.
                g.told = (e.kind.clone(), e.state.clone());
                (g.kind, g.state) = g.told.clone();
                let open = ToApp::Open(Opened { area: g.area, kind: e.kind, state: e.state });
                let app = g.app.clone();
                self.apps.say(&app, open);
            }
        }
        // What isn't shown any more goes after a while.
        let gone: Vec<Key> = self.guests.iter().filter(|(k, g)| k.0 == win && !g.here && time - g.seen > 20.0).map(|(k, _)| k.clone()).collect();
        for k in gone {
            if let Some(g) = self.guests.remove(&k) {
                self.leave(&g);
            }
        }
        let keys: Vec<Key> = self.guests.keys().filter(|k| k.0 == win).cloned().collect();
        let has = self.live.get(&win).and_then(|l| l.guest.clone());
        for k in keys {
            let g = self.guests.get_mut(&k).unwrap();
            if g.save.is_some_and(|t| time >= t) {
                g.save = None;
                let (app, area) = (g.app.clone(), g.area);
                self.apps.say(&app, ToApp::Save(area));
            }
            let g = self.guests.get_mut(&k).unwrap();
            let seen = g.rect.intersect(g.clip);
            if !g.here || !seen.is_positive() {
                g.events.clear();
                continue;
            }
            // Letters are made anew for steps of its scale only, so that zooming stays quick.
            let sharp = 2f32.powf((g.scale.max(0.05).log2() * 3.0).round() / 3.0);
            let size = (g.rect.size() / g.scale).round();
            let known = &self.apps.known[&g.app].manifest;
            let bare = g.eye.is_some() || known.area(&g.kind).is_some_and(|a| a.bare);
            let whole = Rect::from_min_size(Pos2::ZERO, size);
            let (part, rect, alone) = if g.section.is_empty() {
                (Part::Main, if bare { whole } else { whole.shrink2(egui::vec2(6.0, 4.0)) }, false)
            } else {
                (Part::Section(g.section.clone()), whole.shrink2(egui::vec2(6.0, 4.0)), !known.section(&g.section).is_some_and(|s| s.fills))
            };
            let clip = Rect::from_min_max(g.inside(seen.min), g.inside(seen.max)).intersect(whole);
            let inside = has.as_ref() == Some(&k) && frame.focused;
            let place = Place { area: g.area, since: g.area, kind: g.kind.clone(), part, rect, clip, focus: inside, room: [0.0; 2], alone, flat: false, eye: g.eye, still: g.still };
            let one = Frame { window: g.win, size, ppp: frame.ppp * sharp, focused: inside, ..frame.clone() };
            let (app, events) = (g.app.clone(), std::mem::take(&mut g.events));
            said.extend(self.apps.draw(ctx, &one, BTreeMap::from([(app.clone(), (vec![place], events))])));
            // Its picture, at its place.
            let g = self.guests.get_mut(&k).unwrap();
            let Some(p) = self.apps.running.get(&app).and_then(|r| r.pictures.get(&g.win)) else { continue };
            let strong = if !g.faint { 1.0 } else { 0.72 + 0.28 * self.fly.as_ref().filter(|f| f.has(&k)).map_or(0.0, |f| f.strong()) };
            let now = Shown { n: p.n, at: g.rect.min, scale: g.scale, strong, clip: Some(seen) };
            if g.shown != now {
                g.shown = now;
                let moved = |l: &[(Rect, Arc<Mesh>)], cut: Rect| -> Vec<(Rect, Arc<Mesh>)> {
                    l.iter()
                        .filter_map(|(c, m)| {
                            let c = g.outside(*c).intersect(cut);
                            if !c.is_positive() {
                                return None;
                            }
                            let mut m = (**m).clone();
                            m.vertices.iter_mut().for_each(|v| v.pos = g.rect.min + v.pos.to_vec2() * g.scale);
                            if strong < 1.0 {
                                m.vertices.iter_mut().for_each(|v| v.color = v.color.gamma_multiply(strong));
                            }
                            Some((c, Arc::new(m)))
                        })
                        .collect()
                };
                (g.base, g.over) = (moved(&p.base, seen), moved(&p.over, geo.all.0));
            }
        }
        said
    }

    fn leave(&mut self, g: &Guest) {
        self.no_links(g.area);
        if self.apps.running.contains_key(&g.app) {
            self.apps.say(&g.app, ToApp::Close(g.area));
        }
        self.apps.forget(g.win);
    }

    /// The guests of a window or an area that is closed.
    pub(crate) fn no_guests(&mut self, of: impl Fn(&Key) -> bool) {
        let gone: Vec<Key> = self.guests.keys().filter(|k| of(k)).cloned().collect();
        for k in gone {
            if let Some(g) = self.guests.remove(&k) {
                self.leave(&g);
            }
        }
    }

    /// Something in it has changed: soon it says what, and its host writes it down.
    pub(crate) fn guest_changed(&mut self, area: Area) -> bool {
        let Some(k) = self.guest_of(area).map(|g| g.0.clone()) else { return false };
        let time = self.live.get(&k.0).map_or(0.0, |l| l.time);
        self.guests.get_mut(&k).unwrap().save.get_or_insert(time + 0.4);
        true
    }

    /// What it is saved with goes to its host, which has it in its file.
    pub(crate) fn guest_is(&mut self, area: Area, app: Option<&str>, kind: Option<String>, state: Value) -> bool {
        let Some(k) = self.guest_of(area).map(|g| g.0.clone()) else { return false };
        let g = self.guests.get_mut(&k).unwrap();
        if app.is_none() && kind.is_none() && g.state == state {
            return true;
        }
        if app.is_none() {
            g.state = state.clone();
            if let Some(k) = &kind {
                g.kind = k.clone();
            }
        }
        let with = json!({ "area": k.1, "key": k.2, "app": app.unwrap_or(&g.app), "kind": kind.as_deref().unwrap_or(&g.kind), "section": if app.is_none() { g.section.as_str() } else { "" }, "state": state });
        let host = g.host.clone();
        if app.is_none() && kind.is_some() {
            let open = ToApp::Open(Opened { area: g.area, kind: g.kind.clone(), state: g.state.clone() });
            let of = g.app.clone();
            self.apps.say(&of, open);
        }
        self.apps.say(&host, ToApp::Event { name: "embed".into(), with });
        true
    }

    /// Somebody has written in it: its host may want to keep it.
    pub(crate) fn guest_typed(&mut self, k: &Key) {
        let Some(g) = self.guests.get_mut(k).filter(|g| g.faint && !g.typed) else { return };
        g.typed = true;
        let host = g.host.clone();
        self.apps.say(&host, ToApp::Event { name: "typed".into(), with: json!({ "area": k.1, "key": k.2 }) });
    }

    /// What kind of area a guest is now. Empty: there is no such guest.
    pub fn guest_kind(&self, area: Area) -> String {
        self.guest_of(area).map_or(String::new(), |g| g.1.kind.clone())
    }

    /// What its tab would say.
    pub(crate) fn guest_title(&mut self, area: Area, title: &str, icon: &str) {
        let Some(k) = self.guest_of(area).map(|g| g.0.clone()) else { return };
        let g = self.guests.get_mut(&k).unwrap();
        (g.title, g.icon) = (title.into(), icon.into());
    }

    /// The guests that are painted before one of the meshes of their host.
    pub(crate) fn guests_before(&self, win: Win, host: &str, n: usize, last: bool) -> impl Iterator<Item = &Guest> {
        self.guests.iter().filter(move |(k, g)| k.0 == win && g.here && g.host == host && (g.at == n || last && g.at > n) && !self.flies(k)).map(|(_, g)| g)
    }

    /// The texts of guests, for tests.
    pub(crate) fn guest_texts(&self, win: Win) -> Vec<(String, Rect)> {
        let one = |g: &Guest| -> Vec<(String, Rect)> {
            let Some(p) = self.apps.running.get(&g.app).and_then(|r| r.pictures.get(&g.win)) else { return vec![] };
            p.texts.iter().map(|(s, r)| (s.clone(), g.outside(*r))).filter(|(_, r)| r.intersects(g.clip)).collect()
        };
        self.guests.iter().filter(|(k, g)| k.0 == win && g.here).flat_map(|(_, g)| one(g)).collect()
    }
}

/// Where the mouse is sent so that no click comes of a button that is let go.
pub(crate) const FAR: f32 = -9999.0;

/// An event as the guest has it.
pub(crate) fn mapped(g: &Guest, e: &Event) -> Event {
    let mut e = e.clone();
    match &mut e {
        // Far away stays far away: the button has led a hotkey.
        Event::PointerMoved(p) | Event::PointerButton { pos: p, .. } if p.x <= FAR => (),
        Event::PointerMoved(p) | Event::PointerButton { pos: p, .. } | Event::Touch { pos: p, .. } => *p = g.inside(*p),
        Event::MouseWheel { delta, unit: egui::MouseWheelUnit::Point, .. } => *delta = Vec2::new(delta.x / g.scale, delta.y / g.scale),
        _ => (),
    }
    e
}

