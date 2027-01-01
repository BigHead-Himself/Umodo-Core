//! While somebody works in a part of an app that lies in an area of another one, the sections of its panels are in the panels of
//! that area, after the own ones. They go again when the work there ends.

use crate::guests::{Guest, Key};
use crate::layout::Geo;
use crate::model::*;
use crate::shell::Shell;
use egui::Context;
use tmec::Id;
use umodo_host::*;

/// Whose sections an area has in its panels besides its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Lent {
    pub app: String,
    pub kind: String,
    pub area: Area,
    /// Panels that were closed, as they were. They show only what is lent now.
    shut: Vec<(Edge, Side)>,
}

/// What a section is called in the panels of another app's area.
pub fn named(app: &str, name: &str) -> String {
    format!("{app}:{name}")
}

/// The app that lends a section, and its name there. None: it is the area's own.
pub fn from(name: &str) -> Option<(&str, &str)> {
    name.split_once(':')
}

/// Whether something in a division is lent.
pub fn is_in(d: &Div) -> bool {
    d.sections.iter().any(|s| from(&s.name).is_some())
}

/// The names of the sections in a panel.
fn names(s: &Side) -> Vec<&str> {
    let mut all: Vec<&str> = s.divisions.iter().flat_map(|d| &d.sections).map(|s| s.name.as_str()).collect();
    all.sort_unstable();
    all
}

/// Of the panels, only what is lent, or only what isn't.
fn part(p: &Panels, lent: bool) -> Panels {
    let mut out = p.clone();
    for side in &mut out.0 {
        side.divisions.iter_mut().for_each(|d| d.sections.retain(|s| from(&s.name).is_some() == lent));
        side.divisions.retain(|d| !d.sections.is_empty());
    }
    out
}

impl Lent {
    /// The panels of an area as they are without what is lent to it.
    fn without(&self, p: &Panels) -> Panels {
        let mut out = part(p, false);
        for (e, was) in &self.shut {
            // It may have changed places with the one across from it.
            let at = [*e].into_iter().chain(Edge::ALL).find(|e| names(out.side(*e)) == names(was));
            if let Some(at) = at {
                *out.side_mut(at) = was.clone();
                continue;
            }
            // Something has been put into it meanwhile, or taken out.
            let side = out.side_mut(*e);
            (side.open, side.usual, side.away) = (was.open, was.usual, was.away);
            for s in was.divisions.iter().flat_map(|d| &d.sections).filter(|s| s.state != State::Hidden) {
                for d in side.divisions.iter_mut().filter(|d| d.sections.iter().any(|x| x.name == s.name && x.state == State::Hidden)) {
                    d.set(&s.name, s.state);
                }
            }
        }
        out
    }
}

impl InnerTab {
    /// Its panels as they are written down: without what is only lent.
    pub fn own(&self) -> Panels {
        self.lent.as_ref().map_or_else(|| self.panels.clone(), |l| l.without(&self.panels))
    }

    /// What is lent goes back. Returns whose it was, and how it lay here.
    fn give_back(&mut self) -> Option<(String, Panels)> {
        let l = self.lent.take()?;
        let p = part(&self.panels, true);
        self.panels = l.without(&self.panels);
        Some((format!("{}/{}", l.app, l.kind), p))
    }

    /// Takes the sections of another area into its panels.
    fn borrow(&mut self, from: &Panels, app: String, kind: String, area: Area) {
        let mut shut = vec![];
        for e in Edge::ALL {
            let new = from.side(e);
            if new.divisions.is_empty() {
                continue;
            }
            let side = self.panels.side_mut(e);
            if !side.is_open() {
                // It opens for this, and not for what it has itself.
                shut.push((e, side.clone()));
                side.divisions.iter_mut().filter(|d| !d.stays).flat_map(|d| &mut d.sections).for_each(|s| s.state = State::Hidden);
                (side.open, side.usual, side.away) = (new.open, true, false);
            }
            side.divisions.extend(new.divisions.iter().cloned());
        }
        self.lent = Some(Lent { app, kind, area, shut });
    }
}

