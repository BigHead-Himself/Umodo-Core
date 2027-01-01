//! What is open: windows with their workspaces, app areas, inner areas and panels, and how they are written down.

use serde_json::Value;
use std::collections::BTreeMap;
use tmec::grips::{Hand, Tap};
use tmec::{Axis, Child, Id, Kind, Node, Surface, Tiling};
use umodo_formats::types::common::{Head, Link};
use umodo_formats::types::work;
use umodo_host::{Area, Edge, Manifest, Shown, Win};

/// The app whose area says which apps there are.
pub const LAUNCHER: &str = "launcher";
/// Its area that says what one app has: its areas, and the workspaces that were saved of it.
pub const AREAS: &str = "areas";

/// How a tab looks, as far as the user decides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabLook {
    pub pinned: bool,
    /// The hue of its badge.
    pub badge: Option<f32>,
    pub no_icon: bool,
    pub no_title: bool,
    pub no_badge: bool,
}

/// What a new tab shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewTab {
    #[default]
    Launcher,
    Same,
    /// The same, with what it showed last.
    Last,
}

/// The tab bar of an area.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub edge: Edge,
    /// Without it, the bar shows as soon as there are two tabs.
    pub shown: Option<bool>,
    pub rows: usize,
    pub even: bool,
    pub new: NewTab,
    pub scroll: f32,
}

impl Default for Bar {
    fn default() -> Self {
        Bar { edge: Edge::Top, shown: None, rows: 1, even: false, new: NewTab::Launcher, scroll: 0.0 }
    }
}

impl Bar {
    pub fn shows(&self, tabs: usize) -> bool {
        self.shown.unwrap_or(tabs > 1)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Active,
    /// Only a button or a tab.
    Inactive,
    /// Not even that.
    Hidden,
}

/// A section in a division.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sec {
    pub name: String,
    pub state: State,
    pub folded: bool,
    /// A height set by hand.
    pub high: Option<f32>,
    /// It has an area for itself, beside this one.
    pub away: bool,
}

/// A division of a panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Div {
    pub size: f32,
    pub sections: Vec<Sec>,
    pub shown: Shown,
    pub hover: bool,
    pub fixed: bool,
    pub stays: bool,
    pub scroll: f32,
}

impl Div {
    pub fn active(&self) -> impl Iterator<Item = &Sec> {
        self.sections.iter().filter(|s| s.state == State::Active)
    }

    /// Those that are really shown in it.
    pub fn seen(&self) -> impl Iterator<Item = &Sec> {
        self.active().filter(|s| !s.away)
    }

    /// One that is always there and always as large.
    pub fn is_bar(&self) -> bool {
        self.stays && self.fixed
    }

    /// All of its sections are hidden: it takes no room until one of them is brought back.
    pub fn is_gone(&self) -> bool {
        self.sections.iter().all(|s| s.state == State::Hidden)
    }

    /// Shows a section, on top of the others.
    pub fn show(&mut self, name: &str) {
        if let Some(i) = self.sections.iter().position(|s| s.name == name) {
            let mut s = self.sections.remove(i);
            s.state = State::Active;
            s.folded = false;
            self.sections.insert(0, s);
            self.scroll = 0.0;
        }
    }

