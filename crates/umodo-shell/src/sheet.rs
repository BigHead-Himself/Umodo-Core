//! The cheat sheet: the hotkeys of an app by their virtual folders, to look one up without leaving what one is doing. Every
//! app has it as a section of its panels that is hidden at first, and Esc with Alt shows it in a small window over the app.
//! The windows draw it themselves, so no app has to know of it.

use crate::keys::{self, Leads, Pressed};
use crate::layout::Geo;
use crate::model::{Full, InnerTab, Sec, Window};
use crate::palette::marked;
use crate::shell::{Desk, Shell};
use egui::{Align, Color32, Context, CornerRadius, Event, EventFilter, Galley, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use metalcore::theme::mix;
use metalcore::widgets::flow::{self, Names};
use metalcore::widgets::{draw, nest};
use metalcore::{Btn, Field, Theme, Tips, th};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tmec::Id as Slot;
use umodo_formats::keys::Keys;
use umodo_host::*;

/// What the section is called, and what the windows remember about it.
pub const SHEET: &str = "cheat-sheet";
const EVERYWHERE: &str = "Everywhere";

/// What a hotkey runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Runs {
    /// A command of an app, or of the windows ("").
    Command { app: String, command: String },
    /// Anything that a doo can be written as.
    Does(Value),
    /// The area does it itself, when the keys are pressed in it.
    Itself,
}

/// A hotkey, as the sheet shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// By which the Hotkeys app knows it.
    pub id: String,
    /// The app that it is for. Empty: none in particular.
    pub of: String,
    /// The virtual folder that it is in: "Explorer/View".
    pub folder: String,
    pub keys: Keys,
    /// How the keys are read if an area takes them itself: they are no hotkey then, and nobody can give it other ones.
    pub said: String,
    /// When it runs, if that isn't as soon as the keys are pressed: "drag", "twice".
    pub kind: String,
    /// What it runs, and what it runs when it is pressed twice.
    pub does: Vec<String>,
    pub about: String,
    /// The area that it works in: "explorer", "explorer/contents". Empty: in all of them.
    pub area: String,
    /// The contexts that it asks for besides. One that must not hold begins with "!".
    pub when: Vec<String>,
    /// Everything else that it asks for holds, as the time of the day.
    pub holds: bool,
    pub run: Runs,
}

impl Line {
    fn shown(&self) -> String {
        if self.said.is_empty() { keys::shown(&self.keys) } else { self.said.clone() }
    }
}

/// What somebody does in one of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    text: String,
    /// The text are keys that were pressed, not typed.
    pressed: Option<Pressed>,
    /// Whether the search looks into the names of hotkeys, of doos, and into descriptions.
    fields: [bool; 3],
    /// The hotkey that is chosen.
    at: Option<String>,
    /// Its search gets the keyboard.
    fresh: bool,
    /// It scrolls to the one that was chosen with the keys.
    follow: bool,
    /// The contexts that held before somebody went into the sheet.
    held: BTreeSet<String>,
    /// Folders that somebody has folded away while the search shows them all.
    away: BTreeSet<String>,
}

impl Default for Sheet {
    fn default() -> Self {
        Sheet { text: String::new(), pressed: None, fields: [true; 3], at: None, fresh: false, follow: false, held: Default::default(), away: Default::default() }
    }
}

/// Which sheet of a window: the app area, and the inner area if it is in the panels of that one.
pub type At = (Slot, Option<Slot>);

/// Where one is, and what it is about.
pub(crate) struct Place {
    pub at: At,
    pub app: String,
    pub area: Area,
    pub rect: Rect,
    pub clip: Rect,
}

fn field_of(win: Win, at: At) -> Id {
    Id::unique(("cheat sheet", win, at))
}

/// Which folders are folded away.
pub(crate) fn folded(desk: &dyn Desk) -> BTreeMap<String, bool> {
    serde_json::from_value(desk.remembered(SHEET)).unwrap_or_default()
}

/// An app as the windows know it: with the sheet among its sections, where it waits in a panel at a side.
pub fn with(mut m: Manifest) -> Manifest {
    if m.section(SHEET).is_some() {
        return m;
    }
    m.sections.push(Section::new(SHEET, "Cheat Sheet", "keyboard", "The hotkeys of this app, by their folders").fills());
    let park = |l: &mut Vec<Panel>| {
        let mut sides = [Edge::Right, Edge::Left, Edge::Bottom, Edge::Top].into_iter();
        let d = sides.find_map(|e| l.iter().position(|p| p.edge == e && p.divisions.iter().any(|d| !d.stays))).and_then(|i| l[i].divisions.iter_mut().find(|d| !d.stays));
        d.map(|d| d.hidden.push(SHEET.into())).is_some()
    };
    if !park(&mut m.panels) {
        for a in &mut m.areas {
            park(&mut a.panels);
        }
    }
    m
}

