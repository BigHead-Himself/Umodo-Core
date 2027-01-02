//! Links between areas: what is chosen in one shows in another that follows it. A kind of area says what can be chosen in it
//! and what it can show (`AreaKind::gives` and `takes`); two with a word in common can be linked. Some follow an area of
//! their own app beside them by themselves. Where areas of all apps lie side by side, nothing is linked until somebody does
//! it: with the spiral in the corner of an area, in the menu of its tab, or when it is offered, as an area is added.

use crate::layout::{BAR, CELL, GAP, Geo, InnerGeo};
use crate::model::InnerTab;
use crate::shell::{Carry, Shell};
use crate::view::{ico, id};
use egui::{Color32, LayerId, Order, Painter, Pos2, Rect, Stroke, Ui, pos2};
use metalcore::widgets::pop;
use metalcore::{Theme, icons};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use tmec::Id;
use umodo_host::*;

/// What is known of links while Umodo runs. What is linked stands in the tabs themselves ([`InnerTab::link`]).
#[derive(Default)]
pub struct Links {
    /// What is chosen in areas.
    chosen: BTreeMap<Area, Vec<Chosen>>,
    /// Parts of apps in boxes in which something was chosen, the last one first.
    guests: Vec<Area>,
    /// What areas that can follow others were told last.
    pub(crate) told: BTreeMap<Area, Follow>,
    /// The areas, the one used last first.
    trail: Vec<Area>,
    /// The pairs that somebody was asked about: what follows, and what it would follow.
    asked: BTreeSet<(Area, Area)>,
    /// Something else is chosen since the last picture.
    pub(crate) news: bool,
}

/// An area that can be linked.
struct End<'a> {
    tab: &'a InnerTab,
    kind: &'a AreaKind,
    /// The window, the workspace, the app area, and which of the app tabs there.
    at: (Win, usize, Id, usize),
    /// Its place there, which it can share with other tabs.
    slot: Id,
    /// Areas of all apps lie side by side there.
    any: bool,
}

impl End<'_> {
    /// Whether it can follow the other one. A section alone is about an area of its own kind.
    fn fits(&self, to: &End) -> bool {
        let (a, b) = (self.tab, to.tab);
        a.area != b.area && b.part.is_empty() && if a.part.is_empty() { self.kind.takes.iter().any(|w| to.kind.gives.contains(w)) } else { (&a.app, &a.kind) == (&b.app, &b.kind) }
    }
    fn is_cut(&self) -> bool {
        self.tab.link.as_deref() == Some("")
    }
}

/// An area that another one can be linked with, for menus.
pub struct Partner {
    pub area: Area,
    pub icon: String,
    pub title: String,
    /// They are linked: this is the one of the two that follows.
    pub linked: Option<Area>,
}

/// A word that isn't used yet: "contents", "contents 2"…
fn free(word: &str, used: &BTreeSet<String>) -> String {
    std::iter::once(word.to_string()).chain((2..).map(|n| format!("{word} {n}"))).find(|w| !used.contains(w)).unwrap()
}

