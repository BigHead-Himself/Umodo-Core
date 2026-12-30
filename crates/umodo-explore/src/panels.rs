//! The sections around the results: what is searched at the top, filters and trees at the left, what there is to know about
//! a thing at the right, and how things are shown at the bottom.

use crate::explorer::{Did, Edit, Explorer};
use crate::item::{InfoKind, Item, Shown};
use crate::source::{Tree, plain};
use crate::views::ALL;
use egui::{Rect, ScrollArea, Sense, Ui, pos2, vec2};
use metalcore::draw::line;
use metalcore::{Btn, Field, Metal, Slide, Tips, icons, nest, pop, th};
use serde_json::{Value as Json, json};
use umodo_formats::time::Now;
use umodo_formats::types::info::{Filter, Into as Split, Seek, ViewKind};
use umodo_sdk::{AreaKind, Cx, Division, Edge, How, Panel, Section, View};

/// The sections that every area with results can have.
pub fn sections() -> Vec<Section> {
    vec![
        Section::new("select", "Item Selector", "search", "Which things are searched, and where").bare(),
        Section::new("seeks", "Saved searches", "bookmark", "Searches with their views, ready to be shown again").bare(),
        Section::new("filters", "Filters", "funnel", "Only what has certain values"),
        Section::new("tags", "Tags", "tag", "Only what has certain tags. Ctrl adds a tag, Alt leaves it out").fills(),
        Section::new("folders", "Folders", "folder-tree", "The folders, one below the other").fills(),
        Section::new("contexts", "Contexts", "crosshair", "Where things can be used").fills(),
        Section::new("view", "View Selector", "layout-grid", "How the results are shown, sorted and grouped").bare(),
        Section::new("spy", "Infos", "info", "All infos of the thing that is selected").fills(),
        Section::new("preview", "Preview", "eye", "What the selected thing looks like").fills(),
    ]
}

/// An area with results and the usual panels around it. `right`: the sections at the right, those of the app first.
pub fn area(name: &str, title: &str, icon: &str, about: &str, trees: &[Tree], right: &[&str]) -> AreaKind {
    let mut left: Vec<&str> = vec!["filters"];
    left.extend(trees.iter().map(|t| ["folders", "tags", "contexts"][*t as usize]));
    let shown: Vec<&str> = if left.len() > 1 { vec![left[1]] } else { left.clone() };
    let rest: Vec<&str> = left.iter().copied().filter(|l| !shown.contains(l)).collect();
    let mut more: Vec<&str> = right.iter().skip(1).copied().collect();
    more.push("spy");
    let r = Division::new(300.0, &[right.first().copied().unwrap_or("spy")]).inactive(&more.iter().copied().filter(|m| right.first() != Some(m) && !(right.is_empty() && *m == "spy")).collect::<Vec<_>>());
    AreaKind::new(name, title, icon, about)
        .panel(Panel::at(Edge::Top).with(Division::bar("select")).with(Division::bar("seeks")))
        .panel(Panel::at(Edge::Left).with(Division::new(210.0, &shown).inactive(&rest)))
        .panel(if right.is_empty() { Panel::at(Edge::Right).with(r).closed() } else { Panel::at(Edge::Right).with(r) })
        .panel(Panel::at(Edge::Bottom).with(Division::bar("view")).closed())
}

impl Explorer {
    /// Draws one of the [`sections`]. False: it isn't one of them.
    pub fn section(&mut self, ui: &mut Ui, cx: &mut Cx, name: &str, v: &View) -> bool {
        let now = cx.now();
        self.refresh(&now);
        match name {
            "select" => self.select(ui, cx, v),
            "seeks" => self.seeks(ui),
            "filters" => self.filters(ui, &now),
            "tags" => self.tags(ui, cx),
            "folders" => self.tree_section(ui, cx, Tree::Folders),
            "contexts" => self.tree_section(ui, cx, Tree::Contexts),
            "view" => self.view_section(ui),
            "spy" => self.spy(ui, &now),
            "preview" => self.preview_section(ui, &now),
            _ => return false,
        }
        true
    }

    // ---- What is searched.

