//! The Filters: for each info, the controls that suit it. All that they set is a part of the search, so that it can be written
//! into the search bar, and is saved with it.

use crate::explorer::{Did, Explorer, take_when};
use crate::infos::For;
use umodo_sdk::explore::{InfoKind, Shown};
use crate::seeks::Form;
use crate::source::{WHEN, plain};
use crate::want::{PERIODS, Want, period};
use egui::{ScrollArea, Ui, vec2};
use jiff::civil::Date;
use metalcore::time::{self as days, Day, TimeBox};
use metalcore::{Btn, Choice, Field, Metal, Num, Slide, flow, nest, pop, show, th, theme, toggle};
use serde_json::Value as Json;
use std::collections::HashMap;
use umodo_formats::query::{Fit, Op, Test};
use umodo_formats::time::{Now, read_when};
use umodo_formats::value::Value;
use umodo_host::{Cx, View};

/// What things can be filtered by wherever they have it.
const ALWAYS: [&str; 10] = ["tags", "rating", "dc", "dm", "created", "changed", "modified", "made-by", "author", "kind"];

/// So many values are in sight at first.
const FEW: usize = 24;

/// More values than this get a field to find one.
const MANY: usize = 12;

impl Explorer {
    /// The filters that are in sight: what this type of things is usually filtered by, what somebody has added, and what is on.
    pub(crate) fn filters(&self) -> Vec<InfoKind> {
        let mut l = self.source.infos(&self.kind());
        let kinds = self.source.kinds();
        if self.kind().is_empty() && kinds.len() > 1 && !l.iter().any(|k| k.name == "kind") {
            let all = kinds.iter().map(|k| (k.name.clone(), k.title.clone(), k.icon.clone(), None)).collect();
            l.insert(0, InfoKind::new("kind", "Type", "shapes", Shown::Choice(all)));
        }
        let on = |n: &str| n == "tags" && !self.ask.tags.is_empty() || !self.ask.want(n).is_nothing();
        l.retain(|k| k.filter || ALWAYS.contains(&k.name.as_str()) || self.added.contains(&k.name) || on(&k.name));
        for n in self.added.iter().chain(self.ask.wants.iter().map(|w| &w.0)) {
            if !l.iter().any(|k| k.name == *n) {
                l.push(self.info_named(n));
            }
        }
        l
    }

    /// What a filter is set to, in a few words. None: it lets everything through.
    fn said_filter(&self, k: &InfoKind, now: &Now) -> Option<String> {
        if k.name == "tags" && !self.ask.tags.is_empty() {
            let of = |yes: bool| self.ask.tags.iter().filter(|t| t.1 == yes).map(|t| t.0.rsplit('/').next().unwrap_or("").to_string()).collect::<Vec<_>>();
            let (yes, no) = (of(true).join(if self.ask.any { " or " } else { ", " }), of(false).join(" or "));
            return Some(match (yes.is_empty(), no.is_empty()) { (_, true) => yes, (true, _) => format!("Not {no}"), _ => format!("{yes}, not {no}") });
        }
        let w = self.ask.want(&k.name);
        (!w.is_nothing()).then(|| w.say(k, now))
    }

    fn set_filter(&mut self, info: &str, w: Want) {
        if info == WHEN {
            self.ask.find = take_when(&self.ask.find).0;
        }
        self.ask.set_want(info, w);
        self.did.push(Did::Changed);
    }

    /// What the search says of an info. Where things have to be asked for by their time, one is always said.
    fn want_of(&self, info: &str) -> Want {
        let set = self.ask.want(info);
        if info != WHEN || !set.is_nothing() {
            return set;
        }
        let usual = || self.source.usual(&self.kind()).and_then(|u| Want::read(&format!("{WHEN}:{u}"))?.into_iter().next());
        take_when(&self.ask.find).1.or_else(|| usual().map(|w| w.1)).unwrap_or_default()
    }

