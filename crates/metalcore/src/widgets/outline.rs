//! A tree, a table, or both at once: a header that stays in sight, whose columns are sorted, sized and moved with the mouse,
//! lines from each parent to its children, and only those rows drawn that can be seen.

use super::draw::{line, put};
use super::tip::Tips;
use super::tree::Branches;
use crate::theme::mix;
use crate::{Theme, icons, th};
use egui::{Color32, FontId, Id, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

/// How much further in each level is.
pub const STEP: f32 = 17.0;
/// Where the middle of the arrow is, from where a row begins.
const ARROW: f32 = 8.5;
const ICON: f32 = 25.0;
const TEXT: f32 = 35.0;

/// A column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Col {
    pub name: String,
    pub icon: String,
    /// Without one, the header shows only the icon.
    pub title: String,
    pub tip: String,
    pub wide: f32,
    /// Its text is at the left, as that of the first column.
    pub left: bool,
}

impl Col {
    pub fn new(name: impl Into<String>, icon: impl Into<String>, title: impl Into<String>, wide: f32) -> Col {
        Col { name: name.into(), icon: icon.into(), title: title.into(), wide, ..Default::default() }
    }
    pub fn left(mut self) -> Self {
        self.left = true;
        self
    }
    pub fn tip(mut self, s: impl Into<String>) -> Self {
        self.tip = s.into();
        self
    }
}

/// What somebody did with the header.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeadDid {
    /// A click on a column.
    Sort(usize),
    /// A column is this wide from now on.
    Size(usize, f32),
    /// A column goes to the place of another one. The first column stays where it is.
    Move(usize, usize),
}