/// Who has the keyboard in a window.
pub(crate) struct Keeps {
    pub app: String,
    pub kind: String,
    pub area: Area,
    /// The window that its pictures go by.
    pub win: Win,
    /// What it is called where input is handed out.
    pub name: String,
}

impl Shell {
    /// Whoever works in an area, if that is a part of another app that lies there.
    fn works_in(&self, win: Win, area: Area) -> Option<&Guest> {
        self.guests.iter().find(|(k, g)| k.0 == win && k.1 == area && g.is_drawn_on()).map(|x| x.1)
    }

    /// The areas whose panels don't have what they should, and who lends it: the app, the kind of area and its number.
    fn to_lend(&self, win: Win) -> Vec<(Id, Option<(String, String, Area)>)> {
        let Some(w) = self.window(win) else { return vec![] };
        let one = |(s, i): (&Id, &Inner)| {
            let t = i.now();
            let who = self.works_in(win, t.area).map(|g| (g.app.clone(), g.kind.clone(), g.area));
            let has = t.lent.as_ref().map(|l| (l.app.clone(), l.kind.clone(), l.area));
            (who != has).then_some((*s, who))
        };
        w.now().inner.iter().filter_map(one).collect()
    }

    /// Whether the next picture of a window has other sections in its panels, because somebody begins or ends to work in a part
    /// of an app there.
    pub(crate) fn lends_anew(&self, win: Win) -> bool {
        !self.to_lend(win).is_empty()
    }