    fn clear_filter(&mut self, info: &str) {
        if info == "tags" {
            self.ask.tags.clear();
        }
        self.set_filter(info, Want::default());
    }

    pub(crate) fn filters_section(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let form = if !v.flat { Form::Tree } else if ui.available_height() >= th(ui).row() * 1.9 { Form::Bricks } else { Form::Row };
        self.filters_as(ui, cx, form, v);
    }

    /// The filters in a row, as bricks, or one below the other with their controls.
    pub(crate) fn filters_as(&mut self, ui: &mut Ui, cx: &mut Cx, form: Form, _v: &View) {
        let now = cx.now();
        let l = self.filters();
        let on = self.active_filters() > 0;
        if form != Form::Tree {
            ui.spacing_mut().item_spacing = vec2(3.0, 5.0);
            // First what adds and clears, and then the filters, each with what it is set to.
            let texts: Vec<(String, Option<String>)> = l.iter().map(|k| { let s = self.said_filter(k, &now); (s.as_ref().map_or(k.title.clone(), |s| format!("{}: {s}", k.title)), s) }).collect();
            let mut needs = vec![(Btn::new("Add filter").icon("plus").needs(ui), false)];
            if on {
                needs.push((Btn::new("Clear all").icon("funnel-x").needs(ui), false));
            }
            let first = needs.len();
            needs.extend(l.iter().zip(&texts).map(|(k, x)| (Btn::new(x.0.as_str()).icon(k.icon.as_str()).arrow().needs(ui).min(220.0), true)));
            let start = ui.available_rect_before_wrap();
            let high = th(ui).row() + 5.0;
            let mut one = |ui: &mut Ui, n: usize, w: f32| {
                if n == 0 {
                    return self.add_filter(ui, cx, &l, Some(w));
                }
                if n < first {
                    if ui.add(Btn::new("Clear all").icon("funnel-x").wide(w).tip("Everything is let through again").hot("Alt+F")).clicked() {
                        self.clear_filters();
                        self.did.push(Did::Changed);
                    }
                    return;
                }
                let (k, (text, said)) = (&l[n - first], &texts[n - first]);
                let tip = if said.is_some() { text.clone() } else { format!("{}: everything is let through", k.title) };
                let b = ui.add(Btn::new(text.as_str()).icon(k.icon.as_str()).arrow().on(said.is_some()).wide(w).tip(tip));
                pop::panel(&b, |ui| {
                    ui.set_width(280.0);
                    ui.spacing_mut().item_spacing = vec2(4.0, 5.0);
                    ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| self.filter(ui, k, &now));
                    if said.is_some() && ui.add(Btn::new("Let everything through").icon("undo-2").flat().wide(ui.available_width())).clicked() {
                        self.clear_filter(&k.name);
                    }
                });
            };
            if form == Form::Row && needs.iter().map(|n| n.0 + 3.0).sum::<f32>() - 3.0 > ui.available_width() {
                flow::strip(ui, "filters", |ui| needs.iter().enumerate().for_each(|(n, w)| one(ui, n, w.0)));
            } else {
                let rows = if form == Form::Row { 1 } else { ((start.height() + 6.0) / high).floor().max(1.0) as usize };
                flow::bricks(ui, "filters", &needs, rows, &mut one);
            }
            return;
        }
        ui.spacing_mut().item_spacing = vec2(4.0, 5.0);
        ui.horizontal(|ui| {
            let all = ui.available_width();
            let w = if on { ((all - 4.0) / 2.0).floor() } else { all };
            self.add_filter(ui, cx, &l, Some(w));
            if on && ui.add(Btn::new("Clear all").icon("funnel-x").wide(w).tip("Everything is let through again").hot("Alt+F")).clicked() {
                self.clear_filters();
                self.did.push(Did::Changed);
            }
        });
        if l.is_empty() {
            show::nothing(ui, "funnel", "No filters", "These things have nothing that they are usually filtered by.");
            return;
        }
        ScrollArea::vertical().id_salt("filters").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for k in &l {
                let said = self.said_filter(k, &now);
                let mut clear = false;
                let icon = if k.icon.is_empty() { "dot" } else { k.icon.as_str() };
                let r = nest(icon, &k.title).id(("filter", &k.name)).dim(said.is_none()).says(said.as_deref().unwrap_or("")).show_with(
                    ui,
                    |ui| clear |= said.is_some() && ui.add(Btn::new("").icon("undo-2").flat().small().tip("Let everything through")).clicked(),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 5.0);
                        self.filter(ui, k, &now);
                    },
                );
                pop::context_menu(&r.head, |ui| {
                    pop::menu_title(ui, &k.title);
                    if ui.add_enabled_ui(said.is_some(), |ui| pop::menu_item(ui, "undo-2", "Let everything through", "")).inner.clicked() {
                        clear = true;
                    }
                    if ui.add_enabled_ui(self.added.contains(&k.name), |ui| pop::menu_item(ui, "x", "Take it away", "")).inner.clicked() {
                        self.added.retain(|n| *n != k.name);
                        clear = true;
                    }
                });
                if clear {
                    self.clear_filter(&k.name);
                }
            }
        });
    }

    /// The infos that things could be filtered by, too.
    fn add_filter(&mut self, ui: &mut Ui, cx: &mut Cx, have: &[InfoKind], wide: Option<f32>) {
        let mut b = Btn::new("Add filter").icon("plus").tip("One more info to filter by");
        if let Some(w) = wide {
            b = b.wide(w);
        }
        let b = ui.add(b);
        if !pop::is_open(&b) && !b.clicked() {
            return;
        }
        let l: Vec<InfoKind> = self.source.infos(&self.kind()).into_iter().filter(|k| !have.iter().any(|h| h.name == k.name)).collect();
        let mut rows: Vec<Choice> = l.iter().map(|k| Choice::new(if k.icon.is_empty() { "dot" } else { k.icon.as_str() }, k.title.as_str())).collect();
        rows.push(Choice::new("info", "Another info…").stays());
        match metalcore::choose(&b, &rows, None, b.rect.width().max(180.0) - 10.0) {
            Some(n) if n < l.len() => {
                self.added.push(l[n].name.clone());
                self.did.push(Did::Changed);
            }
            Some(_) => self.choose_info(ui, cx, For::Filter),
            None => {}
        }
    }

    // ---- The controls.

    fn filter(&mut self, ui: &mut Ui, k: &InfoKind, now: &Now) {
        match &k.shown {
            Shown::Stars => self.by_stars(ui, k),
            Shown::Flag => self.by_flag(ui, k),
            Shown::Number(_) | Shown::Size | Shown::Duration | Shown::Progress => self.by_range(ui, k),
            Shown::Time => self.by_time(ui, k, now),
            Shown::Choice(_) | Shown::Tags => self.by_values(ui, k, now),
            _ if k.filter || self.facet(&k.name).len() <= MANY => self.by_values(ui, k, now),
            _ => self.by_text(ui, k),
        }
    }

    fn by_stars(&mut self, ui: &mut Ui, k: &InfoKind) {
        let w = self.ask.want(&k.name);
        let (mut how, mut n) = match &w.is[..] {
            [Test::Compare(Op::Same, n)] => (1, n.parse().unwrap_or(0)),
            [Test::Compare(Op::LessOrSame, n)] => (2, n.parse().unwrap_or(0)),
            [Test::Compare(_, n)] => (0, n.parse().unwrap_or(0)),
            _ => (0, 0u32),
        };
        let mut changed = false;
        flow::middle(ui, |ui| {
            changed |= toggle::cycle(ui, &mut how, &[("chevrons-up", "At least", "A click goes on to Exactly"), ("equal", "Exactly", "A click goes on to At most"), ("chevrons-down", "At most", "A click goes on to At least")]).clicked();
            changed |= toggle::rate(ui, &mut n, 5).changed();
        });
        if changed {
            let op = [Op::MoreOrSame, Op::Same, Op::LessOrSame][how];
            self.set_filter(&k.name, if n == 0 && how == 0 { Want::default() } else { Want::test(Test::Compare(op, n.to_string())) });
        }
    }

    fn by_flag(&mut self, ui: &mut Ui, k: &InfoKind) {
        let w = self.ask.want(&k.name);
        let said = match &w.is[..] { [Test::Like(p)] => p.plain().unwrap_or(""), [Test::Compare(Op::Same, s)] => s.as_str(), _ => "" };
        let mut v = match said { "yes" | "true" => 1, "no" | "false" => 2, _ => 0 };
        let mut changed = false;
        flow::middle(ui, |ui| changed = toggle::segments(ui, &mut v, &[(0, "", "Any", ""), (1, "check", "Yes", ""), (2, "x", "No", "")]));
        if changed {
            self.set_filter(&k.name, match v { 1 => Want::like(Fit::In, "yes"), 2 => Want::like(Fit::In, "no"), _ => Want::default() });
        }
    }

    fn by_text(&mut self, ui: &mut Ui, k: &InfoKind) {
        let w = self.ask.want(&k.name);
        let id = ui.scope_id().with(("how", &k.name));
        let (at, mut s) = match &w.is[..] {
            [Test::Empty] => (Some(3), String::new()),
            [Test::Like(p)] => (Some(match p.fit { Fit::Whole => 1, Fit::Start => 2, _ => 0 }), p.plain().unwrap_or("").to_string()),
            [Test::Compare(Op::Same, s)] => (Some(1), s.clone()),
            _ => (None, String::new()),
        };
        let was: usize = at.unwrap_or_else(|| ui.data(|d| d.get_temp(id)).unwrap_or(0));
        let mut how = was;
        let all = ui.available_width();
        metalcore::Drop::new(["Contains", "Is", "Starts with", "Is empty"]).wide(all).of(ui, &mut how, &[0, 1, 2, 3]);
        let mut changed = how != was;
        if how != 3 {
            changed |= Field::new(&mut s).icon(&k.icon).faint("Text").clear().wide(all).show(ui).response.changed();
        }
        if changed {
            ui.data_mut(|d| d.insert_temp(id, how));
            let fit = [Fit::In, Fit::Whole, Fit::Start][how.min(2)];
            self.set_filter(&k.name, if how == 3 { Want::test(Test::Empty) } else if s.is_empty() { Want::default() } else { Want::like(fit, &s) });
        }
    }

    /// A chip for each value: a click takes only those that have it, one more only those that don't, and a third one lets it be.
    fn by_values(&mut self, ui: &mut Ui, k: &InfoKind, now: &Now) {
        let t = th(ui);
        let tags = k.name == "tags";
        let all = self.facet(&k.name);
        let id = ui.scope_id().with(("values", &k.name));
        let (mut find, mut most): (String, usize) = ui.data(|d| d.get_temp(id)).unwrap_or((String::new(), FEW));
        let state: HashMap<String, bool> = if tags {
            self.ask.tags.iter().cloned().collect()
        } else {
            let (yes, no) = self.ask.want(&k.name).values().unwrap_or_default();
            yes.into_iter().map(|v| (v, true)).chain(no.into_iter().map(|v| (v, false))).collect()
        };
        let w = ui.available_width();
        if all.len() > MANY {
            Field::new(&mut find).icon("search").faint("Find a value").clear().wide(w).show(ui);
        }
        let low = find.trim().to_lowercase();
        // Each as it is written, how it is called, and how many have it.
        let mut l: Vec<(String, String, Option<usize>)> = all.iter().map(|(v, n)| (plain(v), k.say(v, now), Some(*n))).filter(|v| low.is_empty() || v.1.to_lowercase().contains(&low)).collect();
        // What is chosen is there in any case.
        for v in state.keys().filter(|v| !v.is_empty() && low.is_empty()) {
            if !l.iter().take(most).any(|x| x.0.eq_ignore_ascii_case(v)) {
                l.retain(|x| !x.0.eq_ignore_ascii_case(v));
                let n = all.iter().find(|x| plain(&x.0).eq_ignore_ascii_case(v)).map_or(0, |x| x.1);
                l.insert(0, (v.clone(), k.say(&Json::String(v.clone()), now), Some(n)));
            }
        }
        if low.is_empty() && !tags {
            l.insert(l.len().min(most), (String::new(), "None".into(), None));
        }
        let more = l.len().saturating_sub(most + 1);
        l.truncate(if more > 0 { most + 1 } else { usize::MAX });
        let mut to: Option<(String, Option<bool>)> = None;
        let btn = |v: &(String, String, Option<usize>)| {
            let on = state.iter().find(|s| s.0.eq_ignore_ascii_case(&v.0)).map(|s| *s.1);
            let look = match &k.shown { Shown::Choice(c) => c.iter().find(|c| c.0 == v.0).map(|c| (c.2.clone(), c.3)), _ => None };
            let hue = look.as_ref().and_then(|l| l.1).or((tags && !v.0.is_empty()).then(|| crate::views::hue_of(&v.0)));
            let icon = match (on, &look) { (Some(true), _) => "check".into(), (Some(false), _) => "ban".to_string(), (_, Some(l)) => l.0.clone(), _ => String::new() };
            let mut b = Btn::new(v.1.clone()).icon(icon).small().on(on == Some(true));
            if on == Some(false) {
                b = b.tint(theme::mix(t.c.raised_2, t.c.danger, 0.3)).ink(t.c.danger_text);
            } else if let (None, Some(h)) = (on, hue) {
                b = b.tint(theme::mix(t.c.raised_2, t.hue(h), 0.28));
            }
            if let Some(n) = v.2 {
                b = b.badge(metalcore::graph::short(n as f64, 1.0));
            }
            b
        };
        let needs: Vec<(f32, bool)> = l.iter().map(|v| (btn(v).needs(ui).min(w), true)).collect();
        flow::bricks(ui, id.with("chips"), &needs, usize::MAX, |ui, n, wide| {
            let v = &l[n];
            let on = state.iter().find(|s| s.0.eq_ignore_ascii_case(&v.0)).map(|s| *s.1);
            // One that would find nothing stays in its place, and can still be chosen.
            let none = v.2 == Some(0) && on.is_none();
            let what = match on { None => "A click takes only those with it", Some(true) => "A click takes only those without it", Some(false) => "A click lets them be" };
            let r = ui.scope(|ui| {
                if none {
                    ui.multiply_opacity(0.45);
                }
                ui.add(btn(v).wide(wide).tip(match v.2 { Some(0) => format!("{}: nothing would be found\n{what}", v.1), Some(n) => format!("{}: {n}\n{what}", v.1), None => format!("Things that don't say it\n{what}") }))
            }).inner;
            if r.clicked() {
                to = Some((v.0.clone(), match on { None => Some(true), Some(true) => Some(false), Some(false) => None }));
            }
        });
        if l.iter().all(|v| v.0.is_empty()) {
            flow::middle(ui, |ui| ui.faint(if low.is_empty() { "No values yet" } else { "Nothing is called so" }));
        }
        if more > 0 && ui.add(Btn::new(format!("{more} more")).icon("chevron-down").flat().small().wide(w)).clicked() {
            most += 60;
        }
        if tags && self.ask.tags.iter().filter(|t| t.1).count() > 1 {
            flow::middle(ui, |ui| {
                if toggle::segments(ui, &mut self.ask.any, &[(false, "", "All of them", "Things that have each of these tags"), (true, "", "Any of them", "Things that have at least one of these tags")]) {
                    self.did.push(Did::Changed);
                }
            });
        }
        ui.data_mut(|d| d.insert_temp(id, (find, most)));
        if let Some((v, on)) = to {
            if tags {
                self.ask.tags.retain(|t| !t.0.eq_ignore_ascii_case(&v));
                if let Some(on) = on {
                    self.ask.tags.push((v, on));
                }
                self.did.push(Did::Changed);
            } else {
                let (mut yes, mut no) = self.ask.want(&k.name).values().unwrap_or_default();
                yes.retain(|x| *x != v);
                no.retain(|x| *x != v);
                match on { Some(true) => yes.push(v), Some(false) => no.push(v), None => {} }
                self.set_filter(&k.name, Want { is: Want::one_of(&yes).is, not: Want::one_of(&no).is });
            }
        }
    }

    /// From one number to another, below small bars that say how many things lie where.
    fn by_range(&mut self, ui: &mut Ui, k: &InfoKind) {
        let t = th(ui);
        let all: Vec<(f64, usize)> = self.facet(&k.name).iter().filter_map(|(v, n)| Some((number(v)?, *n))).collect();
        let (lo, hi) = all.iter().fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v.0), a.1.max(v.0)));
        if all.is_empty() || lo == hi {
            let said = all.first().map(|_| k.say(&umodo_formats::value::number(lo), &Now::here()));
            flow::middle(ui, |ui| ui.faint(&said.map_or("No values yet".to_string(), |s| format!("All have {s}"))));
            return;
        }
        let (unit, by) = match &k.shown { Shown::Size => size_unit(hi), Shown::Progress => ("%", 0.01), Shown::Number(u) => (u.as_str(), 1.0), _ => ("", 1.0) };
        let (lo, hi) = (lo / by, hi / by);
        let whole = by == 1.0 && all.iter().all(|v| v.0.fract() == 0.0);
        let step = metalcore::graph::nice((hi - lo) / 200.0);
        let step = if whole { step.max(1.0).round() } else { step };
        let log = lo >= 0.0 && hi / lo.max(step) > 500.0;
        let from = if log { lo.max(step) } else { lo };
        let part = |v: f64| if log { (v.max(from) / from).ln() / (hi / from).ln() } else { (v - lo) / (hi - lo) };
        const BINS: usize = 24;
        let mut bins = [0.0; BINS];
        for (v, n) in &all {
            bins[((part(v / by) * BINS as f64) as usize).min(BINS - 1)] += *n as f64;
        }
        let (a, b) = self.ask.want(&k.name).ends();
        let size = k.shown == Shown::Size;
        let read = |s: Option<String>| s.and_then(|s| if size { umodo_formats::value::read_size(&s).map(|x| x.0) } else { number(&Json::String(s)) }).map(|v| v / by);
        let (a, b) = (read(a), read(b));
        let (mut x, mut y) = (a.unwrap_or(from).clamp(from, hi), b.unwrap_or(hi).clamp(from, hi));
        let was = (x, y);
        let w = ui.available_width();
        // As wide as the way of the slider's handles.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(6.5);
            show::bars(ui, &bins, vec2(w - 13.0, 26.0), theme::mix(t.c.panel, t.c.accent, 0.65));
        });
        ui.add_space(-5.0);
        let mut s = Slide::range(&mut x, &mut y, from, hi).step(if log { 0.0 } else { step }).long(w);
        if log {
            s = s.log();
        }
        let mut changed = ui.add(s).changed();
        // The two numbers at its ends.
        let half = ((w - 24.0) / 2.0).min(120.0);
        flow::middle(ui, |ui| {
            for (n, v) in [&mut x, &mut y].into_iter().enumerate() {
                if n == 1 {
                    ui.faint("to");
                }
                let tip = ["The lowest one", "The highest one"][n];
                changed |= if k.shown == Shown::Duration {
                    let mut ms = (*v * 1000.0).round() as i64;
                    let r = TimeBox::new(&mut ms).duration().seconds().tip(tip).show(ui);
                    if r.changed() {
                        *v = ms as f64 / 1000.0;
                    }
                    r.changed()
                } else {
                    ui.add(Num::new(v).range(lo, hi).step(step).unit(unit).wide(half).tip(tip)).changed()
                };
            }
        });
        if changed && (x, y) != was {
            let (x, y) = (x.min(y), y.max(x));
            // An end that isn't moved stays open, also for what comes later.
            let text = |v: f64| if size { format!("{}{}", (v * 1000.0).round() / 1000.0, unit.to_lowercase()) } else { umodo_formats::value::number((v * by * 1e6).round() / 1e6).to_string() };
            self.set_filter(&k.name, Want::between((x > from + step * 0.01).then(|| text(x)), (y < hi - step * 0.01).then(|| text(y))));
        }
    }

    // ---- Time.

    fn by_time(&mut self, ui: &mut Ui, k: &InfoKind, now: &Now) {
        let w = ui.available_width();
        self.from_to(ui, k, now, Some(((w - 4.0) / 2.0).floor()));
        ui.horizontal(|ui| {
            let step = Btn::new("").icon("chevron-left").needs(ui) + 4.0;
            self.step_time(ui, k, now, -1);
            self.time_presets(ui, k, now, Some(w - step * 2.0));
            self.step_time(ui, k, now, 1);
        });
    }

    /// The period in the filter strip, for things that belong to a time.
    pub(crate) fn period_strip(&mut self, ui: &mut Ui, k: &InfoKind, now: &Now) {
        self.step_time(ui, k, now, -1);
        self.from_to(ui, k, now, None);
        self.step_time(ui, k, now, 1);
        self.time_presets(ui, k, now, None);
    }

    /// The info that says when these things are, if that is what they are looked for by.
    pub(crate) fn period_info(&self) -> Option<InfoKind> {
        if self.own_period {
            return None;
        }
        let name = self.source.period(&self.kind())?;
        Some(self.info_named(&name))
    }

    /// The first and the last day that a filter lets through.
    fn days_of(&self, k: &InfoKind, now: &Now) -> (Option<Date>, Option<Date>) {
        let (a, b) = self.want_of(&k.name).ends();
        let day = |us: i64| Now { at: us, ..now.clone() }.local().date();
        let of = |s: &Option<String>, end: bool| s.as_ref().and_then(|s| read_when(s, now)).map(|s| if end { day((s.to - 1).max(s.from)) } else { day(s.from) });
        (of(&a, false), of(&b, true))
    }

    fn set_days(&mut self, k: &InfoKind, a: Option<Date>, b: Option<Date>) {
        let (a, b) = match (a, b) { (Some(a), Some(b)) if a > b => (Some(b), Some(a)), x => x };
        self.set_filter(&k.name, Want::between(a.map(|d| d.to_string()), b.map(|d| d.to_string())));
    }

    /// The two days. With `wide` they share a row.
    fn from_to(&mut self, ui: &mut Ui, k: &InfoKind, now: &Now, wide: Option<f32>) {
        let (a, b) = self.days_of(k, now);
        let today = now.local().date();
        let (mut x, mut y) = (a, b);
        let mut show = |ui: &mut Ui| {
            for (d, name, tip) in [(&mut x, "From", "The first day"), (&mut y, "To", "The last day")] {
                let text = d.map_or(name.to_string(), |d| if wide.is_some() { days::say(d, today) } else { format!("{name}: {}", days::say(d, today)) });
                ui.scope(|ui| {
                    if let Some(w) = wide {
                        ui.set_width(w);
                        ui.set_max_width(w);
                    }
                    let day = Day::new(d, today).text(text).tip(tip);
                    match wide { Some(w) => day.wide(w).show(ui), None => day.show(ui) };
                });
            }
        };
        if wide.is_some() { ui.horizontal(|ui| show(ui)); } else { show(ui) }
        if (x, y) != (a, b) {
            self.set_days(k, x, y);
        }
    }

    /// Goes on by as much as is shown: a month to the next month, seven days to the next seven.
    fn step_time(&mut self, ui: &mut Ui, k: &InfoKind, now: &Now, by: i64) {
        let (a, b) = self.days_of(k, now);
        let b = b.or(a.map(|_| now.local().date()));
        let (icon, tip) = if by < 0 { ("chevron-left", "As long a time, just before") } else { ("chevron-right", "As long a time, just after") };
        if ui.add_enabled(a.is_some() && b.is_some(), Btn::new("").icon(icon).tip(tip)).clicked() && let (Some(a), Some(b)) = (a, b) {
            let (a, b) = step(a, b, by);
            self.set_days(k, Some(a), Some(b));
        }
    }

    fn time_presets(&mut self, ui: &mut Ui, k: &InfoKind, now: &Now, wide: Option<f32>) {
        let w = self.want_of(&k.name);
        // Of things without an end, some time has to be said.
        let endless = k.name == WHEN && self.source.usual(&self.kind()).is_some();
        let at = PERIODS.iter().find(|p| period(p.0) == w);
        let text = match at { Some(p) => p.1, None if w.is_nothing() => "All", _ => "Custom" };
        let mut b = Btn::new(text).icon("zap").arrow().tip("Presets");
        if let Some(w) = wide {
            b = b.wide(w);
        }
        let b = ui.add(b);
        pop::menu(&b, |ui| {
            pop::menu_title(ui, "Presets");
            for (word, title) in PERIODS {
                if pop::menu_check(ui, at.is_some_and(|p| p.0 == *word), title, "").clicked() {
                    self.set_filter(&k.name, period(word));
                }
            }
            pop::menu_line(ui);
            if !endless && pop::menu_check(ui, w.is_nothing(), "All", "").clicked() {
                self.set_filter(&k.name, Want::default());
            }
            // With the same days, but on the calendars from now on.
            if pop::menu_check(ui, text == "Custom", "Custom", "").clicked() && text != "Custom" {
                let today = now.local().date();
                let (a, b) = self.days_of(k, now);
                self.set_days(k, Some(a.unwrap_or(days::add_days(today, -30))), Some(b.unwrap_or(today)));
            }
        });
    }
}

