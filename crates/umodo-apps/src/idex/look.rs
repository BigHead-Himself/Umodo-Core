//! How pages look: their theme, their fonts and their width, for one page or for all pages of a space. And what several boxes
//! have in common, which is set for all of them at once.

use super::{Idex, Surface};
use boxcore::canvasview::{Item, What, set};
use boxcore::page::{Page, Sel};
use boxcore::pageview::Style;
use boxcore::space::{Shared, Space};
use egui::Ui;
use metalcore::fonts::Wanted;
use metalcore::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;
use umodo_core::core;
use umodo_formats::types::canvas::Pages;
use umodo_formats::types::common::Infos;
use umodo_formats::types::metal::Fold;
use umodo_formats::types::text::PageHead;
use umodo_host::*;

/// Whose look the controls of a page set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Whose {
    #[default]
    Page,
    Space,
}

/// The look of a space was set from one of its pages. Ctrl+Z there takes it back.
pub(crate) struct Dressed {
    /// How many steps the page had.
    steps: usize,
    was: Pages,
    now: Pages,
    at: Instant,
}

/// What a page says itself.
pub(super) fn said(h: &PageHead) -> Pages {
    Pages { theme: h.theme.clone(), fonts: h.fonts.clone(), width: h.width, ..Default::default() }
}

/// How wide a page is if neither it nor its space says so.
pub(super) fn wide() -> f64 {
    core().settings.get("idex", "wide").as_f64().unwrap_or(760.0)
}

/// The controls of a look: what is said, what holds otherwise, and what the button is called that takes out what is said.
pub(super) struct Dress<'a> {
    pub own: Pages,
    pub under: Pages,
    pub back: &'a str,
    /// In a menu, where all rows end alike. Otherwise it is a part of a bar.
    pub menu: bool,
}

impl Dress<'_> {
    /// Takes out what is said. In a menu it keeps its place while there is nothing to take out.
    fn undo(&self, ui: &mut Ui, on: bool) -> bool {
        (on || self.menu) && ui.add_enabled(on, Btn::new("").icon("undo-2").flat().tip(self.back.to_string())).clicked()
    }

    /// How much room a row of a menu has beside that button.
    fn room(ui: &Ui) -> f32 {
        ui.available_width() - (th(ui).row() + 8.0) - ui.spacing().item_spacing.x
    }

    /// `small`: there is no room for names.
    pub fn theme(&mut self, ui: &mut Ui, small: bool) {
        let usual = Style::of(self.under.theme.as_deref());
        let was = self.own.theme.as_deref().map_or(usual, |n| Style::of(Some(n)));
        let mut now = was;
        let name = |s: &'static str| if small { "" } else { s };
        let both = [(Style::Titles, "heading", name("Titles"), "Titles: boxes look like the parts of a document"), (Style::Panels, "panels-top-left", name("Panels"), "Panels: each box has a header")];
        if self.menu {
            toggle::segments_wide(ui, &mut now, &both, Self::room(ui));
        } else {
            toggle::segments(ui, &mut now, &both);
        }
        if now != was {
            self.own.theme = (now != usual).then(|| now.word().to_string());
        }
        if self.undo(ui, self.own.theme.is_some()) {
            self.own.theme = None;
        }
    }

    pub fn width(&mut self, ui: &mut Ui, long: f32) {
        let usual = self.under.width.unwrap_or_else(wide);
        let was = self.own.width.unwrap_or(usual);
        let mut now = was;
        if long > 0.0 {
            ui.add(Slide::new(&mut now, 300.0, 1600.0).step(20.0).long(long).tip("Width of the text"));
        }
        ui.add(Num::new(&mut now).range(300.0, 2400.0).step(20.0).wide(52.0).tip("Width of the text"));
        if now != was {
            self.own.width = (now != usual).then_some(now);
        }
        if self.undo(ui, self.own.width.is_some()) {
            self.own.width = None;
        }
    }

    /// A row each for text, titles and code.
    pub fn fonts(&mut self, ui: &mut Ui, all: &[String]) {
        let t = th(ui);
        let (mut f, under) = (self.own.fonts.clone().unwrap_or_default(), self.under.fonts.clone().unwrap_or_default());
        // Files count in points of print.
        let print = |points: f32| (points as f64 * 0.75 * 2.0).round() / 2.0;
        let text = f.text.as_deref().or(under.text.as_deref()).and_then(|s| Wanted::read(s).size).map_or(print(t.size.text * 1.08), |s| s as f64);
        let rows = [
            ("Text", "Inter", text, &mut f.text, &under.text),
            ("Titles", "Inter", (text * boxcore::draw::FIRST as f64 * 2.0).round() / 2.0, &mut f.title, &under.title),
            ("Code", "JetBrains Mono", print(t.size.mono), &mut f.mono, &under.mono),
        ];
        let name_wide = 44.0 * t.size.zoom;
        for (title, usual, size, own, under) in rows {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(name_wide, t.row()), egui::Sense::hover());
                metalcore::draw::put(ui.painter(), r, metalcore::draw::line(ui, title, t.font(), t.c.text_2, name_wide), t.c.text_2);
                let read = |s: &Option<String>| Wanted::read(s.as_deref().unwrap_or(""));
                let (a, b) = (read(own), read(under));
                // Titles look like the text if they have no font of their own.
                let name = a.names.first().or(b.names.first()).map_or(usual.to_string(), |n| n.0.clone());
                let was = a.size.or(b.size).map_or(size, |s| s as f64);
                let mut now = was;
                let room = Self::room(ui) - 62.0 - ui.spacing().item_spacing.x;
                let picked = crate::kit::picker(ui, title, &name, "Font", room, || all.iter().map(|n| (n.clone(), n.clone(), "type".to_string(), String::new())).collect());
                ui.add(Num::new(&mut now).range(5.0, 60.0).step(0.5).unit("pt").wide(62.0));
                if picked.is_some() || now != was {
                    let sized = a.size.is_some() || now != was;
                    *own = Some(if sized { format!("{} {now}", picked.unwrap_or(name)) } else { picked.unwrap_or(name) });
                }
                if self.undo(ui, own.is_some()) {
                    *own = None;
                }
            });
        }
        self.own.fonts = (f != Default::default()).then_some(f);
    }

    /// Everything, in a menu.
    pub fn all(&mut self, ui: &mut Ui, fonts: &[String]) {
        ui.set_width(330.0 * th(ui).size.zoom);
        ui.horizontal(|ui| self.theme(ui, false));
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, th(ui).row()), egui::Sense::hover());
            icons::paint(ui.painter(), r.center(), "move-horizontal", 15.0, th(ui).c.text_2);
            let long = Self::room(ui) - 52.0 - ui.spacing().item_spacing.x;
            self.width(ui, long);
        });
        self.fonts(ui, fonts);
    }
}