    /// Puts the sections of whoever works in an area into its panels, and takes those of others out again. Nothing of this is
    /// written down.
    pub(crate) fn lend(&mut self, win: Win) {
        for (slot, who) in self.to_lend(win) {
            let was = self.work(win).and_then(|k| k.inner.get_mut(&slot)).and_then(|i| i.now_mut().give_back());
            self.lending.extend(was);
            let Some((app, kind, area)) = who else { continue };
            let all = self.panels_to_lend(&app, &kind);
            if let Some(i) = self.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                i.now_mut().borrow(&all, app, kind, area);
            }
        }
    }

    /// The panels of a kind of area as another one gets them: those at its sides, as they lay there last. Those at its bottom
    /// have no place there until somebody brings them in. What is at its top is about the area itself.
    fn panels_to_lend(&self, app: &str, kind: &str) -> Panels {
        if let Some(p) = self.lending.get(&format!("{app}/{kind}")) {
            return p.clone();
        }
        let Some(usual) = self.apps.manifest(app).and_then(|m| m.area(kind).map(|a| Panels::new(&a.panels))) else { return Panels::default() };
        let lent = |d: &Div| -> Vec<Sec> { d.sections.iter().filter(|s| s.name != crate::sheet::SHEET).map(|s| Sec { name: named(app, &s.name), ..s.clone() }).collect() };
        let mut out = Panels::default();
        for e in [Edge::Left, Edge::Right] {
            let all = usual.side(e).divisions.iter().filter(|d| !d.is_bar()).map(|d| Div { sections: lent(d), fixed: false, stays: false, hover: false, ..d.clone() });
            *out.side_mut(e) = Side { open: true, usual: true, away: false, divisions: all.filter(|d| !d.sections.is_empty()).collect() };
        }
        let more: Vec<Sec> = usual.side(Edge::Bottom).divisions.iter().flat_map(lent).map(|s| Sec { state: State::Hidden, ..s }).collect();
        if let Some(d) = [Edge::Right, Edge::Left].into_iter().find(|e| !out.side(*e).divisions.is_empty()).and_then(|e| out.side_mut(e).divisions.last_mut()) {
            d.sections.extend(more);
        }
        out
    }

    /// The app and the area that a section in a panel is about, and what that app calls it. It isn't always the app of the panel.
    pub(crate) fn about_section(&self, geo: &Geo, slot: Option<Id>, group: Id, name: &str) -> Option<(String, Area, String)> {
        match from(name) {
            Some((app, name)) => {
                let l = geo.slot(slot?)?.lent.as_ref().filter(|l| l.0 == app)?;
                Some((app.into(), l.2, name.into()))
            }
            None => self.about(geo, slot, group).map(|(app, area)| (app, area, name.into())),
        }
    }

    /// What an app says about a section in a panel.
    pub(crate) fn section_of(&self, geo: &Geo, slot: Option<Id>, group: Id, name: &str) -> Option<&Section> {
        let (app, _, name) = self.about_section(geo, slot, group, name)?;
        self.apps.known.get(&app)?.manifest.section(&name)
    }

    /// The name of the app that lends a section.
    pub(crate) fn lender(&self, name: &str) -> Option<&str> {
        from(name).and_then(|(app, _)| self.apps.known.get(app)).map(|k| k.manifest.title.as_str())
    }

    /// Shows or hides a section of a part of an app, where it is lent to.
    pub(crate) fn section_lent(&mut self, area: Area, name: &str, show: Option<bool>) {
        let all = self.windows.iter_mut().flat_map(|w| w.works.iter_mut()).flat_map(|k| k.tabs_mut());
        for t in all {
            if let Some(name) = t.lent.as_ref().filter(|l| l.area == area).map(|l| named(&l.app, name)) {
                t.panels.show(&name, show);
            }
        }
    }

    /// Whether an app has a field that is being written in, in what it shows in a window itself.
    fn writes(&self, app: &str, win: Win) -> bool {
        self.apps.running.get(app).and_then(|r| r.pictures.get(&win)).is_some_and(|p| p.typing)
    }

    /// Who has the keyboard in a window: a field in a section that is lent, a part of an app in a box, or the area that is used.
    pub(crate) fn keeps(&self, win: Win, guest: Option<&Key>) -> Option<Keeps> {
        let k = self.window(win)?.now();
        let tab = k.focus.and_then(|s| k.inner.get(&s)).map(|i| i.now());
        if let Some(l) = tab.and_then(|t| t.lent.as_ref()).filter(|l| self.writes(&l.app, win)) {
            return Some(Keeps { app: l.app.clone(), kind: l.kind.clone(), area: l.area, win, name: l.app.clone() });
        }
        if let Some(g) = guest.and_then(|k| self.guests.get(k)).filter(|g| g.here) {
            return Some(Keeps { app: g.app.clone(), kind: g.kind.clone(), area: g.area, win: g.win, name: g.name() });
        }
        tab.map(|t| Keeps { app: t.app.clone(), kind: t.kind.clone(), area: t.area, win, name: t.app.clone() })
    }

    /// What lies on all of a canvas has the keyboard as long as somebody draws there, without a click into it: unless something is
    /// being written elsewhere.
    pub(crate) fn keys_to_drawn(&mut self, ctx: &Context, win: Win) {
        let Some(k) = self.window(win).map(|w| w.now()) else { return };
        let tab = k.focus.and_then(|s| k.inner.get(&s)).map(|i| i.now());
        let on = tab.and_then(|t| self.guests.iter().find(|(k, g)| k.0 == win && k.1 == t.area && g.is_drawn_on())).map(|x| x.0.clone());
        let writes = tab.is_some_and(|t| self.writes(&t.app, win) || t.lent.as_ref().is_some_and(|l| self.writes(&l.app, win)));
        let has = self.live.get(&win).and_then(|l| l.guest.as_ref()).and_then(|k| self.guests.get(k)).is_some_and(|g| g.eye.is_some());
        let Some(l) = self.live.get_mut(&win) else { return };
        if on.is_some() && !writes && !ctx.text_edit_focused() && l.palette.is_none() {
            l.guest = on;
        } else if has {
            l.guest = None;
        }
    }
}
