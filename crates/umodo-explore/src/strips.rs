//! The strips at the top: where things are looked for, what they are, and the search bar.

use crate::explorer::{Did, Explorer, take_kind};
use umodo_sdk::explore::Kind;
use crate::source::Tree;
use egui::{Id, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use metalcore::draw::line;
use metalcore::flow::{self, Names};
use metalcore::{Btn, Field, Metal, Tips, icons, nest, pop, th};
use umodo_host::{Carry, Cx, How, View};

const GAP: f32 = 3.0;

/// The option of a view that says what is open.
const PACKS: &str = "open-packs";

/// How much of the row the setup strip has where the search strip is beside it.
const SETUP: f32 = 0.47;

impl Explorer {
    pub(crate) fn select(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let t = th(ui);
        let find = Id::unique(("explorer-find", ui.scope_id()));
        ui.spacing_mut().item_spacing = vec2(GAP, 4.0);
        let packs = self.source.packs();
        let trees = if packs.is_empty() { self.source.trees() } else { vec![] };
        // Only the first row gives way to the icons in the corners of the area.
        let mut first = true;
        let mut row = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui)| {
            if std::mem::take(&mut first) { v.first_row(ui, |ui| f(ui)) } else { ui.horizontal(|ui| f(ui)).inner }
        };
        // Everything beside a round button is at the height of its middle.
        let usual = ui.spacing().interact_size.y;
        let high = Btn::around(&t);
        // Things that belong to a time are looked for by it too.
        let when = self.period_info();
        let now = cx.now();
        let key = ui.scope_id().with("period-wide");
        let period: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(480.0);
        let same_row = when.is_some() && ui.available_width() > period + 300.0;
        let strip = |e: &mut Explorer, ui: &mut Ui| {
            if let Some(k) = &when {
                let from = ui.cursor().min.x;
                e.period_strip(ui, k, &now);
                let is = ui.min_rect().max.x - from;
                ui.data_mut(|d| d.insert_temp(key, is));
            }
        };
        if !packs.is_empty() {
            row(ui, &mut |ui| self.packs_strip(ui, &packs));
        }
        if !trees.is_empty() {
            row(ui, &mut |ui| {
                if same_row {
                    let w = ui.available_width() - period - 12.0;
                    let r = Rect::from_min_size(ui.cursor().min, vec2(w, ui.available_height()));
                    let used = flow::within(ui, r, "address", |ui| { self.address(ui, cx, &trees); ui.min_rect().height() });
                    ui.allocate_exact_size(vec2(w + 6.0, used), Sense::hover());
                    strip(self, ui);
                } else {
                    self.address(ui, cx, &trees);
                }
            });
        }
        if when.is_some() && (trees.is_empty() || !same_row) {
            row(ui, &mut |ui| flow::middle(ui, |ui| strip(self, ui)));
        }
        let wide = ui.available_width();
        ui.spacing_mut().interact_size.y = high;
        let beside = self.setup_needs(ui, 2) / SETUP <= wide && wide * (1.0 - SETUP) >= 250.0;
        if beside && self.tall.is_none() {
            row(ui, &mut |ui| {
                let all = ui.available_width();
                let from = ui.cursor().min.x;
                self.setup(ui, cx, (all * SETUP).floor() - GAP * 2.0);
                let x = from + (all * SETUP).floor();
                let y = ui.min_rect().y_range().shrink(4.0);
                ui.painter().vline(x + 0.5, y, egui::Stroke::new(1.0, t.c.border_strong));
                ui.add_space((x + GAP * 2.0 - ui.cursor().min.x).max(0.0));
                let w = ui.available_width();
                self.search(ui, cx, v, find, w, None);
            });
        } else {
            let mut base = 0.0;
            row(ui, &mut |ui| {
                let w = ui.available_width();
                self.setup(ui, cx, w);
                base = ui.min_rect().center().y + t.row() / 2.0;
            });
            ui.horizontal(|ui| {
                let w = ui.available_width();
                // Where its lower edge is while it has one line: in the row above, if there is room for it.
                self.search(ui, cx, v, find, w, beside.then_some(base));
            });
        }
        ui.spacing_mut().interact_size.y = usual;
    }

    // ---- The address.

    /// The address: its parts as buttons in the middle, and as text while it is written.
    pub(crate) fn address(&mut self, ui: &mut Ui, cx: &mut Cx, trees: &[Tree]) {
        let t = th(ui);
        let id = Id::unique(("explorer-at", ui.scope_id()));
        let all = nest::moat(ui, "address", t.row());
        let ground = ui.interact(all, id.with("ground"), Sense::click());
        if ground.hovered() && self.at_edit.is_none() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        if ground.clicked() && self.at_edit.is_none() {
            self.at_edit = Some(self.ask.at.clone());
            self.focus_at = true;
        }
        let inner = all.shrink2(vec2(4.0, 0.0));
        let icon = Btn::new("").icon("x").flat().needs(ui);
        let pick = if trees.len() > 1 { Btn::new("").icon(self.ask.tree.icon()).arrow().flat().needs(ui) + 2.0 } else { 0.0 };
        let here = self.is_here_only();
        let turn = if !self.ask.at.is_empty() || here { icon + 2.0 + if here { 0.0 } else { self.levels_button().needs(ui) + 2.0 } } else { 0.0 };
        // How wide all of it is, which begins so far to the left of the middle.
        let begin = |ui: &mut Ui, w: f32| ui.new_child(UiBuilder::new().id_salt("at").max_rect(inner.with_min_x((inner.center().x - w / 2.0).max(inner.min.x).floor())).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if let Some(mut s) = self.at_edit.take() {
            let need = line(ui, &s, t.font(), t.c.text, f32::INFINITY).size().x + 60.0;
            let field = need.max(300.0).min(inner.width() - pick - turn - 4.0).max(60.0);
            let mut u = begin(ui, field + pick + turn);
            let ui = &mut u;
            ui.spacing_mut().item_spacing.x = 2.0;
            self.pick_tree(ui, trees);
            let faint = match self.ask.tree { Tree::Folders => "Folder", Tree::Tags => "Tag", Tree::Contexts => "Context" };
            let typed = Field::new(&mut s).id(id).icon(self.ask.tree.icon()).faint(faint).wide(field).focus(self.focus_at).show(ui);
            if typed.has_focus() {
                self.focus_at = false;
            }
            if typed.entered {
                let at = s.trim().trim_end_matches(['/', '\\']).replace('\\', "/");
                self.go_in(self.ask.tree, &at);
            } else if !(typed.done && !self.focus_at) && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.at_edit = Some(s);
            }
            self.turn_here(ui, here);
            return;
        }
        const ARROW: f32 = 15.0;
        let parts: Vec<String> = self.ask.at.split('/').filter(|p| !p.is_empty()).map(String::from).collect();
        let every = Btn::new(if parts.is_empty() { "Everywhere" } else { "" }).icon(self.ask.tree.icon()).flat().tip("Everything");
        let around = pick + every.needs(ui) + 2.0 + icon + turn;
        let room = inner.width() - around;
        // From the end, as many parts as there is room for. The one that is shown is always there, cut if it has to be.
        let sizes: Vec<f32> = parts.iter().map(|p| ARROW + Btn::new(p.as_str()).flat().most(220.0).needs(ui).min(220.0) + 4.0).collect();
        const DOTS: f32 = 22.0;
        let (mut from, mut sum) = (parts.len(), 0.0);
        while from > 0 && (from == parts.len() || sum + sizes[from - 1] + if from > 1 { DOTS } else { 0.0 } <= room) {
            from -= 1;
            sum += sizes[from];
        }
        let dots = if from > 0 { DOTS } else { 0.0 };
        let mut u = begin(ui, around + sum.min(room - dots) + dots);
        let ui = &mut u;
        ui.spacing_mut().item_spacing.x = 2.0;
        self.pick_tree(ui, trees);
        let mut to = None;
        if ui.add(every).clicked() {
            to = Some(String::new());
        }
        if from > 0 {
            let up = parts[..from].join("/");
            if ui.add(Btn::new("…").flat().wide(DOTS - 2.0).tip(up.as_str())).clicked() {
                to = Some(up);
            }
        }
        let end = inner.max.x - icon - turn - 2.0;
        for (n, p) in parts.iter().enumerate().skip(from) {
            // The arrow is at the height of the names, whatever else is in the row.
            let (r, _) = ui.allocate_exact_size(vec2(ARROW - 4.0, t.row()), Sense::hover());
            icons::paint(ui.painter(), r.center(), "chevron-right", t.size.text, t.c.text_2);
            let path = parts[..=n].join("/");
            let room = (end - ui.cursor().min.x).clamp(24.0, 220.0);
            let r = ui.add(Btn::new(p.as_str()).flat().most(room).tip(path.as_str()));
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
        if ui.add(Btn::new("").icon("pencil").flat().tip("Write the address").hot("F4")).clicked() {
            self.at_edit = Some(self.ask.at.clone());
            self.focus_at = true;
        }
        self.turn_here(ui, here);
    }

    fn pick_tree(&mut self, ui: &mut Ui, trees: &[Tree]) {
        if trees.len() < 2 {
            return;
        }
        let b = ui.add(Btn::new("").icon(self.ask.tree.icon()).arrow().flat().tip(format!("Browse by {}", self.ask.tree.title().to_lowercase())));
        pop::menu(&b, |ui| {
            for tr in trees {
                if pop::menu_check(ui, self.ask.tree == *tr, tr.title(), "").clicked() {
                    self.go_in(*tr, "");
                }
            }
        });
    }

    fn turn_here(&mut self, ui: &mut Ui, mut here: bool) {
        if self.ask.at.is_empty() && !here {
            return;
        }
        let tip = if here { "Only what is right here. A click shows what is below it too" } else { "What is here and everything below it. A click shows only what is right here" };
        let was = here;
        if ui.lit(&mut here, "corner-down-right", "", tip).clicked() {
            self.turn_here_only();
        }
        if was {
            return;
        }
        let b = ui.add(self.levels_button().tip("How many levels below are shown"));
        pop::menu(&b, |ui| {
            pop::menu_title(ui, "Levels below");
            for n in [None, Some(1), Some(2), Some(3), Some(4), Some(5)] {
                if pop::menu_check(ui, self.ask.levels == n, &n.map_or("All".to_string(), |n| n.to_string()), "").clicked() {
                    self.ask.levels = n;
                    self.did.push(Did::Changed);
                }
            }
        });
    }

    fn levels_button(&self) -> Btn<'static> {
        Btn::new(self.ask.levels.filter(|l| *l > 0).map_or("All".to_string(), |l| l.to_string())).arrow().flat()
    }

    // ---- What is packed.

    /// Which of the source's packs are open.
    pub(crate) fn packs_on(&self) -> Vec<bool> {
        let said = self.seek.view.as_ref().and_then(|v| v.options.get(PACKS)).and_then(|v| v.as_array());
        self.source.packs().iter().map(|p| said.map_or(p.open, |l| l.iter().any(|x| x == p.name.as_str()))).collect()
    }

    /// Whether one of them is open.
    pub fn is_open_pack(&self, n: usize) -> bool {
        self.packs_on().get(n).copied().unwrap_or(false)
    }

    /// Opens or packs one of them.
    pub fn turn_pack(&mut self, name: &str, open: bool) {
        let packs = self.source.packs();
        let on = self.packs_on();
        let l: Vec<&str> = packs.iter().zip(on).filter(|(p, on)| if p.name == name { open } else { *on }).map(|p| p.0.name.as_str()).collect();
        let l = serde_json::json!(l);
        self.view_mut().options.insert(PACKS.into(), l);
        self.did.push(Did::Changed);
    }

    /// In the place of an address: what is shown as one thing, and what with everything in it.
    fn packs_strip(&mut self, ui: &mut Ui, packs: &[crate::source::Pack]) {
        let on = self.packs_on();
        nest::seg().show(ui, |ui| {
            let w = ui.available_width();
            let least = Btn::new("").icon("x").needs(ui);
            // As many steps as there are, all of the same width.
            let each = ((w + GAP) / packs.len() as f32 - GAP).floor().max(least);
            let mut turn = None;
            flow::strip(ui, "packs", |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (p, on) in packs.iter().zip(&on) {
                    let tip = if !p.none.is_empty() { format!("{}: {}", p.name, p.none) } else if *on { format!("Pack {}", p.name) } else { format!("Open {}\n{}", p.name, p.about) };
                    if ui.add_enabled(p.none.is_empty(), Btn::new("").icon(p.icon.as_str()).on(*on && p.none.is_empty()).wide(each).tip(tip)).clicked() {
                        turn = Some((p.name.clone(), !*on));
                    }
                }
            });
            if let Some((n, open)) = turn {
                self.turn_pack(&n, open);
            }
        });
    }

    /// Shows the window to choose infos in, or closes it. `of`: the Mini-Expo that it is about.
    pub(crate) fn fly_infos(&mut self, ui: &Ui, cx: &mut Cx, of: Option<String>) {
        let there = ui.input(|i| i.time) - self.infos_at < 0.5;
        let other = self.minis.infos != of;
        self.minis.infos = of;
        // It is there already: it only is about something else now.
        if !(there && other) {
            cx.fly(self.area, "infos", crate::infos::SIZE);
        }
    }

    // ---- What is searched, and how.

    fn new_text(&self) -> Option<(String, String)> {
        self.new.clone()
    }

    fn kind_text(&self, kinds: &[Kind]) -> (String, String) {
        {
            let now = self.kind();
            kinds.iter().find(|k| k.name == now).map_or(("shapes".to_string(), "Any".to_string()), |k| (k.icon.clone(), k.title.clone()))
        }
    }

    /// How wide the setup strip is. 0: everything with its name; 1: the arrows without; 2: only the type of things has one; 3: just
    /// icons.
    fn setup_needs(&self, ui: &Ui, step: usize) -> f32 {
        self.setup_parts(ui, step).iter().map(|p| p.1 + GAP).sum::<f32>()
    }

    /// Its buttons, each with what it needs, and whether it can be wider.
    fn setup_parts(&self, ui: &Ui, step: usize) -> Vec<(&'static str, f32, bool)> {
        let kinds = self.source.kinds();
        let icon = Btn::new("").icon("x").needs(ui);
        let mut l = vec![];
        if let Some((text, _)) = self.new_text() {
            l.push(("new", if step < 2 { Btn::new(text).icon("plus").needs(ui) } else { icon }, step < 2));
        }
        for (name, text) in [("back", "Back"), ("forward", "Forward"), ("history", "History")] {
            l.push((name, if step == 0 { Btn::new(text).icon("history").needs(ui) } else { icon }, step == 0));
        }
        if kinds.len() > 1 && !self.locked {
            let (i, text) = self.kind_text(&kinds);
            l.push(("kind", Btn::new(if step < 3 { text } else { String::new() }).icon(i).arrow().needs(ui), step < 3));
        }
        // Where nothing else can fill the row, the arrows do.
        if !l.iter().any(|p| p.2) {
            l.iter_mut().for_each(|p| p.2 = true);
        }
        let round = Btn::new("").letters("INFO").big().needs(ui);
        l.push(("ai", round, false));
        l.push(("info", round, false));
        l
    }

    fn setup(&mut self, ui: &mut Ui, cx: &mut Cx, wide: f32) {
        let step = (0..3).find(|s| self.setup_needs(ui, *s) - GAP <= wide + 0.5).unwrap_or(3);
        let parts = self.setup_parts(ui, step);
        let w = flow::shares(&parts.iter().map(|p| (p.1, p.2)).collect::<Vec<_>>(), GAP, wide);
        for ((name, ..), w) in parts.iter().zip(w) {
            let named = |s: &'static str| if step == 0 { s } else { "" };
            match *name {
                "new" => {
                    let (text, tip) = self.new_text().unwrap_or_default();
                    if ui.add(Btn::new(if step < 2 { text.as_str() } else { "" }).icon("plus").wide(w).tip(tip).hot("N")).clicked() {
                        self.did.push(Did::Act("new".into(), vec![]));
                    }
                }
                "back" => if ui.add_enabled(self.can_go(-1), Btn::new(named("Back")).icon("arrow-left").wide(w).tip("The search before this one").hot("Alt+Left")).clicked() { self.go(-1) },
                "forward" => if ui.add_enabled(self.can_go(1), Btn::new(named("Forward")).icon("arrow-right").wide(w).tip("The next search").hot("Alt+Right")).clicked() { self.go(1) },
                "history" => {
                    let b = ui.add(Btn::new(named("History")).icon("history").wide(w).tip("What was looked at before"));
                    pop::menu(&b, |ui| self.steps_menu(ui, &cx.now()));
                }
                "kind" => {
                    let kinds = self.source.kinds();
                    self.kind_drop(ui, &kinds, w, step == 3);
                }
                "ai" => {
                    if ui.add(Btn::new("").icon("bot").big().on(self.prompt.is_some()).tip("Ask AI").hot("Ctrl+I")).clicked() {
                        self.prompt = if self.prompt.is_some() { None } else { Some(crate::ask::Prompt::new(crate::ask::About::Search)) };
                    }
                }
                _ => {
                    if ui.add(Btn::new("").letters("INFO").big().tip("Which infos are shown").hot("I")).clicked() {
                        if self.mini.is_some() { self.wants_infos = true } else { self.fly_infos(ui, cx, None) }
                    }
                }
            }
        }
    }

    /// What was looked at before, the last one first.
    fn steps_menu(&mut self, ui: &mut Ui, now: &umodo_formats::time::Now) {
        pop::menu_title(ui, "Looked at before");
        let kinds = self.source.kinds();
        let today = now.local().date();
        let say = |ask: &crate::Ask, at: i64| {
            let k = kinds.iter().find(|k| k.name == ask.kind);
            let what = [ask.find.trim(), ask.at.rsplit('/').next().unwrap_or("")].into_iter().find(|s| !s.is_empty()).map(String::from).or(k.map(|k| k.title.clone())).unwrap_or("Everything".into());
            let short: String = what.chars().take(20).collect();
            let d = umodo_formats::time::Now { at, ..now.clone() }.local();
            let when = if d.date() == today { format!("{:02}:{:02}", d.hour(), d.minute()) } else { format!("{:02}/{:02}/{:02}", d.year() % 100, d.month(), d.day()) };
            (k.map_or("search".into(), |k| k.icon.clone()), if short.len() < what.len() { format!("{short}…") } else { short }, when)
        };
        // Those of this area, and then what is known from other areas and other days.
        let mut l: Vec<(Result<usize, i64>, (String, String, String))> = self.history.iter().enumerate().rev().take(200).map(|(n, s)| (Ok(n), say(&s.ask, s.at))).collect();
        let own = l.len();
        let mine: std::collections::HashSet<i64> = self.history.iter().map(|s| s.at / 1000).collect();
        let times: Vec<i64> = self.shelf.borrow().past.times().filter(|t| !mine.contains(&(t / 1000))).take(300).collect();
        for at in times {
            let s = self.shelf.borrow_mut().past.get(at);
            if let Some(s) = s {
                l.push((Err(at), say(&self.ask_of(&s), at)));
            }
        }
        let mut to = None;
        let mut clear = false;
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for (i, (n, (icon, what, when))) in l.iter().enumerate() {
                if i == own && own > 0 {
                    pop::menu_title(ui, "Earlier");
                }
                if pop::menu_item(ui, if *n == Ok(self.here) { "check" } else { icon }, what, when).clicked() {
                    to = Some(*n);
                }
            }
        });
        if l.len() > 1 {
            pop::menu_line(ui);
            clear = pop::menu_danger(ui, "trash-2", "Forget all of these", "").clicked();
        }
        if clear {
            self.shelf.borrow_mut().past.clear();
            (self.history, self.here, self.noted) = (vec![], 0, None);
            self.note();
            self.noted = None;
        }
        match to {
            Some(Ok(n)) => {
                self.note();
                self.go_to(n);
            }
            Some(Err(at)) => self.go_past(at),
            None => {}
        }
    }

    fn kind_drop(&mut self, ui: &mut Ui, kinds: &[Kind], wide: f32, bare: bool) {
        let (icon, title) = self.kind_text(kinds);
        let b = ui.add(Btn::new(if bare { String::new() } else { title }).icon(icon).arrow().wide(wide).tip("Which type of things"));
        pop::menu(&b, |ui| {
            let mut to = None;
            let now = self.kind();
            if pop::menu_check(ui, now.is_empty(), "Any", "").clicked() {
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
                        if pop::menu_item(ui, &k.icon, &k.title, if now == k.name { "•" } else { "" }).clicked() {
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
                self.set_kind(&k);
            }
        });
    }

    /// The search bar, and at its end what belongs to filters. `base`: where its lower edge is while it has one line, if that
    /// is in another row.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn search(&mut self, ui: &mut Ui, cx: &mut Cx, _v: &View, id: Id, wide: f32, base: Option<f32>) {
        let t = th(ui);
        let on = self.active_filters();
        let icon = Btn::new("").icon("x").needs(ui);
        let round = Btn::new("").letters("F").big().needs(ui);
        let ends: Vec<f32> = self.end.iter().map(|e| Btn::new(e.2.as_str()).icon(e.1.as_str()).needs(ui)).collect();
        let fixed = round + GAP + ends.iter().map(|w| w + GAP).sum::<f32>();
        let active = Btn::new("Filters Active").icon("funnel").arrow().needs(ui);
        // Its name goes before the search gets too short to be read.
        let named = matches!(flow::names(&[active], icon + 14.0, 0.0, wide - fixed - icon - GAP * 2.0 - 190.0), Names::Whole);
        let filters = if on == 0 { 0.0 } else { (if named { active } else { icon + 14.0 }) + icon + GAP * 2.0 };
        let mut s = self.ask.find.clone();
        let w = (wide - fixed - filters).max(70.0);
        let mut f = Field::new(&mut s).id(id).icon("search").faint("Search").clear().wide(w).focus(self.focus_find);
        if let Some(h) = self.tall {
            f = f.high(h);
        }
        // Its first line is at the height of the buttons beside it, and further ones go on below them.
        let (slot, _) = ui.allocate_exact_size(vec2(w, t.row()), Sense::hover());
        let shown = Rect::from_min_size(slot.min, vec2(w, self.tall.unwrap_or(t.row())));
        let typed = flow::within(ui, shown, "find", |ui| f.show(ui));
        self.in_search = typed.has_focus() || self.at_edit.is_some();
        if typed.has_focus() {
            self.focus_find = false;
        }
        let m = ui.input(|i| i.modifiers);
        // With several lines, Enter begins another one.
        let entered = typed.entered || self.tall.is_some() && typed.has_focus() && m.command && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if s != self.ask.find {
            let was = self.kind();
            self.ask.find = s;
            // A type that is written there is looked at like one that is chosen.
            if self.kind() != was {
                self.other_kind();
            }
            self.did.push(Did::Changed);
        }
        if (typed.response.changed() || entered) && self.said_word(cx, entered) {
            return;
        }
        if typed.has_focus() && self.tall.is_none() && ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) || entered {
            // On to the first result.
            typed.response.surrender_focus();
            if let Some(i) = self.row(0) && self.active.as_ref().is_none_or(|a| !self.selected.contains(&a.id)) {
                self.click(0, &i, false, false);
            }
            if entered && self.total() == 1 && let Some(i) = self.row(0) {
                self.did.push(Did::Open(i, How::Best));
            }
        }
        // Its lower edge makes it higher: the lines go on below what is beside it. A Mini-Expo has a line below it for that.
        if self.mini.is_some() {
            return self.after_search(ui, cx, on, named, shown);
        }
        let e = flow::lower_edge(ui, id.with("edge"), shown);
        if e.dragged() && let Some(p) = e.interact_pointer_pos() {
            let base = base.unwrap_or(shown.min.y + t.row());
            let to = (p.y > base + t.row() * 0.5).then(|| (p.y - shown.min.y).clamp((t.row() * 1.9).round(), 420.0));
            if to != self.tall {
                self.tall = to;
                ui.ctx().request_repaint();
            }
        }
        if e.drag_stopped() {
            self.did.push(Did::Changed);
        }
        if !typed.has_focus() {
            e.tip("Drag it down for more lines");
        }
        self.after_search(ui, cx, on, named, shown);
    }

    /// What is at the right of the search bar.
    fn after_search(&mut self, ui: &mut Ui, cx: &mut Cx, on: usize, named: bool, shown: Rect) {
        if on > 0 {
            self.active_menu(ui, on, named);
            if ui.add(Btn::new("").icon("arrow-up-to-line").tip("Move filters to search bar")).clicked() {
                self.filters_to_search(cx);
            }
        }
        for e in self.end.clone() {
            if ui.hbtn(e.4, &e.1, &e.2, &e.3).clicked() {
                self.did.push(Did::Act(e.0, vec![]));
            }
        }
        if ui.add(Btn::new("").letters("F").big().on(self.pop == Some("filters")).tip("Your filters").hot("Shift+F")).clicked() {
            self.pop = if self.pop == Some("filters") { None } else { Some("filters") };
        }
        ui.expand_to_include_rect(shown);
    }

    /// A word that stands for a saved search brings it back. The rest of the text stays.
    fn said_word(&mut self, cx: &mut Cx, entered: bool) -> bool {
        let l: Vec<_> = self.shelf.borrow().seeks.iter().filter_map(|s| s.seek.word.clone().map(|w| (w, s.clone()))).collect();
        for (w, s) in l {
            if let Some(rest) = without(&self.ask.find, &w, entered) {
                self.ask.find = rest.clone();
                self.take(&s);
                if s.seek.search.is_some() && !rest.is_empty() {
                    self.ask.find = format!("{} {rest}", self.ask.find).trim().to_string();
                }
                cx.undo_toast("bookmark", format!("\"{}\" is shown", s.name), "search-back", serde_json::Value::Null);
                return true;
            }
        }
        false
    }

    /// Shows a saved search, and says how to get back.
    pub(crate) fn take_told(&mut self, cx: &mut Cx, s: &crate::shelf::Saved) {
        if crate::mini::is_hop(s) {
            return self.hop(s);
        }
        self.take(s);
        cx.undo_toast("bookmark", format!("\"{}\" is shown", s.name), "search-back", serde_json::Value::Null);
    }

    /// What the filters let through is written into the search bar instead.
    pub(crate) fn filters_to_search(&mut self, cx: &mut Cx) {
        self.note();
        let text = self.filters_text();
        self.clear_filters();
        self.ask.find = format!("{} {text}", self.ask.find.trim()).trim().to_string();
        self.note();
        cx.undo_toast("arrow-up-to-line", "The filters are in the search bar", "search-back", serde_json::Value::Null);
    }

    /// Another type of things. Each has the view that it was looked at with last.
    pub fn set_kind(&mut self, kind: &str) {
        if self.kind() == kind {
            return;
        }
        if self.ask.kind.is_empty() {
            self.ask.find = take_kind(&self.ask.find).0;
        }
        self.ask.kind = kind.into();
        self.other_kind();
        self.did.push(Did::Changed);
    }

    /// Things of another type are looked for from now on.
    fn other_kind(&mut self) {
        // What only the one before had can't be asked for here.
        let infos = self.source.infos(&self.kind());
        self.ask.wants.retain(|w| infos.iter().any(|k| k.name == w.0));
        if self.mini.is_none() {
            self.as_last();
        }
    }

    /// The filters that are on, each with an X.
    fn active_menu(&mut self, ui: &mut Ui, on: usize, named: bool) {
        let b = ui.add(Btn::new(if named { "Filters Active" } else { "" }).icon("funnel").arrow().on(true).badge(on.to_string()).tip("Which filters are on"));
        pop::menu(&b, |ui| {
            pop::menu_title(ui, "Filters Active");
            let mut gone: Option<Box<dyn FnOnce(&mut Explorer)>> = None;
            for (n, (s, yes)) in self.ask.tags.iter().enumerate() {
                if pop::menu_item(ui, "x", &format!("{}#{s}", if *yes { "" } else { "not " }), "").clicked() {
                    gone = Some(Box::new(move |e| { e.ask.tags.remove(n); }));
                }
            }
            let infos = self.source.infos(&self.kind());
            let now = umodo_formats::time::Now::here();
            for (k, w) in &self.ask.wants {
                let i = infos.iter().find(|i| i.name == *k).cloned().unwrap_or_else(|| crate::InfoKind::text(k, &crate::explorer::pretty(k), ""));
                if pop::menu_item(ui, "x", &format!("{}: {}", i.title, w.say(&i, &now)), "").clicked() {
                    let k = k.clone();
                    gone = Some(Box::new(move |e| e.ask.set_want(&k, crate::Want::default())));
                }
            }
            for name in &self.on {
                if pop::menu_item(ui, "x", name, "").clicked() {
                    let name = name.clone();
                    gone = Some(Box::new(move |e| { e.on.remove(&name); }));
                }
            }
            pop::menu_line(ui);
            if pop::menu_item(ui, "funnel-x", "None of them", "Alt+F").clicked() {
                gone = Some(Box::new(|e| e.clear_filters()));
            }
            if let Some(f) = gone {
                f(self);
                self.did.push(Did::Changed);
            }
        });
    }

    /// The place in the middle of an area where pop-ups begin.
    pub(crate) fn pop_at(all: Rect, wide: f32) -> egui::Pos2 {
        pos2((all.center().x - wide / 2.0).max(all.min.x + 6.0), all.min.y + 24.0)
    }
}

/// A text without a word that somebody has finished: there is a space behind it, or Enter was pressed. None: it isn't in it.
fn without(text: &str, word: &str, entered: bool) -> Option<String> {
    let mut at = 0;
    for part in text.split_inclusive(char::is_whitespace) {
        let w = part.trim_end();
        if !w.is_empty() && w.eq_ignore_ascii_case(word) && (entered || w.len() < part.len()) {
            return Some(format!("{} {}", text[..at].trim_end(), text[at + part.len()..].trim_start()).trim().to_string());
        }
        at += part.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::without;

    #[test]
    fn a_word_ends_with_a_space_or_enter() {
        assert_eq!(without("rock live ", "live", false).as_deref(), Some("rock"));
        assert_eq!(without("Live rock", "live", false).as_deref(), Some("rock"));
        assert_eq!(without("rock live", "live", false), None, "it could go on");
        assert_eq!(without("rock live", "live", true).as_deref(), Some("rock"));
        assert_eq!(without("lively", "live", true), None);
    }
}
