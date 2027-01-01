//! The catalogue: things to get, to update and to remove. Moapps, Plugins and Themes show it in the same way, and say with
//! [`Goods`] what is different in theirs.

use crate::kit::icon;
use egui::{Align2, Layout, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use metalcore::widgets::draw::{self, line, put};
use metalcore::widgets::pop::Ended;
use metalcore::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use umodo_core::core;
use umodo_core::packages::{ASKS, Comment, Getting, Installed, Offer, folder};
use umodo_host::*;

/// Something of the catalogue, or something that is installed, or both.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub offer: Offer,
    pub have: Option<Installed>,
    /// The catalogue has a newer version than what is here.
    pub newer: bool,
    /// It comes with Umodo and can't be removed.
    pub part: bool,
}

impl Entry {
    pub fn name(&self) -> &str {
        &self.offer.name
    }
    pub fn is_here(&self) -> bool {
        self.part || self.have.is_some()
    }
}

/// What a catalogue shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct At {
    /// "" to browse, "installed", "updates".
    pub tab: String,
    pub category: String,
    pub find: String,
    /// The one whose page is open.
    pub page: String,
    /// The one that keys and the panel at the side are about.
    pub pick: String,
    pub stars: u32,
    pub by: String,
    pub cost: String,
    pub works: bool,
    pub open: bool,
}

/// What is different from one catalogue to the other.
pub trait Goods {
    /// What is there without being in the catalogue.
    fn more(&self) -> Vec<Entry> {
        vec![]
    }
    /// The categories that something is in: name, icon.
    fn categories(&self, e: &Entry) -> Vec<(String, String)>;
    /// Categories that come first, in this order.
    fn first(&self) -> &'static [&'static str] {
        &[]
    }
    /// How high the picture at the top of a card is. 0: an icon at its left.
    fn high(&self) -> f32 {
        0.0
    }
    fn picture(&mut self, ui: &mut Ui, r: Rect, e: &Entry) {
        logo(ui, r, e);
    }
    /// Its page has this on top of what all have.
    fn page(&mut self, _ui: &mut Ui, _cx: &mut Cx, _e: &Entry, _area: Area) {}
    /// Its button on cards and pages, if it isn't "Get", "Update" or "Remove". True: it was drawn.
    fn button(&mut self, _ui: &mut Ui, _e: &Entry, _big: bool) -> bool {
        false
    }
    /// Whether it can be turned off without removing it.
    fn switches(&self) -> bool {
        true
    }
    /// The mouse is on a card.
    fn over(&mut self, _e: Option<&Entry>) {}
}

/// The big icon of something.
pub fn logo(ui: &Ui, r: Rect, e: &Entry) {
    let t = th(ui);
    let s = r.width().min(r.height());
    let r = Rect::from_center_size(r.center(), Vec2::splat(s));
    let c = t.hue(e.offer.hue as f32);
    ui.painter().rect_filled(r, s * 0.24, theme::mix(t.c.raised_2, c, 0.3));
    icon(ui, Rect::from_center_size(r.center(), Vec2::splat(s * 0.56)), if e.offer.icon.is_empty() { "package" } else { &e.offer.icon }, theme::mix(c, t.c.text_strong, 0.4));
}

enum Ask {
    Remove(Entry, bool),
    /// An update that wants more than before: what it may do.
    Update(Entry, Vec<(String, bool)>),
}

pub struct Shop {
    kinds: &'static [&'static str],
    /// "app", and its icon.
    one: &'static str,
    icon: &'static str,
    pub at: BTreeMap<Area, At>,
    pub last: Option<Area>,
    all: Vec<Entry>,
    mark: Option<(u64, u64)>,
    ask: Option<Ask>,
    /// A comment that is being written: stars, text.
    says: BTreeMap<String, (u32, String)>,
    /// What isn't allowed to something that isn't here yet.
    denied: BTreeMap<String, Vec<String>>,
    /// The cards as they were drawn last, for the keys: name, where.
    seen: BTreeMap<Area, Vec<(String, Rect)>>,
    /// Goes to the picked card.
    show: bool,
}

fn hit(o: &Offer, words: &[String]) -> bool {
    let all = format!("{} {} {} {} {}", o.title, o.about, o.by, o.category, o.tags.join(" ")).to_lowercase();
    words.iter().all(|w| all.contains(w))
}

/// "4 KB"
pub fn size(n: u64) -> String {
    match n {
        0..1_000 => format!("{n} B"),
        1_000..1_000_000 => format!("{} KB", n / 1_000),
        1_000_000..1_000_000_000 => format!("{:.*} MB", (n < 10_000_000) as usize, n as f64 / 1e6),
        _ => format!("{:.1} GB", n as f64 / 1e9),
    }
}

/// "December 20, 2026"
pub fn day(s: &str) -> String {
    const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let l: Vec<usize> = s.get(..10).unwrap_or("").split('-').filter_map(|p| p.parse().ok()).collect();
    match l[..] {
        [y, m, d] if (1..=12).contains(&m) => format!("{} {d}, {y}", M[m - 1]),
        _ => s.into(),
    }
}

fn comments() -> std::path::PathBuf {
    core().home.local("settings").join("comments.json")
}

