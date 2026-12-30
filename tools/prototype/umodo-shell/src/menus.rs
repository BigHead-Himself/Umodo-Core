//! What each menu of the shell holds. The same lists serve the mouse (a
//! right click, the switcher icons) and the keyboard (`menu.area`,
//! `menu.tab`, `menu.corner`, `switcher.app` and their internal twins).
//!
//! An item whose command the model would refuse is shown but cannot be chosen.

use crate::drag::window_name;
use crate::menu::{Ask, MenuItem};
use crate::shell::Act;
use crate::theme::Theme;
use egui::{Pos2, pos2};
use umodo_layout::plan::{SplitterPlan, WindowPlan};
use umodo_layout::{AppCatalog, AreaId, Axis, Command, CornerOwner, Dir, Edge, IareId, Leaf, PanelMode, PanelOwner, TabId, TabLoc, TabTarget, Visibility, WindowId, Workspace};

/// A menu that can be asked for by name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuKind {
    /// Split, join, swap and size an area of either level.
    Area(Leaf),
    /// Show, hide and place the tab bar of an area.
    TabBar(Leaf),
    Corner(Leaf),
    Tab(TabId),
    AppSwitcher(AreaId),
    InternalSwitcher(IareId),
}

pub(crate) struct MenuCx<'a> {
    pub(crate) ws: &'a Workspace,
    pub(crate) cat: &'a AppCatalog,
    pub(crate) th: &'a Theme,
    pub(crate) plan: &'a WindowPlan,
    pub(crate) window: WindowId,
}

/// How far one "Wider" or "Taller" moves a border, as a share of the split.
const STEP: f32 = 0.05;