    pub fn set(&mut self, name: &str, state: State) {
        if let Some(i) = self.sections.iter().position(|s| s.name == name) {
            let mut s = self.sections.remove(i);
            // One more of a kind that there can be many of is gone when it is hidden: a new one is made just as quickly.
            if state == State::Hidden && s.name.contains('~') {
                return;
            }
            s.state = state;
            // Active ones come first, then those that are only a button.
            let at = match state {
                State::Active => self.sections.iter().filter(|s| s.state == State::Active).count(),
                State::Inactive => self.sections.iter().filter(|s| s.state != State::Hidden).count(),
                State::Hidden => self.sections.len(),
            };
            self.sections.insert(at, s);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub open: bool,
    /// Nobody has opened or closed it by hand.
    pub usual: bool,
    /// There is no room for it now.
    pub away: bool,
    /// From the edge inwards.
    pub divisions: Vec<Div>,
}

impl Side {
    /// Whether it can be seen.
    pub fn is_open(&self) -> bool {
        self.open && !self.away
    }

    /// Somebody opens or closes it.
    pub fn turn(&mut self, open: bool) {
        (self.open, self.usual, self.away) = (open, false, false);
        // What opens has something in it.
        if open && !self.divisions.iter().any(|d| !d.stays && !d.is_gone()) {
            if let Some(s) = self.divisions.iter_mut().find(|d| !d.stays).and_then(|d| d.sections.first_mut()) {
                s.state = State::Active;
            }
        }
    }

    /// The first division whose size can be changed. One with a fixed size also fixes those between it and the edge.
    pub fn loose(&self) -> usize {
        self.divisions.iter().rposition(|d| d.fixed).map_or(0, |i| i + 1)
    }

    /// Closes a division: its sections are hidden, and it comes back with the first one that is brought back. The last one
    /// that there is closes with the panel, and opens with it.
    pub fn close(&mut self, n: usize) {
        let others = self.divisions.iter().enumerate().any(|(i, d)| i != n && !d.stays && !d.is_gone());
        match self.divisions.get_mut(n) {
            Some(d) if others => d.sections.iter_mut().for_each(|s| s.state = State::Hidden),
            _ => self.turn(false),
        }
    }
}

/// The panels at the four edges of an area.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panels(pub [Side; 4]);

impl Panels {
    pub fn new(all: &[umodo_host::Panel]) -> Panels {
        let mut out = Panels::default();
        for p in all {
            let side = &mut out.0[p.edge as usize];
            side.open = !p.closed;
            side.usual = true;
            for d in &p.divisions {
                let sec = |names: &[String], state| names.iter().map(move |n| Sec { name: n.clone(), state, ..Default::default() }).collect::<Vec<_>>();
                let mut sections = sec(&d.active, State::Active);
                sections.extend(sec(&d.inactive, State::Inactive));
                sections.extend(sec(&d.hidden, State::Hidden));
                side.divisions.push(Div { size: d.size, sections, shown: d.shown, hover: d.hover, fixed: d.fixed, stays: d.stays, scroll: 0.0 });
            }
        }
        out
    }

    pub fn side(&self, e: Edge) -> &Side {
        &self.0[e as usize]
    }

    pub fn side_mut(&mut self, e: Edge) -> &mut Side {
        &mut self.0[e as usize]
    }

    /// Sections that aren't even a button now.
    pub fn hidden(&self) -> impl Iterator<Item = &Sec> {
        self.0.iter().flat_map(|s| &s.divisions).flat_map(|d| &d.sections).filter(|s| s.state == State::Hidden)
    }

    /// Shows a section in a division, wherever in these panels it was before.
    pub fn bring(&mut self, name: &str, edge: Edge, mut n: usize) {
        let Some((e, i)) = self.find(name) else { return };
        if (e, i) != (edge, n) && n < self.side(edge).divisions.len() {
            let from = &mut self.side_mut(e).divisions;
            let at = from[i].sections.iter().position(|s| s.name == name).unwrap();
            let sec = from[i].sections.remove(at);
            if from[i].sections.is_empty() {
                from.remove(i);
                n -= usize::from(e == edge && i < n);
            }
            self.side_mut(edge).divisions[n].sections.push(sec);
        }
        if let Some(d) = self.side_mut(edge).divisions.get_mut(n) {
            d.show(name);
        }
        self.side_mut(edge).turn(true);
    }

    /// One more of a kind of section that there can be many of, in a division.
    pub fn add(&mut self, kind: &str, edge: Edge, n: usize) {
        if self.find(kind).is_some_and(|(e, i)| self.side(e).divisions[i].sections.iter().any(|s| s.name == kind && s.state == State::Hidden)) {
            return self.bring(kind, edge, n);
        }
        let name = (2..).map(|k| format!("{kind}~{k}")).find(|k| self.find(k).is_none()).unwrap();
        if let Some(d) = self.side_mut(edge).divisions.get_mut(n) {
            d.sections.insert(0, Sec { name, state: State::Active, ..Default::default() });
            self.side_mut(edge).turn(true);
        }
    }

    /// Where a section is.
    pub fn find(&self, name: &str) -> Option<(Edge, usize)> {
        Edge::ALL.into_iter().find_map(|e| self.side(e).divisions.iter().position(|d| d.sections.iter().any(|s| s.name == name)).map(|i| (e, i)))
    }

    /// Whether a section can be seen.
    pub fn shows(&self, name: &str) -> bool {
        self.find(name).is_some_and(|(e, i)| {
            let (side, d) = (self.side(e), &self.side(e).divisions[i]);
            (side.is_open() || d.stays) && d.sections.iter().any(|s| s.name == name && s.state == State::Active)
        })
    }

    /// Shows or hides a section; the panel opens for it.
    pub fn show(&mut self, name: &str, show: Option<bool>) {
        let Some((e, i)) = self.find(name) else { return };
        let show = show.unwrap_or(!self.shows(name));
        let side = self.side_mut(e);
        let d = &mut side.divisions[i];
        if show {
            let there = d.sections.iter().any(|s| s.name == name && s.state == State::Active);
            if !there {
                d.show(name);
            }
            side.turn(true);
        } else {
            d.set(name, State::Inactive);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|s| s.divisions.is_empty())
    }

    /// In a narrow area, panels at its sides that nobody has opened by hand stay closed, the right one first.
    pub fn give_way(&mut self, wide: f32) {
        let size = |s: &Side| if s.open && s.usual { s.divisions.iter().filter(|d| !d.stays && !d.hover && !d.is_gone()).map(|d| if d.size > 0.0 { d.size } else { 240.0 }).sum() } else { 0.0 };
        let mut left = wide - size(self.side(Edge::Left)) - size(self.side(Edge::Right));
        for e in [Edge::Right, Edge::Left] {
            let s = self.side_mut(e);
            let n: f32 = size(s);
            s.away = n > 0.0 && left < 380.0;
            if s.away {
                left += n;
            }
        }
        // On a page as narrow as a phone's, those above and below would show only a part of what they have.
        for e in [Edge::Top, Edge::Bottom] {
            let s = self.side_mut(e);
            s.away = wide < 520.0 && size(s) > 0.0;
        }
    }
}

/// One of an area's tabs: an inner area of an app.
#[derive(Clone, Debug)]
pub struct InnerTab {
    pub area: Area,
    pub app: String,
    /// The kind of area; empty: the list of those that the app has.
    pub kind: String,
    /// Only this section of it is shown, without the rest.
    pub part: String,
    /// The area that the section is about: one beside it, or its own.
    pub leads: Area,
    pub title: String,
    pub icon: String,
    /// What it was saved with last, and is opened with.
    pub state: Value,
    pub panels: Panels,
    pub look: TabLook,
    /// Its app knows of it.
    pub opened: bool,
    /// The area that was here first, if others took its place since. What lies beside them goes on as it was.
    pub since: Area,
    /// The panels that it had as other kinds of areas.
    pub before: BTreeMap<String, Panels>,
    /// Whose sections are in its panels besides its own.
    pub lent: Option<crate::lent::Lent>,
    /// Areas with the same word are linked. An empty one: with nothing, not even what it would follow by itself.
    pub link: Option<String>,
}

impl InnerTab {
    /// Nothing is open in it yet: it shows what its app has.
    pub fn is_list(&self) -> bool {
        self.kind.is_empty() || self.app == LAUNCHER && self.kind == AREAS
    }

    /// The app that it is about: that whose areas it lists, if it is such a list.
    pub fn of(&self) -> &str {
        self.state["app"].as_str().filter(|_| self.app == LAUNCHER && self.is_list()).unwrap_or(&self.app)
    }
}

/// An inner area.
#[derive(Clone, Debug, Default)]
pub struct Inner {
    pub tabs: Vec<InnerTab>,
    pub active: usize,
    pub bar: Bar,
}

impl Inner {
    pub fn now(&self) -> &InnerTab {
        &self.tabs[self.active.min(self.tabs.len() - 1)]
    }
    pub fn now_mut(&mut self) -> &mut InnerTab {
        let n = self.active.min(self.tabs.len() - 1);
        &mut self.tabs[n]
    }
}

/// The inner areas of an app tab that isn't shown.
#[derive(Clone, Debug)]
pub struct Stash {
    pub panes: Tiling,
    pub inner: BTreeMap<Id, Inner>,
    pub pane: BTreeMap<Id, tmec::Pane>,
    pub slot: BTreeMap<Id, tmec::Slot>,
}

/// One of the apps of an app area.
#[derive(Clone, Debug, Default)]
pub struct AppTab {
    pub app: String,
    pub panels: Panels,
    pub look: TabLook,
    pub stash: Option<Stash>,
    /// The inner area that was used last: panels of the app are about it.
    pub last: Option<Id>,
}

/// An app area.
#[derive(Clone, Debug, Default)]
pub struct AppArea {
    pub tabs: Vec<AppTab>,
    pub active: usize,
    pub bar: Bar,
}

impl AppArea {
    pub fn now(&self) -> &AppTab {
        &self.tabs[self.active.min(self.tabs.len() - 1)]
    }
    pub fn now_mut(&mut self) -> &mut AppTab {
        let n = self.active.min(self.tabs.len() - 1);
        &mut self.tabs[n]
    }
}

/// What fills the whole window for a while.
#[derive(Clone, Debug, PartialEq)]
pub enum Full {
    App(Id),
    Inner(Id),
    /// A division of a panel: of the app area, or of the inner one.
    Division { group: Id, slot: Option<Id>, edge: Edge, n: usize },
}

/// A workspace: a tab of the window.
#[derive(Clone)]
pub struct Work {
    pub title: String,
    pub icon: String,
    pub pinned: bool,
    pub surface: Surface,
    pub apps: BTreeMap<Id, AppArea>,
    pub inner: BTreeMap<Id, Inner>,
    pub hand: Hand,
    pub tap: Tap,
    /// The inner area with the keyboard.
    pub focus: Option<Id>,
    pub full: Option<Full>,
    /// How the areas lay before the last changes.
    pub before: Vec<(Surface, BTreeMap<Id, AppArea>, BTreeMap<Id, Inner>)>,
}

/// A window of Umodo.
pub struct Window {
    pub id: Win,
    pub works: Vec<Work>,
    pub active: usize,
    /// One that holds a single area, without tabs: a pop-up.
    pub popup: bool,
    pub maximized: bool,
    /// Hides all panels, as vkc0+Tab does.
    pub bare: bool,
    /// It stays above the windows of all programs.
    pub top: bool,
}

impl Window {
    pub fn now(&self) -> &Work {
        &self.works[self.active.min(self.works.len() - 1)]
    }
    pub fn now_mut(&mut self) -> &mut Work {
        let n = self.active.min(self.works.len() - 1);
        &mut self.works[n]
    }
}

/// What apps there are, and new numbers for areas.
pub struct Maker<'a> {
    pub known: &'a dyn Fn(&str) -> Option<Manifest>,
    pub next: &'a mut Area,
}

impl Maker<'_> {
    /// `kind`: "contents", or "contents/folders" for a section of it alone.
    pub fn tab(&mut self, app: &str, kind: &str, state: Value) -> InnerTab {
        let m = (self.known)(app);
        let (kind, part) = kind.split_once('/').unwrap_or((kind, ""));
        let section = m.as_ref().and_then(|m| m.section(part));
        let kind = if kind.is_empty() { m.as_ref().map_or(String::new(), |m| m.starts_with().to_string()) } else { kind.to_string() };
        let a = m.as_ref().and_then(|m| m.area(&kind));
        *self.next += 1;
        InnerTab {
            area: *self.next,
            app: app.into(),
            title: section.map(|s| s.title.clone()).or(a.map(|a| a.title.clone())).unwrap_or("Open…".into()),
            icon: section.map(|s| s.icon.clone()).or(a.map(|a| a.icon.clone())).unwrap_or("layout-grid".into()),
            panels: a.filter(|_| section.is_none()).map(|a| Panels::new(&a.panels)).unwrap_or_default(),
            part: section.map_or(String::new(), |s| s.name.clone()),
            leads: *self.next,
            kind,
            state,
            look: TabLook::default(),
            opened: false,
            since: *self.next,
            before: BTreeMap::new(),
            lent: None,
            link: None,
        }
    }