/// The header of a table. The text of the first column is at the left, those of the others are in the middle, as what is below
/// them. `shift`: how far the table is scrolled sideways, and how many columns stay where they are. `sort`: the column that it
/// is sorted by, and whether downwards. `menu` gets each column, for a menu of its own.
pub fn head(ui: &mut Ui, id: Id, r: Rect, shift: (f32, usize), cols: &[Col], sort: Option<(&str, bool)>, mut menu: impl FnMut(&Response, usize)) -> Option<HeadDid> {
    let t = th(ui);
    ui.painter().rect_filled(r, t.round_small(), t.c.raised);
    let mut x = r.min.x - shift.0;
    let starts: Vec<f32> = cols.iter().enumerate().map(|(n, c)| { let a = x; x += c.wide; if n < shift.1 { a + shift.0 } else { a } }).collect();
    let free = r.with_min_x(r.min.x + cols.iter().take(shift.1).map(|c| c.wide).sum::<f32>());
    let whole = r;
    let mut did = None;
    for (n, c) in cols.iter().enumerate() {
        let r = if n >= shift.1 { free } else { whole };
        let clip = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let q = Rect::from_min_size(pos2(starts[n], r.min.y), vec2(c.wide, r.height()));
        if q.max.x < r.min.x || q.min.x > r.max.x {
            continue;
        }
        let resp = ui.interact(q.shrink2(vec2(3.0, 0.0)).intersect(r), id.with(("head", &c.name)), Sense::click_and_drag());
        crate::fingers::held_first(&resp);
        if resp.hovered() {
            clip.rect_filled(q, t.round_small(), t.c.hover);
        }
        let down = sort.filter(|s| s.0 == c.name).map(|s| s.1);
        let small = t.size.small;
        let arrow = if down.is_some() { small + 3.0 } else { 0.0 };
        let ink = if down.is_some() { t.c.text_strong } else { t.c.text_2 };
        let room = c.wide - 12.0 - arrow;
        let icon = if c.icon.is_empty() { 0.0 } else { small * 1.15 };
        let gap = if icon > 0.0 { 5.0 } else { 0.0 };
        // Less than two letters say nothing: the icon alone does more.
        let text = (!c.title.is_empty() && (icon == 0.0 || room - icon - gap > small * 1.6)).then(|| line(ui, &c.title, t.small(), ink, (room - icon - gap).max(8.0)));
        let long = icon + text.as_ref().map_or(0.0, |g| g.size().x + gap) + arrow;
        let mut at = if n == 0 && c.wide > 40.0 || c.left { q.min.x + 7.0 } else { (q.center().x - long / 2.0).max(q.min.x + 5.0) };
        if icon > 0.0 {
            icons::paint(&clip, pos2(at + icon / 2.0, q.center().y), &c.icon, icon, if down.is_some() { t.c.text } else { t.c.muted });
            at += icon + gap;
        }
        if let Some(g) = text {
            let w = g.size().x;
            put(&clip, q.with_min_x(at), g, ink);
            at += w + 3.0;
        }
        if let Some(down) = down {
            icons::paint(&clip, pos2(at + small / 2.0, q.center().y), if down { "arrow-down" } else { "arrow-up" }, small, t.c.accent);
        }
        let name = if c.title.is_empty() { &c.name } else { &c.title };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        menu(&resp, n);
        let resp = resp.tip_head(&c.icon, name, if c.tip.is_empty() { "A click sorts by it, a drag moves it." } else { &c.tip });
        if resp.clicked() {
            did = Some(HeadDid::Sort(n));
        }
        if n > 0 && resp.dragged() && let Some(p) = resp.interact_pointer_pos() {
            clip.rect_stroke(q, t.round_small(), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
            let to = (1..cols.len()).rev().find(|i| p.x >= starts[*i]).unwrap_or(1);
            // It has to be past the middle of the other one: one that is wider would jump back and forth.
            let middle = starts[to] + cols[to].wide / 2.0;
            if to > n && p.x > middle || to < n && p.x < middle {
                did = Some(HeadDid::Move(n, to));
            }
        }
        // Its right edge changes how wide it is.
        let edge = ui.interact(Rect::from_center_size(pos2(q.max.x, q.center().y), vec2(7.0, q.height())).intersect(r), id.with(("edge", &c.name)), Sense::drag());
        let hot = edge.hovered() || edge.dragged();
        clip.vline(q.max.x, q.y_range().shrink(5.0), Stroke::new(1.0, if hot { t.c.accent } else { t.c.border_strong }));
        if hot {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if edge.dragged() && edge.drag_delta().x != 0.0 {
            did = Some(HeadDid::Size(n, (c.wide + edge.drag_delta().x).clamp(28.0, 1200.0)));
        }
    }
    did
}

/// A row of a tree: how deep it is, and whether it has an arrow to open and close what is in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Twig {
    pub depth: usize,
    pub arrow: bool,
}

/// Where a row and its parts are.
pub struct Spot {
    pub n: usize,
    pub all: Rect,
    /// The first column, from where the row itself begins.
    pub name: Rect,
    /// The other columns.
    pub cells: Vec<Rect>,
    /// The row's own part of the screen: it is cut to that.
    pub open: Rect,
}

impl Spot {
    /// Where a click opens and closes a row that has something in it.
    pub fn arrow(&self) -> Rect {
        Rect::from_min_size(self.name.min, vec2(STEP, self.name.height()))
    }
}

/// What the first column of a row in a tree shows.
pub struct Node<'a> {
    /// Whether what is in it can be seen. None: nothing can be in it.
    pub open: Option<bool>,
    /// "●" is a dot in its color.
    pub icon: &'a str,
    pub color: Color32,
    pub title: &'a str,
    pub ink: Color32,
    pub font: FontId,
}

impl Node<'_> {
    /// Draws it, and gives the place that the title took, and whether it was cut.
    pub fn paint(&self, ui: &Ui, r: Rect) -> (Rect, bool) {
        let t = th(ui);
        let p = ui.painter();
        let mid = r.center().y;
        if let Some(open) = self.open {
            icons::paint(p, pos2(r.min.x + ARROW, mid), if open { "chevron-down" } else { "chevron-right" }, t.size.text, t.c.muted);
        }
        let at = if self.icon.is_empty() { ICON - 6.0 } else { TEXT };
        if self.icon == "●" {
            p.circle_filled(pos2(r.min.x + ICON, mid), t.size.text * 0.34, self.color);
        } else {
            icons::paint(p, pos2(r.min.x + ICON, mid), self.icon, t.size.text * 1.15, self.color);
        }
        let r = r.with_min_x(r.min.x + at);
        if r.width() < 6.0 {
            return (Rect::from_min_size(r.min, vec2(0.0, r.height())), true);
        }
        let g = line(ui, self.title, self.font.clone(), self.ink, r.width());
        let (w, cut) = (g.size().x, g.elided);
        put(p, r, g, self.ink);
        (Rect::from_min_size(r.min, vec2(w, r.height())), cut)
    }
}