/// The hotkeys that the commands of an app come with.
fn lines_of(m: &Manifest) -> Vec<Line> {
    let mut out = vec![];
    let app = if m.name == "umodo" { "" } else { m.name.as_str() };
    for c in &m.commands {
        for (n, k) in c.keys.iter().enumerate() {
            let Ok(keys) = Keys::read(&keys::plain(k)) else { continue };
            out.push(Line {
                // The same names as the core gives them.
                id: format!("{}/{}{}{}", m.name, c.name, if c.area.is_empty() { String::new() } else { format!("-{}", c.area) }, if n > 0 { format!("-{}", n + 1) } else { String::new() }),
                of: app.into(),
                folder: if c.group.is_empty() { m.title.clone() } else { format!("{}/{}", m.title, c.group) },
                keys,
                said: String::new(),
                kind: String::new(),
                does: vec![c.title.clone()],
                about: c.about.clone(),
                area: if c.everywhere || app.is_empty() { String::new() } else if c.area.is_empty() { app.into() } else { format!("{app}/{}", c.area) },
                when: c.when.iter().map(|w| context(w, app)).collect(),
                holds: true,
                run: Runs::Command { app: app.into(), command: c.name.clone() },
            });
        }
    }
    out
}

/// The keys that the areas of an app take themselves. What is a hotkey there already isn't said twice.
fn taken(m: &Manifest, hot: &[Line]) -> Vec<Line> {
    let had: BTreeSet<(String, &str)> = hot.iter().filter(|l| l.of == m.name).map(|l| (l.shown().to_lowercase(), l.area.strip_prefix(&m.name).unwrap_or(&l.area).trim_start_matches('/'))).collect();
    let is = |t: &umodo_host::Taken| ["", &t.area].iter().any(|a| had.contains(&(t.keys.to_lowercase(), a)));
    m.takes.iter().filter(|t| !is(t)).enumerate().map(|(n, t)| Line {
        id: format!("{}~{n}", m.name),
        of: m.name.clone(),
        folder: if t.group.is_empty() { m.title.clone() } else { format!("{}/{}", m.title, t.group) },
        keys: Keys { held: vec![], key: umodo_formats::keys::Key::Char('\0') },
        said: t.keys.clone(),
        kind: String::new(),
        does: vec![t.does.clone()],
        about: t.about.clone(),
        area: if t.area.is_empty() { m.name.clone() } else { format!("{}/{}", m.name, t.area) },
        when: vec![],
        holds: true,
        run: Runs::Itself,
    }).collect()
}

/// The whole name of a context of an app: "explorer:selection", or "!explorer:selection" if it must not hold.
pub fn context(name: &str, app: &str) -> String {
    let (not, name) = name.strip_prefix('!').map_or(("", name), |n| ("!", n));
    if name.contains(':') || app.is_empty() { format!("{not}{name}") } else { format!("{not}{app}:{name}") }
}

/// Whether a hotkey would work where these contexts hold.
fn works(l: &Line, held: &BTreeSet<String>) -> bool {
    let there = l.area.is_empty() || held.contains(&l.area.replacen('/', ":", 1));
    l.holds && there && l.when.iter().all(|w| match w.strip_prefix('!') { Some(w) => !held.contains(w), None => held.contains(w) })
}

/// The keys of a hotkey one by one, and where they begin. The key + itself comes last: "Ctrl++".
fn caps(keys: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut from = 0;
    std::iter::from_fn(move || {
        let rest = keys.get(from..).filter(|r| !r.is_empty())?;
        let n = rest.char_indices().skip(1).find(|c| c.1 == '+').map_or(rest.len(), |c| c.0);
        let one = (from, &rest[..n]);
        from += n + 1;
        Some(one)
    })
}

/// Letters first, then digits, F1 to F24, other keys and the mouse; each alone, then with Shift, with Ctrl, with Alt.
fn rank(keys: &str) -> (u32, u32, String) {
    let l: Vec<&str> = caps(keys).map(|c| c.1).collect();
    let Some((key, held)) = l.split_last() else { return Default::default() };
    let with = held.iter().map(|h| match h.trim_start_matches(['L', 'R']) { "Shift" => 1, "Ctrl" => 2, "Alt" => 4, "Win" => 8, "Esc" => 16, "`" => 32, _ => 64 }).sum();
    let number = key.strip_prefix('F').and_then(|n| n.parse::<u32>().ok());
    let one = key.chars().next().filter(|_| key.chars().count() == 1);
    let (kind, name) = match (number, one) {
        (Some(n), _) => (2, format!("{n:02}")),
        (_, Some(c)) if c.is_alphabetic() => (0, key.to_lowercase()),
        (_, Some(c)) if c.is_ascii_digit() => (1, key.to_string()),
        (_, Some(_)) => (3, key.to_string()),
        _ => (if ["lick", "ouse", "heel"].iter().any(|m| key.contains(m)) { 5 } else { 4 }, key.to_string()),
    };
    (with, kind, name)
}

/// A virtual folder with the hotkeys in it, by their numbers.
#[derive(Debug, Default)]
struct Folder {
    name: String,
    /// All the names on the way to it.
    path: String,
    lines: Vec<usize>,
    kids: Vec<Folder>,
}

impl Folder {
    fn new(name: String, path: String) -> Folder {
        Folder { name, path, ..Default::default() }
    }

    fn at(&mut self, path: &[&str]) -> &mut Folder {
        let Some((one, rest)) = path.split_first() else { return self };
        let n = self.kids.iter().position(|k| k.name == *one).unwrap_or_else(|| {
            self.kids.push(Folder::new(one.to_string(), format!("{}/{one}", self.path)));
            self.kids.len() - 1
        });
        self.kids[n].at(rest)
    }

