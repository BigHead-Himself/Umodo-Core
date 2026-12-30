//! Where everything in a window is.

use crate::apps::Apps;
use crate::model::*;
use egui::{FontId, Pos2, Rect, Ui, Vec2, pos2, vec2};
use metalcore::Theme;
use tmec::{Id, Placed, Surface, Tiling};
use umodo_sdk::{Area, Edge, Manifest, Part, Shown, Win};

/// The header of a window.
pub const HEAD: f32 = 30.0;
/// A row of a tab bar.
pub const BAR: f32 = 25.0;
pub const TIPS: f32 = 22.0;
/// The buttons or the tabs of a division.
pub const STRIP: f32 = 24.0;
/// The header of a section.
pub const HEADER: f32 = 23.0;
/// An icon in a corner.
pub const ICON: f32 = 20.0;
/// How long and wide the handle of a panel is.
pub const HANDLE: (f32, f32) = (100.0, 6.0);
/// What an area keeps for itself, however large its panels are.
const KEEP: f32 = 90.0;

#[derive(Clone, Debug)]
pub struct Bar_ {
    pub edge: Edge,
    pub rect: Rect,
    /// Which tab, and where. Those that didn't fit aren't there.
    pub tabs: Vec<(usize, Rect)>,
    pub plus: Rect,
    pub zone: Rect,
    /// The rows that there would be, and those that fit.
    pub rows: (usize, usize),
}

#[derive(Clone, Debug)]
pub struct SecGeo {
    pub name: String,
    pub head: Option<Rect>,
    /// What the app gets, whether it can be seen or not.
    pub body: Rect,
    pub clip: Rect,
    /// Its header stands at its left.
    pub upright: bool,
    pub folded: bool,
}

#[derive(Clone, Debug)]
pub struct DivGeo {
    pub edge: Edge,
    pub n: usize,
    pub rect: Rect,
    /// The buttons, and the zone at its end.
    pub strip: Option<(Rect, Rect)>,
    pub shown: Shown,
    pub body: Rect,
    /// How long the content is, and how much of it is scrolled away.
    pub long: f32,
    pub scroll: f32,
    pub sections: Vec<SecGeo>,
    /// The line to size it with.
    pub line: Option<Rect>,
    /// It lies over the area, instead of pushing it aside.
    pub lies: bool,
}

#[derive(Clone, Debug)]
pub struct SideGeo {
    pub edge: Edge,
    pub open: bool,
    pub rect: Rect,
    pub divisions: Vec<DivGeo>,
    pub handle: Option<Rect>,
}

#[derive(Clone, Debug)]
pub struct GroupGeo {
    pub id: Id,
    pub rect: Rect,
    pub bar: Option<Bar_>,
    pub sides: Vec<SideGeo>,
    pub tips: Option<Rect>,
    /// What its inner areas share.
    pub inside: Rect,
    /// Icons that aren't in a tab bar are fewer in a narrow area.
    pub few: bool,
    /// It has one more icon at the left: there are several versions of the app.
    pub more: bool,
}

impl GroupGeo {
    /// How many icons are at its left and at its right.
    pub fn icons(&self) -> [usize; 2] {
        let n = icons(true, self.few);
        [n[0] + usize::from(self.more && !self.few), n[1]]
    }
}

#[derive(Clone, Debug)]
pub struct InnerGeo {
    pub slot: Id,
    pub group: Id,
    pub area: Area,
    pub app: String,
    pub kind: String,
    /// Only this section of it is shown.
    pub part: String,
    pub leads: Area,
    pub rect: Rect,
    pub bar: Option<Bar_>,
    pub sides: Vec<SideGeo>,
    pub main: Rect,
    /// What of it no panel lies over.
    pub clear: Rect,
    /// What the icons in the corners take of the first row of the main part, and of the panel at the top.
    pub room: [f32; 2],
    /// It has the corner of its app at the left, and at the right.
    pub corner: [bool; 2],
    /// How many icons its app has there.
    pub outer: [usize; 2],
    pub few: bool,
}