/// The stretch of the same length before or after one. Whole months stay whole months.
fn step(a: Date, b: Date, by: i64) -> (Date, Date) {
    let after = days::add_days(b, 1);
    if a.day() == 1 && after.day() == 1 {
        let months = (after.year() as i64 - a.year() as i64) * 12 + after.month() as i64 - a.month() as i64;
        return (days::add_months(a, months * by), days::add_days(days::add_months(after, months * by), -1));
    }
    let n = days::days_between(a, after) * by;
    (days::add_days(a, n), days::add_days(b, n))
}

fn number(v: &Json) -> Option<f64> {
    let v = Value::read(v, None);
    v.number().or_else(|| v.duration().map(|us| us as f64 / 1e6))
}

/// The unit that suits sizes up to this one, and how many bytes it is.
fn size_unit(most: f64) -> (&'static str, f64) {
    [("GB", 1024f64.powi(3)), ("MB", 1024f64.powi(2)), ("KB", 1024.0)].into_iter().find(|u| most >= u.1).unwrap_or(("B", 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn a_period_goes_on() {
        assert_eq!(step(date(2026, 1, 1), date(2026, 1, 31), 1), (date(2026, 2, 1), date(2026, 2, 28)));
        assert_eq!(step(date(2026, 1, 1), date(2026, 3, 31), -1), (date(2025, 10, 1), date(2025, 12, 31)));
        assert_eq!(step(date(2026, 1, 5), date(2026, 1, 11), 1), (date(2026, 1, 12), date(2026, 1, 18)));
        assert_eq!(step(date(2026, 1, 5), date(2026, 1, 5), -1), (date(2026, 1, 4), date(2026, 1, 4)));
    }
}