    fn sort(&mut self, lines: &[Line]) {
        self.kids.sort_by(|a, b| umodo_formats::query::natural(&a.name, &b.name));
        self.lines.sort_by_cached_key(|n| rank(&lines[*n].shown()));
        self.kids.iter_mut().for_each(|k| k.sort(lines));
    }

    fn count(&self, hits: &[bool]) -> usize {
        self.lines.iter().filter(|n| hits[**n]).count() + self.kids.iter().map(|k| k.count(hits)).sum::<usize>()
    }
}

/// The folders of an app itself, then those of the apps whose areas it shows, then what works everywhere.
fn folders(lines: &[Line], app: &str, title: &dyn Fn(&str) -> String, borrowed: &[String]) -> Vec<Folder> {
    let mut own = Folder::new(String::new(), app.into());
    let mut others: Vec<Folder> = borrowed.iter().map(|b| Folder::new(title(b), format!("{app}/{b}"))).collect();
    let mut all = Folder::new(EVERYWHERE.into(), EVERYWHERE.into());
    for (n, l) in lines.iter().enumerate() {
        let mut path: Vec<&str> = l.folder.split('/').filter(|p| !p.is_empty()).collect();
        let name;
        let root = if l.of == app {
            name = title(app);
            &mut own
        } else if let Some(i) = borrowed.iter().position(|b| *b == l.of) {
            name = title(&l.of);
            &mut others[i]
        } else if l.area.is_empty() {
            name = "Umodo".to_string();
            &mut all
        } else {
            continue;
        };
        // What the sheet or the folder around it says isn't said again.
        if path.first() == Some(&name.as_str()) {
            path.remove(0);
        }
        if path.is_empty() && l.of == app {
            path.push(if l.folder.is_empty() { "Yours" } else { &name });
        }
        root.at(&path).lines.push(n);
    }
    own.sort(lines);
    others.iter_mut().for_each(|o| o.sort(lines));
    all.sort(lines);
    own.kids.into_iter().chain(others).chain([all]).collect()
}

impl Sheet {
    /// Whether keys that are pressed are looked for, instead of doing what they do.
    pub(crate) fn listens(&self) -> bool {
        self.fields[0] && (self.text.is_empty() || self.pressed.is_some())
    }

    /// A key that leads others was only tapped.
    pub(crate) fn typed(&mut self, key: &str) {
        self.pressed = None;
        self.text.push_str(key);
    }

    fn hears(&mut self, p: Pressed) -> bool {
        let Some(text) = p.shown() else { return false };
        (self.text, self.pressed, self.at) = (text, Some(p), None);
        self.away.clear();
        true
    }

    /// Whether every word is in one of the fields that are searched.
    fn finds(&self, l: &Line) -> bool {
        if let Some(p) = &self.pressed {
            // Of keys that an area takes, one that was pressed can be any.
            return if l.said.is_empty() { p.is(&l.keys) } else { l.said == self.text || caps(&l.said).any(|c| c.1 == self.text) };
        }
        let texts = [format!("{} {}", l.shown(), l.kind).to_lowercase(), l.does.join(" ").to_lowercase(), l.about.to_lowercase()];
        self.text.to_lowercase().split_whitespace().all(|w| texts.iter().zip(self.fields).any(|(t, on)| on && t.contains(w)))
    }
}

/// The section that a small window shows and nothing else, and the area that it is about.
pub(crate) fn flown(w: &Window) -> Option<(&InnerTab, &Sec)> {
    let k = w.works.first().filter(|_| w.popup && w.works.len() == 1)?;
    let Some(Full::Division { slot: Some(s), edge, n, .. }) = &k.full else { return None };
    let t = k.inner.get(s)?.now();
    let d = t.panels.side(*edge).divisions.get(*n)?;
    (d.sections.len() == 1).then(|| (t, &d.sections[0]))
}

/// The sheets that a window shows.
pub(crate) fn places(s: &Shell, geo: &Geo) -> Vec<Place> {
    let mut out: Vec<Place> = geo.sections().filter(|x| x.2.name == SHEET && !x.2.folded && x.2.clip.is_positive()).filter_map(|(_, _, x, slot, group)| {
        let (app, area) = s.about(geo, slot, group)?;
        Some(Place { at: (group, slot), app, area, rect: x.body, clip: x.clip })
    }).collect();
    // One that has an area for itself.
    out.extend(geo.inner.iter().filter(|i| i.part == SHEET && i.main.is_positive()).map(|i| Place { at: (i.group, Some(i.slot)), app: i.app.clone(), area: i.leads, rect: i.main.shrink2(vec2(8.0, 6.0)), clip: i.clear }));
    out
}