/// Gives a page another look. What is set bit by bit is one step.
pub(super) fn dress(p: &mut Page, was: &Pages, now: Pages, sel: Sel) {
    let what = if now.theme != was.theme { "Theme" } else if now.width != was.width { "Width of the text" } else { "Fonts" };
    let put = |p: &mut Page| (p.head.theme, p.head.fonts, p.head.width) = (now.theme.clone(), now.fonts.clone(), now.width);
    match what {
        "Theme" => p.change(what, sel, put),
        what => p.slides(what, u64::MAX - what.len() as u64, put),
    }
}

/// Boxes: their pages, each with the lines of those that are in it.
type Boxes = Vec<(Shared, Vec<u64>)>;

/// What a box says that several can have in common.
struct Common {
    tags: Vec<String>,
    stars: u32,
    shut: bool,
    hue: Option<f32>,
}

fn common(p: &Page, key: u64) -> Option<Common> {
    let i = p.index(key)?;
    let l = &p.blocks[i].line;
    let (tags, infos) = if i == 0 { (&p.head.head.tags, &p.head.head.infos) } else { (&l.tags, &l.infos) };
    Some(Common { tags: tags.clone(), stars: infos.0.get("rating").and_then(Value::as_u64).unwrap_or(0) as u32, shut: l.fold == Some(Fold::Closed), hue: l.tint.map(|h| h as f32) })
}

/// Changes the tags and infos of all of them. A page keeps its own in its head.
fn tell(l: &Boxes, what: &str, sel: Sel, f: impl Fn(&mut Vec<String>, &mut Infos)) {
    for (page, keys) in l {
        page.borrow_mut().doc.page.change(what, sel, |p| {
            for i in keys.iter().filter_map(|k| p.index(*k)).collect::<Vec<_>>() {
                if i == 0 {
                    f(&mut p.head.head.tags, &mut p.head.head.infos);
                } else {
                    let b = Arc::make_mut(&mut p.blocks[i]);
                    f(&mut b.line.tags, &mut b.line.infos);
                }
            }
        });
    }
}

fn same<T: PartialEq + Clone>(mut l: impl Iterator<Item = T>) -> Option<T> {
    let first = l.next()?;
    l.all(|x| x == first).then_some(first)
}

impl Idex {
    /// The space that a page is in, as far as its look goes. It is looked for again when the page has another path.
    pub(super) fn home_of(&mut self, area: Area) -> Option<Rc<RefCell<Space>>> {
        let a = self.paper(area)?;
        let path = a.page.borrow().doc.path.clone();
        if a.at != path {
            let root = path.as_deref().and_then(Space::of);
            let space = root.and_then(|r| self.known(&r).ok());
            let a = self.paper(area)?;
            (a.space, a.at) = (space, path);
            a.looks.clear();
            a.again.clear();
        }
        let s = self.paper(area)?.space.clone()?;
        if let Ok(mut s) = s.try_borrow_mut() {
            s.freshen();
        }
        Some(s)
    }