    /// The list of the areas that an app has.
    pub fn list(&mut self, app: &str) -> InnerTab {
        // One that takes areas of all others offers them in its own way.
        if (self.known)(app).is_some_and(|m| m.accepts == umodo_host::Accepts::Any) {
            return self.tab(app, "", Value::Null);
        }
        if app == LAUNCHER {
            return self.tab(app, "", Value::Null);
        }
        if (self.known)(LAUNCHER).is_some_and(|m| m.area(AREAS).is_some()) {
            return self.tab(LAUNCHER, AREAS, serde_json::json!({ "app": app }));
        }
        // Without a Launcher, the windows list them by themselves.
        *self.next += 1;
        InnerTab { area: *self.next, app: app.into(), kind: String::new(), part: String::new(), leads: *self.next, title: "Open…".into(), icon: "layout-grid".into(), state: Value::Null, panels: Panels::default(), look: TabLook::default(), opened: false, since: *self.next, before: BTreeMap::new(), lent: None, link: None }
    }

    pub fn app(&mut self, app: &str) -> AppTab {
        let panels = (self.known)(app).map(|m| Panels::new(&m.panels)).unwrap_or_default();
        AppTab { app: app.into(), panels, ..Default::default() }
    }

    /// A workspace with one app in it.
    pub fn work(&mut self, app: &str, kind: &str, state: Value) -> Work {
        let surface = Surface::new(Kind::FullWindow, 1000.0, 700.0);
        let (g, s) = (*surface.group.keys().next().unwrap(), *surface.slot.keys().next().unwrap());
        let mut w = Work {
            title: String::new(),
            icon: String::new(),
            pinned: false,
            surface,
            apps: Default::default(),
            inner: Default::default(),
            hand: Hand::default(),
            tap: Tap::default(),
            focus: Some(s),
            full: None,
            before: vec![],
        };
        w.apps.insert(g, AppArea { tabs: vec![AppTab { last: Some(s), ..self.app(app) }], ..Default::default() });
        w.inner.insert(s, Inner { tabs: vec![self.tab(app, kind, state)], ..Default::default() });
        w
    }
}

