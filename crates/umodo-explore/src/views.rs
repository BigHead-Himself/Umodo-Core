//! How results are shown.

use crate::explorer::{Did, Edit, Explorer, PAGE};
use crate::item::{InfoKind, Item, Shown, local_now, local_us};
use crate::source::{Group, Tree, plain};
use egui::{Color32, FontId, Id, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use metalcore::draw::{line, put};
use metalcore::graph::{self, Bubble, Form, Graph, Node, Series, Share};
use metalcore::theme::mix;
use metalcore::{Field, Lane, LaneDid, Lanes, Metal, Span, Theme, Tips, icons, pop, th};
use serde_json::{Value as Json, json};
use umodo_formats::time::Now;
use umodo_formats::types::info::{Into as Split, ViewKind};
use umodo_sdk::{Cx, How, Load};

/// All views, their titles and icons.
pub const ALL: &[(ViewKind, &str, &str)] = &[
    (ViewKind::Table, "Table", "table-2"),
    (ViewKind::List, "List", "list"),
    (ViewKind::Icons, "Icons", "layout-grid"),
    (ViewKind::Cards, "Cards", "gallery-thumbnails"),
    (ViewKind::Tiles, "Tiles", "grid-2x2"),
    (ViewKind::Bricks, "Bricks", "layout-dashboard"),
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

/// Where everything is, without looking at each thing: there may be millions.
#[derive(Clone, Debug, Default)]
pub struct Lay {
    pub blocks: Vec<Block>,
    pub high: f32,
}

#[derive(Clone, Debug)]
pub enum Block {
    Head { y: f32, high: f32, level: usize, title: String, value: Json, count: usize, key: String, open: bool },
    Grid { y: f32, start: usize, count: usize, columns: usize, cell: Vec2 },
    Free { y: f32, start: usize, rects: Vec<Rect> },
}

impl Lay {
    pub fn rect(&self, i: usize) -> Option<Rect> {
        self.blocks.iter().find_map(|b| match b {
            Block::Grid { y, start, count, columns, cell } if (*start..start + count).contains(&i) => {
                let k = i - start;
                Some(Rect::from_min_size(pos2((k % columns) as f32 * cell.x, y + (k / columns) as f32 * cell.y), *cell))
            }
            Block::Free { y, start, rects } if (*start..start + rects.len()).contains(&i) => Some(rects[i - start].translate(vec2(0.0, *y))),
            _ => None,
        })
    }

    /// The one that an arrow key goes to.
    pub fn next(&self, i: usize, dx: i32, dy: i32, n: usize) -> usize {
        let Some(r) = self.rect(i) else { return (i as i32 + dx + dy).clamp(0, n as i32 - 1) as usize };
        let one = self.blocks.iter().all(|b| !matches!(b, Block::Grid { columns, .. } if *columns > 1) && !matches!(b, Block::Free { .. }));
        if dx != 0 && !one || one && dy != 0 {
            return (i as i32 + dx + dy).clamp(0, n as i32 - 1) as usize;
        }
        if one {
            return i;
        }
        // The nearest one in that direction, in the same column if there is one.
        let c = r.center();
        let near = |k: &usize| self.rect(*k).filter(|q| if dy > 0 { q.min.y >= r.max.y - 1.0 } else { q.max.y <= r.min.y + 1.0 }).map(|q| ((q.center().y - c.y).abs() * 3.0 + (q.center().x - c.x).abs(), *k));
        let range: Vec<usize> = if dy > 0 { (i + 1..n.min(i + 400)).collect() } else { (i.saturating_sub(400)..i).collect() };
        range.iter().filter_map(near).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(i, |x| x.1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    Row,
    List,
    Icon,
    Tile,
    Card,
}

/// Where something is. The end of it says more than its beginning.
pub(crate) fn path_in(ui: &Ui, r: Rect, s: &str, font: FontId, c: Color32) {
    if r.width() < 6.0 || s.is_empty() {
        return;
    }
    let mut g = line(ui, s, font.clone(), c, r.width());
    let mut rest = s;
    while g.elided && let Some((_, less)) = rest.split_once('/') {
        rest = less;
        g = line(ui, &format!("…/{rest}"), font.clone(), c, r.width());
    }
    put(ui.painter(), r, g, c);
}

fn text(ui: &Ui, r: Rect, s: &str, font: FontId, c: Color32, right: bool) -> bool {
    if r.width() < 6.0 || s.is_empty() {
        return false;
    }
    let g = line(ui, s, font, c, r.width());
    let cut = g.elided;
    let r = if right { r.with_min_x(r.max.x - g.size().x) } else { r };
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

/// A hue for a word, always the same one.
pub fn hue_of(s: &str) -> f32 {
    let h = s.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    (h % 24) as f32 * 15.0
}

impl Explorer {
    /// Shows the results. Before anything else of an area is drawn, `refresh` has to have been called, which this does too.
    pub fn main(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let now = cx.now();
        self.refresh(&now);
        self.over = None;
        self.results = ui.rect_contains_pointer(ui.max_rect()).then(|| ui.max_rect());
        if self.custom.is_none() {
            self.show(ui, cx, &now);
        }
        self.pops(ui, cx, &now);
        self.say_contexts(cx);
    }

    fn show(&mut self, ui: &mut Ui, cx: &mut Cx, now: &Now) {
        let t = th(ui);
        if let Some(e) = self.found.as_ref().and_then(|f| f.trouble()) {
            ui.horizontal(|ui| ui.colored(&e, t.c.danger_text));
        }
        let n = self.total();
        if n == 0 {
            let asked = !self.ask.find.trim().is_empty() || self.active_filters() > 0 || !self.ask.at.is_empty();
            if self.found.as_ref().is_some_and(|f| f.waits()) {
                metalcore::show::nothing(ui, "hard-drive", "The disks are being read", "The first time, this takes a while. Later it is there at once.");
                return;
            }
            let r = ui.available_rect_before_wrap();
            let bg = ui.interact(r, ui.scope_id().with("empty"), Sense::click());
            let (a, b) = if asked { ("Nothing fits".to_string(), "Another word, or fewer filters, may find more.".to_string()) } else { self.nothing.clone() };
            metalcore::show::nothing(ui, if asked { "search-x" } else { "inbox" }, &a, &b);
            ui.vertical_centered(|ui| {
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
        let v = self.view();
        let kind = self.kind_of_view();
        let groups = self.found.as_ref().unwrap().groups();
        if v.into == Some(Split::Tabs) && !groups.is_empty() && !matches!(kind, ViewKind::Board | ViewKind::Lanes) {
            self.tab = self.tab.min(groups.len() - 1);
            let names: Vec<(String, usize)> = groups.iter().map(|g| (if g.title.is_empty() { "None".into() } else { g.title.clone() }, g.count)).collect();
            ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, (name, count)) in names.iter().enumerate() {
                        if ui.add(metalcore::Btn::new(name.as_str()).on(self.tab == i).badge(count.to_string()).tip(format!("{count} of them"))).clicked() {
                            self.tab = i;
                        }
                    }
                })
            });
        }
        match kind {
            ViewKind::Table | ViewKind::Custom => self.table(ui, cx, &t, now),
            ViewKind::List => self.grid(ui, cx, &t, now, Style::List),
            ViewKind::Icons => self.grid(ui, cx, &t, now, Style::Icon),
            ViewKind::Tiles => self.grid(ui, cx, &t, now, Style::Tile),
            ViewKind::Cards | ViewKind::Bricks => self.grid(ui, cx, &t, now, Style::Card),
            ViewKind::Tree => self.tree(ui, cx, &t, now),
            ViewKind::Board => self.board(ui, cx, &t, now),
            ViewKind::Lanes => self.lanes_view(ui, cx, &t, now),
            _ => self.graph(ui, &t, now, kind),
        }
    }

    /// How large pictures are, in points.
    pub fn size(&self) -> f32 {
        self.view().size.map_or(match self.kind_of_view() { ViewKind::Icons => 64.0, ViewKind::Tiles => 40.0, ViewKind::Cards | ViewKind::Bricks | ViewKind::Board => 120.0, _ => 22.0 }, |s| s as f32)
    }

    fn lay_out(&self, wide: f32, cell: Vec2, columns: usize, head: f32) -> Lay {
        let n = self.total();
        let groups = self.found.as_ref().map(|f| f.groups()).unwrap_or_default();
        let mut l = Lay::default();
        let grid = |l: &mut Lay, start: usize, count: usize| {
            if count > 0 {
                l.blocks.push(Block::Grid { y: l.high, start, count, columns, cell });
                l.high += count.div_ceil(columns) as f32 * cell.y;
            }
        };
        #[allow(clippy::too_many_arguments)]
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
        let _ = wide;
        if groups.is_empty() {
            grid(&mut l, 0, n);
        } else if self.view().into == Some(Split::Tabs) {
            let g = &groups[self.tab.min(groups.len() - 1)];
            if g.groups.is_empty() { grid(&mut l, g.start, g.count) } else { go(self, &mut l, &g.groups, "", 0, head, &grid) }
        } else {
            go(self, &mut l, &groups, "", 0, head, &grid);
        }
        l
    }

    fn scroll(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, wide: f32, style: Style, cols: &[(InfoKind, f32)], title: f32) {
        let lay = std::mem::take(&mut self.lay);
        let high = lay.high;
        let mut area = ScrollArea::both().id_salt("results").auto_shrink(false);
        let reveal = std::mem::take(&mut self.reveal).then(|| self.cursor.and_then(|c| lay.rect(c))).flatten();
        if self.marquee.is_some() {
            area = area.scroll_source(egui::scroll_area::ScrollSource { drag: egui::containers::scroll_area::DragScroll::Never, ..Default::default() });
        }
        let menu = ui.scope_id();
        area.show_viewport(ui, |ui, seen| {
            ui.set_min_size(vec2(wide, high + 40.0));
            let o = ui.min_rect().min;
            let all = Rect::from_min_size(o, vec2(wide.max(seen.width()), (high + 40.0).max(seen.height())));
            let bg = ui.interact(all, menu.with("ground"), Sense::click_and_drag());
            metalcore::fingers::held_first(&bg);
            self.drop_on(cx, &bg);
            if let Some(r) = reveal {
                ui.scroll_to_rect(r.translate(o.to_vec2()), None);
            }
            for b in &lay.blocks {
                match b {
                    Block::Head { y, high, level, title, value, count, key, open } => {
                        if y + high < seen.min.y || *y > seen.max.y {
                            continue;
                        }
                        let r = Rect::from_min_size(o + vec2(seen.min.x, *y), vec2(seen.width(), *high));
                        self.group_head(ui, cx, t, r, *level, title, value, *count, key, *open);
                    }
                    Block::Grid { y, start, count, columns, cell } => {
                        let from = (((seen.min.y - y) / cell.y).floor().max(0.0) as usize) * columns;
                        let to = ((((seen.max.y - y) / cell.y).ceil().max(0.0) as usize) * columns).min(*count);
                        for k in from..to {
                            let r = Rect::from_min_size(o + vec2((k % columns) as f32 * cell.x, y + (k / columns) as f32 * cell.y), *cell);
                            if let Some(i) = self.row(start + k) {
                                self.one(ui, cx, t, now, style, r, start + k, &i, cols, title);
                            }
                        }
                    }
                    Block::Free { y, start, rects } => {
                        for (k, r) in rects.iter().enumerate() {
                            let r = r.translate(vec2(o.x, o.y + y));
                            if r.max.y >= o.y + seen.min.y && r.min.y <= o.y + seen.max.y && let Some(i) = self.row(start + k) {
                                self.one(ui, cx, t, now, style, r, start + k, &i, cols, title);
                            }
                        }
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
                    let (start, count) = match b { Block::Grid { start, count, .. } => (*start, *count), Block::Free { start, rects, .. } => (*start, rects.len()), _ => continue };
                    for i in start..start + count.min(3000) {
                        if lay.rect(i).is_some_and(|q| q.shrink(2.0).intersects(r)) && let Some(i) = self.row(i) {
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
            // Alt and the wheel: larger and smaller.
            if ui.input(|i| i.modifiers.alt) && ui.rect_contains_pointer(ui.clip_rect()) {
                let w = ui.input_mut(|i| { let d = i.smooth_scroll_delta.y; i.smooth_scroll_delta = Vec2::ZERO; d });
                if w != 0.0 {
                    let s = (self.size() * 1.002f32.powf(w * 1.5)).clamp(16.0, 400.0);
                    self.view_mut().size = Some((s * 10.0).round() as f64 / 10.0);
                }
            }
        });
        self.lay = lay;
    }

    fn drop_on(&mut self, cx: &mut Cx, r: &Response) {
        if let Some(l) = cx.dropped(r, &["files", "items", "text", "box", "doo", "menu", "hotkey"]) {
            let own = l.kind == "items" && l.items.iter().any(|i| self.source.get(i).is_some());
            if !own {
                self.did.push(Did::Dropped(l, self.ask.tree, self.ask.at.clone()));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn group_head(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, r: Rect, level: usize, title: &str, value: &Json, count: usize, key: &str, open: bool) {
        let resp = ui.interact(r, ui.scope_id().with(("head", key)), Sense::click());
        let r = r.with_min_x(r.min.x + level as f32 * 14.0).shrink2(vec2(0.0, 1.0));
        let kind = self.group_info(level);
        let hue = kind.as_ref().and_then(|k| match &k.shown { Shown::Choice(l) => l.iter().find(|c| c.0 == plain(value)).and_then(|c| c.3), Shown::Tags => Some(hue_of(title)), _ => None });
        let fill = hue.map_or(t.c.raised, |h| mix(t.c.raised, t.hue(h), 0.22));
        ui.painter().rect_filled(r, t.round_small(), if resp.hovered() { mix(fill, t.c.text, 0.06) } else { fill });
        icons::paint(ui.painter(), pos2(r.min.x + 11.0, r.center().y), if open { "chevron-down" } else { "chevron-right" }, t.size.text * 1.1, t.c.muted);
        let mut x = r.min.x + 22.0;
        if let Some(Shown::Stars) = kind.as_ref().map(|k| &k.shown) {
            let n = value.as_f64().unwrap_or(0.0) as u32;
            for i in 0..n.max(1) {
                metalcore::toggle::star(ui, pos2(x + 8.0 + i as f32 * 14.0, r.center().y), 6.2, if n == 0 { t.c.star_off } else { t.c.star });
            }
            x += n.max(1) as f32 * 14.0 + 8.0;
        } else {
            let name = if title.is_empty() { "None" } else { title };
            let g = line(ui, name, t.strong(), if title.is_empty() { t.c.muted } else { t.c.text_strong }, (r.max.x - x - 50.0).max(20.0));
            let w = g.size().x;
            put(ui.painter(), r.with_min_x(x), g, t.c.text_strong);
            x += w + 8.0;
        }
        text(ui, r.with_min_x(x), &count.to_string(), t.small(), t.c.muted, false);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
        if resp.clicked() && !self.turned.remove(key) {
            self.turned.insert(key.into());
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

    pub(crate) fn group_info(&self, level: usize) -> Option<InfoKind> {
        let g = self.view().group.get(level).cloned().or((level == 0 && self.kind_of_view() == ViewKind::Board).then(|| "kind".into()))?;
        let name = g.trim_end_matches(" desc").split(" by ").next().unwrap_or("").to_string();
        self.source.infos(&self.ask.kind).into_iter().find(|k| k.name == name)
    }

    fn grid(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, style: Style) {
        let cols = self.columns();
        let wide = ui.available_width() - 10.0;
        let s = self.size();
        let row = t.row();
        let infos = cols.len().min(if s > 90.0 { 4 } else { 3 });
        let least = match style {
            Style::Icon => vec2(s * 1.25 + 34.0, s + t.size.small * 2.7 + 14.0),
            Style::Tile => vec2(s * 1.4 + 170.0, (s + 12.0).max(row * 1.9)),
            Style::Card => vec2(s * 1.75 + 24.0, s * 1.05 + row + infos as f32 * t.size.small * 1.55 + 14.0),
            _ => vec2(wide, (s * 1.15).max(row)),
        };
        let columns = if matches!(style, Style::List | Style::Row) { 1 } else { ((wide / least.x).floor() as usize).max(1) };
        let cell = vec2(if columns == 1 && matches!(style, Style::List | Style::Row) { wide } else { (wide / columns as f32).min(least.x * 1.5) }, least.y);
        if style == Style::Card && self.kind_of_view() == ViewKind::Bricks {
            self.lay = self.bricks(ui, t, wide, cell.x, columns, &cols, now);
        } else {
            self.lay = self.lay_out(wide, cell, columns, row * 1.15);
        }
        self.scroll(ui, cx, t, now, wide, style, &cols, 0.0);
    }

    /// Cards that are as high as what is on them, in columns.
    #[allow(clippy::too_many_arguments)]
    fn bricks(&mut self, ui: &Ui, t: &Theme, wide: f32, w: f32, columns: usize, cols: &[(InfoKind, f32)], now: &Now) -> Lay {
        let n = self.total().min(1000);
        let mut l = self.lay_out(wide, vec2(w, 10.0), columns, t.row() * 1.15);
        l.high = 0.0;
        let mut out = vec![];
        for b in l.blocks {
            match b {
                Block::Head { high, level, title, value, count, key, open, .. } => {
                    out.push(Block::Head { y: l.high, high, level, title, value, count, key, open });
                    l.high += high;
                }
                Block::Grid { start, count, .. } => {
                    let mut ends = vec![0.0f32; columns];
                    let mut rects = vec![];
                    for i in start..(start + count).min(n.max(start)) {
                        let Some(item) = self.row(i) else { break };
                        let h = self.card_high(ui, t, w, &item, cols, now);
                        let c = (0..columns).min_by(|a, b| ends[*a].total_cmp(&ends[*b])).unwrap();
                        rects.push(Rect::from_min_size(pos2(c as f32 * w, ends[c]), vec2(w, h)));
                        ends[c] += h;
                    }
                    let high = ends.iter().copied().fold(0.0, f32::max);
                    out.push(Block::Free { y: l.high, start, rects });
                    l.high += high + 4.0;
                }
                b => out.push(b),
            }
        }
        Lay { blocks: out, high: l.high }
    }

    fn picture_high(&self, ui: &Ui, i: &Item, w: f32) -> f32 {
        let Some(p) = &i.picture else { return 0.0 };
        self.pictures.borrow_mut().get(ui.ctx(), p, w).map_or(w * 0.6, |t| { let s = t.size_vec2(); (w * s.y / s.x.max(1.0)).min(w * 1.8) })
    }

    fn card_high(&self, ui: &Ui, t: &Theme, w: f32, i: &Item, cols: &[(InfoKind, f32)], now: &Now) -> f32 {
        let inner = w - 22.0;
        let about = i.text("about");
        let words = if about.is_empty() { 0.0 } else { ui.painter().layout(about.chars().take(240).collect(), t.small(), t.c.text_2, inner).size().y + 5.0 };
        let _ = now;
        self.picture_high(ui, i, w - 8.0) + t.row() + words + cols.iter().filter(|(k, _)| k.name != "about" && i.infos.contains_key(&k.name)).count() as f32 * t.size.small * 1.6 + 16.0
    }

    // ---- A table.

    fn table(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        let mut cols = self.columns();
        let row = (self.size() * 1.1).max(t.row());
        let room = ui.available_width() - 10.0;
        // A little too wide: the wide columns give way, unless somebody sized them, so that nothing hangs over the edge.
        let sum: f32 = cols.iter().map(|c| c.1).sum();
        let over = sum + 170.0 - room;
        if over > 0.0 && !self.seek.show.iter().any(|s| matches!(s, umodo_formats::types::info::Show::More(m) if m.width.is_some())) {
            let give: f32 = cols.iter().map(|c| (c.1 - 90.0).max(0.0)).sum();
            if give >= over {
                cols.iter_mut().for_each(|c| c.1 -= (c.1 - 90.0).max(0.0) * over / give);
            }
        }
        let sum: f32 = cols.iter().map(|c| c.1).sum();
        let title = self.seek.show.iter().find_map(|s| match s { umodo_formats::types::info::Show::More(m) if m.info == "title" => m.width, _ => None }).map_or((room - sum).clamp(170.0, 640.0), |w| w as f32);
        let wide = title + sum;
        // The head stays where it is, and follows sideways.
        let id = ui.scope_id().with("table");
        let shift = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), t.row()), Sense::hover());
        ui.painter().rect_filled(head, t.round_small(), t.c.raised);
        let sort = self.view().sort.first().cloned().unwrap_or_default();
        let mut x = head.min.x - shift;
        let mut all = vec![(InfoKind::text("title", "Name", ""), title)];
        all.extend(cols.iter().cloned());
        let clip = ui.painter().with_clip_rect(head.intersect(ui.clip_rect()));
        for (n, (k, w)) in all.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x, head.min.y), vec2(*w, head.height()));
            x += w;
            if r.max.x < head.min.x || r.min.x > head.max.x {
                continue;
            }
            let resp = ui.interact(r.shrink2(vec2(3.0, 0.0)).intersect(head), id.with(("head", &k.name)), Sense::click_and_drag());
            metalcore::fingers::held_first(&resp);
            if resp.hovered() {
                clip.rect_filled(r, t.round_small(), t.c.hover);
            }
            let (on, down) = (sort == k.name, sort == format!("{} desc", k.name));
            let ic = if k.icon.is_empty() { 0.0 } else { 17.0 };
            icons::paint(&clip, pos2(r.min.x + 14.0, r.center().y), &k.icon, t.size.small * 1.15, t.c.muted);
            let g = line(ui, &k.title, t.small(), if on || down { t.c.text_strong } else { t.c.text_2 }, w - ic - 22.0);
            put(&clip, r.with_min_x(r.min.x + 7.0 + ic), g, t.c.text_2);
            if on || down {
                icons::paint(&clip, pos2(r.max.x - 11.0, r.center().y), if on { "arrow-up" } else { "arrow-down" }, t.size.small, t.c.accent);
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &k.title));
            let resp = resp.tip_head(&k.icon, &k.title, if k.about.is_empty() { "A click sorts by it, a drag moves it." } else { &k.about });
            if resp.clicked() {
                self.sort_by(&k.name);
            }
            // Moving a column.
            if n > 0 && resp.dragged() && let Some(p) = resp.interact_pointer_pos() {
                clip.rect_stroke(r, t.round_small(), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
                let mut at = head.min.x - shift + title;
                let mut to = cols.len() - 1;
                for (i, c) in cols.iter().enumerate() {
                    at += c.1;
                    if p.x < at {
                        to = i;
                        break;
                    }
                }
                if to != n - 1 {
                    self.pin_columns();
                    let names: Vec<usize> = (0..self.seek.show.len()).filter(|i| !matches!(&self.seek.show[*i], umodo_formats::types::info::Show::More(m) if m.info == "title")).collect();
                    if let (Some(a), Some(b)) = (names.get(n - 1), names.get(to)) {
                        let s = self.seek.show.remove(*a);
                        self.seek.show.insert(*b, s);
                    }
                }
            }
            let mut later: Option<Box<dyn FnOnce(&mut Explorer)>> = None;
            let name = k.name.clone();
            pop::context_menu(&resp, |ui| {
                pop::menu_title(ui, &k.title);
                if pop::menu_item(ui, "arrow-up", "Sort upwards", "").clicked() { let n = name.clone(); later = Some(Box::new(move |e| e.view_mut().sort = vec![n])); }
                if pop::menu_item(ui, "arrow-down", "Sort downwards", "").clicked() { let n = name.clone(); later = Some(Box::new(move |e| e.view_mut().sort = vec![format!("{n} desc")])); }
                if pop::menu_item(ui, "group", "Group by it", "").clicked() { let n = name.clone(); later = Some(Box::new(move |e| e.view_mut().group = vec![n])); }
                if !self.view().group.is_empty() && pop::menu_item(ui, "ungroup", "No groups", "").clicked() { later = Some(Box::new(|e| e.view_mut().group.clear())); }
                pop::menu_line(ui);
                if name != "title" && pop::menu_item(ui, "eye-off", "Hide this column", "").clicked() { let n = name.clone(); later = Some(Box::new(move |e| e.turn_column(&n))); }
                if pop::menu_item(ui, "info", "Which infos are shown…", "I").clicked() { later = Some(Box::new(|e| e.pop = Some("infos"))); }
            });
            if let Some(f) = later {
                f(self);
                self.did.push(Did::Changed);
            }
            // Its right edge changes how wide it is.
            let edge = ui.interact(Rect::from_center_size(pos2(r.max.x, r.center().y), vec2(7.0, r.height())), id.with(("edge", &k.name)), Sense::drag());
            clip.vline(r.max.x, r.y_range().shrink(5.0), Stroke::new(1.0, if edge.hovered() || edge.dragged() { t.c.accent } else { t.c.border_strong }));
            if edge.hovered() || edge.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if edge.dragged() && edge.drag_delta().x != 0.0 {
                let to = (w + edge.drag_delta().x).clamp(36.0, 1200.0);
                if n == 0 && !self.seek.show.iter().any(|s| matches!(s, umodo_formats::types::info::Show::More(m) if m.info == "title")) {
                    self.pin_columns();
                    self.seek.show.insert(0, umodo_formats::types::info::Show::Info("title".into()));
                }
                self.set_width(&k.name, to);
            }
        }
        self.lay = self.lay_out(wide, vec2(wide.max(room), row), 1, t.row() * 1.15);
        let inner = ui.available_rect_before_wrap();
        self.scroll(ui, cx, t, now, wide, Style::Row, &cols, title);
        // How far it was scrolled sideways: the first row says so.
        let left = ui.ctx().data(|d| d.get_temp::<f32>(Id::unique("explorer-left"))).unwrap_or(inner.min.x);
        ui.data_mut(|d| d.insert_temp(id, (inner.min.x - left).max(0.0)));
    }

    // ---- One thing.

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn one(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, style: Style, r: Rect, n: usize, i: &Item, cols: &[(InfoKind, f32)], title: f32) {
        let q = match style { Style::Row | Style::List => r.shrink2(vec2(0.0, 0.5)), _ => r.shrink(3.0) };
        let resp = ui.interact(q, Id::unique(("item", ui.scope_id(), &i.id, n)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        self.behave(ui, cx, &resp, n, i, cols, if style == Style::Row { Some((r, title)) } else { None });
        if style == Style::Row {
            ui.ctx().data_mut(|d| d.insert_temp(Id::unique("explorer-left"), r.min.x));
        }
        let on = self.selected.contains(&i.id);
        let over = resp.contains_pointer() && self.marquee.is_none();
        let round = if matches!(style, Style::Row | Style::List) { t.round_small() } else { t.round() };
        let p = ui.painter();
        match style {
            Style::Card => { p.rect(q, round, if over { t.c.row_hover } else { t.c.raised }, Stroke::new(1.0, if over { t.c.border_strong } else { t.c.border }), StrokeKind::Inside); }
            _ if over => { p.rect_filled(q, round, t.c.row_hover); }
            Style::Row if n % 2 == 1 => { p.rect_filled(q, round, t.c.text.gamma_multiply(0.018)); }
            _ => {}
        }
        if on {
            p.rect(q, round, t.c.accent.gamma_multiply(0.22), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
        }
        let ink = if i.dim { t.c.faint } else { t.c.text };
        let ic = i.hue.map_or(if i.folder { t.c.folder } else { t.c.text_2 }, |h| t.hue(h));
        let ic = if i.dim { mix(ic, t.c.panel, 0.55) } else { ic };
        let mut cut = false;
        match style {
            Style::Row | Style::List => {
                let s = (r.height() - 5.0).min(self.size());
                let at = Rect::from_center_size(pos2(r.min.x + 5.0 + s / 2.0, r.center().y), vec2(s, s));
                self.picture(ui, at, i, ic, s * 0.78);
                let from = r.min.x + s + 11.0;
                if style == Style::Row {
                    let name = Rect::from_min_max(pos2(from, r.min.y), pos2(r.min.x + title - 6.0, r.max.y));
                    if !self.editing(ui, t, name, i, "title") {
                        cut = text(ui, name, &i.title, t.font(), ink, false);
                    }
                    let mut x = r.min.x + title;
                    for (k, w) in cols {
                        let c = Rect::from_min_size(pos2(x + 7.0, r.min.y), vec2(w - 12.0, r.height()));
                        x += w;
                        if c.max.x > ui.clip_rect().min.x && c.min.x < ui.clip_rect().max.x {
                            self.info(ui, t, c, k, i, over, now);
                        }
                    }
                } else {
                    // Infos stand at the right edge as long as there is room.
                    let mut x = r.max.x - 4.0;
                    for (k, w) in cols.iter().filter(|(k, _)| k.name != "about" && i.infos.contains_key(&k.name)) {
                        let w = self.wide_of(ui, t, k, i, now).min(*w);
                        if x - w < r.min.x + r.width() * 0.4 {
                            break;
                        }
                        self.info(ui, t, Rect::from_min_max(pos2(x - w, r.min.y), pos2(x, r.max.y)), k, i, over, now);
                        x -= w + 10.0;
                    }
                    let name = Rect::from_min_max(pos2(from, r.min.y), pos2(x, r.max.y));
                    if !self.editing(ui, t, name, i, "title") {
                        let g = line(ui, &i.title, t.font(), ink, name.width());
                        let w = g.size().x;
                        cut = g.elided;
                        put(ui.painter(), name, g, ink);
                        text(ui, name.with_min_x(name.min.x + w + 10.0), i.text("about"), t.small(), t.c.muted, false);
                    }
                }
            }
            Style::Icon => {
                let s = self.size();
                self.picture(ui, Rect::from_center_size(pos2(q.center().x, q.min.y + 6.0 + s / 2.0), vec2(s, s)), i, ic, s * 0.72);
                let name = Rect::from_min_max(pos2(q.min.x + 3.0, q.min.y + s + 9.0), q.max - vec2(3.0, 1.0));
                if !self.editing(ui, t, Rect::from_min_size(name.min, vec2(name.width(), t.row())), i, "title") {
                    let mut job = egui::text::LayoutJob::single_section(i.title.clone(), egui::TextFormat::simple(t.small(), ink));
                    job.halign = egui::Align::Center;
                    job.wrap = egui::text::TextWrapping { max_width: name.width(), max_rows: 2, break_anywhere: true, ..Default::default() };
                    let g = ui.painter().layout_job(job);
                    cut = g.elided;
                    ui.painter().galley(pos2(name.center().x, name.min.y), g, ink);
                }
            }
            Style::Tile => {
                let s = self.size().min(q.height() - 6.0);
                self.picture(ui, Rect::from_center_size(pos2(q.min.x + 5.0 + s / 2.0, q.center().y), vec2(s, s)), i, ic, s * 0.7);
                let x = q.min.x + s + 12.0;
                let h = t.size.text * 1.35;
                let lines: Vec<&(InfoKind, f32)> = cols.iter().filter(|(k, _)| i.infos.contains_key(&k.name)).take(((q.height() - h - 4.0) / (t.size.small * 1.5)).max(1.0) as usize).collect();
                let high = h + lines.len() as f32 * t.size.small * 1.5;
                let y = q.center().y - high / 2.0;
                let name = Rect::from_min_size(pos2(x, y), vec2(q.max.x - x - 5.0, h));
                if !self.editing(ui, t, name, i, "title") {
                    cut = text(ui, name, &i.title, t.font(), ink, false);
                }
                for (n, (k, _)) in lines.into_iter().enumerate() {
                    self.info(ui, t, Rect::from_min_size(pos2(x, y + h + n as f32 * t.size.small * 1.5), vec2(q.max.x - x - 5.0, t.size.small * 1.5)), k, i, over, now);
                }
            }
            Style::Card => {
                let free = self.kind_of_view() == ViewKind::Bricks;
                let s = if free { self.picture_high(ui, i, q.width() - 2.0) } else if self.kind_of_view() == ViewKind::Board { 0.0 } else { self.size() * 1.05 };
                if s > 0.0 {
                    let at = Rect::from_min_size(q.min + vec2(1.0, 1.0), vec2(q.width() - 2.0, s));
                    ui.painter().rect_filled(at, egui::CornerRadius { sw: 0, se: 0, ..t.round() }, mix(t.c.inset, i.hue.map_or(t.c.raised, |h| t.hue(h)), 0.18));
                    self.picture(ui, at.shrink(3.0), i, ic, (s * 0.5).min(64.0));
                }
                let mut y = q.min.y + s + 4.0;
                let name = Rect::from_min_size(pos2(q.min.x + 8.0, y), vec2(q.width() - 14.0, t.row() * 0.85));
                let small = s == 0.0 && !i.icon.is_empty();
                if small {
                    icons::paint(ui.painter(), pos2(name.min.x + 7.0, name.center().y), &i.icon, t.size.text * 1.15, ic);
                }
                let name = if small { name.with_min_x(name.min.x + 19.0) } else { name };
                if !self.editing(ui, t, name, i, "title") {
                    cut = text(ui, name, &i.title, t.strong(), ink, false);
                }
                y = name.max.y + 1.0;
                if free && !i.text("about").is_empty() {
                    let g = ui.painter().layout(i.text("about").chars().take(240).collect(), t.small(), t.c.text_2, q.width() - 16.0);
                    let h = g.size().y;
                    ui.painter().galley(pos2(q.min.x + 8.0, y), g, t.c.text_2);
                    y += h + 5.0;
                }
                for (k, _) in cols.iter().filter(|(k, _)| i.infos.contains_key(&k.name) && !(free && k.name == "about")) {
                    let line = Rect::from_min_size(pos2(q.min.x + 8.0, y), vec2(q.width() - 14.0, t.size.small * 1.5));
                    if line.max.y > q.max.y + 1.0 {
                        break;
                    }
                    self.info(ui, t, line, k, i, over, now);
                    y += t.size.small * 1.55;
                }
            }
        }
        if cut {
            resp.tip(&i.title);
        }
    }

    /// What the mouse does with a thing, whatever it looks like.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn behave(&mut self, ui: &Ui, cx: &mut Cx, resp: &Response, n: usize, i: &Item, cols: &[(InfoKind, f32)], row: Option<(Rect, f32)>) {
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, self.selected.contains(&i.id), &i.title));
        if resp.contains_pointer() {
            self.over = Some(i.clone());
        }
        let m = ui.input(|i| i.modifiers);
        if resp.clicked() {
            self.click(n, i, m.command, m.shift);
        }
        if resp.secondary_clicked() && !self.selected.contains(&i.id) {
            self.click(n, i, false, false);
        }
        if resp.middle_clicked() {
            self.did.push(Did::Open(i.clone(), How::Behind));
        }
        if resp.double_clicked() {
            // On an info that can be written, it is written.
            let mut on = None;
            if let (Some((r, title)), Some(p)) = (row, resp.interact_pointer_pos()) {
                let mut x = r.min.x + title;
                for (k, w) in cols {
                    if p.x >= x && p.x < x + w && k.edit && matches!(k.shown, Shown::Text | Shown::Code | Shown::Number(_) | Shown::Tags | Shown::Time | Shown::Duration) {
                        on = Some(k.name.clone());
                    }
                    x += w;
                }
            }
            match on {
                Some(k) => self.edit = Some(Edit { id: i.id.clone(), text: i.list(&k).join(", ").is_empty().then(|| match i.get(&k) { Json::Null => String::new(), j => plain(&j) }).unwrap_or_else(|| i.list(&k).join(", ")), info: k, fresh: true }),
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
        if let Some(p) = &i.picture && r.width() > 12.0 && let Some(tx) = self.pictures.borrow_mut().get(ui.ctx(), p, r.width().max(r.height())) {
            let s = tx.size_vec2();
            let k = (r.width() / s.x).min(r.height() / s.y);
            let at = Rect::from_center_size(r.center(), s * k);
            ui.painter().image(tx.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if i.dim { Color32::from_white_alpha(110) } else { Color32::WHITE });
            return;
        }
        icons::paint(ui.painter(), r.center(), if i.icon.is_empty() { if i.folder { "folder" } else { "file" } } else { &i.icon }, icon, c);
    }

    /// A field in the place of an info, while it is being written.
    fn editing(&mut self, ui: &mut Ui, t: &Theme, r: Rect, i: &Item, info: &str) -> bool {
        if self.edit.as_ref().is_none_or(|e| e.id != i.id || e.info != info) {
            return false;
        }
        let mut e = self.edit.take().unwrap();
        let r = Rect::from_center_size(r.center(), vec2(r.width().max(60.0), t.row()));
        let id = Id::unique(("explorer-edit", &e.id, &e.info));
        let typed = ui.scope_builder(UiBuilder::new().max_rect(r), |ui| Field::new(&mut e.text).id(id).wide(r.width()).focus(e.fresh).show(ui)).inner;
        if typed.has_focus() {
            e.fresh = false;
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
        let kind = self.source.infos(&self.ask.kind).into_iter().find(|k| k.name == e.info);
        let text = e.text.trim();
        let v = match kind.map(|k| k.shown) {
            Some(Shown::Tags) => json!(text.split([',', ' ']).map(|s| s.trim().trim_start_matches('#')).filter(|s| !s.is_empty()).collect::<Vec<_>>()),
            Some(Shown::Number(_) | Shown::Size | Shown::Progress) => metalcore::number::read(text).map_or(Json::Null, |n| json!(n)),
            _ if e.info == "title" && text.is_empty() => return,
            _ => json!(text),
        };
        self.did.push(Did::Set(vec![e.id], e.info, v));
    }

    fn wide_of(&self, ui: &Ui, t: &Theme, k: &InfoKind, i: &Item, now: &Now) -> f32 {
        match &k.shown {
            Shown::Stars => 74.0,
            Shown::Progress => 70.0,
            Shown::Flag | Shown::Color => 22.0,
            Shown::Keys => i.text(&k.name).split('+').map(|s| line(ui, s, t.small(), t.c.text, 90.0).size().x + 12.0).sum::<f32>() + 2.0,
            Shown::Tags => i.list(&k.name).iter().map(|s| line(ui, s, t.small(), t.c.text, 90.0).size().x + 14.0).sum::<f32>(),
            Shown::Choice(_) => line(ui, &k.say(&i.get(&k.name), now), t.small(), t.c.text, 200.0).size().x + 28.0,
            _ => line(ui, &k.say(&i.get(&k.name), now), t.small(), t.c.text, 300.0).size().x + 2.0,
        }
    }

    /// An info in its place.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn info(&mut self, ui: &mut Ui, t: &Theme, r: Rect, k: &InfoKind, i: &Item, over: bool, now: &Now) {
        if self.editing(ui, t, r, i, &k.name) {
            return;
        }
        let v = i.get(&k.name);
        let mid = r.center().y;
        let ink = if i.dim { t.c.faint } else { t.c.text_2 };
        let set = |s: &mut Explorer, v: Json| {
            let ids = if s.selected.contains(&i.id) { s.selected.iter().cloned().collect() } else { vec![i.id.clone()] };
            s.did.push(Did::Set(ids, k.name.clone(), v));
        };
        match &k.shown {
            Shown::Stars => {
                let n = v.as_f64().unwrap_or(0.0).round() as i64;
                let q = Rect::from_min_max(pos2(r.min.x - 2.0, r.min.y), pos2(r.min.x + 72.0, r.max.y));
                let resp = (k.edit && over).then(|| ui.interact(q, Id::unique(("stars", &i.id, &k.name)), Sense::click()));
                let at = resp.as_ref().and_then(|r| r.hover_pos()).map(|p| ((p.x - r.min.x) / 14.0).floor() as i64 + 1);
                if n > 0 || at.is_some() || over && k.edit {
                    for s in 1..=5 {
                        metalcore::toggle::star(ui, pos2(r.min.x + 6.0 + (s - 1) as f32 * 14.0, mid), 6.2, if s <= at.unwrap_or(n) { t.c.star } else { t.c.star_off });
                    }
                }
                if let (Some(resp), Some(at)) = (resp, at) && resp.clicked() {
                    set(self, json!(if at == n { 0 } else { at.clamp(0, 5) }));
                }
            }
            Shown::Flag => {
                let on = v.as_bool().unwrap_or(false);
                let q = Rect::from_center_size(pos2(r.min.x + 9.0, mid), vec2(17.0, 17.0));
                if k.edit {
                    let resp = ui.interact(q.expand(2.0), Id::unique(("flag", &i.id, &k.name)), Sense::click());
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
                    x += chip_at(ui, t, pos2(x, mid), "", &s, Some(hue_of(s.split('/').next().unwrap_or(&s))), r.max.x - x) + 3.0;
                }
            }
            Shown::Keys => caps(ui, t, r, i.text(&k.name)),
            Shown::Color => {
                if let Some(c) = v.as_str().and_then(metalcore::theme::parse) {
                    ui.painter().rect(Rect::from_center_size(pos2(r.min.x + 9.0, mid), vec2(18.0, 13.0)), 3.0, c, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
                    text(ui, r.with_min_x(r.min.x + 24.0), v.as_str().unwrap_or(""), t.small(), ink, false);
                }
            }
            Shown::Progress => {
                if let Some(p) = v.as_f64() {
                    let b = Rect::from_center_size(r.center(), vec2(r.width(), 6.0));
                    ui.painter().rect_filled(b, 3.0, t.c.inset);
                    ui.painter().rect_filled(b.with_max_x(b.min.x + b.width() * p.clamp(0.0, 1.0) as f32), 3.0, if p >= 1.0 { t.c.done } else { t.c.progress });
                }
            }
            Shown::Choice(all) => {
                let mut x = r.min.x;
                for v in match &v { Json::Array(a) => a.clone(), Json::Null => vec![], j => vec![j.clone()] } {
                    let s = plain(&v);
                    let c = all.iter().find(|c| c.0 == s);
                    x += chip_at(ui, t, pos2(x, mid), c.map_or("", |c| &c.2), c.map_or(s.as_str(), |c| &c.1), c.and_then(|c| c.3), r.max.x - x) + 3.0;
                }
            }
            s => {
                let right = matches!(s, Shown::Number(_) | Shown::Size | Shown::Duration) && r.width() < 200.0 && self.kind_of_view() == ViewKind::Table;
                let font = if matches!(s, Shown::Code) { t.mono() } else if self.kind_of_view() == ViewKind::Table { t.font() } else { t.small() };
                if k.name == "folder" {
                    path_in(ui, r, v.as_str().unwrap_or(""), font, ink);
                    return;
                }
                text(ui, r, &k.say(&v, now).replace('\n', " "), font, ink, right);
            }
        }
    }

    // ---- Menus.

    fn item_menu(&mut self, resp: &Response, i: &Item) {
        let mut did: Vec<Did> = vec![];
        let mut rename = false;
        let mut tags = false;
        let infos = self.source.infos(&self.ask.kind);
        let has = |n: &str| infos.iter().any(|k| k.name == n && k.edit);
        let actions = self.actions.clone();
        let mut t = vec![];
        pop::context_menu(resp, |ui| {
            t = if self.selected.contains(&i.id) { self.selected.iter().filter_map(|id| self.source.get(id)).collect() } else { vec![i.clone()] };
            pop::menu_title(ui, &if t.len() > 1 { format!("{} things", t.len()) } else { i.title.clone() });
            let mut act = |name: &str| did.push(Did::Act(name.into(), t.clone()));
            if pop::menu_item(ui, "arrow-up-right", "Open", "E").clicked() { act("\u{0}open") }
            if pop::menu_item(ui, "square-plus", "Open in a new tab", "Ctrl+E").clicked() { act("\u{0}tab") }
            if pop::menu_item(ui, "columns-2", "Open beside", "").clicked() { act("\u{0}beside") }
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
            if pop::menu_item(ui, "pencil", "Rename", "F2").clicked() { rename = true }
            if pop::menu_item(ui, "copy-plus", "Duplicate", "Ctrl+D").clicked() { act("duplicate") }
            if has("tags") && pop::menu_item(ui, "tag", "Tags…", "T").clicked() { tags = true }
            if has("rating") {
                let mut n = i.number("rating").unwrap_or(0.0) as u32;
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if metalcore::toggle::rate(ui, &mut n, 5).clicked() {
                        did.push(Did::Set(t.iter().map(|i| i.id.clone()).collect(), "rating".into(), json!(n)));
                        pop::close(ui.ctx());
                    }
                });
            }
            let mut act = |name: &str| did.push(Did::Act(name.into(), t.clone()));
            pop::menu_line(ui);
            if pop::menu_item(ui, "scissors", "Cut", "Ctrl+X").clicked() { act("cut") }
            if pop::menu_item(ui, "copy", "Copy", "Ctrl+C").clicked() { act("copy") }
            if pop::menu_item(ui, "clipboard-paste", "Paste", "Ctrl+V").clicked() { act("paste") }
            pop::menu_line(ui);
            if pop::menu_danger(ui, "trash-2", "Delete", "X").clicked() { act("delete") }
        });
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
            self.edit = Some(Edit { id: i.id.clone(), info: "title".into(), text: i.title.clone(), fresh: true });
        }
        if tags {
            self.edit = Some(Edit { id: i.id.clone(), info: "tags".into(), text: i.list("tags").join(", "), fresh: true });
        }
    }

    /// The menu of an empty place.
    fn ground_menu(&mut self, resp: &Response) {
        let infos = self.source.infos(&self.ask.kind);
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

    // ---- A tree.

    fn tree(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        // What is seen: folders, and below the open ones what is in them.
        enum Line { Fold(crate::item::Fold), Item(Item) }
        let cols = self.columns();
        let tree = self.ask.tree;
        let searching = !self.ask.find.trim().is_empty() || self.active_filters() > 0;
        let mut lines: Vec<(usize, Line)> = vec![];
        let base = self.full_ask();
        fn go(e: &mut Explorer, base: &crate::source::Ask, tree: Tree, at: &str, depth: usize, lines: &mut Vec<(usize, Line)>, now: &Now, searching: bool) {
            if depth > 24 || lines.len() > 20000 {
                return;
            }
            for f in e.source.below(tree, at) {
                let open = e.open_folds.contains(&f.path) || searching;
                let path = f.path.clone();
                let mark = lines.len();
                lines.push((depth, Line::Fold(f)));
                if open {
                    go(e, base, tree, &path, depth + 1, lines, now, searching);
                }
                // While searching, folders without a hit aren't there.
                if searching && lines.len() == mark + 1 {
                    lines.pop();
                }
            }
            if !e.inside.contains_key(at) {
                let a = crate::source::Ask { at: at.into(), levels: Some(0), group: vec![], ..base.clone() };
                let f = e.source.find(&a, now);
                e.inside.insert(at.into(), f);
            }
            let f = e.inside[at].clone();
            lines.extend(f.rows(0..2000).into_iter().filter(|i| !i.folder).map(|i| (depth, Line::Item(i))));
        }
        go(self, &base, tree, &self.ask.at.clone(), 0, &mut lines, now, searching);
        let high = (self.size() * 1.1).max(t.row());
        self.lay = Lay::default();
        ScrollArea::vertical().id_salt("tree").auto_shrink(false).show_viewport(ui, |ui, seen| {
            let wide = ui.available_width() - 8.0;
            ui.set_min_size(vec2(wide, lines.len() as f32 * high + 30.0));
            let o = ui.min_rect().min;
            let bg = ui.interact(Rect::from_min_size(o, vec2(wide, (lines.len() as f32 * high + 30.0).max(seen.height()))), ui.scope_id().with("ground"), Sense::click());
            if bg.clicked() {
                self.selected.clear();
                self.did.push(Did::Picked);
            }
            self.ground_menu(&bg);
            self.drop_on(cx, &bg);
            let from = (seen.min.y / high).floor().max(0.0) as usize;
            let to = ((seen.max.y / high).ceil().max(0.0) as usize).min(lines.len());
            for (n, (depth, l)) in lines.iter().enumerate().take(to).skip(from) {
                let r = Rect::from_min_size(o + vec2(*depth as f32 * 17.0, n as f32 * high), vec2(wide - *depth as f32 * 17.0, high));
                for d in 0..*depth {
                    ui.painter().vline((o.x + d as f32 * 17.0 + 8.5).round() + 0.5, r.y_range(), Stroke::new(1.0, mix(t.c.panel, t.c.border, 0.7)));
                }
                match l {
                    Line::Fold(f) => { self.fold(ui, cx, t, r, tree, f, true); }
                    Line::Item(i) => {
                        let r = r.with_min_x(r.min.x + 14.0);
                        self.one(ui, cx, t, now, Style::List, r, usize::MAX - n, i, &cols, 0.0);
                    }
                }
            }
        });
    }

    /// A folder, a tag or a context in a tree. `inline`: a click opens it; otherwise it is where one goes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fold(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, r: Rect, tree: Tree, f: &crate::item::Fold, inline: bool) -> Response {
        let resp = ui.interact(r.shrink2(vec2(0.0, 0.5)), Id::unique(("fold", ui.scope_id(), tree as usize, &f.path)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        let open = self.open_folds.contains(&f.path);
        let here = !inline && self.ask.tree == tree && self.ask.at == f.path;
        if here || resp.hovered() {
            ui.painter().rect(r.shrink2(vec2(0.0, 0.5)), t.round_small(), if here { t.c.accent.gamma_multiply(0.2) } else { t.c.row_hover }, Stroke::new(1.0, if here { t.c.accent } else { Color32::TRANSPARENT }), StrokeKind::Inside);
        }
        let arrow = Rect::from_min_size(r.min, vec2(17.0, r.height()));
        let deeper = f.deeper || inline;
        if deeper {
            icons::paint(ui.painter(), arrow.center(), if open { "chevron-down" } else { "chevron-right" }, t.size.text, t.c.muted);
        }
        let c = f.hue.map_or(if tree == Tree::Folders { t.c.folder } else { t.hue(hue_of(&f.title)) }, |h| t.hue(h));
        icons::paint(ui.painter(), pos2(r.min.x + 26.0, r.center().y), if open && f.icon == "folder" { "folder-open" } else { &f.icon }, t.size.text * 1.15, c);
        let count = f.count.map_or(String::new(), |c| c.to_string());
        let w = line(ui, &count, t.small(), t.c.faint, 60.0).size().x;
        text(ui, r.with_max_x(r.max.x - 5.0), &count, t.small(), t.c.faint, true);
        let cut = text(ui, Rect::from_min_max(pos2(r.min.x + 37.0, r.min.y), pos2(r.max.x - w - 10.0, r.max.y)), &f.title, t.font(), t.c.text, false);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, true, &f.title));
        let on_arrow = resp.interact_pointer_pos().is_some_and(|p| arrow.contains(p));
        if resp.clicked() {
            if inline || on_arrow && deeper {
                if !self.open_folds.remove(&f.path) {
                    self.open_folds.insert(f.path.clone());
                }
            } else {
                self.go_in(tree, if here { "" } else { &f.path });
            }
        }
        if resp.double_clicked() && !on_arrow && !inline {
            self.open_folds.insert(f.path.clone());
            self.go_in(tree, &f.path);
        }
        if cx.over(&resp, &["items", "files"]).is_some() {
            ui.painter().rect_stroke(r, t.round_small(), Stroke::new(2.0, t.c.accent), StrokeKind::Inside);
        }
        if let Some(l) = cx.dropped(&resp, &["items", "files"]) {
            if l.kind == "items" && l.items.iter().all(|i| self.source.get(i).is_some()) {
                let copy = ui.input(|i| i.modifiers.command) || tree != Tree::Folders;
                self.did.push(Did::Move(l.items, tree, f.path.clone(), copy));
            } else {
                self.did.push(Did::Dropped(l, tree, f.path.clone()));
            }
        }
        cx.drag(&resp, || Load { kind: tree.info().into(), icon: f.icon.clone(), text: f.title.clone(), items: vec![f.path.clone()], with: Json::Null });
        let (folders, path) = (self.folders && tree == Tree::Folders, f.path.clone());
        let mut did = None;
        pop::context_menu(&resp, |ui| {
            pop::menu_title(ui, &f.title);
            if pop::menu_item(ui, "folder-search", "Show only this", "").clicked() { did = Some(0) }
            if folders {
                if pop::menu_item(ui, "folder-plus", "New folder in it", "").clicked() { did = Some(1) }
                if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() { did = Some(2) }
            }
            if pop::menu_item(ui, "copy", "Copy its path", "").clicked() { did = Some(3) }
        });
        match did {
            Some(0) => self.go_in(tree, &path),
            Some(1) => self.did.push(Did::NewFolder(tree, path)),
            Some(2) => self.did.push(Did::Act("delete".into(), vec![Item::new("folder", path.clone(), f.title.clone(), "folder")])),
            Some(3) => self.did.push(Did::Act("copy-text".into(), vec![Item { title: path, ..Default::default() }])),
            _ => {}
        }
        if cut { resp.tip(&f.title) } else { resp }
    }

    pub fn go_in(&mut self, tree: Tree, path: &str) {
        self.ask.tree = tree;
        self.ask.at = path.into();
        self.only_here = false;
        if self.one_level && tree == Tree::Folders {
            self.ask.levels = (!path.is_empty()).then_some(0);
        }
        self.at_edit = None;
        self.did.push(Did::Changed);
    }

    // ---- A board.

    fn board(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        let cols = self.columns();
        let kind = self.group_info(0);
        let mut groups: Vec<Group> = self.found.as_ref().unwrap().groups().to_vec();
        // All values of a choice have a column, also those that nothing has.
        if let Some(Shown::Choice(all)) = kind.as_ref().map(|k| &k.shown) {
            let mut l: Vec<Group> = all.iter().map(|c| groups.iter().find(|g| plain(&g.value) == c.0).cloned().unwrap_or(Group { title: c.1.clone(), value: json!(c.0), ..Default::default() })).collect();
            l.extend(groups.into_iter().filter(|g| !all.iter().any(|c| c.0 == plain(&g.value))));
            groups = l;
        }
        let w = (self.size() * 1.6 + 40.0).clamp(150.0, 420.0);
        let high = ui.available_height() - 12.0;
        self.lay = Lay::default();
        let shown: Vec<(InfoKind, f32)> = cols.into_iter().filter(|(k, _)| kind.as_ref().is_none_or(|x| x.name != k.name)).collect();
        ScrollArea::horizontal().id_salt("board").auto_shrink(false).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for g in &groups {
                    let (r, _) = ui.allocate_exact_size(vec2(w, high), Sense::hover());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let resp = ui.interact(r, ui.scope_id().with(("column", &g.title)), Sense::click());
                    let hue = kind.as_ref().and_then(|k| match &k.shown { Shown::Choice(l) => l.iter().find(|c| c.0 == plain(&g.value)).and_then(|c| c.3), _ => Some(hue_of(&g.title)) });
                    let into = cx.over(&resp, &["items"]).is_some() && kind.as_ref().is_some_and(|k| k.edit);
                    ui.painter().rect(r, t.round(), mix(t.c.panel, t.c.inset, 0.5), Stroke::new(if into { 2.0 } else { 1.0 }, if into { t.c.accent } else { t.c.border }), StrokeKind::Inside);
                    let head = Rect::from_min_size(r.min, vec2(w, t.row() * 1.15)).shrink(1.0);
                    ui.painter().rect_filled(head, egui::CornerRadius { sw: 0, se: 0, ..t.round() }, hue.map_or(t.c.raised, |h| mix(t.c.raised, t.hue(h), 0.3)));
                    text(ui, head.shrink2(vec2(8.0, 0.0)), if g.title.is_empty() { "None" } else { &g.title }, t.strong(), t.c.text_strong, false);
                    text(ui, head.shrink2(vec2(8.0, 0.0)), &g.count.to_string(), t.small(), t.c.text_2, true);
                    let inner = Rect::from_min_max(pos2(r.min.x + 2.0, head.max.y + 2.0), r.max - vec2(2.0, 3.0));
                    ui.scope_builder(UiBuilder::new().id_salt(("cards", &g.title)).max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for k in 0..g.count.min(300) {
                                let Some(i) = self.row(g.start + k) else { break };
                                let h = t.row() + shown.iter().filter(|(k, _)| i.infos.contains_key(&k.name)).count() as f32 * t.size.small * 1.55 + 12.0;
                                let (r, _) = ui.allocate_exact_size(vec2(inner.width() - 2.0, h), Sense::hover());
                                if ui.is_rect_visible(r) {
                                    self.one(ui, cx, t, now, Style::Card, r, g.start + k, &i, &shown, 0.0);
                                }
                            }
                        });
                    });
                    if let (Some(l), Some(k)) = (cx.dropped(&resp, &["items"]), &kind) && k.edit {
                        self.did.push(Did::Set(l.items, k.name.clone(), g.value.clone()));
                    }
                }
            });
        });
    }

    // ---- Lanes.

    /// The info that says when something is, or begins.
    fn time_info(&self) -> Option<String> {
        self.view().x.or_else(|| self.source.infos(&self.ask.kind).into_iter().find(|k| k.shown == Shown::Time).map(|k| k.name))
    }

    fn lanes_view(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        let Some(from) = self.time_info() else {
            metalcore::show::nothing(ui, "chart-gantt", "Lanes need a time", "Choose in the View section which info says when a thing begins.");
            return;
        };
        let v = self.view();
        let to = v.y.first().cloned().unwrap_or("duration".into());
        let infos = self.source.infos(&self.ask.kind);
        let color = v.color.clone();
        let l = self.all(20000);
        let groups = self.found.as_ref().unwrap().groups();
        let span = |i: &Item, n: usize| -> Option<Span> {
            let a = local_us(&i.get(&from), now)?;
            let b = match i.get(&to) {
                Json::Number(n) => a + n.as_f64()? * 1e6,
                Json::Null => a + 60e6,
                j => local_us(&j, now).unwrap_or(a + 60e6),
            };
            let hue = i.hue.or(color.as_ref().map(|c| hue_of(&plain(&i.get(c))))).unwrap_or(hue_of(&i.kind));
            Some(Span { id: n as u64, from: a, to: b, text: i.title.clone(), icon: i.icon.clone(), color: t.hue(hue), about: i.text("about").chars().take(160).collect(), faint: i.dim, ..Default::default() })
        };
        let lanes: Vec<Lane> = if groups.is_empty() {
            vec![Lane { title: "All".into(), spans: l.iter().enumerate().filter_map(|(n, i)| span(i, n)).collect(), ..Default::default() }]
        } else {
            groups.iter().map(|g| Lane { title: if g.title.is_empty() { "None".into() } else { g.title.clone() }, spans: (g.start..(g.start + g.count).min(l.len())).filter_map(|n| span(&l[n], n)).collect(), ..Default::default() }).collect()
        };
        let ends = lanes.iter().flat_map(|l| &l.spans).fold((f64::MAX, f64::MIN), |(a, b), s| (a.min(s.from), b.max(s.to)));
        if ends.0 > ends.1 {
            metalcore::show::nothing(ui, "chart-gantt", "Nothing here has a time", "");
            return;
        }
        let room = (ends.1 - ends.0).max(3600e6) * 0.03;
        let all = (ends.0 - room, ends.1 + room);
        let mut view = self.lanes.unwrap_or(all);
        let edit = infos.iter().any(|k| k.name == from && k.edit);
        let chosen = self.active.as_ref().and_then(|a| l.iter().position(|i| i.id == a.id)).map(|n| n as u64);
        let did = ScrollArea::vertical().id_salt("lanes").auto_shrink(false).show(ui, |ui| {
            let mut w = Lanes::new("explorer", &lanes, &mut view, all).now(local_now(now)).chosen(chosen);
            if edit {
                w = w.edit(300e6);
            }
            w.share().show(ui).did
        }).inner;
        self.lanes = Some(view);
        let _ = cx;
        match did {
            Some(LaneDid::Clicked { id, .. } | LaneDid::Menu { id, .. }) => if let Some(i) = l.get(id as usize) { self.click(id as usize, i, ui.input(|i| i.modifiers.command), false) },
            Some(LaneDid::Double { id, .. }) => if let Some(i) = l.get(id as usize) { self.did.push(Did::Open(i.clone(), How::Best)) },
            Some(LaneDid::Changed { id, from: a, to: b, .. }) => if let Some(i) = l.get(id as usize) {
                self.did.push(Did::Set(vec![i.id.clone()], from, json!(wall_text(a))));
                self.did.push(Did::Set(vec![i.id.clone()], to.clone(), if i.get(&to).is_number() { json!(((b - a) / 1e6).round()) } else { json!(wall_text(b)) }));
            },
            _ => {}
        }
    }

    // ---- Graphs.

    fn graph(&mut self, ui: &mut Ui, t: &Theme, now: &Now, kind: ViewKind) {
        let v = self.view();
        let l = self.all(50000);
        let infos = self.source.infos(&self.ask.kind);
        let info = |n: &str| infos.iter().find(|k| k.name == n);
        let title = |n: &str| if n == "count" { "How many".to_string() } else { let (how, k) = how_of(n); let k = info(k).map_or(crate::explorer::pretty(k), |k| k.title.clone()); if how.is_empty() || how == "sum" { k } else { format!("{k} ({how})") } };
        let ys: Vec<String> = if v.y.is_empty() { vec!["count".into()] } else { v.y.clone() };
        let y = ys[0].clone();
        let first = |i: &Item, n: &str| match i.get(n) { Json::Array(a) => a.first().cloned().unwrap_or(Json::Null), j => j };
        let say = |n: &str, j: &Json| { let s = info(n).map_or_else(|| plain(j), |k| k.say(j, now)); if j.is_null() || s.is_empty() { "None".to_string() } else { s } };
        let hue = |n: &str, s: &Json| info(n).and_then(|k| match &k.shown { Shown::Choice(l) => l.iter().find(|c| c.0 == plain(s)).and_then(|c| c.3), _ => None }).unwrap_or(hue_of(&plain(s)));
        let high = ui.available_height() - 8.0;
        let mut only: Option<(String, Json)> = None;
        match kind {
            ViewKind::Lines | ViewKind::Bars => {
                let x = v.x.clone().or_else(|| self.time_info()).or_else(|| v.group.first().cloned()).unwrap_or("kind".into());
                let time = info(&x).is_some_and(|k| k.shown == Shown::Time);
                let split = v.color.clone();
                let keys: Vec<String> = { let mut k: Vec<String> = vec![]; if let Some(c) = &split { for i in &l { let s = say(c, &first(i, c)); if !k.contains(&s) && k.len() < 24 { k.push(s) } } } else { k = ys.clone() } k };
                let color = |n: usize| match &split { Some(c) => l.iter().map(|i| first(i, c)).find(|j| say(c, j) == keys[n]).map_or(t.c.accent, |j| t.hue(hue(c, &j))), None => t.hue([210.0, 140.0, 35.0, 280.0, 0.0, 180.0][n % 6]) };
                let mut names: Vec<String> = vec![];
                let mut at: Vec<(Option<f64>, usize)> = vec![];
                let times: Vec<Option<f64>> = if time { l.iter().map(|i| local_us(&i.get(&x), now)).collect() } else { vec![] };
                let ends = times.iter().flatten().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                const DAY: f64 = 86400e6;
                let days = (ends.1 - ends.0) / DAY;
                let step = |us: f64| {
                    let d = (us / DAY).floor() as i64;
                    if days <= 2.0 { (us / 3600e6).floor() * 3600e6 } else if days <= 92.0 { d as f64 * DAY } else if days <= 800.0 { (d - graph::weekday(d) as i64) as f64 * DAY } else { let (y, m, _) = graph::civil(d); graph::days(y, m, 1) as f64 * DAY }
                };
                if !time {
                    let mut seen: Vec<(Json, usize)> = vec![];
                    for i in &l { let j = first(i, &x); match seen.iter_mut().find(|s| s.0 == j) { Some(s) => s.1 += 1, None => seen.push((j, 1)) } }
                    if let Some(Shown::Choice(c)) = info(&x).map(|k| &k.shown) { seen.sort_by_key(|s| c.iter().position(|c| c.0 == plain(&s.0)).unwrap_or(99)) } else if seen.iter().all(|s| s.0.is_number()) { seen.sort_by(|a, b| a.0.as_f64().unwrap().total_cmp(&b.0.as_f64().unwrap())) } else { seen.sort_by(|a, b| b.1.cmp(&a.1)) }
                    names = seen.iter().take(40).map(|s| say(&x, &s.0)).collect();
                }
                for (n, i) in l.iter().enumerate() {
                    let place = if time { times[n].map(step) } else { names.iter().position(|s| *s == say(&x, &first(i, &x))).map(|p| p as f64) };
                    at.push((place, split.as_ref().map_or(0, |c| keys.iter().position(|k| *k == say(c, &first(i, c))).unwrap_or(0))));
                }
                let series: Vec<Series> = keys.iter().enumerate().map(|(n, name)| {
                    let mut m: std::collections::BTreeMap<i64, Vec<f64>> = Default::default();
                    let of = if split.is_some() { &y } else { &ys[n] };
                    for (i, (p, s)) in l.iter().zip(&at) {
                        if let Some(p) = p.filter(|_| split.is_none() || *s == n) {
                            let (_, k) = how_of(of);
                            if of == "count" { m.entry(p as i64).or_default().push(1.0) } else if let Some(v) = i.number(k) { m.entry(p as i64).or_default().push(v) }
                        }
                    }
                    Series::new(if split.is_some() { name.clone() } else { title(name) }, color(n), m.into_iter().map(|(x, v)| [x as f64, sum_of(how_of(of).0, &v)]).collect())
                }).collect();
                let stacked = v.together == Some(umodo_formats::types::info::Together::Stacked) || split.is_some() && kind == ViewKind::Bars;
                let yk = info(how_of(&y).1).cloned();
                let write = move |v: f64| yk.as_ref().map_or_else(|| graph::short(v, v.abs() / 100.0), |k| match k.shown { Shown::Duration | Shown::Size => k.say(&json!(v), now), _ => graph::short(v, v.abs() / 100.0) });
                let mut g = Graph::new("explorer", &series).form(match (kind == ViewKind::Bars, stacked) { (true, true) => Form::Pile, (true, false) => Form::Bars, (false, true) => Form::Stack, _ => Form::Line }).names(&names).high((high - t.row()).max(80.0)).say(&write);
                if time {
                    g = g.time();
                }
                let done = g.show(ui);
                if let Some((s, p)) = done.clicked && !time && let Some(n) = names.get(series[s].points[p][0] as usize) {
                    only = l.iter().map(|i| first(i, &x)).find(|j| say(&x, j) == *n).map(|j| (x.clone(), j));
                }
            }
            ViewKind::Bubbles => {
                let nums: Vec<&InfoKind> = infos.iter().filter(|k| matches!(k.shown, Shown::Number(_) | Shown::Size | Shown::Stars | Shown::Duration | Shown::Progress)).collect();
                let x = v.x.clone().or(nums.first().map(|k| k.name.clone())).unwrap_or("rating".into());
                let y = v.y.first().cloned().or(nums.get(1).map(|k| k.name.clone())).unwrap_or(x.clone());
                let time = info(&x).is_some_and(|k| k.shown == Shown::Time);
                let keep: Vec<(usize, Bubble)> = l.iter().enumerate().filter_map(|(n, i)| Some((n, Bubble { name: i.title.clone(), x: if time { local_us(&i.get(&x), now)? } else { i.number(&x)? }, y: i.number(&y)?, size: v.dot.as_ref().and_then(|d| i.number(d)).unwrap_or(1.0), color: t.hue(v.color.as_ref().map_or(i.hue.unwrap_or(210.0), |c| hue(c, &first(i, c)))) }))).take(3000).collect();
                let b: Vec<Bubble> = keep.iter().map(|k| k.1.clone()).collect();
                if let Some(n) = graph::bubbles(ui, "explorer", &b, time, (&title(&x), &title(&y)), high) {
                    self.click(keep[n].0, &l[keep[n].0], false, false);
                }
            }
            ViewKind::Treemap | ViewKind::Pie => {
                let by: Vec<String> = if !v.group.is_empty() { v.group.iter().map(|g| g.trim_end_matches(" desc").to_string()).collect() } else { vec![v.color.clone().unwrap_or("kind".into())] };
                let groups = self.found.as_ref().unwrap().groups();
                let value = |r: &[Item]| if y == "count" { r.len() as f64 } else { sum_of(how_of(&y).0, &r.iter().filter_map(|i| i.number(how_of(&y).1)).collect::<Vec<_>>()) };
                let share = |g: &Group, level: usize| Share { name: if g.title.is_empty() { "None".into() } else { g.title.clone() }, value: value(&l[g.start.min(l.len())..(g.start + g.count).min(l.len())]), color: t.hue(by.get(level).map_or(210.0, |b| hue(b, &g.value))), parts: vec![] };
                let shares: Vec<Share> = if groups.is_empty() {
                    l.iter().take(400).map(|i| Share { name: i.title.clone(), value: if y == "count" { 1.0 } else { i.number(how_of(&y).1).unwrap_or(0.0) }, color: t.hue(i.hue.unwrap_or(hue_of(&i.title))), parts: vec![] }).collect()
                } else {
                    groups.iter().map(|g| Share { parts: if g.groups.is_empty() && kind == ViewKind::Treemap { l[g.start.min(l.len())..(g.start + g.count).min(l.len())].iter().take(80).map(|i| Share { name: i.title.clone(), value: if y == "count" { 1.0 } else { i.number(how_of(&y).1).unwrap_or(0.0) }, color: t.hue(i.hue.unwrap_or(hue_of(&i.title))), parts: vec![] }).collect() } else { g.groups.iter().map(|g| share(g, 1)).collect() }, ..share(g, 0) }).collect()
                };
                let unit = title(&y);
                let hit = if kind == ViewKind::Treemap { graph::treemap(ui, "explorer", &shares, &unit, high) } else {
                    ui.horizontal_top(|ui| {
                        let hit = graph::rings(ui, "explorer", &shares, high.min(ui.available_width() * 0.66).max(80.0), "In all", &|v| graph::short(v, v.abs() / 100.0));
                        ui.vertical(|ui| {
                            let sum: f64 = shares.iter().map(|s| s.value).sum();
                            for s in shares.iter().take(20) {
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(10.0, t.row() * 0.8), Sense::hover());
                                    ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(9.0, 9.0)), 2.0, s.color);
                                    ui.ent("", &format!("{}  {:.0} %", s.name, s.value / sum.max(1e-9) * 100.0));
                                });
                            }
                        });
                        hit
                    }).inner
                };
                if let Some(p) = hit && let Some(g) = groups.get(p[0]) {
                    only = Some((by[0].clone(), g.value.clone()));
                }
            }
            ViewKind::HeatMap => {
                let x = v.x.clone().or_else(|| self.time_info()).unwrap_or("kind".into());
                if info(&x).is_some_and(|k| k.shown == Shown::Time) {
                    let mut m: std::collections::HashMap<i64, Vec<f64>> = Default::default();
                    for i in &l {
                        if let Some(us) = local_us(&i.get(&x), now) {
                            let v = if y == "count" { Some(1.0) } else { i.number(how_of(&y).1) };
                            m.entry((us / 86400e6).floor() as i64).or_default().extend(v);
                        }
                    }
                    let last = m.keys().max().copied().unwrap_or(0).max(((local_now(now)) / 86400e6) as i64);
                    let first = m.keys().min().copied().unwrap_or(last).max(last - 7 * 104).min(last - 7 * 20);
                    let cell = ((ui.available_width() - 50.0) / ((last - first) as f32 / 7.0 + 2.0)).clamp(8.0, 22.0);
                    let k = info(how_of(&y).1).cloned();
                    ScrollArea::horizontal().id_salt("heat").show(ui, |ui| {
                        graph::heat_days(ui, "explorer", first, last, &|d| m.get(&d).map(|v| sum_of(how_of(&y).0, v)), t.c.accent, cell, &|v| format!("{}: {}", title(&y), k.as_ref().map_or_else(|| graph::short(v, 0.01), |k| k.say(&json!(v), now))))
                    });
                } else {
                    let other = v.color.clone().or(v.group.first().cloned()).unwrap_or("kind".into());
                    let list = |n: &str| { let mut k: Vec<String> = vec![]; for i in &l { let s = say(n, &first(i, n)); if !k.contains(&s) && k.len() < 60 { k.push(s) } } k.sort(); k };
                    let (cs, rs) = (list(&x), list(&other));
                    let mut m: std::collections::HashMap<(usize, usize), Vec<f64>> = Default::default();
                    for i in &l {
                        if let (Some(c), Some(r)) = (cs.iter().position(|s| *s == say(&x, &first(i, &x))), rs.iter().position(|s| *s == say(&other, &first(i, &other)))) {
                            m.entry((c, r)).or_default().extend(if y == "count" { Some(1.0) } else { i.number(how_of(&y).1) });
                        }
                    }
                    let cell = ((ui.available_width() - 130.0) / cs.len().max(1) as f32).clamp(14.0, 40.0);
                    graph::heat(ui, "explorer", &cs, &rs, &|c, r| Some(m.get(&(c, r)).map_or(0.0, |v| sum_of(how_of(&y).0, v))), t.c.accent, cell, &|c, r, v| (format!("{} · {}", cs[c], rs[r]), format!("{}: {}", title(&y), graph::short(v, 0.01))));
                }
            }
            _ => {
                let few: Vec<&Item> = l.iter().take(300).collect();
                let nodes: Vec<Node> = few.iter().map(|i| Node { name: i.title.clone(), icon: i.icon.clone(), color: t.hue(v.color.as_ref().map_or(i.hue.unwrap_or(hue_of(&i.kind)), |c| hue(c, &first(i, c)))), size: v.dot.as_ref().and_then(|d| i.number(d)).unwrap_or(0.35) as f32 }).collect();
                let mut links = vec![];
                for (n, i) in few.iter().enumerate() {
                    for to in i.list("links").iter().chain(&i.list("children")) {
                        if let Some(k) = few.iter().position(|x| x.id == *to || x.title == *to) {
                            links.push((n, k));
                        }
                    }
                }
                if links.is_empty() {
                    // Things with the same first tag, or in the same folder, belong together.
                    let mut last: std::collections::HashMap<String, usize> = Default::default();
                    for (n, i) in few.iter().enumerate() {
                        let k = i.list("tags").into_iter().next().unwrap_or(i.at.clone());
                        if !k.is_empty() && let Some(m) = last.insert(k, n) {
                            links.push((m, n));
                        }
                    }
                }
                if let Some(n) = graph::nodes(ui, "explorer", &nodes, &links, high) {
                    self.click(n, few[n], false, false);
                }
            }
        }
        // A click on a part shows only that.
        if let Some((k, v)) = only {
            self.ask.values.retain(|x| x.0 != k);
            self.ask.values.push((k, vec![plain(&v)]));
            self.did.push(Did::Changed);
        }
        let _ = PAGE;
    }
}