    /// How the pages of the space look that is shown here, or that the page is in.
    pub(super) fn usual(&self, area: Area) -> Pages {
        match self.all.get(&area) {
            Some(Surface::Page(a)) => a.space.as_ref().map(|s| s.borrow().pages()).unwrap_or_default(),
            Some(Surface::Canvas(b)) => b.space.borrow().pages(),
            None => Pages::default(),
        }
    }

    /// All fonts of this device, looked for once.
    pub(super) fn faces(&mut self) -> Rc<Vec<String>> {
        self.side.fonts.get_or_insert_with(|| Rc::new(metalcore::fonts::families())).clone()
    }

    /// Gives all pages of a space another look. Whoever shows one of them draws it again.
    pub(super) fn dress_space(&mut self, cx: &mut Cx, space: &Rc<RefCell<Space>>, now: Pages) {
        space.borrow_mut().dress(|p| *p = now);
        for (a, s) in &self.all {
            if matches!(s, Surface::Page(p) if p.space.as_ref().is_some_and(|s| Rc::ptr_eq(s, space))) || matches!(s, Surface::Canvas(b) if Rc::ptr_eq(&b.space, space)) {
                cx.changed(*a);
            }
        }
    }

    /// The same from one of its pages.
    pub(super) fn dress_all(&mut self, cx: &mut Cx, area: Area, now: Pages) {
        let Some(a) = self.paper(area) else { return };
        let Some(space) = a.space.clone() else { return };
        let (was, steps) = (space.borrow().pages(), a.page.borrow().doc.page.steps());
        a.again.clear();
        match a.looks.last_mut() {
            Some(l) if l.steps == steps && l.at.elapsed().as_secs_f32() < 1.0 && now.theme == was.theme => (l.now, l.at) = (now.clone(), Instant::now()),
            _ => a.looks.push(Dressed { steps, was, now: now.clone(), at: Instant::now() }),
        }
        self.dress_space(cx, &space, now);
    }

    /// The last thing that was done on this page may be the look of its whole space. False: it was something else.
    pub(super) fn undress(&mut self, cx: &mut Cx, area: Area, forth: bool) -> bool {
        let Some(a) = self.paper(area) else { return false };
        let steps = a.page.borrow().doc.page.steps();
        let (from, to) = if forth { (&mut a.again, &mut a.looks) } else { (&mut a.looks, &mut a.again) };
        let Some(space) = a.space.clone().filter(|_| from.last().is_some_and(|l| l.steps == steps)) else { return false };
        let l = from.pop().unwrap();
        let now = if forth { l.now.clone() } else { l.was.clone() };
        to.push(l);
        self.dress_space(cx, &space, now);
        true
    }