impl Work {
    /// The app area that an inner one is in.
    pub fn group_of(&self, slot: Id) -> Option<Id> {
        self.surface.group_of(slot)
    }

    /// What the tab of the window says.
    pub fn says(&self, known: &dyn Fn(&str) -> Option<Manifest>) -> (String, String) {
        let app = self.focus.and_then(|s| self.group_of(s)).and_then(|g| self.apps.get(&g)).or(self.apps.values().next()).map(|a| a.now().app.clone()).unwrap_or_default();
        let m = known(&app);
        let title = if !self.title.is_empty() {
            self.title.clone()
        } else {
            let one = self.focus.and_then(|s| self.inner.get(&s)).map(|i| i.now());
            match (one, &m) {
                (Some(i), Some(m)) if m.area(&i.kind).is_some_and(|a| a.title != i.title) => i.title.clone(),
                (_, Some(m)) => m.title.clone(),
                _ => "Workspace".into(),
            }
        };
        (if self.icon.is_empty() { m.map_or("app-window".into(), |m| m.icon) } else { self.icon.clone() }, title)
    }

    /// Keeps how it is, to go back to.
    pub fn note(&mut self) {
        self.before.push((self.surface.clone(), self.apps.clone(), self.inner.clone()));
        if self.before.len() > 40 {
            self.before.remove(0);
        }
    }

    /// A section that has an area for itself is about an area of the same kind beside it, which doesn't show it a second
    /// time in its panels then. Somebody can have linked it to another one.
    pub fn pair(&mut self) {
        let shown: Vec<(Id, Id)> = self.inner.keys().filter_map(|s| Some((*s, self.group_of(*s)?))).collect();
        let mut taken: Vec<(Area, String)> = vec![];
        for (slot, group) in &shown {
            let t = self.inner[slot].now();
            if t.part.is_empty() {
                continue;
            }
            let like: Vec<(Id, Id, &InnerTab)> = shown.iter().map(|x| (x.0, x.1, self.inner[&x.0].now())).filter(|(_, _, x)| x.part.is_empty() && x.app == t.app && x.kind == t.kind).collect();
            let cut = |l: &Option<String>| l.as_deref() == Some("");
            let mut fits: Vec<(Id, Area)> = like.iter().filter(|x| t.link.is_some() && !cut(&t.link) && x.2.link == t.link).map(|x| (x.0, x.2.area)).collect();
            if fits.is_empty() && !cut(&t.link) {
                fits = like.iter().filter(|x| x.1 == *group && !cut(&x.2.link)).map(|x| (x.0, x.2.area)).collect();
            }
            let lead = fits.iter().find(|x| Some(x.0) == self.focus).or(fits.iter().find(|x| x.1 == t.leads)).or(fits.first()).map_or(t.area, |x| x.1);
            taken.push((lead, t.part.clone()));
            self.inner.get_mut(slot).unwrap().now_mut().leads = lead;
        }
        for (slot, _) in &shown {
            let t = self.inner.get_mut(slot).unwrap().now_mut();
            let area = t.area;
            for s in t.panels.0.iter_mut().flat_map(|s| &mut s.divisions).flat_map(|d| &mut d.sections) {
                s.away = taken.iter().any(|x| x.0 == area && x.1 == s.name);
            }
        }
    }

    /// Every inner tab, also of apps that aren't shown.
    pub fn tabs(&self) -> impl Iterator<Item = &InnerTab> {
        let hidden = self.apps.values().flat_map(|a| a.tabs.iter()).filter_map(|t| t.stash.as_ref()).flat_map(|s| s.inner.values());
        self.inner.values().chain(hidden).flat_map(|i| i.tabs.iter())
    }

    pub fn tabs_mut(&mut self) -> impl Iterator<Item = &mut InnerTab> {
        let hidden = self.apps.values_mut().flat_map(|a| a.tabs.iter_mut()).filter_map(|t| t.stash.as_mut()).flat_map(|s| s.inner.values_mut());
        self.inner.values_mut().chain(hidden).flat_map(|i| i.tabs.iter_mut())
    }

