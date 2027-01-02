//! Parts of apps in boxes: which one a box holds, how several of them lie, and what they are saved with.

use super::lend::{Lent, places};
use super::{Idex, Surface};
use boxcore::edit::missing;
use egui::{Rect, Sense, Ui, pos2, vec2};
use metalcore::*;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use umodo_core::core;
use umodo_formats::address::Address;
use umodo_formats::types::canvas::{Canvas, LineType};
use umodo_formats::types::common::Link;
use umodo_formats::types::metal::Tiles;
use umodo_formats::types::work::{self, Areas, Ui as Uis};
use umodo_host::{AreaKind, Cx, Embed};

/// The smallest size that a part of an app is shown at.
const SMALL: egui::Vec2 = vec2(130.0, 64.0);

/// A part of an app as the shell opens it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub app: String,
    pub kind: String,
    pub section: String,
    pub state: Value,
}

/// The areas in it, from the first to the last.
pub(super) fn leaves_mut<'a>(u: &'a mut Uis, out: &mut Vec<&'a mut work::Area>) {
    fn areas<'a>(a: &'a mut Areas<work::Area>, out: &mut Vec<&'a mut work::Area>) {
        match a {
            Areas::One(a) => out.push(a),
            Areas::Beside(b) => b.beside.iter_mut().for_each(|x| areas(x, out)),
            Areas::Stacked(b) => b.stacked.iter_mut().for_each(|x| areas(x, out)),
        }
    }
    match u {
        Uis::Area(a) => out.push(a),
        Uis::App(a) => {
            let app = a.app.clone();
            let l = a.areas.get_or_insert_with(Default::default);
            areas(l, out);
            // Each says which app it is of.
            out.iter_mut().filter(|x| x.app.is_none()).for_each(|x| x.app = app.clone());
        }
    }
}

fn all_mut<'a>(t: &'a mut Tiles<Uis>, out: &mut Vec<&'a mut work::Area>) {
    match t {
        Tiles::Row(x) => x.row.iter_mut().for_each(|u| leaves_mut(u, out)),
        Tiles::Column(x) => x.column.iter_mut().for_each(|u| leaves_mut(u, out)),
        Tiles::Beside(x) => x.beside.iter_mut().for_each(|t| all_mut(t, out)),
        Tiles::Stacked(x) => x.stacked.iter_mut().for_each(|t| all_mut(t, out)),
        Tiles::Slot(u) => leaves_mut(u, out),
    }
}

/// Cuts a place into shares, with gaps between them.
fn cut(r: Rect, n: usize, beside: bool, shares: &[f64], gap: f32) -> Vec<Rect> {
    let n = n.max(1);
    let share = |i: usize| if shares.len() == n { shares[i] as f32 } else { 1.0 / n as f32 };
    let all: f32 = (0..n).map(share).sum::<f32>().max(0.01);
    let long = if beside { r.width() } else { r.height() } - gap * (n - 1) as f32;
    let mut at = if beside { r.min.x } else { r.min.y };
    (0..n)
        .map(|i| {
            let w = long * share(i) / all;
            let q = if beside { Rect::from_min_max(pos2(at, r.min.y), pos2(at + w, r.max.y)) } else { Rect::from_min_max(pos2(r.min.x, at), pos2(r.max.x, at + w)) };
            at += w + gap;
            q
        })
        .collect()
}

fn lie(a: &Areas<work::Area>, r: Rect, gap: f32, out: &mut Vec<Rect>) {
    match a {
        Areas::One(_) => out.push(r),
        Areas::Beside(b) => cut(r, b.beside.len(), true, &b.widths, gap).into_iter().zip(&b.beside).for_each(|(r, a)| lie(a, r, gap, out)),
        Areas::Stacked(b) => cut(r, b.stacked.len(), false, &b.heights, gap).into_iter().zip(&b.stacked).for_each(|(r, a)| lie(a, r, gap, out)),
    }
}

fn lie_one(u: &Uis, r: Rect, gap: f32, out: &mut Vec<Rect>) {
    match u {
        Uis::App(a) if a.areas.is_some() => lie(a.areas.as_ref().unwrap(), r, gap, out),
        _ => out.push(r),
    }
}

/// Where each area of it is.
fn lie_all(t: &Tiles<Uis>, r: Rect, gap: f32, out: &mut Vec<Rect>) {
    let heights = |n: usize, h: &dyn Fn(usize) -> Option<f64>| -> Vec<f64> { (0..n).filter_map(h).collect() };
    match t {
        Tiles::Row(x) => cut(r, x.row.len(), true, &x.widths, gap).into_iter().zip(&x.row).for_each(|(r, u)| lie_one(u, r, gap, out)),
        Tiles::Column(x) => {
            let h = heights(x.column.len(), &|i| match &x.column[i] { Uis::Area(a) => a.height, Uis::App(a) => a.height });
            cut(r, x.column.len(), false, &h, gap).into_iter().zip(&x.column).for_each(|(r, u)| lie_one(u, r, gap, out))
        }
        Tiles::Beside(x) => cut(r, x.beside.len(), true, &x.widths, gap).into_iter().zip(&x.beside).for_each(|(r, t)| lie_all(t, r, gap, out)),
        Tiles::Stacked(x) => cut(r, x.stacked.len(), false, &[], gap).into_iter().zip(&x.stacked).for_each(|(r, t)| lie_all(t, r, gap, out)),
        Tiles::Slot(u) => lie_one(u, r, gap, out),
    }
}

