//! How results are shown: where each thing is, and what one looks like in each view.

use crate::explorer::{APPS_ANSWER, Did, Edit, Explorer, PAGE, and};
use umodo_sdk::explore::{InfoKind, Item, Shown};
use crate::source::{Group, Lacks, plain};
use egui::{Color32, FontId, Id, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use metalcore::draw::{line, put};
use metalcore::theme::mix;
use metalcore::{Btn, Field, Metal, Theme, Tips, flow, icons, pop, th};
use serde_json::{Value as Json, json};
use umodo_formats::time::Now;
use umodo_formats::types::info::{InfoLook, Into as Split, Place, Show, ViewKind};
use umodo_host::{Carry, Cx, How, Load};

/// All views, their titles and icons.
pub const ALL: &[(ViewKind, &str, &str)] = &[
    (ViewKind::Table, "Table", "table-2"),
    (ViewKind::List, "List", "list"),
    (ViewKind::Icons, "Icons", "layout-grid"),
    (ViewKind::Cards, "Cards", "gallery-thumbnails"),
    (ViewKind::Tiles, "Tiles", "grid-2x2"),
    (ViewKind::Bricks, "Bricks", "brick-wall"),
    (ViewKind::Tree, "Tree", "list-tree"),
    (ViewKind::Board, "Board", "square-kanban"),
    (ViewKind::Lanes, "Lanes", "chart-gantt"),
    (ViewKind::HeatMap, "Heat map", "grid-3x3"),
    (ViewKind::Lines, "Lines", "chart-line"),
    (ViewKind::Bars, "Bars", "chart-column"),
    (ViewKind::Bubbles, "Bubbles", "chart-scatter"),
    (ViewKind::Treemap, "Treemap", "layout-panel-left"),
    (ViewKind::Pie, "Pie", "chart-pie"),
    (ViewKind::Nodes, "Nodes", "waypoints"),
];

pub fn is_graph(v: &ViewKind) -> bool {
    matches!(v, ViewKind::HeatMap | ViewKind::Lines | ViewKind::Bars | ViewKind::Bubbles | ViewKind::Treemap | ViewKind::Pie | ViewKind::Nodes)
}

/// How the cells of a grid follow each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    /// In rows. One that isn't full is in the middle.
    #[default]
    Middle,
    /// In rows, all of which keep to the columns.
    Even,
    /// So many are below each other, then the next column begins.
    Down(usize),
}

/// So much is free at the left and at the right of things that fill the room.
const EDGE: f32 = 6.0;

/// Where everything is, without looking at each thing: there may be millions.
#[derive(Clone, Debug, Default)]
pub struct Lay {
    pub blocks: Vec<Block>,
    pub high: f32,
    pub wide: f32,
}

#[derive(Clone, Debug)]
pub enum Block {
    Head { y: f32, high: f32, level: usize, title: String, value: Json, count: usize, key: String, open: bool },
    Grid { y: f32, start: usize, count: usize, columns: usize, cell: Vec2, fill: Fill },
    Free { y: f32, start: usize, rects: Vec<Rect> },
}

impl Block {
    /// Where the k-th thing in it is. What isn't as wide as the room is in the middle.
    fn place(&self, k: usize, wide: f32) -> Option<Rect> {
        match self {
            Block::Head { .. } => None,
            Block::Free { y, rects, .. } => rects.get(k).map(|r| r.translate(vec2(0.0, *y))),
            Block::Grid { y, count, columns, cell, fill, .. } => {
                if k >= *count {
                    return None;
                }
                let columns = (*columns).max(1);
                let (column, row, beside) = match fill {
                    Fill::Down(n) => (k / (*n).max(1), k % (*n).max(1), columns),
                    Fill::Even => (k % columns, k / columns, columns),
                    Fill::Middle => (k % columns, k / columns, (count - k / columns * columns).min(columns)),
                };
                let from = ((wide - beside as f32 * cell.x) / 2.0).max(0.0).floor();
                Some(Rect::from_min_size(pos2(from + column as f32 * cell.x, y + row as f32 * cell.y), *cell))
            }
        }
    }

    /// Which things a part of the view touches, and where they are.
    fn within(&self, seen: Rect, wide: f32) -> Vec<(usize, Rect)> {
        let (start, range) = match self {
            Block::Head { .. } => return vec![],
            Block::Free { start, rects, .. } => (*start, 0..rects.len()),
            Block::Grid { y, start, count, columns, cell, fill } => {
                let (a, b, one) = match fill {
                    Fill::Down(n) => (seen.min.x, seen.max.x, (*n).max(1)),
                    _ => (seen.min.y - y, seen.max.y - y, (*columns).max(1)),
                };
                let size = if matches!(fill, Fill::Down(_)) { cell.x } else { cell.y };
                let (from, to) = ((a / size).floor().max(0.0) as usize * one, (b / size).ceil().max(0.0) as usize * one);
                // Columns can be in the middle: a few more are looked at.
                if matches!(fill, Fill::Down(_)) { (*start, 0..*count) } else { (*start, from.min(*count)..to.min(*count)) }
            }
        };
        range.filter_map(|k| self.place(k, wide).filter(|r| r.max.y >= seen.min.y && r.min.y <= seen.max.y && r.max.x >= seen.min.x && r.min.x <= seen.max.x).map(|r| (start + k, r))).collect()
    }

    fn holds(&self, i: usize) -> Option<usize> {
        let (start, count) = match self {
            Block::Head { .. } => return None,
            Block::Grid { start, count, .. } => (*start, *count),
            Block::Free { start, rects, .. } => (*start, rects.len()),
        };
        (start..start + count).contains(&i).then(|| i - start)
    }
}

impl Lay {
    pub fn rect(&self, i: usize) -> Option<Rect> {
        self.blocks.iter().find_map(|b| b.holds(i).and_then(|k| b.place(k, self.wide)))
    }

    /// The one that an arrow key goes to.
    pub fn next(&self, i: usize, dx: i32, dy: i32, n: usize) -> usize {
        let along = |d: i32| (i as i32 + d).clamp(0, n as i32 - 1) as usize;
        let Some(r) = self.rect(i) else { return along(dx + dy) };
        let down = self.blocks.iter().any(|b| matches!(b, Block::Grid { fill: Fill::Down(_), .. }));
        let one = self.blocks.iter().all(|b| !matches!(b, Block::Grid { columns, .. } if *columns > 1) && !matches!(b, Block::Free { rects, .. } if rects.windows(2).any(|w| w[1].min.x != w[0].min.x)));
        if one || down {
            return if dy != 0 { along(dy) } else if one { i } else { self.nearest(i, r, vec2(dx as f32, 0.0), n) };
        }
        if dx != 0 {
            return along(dx);
        }
        self.nearest(i, r, vec2(0.0, dy as f32), n)
    }

    /// The nearest one in that direction, in the same column or row if there is one.
    fn nearest(&self, i: usize, r: Rect, d: Vec2, n: usize) -> usize {
        let c = r.center();
        let there = |q: &Rect| if d.y > 0.0 { q.min.y >= r.max.y - 1.0 } else if d.y < 0.0 { q.max.y <= r.min.y + 1.0 } else if d.x > 0.0 { q.min.x >= r.max.x - 1.0 } else { q.max.x <= r.min.x + 1.0 };
        let far = |q: Rect| { let v = (q.center() - c).abs(); if d.y != 0.0 { v.y * 3.0 + v.x } else { v.x * 3.0 + v.y } };
        let forward = d.y + d.x > 0.0;
        let range: Vec<usize> = if forward { (i + 1..n.min(i + 400)).collect() } else { (i.saturating_sub(400)..i).collect() };
        range.iter().filter_map(|k| self.rect(*k).filter(there).map(|q| (far(q), *k))).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(i, |x| x.1)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Style {
    #[default]
    Row,
    List,
    Icon,
    Tile,
    Card,
    /// A picture as high as all others in its row, with its infos beside it.
    Brick,
}

/// What all things in a view have in common.
#[derive(Clone, Debug, Default)]
pub(crate) struct Same {
    pub style: Style,
    pub kind: ViewKind,
    /// The infos with a place of their own: columns, or rows on a card.
    pub cols: Vec<(InfoKind, f32)>,
    /// Those that stand beside the name.
    pub beside: Vec<(InfoKind, f32)>,
    /// How wide the names are.
    pub title: f32,
    pub size: f32,
    /// The names of the things are below their icons, or those of the infos stand on a card.
    pub names: bool,
    /// The names of the things are beside their icons.
    pub side: bool,
    /// A picture fills its place, even if not all of it is seen then.
    pub cut: bool,
    /// Icons, no pictures.
    pub icons: bool,
    pub tint: Option<InfoKind>,
    /// Lines between the rows, and between the columns.
    pub lines: (bool, bool),
    pub wrap: bool,
    /// The names stay in sight: where the view begins on the screen.
    pub keep: Option<f32>,
    /// So many columns stay in sight behind the names.
    pub still: usize,
    /// Of bricks: "beside", "over" or "none".
    pub infos: String,
}

/// Which of the results are there at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    All,
    Group(usize),
    Rows(usize, usize),
}

/// A text that isn't longer than so many characters.
fn no_longer(s: String, most: Option<u32>) -> String {
    match most {
        Some(n) if s.chars().count() > n as usize => format!("{}…", s.chars().take(n as usize).collect::<String>().trim_end()),
        _ => s,
    }
}

/// Where something is, as much of it as there is room for, or as may be seen. The end of it says more than its beginning.
fn path_line(ui: &Ui, s: &str, most: Option<u32>, font: FontId, c: Color32, wide: f32) -> std::sync::Arc<egui::Galley> {
    let long = |s: &str| most.is_some_and(|n| s.chars().count() > n as usize);
    let mut g = line(ui, s, font.clone(), c, wide);
    let mut rest = s;
    while (g.elided || long(rest)) && let Some((_, less)) = rest.split_once('/') {
        rest = less;
        g = line(ui, &format!("…/{}", no_longer(rest.into(), most.filter(|_| !rest.contains('/')))), font.clone(), c, wide);
    }
    g
}

fn path_in(ui: &Ui, r: Rect, s: &str, most: Option<u32>, font: FontId, c: Color32, mid: bool) {
    if r.width() < 6.0 || s.is_empty() {
        return;
    }
    let g = path_line(ui, s, most, font, c, r.width());
    let r = if mid { r.with_min_x(r.center().x - g.size().x / 2.0) } else { r };
    put(ui.painter(), r, g, c);
}

/// A line of text at the left of its place, or in the middle of it. Whether it was cut.
pub(crate) fn text(ui: &Ui, r: Rect, s: &str, font: FontId, c: Color32, mid: bool) -> bool {
    if r.width() < 6.0 || s.is_empty() {
        return false;
    }
    let g = line(ui, s, font, c, r.width());
    let cut = g.elided;
    let r = if mid { r.with_min_x(r.center().x - g.size().x / 2.0) } else { r };
    put(ui.painter(), r, g, c);
    cut
}

fn caps(ui: &Ui, t: &Theme, r: Rect, keys: &str) {
    let mut x = r.min.x;
    for (n, one) in keys.split(" or ").enumerate() {
        if n > 0 {
            x += 6.0;
        }
        let parts: Vec<&str> = if one.ends_with("++") { one[..one.len() - 2].split('+').chain(["+"]).collect() } else { one.split('+').collect() };
        for k in parts.into_iter().filter(|k| !k.is_empty()) {
            let g = line(ui, k, t.small(), t.c.text, 90.0);
            let w = g.size().x + 9.0;
            if x + w > r.max.x + 2.0 {
                return;
            }
            let q = Rect::from_center_size(pos2(x + w / 2.0, r.center().y), vec2(w, t.size.small * 1.55));
            ui.painter().rect(q, 3.0, t.c.raised, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
            put(ui.painter(), q.with_min_x(q.min.x + 4.5), g, t.c.text);
            x += w + 2.5;
        }
    }
}

fn chip_at(ui: &Ui, t: &Theme, at: Pos2, icon: &str, s: &str, hue: Option<f32>, room: f32) -> f32 {
    let ic = if icon.is_empty() { 0.0 } else { t.size.small * 1.35 };
    let g = line(ui, s, t.small(), t.c.chip_ink, (room - ic - 10.0).max(8.0));
    let r = Rect::from_center_size(pos2(at.x + (g.size().x + ic + 10.0) / 2.0, at.y), vec2(g.size().x + ic + 10.0, t.size.small * 1.5));
    ui.painter().rect_filled(r, t.round_small(), hue.map_or(t.c.raised_2, |h| mix(t.c.raised_2, t.hue(h), 0.45)));
    icons::paint(ui.painter(), pos2(r.min.x + 5.0 + t.size.small * 0.5, r.center().y), icon, t.size.small * 1.05, t.c.chip_ink);
    put(ui.painter(), r.with_min_x(r.min.x + 5.0 + ic), g, t.c.chip_ink);
    r.width()
}

/// A name in two lines at most, in the middle or from the left on. One that is longer loses its middle: how it ends says which
/// file it is.
fn two_lines(ui: &Ui, s: &str, font: FontId, c: Color32, wide: f32, mid: bool) -> (std::sync::Arc<egui::Galley>, bool) {
    let lay_out = |s: String, anywhere: bool| {
        let mut job = egui::text::LayoutJob::single_section(s, egui::TextFormat::simple(font.clone(), c));
        job.halign = if mid { egui::Align::Center } else { egui::Align::Min };
        job.wrap = egui::text::TextWrapping { max_width: wide, max_rows: 2, break_anywhere: anywhere, ..Default::default() };
        ui.painter().layout_job(job)
    };
    let lay = |s: String| lay_out(s, true);
    // The second line begins with a word if all of it fits then.
    for anywhere in [false, true] {
        let g = lay_out(s.into(), anywhere);
        if !g.elided {
            return (g, false);
        }
    }
    let l: Vec<char> = s.chars().collect();
    let end = 9.min(l.len() / 3);
    let (mut lo, mut hi) = (1, l.len() - end);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        let one: String = l[..mid].iter().chain(['…'].iter()).chain(&l[l.len() - end..]).collect();
        if lay(one).elided { hi = mid } else { lo = mid }
    }
    (lay(l[..lo].iter().chain(['…'].iter()).chain(&l[l.len() - end..]).collect()), true)
}

pub use umodo_sdk::explore::hue_of;

/// Whether values of this info can be counted or added up.
pub(crate) fn is_number(k: &InfoKind) -> bool {
    matches!(k.shown, Shown::Number(_) | Shown::Size | Shown::Stars | Shown::Duration | Shown::Progress)
}

impl Explorer {
    /// Shows the results. Before anything else of an area is drawn, `refresh` has to have been called, which this does too.
    pub fn main(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let now = cx.now();
        self.refresh(&now);
        self.over = None;
        self.results = ui.rect_contains_pointer(ui.max_rect()).then(|| ui.max_rect());
        self.order = None;
        self.on_branch = false;
        if self.noted.is_some_and(|n| n.elapsed().as_secs_f32() > 2.0) {
            self.keep_step();
        }
        if self.keep_look() || self.noted.is_some() {
            // Both are written down a little later, also if nothing happens until then.
            ui.ctx().request_repaint_after_secs(2.1);
        }
        self.wheel_views(ui);
        if self.custom.is_none() {
            self.show(ui, cx, &now);
        }
        self.pops(ui, cx);
        self.say_contexts(cx);
        if self.mini.is_none() && std::mem::take(&mut self.wants_infos) {
            self.fly_infos(ui, cx, None);
        }
    }