    /// Every inner tab, with the app area that it is in, which of the app tabs there, and its own place.
    pub fn placed(&self) -> impl Iterator<Item = (Id, usize, Id, &InnerTab)> {
        let shown = self.inner.iter().filter_map(|(s, i)| self.group_of(*s).map(|g| (g, self.apps.get(&g).map_or(0, |a| a.active), *s, i)));
        let hidden = self.apps.iter().flat_map(|(g, a)| a.tabs.iter().enumerate().filter_map(move |(n, t)| Some((*g, n, t.stash.as_ref()?)))).flat_map(|(g, n, s)| s.inner.iter().map(move |(s, i)| (g, n, *s, i)));
        shown.chain(hidden).flat_map(|(g, n, s, i)| i.tabs.iter().map(move |t| (g, n, s, t)))
    }

    /// Where an area is, if it is in this workspace and its app is shown: its slot and which tab it is.
    pub fn find(&self, area: Area) -> Option<(Id, usize)> {
        self.inner.iter().find_map(|(s, i)| i.tabs.iter().position(|t| t.area == area).map(|n| (*s, n)))
    }

    /// Shows another app tab of an area. Its inner areas come back as they were.
    pub fn switch(&mut self, group: Id, to: usize) {
        let Some(a) = self.apps.get_mut(&group) else { return };
        if to >= a.tabs.len() || to == a.active {
            return;
        }
        let (panes, inner, pane, slot) = take_out(&mut self.surface, &mut self.inner, group);
        let from = a.active.min(a.tabs.len() - 1);
        a.tabs[from].stash = Some(Stash { panes, inner, pane, slot });
        a.active = to;
        if let Some(s) = a.tabs[to].stash.take() {
            put_in(&mut self.surface, &mut self.inner, group, s);
        }
        self.focus = a.tabs[to].last.filter(|s| self.inner.contains_key(s)).or_else(|| self.surface.group[&group].panes.leaves().first().and_then(|p| self.surface.pane[p].line.leaves().first().copied()));
    }

    /// Another app beside the ones of an area, shown at once.
    pub fn add_app(&mut self, group: Id, tab: AppTab, inner: Inner) {
        let (pane, slot) = (self.surface.new_id(), self.surface.new_id());
        let stash = Stash {
            panes: Tiling::single(pane),
            inner: [(slot, inner)].into(),
            pane: [(pane, tmec::Pane { line: Tiling::single(slot), sizing: tmec::Sizing::Even })].into(),
            slot: [(slot, tmec::Slot { holds: tmec::Holds::Nothing, tall: 0.0, look: slot })].into(),
        };
        let Some(a) = self.apps.get_mut(&group) else { return };
        a.tabs.push(AppTab { stash: Some(stash), last: Some(slot), ..tab });
        let n = a.tabs.len() - 1;
        self.switch(group, n);
    }

    /// Takes an app tab out, with its inner areas. The last one leaves an empty group, which the caller takes away.
    pub fn take_app(&mut self, group: Id, n: usize) -> Option<AppTab> {
        let a = self.apps.get_mut(&group)?;
        if n >= a.tabs.len() {
            return None;
        }
        if a.active == n {
            let (panes, inner, pane, slot) = take_out(&mut self.surface, &mut self.inner, group);
            a.tabs[n].stash = Some(Stash { panes, inner, pane, slot });
            let tab = a.tabs.remove(n);
            if !a.tabs.is_empty() {
                a.active = n.min(a.tabs.len() - 1);
                let to = a.active;
                if let Some(s) = a.tabs[to].stash.take() {
                    put_in(&mut self.surface, &mut self.inner, group, s);
                }
                self.focus = a.tabs[to].last;
            }
            return Some(tab);
        }
        let tab = a.tabs.remove(n);
        if a.active > n {
            a.active -= 1;
        }
        Some(tab)
    }

    /// Puts an app tab with its inner areas into a group, and shows it.
    pub fn put_app(&mut self, group: Id, tab: AppTab) {
        let tab = self.renumber(tab);
        let a = self.apps.entry(group).or_default();
        a.tabs.push(tab);
        if a.tabs.len() == 1 {
            a.active = 0;
            if let Some(s) = a.tabs[0].stash.take() {
                let old = self.surface.group[&group].panes.leaves();
                for p in old {
                    if let Some(p) = self.surface.pane.remove(&p) {
                        p.line.leaves().iter().for_each(|s| {
                            self.surface.slot.remove(s);
                            self.inner.remove(s);
                        });
                    }
                }
                put_in(&mut self.surface, &mut self.inner, group, s);
            }
            self.focus = self.apps[&group].tabs[0].last;
        } else {
            let n = a.tabs.len() - 1;
            self.switch(group, n);
        }
    }

    /// The areas of a tab that comes from another workspace get numbers of this one.
    fn renumber(&mut self, mut tab: AppTab) -> AppTab {
        let Some(s) = tab.stash.take() else { return tab };
        let mut new: BTreeMap<Id, Id> = BTreeMap::new();
        for id in s.pane.keys().chain(s.slot.keys()) {
            new.insert(*id, self.surface.new_id());
        }
        fn node(n: &Node, new: &BTreeMap<Id, Id>) -> Node {
            match n {
                Node::Leaf(id) => Node::Leaf(new[id]),
                Node::Split { axis, children } => Node::Split { axis: *axis, children: children.iter().map(|c| Child { frac: c.frac, node: node(&c.node, new) }).collect() },
            }
        }
        tab.last = tab.last.and_then(|s| new.get(&s).copied());
        tab.stash = Some(Stash {
            panes: Tiling { root: node(&s.panes.root, &new) },
            inner: s.inner.into_iter().map(|(k, v)| (new[&k], v)).collect(),
            pane: s.pane.into_iter().map(|(k, v)| (new[&k], tmec::Pane { line: Tiling { root: node(&v.line.root, &new) }, ..v })).collect(),
            slot: s.slot.into_iter().map(|(k, v)| (new[&k], v)).collect(),
        });
        tab
    }
}