/// What somebody wrote here about packages. Placeholder: with a server, they are sent, and those of others come along.
fn own_comments() -> BTreeMap<String, Comment> {
    std::fs::read_to_string(comments()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

impl Shop {
    pub fn new(kinds: &'static [&'static str], one: &'static str, icon: &'static str) -> Shop {
        Shop { kinds, one, icon, at: Default::default(), last: None, all: vec![], mark: None, ask: None, says: Default::default(), denied: Default::default(), seen: Default::default(), show: false }
    }

    fn load(&mut self, goods: &dyn Goods) {
        let c = core();
        let mark = (c.packages.mark(), c.settings.mark());
        if self.mark.replace(mark) == Some(mark) {
            return;
        }
        let have = c.installed();
        let mut l: Vec<Entry> = c.packages.offers.read().unwrap().iter().filter(|o| self.kinds.contains(&o.kind.as_str())).cloned().map(|o| {
            let h = have.iter().find(|h| h.name == o.name).cloned();
            Entry { newer: h.as_ref().is_some_and(|h| !h.keeps && umodo_formats::query::natural(&o.version, &h.version).is_gt()), have: h, offer: o, part: false }
        }).collect();
        // What is here, but not in the catalogue.
        for h in have {
            let kind = if h.kind != "assets" { h.kind.as_str() } else if h.folder.join("assets/themes").is_dir() { "theme" } else { "doo" };
            if self.kinds.contains(&kind) && !l.iter().any(|e| e.offer.name == h.name) {
                let m = &h.manifest;
                let t = |s: &Option<String>| s.clone().unwrap_or_default();
                let share = m.head.share.clone().unwrap_or_default();
                l.push(Entry { offer: Offer { name: h.name.clone(), kind: kind.into(), title: m.head.title.clone().unwrap_or(h.name.clone()), icon: t(&m.head.icon), about: t(&m.head.about), by: t(&share.by), version: h.version.clone(), asks: m.asks.clone(), ..Default::default() }, newer: false, have: Some(h), part: false });
            }
        }
        l.extend(goods.more());
        self.all = l;
    }

    pub fn entries(&mut self, goods: &dyn Goods) -> &[Entry] {
        self.load(goods);
        &self.all
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.all.iter().find(|e| e.offer.name == name)
    }

    /// The one that the panels are about.
    pub fn picked(&self) -> Option<&Entry> {
        let a = self.at.get(&self.last?)?;
        self.entry(if a.page.is_empty() { &a.pick } else { &a.page })
    }

    pub fn open(&mut self, area: Area, state: &Value) {
        self.at.insert(area, serde_json::from_value(state.clone()).unwrap_or_default());
        self.last = Some(area);
    }
    pub fn close(&mut self, area: Area) {
        self.at.remove(&area);
        self.seen.remove(&area);
        if self.last == Some(area) {
            self.last = self.at.keys().next().copied();
        }
    }
    pub fn save(&self, area: Area) -> Value {
        json!(self.at.get(&area))
    }

    /// Those that an area shows now, in their order.
    fn shown(&self, at: &At, goods: &dyn Goods) -> Vec<Entry> {
        let words: Vec<String> = at.find.to_lowercase().split_whitespace().map(str::to_string).collect();
        let mut l: Vec<Entry> = self.all.iter().filter(|e| {
            let o = &e.offer;
            let here = match at.tab.as_str() { "installed" => e.is_here(), "updates" => e.newer, _ => !e.part || goods.high() > 0.0 };
            here && hit(o, &words)
                && (at.category.is_empty() || goods.categories(e).iter().any(|c| c.0 == at.category))
                && (at.stars == 0 || o.stars >= at.stars as f64)
                && (at.by.is_empty() || o.by.to_lowercase().contains(&at.by.to_lowercase()))
                && match at.cost.as_str() { "free" => o.cost == 0.0, "paid" => o.cost > 0.0, _ => true }
                && (!at.works || o.systems.is_empty() || o.systems.iter().any(|s| s == bindcore::context::SYSTEM))
                && (!at.open || o.open)
        }).cloned().collect();
        let first = words.first().cloned().unwrap_or_default();
        l.sort_by(|a, b| {
            let rank = |e: &Entry| !first.is_empty() && !e.offer.title.to_lowercase().split_whitespace().any(|w| w.starts_with(&first));
            rank(a).cmp(&rank(b)).then(if at.tab.is_empty() { b.offer.gets.cmp(&a.offer.gets) } else { std::cmp::Ordering::Equal }).then_with(|| umodo_formats::query::natural(&a.offer.title, &b.offer.title))
        });
        l
    }

    // ----- what is done -------------------------------------------------------------------------------------------

    fn get(&mut self, e: &Entry) {
        let c = core();
        if e.offer.cost > 0.0 && !e.is_here() {
            // Placeholder: the website of Umodo takes payments.
            let _ = c.publish("buy", &json!({"name": e.name()}));
            c.toast("credit-card", "Things that cost something can be got once Umodo's website is there");
            return;
        }
        if let Some(d) = self.denied.remove(e.name()) {
            let _ = c.alter_package(e.name(), |u| u.denies = d.clone());
        }
        let _ = c.alter_package(e.name(), |u| u.keeps = false);
        c.get_soon(&e.offer.kind, e.name());
    }

    /// What its button does: get, update or remove it.
    pub fn go(&mut self, name: &str) {
        let Some(e) = self.entry(name).cloned() else { return };
        if e.newer {
            let new = core().new_asks(&e.offer);
            if new.is_empty() { self.get(&e) } else { self.ask = Some(Ask::Update(e, new.into_iter().map(|a| (a, true)).collect())) }
        } else if e.have.is_some() {
            self.ask = Some(Ask::Remove(e, false));
        } else if !e.part {
            self.get(&e);
        }
    }

    pub fn switch(&mut self, cx: &mut Cx, name: &str) {
        let Some(e) = self.entry(name) else { return };
        if let Some(h) = &e.have {
            let on = h.off;
            match core().switch_package(name, on) {
                Ok(()) => cx.toast(if on { "power" } else { "power-off" }, format!("{} is {}", e.offer.title, if on { "on" } else { "off" })),
                Err(x) => cx.toast("circle-alert", x),
            }
        }
    }

    pub fn update_all(&mut self) {
        let l: Vec<String> = self.all.iter().filter(|e| e.newer).map(|e| e.offer.name.clone()).collect();
        for n in l {
            if self.ask.is_none() {
                self.go(&n);
            }
        }
    }

    pub fn commands(area: &str, one: &str) -> Vec<Command> {
        let c = |name: &str, title: &str, icon: &str, keys: &[&str]| Command::new(name, title, icon, keys).area(area).group("Catalogue");
        vec![
            c("open-page", "Open its page", "panel-right-open", &["Enter"]),
            c("back", "Back to the cards", "arrow-left", &["Q"]),
            c("get", "Get, update or remove it", "download", &["G"]),
            c("up", "Up", "arrow-up", &["W"]).quiet(),
            c("down", "Down", "arrow-down", &["S"]).quiet(),
            c("left", "To the left", "arrow-left", &["A"]).quiet(),
            c("right", "To the right", "arrow-right", &["D"]).quiet(),
            c("search", &format!("Search {one}s"), "search", &["Ctrl+F"]),
            c("browse", "Browse", "store", &["1"]).quiet(),
            c("installed", "Installed", "check", &["2"]).quiet(),
            c("updates", "Updates", "circle-arrow-up", &["3"]).quiet(),
            c("update-all", "Update all", "refresh-cw", &["Shift+G"]),
            c("fetch", "Look for updates now", "cloud-download", &["Ctrl+R"]),
        ]
    }

    pub fn run(&mut self, _cx: &mut Cx, r: &Run) -> bool {
        let Some(area) = r.area.filter(|a| self.at.contains_key(a)).or(self.last) else { return false };
        let seen = self.seen.get(&area).cloned().unwrap_or_default();
        let at = self.at.entry(area).or_default();
        let name = r.args.0["name"].as_str().map(str::to_string).unwrap_or(if at.page.is_empty() { at.pick.clone() } else { at.page.clone() });
        match r.command.as_str() {
            "open-page" if !at.pick.is_empty() => at.page = at.pick.clone(),
            "back" => {
                if !at.page.is_empty() { at.pick = std::mem::take(&mut at.page) } else { at.find.clear() }
                self.show = true;
            }
            "get" => self.go(&name),
            d @ ("up" | "down" | "left" | "right") => {
                let next = match seen.iter().find(|s| s.0 == at.pick) {
                    None => seen.first().map(|s| s.0.clone()),
                    Some((_, r)) => {
                        let (c, side) = (r.center(), match d { "up" => vec2(0.0, -1.0), "down" => vec2(0.0, 1.0), "left" => vec2(-1.0, 0.0), _ => vec2(1.0, 0.0) });
                        seen.iter().map(|(n, r)| (n, r.center() - c)).filter(|(_, d)| d.dot(side) > 4.0).min_by(|a, b| {
                            let far = |d: Vec2| d.dot(side) + (d - side * d.dot(side)).length() * 3.0;
                            far(a.1).total_cmp(&far(b.1))
                        }).map(|(n, _)| n.clone())
                    }
                };
                if let Some(n) = next {
                    at.pick = n;
                    self.show = true;
                }
            }
            t @ ("browse" | "installed" | "updates") => (at.tab, at.page) = (if t == "browse" { String::new() } else { t.into() }, String::new()),
            "search" => at.find = r.args.0["text"].as_str().unwrap_or(&at.find).to_string(),
            "update-all" => self.update_all(),
            "fetch" => {
                core().packages.fetch(core());
                core().look_at_packages();
            }
            _ => return false,
        }
        true
    }

    // ----- drawing ------------------------------------------------------------------------------------------------

    /// The button of something, or how far it is.
    fn button(&mut self, ui: &mut Ui, e: &Entry, big: bool) {
        let c = core();
        let g = c.packages.getting.read().unwrap().get(e.name()).cloned();
        match g {
            Some(Getting::At(p)) => {
                let r = show::progress(ui, p, if big { 160.0 } else { 90.0 }, "Getting it", None).interact(Sense::click()).tip("Click to stop");
                if r.clicked() {
                    c.stop_getting(e.name());
                }
                ui.ctx().request_repaint();
            }
            Some(Getting::Failed(why)) => {
                if ui.add(Btn::new("Try again").icon("circle-alert").danger().small_if(!big).tip(why)).clicked() {
                    self.get(e);
                }
            }
            None if e.part => {
                ui.faint("Part of Umodo");
            }
            None => {
                let b = if e.newer { Btn::new("Update").icon("circle-arrow-up").main().tip(format!("From {} to {}", e.have.as_ref().map_or("", |h| &h.version), e.offer.version)) } else if e.have.is_some() { Btn::new("Remove").icon("trash-2") } else if e.offer.cost > 0.0 { Btn::new(format!("${:.2}", e.offer.cost)).icon("credit-card").main() } else { Btn::new("Get").icon("download").main() };
                if ui.add(b.small_if(!big)).clicked() {
                    self.go(e.name());
                }
            }
        }
    }

    fn top(&mut self, ui: &mut Ui, v: &View) {
        let news = self.all.iter().filter(|e| e.newer).count();
        let at = self.at.entry(v.area).or_default();
        let tight = ui.available_width() < 560.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let texts = if tight { [String::new(), String::new(), if news > 0 { news.to_string() } else { String::new() }] } else { ["Browse".into(), "Installed".into(), if news > 0 { format!("Updates ({news})") } else { "Updates".to_string() }] };
            let room = if tight { 130.0 } else { 300.0 };
            let find = Field::new(&mut at.find).icon("search").faint("Search").clear().id(egui::Id::unique(("shop find", v.area))).wide((ui.available_width() - room).max(90.0)).show(ui);
            if find.response.changed() {
                at.page.clear();
            }
            for ((tab, icon, tip), text) in [("", "store", "Everything there is"), ("installed", "check", "What is here"), ("updates", "circle-arrow-up", "What there is newer")].into_iter().zip(texts) {
                if ui.hbtn(at.tab == tab && at.page.is_empty(), icon, &text, tip).clicked() {
                    (at.tab, at.page) = (tab.into(), String::new());
                }
            }
        });
        ui.add_space(4.0);
    }

    fn categories(&self, at: &At, goods: &dyn Goods) -> Vec<(String, String, usize)> {
        let without = At { category: String::new(), ..at.clone() };
        let l = self.shown(&without, goods);
        let mut out: Vec<(String, String, usize)> = vec![];
        for e in &l {
            for (n, i) in goods.categories(e) {
                match out.iter_mut().find(|o| o.0 == n) {
                    Some(o) => o.2 += 1,
                    None => out.push((n, i, 1)),
                }
            }
        }
        let first = goods.first();
        out.sort_by(|a, b| { let k = |x: &str| first.iter().position(|f| *f == x).unwrap_or(99); k(&a.0).cmp(&k(&b.0)).then_with(|| umodo_formats::query::natural(&a.0, &b.0)) });
        out.insert(0, (String::new(), self.icon.into(), l.len()));
        out
    }

    /// The whole of it: the search, categories, and cards or a page.
    pub fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, goods: &mut dyn Goods) {
        self.load(goods);
        if v.focus || self.last.is_none() {
            self.last = Some(v.area);
        }
        self.top(ui, v);
        let at = self.at.entry(v.area).or_default().clone();
        let cats = self.categories(&at, goods);
        let all = format!("All {}s", self.one);
        let title = |n: &str| if n.is_empty() { all.clone() } else { n.to_string() };
        let mut to = None;
        let wide = ui.available_width() >= 560.0;
        if wide {
            let r = ui.available_rect_before_wrap();
            let w = (r.width() * 0.2).clamp(130.0, 210.0);
            let mut left = ui.new_child(UiBuilder::new().id_salt("categories").max_rect(Rect::from_min_size(r.min, vec2(w, r.height()))));
            flow::scroll_y(&mut left, "categories", |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (n, i, count) in &cats {
                    if ui.add(Btn::new(title(n)).icon(i.as_str()).flat().left().fill().on(at.category == *n && at.page.is_empty()).hot(count.to_string())).clicked() {
                        to = Some(n.clone());
                    }
                }
            });
            ui.painter().vline(r.min.x + w + 5.0, r.y_range(), egui::Stroke::new(1.0, th(ui).c.border));
            let mut right = ui.new_child(UiBuilder::new().id_salt("goods").max_rect(Rect::from_min_max(pos2(r.min.x + w + 11.0, r.min.y), r.max)));
            self.body(&mut right, cx, v, goods);
            ui.allocate_rect(r, Sense::hover());
        } else {
            let l: Vec<Choice> = cats.iter().map(|c| Choice::new(c.1.as_str(), title(&c.0))).collect();
            let mut n = cats.iter().position(|c| c.0 == at.category);
            if Drop::new(l).wide(ui.available_width()).show(ui, &mut n).changed() {
                to = n.map(|n| cats[n].0.clone());
            }
            ui.add_space(4.0);
            self.body(ui, cx, v, goods);
        }
        if let Some(c) = to {
            let at = self.at.get_mut(&v.area).unwrap();
            (at.category, at.page) = (c, String::new());
        }
        self.asking(ui);
    }

    fn body(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, goods: &mut dyn Goods) {
        let at = self.at[&v.area].clone();
        if !at.page.is_empty() {
            goods.over(None);
            match self.entry(&at.page).cloned() {
                Some(e) => flow::scroll_y(ui, ("page", &at.page), |ui| self.page(ui, cx, v, &e, goods)),
                None => show::nothing(ui, "package-x", "It isn't in the catalogue any more", "Q goes back to the others."),
            }
            return;
        }
        let l = self.shown(&at, goods);
        if l.is_empty() {
            goods.over(None);
            let (t, s) = match at.tab.as_str() {
                "updates" => ("Everything is up to date", "The catalogue is asked once a day. Ctrl+R asks now."),
                _ if !at.find.is_empty() => ("Nothing is like that", "Fewer words find more."),
                "installed" => ("Nothing is installed so far", "Browse shows what there is."),
                _ => ("Nothing here", "Another category may have something."),
            };
            return show::nothing(ui, self.icon, t, s);
        }
        let high = goods.high();
        let (least, tall) = if high > 0.0 { (196.0, high + 74.0) } else { (228.0, 116.0) };
        let mut seen = vec![];
        let mut over = None;
        let show = std::mem::take(&mut self.show);
        flow::scroll_y(ui, "cards", |ui| {
            Flow::new(least, tall).show(ui, l.len(), |ui, n| {
                let e = &l[n];
                let r = ui.max_rect();
                seen.push((e.offer.name.clone(), r));
                if show && at.pick == e.offer.name {
                    ui.scroll_to_rect(r.expand(8.0), None);
                }
                if self.card(ui, cx, v, e, goods, high, at.pick == e.offer.name) {
                    over = Some(e.clone());
                }
            });
        });
        // Cards out of sight aren't drawn, but the keys go there too: where they would be follows from their number.
        if seen.len() < l.len() && let Some(first) = seen.first().cloned() {
            let from = l.iter().position(|e| e.offer.name == first.0).unwrap_or(0);
            let across = seen.iter().filter(|s| (s.1.min.y - first.1.min.y).abs() < 1.0).count().max(1);
            let step = vec2(seen.get(1).filter(|_| across > 1).map_or(0.0, |s| s.1.min.x - first.1.min.x), tall + 6.0);
            seen = l.iter().enumerate().map(|(i, e)| {
                let d = i as i64 - from as i64;
                (e.offer.name.clone(), first.1.translate(vec2(d.rem_euclid(across as i64) as f32 * step.x, d.div_euclid(across as i64) as f32 * step.y)))
            }).collect();
        }
        self.seen.insert(v.area, seen);
        goods.over(over.as_ref());
    }

    /// True while the mouse is on it.
    fn card(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, e: &Entry, goods: &mut dyn Goods, high: f32, picked: bool) -> bool {
        let t = th(ui);
        let r = ui.max_rect();
        let resp = ui.interact(r, ui.scope_id().with(("card", e.name())), Sense::click());
        let l = draw::look(&t, "card", &resp, picked);
        let rest = t.said_color("card", "fill").unwrap_or(t.c.raised);
        let l = draw::Look { fill: if picked { theme::mix(rest, t.c.accent, 0.12) } else if resp.hovered() { theme::mix(rest, t.c.hover, 0.5) } else { rest }, lit: false, ..l };
        draw::encase(ui.painter(), &t, r, t.round_of("card"), &l);
        let off = e.have.as_ref().is_some_and(|h| h.off);
        let text = |c| if off { theme::mix(c, t.c.panel, 0.45) } else { c };
        let (x, y, w);
        if high > 0.0 {
            let p = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(r.width() - 12.0, high));
            let mut one = ui.new_child(UiBuilder::new().id_salt("picture").max_rect(p));
            one.set_clip_rect(p.intersect(ui.clip_rect()));
            goods.picture(&mut one, p, e);
            (x, y, w) = (r.min.x + 9.0, p.max.y + 5.0, r.width() - 18.0);
        } else {
            let p = Rect::from_min_size(r.min + vec2(10.0, 10.0), Vec2::splat(50.0));
            let mut one = ui.new_child(UiBuilder::new().id_salt("picture").max_rect(p));
            if off {
                one.multiply_opacity(0.5);
            }
            goods.picture(&mut one, p, e);
            (x, y, w) = (p.max.x + 10.0, r.min.y + 9.0, r.max.x - p.max.x - 19.0);
        }
        let name = line(ui, &e.offer.title, t.strong(), text(t.c.text_strong), w);
        let nh = name.size().y;
        put(ui.painter(), Rect::from_min_size(pos2(x, y), vec2(w, nh)), name, text(t.c.text_strong));
        if high == 0.0 {
            let mut j = egui::text::LayoutJob::simple(e.offer.about.clone(), t.small(), text(t.c.muted), w);
            j.wrap.max_rows = 3;
            let g = ui.ctx().fonts_mut(|f| f.layout_job(j));
            ui.painter().galley(pos2(x, y + nh + 2.0), g, t.c.muted);
        } else {
            let g = line(ui, &e.offer.about, t.small(), text(t.c.muted), w);
            ui.painter().galley(pos2(x, y + nh + 1.0), g, t.c.muted);
        }
        let row = Rect::from_min_max(pos2(r.min.x + 9.0, r.max.y - 28.0), pos2(r.max.x - 7.0, r.max.y - 5.0));
        let mut low = ui.new_child(UiBuilder::new().id_salt("row").max_rect(row).layout(Layout::right_to_left(egui::Align::Center)));
        if !goods.button(&mut low, e, false) {
            self.button(&mut low, e, false);
        }
        if off {
            low.faint("Off");
        }
        if e.offer.votes > 0 {
            icons::paint(ui.painter(), pos2(row.min.x + 7.0, row.center().y), "star", 13.0, t.c.star);
            ui.painter().text(pos2(row.min.x + 17.0, row.center().y), Align2::LEFT_CENTER, format!("{:.1}", e.offer.stars), t.small(), t.c.text_2);
        }
        if resp.clicked() {
            let at = self.at.get_mut(&v.area).unwrap();
            (at.pick, at.page) = (e.offer.name.clone(), e.offer.name.clone());
        }
        pop::context_menu(&resp, |ui| self.more(ui, cx, v, e));
        ui.rect_contains_pointer(r)
    }

    /// What else can be done with it.
    fn more(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, e: &Entry) {
        let c = core();
        if pop::menu_item(ui, "panel-right-open", "Open its page", "Enter").clicked() {
            let at = self.at.get_mut(&v.area).unwrap();
            (at.pick, at.page) = (e.offer.name.clone(), e.offer.name.clone());
        }
        if let Some(h) = &e.have {
            if h.kind == "app" && !h.off && pop::menu_item(ui, "play", "Open the app", "").clicked() {
                cx.open_in(&h.name, "", How::Best, Some(v.area), Value::Null);
            }
            if pop::menu_check(ui, !h.keeps, "Update it by itself", "").clicked() {
                let _ = c.alter_package(&h.name, |u| u.keeps = !u.keeps);
            }
            if pop::menu_item(ui, "folder-open", "Show its folder", "").clicked() {
                let _ = c.sys.show(&h.folder);
            }
            if c.app(&h.name).is_some() && pop::menu_item(ui, "settings", "Its settings", "").clicked() {
                cx.open_in("settings", "main", How::Best, Some(v.area), json!({"app": h.name}));
            }
        }
        if e.part && pop::menu_item(ui, "play", "Open the app", "").clicked() {
            cx.open_in(e.name(), "", How::Best, Some(v.area), Value::Null);
        }
        if pop::menu_item(ui, "copy", "Copy its name", "").clicked() {
            cx.copy(e.name());
        }
        pop::menu_line(ui);
        if !e.part {
            let (i, s) = if e.newer { ("circle-arrow-up", "Update") } else if e.have.is_some() { ("trash-2", "Remove") } else { ("download", "Get") };
            if (if e.have.is_some() && !e.newer { pop::menu_danger(ui, i, s, "G") } else { pop::menu_item(ui, i, s, "G") }).clicked() {
                self.go(e.name());
            }
        }
    }

    fn page(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, e: &Entry, goods: &mut dyn Goods) {
        let t = th(ui);
        let c = core();
        let o = &e.offer;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if ui.ico("arrow-left", "Back `Q`").clicked() {
                let at = self.at.get_mut(&v.area).unwrap();
                at.page.clear();
            }
            let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
            logo(ui, r, e);
            ui.label(egui::RichText::new(&o.title).font(t.title()).color(t.c.text_strong));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let m = ui.ico("ellipsis-vertical", "More actions");
                pop::menu(&m, |ui| self.more(ui, cx, v, e));
                if !goods.button(ui, e, true) {
                    self.button(ui, e, true);
                }
                if let Some(h) = &e.have && goods.switches() {
                    let mut on = !h.off;
                    if toggle::switch(ui, &mut on, "On").tip("Off: it stays here, but does nothing").changed() {
                        self.switch(cx, o.name.as_str());
                    }
                }
            });
        });
        let mut facts = vec![];
        if !o.by.is_empty() {
            facts.push(format!("By {}", o.by));
        }
        let v0 = e.have.as_ref().map_or(o.version.clone(), |h| if h.version == o.version || o.version.is_empty() { h.version.clone() } else { format!("{} (there is {})", h.version, o.version) });
        facts.extend([v0, day(&o.updated)].into_iter().filter(|s| !s.is_empty()));
        if o.size > 0 {
            facts.push(size(o.size));
        }
        if o.gets > 0 {
            facts.push(format!("Got {} times", if o.gets >= 1000 { format!("{:.1}k", o.gets as f64 / 1000.0) } else { o.gets.to_string() }));
        }
        if !o.systems.is_empty() {
            facts.push(format!("For {}", o.systems.iter().map(|s| match s.as_str() { "macos" => "macOS".into(), "ios" => "iOS".into(), s => theme::pretty(s) }).collect::<Vec<_>>().join(", ")));
        }
        if o.open {
            facts.push("Open source".into());
        }
        ui.horizontal_wrapped(|ui| {
            if o.votes > 0 {
                let mut n = o.stars.round() as u32;
                ui.add_enabled_ui(false, |ui| toggle::rate(ui, &mut n, 5));
                facts.insert(0, format!("{:.1} of {} ratings", o.stars, o.votes));
            }
            ui.faint(&facts.join("  ·  "));
        });
        ui.add_space(4.0);
        goods.page(ui, cx, e, v.area);
        ui.add_space(4.0);
        let dir = [c.home.local("cache").join("offers").join(format!("{}s", o.kind)).join(&o.name)];
        let pics: Vec<String> = o.pictures.iter().filter_map(|p| dir.iter().map(|d| d.join(p)).find(|p| p.exists())).map(|p| p.to_string_lossy().into_owned()).collect();
        if !pics.is_empty() {
            flow::scroll_x(ui, "pictures", |ui| {
                ui.horizontal(|ui| {
                    for p in &pics {
                        let (r, _) = ui.allocate_exact_size(vec2(264.0, 150.0), Sense::hover());
                        crate::kit::picture_in(ui, r, p);
                        ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(1.0, t.c.border), egui::StrokeKind::Outside);
                    }
                });
            });
            ui.add_space(4.0);
        }
        ui.md(if o.text.is_empty() { &o.about } else { &o.text });
        ui.add_space(6.0);
        let asks: Vec<String> = e.have.as_ref().map_or(o.asks.clone(), |h| h.manifest.asks.clone());
        // A theme can't do anything.
        if o.kind != "theme" { nest("shield", "Permissions").info(&if asks.is_empty() { "none".to_string() } else { asks.len().to_string() }).tip("What it may do, besides showing itself").show(ui, |ui| {
            if asks.is_empty() {
                ui.faint("It doesn't ask for anything.");
            }
            let denies = e.have.as_ref().map_or(self.denied.get(o.name.as_str()).cloned().unwrap_or_default(), |h| h.denies.clone());
            for a in &asks {
                let (text, _) = ASKS.iter().find(|x| x.0 == a).map_or((theme::pretty(a), "key"), |x| (x.1.to_string(), x.2));
                let mut on = !denies.contains(a);
                if toggle::switch(ui, &mut on, &text).changed() {
                    let mut l = denies.clone();
                    if on { l.retain(|x| x != a) } else { l.push(a.clone()) }
                    if e.have.is_some() { let _ = c.alter_package(&o.name, |u| u.denies = l.clone()); } else { self.denied.insert(o.name.clone(), l); }
                }
            }
        }); }
        if !o.versions.is_empty() {
            nest("history", "Versions").info(&o.versions.len().to_string()).show(ui, |ui| {
                for x in &o.versions {
                    let here = e.have.as_ref().is_some_and(|h| h.version == x.version);
                    ui.horizontal(|ui| {
                        ui.strong_text(&x.version);
                        ui.faint(&day(&x.at));
                        if here {
                            show::chip(ui, "check", "This one", Some(140.0));
                        } else if e.have.is_some() && ui.add(Btn::new("Back to this one").icon("undo-2").small().tip("Umodo stays at it until you update it yourself")).clicked() {
                            match c.get_version(&o.name, &x.version) {
                                Ok(()) => cx.toast("history", format!("{} is at {} again", o.title, x.version)),
                                Err(e) => cx.toast("circle-alert", e),
                            }
                        }
                    });
                    if !x.says.is_empty() {
                        ui.md(&x.says);
                    }
                }
            });
        }
        if !e.part {
            self.comments(ui, cx, e);
        }
    }

    fn comments(&mut self, ui: &mut Ui, cx: &mut Cx, e: &Entry) {
        let o = &e.offer;
        let t = th(ui);
        let own = own_comments().remove(&o.name);
        nest("message-square-text", "Comments").info(&(o.comments.len() + own.is_some() as usize).to_string()).show(ui, |ui| {
            let (stars, text) = self.says.entry(o.name.clone()).or_insert_with(|| own.clone().map_or((0, String::new()), |c| (c.stars, c.text)));
            ui.horizontal(|ui| {
                toggle::rate(ui, stars, 5);
                let can = *stars > 0 && own.as_ref().is_none_or(|c| c.stars != *stars || c.text != *text);
                if ui.add_enabled(can, Btn::new("Say it").icon("send").small().tip("It is kept here until Umodo's website is there")).clicked() {
                    let c = Comment { by: "You".into(), stars: *stars, text: text.trim().into() };
                    let _ = core().publish("comment", &json!({"of": o.name, "stars": c.stars, "text": c.text}));
                    let mut l = own_comments();
                    l.insert(o.name.clone(), c);
                    let _ = std::fs::write(comments(), serde_json::to_string_pretty(&l).unwrap());
                    cx.toast("message-square-text", "Thank you");
                }
            });
            Field::new(text).faint("What do you think of it?").lines(3).wide(ui.available_width().min(560.0)).show(ui);
            for x in own.iter().chain(&o.comments) {
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    let h = x.by.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 360;
                    ui.painter().circle_filled(r.center(), 10.0, theme::mix(t.c.raised_2, t.hue(h as f32), 0.7));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, x.by.chars().next().unwrap_or('?'), t.small(), t.c.text_strong);
                    ui.strong_text(&x.by);
                    let mut n = x.stars;
                    ui.add_enabled_ui(false, |ui| toggle::rate(ui, &mut n, 5));
                });
                if !x.text.is_empty() {
                    ui.md(&x.text);
                }
            }
        });
    }

    /// What has to be answered before something goes on.
    fn asking(&mut self, ui: &mut Ui) {
        let Some(mut a) = self.ask.take() else { return };
        let ctx = ui.ctx().clone();
        let mut left = false;
        match &mut a {
            Ask::Remove(e, all) => {
                let opens: Vec<String> = e.have.as_ref().map_or(vec![], |h| {
                    let others = core().installed();
                    h.manifest.opens.iter().filter(|x| !others.iter().any(|i| i.name != h.name && i.manifest.opens.contains(x))).cloned().collect()
                });
                let title = format!("Remove {}?", e.offer.title);
                let p = Pop::long("remove", "trash-2", &title).danger().confirm(Some("Remove")).show(&ctx, |ui| {
                    toggle::radios(ui, all, &[(false, "Keep its settings and its data"), (true, "Delete them too")]);
                    if !opens.is_empty() {
                        ui.add_space(4.0);
                        ui.faint(&format!("Only {} opens these files. They stay, and can be opened again once it is back: {}", e.offer.title, opens.iter().map(|o| format!(".{o}")).collect::<Vec<_>>().join(", ")));
                    }
                });
                match p.ended {
                    Some(Ended::Done) => {
                        let c = core();
                        let (n, all) = (e.offer.name.clone(), *all);
                        match c.remove_package(&n, all) {
                            Ok(()) => c.toast("package-minus", format!("{} was removed", e.offer.title)),
                            Err(x) => c.toast("circle-alert", x),
                        }
                        left = true;
                    }
                    Some(Ended::Left) => left = true,
                    None => (),
                }
            }
            Ask::Update(e, l) => {
                let title = format!("Update {}", e.offer.title);
                let p = Pop::long("update", "shield-question-mark", &title).confirm(Some("Update")).show(&ctx, |ui| {
                    ui.label(format!("Version {} also wants to:", e.offer.version));
                    for (a, on) in l.iter_mut() {
                        let text = ASKS.iter().find(|x| x.0 == a).map_or(theme::pretty(a), |x| x.1.to_string());
                        toggle::switch(ui, on, &text);
                    }
                    ui.faint("Off: it is updated, but can't do that.");
                });
                match p.ended {
                    Some(Ended::Done) => {
                        let no: Vec<String> = l.iter().filter(|x| !x.1).map(|x| x.0.clone()).collect();
                        let mut d = e.have.as_ref().map_or(vec![], |h| h.denies.clone());
                        d.extend(no);
                        self.denied.insert(e.offer.name.clone(), d);
                        let e = e.clone();
                        self.get(&e);
                        left = true;
                    }
                    Some(Ended::Left) => left = true,
                    None => (),
                }
            }
        }
        if !left {
            self.ask = Some(a);
        }
    }

    /// The section that narrows down what is shown.
    pub fn filters(&mut self, ui: &mut Ui) {
        let Some(at) = self.last.and_then(|a| self.at.get_mut(&a)) else { return };
        ui.horizontal(|ui| {
            ui.faint("At least");
            toggle::rate(ui, &mut at.stars, 5);
            if at.stars > 0 && ui.ico("x", "Any rating").clicked() {
                at.stars = 0;
            }
        });
        Field::new(&mut at.by).icon("user").faint("Who made it").clear().wide(ui.available_width()).show(ui);
        toggle::segments(ui, &mut at.cost, &[(String::new(), "", "All", "Whatever it costs"), ("free".into(), "", "Free", ""), ("paid".into(), "", "Paid", "")]);
        toggle::check(ui, &mut at.works, "Works on this device");
        toggle::check(ui, &mut at.open, "Open source");
        if (at.stars > 0 || !at.by.is_empty() || !at.cost.is_empty() || at.works || at.open) && ui.btn("filter-x", "No filters", "").clicked() {
            *at = At { stars: 0, by: String::new(), cost: String::new(), works: false, open: false, ..at.clone() };
        }
    }

    /// The section with what is being got.
    pub fn downloads(&mut self, ui: &mut Ui) {
        let c = core();
        let l: Vec<(String, Getting)> = c.packages.getting.read().unwrap().iter().map(|(n, g)| (n.clone(), g.clone())).collect();
        if l.is_empty() {
            ui.faint("Nothing is being downloaded.");
        }
        for (n, g) in &l {
            let title = self.entry(n).map_or(n.clone(), |e| e.offer.title.clone());
            flow::ends(ui, |ui| { ui.ent("package", &title); }, |ui| {
                if ui.ico("x", "Stop it").clicked() {
                    c.stop_getting(n);
                }
            });
            match g {
                Getting::At(p) => { show::progress(ui, *p, ui.available_width(), "", None); }
                Getting::Failed(e) => { let t = th(ui); ui.colored(e, t.c.danger_text); }
            }
        }
        let news = self.all.iter().filter(|e| e.newer).count();
        if ui.add_enabled(news > 0, Btn::new(if news > 1 { format!("Update all ({news})") } else { "Update all".into() }).icon("refresh-cw").tip(if news > 0 { "Those that want more than before ask first" } else { "Everything is up to date" })).clicked() {
            self.update_all();
        }
    }
}

/// Where packages of a kind are, for those who look for them.
pub fn place(kind: &str) -> String {
    core().home.packages().join(folder(kind)).to_string_lossy().into_owned()
}