/// "avg rating" is the average of the ratings; "rating" is their sum.
fn how_of(s: &str) -> (&str, &str) {
    match s.split_once(' ') {
        Some((h @ ("avg" | "sum" | "max" | "min" | "last"), k)) => (h, k),
        _ => ("", s),
    }
}

fn sum_of(how: &str, v: &[f64]) -> f64 {
    match how {
        _ if v.is_empty() => 0.0,
        "avg" => v.iter().sum::<f64>() / v.len() as f64,
        "max" => v.iter().copied().fold(f64::MIN, f64::max),
        "min" => v.iter().copied().fold(f64::MAX, f64::min),
        "last" => *v.last().unwrap(),
        _ => v.iter().sum(),
    }
}

/// "2026-11-18T14:30", from microseconds by the clock on the wall.
pub fn wall_text(us: f64) -> String {
    let d = (us / 86400e6).floor() as i64;
    let (y, m, day) = graph::civil(d);
    format!("{y:04}-{m:02}-{day:02}T{}", graph::hour(us, us.rem_euclid(60e6) >= 1e6))
}

/// The color that something has by a value: for apps that draw things themselves.
pub fn color_of(t: &Theme, k: &InfoKind, v: &Json) -> Option<Color32> {
    match &k.shown {
        Shown::Choice(l) => l.iter().find(|c| c.0 == plain(v)).and_then(|c| c.3).map(|h| t.hue(h)),
        _ => None,
    }
}