impl Shell {
    fn ends(&self) -> Vec<End<'_>> {
        let mut l = vec![];
        for w in &self.windows {
            for (n, k) in w.works.iter().enumerate() {
                for (g, t, slot, tab) in k.placed() {
                    let kind = self.apps.known.get(&tab.app).and_then(|x| x.manifest.area(&tab.kind)).filter(|a| a.links() || !tab.part.is_empty());
                    let Some(kind) = kind else { continue };
                    let host = k.apps.get(&g).and_then(|a| a.tabs.get(t)).and_then(|a| self.apps.known.get(&a.app));
                    l.push(End { tab, kind, at: (w.id, n, g, t), slot, any: host.is_some_and(|h| h.manifest.accepts == Accepts::Any) });
                }
            }
        }
        l
    }

    /// How long ago an area was used, as its place among all.
    fn age(&self, a: Area) -> usize {
        self.links.trail.iter().position(|x| *x == a).unwrap_or(usize::MAX)
    }

    /// The areas that one follows, the one used last first.
    fn leaders<'a, 'b>(&self, of: &End, all: &'b [End<'a>]) -> Vec<&'b End<'a>> {
        if !of.tab.part.is_empty() {
            return all.iter().filter(|x| x.tab.area == of.tab.leads && x.tab.area != of.tab.area).collect();
        }
        if of.is_cut() {
            return vec![];
        }
        let mut l: Vec<&End> = all.iter().filter(|x| of.tab.link.is_some() && x.tab.link == of.tab.link && of.fits(x)).collect();
        // A link whose other end has gone is none.
        if l.is_empty() && of.kind.follows && !of.any {
            l = all.iter().filter(|x| x.at == of.at && x.tab.app == of.tab.app && !x.is_cut() && of.fits(x)).collect();
        }
        l.sort_by_key(|x| self.age(x.tab.area));
        l
    }

    /// Tells the areas that can follow others what they follow, and what is chosen there.
    pub(crate) fn tell_links(&mut self) {
        self.links.news = false;
        let now = self.window(self.front).and_then(|w| w.now().focus.and_then(|s| w.now().inner.get(&s))).map(|i| i.now().area);
        if let Some(a) = now.filter(|a| self.links.trail.first() != Some(a)) {
            self.links.trail.retain(|x| *x != a);
            self.links.trail.insert(0, a);
            self.links.trail.truncate(300);
        }
        let all = self.ends();
        let mut say = vec![];
        for e in all.iter().filter(|e| e.tab.part.is_empty() && !e.kind.takes.is_empty() && self.told.contains_key(&e.tab.area)) {
            let what = match self.leaders(e, &all).first() {
                Some(x) => Follow::Area { area: x.tab.area, app: x.tab.app.clone(), what: self.links.chosen.get(&x.tab.area).cloned().unwrap_or_default() },
                None if e.kind.follows && !e.any && !e.is_cut() => Follow::Last,
                None => Follow::Nothing,
            };
            if self.links.told.get(&e.tab.area) != Some(&what) {
                say.push((e.tab.area, e.tab.app.clone(), what));
            }
        }
        for (k, g) in self.guests.iter().filter(|(_, g)| g.here && (!g.follows.is_empty() || self.links.told.contains_key(&g.area))) {
            let all = g.follows.iter().filter_map(|n| self.guests.get(&(k.0, k.1, n.clone())));
            let what = match all.min_by_key(|x| self.links.guests.iter().position(|a| *a == x.area).unwrap_or(usize::MAX)) {
                Some(x) => Follow::Area { area: x.area, app: x.app.clone(), what: self.links.chosen.get(&x.area).cloned().unwrap_or_default() },
                None => Follow::Nothing,
            };
            if self.links.told.get(&g.area) != Some(&what) {
                say.push((g.area, g.app.clone(), what));
            }
        }
        for (area, app, what) in say {
            self.apps.say(&app, ToApp::Follow { area, what: what.clone() });
            self.apps.anew(&app);
            self.links.told.insert(area, what);
        }
    }

    /// Something else is chosen in an area.
    pub(crate) fn chosen(&mut self, area: Area, what: Vec<Chosen>) {
        // Parts of apps in boxes are only followed by others that are wired to them.
        let guest = self.guest_of(area).is_some();
        if (guest || self.told.contains_key(&area)) && self.links.chosen.get(&area) != Some(&what) {
            if guest {
                self.links.guests.retain(|a| *a != area);
                self.links.guests.insert(0, area);
            }
            self.links.chosen.insert(area, what);
            self.links.news = true;
        }
    }

    /// The area is closed.
    pub(crate) fn no_links(&mut self, area: Area) {
        self.links.chosen.remove(&area);
        self.links.told.remove(&area);
        self.links.trail.retain(|a| *a != area);
        self.links.guests.retain(|a| *a != area);
        self.links.asked.retain(|p| p.0 != area && p.1 != area);
        self.settled(|p| p.0 == area || p.1 == area);
    }

    /// The pairs of areas in a window that are linked: first the one that follows.
    pub fn net(&self, geo: &Geo) -> Vec<(Area, Area)> {
        let seen = |a: Area| geo.inner.iter().any(|i| i.area == a && i.links);
        if geo.inner.iter().filter(|i| i.links).count() < 2 {
            return vec![];
        }
        let all = self.ends();
        all.iter().filter(|e| seen(e.tab.area)).flat_map(|e| self.leaders(e, &all).into_iter().map(|x| (e.tab.area, x.tab.area))).filter(|p| seen(p.1)).collect()
    }

    /// The areas that one can be linked with: those in the same workspace, and those that it is linked with already.
    pub fn partners(&self, area: Area) -> Vec<Partner> {
        let all = self.ends();
        let Some(me) = all.iter().find(|e| e.tab.area == area) else { return vec![] };
        let led = |a: &End, b: &End| self.leaders(a, &all).iter().any(|x| x.tab.area == b.tab.area).then_some(a.tab.area);
        let fit = all.iter().filter(|x| me.fits(x) || x.fits(me)).map(|x| (x, led(me, x).or_else(|| led(x, me))));
        fit.filter(|(x, on)| on.is_some() || (x.at.0, x.at.1) == (me.at.0, me.at.1)).map(|(x, linked)| Partner { area: x.tab.area, icon: x.tab.icon.clone(), title: self.called(x, Some(me), &all), linked }).collect()
    }

    /// What a question or a menu calls an area: "Contents", and more where that says too little.
    fn called(&self, of: &End, beside: Option<&End>, all: &[End]) -> String {
        let (s, tab) = (if of.tab.part.is_empty() { of.kind.title.clone() } else { of.tab.title.clone() }, of.tab);
        let like = |x: &&End| x.at == of.at && (&x.tab.app, &x.tab.kind, &x.tab.part) == (&tab.app, &tab.kind, &tab.part);
        if all.iter().filter(like).count() > 1 && tab.title != s {
            return format!("{s} \"{}\"", tab.title);
        }
        let app = self.apps.known.get(&tab.app).map(|k| k.manifest.title.clone()).unwrap_or_default();
        if beside.is_none_or(|b| b.tab.app != tab.app) && app != s { format!("{s} in {app}") } else { s }
    }

    /// An area was added. Where nothing is linked by itself, those beside it that fit are offered: what the new one could
    /// show, and what could show what is chosen in it. Once for each pair.
    pub(crate) fn offer(&mut self, new: Area) {
        let all = self.ends();
        let Some(me) = all.iter().find(|e| e.tab.area == new).filter(|e| e.any && e.tab.part.is_empty()) else { return };
        let beside: Vec<&End> = all.iter().filter(|x| x.at == me.at && x.slot != me.slot && x.tab.part.is_empty()).collect();
        let alone = |x: &End| self.leaders(x, &all).is_empty();
        let mut pairs: Vec<(&End, &End)> = vec![];
        // An area that was opened to show something has what it shows.
        if alone(me) && (me.tab.state.is_null() || me.tab.state == json!({})) {
            pairs.extend(beside.iter().filter(|x| me.fits(x)).min_by_key(|x| self.age(x.tab.area)).map(|x| (me, *x)));
        }
        pairs.extend(beside.iter().filter(|x| x.fits(me) && alone(x)).map(|x| (*x, me)));
        let asks: Vec<(String, (Area, Area), Value)> = pairs.into_iter().take(3).map(|(a, b)| {
            let text = format!("Link {} to {}?", self.called(a, Some(a), &all), self.called(b, Some(a), &all));
            (text, (a.tab.since, b.tab.since), json!({ "area": a.tab.area, "to": b.tab.area }))
        }).collect();
        for (text, pair, args) in asks {
            if self.links.asked.insert(pair) {
                let button = |s: &str, command: &str, args: Value| (s.to_string(), "umodo".to_string(), command.to_string(), Args(args));
                self.ask("spline", text, vec![button("Link", "link-area", args), button("Not now", "", Value::Null)]);
            }
        }
    }

    /// What an area is called by one that is to be linked with it.
    pub fn name_for(&self, area: Area, by: Area) -> String {
        let all = self.ends();
        let one = |a: Area| all.iter().find(|e| e.tab.area == a);
        one(area).map_or(String::new(), |e| self.called(e, one(by), &all))
    }

    /// Whether one of two areas can follow the other.
    pub fn fit(&self, a: Area, b: Area) -> bool {
        let all = self.ends();
        let one = |a: Area| all.iter().find(|e| e.tab.area == a);
        one(a).zip(one(b)).is_some_and(|(a, b)| a.fits(b) || b.fits(a))
    }

    /// Links two areas: the one that can show what is chosen in the other follows it. Without `to`, it is the one beside it
    /// that was used last.
    pub fn connect(&mut self, area: Area, to: Option<Area>) {
        let found = {
            let all = self.ends();
            let Some(me) = all.iter().find(|e| e.tab.area == area) else { return };
            let fit = all.iter().filter(|x| to.map_or(x.at == me.at, |t| x.tab.area == t) && (me.fits(x) || x.fits(me)));
            fit.min_by_key(|x| (!me.fits(x), self.age(x.tab.area))).map(|x| {
                let (a, b) = if me.fits(x) { (me, x) } else { (x, me) };
                let used = all.iter().filter_map(|e| e.tab.link.clone()).collect();
                (a.tab.area, b.tab.area, b.tab.link.clone().filter(|w| !w.is_empty()).unwrap_or_else(|| free(&b.tab.kind, &used)))
            })
        };
        let Some((a, b, word)) = found else { return self.toast("unlink", "There is nothing beside it that it could be linked to", None) };
        self.note_of(a);
        for x in [a, b] {
            if let Some(t) = self.tab_mut(x) {
                t.link = Some(word.clone());
            }
        }
        self.settled(|p| *p == (a, b));
        self.changed();
    }

    /// Takes all links of an area away. What followed others stays as it is, whatever is chosen there.
    pub fn disconnect(&mut self, area: Area) {
        self.note_of(area);
        if let Some(t) = self.tab_mut(area) {
            t.link = Some(String::new());
            self.changed();
        }
    }

    /// Takes two areas apart that are linked. What follows several goes on with the others.
    pub fn part(&mut self, a: Area, b: Area) {
        let cut = {
            let all = self.ends();
            let led = |x: Area| all.iter().find(|e| e.tab.area == x).map(|e| self.leaders(e, &all).iter().map(|l| l.tab.area).collect::<Vec<_>>()).unwrap_or_default();
            let (from, to) = if led(a).contains(&b) { (a, b) } else { (b, a) };
            let also = all.iter().any(|e| e.tab.area != from && led(e.tab.area).contains(&to));
            if led(from).len() > 1 && !also { to } else { from }
        };
        self.disconnect(cut);
    }

    /// Questions that have been answered in another way.
    pub(crate) fn settled(&mut self, which: impl Fn(&(Area, Area)) -> bool) {
        let pair = |a: &Args| Some((a.0.get("area")?.as_u64()?, a.0.get("to")?.as_u64()?));
        self.toasts.retain(|t| !t.buttons.iter().any(|b| b.2 == "link-area" && pair(&b.3).is_some_and(|p| which(&p))));
    }

    /// Links can be taken back like other changes of areas.
    fn note_of(&mut self, area: Area) {
        if let Some((w, k, _, _)) = self.find(area) {
            self.window_mut(w).unwrap().works[k].note();
        }
    }

    /// What was read from a file gets words of its own where others have the same ones: of something that is opened twice,
    /// each half keeps to itself.
    pub(crate) fn own_words<'a>(used: &BTreeSet<String>, tabs: impl Iterator<Item = &'a mut InnerTab>) {
        let (mut used, mut now) = (used.clone(), BTreeMap::new());
        for l in tabs.filter_map(|t| t.link.as_mut()).filter(|l| !l.is_empty()) {
            let new = now.entry(l.clone()).or_insert_with(|| {
                let w = free(l, &used);
                used.insert(w.clone());
                w
            });
            *l = new.clone();
        }
    }

    /// The words of all links that there are.
    pub(crate) fn words(&self) -> BTreeSet<String> {
        self.windows.iter().flat_map(|w| &w.works).flat_map(|k| k.tabs()).filter_map(|t| t.link.clone()).filter(|l| !l.is_empty()).collect()
    }
}