#[derive(Clone, Default)]
pub struct Geo {
    pub win: Win,
    pub all: Rect2,
    pub head: Rect2,
    pub work: Rect2,
    pub groups: Vec<GroupGeo>,
    pub inner: Vec<InnerGeo>,
    pub placed: Placed,
}

/// A rectangle that is nothing at first.
#[derive(Clone, Copy, Debug)]
pub struct Rect2(pub Rect);
impl Default for Rect2 {
    fn default() -> Self {
        Rect2(Rect::NOTHING)
    }
}
impl std::ops::Deref for Rect2 {
    type Target = Rect;
    fn deref(&self) -> &Rect {
        &self.0
    }
}

impl Geo {
    pub fn group(&self, id: Id) -> Option<&GroupGeo> {
        self.groups.iter().find(|g| g.id == id)
    }
    pub fn slot(&self, id: Id) -> Option<&InnerGeo> {
        self.inner.iter().find(|g| g.slot == id)
    }
    pub fn at(&self, p: Pos2) -> Option<&InnerGeo> {
        self.inner.iter().find(|g| g.rect.contains(p))
    }

    /// Every section with the area that it is about, its app, and the area's own room in the corners if it is at the top.
    pub fn sections(&self) -> impl Iterator<Item = (&SideGeo, &DivGeo, &SecGeo, Option<Id>, Id)> {
        let a = self.groups.iter().flat_map(|g| g.sides.iter().flat_map(move |s| s.divisions.iter().flat_map(move |d| d.sections.iter().map(move |x| (s, d, x, None, g.id)))));
        let i = self.inner.iter().flat_map(|g| g.sides.iter().flat_map(move |s| s.divisions.iter().flat_map(move |d| d.sections.iter().map(move |x| (s, d, x, Some(g.slot), g.group)))));
        a.chain(i)
    }
}

fn cut(r: &mut Rect, e: Edge, by: f32) -> Rect {
    let mut out = *r;
    match e {
        Edge::Left => (out.max.x, r.min.x) = (r.min.x + by, r.min.x + by),
        Edge::Right => (out.min.x, r.max.x) = (r.max.x - by, r.max.x - by),
        Edge::Top => (out.max.y, r.min.y) = (r.min.y + by, r.min.y + by),
        Edge::Bottom => (out.min.y, r.max.y) = (r.max.y - by, r.max.y - by),
    }
    out
}

pub fn side_of(r: Rect, e: Edge) -> f32 {
    match e {
        Edge::Left => r.min.x,
        Edge::Right => r.max.x,
        Edge::Top => r.min.y,
        Edge::Bottom => r.max.y,
    }
}

/// How wide a text is.
pub fn wide(ui: &Ui, font: FontId, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), font, egui::Color32::WHITE).size().x
}

/// How many icons an area has at the left and at the right, all of them or only the two that are always there.
pub fn icons(app: bool, few: bool) -> [usize; 2] {
    match (app, few) {
        (_, true) => [1, 1],
        (true, false) => [2, 3],
        (false, false) => [3, 4],
    }
}

fn plate(n: usize) -> f32 {
    n as f32 * ICON + 6.0
}

/// What a tab of a bar says.
pub struct TabText {
    pub icon: bool,
    pub title: String,
    pub badge: bool,
}