    fn show(&mut self, ui: &mut Ui, cx: &mut Cx, now: &Now) {
        let t = th(ui);
        if let Some(Lacks::Trouble(why)) = self.found.as_ref().and_then(|f| f.lacks()).filter(|_| self.total() > 0) {
            flow::middle(ui, |ui| ui.colored(&format!("It may not be all: {why}"), t.c.danger_text));
        }
        if let Some(e) = self.found.as_ref().and_then(|f| f.trouble()) {
            flow::middle(ui, |ui| ui.colored(&e, t.c.danger_text));
        }
        // A tree also has folders that nothing is right in, and a source that makes one of its own finds more than things: texts in them, too.
        let n = if self.kind_of_view() == ViewKind::Tree { self.tree_rows(ui.ctx(), now).len() } else { self.total() };
        if n == 0 {
            let asked = !self.ask.find.trim().is_empty() || self.active_filters() > 0 || !self.ask.at.is_empty();
            match self.found.as_ref().and_then(|f| f.lacks()) {
                Some(Lacks::Disks) => {
                    metalcore::show::nothing(ui, "hard-drive", "The disks are being read", "The first time, this takes a while. Later it is there at once.");
                    return;
                }
                // Mostly it is there in the next moment.
                Some(Lacks::Apps(l)) => {
                    let since = self.found_at.elapsed();
                    if since < APPS_ANSWER {
                        ui.ctx().request_repaint_after(APPS_ANSWER - since);
                    } else {
                        metalcore::show::nothing(ui, "hourglass", &format!("{} {} asked", and(&l), if l.len() == 1 { "is" } else { "are" }), "These things are known by the app alone. They show as soon as it has brought them.");
                    }
                    return;
                }
                Some(Lacks::Unknown(kind, near)) => {
                    let about = near.as_ref().map_or("No app has things of this type, and nobody has said of anything that it is one.".into(), |n| format!("Was \u{201c}@{n}\u{201d} meant?"));
                    metalcore::show::nothing(ui, "circle-question-mark", &format!("Nothing is called \u{201c}{kind}\u{201d}"), &about);
                    ui.vertical_centered(|ui| {
                        if let Some(n) = near && ui.btn("search", &format!("@{n}"), "Looks for these things instead").clicked() {
                            match self.ask.kind == kind {
                                true => self.ask.kind = n,
                                false => self.ask.find = self.ask.find.replace(&format!("@{kind}"), &format!("@{n}")),
                            }
                            self.did.push(Did::Changed);
                        }
                    });
                    return;
                }
                Some(Lacks::Trouble(why)) => {
                    metalcore::show::nothing(ui, "circle-alert", "They don't come", &why);
                    return;
                }
                None => (),
            }
            let r = ui.available_rect_before_wrap();
            let bg = ui.interact(r, ui.scope_id().with("empty"), Sense::click());
            let (a, b) = if asked { ("Nothing fits".to_string(), "Another word, or fewer filters, may find more.".to_string()) } else { self.nothing.clone() };
            metalcore::show::nothing(ui, if asked { "search-x" } else { "inbox" }, &a, &b);
            ui.vertical_centered(|ui| {
                if asked && let Some(m) = self.missed.clone() && ui.btn(&m.icon, &m.title, &m.about).clicked() {
                    self.did.push(Did::Act(m.name, vec![]));
                }
                if asked {
                    if ui.btn("funnel-x", "Show all", "Empties the search and takes all filters away").clicked() {
                        self.ask.find.clear();
                        self.ask.at.clear();
                        self.clear_filters();
                    }
                } else if let Some((text, tip)) = self.new.clone() && ui.btn("plus", &text, &tip).clicked() {
                    self.did.push(Did::Act("new".into(), vec![]));
                }
            });
            self.ground_menu(&bg);
            self.drop_on(cx, &bg);
            return;
        }
        let kind = self.kind_of_view();
        if kind != ViewKind::Tree {
            self.grown = Default::default();
        }
        let parts = self.parts();
        self.tab = self.tab.min(parts.max(1) - 1);
        if self.split_into() == Some(Split::Tabs) && parts > 0 {
            self.tabs(ui);
        }
        let pages = parts > 1 && self.split_into() != Some(Split::Tabs);
        let mut room = ui.available_rect_before_wrap();
        if pages {
            room.max.y -= t.row() + 8.0;
        }
        flow::within(ui, room, "view", |ui| match kind {
            ViewKind::Table | ViewKind::Custom => self.table(ui, cx, &t, now),
            ViewKind::List => self.grid(ui, cx, &t, now, Style::List),
            ViewKind::Icons => self.grid(ui, cx, &t, now, Style::Icon),
            ViewKind::Tiles => self.grid(ui, cx, &t, now, Style::Tile),
            ViewKind::Cards | ViewKind::Bricks => self.grid(ui, cx, &t, now, Style::Card),
            ViewKind::Tree => self.tree(ui, cx, &t, now),
            ViewKind::Board => self.board(ui, cx, &t, now),
            ViewKind::Lanes => self.lanes_view(ui, cx, &t, now),
            _ => self.graph(ui, cx, &t, now, kind),
        });
        ui.allocate_rect(room, Sense::hover());
        if pages {
            self.pages(ui, &t, parts);
        }
    }

    // ---- Tabs and pages.

    /// How many tabs or pages there are. 0: all is shown at once.
    pub(crate) fn parts(&self) -> usize {
        let v = self.view();
        let Some(f) = &self.found else { return 0 };
        if matches!(self.kind_of_view(), ViewKind::Tree | ViewKind::Board | ViewKind::Lanes | ViewKind::Treemap | ViewKind::Pie | ViewKind::Nodes) {
            return 0;
        }
        let groups = f.groups().len();
        match self.split_into() {
            Some(_) if groups > 0 => groups,
            // Pages of so many things: only without groups, which are more useful parts.
            _ => v.page.filter(|p| *p > 0 && groups == 0 && !is_graph(&self.kind_of_view())).map_or(0, |p| f.total().div_ceil(p as usize)),
        }
    }

    pub(crate) fn part(&self) -> Part {
        let v = self.view();
        match self.parts() {
            0 => Part::All,
            n => {
                let k = self.tab.min(n - 1);
                match v.page.filter(|_| self.split_into().is_none() || self.found.as_ref().is_none_or(|f| f.groups().is_empty())) {
                    Some(p) => { let p = p as usize; Part::Rows(k * p, p.min(self.total().saturating_sub(k * p))) }
                    None => Part::Group(k),
                }
            }
        }
    }

    /// All things that are on this page or tab, up to a number.
    pub(crate) fn part_items(&self, most: usize) -> Vec<Item> {
        let Some(f) = &self.found else { return vec![] };
        let (a, n) = match self.part() {
            Part::All => (0, f.total()),
            Part::Group(n) => f.groups().get(n).map_or((0, 0), |g| (g.start, g.count)),
            Part::Rows(a, n) => (a, n),
        };
        f.rows(a..a + n.min(most))
    }

    fn part_names(&self) -> Vec<(String, usize)> {
        self.found.as_ref().map_or(vec![], |f| f.groups().iter().map(|g| (if g.title.is_empty() { "None".into() } else { g.title.clone() }, g.count)).collect())
    }

    fn tabs(&mut self, ui: &mut Ui) {
        let names = self.part_names();
        flow::strip(ui, "tabs", |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (i, (name, count)) in names.iter().enumerate() {
                if ui.add(Btn::new(name.as_str()).on(self.tab == i).badge(count.to_string()).tip(format!("{count} of them"))).clicked() {
                    self.turn_to(i);
                }
            }
        });
    }

    fn turn_to(&mut self, n: usize) {
        self.tab = n;
        self.cursor = None;
        self.reveal = false;
    }

