//! What there is to know about a thing: what it looks like, and its infos.

use crate::explorer::{Did, Edit, Explorer, pretty};
use umodo_sdk::explore::{InfoKind, Item, Shown};
use crate::source::{Relation, Tree, plain};
use egui::{Id, Rect, ScrollArea, Sense, Ui, UiBuilder, pos2, vec2};
use metalcore::draw::{line, put, wheel};
use metalcore::{Btn, Col, Field, HeadDid, Metal, Node, Num, Outline, Tips, Twig, icons, outline, pop, show, th};
use serde_json::Value as Json;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use umodo_formats::time::Now;
use umodo_host::{Cx, How};

/// The state of the preview and of the infos.
pub(crate) struct Know {
    /// What stays in the preview, whatever else is clicked.
    seen: Option<Vec<String>>,
    /// The same for the infos.
    spied: Option<Vec<String>>,
    find: String,
    /// How many links away infos may be. 1: its own.
    depth: u32,
    /// Where an info comes from is shown too.
    from: bool,
    wide: [f32; 3],
    sort: Option<(String, bool)>,
    /// Branches that aren't as they are at first.
    turned: HashSet<String>,
    /// An info that somebody gives to a thing: its name and its value.
    new: (String, String),
    /// Infos without a value that somebody wants to write.
    empty: Vec<String>,
    /// The one that was added last, until it is there and in sight.
    fresh: Option<String>,
    /// What things are linked with, and the state of the source that this is from.
    links: RefCell<HashMap<String, (u64, Rc<Linked>)>>,
}

type Linked = Vec<(Relation, Item)>;

impl Default for Know {
    fn default() -> Know {
        Know { seen: None, spied: None, find: String::new(), depth: 2, from: false, wide: [0.0; 3], sort: None, turned: HashSet::new(), new: Default::default(), empty: vec![], fresh: None, links: Default::default() }
    }
}

/// A row of the infos.
enum Bit {
    /// Things of a kind that this one is linked with, and how many there are.
    Branch(&'static str, usize),
    Linked(Box<Item>),
    /// Of which thing, what, and whether several of them differ.
    Info(Box<Item>, InfoKind, bool),
}

struct Line {
    depth: usize,
    key: String,
    open: Option<bool>,
    bit: Bit,
}

const LINKS: [(Relation, &str, &str); 4] = [(Relation::Parent, "Parents", "arrow-up"), (Relation::Child, "Children", "arrow-down"), (Relation::Sibling, "Siblings", "arrow-left-right"), (Relation::Relative, "Links", "link")];

impl Explorer {
    /// The things that a section is about: those that are kept, those that are selected, or the active one.
    fn known(&self, kept: &Option<Vec<String>>) -> Vec<Item> {
        match kept {
            Some(l) => l.iter().filter_map(|id| self.source.get(id)).collect(),
            None if self.selected.len() > 1 => {
                let mut l: Vec<Item> = self.selected.iter().take(2000).filter_map(|id| self.source.get(id)).collect();
                // The one that was clicked last comes first.
                if let Some(n) = self.active.as_ref().and_then(|a| l.iter().position(|i| i.id == a.id)) {
                    l.swap(0, n);
                }
                l
            }
            None => self.active.iter().cloned().collect(),
        }
    }

    /// What is at the end of the header of a section. False: nothing.
    pub fn section_head(&mut self, ui: &mut Ui, name: &str) -> bool {
        let now = match name { "preview" => &self.know.seen, "spy" => &self.know.spied, _ => return false };
        let l: Vec<String> = self.known(now).into_iter().map(|i| i.id).collect();
        let mut on = now.is_some();
        let tip = if on { "It follows what is selected again" } else { "Keeps this item, whatever else is clicked" };
        if ui.add_enabled_ui(on || !l.is_empty(), |ui| metalcore::button::padlock(ui, &mut on, tip)).inner.clicked() {
            let to = on.then_some(l);
            if name == "spy" { self.know.spied = to } else { self.know.seen = to }
        }
        true
    }

