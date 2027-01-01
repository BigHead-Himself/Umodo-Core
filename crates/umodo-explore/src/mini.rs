//! A Mini-Expo: a smaller search of its own in a panel, for things on the side. There can be several, each with its own
//! settings. Apps show other things in the same way: the Overview of a space is one.

use crate::explorer::{Action, Did, Explorer};
use umodo_sdk::explore::Item;
use crate::seeks::Form;
use crate::shelf::Saved;
use egui::{Id, Rect, Sense, Ui, pos2, vec2};
use metalcore::{Btn, Theme, Tips, flow, nest, show, th};
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use umodo_formats::types::info::ViewKind;
use umodo_host::{Cx, View};

/// The folder of the saved searches that hops are in.
pub(crate) const HOPS: &str = "Hops";

const STRIPS: [(&str, &str, &str); 3] = [
    ("book", "Seeks", "Saved searches"),
    ("rocket", "Hops", "Places to come back to: each opens what was open when it was saved"),
    ("funnel", "Filter", "Only things whose infos are as they are set here"),
];

/// What makes an [`Explorer`] a Mini-Expo.
#[derive(Clone, Default)]
pub struct Mini {
    /// How high Seeks, Hops and Filter are without their headers. 0: all of it is in the row of the header.
    high: [f32; 3],
    /// How high they were before they were folded.
    was: [f32; 3],
    /// Only this row, and what is under it.
    pub solo: Option<String>,
    /// Buttons above the results. A click is [`Did::Act`] with the name, and without things.
    pub tools: Vec<Action>,
    /// What is open now, for a hop that comes back to it.
    pub here: Option<Here>,
    /// A plain click on a thing goes to it, instead of only selecting it.
    pub goes: bool,
}

/// Something that is open, as a hop comes back to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Here {
    pub title: String,
    pub icon: String,
    /// The search that finds it and nothing else: `path:"…"`.
    pub find: String,
    /// Where it is scrolled to, as whoever shows it writes that down.
    pub at: Option<Json>,
}

#[derive(Default)]
pub(crate) struct Minis {
    all: BTreeMap<String, Explorer>,
    /// How those were that aren't open now.
    kept: Map<String, Json>,
    /// The one that the window with the infos is about.
    pub infos: Option<String>,
    /// One of them wants to choose what it shows.
    asks: bool,
}

/// What a Mini-Expo is saved with.
pub(crate) fn write(m: &Mini) -> Json {
    json!({ "high": m.high, "was": m.was, "solo": m.solo })
}

pub(crate) fn read(m: &mut Mini, j: &Json) {
    m.high = serde_json::from_value(j["high"].clone()).unwrap_or_default();
    m.was = serde_json::from_value(j["was"].clone()).unwrap_or_default();
    m.solo = j["solo"].as_str().map(String::from);
}

/// Whether a saved one is a hop.
pub(crate) fn is_hop(s: &Saved) -> bool {
    s.folder == HOPS || s.folder.starts_with("Hops/")
}

impl Explorer {
    pub(crate) fn save_minis(&self) -> Json {
        let mut m = self.minis.kept.clone();
        for (k, e) in &self.minis.all {
            m.insert(k.clone(), e.save());
        }
        Json::Object(m)
    }

    pub(crate) fn load_minis(&mut self, j: &Json) {
        self.minis = Minis { kept: j.as_object().cloned().unwrap_or_default(), ..Default::default() };
    }

    /// It is one from now on: a tree at first, with what belongs to it above.
    pub fn as_mini(mut self) -> Explorer {
        self.mini = Some(Mini::default());
        self.show_as(ViewKind::Tree);
        self.did();
        self
    }