/// The tabs of a bar, in as many rows as there may be. `free` is what the icons in the corners take of its ends.
pub fn bar(ui: &Ui, t: &Theme, b: &Bar, tabs: &[TabText], room: &mut Rect, free: [f32; 2]) -> Bar_ {
    let font = t.font();
    let size = |x: &TabText| {
        if b.even {
            return 130.0;
        }
        let title = if x.title.is_empty() { 0.0 } else { wide(ui, font.clone(), &x.title).min(220.0) + 6.0 };
        10.0 + if x.badge { 12.0 } else { 0.0 } + if x.icon { 18.0 } else { 0.0 } + title + 18.0
    };
    let zone = if metalcore::fingers::are_used(ui.ctx()) { 21.0 } else { 40.0 };
    if b.edge.upright() {
        let r = cut(room, b.edge, BAR);
        let mut y = r.min.y + free[0].max(4.0);
        let mut out = vec![];
        for (n, x) in tabs.iter().enumerate().skip(b.scroll as usize) {
            let long = size(x).min(180.0);
            if y + long > r.max.y - zone - BAR && !out.is_empty() {
                break;
            }
            out.push((n, Rect::from_min_size(pos2(r.min.x + 1.0, y), vec2(BAR - 2.0, long - 2.0))));
            y += long;
        }
        let plus = Rect::from_min_size(pos2(r.min.x + 2.0, y), vec2(BAR - 4.0, 20.0));
        let zone = Rect::from_min_max(pos2(r.min.x, r.max.y - zone - 2.0), pos2(r.max.x, r.max.y - 2.0));
        let more = tabs.len() - out.len();
        return Bar_ { edge: b.edge, rect: r, tabs: out, plus, zone, rows: (1 + more, 1) };
    }
    // Between the corners, left to right and then down.
    let (from, to) = (room.min.x + free[0] + 4.0, room.max.x - free[1] - zone - 4.0);
    let wide = (to - from).max(60.0);
    let mut rows: Vec<Vec<(usize, f32, f32)>> = vec![vec![]];
    let mut x = 0.0;
    let one = tabs.len() == 1;
    let fit = {
        // In a single row they get narrower before one of them goes out of sight.
        let all: f32 = tabs.iter().map(&size).sum::<f32>() + 24.0;
        if b.rows == 1 && all > wide { (wide - 24.0) / (all - 24.0) } else { 1.0 }
    };
    for (n, s) in tabs.iter().enumerate() {
        let w = (size(s) * fit).max(if one { 40.0 } else { 44.0 }).min(wide);
        if x + w > wide - 24.0 && x > 0.0 {
            rows.push(vec![]);
            x = 0.0;
        }
        rows.last_mut().unwrap().push((n, x, w));
        x += w;
    }
    let fits = rows.len().min(b.rows.max(1));
    let first = (b.scroll as usize).min(rows.len() - fits);
    let r = cut(room, b.edge, BAR * fits as f32);
    let mut out = vec![];
    for (i, row) in rows.iter().skip(first).take(fits).enumerate() {
        let y = r.min.y + i as f32 * BAR;
        out.extend(row.iter().map(|(n, x, w)| (*n, Rect::from_min_size(pos2(from + x, y + 1.0), vec2(w - 2.0, BAR - 2.0)))));
    }
    let end = out.last().map_or(pos2(from, r.min.y + 1.0), |t| t.1.right_top());
    let plus = Rect::from_min_size(end + vec2(3.0, 2.0), vec2(20.0, BAR - 6.0));
    let zone = Rect::from_min_size(pos2(r.max.x - free[1] - zone, r.min.y), vec2(zone, BAR));
    Bar_ { edge: b.edge, rect: r, tabs: out, plus, zone, rows: (rows.len(), fits) }
}

/// What panels are laid out with.
pub struct Panelled<'a> {
    pub apps: &'a Apps,
    pub app: &'a str,
    pub manifest: Option<&'a Manifest>,
    pub area: Area,
    /// The icons in the corners sit on the first row.
    pub blank: bool,
    /// All panels are put away.
    pub bare: bool,
    /// There is no place beside a panel at the left or right: it lies over the area.
    pub narrow: bool,
}

