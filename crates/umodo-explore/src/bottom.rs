//! The View Selector: how the results are shown, sorted and grouped. All of it is in the middle, and each group of buttons stays
//! together. In an upright panel, one group is below the other, as wide as the panel.

use crate::explorer::{Did, Explorer, pretty};
use crate::infos::For;
use umodo_sdk::explore::Shown;
use crate::options::{Fits, Opt, Opts, Way};
use crate::views::{ALL, is_graph, is_number};
use egui::{Response, ScrollArea, Ui, vec2};
use metalcore::flow::{self, Names};
use metalcore::{Btn, Field, Metal, Num, Setv, Slide, icons, pop, seg, th};
use serde_json::{Value as Json, json};
use umodo_formats::types::info::{Into as Split, ViewKind};
use umodo_host::{Cx, View};

/// A group of buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Views,
    Sort,
    Group,
    Size,
    Options,
    Chart,
    Presets,
    Count,
}

/// What somebody has chosen in a list of infos.
enum Picked {
    Nothing,
    Info(String),
    /// One more besides those that are chosen, or one of them less.
    More(String),
    /// One that isn't in the list.
    Other,
}

/// How groups are shown, and what each way is called.
const INTO: [(Option<Split>, &str, &str, &str); 3] = [
    (None, "rows-3", "Sections", "The groups are one below the other, each with a header"),
    (Some(Split::Tabs), "panel-top", "Tabs", "Each group is a tab"),
    (Some(Split::Pages), "file-stack", "Pages", "Each group is a page"),
];

/// How much the buttons of options say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Say {
    Icons,
    /// "Changed"
    Values,
    /// "Sort by: Changed"
    Both,
}

impl Say {
    fn of(self, title: &str, value: &str) -> String {
        match self {
            Say::Icons => String::new(),
            Say::Both if !title.is_empty() => format!("{title}: {value}"),
            _ => value.into(),
        }
    }
}

impl Explorer {
    pub(crate) fn view_section(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        if !v.flat {
            return self.view_upright(ui, cx);
        }
        let t = th(ui);
        ui.spacing_mut().item_spacing = vec2(3.0, 5.0);
        let parts = self.view_parts();
        let icon = Btn::new("").icon("x").needs(ui);
        let needs: Vec<f32> = self.view_names().iter().map(|v| Btn::new(v.1.as_str()).icon(v.2.as_str()).needs(ui)).collect();
        // Everything says all it can if there is room for that in one row; otherwise the options say less, down to icons. If that
        // isn't enough either, the views have a row of their own, where their names are cut before only the icons are left, and the
        // options have the next one.
        let what = egui::util::hash((umodo_formats::json::line(&json!(self.seek.view)), &self.custom, &self.ask.kind, needs.len(), t.size.text.to_bits()));
        let all = ui.available_width() + 0.5;
        let views = needs.iter().sum::<f32>() + 3.0 * needs.len() as f32 + 15.0;
        let mut others = |ui: &mut Ui, say: Say| {
            let mut l = flow::group_sizes(ui, ("view", say, what), parts.len(), |ui, n| self.view_part(ui, cx, parts[n], say, Names::Whole));
            l[0].x = 0.0;
            flow::groups_wide(&l)
        };
        let (say, names) = match [Say::Both, Say::Values, Say::Icons].into_iter().find(|s| views + others(ui, *s) <= all) {
            Some(say) => (say, Names::Whole),
            None => ([Say::Both, Say::Values].into_iter().find(|s| others(ui, *s) <= all).unwrap_or(Say::Icons), flow::names(&needs, icon, 3.0, all)),
        };
        flow::groups(ui, ("view", say, what), parts.len(), |ui, n| self.view_part(ui, cx, parts[n], say, names));
    }

    /// The groups of buttons that there are for this view, in their order.
    fn view_parts(&self) -> Vec<Part> {
        let kind = self.kind_of_view();
        let mut l = vec![Part::Views];
        if self.custom.is_none() {
            let graph = is_graph(&kind);
            if (!graph || self.opts().on("below")) && kind != ViewKind::Lanes {
                l.push(Part::Sort);
            }
            if kind != ViewKind::Tree {
                l.push(Part::Group);
            }
            if !graph && kind != ViewKind::Lanes {
                l.push(Part::Size);
            }
            if !graph && !self.options().is_empty() {
                l.push(Part::Options);
            }
        }
        l.extend([Part::Chart, Part::Presets, Part::Count]);
        l
    }

