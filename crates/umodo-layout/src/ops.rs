//! Commands: the only way a workspace changes.
//!
//! Every change the interface can make is one of these, with a name such as
//! `tile.split`. Hotkeys, menus, tests and agents send the same commands.

use crate::catalog::AppCatalog;
use crate::geom::{Axis, Edge};
use crate::ids::*;
use crate::model::*;
use crate::panels::{CornerOwner, Panel, PanelMode, PanelTab, Strip};
use crate::tabs::{TabStack, Visibility};
use crate::tiling::Tiling;
use serde::{Deserialize, Serialize};

/// Where moved tabs go.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabTarget {
    /// Into the tab bar of an area.
    Stack {
        leaf: Leaf,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Onto an edge zone of an area: the area is split and the tabs take the new part.
    Split { leaf: Leaf, edge: Edge },
    /// Into a strip of an edge panel (panel tabs only).
    Panel {
        owner: PanelOwner,
        edge: Edge,
        #[serde(default)]
        strip: Strip,
        #[serde(default)]
        index: Option<usize>,
    },
    /// Into a new window.
    NewWindow,
    /// Into another window ("Send to").
    Window { window: WindowId },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd")]
pub enum Command {
    /// Divides an area. The new part gets `frac` of it and shows the launcher
    /// (or the picker, for an internal area).
    #[serde(rename = "tile.split")]
    TileSplit {
        leaf: Leaf,
        axis: Axis,
        #[serde(default = "half")]
        frac: f32,
        #[serde(default)]
        new_first: bool,
    },
    /// `keep` grows over its neighbour `absorb`, whose tabs move into `keep`.
    #[serde(rename = "tile.join")]
    TileJoin { keep: Leaf, absorb: Leaf },
    #[serde(rename = "tile.swap")]
    TileSwap { a: Leaf, b: Leaf },
    /// Moves the border between two neighbours by `delta`, a fraction of their split.
    #[serde(rename = "tile.resize")]
    TileResize { owner: TilingOwner, path: Vec<usize>, index: usize, delta: f32 },

    #[serde(rename = "focus.set")]
    FocusSet {
        area: AreaId,
        #[serde(default)]
        iare: Option<IareId>,
    },

    /// Opens an app in an area: in the given launcher tab, in the active tab
    /// if that is a launcher, or else in a new tab.
    #[serde(rename = "app.open")]
    AppOpen {
        app: String,
        area: AreaId,
        #[serde(default)]
        tab: Option<TabId>,
    },
    /// Opens a kind of view in an internal area, the same way.
    #[serde(rename = "view.open")]
    ViewOpen {
        kind: String,
        iare: IareId,
        #[serde(default)]
        tab: Option<TabId>,
    },
    /// A new app tab showing the launcher.
    #[serde(rename = "atab.new")]
    ATabNew { area: AreaId },
    /// A new internal tab: the same kind as the active one if that kind may
    /// be open twice, otherwise the picker.
    #[serde(rename = "itab.new")]
    ITabNew { iare: IareId },

    #[serde(rename = "tab.close")]
    TabClose { tab: TabId },
    #[serde(rename = "tab.activate")]
    TabActivate { tab: TabId },
    #[serde(rename = "tab.pin")]
    TabPin { tab: TabId, pinned: bool },
    #[serde(rename = "tab.badge")]
    TabBadge {
        tab: TabId,
        #[serde(default)]
        hue: Option<f32>,
    },
    #[serde(rename = "tab.reorder")]
    TabReorder { tab: TabId, index: usize },
    #[serde(rename = "tab.move")]
    TabMove { tabs: Vec<TabId>, to: TabTarget },

    #[serde(rename = "tabbar.set")]
    TabBarSet {
        leaf: Leaf,
        #[serde(default)]
        edge: Option<Edge>,
        #[serde(default)]
        show: Option<Visibility>,
        #[serde(default)]
        max_rows: Option<u8>,
        #[serde(default)]
        scroll: Option<u16>,
    },

    #[serde(rename = "panel.set")]
    PanelConfig {
        owner: PanelOwner,
        edge: Edge,
        #[serde(default)]
        open: Option<bool>,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        mode: Option<PanelMode>,
        #[serde(default)]
        collapsible: Option<bool>,
    },
    /// How the tab strips of a panel show: the rows (in a top or bottom
    /// panel, columns) of its reel, the first of them that shows, and how far
    /// its back is scrolled. Scrolling alone makes no undo step.
    #[serde(rename = "panel.strips")]
    PanelStrips {
        owner: PanelOwner,
        edge: Edge,
        #[serde(default)]
        reel_rows: Option<u8>,
        #[serde(default)]
        reel_scroll: Option<u16>,
        #[serde(default)]
        back_scroll: Option<f32>,
    },
    #[serde(rename = "panel.toggle")]
    PanelToggle { owner: PanelOwner, edge: Edge },
    /// Moves a panel to the opposite edge, exchanging places with a panel already there.
    #[serde(rename = "panel.swap_side")]
    PanelSwapSide { owner: PanelOwner, edge: Edge },
    #[serde(rename = "panel.corners")]
    PanelCorners { owner: PanelOwner, corners: CornerOwner },
    #[serde(rename = "section.collapse")]
    SectionCollapse { section: SectionId, collapsed: bool },
    #[serde(rename = "section.move")]
    SectionMove { section: SectionId, index: usize },

    #[serde(rename = "window.new")]
    WindowNew,
    #[serde(rename = "window.close")]
    WindowClose { window: WindowId },
    /// Records where a window is on the screen and how large it is, so that
    /// it comes back there after a restart.
    #[serde(rename = "window.place")]
    WindowPlace {
        window: WindowId,
        #[serde(default)]
        pos: Option<[f32; 2]>,
        #[serde(default)]
        size: Option<[f32; 2]>,
    },
    /// Lets the focused area (or internal area) fill its window, or ends that.
    #[serde(rename = "fullscreen.toggle")]
    FullscreenToggle {
        #[serde(default)]
        internal: bool,
    },
}

fn half() -> f32 {
    0.5
}

impl Command {
    /// Commands that only move the focus or switch tabs are not kept for undo.
    pub fn changes_layout(&self) -> bool {
        // Scrolling a tab bar or a strip of a panel is not a change of the layout.
        !matches!(
            self,
            Command::FocusSet { .. }
                | Command::TabActivate { .. }
                | Command::WindowPlace { .. }
                | Command::TabBarSet { edge: None, show: None, max_rows: None, .. }
                | Command::PanelStrips { reel_rows: None, .. }
        )
    }
}

const NO_PANEL: LayoutError = LayoutError::NotAllowed("there is no panel on that edge");

impl Workspace {
    /// Applies a command. On an error the workspace is left as it was.
    pub fn apply(&mut self, catalog: &AppCatalog, cmd: &Command) -> Result<(), LayoutError> {
        let mut next = self.clone();
        next.run(catalog, cmd)?;
        next.cleanup();
        *self = next;
        Ok(())
    }

    fn run(&mut self, catalog: &AppCatalog, cmd: &Command) -> Result<(), LayoutError> {
        match cmd {
            Command::TileSplit { leaf, axis, frac, new_first } => self.tile_split(*leaf, *axis, *frac, *new_first).map(|_| ()),
            Command::TileJoin { keep, absorb } => self.tile_join(*keep, *absorb),
            Command::TileSwap { a, b } => self.tile_swap(*a, *b),
            Command::TileResize { owner, path, index, delta } => {
                let tiling = self.tiling_mut(*owner).ok_or(LayoutError::NotAllowed("there is no such tiling"))?;
                Ok(tiling.move_splitter(path, *index, *delta, 0.03)?)
            }
            Command::FocusSet { area, iare } => self.focus_set(*area, *iare),
            Command::AppOpen { app, area, tab } => self.app_open(catalog, app, *area, *tab),
            Command::ViewOpen { kind, iare, tab } => self.view_open(catalog, kind, *iare, *tab, true),
            Command::ATabNew { area } => self.atab_new(*area),
            Command::ITabNew { iare } => self.itab_new(catalog, *iare),
            Command::TabClose { tab } => self.tab_close(*tab),
            Command::TabActivate { tab } => self.tab_activate(*tab),
            Command::TabPin { tab, pinned } => self.tab_pin(*tab, *pinned),
            Command::TabBadge { tab, hue } => self.tab_badge(*tab, *hue),
            Command::TabReorder { tab, index } => self.tab_reorder(*tab, *index),
            Command::TabMove { tabs, to } => self.tab_move(catalog, tabs, to),
            Command::TabBarSet { leaf, edge, show, max_rows, scroll } => self.tabbar_set(*leaf, *edge, *show, *max_rows, *scroll),
            Command::PanelConfig { owner, edge, open, size, mode, collapsible } => {
                let p = self.panel_mut(*owner, *edge)?;
                if let Some(open) = open {
                    p.open = *open;
                }
                if let Some(size) = size.filter(|s| s.is_finite()) {
                    p.size = size.clamp(p.min, p.max.max(p.min));
                }
                if let Some(mode) = mode {
                    p.mode = *mode;
                }
                if let Some(collapsible) = collapsible {
                    p.collapsible = *collapsible;
                }
                Ok(())
            }
            Command::PanelStrips { owner, edge, reel_rows, reel_scroll, back_scroll } => {
                let p = self.panel_mut(*owner, *edge)?;
                if let Some(rows) = reel_rows {
                    p.reel_rows = (*rows).clamp(1, 8);
                }
                if let Some(scroll) = reel_scroll {
                    p.reel_scroll = *scroll;
                }
                if let Some(scroll) = back_scroll.filter(|s| s.is_finite()) {
                    p.back_scroll = scroll.max(0.0);
                }
                Ok(())
            }
            Command::PanelToggle { owner, edge } => {
                let p = self.panel_mut(*owner, *edge)?;
                p.open = !p.open;
                Ok(())
            }
            Command::PanelSwapSide { owner, edge } => {
                let set = self.panels_mut(*owner).ok_or(NO_PANEL)?;
                if set.get(*edge).is_none() {
                    return Err(NO_PANEL);
                }
                let other = edge.opposite();
                for p in &mut set.panels {
                    if p.edge == *edge {
                        p.edge = other;
                    } else if p.edge == other {
                        p.edge = *edge;
                    }
                }
                Ok(())
            }
            Command::PanelCorners { owner, corners } => {
                self.panels_mut(*owner).ok_or(NO_PANEL)?.corners = *corners;
                Ok(())
            }
            Command::SectionCollapse { section, collapsed } => {
                let tab = self.section_host_mut(*section).ok_or_else(|| unknown("section", section.0))?;
                if let Some(s) = tab.sections.iter_mut().find(|s| s.id == *section) {
                    s.collapsed = *collapsed;
                }
                Ok(())
            }
            Command::SectionMove { section, index } => {
                let tab = self.section_host_mut(*section).ok_or_else(|| unknown("section", section.0))?;
                let from = tab.sections.iter().position(|s| s.id == *section).expect("host has the section");
                let s = tab.sections.remove(from);
                let to = (*index).min(tab.sections.len());
                tab.sections.insert(to, s);
                Ok(())
            }
            Command::WindowNew => {
                self.new_window();
                Ok(())
            }
            Command::WindowClose { window } => self.window_close(*window),
            Command::WindowPlace { window, pos, size } => {
                let w = self.windows.iter_mut().find(|w| w.id == *window).ok_or_else(|| unknown("window", window.0))?;
                let finite = |v: &[f32; 2]| v.iter().all(|x| x.is_finite());
                if let Some(pos) = pos.filter(finite) {
                    w.pos = Some(pos);
                }
                if let Some(size) = size.filter(|s| finite(s) && s[0] >= 1.0 && s[1] >= 1.0) {
                    w.size = Some(size);
                }
                Ok(())
            }
            Command::FullscreenToggle { internal } => self.fullscreen_toggle(*internal),
        }
    }

    // ----- small helpers ---------------------------------------------------

    fn area_mut(&mut self, area: AreaId) -> Result<&mut Area, LayoutError> {
        self.areas.get_mut(&area).ok_or_else(|| unknown("area", area.0))
    }

    fn iare_mut(&mut self, iare: IareId) -> Result<&mut Iare, LayoutError> {
        self.iares.get_mut(&iare).ok_or_else(|| unknown("internal area", iare.0))
    }

    fn frame_of(&self, iare: IareId) -> Result<FrameId, LayoutError> {
        self.iares.get(&iare).map(|i| i.frame).ok_or_else(|| unknown("internal area", iare.0))
    }

    fn panel_mut(&mut self, owner: PanelOwner, edge: Edge) -> Result<&mut Panel, LayoutError> {
        self.panels_mut(owner).and_then(|s| s.get_mut(edge)).ok_or(NO_PANEL)
    }

    fn section_host_mut(&mut self, section: SectionId) -> Option<&mut PanelTab> {
        let app_panels = self.frames.values_mut().flat_map(|f| f.panels.panels.iter_mut());
        let view_panels = self.iares.values_mut().flat_map(|ia| ia.stack.tabs.iter_mut()).flat_map(|t| t.panels.panels.iter_mut());
        app_panels.chain(view_panels).flat_map(|p| p.stack.tabs.iter_mut()).find(|t| t.sections.iter().any(|s| s.id == section))
    }

    fn focus_area(&mut self, area: AreaId, iare: Option<IareId>) {
        if let Some(window) = self.window_of_area(area) {
            self.focus = Some(Focus { window, area, iare });
        }
    }

    fn instance_has_kind(&self, instance: InstanceId, kind: &str) -> bool {
        self.iares
            .values()
            .filter(|ia| self.instance_of_frame(ia.frame) == Some(instance))
            .any(|ia| ia.stack.tabs.iter().any(|t| t.kind.as_deref() == Some(kind)))
    }

    /// The area of a window that receives tabs sent to it.
    fn landing_area(&self, window: WindowId) -> Result<AreaId, LayoutError> {
        let w = self.window(window).ok_or_else(|| unknown("window", window.0))?;
        match self.focus {
            Some(f) if f.window == window && w.tiling.contains(f.area.0) => Ok(f.area),
            _ => Ok(AreaId(w.tiling.leaves()[0])),
        }
    }

    // ----- tiling ------------------------------------------------------------

    pub(crate) fn tile_split(&mut self, leaf: Leaf, axis: Axis, frac: f32, new_first: bool) -> Result<Leaf, LayoutError> {
        match leaf {
            Leaf::Area(area) => {
                let w = self.window_index_of_area(area).ok_or_else(|| unknown("area", area.0))?;
                let new = self.new_area();
                self.windows[w].tiling.split(area.0, axis, new.0, new_first, frac)?;
                self.focus_area(new, None);
                Ok(Leaf::Area(new))
            }
            Leaf::Iare(iare) => {
                let frame = self.frame_of(iare)?;
                let new = self.new_iare(frame, Vec::new());
                self.frames.get_mut(&frame).ok_or_else(|| unknown("frame", frame.0))?.tiling.split(iare.0, axis, new.0, new_first, frac)?;
                if let Some(area) = self.area_of_frame(frame) {
                    self.focus_area(area, Some(new));
                }
                Ok(Leaf::Iare(new))
            }
        }
    }

    fn tile_join(&mut self, keep: Leaf, absorb: Leaf) -> Result<(), LayoutError> {
        match (keep, absorb) {
            (Leaf::Area(k), Leaf::Area(a)) => {
                let w = self.window_index_of_area(k).ok_or_else(|| unknown("area", k.0))?;
                self.windows[w].tiling.join(k.0, a.0)?;
                let gone = self.areas.remove(&a).ok_or_else(|| unknown("area", a.0))?;
                let tabs: Vec<ATab> = gone.stack.tabs.into_iter().filter(|t| !t.is_launcher()).collect();
                self.add_app_tabs(k, tabs, None, false)?;
                if self.focus.is_some_and(|f| f.area == a) {
                    self.focus_area(k, None);
                }
                Ok(())
            }
            (Leaf::Iare(k), Leaf::Iare(a)) => {
                let frame = self.frame_of(k)?;
                if self.frame_of(a)? != frame {
                    return Err(LayoutError::NotAllowed("internal areas of different frames cannot be joined"));
                }
                self.frames.get_mut(&frame).ok_or_else(|| unknown("frame", frame.0))?.tiling.join(k.0, a.0)?;
                let gone = self.iares.remove(&a).ok_or_else(|| unknown("internal area", a.0))?;
                let tabs: Vec<ITab> = gone.stack.tabs.into_iter().filter(|t| !t.is_picker()).collect();
                self.add_views(k, tabs, None, false)?;
                if let Some(f) = &mut self.focus {
                    if f.iare == Some(a) {
                        f.iare = Some(k);
                    }
                }
                Ok(())
            }
            _ => Err(LayoutError::NotAllowed("an app area and an internal area cannot be joined")),
        }
    }

    fn tile_swap(&mut self, a: Leaf, b: Leaf) -> Result<(), LayoutError> {
        match (a, b) {
            (Leaf::Area(x), Leaf::Area(y)) => {
                let wx = self.window_index_of_area(x).ok_or_else(|| unknown("area", x.0))?;
                let wy = self.window_index_of_area(y).ok_or_else(|| unknown("area", y.0))?;
                if wx == wy {
                    self.windows[wx].tiling.swap(x.0, y.0)?;
                } else {
                    self.windows[wx].tiling.replace(x.0, y.0)?;
                    self.windows[wy].tiling.replace(y.0, x.0)?;
                }
                Ok(())
            }
            (Leaf::Iare(x), Leaf::Iare(y)) => {
                let frame = self.frame_of(x)?;
                if self.frame_of(y)? != frame {
                    return Err(LayoutError::NotAllowed("internal areas of different frames cannot be swapped"));
                }
                Ok(self.frames.get_mut(&frame).ok_or_else(|| unknown("frame", frame.0))?.tiling.swap(x.0, y.0)?)
            }
            _ => Err(LayoutError::NotAllowed("an app area and an internal area cannot be swapped")),
        }
    }

    fn focus_set(&mut self, area: AreaId, iare: Option<IareId>) -> Result<(), LayoutError> {
        if !self.areas.contains_key(&area) {
            return Err(unknown("area", area.0));
        }
        if let Some(i) = iare {
            self.frame_of(i)?;
        }
        self.focus_area(area, iare);
        Ok(())
    }

    // ----- opening and closing ----------------------------------------------

    fn app_open(&mut self, catalog: &AppCatalog, app: &str, area: AreaId, tab: Option<TabId>) -> Result<(), LayoutError> {
        if !self.areas.contains_key(&area) {
            return Err(unknown("area", area.0));
        }
        let frame = self.instantiate(catalog, app)?;
        let new_id = TabId(self.id());
        let a = self.area_mut(area)?;
        let reuse = tab.or(a.stack.active_id()).filter(|t| a.stack.get(*t).is_some_and(|t| t.is_launcher()));
        match reuse {
            Some(t) => {
                a.stack.get_mut(t).expect("checked above").frame = Some(frame);
                a.stack.activate(t);
            }
            None => {
                a.stack.insert(ATab { id: new_id, frame: Some(frame), pinned: false, badge_hue: None }, None);
            }
        }
        self.focus_area(area, None);
        Ok(())
    }

    fn view_open(&mut self, catalog: &AppCatalog, kind: &str, iare: IareId, tab: Option<TabId>, reuse_picker: bool) -> Result<(), LayoutError> {
        let frame = self.frame_of(iare)?;
        let instance = self.instance_of_frame(frame).ok_or_else(|| unknown("frame", frame.0))?;
        let app = self.app_of_frame(frame).unwrap_or_default().to_string();
        let def = catalog
            .app(&app)
            .and_then(|d| d.iare(kind))
            .ok_or_else(|| LayoutError::UnknownName { what: "kind of internal area", name: kind.to_string() })?;
        if !def.multiple && self.instance_has_kind(instance, kind) {
            return Err(LayoutError::NotAllowed("this kind of internal area can be open only once per app"));
        }
        let view = self.make_view(def);
        let ia = self.iare_mut(iare)?;
        let reuse = if reuse_picker { tab.or(ia.stack.active_id()).filter(|t| ia.stack.get(*t).is_some_and(|t| t.is_picker())) } else { None };
        match reuse {
            Some(t) => {
                let slot = ia.stack.get_mut(t).expect("checked above");
                *slot = ITab { id: slot.id, pinned: slot.pinned, badge_hue: slot.badge_hue, ..view };
                ia.stack.activate(t);
            }
            None => {
                ia.stack.insert(view, None);
            }
        }
        if let Some(area) = self.area_of_frame(frame) {
            self.focus_area(area, Some(iare));
        }
        Ok(())
    }

    fn atab_new(&mut self, area: AreaId) -> Result<(), LayoutError> {
        let id = TabId(self.id());
        self.area_mut(area)?.stack.insert(ATab::launcher(id), None);
        self.focus_area(area, None);
        Ok(())
    }

    fn itab_new(&mut self, catalog: &AppCatalog, iare: IareId) -> Result<(), LayoutError> {
        let frame = self.frame_of(iare)?;
        let kind = self.iares[&iare].stack.active_tab().and_then(|t| t.kind.clone());
        let app = self.app_of_frame(frame).unwrap_or_default().to_string();
        let repeatable = kind.as_ref().is_some_and(|k| catalog.app(&app).and_then(|d| d.iare(k)).is_some_and(|d| d.multiple));
        match kind {
            Some(kind) if repeatable => self.view_open(catalog, &kind, iare, None, false),
            _ => {
                let id = TabId(self.id());
                self.iare_mut(iare)?.stack.insert(ITab::picker(id), None);
                if let Some(area) = self.area_of_frame(frame) {
                    self.focus_area(area, Some(iare));
                }
                Ok(())
            }
        }
    }

    fn tab_close(&mut self, tab: TabId) -> Result<(), LayoutError> {
        match self.locate_tab(tab).ok_or_else(|| unknown("tab", tab.0))? {
            TabLoc::App { area, .. } => {
                let a = self.area_mut(area)?;
                match a.stack.get(tab).and_then(|t| t.frame) {
                    Some(frame) => self.close_frame(frame),
                    // The last launcher of an area stays: an area is never empty.
                    None if a.stack.len() > 1 => {
                        a.stack.remove(tab);
                    }
                    None => {}
                }
                Ok(())
            }
            TabLoc::Internal { iare, .. } => {
                let ia = self.iare_mut(iare)?;
                let lone_picker = ia.stack.len() == 1 && ia.stack.tabs[0].is_picker();
                if !lone_picker {
                    ia.stack.remove(tab);
                }
                Ok(())
            }
            TabLoc::Panel { .. } => Err(LayoutError::NotAllowed("panel tabs belong to their app and cannot be closed")),
        }
    }

    /// Closes a frame. Closing the main frame of an instance closes the
    /// instance, and with it every satellite frame.
    pub(crate) fn close_frame(&mut self, frame: FrameId) {
        let Some(instance) = self.instance_of_frame(frame) else { return };
        let Some(inst) = self.instances.get(&instance) else { return };
        if inst.main == frame {
            let all: Vec<FrameId> = std::iter::once(inst.main).chain(inst.satellites.iter().copied()).collect();
            for f in all {
                self.drop_frame(f);
            }
            self.instances.remove(&instance);
        } else {
            self.drop_frame(frame);
            if let Some(inst) = self.instances.get_mut(&instance) {
                inst.satellites.retain(|f| *f != frame);
            }
        }
    }

    fn drop_frame(&mut self, frame: FrameId) {
        if let Some(f) = self.frames.remove(&frame) {
            for leaf in f.tiling.leaves() {
                self.iares.remove(&IareId(leaf));
            }
        }
        for a in self.areas.values_mut() {
            let ids: Vec<TabId> = a.stack.tabs.iter().filter(|t| t.frame == Some(frame)).map(|t| t.id).collect();
            for id in ids {
                a.stack.remove(id);
            }
        }
    }

    // ----- tabs ----------------------------------------------------------------

    fn tab_activate(&mut self, tab: TabId) -> Result<(), LayoutError> {
        match self.locate_tab(tab).ok_or_else(|| unknown("tab", tab.0))? {
            TabLoc::App { area, .. } => {
                self.area_mut(area)?.stack.activate(tab);
                self.focus_area(area, None);
            }
            TabLoc::Internal { iare, .. } => {
                self.iare_mut(iare)?.stack.activate(tab);
                let frame = self.frame_of(iare)?;
                if let Some(area) = self.area_of_frame(frame) {
                    // Bring the app tab that shows this internal area to the front too.
                    let a = self.area_mut(area)?;
                    if let Some(id) = a.stack.tabs.iter().find(|t| t.frame == Some(frame)).map(|t| t.id) {
                        a.stack.activate(id);
                    }
                    self.focus_area(area, Some(iare));
                }
            }
            TabLoc::Panel { owner, edge, .. } => {
                let p = self.panel_mut(owner, edge)?;
                p.stack.activate(tab);
                p.open = true;
            }
        }
        Ok(())
    }

    fn tab_pin(&mut self, tab: TabId, pinned: bool) -> Result<(), LayoutError> {
        match self.locate_tab(tab).ok_or_else(|| unknown("tab", tab.0))? {
            TabLoc::App { area, .. } => self.area_mut(area)?.stack.set_pinned(tab, pinned),
            TabLoc::Internal { iare, .. } => self.iare_mut(iare)?.stack.set_pinned(tab, pinned),
            TabLoc::Panel { owner, edge, .. } => self.panel_mut(owner, edge)?.stack.set_pinned(tab, pinned),
        };
        Ok(())
    }

    fn tab_badge(&mut self, tab: TabId, hue: Option<f32>) -> Result<(), LayoutError> {
        let hue = hue.filter(|h| h.is_finite()).map(|h| h.rem_euclid(360.0));
        match self.locate_tab(tab).ok_or_else(|| unknown("tab", tab.0))? {
            TabLoc::App { area, .. } => self.area_mut(area)?.stack.get_mut(tab).expect("located").badge_hue = hue,
            TabLoc::Internal { iare, .. } => self.iare_mut(iare)?.stack.get_mut(tab).expect("located").badge_hue = hue,
            TabLoc::Panel { owner, edge, .. } => self.panel_mut(owner, edge)?.stack.get_mut(tab).expect("located").badge_hue = hue,
        }
        Ok(())
    }

    fn tab_reorder(&mut self, tab: TabId, index: usize) -> Result<(), LayoutError> {
        match self.locate_tab(tab).ok_or_else(|| unknown("tab", tab.0))? {
            TabLoc::App { area, .. } => self.area_mut(area)?.stack.reorder(tab, index),
            TabLoc::Internal { iare, .. } => self.iare_mut(iare)?.stack.reorder(tab, index),
            TabLoc::Panel { owner, edge, .. } => self.panel_mut(owner, edge)?.stack.reorder(tab, index),
        };
        Ok(())
    }

    fn tab_move(&mut self, catalog: &AppCatalog, tabs: &[TabId], to: &TabTarget) -> Result<(), LayoutError> {
        let mut locs = Vec::new();
        for t in tabs {
            locs.push(self.locate_tab(*t).ok_or_else(|| unknown("tab", t.0))?);
        }
        let mixed = LayoutError::NotAllowed("tabs of different kinds cannot be moved together");
        match locs.first() {
            None => Err(LayoutError::NotAllowed("no tabs were given")),
            Some(TabLoc::App { .. }) => {
                if !locs.iter().all(|l| matches!(l, TabLoc::App { .. })) {
                    return Err(mixed);
                }
                self.move_app_tabs(tabs, to)
            }
            Some(TabLoc::Internal { .. }) => {
                if !locs.iter().all(|l| matches!(l, TabLoc::Internal { .. })) {
                    return Err(mixed);
                }
                self.move_views(catalog, tabs, to)
            }
            Some(TabLoc::Panel { owner, edge, .. }) => {
                let same = locs.iter().all(|l| matches!(l, TabLoc::Panel { owner: o, edge: e, .. } if o == owner && e.is_side() == edge.is_side()));
                if !same {
                    return Err(mixed);
                }
                self.move_panel_tabs(tabs, *owner, to)
            }
        }
    }

    fn add_app_tabs(&mut self, area: AreaId, tabs: Vec<ATab>, index: Option<usize>, activate: bool) -> Result<(), LayoutError> {
        if tabs.is_empty() {
            return Ok(());
        }
        let a = self.area_mut(area)?;
        let was_active = a.stack.active_id();
        // A lone launcher gives way to real tabs.
        let mut dropped = false;
        if a.stack.len() == 1 && a.stack.tabs[0].is_launcher() && tabs.iter().any(|t| !t.is_launcher()) {
            a.stack = TabStack::default();
            dropped = true;
        }
        let mut at = index;
        for tab in tabs {
            let i = a.stack.insert(tab, at);
            at = at.map(|_| i + 1);
        }
        if !activate && !dropped {
            if let Some(id) = was_active {
                a.stack.activate(id);
            }
        }
        Ok(())
    }

    fn add_views(&mut self, iare: IareId, tabs: Vec<ITab>, index: Option<usize>, activate: bool) -> Result<(), LayoutError> {
        if tabs.is_empty() {
            return Ok(());
        }
        let ia = self.iare_mut(iare)?;
        let was_active = ia.stack.active_id();
        let mut dropped = false;
        if ia.stack.len() == 1 && ia.stack.tabs[0].is_picker() && tabs.iter().any(|t| !t.is_picker()) {
            ia.stack = TabStack::default();
            dropped = true;
        }
        let mut at = index;
        for tab in tabs {
            let i = ia.stack.insert(tab, at);
            at = at.map(|_| i + 1);
        }
        if !activate && !dropped {
            if let Some(id) = was_active {
                ia.stack.activate(id);
            }
        }
        Ok(())
    }

    fn move_app_tabs(&mut self, tabs: &[TabId], to: &TabTarget) -> Result<(), LayoutError> {
        let (dst, mut index) = match to {
            TabTarget::Stack { leaf: Leaf::Area(a), index } => {
                if !self.areas.contains_key(a) {
                    return Err(unknown("area", a.0));
                }
                (*a, *index)
            }
            TabTarget::Split { leaf: Leaf::Area(a), edge } => match self.tile_split(Leaf::Area(*a), edge.split_axis(), 0.5, edge.comes_first())? {
                Leaf::Area(new) => (new, None),
                Leaf::Iare(_) => unreachable!("splitting an area gives an area"),
            },
            TabTarget::NewWindow => {
                self.new_window();
                (AreaId(self.windows.last().expect("just added").tiling.leaves()[0]), None)
            }
            TabTarget::Window { window } => (self.landing_area(*window)?, None),
            _ => return Err(LayoutError::NotAllowed("app tabs can only go to app areas and windows")),
        };
        let mut moved = Vec::new();
        for t in tabs {
            if let Some(TabLoc::App { area, index: from }) = self.locate_tab(*t) {
                if area == dst {
                    if let Some(i) = &mut index {
                        if from < *i {
                            *i -= 1;
                        }
                    }
                }
                if let Some(tab) = self.area_mut(area)?.stack.remove(*t) {
                    moved.push(tab);
                }
            }
        }
        self.add_app_tabs(dst, moved, index, true)?;
        self.focus_area(dst, None);
        Ok(())
    }

    fn move_views(&mut self, catalog: &AppCatalog, tabs: &[TabId], to: &TabTarget) -> Result<(), LayoutError> {
        // All the tabs must come from one instance.
        let mut source = None;
        for t in tabs {
            let (iare, _) = self.view(*t).ok_or_else(|| unknown("tab", t.0))?;
            let inst = self.instance_of_iare(iare).ok_or_else(|| unknown("internal area", iare.0))?;
            if *source.get_or_insert(inst) != inst {
                return Err(LayoutError::NotAllowed("internal tabs of different apps cannot be moved together"));
            }
        }
        let source = source.ok_or(LayoutError::NotAllowed("no tabs were given"))?;
        let app = self.instances[&source].app.clone();

        let (dst, mut index) = match to {
            TabTarget::Stack { leaf: Leaf::Iare(i), index } => {
                self.check_view_target(catalog, tabs, source, &app, *i)?;
                (*i, *index)
            }
            TabTarget::Split { leaf: Leaf::Iare(i), edge } => {
                self.check_view_target(catalog, tabs, source, &app, *i)?;
                match self.tile_split(Leaf::Iare(*i), edge.split_axis(), 0.5, edge.comes_first())? {
                    Leaf::Iare(new) => (new, None),
                    Leaf::Area(_) => unreachable!("splitting an internal area gives an internal area"),
                }
            }
            TabTarget::NewWindow | TabTarget::Window { .. } => {
                // A satellite frame: the views leave the main frame but stay part of the instance.
                let area = match to {
                    TabTarget::Window { window } => self.landing_area(*window)?,
                    _ => {
                        self.new_window();
                        AreaId(self.windows.last().expect("just added").tiling.leaves()[0])
                    }
                };
                let frame = FrameId(self.id());
                let iare = self.new_iare(frame, Vec::new());
                self.frames.insert(frame, Frame { instance: source, tiling: Tiling::single(iare.0), panels: Default::default() });
                self.instances.get_mut(&source).expect("source exists").satellites.push(frame);
                let tab = ATab { id: TabId(self.id()), frame: Some(frame), pinned: false, badge_hue: None };
                self.add_app_tabs(area, vec![tab], None, true)?;
                (iare, None)
            }
            _ => return Err(LayoutError::NotAllowed("internal tabs can only go to internal areas of their app, or to a window")),
        };

        let mut moved = Vec::new();
        for t in tabs {
            if let Some(TabLoc::Internal { iare, index: from }) = self.locate_tab(*t) {
                if iare == dst {
                    if let Some(i) = &mut index {
                        if from < *i {
                            *i -= 1;
                        }
                    }
                }
                if let Some(tab) = self.iare_mut(iare)?.stack.remove(*t) {
                    moved.push(tab);
                }
            }
        }
        self.add_views(dst, moved, index, true)?;
        let frame = self.frame_of(dst)?;
        if let Some(area) = self.area_of_frame(frame) {
            self.focus_area(area, Some(dst));
        }
        Ok(())
    }

    /// May these views be dropped into `dst`?
    fn check_view_target(&self, catalog: &AppCatalog, tabs: &[TabId], source: InstanceId, app: &str, dst: IareId) -> Result<(), LayoutError> {
        let dst_instance = self.instance_of_iare(dst).ok_or_else(|| unknown("internal area", dst.0))?;
        if dst_instance == source {
            return Ok(());
        }
        if self.instances[&dst_instance].app != app {
            return Err(LayoutError::NotAllowed("internal tabs stay inside their own app"));
        }
        // Another instance of the same app: each kind must allow it.
        let def = catalog.app(app);
        for t in tabs {
            let Some((_, tab)) = self.view(*t) else { continue };
            let Some(kind) = &tab.kind else { continue };
            let kind_def = def.and_then(|d| d.iare(kind));
            if !kind_def.is_some_and(|d| d.movable) {
                return Err(LayoutError::NotAllowed("this kind of internal area cannot move to another instance of the app"));
            }
            if !kind_def.is_some_and(|d| d.multiple) && self.instance_has_kind(dst_instance, kind) {
                return Err(LayoutError::NotAllowed("the other instance already has this kind of internal area"));
            }
        }
        Ok(())
    }

    fn move_panel_tabs(&mut self, tabs: &[TabId], owner: PanelOwner, to: &TabTarget) -> Result<(), LayoutError> {
        let TabTarget::Panel { owner: dst_owner, edge, strip, index } = to else {
            return Err(LayoutError::NotAllowed("panel tabs can only go to a panel"));
        };
        if *dst_owner != owner {
            return Err(LayoutError::NotAllowed("panel tabs stay with their app or view"));
        }
        let mut moved = Vec::new();
        let mut index = *index;
        let mut template: Option<Panel> = None;
        for t in tabs {
            let Some(TabLoc::Panel { edge: from_edge, index: from, .. }) = self.locate_tab(*t) else { continue };
            if from_edge.is_side() != edge.is_side() {
                return Err(LayoutError::NotAllowed("a tab of a side panel cannot go to a top or bottom panel, or the reverse"));
            }
            if from_edge == *edge {
                if let Some(i) = &mut index {
                    if from < *i {
                        *i -= 1;
                    }
                }
            }
            let p = self.panel_mut(owner, from_edge)?;
            if template.is_none() {
                template = Some(Panel { stack: TabStack::default(), ..p.clone() });
            }
            if let Some(mut tab) = p.stack.remove(*t) {
                tab.strip = *strip;
                moved.push(tab);
            }
        }
        if moved.is_empty() {
            return Ok(());
        }
        let set = self.panels_mut(owner).ok_or(NO_PANEL)?;
        if set.get(*edge).is_none() {
            // The panel on that edge is created the moment a tab arrives.
            let mut panel = template.expect("a tab was moved");
            panel.edge = *edge;
            panel.open = true;
            set.panels.push(panel);
        }
        let dst = set.get_mut(*edge).expect("exists now");
        // A panel that receives a tab opens, so that the tab is seen to arrive.
        dst.open = true;
        let mut at = index;
        for tab in moved {
            let i = dst.stack.insert(tab, at);
            at = at.map(|_| i + 1);
        }
        // A panel that lost its last tab is gone, as the spec says: "omitted if empty".
        set.panels.retain(|p| !p.stack.is_empty());
        Ok(())
    }

    fn tabbar_set(&mut self, leaf: Leaf, edge: Option<Edge>, show: Option<Visibility>, max_rows: Option<u8>, scroll: Option<u16>) -> Result<(), LayoutError> {
        let bar = match leaf {
            Leaf::Area(a) => &mut self.area_mut(a)?.bar,
            Leaf::Iare(i) => &mut self.iare_mut(i)?.bar,
        };
        if let Some(edge) = edge {
            bar.edge = edge;
        }
        if let Some(show) = show {
            bar.show = show;
        }
        if let Some(rows) = max_rows {
            bar.max_rows = rows.clamp(1, 8);
        }
        if let Some(scroll) = scroll {
            bar.scroll = scroll;
        }
        Ok(())
    }

    // ----- windows -----------------------------------------------------------

    fn window_close(&mut self, window: WindowId) -> Result<(), LayoutError> {
        if self.windows.len() <= 1 {
            return Err(LayoutError::NotAllowed("the last window stays open"));
        }
        let idx = self.windows.iter().position(|w| w.id == window).ok_or_else(|| unknown("window", window.0))?;
        let leaves = self.windows[idx].tiling.leaves();
        let frames: Vec<FrameId> = leaves.iter().filter_map(|l| self.areas.get(&AreaId(*l))).flat_map(|a| a.stack.tabs.iter().filter_map(|t| t.frame)).collect();
        for f in frames {
            self.close_frame(f);
        }
        for l in leaves {
            self.areas.remove(&AreaId(l));
        }
        self.windows.remove(idx);
        Ok(())
    }

    fn fullscreen_toggle(&mut self, internal: bool) -> Result<(), LayoutError> {
        let focus = self.focus.ok_or(LayoutError::NotAllowed("nothing is focused"))?;
        let w = self.windows.iter_mut().find(|w| w.id == focus.window).ok_or_else(|| unknown("window", focus.window.0))?;
        w.fullscreen = match w.fullscreen {
            Some(_) => None,
            None if internal => Some(Fullscreen { area: focus.area, iare: Some(focus.iare.ok_or(LayoutError::NotAllowed("no internal area is focused"))?) }),
            None => Some(Fullscreen { area: focus.area, iare: None }),
        };
        Ok(())
    }

    // ----- keeping the workspace whole -----------------------------------------

    /// Runs after every command.
    pub(crate) fn cleanup(&mut self) {
        // A satellite frame with no view left is closed.
        let hollow: Vec<FrameId> = self
            .instances
            .values()
            .flat_map(|i| i.satellites.iter().copied())
            .filter(|f| {
                self.frames.get(f).is_none_or(|frame| {
                    frame.tiling.leaves().iter().all(|l| self.iares.get(&IareId(*l)).is_none_or(|ia| ia.stack.tabs.iter().all(|t| t.is_picker())))
                })
            })
            .collect();
        for f in hollow {
            self.close_frame(f);
        }
        // An area always has a tab: the launcher. An internal area always has one: the picker.
        let bare: Vec<AreaId> = self.areas.iter().filter(|(_, a)| a.stack.is_empty()).map(|(id, _)| *id).collect();
        for a in bare {
            let tab = ATab::launcher(TabId(self.id()));
            self.areas.get_mut(&a).expect("listed").stack.insert(tab, None);
        }
        let bare: Vec<IareId> = self.iares.iter().filter(|(_, a)| a.stack.is_empty()).map(|(id, _)| *id).collect();
        for i in bare {
            let tab = ITab::picker(TabId(self.id()));
            self.iares.get_mut(&i).expect("listed").stack.insert(tab, None);
        }
        self.fix_focus();
        // Full screen ends when what it showed is gone.
        let valid: Vec<bool> = self
            .windows
            .iter()
            .map(|w| match w.fullscreen {
                None => true,
                Some(fs) => {
                    w.tiling.contains(fs.area.0)
                        && fs.iare.is_none_or(|i| self.active_frame(fs.area).and_then(|f| self.frames.get(&f)).is_some_and(|f| f.tiling.contains(i.0)))
                }
            })
            .collect();
        for (w, ok) in self.windows.iter_mut().zip(valid) {
            if !ok {
                w.fullscreen = None;
            }
        }
    }

    fn fix_focus(&mut self) {
        let kept = self.focus.and_then(|f| self.window_of_area(f.area).map(|window| Focus { window, ..f }));
        let mut focus = match kept {
            Some(f) => f,
            None => {
                let Some(w) = self.windows.first() else {
                    self.focus = None;
                    return;
                };
                Focus { window: w.id, area: AreaId(w.tiling.leaves()[0]), iare: None }
            }
        };
        // The focused internal area must be one of those the area is showing.
        let leaves = self.active_frame(focus.area).and_then(|f| self.frames.get(&f)).map(|f| f.tiling.leaves()).unwrap_or_default();
        focus.iare = match focus.iare {
            Some(i) if leaves.contains(&i.0) => Some(i),
            _ => leaves.first().map(|l| IareId(*l)),
        };
        self.focus = Some(focus);
    }

    /// A first layout that shows several apps of the catalogue.
    pub fn starter(catalog: &AppCatalog) -> Workspace {
        let mut ws = Workspace::empty();
        ws.new_window();
        let first = AreaId(ws.windows[0].tiling.leaves()[0]);
        let apps: Vec<String> = catalog.apps.iter().map(|a| a.id.clone()).collect();
        let run = |ws: &mut Workspace, cmd: Command| {
            let _ = ws.apply(catalog, &cmd);
        };
        if let Some(app) = apps.first() {
            run(&mut ws, Command::AppOpen { app: app.clone(), area: first, tab: None });
        }
        if let Some(app) = apps.get(1) {
            run(&mut ws, Command::TileSplit { leaf: Leaf::Area(first), axis: Axis::Vertical, frac: 0.42, new_first: false });
            let right = ws.focus.map(|f| f.area).unwrap_or(first);
            run(&mut ws, Command::AppOpen { app: app.clone(), area: right, tab: None });
            if let Some(app) = apps.get(2) {
                run(&mut ws, Command::TileSplit { leaf: Leaf::Area(right), axis: Axis::Horizontal, frac: 0.45, new_first: false });
                let bottom = ws.focus.map(|f| f.area).unwrap_or(right);
                run(&mut ws, Command::AppOpen { app: app.clone(), area: bottom, tab: None });
                if let Some(app) = apps.get(3) {
                    run(&mut ws, Command::AppOpen { app: app.clone(), area: bottom, tab: None });
                }
            }
        }
        run(&mut ws, Command::FocusSet { area: first, iare: None });
        ws.cleanup();
        ws
    }
}
