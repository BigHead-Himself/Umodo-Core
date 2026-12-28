//! The workspace: every window, area, tab and panel of a running Umodo, as
//! plain data. It is saved as YAML and changed only through commands.
//!
//! How the parts contain each other:
//!
//! ```text
//! Workspace
//! └─ Window                      one operating-system window
//!    └─ tiling of Areas          app level (aare)
//!       └─ Area                  a stack of app tabs (atb)
//!          └─ ATab               shows the launcher, or one Frame
//!             └─ Frame           part of an app Instance: app panels (aepn)
//!                └─ tiling of Iares    internal level (iare)
//!                   └─ Iare      a stack of internal tabs (itb)
//!                      └─ ITab   shows the picker, or one view with its panels (iepn)
//! ```
//!
//! An instance has one main frame, which carries its app panels, and any
//! number of satellite frames, which hold internal areas dragged elsewhere.

use crate::catalog::{AppCatalog, AppDef, IareDef, PanelDef, Template};
use crate::ids::*;
use crate::panels::{Panel, PanelSet, PanelTab, Section, is_false};
use crate::tabs::{Tab, TabBar, TabStack};
use crate::tiling::{Child, Node, Tiling, TilingError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum LayoutError {
    Unknown { what: &'static str, id: u64 },
    UnknownName { what: &'static str, name: String },
    NotAllowed(&'static str),
    Tiling(TilingError),
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LayoutError::Unknown { what, id } => write!(f, "there is no {what} with id {id}"),
            LayoutError::UnknownName { what, name } => write!(f, "there is no {what} named \"{name}\""),
            LayoutError::NotAllowed(why) => write!(f, "not allowed: {why}"),
            LayoutError::Tiling(e) => write!(f, "tiling: {e:?}"),
        }
    }
}

impl std::error::Error for LayoutError {}

impl From<TilingError> for LayoutError {
    fn from(e: TilingError) -> Self {
        LayoutError::Tiling(e)
    }
}

pub(crate) fn unknown(what: &'static str, id: u64) -> LayoutError {
    LayoutError::Unknown { what, id }
}

/// An app tab (atb).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ATab {
    pub id: TabId,
    /// The frame the tab shows. Without one it shows the launcher.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<FrameId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_hue: Option<f32>,
}

impl ATab {
    pub fn launcher(id: TabId) -> Self {
        ATab { id, frame: None, pinned: false, badge_hue: None }
    }

    pub fn is_launcher(&self) -> bool {
        self.frame.is_none()
    }
}

impl Tab for ATab {
    fn id(&self) -> TabId {
        self.id
    }
    fn pinned(&self) -> bool {
        self.pinned
    }
    fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }
}

/// An internal tab (itb).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ITab {
    pub id: TabId,
    /// The kind of view, as named in the app's catalogue entry.
    /// Without one the tab shows the picker: the list of the app's kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_hue: Option<f32>,
    /// The view's internal edge panels (iepn).
    #[serde(default, skip_serializing_if = "PanelSet::is_empty")]
    pub panels: PanelSet,
}

impl ITab {
    pub fn picker(id: TabId) -> Self {
        ITab { id, kind: None, pinned: false, badge_hue: None, panels: PanelSet::default() }
    }

    pub fn is_picker(&self) -> bool {
        self.kind.is_none()
    }
}