    /// The one that a section shows, made when it is seen for the first time.
    fn with_mini(&mut self, key: &str, f: impl FnOnce(&mut Explorer)) -> bool {
        if !self.minis.all.contains_key(key) {
            let Some(source) = self.source.twin() else { return false };
            let mut e = Explorer::new(source, self.shelf.clone(), self.pictures.clone());
            (e.actions, e.new, e.folders, e.one_level, e.look, e.nothing) = (self.actions.clone(), self.new.clone(), self.folders, self.one_level, self.look.clone(), self.nothing.clone());
            let mut e = e.as_mini();
            if let Some(j) = self.minis.kept.remove(key) {
                e.load(&j);
            }
            e.did();
            self.minis.all.insert(key.to_string(), e);
        }
        let Some(mut e) = self.minis.all.remove(key) else { return false };
        e.area = self.area;
        f(&mut e);
        self.minis.asks = std::mem::take(&mut e.wants_infos);
        let mut to = None;
        for d in e.did() {
            match d {
                // What is selected here isn't what is selected in the results.
                Did::Picked | Did::Arrange(_) => {}
                // It comes back to a thing beside it, in the results.
                Did::Hop(s) => to = Some(hop_to(&s).0),
                d => self.did.push(d),
            }
        }
        self.minis.all.insert(key.to_string(), e);
        if let Some(id) = to {
            self.go_to_item(&id);
        }
        true
    }

    pub(crate) fn mini_section(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let here = self.active.as_ref().map(|i| Here { title: i.title.clone(), icon: i.icon.clone(), find: format!("path:\"{}\"", i.id), at: None });
        let key = v.section().to_string();
        let shown = self.with_mini(&key, |e| {
            if let Some(m) = &mut e.mini {
                m.here = here;
            }
            e.mini(ui, cx, v);
        });
        if !shown {
            show::nothing(ui, "folder-search", "Not here", "These things can only be searched in one place at a time.");
        }
        if std::mem::take(&mut self.minis.asks) {
            self.fly_infos(ui, cx, Some(key));
        }
    }

    /// The infos of the Mini-Expo that asked for them. False: none did.
    pub(crate) fn mini_infos(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) -> bool {
        let Some(k) = self.minis.infos.clone() else { return false };
        self.with_mini(&k, |e| {
            e.refresh(&cx.now());
            e.infos_section(ui, cx, v)
        })
    }