    /// The row to turn the pages with.
    fn pages(&mut self, ui: &mut Ui, t: &Theme, n: usize) {
        let names = if self.split_into() == Some(Split::Pages) { self.part_names() } else { vec![] };
        let now = self.tab;
        let mut to = None;
        ui.add_space(4.0);
        flow::strip(ui, "pages", |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if ui.add_enabled(now > 0, Btn::new("").icon("chevron-left").tip("The page before this one")).clicked() {
                to = Some(now - 1);
            }
            // The first ones, the last ones, and those around this one.
            let around = ((ui.available_width() / 90.0) as usize).clamp(2, 6);
            let mut last = 0;
            for i in (0..n).filter(|i| *i == 0 || *i + 1 == n || i.abs_diff(now) <= around / 2) {
                if i > last + 1 {
                    ui.colored("…", t.c.muted);
                }
                last = i;
                let (text, tip) = match names.get(i) { Some((s, c)) => (s.clone(), format!("{c} of them")), None => ((i + 1).to_string(), format!("Page {}", i + 1)) };
                if ui.add(Btn::new(text).on(i == now).tip(tip)).clicked() {
                    to = Some(i);
                }
            }
            if ui.add_enabled(now + 1 < n, Btn::new("").icon("chevron-right").tip("The next page")).clicked() {
                to = Some(now + 1);
            }
        });
        if let Some(i) = to {
            self.turn_to(i);
        }
    }

    // ---- Where things are.

    /// How large pictures are, in points.
    pub fn size(&self) -> f32 {
        self.view().size.map_or(self.usual_size(), |s| s as f32)
    }

    /// The things of this page or tab, below the names of their groups.
    pub(crate) fn lay_out(&self, wide: f32, cell: Vec2, columns: usize, head: f32, fill: Fill) -> Lay {
        let groups = self.found.as_ref().map(|f| f.groups()).unwrap_or_default();
        let mut l = Lay { wide, ..Default::default() };
        let grid = |l: &mut Lay, start: usize, count: usize| {
            if count == 0 {
                return;
            }
            let (columns, rows) = match fill { Fill::Down(n) => (count.div_ceil(n.max(1)), n.clamp(1, count)), _ => (columns, count.div_ceil(columns)) };
            l.blocks.push(Block::Grid { y: l.high, start, count, columns, cell, fill });
            l.high += rows as f32 * cell.y;
            l.wide = l.wide.max(columns as f32 * cell.x);
        };
        fn go(e: &Explorer, l: &mut Lay, g: &[Group], at: &str, level: usize, head: f32, grid: &dyn Fn(&mut Lay, usize, usize)) {
            for g in g {
                let key = format!("{at}/{}", g.title);
                let open = !e.turned.contains(&key);
                l.blocks.push(Block::Head { y: l.high, high: head, level, title: g.title.clone(), value: g.value.clone(), count: g.count, key: key.clone(), open });
                l.high += head;
                if open {
                    if g.groups.is_empty() { grid(l, g.start, g.count) } else { go(e, l, &g.groups, &key, level + 1, head, grid) }
                    l.high += 4.0;
                }
            }
        }
        match self.part() {
            Part::Rows(a, n) => grid(&mut l, a, n),
            Part::Group(n) => {
                let g = &groups[n.min(groups.len() - 1)];
                if g.groups.is_empty() { grid(&mut l, g.start, g.count) } else { go(self, &mut l, &g.groups, "", 1, head, &grid) }
            }
            Part::All if groups.is_empty() => grid(&mut l, 0, self.total()),
            Part::All => go(self, &mut l, &groups, "", 0, head, &grid),
        }
        l
    }

    /// Draws what is in sight. How far it is scrolled sideways.
    pub(crate) fn scroll(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, same: &mut Same) -> f32 {
        let lay = std::mem::take(&mut self.lay);
        let (wide, high) = (lay.wide, lay.high);
        let mut area = ScrollArea::both().id_salt("results").auto_shrink(false);
        let reveal = std::mem::take(&mut self.reveal).then(|| self.cursor.and_then(|c| lay.rect(c))).flatten();
        if self.marquee.is_some() {
            area = area.scroll_source(egui::scroll_area::ScrollSource { drag: egui::containers::scroll_area::DragScroll::Never, ..Default::default() });
        }
        let menu = ui.scope_id();
        let out = area.show_viewport(ui, |ui, seen| {
            ui.set_min_size(vec2(wide, high + 40.0));
            let o = ui.min_rect().min;
            let all = Rect::from_min_size(o, vec2(wide.max(seen.width()), (high + 40.0).max(seen.height())));
            let bg = ui.interact(all, menu.with("ground"), Sense::click_and_drag());
            metalcore::fingers::held_first(&bg);
            self.drop_on(cx, &bg);
            if let Some(r) = reveal {
                ui.scroll_to_rect(r.translate(o.to_vec2()), None);
            }
            if same.keep.is_some() {
                same.keep = Some(o.x + seen.min.x);
            }
            for b in &lay.blocks {
                if let Block::Head { y, high, level, title, value, count, key, open } = b {
                    if y + high >= seen.min.y && *y <= seen.max.y {
                        let r = Rect::from_min_size(o + vec2(seen.min.x, *y), vec2(seen.width(), *high));
                        self.group_head(ui, cx, t, r, *level, title, value, *count, key, *open);
                    }
                    continue;
                }
                for (n, r) in b.within(seen, wide) {
                    if let Some(i) = self.row(n) {
                        self.one(ui, cx, t, now, same, r.translate(o.to_vec2()), n, &i);
                    }
                }
            }
            // An empty place: dragging from there selects what the frame touches.
            if bg.drag_started_by(egui::PointerButton::Primary) && let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                let keep = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                self.marquee = Some((p - o.to_vec2(), if keep { self.selected.clone() } else { Default::default() }));
            }
            if let (Some((a, before)), Some(p)) = (self.marquee.clone(), ui.input(|i| i.pointer.latest_pos())) {
                let r = Rect::from_two_pos(a, p - o.to_vec2());
                let mut now: std::collections::BTreeSet<String> = before;
                for b in &lay.blocks {
                    for (n, q) in b.within(r, wide).into_iter().take(3000) {
                        if q.shrink(2.0).intersects(r) && let Some(i) = self.row(n) {
                            now.insert(i.id);
                        }
                    }
                }
                if now != self.selected {
                    self.selected = now;
                    self.did.push(Did::Picked);
                }
                ui.painter().rect(r.translate(o.to_vec2()), 2.0, t.c.accent.gamma_multiply(0.12), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
                if !ui.input(|i| i.pointer.primary_down()) {
                    self.marquee = None;
                }
            }
            if bg.clicked() {
                self.selected.clear();
                self.did.push(Did::Picked);
            }
            self.ground_menu(&bg);
            self.wheel_sizes(ui);
        });
        self.lay = lay;
        out.state.clamped_offset().x
    }

    /// Alt and the wheel: larger and smaller.
    pub(crate) fn wheel_sizes(&mut self, ui: &Ui) {
        if ui.input(|i| i.modifiers.alt) && ui.rect_contains_pointer(ui.clip_rect()) {
            let w = ui.input_mut(|i| { let d = i.smooth_scroll_delta.y; i.smooth_scroll_delta = Vec2::ZERO; d });
            if w != 0.0 {
                let s = (self.size() * 1.002f32.powf(w * 1.5)).clamp(16.0, 400.0);
                self.view_mut().size = Some((s * 10.0).round() as f64 / 10.0);
                self.did.push(Did::Changed);
            }
        }
    }

    pub(crate) fn drop_on(&mut self, cx: &mut Cx, r: &Response) {
        if let Some(l) = cx.dropped(r, &["files", "items", "text", "box", "doo", "menu", "hotkey"]) {
            let own = l.kind == "items" && l.items.iter().any(|i| self.source.get(i).is_some());
            if !own {
                self.did.push(Did::Dropped(l, self.ask.tree, self.ask.at.clone()));
            }
        }
    }

    /// The color that a value has.
    pub(crate) fn hue_by(&self, k: &InfoKind, v: &Json) -> Option<f32> {
        match (&k.shown, v) {
            (_, Json::Null) => None,
            (_, Json::Array(a)) => a.first().and_then(|v| self.hue_by(k, v)),
            (Shown::Choice(l), v) => l.iter().find(|c| c.0 == plain(v)).map_or(Some(hue_of(&plain(v))), |c| c.3),
            (Shown::Stars, v) => v.as_f64().filter(|n| *n > 0.0).map(|n| 20.0 + (n as f32 - 1.0) * 25.0),
            (_, v) => Some(hue_of(&plain(v))).filter(|_| !plain(v).is_empty()),
        }
    }

    /// The name of a group, in the middle, with its arrow before it and its number after it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn group_head(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, r: Rect, level: usize, title: &str, value: &Json, count: usize, key: &str, open: bool) {
        let resp = ui.interact(r, ui.scope_id().with(("head", key)), Sense::click());
        let r = r.shrink2(vec2((level as f32 * 14.0).min(r.width() * 0.3), 1.0));
        let kind = self.group_info(level);
        let hue = kind.as_ref().and_then(|k| match &k.shown { Shown::Choice(l) => l.iter().find(|c| c.0 == plain(value)).and_then(|c| c.3), Shown::Tags => Some(hue_of(title)), _ => None });
        let fill = hue.map_or(t.c.raised, |h| mix(t.c.raised, t.hue(h), 0.22));
        ui.painter().rect_filled(r, t.round_small(), if resp.hovered() { mix(fill, t.c.text, 0.06) } else { fill });
        let stars = matches!(kind.as_ref().map(|k| &k.shown), Some(Shown::Stars)).then(|| value.as_f64().unwrap_or(0.0) as u32);
        let ink = if title.is_empty() { t.c.muted } else { t.c.text_strong };
        let name = line(ui, if title.is_empty() { "None" } else { title }, t.strong(), ink, (r.width() - 80.0).max(20.0));
        let number = line(ui, &count.to_string(), t.small(), t.c.muted, 60.0);
        let long = stars.map_or(name.size().x, |n| n.max(1) as f32 * 14.0);
        let mut x = (r.center().x - (18.0 + long + 8.0 + number.size().x) / 2.0).max(r.min.x + 3.0);
        icons::paint(ui.painter(), pos2(x + 7.0, r.center().y), if open { "chevron-down" } else { "chevron-right" }, t.size.text * 1.1, t.c.muted);
        x += 18.0;
        match stars {
            Some(n) => for i in 0..n.max(1) {
                metalcore::toggle::star(ui, pos2(x + 7.0 + i as f32 * 14.0, r.center().y), 6.2, if n == 0 { t.c.star_off } else { t.c.star });
            },
            None => { put(ui.painter(), r.with_min_x(x), name, ink); }
        }
        put(ui.painter(), r.with_min_x(x + long + 8.0), number, t.c.muted);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
        if resp.clicked() {
            // With Shift, all of the same level go along.
            if ui.input(|i| i.modifiers.shift) {
                self.turn_all(key, open);
            } else if !self.turned.remove(key) {
                self.turned.insert(key.into());
            }
        }
        // Things that are dropped on a group get its value.
        if let Some(k) = kind.filter(|k| k.edit) {
            if cx.over(&resp, &["items"]).is_some() {
                ui.painter().rect_stroke(r, t.round_small(), Stroke::new(2.0, t.c.accent), StrokeKind::Inside);
            }
            if let Some(l) = cx.dropped(&resp, &["items"]) {
                self.did.push(Did::Set(l.items, k.name, value.clone()));
            }
        }
    }

    /// Closes or opens all groups that are as deep as this one.
    fn turn_all(&mut self, key: &str, close: bool) {
        fn go(l: &[Group], at: &str, depth: usize, out: &mut Vec<String>) {
            for g in l {
                let k = format!("{at}/{}", g.title);
                if depth == 0 { out.push(k) } else { go(&g.groups, &k, depth - 1, out) }
            }
        }
        let groups = self.found.as_ref().map(|f| f.groups()).unwrap_or_default();
        let depth = key.matches('/').count().saturating_sub(1);
        let mut l = vec![];
        match self.part() { Part::Group(n) => go(&groups[n].groups, "", depth, &mut l), _ => go(&groups, "", depth, &mut l) }
        for k in l {
            if close { self.turned.insert(k); } else { self.turned.remove(&k); }
        }
    }

    pub(crate) fn group_info(&self, level: usize) -> Option<InfoKind> {
        let g = self.view().group.get(level).cloned().or((level == 0 && self.kind_of_view() == ViewKind::Board).then(|| "kind".into()))?;
        let name = g.trim_end_matches(" desc").split(" by ").next().unwrap_or("").to_string();
        self.source.infos(&self.kind()).into_iter().find(|k| k.name == name)
    }

    /// How wide the column of the names was made.
    pub(crate) fn title_width(&self) -> Option<f32> {
        self.seek.show.iter().find_map(|s| match s { Show::More(m) if m.info == "title" => m.width, _ => None }).map(|w| w as f32)
    }

    // ---- Views in which things fill the room.

    /// How wide the longest of the names is, up to a limit. The first ones stand for all.
    pub(crate) fn longest_name(&mut self, ui: &Ui, t: &Theme, most: f32) -> f32 {
        (0..self.total().min(200)).filter_map(|i| self.row(i)).map(|i| line(ui, &i.title, t.font(), t.c.text, most).size().x).fold(0.0, f32::max)
    }

    fn grid(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, style: Style) {
        let o = self.opts();
        let kind = self.kind_of_view();
        let shown = self.columns();
        let (beside, cols): (Vec<_>, Vec<_>) = shown.into_iter().partition(|c| c.0.place.is_some());
        // The bar to scroll with is on the last points of the room: the same is left free on the other side.
        let all = ui.available_width();
        let wide = all - 2.0 * EDGE;
        let s = self.size();
        let row = t.row();
        let mut same = Same {
            style, kind: kind.clone(), cols, beside, size: s,
            names: if style == Style::Icon { o.is("names", "below") } else { o.on("names") }, side: style == Style::Icon && o.is("names", "beside"), cut: o.is("picture", "cut"), icons: o.is("picture", "icon"),
            tint: o.info("color").and_then(|n| self.source.infos(&self.kind()).into_iter().find(|k| k.name == n)),
            infos: o.word("infos"),
            ..Default::default()
        };
        let head = row * 1.15;
        let infos = same.cols.len().min(if s > 90.0 { 4 } else { 3 });
        let mut fill = Fill::Middle;
        let (least, columns) = match style {
            Style::Icon if same.side => {
                // Two lines are half as wide, but a short name isn't broken.
                let (w, two) = (self.longest_name(ui, t, 340.0), s >= t.size.text * 2.6);
                let w = if two { (w * 0.6).max(w.min(t.size.text * 9.0)) } else { w };
                (vec2((s + w.clamp(60.0, 230.0) + 26.0).min(wide), (s + 10.0).max(row)), None)
            }
            Style::Icon => (vec2(s * 1.25 + if same.names { 34.0 } else { 8.0 }, s + if same.names { t.size.small * 2.7 + 14.0 } else { 12.0 }), None),
            Style::Tile => (vec2(s * 1.4 + 170.0, (s + 12.0).max(row * 1.9)), None),
            Style::Card => (vec2(s * 1.75 + 24.0, s * 1.05 + row + infos as f32 * t.size.small * 1.55 + 14.0), Some(o.num("columns") as usize).filter(|n| *n > 0 && kind == ViewKind::Bricks)),
            _ => {
                let high = (s * 1.15).max(row);
                match o.word("columns").as_str() {
                    "one" => (vec2(all, high), Some(1)),
                    way => {
                        let w = (self.longest_name(ui, t, 340.0) + s.min(high) + 26.0).clamp(130.0, 400.0).min(wide);
                        fill = if way == "down" { Fill::Down((((ui.available_height() - 14.0) / high).floor() as usize).max(1)) } else { Fill::Even };
                        (vec2(w, high), None)
                    }
                }
            }
        };
        let columns = columns.unwrap_or(((wide / least.x).floor() as usize).max(1));
        // There is only room for one card: what is on it stands beside its picture.
        if style == Style::Card && kind == ViewKind::Cards && columns == 1 && wide < 260.0 {
            same.style = Style::Tile;
            same.size = s.min(wide * 0.36);
            let lines = same.cols.len().min(4) as f32;
            self.lay = self.lay_out(all, vec2(wide, (same.size + 12.0).max(row + lines * t.size.small * 1.5 + 6.0)), 1, head, Fill::Even);
            self.scroll(ui, cx, t, now, &mut same);
            return;
        }
        let cell = match style {
            Style::List | Style::Row if fill == Fill::Middle => least,
            Style::List | Style::Row if matches!(fill, Fill::Down(_)) => least,
            _ => vec2((wide / columns as f32).min(least.x * if kind == ViewKind::Bricks { 4.0 } else { 1.5 }), least.y),
        };
        self.lay = if kind == ViewKind::Bricks && self.view().rows {
            same.style = Style::Brick;
            self.bricks_in_rows(ui, all, &same, head)
        } else if kind == ViewKind::Bricks {
            self.bricks(ui, t, all, cell.x, columns, &same, head, now)
        } else {
            self.lay_out(all, cell, columns, head, fill)
        };
        self.scroll(ui, cx, t, now, &mut same);
    }

    /// Goes through the groups, and puts the things of each one where `f` says. It gives their places, and how high all are.
    pub(crate) fn places(&mut self, wide: f32, head: f32, mut f: impl FnMut(&mut Explorer, usize, usize) -> (Vec<Rect>, f32)) -> Lay {
        let l = self.lay_out(wide, vec2(10.0, 10.0), 1, head, Fill::Even);
        let mut out = Lay { wide, ..Default::default() };
        for b in l.blocks {
            match b {
                Block::Head { high, level, title, value, count, key, open, .. } => {
                    out.blocks.push(Block::Head { y: out.high, high, level, title, value, count, key, open });
                    out.high += high;
                }
                Block::Grid { start, count, .. } => {
                    let (rects, high) = f(self, start, count.min(2000));
                    out.blocks.push(Block::Free { y: out.high, start, rects });
                    out.high += high + 4.0;
                }
                b => out.blocks.push(b),
            }
        }
        out
    }

    /// Cards that are as high as what is on them, in columns.
    #[allow(clippy::too_many_arguments)]
    fn bricks(&mut self, ui: &Ui, t: &Theme, wide: f32, w: f32, columns: usize, same: &Same, head: f32, now: &Now) -> Lay {
        self.places(wide, head, |e, start, count| {
            // With less of them than columns, those that are there are in the middle.
            let columns = columns.min(count).max(1);
            let from = ((wide - columns as f32 * w) / 2.0).max(0.0).floor();
            let mut ends = vec![0.0f32; columns];
            let mut rects = vec![];
            for i in start..start + count {
                let Some(item) = e.row(i) else { break };
                let h = e.card_high(ui, t, w, &item, &same.cols, now);
                let c = (0..columns).min_by(|a, b| ends[*a].total_cmp(&ends[*b])).unwrap();
                rects.push(Rect::from_min_size(pos2(from + c as f32 * w, ends[c]), vec2(w, h)));
                ends[c] += h;
            }
            (rects, ends.into_iter().fold(0.0, f32::max))
        })
    }

    /// Pictures of the same height, each as wide as it is. Every row is as wide as the room: its height gives way for that.
    fn bricks_in_rows(&mut self, ui: &Ui, wide: f32, same: &Same, head: f32) -> Lay {
        const GAP: f32 = 6.0;
        let beside = if same.infos == "beside" { (same.size * 1.1).clamp(110.0, 220.0) } else { 0.0 };
        let all = wide;
        let wide = all - 2.0 * EDGE;
        self.places(all, head, |e, start, count| {
            let shape = |e: &Explorer, i: usize| e.rows.get(&(i / PAGE)).and_then(|l| l.get(i % PAGE)).map_or(1.0, |i| i.picture.as_ref().map_or(0.8, |p| e.pictures.borrow_mut().shape(ui.ctx(), p).unwrap_or(1.33)).clamp(0.3, 4.0));
            let mut rects = vec![];
            let (mut y, mut from) = (0.0, start);
            while from < start + count {
                let mut l: Vec<f32> = vec![];
                let mut sum = 0.0;
                while from + l.len() < start + count {
                    e.row(from + l.len());
                    let w = shape(e, from + l.len()) * same.size + beside + GAP;
                    if sum + w > wide && !l.is_empty() {
                        break;
                    }
                    sum += w;
                    l.push(w - beside - GAP);
                }
                let last = from + l.len() >= start + count;
                let fixed = l.len() as f32 * (beside + GAP);
                let k = ((wide - fixed) / l.iter().sum::<f32>().max(1.0)).clamp(0.4, if last { 1.0 } else { 1.6 });
                let high = same.size * k + GAP;
                let row: f32 = l.iter().map(|w| w * k + beside + GAP).sum();
                let mut x = ((all - row) / 2.0).max(0.0).floor();
                for w in &l {
                    let w = w * k + beside + GAP;
                    rects.push(Rect::from_min_size(pos2(x, y), vec2(w, high)));
                    x += w;
                }
                y += high;
                from += l.len().max(1);
            }
            (rects, y)
        })
    }

    fn picture_high(&self, ui: &Ui, i: &Item, w: f32) -> f32 {
        let Some(p) = &i.picture else { return 0.0 };
        self.pictures.borrow_mut().shape(ui.ctx(), p).map_or(w * 0.6, |s| (w / s.max(0.05)).min(w * 1.8))
    }

    fn card_high(&self, ui: &Ui, t: &Theme, w: f32, i: &Item, cols: &[(InfoKind, f32)], now: &Now) -> f32 {
        let inner = w - 22.0;
        let about = i.text("about");
        let words = if about.is_empty() { 0.0 } else { ui.painter().layout(about.chars().take(240).collect(), t.small(), t.c.text_2, inner).size().y + 5.0 };
        let _ = now;
        self.picture_high(ui, i, w - 8.0) + t.row() + words + cols.iter().filter(|(k, _)| k.name != "about" && !i.get(&k.name).is_null()).count() as f32 * t.size.small * 1.6 + 16.0
    }

    // ---- One thing.

    /// The color of the icon of a thing.
    fn tone(&self, t: &Theme, i: &Item) -> Color32 {
        let c = i.hue.map_or(if i.folder { t.c.folder } else { t.c.text_2 }, |h| t.hue(h));
        if i.dim { mix(c, t.c.panel, 0.55) } else { c }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn one(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, s: &Same, r: Rect, n: usize, i: &Item) {
        let style = s.style;
        let row = matches!(style, Style::Row | Style::List);
        let q = if row { r.shrink2(vec2(0.0, 0.5)) } else { r.shrink(3.0) };
        let resp = ui.interact(q, Id::unique(("item", ui.scope_id(), &i.id, n)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        let places = if style == Style::Row { self.cells(s, r) } else { vec![] };
        self.behave(ui, cx, &resp, n, i, &places, Some(q));
        let on = self.selected.contains(&i.id);
        let over = resp.contains_pointer() && self.marquee.is_none();
        let round = if row { t.round_small() } else { t.round() };
        let tint = s.tint.as_ref().and_then(|k| self.hue_by(k, &i.get(&k.name))).map(|h| t.hue(h));
        let p = ui.painter();
        match style {
            Style::Card | Style::Brick => {
                let fill = tint.map_or(t.c.raised, |c| mix(t.c.raised, c, 0.24));
                p.rect(q, round, if over { mix(fill, t.c.text, 0.05) } else { fill }, Stroke::new(1.0, tint.map_or(if over { t.c.border_strong } else { t.c.border }, |c| mix(t.c.border, c, 0.6))), StrokeKind::Inside);
            }
            Style::Tile if tint.is_some() || over => { p.rect_filled(q, round, tint.map_or(t.c.row_hover, |c| mix(t.c.main, c, if over { 0.32 } else { 0.22 }))); }
            _ if over => { p.rect_filled(q, round, t.c.row_hover); }
            Style::Row if n % 2 == 1 && !s.lines.0 => { p.rect_filled(q, round, t.c.text.gamma_multiply(0.018)); }
            _ => {}
        }
        let rule = Stroke::new(1.0, mix(t.c.main, t.c.border, 0.7));
        if s.lines.0 && row {
            p.hline(r.x_range(), r.max.y - 0.5, rule);
        }
        if on {
            p.rect(q, round, t.c.accent.gamma_multiply(0.22), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
        }
        let ink = if i.dim { t.c.faint } else { t.c.text };
        let ic = self.tone(t, i);
        let mut cut = false;
        match style {
            Style::Row => {
                let left = s.keep.map_or(r.min.x, |k| k.max(r.min.x));
                let name = Rect::from_min_max(pos2(left + 5.0, r.min.y), pos2(left + s.title - 6.0, r.max.y));
                let clip = ui.clip_rect();
                let still = left + s.title + s.cols.iter().take(s.still).map(|c| c.1).sum::<f32>();
                for (n, ((k, _), c)) in s.cols.iter().zip(&places).enumerate() {
                    // What scrolls goes on below the columns that stay.
                    ui.set_clip_rect(if n >= s.still && left > r.min.x { clip.intersect(Rect::everything_right_of(still)) } else { clip });
                    if s.lines.1 {
                        ui.painter().vline(c.1.min.x - 0.5, r.y_range(), rule);
                    }
                    let c = c.1.shrink2(vec2(6.0, 0.0));
                    if c.max.x > ui.clip_rect().min.x && c.min.x < ui.clip_rect().max.x {
                        if s.wrap && matches!(k.shown, Shown::Text | Shown::Code) {
                            self.info_whole(ui, t, c, k, i, now);
                        } else {
                            self.info(ui, t, c, k, i, over, now, true);
                        }
                    }
                }
                ui.set_clip_rect(clip);
                cut = self.name_line(ui, t, now, name, i, &s.beside, over, ViewKind::Table);
            }
            Style::List => {
                // Infos stand in columns at the right as long as there is room, each in the middle of its column.
                let mut x = r.max.x - 6.0;
                for (k, w) in s.cols.iter().filter(|(k, _)| k.name != "about").rev() {
                    if x - w < r.min.x + r.width() * 0.4 {
                        break;
                    }
                    self.info(ui, t, Rect::from_min_max(pos2(x - w + 6.0, r.min.y), pos2(x - 6.0, r.max.y)), k, i, over, now, true);
                    x -= w;
                }
                cut = self.name_line(ui, t, now, Rect::from_min_max(pos2(r.min.x + 5.0, r.min.y), pos2(x, r.max.y)), i, &s.beside, over, ViewKind::List);
            }
            Style::Icon if s.side => {
                let size = s.size.min(q.height() - 2.0);
                let at = Rect::from_center_size(pos2(q.min.x + 4.0 + size / 2.0, q.center().y), vec2(size, size));
                if s.icons { icons::paint(ui.painter(), at.center(), icon_of(i), size * 0.72, ic); } else { self.picture(ui, at, i, ic, size * 0.72); }
                let name = Rect::from_min_max(pos2(at.max.x + 6.0, q.min.y), q.max - vec2(4.0, 0.0));
                if !self.editing(ui, t, name, i, "title") {
                    let (g, short) = if name.height() >= t.size.text * 2.6 { two_lines(ui, &i.title, t.font(), ink, name.width(), false) } else { let g = line(ui, &i.title, t.font(), ink, name.width()); let e = g.elided; (g, e) };
                    cut = short;
                    ui.painter().galley(pos2(name.min.x, name.center().y - g.size().y / 2.0), g, ink);
                }
            }
            Style::Icon => {
                let size = s.size;
                let at = Rect::from_center_size(pos2(q.center().x, if s.names { q.min.y + 6.0 + size / 2.0 } else { q.center().y }), vec2(size, size));
                if s.icons { icons::paint(ui.painter(), at.center(), icon_of(i), size * 0.72, ic); } else { self.picture(ui, at, i, ic, size * 0.72); }
                let name = Rect::from_min_max(pos2(q.min.x + 3.0, q.min.y + size + 9.0), q.max - vec2(3.0, 1.0));
                if s.names && !self.editing(ui, t, Rect::from_min_size(name.min, vec2(name.width(), t.row())), i, "title") {
                    let (g, short) = two_lines(ui, &i.title, t.small(), ink, name.width(), true);
                    cut = short;
                    ui.painter().galley(pos2(name.center().x, name.min.y), g, ink);
                }
                cut |= !s.names;
            }
            Style::Tile => {
                let size = s.size.min(q.height() - 6.0);
                self.picture_in(ui, Rect::from_center_size(pos2(q.min.x + 5.0 + size / 2.0, q.center().y), vec2(size, size)), i, ic, size * 0.7, s.cut);
                let x = q.min.x + size + 12.0;
                let h = t.size.text * 1.35;
                let one = t.size.small * 1.5;
                let lines: Vec<&InfoKind> = s.cols.iter().map(|c| &c.0).filter(|k| !i.get(&k.name).is_null()).take(((q.height() - h - 4.0) / one).max(1.0) as usize).collect();
                let y = q.center().y - (h + lines.len() as f32 * one) / 2.0;
                cut = self.name_line(ui, t, now, Rect::from_min_size(pos2(x, y), vec2(q.max.x - x - 5.0, h)), i, &s.beside, over, ViewKind::Tiles);
                for (n, k) in lines.into_iter().enumerate() {
                    self.info_line(ui, t, Rect::from_min_size(pos2(x, y + h + n as f32 * one), vec2(q.max.x - x - 5.0, one)), k, i, over, now, s.names, false);
                }
            }
            Style::Card => cut = self.card(ui, t, now, s, q, i, over),
            Style::Brick => {
                let r = q.shrink(1.0);
                let words = s.infos == "beside";
                let wide = if words { (r.width() - (s.size * 1.1).clamp(110.0, 220.0)).max(20.0) } else { r.width() };
                let at = Rect::from_min_size(r.min, vec2(wide, r.height()));
                self.picture_in(ui, at, i, ic, (r.height() * 0.5).min(64.0), true);
                let strip = |h: f32| Rect::from_min_max(pos2(r.min.x, r.max.y - h), r.max);
                if words {
                    let r = Rect::from_min_max(pos2(at.max.x + 6.0, r.min.y + 3.0), r.max - vec2(4.0, 2.0));
                    self.stack(ui, t, now, s, r, i, over, false);
                } else if s.infos == "over" && over || i.picture.is_none() {
                    let lines = s.cols.iter().filter(|c| s.infos == "over" && !i.get(&c.0.name).is_null()).count() as f32;
                    let q = strip((t.row() + lines * t.size.small * 1.5 + 4.0).min(r.height()));
                    ui.painter().rect_filled(q, t.round(), t.c.panel.gamma_multiply(0.86));
                    self.stack(ui, t, now, s, q.shrink2(vec2(6.0, 1.0)), i, over, true);
                }
                cut = !words;
            }
        }
        if cut {
            resp.tip(&i.title);
        }
    }

    /// The name of a thing and its infos below each other, as many as there is room for.
    #[allow(clippy::too_many_arguments)]
    fn stack(&mut self, ui: &mut Ui, t: &Theme, now: &Now, s: &Same, r: Rect, i: &Item, over: bool, mid: bool) {
        let name = Rect::from_min_size(r.min, vec2(r.width(), t.row() * 0.9));
        if !self.editing(ui, t, name, i, "title") {
            text(ui, name, &i.title, t.strong(), if i.dim { t.c.faint } else { t.c.text_strong }, mid);
        }
        let mut y = name.max.y;
        let one = t.size.small * 1.5;
        for k in s.cols.iter().map(|c| &c.0).filter(|k| k.name != "about" && !i.get(&k.name).is_null() && s.infos != "none") {
            if y + one > r.max.y + 2.0 {
                break;
            }
            self.info_line(ui, t, Rect::from_min_size(pos2(r.min.x, y), vec2(r.width(), one)), k, i, over, now, s.names, mid);
            y += one;
        }
    }

    /// A picture above a name and infos, all of which are in the middle. Only a longer text begins at the left.
    #[allow(clippy::too_many_arguments)]
    fn card(&mut self, ui: &mut Ui, t: &Theme, now: &Now, s: &Same, q: Rect, i: &Item, over: bool) -> bool {
        let free = s.kind == ViewKind::Bricks;
        let ink = if i.dim { t.c.faint } else { t.c.text };
        let ic = self.tone(t, i);
        let high = if free { self.picture_high(ui, i, q.width() - 2.0) } else if s.kind == ViewKind::Board { 0.0 } else { s.size * 1.05 };
        if high > 0.0 {
            let at = Rect::from_min_size(q.min + vec2(1.0, 1.0), vec2(q.width() - 2.0, high));
            let top = egui::CornerRadius { sw: 0, se: 0, ..t.round() };
            ui.painter().rect_filled(at, top, mix(t.c.inset, i.hue.map_or(t.c.raised, |h| t.hue(h)), 0.18));
            self.picture_in(ui, if s.cut { at } else { at.shrink(3.0) }, i, ic, (high * 0.5).min(64.0), s.cut);
        }
        let mut y = q.min.y + high + 4.0;
        let name = Rect::from_min_size(pos2(q.min.x + 7.0, y), vec2(q.width() - 14.0, t.row() * 0.85));
        let mut cut = false;
        if !self.editing(ui, t, name, i, "title") {
            // Without a picture, the icon stands before the name.
            let icon = if high == 0.0 && !i.icon.is_empty() { 19.0 } else { 0.0 };
            let g = line(ui, &i.title, t.strong(), ink, name.width() - icon);
            cut = g.elided;
            let x = (name.center().x - (g.size().x + icon) / 2.0).max(name.min.x);
            if icon > 0.0 {
                icons::paint(ui.painter(), pos2(x + 7.0, name.center().y), &i.icon, t.size.text * 1.15, ic);
            }
            put(ui.painter(), name.with_min_x(x + icon), g, ink);
        }
        y = name.max.y + 1.0;
        if free && !i.text("about").is_empty() {
            let g = ui.painter().layout(i.text("about").chars().take(240).collect(), t.small(), t.c.text_2, q.width() - 16.0);
            let h = g.size().y;
            ui.painter().galley(pos2(q.min.x + 8.0, y), g, t.c.text_2);
            y += h + 5.0;
        }
        for (k, _) in s.cols.iter().chain(&s.beside).filter(|(k, _)| !i.get(&k.name).is_null() && !(free && k.name == "about")) {
            let line = Rect::from_min_size(pos2(q.min.x + 7.0, y), vec2(q.width() - 14.0, t.size.small * 1.5));
            if line.max.y > q.max.y + 1.0 {
                break;
            }
            self.info_line(ui, t, line, k, i, over, now, s.names, true);
            y += t.size.small * 1.55;
        }
        cut
    }

    /// Where the columns of a row are.
    pub(crate) fn cells(&self, s: &Same, r: Rect) -> Vec<(InfoKind, Rect)> {
        let mut x = r.min.x + s.title;
        let gone = s.keep.map_or(0.0, |k| (k - r.min.x).max(0.0));
        s.cols.iter().enumerate().map(|(n, (k, w))| {
            let c = Rect::from_min_size(pos2(if n < s.still { x + gone } else { x }, r.min.y), vec2(*w, r.height()));
            x += w;
            (k.clone(), c)
        }).collect()
    }

    /// The icon or the picture of a thing, its name, and the infos that stand beside it. Whether the name was cut.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn name_line(&mut self, ui: &mut Ui, t: &Theme, now: &Now, r: Rect, i: &Item, beside: &[(InfoKind, f32)], over: bool, view: ViewKind) -> bool {
        let ink = if i.dim { t.c.faint } else { t.c.text };
        let c = self.tone(t, i);
        let low: Vec<&InfoKind> = beside.iter().map(|b| &b.0).filter(|k| k.place == Some(Place::Bar) && !i.get(&k.name).is_null()).collect();
        let bar = t.size.small * 1.55;
        let mut line_at = r;
        if beside.iter().any(|b| b.0.place == Some(Place::Bar)) && r.height() > bar + t.size.text {
            line_at.max.y -= bar;
        }
        let mut from = r.min.x;
        // Tiles have their picture elsewhere.
        if view != ViewKind::Tiles {
            let s = (line_at.height() - 5.0).min(self.size()).max(12.0);
            self.picture(ui, Rect::from_center_size(pos2(r.min.x + s / 2.0, line_at.center().y), vec2(s, s)), i, c, s * 0.78);
            from += s + 6.0;
        }
        // Those at the right edge are there as long as the name keeps some room.
        let mut to = line_at.max.x;
        for k in beside.iter().map(|b| &b.0).filter(|k| k.place == Some(Place::Edge) && !i.get(&k.name).is_null()) {
            let w = self.wide_of(ui, t, k, i, now, 160.0);
            if to - w < from + (line_at.max.x - from) * 0.35 {
                break;
            }
            self.info(ui, t, Rect::from_min_max(pos2(to - w, line_at.min.y), pos2(to, line_at.max.y)), k, i, over, now, false);
            to -= w + 8.0;
        }
        let name = Rect::from_min_max(pos2(from, line_at.min.y), pos2(to, line_at.max.y));
        let mut cut = false;
        if !self.editing(ui, t, name, i, "title") {
            let g = line(ui, &i.title, t.font(), ink, name.width());
            cut = g.elided;
            let mut x = name.min.x + g.size().x;
            put(ui.painter(), name, g, ink);
            for k in beside.iter().map(|b| &b.0).filter(|k| k.place == Some(Place::Beside) && !i.get(&k.name).is_null()) {
                let w = self.wide_of(ui, t, k, i, now, 160.0);
                if x + 14.0 + w > name.max.x {
                    break;
                }
                ui.painter().vline(x + 7.0, name.center().y - 5.0..=name.center().y + 5.0, Stroke::new(1.0, t.c.border_strong));
                self.info(ui, t, Rect::from_min_size(pos2(x + 14.0, name.min.y), vec2(w, name.height())), k, i, over, now, false);
                x += w + 14.0;
            }
            if view == ViewKind::List {
                text(ui, name.with_min_x(x + 10.0), i.text("about"), t.small(), t.c.muted, false);
            }
        }
        if line_at.max.y < r.max.y {
            let mut x = from;
            for k in low {
                let w = self.wide_of(ui, t, k, i, now, 200.0).min(r.max.x - x);
                if w < 12.0 {
                    break;
                }
                self.info(ui, t, Rect::from_min_size(pos2(x, line_at.max.y - 1.0), vec2(w, bar)), k, i, over, now, false);
                x += w + 10.0;
            }
        }
        cut
    }

    /// What the mouse does with a thing, whatever it looks like. `cells`: where its infos are, for those that are written there.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn behave(&mut self, ui: &Ui, cx: &mut Cx, resp: &Response, n: usize, i: &Item, cells: &[(InfoKind, Rect)], place: Option<Rect>) {
        let _ = place;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, self.selected.contains(&i.id), &i.title));
        if resp.contains_pointer() {
            self.over = Some(i.clone());
        }
        let m = ui.input(|i| i.modifiers);
        if resp.clicked() {
            self.click(n, i, m.command, m.shift);
            if self.mini.as_ref().is_some_and(|x| x.goes) && !m.command && !m.shift {
                self.did.push(Did::Open(i.clone(), How::Here));
            }
        }
        if resp.secondary_clicked() && !self.selected.contains(&i.id) {
            self.click(n, i, false, false);
        }
        if resp.middle_clicked() {
            self.did.push(Did::Open(i.clone(), if m.command { How::Beside } else { How::Behind }));
        }
        if resp.double_clicked() {
            // On an info that can be written, it is written.
            let on = resp.interact_pointer_pos().and_then(|p| cells.iter().find(|c| c.1.contains(p))).map(|c| &c.0).filter(|k| k.edit && matches!(k.shown, Shown::Text | Shown::Code | Shown::Number(_) | Shown::Tags | Shown::Time | Shown::Duration));
            match on {
                Some(k) => self.edit = Some(Edit { id: i.id.clone(), text: written(i, &k.name), info: k.name.clone(), fresh: true, also: vec![] }),
                None => self.did.push(Did::Open(i.clone(), if m.command { How::Tab } else { How::Best })),
            }
        }
        let (chosen, id) = (self.selected.contains(&i.id), i.id.clone());
        let items: Vec<String> = if chosen { self.selected.iter().cloned().collect() } else { vec![id] };
        let more = items.len();
        cx.drag(resp, || Load { kind: "items".into(), icon: i.icon.clone(), text: if more > 1 { format!("{more} things") } else { i.title.clone() }, items, with: json!({ "kind": i.kind, "at": i.at }) });
        self.item_menu(resp, i);
    }

    /// The picture or the icon of a thing.
    pub(crate) fn picture(&mut self, ui: &Ui, r: Rect, i: &Item, c: Color32, icon: f32) {
        self.picture_in(ui, r, i, c, icon, false);
    }

    /// `cut`: it fills its place, even if not all of it is seen then.
    pub(crate) fn picture_in(&mut self, ui: &Ui, r: Rect, i: &Item, c: Color32, icon: f32, cut: bool) {
        if let Some(p) = &i.picture && r.width() > 12.0 && let Some(tx) = self.pictures.borrow_mut().get(ui.ctx(), p, r.width().max(r.height())) {
            let s = tx.size_vec2();
            let (a, b) = (r.width() / s.x, r.height() / s.y);
            let ink = if i.dim { Color32::from_white_alpha(110) } else { Color32::WHITE };
            let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            if cut {
                let k = a.max(b);
                ui.painter().image(tx.id(), r, Rect::from_center_size(all.center(), vec2(r.width() / (s.x * k), r.height() / (s.y * k))), ink);
            } else {
                ui.painter().image(tx.id(), Rect::from_center_size(r.center(), s * a.min(b)), all, ink);
            }
            return;
        }
        icons::paint(ui.painter(), r.center(), icon_of(i), icon, c);
    }

    /// A field in the place of an info, while it is being written.
    pub(crate) fn editing(&mut self, ui: &mut Ui, t: &Theme, r: Rect, i: &Item, info: &str) -> bool {
        if self.edit.as_ref().is_none_or(|e| e.id != i.id || e.info != info) {
            return false;
        }
        let mut e = self.edit.take().unwrap();
        let r = Rect::from_center_size(r.center(), vec2(r.width().max(60.0), t.row()));
        let id = Id::unique(("explorer-edit", &e.id, &e.info));
        let typed = ui.scope_builder(UiBuilder::new().max_rect(r), |ui| Field::new(&mut e.text).id(id).wide(r.width()).focus(e.fresh).show(ui)).inner;
        if typed.has_focus() && std::mem::take(&mut e.fresh) && info == "title" {
            // What is typed takes the place of the name, but not of a file's ending.
            let end = e.text.rsplit_once('.').filter(|(a, b)| !i.folder && !a.is_empty() && (1..=5).contains(&b.len()) && b.chars().all(|c| c.is_ascii_alphanumeric()));
            metalcore::widgets::number::select_all(ui, id, end.map_or(&*e.text, |x| x.0).chars().count());
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return true;
        }
        if typed.done && !e.fresh {
            self.write(e);
            return true;
        }
        self.edit = Some(e);
        true
    }

    /// What was typed becomes the value of an info.
    fn write(&mut self, e: Edit) {
        let of = self.source.get(&e.id).map_or(self.ask.kind.clone(), |i| i.kind);
        let kind = self.source.infos(&of).into_iter().find(|k| k.name == e.info);
        let text = e.text.trim();
        if e.info == "title" && text.is_empty() {
            return;
        }
        let v = kind.map_or(json!(text), |k| read_as(&k, text));
        self.did.push(Did::Set(if e.also.is_empty() { vec![e.id] } else { e.also }, e.info, v));
    }

    /// How wide an info has to be to be seen whole, up to a limit.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn wide_of(&self, ui: &Ui, t: &Theme, k: &InfoKind, i: &Item, now: &Now, most: f32) -> f32 {
        let v = i.get(&k.name);
        let word = |s: &str, font: FontId| line(ui, s, font, t.c.text, most).size().x;
        let w = match (&k.look, &k.shown) {
            (Some(InfoLook::Text), _) => word(&self.said(k, &v, now), self.font_of(t, k)) + 1.0,
            (Some(InfoLook::Bars | InfoLook::Heat | InfoLook::Progress), _) => most,
            (Some(InfoLook::Stars), _) => 74.0,
            (Some(InfoLook::Picture), _) => 24.0,
            (Some(InfoLook::Dot), _) => word(&k.say(&v, now), t.small()) + 16.0,
            (Some(InfoLook::Icon), Shown::Choice(all)) if !v.is_null() && match &v { Json::Array(a) => a.clone(), v => vec![v.clone()] }.iter().all(|v| all.iter().any(|c| c.0 == plain(v) && !c.2.is_empty())) => {
                v.as_array().map_or(1, |a| a.len()) as f32 * (t.size.text * 1.2 + 4.0) - 4.0
            }
            (_, Shown::Stars) => 74.0,
            (_, Shown::Progress) => 70.0,
            (_, Shown::Flag) => 22.0,
            (_, Shown::Color) => 24.0 + word(v.as_str().unwrap_or(""), t.small()),
            (_, Shown::Keys) => i.text(&k.name).split(" or ").map(|s| s.split('+').map(|s| line(ui, s, t.small(), t.c.text, 90.0).size().x + 11.5).sum::<f32>()).sum::<f32>() + 2.0 + 6.0 * i.text(&k.name).matches(" or ").count() as f32,
            (_, Shown::Tags) => i.list(&k.name).iter().map(|s| word(s, t.small()) + 13.0).sum::<f32>() - 3.0,
            (_, Shown::Choice(all)) => match &v { Json::Array(a) => a.clone(), Json::Null => vec![], j => vec![j.clone()] }.iter().map(|v| {
                let c = all.iter().find(|c| c.0 == plain(v));
                word(c.map_or(&plain(v), |c| &c.1), t.small()) + 13.0 + c.filter(|c| !c.2.is_empty()).map_or(0.0, |_| t.size.small * 1.35)
            }).sum::<f32>() - 3.0,
            _ if k.name == "folder" => path_line(ui, v.as_str().unwrap_or(""), self.longest(k), self.font_of(t, k), t.c.text, most).size().x + 1.0,
            _ => word(&self.said(k, &v, now), self.font_of(t, k)) + 1.0,
        };
        w.clamp(0.0, most)
    }

    fn font_of(&self, t: &Theme, k: &InfoKind) -> FontId {
        if matches!(k.shown, Shown::Code) { t.mono() } else if self.kind_of_view() == ViewKind::Table { t.font() } else { t.small() }
    }

    /// A value as a text on one line, not longer than it may be.
    fn said(&self, k: &InfoKind, v: &Json, now: &Now) -> String {
        no_longer(k.say(v, now).replace('\n', " "), self.longest(k))
    }

    /// So many characters of an info are shown at most.
    fn longest(&self, k: &InfoKind) -> Option<u32> {
        k.longest.or(self.view().longest)
    }

    /// An info with its name or its icon before it. All of it is in the middle, or begins at the left.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn info_line(&mut self, ui: &mut Ui, t: &Theme, r: Rect, k: &InfoKind, i: &Item, over: bool, now: &Now, names: bool, mid: bool) {
        let words = matches!(k.shown, Shown::Text | Shown::Code | Shown::Number(_) | Shown::Size | Shown::Duration | Shown::Time) && k.look.is_none();
        let g = names.then(|| line(ui, &format!("{}:", k.title), t.small(), t.c.muted, r.width() * 0.5));
        let size = t.size.small * 1.05;
        let before = g.as_ref().map_or(if words && !k.icon.is_empty() { size + 4.0 } else { 0.0 }, |g| g.size().x + 5.0);
        let w = self.wide_of(ui, t, k, i, now, (r.width() - before).max(4.0));
        let x = if mid { (r.center().x - (before + w) / 2.0).max(r.min.x) } else { r.min.x };
        match g {
            Some(g) => { put(ui.painter(), r.with_min_x(x), g, t.c.muted); }
            None if before > 0.0 => icons::paint(ui.painter(), pos2(x + size / 2.0, r.center().y), &k.icon, size, t.c.muted),
            None => {}
        }
        self.info(ui, t, Rect::from_min_max(pos2(x + before, r.min.y), pos2((x + before + w + 1.0).min(r.max.x), r.max.y)), k, i, over, now, false);
    }

    /// A text that goes on in the next lines.
    fn info_whole(&mut self, ui: &mut Ui, t: &Theme, r: Rect, k: &InfoKind, i: &Item, now: &Now) {
        if self.editing(ui, t, r, i, &k.name) {
            return;
        }
        let ink = if i.dim { t.c.faint } else { t.c.text_2 };
        let mut job = egui::text::LayoutJob::single_section(no_longer(k.say(&i.get(&k.name), now), self.longest(k)), egui::TextFormat::simple(self.font_of(t, k), ink));
        job.halign = egui::Align::Center;
        job.wrap = egui::text::TextWrapping { max_width: r.width(), max_rows: 8, ..Default::default() };
        let g = ui.painter().layout_job(job);
        ui.painter().galley(pos2(r.center().x, r.center().y - g.size().y / 2.0), g, ink);
    }

    /// The lowest and the highest value of an info in the results.
    pub(crate) fn range(&mut self, name: &str) -> (f64, f64) {
        if let Some(r) = self.ranges.get(name) {
            return *r;
        }
        let r = self.all(5000).iter().filter_map(|i| i.number(name)).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        self.ranges.insert(name.into(), r);
        r
    }

    /// An info in its place. `mid`: in the middle of it, as in columns.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn info(&mut self, ui: &mut Ui, t: &Theme, r: Rect, k: &InfoKind, i: &Item, over: bool, now: &Now, mid: bool) {
        if self.editing(ui, t, r, i, &k.name) {
            return;
        }
        let v = i.get(&k.name);
        let whole = r;
        let r = if mid {
            let w = self.wide_of(ui, t, k, i, now, r.width());
            Rect::from_center_size(r.center(), vec2(w, r.height()))
        } else { r };
        let mid_y = r.center().y;
        let ink = if i.dim { t.c.faint } else { t.c.text_2 };
        let set = |s: &mut Explorer, v: Json| {
            let ids = if s.selected.contains(&i.id) { s.selected.iter().cloned().collect() } else { vec![i.id.clone()] };
            s.did.push(Did::Set(ids, k.name.clone(), v));
        };
        let words = k.look == Some(InfoLook::Text);
        if let Some(look) = &k.look && !words && self.looks(ui, t, whole, r, k, look, i, &v, now) {
            return;
        }
        match if words { &Shown::Text } else { &k.shown } {
            Shown::Stars => {
                let n = v.as_f64().unwrap_or(0.0).round() as i64;
                let q = Rect::from_min_max(pos2(r.min.x - 2.0, r.min.y), pos2(r.min.x + 72.0, r.max.y));
                let resp = (k.edit && over).then(|| ui.interact(q, Id::unique(("stars", ui.scope_id(), &i.id, &k.name)), Sense::click()));
                let at = resp.as_ref().and_then(|r| r.hover_pos()).map(|p| ((p.x - r.min.x) / 14.0).floor() as i64 + 1);
                if n > 0 || at.is_some() || over && k.edit {
                    for s in 1..=5 {
                        metalcore::toggle::star(ui, pos2(r.min.x + 6.0 + (s - 1) as f32 * 14.0, mid_y), 6.2, if s <= at.unwrap_or(n) { t.c.star } else { t.c.star_off });
                    }
                }
                if let (Some(resp), Some(at)) = (resp, at) && resp.clicked() {
                    set(self, json!(if at == n { 0 } else { at.clamp(0, 5) }));
                }
            }
            Shown::Flag => {
                let on = v.as_bool().unwrap_or(false);
                let q = Rect::from_center_size(if mid { r.center() } else { pos2(r.min.x + 9.0, mid_y) }, vec2(17.0, 17.0));
                if k.edit {
                    let resp = ui.interact(q.expand(2.0), Id::unique(("flag", ui.scope_id(), &i.id, &k.name)), Sense::click());
                    ui.painter().rect(q, 3.0, if on { t.c.accent.gamma_multiply(0.35) } else { t.c.inset }, Stroke::new(1.0, if on || resp.hovered() { t.c.accent } else { t.c.border_strong }), StrokeKind::Inside);
                    if on {
                        icons::paint(ui.painter(), q.center(), "check", 13.0, t.c.text_strong);
                    }
                    if resp.tip(&k.title).clicked() {
                        set(self, json!(!on));
                    }
                } else if on {
                    icons::paint(ui.painter(), q.center(), "check", 14.0, t.c.ok);
                }
            }
            Shown::Tags => {
                let mut x = r.min.x;
                for s in i.list(&k.name) {
                    if x > r.max.x - 18.0 {
                        break;
                    }
                    x += chip_at(ui, t, pos2(x, mid_y), "", &s, Some(hue_of(s.split('/').next().unwrap_or(&s))), r.max.x - x) + 3.0;
                }
            }
            Shown::Keys => caps(ui, t, r, i.text(&k.name)),
            Shown::Color => {
                if let Some(c) = v.as_str().and_then(metalcore::theme::parse) {
                    ui.painter().rect(Rect::from_center_size(pos2(r.min.x + 9.0, mid_y), vec2(18.0, 13.0)), 3.0, c, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
                    text(ui, r.with_min_x(r.min.x + 24.0), v.as_str().unwrap_or(""), t.small(), ink, false);
                }
            }
            Shown::Progress => {
                if let Some(p) = v.as_f64() {
                    let b = Rect::from_center_size(whole.center(), vec2(whole.width(), 6.0));
                    ui.painter().rect_filled(b, 3.0, t.c.inset);
                    ui.painter().rect_filled(b.with_max_x(b.min.x + b.width() * p.clamp(0.0, 1.0) as f32), 3.0, if p >= 1.0 { t.c.done } else { t.c.progress });
                }
            }
            Shown::Choice(all) => {
                let mut x = r.min.x;
                for v in match &v { Json::Array(a) => a.clone(), Json::Null => vec![], j => vec![j.clone()] } {
                    let s = plain(&v);
                    let c = all.iter().find(|c| c.0 == s);
                    x += chip_at(ui, t, pos2(x, mid_y), c.map_or("", |c| &c.2), c.map_or(s.as_str(), |c| &c.1), c.and_then(|c| c.3), r.max.x - x + 1.0) + 3.0;
                }
            }
            _ => {
                let font = self.font_of(t, k);
                if k.name == "folder" {
                    path_in(ui, whole, v.as_str().unwrap_or(""), self.longest(k), font, ink, mid);
                    return;
                }
                text(ui, whole, &self.said(k, &v, now), font, ink, mid);
            }
        }
    }

    /// Values as bars, as strong colors and so on, as somebody chose for a column. False: it can't be shown like that.
    #[allow(clippy::too_many_arguments)]
    fn looks(&mut self, ui: &mut Ui, t: &Theme, whole: Rect, r: Rect, k: &InfoKind, look: &InfoLook, i: &Item, v: &Json, now: &Now) -> bool {
        if v.is_null() {
            return true;
        }
        let part = |e: &mut Explorer| {
            let (a, b) = e.range(&k.name);
            // What begins at zero is seen from there on.
            let a = a.min(0.0);
            i.number(&k.name).map(|n| if b > a { ((n - a) / (b - a)) as f32 } else { 1.0 })
        };
        let said = self.said(k, v, now);
        let bar = whole.shrink2(vec2(0.0, (whole.height() * 0.14).min(4.0)));
        match look {
            InfoLook::Text => return false,
            InfoLook::Bars => {
                let Some(p) = part(self) else { return false };
                ui.painter().rect_filled(bar.with_max_x(bar.min.x + (bar.width() * p).max(2.0)), t.round_small(), t.c.accent.gamma_multiply(0.45));
                text(ui, whole, &said, t.small(), t.c.text, true);
            }
            InfoLook::Heat => {
                let Some(p) = part(self) else { return false };
                ui.painter().rect_filled(bar, t.round_small(), mix(t.c.inset, t.c.accent, 0.1 + 0.8 * p));
                text(ui, whole, &said, t.small(), if p > 0.55 { t.c.text_strong } else { t.c.text }, true);
            }
            InfoLook::Progress => {
                let Some(p) = (if k.shown == Shown::Progress { v.as_f64().map(|p| p as f32) } else { part(self) }) else { return false };
                let b = Rect::from_center_size(whole.center(), vec2(whole.width(), 6.0));
                ui.painter().rect_filled(b, 3.0, t.c.inset);
                ui.painter().rect_filled(b.with_max_x(b.min.x + b.width() * p.clamp(0.0, 1.0)), 3.0, if p >= 1.0 { t.c.done } else { t.c.progress });
            }
            InfoLook::Stars => {
                let Some(p) = (if k.shown == Shown::Stars { v.as_f64().map(|n| n as f32 / 5.0) } else { part(self) }) else { return false };
                let n = (p * 5.0).round() as i32;
                for s in 0..5 {
                    metalcore::toggle::star(ui, pos2(r.min.x + 6.0 + s as f32 * 14.0, r.center().y), 6.2, if s < n { t.c.star } else { t.c.star_off });
                }
            }
            InfoLook::Picture => {
                let s = plain(v);
                if !crate::pictures::has(&s) {
                    return false;
                }
                let q = Rect::from_center_size(whole.center(), vec2(whole.width().min(whole.height() * 1.6), whole.height() - 2.0));
                self.picture(ui, q, &Item { picture: Some(s), icon: "image".into(), ..Default::default() }, t.c.muted, 14.0);
            }
            InfoLook::Dot => {
                let c = match (is_number(k), part(self)) { (true, Some(p)) => t.hue(220.0 - 220.0 * p), _ => self.hue_by(k, v).map_or(t.c.muted, |h| t.hue(h)) };
                ui.painter().circle_filled(pos2(r.min.x + 5.0, r.center().y), 4.2, c);
                text(ui, r.with_min_x(r.min.x + 14.0), &said, t.small(), t.c.text_2, false);
            }
            InfoLook::Icon => {
                let Shown::Choice(all) = &k.shown else { return false };
                let l: Vec<&(String, String, String, Option<f32>)> = match v { Json::Array(a) => a.clone(), v => vec![v.clone()] }.iter().filter_map(|v| all.iter().find(|c| c.0 == plain(v))).collect();
                if l.is_empty() || l.iter().any(|c| c.2.is_empty()) {
                    return false;
                }
                let s = t.size.text * 1.2;
                for (n, c) in l.iter().enumerate() {
                    icons::paint(ui.painter(), pos2(r.min.x + s / 2.0 + n as f32 * (s + 4.0), r.center().y), &c.2, s, c.3.map_or(t.c.text_2, |h| t.hue(h)));
                }
                metalcore::pop::tip_at(ui, whole, ("icon-of", &i.id, &k.name), &format!("{}: {said}", k.title));
            }
        }
        true
    }

    // ---- Menus.

    pub(crate) fn item_menu(&mut self, resp: &Response, i: &Item) {
        pop::context_menu(resp, |ui| self.item_rows(ui, i));
    }

    /// What can be done with a thing, or with all that are selected if it is one of them.
    pub(crate) fn item_rows(&mut self, ui: &mut Ui, i: &Item) {
        let mut did: Vec<Did> = vec![];
        let mut rename = false;
        let mut tags = false;
        let (more, no) = self.source.acts(&i.kind);
        let mut lacks = self.lacks.clone();
        lacks.extend(no);
        let can = |n: &str| !lacks.iter().any(|l| l.strip_prefix(n).is_some_and(|r| r.is_empty() || r.strip_prefix(':') == Some(&i.kind)));
        let infos = self.source.infos(&self.kind());
        let has = |n: &str| infos.iter().any(|k| k.name == n && k.edit);
        let mut actions = self.actions.clone();
        actions.extend(more.into_iter().filter(|a| !self.actions.iter().any(|b| b.name == a.name)));
        let t: Vec<Item> = if self.selected.contains(&i.id) { self.selected.iter().filter_map(|id| self.source.get(id)).collect() } else { vec![i.clone()] };
        {
            pop::menu_title(ui, &if t.len() > 1 { format!("{} things", t.len()) } else { i.title.clone() });
            let mut act = |name: &str| did.push(Did::Act(name.into(), t.clone()));
            if pop::menu_item(ui, "arrow-up-right", "Open", "E").clicked() { act("\u{0}open") }
            if pop::menu_item(ui, "square-plus", "Open in a new tab", "Ctrl+E").clicked() { act("\u{0}tab") }
            if can("beside") && pop::menu_item(ui, "columns-2", "Open beside", "").clicked() { act("\u{0}beside") }
            pop::menu_line(ui);
            for a in actions.iter().filter(|a| a.kinds.is_empty() || a.kinds.contains(&i.kind)) {
                if a.line {
                    pop::menu_line(ui);
                }
                let r = if a.danger { pop::menu_danger(ui, &a.icon, &a.title, &a.keys) } else { pop::menu_item(ui, &a.icon, &a.title, &a.keys) };
                if r.clicked() { act(&a.name) }
            }
            if !actions.is_empty() {
                pop::menu_line(ui);
            }
            if can("rename") && pop::menu_item(ui, "pencil", "Rename", "F2").clicked() { rename = true }
            if can("duplicate") && pop::menu_item(ui, "copy-plus", "Duplicate", "Ctrl+D").clicked() { act("duplicate") }
            if has("tags") && pop::menu_item(ui, "tag", "Tags…", "T").clicked() { tags = true }
            if has("rating") {
                let mut n = i.number("rating").unwrap_or(0.0) as u32;
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if metalcore::toggle::rate(ui, &mut n, 5).clicked() {
                        did.push(Did::Set(t.iter().map(|i| i.id.clone()).collect(), "rating".into(), json!(n)));
                        pop::close(ui);
                    }
                });
            }
            let mut act = |name: &str| did.push(Did::Act(name.into(), t.clone()));
            pop::menu_line(ui);
            if can("cut") && pop::menu_item(ui, "scissors", "Cut", "Ctrl+X").clicked() { act("cut") }
            if can("copy") && pop::menu_item(ui, "copy", "Copy", "Ctrl+C").clicked() { act("copy") }
            if can("paste") && pop::menu_item(ui, "clipboard-paste", "Paste", "Ctrl+V").clicked() { act("paste") }
            pop::menu_line(ui);
            if can("delete") && pop::menu_danger(ui, "trash-2", "Delete", "X").clicked() { act("delete") }
        }
        if self.pinned.is_some() && pop::menu_item(ui, "pin-off", "Let it move again", "").clicked() {
            self.unpin = self.pinned.take();
        }
        for d in did {
            match d {
                Did::Act(n, l) if n.starts_with('\0') => {
                    let how = match n.as_str() { "\u{0}open" => How::Best, "\u{0}tab" => How::Tab, _ => How::Beside };
                    self.did.extend(l.into_iter().map(|i| Did::Open(i, how)));
                }
                d => self.did.push(d),
            }
        }
        if rename {
            self.edit = Some(Edit { id: i.id.clone(), info: "title".into(), text: i.title.clone(), fresh: true, also: vec![] });
        }
        if tags {
            self.edit = Some(Edit { id: i.id.clone(), info: "tags".into(), text: i.list("tags").join(", "), fresh: true, also: vec![] });
        }
    }

    /// The menu of an empty place.
    pub(crate) fn ground_menu(&mut self, resp: &Response) {
        let infos = self.source.infos(&self.kind());
        let new = self.new.clone();
        let v = self.view();
        pop::context_menu(resp, |ui| {
            if let Some((text, _)) = &new {
                if pop::menu_item(ui, "plus", text, "N").clicked() { self.did.push(Did::Act("new".into(), vec![])) }
                if pop::menu_item(ui, "clipboard-paste", "Paste", "Ctrl+V").clicked() { self.did.push(Did::Act("paste".into(), vec![])) }
                pop::menu_line(ui);
            }
            pop::submenu(ui, "layout-grid", "View", |ui| {
                for (k, title, icon) in ALL {
                    if pop::menu_item(ui, icon, title, "").clicked() { self.show_as(k.clone()) }
                }
            });
            pop::submenu(ui, "arrow-up-down", "Sort by", |ui| {
                if pop::menu_check(ui, v.sort.first().is_some_and(|s| s.starts_with("title")), "Name", "").clicked() { self.sort_by("title") }
                for k in &infos {
                    if pop::menu_check(ui, v.sort.first().is_some_and(|s| s.trim_end_matches(" desc") == k.name), &k.title, "").clicked() { self.sort_by(&k.name) }
                }
            });
            pop::submenu(ui, "group", "Group by", |ui| {
                if pop::menu_check(ui, v.group.is_empty(), "Nothing", "").clicked() { self.view_mut().group.clear(); self.did.push(Did::Changed) }
                for k in &infos {
                    if pop::menu_check(ui, v.group.first() == Some(&k.name), &k.title, "").clicked() { self.view_mut().group = vec![k.name.clone()]; self.did.push(Did::Changed) }
                }
            });
            pop::menu_line(ui);
            if pop::menu_item(ui, "list-checks", "Select all", "Ctrl+A").clicked() { self.selected = self.all(20000).into_iter().map(|i| i.id).collect(); self.did.push(Did::Picked) }
            if pop::menu_item(ui, "refresh-cw", "Search again", "F5").clicked() { self.again() }
        });
    }
}