impl Tab for ITab {
    fn id(&self) -> TabId {
        self.id
    }
    fn pinned(&self) -> bool {
        self.pinned
    }
    fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub stack: TabStack<ATab>,
    #[serde(default)]
    pub bar: TabBar,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Iare {
    pub frame: FrameId,
    pub stack: TabStack<ITab>,
    #[serde(default)]
    pub bar: TabBar,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub instance: InstanceId,
    pub tiling: Tiling,
    /// App edge panels (aepn). Only the main frame of an instance has them.
    #[serde(default, skip_serializing_if = "PanelSet::is_empty")]
    pub panels: PanelSet,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    /// The app's id in the catalogue.
    pub app: String,
    pub main: FrameId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub satellites: Vec<FrameId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fullscreen {
    pub area: AreaId,
    /// Set when a single internal area fills the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iare: Option<IareId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub id: WindowId,
    pub tiling: Tiling,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fullscreen: Option<Fullscreen>,
    /// Where the window was on the screen, where the system tells (not on Wayland).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f32; 2]>,
    /// The size of what the window shows, without its title bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
}

/// The area that keyboard commands act on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Focus {
    pub window: WindowId,
    pub area: AreaId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iare: Option<IareId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub next_id: u64,
    pub windows: Vec<Window>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Focus>,
    pub areas: BTreeMap<AreaId, Area>,
    #[serde(default)]
    pub instances: BTreeMap<InstanceId, Instance>,
    #[serde(default)]
    pub frames: BTreeMap<FrameId, Frame>,
    #[serde(default)]
    pub iares: BTreeMap<IareId, Iare>,
}

/// A leaf of either tiling level.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Leaf {
    Area(AreaId),
    Iare(IareId),
}

impl Leaf {
    pub fn is_internal(self) -> bool {
        matches!(self, Leaf::Iare(_))
    }
}

/// What a tiling belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TilingOwner {
    Window(WindowId),
    Frame(FrameId),
}

/// What a set of edge panels belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelOwner {
    /// App panels (aepn) of a main frame.
    Frame(FrameId),
    /// Internal panels (iepn) of a view, named by its internal tab.
    View(TabId),
}

/// Where a tab was found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TabLoc {
    App { area: AreaId, index: usize },
    Internal { iare: IareId, index: usize },
    Panel { owner: PanelOwner, edge: crate::geom::Edge, index: usize },
}

impl Workspace {
    pub fn empty() -> Self {
        Workspace {
            next_id: 1,
            windows: Vec::new(),
            focus: None,
            areas: BTreeMap::new(),
            instances: BTreeMap::new(),
            frames: BTreeMap::new(),
            iares: BTreeMap::new(),
        }
    }

    pub(crate) fn id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    // ----- construction ---------------------------------------------------

    /// A new area showing the launcher.
    pub(crate) fn new_area(&mut self) -> AreaId {
        let area = AreaId(self.id());
        let tab = ATab::launcher(TabId(self.id()));
        self.areas.insert(area, Area { stack: TabStack::new(vec![tab]), bar: TabBar::default() });
        area
    }

    /// A new window with one area showing the launcher.
    pub fn new_window(&mut self) -> WindowId {
        let area = self.new_area();
        let id = WindowId(self.id());
        self.windows.push(Window { id, tiling: Tiling::single(area.0), fullscreen: None, pos: None, size: None });
        id
    }

    /// A new internal area holding `tabs`, or the picker if there are none.
    pub(crate) fn new_iare(&mut self, frame: FrameId, tabs: Vec<ITab>) -> IareId {
        let iare = IareId(self.id());
        let tabs = if tabs.is_empty() { vec![ITab::picker(TabId(self.id()))] } else { tabs };
        self.iares.insert(iare, Iare { frame, stack: TabStack::new(tabs), bar: TabBar::default() });
        iare
    }

    pub(crate) fn make_panels(&mut self, defs: &[PanelDef]) -> PanelSet {
        let mut set = PanelSet::default();
        for def in defs {
            if def.tabs.is_empty() || set.get(def.edge).is_some() {
                continue;
            }
            let mut tabs = Vec::new();
            for t in &def.tabs {
                let id = TabId(self.id());
                let sections = t
                    .sections
                    .iter()
                    .map(|title| Section { id: SectionId(self.id()), title: title.clone(), collapsed: false })
                    .collect();
                tabs.push(PanelTab { id, title: t.title.clone(), strip: t.strip, pinned: false, badge_hue: None, sections });
            }
            let mut panel = Panel {
                edge: def.edge,
                open: def.open,
                size: def.size,
                mode: def.mode,
                min: 80.0,
                max: 640.0,
                collapsible: true,
                reel_rows: 1,
                reel_scroll: 0,
                back_scroll: 0.0,
                stack: TabStack::new(tabs),
            };
            panel.size = panel.clamped_size();
            set.panels.push(panel);
        }
        set
    }