    fn select(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let t = th(ui);
        let wide = ui.available_width();
        let kinds = self.source.kinds();
        let trees = self.source.trees();
        let mut has_at = !trees.is_empty();
        // The search is in the first row too where nothing else would be, which would lie under the icons of the corners.
        let one_row = wide > 760.0 || !has_at && (wide > 430.0 || self.new.is_none() && kinds.len() < 2);
        ui.spacing_mut().item_spacing.y = 3.0;
        v.first_row(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if let Some((text, tip)) = self.new.clone() && ui.add(Btn::new(if wide < 340.0 { "" } else { text.as_str() }).icon("plus").tip(tip).hot("N")).clicked() {
                self.did.push(Did::Act("new".into(), vec![]));
            }
            if wide > 520.0 {
                if ui.add_enabled(self.can_go(-1), Btn::new("").icon("arrow-left").tip("The search before this one").hot("Alt+Left")).clicked() {
                    self.go(-1);
                }
                if ui.add_enabled(self.can_go(1), Btn::new("").icon("arrow-right").tip("The next search").hot("Alt+Right")).clicked() {
                    self.go(1);
                }
                let r = ui.ico("history", "Searches since this area was opened");
                pop::menu(&r, |ui| {
                    let (l, here) = self.steps();
                    pop::menu_title(ui, "Searches");
                    for (n, s) in l.iter().enumerate().rev().take(20) {
                        if pop::menu_check(ui, n == here, &s.chars().take(60).collect::<String>(), "").clicked() {
                            self.go_to(n);
                        }
                    }
                });
            }
            if kinds.len() > 1 {
                self.kind_drop(ui, &kinds);
            }
            // What is left of the first row is enough for the address, but not for the search.
            if !one_row && has_at && ui.available_width() > 150.0 {
                let w = ui.available_width();
                self.address(ui, cx, &trees, w);
                has_at = false;
            }
            if one_row {
                if has_at {
                    let room = ui.available_width();
                    let share = if self.ask.at.is_empty() && self.at_edit.is_none() { 150.0 } else { (room * 0.42).max(150.0) };
                    self.address(ui, cx, &trees, share);
                }
                let room = ui.available_width() - self.end_room(ui);
                self.find_bar(ui, room);
                self.end_buttons(ui);
            }
        });
        if !one_row {
            if has_at {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let w = ui.available_width();
                    self.address(ui, cx, &trees, w);
                });
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let w = ui.available_width() - self.end_room(ui);
                self.find_bar(ui, w);
                self.end_buttons(ui);
            });
        }
        let _ = t;
    }

    fn end_room(&self, ui: &Ui) -> f32 {
        let t = th(ui);
        self.end.iter().map(|e| if e.2.is_empty() { t.row() + 5.0 } else { line(ui, &e.2, t.font(), t.c.text, 300.0).size().x + t.row() + 16.0 }).sum()
    }

    fn end_buttons(&mut self, ui: &mut Ui) {
        for e in self.end.clone() {
            if ui.hbtn(e.4, &e.1, &e.2, &e.3).clicked() {
                self.did.push(Did::Act(e.0, vec![]));
            }
        }
    }

    fn kind_drop(&mut self, ui: &mut Ui, kinds: &[crate::item::Kind]) {
        let now = kinds.iter().find(|k| k.name == self.ask.kind);
        let (icon, title) = now.map_or(("shapes".to_string(), "Any".to_string()), |k| (k.icon.clone(), k.title.clone()));
        let b = ui.add(Btn::new(title).icon(icon).arrow().tip("Which kind of things"));
        pop::menu(&b, |ui| {
            let mut to = None;
            if pop::menu_check(ui, self.ask.kind.is_empty(), "Any", "").clicked() {
                to = Some(String::new());
            }
            let mut groups: Vec<&str> = vec![];
            for k in kinds {
                if !groups.contains(&k.group.as_str()) {
                    groups.push(&k.group);
                }
            }
            for g in groups {
                let all: Vec<_> = kinds.iter().filter(|k| k.group == g).collect();
                let mut list = |ui: &mut Ui| {
                    for k in &all {
                        if pop::menu_item(ui, &k.icon, &k.title, if self.ask.kind == k.name { "•" } else { "" }).clicked() {
                            to = Some(k.name.clone());
                        }
                    }
                };
                if g.is_empty() || kinds.len() < 12 {
                    list(ui);
                } else {
                    pop::submenu(ui, &all[0].icon, g, list);
                }
            }
            if let Some(k) = to {
                self.ask.kind = k;
                self.did.push(Did::Changed);
            }
        });
    }

    /// The address: its parts as buttons, and as text while it is written.
    fn address(&mut self, ui: &mut Ui, cx: &mut Cx, trees: &[Tree], wide: f32) {
        let t = th(ui);
        let end = ui.cursor().min.x + wide;
        if trees.len() > 1 {
            let b = ui.add(Btn::new("").icon(self.ask.tree.icon()).arrow().tip(format!("Browse by {}", self.ask.tree.title().to_lowercase())));
            pop::menu(&b, |ui| {
                for tr in trees {
                    if pop::menu_check(ui, self.ask.tree == *tr, tr.title(), "").clicked() {
                        self.go_in(*tr, "");
                    }
                }
            });
        }
        let room = (end - ui.cursor().min.x - 64.0).max(60.0);
        if let Some(mut s) = self.at_edit.take() {
            let typed = Field::new(&mut s).id(egui::Id::unique(("explorer-at", ui.scope_id()))).icon(self.ask.tree.icon()).faint("Folder").wide(room).focus(self.focus_at).show(ui);
            if typed.has_focus() {
                self.focus_at = false;
            }
            if typed.entered {
                let at = s.trim().trim_end_matches(['/', '\\']).replace('\\', "/");
                self.go_in(self.ask.tree, &at);
                self.did.push(Did::Changed);
            } else if !(typed.done && !self.focus_at) && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.at_edit = Some(s);
            }
        } else {
            // From the right, as many parts as there is room for.
            let parts: Vec<&str> = self.ask.at.split('/').filter(|p| !p.is_empty()).collect();
            let sizes: Vec<f32> = parts.iter().map(|p| line(ui, p, t.font(), t.c.text, 160.0).size().x + 26.0).collect();
            let mut from = parts.len();
            let mut sum = 60.0;
            while from > 0 && sum + sizes[from - 1] <= room {
                from -= 1;
                sum += sizes[from];
            }
            let mut to = None;
            let top = ui.add(Btn::new(if parts.is_empty() { "Everywhere" } else { "" }).icon(self.ask.tree.icon()).flat().tip("Everything"));
            if top.clicked() {
                to = Some(String::new());
            }
            if from > 0 {
                ui.faint("…");
            }
            for (n, p) in parts.iter().enumerate().skip(from) {
                icons::paint(ui.painter(), ui.cursor().left_center() + vec2(3.0, t.row() / 2.0 - ui.cursor().height().min(t.row()) / 2.0), "chevron-right", 11.0, t.c.faint);
                ui.add_space(8.0);
                let path = parts[..=n].join("/");
                let r = ui.add(Btn::new(*p).flat().most(160.0).tip(path.as_str()));
                if r.clicked() {
                    to = Some(path.clone());
                }
                if let Some(l) = cx.dropped(&r, &["items"]) {
                    self.did.push(Did::Move(l.items, self.ask.tree, path, false));
                }
            }
            if let Some(p) = to {
                self.go_in(self.ask.tree, &p);
            }
            if ui.add(Btn::new("").icon("pencil").flat().small().tip("Write the address").hot("F4")).clicked() {
                self.at_edit = Some(self.ask.at.clone());
                self.focus_at = true;
            }
        }
        let mut here = self.is_here_only();
        let tip = if here { "Only what is right here. A click shows what is below it too" } else { "What is here and everything below it. A click shows only what is right here" };
        if (!self.ask.at.is_empty() || here) && ui.lit(&mut here, "corner-down-right", "", tip).clicked() {
            self.turn_here_only();
        }
    }

    fn find_bar(&mut self, ui: &mut Ui, wide: f32) {
        let on = self.active_filters();
        let extra = 34.0 + if on > 0 { 96.0 } else { 0.0 };
        let mut s = self.ask.find.clone();
        let id = egui::Id::unique(("explorer-find", ui.scope_id()));
        let typed = Field::new(&mut s).id(id).icon("search").faint("Search").clear().wide((wide - extra).max(70.0)).focus(self.focus_find).show(ui);
        if typed.has_focus() {
            self.focus_find = false;
        }
        if s != self.ask.find {
            self.ask.find = s;
            self.did.push(Did::Changed);
        }
        if typed.has_focus() && ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) || typed.entered {
            // On to the first result.
            typed.response.surrender_focus();
            if let Some(i) = self.row(0) && self.active.as_ref().is_none_or(|a| !self.selected.contains(&a.id)) {
                self.click(0, &i, false, false);
            }
            if typed.entered && self.total() == 1 && let Some(i) = self.row(0) {
                self.did.push(Did::Open(i, How::Best));
            }
        }
        let f = ui.add(Btn::new("").icon("funnel").on(on > 0).tip("Your filters").hot("Shift+F"));
        if f.clicked() {
            self.pop = if self.pop == Some("filters") { None } else { Some("filters") };
        }
        if on > 0 {
            let b = ui.add(Btn::new(format!("{on} on")).arrow().tip("Which filters are on"));
            pop::menu(&b, |ui| {
                pop::menu_title(ui, "Filters that are on");
                let mut gone: Option<Box<dyn FnOnce(&mut Explorer)>> = None;
                for (n, (s, yes)) in self.ask.tags.iter().enumerate() {
                    if pop::menu_item(ui, "x", &format!("{}#{s}", if *yes { "" } else { "not " }), "").clicked() {
                        gone = Some(Box::new(move |e| { e.ask.tags.remove(n); }));
                    }
                }
                for (n, (k, l)) in self.ask.values.iter().enumerate().filter(|v| !v.1.1.is_empty()) {
                    if pop::menu_item(ui, "x", &format!("{}: {}", crate::explorer::pretty(k), l.join(" or ")), "").clicked() {
                        gone = Some(Box::new(move |e| { e.ask.values.remove(n); }));
                    }
                }
                if self.ask.times.is_some() && pop::menu_item(ui, "x", "A stretch of time", "").clicked() {
                    gone = Some(Box::new(|e| e.ask.times = None));
                }
                let l: Vec<(usize, String)> = self.shelf.borrow().filters.iter().enumerate().filter(|f| f.1.on).map(|f| (f.0, f.1.filter.clone())).collect();
                for (n, name) in l {
                    if pop::menu_item(ui, "x", &name, "").clicked() {
                        gone = Some(Box::new(move |e| e.shelf.borrow_mut().filters[n].on = false));
                    }
                }
                pop::menu_line(ui);
                if pop::menu_item(ui, "arrow-up-to-line", "Write them into the search", "").clicked() {
                    gone = Some(Box::new(|e| {
                        let a = crate::source::Ask { find: String::new(), at: String::new(), kind: String::new(), ..e.full_ask() };
                        let more = e.shelf.borrow().text();
                        let text = [e.ask.find.clone(), a.text(), more].into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join(" ");
                        e.clear_filters();
                        e.ask.find = text;
                    }));
                }
                if pop::menu_item(ui, "funnel-x", "None of them", "Alt+F").clicked() {
                    gone = Some(Box::new(|e| e.clear_filters()));
                }
                if let Some(f) = gone {
                    f(self);
                    self.did.push(Did::Changed);
                }
            });
        }
    }

    // ---- Saved searches.

    fn seeks(&mut self, ui: &mut Ui) {
        let l = self.shelf.borrow().seeks.clone();
        ScrollArea::horizontal().id_salt("seeks").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let mut kill = None;
                for (n, s) in l.iter().enumerate() {
                    let on = self.is(s);
                    let r = ui.add(Btn::new(s.name.as_str()).icon(s.icon.as_str()).on(on).tip(if s.about.is_empty() { "Shows this search" } else { &s.about }));
                    if r.clicked() {
                        self.take(s);
                    }
                    if s.path.is_some() {
                        pop::context_menu(&r, |ui| {
                            pop::menu_title(ui, &s.name);
                            if pop::menu_item(ui, "save", "Save what is shown now under this name", "").clicked() {
                                let seek = self.as_seek();
                                let _ = self.shelf.borrow_mut().save(&s.name, seek);
                            }
                            if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() {
                                kill = Some(n);
                            }
                        });
                    }
                }
                if let Some(n) = kill {
                    self.shelf.borrow_mut().delete(n);
                }
                if self.shelf.borrow().folder.is_some() && ui.add(Btn::new("").icon("bookmark-plus").flat().tip("Save this search, with its view").hot("Ctrl+S")).clicked() {
                    self.naming = Some(String::new());
                }
            });
        });
    }

    /// All that is set now, as a saved search.
    pub fn as_seek(&self) -> Seek {
        let mut s = self.seek.clone();
        let a = crate::source::Ask { at: String::new(), sort: vec![], group: vec![], ..self.full_ask() };
        let q = s.search.get_or_insert_with(Default::default);
        q.find = Some(a.text()).filter(|t| !t.is_empty());
        q.r#in = if self.ask.at.is_empty() { vec![] } else { vec![match self.ask.tree { Tree::Folders => self.ask.at.clone(), Tree::Tags => format!("tags:{}", self.ask.at), Tree::Contexts => format!("contexts:{}", self.ask.at) }] };
        s
    }

    // ---- Filters and trees.

    fn filters(&mut self, ui: &mut Ui, now: &Now) {
        let infos: Vec<InfoKind> = self.source.infos(&self.ask.kind).into_iter().filter(|k| k.filter).collect();
        if infos.is_empty() {
            ui.faint("There is nothing to filter by here.");
            return;
        }
        for k in infos {
            let mut chosen = self.ask.values.iter().find(|v| v.0 == k.name).map(|v| v.1.clone()).unwrap_or_default();
            let before = chosen.clone();
            let n = chosen.len();
            let title = if n > 0 { format!("{} ({n})", k.title) } else { k.title.clone() };
            nest(&k.icon, &title).id(("filter", &k.name)).mini().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let all = self.source.values(&k.name);
                for (v, count) in all.iter().take(40) {
                    let s = plain(v);
                    let mut on = chosen.contains(&s);
                    ui.horizontal(|ui| {
                        let name = match &k.shown { Shown::Stars => { let n = v.as_f64().unwrap_or(0.0) as usize; if n == 0 { "None".into() } else { "★".repeat(n.min(5)) } } _ => k.say(v, now) };
                        if metalcore::toggle::check(ui, &mut on, &name).clicked() {
                            if on { chosen.push(s) } else { chosen.retain(|c| *c != s) }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.faint(&count.to_string()));
                    });
                }
                if all.is_empty() {
                    ui.faint("Nothing has it yet.");
                }
            });
            if chosen != before {
                self.ask.values.retain(|v| v.0 != k.name);
                if !chosen.is_empty() {
                    self.ask.values.push((k.name.clone(), chosen));
                }
                self.did.push(Did::Changed);
            }
        }
        if self.active_filters() > 0 && ui.btn("funnel-x", "No filters", "Takes all filters away").clicked() {
            self.clear_filters();
        }
    }

    fn tags(&mut self, ui: &mut Ui, cx: &mut Cx) {
        if self.ask.tags.len() > 1 {
            metalcore::toggle::segments(ui, &mut self.ask.any, &[(false, "", "All", "Things have all of these tags"), (true, "", "Any", "One of these tags is enough")]);
        }
        self.tree_section(ui, cx, Tree::Tags);
    }

    fn tree_section(&mut self, ui: &mut Ui, cx: &mut Cx, tree: Tree) {
        let t = th(ui);
        let mut lines: Vec<(usize, crate::item::Fold)> = vec![];
        fn go(e: &mut Explorer, tree: Tree, at: &str, depth: usize, out: &mut Vec<(usize, crate::item::Fold)>) {
            for f in e.source.below(tree, at) {
                let open = e.open_folds.contains(&f.path) && f.deeper;
                let path = f.path.clone();
                out.push((depth, f));
                if open && out.len() < 10000 {
                    go(e, tree, &path, depth + 1, out);
                }
            }
        }
        go(self, tree, "", 0, &mut lines);
        if lines.is_empty() {
            ui.faint(match tree { Tree::Tags => "No tags yet. T gives a thing its tags.", Tree::Contexts => "No contexts yet.", _ => "No folders yet." });
        }
        let high = t.row() * 0.94;
        let folders = self.folders && tree == Tree::Folders;
        ScrollArea::vertical().id_salt(("tree", tree as usize)).auto_shrink([false, true]).show_rows(ui, high, lines.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for n in range {
                let (depth, f) = &lines[n];
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
                let r = r.with_min_x(r.min.x + *depth as f32 * 13.0);
                let before = self.ask.clone();
                let m = ui.input(|i| i.modifiers);
                self.fold(ui, cx, &t, r, tree, f, false);
                if tree == Tree::Tags && self.ask != before {
                    // Tags add up: a click chooses one, Ctrl one more, Alt leaves one out.
                    let had = before.tags.iter().any(|x| x.0 == f.path);
                    self.ask = before;
                    if !m.command && !m.alt {
                        self.ask.tags.clear();
                    }
                    self.ask.tags.retain(|x| x.0 != f.path);
                    if !had || m.alt {
                        self.ask.tags.push((f.path.clone(), !m.alt));
                    }
                    self.ask.at.clear();
                }
                if tree == Tree::Tags && let Some((_, yes)) = self.ask.tags.iter().find(|x| x.0 == f.path) {
                    ui.painter().rect_stroke(r.shrink(0.5), t.round_small(), egui::Stroke::new(1.5, if *yes { t.c.accent } else { t.c.danger }), egui::StrokeKind::Inside);
                }
            }
        });
        if folders && ui.add(Btn::new("New folder").icon("folder-plus").flat().small().tip("Makes a folder here")).clicked() {
            self.did.push(Did::NewFolder(tree, self.ask.at.clone()));
        }
    }

    // ---- How it is shown.

    fn view_section(&mut self, ui: &mut Ui) {
        let kind = self.kind_of_view();
        let mut later: Option<Box<dyn FnOnce(&mut Explorer)>> = None;
        let v = self.view();
        let infos = self.source.infos(&self.ask.kind);
        let narrow = metalcore::fingers::are_used(ui.ctx()) && ui.available_width() < 640.0;
        metalcore::widgets::flow::wrap_or_scroll(ui, "how", narrow, |ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for (n, (k, title, icon)) in ALL.iter().take(9).enumerate() {
                if ui.add(Btn::new("").icon(*icon).on(self.custom.is_none() && kind == *k).tip(*title).hot(format!("Alt+{}", n + 1))).clicked() {
                    let k = k.clone();
                    later = Some(Box::new(move |e| e.show_as(k)));
                }
            }
            // Charts are rarer, and share a button.
            let graph = ALL.iter().skip(9).find(|a| a.0 == kind && self.custom.is_none());
            let b = ui.add(Btn::new(graph.map_or("", |g| g.1)).icon(graph.map_or("chart-pie", |g| g.2)).on(graph.is_some()).arrow().tip("Charts"));
            pop::menu(&b, |ui| {
                for (k, title, icon) in ALL.iter().skip(9) {
                    if pop::menu_item(ui, icon, title, if kind == *k { "•" } else { "" }).clicked() {
                        let k = k.clone();
                        later = Some(Box::new(move |e| e.show_as(k)));
                    }
                }
            });
            for (name, title, icon) in self.extra.clone() {
                if ui.add(Btn::new(title.as_str()).icon(icon.as_str()).on(self.custom.as_deref() == Some(&name)).tip(title.as_str())).clicked() {
                    later = Some(Box::new(move |e| { e.custom = Some(name); e.did.push(Did::Changed) }));
                }
            }
            ui.div();
            // Sorting and grouping, in levels.
            for (what, icon, now) in [("Sort", "arrow-up-down", &v.sort), ("Group", "group", &v.group)] {
                metalcore::show::entry(ui, "", what, th(ui).small(), th(ui).c.muted);
                for (n, s) in now.iter().enumerate() {
                    let (name, down) = s.strip_suffix(" desc").map_or((s.as_str(), false), |s| (s, true));
                    let title = infos.iter().find(|k| k.name == name.split(" by ").next().unwrap_or(name)).map_or_else(|| crate::explorer::pretty(name), |k| k.title.clone());
                    let b = ui.add(Btn::new(title).icon(if down { "arrow-down" } else { "arrow-up" }).tip("A click turns the order around, a right click changes it"));
                    let (sort, name) = (what == "Sort", name.to_string());
                    let put = move |e: &mut Explorer, s: Option<String>| {
                        let l = if sort { &mut e.view_mut().sort } else { &mut e.view_mut().group };
                        match s { Some(s) if n < l.len() => l[n] = s, Some(s) => l.push(s), None => { l.remove(n); } }
                    };
                    if b.clicked() {
                        let s = if down { name.clone() } else { format!("{name} desc") };
                        later = Some(Box::new(move |e| put(e, Some(s))));
                    }
                    pop::context_menu(&b, |ui| {
                        if pop::menu_item(ui, "x", "Take it away", "").clicked() { later = Some(Box::new(move |e| put(e, None))) }
                        if !sort && infos.iter().any(|k| k.name == name.split(" by ").next().unwrap_or("") && k.shown == Shown::Time) {
                            pop::menu_line(ui);
                            for step in ["day", "week", "month", "quarter", "year"] {
                                let base = name.split(" by ").next().unwrap_or("").to_string();
                                if pop::menu_check(ui, name.ends_with(&format!(" by {step}")), &format!("By {step}"), "").clicked() { later = Some(Box::new(move |e| put(e, Some(format!("{base} by {step}"))))) }
                            }
                        }
                    });
                }
                let b = ui.add(Btn::new("").icon("plus").flat().small().tip(if what == "Sort" { "Sort by one more info" } else { "Group by one more info" }));
                let _ = icon;
                pop::menu(&b, |ui| {
                    ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        let sort = what == "Sort";
                        let mut add = |ui: &mut Ui, icon: &str, title: &str, name: &str| {
                            if pop::menu_item(ui, icon, title, "").clicked() {
                                let n = name.to_string();
                                later = Some(Box::new(move |e| { let l = if sort { &mut e.view_mut().sort } else { &mut e.view_mut().group }; l.retain(|x| *x != n); l.push(n) }));
                            }
                        };
                        if sort { add(ui, "case-sensitive", "Name", "title") }
                        for k in &infos { add(ui, &k.icon, &k.title, &k.name) }
                    });
                });
            }
            if !v.group.is_empty() {
                let mut tabs = v.into == Some(Split::Tabs);
                if ui.lit(&mut tabs, "folder-kanban", "Tabs", "Each group is a tab").clicked() {
                    later = Some(Box::new(move |e| e.view_mut().into = tabs.then_some(Split::Tabs)));
                }
            }
            ui.div();
            if crate::views::is_graph(&kind) || kind == ViewKind::Lanes {
                for (what, tip, now) in [("Along", "What runs along the bottom", v.x.clone()), ("Up", "What is counted or added up", v.y.first().cloned()), ("Color", "What decides the color", v.color.clone()), ("Size", "What decides the size", v.dot.clone())] {
                    let title = |n: &str| if n == "count" { "How many".to_string() } else { infos.iter().find(|k| k.name == n).map_or_else(|| crate::explorer::pretty(n), |k| k.title.clone()) };
                    let b = ui.add(Btn::new(format!("{what}: {}", now.as_deref().map_or("auto".into(), title))).arrow().tip(tip));
                    pop::menu(&b, |ui| {
                        ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                            let mut all: Vec<(String, String)> = vec![(String::new(), "Auto".into())];
                            if what == "Up" { all.push(("count".into(), "How many".into())) }
                            for k in &infos {
                                all.push((k.name.clone(), k.title.clone()));
                                if what == "Up" && matches!(k.shown, Shown::Number(_) | Shown::Duration | Shown::Stars) { all.push((format!("avg {}", k.name), format!("{} (average)", k.title))) }
                            }
                            for (n, s) in all {
                                if pop::menu_check(ui, now.clone().unwrap_or_default() == n, &s, "").clicked() {
                                    let to = (!n.is_empty()).then_some(n);
                                    later = Some(Box::new(move |e| { let v = e.view_mut(); match what { "Along" => v.x = to, "Up" => v.y = to.into_iter().collect(), "Color" => v.color = to, _ => v.dot = to } }));
                                }
                            }
                        });
                    });
                }
            } else {
                let mut s = self.size();
                if ui.add(Slide::new(&mut s, 16.0, 260.0).long(90.0).tip("How large things are. Alt and the wheel do it too")).changed() {
                    later = Some(Box::new(move |e| e.view_mut().size = Some(s.round() as f64)));
                }
                if ui.btn("info", "Infos", "Which infos are shown").clicked() {
                    later = Some(Box::new(|e| e.pop = Some("infos")));
                }
            }
            let (n, chosen) = (self.total(), self.selected.len());
            metalcore::show::entry(ui, "", &if chosen > 1 { format!("{chosen} of {n} selected") } else { format!("{n} thing{}", if n == 1 { "" } else { "s" }) }, th(ui).small(), th(ui).c.muted);
        });
        if let Some(f) = later {
            f(self);
            self.did.push(Did::Changed);
        }
    }

    // ---- What there is to know.

    fn spy(&mut self, ui: &mut Ui, now: &Now) {
        let t = th(ui);
        let Some(i) = self.active.clone() else {
            ui.faint("Select something to see its infos.");
            return;
        };
        let infos = self.source.infos(&i.kind);
        ScrollArea::vertical().id_salt("spy").auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                let c = i.hue.map_or(t.c.text_2, |h| t.hue(h));
                self.picture(ui, r, &i, c, 20.0);
                ui.strong_text(&i.title);
            });
            let row = |ui: &mut Ui, k: &InfoKind, v: &Json, e: &mut Explorer| {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), t.row()), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, t.round_small(), t.c.row_hover);
                }
                icons::paint(ui.painter(), pos2(r.min.x + 9.0, r.center().y), &k.icon, 12.5, t.c.muted);
                let half = r.min.x + (r.width() * 0.38).clamp(70.0, 150.0);
                let g = line(ui, &k.title, t.small(), t.c.muted, half - r.min.x - 22.0);
                metalcore::draw::put(ui.painter(), r.with_min_x(r.min.x + 19.0), g, t.c.muted);
                e.info(ui, &t, Rect::from_min_max(pos2(half, r.min.y), r.max - vec2(3.0, 0.0)), k, &i, true, now);
                let said = k.say(v, now);
                if resp.double_clicked() && k.edit {
                    e.edit = Some(Edit { id: i.id.clone(), info: k.name.clone(), text: if v.is_array() { i.list(&k.name).join(", ") } else { said.clone() }, fresh: true });
                }
                resp.tip_head(&k.icon, &k.title, if k.edit { format!("{said}\nA double click changes it") } else { said });
            };
            for k in &infos {
                let v = i.get(&k.name);
                if !v.is_null() || k.edit {
                    row(ui, k, &v, self);
                }
            }
            for (name, v) in i.infos.iter().filter(|(n, _)| !infos.iter().any(|k| k.name == **n)) {
                row(ui, &InfoKind::text(name, &crate::explorer::pretty(name), "dot"), v, self);
            }
            row(ui, &InfoKind::text("kind", "Kind", "shapes"), &json!(i.kind), self);
            if !i.at.is_empty() {
                row(ui, &InfoKind::text("folder", "Folder", "folder"), &json!(i.at), self);
            }
        });
    }

    fn preview_section(&mut self, ui: &mut Ui, now: &Now) {
        let Some(i) = self.active.clone() else {
            ui.faint("Select something to look at it.");
            return;
        };
        self.look_at(ui, &i, now);
    }

    /// What a thing looks like: its picture, its text, and its infos.
    pub fn look_at(&mut self, ui: &mut Ui, i: &Item, now: &Now) {
        let t = th(ui);
        let wide = ui.available_width();
        let c = i.hue.map_or(t.c.text_2, |h| t.hue(h));
        if let Some(l) = self.look.clone() && l(ui, i) {
            ui.add_space(3.0);
            self.known(ui, &t, i, now);
            return;
        }
        let high = if i.picture.is_some() { (ui.available_height() - 90.0).clamp(80.0, wide * 1.2) } else { 74.0 };
        let (r, _) = ui.allocate_exact_size(vec2(wide, high), Sense::hover());
        self.picture(ui, r, i, c, 56.0);
        self.known(ui, &t, i, now);
    }

    /// Its name, and what counts for its kind.
    fn known(&mut self, ui: &mut Ui, t: &metalcore::Theme, i: &Item, now: &Now) {
        ui.head("", &i.title);
        let about = i.text("about").to_string();
        if !about.is_empty() {
            ui.md(&about);
        }
        for k in self.source.infos(&i.kind).iter().filter(|k| k.name != "about" && i.infos.contains_key(&k.name)).take(8) {
            ui.horizontal(|ui| {
                ui.ent(&k.icon, &format!("{}:", k.title));
                let w = ui.available_width().max(20.0);
                let (r, _) = ui.allocate_exact_size(vec2(w, t.row()), Sense::hover());
                self.info(ui, t, r, k, i, false, now);
            });
        }
    }

    // ---- What pops up.

    pub(crate) fn pops(&mut self, ui: &mut Ui, cx: &mut Cx, now: &Now) {
        let ctx = ui.ctx().clone();
        let at = ui.max_rect();
        let place = pos2(at.center().x - 190.0, at.min.y + 24.0);
        if self.preview {
            match self.active.clone().or(self.over.clone()) {
                Some(i) => {
                    let p = pop::Pop::long(("look", ui.scope_id()), &i.icon, &i.title).at(place).wide(380.0).show(&ctx, |ui| self.look_at(ui, &i, now));
                    if p.ended.is_some() {
                        self.preview = false;
                    }
                }
                None => self.preview = false,
            }
        }
        if let Some(mut s) = self.naming.take() {
            let mut entered = false;
            let p = pop::Pop::long(("name", ui.scope_id()), "bookmark-plus", "Save this search").at(place).wide(320.0).confirm(Some("Save")).can(!s.trim().is_empty()).show(&ctx, |ui| {
                ui.faint("Its filters, its view and its columns are saved with it.");
                let f = Field::new(&mut s).faint("Name").wide(ui.available_width()).focus(ui.ctx().memory(|m| m.focused().is_none())).show(ui);
                entered = f.entered;
            });
            match p.ended {
                None if !entered => self.naming = Some(s),
                Some(pop::Ended::Left) => {}
                _ if !s.trim().is_empty() => {
                    let seek = self.as_seek();
                    match self.shelf.borrow_mut().save(s.trim(), seek) {
                        Ok(()) => cx.toast("bookmark", format!("Saved as \"{}\"", s.trim())),
                        Err(e) => cx.toast("triangle-alert", e),
                    }
                }
                _ => {}
            }
        }
        match self.pop {
            Some("infos") => {
                let infos = self.source.infos(&self.ask.kind);
                let mut turn = None;
                let mut reset = false;
                let p = pop::Pop::long(("infos", ui.scope_id()), "info", "Infos").at(place).wide(380.0).show(&ctx, |ui| {
                    let on: Vec<String> = self.columns().into_iter().map(|c| c.0.name).collect();
                    ScrollArea::vertical().max_height((at.height() - 120.0).max(160.0)).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for (title, show) in [("Shown", true), ("Not shown", false)] {
                            ui.faint(title);
                            for k in infos.iter().filter(|k| on.contains(&k.name) == show) {
                                ui.horizontal(|ui| {
                                    let mut c = show;
                                    if metalcore::toggle::check(ui, &mut c, &k.title).tip(&k.about).clicked() {
                                        turn = Some(k.name.clone());
                                    }
                                });
                            }
                        }
                    });
                    reset = ui.btn("rotate-ccw", "As at first", "The infos that are usually shown here").clicked();
                });
                if let Some(n) = turn {
                    self.turn_column(&n);
                }
                if reset {
                    self.seek.show.clear();
                }
                if p.ended.is_some() {
                    self.pop = None;
                }
            }
            Some("filters") => {
                let p = pop::Pop::long(("quick", ui.scope_id()), "funnel", "Quick filters").at(place).wide(380.0).show(&ctx, |ui| {
                    let find = self.ask.find.clone();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!find.trim().is_empty(), Btn::new("Save the search as a filter").icon("plus").tip("What is in the search bar becomes a button here")).clicked() {
                            self.shelf.borrow_mut().filters.push(Filter { filter: find.trim().to_string(), find: Some(find.trim().into()), on: true, ..Default::default() });
                            self.shelf.borrow().save_filters();
                            self.ask.find.clear();
                        }
                        let mut any = self.shelf.borrow().any;
                        if ui.lit(&mut any, "", "Any of them", "One filter that fits is enough. Otherwise all must fit").clicked() {
                            self.shelf.borrow_mut().any = any;
                        }
                    });
                    let mut kill = None;
                    ui.horizontal_wrapped(|ui| {
                        let l = self.shelf.borrow().filters.clone();
                        if l.is_empty() {
                            ui.faint("None yet. Type a search, and save it here.");
                        }
                        for (n, f) in l.iter().enumerate() {
                            let mut on = f.on;
                            let r = ui.lit(&mut on, f.icon.as_deref().unwrap_or("funnel"), &f.filter, f.find.as_deref().unwrap_or(""));
                            if r.clicked() {
                                self.shelf.borrow_mut().filters[n].on = on;
                            }
                            pop::context_menu(&r, |ui| {
                                if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() {
                                    kill = Some(n);
                                }
                            });
                        }
                    });
                    if let Some(n) = kill {
                        self.shelf.borrow_mut().filters.remove(n);
                        self.shelf.borrow().save_filters();
                    }
                });
                if p.ended.is_some() {
                    self.pop = None;
                }
            }
            _ => {}
        }
        // Tags are written in a pop-up where there is no place for them on the thing itself.
        let in_table = self.kind_of_view() == ViewKind::Table && self.columns().iter().any(|c| c.0.name == "tags");
        if let Some(e) = self.edit.take_if(|e| e.info == "tags" && !in_table) {
            let mut l: Vec<String> = e.text.split(", ").filter(|s| !s.is_empty()).map(String::from).collect();
            let known: Vec<String> = self.source.values("tags").into_iter().map(|v| plain(&v.0)).collect();
            let p = pop::Pop::long(("tags", ui.scope_id()), "tag", "Tags").at(place).wide(320.0).confirm(Some("Save")).show(&ctx, |ui| {
                metalcore::Tags { faint: "Add a tag", known: &known, hue: None }.show(ui, &mut l);
            });
            match p.ended {
                None => self.edit = Some(Edit { text: l.join(", "), ..e }),
                Some(pop::Ended::Left) => {}
                _ => { let ids = if self.selected.contains(&e.id) { self.selected.iter().cloned().collect() } else { vec![e.id] }; self.did.push(Did::Set(ids, "tags".into(), json!(l))) }
            }
        }
    }
}