impl MenuCx<'_> {
    pub(crate) fn items(&self, kind: MenuKind) -> Vec<MenuItem> {
        match kind {
            MenuKind::Area(leaf) => self.area(leaf),
            MenuKind::TabBar(leaf) => self.tab_bar(leaf),
            MenuKind::Corner(leaf) => self.corner(leaf),
            MenuKind::Tab(tab) => self.tab(tab),
            MenuKind::AppSwitcher(area) => self.app_switcher(area),
            MenuKind::InternalSwitcher(iare) => self.internal_switcher(iare),
        }
    }

    /// Where a menu opened from the keyboard appears: inside the area it is about.
    pub(crate) fn anchor(&self, kind: MenuKind) -> Pos2 {
        let leaf = match kind {
            MenuKind::Area(leaf) | MenuKind::TabBar(leaf) | MenuKind::Corner(leaf) => Some(leaf),
            MenuKind::AppSwitcher(area) => Some(Leaf::Area(area)),
            MenuKind::InternalSwitcher(iare) => Some(Leaf::Iare(iare)),
            MenuKind::Tab(tab) => match self.ws.locate_tab(tab) {
                Some(TabLoc::App { area, .. }) => Some(Leaf::Area(area)),
                Some(TabLoc::Internal { iare, .. }) => Some(Leaf::Iare(iare)),
                _ => None,
            },
        };
        let r = leaf.and_then(|l| self.plan.leaf_rect(l)).unwrap_or(self.plan.rect);
        pos2(r.x + 24.0, r.y + 30.0)
    }

    /// Whether the model takes the command and it leaves room for every area.
    fn allowed(&self, cmd: &Command) -> bool {
        let mut after = self.ws.clone();
        after.apply(self.cat, cmd).is_ok() && umodo_layout::plan::too_small(self.ws, &after, &[(self.window, self.plan.rect)], &self.th.metrics).is_none()
    }

    fn cmd(&self, label: impl Into<String>, cmd: Command) -> MenuItem {
        let ok = self.allowed(&cmd);
        MenuItem::new(label, Act::Cmd(cmd)).enabled(ok)
    }

    /// The command that moves a border of `leaf` so that it grows or shrinks along an axis.
    fn step(&self, leaf: Leaf, axis: Axis, grow: bool) -> Option<Command> {
        let splitters: &[SplitterPlan] = match leaf {
            Leaf::Area(_) => &self.plan.splitters,
            Leaf::Iare(i) => &self.plan.iare(i)?.0.frame.as_ref()?.splitters,
        };
        splitters.iter().find_map(|s| {
            if s.axis != axis {
                return None;
            }
            // The border after the area moves forward to make it grow; the one before it moves back.
            let forward = if s.before == Some(leaf) {
                1.0
            } else if s.after == Some(leaf) {
                -1.0
            } else {
                return None;
            };
            Some(Command::TileResize { owner: s.owner, path: s.path.clone(), index: s.index, delta: forward * if grow { STEP } else { -STEP } })
        })
    }

    pub(crate) fn area(&self, leaf: Leaf) -> Vec<MenuItem> {
        let internal = leaf.is_internal();
        let mut items = vec![MenuItem::heading(if internal { "Internal area (purple)" } else { "App area (mint)" })];
        items.push(self.cmd("Vertical Split", Command::TileSplit { leaf, axis: Axis::Vertical, frac: 0.5, new_first: false }));
        items.push(self.cmd("Horizontal Split", Command::TileSplit { leaf, axis: Axis::Horizontal, frac: 0.5, new_first: false }));
        let around: Vec<(&str, Leaf)> = [(Dir::Left, "Left"), (Dir::Right, "Right"), (Dir::Up, "Up"), (Dir::Down, "Down")].into_iter().filter_map(|(dir, name)| self.plan.neighbour(leaf, dir).map(|n| (name, n))).collect();
        // "Join Right" lets this area grow to the right over its neighbour, whose tabs move in.
        for (n, (name, other)) in around.iter().enumerate() {
            let item = self.cmd(format!("Join {name}"), Command::TileJoin { keep: leaf, absorb: *other });
            items.push(if n == 0 { item.separated() } else { item });
        }
        for (n, (name, other)) in around.iter().enumerate() {
            let item = self.cmd(format!("Swap with {name}"), Command::TileSwap { a: leaf, b: *other });
            items.push(if n == 0 { item.separated() } else { item });
        }
        let steps = [("Wider", Axis::Vertical, true), ("Narrower", Axis::Vertical, false), ("Taller", Axis::Horizontal, true), ("Shorter", Axis::Horizontal, false)];
        let mut first = true;
        for (label, axis, grow) in steps {
            if let Some(cmd) = self.step(leaf, axis, grow) {
                let item = self.cmd(label, cmd);
                items.push(if first { item.separated() } else { item });
                first = false;
            }
        }
        items.push(MenuItem::new("Tab Bar...", Act::Menu(MenuKind::TabBar(leaf))).separated());
        // The last item changes the menu to the other level.
        match leaf {
            Leaf::Area(area) => {
                let shown = self.plan.area(area).and_then(|a| a.frame.as_ref()).map(|f| f.iares.iter().map(|i| i.iare).collect::<Vec<_>>()).unwrap_or_default();
                let focused = self.ws.focus.and_then(|f| f.iare).filter(|i| shown.contains(i));
                if let Some(iare) = focused.or(shown.first().copied()) {
                    items.push(MenuItem::new("Alter Internal Instead", Act::Menu(MenuKind::Area(Leaf::Iare(iare)))));
                }
            }
            Leaf::Iare(iare) => {
                if let Some(area) = self.ws.area_of_iare(iare) {
                    items.push(MenuItem::new("Alter App Instead", Act::Menu(MenuKind::Area(Leaf::Area(area)))));
                }
            }
        }
        items
    }

    pub(crate) fn tab_bar(&self, leaf: Leaf) -> Vec<MenuItem> {
        let bar = match leaf {
            Leaf::Area(a) => self.ws.areas.get(&a).map(|a| (a.bar.clone(), a.stack.len())),
            Leaf::Iare(i) => self.ws.iares.get(&i).map(|i| (i.bar.clone(), i.stack.len())),
        };
        let Some((bar, tabs)) = bar else { return Vec::new() };
        let set = |edge, show, max_rows| Act::Cmd(Command::TabBarSet { leaf, edge, show, max_rows, scroll: None });
        let mut items = vec![MenuItem::heading(if leaf.is_internal() { "Internal tab bar" } else { "App tab bar" })];
        items.push(if bar.visible(tabs) { MenuItem::new("Hide Tab Bar", set(None, Some(Visibility::Hidden), None)) } else { MenuItem::new("Show Tab Bar", set(None, Some(Visibility::Shown), None)) });
        for (edge, name) in [(Edge::Top, "Top"), (Edge::Bottom, "Bottom"), (Edge::Left, "Left"), (Edge::Right, "Right")] {
            let item = MenuItem::new(format!("Move to {name}"), set(Some(edge), None, None)).enabled(edge != bar.edge);
            items.push(if edge == Edge::Top { item.separated() } else { item });
        }
        items.push(MenuItem::new("Define Max Rows...", Act::Ask(Ask::MaxRows(leaf))).separated());
        items
    }

    pub(crate) fn edge(&self, s: &SplitterPlan, internal: bool) -> Vec<MenuItem> {
        let mut items = vec![MenuItem::heading(if internal { "Internal areas (purple)" } else { "App areas (mint)" })];
        if let Some(leaf) = s.before.or(s.after) {
            items.push(self.cmd("Vertical Split", Command::TileSplit { leaf, axis: Axis::Vertical, frac: 0.5, new_first: false }));
            items.push(self.cmd("Horizontal Split", Command::TileSplit { leaf, axis: Axis::Horizontal, frac: 0.5, new_first: false }));
        }
        if let (Some(before), Some(after)) = (s.before, s.after) {
            // "Join Right" lets the left area grow to the right over its neighbour.
            let (forward, back) = if s.axis == Axis::Vertical { ("Join Right", "Join Left") } else { ("Join Down", "Join Up") };
            items.push(self.cmd(forward, Command::TileJoin { keep: before, absorb: after }).separated());
            items.push(self.cmd(back, Command::TileJoin { keep: after, absorb: before }));
            items.push(self.cmd("Swap Areas", Command::TileSwap { a: before, b: after }));
        }
        // The last item changes the menu to the other level, for an area beside this edge.
        let beside = s.before.or(s.after);
        let other = match beside {
            Some(Leaf::Iare(i)) => self.ws.area_of_iare(i).map(|a| ("Alter App Instead", Leaf::Area(a))),
            Some(Leaf::Area(a)) => {
                let shown = self.plan.area(a).and_then(|p| p.frame.as_ref()).map(|f| f.iares.iter().map(|i| i.iare).collect::<Vec<_>>()).unwrap_or_default();
                let focused = self.ws.focus.and_then(|f| f.iare).filter(|i| shown.contains(i));
                focused.or(shown.first().copied()).map(|i| ("Alter Internal Instead", Leaf::Iare(i)))
            }
            None => None,
        };
        if let Some((label, leaf)) = other {
            items.push(MenuItem::new(label, Act::Menu(MenuKind::Area(leaf))).separated());
        }
        items
    }

    pub(crate) fn corner(&self, target: Leaf) -> Vec<MenuItem> {
        let split = |axis| Command::TileSplit { leaf: target, axis, frac: 0.5, new_first: false };
        vec![
            MenuItem::new("Open...", Act::Named("file.open".into())).enabled(false),
            MenuItem::new("Save As...", Act::Named("file.save_as".into())).enabled(false),
            self.cmd("Vertical Split", split(Axis::Vertical)).separated(),
            self.cmd("Horizontal Split", split(Axis::Horizontal)),
            MenuItem::new("Full Screen", Act::Named(if target.is_internal() { "fullscreen.internal" } else { "fullscreen.app" }.into())),
            MenuItem::new("Undo Layout Change", Act::Named("layout.undo".into())).separated(),
            MenuItem::new("Redo Layout Change", Act::Named("layout.redo".into())),
            MenuItem::new("Reset Layout", Act::Named("layout.reset".into())),
            MenuItem::new("New Window", Act::Named("window.new".into())),
        ]
    }

    pub(crate) fn tab(&self, tab: TabId) -> Vec<MenuItem> {
        let (index, count, pinned) = match self.ws.locate_tab(tab) {
            Some(TabLoc::App { area, index }) => (index, self.ws.areas[&area].stack.len(), self.ws.areas[&area].stack.tabs[index].pinned),
            Some(TabLoc::Internal { iare, index }) => (index, self.ws.iares[&iare].stack.len(), self.ws.iares[&iare].stack.tabs[index].pinned),
            _ => return Vec::new(),
        };
        let mut items = vec![
            MenuItem::new("Close", Act::Cmd(Command::TabClose { tab })),
            MenuItem::new(if pinned { "Unpin" } else { "Pin" }, Act::Cmd(Command::TabPin { tab, pinned: !pinned })),
            MenuItem::new("Move Left", Act::Cmd(Command::TabReorder { tab, index: index.saturating_sub(1) })).enabled(index > 0),
            MenuItem::new("Move Right", Act::Cmd(Command::TabReorder { tab, index: index + 1 })).enabled(index + 1 < count),
            MenuItem::heading("Badge Hue"),
        ];
        for (name, hue) in [("Red", 0.0), ("Gold", 45.0), ("Green", 120.0), ("Sky", 200.0), ("Violet", 280.0)] {
            items.push(MenuItem::new(name, Act::Cmd(Command::TabBadge { tab, hue: Some(hue) })).swatch(self.th.hue(hue, 0.95)));
        }
        items.push(MenuItem::new("None", Act::Cmd(Command::TabBadge { tab, hue: None })));
        // "Send to": the way to move a tab to another window without relying on screen positions.
        items.push(MenuItem::heading("Send to"));
        items.push(self.cmd("New Window", Command::TabMove { tabs: vec![tab], to: TabTarget::NewWindow }));
        for (n, w) in self.ws.windows.iter().enumerate().filter(|(_, w)| w.id != self.window) {
            items.push(self.cmd(window_name(n), Command::TabMove { tabs: vec![tab], to: TabTarget::Window { window: w.id } }));
        }
        items
    }

    /// The app switcher never destroys: it lists the tabs open here, then the apps, which open as a new tab.
    pub(crate) fn app_switcher(&self, area: AreaId) -> Vec<MenuItem> {
        let Some(a) = self.ws.areas.get(&area) else { return Vec::new() };
        let mut items = vec![MenuItem::heading("Open here")];
        for t in &a.stack.tabs {
            let (title, hue) = self.ws.atab_label(self.cat, t);
            items.push(MenuItem::new(title, Act::Cmd(Command::TabActivate { tab: t.id })).swatch(self.th.hue(hue.unwrap_or(self.th.tabs.launcher_hue), 0.8)));
        }
        items.push(MenuItem::heading("Apps"));
        for d in &self.cat.apps {
            items.push(MenuItem::new(&d.name, Act::Cmd(Command::AppOpen { app: d.id.clone(), area, tab: None })).swatch(self.th.hue(d.hue, 0.8)));
        }
        items
    }

    pub(crate) fn internal_switcher(&self, iare: IareId) -> Vec<MenuItem> {
        let Some(ia) = self.ws.iares.get(&iare) else { return Vec::new() };
        let mut items = vec![MenuItem::heading("Open here")];
        for t in &ia.stack.tabs {
            items.push(MenuItem::new(self.ws.itab_label(self.cat, iare, t), Act::Cmd(Command::TabActivate { tab: t.id })));
        }
        items.push(MenuItem::heading("This app can show"));
        if let Some(d) = self.ws.app_of_frame(ia.frame).and_then(|app| self.cat.app(app)) {
            for k in &d.iares {
                items.push(self.cmd(&k.name, Command::ViewOpen { kind: k.id.clone(), iare, tab: None }));
            }
        }
        items
    }

    pub(crate) fn panel(&self, owner: PanelOwner, edge: Edge, mode: PanelMode) -> Vec<MenuItem> {
        let other = if mode == PanelMode::Pushy { PanelMode::Flying } else { PanelMode::Pushy };
        let corners = self.ws.panels(owner).map(|s| s.corners).unwrap_or_default();
        let other_corners = if corners == CornerOwner::Sides { CornerOwner::Ends } else { CornerOwner::Sides };
        vec![
            MenuItem::new(if other == PanelMode::Flying { "Make Flying (cover content)" } else { "Make Pushy (compress content)" }, Act::Cmd(Command::PanelConfig { owner, edge, open: None, size: None, mode: Some(other), collapsible: None })),
            MenuItem::new("Move to Opposite Edge", Act::Cmd(Command::PanelSwapSide { owner, edge })),
            MenuItem::new(if other_corners == CornerOwner::Ends { "Top and Bottom Panels Take the Corners" } else { "Left and Right Panels Take the Corners" }, Act::Cmd(Command::PanelCorners { owner, corners: other_corners })),
            MenuItem::new("Close Panel", Act::Cmd(Command::PanelToggle { owner, edge })).separated(),
        ]
    }
}