impl Shell {
    /// Shows the sheet in a small window over the middle of the app, or sends it away. Where it is in a panel already, its
    /// search gets the keyboard.
    pub fn cheat_sheet(&mut self, win: Win, group: Slot, slot: Slot) {
        let there: Vec<Win> = self.windows.iter().filter(|w| flown(w).is_some_and(|(_, x)| x.name == SHEET)).map(|w| w.id).collect();
        let Some(area) = self.window(win).and_then(|w| w.now().inner.get(&slot)).map(|i| i.now().area) else { return };
        let same = there.iter().any(|w| *w == win || self.window(*w).is_some_and(|w| w.now().find(area).is_some()));
        there.into_iter().for_each(|w| self.close_window(w));
        if same {
            return;
        }
        let held = self.contexts(win);
        let geo = self.live.get(&win).map(|l| l.geo.clone()).unwrap_or_default();
        if let Some(p) = places(self, &geo).into_iter().find(|p| p.at.0 == group && p.at.1.is_none_or(|s| s == slot)) {
            let p = self.live.entry(win).or_default().sheets.entry(p.at).or_default();
            (p.fresh, p.held) = (true, held);
            return;
        }
        let over = geo.group(group).map(|g| g.rect);
        let room = over.map_or(vec2(1000.0, 760.0), |r| r.size());
        let size = [(room.x - 80.0).clamp(380.0, 940.0), (room.y - 90.0).clamp(320.0, 700.0)];
        let Some(new) = self.fly_section(area, SHEET, size, over.map(|r| r.center())) else { return };
        let Some(at) = self.window(new).and_then(|w| Some((*w.now().apps.keys().next()?, w.now().inner.keys().next().copied()))) else { return };
        self.live.entry(new).or_default().sheets.insert(at, Sheet { fresh: true, held, ..Default::default() });
    }

    /// A section that has a small window for itself goes into a panel of the area that it is about. False: it has none, or that
    /// area isn't open any more.
    pub(crate) fn dock_section(&mut self, win: Win) -> bool {
        let Some((area, name)) = self.window(win).and_then(flown).map(|(t, x)| (t.area, x.name.clone())) else { return false };
        let Some((to, n, slot, tab)) = self.windows.iter().filter(|w| w.id != win).find_map(|w| w.works.iter().enumerate().find_map(|(n, k)| k.find(area).map(|(s, t)| (w.id, n, s, t)))) else { return false };
        self.close_window(win);
        let k = &mut self.window_mut(to).unwrap().works[n];
        let has = |p: &crate::model::Panels| p.find(&name).is_some();
        let of_app = k.group_of(slot).and_then(|g| k.apps.get(&g)).is_some_and(|a| has(&a.now().panels));
        if let Some(t) = k.inner.get_mut(&slot).map(|i| &mut i.tabs[tab]).filter(|t| !of_app && !has(&t.panels)) {
            // None of its panels has a place for it yet.
            t.panels.side_mut(Edge::Right).divisions.push(crate::model::Div { size: 300.0, sections: vec![Sec { name: name.clone(), ..Default::default() }], ..Default::default() });
        }
        self.section(area, &name, Some(true));
        self.flash(to, area, &name);
        self.front = to;
        true
    }

    /// The hotkeys that work in some apps, and those that work everywhere.
    fn hotkeys_of(&self, apps: &[String]) -> Vec<Line> {
        let mut out = self.desk.sheet(apps).unwrap_or_else(|| {
            let own = apps.iter().filter_map(|n| self.apps.known.get(n)).flat_map(|k| lines_of(&k.manifest));
            own.chain(lines_of(&crate::commands::manifest())).collect()
        });
        // This one is a key held with another, and none of the usual ones.
        if let Some(c) = crate::commands::command(SHEET) && let Ok(keys) = Keys::read("Esc+Alt") {
            out.push(Line { id: String::new(), of: String::new(), folder: format!("Umodo/{}", c.group), keys, said: String::new(), kind: String::new(), does: vec![c.title.clone()], about: c.about.clone(), area: String::new(), when: vec![], holds: true, run: Runs::Command { app: String::new(), command: c.name.clone() } });
        }
        for m in apps.iter().filter_map(|n| self.apps.known.get(n)).map(|k| k.manifest.clone()) {
            let more = taken(&m, &out);
            out.extend(more);
        }
        out
    }

    /// The apps of which an app shows areas now, besides its own, with one of those areas.
    fn borrowed(&self, area: Area, app: &str) -> Vec<(String, Area)> {
        let mut out: Vec<(String, Area)> = vec![];
        let Some((win, _, slot, _)) = self.find(area) else { return out };
        let Some(l) = self.live.get(&win) else { return out };
        let group = l.geo.slot(slot).map(|i| i.group);
        let beside = l.geo.inner.iter().filter(|i| Some(i.group) == group && !i.kind.is_empty()).map(|i| (&i.app, i.area));
        for (a, area) in beside.chain(self.guests.iter().filter(|(k, g)| k.0 == win && g.here).map(|(_, g)| (&g.app, g.area))) {
            if a != app && !out.iter().any(|o| o.0 == *a) {
                out.push((a.clone(), area));
            }
        }
        out
    }

    /// Whether what is pressed is looked for in the sheet that has the keyboard.
    pub(crate) fn sheet_hears(&mut self, win: Win, p: Pressed) -> bool {
        self.live.get_mut(&win).and_then(|l| l.types_in.and_then(|at| l.sheets.get_mut(&at))).is_some_and(|s| s.listens() && s.hears(p))
    }

    /// Folders that are folded away stay so, also the next time that Umodo runs.
    fn fold(&mut self, path: String, away: bool) {
        self.folded.insert(path, away);
        self.desk.remember(SHEET, &json!(self.folded));
    }
}

/// The sheet of a window whose search has the keyboard.
pub(crate) fn typed_in(ctx: &Context, win: Win, l: &BTreeMap<At, Sheet>) -> Option<At> {
    let id = ctx.memory(|m| m.focused())?;
    l.keys().find(|at| field_of(win, **at) == id).copied()
}

/// Somebody presses Esc in it.
pub(crate) fn leave(ctx: &Context, win: Win, at: At) {
    ctx.memory_mut(|m| m.surrender_focus(field_of(win, at)));
}