type Taken = (Tiling, BTreeMap<Id, Inner>, BTreeMap<Id, tmec::Pane>, BTreeMap<Id, tmec::Slot>);

fn take_out(s: &mut Surface, inner: &mut BTreeMap<Id, Inner>, group: Id) -> Taken {
    let panes = s.group[&group].panes.clone();
    let (mut p, mut l, mut i) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    for id in panes.leaves() {
        if let Some(one) = s.pane.remove(&id) {
            for slot in one.line.leaves() {
                s.slot.remove(&slot).map(|x| l.insert(slot, x));
                inner.remove(&slot).map(|x| i.insert(slot, x));
            }
            p.insert(id, one);
        }
    }
    (panes, i, p, l)
}

fn put_in(s: &mut Surface, inner: &mut BTreeMap<Id, Inner>, group: Id, st: Stash) {
    if let Some(g) = s.group.get_mut(&group) {
        g.panes = st.panes;
    }
    s.pane.extend(st.pane);
    s.slot.extend(st.slot);
    inner.extend(st.inner);
}

// ----- as a file -------------------------------------------------------------------------------------------

const SIDES: [&str; 4] = ["left", "right", "top", "bottom"];

/// The division that an app has for one with these sections. Somebody may have split it, or put it in another place.
fn made_for<'a>(usual: &'a Side, n: usize, sections: impl Iterator<Item = &'a str>) -> Option<&'a Div> {
    sections.filter_map(|s| usual.divisions.iter().find(|d| d.sections.iter().any(|x| x.name == s))).next().or(usual.divisions.get(n))
}

fn write_panels(p: &Panels, usual: &Panels) -> BTreeMap<String, Vec<work::Division>> {
    let mut out = BTreeMap::new();
    for (i, side) in p.0.iter().enumerate() {
        // Only what differs from how the app has it.
        if side.divisions.is_empty() || (Side { away: false, ..side.clone() }) == usual.0[i] {
            continue;
        }
        let all = side.divisions.iter().enumerate().map(|(n, d)| (d, made_for(&usual.0[i], n, d.sections.iter().map(|s| s.name.as_str())).cloned().unwrap_or_default())).map(|(d, base)| work::Division {
            sections: d.active().map(|s| work::Section { section: Some(s.name.clone()), closed: s.folded, size: s.high.map(f64::from), ..Default::default() }).collect(),
            inactive: d.sections.iter().filter(|s| s.state == State::Inactive).map(|s| s.name.clone()).collect(),
            size: (d.size > 0.0).then_some(d.size.round() as f64),
            closed: !side.open && !d.stays,
            hover: d.hover,
            fixed: (d.fixed != base.fixed).then_some(d.fixed),
            stays: (d.stays != base.stays).then_some(d.stays),
            ..Default::default()
        });
        out.insert(SIDES[i].to_string(), all.collect());
    }
    out
}

pub(crate) fn read_panels(saved: &BTreeMap<String, Vec<work::Division>>, usual: Panels) -> Panels {
    let mut out = usual;
    for (side, all) in saved {
        let Some(i) = SIDES.iter().position(|s| s == side) else { continue };
        let was = std::mem::take(&mut out.0[i]);
        let mut seen = vec![];
        // As which of the usual ones each was made.
        let mut made: Vec<Option<&Div>> = vec![];
        let mut divisions: Vec<Div> = all.iter().enumerate().map(|(n, d)| {
            made.push(made_for(&was, n, d.sections.iter().filter_map(|s| s.section.as_deref()).chain(d.inactive.iter().map(String::as_str))));
            let base = made[n].cloned().unwrap_or_default();
            let mut sections: Vec<Sec> = d.sections.iter().filter_map(|s| Some(Sec { name: s.section.clone()?, state: State::Active, folded: s.closed, high: s.size.map(|x| x as f32), away: false })).collect();
            sections.extend(d.inactive.iter().map(|n| Sec { name: n.clone(), state: State::Inactive, ..Default::default() }));
            seen.extend(sections.iter().map(|s| s.name.clone()));
            Div { size: d.size.map_or(base.size, |s| s as f32), sections, hover: d.hover, fixed: d.fixed.unwrap_or(base.fixed), stays: d.stays.unwrap_or(base.stays), scroll: 0.0, ..base }
        }).collect();
        // What isn't said is hidden, in the division that it is in usually, or in the last one with a button to bring it back.
        for d in &was.divisions {
            let its = made.iter().position(|m| m.is_some_and(|m| std::ptr::eq(m, d))).filter(|n| !divisions[*n].stays);
            let Some(at) = its.or(divisions.iter().rposition(|d| !d.stays)).or(divisions.len().checked_sub(1)) else { continue };
            for s in d.sections.iter().filter(|s| !seen.contains(&s.name)) {
                divisions[at].sections.push(Sec { name: s.name.clone(), state: State::Hidden, ..Default::default() });
            }
        }
        // A bar that always stays says nothing about whether the panel is open.
        let open = !divisions.iter().zip(all).any(|(d, w)| !d.stays && w.closed);
        out.0[i] = Side { open, usual: false, away: false, divisions };
    }
    out
}

