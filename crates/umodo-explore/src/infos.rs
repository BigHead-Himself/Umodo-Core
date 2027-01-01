//! The Info Selector: which infos are shown. They are found among those that the things have themselves, those of things that are
//! linked with them, and those that are worked out by a formula.

use crate::ask::{About, Prompt};
use crate::explorer::{Did, Explorer};
use umodo_sdk::explore::{Item, say_time};
use crate::seeks;
use crate::source::Finder;
use egui::{Sense, Ui, pos2};
use metalcore::draw::{line, put};
use metalcore::{Btn, Col, Drop, Field, HeadDid, Metal, Num, Outline, Tips, Twig, flow, icons, nest, outline, pop, seg, th, toggle};
use serde_json::json;
use std::rc::Rc;
use umodo_formats::infos::{InfoPath, Step};
use umodo_formats::query::Relation;
use umodo_formats::types::info::{Show, ViewKind};
use umodo_host::{Cx, View};

/// How large the window is that it opens in.
pub const SIZE: [f32; 2] = [780.0, 540.0];

/// An info that can be shown.
#[derive(Clone, Debug, Default, PartialEq)]
struct One {
    /// As it is written: "size", "p.album.year", "=width * height".
    path: String,
    /// Empty: it has none, and its branch form stands for it.
    title: String,
    /// How it is reached, step by step. Only the infos of other things have one.
    branch: Vec<String>,
    depth: u32,
    icon: String,
    about: String,
    from: String,
    changed: i64,
}

/// What the one info is for that somebody is to choose, if it isn't to be shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum For {
    /// The level of sorting or of grouping.
    Sort(usize),
    Group(usize),
    /// An option of the view.
    Option(&'static str),
    /// One more filter.
    Filter,
}

pub(crate) struct Chooser {
    find: String,
    relation: usize,
    depth: u32,
    pub formula: String,
    offered: Option<Vec<String>>,
    /// The columns of both tables, in their order, with their widths.
    cols: Vec<(&'static str, f32)>,
    /// Columns that are only there if somebody wants them.
    code: bool,
    /// How each of the tables is sorted.
    sorts: [Option<(String, bool)>; 2],
    /// How much of the height the upper table has.
    share: f32,
    shares: Vec<f32>,
    open: [bool; 2],
    naming: Option<(String, String, bool)>,
    known: Option<(String, u32, usize, u64, Rc<Vec<One>>)>,
    pub one: Option<For>,
    /// When it was drawn last.
    pub at: f64,
}

impl Default for Chooser {
    fn default() -> Self {
        Chooser {
            find: String::new(),
            relation: 0,
            depth: 3,
            formula: String::new(),
            offered: None,
            cols: vec![("status", 52.0), ("title", 170.0), ("lineage", 210.0), ("depth", 52.0), ("author", 84.0), ("modified", 90.0), ("code", 150.0)],
            code: false,
            sorts: [None, None],
            share: 0.45,
            shares: vec![1.0; 3],
            open: [true, true],
            naming: None,
            known: None,
            one: None,
            at: 0.0,
        }
    }
}

impl Chooser {
    /// Only these are found from now on.
    pub fn offer(&mut self, l: Vec<String>) {
        self.offered = Some(l);
        self.find.clear();
    }
}

const RELATIONS: [&str; 4] = ["All", "Parents Only", "Children Only", "Siblings Only"];

impl Explorer {
    /// Opens the Info Selector to choose one info for something else than a column.
    pub(crate) fn choose_info(&mut self, ui: &Ui, cx: &mut Cx, what: For) {
        self.chooser.one = Some(what);
        if ui.input(|i| i.time) - self.chooser.at > 0.6 {
            cx.fly(self.area, "infos", SIZE);
        }
    }