    /// A whole search in one panel: what is searched and how, saved searches, places to come back to, filters, and the results
    /// as a tree.
    pub fn mini(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        if v.area != 0 {
            self.area = v.area;
        }
        self.refresh(&cx.now());
        // The results have a few rows at least: in a panel that is too low for that, all of it scrolls.
        let key = ui.scope_id().with("above");
        let was: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(200.0);
        let room = ui.available_height();
        // One point less than there is, so that no bar to scroll with comes for the fraction of one.
        let high = if room > 3000.0 { 320.0 } else { (room - was - 1.0).max(th(ui).row() * 5.0) };
        let now = flow::scroll_y(ui, "all", |ui| {
            let from = ui.cursor().min.y;
            self.mini_strips(ui, cx, v);
            let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), high));
            flow::within(ui, r, "results", |ui| self.main(ui, cx));
            ui.allocate_rect(r, Sense::hover());
            r.min.y - from
        });
        if (now - was).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(key, now));
            ui.ctx().request_discard("the height of what is above the results");
        }
    }

    /// What stands above the results.
    fn mini_strips(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let mut m = self.mini.take().unwrap_or_default();
        self.mini = Some(m.clone());
        self.select(ui, cx, v);
        ui.spacing_mut().item_spacing.y = 4.0;
        self.stretch(ui);
        for n in 0..3 {
            self.mini_strip(ui, cx, v, n, &mut m);
        }
        if !m.tools.is_empty() {
            flow::middle(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for a in &m.tools {
                    if ui.add(Btn::new(a.title.as_str()).icon(a.icon.as_str()).tip(if a.about.is_empty() { &a.title } else { &a.about }.as_str())).clicked() {
                        self.did.push(Did::Act(a.name.clone(), vec![]));
                    }
                }
            });
        }
        if let Some(x) = &mut self.mini {
            (x.high, x.was) = (m.high, m.was);
        }
    }

    /// The same for an app that shows one in a section of its own, without results beside it. True: somebody wants to choose
    /// its infos, in a window with [`Explorer::choose_infos`].
    pub fn alone(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) -> bool {
        self.mini(ui, cx, v);
        let asks = std::mem::take(&mut self.wants_infos);
        if asks {
            self.fly_infos(ui, cx, None);
        }
        asks
    }

    /// The Info Selector for it, which is the section "infos".
    pub fn choose_infos(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.infos_at = ui.input(|i| i.time);
        self.refresh(&cx.now());
        self.infos_section(ui, cx, v);
    }

    /// The line below the search bar: dragging it down gives the bar more lines.
    fn stretch(&mut self, ui: &mut Ui) {
        let t = th(ui);
        let r = nest::divider(ui).rect;
        let e = flow::lower_edge(ui, ui.scope_id().with("stretch"), r);
        if e.dragged() && let Some(p) = e.interact_pointer_pos() {
            let one = t.row();
            let was = self.tall.unwrap_or(one);
            let to = was + p.y - r.center().y;
            self.tall = (to > one * 1.5).then(|| to.clamp(one * 1.9, 420.0));
            self.did.push(Did::Changed);
        }
        e.tip("Drag it down for more lines in the search bar");
    }

    /// Seeks, Hops or Filter. How it looks goes by how high somebody drags it: everything in one row with its title, one row
    /// below it, a few rows of bricks, or a tree.
    fn mini_strip(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, n: usize, m: &mut Mini) {
        let t = th(ui);
        let one = t.row();
        let (icon, title, about) = STRIPS[n];
        let gap = 4.0;
        let id = Id::unique(("mini-strip", n, ui.scope_id()));
        let top = ui.cursor().min.y;
        let high = m.high[n];
        let body = if high < one * 0.5 {
            // A row that has to scroll is higher, so that there is room for the bar below its buttons.
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if head(ui, &t, icon, title, about, false).clicked() {
                    m.high[n] = m.was[n].max(one);
                }
                flow::grown(ui, (id, "row"), |ui| self.strip_as(ui, cx, v, n, Form::Row));
            }).response.rect.max.y
        } else {
            if head(ui, &t, icon, title, about, true).clicked() {
                (m.was[n], m.high[n]) = (high, 0.0);
            }
            let form = if high < one * 1.5 { Form::Row } else if high < (one + gap) * 3.6 { Form::Bricks } else { Form::Tree };
            if form == Form::Row {
                flow::grown(ui, (id, "body"), |ui| self.strip_as(ui, cx, v, n, form));
                ui.min_rect().max.y
            } else {
                let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), high));
                flow::within(ui, r, (id, "body"), |ui| self.strip_as(ui, cx, v, n, form));
                ui.allocate_rect(r, Sense::hover());
                r.max.y
            }
        };
        let all = Rect::from_min_max(pos2(ui.min_rect().min.x, top), pos2(ui.min_rect().max.x, body + 3.0));
        let e = flow::lower_edge(ui, id.with("edge"), all);
        ui.add_space(3.0);
        if e.dragged() && let Some(p) = e.interact_pointer_pos() {
            // Below its header, which it has as soon as it is dragged open.
            let to = p.y - top - if high < one * 0.5 { one * 0.5 } else { t.row() - 4.0 + gap };
            let rows = (to / (one + gap)).round();
            m.high[n] = if to < one * 0.5 { 0.0 } else if to < one * 1.5 { one } else if rows < 4.0 { rows * (one + gap) - gap } else { to.min(600.0) };
            self.did.push(Did::Changed);
        }
        e.tip("Drag it down for more rows, and further for a tree. All the way up, everything is in one row");
    }

    fn strip_as(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, n: usize, form: Form) {
        match n {
            0 => { self.seeks_as(ui, cx, form, false); }
            1 => self.as_hops(|e| { e.seeks_as(ui, cx, form, false); }),
            _ => self.filters_as(ui, cx, form, v),
        }
    }

    // ---- Only a part of the tree.

    /// The button that leaves only a thing and what is under it. True: it was clicked.
    pub(crate) fn solo(&mut self, ui: &mut Ui, t: &Theme, name: Rect, key: &str, over: bool) -> bool {
        let Some(m) = &mut self.mini else { return false };
        let on = m.solo.as_deref() == Some(key);
        if !on && !over {
            return false;
        }
        let r = Rect::from_center_size(pos2(name.max.x - 10.0, name.center().y), vec2(17.0, 17.0).min(vec2(17.0, name.height() - 2.0)));
        let resp = ui.interact(r, Id::unique(("solo", ui.scope_id(), key)), Sense::click());
        let c = if on { t.c.accent } else if resp.hovered() { t.c.hover } else { t.c.inset };
        ui.painter().rect(r, t.round_small(), c, egui::Stroke::new(1.0, t.c.border_strong), egui::StrokeKind::Inside);
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "S", egui::FontId::new(t.size.small * 0.9, t.strong().family), t.c.text_strong);
        let hit = resp.clicked();
        if hit {
            m.solo = (!on).then(|| key.to_string());
            self.did.push(Did::Changed);
        }
        resp.tip(if on { "Everything is there again" } else { "Solo: only this, and what is in it" });
        hit
    }

    /// The rows without those that somebody has hidden with "S".
    pub(crate) fn soloed(&mut self, mut rows: Vec<crate::branches::Row>) -> Vec<crate::branches::Row> {
        let Some(m) = &mut self.mini else { return rows };
        let Some(k) = &m.solo else { return rows };
        let Some(n) = rows.iter().position(|r| r.key() == *k) else {
            m.solo = None;
            return rows;
        };
        let d = rows[n].depth;
        let end = rows[n + 1..].iter().position(|r| r.depth <= d).map_or(rows.len(), |e| n + 1 + e);
        rows.truncate(end);
        rows.drain(..n);
        rows.iter_mut().for_each(|r| r.depth -= d);
        rows
    }

    /// Where a hop goes: whoever shows such things opens it.
    pub(crate) fn hop(&mut self, s: &Saved) {
        self.shelf.borrow_mut().visit(&s.id());
        self.did.push(Did::Hop(Box::new(s.clone())));
    }
}