impl Panelled<'_> {
    fn used(&self, name: &str) -> Option<Vec2> {
        self.apps.running.get(self.app)?.used.get(&(self.area, Part::Section(name.into()))).copied()
    }

    /// Lays out the panels of an area, and leaves in `room` what is left for the rest.
    pub fn sides(&self, panels: &Panels, room: &mut Rect) -> Vec<SideGeo> {
        let mut out = vec![];
        // Those that lie over the area lie between the other two.
        let order = if self.narrow { [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] } else { Edge::ALL };
        for e in order {
            let side = panels.side(e);
            if side.divisions.is_empty() {
                continue;
            }
            let open = side.is_open() && !self.bare;
            let there: Vec<usize> = (0..side.divisions.len()).filter(|i| if side.divisions[*i].stays { side.divisions[*i].active().next().is_some() } else { open && !side.divisions[*i].sections.is_empty() }).collect();
            let whole = *room;
            let length = if e.upright() { whole.height() } else { whole.width() };
            let mut sizes: Vec<f32> = there.iter().map(|i| self.across(&side.divisions[*i], e, length)).collect();
            // The area itself keeps some room, so in a small one they are smaller than they were made.
            let lies = self.narrow && e.upright();
            let most = (if e.upright() { whole.width() } else { whole.height() } - if lies { 44.0 } else { KEEP }).max(20.0);
            let sum: f32 = sizes.iter().sum();
            if sum > most {
                sizes.iter_mut().for_each(|s| *s *= most / sum);
            }
            let mut all = Rect::NOTHING;
            let mut divisions = vec![];
            let mut over = *room;
            for (i, size) in there.iter().zip(&sizes) {
                let d = &side.divisions[*i];
                let size = size.round();
                let r = if d.hover || lies { cut(&mut over, e, size) } else { let r = cut(room, e, size); over = *room; r };
                all = all.union(r);
                divisions.push(DivGeo { lies: d.hover || lies, ..self.division(d, *i, e, r) });
            }
            let movable = side.divisions.iter().any(|d| !d.stays);
            let at = if divisions.is_empty() { side_of(whole, e) } else { side_of(all, e.other()) };
            let handle = movable.then(|| {
                let long = HANDLE.0.min(length * 0.4);
                // Inside of what it belongs to, so that it never lies on a neighbour.
                let c = whole.center();
                // With a closed panel it is at the very edge, where the line between two areas can be taken hold of too.
                let half = HANDLE.1 / 2.0 + if divisions.is_empty() { 2.0 } else { 0.0 };
                match e {
                    Edge::Left => Rect::from_center_size(pos2(at + half, c.y), vec2(HANDLE.1, long)),
                    Edge::Right => Rect::from_center_size(pos2(at - half, c.y), vec2(HANDLE.1, long)),
                    Edge::Top => Rect::from_center_size(pos2(c.x, at + half), vec2(long, HANDLE.1)),
                    Edge::Bottom => Rect::from_center_size(pos2(c.x, at - half), vec2(long, HANDLE.1)),
                }
            });
            out.push(SideGeo { edge: e, open, rect: all, divisions, handle });
        }
        out
    }

    fn across(&self, d: &Div, e: Edge, length: f32) -> f32 {
        if d.size > 0.0 {
            return d.size.max(40.0);
        }
        if e.upright() {
            return 240.0;
        }
        // As high as what is in it.
        let names: Vec<&Sec> = d.seen().collect();
        let most = names.iter().map(|s| self.used(&s.name).map_or(26.0, |u| u.y)).fold(20.0, f32::max);
        let _ = length;
        (most + 10.0).round()
    }

    fn division(&self, d: &Div, n: usize, e: Edge, r: Rect) -> DivGeo {
        let mut body = r;
        // Room for the icons of the corners at the top, except in a bar along the top, where the app leaves it itself.
        if self.blank && e.upright() {
            body.min.y += BAR;
        }
        let several = d.sections.len() > 1;
        let strip = (several && !d.stays).then(|| {
            if d.shown == Shown::Tabs {
                let s = cut(&mut body, if e.upright() { e } else { e }, STRIP);
                let zone = if e.upright() { Rect::from_min_size(s.min, vec2(STRIP, 42.0)) } else { Rect::from_min_size(s.min, vec2(42.0, STRIP)) };
                (s, zone)
            } else if e.upright() {
                // In rows, as many as the buttons need.
                let shown = d.sections.iter().filter(|s| s.state != State::Hidden).count() + 1;
                let row = ((r.width() - 46.0 - 6.0) / 25.0).floor().max(1.0) as usize;
                let rows = shown.div_ceil(row) as f32;
                let s = cut(&mut body, Edge::Top, STRIP * rows + 3.0);
                (s, Rect::from_min_size(pos2(s.max.x - 44.0, s.min.y + 2.0), vec2(42.0, STRIP - 3.0)))
            } else {
                let s = cut(&mut body, Edge::Left, STRIP + 3.0);
                (s, Rect::from_min_size(pos2(s.min.x + 2.0, s.max.y - 44.0), vec2(STRIP - 1.0, 42.0)))
            }
        });
        let line = (!d.fixed && !d.stays).then(|| {
            let at = side_of(r, e.other());
            if e.upright() { Rect::from_min_max(pos2(at - 3.0, r.min.y), pos2(at + 3.0, r.max.y)) } else { Rect::from_min_max(pos2(r.min.x, at - 3.0), pos2(r.max.x, at + 3.0)) }
        });
        let mut g = DivGeo { edge: e, n, rect: r, strip, shown: d.shown, body, long: 0.0, scroll: 0.0, sections: vec![], lies: false, line };
        let active: Vec<&Sec> = d.seen().collect();
        let about = |s: &Sec| self.manifest.and_then(|m| m.section(&s.name));
        let alone = active.len() == 1;
        let bare = |s: &Sec| (alone && about(s).is_some_and(|a| a.bare)) || d.stays;
        let fills = |s: &Sec| about(s).is_some_and(|a| a.fills) && s.high.is_none();
        if e.upright() {
            const PAD: f32 = 12.0;
            // Those that take what is left share it.
            let fixed: f32 = active.iter().map(|s| {
                let head = if bare(s) { 0.0 } else { HEADER };
                head + if s.folded || fills(s) { 0.0 } else { s.high.unwrap_or_else(|| self.used(&s.name).map_or(90.0, |u| u.y) + PAD) }
            }).sum();
            let greedy = active.iter().filter(|s| fills(s) && !s.folded).count().max(1) as f32;
            let left = ((body.height() - fixed) / greedy).max(110.0).floor();
            let long: f32 = fixed + if active.iter().any(|s| fills(s) && !s.folded) { left * greedy } else { 0.0 };
            g.long = long;
            g.scroll = d.scroll.clamp(0.0, (long - body.height()).max(0.0)).round();
            let bar = if long > body.height() + 1.0 { 7.0 } else { 0.0 };
            let mut y = body.min.y - g.scroll;
            for s in active {
                let head = (!bare(s)).then(|| Rect::from_min_size(pos2(body.min.x, y), vec2(body.width() - bar, HEADER)));
                y += if head.is_some() { HEADER } else { 0.0 };
                let high = if s.folded { 0.0 } else if fills(s) { left } else { s.high.unwrap_or_else(|| self.used(&s.name).map_or(90.0, |u| u.y) + PAD) };
                let all = Rect::from_min_size(pos2(body.min.x, y), vec2(body.width() - bar, high));
                y += high;
                g.sections.push(SecGeo { name: s.name.clone(), head, body: all.shrink2(vec2(8.0, 6.0)), clip: all.intersect(body), upright: false, folded: s.folded });
            }
        } else {
            // Side by side, with their headers standing at their left.
            let heads: f32 = active.iter().map(|s| if bare(s) { 0.0 } else { HEADER }).sum();
            let open: Vec<&&Sec> = active.iter().filter(|s| !s.folded).collect();
            let set: f32 = open.iter().filter_map(|s| s.high).sum();
            let rest = open.iter().filter(|s| s.high.is_none()).count().max(1) as f32;
            let left = ((body.width() - heads - set) / rest).max(120.0).floor();
            let mut x = body.min.x - d.scroll.max(0.0);
            for s in active {
                let head = (!bare(s)).then(|| Rect::from_min_size(pos2(x, body.min.y), vec2(HEADER, body.height())));
                x += if head.is_some() { HEADER } else { 0.0 };
                let w = if s.folded { 0.0 } else { s.high.unwrap_or(left) };
                let all = Rect::from_min_size(pos2(x, body.min.y), vec2(w, body.height()));
                x += w;
                g.sections.push(SecGeo { name: s.name.clone(), head, body: all.shrink2(vec2(6.0, 5.0)), clip: all.intersect(body), upright: true, folded: s.folded });
            }
            g.long = x + d.scroll.max(0.0) - body.min.x;
            g.scroll = d.scroll.max(0.0);
        }
        g
    }
}