    pub(crate) fn make_view(&mut self, def: &IareDef) -> ITab {
        let id = TabId(self.id());
        ITab { id, kind: Some(def.id.clone()), pinned: false, badge_hue: None, panels: self.make_panels(&def.panels) }
    }

    fn build_template(&mut self, def: &AppDef, frame: FrameId, template: &Template) -> Node {
        match template {
            Template::Leaf(kind) => {
                let tabs = match def.iare(kind) {
                    Some(d) => vec![self.make_view(d)],
                    None => Vec::new(),
                };
                Node::Leaf(self.new_iare(frame, tabs).0)
            }
            Template::Split { axis, children } => Node::Split {
                axis: *axis,
                children: children.iter().map(|c| Child { frac: c.frac.max(0.01), node: self.build_template(def, frame, &c.node) }).collect(),
            },
        }
    }

    /// Starts an instance of an app and returns its main frame.
    /// The frame is not shown anywhere until a tab points at it.
    pub(crate) fn instantiate(&mut self, catalog: &AppCatalog, app: &str) -> Result<FrameId, LayoutError> {
        let def = catalog.app(app).ok_or_else(|| LayoutError::UnknownName { what: "app", name: app.to_string() })?;
        let instance = InstanceId(self.id());
        let frame = FrameId(self.id());
        let template = match &def.layout {
            Some(t) => t.clone(),
            None => Template::Leaf(def.iares.first().map(|d| d.id.clone()).unwrap_or_default()),
        };
        let mut tiling = Tiling { root: self.build_template(def, frame, &template) };
        tiling.normalize();
        let panels = self.make_panels(&def.panels);
        self.frames.insert(frame, Frame { instance, tiling, panels });
        self.instances.insert(instance, Instance { app: app.to_string(), main: frame, satellites: Vec::new() });
        Ok(frame)
    }