/// What came of a picture of it.
#[derive(Default)]
struct Out {
    /// The hotkeys that were drawn, and where.
    seen: Vec<(usize, Rect)>,
    pick: Option<usize>,
    edit: Option<usize>,
    /// A folder was folded away, or opened.
    fold: Option<(String, bool)>,
}

struct Draw<'a> {
    t: Arc<Theme>,
    folded: &'a dyn Fn(&str) -> bool,
    p: &'a Sheet,
    lines: &'a [Line],
    hits: &'a [bool],
    out: Out,
}

/// The fields that the search looks into.
const FIELDS: [(&str, &str, &str); 3] = [
    ("keyboard", "Hotkeys", "Search in the names of hotkeys. While the search is empty, it also finds the keys that are pressed"),
    ("play", "Doos", "Search in the names of doos"),
    ("align-left", "Descriptions", "Search in the descriptions"),
];

/// Draws it into its place.
pub(crate) fn show(s: &Shell, ui: &mut Ui, win: Win, place: &Place) {
    let (at, area, r) = (place.at, place.area, place.rect);
    let id = field_of(win, at);
    let ctx = ui.ctx().clone();
    let known = s.live.get(&win).and_then(|l| l.sheets.get(&at));
    let p = known.cloned().unwrap_or_default();
    let mut new = p.clone();
    new.follow = false;
    let mut ui = ui.new_child(UiBuilder::new().id_salt(("cheat sheet", at)).max_rect(r).layout(egui::Layout::top_down(Align::Min)));
    ui.set_clip_rect(place.clip.intersect(ui.clip_rect()));
    let ui = &mut ui;
    let typed = ctx.memory(|m| m.has_focus(id));
    let popup = s.window(win).is_some_and(|w| flown(w).is_some());
    if !popup && !typed && !p.fresh {
        new.held = s.contexts(win);
    }
    let (mut up, mut down, mut enter) = (false, false, false);
    if typed {
        // Letters that are pressed together with keys that lead them aren't typed.
        if s.live.get(&win).is_some_and(|l| l.held.any()) {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Text(_) | Event::Key { pressed: true, .. })));
        }
        if p.listens() && let Some(k) = heard(&ctx) {
            new.hears(k);
        }
        ctx.input_mut(|i| {
            up = i.consume_key(Modifiers::NONE, Key::ArrowUp);
            down = i.consume_key(Modifiers::NONE, Key::ArrowDown);
            enter = i.consume_key(Modifiers::NONE, Key::Enter);
            // Keys that were pressed go as one.
            if new.pressed.is_some() && i.consume_key(Modifiers::NONE, Key::Backspace) {
                (new.text, new.pressed) = (String::new(), None);
            }
        });
    }

    // What is searched for, and in what.
    let was = new.text.clone();
    let mut fields = new.fields;
    let gap = ui.spacing().item_spacing.x;
    let each: Vec<f32> = FIELDS.iter().map(|(icon, title, _)| Btn::new(*title).icon(*icon).needs(ui)).collect();
    let needs = each.iter().map(|w| w + gap).sum::<f32>();
    let beside = r.width() >= needs + 200.0;
    // Under the search they fill the row; in a narrow panel their names are cut, and in a very narrow one they are icons.
    let icon = Btn::new("").icon("x").needs(ui);
    let names = if beside { Names::Whole } else { flow::names(&each, icon, gap, r.width()) };
    let least = |w: f32| match names { Names::Whole => w, Names::Cut(m) => w.min(m), Names::Icons => icon };
    let wide = if beside { each } else { flow::shares(&each.iter().map(|w| (least(*w), true)).collect::<Vec<_>>(), gap, r.width()) };
    let filters = |ui: &mut Ui, fields: &mut [bool; 3]| {
        for (n, (icon, title, tip)) in FIELDS.into_iter().enumerate() {
            let b = ui.add(Btn::new(if names == Names::Icons { "" } else { title }).icon(icon).on(fields[n]).tip(tip).wide(wide[n]).most(wide[n]));
            // The last one stays on: nothing would be searched without it.
            if b.clicked() && (!fields[n] || fields.iter().filter(|f| **f).count() > 1) {
                fields[n] = !fields[n];
            }
        }
    };
    flow::row(ui, |ui| {
        let f = Field::new(&mut new.text).faint("Search").icon("search").id(id).wide(r.width() - if beside { needs } else { 0.0 }).clear().focus(p.fresh).show(ui);
        // The first time that something is shown, it is only measured: the keyboard comes with the next picture.
        new.fresh = p.fresh && !f.response.has_focus();
        if beside {
            filters(ui, &mut fields);
        }
    });
    // The windows themselves see to Esc, and to what is pressed together with it.
    ctx.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true }));
    if !beside {
        flow::row(ui, |ui| filters(ui, &mut fields));
    }
    if new.text != was {
        (new.pressed, new.at) = (None, None);
        new.away.clear();
    }
    new.fields = fields;

    // The hotkeys by their folders.
    let borrowed = s.borrowed(area, &place.app);
    let others: Vec<String> = borrowed.iter().map(|b| b.0.clone()).collect();
    let lines = s.hotkeys_of(&[&[place.app.clone()], &others[..]].concat());
    let hits: Vec<bool> = lines.iter().map(|l| new.finds(l)).collect();
    let all = folders(&lines, &place.app, &|a| s.apps.known.get(a).map_or(a.to_string(), |k| k.manifest.title.clone()), &others);
    ui.add_space(4.0);
    if !hits.contains(&true) {
        metalcore::show::nothing(ui, "keyboard", "No hotkeys found", "");
    }
    // What works everywhere is folded away at first, unless there is nothing else.
    let only = lines.iter().all(|l| l.area.is_empty() && l.of != place.app);
    let away = |path: &str| s.folded.get(path).copied().unwrap_or(path == EVERYWHERE && !only);
    let mut d = Draw { t: th(ui), folded: &away, p: &new, lines: &lines, hits: &hits, out: Out::default() };
    if hits.contains(&true) {
        flow::scroll_y(ui, ("cheat sheet", at), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            all.iter().for_each(|f| d.folder(ui, f));
        });
    }
    let out = d.out;

    // The first one that is found is chosen until somebody chooses another one.
    let now = new.at.as_ref().and_then(|a| out.seen.iter().find(|(n, _)| lines[*n].id == *a)).or(out.seen.first().filter(|_| !new.text.is_empty())).copied();
    let mut pick = out.pick.or(out.edit);
    if up || down {
        pick = beside_of(&out.seen, now, down).or(pick);
        new.follow = pick.is_some();
    }
    if let Some(n) = pick {
        new.at = Some(lines[n].id.clone());
    }
    // After a click, Enter and the arrow keys are for what was clicked. A small window has nothing else that types.
    new.fresh |= out.pick.is_some() && !typed || popup && ctx.memory(|m| m.focused().is_none());
    if let Some((path, away)) = out.fold {
        if new.text.is_empty() {
            s.later(move |s| s.fold(path, away));
        } else if away {
            new.away.insert(path);
        } else {
            new.away.remove(&path);
        }
    }
    if new != p || known.is_none() {
        s.later(move |s| if let Some(l) = s.live.get_mut(&win) { l.sheets.insert(at, new); });
    }
    if let Some(l) = now.filter(|_| enter).map(|(n, _)| lines[n].clone()).filter(|l| l.run != Runs::Itself) {
        s.later(move |s| {
            if popup {
                s.close_window(win);
            }
            match l.run {
                Runs::Command { app, command } => {
                    let area = borrowed.iter().find(|b| b.0 == app).map_or(area, |b| b.1);
                    s.run(&app, &command, Args::default(), Some(area));
                }
                Runs::Does(d) => s.run("", "does", Args(json!({ "does": d })), Some(area)),
                Runs::Itself => (),
            }
        });
    }
    if let Some(id) = out.edit.map(|n| &lines[n]).filter(|l| l.said.is_empty() && !l.id.is_empty()).map(|l| l.id.clone()) {
        s.later(move |s| {
            s.open("hotkeys", "explore", How::Best, Some(area), json!({ "active": id }));
        });
    }
}