/// The header of a strip: a line across the panel, or only its beginning if the rest is in the same row.
fn head(ui: &mut Ui, t: &Theme, icon: &str, title: &str, about: &str, open: bool) -> egui::Response {
    let wide = if open { ui.available_width() } else { Btn::new(title).icon(icon).arrow().needs(ui) };
    let high = if open { t.row() - 4.0 } else { t.row() };
    let (r, resp) = ui.allocate_exact_size(vec2(wide, high), Sense::click());
    let ink = if resp.hovered() { t.c.text_strong } else { t.c.text_2 };
    let mid = r.center().y;
    let g = metalcore::draw::line(ui, title, t.small(), ink, wide);
    // In the middle of the line, as the title of whatever is below it.
    let w = g.size().x + 37.0;
    let x = if open { r.center().x - w / 2.0 } else { r.min.x + 2.0 };
    if open {
        for l in [r.min.x..=x - 5.0, x + w + 5.0..=r.max.x] {
            ui.painter().hline(l, mid.round() + 0.5, egui::Stroke::new(1.0, t.c.border));
        }
    }
    metalcore::icons::paint(ui.painter(), pos2(x + 6.0, mid), if open { "chevron-down" } else { "chevron-right" }, 13.0, if resp.hovered() { t.c.accent_light } else { t.c.muted });
    metalcore::icons::paint(ui.painter(), pos2(x + 23.0, mid), icon, 14.0, t.c.accent_2_light);
    metalcore::draw::put(ui.painter(), Rect::from_min_max(pos2(x + 34.0, r.min.y), pos2(r.max.x, r.max.y)), g, ink);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, title));
    resp.tip(about)
}

/// The search and the place that a hop comes back to.
pub(crate) fn hop_seek(h: &Here, scroll: bool) -> umodo_formats::types::info::Seek {
    let mut s = umodo_formats::types::info::Seek::default();
    s.search = Some(umodo_formats::types::info::Search { find: Some(h.find.clone()), ..Default::default() });
    if scroll && let Some(at) = &h.at {
        s.view = None;
        s.ui = Some(umodo_formats::types::work::Ui::Area(Box::new(umodo_formats::types::work::Area { state: Map::from_iter([("at".to_string(), at.clone())]), ..Default::default() })));
    }
    s
}

/// What a hop leads to: what was open, and where it was scrolled to if that was saved.
pub fn hop_to(s: &Saved) -> (String, Option<Json>) {
    let find = s.seek.search.as_ref().and_then(|s| s.find.clone()).unwrap_or_default();
    let at = match &s.seek.ui { Some(umodo_formats::types::work::Ui::Area(a)) => a.state.get("at").cloned(), _ => None };
    (find.trim().trim_start_matches("path:").trim_matches('"').to_string(), at)
}

/// The key of a thing in the tree.
pub fn key_of(i: &Item) -> String {
    format!("thing/{}", i.id)
}