fn shape<S, T>(root: &Node, make: &mut dyn FnMut(Id) -> S, wrap: fn(work::Areas<S>) -> T) -> T
where
    S: Clone,
{
    fn go<S>(n: &Node, make: &mut dyn FnMut(Id) -> S) -> work::Areas<S> {
        match n {
            Node::Leaf(id) => work::Areas::One(make(*id)),
            Node::Split { axis, children } => {
                let shares = children.iter().map(|c| (c.frac as f64 * 1000.0).round() / 1000.0).collect();
                let all = children.iter().map(|c| go(&c.node, make)).collect();
                if *axis == Axis::Vertical { work::Areas::Beside(work::AreasBeside { beside: all, widths: shares }) } else { work::Areas::Stacked(work::AreasStacked { stacked: all, heights: shares }) }
            }
        }
    }
    wrap(go(root, make))
}

fn unshape<S>(a: &work::Areas<S>, make: &mut dyn FnMut(&S) -> Id) -> Node {
    let split = |axis, all: &Vec<work::Areas<S>>, shares: &Vec<f64>, make: &mut dyn FnMut(&S) -> Id| {
        let n = all.len().max(1) as f32;
        Node::Split { axis, children: all.iter().enumerate().map(|(i, x)| Child { frac: shares.get(i).map_or(1.0 / n, |s| *s as f32), node: unshape(x, make) }).collect() }
    };
    match a {
        work::Areas::One(s) => Node::Leaf(make(s)),
        work::Areas::Beside(b) => split(Axis::Vertical, &b.beside, &b.widths, make),
        work::Areas::Stacked(b) => split(Axis::Horizontal, &b.stacked, &b.heights, make),
    }
}

type Known<'a> = &'a dyn Fn(&str) -> Option<Manifest>;

pub(crate) fn write_tab(t: &InnerTab, known: Known, app: &str) -> work::Area {
    if t.is_list() {
        return work::Area { app: (t.of() != app).then(|| t.of().into()), ..Default::default() };
    }
    let usual = known(&t.app).and_then(|m| m.area(&t.kind).map(|a| Panels::new(&a.panels))).unwrap_or_default();
    let mut state = t.state.as_object().cloned().unwrap_or_default();
    let opens = state.remove("opens").and_then(|v| v.as_str().map(str::to_string));
    work::Area {
        area: Some(t.kind.clone()),
        app: (t.app != app).then(|| t.app.clone()),
        opens: opens.map(Link::At),
        panels: if t.part.is_empty() { write_panels(&t.own(), &usual) } else { Default::default() },
        part: (!t.part.is_empty()).then(|| t.part.clone()),
        link: t.link.clone(),
        state,
        ..Default::default()
    }
}

fn write_inner(i: &Inner, known: Known, app: &str) -> work::Area {
    if i.tabs.len() == 1 {
        return write_tab(i.now(), known, app);
    }
    work::Area { tabs: i.tabs.iter().map(|t| write_tab(t, known, app)).collect(), tab: (i.active > 0).then_some(i.active as u32), ..Default::default() }
}

fn write_app(w: &Work, group: Id, n: usize, known: Known) -> work::App {
    let t = &w.apps[&group].tabs[n];
    let usual = known(&t.app).map(|m| Panels::new(&m.panels)).unwrap_or_default();
    let areas = match &t.stash {
        Some(s) => shape(&s.panes.root, &mut |p| write_inner(&s.inner[&s.pane[&p].line.leaves()[0]], known, &t.app), |a| a),
        None => shape(&w.surface.group[&group].panes.root, &mut |p| write_inner(&w.inner[&w.surface.pane[&p].line.leaves()[0]], known, &t.app), |a| a),
    };
    work::App { app: Some(t.app.clone()), areas: Some(areas), panels: write_panels(&t.panels, &usual), ..Default::default() }
}

/// The apps of a workspace, as a workspace file has them.
pub fn write(w: &Work, known: Known) -> work::Areas<work::App> {
    shape(&w.surface.groups.root, &mut |g| {
        let a = &w.apps[&g];
        if a.tabs.len() == 1 {
            return write_app(w, g, 0, known);
        }
        work::App { tabs: (0..a.tabs.len()).map(|n| write_app(w, g, n, known)).collect(), tab: (a.active > 0).then_some(a.active as u32), ..Default::default() }
    }, |a| a)
}

/// The app that an area shows, and an inner area by itself.
pub fn write_app_area(w: &Work, group: Id, known: Known) -> work::App {
    write_app(w, group, w.apps[&group].active, known)
}

pub fn write_app_n(w: &Work, group: Id, n: usize, known: Known) -> work::App {
    write_app(w, group, n, known)
}

/// A single tab, which says itself of which app it is.
pub fn write_one(t: &InnerTab, known: Known) -> work::Area {
    write_tab(t, known, "")
}

pub fn write_area(w: &Work, slot: Id, known: Known) -> work::Area {
    write_inner(&w.inner[&slot], known, &w.inner[&slot].now().app)
}

/// All that is open, as a workspace file.
pub fn write_all(all: &[&Window], known: Known) -> work::Work {
    let windows = all.iter().filter(|w| !w.popup).map(|w| work::Window {
        state: w.maximized.then_some(work::WindowState::Maximized),
        tabs: w.works.iter().map(|k| work::Tab { apps: write(k, known), title: (!k.title.is_empty()).then(|| k.title.clone()), icon: (!k.icon.is_empty()).then(|| k.icon.clone()), ..Default::default() }).collect(),
        tab: (w.active > 0).then_some(w.active as u32),
        ..Default::default()
    });
    work::Work { head: Head::default(), windows: windows.collect(), ..Default::default() }
}