/// Keys that are pressed with Ctrl and the like, or that type nothing.
fn heard(ctx: &Context) -> Option<Pressed> {
    let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
    ctx.input_mut(|i| {
        let mut out = None;
        i.events.retain(|e| {
            let one = |key, physical, with| Some(Pressed { key, physical, with, leads: Leads::default() });
            let k = match e {
                Event::Copy => one(Key::C, None, ctrl),
                Event::Cut => one(Key::X, None, ctrl),
                Event::Key { key, physical_key, pressed: true, modifiers: m, .. } => {
                    let moves = matches!(key, Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::Insert | Key::Delete);
                    let number = key.name().strip_prefix('F').is_some_and(|n| n.parse::<u32>().is_ok());
                    let with = (m.ctrl || m.alt || m.command || m.mac_cmd) && !matches!(key, Key::Backspace | Key::Enter | Key::Tab | Key::Escape);
                    // Ctrl+V brings what is to be searched for.
                    let paste = *key == Key::V && *m == ctrl;
                    if number || moves || with && !paste { one(*key, *physical_key, *m) } else { None }
                }
                _ => None,
            };
            let mine = k.is_some();
            out = k.or(out.take());
            !mine
        });
        out
    })
}

/// The one above or below the one that is chosen.
fn beside_of(seen: &[(usize, Rect)], now: Option<(usize, Rect)>, down: bool) -> Option<usize> {
    let Some((_, r)) = now else { return if down { seen.first() } else { seen.last() }.map(|x| x.0) };
    let far = |x: &Rect| if down { x.min.y - r.max.y } else { r.min.y - x.max.y };
    let from = |x: &Rect| (far(x).round(), (x.min.x - r.min.x).abs());
    seen.iter().filter(|(_, x)| far(x) > -1.0).min_by(|(_, a), (_, b)| from(a).partial_cmp(&from(b)).unwrap_or(Ordering::Equal)).map(|x| x.0)
}