    /// The thing stays in the preview, or the preview follows what is selected again.
    pub(crate) fn keep_seen(&mut self, cx: &mut Cx) {
        if self.know.seen.take().is_some() {
            return cx.toast("lock-open", "The preview follows what is selected again");
        }
        let l: Vec<String> = self.known(&None).into_iter().map(|i| i.id).collect();
        if !l.is_empty() {
            cx.toast("lock", if l.len() == 1 { "It stays in the preview".to_string() } else { "They stay in the preview".into() });
            self.know.seen = Some(l);
        }
    }

    // ---- What it looks like.

    /// What is selected, as large as it fits, and below it what counts.
    pub fn preview(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let kept = self.know.seen.take();
        let l = self.known(&kept);
        self.know.seen = kept.filter(|_| !l.is_empty());
        match &l[..] {
            [] => self.look_at_all(ui, cx),
            [i] => self.look_at(ui, cx, i),
            _ => self.look_at_many(ui, cx, &l),
        }
    }

    /// The place for the content, and what is below it: as high as it was the last time.
    fn above(&self, ui: &mut Ui, id: Id, below: impl FnOnce(&mut Ui)) -> Rect {
        let was: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(80.0);
        let wide = ui.available_width();
        let room = ui.available_height();
        // In a pop-up it is about as high as it is wide.
        let high = (if room > 3000.0 { wide * 0.8 } else { room - was - 6.0 }).max(60.0);
        let (r, _) = ui.allocate_exact_size(vec2(wide, high), Sense::hover());
        let from = ui.cursor().min.y;
        ui.spacing_mut().item_spacing.y = 4.0;
        below(ui);
        let is = ui.min_rect().max.y - from;
        if (is - was).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(id, is));
            ui.ctx().request_discard("the preview has another height");
        }
        r
    }

    /// What a thing looks like.
    pub fn look_at(&mut self, ui: &mut Ui, cx: &mut Cx, i: &Item) {
        let t = th(ui);
        let now = cx.now();
        let id = ui.scope_id().with("preview-below");
        let mut open = false;
        let mut menu = None;
        let plays = self.plays(ui, cx, i);
        let mut did = vec![];
        let infos = self.source.infos(&i.kind);
        let place = ui.available_rect_before_wrap();
        let r = {
            let facts: Vec<String> = infos.iter().filter(|k| !matches!(k.name.as_str(), "about" | "folder" | "tags" | "rating") && !matches!(k.shown, Shown::Color)).filter_map(|k| {
                let v = i.get(&k.name);
                let s = k.say(&v, &now);
                (!s.is_empty()).then(|| if matches!(k.shown, Shown::Size | Shown::Duration | Shown::Keys) || matches!(&k.shown, Shown::Number(u) if !u.is_empty()) || k.name == "kind" { s } else { format!("{}: {s}", k.title) })
            }).take(7).collect();
            let about = i.text("about").to_string();
            self.above(ui, id, |ui| {
                if let Some(p) = &plays {
                    did = crate::plays::strip(ui, p);
                }
                ui.vertical_centered(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&i.title).font(t.strong()).color(t.c.text_strong)).wrap());
                    if !about.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(&about).font(t.font()).color(t.c.text)).wrap());
                    }
                    if !facts.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(facts.join(", ")).font(t.small()).color(t.c.muted)).wrap());
                    }
                });
                ui.horizontal(|ui| {
                    let dots = Btn::new("").icon("ellipsis");
                    let w = ui.available_width() - dots.needs(ui) - 4.0;
                    ui.spacing_mut().item_spacing.x = 4.0;
                    open = ui.add(Btn::new("Open").icon("square-arrow-out-up-right").wide(w).tip("Opens it in its app").hot("E")).clicked();
                    menu = Some(ui.add(dots.tip("More actions")));
                });
            })
        };
        let r = r.intersect(place);
        if open {
            self.did.push(Did::Open(i.clone(), How::Best));
        }
        if let Some(m) = menu {
            let i = i.clone();
            pop::menu(&m, |ui| self.item_rows(ui, &i));
        }
        let mut inner = ui.new_child(UiBuilder::new().id_salt("content").max_rect(r));
        inner.set_clip_rect(r.intersect(ui.clip_rect()));
        if ui.rect_contains_pointer(place) {
            cx.context("explorer:over-preview");
        }
        if let Some(p) = &plays {
            self.played(did);
            let resp = self.stage(&mut inner, r, i, p);
            pop::context_menu(&resp, |ui| self.item_rows(ui, &i.clone()));
            return;
        }
        if let Some(l) = self.look.clone() && l(&mut inner, i) {
            return;
        }
        let c = i.hue.map_or(t.c.text_2, |h| t.hue(h));
        if i.picture.is_none() {
            self.picture(&inner, r, i, c, (r.height() * 0.5).min(r.width() * 0.4).clamp(30.0, 110.0));
            return;
        }
        // A picture can be looked at closely: the wheel makes it larger, dragging moves it, two clicks bring all of it back.
        let key = Id::unique(("closer", ui.scope_id(), &i.id));
        let (mut zoom, mut by): (f32, egui::Vec2) = ui.data(|d| d.get_temp(key)).unwrap_or((1.0, vec2(0.0, 0.0)));
        let resp = inner.interact(r, key, Sense::click_and_drag());
        let steps = wheel(&inner, &resp);
        if steps != 0.0 {
            let was = zoom;
            zoom = (zoom * 1.2f32.powf(steps)).clamp(1.0, 24.0);
            if let Some(p) = resp.hover_pos() {
                let from = p - r.center() - by;
                by -= from * (zoom / was - 1.0);
            }
        }
        by += resp.drag_delta();
        if resp.double_clicked() || zoom <= 1.0 {
            (zoom, by) = (1.0, vec2(0.0, 0.0));
        }
        let most = r.size() * (zoom - 1.0) / 2.0;
        by = by.clamp(-most, most);
        ui.data_mut(|d| d.insert_temp(key, (zoom, by)));
        if zoom > 1.0 && resp.hovered() {
            ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        self.picture(&inner, Rect::from_center_size(r.center() + by, r.size() * zoom), i, c, 56.0);
        pop::context_menu(&resp, |ui| self.item_rows(ui, &i.clone()));
    }

    /// Several things: a small grid of them.
    fn look_at_many(&mut self, ui: &mut Ui, cx: &mut Cx, l: &[Item]) {
        let t = th(ui);
        let sums = self.sums(cx);
        let place = ui.available_rect_before_wrap();
        let r = self.above(ui, ui.scope_id().with("preview-many"), |ui| {
            ui.vertical_centered(|ui| {
                ui.strong_text(&format!("{} things", l.len()));
                if !sums.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(sums.join(", ")).font(t.small()).color(t.c.muted)).wrap());
                }
            });
        }).intersect(place);
        let n = l.len().min(36);
        let cols = ((n as f32 * r.width() / r.height().max(1.0)).sqrt().ceil() as usize).clamp(1, n);
        let rows = n.div_ceil(cols);
        // Not higher than wide, so that each name is right below its picture, and all of them together are in the middle.
        let wide = r.width() / cols as f32;
        let cell = vec2(wide, (r.height() / rows as f32).min(wide.min(180.0) + t.size.small * 1.5));
        let top = r.center().y - rows as f32 * cell.y / 2.0;
        for (k, i) in l.iter().take(n).enumerate() {
            // The last row is in the middle too.
            let last = if k / cols == rows - 1 { n - (rows - 1) * cols } else { cols };
            let x = r.center().x + (k % cols) as f32 * cell.x - last as f32 * cell.x / 2.0;
            let q = Rect::from_min_size(pos2(x, top + (k / cols) as f32 * cell.y), cell).shrink(3.0);
            let resp = ui.interact(q, Id::unique(("many", ui.scope_id(), &i.id)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(q, t.round(), t.c.row_hover);
            }
            let name = if cell.y > 62.0 { t.size.small * 1.5 } else { 0.0 };
            let c = i.hue.map_or(t.c.text_2, |h| t.hue(h));
            self.picture(ui, q.shrink(2.0).with_max_y(q.max.y - name), i, c, (cell.x.min(cell.y - name) * 0.55).clamp(12.0, 48.0));
            if name > 0.0 {
                let g = line(ui, &i.title, t.small(), t.c.text, q.width() - 4.0);
                let w = g.size().x;
                put(ui.painter(), Rect::from_min_max(pos2(q.center().x - w / 2.0, q.max.y - name), q.max), g, t.c.text);
            }
            if resp.clicked() {
                self.pick(&i.id);
            }
            resp.tip(&i.title);
        }
    }

    /// Nothing is selected: the place that is shown, or the search.
    fn look_at_all(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let t = th(ui);
        // The folder itself is a thing too, if whoever has the things knows it.
        if self.ask.tree == Tree::Folders && !self.ask.at.is_empty() && self.ask.find.trim().is_empty() && self.active_filters() == 0 && let Some(i) = self.source.get(&self.ask.at) {
            return self.look_at(ui, cx, &i);
        }
        let now = self.kind();
        let kind = self.source.kinds().into_iter().find(|k| k.name == now);
        let find = self.ask.find.trim();
        let (icon, title) = if !find.is_empty() {
            ("search".to_string(), find.to_string())
        } else if !self.ask.at.is_empty() {
            (self.ask.tree.icon().to_string(), self.ask.at.rsplit('/').next().unwrap_or("").to_string())
        } else {
            kind.map_or(("search".into(), "Everything".into()), |k| (k.icon, k.title))
        };
        let n = self.total();
        let mut l = vec![format!("{n} thing{}", if n == 1 { "" } else { "s" })];
        l.extend(self.sums(cx));
        let place = ui.available_rect_before_wrap();
        let r = self.above(ui, ui.scope_id().with("preview-all"), |ui| {
            ui.vertical_centered(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(&title).font(t.strong()).color(t.c.text_strong)).wrap());
                ui.add(egui::Label::new(egui::RichText::new(l.join(", ")).font(t.small()).color(t.c.muted)).wrap());
            });
        }).intersect(place);
        icons::paint(ui.painter(), r.center(), &icon, (r.height() * 0.4).min(r.width() * 0.35).clamp(24.0, 96.0), t.c.faint);
    }

    /// What the things that are selected, or all of them, add up to: their sizes, how long they take.
    fn sums(&mut self, cx: &Cx) -> Vec<String> {
        let now = cx.now();
        let l: Vec<InfoKind> = self.source.infos(&self.kind()).into_iter().filter(|k| matches!(k.shown, Shown::Size | Shown::Duration) || matches!(&k.shown, Shown::Number(u) if !u.is_empty() && u != "px" && u != "%" && !u.contains('/'))).take(4).collect();
        l.into_iter().filter_map(|k| Some(self.total_of(&k, "sum", &now)).filter(|s| !s.is_empty())).collect()
    }

    // ---- Its infos.

    pub(crate) fn spy(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let t = th(ui);
        let now = cx.now();
        let mut w = std::mem::take(&mut self.know);
        let l = self.known(&w.spied);
        let Some(i) = l.first().cloned() else {
            w.spied = None;
            self.know = w;
            show::nothing(ui, "info", "Nothing is selected", "Its infos are shown here.");
            return;
        };
        ui.spacing_mut().item_spacing.y = 5.0;
        // What it is about, in the middle.
        let title = if l.len() > 1 { format!("{} things", l.len()) } else { i.title.clone() };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), t.row()), Sense::hover());
        let size = t.row() * 0.8;
        let g = line(ui, &title, t.strong(), t.c.text_strong, r.width() - size - 14.0);
        let x = r.center().x - (g.size().x + size + 5.0) / 2.0;
        let c = i.hue.map_or(t.c.text_2, |h| t.hue(h));
        if l.len() > 1 {
            icons::paint(ui.painter(), pos2(x + size / 2.0, r.center().y), "layers", size * 0.75, t.c.text_2);
        } else {
            self.picture(ui, Rect::from_center_size(pos2(x + size / 2.0, r.center().y), vec2(size, size)), &i, c, size * 0.75);
        }
        let cut = g.elided;
        put(ui.painter(), Rect::from_min_max(pos2(x + size + 5.0, r.min.y), r.max), g, t.c.text_strong);
        if cut {
            resp.tip(&title);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let add = Btn::new("").icon("plus").tip("Add info");
            let wide = ui.available_width() - add.needs(ui) - 62.0;
            Field::new(&mut w.find).icon("search").faint("Search infos").clear().wide(wide).show(ui);
            ui.add(Num::new(&mut w.depth).range(1.0, 5.0).wide(54.0).tip("Depth: how many links away infos may be. 1 is only its own"));
            let b = ui.add(add);
            pop::panel(&b, |ui| self.add_info(ui, &mut w, &l, &now));
        });
        let words: Vec<String> = w.find.to_lowercase().split_whitespace().map(String::from).collect();
        let mut rows = vec![];
        self.lines(&l, &i.id, 0, w.depth.max(1), &words, &w, &now, &mut rows);
        // Columns that nobody has sized share the room, so that all of them can be seen.
        let room = ui.available_width();
        let parts = if w.from { [0.0, 0.34, 0.22] } else { [0.0, 0.47, 0.0] };
        let wide = |n: usize| if w.wide[n] > 0.0 { w.wide[n] } else { (room * parts[n]).clamp(56.0, 260.0) };
        let mut cols = vec![Col::new("info", "", "Info", wide(0)), Col::new("value", "", "Value", wide(1))];
        if w.from {
            cols.push(Col::new("from", "", "From", wide(2)).tip("Which app, plugin or person it comes from"));
        }
        if rows.is_empty() {
            ui.vertical_centered(|ui| ui.faint(if words.is_empty() { "Nothing is known about it yet." } else { "Nothing is called so." }));
        }
        let twigs: Vec<Twig> = rows.iter().map(|r| Twig { depth: r.depth, arrow: r.open.is_some() }).collect();
        let mut turn: Option<String> = None;
        let mut go: Option<String> = None;
        let mut from = w.from;
        let sort = w.sort.clone();
        let ids: Vec<String> = l.iter().map(|i| i.id.clone()).collect();
        let id = ui.scope_id().with("spy");
        let fresh = w.fresh.as_ref().and_then(|n| rows.iter().position(|r| r.depth == 0 && matches!(&r.bit, Bit::Info(_, k, _) if k.name == *n)));
        if fresh.is_some() {
            w.fresh = None;
        }
        let out = Outline::new(id, &cols).row(t.row()).reveal(fresh).sort(sort.as_ref().map(|s| (s.0.as_str(), s.1))).show(ui, &twigs, |ui, s| {
            let row = &rows[s.n];
            let over = ui.rect_contains_pointer(s.all) && ui.ctx().dragged_id().is_none();
            let node = |ui: &mut Ui, icon: &str, c, title: &str, ink| Node { open: row.open, icon, color: c, title, ink, font: t.font() }.paint(ui, s.name);
            match &row.bit {
                Bit::Branch(name, n) => {
                    let resp = ui.interact(s.open, Id::unique(("spy-branch", ui.scope_id(), &row.key)), Sense::click());
                    outline::row_back(ui, &t, s.all, false, over);
                    let icon = LINKS.iter().find(|x| x.1 == *name).map_or("link", |x| x.2);
                    node(ui, icon, t.c.muted, name, t.c.text_2);
                    if let Some(r) = s.cells.first() {
                        let said = if *n < 200 { n.to_string() } else { "200 and more".to_string() };
                        outline::cell(ui, *r, &said, t.small(), t.c.muted);
                    }
                    if resp.clicked() {
                        turn = Some(row.key.clone());
                    }
                }
                Bit::Linked(x) => {
                    let resp = ui.interact(s.open, Id::unique(("spy-linked", ui.scope_id(), &row.key)), Sense::click());
                    outline::row_back(ui, &t, s.all, false, over);
                    let (_, cut) = node(ui, &x.icon, x.hue.map_or(t.c.text_2, |h| t.hue(h)), &x.title, t.c.text);
                    if let Some(r) = s.cells.first() {
                        outline::cell(ui, *r, &pretty(&x.kind), t.small(), t.c.muted);
                    }
                    if resp.clicked() {
                        if resp.interact_pointer_pos().is_some_and(|p| p.x < s.arrow().max.x) { turn = Some(row.key.clone()) } else { go = Some(x.id.clone()) }
                    }
                    let tip = if cut { format!("{}\nA click goes there", x.title) } else { "A click goes there".to_string() };
                    pop::context_menu(&resp, |ui| self.item_rows(ui, x));
                    resp.tip(tip);
                }
                Bit::Info(x, k, mixed) => {
                    let resp = ui.interact(s.open, Id::unique(("spy-info", ui.scope_id(), &row.key)), Sense::click());
                    outline::row_back(ui, &t, s.all, false, over);
                    let icon = if k.icon.is_empty() { "dot" } else { &k.icon };
                    node(ui, icon, t.c.muted, &k.title, t.c.text_2);
                    let v = x.get(&k.name);
                    let said = k.say(&v, &now);
                    let all: Vec<String> = if row.depth == 0 { ids.clone() } else { vec![x.id.clone()] };
                    if let Some(r) = s.cells.first() {
                        let editing = self.edit.as_ref().is_some_and(|e| e.id == x.id && e.info == k.name);
                        if *mixed && !editing {
                            outline::cell(ui, *r, "Different", t.small(), t.c.faint);
                        } else {
                            ui.scope(|ui| {
                                if !k.edit {
                                    ui.multiply_opacity(0.75);
                                }
                                self.info(ui, &t, *r, k, x, true, &now, true);
                            });
                        }
                    }
                    if let Some(r) = s.cells.get(1) {
                        outline::cell(ui, *r, if k.from.is_empty() { "Umodo" } else { &k.from }, t.small(), t.c.muted);
                    }
                    let mut edit = resp.double_clicked() && k.edit;
                    let shown = self.columns().iter().any(|c| c.0.name == k.name);
                    pop::context_menu(&resp, |ui| {
                        pop::menu_title(ui, &k.title);
                        if ui.add_enabled_ui(k.edit, |ui| pop::menu_item(ui, "pencil", "Change", "")).inner.clicked() { edit = true }
                        if ui.add_enabled_ui(!said.is_empty(), |ui| pop::menu_item(ui, "copy", "Copy the value", "")).inner.clicked() {
                            self.did.push(Did::Act("copy-text".into(), vec![Item { title: said.clone(), ..Default::default() }]));
                        }
                        if row.depth == 0 && pop::menu_check(ui, shown, "Shown in the results", "").clicked() { self.turn_column(&k.name) }
                        if !said.is_empty() && !v.is_array() && pop::menu_item(ui, "funnel", "Only things with this value", "").clicked() {
                            self.ask.set_want(&k.name, crate::Want::one_of(&[plain(&v)]));
                            self.did.push(Did::Changed);
                        }
                        if k.edit && !v.is_null() {
                            pop::menu_line(ui);
                            if pop::menu_danger(ui, "x", "Take it away", "").clicked() { self.did.push(Did::Set(all.clone(), k.name.clone(), Json::Null)) }
                        }
                    });
                    if edit {
                        let text = if *mixed { String::new() } else if v.is_array() { x.list(&k.name).join(", ") } else if matches!(k.shown, Shown::Time) { plain(&v) } else if v.is_null() { String::new() } else { said.clone() };
                        self.edit = Some(Edit { id: x.id.clone(), info: k.name.clone(), text, fresh: true, also: all });
                    }
                    let what = if *mixed { "They have different values" } else { said.as_str() };
                    let how = if !k.edit { "\nIt can't be changed here" } else if ids.len() > 1 && row.depth == 0 { "\nA double click changes it for all of them" } else { "\nA double click changes it" };
                    let about = if k.about.is_empty() { String::new() } else { format!("\n{}", k.about) };
                    resp.tip_head(icon, &k.title, format!("{what}{about}{how}"));
                }
            }
        }, |r, _| {
            pop::context_menu(r, |ui| {
                pop::menu_title(ui, "Columns");
                if pop::menu_check(ui, from, "From", "").clicked() {
                    from = !from;
                }
            });
        });
        w.from = from;
        match out.did {
            Some(HeadDid::Sort(n)) => {
                let by = cols[n].name.clone();
                w.sort = match w.sort.take() { Some((s, false)) if s == by => Some((s, true)), Some((s, true)) if s == by => None, _ => Some((by, false)) };
            }
            Some(HeadDid::Size(n, x)) if n < 3 => w.wide[n] = x,
            _ => {}
        }
        if let Some(k) = turn && !w.turned.remove(&k) {
            w.turned.insert(k);
        }
        self.know = w;
        if let Some(id) = go {
            self.go_to_item(&id);
        }
    }

    /// The infos of things, those that they are linked with, and what is known of those.
    #[allow(clippy::too_many_arguments)]
    fn lines(&self, l: &[Item], at: &str, depth: usize, links: u32, words: &[String], w: &Know, now: &Now, out: &mut Vec<Line>) {
        let i = &l[0];
        let mut infos = self.source.infos(&i.kind);
        // What is known of it without being an info of its type.
        for (name, _) in &i.infos {
            if !infos.iter().any(|k| k.name == *name) {
                infos.push(InfoKind::text(name, &pretty(name), "dot"));
            }
        }
        for (name, title, icon) in [("kind", "Type", "shapes"), ("folder", "Folder", "folder")] {
            if !infos.iter().any(|k| k.name == name) && !plain(&i.get(name)).is_empty() {
                infos.push(InfoKind::text(name, title, icon));
            }
        }
        // What only some of them could have isn't something that they have in common.
        for other in l.iter().skip(1).map(|x| &x.kind).collect::<HashSet<_>>().into_iter().filter(|k| **k != i.kind) {
            let theirs = self.source.infos(other);
            infos.retain(|k| matches!(k.name.as_str(), "kind" | "folder") || theirs.iter().any(|x| x.name == k.name));
        }
        let fits = |k: &InfoKind, v: &Json| { let s = format!("{} {}", k.title, k.say(v, now)).to_lowercase(); words.iter().all(|w| s.contains(w.as_str())) };
        let mut rows: Vec<(InfoKind, bool, String)> = infos.into_iter().filter_map(|k| {
            let v = i.get(&k.name);
            let mixed = l.iter().skip(1).any(|x| x.get(&k.name) != v);
            // Of those that it doesn't have, only what is usual for its type: the others are under "Add info".
            let there = !v.is_null() || mixed || depth == 0 && (k.edit && !matches!(k.icon.as_str(), "" | "dot") || w.empty.contains(&k.name));
            (there && fits(&k, &v)).then(|| { let s = if mixed { String::new() } else { k.say(&v, now) }; (k, mixed, s) })
        }).collect();
        if let Some((by, down)) = &w.sort {
            use umodo_formats::query::natural;
            rows.sort_by(|a, b| {
                let o = match by.as_str() { "value" => natural(&a.2, &b.2), "from" => a.0.from.cmp(&b.0.from), _ => natural(&a.0.title.to_lowercase(), &b.0.title.to_lowercase()) };
                if *down { o.reverse() } else { o }
            });
        } else {
            rows.sort_by_key(|r| !r.1 && r.2.is_empty());
        }
        out.extend(rows.into_iter().map(|(k, mixed, _)| Line { depth, key: format!("{at}/{}", k.name), open: None, bit: Bit::Info(Box::new(i.clone()), k, mixed) }));
        if links < 2 || l.len() > 1 || depth > 8 {
            return;
        }
        let linked = {
            let mark = self.source.mark();
            let mut m = w.links.borrow_mut();
            match m.get(&i.id) {
                Some(l) if l.0 == mark => l.1.clone(),
                _ => {
                    if m.len() > 100 {
                        m.clear();
                    }
                    let l = Rc::new(self.source.linked(&i.id));
                    m.insert(i.id.clone(), (mark, l.clone()));
                    l
                }
            }
        };
        for (rel, name, _) in LINKS {
            let l: Vec<&Item> = linked.iter().filter(|x| x.0 == rel).map(|x| &x.1).collect();
            if l.is_empty() {
                continue;
            }
            let key = format!("{at}/{name}");
            // At first the branches are open and the things in them closed. While searching, what was found is in sight.
            let open = !words.is_empty() || !w.turned.contains(&key);
            let mark = out.len();
            out.push(Line { depth, key: key.clone(), open: Some(open), bit: Bit::Branch(name, l.len()) });
            if open {
                for x in l.into_iter().take(200) {
                    let key = format!("{key}/{}", x.id);
                    let named = words.iter().all(|w| x.title.to_lowercase().contains(w.as_str()));
                    let open = !words.is_empty() && !named || w.turned.contains(&key);
                    let from = out.len();
                    out.push(Line { depth: depth + 1, key: key.clone(), open: Some(open), bit: Bit::Linked(Box::new(x.clone())) });
                    if open {
                        self.lines(std::slice::from_ref(x), &key, depth + 2, links - 1, if named { &[] } else { words }, w, now, out);
                        if !words.is_empty() && !named && out.len() == from + 1 {
                            out.pop();
                        }
                    }
                }
            }
            if !words.is_empty() && out.len() == mark + 1 {
                out.pop();
            }
        }
    }

    /// An info that things don't have yet, or one with a name of one's own.
    fn add_info(&mut self, ui: &mut Ui, w: &mut Know, l: &[Item], now: &Now) {
        ui.set_width(250.0);
        ui.spacing_mut().item_spacing.y = 5.0;
        pop::menu_title(ui, "Add info");
        let i = &l[0];
        let ids: Vec<String> = l.iter().map(|i| i.id.clone()).collect();
        let free: Vec<InfoKind> = self.source.infos(&i.kind).into_iter().filter(|k| k.edit && i.get(&k.name).is_null()).collect();
        if !free.is_empty() {
            ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                for k in &free {
                    if pop::menu_item(ui, if k.icon.is_empty() { "dot" } else { &k.icon }, &k.title, "").clicked() {
                        w.empty.push(k.name.clone());
                        w.fresh = Some(k.name.clone());
                        w.find.clear();
                        self.edit = Some(Edit { id: i.id.clone(), info: k.name.clone(), text: String::new(), fresh: true, also: ids.clone() });
                        pop::close(ui);
                    }
                }
            });
        }
        if self.source.takes_infos(&i.kind) {
            if !free.is_empty() {
                pop::menu_line(ui);
            }
            let wide = ui.available_width();
            Field::new(&mut w.new.0).icon("tag").faint("Name of a new info").wide(wide).show(ui);
            let f = Field::new(&mut w.new.1).icon("pencil").faint("Its value").wide(wide).show(ui);
            let name = w.new.0.trim().to_lowercase().replace(char::is_whitespace, "-");
            let can = !name.is_empty() && !w.new.1.trim().is_empty();
            if (ui.add_enabled(can, Btn::new("Add").icon("plus").main().wide(wide)).clicked() || f.entered && can) && can {
                w.fresh = Some(name.clone());
                w.find.clear();
                self.did.push(Did::Set(ids, name, crate::views::read_any(w.new.1.trim())));
                w.new = Default::default();
                pop::close(ui);
            }
        } else if free.is_empty() {
            ui.faint("Things of this type have no other infos that can be written.");
        }
        let _ = now;
    }

    /// Goes to a thing wherever it is: in the results if it is among them, and otherwise to its place.
    pub fn go_to_item(&mut self, id: &str) {
        let Some(i) = self.source.get(id) else { return };
        if self.found.as_ref().is_none_or(|f| f.place(id).is_none()) {
            self.note();
            self.ask.find.clear();
            self.clear_filters();
            if !self.kind().is_empty() && self.source.kinds().iter().any(|k| k.name == i.kind) && self.source.trees().is_empty() {
                self.set_kind(&i.kind);
            }
            if self.source.trees().contains(&Tree::Folders) {
                self.go_in(Tree::Folders, &i.at);
            }
            self.again();
            self.refresh(&Now::here());
            self.note();
        }
        self.pick(id);
        self.did.push(Did::Changed);
    }
}