/// What an area in a file means here. `at` is the folder that addresses begin at.
pub fn read(a: &work::Area, at: &Path) -> Shown {
    // Of several tabs, the one that is open. What is said beside them holds for each.
    let tab = a.tabs.get(a.tab.unwrap_or(0) as usize);
    let app = tab.and_then(|t| t.app.clone()).or(a.app.clone()).unwrap_or("idex".into()).to_lowercase();
    let said = tab.and_then(|t| t.area.clone()).or(a.area.clone()).unwrap_or_default();
    let part = tab.and_then(|t| t.part.clone()).or(a.part.clone());
    let m = core().app(&app);
    let kind = m.as_ref().and_then(|m| m.areas.iter().find(|a| a.name == said || a.title.eq_ignore_ascii_case(&said)).map(|a| a.name.clone()).or(said.is_empty().then(|| m.start.clone()))).unwrap_or(said);
    let section = part.as_deref().map(|p| p.rsplit('/').next().unwrap_or(p)).filter(|p| *p != "main").and_then(|p| m.as_ref()?.sections.iter().find(|s| s.name == p || s.title.eq_ignore_ascii_case(p))).map_or(String::new(), |s| s.name.clone());
    let mut state = a.state.clone();
    if let Some(t) = tab {
        state.extend(t.state.clone());
    }
    if let Some(p) = tab.and_then(|t| t.opens.as_ref()).or(a.opens.as_ref()).and_then(Link::address) {
        let p = Address::read(p).path(at, &places).map_or(p.to_string(), |p| p.to_string_lossy().to_string());
        state.insert("path".into(), p.into());
    }
    Shown { app, kind, section, state: if state.is_empty() { Value::Null } else { Value::Object(state) } }
}

/// Writes down what an area shows now.
pub fn write(a: &mut work::Area, s: &Shown, at: &Path) {
    let a = if a.tabs.is_empty() { a } else { let n = (a.tab.unwrap_or(0) as usize).min(a.tabs.len() - 1); &mut a.tabs[n] };
    a.app = Some(s.app.clone());
    a.area = Some(s.kind.clone());
    a.part = (!s.section.is_empty()).then(|| s.section.clone());
    let mut state: Map<String, Value> = s.state.as_object().cloned().unwrap_or_default();
    // Told from your-stuff, or whole.
    let file = state.get("path").and_then(Value::as_str).filter(|p| !p.is_empty()).map(|p| (Path::new(p).is_absolute(), core().home.stuff().join(p)));
    a.opens = file.filter(|(whole, p)| *whole || p.exists()).map(|(_, p)| Link::At(Address::from_to(at, &p).to_string()));
    if a.opens.is_some() {
        state.shift_remove("path");
    }
    a.state = state;
}

/// The parts of apps on a canvas that follow others, by what the shell calls them. The end of a link follows its beginning, and where
/// that can't be, the other way around.
pub fn follows(c: &Canvas, at: &Path) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for w in c.wires.good().filter(|w| w.r#type == Some(LineType::Link)) {
        let parts = |name: &str| -> Vec<(String, AreaKind)> {
            let Some(mut ui) = c.things.good().find(|t| t.id.as_deref() == Some(name)).and_then(|t| t.ui.clone()) else { return vec![] };
            let mut areas = vec![];
            all_mut(&mut ui, &mut areas);
            let whole = areas.into_iter().enumerate().map(|(n, a)| (n, read(a, at))).filter(|(_, s)| s.section.is_empty());
            whole.filter_map(|(n, s)| Some((format!("{name}/{n}"), core().app(&s.app)?.area(&s.kind)?.clone()))).collect()
        };
        let (a, b) = (parts(&w.from), parts(&w.to));
        let fit = |to: &[(String, AreaKind)], of: &[(String, AreaKind)]| -> Vec<(String, String)> {
            of.iter().flat_map(|x| to.iter().filter(|y| x.1.takes.iter().any(|w| y.1.gives.contains(w))).map(|y| (x.0.clone(), y.0.clone()))).collect()
        };
        let all = Some(fit(&a, &b)).filter(|l| !l.is_empty()).unwrap_or_else(|| fit(&b, &a));
        all.into_iter().for_each(|(x, y)| out.entry(x).or_default().push(y));
    }
    out
}