    /// The section "Box" for several of them: what they have in common. What is set counts for all. False: it is one, or none.
    pub(super) fn several(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) -> bool {
        let mut l: Boxes = vec![];
        let mut put = |page: Shared, key: u64| match l.iter_mut().find(|x| Rc::ptr_eq(&x.0, &page)) { Some(x) => x.1.push(key), None => l.push((page, vec![key])) };
        let (mut items, mut sel): (Vec<Item>, Sel) = (vec![], Sel::default());
        match self.all.get(&area) {
            Some(Surface::Canvas(b)) => {
                items = b.view.chosen().iter().filter_map(|n| b.view.item(n)).cloned().collect();
                for p in items.iter().filter_map(|i| b.view.place(&i.name)) {
                    put(p.page, p.key);
                }
                if items.len() < 2 {
                    return false;
                }
            }
            Some(Surface::Page(a)) => {
                sel = a.view.edit.sel;
                let p = &a.page.borrow().doc.page;
                let at = p.touched(sel);
                let of: Vec<u64> = p.boxes().iter().filter(|b| b.own.start < at.end && at.start < b.own.end).map(|b| b.key).collect();
                if sel.is_empty() || of.len() < 2 {
                    return false;
                }
                of.into_iter().for_each(|k| put(a.page.clone(), k));
            }
            None => return false,
        }
        let all: Vec<Common> = l.iter().flat_map(|(p, keys)| { let p = p.borrow(); keys.iter().filter_map(|k| common(&p.doc.page, *k)).collect::<Vec<_>>() }).collect();
        let n = items.len().max(all.len());
        ui.vertical_centered(|ui| ui.faint(&format!("{n} boxes")).tip("What is set here counts for all of them"));
        let mut did = false;
        if !all.is_empty() {
            let shared: Vec<String> = all[0].tags.iter().filter(|t| all.iter().all(|c| c.tags.contains(t))).cloned().collect();
            let mut tags = shared.clone();
            if (Tags { faint: "Tags of all of them", known: &[], hue: None }).show(ui, &mut tags) {
                tell(&l, "Tags", sel, |own, _| {
                    own.retain(|t| tags.contains(t) || !shared.contains(t));
                    let new: Vec<String> = tags.iter().filter(|t| !own.contains(t)).cloned().collect();
                    own.extend(new);
                });
                did = true;
            }
            let was = same(all.iter().map(|c| c.stars));
            let mut stars = was.unwrap_or(0);
            if toggle::rate(ui, &mut stars, 5).tip(if was.is_some() { "Rating" } else { "Rating. Now they have different ones" }).changed() {
                tell(&l, "Rating", sel, |_, i| i.put("rating", if stars == 0 { Value::Null } else { json!(stars) }));
                did = true;
            }
        }
        nest("brush", "Look").show(ui, |ui| {
            // No color is lit as long as they have different ones.
            let mut hue = if items.is_empty() { same(all.iter().map(|c| c.hue)) } else { same(items.iter().map(|i| i.tint)) }.unwrap_or(Some(-1.0));
            if super::side::hues(ui, &mut hue) {
                match self.all.get_mut(&area) {
                    Some(Surface::Canvas(b)) => b.view.tint(&mut b.space.borrow_mut(), &items.iter().map(|i| i.name.clone()).collect::<Vec<_>>(), hue),
                    _ => l.iter().for_each(|(p, keys)| p.borrow_mut().doc.page.change("Color", sel, |p| p.blocks.iter_mut().filter(|b| keys.contains(&b.key)).for_each(|b| Arc::make_mut(b).line.tint = hue.map(|h| h as f64)))),
                }
                did = true;
            }
            // The first line of a page is all of it.
            let lines: Vec<&(Shared, Vec<u64>)> = l.iter().filter(|(p, keys)| keys.iter().any(|k| p.borrow().doc.page.index(*k) != Some(0))).collect();
            if !lines.is_empty() {
                let mut shut = same(all.iter().map(|c| c.shut));
                if toggle::check_all(ui, &mut shut, "Folded away at first").clicked() {
                    let fold = (shut == Some(true)).then_some(Fold::Closed);
                    for (p, keys) in lines {
                        p.borrow_mut().doc.page.change("Folded away at first", sel, |p| p.blocks.iter_mut().skip(1).filter(|b| keys.contains(&b.key)).for_each(|b| Arc::make_mut(b).line.fold = fold));
                    }
                    did = true;
                }
            }
        });
        if let Some(Surface::Canvas(b)) = self.all.get_mut(&area) {
            nest("ruler", "Size").show(ui, |ui| did |= sizes(ui, &items, &mut b.space.borrow_mut()));
        }
        if did {
            cx.changed(area);
        }
        true
    }
}

/// How large several boxes of a canvas are.
fn sizes(ui: &mut Ui, l: &[Item], s: &mut Space) -> bool {
    // Boxes are as high as what is in them, until somebody says how high. All else has a height.
    let grows = |i: &Item| matches!(i.what, What::Box | What::File);
    let high = |i: &Item| if i.is_fixed() || !grows(i) { i.r.height().round() as f64 } else { 0.0 };
    let one = |f: &dyn Fn(&Item) -> f32| { let v = same(l.iter().map(|i| f(i).round())); (v.unwrap_or_else(|| f(&l[0]).round()), v.is_none()) };
    let mut did = false;
    let mut put = |s: &mut Space, f: &dyn Fn(&Item) -> [f64; 2]| {
        s.slide("Size of boxes", |c| l.iter().for_each(|i| set(c, i, |t| t.size = Some(f(i)))));
        did = true;
    };
    let (mut w, differ) = one(&|i| i.r.width());
    if Setv::new("", "Width").mixed(differ).number(ui, &mut w, 60.0..=4000.0, 10.0, "") {
        put(s, &|i| [w as f64, high(i)]);
    }
    if l.iter().any(grows) {
        let mut fit = same(l.iter().filter(|i| grows(i)).map(|i| !i.is_fixed()));
        if toggle::check_all(ui, &mut fit, "As high as what is in it").clicked() {
            put(s, &|i| [i.r.width().round() as f64, if grows(i) && fit == Some(true) { 0.0 } else { i.r.height().round() as f64 }]);
        }
    }
    if l.iter().all(|i| high(i) > 0.0) {
        let (mut h, differ) = one(&|i| i.r.height());
        if Setv::new("", "Height").mixed(differ).number(ui, &mut h, 30.0..=4000.0, 10.0, "") {
            put(s, &|i| [i.r.width().round() as f64, h as f64]);
        }
    }
    did
}
