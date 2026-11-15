//! Dragging tabs: which tabs move together, where they may be dropped, and
//! what is drawn while the drag lasts.
//!
//! The model decides what a drop means (`Command::TabMove`) and whether it is
//! allowed. This file only finds the target under the pointer.

use crate::shell::{Cx, er};
use crate::theme::Theme;
use egui::{Align2, Color32, CursorIcon, Id, Pos2, Response, Stroke, StrokeKind, pos2, vec2};
use umodo_layout::plan::{BarPlan, PanelPlan, TabRect};
use umodo_layout::{Command, Edge, InstanceId, Leaf, PanelOwner, Rect as URect, Strip, TabId, TabLoc, TabTarget, WindowId, Workspace};

/// The tabs that may be selected and dragged together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Group {
    /// App tabs.
    App,
    /// Internal tabs of one running app.
    Internal(InstanceId),
    /// Panel tabs of one app or view. Side panels and top or bottom panels do not mix.
    Panel { owner: PanelOwner, side: bool },
}

impl Group {
    fn is_internal(self) -> bool {
        matches!(self, Group::Internal(_) | Group::Panel { owner: PanelOwner::View(_), .. })
    }
}

/// A drag of tabs in progress.
pub(crate) struct TabDrag {
    pub(crate) tabs: Vec<TabId>,
    pub(crate) group: Group,
    /// The window the drag began in.
    pub(crate) window: WindowId,
    pub(crate) label: String,
    pub(crate) color: Color32,
}

/// What a drop at the pointer would do.
struct Hover {
    to: TabTarget,
    /// The rectangle the tabs would take.
    shade: Option<URect>,
    /// Where the tabs would be inserted in a bar.
    line: Option<[Pos2; 2]>,
    /// Said beside the pointer when the target has no place of its own on screen.
    note: Option<String>,
}

enum Target {
    Drop(Hover),
    /// The model does not allow it, and says why.
    Refused(String),
    Nothing,
}

/// How windows are called in menus and during a drag.
pub fn window_name(index: usize) -> String {
    if index == 0 { "Main Window".to_string() } else { format!("Window {}", index + 1) }
}

/// The boxes shown at the bottom of a window while tabs are dragged: one for
/// a new window, then one for every other window. They make it possible to
/// send a tab to another window without knowing where that window is on
/// the screen.
pub fn window_boxes(ws: &Workspace, th: &Theme, window: WindowId, rect: URect) -> Vec<(TabTarget, URect, String)> {
    let d = &th.drag;
    let mut names = vec![(TabTarget::NewWindow, "New Window".to_string())];
    for (n, w) in ws.windows.iter().enumerate() {
        if w.id != window {
            names.push((TabTarget::Window { window: w.id }, window_name(n)));
        }
    }
    let step = d.box_w + d.box_gap;
    let x0 = rect.x + (rect.w - (names.len() as f32 * step - d.box_gap)) / 2.0;
    let y = rect.bottom() - d.box_h - d.box_lift;
    names.into_iter().enumerate().map(|(i, (to, name))| (to, URect::new(x0 + i as f32 * step, y, d.box_w, d.box_h), name)).collect()
}

const PRIMARY: egui::PointerButton = egui::PointerButton::Primary;

fn distance(r: &URect, p: Pos2) -> f32 {
    let dx = (r.x - p.x).max(p.x - r.right()).max(0.0);
    let dy = (r.y - p.y).max(p.y - r.bottom()).max(0.0);
    dx.hypot(dy)
}