impl Draw<'_> {
    fn folder(&mut self, ui: &mut Ui, f: &Folder) {
        let count = f.count(self.hits);
        if count == 0 {
            return;
        }
        let away = if self.p.text.is_empty() { (self.folded)(&f.path) } else { self.p.away.contains(&f.path) };
        nest::set_open(ui, ("cheat sheet", &f.path), !away);
        let icon = if f.name == EVERYWHERE { "globe" } else { "folder" };
        let n = nest::nest(icon, &f.name).info(&count.to_string()).id(("cheat sheet", &f.path)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            self.blocks(ui, &f.lines);
            f.kids.iter().for_each(|k| self.folder(ui, k));
        });
        if n.open == away {
            self.out.fold = Some((f.path.clone(), !n.open));
        }
    }

    /// The hotkeys of a folder as bricks: as many columns as fit, each hotkey in the one that is shortest so far.
    fn blocks(&mut self, ui: &mut Ui, all: &[usize]) {
        let lines: Vec<usize> = all.iter().copied().filter(|n| self.hits[*n]).collect();
        if lines.is_empty() {
            return;
        }
        let (room, gap) = (ui.available_width(), 6.0);
        let across = ((room + gap) / (276.0 + gap)).floor().max(1.0);
        let w = ((room - gap * (across - 1.0)) / across).floor();
        let head = self.t.row() + 1.0;
        let mut ends = vec![0.0_f32; across as usize];
        let bricks: Vec<_> = lines.iter().map(|n| {
            let about = self.about(ui, &self.lines[*n], w - 16.0);
            let high = head + about.as_ref().map_or(0.0, |g| g.size().y + 9.0).round();
            let c = (0..ends.len()).fold(0, |a, b| if ends[b] < ends[a] { b } else { a });
            let r = Rect::from_min_size(pos2(c as f32 * (w + gap), ends[c]), vec2(w, high));
            ends[c] += high + gap;
            (*n, r, about)
        }).collect();
        let (all, _) = ui.allocate_exact_size(vec2(room, ends.into_iter().fold(0.0, f32::max) - gap), Sense::hover());
        for (n, r, about) in bricks {
            self.block(ui, n, r.translate(all.min.to_vec2()), head, about);
        }
    }

    fn about(&self, ui: &Ui, l: &Line, wide: f32) -> Option<Arc<Galley>> {
        if l.about.is_empty() {
            return None;
        }
        let c = if works(l, &self.p.held) { self.t.c.muted } else { self.t.c.faint };
        let mut job = marked(&self.t, &l.about, self.typed(2), self.t.small(), c);
        (job.wrap.max_width, job.wrap.max_rows) = (wide, 2);
        Some(ui.painter().layout_job(job))
    }

    /// What is typed, if this field is searched.
    fn typed(&self, n: usize) -> &str {
        if self.p.fields[n] && self.p.pressed.is_none() { &self.p.text } else { "" }
    }

    fn block(&mut self, ui: &mut Ui, n: usize, r: Rect, head: f32, about: Option<Arc<Galley>>) {
        let l = &self.lines[n];
        let t = &self.t;
        let resp = ui.interact(r, ui.scope_id().with(("hotkey", n)), Sense::click());
        self.out.seen.push((n, r));
        let on = if self.p.at.is_some() { self.p.at.as_deref() == Some(&l.id) } else { !self.p.text.is_empty() && self.out.seen.len() == 1 };
        if on && self.p.follow {
            ui.scroll_to_rect(r, None);
        }
        let name = match &l.does[..] { [a, b, ..] => format!("{a}; twice: {b}"), l => l.concat() };
        let mut cut = about.as_ref().is_some_and(|g| g.elided);
        if ui.is_rect_visible(r) {
            let here = works(l, &self.p.held);
            let p = ui.painter();
            let fill = mix(t.c.raised, t.c.panel, if here { 0.35 } else { 0.7 });
            let k = t.round_of("nest").nw.min(5);
            p.rect_filled(r, CornerRadius::same(k), fill);
            let bar = r.with_max_y(r.min.y + head);
            let low = if r.height() > head + 1.0 { 0 } else { k };
            p.rect_filled(bar, CornerRadius { nw: k, ne: k, sw: low, se: low }, mix(fill, t.c.text, if resp.hovered() { 0.11 } else { 0.06 }));
            let line = if on { t.c.accent } else if resp.hovered() { t.c.border_strong } else { mix(t.c.border, t.c.panel, 0.25) };
            p.rect_stroke(r, CornerRadius::same(k), Stroke::new(1.0, line), StrokeKind::Inside);
            let after = self.keys(ui, l, pos2(r.min.x + 6.0, bar.center().y), here);
            let mut job = marked(t, &name, self.typed(1), t.font(), if here { t.c.text_strong } else { t.c.faint });
            (job.wrap.max_width, job.wrap.max_rows, job.wrap.break_anywhere) = ((r.max.x - 8.0 - after - 10.0).max(20.0), 1, true);
            let g = p.layout_job(job);
            cut |= g.elided;
            p.galley(pos2(r.max.x - 8.0 - g.size().x, bar.center().y - g.size().y / 2.0), g, t.c.text);
            if let Some(g) = about {
                p.galley(pos2(r.min.x + 8.0, bar.max.y + 4.0), g, t.c.muted);
            }
        }
        if resp.double_clicked() {
            self.out.edit = Some(n);
        } else if resp.clicked() {
            self.out.pick = Some(n);
        }
        if cut {
            resp.tip(if l.about.is_empty() { name } else { format!("**{name}**\n{}", l.about) });
        }
    }

    /// Its keys as caps, and where they end. Those that were searched for are lit.
    fn keys(&self, ui: &Ui, l: &Line, at: Pos2, here: bool) -> f32 {
        let (t, p) = (&self.t, ui.painter());
        let text = l.shown();
        let low = text.to_lowercase();
        let mut lit: Vec<(usize, usize)> = self.typed(0).to_lowercase().split_whitespace().filter_map(|w| low.find(w).map(|i| (i, i + w.len()))).collect();
        if self.p.pressed.is_some() {
            lit.push((0, low.len()));
        }
        let mut x = at.x;
        for (from, cap) in caps(&text) {
            let on = lit.iter().any(|(a, b)| *a < from + cap.len() && from < *b);
            let ink = if on { t.c.accent_light } else if here { t.c.text } else { t.c.faint };
            let g = p.layout_no_wrap(cap.to_string(), t.small(), ink);
            let b = Rect::from_min_size(pos2(x, at.y - 8.5), vec2(g.size().x.max(8.0) + 8.0, 17.0));
            p.rect(b, t.round_small(), if here { t.c.raised_2 } else { Color32::TRANSPARENT }, Stroke::new(1.0, if on { t.c.accent } else if here { t.c.border_strong } else { t.c.border }), StrokeKind::Inside);
            p.galley(b.center() - g.size() / 2.0, g, ink);
            draw::note(ui.ctx(), "key-cap", b);
            x = b.max.x + 3.0;
        }
        if !l.kind.is_empty() {
            let g = p.layout_job(marked(t, &l.kind, self.typed(0), t.small(), t.c.faint));
            let wide = g.size().x;
            p.galley(pos2(x + 2.0, at.y - g.size().y / 2.0), g, t.c.faint);
            x += wide + 5.0;
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(of: &str, area: &str, folder: &str, keys: &str) -> Line {
        Line { id: format!("{folder}/{keys}"), of: of.into(), folder: folder.into(), keys: Keys::read(&keys::plain(keys)).unwrap(), said: String::new(), kind: String::new(), does: vec!["Do it".into()], about: "About it".into(), area: area.into(), when: vec![], holds: true, run: Runs::Does(Value::Null) }
    }

    #[test]
    fn keys_have_an_order() {
        let mut l = vec!["Ctrl+Shift+Z", "F10", "Ctrl+Y", "B", "F2", "Shift+A", "Enter", "a", "7", "Alt+Up", "Right-click+N"];
        l.sort_by_key(|k| rank(k));
        assert_eq!(l, ["a", "B", "7", "F2", "F10", "Enter", "Shift+A", "Ctrl+Y", "Ctrl+Shift+Z", "Alt+Up", "Right-click+N"]);
        assert_eq!(caps("Ctrl++").map(|c| c.1).collect::<Vec<_>>(), ["Ctrl", "+"]);
    }

    #[test]
    fn its_own_folders_come_first_and_everywhere_last() {
        let l = [line("", "", "Umodo/Tabs", "Ctrl+N"), line("explorer", "explorer/contents", "Explorer/View", "V"), line("idex", "idex", "Idex/View", "B"), line("idex", "idex", "", "M"), line("idex", "idex", "Idex/Edit/Boxes", "A"), line("other", "other", "Other", "X"), line("mindoo", "", "Mindoo/Speech", "Q")];
        let f = folders(&l, "idex", &|a| a[..1].to_uppercase() + &a[1..], &["explorer".into()]);
        assert_eq!(f.iter().map(|f| (f.name.as_str(), f.count(&[true; 7]))).collect::<Vec<_>>(), [("Edit", 1), ("View", 1), ("Yours", 1), ("Explorer", 1), ("Everywhere", 2)]);
        assert_eq!((f[0].kids[0].name.as_str(), f[3].kids[0].path.as_str(), f[4].kids[1].path.as_str()), ("Boxes", "idex/explorer/View", "Everywhere/Tabs"));
        assert_eq!(f[4].kids[0].kids[0].path, "Everywhere/Mindoo/Speech");
    }

    #[test]
    fn every_word_is_in_one_of_the_fields() {
        let mut s = Sheet { text: "ctrl do".into(), ..Default::default() };
        let l = line("", "", "", "Ctrl+G");
        assert!(s.finds(&l) && !s.listens());
        s.fields = [true, false, false];
        assert!(!s.finds(&l));
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        assert!(s.hears(Pressed { key: Key::G, physical: None, with: ctrl, leads: Leads::default() }));
        assert!(s.finds(&l) && !s.finds(&line("", "", "", "Ctrl+Shift+G")) && s.listens());
        assert_eq!(s.text, "Ctrl+G");
    }

    #[test]
    fn it_waits_in_a_panel_of_every_app() {
        let area = |n: &str| AreaKind::new(n, n, "x", "");
        let of = |e, d: Division| Panel::at(e).with(d);
        let m = with(Manifest { areas: vec![area("a").panel(of(Edge::Top, Division::bar("x"))).panel(of(Edge::Left, Division::new(200.0, &["y"]))), area("b")], ..Manifest::new("one", "One", "x", 0.0, "") });
        assert!(m.section(SHEET).is_some());
        assert_eq!((m.areas[0].panels[1].divisions[0].hidden.clone(), m.areas[1].panels.len()), (vec![SHEET.to_string()], 0));
        // The panels of the whole app go first.
        let m = with(Manifest { panels: vec![of(Edge::Right, Division::new(200.0, &["z"]))], ..Manifest::new("two", "Two", "x", 0.0, "") });
        assert_eq!(m.panels[0].divisions[0].hidden, [SHEET]);
        assert_eq!(with(m.clone()), m);
    }
}