    pub(crate) fn infos_section(&mut self, ui: &mut Ui, cx: &mut Cx, _v: &View) {
        let row = (th(ui).row() * 0.94).round();
        let before = self.seek.show.clone();
        // The tables get the height that everything else leaves free. If that is only a few rows, all of it scrolls instead.
        let key = ui.scope_id().with(("others", self.chooser.open, self.chooser.one.is_some()));
        let others = ui.data(|d| d.get_temp::<f32>(key));
        let room = ui.available_height() - others.unwrap_or(220.0);
        let least = row * if self.chooser.open == [true, true] && self.chooser.one.is_none() { 7.0 } else { 4.0 };
        let mut body = |ui: &mut Ui| {
            let from = ui.cursor().min.y;
            let tables = self.infos_body(ui, cx, room.max(least));
            ui.min_rect().max.y - from - tables
        };
        let now = if room < least { egui::ScrollArea::vertical().id_salt("infos").auto_shrink(false).show(ui, body).inner } else { body(ui) };
        if others.is_none_or(|o| (o - now).abs() > 0.5) {
            ui.data_mut(|d| d.insert_temp(key, now));
            ui.ctx().request_discard("the height of the tables of infos");
        }
        // A tree has columns from now on, if there is anything to put in them. A small one has nothing else to turn them off
        // with than taking the infos away again.
        if self.kind_of_view() == ViewKind::Tree && self.seek.show != before {
            let any = !self.seek.show.is_empty() && self.columns().iter().any(|c| c.0.place.is_none());
            if any || self.mini.is_some() {
                self.view_mut().table = any;
            }
        }
    }

    /// All of it. `room`: how high both tables are together, at most. It gives how high they are.
    fn infos_body(&mut self, ui: &mut Ui, cx: &mut Cx, room: f32) -> f32 {
        let t = th(ui);
        self.chooser.at = ui.input(|i| i.time);
        ui.spacing_mut().item_spacing.y = 7.0;
        let mut c = std::mem::take(&mut self.chooser);
        let wide = ui.available_width();
        if let Some(f) = c.one {
            flow::middle(ui, |ui| {
                ui.strong_text(match f { For::Sort(_) => "Choose the info to sort by", For::Group(_) => "Choose the info to group by", For::Option(_) => "Choose the info for this option of the view", For::Filter => "Choose the info to filter by" });
                if ui.ico("x", "Back to the infos that are shown").clicked() {
                    c.one = None;
                }
            });
        }
        // Three groups of controls, side by side if there is room.
        let mut shares = std::mem::take(&mut c.shares);
        if wide >= 640.0 {
            flow::columns(ui, "find", &mut shares, 170.0, |ui, n| self.info_controls(ui, cx, &mut c, n));
        } else {
            (0..3).for_each(|n| self.info_controls(ui, cx, &mut c, n));
        }
        c.shares = shares;
        let known = self.known_infos(&mut c);
        // Those that are shown, in their order.
        let shown: Vec<One> = self.columns().into_iter().map(|(k, _)| {
            let title = self.title_of(&k.name);
            let mut o = known.iter().find(|o| o.path == k.name).cloned().unwrap_or_else(|| one_of(&k.name));
            if let Some(s) = title {
                o.title = s;
            } else if o.title.is_empty() && o.branch.is_empty() {
                o.title = k.title.clone();
            }
            o
        }).collect();
        let finder = Finder::new(&c.find, &cx.now());
        let fits = |o: &One| c.offered.as_ref().map_or_else(|| c.find.trim().is_empty() || finder.fits(&as_item(o)), |l| l.contains(&o.path));
        let mut found: Vec<One> = known.iter().filter(|o| (c.one.is_some() || !shown.iter().any(|s| s.path == o.path)) && fits(o)).cloned().collect();
        found.truncate(3000);
        // None of the two tables is higher than it needs to be, and what one of them leaves is for the other one.
        let row = (t.row() * 0.94).round();
        let needs = |n: usize| (n as f32 * row).max(row);
        let upper = if c.one.is_some() || !c.open[0] { 0.0 } else if !c.open[1] { room.min(needs(shown.len())) } else { (room * c.share).max(room - needs(found.len())).max(row * 2.0).min(needs(shown.len())) };
        let lower = if c.open[1] { (room - upper).min(needs(found.len())) } else { 0.0 };
        if c.one.is_none() {
            let count = shown.len().to_string();
            let me = std::cell::RefCell::new((&mut *self, &mut *cx));
            let n = nest("list-checks", "Selected Infos").id("selected-infos").info(&count).show_with(
                ui,
                |ui| { let m = &mut *me.borrow_mut(); m.0.presets(ui, m.1, 1, true) },
                |ui| { let m = &mut *me.borrow_mut(); m.0.info_table(ui, m.1, &mut c, &shown, 0, upper) },
            );
            c.open[0] = n.open;
            if c.open[0] && c.open[1] {
                let r = nest::divider(ui);
                let e = ui.interact(r.rect.expand2(egui::vec2(0.0, 3.0)), ui.scope_id().with("between"), Sense::drag());
                if e.hovered() || e.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    ui.painter().hline(r.rect.x_range(), r.rect.center().y, egui::Stroke::new(2.0, t.c.accent));
                }
                c.share = (c.share + e.drag_delta().y / room).clamp(0.12, 0.88);
            }
        }
        let count = found.len().to_string();
        let title = if c.offered.is_some() { "Found by the AI" } else { "Found Infos" };
        let mut clear = false;
        let has = c.offered.is_some();
        let n = nest("list-plus", title).id("found-infos").info(&count).show_with(ui, |ui| {
            if has {
                clear = ui.add(Btn::new("").icon("x").flat().tip("Shows all infos again")).clicked();
            }
        }, |ui| {
            if found.is_empty() {
                ui.vertical_centered(|ui| ui.faint(if known.len() == shown.len() { "All infos are shown." } else { "No infos found." }));
                return;
            }
            self.info_table(ui, cx, &mut c, &found, 1, lower);
        });
        c.open[1] = n.open;
        if clear {
            c.offered = None;
        }
        self.chooser = c;
        // What it asks an AI for is asked for here, not over the results.
        if self.prompt.as_ref().is_some_and(|p| p.about != About::Search) {
            self.ask_pop(ui, cx);
        }
        upper + lower
    }