impl Lent<'_> {
    /// Leaves the places of parts of apps to the shell. True: the mouse is over one.
    pub(super) fn shell(&mut self, ui: &mut Ui, name: &str, parts: &Tiles<Uis>, r: Rect, z: f32, still: bool) -> bool {
        let mut own = parts.clone();
        let mut areas = vec![];
        all_mut(&mut own, &mut areas);
        let mut rects = vec![];
        lie_all(parts, r, 8.0 * z, &mut rects);
        let mut over = false;
        for (n, (a, r)) in areas.into_iter().zip(rects).enumerate() {
            let s = read(a, &self.at);
            let t = th(ui);
            let m = core().app(&s.app);
            let about = m.as_ref().map(|m| {
                let x = m.sections.iter().find(|x| x.name == s.section).map(|x| (x.icon.clone(), x.title.clone()));
                x.or(m.area(&s.kind).map(|a| (a.icon.clone(), a.title.clone()))).unwrap_or((m.icon.clone(), m.title.clone()))
            });
            let Some((icon, title)) = about else {
                missing(ui, r, "panels-top-left", &s.app, "This app isn't here. Its part comes back with it.");
                continue;
            };
            let Some(host) = self.area else {
                // A box in a box only says what it is.
                missing(ui, r, &icon, &title, "Dive into the box to use it.");
                continue;
            };
            if r.width() / z < SMALL.x || r.height() / z < SMALL.y {
                let resp = ui.interact(r, ui.scope_id().with(("small part", name, n)), Sense::click());
                let s = (22.0 * z).min(r.size().min_elem());
                icons::paint_in(ui.painter(), Rect::from_center_size(r.center(), vec2(s, s)), &icon, if resp.hovered() { t.c.text_strong } else { t.c.muted });
                over |= resp.hovered();
                if resp.tip(format!("{title}. This slot is too small for it, so it became an icon. Make it bigger to see what is in it, or click here")).clicked() {
                    self.opens.push(read(a, &self.at));
                }
                continue;
            }
            // Under it, for the moment until it is there.
            icons::paint_in(ui.painter(), Rect::from_center_size(r.center(), vec2(26.0, 26.0) * z), &icon, t.c.faint.gamma_multiply(0.5));
            over |= !still && ui.rect_contains_pointer(r);
            let from = self.came.as_ref().filter(|c| c.0 == name).map_or(0, |c| c.1);
            let whole = if n == 0 { super::visit::whole(parts, &self.at) } else { Value::Null };
            let key = format!("{name}/{n}");
            let follows = self.follows.get(&key).cloned().unwrap_or_default();
            umodo_host::embed(ui, Embed { area: host, key, follows, app: s.app, kind: s.kind, section: s.section, state: s.state, rect: r, clip: ui.clip_rect(), scale: z, still, faint: name.starts_with("guest "), from, whole, at: 0, eye: None });
        }
        over
    }
}

impl Idex {
    /// A part of an app in one of the boxes shows something else now.
    pub(super) fn part_is(&mut self, cx: &mut Cx, area: u64, key: &str, s: Shown) {
        let Some((name, n)) = key.rsplit_once('/').and_then(|(k, n)| Some((k, n.parse::<usize>().ok()?))) else { return };
        if let Some(id) = name.strip_prefix("screen ") {
            // It is always the same drawdoo, but it can have another name now.
            let Some(Surface::Canvas(b)) = self.all.get(&area) else { return };
            let mut space = b.space.borrow_mut();
            let Some(file) = s.state["path"].as_str().map(Path::new).filter(|p| p.starts_with(&space.root)).map(|p| space.called(p)) else { return };
            if !space.canvas().things.good().any(|t| t.id.as_deref() == Some(id) && t.screen.as_ref().is_some_and(|s| *s != file)) {
                return;
            }
            space.quietly(|c| c.things.good_mut().filter(|t| t.id.as_deref() == Some(id)).for_each(|t| t.screen = Some(file.clone())));
        } else if name.starts_with("guest ") {
            self.guest_shows(area, name, n, &s);
        } else if let Some(k) = name.strip_prefix("line ").and_then(|k| k.parse::<u64>().ok()) {
            for l in self.docs.all() {
                let mut l = l.borrow_mut();
                let at = l.doc.folder().to_path_buf();
                let page = &mut l.doc.page;
                let Some(i) = page.index(k) else { continue };
                if let Some(u) = &mut Arc::make_mut(&mut page.blocks[i]).line.ui {
                    let mut areas = vec![];
                    leaves_mut(u, &mut areas);
                    if let Some(a) = areas.get_mut(n) {
                        write(a, &s, &at);
                    }
                }
                page.version += 1;
                break;
            }
        } else if let Some(Surface::Canvas(b)) = self.all.get(&area) {
            let mut space = b.space.borrow_mut();
            let at = space.root.clone();
            space.quietly(|c| {
                if let Some(t) = c.things.good_mut().find(|t| t.id.as_deref() == Some(name)).and_then(|t| t.ui.as_mut()) {
                    let mut areas = vec![];
                    all_mut(t, &mut areas);
                    if let Some(a) = areas.get_mut(n) {
                        write(a, &s, &at);
                    }
                }
            });
        }
        cx.changed(area);
    }
}