/// The icon of a thing. One without one looks like a file or a folder.
fn icon_of(i: &Item) -> &str {
    if i.icon.is_empty() { if i.folder { "folder" } else { "file" } } else { &i.icon }
}

/// The value of an info, as it is written in a field.
pub(crate) fn written(i: &Item, info: &str) -> String {
    match i.get(info) {
        Json::Null => String::new(),
        Json::Array(_) => i.list(info).join(", "),
        j => plain(&j),
    }
}

/// What was typed, as a value of this info.
pub(crate) fn read_as(k: &InfoKind, text: &str) -> Json {
    match k.shown {
        Shown::Tags => json!(text.split([',', ' ']).map(|s| s.trim().trim_start_matches('#')).filter(|s| !s.is_empty()).collect::<Vec<_>>()),
        Shown::Number(_) | Shown::Size | Shown::Progress | Shown::Stars => metalcore::number::read(text).map_or(Json::Null, |n| json!(n)),
        Shown::Flag => json!(matches!(text.to_lowercase().as_str(), "yes" | "true" | "1" | "on")),
        _ => json!(text),
    }
}

/// What somebody has typed as a value, without anybody knowing what kind of info it is.
pub(crate) fn read_any(text: &str) -> Json {
    match text.to_lowercase().as_str() {
        "yes" | "true" => json!(true),
        "no" | "false" => json!(false),
        s => s.parse::<f64>().map_or_else(|_| json!(text), |n| umodo_formats::value::number(n)),
    }
}