    fn info_controls(&mut self, ui: &mut Ui, cx: &mut Cx, c: &mut Chooser, n: usize) {
        let _ = cx;
        seg().show(ui, |ui| {
            let ask = |ui: &Ui| Btn::new("Ask AI").icon("bot").needs(ui) + 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let all = ui.available_width();
                match n {
                    0 => {
                        let w = all - ask(ui);
                        if Field::new(&mut c.find).icon("search").faint("Search Infos to Add").clear().wide(w).show(ui).response.changed() {
                            c.offered = None;
                        }
                        if ui.add(Btn::new("Ask AI").icon("bot").tip("Say what you want to know, and get the infos that tell it")).clicked() {
                            self.prompt = Some(Prompt::new(About::Infos));
                        }
                    }
                    1 => {
                        let depth = 104.0_f32.min(all * 0.45);
                        let mut n = Some(c.relation);
                        if Drop::new(RELATIONS).icon("waypoints").tip("Relations: infos of which linked things are found").wide(all - depth - 4.0).show(ui, &mut n).changed() {
                            c.relation = n.unwrap_or(0);
                        }
                        // The dropdown gives a row; it is read back here, since "none" can't be chosen.
                        let mut d = c.depth as f64;
                        if ui.add(Num::new(&mut d).range(1.0, 6.0).step(1.0).name("Depth").wide(depth).tip("Info Depth: how many links away the things may be whose infos are found. 1: only the infos of the things themselves")).changed() {
                            c.depth = d as u32;
                        }
                    }
                    _ => {
                        let icon = Btn::new("").icon("plus").needs(ui) + 4.0;
                        let wrong = (!c.formula.trim().is_empty()).then(|| umodo_formats::formula::parse(c.formula.trim().trim_start_matches('=')).err()).flatten();
                        let w = all - ask(ui) - icon;
                        let f = Field::new(&mut c.formula).icon("zap").faint("Add Info via Formula").wide(w).wrong(wrong.is_some()).show(ui);
                        let entered = f.entered;
                        let f = match &wrong { Some(e) => f.response.tip(&e.say), None => f.response.tip("What is worked out for each thing: width * height / 1000000") };
                        let _ = f;
                        if ui.add(Btn::new("Ask AI").icon("bot").tip("Say what is to be worked out, and get the formula")).clicked() {
                            self.prompt = Some(Prompt::new(About::Formula));
                        }
                        let good = wrong.is_none() && !c.formula.trim().is_empty();
                        if ui.add_enabled(good, Btn::new("").icon("plus").tip("Adds it to the infos that are shown")).clicked() || entered && good {
                            let name = format!("={}", c.formula.trim().trim_start_matches('=').trim());
                            match c.one { Some(_) => self.chosen(c, &name), None => self.turn_column(&name) }
                            c.formula.clear();
                        }
                    }
                }
            });
        });
    }

    /// The infos that there are, those of linked things too as far as they are wanted.
    fn known_infos(&mut self, c: &mut Chooser) -> Rc<Vec<One>> {
        let (kind, mark) = (self.ask.kind.clone(), self.source.mark());
        if let Some(k) = &c.known && (&k.0, k.1, k.2, k.3) == (&kind, c.depth, c.relation, mark) {
            return k.4.clone();
        }
        let mut out: Vec<One> = vec![];
        let own = |k: &umodo_sdk::explore::InfoKind| One { path: k.name.clone(), title: k.title.clone(), branch: vec![], depth: 1, icon: k.icon.clone(), about: k.about.clone(), from: if k.from.is_empty() { "Umodo".into() } else { k.from.clone() }, changed: k.changed };
        out.extend(self.source.infos(&kind).iter().map(own));
        for (name, title, icon) in [("folder", "Folder", "folder"), ("kind", "Type", "shapes")] {
            if !out.iter().any(|o| o.path == name) {
                out.push(One { path: name.into(), title: title.into(), icon: icon.into(), depth: 1, from: "Umodo".into(), ..Default::default() });
            }
        }
        let wanted = |r: Relation| match c.relation { 1 => matches!(r, Relation::Parent | Relation::Ancestor), 2 => matches!(r, Relation::Child | Relation::Descendant), 3 => r == Relation::Sibling, _ => true };
        let mut front: Vec<(String, Vec<Step>)> = vec![(kind.clone(), vec![])];
        for depth in 2..=c.depth {
            let mut next = vec![];
            for (k, steps) in &front {
                for (relation, other) in self.source.ties(k).into_iter().filter(|t| wanted(t.0)) {
                    // Not back to where it came from.
                    if steps.iter().any(|s| s.name == other) || other == kind || out.len() > 5000 {
                        continue;
                    }
                    let mut to = steps.clone();
                    to.push(Step { relation, name: other.clone() });
                    for i in self.source.infos(&other) {
                        let p = InfoPath { steps: to.iter().cloned().chain([Step { relation: Relation::Relative, name: i.name.clone() }]).collect() };
                        out.push(One { path: p.to_string(), title: String::new(), branch: branch(&p), depth, ..own(&i) });
                    }
                    next.push((other, to));
                }
            }
            front = next;
        }
        if c.relation != 0 {
            out.retain(|o| o.depth > 1);
        }
        let l = Rc::new(out);
        c.known = Some((kind, c.depth, c.relation, mark, l.clone()));
        l
    }

    /// The title that somebody gave to an info here.
    fn title_of(&self, name: &str) -> Option<String> {
        self.seek.show.iter().find_map(|s| match s { Show::More(m) if m.info == name => m.title.clone(), _ => None })
    }

    fn set_title(&mut self, name: &str, title: Option<String>) {
        self.set_shown(name, |m| m.title = title);
    }

    /// An info was chosen for something else than a column.
    fn chosen(&mut self, c: &mut Chooser, name: &str) {
        let (sorts, n) = match c.one.take() {
            Some(For::Sort(n)) => (true, n),
            Some(For::Group(n)) => (false, n),
            Some(For::Option(o)) => return self.set_option(o, json!(name)),
            Some(For::Filter) => {
                if !self.added.iter().any(|n| n == name) {
                    self.added.push(name.into());
                }
                return self.did.push(Did::Changed);
            }
            None => return,
        };
        let v = self.view_mut();
        let l = if sorts { &mut v.sort } else { &mut v.group };
        if n < l.len() { l[n] = name.into() } else { l.push(name.into()) }
        self.did.push(Did::Changed);
    }

    fn info_table(&mut self, ui: &mut Ui, cx: &mut Cx, c: &mut Chooser, all: &[One], which: usize, high: f32) {
        let t = th(ui);
        let now = cx.now();
        let deep = c.depth > 1 && self.known_infos(c).iter().any(|o| o.depth > 1);
        let has = |n: &str| match n { "lineage" | "depth" => deep, "code" => c.code, _ => true };
        let cols: Vec<Col> = c.cols.iter().filter(|x| has(x.0)).map(|(n, w)| match *n {
            "status" => Col::new(*n, "", "Status", *w).tip(if which == 0 { "Unchecking takes an info away" } else { "Checking adds an info" }),
            "title" => Col::new(*n, "", "Title", *w).left(),
            "lineage" => Col::new(*n, "", "Lineage", *w).tip("How it is reached from the things here: ↑ a parent, ↓ a child, ↔ a sibling, ~ any link"),
            "depth" => Col::new(*n, "", "Depth", *w).tip("How many links away it is"),
            "author" => Col::new(*n, "", "Author", *w).tip("Who made this info"),
            "code" => Col::new(*n, "", "Code", *w).tip("As it is written in a search or in a formula"),
            _ => Col::new(*n, "", "Modified", *w).tip("When it was changed last"),
        }).collect();
        let mut l: Vec<&One> = all.iter().collect();
        if let Some((by, down)) = &c.sorts[which] {
            let key = |o: &One| match by.as_str() { "title" => (0, name_of(o).to_lowercase()), "lineage" => (0, o.branch.join(" ")), "depth" => (o.depth as i64, String::new()), "author" => (0, o.from.clone()), "modified" => (o.changed, String::new()), "code" => (0, o.path.clone()), _ => (0, String::new()) };
            l.sort_by(|a, b| { let o = key(a).cmp(&key(b)); if *down { o.reverse() } else { o } });
        }
        let id = ui.scope_id().with(("infos", which));
        let twigs = vec![Twig::default(); l.len()];
        let mut turn: Option<String> = None;
        let mut put_at: Option<(usize, usize)> = None;
        let mut naming = c.naming.take();
        let mut named: Option<(String, String)> = None;
        let mut begin = None;
        let title_col = cols.iter().position(|c| c.name == "title").unwrap_or(0);
        let sorted = c.sorts[which].is_some();
        let one = c.one.is_some();
        let sort = c.sorts[which].clone();
        let mut code = c.code;
        let row_high = (t.row() * 0.94).round();
        let out = Outline::new(id, &cols).flat().grows(title_col).most(high).shrink().sort(sort.as_ref().map(|s| (s.0.as_str(), s.1))).show(ui, &twigs, |ui, s| {
            let o = l[s.n];
            let r = ui.interact(s.open, id.with(&o.path), Sense::click_and_drag());
            metalcore::fingers::held_first(&r);
            outline::row_back(ui, &t, s.all, false, r.hovered());
            for (n, col) in cols.iter().enumerate() {
                let q = if n == 0 { s.name } else { s.cells[n - 1] };
                match col.name.as_str() {
                    "status" => {
                        let mut on = which == 0;
                        let inner = egui::Rect::from_center_size(q.center(), egui::vec2(18.0, q.height()));
                        flow::within(ui, inner, ("check", &o.path), |ui| ui.push_id(&o.path, |ui| if toggle::check(ui, &mut on, "").clicked() { turn = Some(o.path.clone()) }));
                    }
                    "title" => {
                        if let Some((_, text, fresh)) = naming.as_mut().filter(|x| x.0 == o.path) {
                            let f = flow::within(ui, q, "naming", |ui| Field::new(text).faint(&name_of(o)).wide(q.width()).focus(*fresh).show(ui));
                            *fresh &= !f.has_focus();
                            if f.entered || f.done && !*fresh {
                                named = Some((o.path.clone(), text.trim().to_string()));
                            }
                            continue;
                        }
                        icons::paint(ui.painter(), pos2(q.min.x + 9.0, q.center().y), &o.icon, t.size.text, t.c.muted);
                        let (s, ink) = if o.title.is_empty() { (if deep { "Default".to_string() } else { name_of(o) }, t.c.muted) } else { (o.title.clone(), t.c.text) };
                        let g = line(ui, &s, t.font(), ink, q.width() - 20.0);
                        put(ui.painter(), q.with_min_x(q.min.x + 20.0), g, ink);
                    }
                    "lineage" => {
                        let s = short(&o.branch, |s| line(ui, s, t.small(), t.c.text_2, f32::INFINITY).size().x <= q.width());
                        outline::cell(ui, q, &s, t.small(), t.c.text_2);
                    }
                    "depth" => { outline::cell(ui, q, &o.depth.to_string(), t.small(), t.c.text_2); }
                    "author" => { outline::cell(ui, q, &o.from, t.small(), t.c.text_2); }
                    "code" => { outline::cell(ui, q, &o.path, t.small(), t.c.text_2); }
                    _ => { outline::cell(ui, q, &if o.changed > 0 { say_time(&json!(umodo_formats::time::utc_text(o.changed)), &now) } else { String::new() }, t.small(), t.c.muted); }
                }
            }
            if r.double_clicked() {
                if which == 0 { begin = Some((o.path.clone(), o.title.clone(), true)) } else { turn = Some(o.path.clone()) }
            } else if one && r.clicked() {
                turn = Some(o.path.clone());
            }
            // The order of the rows is the order of the columns.
            if which == 0 && !sorted && r.dragged() && let Some(p) = r.interact_pointer_pos() {
                let to = ((p.y - (s.all.min.y - s.n as f32 * row_high)) / row_high).floor().clamp(0.0, l.len() as f32 - 1.0) as usize;
                if to != s.n {
                    put_at = Some((s.n, to));
                }
            }
            pop::context_menu(&r, |ui| {
                pop::menu_title(ui, &name_of(o));
                if which == 0 {
                    if pop::menu_item(ui, "pencil", "Another title", "").clicked() {
                        begin = Some((o.path.clone(), o.title.clone(), true));
                    }
                    if pop::menu_item(ui, "x", "Remove this Info", "").clicked() {
                        turn = Some(o.path.clone());
                    }
                } else if pop::menu_item(ui, "plus", "Add this Info", "").clicked() {
                    turn = Some(o.path.clone());
                }
                if pop::menu_item(ui, "copy", "Copy its code form", "").clicked() {
                    cx.copy(o.path.clone());
                }
            });
            let whole = if o.branch.is_empty() { o.path.clone() } else { o.branch.join(" ") };
            r.tip_head(&o.icon, &name_of(o), if o.about.is_empty() { whole } else { format!("{}\n{whole}", o.about) });
        }, |r, n| {
            if cols[n].name == "title" {
                pop::context_menu(r, |ui| {
                    if pop::menu_check(ui, code, "Show the code form too", "").clicked() {
                        code = !code;
                    }
                });
            }
        });
        c.code = code;
        c.naming = begin.or(if named.is_some() || ui.input(|i| i.key_pressed(egui::Key::Escape)) { None } else { naming });
        if let Some((p, s)) = named {
            self.set_title(&p, Some(s).filter(|s| !s.is_empty()));
        }
        if let Some((a, b)) = put_at {
            self.pin_columns();
            if a < self.seek.show.len() && b < self.seek.show.len() {
                let s = self.seek.show.remove(a);
                self.seek.show.insert(b, s);
                self.did.push(Did::Changed);
            }
        }
        if let Some(p) = turn {
            if c.one.is_some() { self.chosen(c, &p) } else { self.turn_column(&p) }
        }
        let real = |n: usize| c.cols.iter().position(|x| x.0 == cols[n].name).unwrap();
        match out.did {
            Some(HeadDid::Sort(n)) => {
                let by = cols[n].name.clone();
                c.sorts[which] = match c.sorts[which].take() { Some((s, false)) if s == by => Some((s, true)), Some((s, true)) if s == by => None, _ => Some((by, false)) };
            }
            Some(HeadDid::Size(n, w)) => { let n = real(n); c.cols[n].1 = w }
            Some(HeadDid::Move(a, b)) => { let (a, b) = (real(a), real(b)); let x = c.cols.remove(a); c.cols.insert(b, x) }
            None => {}
        }
    }

    /// The saved searches that hold only infos (1), or only a view (2), for this type of things.
    pub(crate) fn presets(&mut self, ui: &mut Ui, cx: &mut Cx, part: usize, named: bool) {
        let l: Vec<_> = self.shelf.borrow().seeks.iter().filter(|s| seeks::preset_of(s, part, &self.ask.kind)).cloned().collect();
        let can = self.shelf.borrow().folder.is_some();
        let (what, usual) = if part == 1 { ("infos", self.seek.show.is_empty()) } else { ("view", self.is_usual_view()) };
        if ui.add_enabled(!usual, Btn::new("").icon("undo-2").tip(if part == 1 { "Back to the infos that are usually shown here" } else { "Back to the default view of this item type" })).clicked() {
            self.note();
            if part == 1 { self.seek.show.clear() } else { self.default_view() }
            self.did.push(Did::Changed);
        }
        let b = ui.add(Btn::new(if named { "Presets" } else { "" }).icon("bookmark").arrow().tip(if part == 1 { "Presets: sets of infos that were saved" } else { "Presets: views that were saved" }));
        pop::menu(&b, |ui| {
            pop::menu_title(ui, "Presets");
            if l.is_empty() {
                ui.faint(&format!("A seek that saves only the {what} is listed here."));
            }
            for s in &l {
                if pop::menu_item(ui, if self.is(s) { "check" } else { &s.icon }, &s.name, "").clicked() {
                    self.take_told(cx, s);
                }
            }
            if can {
                pop::menu_line(ui);
                if pop::menu_item(ui, "bookmark-plus", &format!("Save the {what} as a preset"), "").clicked() {
                    self.save_seek(None);
                    if let Some(s) = &mut self.saving {
                        s.only(part);
                    }
                }
            }
        });
    }
}