impl Maker<'_> {
    fn read_tab(&mut self, a: &work::Area, app: &str) -> InnerTab {
        let app = a.app.as_deref().unwrap_or(app).to_string();
        let mut state = a.state.clone();
        if let Some(p) = a.opens.as_ref().and_then(Link::address) {
            state.insert("opens".into(), p.into());
        }
        let state = if state.is_empty() { Value::Null } else { Value::Object(state) };
        // Files that people write have the title as they see it.
        let kind = a.area.as_deref().map(|n| self.kind(&app, n)).map(|k| match a.part.as_deref().map(|p| p.rsplit('/').next().unwrap_or(p)) {
            // "left/Folders", as people write it, or its name.
            Some(p) => (self.known)(&app).and_then(|m| m.sections.iter().find(|s| s.name == p || s.title.eq_ignore_ascii_case(p)).map(|s| format!("{k}/{}", s.name))).unwrap_or(k),
            None => k,
        });
        let mut t = match kind {
            Some(k) => self.tab(&app, &k, state),
            None if a.opens.is_some() || !state.is_null() => self.tab(&app, "", state),
            None => self.list(&app),
        };
        if t.part.is_empty() {
            t.panels = read_panels(&a.panels, t.panels);
        }
        t.link = a.link.clone();
        t
    }

    fn kind(&self, app: &str, said: &str) -> String {
        let m = (self.known)(app);
        m.and_then(|m| m.areas.iter().find(|a| a.name == said || a.title.eq_ignore_ascii_case(said)).map(|a| a.name.clone())).unwrap_or(said.into())
    }

    pub fn read_inner(&mut self, a: &work::Area, app: &str) -> Inner {
        if a.tabs.is_empty() {
            return Inner { tabs: vec![self.read_tab(a, app)], ..Default::default() };
        }
        // What is said beside the tabs is said of all of them.
        let tabs = a.tabs.iter().map(|t| {
            let mut t = t.clone();
            t.area = t.area.or_else(|| a.area.clone());
            t.app = t.app.or_else(|| a.app.clone());
            t.link = t.link.or_else(|| a.link.clone());
            if t.panels.is_empty() {
                t.panels = a.panels.clone();
            }
            self.read_tab(&t, app)
        });
        Inner { tabs: tabs.collect(), active: a.tab.unwrap_or(0) as usize, ..Default::default() }
    }

    /// A workspace from its file.
    pub fn read(&mut self, apps: &work::Areas<work::App>) -> Work {
        let mut w = self.work(LAUNCHER, "", Value::Null);
        let s = &mut w.surface;
        (s.group, s.pane, s.slot) = Default::default();
        (w.apps, w.inner) = Default::default();
        let mut later: Vec<(Id, usize)> = vec![];
        let root = {
            let (surface, all, inner) = (&mut w.surface, &mut w.apps, &mut w.inner);
            unshape(apps, &mut |a: &work::App| {
                let g = surface.new_id();
                let tabs: Vec<&work::App> = if a.tabs.is_empty() { vec![a] } else { a.tabs.iter().collect() };
                let show = (a.tab.unwrap_or(0) as usize).min(tabs.len() - 1);
                let mut area = AppArea { active: show, ..Default::default() };
                for (n, t) in tabs.iter().enumerate() {
                    let name = self.app_name(t.app.as_deref().unwrap_or(LAUNCHER));
                    let mut tab = self.app(&name);
                    tab.panels = read_panels(&t.panels, tab.panels);
                    let one = work::Areas::One(work::Area { area: Some(String::new()), ..Default::default() });
                    let mut st = Stash { panes: Tiling::single(0), inner: Default::default(), pane: Default::default(), slot: Default::default() };
                    let root = unshape(t.areas.as_ref().unwrap_or(&one), &mut |x: &work::Area| {
                        let (p, l) = (surface.new_id(), surface.new_id());
                        st.pane.insert(p, tmec::Pane { line: Tiling::single(l), sizing: tmec::Sizing::Even });
                        st.slot.insert(l, tmec::Slot { holds: tmec::Holds::Nothing, tall: 0.0, look: l });
                        let i = if x.area.as_deref() == Some("") { Inner { tabs: vec![self.tab(&name, "", Value::Null)], ..Default::default() } } else { self.read_inner(x, &name) };
                        st.inner.insert(l, i);
                        tab.last = tab.last.or(Some(l));
                        p
                    });
                    st.panes = Tiling { root };
                    st.panes.normalize();
                    if n == show {
                        surface.group.insert(g, tmec::Group { panes: st.panes, title: name.clone(), level: 1 });
                        surface.pane.extend(st.pane);
                        surface.slot.extend(st.slot);
                        inner.extend(st.inner);
                    } else {
                        tab.stash = Some(st);
                    }
                    area.tabs.push(tab);
                }
                later.push((g, show));
                all.insert(g, area);
                g
            })
        };
        w.surface.groups = Tiling { root };
        w.surface.groups.normalize();
        w.focus = later.first().and_then(|(g, n)| w.apps[g].tabs[*n].last);
        w
    }

    fn app_name(&self, said: &str) -> String {
        if (self.known)(said).is_some() {
            return said.into();
        }
        let low = said.to_lowercase().replace(' ', "-");
        if (self.known)(&low).is_some() { low } else { said.into() }
    }

    pub fn window(&mut self, id: Win, w: &work::Window) -> Window {
        let mut works: Vec<Work> = w.tabs.iter().map(|t| {
            let mut k = self.read(&t.apps);
            k.title = t.title.clone().unwrap_or_default();
            k.icon = t.icon.clone().unwrap_or_default();
            k
        }).collect();
        if let Some(a) = &w.apps {
            works.push(self.read(a));
        }
        if works.is_empty() {
            works.push(self.work(LAUNCHER, "", Value::Null));
        }
        Window { id, active: (w.tab.unwrap_or(0) as usize).min(works.len() - 1), works, popup: false, maximized: w.state == Some(work::WindowState::Maximized), bare: false, top: false }
    }
}