// ----- how it looks ------------------------------------------------------------------------------------------

/// The middle of an area's spiral. One that has none for lack of room gets one left of the eye while it is needed.
fn spot(i: &InnerGeo) -> Pos2 {
    let n = if i.spiral { i.icons()[1] as f32 - 0.5 } else { 1.5 };
    let app = if i.corner[1] { i.outer[1] as f32 * CELL.x + 2.0 * GAP } else { 0.0 };
    pos2(i.rect.max.x - GAP - app - n * CELL.x, i.rect.min.y + BAR / 2.0)
}

/// A spiral where there is none at other times.
fn stand_in(p: &Painter, t: &Theme, i: &InnerGeo, c: Color32) {
    if !i.spiral {
        p.circle_filled(spot(i), RING, t.c.raised_2);
        icons::paint(p, spot(i), "spline", 14.0, c);
    }
}

/// The ring around a spiral.
const RING: f32 = 12.0;

/// Straight lines from an area to those that it is linked with, and a thin ring around the spirals of others that fit.
fn lines(s: &Shell, p: &Painter, t: &Theme, geo: &Geo, g: &InnerGeo, net: &[(Area, Area)]) {
    let c = t.c.inner;
    for o in geo.inner.iter().filter(|o| o.area != g.area && o.links) {
        let linked = net.iter().any(|x| *x == (g.area, o.area) || *x == (o.area, g.area));
        if !linked && !s.fit(g.area, o.area) {
            continue;
        }
        stand_in(p, t, o, c);
        if linked {
            line(p, spot(g), spot(o), RING, c);
        }
        p.circle_stroke(spot(o), RING, Stroke::new(if linked { 2.5 } else { 1.2 }, c));
    }
}