/// The steps of a path as people see them: "↑ Album", "~ Year".
fn branch(p: &InfoPath) -> Vec<String> {
    p.branch().split_inclusive(' ').fold(vec![], |mut l: Vec<String>, w| {
        if ["↑ ", "↓ ", "↔ ", "~ "].contains(&w) || l.is_empty() { l.push(w.into()) } else { l.last_mut().unwrap().push_str(w) }
        l
    }).into_iter().map(|s| s.trim().to_string()).collect()
}

/// In one line, as much as fits: all of it, the first and the last with how many are left out, or only the last.
fn short(l: &[String], fits: impl Fn(&str) -> bool) -> String {
    let all = l.join(" ");
    if l.len() < 2 || fits(&all) {
        return all;
    }
    let less = format!("{} +{}+ {}", l[0], l.len() - 2, l[l.len() - 1]);
    if l.len() > 2 && fits(&less) { less } else { format!("{}+ {}", l.len() - 1, l[l.len() - 1]) }
}

/// One that is shown although nothing here is known to have it.
fn one_of(name: &str) -> One {
    if name.starts_with('=') {
        return One { path: name.into(), title: name.trim_start_matches('=').trim().into(), icon: "zap".into(), about: "Worked out by a formula".into(), from: "You".into(), depth: 1, ..Default::default() };
    }
    match InfoPath::read(name).filter(|p| !p.is_own()) {
        Some(p) => One { path: name.into(), branch: branch(&p), depth: p.steps.len() as u32, icon: "waypoints".into(), from: "Umodo".into(), ..Default::default() },
        None => One { path: name.into(), title: crate::explorer::pretty(name), icon: "dot".into(), depth: 1, from: "You".into(), ..Default::default() },
    }
}

fn name_of(o: &One) -> String {
    if o.title.is_empty() { o.branch.join(" ") } else { o.title.clone() }
}

fn as_item(o: &One) -> Item {
    Item::new("info", &o.path, name_of(o), &o.icon).info("lineage", o.branch.join(" ")).info("depth", o.depth).info("author", o.from.as_str()).info("code", o.path.as_str()).info("about", o.about.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_lineage_gets_shorter() {
        let p = InfoPath::read("song.p.album.p.artist.genre").unwrap();
        let l = branch(&p);
        assert_eq!(l, ["~ Song", "↑ Album", "↑ Artist", "~ Genre"]);
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(short(&l, fits(40)), "~ Song ↑ Album ↑ Artist ~ Genre");
        assert_eq!(short(&l, fits(20)), "~ Song +2+ ~ Genre");
        assert_eq!(short(&l, fits(8)), "3+ ~ Genre");
    }
}