impl Cx<'_> {
    // ----- selection ---------------------------------------------------------------

    pub(crate) fn group_of(&self, tab: TabId) -> Option<Group> {
        match self.ws.locate_tab(tab)? {
            TabLoc::App { .. } => Some(Group::App),
            TabLoc::Internal { iare, .. } => self.ws.instance_of_iare(iare).map(Group::Internal),
            TabLoc::Panel { owner, edge, .. } => Some(Group::Panel { owner, side: edge.is_side() }),
        }
    }

    /// The tabs that share a bar (or a panel strip) with `tab`, in order, and the active one.
    fn row_of(&self, tab: TabId) -> (Vec<TabId>, Option<TabId>) {
        match self.ws.locate_tab(tab) {
            Some(TabLoc::App { area, .. }) => {
                let s = &self.ws.areas[&area].stack;
                (s.tabs.iter().map(|t| t.id).collect(), s.active_id())
            }
            Some(TabLoc::Internal { iare, .. }) => {
                let s = &self.ws.iares[&iare].stack;
                (s.tabs.iter().map(|t| t.id).collect(), s.active_id())
            }
            Some(TabLoc::Panel { owner, edge, .. }) => {
                let Some(p) = self.ws.panels(owner).and_then(|s| s.get(edge)) else { return (Vec::new(), None) };
                let strip = p.stack.get(tab).map(|t| t.strip);
                (p.stack.tabs.iter().filter(|t| Some(t.strip) == strip).map(|t| t.id).collect(), p.stack.active_id())
            }
            None => (Vec::new(), None),
        }
    }

    /// A click on a tab. Plain: the tab comes to the front. With Ctrl: it
    /// joins or leaves the selection. With Shift: everything from the last
    /// tab clicked to this one is selected.
    pub(crate) fn tab_click(&mut self, tab: TabId) {
        let group = self.group_of(tab);
        // A selection holds tabs of one kind only.
        if self.gest.selected.iter().any(|t| self.group_of(*t) != group) {
            self.gest.selected.clear();
        }
        let (row, active) = self.row_of(tab);
        let active = active.filter(|a| row.contains(a));
        if self.shift {
            let anchor = self.gest.anchor.filter(|a| row.contains(a)).or(active).unwrap_or(tab);
            let at = |t: TabId| row.iter().position(|x| *x == t);
            if let (Some(a), Some(b)) = (at(anchor), at(tab)) {
                self.gest.selected = row[a.min(b)..=a.max(b)].to_vec();
            }
            self.gest.anchor = Some(anchor);
        } else if self.ctrl {
            // As in a browser, the tab in front is part of a selection that starts.
            if self.gest.selected.is_empty() {
                self.gest.selected.extend(active.filter(|a| *a != tab));
            }
            match self.gest.selected.iter().position(|t| *t == tab) {
                Some(i) => {
                    self.gest.selected.remove(i);
                }
                None => self.gest.selected.push(tab),
            }
            self.gest.anchor = Some(tab);
        } else {
            self.gest.selected.clear();
            self.gest.anchor = Some(tab);
            self.cmd(Command::TabActivate { tab });
        }
    }

    // ----- the drag ------------------------------------------------------------------

    /// Call for every tab, every frame: starts, follows and ends a drag of it.
    pub(crate) fn tab_drag(&mut self, resp: &Response, tab: TabId, label: &str, color: Color32) {
        if resp.drag_started_by(PRIMARY) {
            let Some(group) = self.group_of(tab) else { return };
            // A selected tab takes the selection with it; any other tab goes alone.
            let mut tabs = if self.gest.selected.contains(&tab) { self.gest.selected.clone() } else { vec![tab] };
            if tabs.len() == 1 {
                self.gest.selected.clear();
            }
            tabs.retain(|t| self.group_of(*t) == Some(group));
            // They arrive in the order they are in now.
            tabs.sort_by_key(|t| match self.ws.locate_tab(*t) {
                Some(TabLoc::App { area, index }) => (area.0, index),
                Some(TabLoc::Internal { iare, index }) => (iare.0, index),
                Some(TabLoc::Panel { edge, index, .. }) => (edge as u64, index),
                None => (u64::MAX, 0),
            });
            let label = if tabs.len() > 1 { format!("{label}  +{}", tabs.len() - 1) } else { label.to_string() };
            self.gest.tab_drag = Some(TabDrag { tabs, group, window: self.window, label, color });
            self.gest.zone = None;
        }
        if !(resp.dragged_by(PRIMARY) || resp.drag_stopped()) {
            return;
        }
        let Some(drag) = self.gest.tab_drag.take() else { return };
        if !drag.tabs.contains(&tab) {
            self.gest.tab_drag = Some(drag);
            return;
        }
        if resp.drag_stopped() {
            // Esc ends a drag too; only letting the button go drops the tabs.
            if self.dropped(resp) {
                let pos = self.pointer();
                if let Target::Drop(hover) = self.drop_target(&drag, pos) {
                    self.cmd(Command::TabMove { tabs: drag.tabs, to: hover.to });
                    self.gest.selected.clear();
                }
            }
            self.gest.zone = None;
            return;
        }
        let pos = self.pointer();
        let target = self.drop_target(&drag, pos);
        self.paint_drag(&drag, pos, &target);
        self.gest.tab_drag = Some(drag);
    }

    fn drop_target(&mut self, drag: &TabDrag, pos: Option<Pos2>) -> Target {
        let movable = !matches!(drag.group, Group::Panel { .. });
        let inside = pos.filter(|p| self.plan.rect.contains(p.x, p.y));
        let found = match (inside, drag.group) {
            // The pointer left the window: the tabs get a window of their own.
            (None, _) => movable.then(|| Hover { to: TabTarget::NewWindow, shade: None, line: None, note: Some("to a new window".into()) }),
            (Some(p), Group::Panel { owner, side }) => self.panel_drop(drag, owner, side, p),
            (Some(p), group) => self.window_box_at(p).or_else(|| {
                let plan = self.plan;
                if group == Group::App {
                    let a = plan.area_at(p.x, p.y)?;
                    self.leaf_drop(drag, Leaf::Area(a.area), a.rect, a.bar.as_ref(), p)
                } else {
                    let i = plan.iare_at(p.x, p.y)?;
                    self.leaf_drop(drag, Leaf::Iare(i.iare), i.rect, i.bar.as_ref(), p)
                }
            }),
        };
        let Some(hover) = found else { return Target::Nothing };
        // The model has the last word: a rehearsal on a copy says whether the drop is allowed.
        let cmd = Command::TabMove { tabs: drag.tabs.clone(), to: hover.to.clone() };
        let mut after = self.ws.clone();
        match after.apply(self.cat, &cmd) {
            Ok(()) => match umodo_layout::plan::too_small(self.ws, &after, &[(self.window, self.plan.rect)], &self.th.metrics) {
                Some(why) => Target::Refused(why),
                None => Target::Drop(hover),
            },
            Err(e) => Target::Refused(e.to_string()),
        }
    }

    fn window_box_at(&self, p: Pos2) -> Option<Hover> {
        let boxes = window_boxes(self.ws, self.th, self.window, self.plan.rect);
        let (to, rect, name) = boxes.into_iter().find(|(_, r, _)| r.contains(p.x, p.y))?;
        Some(Hover { to, shade: Some(rect), line: None, note: Some(format!("to {}", name.to_lowercase())) })
    }

    /// The tabs of an area's stack with whether each is pinned.
    fn stack_of(&self, leaf: Leaf) -> Vec<(TabId, bool)> {
        match leaf {
            Leaf::Area(a) => self.ws.areas.get(&a).map(|a| a.stack.tabs.iter().map(|t| (t.id, t.pinned)).collect()),
            Leaf::Iare(i) => self.ws.iares.get(&i).map(|i| i.stack.tabs.iter().map(|t| (t.id, t.pinned)).collect()),
        }
        .unwrap_or_default()
    }

    /// A drop on an area of either level: on its bar the tabs are inserted
    /// there, in its middle they are added to its tabs, and on one of the
    /// four bands along its edges they split it and take the new part.
    fn leaf_drop(&mut self, drag: &TabDrag, leaf: Leaf, rect: URect, bar: Option<&BarPlan>, p: Pos2) -> Option<Hover> {
        let ids = self.stack_of(leaf);
        if let Some(b) = bar.filter(|b| b.rect.contains(p.x, p.y)) {
            let (index, line) = self.insertion(drag, &ids, &b.tabs, b.edge.is_side(), p);
            return Some(Hover { to: TabTarget::Stack { leaf, index: Some(index) }, shade: None, line, note: None });
        }
        let here = |t: &TabId| ids.iter().any(|(id, _)| id == t);
        match self.steady_zone(leaf, rect, p) {
            // Tabs that are all here already have nowhere to go in the middle.
            None if drag.tabs.iter().all(here) => None,
            None => Some(Hover { to: TabTarget::Stack { leaf, index: None }, shade: Some(rect), line: None, note: None }),
            // Splitting an area off for all of its own tabs would change nothing.
            Some(_) if ids.iter().all(|(id, _)| drag.tabs.contains(id)) => None,
            Some(edge) => {
                let half = if edge.is_side() { rect.w } else { rect.h } / 2.0;
                Some(Hover { to: TabTarget::Split { leaf, edge }, shade: Some(rect.strip(edge, half)), line: None, note: None })
            }
        }
    }

    /// The band along an edge that the pointer is in, or `None` in the
    /// middle. Near a diagonal the band changes only once the pointer is
    /// clearly inside the other one, so that it does not flicker.
    fn steady_zone(&mut self, leaf: Leaf, r: URect, p: Pos2) -> Option<Edge> {
        let d = &self.th.drag;
        let band = (r.w.min(r.h) * d.band).clamp(d.band_min, d.band_max.max(d.band_min));
        let nearest = r.nearest_edge(p.x, p.y);
        if r.distance_to(nearest, p.x, p.y) >= band {
            self.gest.zone = None;
            return None;
        }
        let edge = match self.gest.zone {
            Some((l, z)) if l == leaf && z != nearest && r.distance_to(nearest, p.x, p.y) + 12.0 > r.distance_to(z, p.x, p.y) => z,
            _ => nearest,
        };
        self.gest.zone = Some((leaf, edge));
        Some(edge)
    }

    /// Where in a row of tabs a drop at `p` lands: the index in the whole
    /// stack `ids`, and the line that marks it. `shown` are the tabs drawn.
    fn insertion(&self, drag: &TabDrag, ids: &[(TabId, bool)], shown: &[TabRect], vertical: bool, p: Pos2) -> (usize, Option<[Pos2; 2]>) {
        let before = |r: &URect| if vertical { [pos2(r.x, r.y), pos2(r.right(), r.y)] } else { [pos2(r.x, r.y), pos2(r.x, r.bottom())] };
        let after = |r: &URect| if vertical { [pos2(r.x, r.bottom()), pos2(r.right(), r.bottom())] } else { [pos2(r.right(), r.y), pos2(r.right(), r.bottom())] };
        let index_of = |t: TabId| ids.iter().position(|(id, _)| *id == t);
        // The tab nearest to the pointer, and the half of it the pointer is over.
        let nearest = shown.iter().filter(|t| index_of(t.tab).is_some()).min_by(|x, y| distance(&x.rect, p).total_cmp(&distance(&y.rect, p)));
        let Some(near) = nearest else { return (ids.len(), None) };
        let (cx, cy) = near.rect.center();
        let past = if vertical { p.y > cy } else { p.x > cx };
        let raw = index_of(near.tab).unwrap_or(ids.len()) + past as usize;
        // Pinned tabs come first: a drop cannot cross that border.
        let pinned = ids.iter().filter(|(_, pin)| *pin).count();
        let dragged_pinned = |want: bool| drag.tabs.iter().all(|t| self.pinned(*t) == want);
        let index = if dragged_pinned(false) {
            raw.max(pinned)
        } else if dragged_pinned(true) {
            raw.min(pinned)
        } else {
            raw
        };
        let rect_at = |i: usize| ids.get(i).and_then(|(id, _)| shown.iter().find(|t| t.tab == *id)).map(|t| t.rect);
        let line = if index == raw {
            Some(if past { after(&near.rect) } else { before(&near.rect) })
        } else {
            rect_at(index).map(|r| before(&r)).or_else(|| index.checked_sub(1).and_then(rect_at).map(|r| after(&r)))
        };
        (index, line)
    }

    fn pinned(&self, tab: TabId) -> bool {
        match self.ws.locate_tab(tab) {
            Some(TabLoc::App { area, .. }) => self.ws.areas[&area].stack.get(tab).is_some_and(|t| t.pinned),
            Some(TabLoc::Internal { iare, .. }) => self.ws.iares[&iare].stack.get(tab).is_some_and(|t| t.pinned),
            Some(TabLoc::Panel { owner, edge, .. }) => self.ws.panels(owner).and_then(|s| s.get(edge)).and_then(|p| p.stack.get(tab)).is_some_and(|t| t.pinned),
            None => false,
        }
    }

    // ----- panel tabs ------------------------------------------------------------------

    /// The plans of the panels of one app or view, and the rectangle they are laid out in.
    fn panel_plans(&self, owner: PanelOwner) -> Option<(URect, &[PanelPlan])> {
        let plan = self.plan;
        match owner {
            PanelOwner::Frame(f) => plan.areas.iter().find(|a| a.frame.as_ref().is_some_and(|fp| fp.frame == f)).map(|a| (a.rect, a.panels.as_slice())),
            PanelOwner::View(t) => plan.areas.iter().flat_map(|a| a.frame.iter().flat_map(|f| f.iares.iter())).find(|i| i.tab == t).map(|i| (i.rect, i.panels.as_slice())),
        }
    }

    /// A drop of panel tabs: onto a strip of a panel of the same app or view
    /// (also where a strip that is missing would be), or onto the edge where
    /// the opposite panel is or would be.
    fn panel_drop(&self, drag: &TabDrag, owner: PanelOwner, side: bool, p: Pos2) -> Option<Hover> {
        let m = &self.th.metrics;
        let (host, plans) = self.panel_plans(owner)?;
        let set = self.ws.panels(owner)?;
        let edges = if side { [Edge::Left, Edge::Right] } else { [Edge::Top, Edge::Bottom] };
        for edge in edges {
            let open = plans.iter().find(|pp| pp.edge == edge && pp.open && !pp.rect.is_empty());
            let Some(pp) = open else {
                // No open panel on this edge: a band along the edge stands for it.
                let band = host.strip(edge, self.th.drag.panel_band);
                if band.contains(p.x, p.y) {
                    return Some(Hover { to: TabTarget::Panel { owner, edge, strip: Strip::Back, index: None }, shade: Some(band), line: None, note: None });
                }
                continue;
            };
            if !pp.rect.contains(p.x, p.y) {
                continue;
            }
            let ids: Vec<(TabId, bool)> = set.get(edge).map(|panel| panel.stack.tabs.iter().map(|t| (t.id, t.pinned)).collect()).unwrap_or_default();
            // Where each strip is, or would be if it had tabs.
            let back = if pp.back.is_empty() { pp.body.strip(edge, m.strip) } else { pp.back_rect };
            let reel_end = if side { Edge::Top } else { Edge::Left };
            let reel = if pp.reel.is_empty() { pp.body.strip(reel_end, if side { m.tab_h } else { m.strip }) } else { pp.reel_rect };
            let (strip, rect, shown, vertical) = if back.contains(p.x, p.y) {
                (Strip::Back, back, &pp.back, side)
            } else if reel.contains(p.x, p.y) {
                (Strip::Reel, reel, &pp.reel, !side)
            } else {
                // Elsewhere on the panel the tabs keep the strip they are in.
                let strip = drag.tabs.first().and_then(|t| self.ws.locate_tab(*t)).and_then(|loc| match loc {
                    TabLoc::Panel { edge: from, .. } => set.get(from).and_then(|panel| panel.stack.get(drag.tabs[0])).map(|t| t.strip),
                    _ => None,
                });
                return Some(Hover { to: TabTarget::Panel { owner, edge, strip: strip.unwrap_or_default(), index: None }, shade: Some(pp.rect), line: None, note: None });
            };
            let (index, line) = if shown.is_empty() { (ids.len(), None) } else { self.insertion(drag, &ids, shown, vertical, p) };
            return Some(Hover { to: TabTarget::Panel { owner, edge, strip, index: Some(index) }, shade: line.is_none().then_some(rect), line, note: None });
        }
        None
    }

    // ----- what is drawn meanwhile --------------------------------------------------------

    fn paint_drag(&self, drag: &TabDrag, pos: Option<Pos2>, target: &Target) {
        let th = self.th;
        let ctx = self.ui.ctx();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique(("tab-drag", self.window.0))));
        let accent = th.accent(drag.group.is_internal());
        // Panel tabs stay inside their app; the other tabs may go to a window.
        if !matches!(drag.group, Group::Panel { .. }) {
            for (_, rect, name) in window_boxes(self.ws, th, self.window, self.plan.rect) {
                let r = er(rect);
                painter.rect_filled(r, 5.0, th.colors.window.0);
                painter.rect_stroke(r, 5.0, Stroke::new(1.0, accent.gamma_multiply(0.7)), StrokeKind::Inside);
                painter.text(r.center(), Align2::CENTER_CENTER, name, th.font(), th.colors.text.0);
            }
        }
        let mut reason = None;
        match target {
            Target::Drop(hover) => {
                if let Some(r) = hover.shade {
                    painter.rect_filled(er(r), 0.0, accent.gamma_multiply(0.16));
                    painter.rect_stroke(er(r), 0.0, Stroke::new(2.0, accent), StrokeKind::Inside);
                }
                if let Some(line) = hover.line {
                    painter.line_segment(line, Stroke::new(3.0, accent));
                }
                reason = hover.note.clone();
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
            Target::Refused(why) => {
                reason = Some(why.clone());
                ctx.set_cursor_icon(CursorIcon::NotAllowed);
            }
            Target::Nothing => ctx.set_cursor_icon(CursorIcon::Grabbing),
        }
        // The tab follows the pointer, with a line under it that says where
        // it would go or why it cannot go there. Both stay inside the window.
        let Some(p) = pos else { return };
        let refused = matches!(target, Target::Refused(_));
        let title = painter.layout_no_wrap(drag.label.clone(), th.font(), th.colors.text.0);
        let note = reason.map(|text| painter.layout_no_wrap(text, th.font(), if refused { Color32::BLACK } else { th.colors.text.0 }));
        let ghost_size = vec2(title.size().x + 24.0, th.metrics.tab_h - 4.0);
        let note_size = note.as_ref().map(|g| g.size() + vec2(12.0, 6.0)).unwrap_or_default();
        let size = vec2(ghost_size.x.max(note_size.x), ghost_size.y + if note.is_some() { note_size.y + 4.0 } else { 0.0 });
        let bounds = er(self.plan.rect).shrink(4.0);
        let mut at = p + vec2(14.0, 16.0);
        if at.y + size.y > bounds.bottom() {
            at.y = p.y - size.y - 10.0;
        }
        at.x = at.x.min(bounds.right() - size.x).max(bounds.left());
        at.y = at.y.max(bounds.top());
        let ghost = egui::Rect::from_min_size(at, ghost_size);
        painter.rect_filled(ghost, th.tabs.rounding, drag.color);
        painter.rect_stroke(ghost, th.tabs.rounding, Stroke::new(1.0, accent), StrokeKind::Inside);
        painter.galley(pos2(ghost.left() + 12.0, ghost.center().y - title.size().y / 2.0), title, th.colors.text.0);
        if let Some(note) = note {
            let back = egui::Rect::from_min_size(pos2(at.x, ghost.bottom() + 4.0), note_size);
            painter.rect_filled(back, 4.0, if refused { th.colors.danger.0 } else { th.colors.window.0 });
            painter.galley(back.min + vec2(6.0, 3.0), note, th.colors.text.0);
        }
    }
}