/// From the edge of one ring to that of another, or to a point.
fn line(p: &Painter, a: Pos2, b: Pos2, end: f32, c: Color32) {
    let way = b - a;
    if way.length() > RING + end {
        let d = way.normalized();
        p.line_segment([a + d * RING, b - d * end], Stroke::new(2.5, c));
    }
}

fn over(ui: &Ui) -> Painter {
    ui.ctx().layer_painter(LayerId::new(Order::Middle, id("wires")))
}

/// The spiral of an area. `net`: what is linked in this window.
pub fn spiral(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, g: &InnerGeo, at: Rect, net: &[(Area, Area)]) {
    let (win, area, c) = (geo.win, g.area, t.c.inner);
    let with: Vec<Area> = net.iter().filter_map(|p| if p.0 == area { Some(p.1) } else { (p.1 == area).then_some(p.0) }).collect();
    // Those that are linked with the area under the mouse shine.
    let mouse = ui.input(|i| i.pointer.latest_pos());
    if mouse.and_then(|m| geo.inner.iter().find(|i| i.rect.contains(m))).is_some_and(|u| with.contains(&u.area)) {
        ui.painter().circle_filled(at.center(), RING, c.gamma_multiply(0.35));
    }
    let all = if with.is_empty() { vec![] } else { s.partners(area) };
    let names: Vec<&str> = all.iter().filter(|p| p.linked.is_some()).map(|p| p.title.as_str()).collect();
    let tip = if names.is_empty() { "**Links**. It isn't linked. Drag this onto another area: what is chosen in one of them shows in the other then".to_string() } else { format!("**Links**. Linked with {}. Ctrl+click takes its links away", names.join(" and ")) };
    let r = ico(ui, at, id(("ipkw", win, g.slot)), "spline", c, !with.is_empty(), &tip);
    let r = r.interact(egui::Sense::click_and_drag());
    if r.hovered() && s.carry.is_none() {
        lines(s, &over(ui), t, geo, g, net);
    }
    if r.drag_started() {
        s.later(move |s| s.carry = Some(Carry::Link { win, area }));
    } else if r.clicked() && ui.input(|i| i.modifiers.command) {
        s.later(move |s| s.disconnect(area));
    } else {
        pop::menu(&r, |ui| crate::menus::links(s, ui, area));
    }
}

/// While a link is dragged: a line to the mouse, and the areas that it can go to.
pub fn dragged(s: &Shell, ui: &Ui, t: &Theme, geo: &Geo, area: Area, at: Pos2) {
    let Some(g) = geo.inner.iter().find(|i| i.area == area) else { return };
    let p = over(ui);
    lines(s, &p, t, geo, g, &[]);
    stand_in(&p, t, g, t.c.inner);
    p.circle_stroke(spot(g), RING, Stroke::new(2.5, t.c.inner));
    line(&p, spot(g), at, 0.0, t.c.inner);
    p.circle_filled(at, 4.0, t.c.inner);
}