fn rect(r: tmec::Rect, at: Pos2) -> Rect {
    let r = Rect::from_min_size(at + vec2(r.x, r.y), vec2(r.w, r.h));
    Rect::from_min_max(r.min.round(), r.max.round())
}

/// What a workspace is laid out from.
pub struct Plan<'a> {
    pub ui: &'a Ui,
    pub t: &'a Theme,
    pub apps: &'a Apps,
    pub desk: &'a dyn crate::shell::Desk,
    pub bare: bool,
    pub popup: bool,
    pub touch: bool,
}

impl Plan<'_> {
    fn tab_text(&self, look: &TabLook, title: &str) -> TabText {
        TabText { icon: !look.no_icon, title: if look.no_title { String::new() } else { title.into() }, badge: !look.no_badge }
    }

    fn group(&self, w: &Work, id: Id, rect: Rect) -> GroupGeo {
        let a = &w.apps[&id];
        let m = self.apps.known.get(&a.now().app).map(|k| &k.manifest);
        let mut room = rect;
        let shows = a.bar.shows(a.tabs.len()) && !self.popup;
        let few = !shows && rect.width() < 640.0;
        let more = !self.popup && self.desk.versions(&a.now().app).several();
        let mut n = icons(true, false);
        n[0] += usize::from(more);
        let tabs = || -> Vec<TabText> { a.tabs.iter().map(|t| self.tab_text(&t.look, self.apps.known.get(&t.app).map_or(&t.app, |k| &k.manifest.title))).collect() };
        let bar = shows.then(|| bar(self.ui, self.t, &a.bar, &tabs(), &mut room, if a.bar.edge == Edge::Top { [plate(n[0]), plate(n[1])] } else { [0.0, 0.0] }));
        let tips = (m.is_some_and(|m| !m.tips.is_empty()) && !self.popup && !self.touch && rect.height() > 240.0 && !self.bare).then(|| cut(&mut room, Edge::Bottom, TIPS));
        // Panels of an app are about the inner area that was used last.
        let last = a.now().last.and_then(|s| w.inner.get(&s)).or_else(|| w.surface.group.get(&id).and_then(|g| g.panes.leaves().first().copied()).and_then(|p| w.surface.pane.get(&p)).and_then(|p| w.inner.get(&p.line.leaves()[0])));
        let area = last.map_or(0, |i| i.now().area);
        let p = Panelled { apps: self.apps, app: &a.now().app, manifest: m, area, blank: !matches!(&bar, Some(b) if b.edge == Edge::Top), bare: self.bare, narrow: false };
        let sides = p.sides(&a.now().panels, &mut room);
        GroupGeo { id, rect, bar, sides, tips, inside: room, few, more }
    }

    fn inner(&self, w: &Work, slot: Id, g: &GroupGeo, rect: Rect) -> InnerGeo {
        let i = &w.inner[&slot];
        let now = i.now();
        let m = self.apps.known.get(&now.app).map(|k| &k.manifest);
        let mut room = rect;
        let shows = i.bar.shows(i.tabs.len()) && !self.popup;
        let few = !shows && rect.width() < 640.0;
        // The app's own icons are nearer to the corner, where the inner area has that of its app.
        let app_bar = matches!(&g.bar, Some(b) if b.edge == Edge::Top);
        let top = !app_bar && rect.min.y < g.rect.min.y + 2.0 && !self.popup;
        let corner = [top && rect.min.x < g.rect.min.x + 2.0, top && rect.max.x > g.rect.max.x - 2.0];
        let (own, mut outer) = (icons(false, few), icons(true, few));
        outer[0] += usize::from(g.more && !few);
        let mut free = [plate(own[0]) + if corner[0] { plate(outer[0]) } else { 0.0 }, plate(own[1]) + if corner[1] { plate(outer[1]) } else { 0.0 }];
        if self.popup {
            free = [0.0, 0.0];
        }
        let tabs: Vec<TabText> = i.tabs.iter().map(|t| self.tab_text(&t.look, &t.title)).collect();
        let bar = shows.then(|| bar(self.ui, self.t, &i.bar, &tabs, &mut room, if i.bar.edge == Edge::Top { free } else { [0.0, 0.0] }));
        let at_top = matches!(&bar, Some(b) if b.edge == Edge::Top);
        if at_top {
            free = [0.0, 0.0];
        }
        let p = Panelled { apps: self.apps, app: &now.app, manifest: m, area: now.area, blank: !at_top && !self.popup, bare: self.bare, narrow: self.touch && rect.width() < 520.0 };
        let sides = p.sides(&now.panels, &mut room);
        for s in &sides {
            // Panels at the sides have a blank row at their top, on which the icons are.
            if !s.divisions.is_empty() && s.edge.upright() && s.divisions.iter().any(|d| !d.lies) {
                let n = if s.edge == Edge::Left { 0 } else { 1 };
                free[n] = (free[n] - s.rect.width()).max(0.0);
            }
        }
        let over = sides.iter().any(|s| s.edge == Edge::Top && !s.divisions.is_empty());
        let up = m.and_then(|m| m.area(&now.kind)).is_some_and(|a| a.up);
        if !over && !up && !at_top && free.iter().any(|f| *f > 0.0) {
            room.min.y += BAR - 1.0;
            // The row is there, but it is the shell's.
        }
        let mut clear = room;
        for (s, d) in sides.iter().flat_map(|s| s.divisions.iter().filter(|d| d.lies).map(move |d| (s, d))) {
            match s.edge {
                Edge::Left => clear.min.x = clear.min.x.max(d.rect.max.x),
                Edge::Right => clear.max.x = clear.max.x.min(d.rect.min.x),
                Edge::Top => clear.min.y = clear.min.y.max(d.rect.max.y),
                Edge::Bottom => clear.max.y = clear.max.y.min(d.rect.min.y),
            }
        }
        InnerGeo { slot, group: g.id, area: now.area, app: now.app.clone(), kind: now.kind.clone(), part: now.part.clone(), leads: now.leads, rect, bar, sides, main: room, clear, room: free, corner, few, outer }
    }

    /// Lays out what the window shows.
    pub fn work(&self, w: &mut Work, at: Rect) -> (Vec<GroupGeo>, Vec<InnerGeo>, Placed) {
        let (width, height) = (at.width().max(1.0), at.height().max(1.0));
        if (w.surface.w, w.surface.h) != (width, height) {
            w.surface.set_size(width, height);
        }
        w.pair();
        // Something that takes everything for a while.
        let full = w.full.clone().filter(|f| match f {
            Full::App(g) => w.apps.contains_key(g),
            Full::Inner(s) => w.inner.contains_key(s),
            Full::Division { group, slot, .. } => w.apps.contains_key(group) && slot.is_none_or(|s| w.inner.contains_key(&s)),
        });
        if full.is_none() {
            w.full = None;
        }
        match full {
            Some(Full::Inner(s)) => {
                let g = w.group_of(s).unwrap();
                let group = GroupGeo { id: g, rect: at, bar: None, sides: vec![], tips: None, inside: at, few: false, more: false };
                let mut i = self.inner(w, s, &group, at);
                i.corner = [false, false];
                return (vec![], vec![i], Placed::default());
            }
            Some(Full::Division { group, slot, edge, n }) => {
                let (panels, app, area) = match slot {
                    Some(s) => (w.inner[&s].now().panels.clone(), w.inner[&s].now().app.clone(), w.inner[&s].now().area),
                    None => {
                        let a = w.apps[&group].now();
                        (a.panels.clone(), a.app.clone(), a.last.and_then(|s| w.inner.get(&s)).map_or(0, |i| i.now().area))
                    }
                };
                let m = self.apps.known.get(&app).map(|k| &k.manifest);
                let p = Panelled { apps: self.apps, app: &app, manifest: m, area, blank: false, bare: false, narrow: false };
                if let Some(d) = panels.side(edge).divisions.get(n) {
                    let mut g = p.division(d, n, edge, at);
                    g.line = None;
                    let side = SideGeo { edge, open: true, rect: at, divisions: vec![g], handle: None };
                    let kind = slot.map_or(String::new(), |s| w.inner[&s].now().kind.clone());
                    let nothing = Rect::from_min_size(at.min, Vec2::ZERO);
                    if let Some(s) = slot {
                        let i = InnerGeo { slot: s, group, area, app, kind, part: String::new(), leads: area, rect: at, bar: None, sides: vec![side], main: nothing, clear: nothing, room: [0.0; 2], corner: [false; 2], few: true, outer: [1; 2] };
                        return (vec![], vec![i], Placed::default());
                    }
                    return (vec![GroupGeo { id: group, rect: at, bar: None, sides: vec![side], tips: None, inside: nothing, few: true, more: false }], vec![], Placed::default());
                }
                w.full = None;
            }
            _ => (),
        }
        let only = if let Some(Full::App(g)) = w.full { Some(g) } else { None };
        let mut one: Option<Surface> = only.map(|g| {
            let mut s = w.surface.clone();
            s.groups = Tiling::single(g);
            s
        });
        let s = one.as_mut().unwrap_or(&mut w.surface);
        let placed = s.place();
        let mut groups = vec![];
        for (g, r) in &placed.groups {
            let r = rect(*r, at.min);
            if let Some(a) = w.apps.get_mut(g) {
                a.now_mut().panels.give_way(r.width());
            }
            groups.push((*g, r));
        }
        let groups: Vec<GroupGeo> = groups.into_iter().map(|(g, r)| self.group(w, g, r)).collect();
        for g in &groups {
            let around = [g.inside.min.x - g.rect.min.x, g.inside.min.y - g.rect.min.y, g.rect.max.x - g.inside.max.x, g.rect.max.y - g.inside.max.y];
            w.surface.around.insert(g.id, around);
            if let Some(s) = &mut one {
                s.around.insert(g.id, around);
            }
        }
        let placed = one.as_ref().unwrap_or(&w.surface).place();
        let mut inner = vec![];
        for (s, r) in &placed.slots {
            let Some(g) = w.group_of(*s).and_then(|g| groups.iter().find(|x| x.id == g)) else { continue };
            let r = rect(*r, at.min);
            if let Some(i) = w.inner.get_mut(s) {
                i.now_mut().panels.give_way(r.width());
                inner.push(self.inner(w, *s, g, r));
            }
        }
        (groups, inner, placed)
    }
}
