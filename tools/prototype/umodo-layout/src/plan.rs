//! Geometry: turns one window of the workspace into rectangles.
//!
//! The result names every part the shell draws or reacts to: areas, tab bars
//! and their tabs, edge panels with their handles, strips and sections, the
//! borders between areas, and the rectangle each app fills. The shell adds
//! colour and input; it decides nothing about where things are.

use crate::geom::{Axis, Dir, Edge, Rect};
use crate::ids::*;
use crate::model::*;
use crate::panels::{CornerOwner, Panel, PanelMode, PanelSet, Strip};
use crate::tabs::TabBar;
use crate::tiling::{LeafRect, Splitter};
use serde::{Deserialize, Serialize};

/// Sizes, in logical pixels at 100% scaling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metrics {
    /// Border between app areas.
    pub gap: f32,
    /// Border between internal areas.
    pub igap: f32,
    /// Height of a tab and of a tab row.
    pub tab_h: f32,
    /// Preferred and smallest width of a tab in a horizontal bar.
    pub tab_w: f32,
    pub tab_min_w: f32,
    /// Width of a vertical tab bar.
    pub vbar_w: f32,
    pub icon: f32,
    pub pad: f32,
    /// Side of the square in each corner that reacts as a corner cap.
    pub corner: f32,
    /// Panel handle: drawn length and width, and the width that reacts.
    pub handle_len: f32,
    pub handle_w: f32,
    pub handle_hit: f32,
    /// Thickness of a strip of panel tabs, and the length of one tab along it.
    pub strip: f32,
    pub ptab_len: f32,
    /// Section header height, body height in a side panel, width in a top or bottom panel.
    pub section_h: f32,
    pub section_body: f32,
    pub section_w: f32,
    /// Below these sizes an area drops its bars and panels.
    pub min_area: f32,
    pub min_iare: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Metrics {
            gap: 5.0,
            igap: 3.0,
            tab_h: 26.0,
            tab_w: 132.0,
            tab_min_w: 64.0,
            vbar_w: 150.0,
            icon: 18.0,
            pad: 4.0,
            corner: 14.0,
            handle_len: 100.0,
            handle_w: 6.0,
            handle_hit: 14.0,
            strip: 22.0,
            ptab_len: 84.0,
            section_h: 22.0,
            section_body: 96.0,
            section_w: 200.0,
            min_area: 120.0,
            min_iare: 60.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabRect {
    pub tab: TabId,
    pub rect: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BarPlan {
    pub leaf: Leaf,
    pub edge: Edge,
    pub rect: Rect,
    /// The visible tabs.
    pub tabs: Vec<TabRect>,
    /// The "new tab" button.
    pub plus: Rect,
    /// The four-arrow icon that moves the bar to another edge.
    pub mover: Rect,
    /// Rows (or, for a vertical bar, tabs) that exist and that fit.
    pub total_rows: usize,
    pub visible_rows: usize,
    pub scroll: usize,
    /// Tabs in one row: the tab at position `i` is in row `i / per_row`.
    pub per_row: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionPlan {
    pub section: SectionId,
    pub header: Rect,
    pub body: Rect,
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelPlan {
    pub owner: PanelOwner,
    pub edge: Edge,
    pub open: bool,
    pub flying: bool,
    /// The whole panel. Empty while the panel is closed.
    pub rect: Rect,
    pub handle: Rect,
    pub handle_hit: Rect,
    /// Panel back (pbk) and the tabs of it that show. When the tabs do not
    /// fit, the back scrolls smoothly: the first and the last tab that show
    /// may reach past the ends of the strip, and are cut off where it ends.
    pub back_rect: Rect,
    pub back: Vec<TabRect>,
    /// How far the back is scrolled, and how far it can be.
    pub back_scroll: f32,
    pub back_max_scroll: f32,
    /// Panel reel (prl) and the tabs of it that show: rows of tabs at the top
    /// of a side panel, columns at the left of a top or bottom panel.
    pub reel_rect: Rect,
    pub reel: Vec<TabRect>,
    /// Rows (or columns) of the reel: that exist, that show, the first that
    /// shows, and how many tabs each holds. The reel scrolls by whole rows.
    pub reel_total: usize,
    pub reel_visible: usize,
    pub reel_scroll: usize,
    pub reel_per_line: usize,
    /// The divider between the reel and the rest of the panel: dragging it
    /// shows a row more or less for each row's thickness.
    pub reel_divider: Rect,
    /// Where the sections of the active tab go.
    pub body: Rect,
    pub sections: Vec<SectionPlan>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SplitterPlan {
    pub owner: TilingOwner,
    pub path: Vec<usize>,
    pub index: usize,
    pub axis: Axis,
    pub rect: Rect,
    pub extent: f32,
    pub before: Option<Leaf>,
    pub after: Option<Leaf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IarePlan {
    pub iare: IareId,
    pub rect: Rect,
    pub bar: Option<BarPlan>,
    /// The active internal tab.
    pub tab: TabId,
    pub panels: Vec<PanelPlan>,
    /// The rectangle the app draws into.
    pub content: Rect,
    /// Internal switcher icon; present when the app shows more than one internal area.
    pub iswi: Option<Rect>,
    pub ieye: Rect,
    pub compact: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FramePlan {
    pub frame: FrameId,
    pub rect: Rect,
    pub iares: Vec<IarePlan>,
    pub splitters: Vec<SplitterPlan>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AreaPlan {
    pub area: AreaId,
    pub rect: Rect,
    pub bar: Option<BarPlan>,
    /// App edge panels of the app shown.
    pub panels: Vec<PanelPlan>,
    /// What is left for the app's internal areas, or for the launcher.
    pub body: Rect,
    pub frame: Option<FramePlan>,
    /// Set when the active tab shows the launcher.
    pub launcher: Option<TabId>,
    pub aswi: Rect,
    pub aeye: Rect,
    pub compact: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowPlan {
    pub window: WindowId,
    pub rect: Rect,
    pub areas: Vec<AreaPlan>,
    pub splitters: Vec<SplitterPlan>,
}

impl WindowPlan {
    pub fn area(&self, id: AreaId) -> Option<&AreaPlan> {
        self.areas.iter().find(|a| a.area == id)
    }

    pub fn iare(&self, id: IareId) -> Option<(&AreaPlan, &IarePlan)> {
        self.areas.iter().find_map(|a| a.frame.as_ref()?.iares.iter().find(|i| i.iare == id).map(|i| (a, i)))
    }

    pub fn leaf_rect(&self, leaf: Leaf) -> Option<Rect> {
        match leaf {
            Leaf::Area(a) => self.area(a).map(|p| p.rect),
            Leaf::Iare(i) => self.iare(i).map(|(_, p)| p.rect),
        }
    }

    pub fn area_at(&self, x: f32, y: f32) -> Option<&AreaPlan> {
        self.areas.iter().find(|a| a.rect.contains(x, y))
    }

    pub fn iare_at(&self, x: f32, y: f32) -> Option<&IarePlan> {
        self.area_at(x, y)?.frame.as_ref()?.iares.iter().find(|i| i.rect.contains(x, y))
    }

    /// The leaf next to `leaf` in a direction, at the same level. For an
    /// internal area the search stays inside its app.
    pub fn neighbour(&self, leaf: Leaf, dir: Dir) -> Option<Leaf> {
        let r = self.leaf_rect(leaf)?;
        let (cx, cy) = r.center();
        let reach = self_gap(leaf) + 2.0;
        let (x, y) = match dir {
            Dir::Left => (r.x - reach, cy),
            Dir::Right => (r.right() + reach, cy),
            Dir::Up => (cx, r.y - reach),
            Dir::Down => (cx, r.bottom() + reach),
        };
        match leaf {
            Leaf::Area(_) => self.area_at(x, y).map(|a| Leaf::Area(a.area)),
            Leaf::Iare(i) => {
                let (area, _) = self.iare(i)?;
                area.frame.as_ref()?.iares.iter().find(|p| p.rect.contains(x, y)).map(|p| Leaf::Iare(p.iare))
            }
        }
    }
}

/// What a change would make too small to use: an area narrower or lower
/// than `min_area`, or an internal area than `min_iare`, in the windows given
/// with the rectangles they are drawn in. An area that was already that small
/// (a small window makes everything small), or that was hidden, is let be.
pub fn too_small(before: &Workspace, after: &Workspace, windows: &[(WindowId, Rect)], m: &Metrics) -> Option<String> {
    let sizes = |ws: &Workspace| {
        let mut out = std::collections::HashMap::new();
        for (id, rect) in windows {
            let Some(w) = ws.window(*id) else { continue };
            for a in plan_window(ws, w, *rect, m).areas {
                out.insert(Leaf::Area(a.area), (a.rect.w, a.rect.h));
                for i in a.frame.iter().flat_map(|f| f.iares.iter()) {
                    out.insert(Leaf::Iare(i.iare), (i.rect.w, i.rect.h));
                }
            }
        }
        out
    };
    let (old, new) = (sizes(before), sizes(after));
    let existed = |leaf: &Leaf| match leaf {
        Leaf::Area(a) => before.areas.contains_key(a),
        Leaf::Iare(i) => before.iares.contains_key(i),
    };
    for (leaf, (w, h)) in &new {
        let min = if leaf.is_internal() { m.min_iare } else { m.min_area };
        let small = |(w, h): (f32, f32)| w < min - 0.5 || h < min - 0.5;
        if !small((*w, *h)) {
            continue;
        }
        match old.get(leaf) {
            Some(was) if small(*was) => continue,
            None if existed(leaf) => continue,
            _ => {
                let what = if leaf.is_internal() { "an internal area" } else { "an area" };
                return Some(format!("there is no room: {what} would be smaller than {min} points"));
            }
        }
    }
    None
}

fn self_gap(leaf: Leaf) -> f32 {
    // Generous enough to cross either kind of border.
    if leaf.is_internal() { 8.0 } else { 10.0 }
}

/// Plans one window inside `rect`.
pub fn plan_window(ws: &Workspace, window: &Window, rect: Rect, m: &Metrics) -> WindowPlan {
    let (leaves, splitters) = match window.fullscreen {
        Some(fs) => (vec![LeafRect { leaf: fs.area.0, rect }], Vec::new()),
        None => window.tiling.layout(rect, m.gap),
    };
    let solo = window.fullscreen.and_then(|fs| fs.iare);
    WindowPlan {
        window: window.id,
        rect,
        areas: leaves.iter().filter_map(|l| plan_area(ws, AreaId(l.leaf), l.rect, solo, m)).collect(),
        splitters: splitters.into_iter().map(|s| splitter_plan(s, TilingOwner::Window(window.id), |l| Leaf::Area(AreaId(l)))).collect(),
    }
}

fn splitter_plan(s: Splitter, owner: TilingOwner, leaf: impl Fn(u64) -> Leaf) -> SplitterPlan {
    SplitterPlan { owner, path: s.path, index: s.index, axis: s.axis, rect: s.rect, extent: s.extent, before: s.before.map(&leaf), after: s.after.map(&leaf) }
}

fn plan_area(ws: &Workspace, id: AreaId, rect: Rect, solo: Option<IareId>, m: &Metrics) -> Option<AreaPlan> {
    let area = ws.areas.get(&id)?;
    let active = area.stack.active_tab()?;
    let compact = rect.w < m.min_area || rect.h < m.min_area;
    let plain = compact || solo.is_some();
    let bar = (!plain && area.bar.visible(area.stack.len())).then(|| (&area.bar, area.stack.tabs.iter().map(|t| t.id).collect::<Vec<_>>()));
    let panels = match active.frame {
        Some(f) if !plain => ws.frames.get(&f).filter(|fr| !fr.panels.is_empty()).map(|fr| (&fr.panels, PanelOwner::Frame(f))),
        _ => None,
    };
    let aswi = Rect::new(rect.x + m.corner + m.pad, rect.y + (m.tab_h - m.icon) / 2.0, m.icon, m.icon);
    let aeye = Rect::new(rect.right() - m.corner - m.pad - m.icon, aswi.y, m.icon, m.icon);
    let lead = m.corner + m.icon + 2.0 * m.pad;
    let chrome = plan_chrome(rect, Leaf::Area(id), bar, panels, lead, lead, m);
    let mut frame = active.frame.and_then(|f| plan_frame(ws, f, chrome.inner, solo, &aswi, &aeye, m));
    if let Some(f) = &mut frame {
        push_handles(&chrome.panels, &mut f.iares, m);
    }
    Some(AreaPlan {
        area: id,
        rect,
        bar: chrome.bar,
        panels: chrome.panels,
        body: chrome.inner,
        frame,
        launcher: active.frame.is_none().then_some(active.id),
        aswi,
        aeye,
        compact,
    })
}

/// The handles of app panels keep their place. The handle of an internal
/// panel that would lie under one slides along its own edge to make room.
fn push_handles(app: &[PanelPlan], iares: &mut [IarePlan], m: &Metrics) {
    for i in iares {
        let bounds = i.rect;
        for ip in &mut i.panels {
            for ap in app {
                if !ip.handle_hit.intersects(&ap.handle_hit) {
                    continue;
                }
                // The handle of a side panel is upright and slides up or down; the others slide left or right.
                let upright = ip.edge.is_side();
                let (lo, hi) = if upright { (ip.handle_hit.y, ip.handle_hit.bottom()) } else { (ip.handle_hit.x, ip.handle_hit.right()) };
                let (other_lo, other_hi) = if upright { (ap.handle_hit.y, ap.handle_hit.bottom()) } else { (ap.handle_hit.x, ap.handle_hit.right()) };
                let (min, max) = if upright { (bounds.y, bounds.bottom()) } else { (bounds.x, bounds.right()) };
                let back = other_lo - m.pad - hi;
                let forth = other_hi + m.pad - lo;
                let fits = |d: f32| lo + d >= min && hi + d <= max;
                // The shorter way that keeps the handle inside its own area.
                let by = match (fits(back), fits(forth)) {
                    (true, true) => {
                        if -back <= forth {
                            back
                        } else {
                            forth
                        }
                    }
                    (true, false) => back,
                    (false, true) => forth,
                    (false, false) => continue,
                };
                for r in [&mut ip.handle, &mut ip.handle_hit] {
                    if upright {
                        r.y += by;
                    } else {
                        r.x += by;
                    }
                }
            }
        }
    }
}

fn plan_frame(ws: &Workspace, id: FrameId, rect: Rect, solo: Option<IareId>, aswi: &Rect, aeye: &Rect, m: &Metrics) -> Option<FramePlan> {
    let frame = ws.frames.get(&id)?;
    let (leaves, splitters) = match solo {
        Some(i) if frame.tiling.contains(i.0) => (vec![LeafRect { leaf: i.0, rect }], Vec::new()),
        _ => frame.tiling.layout(rect, m.igap),
    };
    let many = leaves.len() > 1;
    let mut iares = Vec::new();
    for l in &leaves {
        let iare = IareId(l.leaf);
        let Some(ia) = ws.iares.get(&iare) else { continue };
        let Some(tab) = ia.stack.active_tab() else { continue };
        let r = l.rect;
        let compact = r.w < m.min_iare || r.h < m.min_iare;
        let plain = compact || solo.is_some();
        // The internal icons sit in the corners; where the app's icons are
        // already there, they move inward to stand beside them.
        let mut iswi = Rect::new(r.x + m.corner + m.pad, r.y + (m.tab_h - m.icon) / 2.0, m.icon, m.icon);
        if iswi.intersects(aswi) {
            iswi.x = aswi.right() + m.pad;
        }
        let mut ieye = Rect::new(r.right() - m.corner - m.pad - m.icon, iswi.y, m.icon, m.icon);
        if ieye.intersects(aeye) {
            ieye.x = aeye.x - m.pad - m.icon;
        }
        let top_row = r.strip(Edge::Top, m.tab_h);
        let mut lead_end = if many { iswi.right() } else { r.x + m.corner };
        if aswi.intersects(&top_row) {
            lead_end = lead_end.max(aswi.right());
        }
        let mut trail_start = ieye.x;
        if aeye.intersects(&top_row) {
            trail_start = trail_start.min(aeye.x);
        }
        let bar = (!plain && ia.bar.visible(ia.stack.len())).then(|| (&ia.bar, ia.stack.tabs.iter().map(|t| t.id).collect::<Vec<_>>()));
        let panels = (!plain && !tab.panels.is_empty()).then(|| (&tab.panels, PanelOwner::View(tab.id)));
        let chrome = plan_chrome(r, Leaf::Iare(iare), bar, panels, lead_end - r.x + m.pad, r.right() - trail_start + m.pad, m);
        iares.push(IarePlan { iare, rect: r, bar: chrome.bar, tab: tab.id, panels: chrome.panels, content: chrome.inner, iswi: many.then_some(iswi), ieye, compact });
    }
    Some(FramePlan {
        frame: id,
        rect,
        iares,
        splitters: splitters.into_iter().map(|s| splitter_plan(s, TilingOwner::Frame(id), |l| Leaf::Iare(IareId(l)))).collect(),
    })
}

struct Chrome {
    bar: Option<BarPlan>,
    panels: Vec<PanelPlan>,
    inner: Rect,
}

/// Places the tab bar and the edge panels of one area (of either level) and
/// returns what is left inside. `lead` and `trail` are the widths kept free
/// at the two ends of a top bar for the corner icons.
fn plan_chrome(rect: Rect, leaf: Leaf, bar: Option<(&TabBar, Vec<TabId>)>, panels: Option<(&PanelSet, PanelOwner)>, lead: f32, trail: f32, m: &Metrics) -> Chrome {
    let mut inner = rect;
    let mut bar_plan = None;
    let mut out = Vec::new();

    // A vertical tab bar takes its column first; a horizontal one is placed below.
    let mut hbar = None;
    if let Some((b, tabs)) = bar {
        if b.edge.is_side() {
            let col = inner.cut(b.edge, m.vbar_w.min(inner.w * 0.5));
            bar_plan = Some(plan_vbar(leaf, b, &tabs, col, m));
        } else {
            hbar = Some((b, tabs));
        }
    }

    let corners = panels.map(|(set, _)| set.corners).unwrap_or_default();
    let mut lead = lead;
    let mut trail = trail;
    let mut place = |edge: Edge, inner: &mut Rect, lead: &mut f32, trail: &mut f32, under_bar: bool| {
        let Some((set, owner)) = panels else { return };
        let Some(p) = set.get(edge) else { return };
        let extent = if edge.is_side() { inner.w } else { inner.h };
        let open = p.is_open();
        let size = if open { p.clamped_size().min(extent * 0.8) } else { 0.0 };
        let r = inner.strip(edge, size);
        // A top panel that reaches the top of its area leaves the icons' places free.
        let inset = if edge == Edge::Top && !under_bar && (inner.y - rect.y).abs() < 0.5 { (*lead, *trail) } else { (0.0, 0.0) };
        if open && p.mode == PanelMode::Pushy {
            inner.cut(edge, size);
            // A pushy side panel that reaches the corners pushes the top bar's
            // tabs along; the corner icons then sit over the panel's blank row.
            if corners == CornerOwner::Sides {
                match edge {
                    Edge::Left => *lead = 0.0,
                    Edge::Right => *trail = 0.0,
                    _ => {}
                }
            }
        }
        out.push(plan_panel(p, owner, r, open, inset, m));
    };
    // Returns whether a bar now lies along the top edge.
    let mut place_bar = |inner: &mut Rect, lead: f32, trail: f32| -> bool {
        let mut top_bar = false;
        if let Some((b, tabs)) = hbar.take() {
            // The corner icons are at the top; a bottom bar only keeps clear of the corner caps.
            let (lead, trail) = if b.edge == Edge::Top { (lead.max(m.corner), trail.max(m.corner)) } else { (m.corner, m.corner) };
            let avail = inner.w - lead - trail - 2.0 * (m.icon + m.pad);
            let rows = bar_rows(b, tabs.len(), avail, m);
            let row = inner.cut(b.edge, rows.visible as f32 * m.tab_h);
            top_bar = b.edge == Edge::Top;
            bar_plan = Some(plan_hbar(leaf, b, &tabs, row, lead, trail, &rows, m));
        }
        top_bar
    };

    match corners {
        CornerOwner::Sides => {
            place(Edge::Left, &mut inner, &mut lead, &mut trail, false);
            place(Edge::Right, &mut inner, &mut lead, &mut trail, false);
            let top_bar = place_bar(&mut inner, lead, trail);
            place(Edge::Top, &mut inner, &mut lead, &mut trail, top_bar);
            place(Edge::Bottom, &mut inner, &mut lead, &mut trail, top_bar);
        }
        CornerOwner::Ends => {
            let top_bar = place_bar(&mut inner, lead, trail);
            place(Edge::Top, &mut inner, &mut lead, &mut trail, top_bar);
            place(Edge::Bottom, &mut inner, &mut lead, &mut trail, top_bar);
            place(Edge::Left, &mut inner, &mut lead, &mut trail, top_bar);
            place(Edge::Right, &mut inner, &mut lead, &mut trail, top_bar);
        }
    }
    Chrome { bar: bar_plan, panels: out, inner }
}

struct Rows {
    tab_w: f32,
    per_row: usize,
    total: usize,
    visible: usize,
}

/// Tabs keep their preferred width while they fit in the allowed rows, then
/// shrink down to the smallest width, and after that the bar scrolls by rows.
fn bar_rows(bar: &TabBar, n: usize, avail: f32, m: &Metrics) -> Rows {
    let n = n.max(1);
    let max_rows = bar.max_rows.max(1) as usize;
    let avail = avail.max(m.tab_min_w);
    let per_row_pref = ((avail / m.tab_w).floor() as usize).max(1);
    let (tab_w, per_row) = if n <= per_row_pref * max_rows {
        (m.tab_w.min(avail), per_row_pref)
    } else {
        let wanted = n.div_ceil(max_rows);
        let w = (avail / wanted as f32).max(m.tab_min_w);
        (w, ((avail / w).floor() as usize).max(1))
    };
    let total = n.div_ceil(per_row);
    Rows { tab_w, per_row, total, visible: total.min(max_rows) }
}

fn plan_hbar(leaf: Leaf, bar: &TabBar, tabs: &[TabId], row: Rect, lead: f32, trail: f32, rows: &Rows, m: &Metrics) -> BarPlan {
    let scroll = (bar.scroll as usize).min(rows.total - rows.visible);
    let x0 = row.x + lead;
    let mut out = Vec::new();
    let mut end = (x0, row.y);
    for (i, tab) in tabs.iter().enumerate() {
        let (r, c) = (i / rows.per_row, i % rows.per_row);
        if r < scroll || r >= scroll + rows.visible {
            continue;
        }
        let rect = Rect::new(x0 + c as f32 * rows.tab_w, row.y + (r - scroll) as f32 * m.tab_h, rows.tab_w, m.tab_h);
        end = (rect.right(), rect.y);
        out.push(TabRect { tab: *tab, rect });
    }
    let button = |x: f32, y: f32| Rect::new(x, y + (m.tab_h - m.icon) / 2.0, m.icon, m.icon);
    let mover = button(row.right() - trail - m.icon - m.pad, row.bottom() - m.tab_h);
    let plus = button((end.0 + m.pad).min(mover.x - m.icon - m.pad), end.1);
    BarPlan { leaf, edge: bar.edge, rect: row, tabs: out, plus, mover, total_rows: rows.total, visible_rows: rows.visible, scroll, per_row: rows.per_row }
}

fn plan_vbar(leaf: Leaf, bar: &TabBar, tabs: &[TabId], col: Rect, m: &Metrics) -> BarPlan {
    // The first row stays free for the corner icons, the last for the buttons.
    let mut region = col;
    region.cut(Edge::Top, m.tab_h);
    let buttons = region.cut(Edge::Bottom, m.tab_h);
    let fit = ((region.h / m.tab_h).floor() as usize).max(1);
    let total = tabs.len().max(1);
    let visible = fit.min(total);
    let scroll = (bar.scroll as usize).min(total - visible);
    let out = tabs
        .iter()
        .enumerate()
        .skip(scroll)
        .take(visible)
        .map(|(i, tab)| TabRect { tab: *tab, rect: Rect::new(region.x, region.y + (i - scroll) as f32 * m.tab_h, region.w, m.tab_h) })
        .collect();
    let y = buttons.y + (m.tab_h - m.icon) / 2.0;
    BarPlan {
        leaf,
        edge: bar.edge,
        rect: col,
        tabs: out,
        plus: Rect::new(buttons.x + m.pad, y, m.icon, m.icon),
        mover: Rect::new(buttons.right() - m.icon - m.pad, y, m.icon, m.icon),
        total_rows: total,
        visible_rows: visible,
        scroll,
        per_row: 1,
    }
}

fn plan_panel(p: &Panel, owner: PanelOwner, rect: Rect, open: bool, inset: (f32, f32), m: &Metrics) -> PanelPlan {
    let edge = p.edge;
    let side = edge.is_side();
    let hw = m.handle_w;
    let len = m.handle_len.min(if side { rect.h } else { rect.w } * 0.6);
    let (cx, cy) = rect.center();
    // An open panel's handle straddles its inner edge; a closed one lies just inside the area.
    let handle = match edge {
        Edge::Left => Rect::new(rect.right() - if open { hw / 2.0 } else { 0.0 }, cy - len / 2.0, hw, len),
        Edge::Right => Rect::new(rect.x - if open { hw / 2.0 } else { hw }, cy - len / 2.0, hw, len),
        Edge::Top => Rect::new(cx - len / 2.0, rect.bottom() - if open { hw / 2.0 } else { 0.0 }, len, hw),
        Edge::Bottom => Rect::new(cx - len / 2.0, rect.y - if open { hw / 2.0 } else { hw }, len, hw),
    };
    let grow = (m.handle_hit - hw) / 2.0;
    let handle_hit = if side { Rect::new(handle.x - grow, handle.y, m.handle_hit, handle.h) } else { Rect::new(handle.x, handle.y - grow, handle.w, m.handle_hit) };
    let mut plan = PanelPlan {
        owner,
        edge,
        open,
        flying: p.mode == PanelMode::Flying,
        rect,
        handle,
        handle_hit,
        back_rect: Rect::ZERO,
        back: Vec::new(),
        back_scroll: 0.0,
        back_max_scroll: 0.0,
        reel_rect: Rect::ZERO,
        reel: Vec::new(),
        reel_total: 0,
        reel_visible: 0,
        reel_scroll: 0,
        reel_per_line: 0,
        reel_divider: Rect::ZERO,
        body: Rect::ZERO,
        sections: Vec::new(),
    };
    if !open || rect.is_empty() {
        return plan;
    }
    let mut body = rect;
    if side {
        // The blank row that leaves room for the corner icons.
        body.cut(Edge::Top, m.tab_h.min(body.h));
    } else {
        body.cut(Edge::Left, inset.0.min(body.w * 0.4));
        body.cut(Edge::Right, inset.1.min(body.w * 0.4));
    }
    let many = p.stack.len() > 1;
    let in_strip = |strip: Strip| p.stack.tabs.iter().filter(|t| t.strip == strip).map(|t| t.id).collect::<Vec<_>>();
    let (back, reel) = (in_strip(Strip::Back), in_strip(Strip::Reel));
    if many && !back.is_empty() {
        // The back runs along the outer edge of the panel.
        let limit = if side { body.w } else { body.h } * 0.5;
        plan.back_rect = body.cut(edge, m.strip.min(limit));
        let length = if side { plan.back_rect.h } else { plan.back_rect.w };
        plan.back_max_scroll = (back.len() as f32 * m.ptab_len - length).max(0.0);
        plan.back_scroll = p.back_scroll.clamp(0.0, plan.back_max_scroll);
        plan.back = back_tabs(&back, plan.back_rect, side, m.ptab_len, plan.back_scroll);
    }
    if many && !reel.is_empty() {
        // The reel sits at an end: rows at the top of a side panel, columns at
        // the left of a top or bottom one. It takes at most half the panel.
        let (end, thick, along, across) = if side { (Edge::Top, m.tab_h, body.w, body.h) } else { (Edge::Left, m.strip, body.h, body.w) };
        let per_line = ((along / m.ptab_len).floor() as usize).max(1);
        let total = reel.len().div_ceil(per_line);
        let room = ((across * 0.5 / thick).floor() as usize).max(1);
        let visible = (p.reel_rows.max(1) as usize).min(total).min(room);
        let scroll = (p.reel_scroll as usize).min(total - visible);
        plan.reel_rect = body.cut(end, visible as f32 * thick);
        plan.reel_divider = body.cut(end, m.pad);
        let cell = along / per_line as f32;
        for (i, tab) in reel.iter().enumerate() {
            let line = i / per_line;
            if line < scroll || line >= scroll + visible {
                continue;
            }
            let (l, c) = ((line - scroll) as f32 * thick, (i % per_line) as f32 * cell);
            let r = &plan.reel_rect;
            let rect = if side { Rect::new(r.x + c, r.y + l, cell, thick) } else { Rect::new(r.x + l, r.y + c, thick, cell) };
            plan.reel.push(TabRect { tab: *tab, rect });
        }
        (plan.reel_total, plan.reel_visible, plan.reel_scroll, plan.reel_per_line) = (total, visible, scroll, per_line);
    }
    plan.body = body;
    if let Some(tab) = p.stack.active_tab() {
        let mut rest = body;
        for s in &tab.sections {
            if rest.is_empty() {
                break;
            }
            if side {
                // Sections of a side panel are stacked, each under its header.
                let header = rest.cut(Edge::Top, m.section_h);
                let sbody = if s.collapsed { Rect::new(header.x, header.bottom(), header.w, 0.0) } else { rest.cut(Edge::Top, m.section_body) };
                plan.sections.push(SectionPlan { section: s.id, header, body: sbody, collapsed: s.collapsed });
            } else {
                // Sections of a top or bottom panel stand side by side.
                let mut col = rest.cut(Edge::Left, if s.collapsed { m.section_h } else { m.section_w });
                let (header, sbody) = if s.collapsed { (col, Rect::new(col.x, col.bottom(), col.w, 0.0)) } else { (col.cut(Edge::Top, m.section_h), col) };
                plan.sections.push(SectionPlan { section: s.id, header, body: sbody, collapsed: s.collapsed });
            }
        }
    }
    plan
}

/// The tabs of a back that show when it is scrolled by `scroll`.
fn back_tabs(tabs: &[TabId], strip: Rect, vertical: bool, len: f32, scroll: f32) -> Vec<TabRect> {
    let length = if vertical { strip.h } else { strip.w };
    tabs.iter()
        .enumerate()
        .filter_map(|(i, tab)| {
            let at = i as f32 * len - scroll;
            let rect = if vertical { Rect::new(strip.x, strip.y + at, strip.w, len) } else { Rect::new(strip.x + at, strip.y, len, strip.h) };
            (at + len > 0.0 && at < length).then_some(TabRect { tab: *tab, rect })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::AppCatalog;
    use crate::ops::Command;

    fn catalog() -> AppCatalog {
        AppCatalog::from_yaml(include_str!("../../../config/apps.yaml")).unwrap()
    }

    #[test]
    fn every_part_lies_inside_its_parent() {
        let catalog = catalog();
        let ws = Workspace::starter(&catalog);
        let rect = Rect::new(0.0, 0.0, 1600.0, 900.0);
        let plan = plan_window(&ws, &ws.windows[0], rect, &Metrics::default());
        assert_eq!(plan.areas.len(), ws.areas.len());
        for a in &plan.areas {
            assert!(rect.contains_rect(&a.rect));
            assert!(a.rect.contains_rect(&a.body), "area {}: body outside", a.area);
            for p in &a.panels {
                assert!(a.rect.contains_rect(&p.rect), "area {}: panel outside", a.area);
                for s in &p.sections {
                    assert!(p.rect.contains_rect(&s.header));
                }
            }
            if let Some(f) = &a.frame {
                for i in &f.iares {
                    assert!(a.body.contains_rect(&i.rect), "internal area {} outside its app", i.iare);
                    assert!(i.rect.contains_rect(&i.content));
                    assert!(!i.content.is_empty());
                }
                for (n, x) in f.iares.iter().enumerate() {
                    for y in &f.iares[n + 1..] {
                        assert!(!x.rect.intersects(&y.rect), "internal areas overlap");
                    }
                }
            }
        }
    }

    #[test]
    fn a_pushy_panel_takes_space_and_a_flying_one_does_not() {
        let catalog = catalog();
        let mut ws = Workspace::starter(&catalog);
        let rect = Rect::new(0.0, 0.0, 1600.0, 900.0);
        let m = Metrics::default();
        let (frame, edge) = ws.frames.iter().find_map(|(id, f)| f.panels.panels.iter().find(|p| p.open).map(|p| (*id, p.edge))).expect("an open app panel");
        let area = ws.area_of_frame(frame).unwrap();
        let body = |ws: &Workspace| plan_window(ws, &ws.windows[0], rect, &m).area(area).unwrap().body;
        let pushy = body(&ws);
        ws.apply(&catalog, &Command::PanelConfig { owner: PanelOwner::Frame(frame), edge, open: None, size: None, mode: Some(PanelMode::Flying), collapsible: None }).unwrap();
        let flying = body(&ws);
        ws.apply(&catalog, &Command::PanelToggle { owner: PanelOwner::Frame(frame), edge }).unwrap();
        let closed = body(&ws);
        assert!(pushy.w < flying.w || pushy.h < flying.h);
        assert_eq!(flying, closed);
    }

    #[test]
    fn a_reel_of_a_bottom_panel_stands_in_columns() {
        let catalog = catalog();
        let mut ws = Workspace::starter(&catalog);
        let rect = Rect::new(0.0, 0.0, 1600.0, 900.0);
        // The bottom panel of Explorer has three tabs in its reel.
        let has_reel = |p: &Panel| p.stack.tabs.iter().any(|t| t.strip == Strip::Reel);
        let frame = ws.frames.iter().find(|(_, f)| f.panels.get(Edge::Bottom).is_some_and(has_reel)).map(|(id, _)| *id).expect("a bottom panel with a reel");
        let owner = PanelOwner::Frame(frame);
        ws.apply(&catalog, &Command::PanelConfig { owner, edge: Edge::Bottom, open: Some(true), size: None, mode: None, collapsible: None }).unwrap();
        // Two columns asked for, scrolled further than there is: the last two show.
        ws.apply(&catalog, &Command::PanelStrips { owner, edge: Edge::Bottom, reel_rows: Some(2), reel_scroll: Some(9), back_scroll: None }).unwrap();
        let plan = plan_window(&ws, &ws.windows[0], rect, &Metrics::default());
        let p = plan.areas.iter().flat_map(|a| a.panels.iter()).find(|p| p.owner == owner && p.edge == Edge::Bottom).expect("drawn");
        assert_eq!((p.reel_per_line, p.reel_total, p.reel_visible, p.reel_scroll), (1, 3, 2, 1));
        assert_eq!(p.reel.len(), 2);
        for t in &p.reel {
            assert!(t.rect.h > t.rect.w, "a column holds standing tabs");
            assert!(p.reel_rect.contains_rect(&t.rect));
        }
        assert!(p.reel_divider.x >= p.reel_rect.right());
        assert!(p.sections.iter().all(|s| s.header.x >= p.reel_divider.right()), "the sections begin after the reel");
    }

    #[test]
    fn a_change_that_leaves_an_area_too_small_is_found() {
        let catalog = catalog();
        let mut ws = Workspace::starter(&catalog);
        let rect = Rect::new(0.0, 0.0, 1600.0, 900.0);
        let m = Metrics::default();
        let windows = [(ws.windows[0].id, rect)];
        let area = *ws.areas.keys().next().unwrap();
        // Halving an area again and again: at some point there is no room.
        let mut refused = None;
        for n in 0..12 {
            let mut after = ws.clone();
            after.apply(&catalog, &Command::TileSplit { leaf: Leaf::Area(area), axis: Axis::Vertical, frac: 0.5, new_first: false }).unwrap();
            if let Some(why) = too_small(&ws, &after, &windows, &m) {
                refused = Some((n, why));
                break;
            }
            ws = after;
        }
        let (n, why) = refused.expect("refused before twelve splits");
        assert!(n >= 1, "the first split fits");
        assert!(why.contains("no room"), "{why}");
        // In a window too small for anything, what was already small is let be.
        let tiny = [(ws.windows[0].id, Rect::new(0.0, 0.0, 200.0, 150.0))];
        let mut after = ws.clone();
        after.apply(&catalog, &Command::TabBarSet { leaf: Leaf::Area(area), edge: Some(Edge::Bottom), show: None, max_rows: None, scroll: None }).unwrap();
        assert_eq!(too_small(&ws, &after, &tiny, &m), None);
    }

    #[test]
    fn full_screen_shows_one_area() {
        let catalog = catalog();
        let mut ws = Workspace::starter(&catalog);
        let rect = Rect::new(0.0, 0.0, 1600.0, 900.0);
        ws.apply(&catalog, &Command::FullscreenToggle { internal: false }).unwrap();
        let plan = plan_window(&ws, &ws.windows[0], rect, &Metrics::default());
        assert_eq!(plan.areas.len(), 1);
        assert_eq!(plan.areas[0].rect, rect);
        ws.apply(&catalog, &Command::FullscreenToggle { internal: false }).unwrap();
        ws.apply(&catalog, &Command::FullscreenToggle { internal: true }).unwrap();
        let plan = plan_window(&ws, &ws.windows[0], rect, &Metrics::default());
        let iares = &plan.areas[0].frame.as_ref().unwrap().iares;
        assert_eq!(iares.len(), 1);
        assert_eq!(iares[0].content, rect);
    }

    #[test]
    fn an_app_handle_pushes_an_internal_handle_aside() {
        let text = "apps:\n  - id: demo\n    name: Demo\n    hue: 10\n    iares:\n      - id: main\n        name: Main\n        panels:\n          - { edge: right, size: 120, tabs: [{ title: Inner, sections: [One] }] }\n    panels:\n      - { edge: right, size: 160, tabs: [{ title: Outer, sections: [Two] }] }\n";
        let catalog = AppCatalog::from_yaml(text).unwrap();
        let mut ws = Workspace::empty();
        ws.new_window();
        let area = AreaId(ws.windows[0].tiling.leaves()[0]);
        ws.apply(&catalog, &Command::AppOpen { app: "demo".into(), area, tab: None }).unwrap();
        let m = Metrics::default();
        let plan = plan_window(&ws, &ws.windows[0], Rect::new(0.0, 0.0, 900.0, 600.0), &m);
        let a = &plan.areas[0];
        let outer = &a.panels[0];
        let inner = &a.frame.as_ref().unwrap().iares[0].panels[0];
        // Both panels are closed, so both handles would sit at the middle of the right edge.
        assert!(!outer.open && !inner.open);
        assert!(!inner.handle_hit.intersects(&outer.handle_hit), "the internal handle moved out of the way");
        assert!(a.rect.contains_rect(&inner.handle));
        assert_eq!(inner.handle.x, a.rect.right() - m.handle_w, "it stayed on its edge");
    }

    #[test]
    fn neighbours_are_found_in_each_direction() {
        let catalog = catalog();
        let ws = Workspace::starter(&catalog);
        let plan = plan_window(&ws, &ws.windows[0], Rect::new(0.0, 0.0, 1600.0, 900.0), &Metrics::default());
        let first = plan.areas[0].area;
        let right = plan.neighbour(Leaf::Area(first), Dir::Right).expect("an area to the right");
        assert_eq!(plan.neighbour(right, Dir::Left), Some(Leaf::Area(first)));
        assert_eq!(plan.neighbour(Leaf::Area(first), Dir::Left), None);
    }
}