    fn view_part(&mut self, ui: &mut Ui, cx: &mut Cx, p: Part, say: Say, names: Names) {
        match p {
            Part::Views => for n in 0..self.view_names().len() { self.view_button(ui, n, names, None) },
            Part::Sort => self.levels(ui, cx, true, say, None),
            Part::Group => self.levels(ui, cx, false, say, None),
            Part::Size => self.size_slide(ui, 90.0),
            Part::Options => self.flat_options(ui, cx, say),
            Part::Chart => {
                self.chart_button(ui, say != Say::Icons || is_graph(&self.kind_of_view()) && names != Names::Icons, None);
                if self.custom.is_none() && is_graph(&self.kind_of_view()) {
                    self.flat_options(ui, cx, say);
                }
            }
            Part::Presets => self.presets(ui, cx, 2, say != Say::Icons),
            Part::Count => {
                let t = th(ui);
                metalcore::show::entry(ui, "", &self.count_text(), t.small(), t.c.muted);
            }
        }
    }

    fn count_text(&self) -> String {
        let (n, chosen) = (self.total(), self.selected.len());
        if chosen > 1 { format!("{chosen} of {n} selected") } else { format!("{n} thing{}", if n == 1 { "" } else { "s" }) }
    }

    /// The same groups, one below the other.
    fn view_upright(&mut self, ui: &mut Ui, cx: &mut Cx) {
        ScrollArea::vertical().id_salt("view").auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 4.0);
            let needs: Vec<(f32, bool)> = self.view_names().iter().map(|v| (Btn::new(v.1.as_str()).icon(v.2.as_str()).needs(ui), true)).collect();
            flow::bricks(ui, "views", &needs, usize::MAX, |ui, n, w| self.view_button(ui, n, Names::Whole, Some(w)));
            let w = ui.available_width();
            self.chart_button(ui, true, Some(w));
            ui.spacing_mut().item_spacing.y = 6.0;
            let parts = self.view_parts();
            for (p, icon, title) in [(Part::Sort, "arrow-up-down", "Sort by"), (Part::Group, "group", "Group by")] {
                if parts.contains(&p) {
                    seg().badge(icon, title).show(ui, |ui| {
                        let w = ui.available_width();
                        self.levels(ui, cx, p == Part::Sort, Say::Values, Some(w));
                    });
                }
            }
            let l = self.options();
            if parts.contains(&Part::Size) || !l.is_empty() {
                let kind = self.kind_of_view();
                let (title, icon) = ALL.iter().find(|a| a.0 == kind).map_or(("View", "layout-grid"), |a| (a.1, a.2));
                seg().badge(icon, title).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let o = self.opts();
                    if parts.contains(&Part::Size) {
                        let ((title, tip), least) = (self.size_text(), self.least_size());
                        let mut s = self.size().round().max(least) as f64;
                        if Setv::new("scaling", title).tip(tip).slide(ui, &mut s, least as f64, 260.0, 1.0, "", self.usual_size() as f64).changed {
                            self.set_size(s as f32);
                        }
                    }
                    for x in &l {
                        self.setv(ui, cx, x, &o);
                        if self.swaps_after(x) {
                            self.swap_button(ui, true);
                        }
                    }
                });
            }
            flow::middle(ui, |ui| self.presets(ui, cx, 2, true));
            flow::middle(ui, |ui| ui.faint(&self.count_text()));
        });
    }

    // ---- The views.

    /// The views that have a button: what they are called inside, their names and icons. Charts share one.
    fn view_names(&self) -> Vec<(Result<ViewKind, String>, String, String)> {
        ALL.iter().filter(|v| !is_graph(&v.0)).map(|(k, title, icon)| (Ok(k.clone()), title.to_string(), icon.to_string())).chain(self.extra.iter().map(|(name, title, icon)| (Err(name.clone()), title.clone(), icon.clone()))).collect()
    }

    /// What this type of things would need to have for a view to make sense.
    fn lacks(&self, k: &ViewKind) -> Option<&'static str> {
        let infos = self.source.infos(&self.ask.kind);
        let has = |f: &dyn Fn(&crate::InfoKind) -> bool| infos.iter().any(f);
        match k {
            ViewKind::Lanes if !has(&|k| k.shown == Shown::Time) => Some("these things have no info that says when they begin"),
            ViewKind::Bubbles if infos.iter().filter(|k| is_number(k) || k.shown == Shown::Time).count() < 2 => Some("these things don't have two numbers"),
            _ => None,
        }
    }

    /// All views and what belongs to them, in the middle: for the key V.
    pub(crate) fn views_pop(&mut self, ui: &mut Ui, cx: &mut Cx) {
        const WIDE: f32 = 420.0;
        let p = metalcore::Pop::long(("views", ui.scope_id()), "layout-grid", "View Selector").at(Explorer::pop_at(ui.max_rect(), WIDE)).wide(WIDE).show(ui.ctx(), |ui| {
            // It scrolls only if the window hasn't got room for all of it.
            ui.set_max_height((ui.ctx().content_rect().height() * 0.72).max(240.0));
            self.view_upright(ui, cx);
        });
        if p.ended.is_some() {
            self.pop = None;
        }
    }

    /// The wheel goes through the views while the key V is held.
    pub(crate) fn wheel_views(&mut self, ui: &mut Ui) {
        let held = ui.input(|i| i.key_down(egui::Key::V) && !i.modifiers.any()) && ui.memory(|m| m.focused().is_none());
        if !held {
            // The list of them was only there to see where one is.
            if std::mem::take(&mut self.wheeled) && self.pop == Some("views") {
                self.pop = None;
            }
            return;
        }
        let mut steps = 0.0;
        if self.results.is_some() || self.wheeled {
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    let egui::Event::MouseWheel { unit, delta, .. } = e else { return true };
                    steps += if *unit == egui::MouseWheelUnit::Point { delta.y / 40.0 } else { delta.y };
                    false
                });
                i.smooth_scroll_delta = egui::Vec2::ZERO;
            });
        }
        if steps == 0.0 {
            return;
        }
        self.wheeled = true;
        let l: Vec<_> = self.view_names().into_iter().map(|v| v.0).filter(|k| k.as_ref().ok().is_none_or(|k| self.lacks(k).is_none())).collect();
        let now = self.kind_of_view();
        let at = l.iter().position(|k| match k { Ok(k) => self.custom.is_none() && *k == now, Err(c) => self.custom.as_ref() == Some(c) });
        let by = if steps > 0.0 { -1 } else { 1 };
        let n = at.map_or(0, |n| (n as i32 + by).rem_euclid(l.len() as i32) as usize);
        match l[n].clone() {
            Ok(k) => self.show_as(k),
            Err(c) => { self.custom = Some(c); self.did.push(Did::Changed) }
        }
    }

    fn view_button(&mut self, ui: &mut Ui, n: usize, names: Names, wide: Option<f32>) {
        let (k, title, icon) = self.view_names().swap_remove(n);
        let on = match &k { Ok(k) => self.custom.is_none() && self.kind_of_view() == *k, Err(c) => self.custom.as_ref() == Some(c) };
        let lacks = k.as_ref().ok().and_then(|k| self.lacks(k));
        let mut b = Btn::new(if names == Names::Icons { "" } else { title.as_str() }).icon(icon).on(on).tip(lacks.map_or(title.clone(), |l| format!("{title}: {l}")));
        if n < 9 {
            b = b.hot(format!("Alt+{}", n + 1));
        }
        if let Names::Cut(w) = names {
            b = b.most(w);
        }
        if let Some(w) = wide {
            b = b.wide(w);
        }
        if ui.add_enabled(lacks.is_none(), b).clicked() {
            match k {
                Ok(k) => self.show_as(k),
                Err(name) => { self.custom = Some(name); self.did.push(Did::Changed) }
            }
        }
    }

    /// Charts share a button. The options of the one that is shown are right beside it.
    fn chart_button(&mut self, ui: &mut Ui, named: bool, wide: Option<f32>) {
        let now = self.kind_of_view();
        let graph = ALL.iter().find(|a| is_graph(&a.0) && a.0 == now && self.custom.is_none());
        let mut b = Btn::new(if named { graph.map_or("Charts", |g| g.1) } else { "" }).icon(graph.map_or("chart-pie", |g| g.2)).on(graph.is_some()).arrow().tip("Charts");
        if let Some(w) = wide {
            b = b.wide(w);
        }
        let b = ui.add(b);
        let mut to = None;
        pop::menu(&b, |ui| {
            pop::menu_title(ui, "Charts");
            for (k, title, icon) in ALL.iter().filter(|a| is_graph(&a.0)) {
                let lacks = self.lacks(k);
                let r = ui.add_enabled_ui(lacks.is_none(), |ui| pop::menu_item(ui, if graph.is_some_and(|g| g.0 == *k) { "check" } else { icon }, title, "")).inner;
                if r.clicked() {
                    to = Some(k.clone());
                }
                if let Some(l) = lacks {
                    use metalcore::Tips;
                    r.tip(format!("{title}: {l}"));
                }
            }
        });
        if let Some(k) = to {
            self.show_as(k);
        }
    }

    /// What the size is called where things are in rows, and elsewhere.
    fn size_text(&self) -> (&'static str, &'static str) {
        match self.kind_of_view() {
            ViewKind::Table | ViewKind::List | ViewKind::Tree => ("Row height", "How high the rows are. Alt and the wheel do it too"),
            _ => ("Size", "How large things are. Alt and the wheel do it too"),
        }
    }

    /// How large things are as long as nobody has said it.
    pub(crate) fn usual_size(&self) -> f32 {
        match self.kind_of_view() { ViewKind::Icons => 64.0, ViewKind::Tiles => 40.0, ViewKind::Cards | ViewKind::Bricks | ViewKind::Board => 120.0, _ => 22.0 }
    }

    fn size_slide(&mut self, ui: &mut Ui, long: f32) {
        let t = th(ui);
        let (r, _) = ui.allocate_exact_size(vec2(t.size.text * 1.5, t.row()), egui::Sense::hover());
        icons::paint(ui.painter(), r.center(), "scaling", t.size.text * 1.15, t.c.text_2);
        let mut s = self.size();
        let (title, tip) = self.size_text();
        let least = self.least_size();
        s = s.max(least);
        if ui.add(Slide::new(&mut s, least.into(), 260.0).long(long).tip(&format!("{title}: {}{}", tip[..1].to_lowercase(), &tip[1..]))).changed() {
            self.set_size(s);
        }
    }

    /// Rows are never less high than their texts.
    fn least_size(&self) -> f32 {
        if matches!(self.kind_of_view(), ViewKind::Table | ViewKind::List | ViewKind::Tree) { self.usual_size() } else { 16.0 }
    }

    /// None is saved for the usual one.
    fn set_size(&mut self, s: f32) {
        self.view_mut().size = (s.round() != self.usual_size()).then_some(s.round() as f64);
        self.did.push(Did::Changed);
    }

    // ---- Sorting and grouping.

    /// What an info is called, also with the steps that it is put together by, and as the number of things.
    pub(crate) fn said_by(&self, s: &str) -> String {
        let (name, step) = s.split_once(" by ").map_or((s, None), |(a, b)| (a, Some(b)));
        let title = match name {
            "title" => "Name".to_string(),
            "count" => "How many".to_string(),
            "kind" if !self.source.infos(&self.ask.kind).iter().any(|k| k.name == "kind") => "Type".to_string(),
            n => self.columns().into_iter().map(|c| c.0).chain(self.source.infos(&self.ask.kind)).find(|k| k.name == n).map_or_else(|| if n.contains(['.', '=']) { self.info_named(n).title } else { pretty(n) }, |k| k.title),
        };
        match step { Some(s) => format!("{title} by {s}"), None => title }
    }

    /// The levels of sorting or of grouping: a button for each, and one that adds another. `wide`: each has a row of its own.
    fn levels(&mut self, ui: &mut Ui, cx: &mut Cx, sort: bool, say: Say, wide: Option<f32>) {
        enum Act {
            Cut(usize),
            Put(usize, String),
            Add(String),
            Ask(usize),
        }
        let v = self.view();
        let l = if sort { v.sort.clone() } else { v.group.clone() };
        let (icon, title, none, then) = if sort { ("arrow-up-down", "Sort by", "Usual order", "Then sort by") } else { ("group", "Group by", "Nothing", "Then group by") };
        let small = Btn::new("").icon("x").needs(ui) + 3.0;
        let act = std::cell::Cell::new(None);
        let plus = |e: &Explorer, ui: &mut Ui| {
            let b = ui.add(Btn::new("").icon("plus").tip(then));
            match e.info_menu(&b, then, &[], "", Fits::Any, true, !sort, false) {
                Some(Picked::Info(s) | Picked::More(s)) => act.set(Some(Act::Add(s))),
                Some(Picked::Other) => act.set(Some(Act::Ask(l.len()))),
                _ => {}
            }
        };
        let row = |e: &Explorer, ui: &mut Ui, n: usize| {
            let now = l.get(n).map(|s| s.strip_suffix(" desc").map_or((s.as_str(), false), |s| (s, true)));
            let said = now.map(|s| e.said_by(s.0));
            // The last one has the button for another one beside it.
            let last = wide.is_some() && n + 1 == l.len();
            let text = match (&said, wide) { (Some(s), None) if n == 0 => say.of(title, s), (Some(s), _) => say.of("", s), (None, Some(_)) => none.into(), _ => say.of("", title) };
            let b = Btn::new(text).icon(icon).arrow().tip(match (&said, n) { (None, _) => title.to_string(), (Some(s), 0) => format!("{title}: {s}"), (Some(s), _) => format!("{then}: {s}") });
            let b = ui.add(match wide {
                Some(w) => b.wide(w - small * (now.is_some() as u8 + last as u8) as f32),
                None => b.most(if say == Say::Both { 260.0 } else { 190.0 }),
            });
            let picked = e.info_menu(&b, if n == 0 { title } else { then }, &now.map(|s| s.0.to_string()).into_iter().collect::<Vec<_>>(), if n == 0 { none } else { "Nothing more" }, Fits::Any, true, !sort, false);
            match picked {
                Some(Picked::Nothing) => act.set(Some(Act::Cut(n))),
                Some(Picked::Info(s) | Picked::More(s)) => act.set(Some(Act::Put(n, if now.is_some_and(|x| x.1) { format!("{s} desc") } else { s }))),
                Some(Picked::Other) => act.set(Some(Act::Ask(n))),
                None => {}
            }
            if let Some((s, down)) = now {
                let (i, tip) = if down { ("arrow-down", "Highest first") } else { ("arrow-up", "Lowest first") };
                if ui.add(Btn::new("").icon(i).tip(tip)).clicked() {
                    act.set(Some(Act::Put(n, if down { s.to_string() } else { format!("{s} desc") })));
                }
            }
            if last {
                plus(e, ui);
            }
        };
        for n in 0..l.len().max(1) {
            if wide.is_some() { ui.horizontal(|ui| row(self, ui, n)); } else { row(self, ui, n) }
        }
        let kind = self.kind_of_view();
        if !sort && !l.is_empty() && !matches!(kind, ViewKind::Board | ViewKind::Lanes | ViewKind::Treemap | ViewKind::Pie | ViewKind::Nodes) {
            let into = self.split_into();
            // A chart can't have sections.
            let all: Vec<_> = INTO.iter().filter(|i| i.0.is_some() || !is_graph(&kind)).collect();
            let at = all.iter().position(|i| i.0 == into).unwrap_or(0);
            let b = Btn::new(say.of("", all[at].2)).icon(all[at].1).tip(format!("{}: {}", all[at].2, all[at].3));
            if ui.add(match wide { Some(w) => b.wide(w), None => b }).clicked() {
                self.view_mut().into = all[(at + 1) % all.len()].0.clone();
                self.tab = 0;
                self.did.push(Did::Changed);
            }
        }
        if wide.is_none() && !l.is_empty() {
            plus(self, ui);
        }
        let mut new = l.clone();
        match act.take() {
            Some(Act::Cut(n)) => new.truncate(n),
            Some(Act::Put(n, s)) => if n < new.len() { new[n] = s } else { new.push(s) },
            Some(Act::Add(s)) => {
                new.retain(|x| x.trim_end_matches(" desc") != s);
                new.push(s);
            }
            Some(Act::Ask(n)) => self.choose_info(ui, cx, if sort { For::Sort(n) } else { For::Group(n) }),
            None => {}
        }
        if new != l {
            let v = self.view_mut();
            if sort { v.sort = new } else { v.group = new }
            self.tab = 0;
            self.did.push(Did::Changed);
        }
    }

    /// How groups are shown. Charts show one at a time, since a part of an axis is no section.
    pub(crate) fn split_into(&self) -> Option<Split> {
        let kind = self.kind_of_view();
        let v = self.view();
        if v.into.is_none() && is_graph(&kind) && !v.group.is_empty() && !matches!(kind, ViewKind::Treemap | ViewKind::Pie | ViewKind::Nodes) { Some(Split::Tabs) } else { v.into }
    }

    /// The infos to choose from: those that are shown come first. `steps`: times can be put together by days, weeks and so on.
    #[allow(clippy::too_many_arguments)]
    fn info_menu(&self, b: &Response, title: &str, now: &[String], none: &str, fits: Fits, name: bool, steps: bool, several: bool) -> Option<Picked> {
        let mut out = None;
        pop::menu(b, |ui| {
            pop::menu_title(ui, title);
            let shown: Vec<String> = self.columns().into_iter().map(|c| c.0.name).collect();
            let all = self.source.infos(&self.ask.kind);
            let (a, b): (Vec<_>, Vec<_>) = all.into_iter().filter(|k| fits.fits(k)).partition(|k| shown.contains(&k.name));
            let known: Vec<&str> = a.iter().chain(&b).map(|k| k.name.as_str()).collect();
            let more = ui.input(|i| i.modifiers.command || i.modifiers.shift) && several;
            let pick = |s: &str| if more { Picked::More(s.into()) } else { Picked::Info(s.into()) };
            ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                if !none.is_empty() && pop::menu_check(ui, now.is_empty() || now.iter().any(|n| n == "count"), none, "").clicked() {
                    out = Some(if more { Picked::More("count".into()) } else { Picked::Nothing });
                }
                if name && fits == Fits::Any && pop::menu_item(ui, if now.iter().any(|n| n == "title") { "check" } else { "case-sensitive" }, "Name", "").clicked() {
                    out = Some(pick("title"));
                }
                // One that somebody chose elsewhere is there too.
                for n in now.iter().filter(|n| !known.contains(&n.split(" by ").next().unwrap_or(n)) && !matches!(n.as_str(), "title" | "count")) {
                    pop::menu_item(ui, "check", &self.said_by(n), "");
                }
                for (part, l) in [&a, &b].into_iter().enumerate() {
                    if part == 1 && !a.is_empty() && !b.is_empty() {
                        pop::menu_line(ui);
                    }
                    for k in l {
                        let on = now.iter().any(|n| n.split(" by ").next() == Some(k.name.as_str()));
                        let icon = if on { "check" } else if k.icon.is_empty() { "dot" } else { k.icon.as_str() };
                        if steps && k.shown == Shown::Time {
                            pop::submenu(ui, icon, &k.title, |ui| {
                                for step in ["day", "week", "month", "quarter", "year"] {
                                    let s = format!("{} by {step}", k.name);
                                    if pop::menu_check(ui, now.contains(&s), &format!("By {step}"), "").clicked() {
                                        out = Some(Picked::Info(s));
                                        pop::close(ui);
                                    }
                                }
                            });
                        } else if pop::menu_item(ui, icon, &k.title, "").clicked() {
                            out = Some(pick(&k.name));
                        }
                    }
                }
            });
            pop::menu_line(ui);
            if pop::menu_item(ui, "info", "Another info…", "").clicked() {
                out = Some(Picked::Other);
            }
            if several {
                pop::menu_title(ui, "Ctrl and a click add one more");
            }
        });
        out
    }

    // ---- The options of the view.

    /// The main options as buttons, and the others behind three dots.
    fn flat_options(&mut self, ui: &mut Ui, cx: &mut Cx, say: Say) {
        let o = self.opts();
        let (first, more): (Vec<Opt>, Vec<Opt>) = self.options().into_iter().partition(|x| x.first);
        for x in &first {
            self.flat(ui, cx, x, &o, say);
            if self.swaps_after(x) {
                self.swap_button(ui, false);
            }
        }
        if more.is_empty() {
            return;
        }
        let set = more.iter().filter(|x| !o.is_usual(x)).count();
        let mut b = Btn::new("").icon("ellipsis").on(set > 0).tip("More");
        if set > 0 {
            b = b.badge(set.to_string());
        }
        let b = ui.add(b);
        pop::panel(&b, |ui| {
            ui.set_width(330.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            ScrollArea::vertical().max_height(460.0).auto_shrink([false, true]).show(ui, |ui| for x in &more { self.setv(ui, cx, x, &o) });
        });
    }

    /// "Swap X and Y" stands behind the second one of the two.
    fn swaps_after(&self, x: &Opt) -> bool {
        match self.kind_of_view() { ViewKind::Lines | ViewKind::Bars | ViewKind::Bubbles => x.name == "y", ViewKind::HeatMap => x.name == "color", _ => false }
    }

    fn swap_button(&mut self, ui: &mut Ui, wide: bool) {
        let lies = matches!(self.kind_of_view(), ViewKind::Lines | ViewKind::Bars) && self.view().sideways;
        let mut b = Btn::new(if wide { "Swap X and Y" } else { "" }).icon("arrow-right-left").on(lies).tip("Swap X and Y");
        if wide {
            b = b.wide(ui.available_width());
        }
        if ui.add(b).clicked() {
            self.swap_axes();
        }
    }

    /// The infos that an option has, and what its button says.
    fn chosen_for(&self, x: &Opt, o: &Opts) -> (Vec<String>, String) {
        let Way::Info(_, none) = &x.way else { return (vec![], String::new()) };
        let l = if x.name == "y" { self.view().y } else { o.info(x.name).into_iter().collect() };
        let first = |s: &str| match s.split_once(' ') { Some(("avg" | "sum" | "max" | "min" | "last", k)) => self.said_by(k), _ => self.said_by(s) };
        let text = match l.len() { 0 => none.to_string(), 1 => first(&l[0]), n => format!("{} +{}", first(&l[0]), n - 1) };
        (l, text)
    }

    fn pick_for(&mut self, ui: &Ui, cx: &mut Cx, b: &Response, x: &Opt, now: &[String]) {
        let Way::Info(fits, none) = &x.way else { return };
        let several = x.name == "y" && matches!(self.kind_of_view(), ViewKind::Lines | ViewKind::Bars);
        match self.info_menu(b, x.title, now, none, *fits, false, false, several) {
            Some(Picked::Nothing) => self.set_option(x.name, Json::Null),
            Some(Picked::Info(s)) => self.set_option(x.name, json!(s)),
            Some(Picked::More(s)) => {
                let mut l: Vec<String> = if now.is_empty() { vec!["count".into()] } else { now.to_vec() };
                if let Some(n) = l.iter().position(|x| *x == s) { l.remove(n); } else { l.push(s) }
                self.set_option(x.name, json!(l));
            }
            Some(Picked::Other) => self.choose_info(ui, cx, For::Option(x.name)),
            None => {}
        }
    }

    /// An option as a button.
    fn flat(&mut self, ui: &mut Ui, cx: &mut Cx, x: &Opt, o: &Opts, say: Say) {
        let named = say != Say::Icons;
        let mut to = None;
        match &x.way {
            Way::Infos => {
                let n = self.columns().len();
                if ui.add(Btn::new(match say { Say::Icons => String::new(), Say::Values => infos_text(n), Say::Both => format!("{}: {n}", x.title) }).icon(x.icon).tip(format!("{}: {}", infos_text(n), x.tip)).hot("I")).clicked() {
                    self.wants_infos = true;
                }
            }
            Way::Switch(_) => {
                let mut on = o.on(x.name);
                if ui.lit(&mut on, x.icon, if named { x.title } else { "" }, &if named { x.tip.to_string() } else { format!("{}: {}", x.title, x.tip) }).clicked() {
                    to = Some(json!(on));
                }
            }
            Way::Choice(l) => {
                let now = o.word(x.name);
                let c = l.iter().find(|c| c.0 == now).unwrap_or(&l[0]);
                let b = ui.add(Btn::new(say.of(x.title, c.2)).icon(c.1).arrow().tip(format!("{}: {}", x.title, c.2)));
                pop::menu(&b, |ui| {
                    pop::menu_title(ui, x.title);
                    for c in *l {
                        if pop::menu_item(ui, if c.0 == now { "check" } else { c.1 }, c.2, "").clicked() {
                            to = Some(json!(c.0));
                        }
                    }
                });
            }
            Way::Info(..) => {
                let (now, text) = self.chosen_for(x, o);
                let b = ui.add(Btn::new(say.of(x.title, &text)).icon(x.icon).arrow().most(if say == Say::Both { 260.0 } else { 170.0 }).tip(format!("{}: {text}\n{}", x.title, x.tip)));
                self.pick_for(ui, cx, &b, x, &now);
            }
            Way::Number(_, _, step, _, word) => {
                let n = o.num(x.name);
                let said = word.filter(|w| w.0 == n).map_or_else(|| metalcore::number::write(n, *step), |w| w.1.to_string());
                let b = ui.add(Btn::new(say.of(x.title, &said)).icon(x.icon).arrow().tip(format!("{}: {said}\n{}", x.title, x.tip)));
                pop::panel(&b, |ui| {
                    ui.set_width(300.0);
                    self.setv(ui, cx, x, o);
                });
            }
            Way::Value(_) | Way::Text(_) => {
                let b = ui.add(Btn::new(if named { x.title } else { "" }).icon(x.icon).arrow().on(!o.is_usual(x)).tip(format!("{}: {}", x.title, x.tip)));
                pop::panel(&b, |ui| {
                    ui.set_width(300.0);
                    self.setv(ui, cx, x, o);
                });
            }
        }
        if let Some(j) = to {
            self.set_option(x.name, j);
        }
    }

    /// An option as a row with its name.
    fn setv(&mut self, ui: &mut Ui, cx: &mut Cx, x: &Opt, o: &Opts) {
        // All controls end at the same place, before the room of what brings back the usual.
        let s = Setv::new(x.icon, x.title).tip(x.tip).resets(true);
        let mut to = None;
        match &x.way {
            Way::Infos => {
                let n = self.columns().len();
                let mut wants = false;
                s.show(ui, None, |ui, room| { wants = ui.add(Btn::new(infos_text(n)).wide(room.min(220.0)).tip(x.tip).hot("I")).clicked(); false });
                self.wants_infos |= wants;
            }
            Way::Switch(usual) => {
                let mut on = o.on(x.name);
                if s.switch(ui, &mut on, *usual).changed {
                    to = Some(json!(on));
                }
            }
            Way::Choice(l) => {
                let was = o.word(x.name);
                let mut now = l.iter().find(|c| c.0 == was).unwrap_or(&l[0]).0;
                if s.choose(ui, &mut now, &l.iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(), Some(l[0].0)).changed {
                    to = Some(json!(now));
                }
            }
            Way::Number(a, b, step, usual, word) => {
                let mut n = o.num(x.name);
                let mut back = false;
                let mut undo = || back = true;
                let changed = s.show(ui, (n != *usual).then_some(&mut undo as &mut dyn FnMut()), |ui, room| {
                    let boxed = 84.0f32.min(room);
                    let mut c = room > 130.0 && ui.add(Slide::new(&mut n, *a, *b).step(*step).long(room - boxed - 4.0)).changed();
                    match word.filter(|w| w.0 == n) {
                        // What stands for no limit says so, until somebody wants a number.
                        Some(w) => if ui.add(Btn::new(w.1).flat().wide(boxed).tip(format!("{}: a click sets a number", w.1))).clicked() {
                            n = if w.0 == *a { (*a + *step).max((*a + *b) / 10.0 / *step * *step).floor() } else { *b - *step };
                            c = true;
                        },
                        None => c |= ui.add(Num::new(&mut n).range(*a, *b).step(*step).wide(boxed)).changed(),
                    }
                    c
                }).changed;
                if back {
                    to = Some(Json::Null);
                } else if changed {
                    to = Some(json!(n));
                }
            }
            Way::Value(none) => {
                // What is being typed stays as it is until something else is clicked: "1 MB", "5 min".
                let key = ui.scope_id().with(("typed", x.name));
                let n = o.value(x.name);
                let mut text: String = ui.data(|d| d.get_temp(key)).unwrap_or_else(|| n.map_or(String::new(), |v| self.value_said(v)));
                let (mut back, mut typing) = (false, false);
                let mut undo = || back = true;
                let changed = s.show(ui, n.is_some().then_some(&mut undo as &mut dyn FnMut()), |ui, room| {
                    let r = Field::new(&mut text).faint(none).wide(room.min(130.0)).show(ui).response;
                    typing = r.has_focus();
                    r.changed()
                }).changed;
                if back || changed && text.trim().is_empty() {
                    to = Some(Json::Null);
                } else if changed {
                    to = self.value_typed(&text).map(|v| json!(v));
                }
                ui.data_mut(|d| if typing && !back { d.insert_temp(key, text); } else { d.remove::<String>(key); });
            }
            Way::Text(none) => {
                let mut v = o.info(x.name).unwrap_or_default();
                let mut back = false;
                let mut undo = || back = true;
                let changed = s.show(ui, (!v.is_empty()).then_some(&mut undo as &mut dyn FnMut()), |ui, room| Field::new(&mut v).faint(none).wide(room.min(220.0)).show(ui).response.changed()).changed;
                if changed {
                    to = Some(if back || v.is_empty() { Json::Null } else { json!(v) });
                }
            }
            Way::Info(..) => {
                let (now, text) = self.chosen_for(x, o);
                let mut b = None;
                let mut undo = || to = Some(Json::Null);
                s.show(ui, (!now.is_empty()).then_some(&mut undo as &mut dyn FnMut()), |ui, room| { b = Some(ui.add(Btn::new(text.as_str()).arrow().wide(room.min(220.0)).tip(x.tip))); false });
                if let Some(b) = b {
                    self.pick_for(ui, cx, &b, x, &now);
                }
            }
        }
        if let Some(j) = to {
            self.set_option(x.name, j);
        }
    }
}

/// How many infos are shown, in words.
fn infos_text(n: usize) -> String {
    match n { 0 => "No infos".into(), 1 => "1 info".into(), n => format!("{n} infos") }
}