    // ----- lookups --------------------------------------------------------

    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }

    pub fn window_index_of_area(&self, area: AreaId) -> Option<usize> {
        self.windows.iter().position(|w| w.tiling.contains(area.0))
    }

    pub fn window_of_area(&self, area: AreaId) -> Option<WindowId> {
        self.window_index_of_area(area).map(|i| self.windows[i].id)
    }

    /// The area whose tab shows the given frame.
    pub fn area_of_frame(&self, frame: FrameId) -> Option<AreaId> {
        self.areas.iter().find(|(_, a)| a.stack.tabs.iter().any(|t| t.frame == Some(frame))).map(|(id, _)| *id)
    }

    pub fn area_of_iare(&self, iare: IareId) -> Option<AreaId> {
        self.area_of_frame(self.iares.get(&iare)?.frame)
    }

    pub fn instance_of_frame(&self, frame: FrameId) -> Option<InstanceId> {
        self.frames.get(&frame).map(|f| f.instance)
    }

    pub fn instance_of_iare(&self, iare: IareId) -> Option<InstanceId> {
        self.instance_of_frame(self.iares.get(&iare)?.frame)
    }

    /// The catalogue id of the app that a frame belongs to.
    pub fn app_of_frame(&self, frame: FrameId) -> Option<&str> {
        let instance = self.instance_of_frame(frame)?;
        self.instances.get(&instance).map(|i| i.app.as_str())
    }

    pub fn is_main_frame(&self, frame: FrameId) -> bool {
        self.instance_of_frame(frame).and_then(|i| self.instances.get(&i)).is_some_and(|i| i.main == frame)
    }

    /// The frame shown by the active tab of an area, if it is not the launcher.
    pub fn active_frame(&self, area: AreaId) -> Option<FrameId> {
        self.areas.get(&area)?.stack.active_tab()?.frame
    }

    pub fn view(&self, tab: TabId) -> Option<(IareId, &ITab)> {
        self.iares.iter().find_map(|(id, ia)| ia.stack.get(tab).map(|t| (*id, t)))
    }

    pub fn locate_tab(&self, tab: TabId) -> Option<TabLoc> {
        for (id, a) in &self.areas {
            if let Some(index) = a.stack.index_of(tab) {
                return Some(TabLoc::App { area: *id, index });
            }
        }
        for (id, ia) in &self.iares {
            if let Some(index) = ia.stack.index_of(tab) {
                return Some(TabLoc::Internal { iare: *id, index });
            }
        }
        for (id, f) in &self.frames {
            for p in &f.panels.panels {
                if let Some(index) = p.stack.index_of(tab) {
                    return Some(TabLoc::Panel { owner: PanelOwner::Frame(*id), edge: p.edge, index });
                }
            }
        }
        for ia in self.iares.values() {
            for t in &ia.stack.tabs {
                for p in &t.panels.panels {
                    if let Some(index) = p.stack.index_of(tab) {
                        return Some(TabLoc::Panel { owner: PanelOwner::View(t.id), edge: p.edge, index });
                    }
                }
            }
        }
        None
    }

    pub fn panels(&self, owner: PanelOwner) -> Option<&PanelSet> {
        match owner {
            PanelOwner::Frame(f) => self.frames.get(&f).map(|f| &f.panels),
            PanelOwner::View(t) => self.view(t).map(|(_, tab)| &tab.panels),
        }
    }

    pub(crate) fn panels_mut(&mut self, owner: PanelOwner) -> Option<&mut PanelSet> {
        match owner {
            PanelOwner::Frame(f) => self.frames.get_mut(&f).map(|f| &mut f.panels),
            PanelOwner::View(t) => self.iares.values_mut().find_map(|ia| ia.stack.get_mut(t)).map(|tab| &mut tab.panels),
        }
    }

    pub(crate) fn tiling_mut(&mut self, owner: TilingOwner) -> Option<&mut Tiling> {
        match owner {
            TilingOwner::Window(w) => self.windows.iter_mut().find(|x| x.id == w).map(|x| &mut x.tiling),
            TilingOwner::Frame(f) => self.frames.get_mut(&f).map(|x| &mut x.tiling),
        }
    }

    // ----- names, for whoever draws ----------------------------------------

    /// Title and hue of an app tab.
    pub fn atab_label(&self, catalog: &AppCatalog, tab: &ATab) -> (String, Option<f32>) {
        let Some(frame) = tab.frame else { return ("Launcher".to_string(), None) };
        let Some(app) = self.app_of_frame(frame) else { return ("?".to_string(), None) };
        match catalog.app(app) {
            Some(def) if self.is_main_frame(frame) => (def.name.clone(), Some(def.hue)),
            Some(def) => (format!("{} (part)", def.name), Some(def.hue)),
            None => (app.to_string(), None),
        }
    }

    /// Title of an internal tab.
    pub fn itab_label(&self, catalog: &AppCatalog, iare: IareId, tab: &ITab) -> String {
        let Some(kind) = &tab.kind else { return "Choose".to_string() };
        let def = self.iares.get(&iare).and_then(|ia| self.app_of_frame(ia.frame)).and_then(|app| catalog.app(app));
        def.and_then(|d| d.iare(kind)).map(|d| d.name.clone()).unwrap_or_else(|| kind.clone())
    }

    // ----- YAML -------------------------------------------------------------

    pub fn to_yaml(&self) -> Result<String, String> {
        serde_norway::to_string(self).map_err(|e| e.to_string())
    }

    pub fn from_yaml(text: &str) -> Result<Self, String> {
        serde_norway::from_str(text).map_err(|e| e.to_string())
    }
}