/// The color that something has by a value: for apps that draw things themselves.
pub fn color_of(t: &Theme, k: &InfoKind, v: &Json) -> Option<Color32> {
    match &k.shown {
        Shown::Choice(l) => l.iter().find(|c| c.0 == plain(v)).and_then(|c| c.3).map(|h| t.hue(h)),
        _ => None,
    }
}

pub use crate::charts::wall_text;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_full_is_in_the_middle() {
        let l = Lay { blocks: vec![Block::Grid { y: 10.0, start: 5, count: 5, columns: 3, cell: vec2(100.0, 20.0), fill: Fill::Middle }], high: 50.0, wide: 340.0 };
        assert_eq!(l.rect(5).unwrap().min, pos2(20.0, 10.0));
        assert_eq!(l.rect(8).unwrap().min, pos2(70.0, 30.0), "two in a row for three");
        assert_eq!(l.rect(10), None);
        // Downwards, the nearest one.
        assert_eq!((l.next(5, 0, 1, 12), l.next(7, 0, 1, 12), l.next(9, 0, -1, 12)), (8, 9, 6));
        assert_eq!(l.next(5, 1, 0, 12), 6);
        assert_eq!(l.blocks[0].within(Rect::from_min_max(pos2(0.0, 0.0), pos2(340.0, 25.0)), 340.0).len(), 3);
        let l = Lay { blocks: vec![Block::Grid { y: 0.0, start: 0, count: 7, columns: 3, cell: vec2(100.0, 20.0), fill: Fill::Down(3) }], high: 60.0, wide: 300.0 };
        assert_eq!(l.rect(4).unwrap().min, pos2(100.0, 20.0));
        assert_eq!((l.next(4, 0, 1, 7), l.next(4, 1, 0, 7), l.next(4, -1, 0, 7)), (5, 6, 1));
        let l = Lay { blocks: vec![Block::Grid { y: 0.0, start: 0, count: 5, columns: 3, cell: vec2(100.0, 20.0), fill: Fill::Even }], high: 40.0, wide: 300.0 };
        assert_eq!(l.rect(3).unwrap().min, pos2(0.0, 20.0), "names stay in their columns");
    }

    #[test]
    fn typed_values() {
        assert_eq!(read_as(&InfoKind::tags(), "#a, b c"), json!(["a", "b", "c"]));
        assert_eq!(read_as(&InfoKind::new("n", "", "", Shown::Number("kg".into())), "1.5"), json!(1.5));
        let i = Item::new("x", "1", "One", "").info("tags", json!(["a", "b"])).info("n", 3);
        assert_eq!((written(&i, "tags"), written(&i, "n"), written(&i, "no")), ("a, b".into(), "3".into(), String::new()));
    }
}