/// A tree or a table. The first column takes the room that the others leave.
pub struct Outline<'a> {
    id: Id,
    cols: &'a [Col],
    head: bool,
    sort: Option<(&'a str, bool)>,
    high: Option<f32>,
    most: Option<f32>,
    shrink: bool,
    lines: bool,
    drawn: bool,
    keep: bool,
    reveal: Option<usize>,
    more: f32,
    grows: usize,
}

/// What came of it.
pub struct Outlined {
    pub did: Option<HeadDid>,
    /// What is behind the rows and below them.
    pub ground: Response,
}

impl<'a> Outline<'a> {
    /// `cols`: all columns, the first of which is the name. How wide that one is counts only if it is more than what is left.
    pub fn new(id: Id, cols: &'a [Col]) -> Outline<'a> {
        Outline { id, cols, head: true, sort: None, high: None, most: None, shrink: false, lines: true, drawn: true, keep: false, reveal: None, more: 0.0, grows: 0 }
    }
    pub fn no_head(mut self) -> Self {
        self.head = false;
        self
    }
    pub fn sort(mut self, by: Option<(&'a str, bool)>) -> Self {
        self.sort = by;
        self
    }
    /// How high a row is.
    pub fn row(mut self, h: f32) -> Self {
        self.high = Some(h);
        self
    }
    /// It is at most this high, and scrolls if there is more in it.
    pub fn most(mut self, h: f32) -> Self {
        self.most = Some(h);
        self
    }
    /// It is only as high as what is in it.
    pub fn shrink(mut self) -> Self {
        self.shrink = true;
        self
    }
    /// A table whose rows don't belong to each other.
    pub fn flat(mut self) -> Self {
        self.lines = false;
        self
    }
    /// What is in something begins further in, but without lines.
    pub fn no_lines(mut self) -> Self {
        self.drawn = false;
        self
    }
    /// The first column stays in sight while the others scroll.
    pub fn keep(mut self, k: bool) -> Self {
        self.keep = k;
        self
    }
    /// Scrolls to this row.
    pub fn reveal(mut self, n: Option<usize>) -> Self {
        self.reveal = n;
        self
    }
    /// Room below the last row, for something that can be dropped or clicked there.
    pub fn more(mut self, h: f32) -> Self {
        self.more = h;
        self
    }

    /// Another column than the first one takes the room that is left.
    pub fn grows(mut self, n: usize) -> Self {
        self.grows = n;
        self
    }

    /// `rows`: all of them. `row` draws one of those that can be seen, `menu` gets each column of the header.
    pub fn show(self, ui: &mut Ui, rows: &[Twig], mut row: impl FnMut(&mut Ui, &Spot), menu: impl FnMut(&Response, usize)) -> Outlined {
        let t = th(ui);
        let high = self.high.unwrap_or((t.row() * 0.94).round());
        let room = ui.available_width();
        let grows = self.grows.min(self.cols.len().saturating_sub(1));
        let rest: f32 = self.cols.iter().enumerate().filter(|c| c.0 != grows).map(|c| c.1.wide).sum();
        let first = self.cols.get(grows).map_or(0.0, |c| c.wide).max(if self.cols.len() > 1 { 90.0 } else { 0.0 });
        let mut cols: Vec<Col> = self.cols.to_vec();
        // The scroll bar lies over the last of it.
        let spare = room - rest - 2.0;
        if let Some(c) = cols.get_mut(grows) {
            c.wide = first.max(spare);
        }
        let wide = cols.iter().map(|c| c.wide).sum::<f32>().max(room.min(first.max(room)));
        let has_head = self.head && !cols.is_empty();
        let bar = has_head.then(|| ui.allocate_exact_size(vec2(room, t.row()), Sense::hover()).0);
        let gap = ui.spacing().item_spacing.y;
        if has_head {
            ui.add_space(2.0 - gap.min(2.0));
        }
        let b = if self.lines { Branches::new(rows.iter().map(|r| r.depth)) } else { Branches::default() };
        let mut area = ScrollArea::new([wide > room + 1.0, true]).id_salt(self.id).auto_shrink([false, self.shrink]);
        if let Some(m) = self.most {
            area = area.max_height(m);
        }
        let all = rows.len() as f32 * high + self.more;
        if self.most.is_none() {
            super::flow::wants(ui, ui.cursor().min.y + all);
        }
        let mut ground = None;
        let out = area.show_viewport(ui, |ui, seen| {
            ui.set_min_size(vec2(wide, all));
            let o = ui.min_rect().min;
            let g = ui.interact(Rect::from_min_size(o, vec2(wide.max(seen.width()), if self.shrink { all } else { all.max(seen.height()) })), self.id.with("ground"), Sense::click_and_drag());
            crate::fingers::held_first(&g);
            ground = Some(g);
            if let Some(n) = self.reveal {
                ui.scroll_to_rect(Rect::from_min_size(o + vec2(seen.min.x, n as f32 * high), vec2(1.0, high)), None);
            }
            let from = (seen.min.y / high).floor().max(0.0) as usize;
            let to = ((seen.max.y / high).ceil().max(0.0) as usize).min(rows.len());
            let clip = ui.clip_rect();
            for n in from..to {
                let r = Rect::from_min_size(o + vec2(0.0, n as f32 * high), vec2(wide, high));
                let d = if self.lines { rows[n].depth } else { 0 };
                if cols.len() > 1 && n % 2 == 1 {
                    ui.painter().rect_filled(r, t.round_small(), t.c.text.gamma_multiply(0.02));
                }
                let left = if self.keep { r.min.x + seen.min.x } else { r.min.x };
                let name = Rect::from_min_size(pos2(left + d as f32 * STEP, r.min.y), vec2((cols.first().map_or(wide, |c| c.wide) - d as f32 * STEP - 4.0).max(0.0), high));
                let mut x = r.min.x + cols.first().map_or(0.0, |c| c.wide);
                let cells = cols.iter().skip(1).map(|c| { let q = Rect::from_min_size(pos2(x + 4.0, r.min.y), vec2((c.wide - 8.0).max(0.0), high)); x += c.wide; q }).collect();
                if self.lines && self.drawn {
                    b.paint(ui, &t, n, r.with_min_x(left), STEP, ARROW, if rows[n].arrow { 3.0 } else { ICON - 9.0 });
                }
                row(ui, &Spot { n, all: r, name, cells, open: r.intersect(clip) });
            }
        });
        let did = bar.and_then(|r| head(ui, self.id, r, (out.state.clamped_offset().x, self.keep as usize), &cols, self.sort, menu));
        Outlined { did, ground: ground.unwrap() }
    }
}

/// How a row looks: chosen, under the mouse, or neither.
pub fn row_back(ui: &Ui, t: &Theme, r: Rect, on: bool, over: bool) {
    let q = r.shrink2(vec2(0.0, 0.5));
    if on {
        ui.painter().rect(q, t.round_small(), t.c.accent.gamma_multiply(if over { 0.28 } else { 0.2 }), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
    } else if over {
        ui.painter().rect_filled(q, t.round_small(), t.c.row_hover);
    }
}

/// A short text in the middle of a cell. True: it was cut.
pub fn cell(ui: &Ui, r: Rect, s: &str, font: FontId, c: Color32) -> bool {
    if s.is_empty() || r.width() < 6.0 {
        return false;
    }
    let g = line(ui, s, font, c, r.width());
    let cut = g.elided;
    put(ui.painter(), r.with_min_x((r.center().x - g.size().x / 2.0).max(r.min.x)), g, c);
    cut
}

/// The color of a folder and the like whose arrow is closed, while something is dragged over it.
pub fn lit(t: &Theme) -> Color32 {
    mix(t.c.panel, t.c.accent, 0.3)
}
