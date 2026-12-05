//! The shell: draws a window from its plan and turns gestures into commands.
//!
//! Nothing here decides where things are (that is `umodo_layout::plan`) or
//! what a change means (that is `umodo_layout::ops`). The shell paints the
//! rectangles it is given and reports what the user did.

use crate::drag::TabDrag;
use crate::keys::Binding;
use crate::menu::{self, Ask, Menu, MenuItem, MenuResult, Prompt, PromptResult};
use crate::menus::{MenuCx, MenuKind};
use crate::theme::Theme;
use egui::{Align2, Color32, CursorIcon, Id, Pos2, Response, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use umodo_layout::plan::{AreaPlan, BarPlan, FramePlan, IarePlan, PanelPlan, SectionPlan, SplitterPlan, TabRect, WindowPlan, plan_window};
use umodo_layout::{AppCatalog, Axis, Command, Corner, Dir, Edge, Leaf, PanelOwner, Rect as URect, SectionId, Session, TabId, TabTarget, Visibility, WindowId, Workspace};

/// Something the user asked for.
#[derive(Clone, Debug)]
pub enum Act {
    Cmd(Command),
    /// A step of a drag; the undo step was taken when the drag began.
    Quiet(Command),
    Checkpoint,
    /// An action by name, as in `keys.yaml`.
    Named(String),
    OpenMenu(Menu),
    /// Opens one of the shell's menus, in place of the menu the item was in.
    Menu(MenuKind),
    /// Asks for a value in a small box.
    Ask(Ask),
}

pub struct Shell {
    pub session: Session,
    pub theme: Theme,
    pub keys: Vec<Binding>,
    pub save_path: Option<PathBuf>,
    pub last_error: Option<String>,
    /// The apps that run code, and what they last drew.
    pub hosts: crate::host::Hosts,
    /// Research (2026-12-04): the chrome drawn by draw-core from a theme made of drawdoos (`UMODO_SKIN` names
    /// its file); None: the shell's own flat drawing.
    pub skin: Option<std::rc::Rc<crate::skin::Skin>>,
    menu: Option<Menu>,
    prompt: Option<Prompt>,
    /// Where the menu was whose item is being carried out: what it opens appears there.
    anchor: Option<(WindowId, Pos2)>,
    gest: Gestures,
    rects: HashMap<WindowId, URect>,
    /// Where and how large each extra window was opened.
    opened: HashMap<WindowId, (Option<[f32; 2]>, [f32; 2])>,
    saved: Option<Workspace>,
}

/// What gestures remember from one frame to the next.
#[derive(Default)]
pub(crate) struct Gestures {
    /// The zone of the corner or tab drag in progress, kept so that it does
    /// not flicker near a diagonal.
    pub(crate) zone: Option<(Leaf, Edge)>,
    /// Whether the corner drag in progress acts on the internal level.
    pub(crate) drag_internal: bool,
    pub(crate) tab_drag: Option<TabDrag>,
    /// Tabs picked with Ctrl or Shift, to be dragged together.
    pub(crate) selected: Vec<TabId>,
    /// Where a Shift click starts counting from.
    pub(crate) anchor: Option<TabId>,
    /// The tab each bar last had in front, to notice when another comes forward.
    pub(crate) fronts: HashMap<Leaf, TabId>,
}

pub(crate) fn er(r: URect) -> egui::Rect {
    egui::Rect::from_min_size(pos2(r.x, r.y), vec2(r.w, r.h))
}

fn ur(r: egui::Rect) -> URect {
    URect::new(r.min.x, r.min.y, r.width(), r.height())
}

impl Shell {
    pub fn new(session: Session) -> Self {
        Shell {
            session,
            theme: Theme::builtin(),
            keys: crate::keys::builtin(),
            save_path: None,
            last_error: None,
            hosts: Default::default(),
            skin: std::env::var("UMODO_SKIN").ok().and_then(|p| crate::skin::Skin::load(std::path::Path::new(&p))).map(std::rc::Rc::new),
            menu: None,
            prompt: None,
            anchor: None,
            gest: Gestures::default(),
            rects: HashMap::new(),
            opened: HashMap::new(),
            saved: None,
        }
    }

    /// The tabs picked with Ctrl or Shift.
    pub fn selected_tabs(&self) -> &[TabId] {
        &self.gest.selected
    }

    /// Whether tabs are being dragged.
    pub fn dragging_tabs(&self) -> bool {
        self.gest.tab_drag.is_some()
    }

    /// The menu that is open, if one is.
    pub fn menu(&self) -> Option<&Menu> {
        self.menu.as_ref()
    }

    /// Whether a box that asks for a value is open.
    pub fn asking(&self) -> bool {
        self.prompt.is_some()
    }

    /// The rectangle a window was last drawn in.
    pub fn window_rect(&self, window: WindowId) -> Option<URect> {
        self.rects.get(&window).copied()
    }

    /// Draws every window. `ui` is the first window; the others are opened as
    /// extra operating-system windows.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ids: Vec<WindowId> = self.session.ws.windows.iter().map(|w| w.id).collect();
        let Some(first) = ids.first() else { return };
        let ctx = ui.ctx().clone();
        self.hosts.begin(&ctx);
        self.window_ui(ui, *first);
        for (n, id) in ids.iter().enumerate().skip(1) {
            let mut close = false;
            // A window opens where and as large as it last was. The values are
            // kept while it is open: changing them would move the window.
            let saved = self.session.ws.window(*id).map(|w| (w.pos, w.size.unwrap_or([1000.0, 680.0]))).unwrap_or((None, [1000.0, 680.0]));
            let (pos, size) = *self.opened.entry(*id).or_insert(saved);
            let mut builder = egui::ViewportBuilder::default().with_title(format!("Umodo {}", n + 1)).with_inner_size(size);
            if let Some(pos) = pos {
                builder = builder.with_position(pos);
            }
            ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(("umodo-window", id.0)), builder, |ui, _class| {
                self.window_ui(ui, *id);
                close = ui.ctx().input(|i| i.viewport().close_requested());
            });
            if close {
                self.perform(Act::Cmd(Command::WindowClose { window: *id }));
            }
        }
        let ws = &self.session.ws;
        self.opened.retain(|id, _| ws.window(*id).is_some());
        self.hosts.end(&ctx, &self.session.ws, &self.theme);
    }

    /// Draws one window of the workspace into `ui`.
    pub fn show_window(&mut self, ui: &mut egui::Ui, window: WindowId) {
        let ctx = ui.ctx().clone();
        self.hosts.begin(&ctx);
        self.window_ui(ui, window);
        self.hosts.end(&ctx, &self.session.ws, &self.theme);
    }

    fn window_ui(&mut self, ui: &mut egui::Ui, window: WindowId) {
        let ctx = ui.ctx().clone();
        // An open menu takes the keys. Otherwise they are the shell's
        // shortcuts, unless a value is being typed.
        if let Some(m) = self.menu.as_mut().filter(|m| m.window == window) {
            match menu::keys(&ctx, m) {
                MenuResult::Picked(act) => self.pick(act),
                MenuResult::Closed => self.menu = None,
                MenuResult::Open => {}
            }
        } else if self.menu.is_none() && self.prompt.is_none() {
            let mut fired = Vec::new();
            ctx.input_mut(|i| {
                for b in &self.keys {
                    if i.consume_shortcut(&b.shortcut) {
                        fired.push(b.action.clone());
                    }
                }
            });
            // A key pressed in a window acts in that window.
            if !fired.is_empty() && self.session.ws.focus.is_some_and(|f| f.window != window) {
                if let Some(area) = self.session.ws.window(window).and_then(|w| w.tiling.leaves().first().copied()) {
                    self.perform(Act::Cmd(Command::FocusSet { area: umodo_layout::AreaId(area), iare: None }));
                }
            }
            for action in fired {
                self.named(&action);
            }
        }
        let Some(win) = self.session.ws.window(window).cloned() else { return };
        // Where the window is and how large: noted for the next start.
        let place = ctx.input(|i| {
            let v = i.viewport();
            let inner = v.inner_rect.filter(|_| v.minimized != Some(true))?;
            Some((v.outer_rect.map(|o| [o.min.x, o.min.y]), [inner.width(), inner.height()]))
        });
        if let Some((pos, size)) = place {
            let moved = |a: Option<[f32; 2]>, b: [f32; 2]| a.is_none_or(|a| (a[0] - b[0]).abs() > 0.5 || (a[1] - b[1]).abs() > 0.5);
            if moved(win.size, size) || pos.is_some_and(|p| moved(win.pos, p)) {
                let _ = self.session.run_quiet(Command::WindowPlace { window, pos, size: Some(size) });
            }
        }
        let rect = ur(ui.max_rect());
        self.rects.insert(window, rect);
        let plan = plan_window(&self.session.ws, &win, rect, &self.theme.metrics);
        let (ctrl, shift, f1, held) = ui.ctx().input(|i| (i.modifiers.command, i.modifiers.shift, i.key_down(egui::Key::F1), i.pointer.any_down() || i.pointer.any_released()));
        // A drag whose tab went away would otherwise never end.
        if !held && self.gest.tab_drag.as_ref().is_some_and(|d| d.window == window) {
            self.gest.tab_drag = None;
        }
        let ws = &self.session.ws;
        self.gest.selected.retain(|t| ws.locate_tab(*t).is_some());
        // While the shell drags something, the apps under the pointer are left alone.
        self.hosts.quiet = self.gest.tab_drag.is_some();
        let mut cx = Cx {
            ui: &mut *ui,
            ws: &self.session.ws,
            cat: &self.session.catalog,
            th: &self.theme,
            plan: &plan,
            out: Vec::new(),
            ctrl,
            shift,
            f1,
            gest: &mut self.gest,
            window,
            hosts: &mut self.hosts,
            keys: self.menu.is_none() && self.prompt.is_none(),
            skin: self.skin.as_deref(),
        };
        cx.draw();
        let out = std::mem::take(&mut cx.out);
        let mut picked = None;
        if let Some(m) = self.menu.as_mut().filter(|m| m.window == window) {
            match menu::show(ui.ctx(), m) {
                MenuResult::Picked(act) => picked = Some(act),
                MenuResult::Closed => self.menu = None,
                MenuResult::Open => {}
            }
        }
        for act in out {
            self.perform(act);
        }
        if let Some(act) = picked {
            self.pick(act);
        }
        if let Some(p) = self.prompt.as_mut().filter(|p| p.window == window) {
            match menu::prompt(ui.ctx(), p) {
                PromptResult::Done => {
                    if let Some(p) = self.prompt.take() {
                        self.answer(p);
                    }
                }
                PromptResult::Closed => self.prompt = None,
                PromptResult::Open => {}
            }
        }
        // A command that was refused says why, until the next one succeeds.
        if let Some(error) = &self.last_error {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique(("error", window.0))));
            let galley = painter.layout_no_wrap(error.clone(), self.theme.font(), Color32::BLACK);
            let at = pos2(rect.x + 12.0, rect.bottom() - galley.size().y - 18.0);
            painter.rect_filled(egui::Rect::from_min_size(at, galley.size()).expand2(vec2(8.0, 5.0)), 4.0, self.theme.colors.danger.0);
            painter.galley(at, galley, Color32::BLACK);
        }
        // The apps hear this frame's input, and what they answer at once shows in this frame.
        self.hosts.end_window(ui.ctx(), &self.theme);
    }

    /// Why a command would leave an area too small to use, in the windows
    /// as they are drawn now.
    fn crowding(&self, c: &Command) -> Option<String> {
        let mut after = self.session.ws.clone();
        after.apply(&self.session.catalog, c).ok()?;
        let windows: Vec<(WindowId, URect)> = self.rects.iter().map(|(id, r)| (*id, *r)).collect();
        umodo_layout::plan::too_small(&self.session.ws, &after, &windows, &self.theme.metrics)
    }

    pub fn perform(&mut self, act: Act) {
        match act {
            // A change that leaves no room is refused, with the reason; during
            // a drag it is left out, so a border or a handle stops there.
            Act::Cmd(c) => match self.crowding(&c).map(Err).unwrap_or_else(|| self.session.run(c).map_err(|e| e.to_string())) {
                Ok(()) => self.last_error = None,
                Err(e) => self.last_error = Some(e),
            },
            Act::Quiet(c) => {
                if self.crowding(&c).is_none() {
                    let _ = self.session.run_quiet(c);
                } else if let Command::TileResize { owner, path, index, delta } = c {
                    // A border moves as far as there is room.
                    let mut d = delta;
                    for _ in 0..10 {
                        d /= 2.0;
                        let shorter = Command::TileResize { owner, path: path.clone(), index, delta: d };
                        if self.crowding(&shorter).is_none() {
                            let _ = self.session.run_quiet(shorter);
                            break;
                        }
                    }
                }
            }
            Act::Checkpoint => self.session.checkpoint(),
            Act::Named(name) => self.named(&name),
            Act::OpenMenu(m) => self.menu = Some(m),
            Act::Menu(kind) => self.open_kind(kind),
            Act::Ask(ask) => {
                let at = self.anchor.take().or_else(|| {
                    let window = self.session.ws.focus?.window;
                    let r = self.rects.get(&window)?;
                    Some((window, pos2(r.x + 24.0, r.y + 30.0)))
                });
                if let Some((window, pos)) = at {
                    let ws = &self.session.ws;
                    let text = match ask {
                        Ask::MaxRows(Leaf::Area(a)) => ws.areas.get(&a).map(|a| a.bar.max_rows),
                        Ask::MaxRows(Leaf::Iare(i)) => ws.iares.get(&i).map(|i| i.bar.max_rows),
                    };
                    self.prompt = Some(Prompt { window, pos, ask, text: String::new(), hint: text.unwrap_or(1).to_string(), fresh: true });
                }
            }
        }
    }

    /// Carries out the item chosen in the open menu, which closes.
    fn pick(&mut self, act: Act) {
        self.anchor = self.menu.take().map(|m| (m.window, m.pos));
        self.perform(act);
        self.anchor = None;
    }

    /// Opens one of the shell's menus: where the menu it comes from was, or
    /// else inside the area it is about.
    fn open_kind(&mut self, kind: MenuKind) {
        let anchor = self.anchor.take();
        let Some(window) = anchor.map(|(w, _)| w).or(self.session.ws.focus.map(|f| f.window)) else { return };
        let ws = &self.session.ws;
        let (Some(win), Some(rect)) = (ws.window(window), self.rects.get(&window)) else { return };
        let plan = plan_window(ws, win, *rect, &self.theme.metrics);
        let cx = MenuCx { ws, cat: &self.session.catalog, th: &self.theme, plan: &plan, window };
        let items = cx.items(kind);
        if items.is_empty() {
            return;
        }
        let pos = anchor.map(|(_, p)| p).unwrap_or_else(|| cx.anchor(kind));
        self.menu = Some(Menu::new(window, pos, items).with_cursor());
    }

    /// Takes the value typed into a box.
    fn answer(&mut self, p: Prompt) {
        match p.ask {
            Ask::MaxRows(leaf) => match p.text.trim().parse::<u8>() {
                Ok(rows) if rows >= 1 => self.perform(Act::Cmd(Command::TabBarSet { leaf, edge: None, show: None, max_rows: Some(rows), scroll: None })),
                _ => self.last_error = Some(format!("\"{}\" is not a number of rows", p.text.trim())),
            },
        }
    }

    /// Runs an action by name. Actions act on the focused area.
    pub fn named(&mut self, action: &str) {
        let ws = &self.session.ws;
        let Some(focus) = ws.focus else { return };
        let area = focus.area;
        let frame = ws.active_frame(area);
        let atab = ws.areas.get(&area).and_then(|a| a.stack.active_id());
        let itab = focus.iare.and_then(|i| ws.iares.get(&i)).and_then(|i| i.stack.active_id());
        let step_tab = |ids: Vec<TabId>, active: Option<TabId>, by: isize| -> Option<Command> {
            let at = ids.iter().position(|t| Some(*t) == active)? as isize;
            let n = ids.len() as isize;
            Some(Command::TabActivate { tab: ids[((at + by).rem_euclid(n)) as usize] })
        };
        let atabs = || ws.areas.get(&area).map(|a| a.stack.tabs.iter().map(|t| t.id).collect::<Vec<_>>()).unwrap_or_default();
        let split = |leaf: Leaf, axis: Axis| Some(Command::TileSplit { leaf, axis, frac: 0.5, new_first: false });
        let panel = |edge: Edge| frame.map(|f| Command::PanelToggle { owner: PanelOwner::Frame(f), edge });
        let cmd = match action {
            "fullscreen.app" => Some(Command::FullscreenToggle { internal: false }),
            "fullscreen.internal" => Some(Command::FullscreenToggle { internal: true }),
            "tab.new" => Some(Command::ATabNew { area }),
            "itab.new" => focus.iare.map(|iare| Command::ITabNew { iare }),
            "tab.close" => atab.map(|tab| Command::TabClose { tab }),
            "itab.close" => itab.map(|tab| Command::TabClose { tab }),
            "tab.next" => step_tab(atabs(), atab, 1),
            "tab.previous" => step_tab(atabs(), atab, -1),
            "itab.next" | "itab.previous" => {
                let by = if action == "itab.next" { 1 } else { -1 };
                focus.iare.and_then(|i| ws.iares.get(&i)).and_then(|i| step_tab(i.stack.tabs.iter().map(|t| t.id).collect(), itab, by))
            }
            "split.vertical" => split(Leaf::Area(area), Axis::Vertical),
            "split.horizontal" => split(Leaf::Area(area), Axis::Horizontal),
            "isplit.vertical" => focus.iare.and_then(|i| split(Leaf::Iare(i), Axis::Vertical)),
            "isplit.horizontal" => focus.iare.and_then(|i| split(Leaf::Iare(i), Axis::Horizontal)),
            "panel.left" => panel(Edge::Left),
            "panel.right" => panel(Edge::Right),
            "panel.top" => panel(Edge::Top),
            "panel.bottom" => panel(Edge::Bottom),
            "window.new" => Some(Command::WindowNew),
            "focus.left" | "focus.right" | "focus.up" | "focus.down" => {
                let dir = match action {
                    "focus.left" => Dir::Left,
                    "focus.right" => Dir::Right,
                    "focus.up" => Dir::Up,
                    _ => Dir::Down,
                };
                self.focus_towards(dir)
            }
            "tab.move.left" | "tab.move.right" | "tab.move.up" | "tab.move.down" => {
                let dir = match action {
                    "tab.move.left" => Dir::Left,
                    "tab.move.right" => Dir::Right,
                    "tab.move.up" => Dir::Up,
                    _ => Dir::Down,
                };
                atab.and_then(|tab| self.move_towards(tab, dir))
            }
            "menu.area" | "menu.iarea" | "menu.tab" | "menu.itab" | "menu.corner" | "menu.icorner" | "switcher.app" | "switcher.internal" => {
                let kind = match action {
                    "menu.area" => Some(MenuKind::Area(Leaf::Area(area))),
                    "menu.iarea" => focus.iare.map(|i| MenuKind::Area(Leaf::Iare(i))),
                    "menu.tab" => atab.map(MenuKind::Tab),
                    "menu.itab" => itab.map(MenuKind::Tab),
                    "menu.corner" => Some(MenuKind::Corner(Leaf::Area(area))),
                    "menu.icorner" => focus.iare.map(|i| MenuKind::Corner(Leaf::Iare(i))),
                    "switcher.app" => Some(MenuKind::AppSwitcher(area)),
                    _ => focus.iare.map(MenuKind::InternalSwitcher),
                };
                match kind {
                    Some(kind) => self.open_kind(kind),
                    None => self.last_error = Some("no internal area is focused".into()),
                }
                None
            }
            "layout.undo" => {
                self.session.undo();
                None
            }
            "layout.redo" => {
                self.session.redo();
                None
            }
            "layout.reset" => {
                self.session.reset();
                None
            }
            _ => {
                self.last_error = Some(format!("unknown action \"{action}\""));
                None
            }
        };
        if let Some(cmd) = cmd {
            self.perform(Act::Cmd(cmd));
        }
    }

    /// Focus goes to the next internal area, and crosses into the
    /// neighbouring app area at the edge of an app.
    fn focus_towards(&self, dir: Dir) -> Option<Command> {
        let ws = &self.session.ws;
        let focus = ws.focus?;
        let win = ws.window(focus.window)?;
        let plan = plan_window(ws, win, *self.rects.get(&focus.window)?, &self.theme.metrics);
        if let Some(Leaf::Iare(next)) = focus.iare.and_then(|i| plan.neighbour(Leaf::Iare(i), dir)) {
            return Some(Command::FocusSet { area: focus.area, iare: Some(next) });
        }
        match plan.neighbour(Leaf::Area(focus.area), dir)? {
            Leaf::Area(next) => Some(Command::FocusSet { area: next, iare: None }),
            Leaf::Iare(_) => None,
        }
    }

    /// The active tab goes to the area next to the focused one in a
    /// direction. Where there is no area, the focused one is split.
    fn move_towards(&self, tab: TabId, dir: Dir) -> Option<Command> {
        let ws = &self.session.ws;
        let focus = ws.focus?;
        let win = ws.window(focus.window)?;
        let plan = plan_window(ws, win, *self.rects.get(&focus.window)?, &self.theme.metrics);
        let here = Leaf::Area(focus.area);
        let to = match plan.neighbour(here, dir) {
            Some(next) => TabTarget::Stack { leaf: next, index: None },
            None => TabTarget::Split { leaf: here, edge: dir.edge() },
        };
        Some(Command::TabMove { tabs: vec![tab], to })
    }

    /// Writes the workspace to its file if it changed.
    pub fn save(&mut self) {
        let Some(path) = &self.save_path else { return };
        if self.saved.as_ref() == Some(&self.session.ws) {
            return;
        }
        if let Ok(yaml) = self.session.ws.to_yaml() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::write(path, yaml).is_ok() {
                self.saved = Some(self.session.ws.clone());
            }
        }
    }
}

/// What the drawing code needs while it walks one window.
pub(crate) struct Cx<'a> {
    pub(crate) ui: &'a mut egui::Ui,
    pub(crate) ws: &'a Workspace,
    pub(crate) cat: &'a AppCatalog,
    pub(crate) th: &'a Theme,
    pub(crate) plan: &'a WindowPlan,
    pub(crate) out: Vec<Act>,
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) f1: bool,
    pub(crate) gest: &'a mut Gestures,
    pub(crate) window: WindowId,
    pub(crate) hosts: &'a mut crate::host::Hosts,
    /// Whether keys may go to apps (not while a menu is open).
    pub(crate) keys: bool,
    pub(crate) skin: Option<&'a crate::skin::Skin>,
}

impl Cx<'_> {
    // ----- small helpers -------------------------------------------------------

    fn fill(&self, rect: URect, color: Color32) {
        self.ui.painter().rect_filled(er(rect), 0.0, color);
    }

    fn text(&self, rect: URect, text: &str, color: Color32, align: Align2) {
        let r = er(rect);
        let painter = self.ui.painter().with_clip_rect(r);
        painter.text(align.pos_in_rect(&r.shrink2(vec2(6.0, 0.0))), align, text, self.th.font(), color);
    }

    /// Text turned a quarter, centred in `rect`: the way vertical panel tabs are written.
    fn text_rotated(&self, rect: URect, text: &str, color: Color32) {
        let r = er(rect);
        let painter = self.ui.painter().with_clip_rect(r);
        let galley = painter.layout_no_wrap(text.to_string(), self.th.font(), color);
        let (w, h) = (galley.size().x, galley.size().y);
        // The text is turned around its top left corner, so that corner is
        // placed where the turned text ends up centred.
        let (pos, angle) = match self.th.vertical_text {
            crate::theme::VerticalText::Down => (pos2(r.center().x + h / 2.0, r.center().y - w / 2.0), std::f32::consts::FRAC_PI_2),
            crate::theme::VerticalText::Up => (pos2(r.center().x - h / 2.0, r.center().y + w / 2.0), -std::f32::consts::FRAC_PI_2),
        };
        painter.add(egui::epaint::TextShape::new(pos, galley, color).with_angle(angle));
    }

    /// The small triangle at the left of a section header: pointing right
    /// when the section is collapsed, down when it is open.
    fn fold_mark(&self, header: URect, collapsed: bool, color: Color32) {
        let c = pos2(header.x + 10.0, header.y + header.h / 2.0);
        let r = 3.5;
        let tri = if collapsed { vec![c + vec2(-r * 0.6, -r), c + vec2(r * 0.8, 0.0), c + vec2(-r * 0.6, r)] } else { vec![c + vec2(-r, -r * 0.6), c + vec2(r, -r * 0.6), c + vec2(0.0, r * 0.8)] };
        self.ui.painter().add(Shape::convex_polygon(tri, color, Stroke::NONE));
    }

    fn hit(&self, rect: URect, id: impl std::hash::Hash + std::fmt::Debug, sense: Sense) -> Response {
        self.ui.interact(er(rect), Id::unique((self.window.0, id)), sense)
    }

    /// A tooltip that shows while F1 is held. The text also names the part
    /// (a button) for screen readers and for tests that find parts by name.
    fn help(&self, resp: Response, text: &str) -> Response {
        self.name(&resp, egui::Role::Button, text);
        if self.f1 { resp.on_hover_text(text) } else { resp }
    }

    /// Gives a part of the shell a role and a name, for screen readers and
    /// for tests that find parts by name.
    fn name(&self, resp: &Response, role: egui::Role, label: &str) {
        resp.widget_info(|| egui::WidgetInfo::labeled(role, true, label));
    }

    /// The wheel movement of this frame as it arrived, before egui smooths it:
    /// positive when the wheel is turned away from the user.
    fn wheel(&self) -> f32 {
        self.ui.ctx().input(|i| {
            i.events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { delta, .. } => delta.y,
                    _ => 0.0,
                })
                .sum()
        })
    }

    /// The wheel movement of this frame in points, for smooth scrolling: lines
    /// count 40 points, a page counts `page`.
    fn wheel_points(&self, page: f32) -> f32 {
        self.ui.ctx().input(|i| {
            i.events
                .iter()
                .map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, .. } => {
                        let d = delta.x + delta.y;
                        match unit {
                            egui::MouseWheelUnit::Point => d,
                            egui::MouseWheelUnit::Line => d * 40.0,
                            egui::MouseWheelUnit::Page => d * page,
                        }
                    }
                    _ => 0.0,
                })
                .sum()
        })
    }

    pub(crate) fn pointer(&self) -> Option<Pos2> {
        self.ui.ctx().input(|i| i.pointer.latest_pos())
    }

    /// Whether a drag ended because the button was let go. A drag also ends
    /// when Esc is pressed, and then it must do nothing.
    pub(crate) fn dropped(&self, resp: &Response) -> bool {
        resp.drag_stopped() && self.ui.ctx().input(|i| i.pointer.any_released())
    }

    /// For drags that change the layout as they go: Esc puts back what the
    /// drag began with.
    fn undo_if_called_off(&mut self, resp: &Response) {
        if resp.drag_stopped() && !self.dropped(resp) {
            self.out.push(Act::Named("layout.undo".into()));
        }
    }

    pub(crate) fn cmd(&mut self, c: Command) {
        self.out.push(Act::Cmd(c));
    }

    fn open_menu(&mut self, items: Vec<MenuItem>) {
        if let Some(pos) = self.pointer() {
            self.out.push(Act::OpenMenu(Menu::new(self.window, pos, items)));
        }
    }

    fn menus(&self) -> MenuCx<'_> {
        MenuCx { ws: self.ws, cat: self.cat, th: self.th, plan: self.plan, window: self.window }
    }

    // ----- the window -------------------------------------------------------------

    fn draw(&mut self) {
        let plan = self.plan;
        self.fill(plan.rect, self.th.colors.window.0);
        for a in &plan.areas {
            self.area(a);
        }
        for s in &plan.splitters {
            self.splitter(s, false);
        }
        // Corner caps come last so that they win over whatever lies under them.
        for a in &plan.areas {
            self.corners(Leaf::Area(a.area), a.rect, a);
            for i in a.frame.iter().flat_map(|f| &f.iares) {
                self.corners(Leaf::Iare(i.iare), i.rect, a);
            }
        }
        if let Some(f) = self.ws.focus.filter(|f| f.window == self.window) {
            let stroke = |c: Color32| Stroke::new(1.5, c);
            if let Some(r) = plan.leaf_rect(Leaf::Area(f.area)) {
                self.ui.painter().rect_stroke(er(r), 0.0, stroke(self.th.colors.mint.0), StrokeKind::Inside);
            }
            if let Some(r) = f.iare.and_then(|i| plan.leaf_rect(Leaf::Iare(i))) {
                self.ui.painter().rect_stroke(er(r).shrink(2.0), 0.0, stroke(self.th.colors.purple.0), StrokeKind::Inside);
            }
        }
    }

    fn area(&mut self, a: &AreaPlan) {
        self.fill(a.rect, self.th.colors.area.0);
        if self.hit(a.rect, ("area", a.area.0), Sense::click()).clicked() {
            self.cmd(Command::FocusSet { area: a.area, iare: None });
        }
        match (&a.frame, a.launcher) {
            (Some(f), _) => self.frame(a, f),
            (None, Some(tab)) => self.launcher(a, tab),
            _ => {}
        }
        if let Some(b) = &a.bar {
            self.bar(b);
        }
        for p in &a.panels {
            self.panel(p);
        }
        // App icons: the switcher at top left, the eye at top right.
        let initial = self.ws.active_frame(a.area).and_then(|f| self.ws.app_of_frame(f)).and_then(|app| self.cat.app(app)).and_then(|d| d.name.chars().next());
        let resp = self.icon(a.aswi, ("aswi", a.area.0), false, |cx, r, c| {
            cx.ui.painter().rect_stroke(er(r).shrink(1.0), 4.0, Stroke::new(1.5, c), StrokeKind::Inside);
            cx.ui.painter().text(er(r).center(), Align2::CENTER_CENTER, initial.unwrap_or('+'), cx.th.font(), c);
        });
        if self.help(resp, "App switcher: the tabs open here, then every app").clicked() {
            let items = self.menus().app_switcher(a.area);
            self.open_menu(items);
        }
        let resp = self.icon(a.aeye, ("aeye", a.area.0), false, Self::eye);
        if self.help(resp, "Show or hide the app tab bar").clicked() {
            let show = if a.bar.is_some() { Visibility::Hidden } else { Visibility::Shown };
            self.cmd(Command::TabBarSet { leaf: Leaf::Area(a.area), edge: None, show: Some(show), max_rows: None, scroll: None });
        }
    }

    fn frame(&mut self, a: &AreaPlan, f: &FramePlan) {
        for i in &f.iares {
            self.iare(a, i);
        }
        for s in &f.splitters {
            self.splitter(s, true);
        }
    }

    fn iare(&mut self, a: &AreaPlan, i: &IarePlan) {
        let Some(tab) = self.ws.iares.get(&i.iare).and_then(|ia| ia.stack.get(i.tab)) else { return };
        let def = self.ws.iares.get(&i.iare).and_then(|ia| self.ws.app_of_frame(ia.frame)).and_then(|app| self.cat.app(app));
        self.fill(i.rect, self.th.colors.content.0);
        if self.hit(i.rect, ("iare", i.iare.0), Sense::click()).clicked() {
            self.cmd(Command::FocusSet { area: a.area, iare: Some(i.iare) });
        }
        match &tab.kind {
            // The picker: the kinds of internal area this app offers.
            None => {
                let kinds: Vec<(String, String)> = def.map(|d| d.iares.iter().map(|k| (k.id.clone(), k.name.clone())).collect()).unwrap_or_default();
                let picked = self.list(i.content, ("picker", i.iare.0), "Choose what to show here", &kinds);
                if let Some(kind) = picked {
                    self.cmd(Command::ViewOpen { kind, iare: i.iare, tab: Some(i.tab) });
                }
            }
            Some(kind) => {
                let app = def.zip(self.ws.instance_of_iare(i.iare));
                let focused = self.ws.focus.is_some_and(|f| f.window == self.window && f.iare == Some(i.iare));
                let title = def.and_then(|d| d.iare(kind)).map(|k| k.name.as_str()).unwrap_or(kind);
                let hosted = app.and_then(|(d, instance)| {
                    let req = crate::host::ViewReq { instance, app: d, id: i.tab.0, kind, title, section: false, rect: er(i.content), focused, keys: self.keys };
                    self.hosts.view(self.ui, self.th, req)
                });
                if let Some(view) = &hosted {
                    if view.pressed && !focused {
                        self.cmd(Command::FocusSet { area: a.area, iare: Some(i.iare) });
                    }
                }
                // An app without code gets a placeholder.
                if hosted.is_some() {
                    self.iare_chrome(i);
                    return;
                }
                let hue = def.map(|d| d.hue).unwrap_or(0.0);
                self.fill(i.content, self.th.placeholder(hue));
                let app = def.map(|d| d.name.as_str()).unwrap_or("?");
                let view = def.and_then(|d| d.iare(kind)).map(|k| k.name.as_str()).unwrap_or(kind);
                self.text(i.content, &format!("{app}  ·  {view}"), self.th.colors.dim.0, Align2::CENTER_CENTER);
            }
        }
        self.iare_chrome(i);
    }

    /// What the shell draws over the content of an internal area: its tab
    /// bar, its edge panels and its two icons.
    fn iare_chrome(&mut self, i: &IarePlan) {
        if let Some(b) = &i.bar {
            self.bar(b);
        }
        for p in &i.panels {
            self.panel(p);
        }
        if let Some(r) = i.iswi {
            let resp = self.icon(r, ("iswi", i.iare.0), true, |cx, r, c| {
                let q = er(r).shrink(3.0);
                for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                    let cell = egui::Rect::from_min_size(q.min + vec2(dx, dy) * (q.width() / 2.0 + 0.5), vec2(q.width() / 2.0 - 1.0, q.height() / 2.0 - 1.0));
                    cx.ui.painter().rect_filled(cell, 1.0, c);
                }
            });
            if self.help(resp, "Internal switcher: the tabs open here, then what this app can show").clicked() {
                let items = self.menus().internal_switcher(i.iare);
                self.open_menu(items);
            }
        }
        let resp = self.icon(i.ieye, ("ieye", i.iare.0), true, Self::eye);
        if self.help(resp, "Show or hide the internal tab bar").clicked() {
            let show = if i.bar.is_some() { Visibility::Hidden } else { Visibility::Shown };
            self.cmd(Command::TabBarSet { leaf: Leaf::Iare(i.iare), edge: None, show: Some(show), max_rows: None, scroll: None });
        }
    }

    fn launcher(&mut self, a: &AreaPlan, tab: TabId) {
        let apps: Vec<(String, String)> = self.cat.apps.iter().map(|d| (d.id.clone(), d.name.clone())).collect();
        if let Some(app) = self.list(a.body, ("launcher", a.area.0), "Launcher", &apps) {
            self.cmd(Command::AppOpen { app, area: a.area, tab: Some(tab) });
        }
    }

    /// A titled column of buttons, centred in `rect`. Returns the id of the one clicked.
    fn list(&mut self, rect: URect, id: impl std::hash::Hash + std::fmt::Debug, title: &str, items: &[(String, String)]) -> Option<String> {
        let mut picked = None;
        let dim = self.th.colors.dim.0;
        let builder = egui::UiBuilder::new().id_salt((self.window.0, id)).max_rect(er(rect).shrink(8.0));
        self.ui.scope_builder(builder, |ui| {
            ui.set_clip_rect(er(rect));
            ui.vertical_centered(|ui| {
                ui.add_space(((rect.h - 60.0 - items.len() as f32 * 24.0) / 2.0).clamp(0.0, 200.0));
                ui.label(egui::RichText::new(title).color(dim));
                ui.add_space(6.0);
                for (id, name) in items {
                    if ui.add_sized([150.0_f32.min(rect.w - 20.0), 20.0], egui::Button::new(name)).clicked() {
                        picked = Some(id.clone());
                    }
                }
            });
        });
        picked
    }

    // ----- icons -----------------------------------------------------------------

    /// An icon that is faint at rest and bright when the pointer is on it.
    fn icon(&mut self, rect: URect, id: impl std::hash::Hash + std::fmt::Debug, internal: bool, paint: impl Fn(&Self, URect, Color32)) -> Response {
        let resp = self.hit(rect, id, Sense::click());
        let color = if resp.hovered() { self.th.accent(internal) } else { self.th.colors.faint.0 };
        paint(self, rect, color);
        resp
    }

    fn eye(&self, r: URect, c: Color32) {
        let center = er(r).center();
        self.ui.painter().circle_stroke(center, r.w / 2.0 - 1.5, Stroke::new(1.5, c));
        self.ui.painter().circle_filled(center, 2.5, c);
    }

    // ----- tab bars ------------------------------------------------------------------

    fn bar(&mut self, b: &BarPlan) {
        let internal = b.leaf.is_internal();
        let th = self.th;
        if !self.skin.is_some_and(|sk| sk.paint(self.ui, "bar", "rest", er(b.rect), if internal { Some(260.0) } else { None })) {
            self.fill(b.rect, if internal { th.colors.ibar.0 } else { th.colors.bar.0 });
        }
        let bg = self.hit(b.rect, ("bar", b.leaf), Sense::click());
        if bg.secondary_clicked() {
            let items = self.menus().tab_bar(b.leaf);
            self.open_menu(items);
        }
        // The wheel moves a crowded bar one row at a time.
        if bg.contains_pointer() && b.total_rows > b.visible_rows {
            let dy = self.wheel();
            if dy != 0.0 {
                let next = if dy < 0.0 { b.scroll + 1 } else { b.scroll.saturating_sub(1) };
                self.cmd(Command::TabBarSet { leaf: b.leaf, edge: None, show: None, max_rows: None, scroll: Some(next as u16) });
            }
        }
        // A tab that comes to the front in a crowded bar is brought into view.
        let (ids, front): (Vec<TabId>, Option<TabId>) = match b.leaf {
            Leaf::Area(a) => self.ws.areas.get(&a).map(|a| (a.stack.tabs.iter().map(|t| t.id).collect(), a.stack.active_id())),
            Leaf::Iare(i) => self.ws.iares.get(&i).map(|i| (i.stack.tabs.iter().map(|t| t.id).collect(), i.stack.active_id())),
        }
        .unwrap_or_default();
        if let Some(front) = front {
            let came_forward = self.gest.fronts.insert(b.leaf, front) != Some(front);
            if came_forward && !b.tabs.iter().any(|t| t.tab == front) {
                let row = ids.iter().position(|t| *t == front).unwrap_or(0) / b.per_row.max(1);
                let scroll = if row < b.scroll { row } else { (row + 1).saturating_sub(b.visible_rows) };
                self.out.push(Act::Quiet(Command::TabBarSet { leaf: b.leaf, edge: None, show: None, max_rows: None, scroll: Some(scroll as u16) }));
            }
        }
        for t in &b.tabs {
            self.tab(b, t);
        }
        let accent = th.accent(internal);
        let resp = self.icon(b.plus, ("plus", b.leaf), internal, |cx, r, c| {
            let (m, h) = (er(r).center(), r.w / 2.0 - 4.0);
            cx.ui.painter().line_segment([m - vec2(h, 0.0), m + vec2(h, 0.0)], Stroke::new(1.5, c));
            cx.ui.painter().line_segment([m - vec2(0.0, h), m + vec2(0.0, h)], Stroke::new(1.5, c));
        });
        if self.help(resp, "New tab").clicked() {
            self.cmd(match b.leaf {
                Leaf::Area(area) => Command::ATabNew { area },
                Leaf::Iare(iare) => Command::ITabNew { iare },
            });
        }
        // The four-arrow icon: drag it to put the bar on another edge.
        let resp = self.hit(b.mover, ("mover", b.leaf), Sense::drag());
        let color = if resp.hovered() || resp.dragged() { accent } else { th.colors.faint.0 };
        let (m, h) = (er(b.mover).center(), b.mover.w / 2.0 - 2.0);
        for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
            let n = vec2(d.y, d.x);
            self.ui.painter().add(Shape::convex_polygon(vec![m + d * h, m + d * (h - 4.0) + n * 3.0, m + d * (h - 4.0) - n * 3.0], color, Stroke::NONE));
        }
        let resp = self.help(resp, "Drag to move this tab bar to another edge");
        if let (true, Some(p), Some(r)) = (resp.dragged() || resp.drag_stopped(), self.pointer(), self.plan.leaf_rect(b.leaf)) {
            let edge = r.nearest_edge(p.x, p.y);
            self.fill(r.strip(edge, th.metrics.tab_h), accent.gamma_multiply(0.35));
            if self.dropped(&resp) && edge != b.edge {
                self.cmd(Command::TabBarSet { leaf: b.leaf, edge: Some(edge), show: None, max_rows: None, scroll: None });
            }
        }
    }

    fn tab(&mut self, b: &BarPlan, t: &TabRect) {
        let th = self.th;
        let (title, hue, active, pinned, badge) = match b.leaf {
            Leaf::Area(a) => {
                let Some(area) = self.ws.areas.get(&a) else { return };
                let Some(tab) = area.stack.get(t.tab) else { return };
                let (title, hue) = self.ws.atab_label(self.cat, tab);
                (title, hue.unwrap_or(th.tabs.launcher_hue), area.stack.active_id() == Some(t.tab), tab.pinned, tab.badge_hue)
            }
            Leaf::Iare(i) => {
                let Some(ia) = self.ws.iares.get(&i) else { return };
                let Some(tab) = ia.stack.get(t.tab) else { return };
                let hue = self.ws.app_of_frame(ia.frame).and_then(|app| self.cat.app(app)).map(|d| d.hue).unwrap_or(th.tabs.launcher_hue);
                (self.ws.itab_label(self.cat, i, tab), hue, ia.stack.active_id() == Some(t.tab), tab.pinned, tab.badge_hue)
            }
        };
        let resp = self.hit(t.rect, ("tab", t.tab.0), Sense::click_and_drag());
        self.name(&resp, egui::Role::Tab, &title);
        let body = er(t.rect).shrink2(vec2(1.0, 2.0));
        let mut color = th.tab(hue, active);
        if resp.hovered() && !active {
            color = th.hue(hue, th.tabs.hover_value);
        }
        // A tab that is being dragged fades where it was; a selected one is outlined.
        let lifted = self.gest.tab_drag.as_ref().is_some_and(|d| d.tabs.contains(&t.tab));
        let state = if active { "active" } else if resp.hovered() { "hover" } else { "rest" };
        let skinned = !lifted && self.skin.is_some_and(|sk| sk.paint(self.ui, "tab", state, body, Some(hue)));
        if !skinned {
            self.ui.painter().rect_filled(body, th.tabs.rounding, if lifted { color.gamma_multiply(0.35) } else { color });
        }
        if self.gest.selected.contains(&t.tab) {
            self.ui.painter().rect_stroke(body, th.tabs.rounding, Stroke::new(1.5, th.accent(b.leaf.is_internal())), StrokeKind::Inside);
        }
        // The badge: a small square at the left that the user can colour.
        let badge_rect = egui::Rect::from_center_size(pos2(body.left() + 9.0, body.center().y), vec2(6.0, 6.0));
        self.ui.painter().rect_filled(badge_rect, 1.0, badge.map(|h| th.hue(h, 0.95)).unwrap_or(th.colors.faint.0));
        let close = egui::Rect::from_center_size(pos2(body.right() - 10.0, body.center().y), vec2(14.0, 14.0));
        let label = if pinned { format!("• {title}") } else { title.clone() };
        let text_rect = URect::new(body.left() + 10.0, body.top(), (close.left() - body.left() - 12.0).max(0.0), body.height());
        self.text(text_rect, &label, th.colors.text.0, Align2::LEFT_CENTER);
        if resp.hovered() || active {
            let (c, h) = (close.center(), 3.5);
            let stroke = Stroke::new(1.3, th.colors.text.0);
            self.ui.painter().line_segment([c - vec2(h, h), c + vec2(h, h)], stroke);
            self.ui.painter().line_segment([c - vec2(h, -h), c + vec2(h, -h)], stroke);
        }
        let on_close = resp.interact_pointer_pos().is_some_and(|p| close.contains(p));
        if resp.clicked() {
            if on_close {
                self.cmd(Command::TabClose { tab: t.tab });
            } else {
                self.tab_click(t.tab);
            }
        }
        if resp.middle_clicked() {
            self.cmd(Command::TabClose { tab: t.tab });
        }
        if resp.secondary_clicked() {
            let items = self.menus().tab(t.tab);
            self.open_menu(items);
        }
        self.tab_drag(&resp, t.tab, &title, color);
    }

    // ----- edge panels -------------------------------------------------------------------

    /// The wheel over a crowded back scrolls it smoothly; over a crowded reel
    /// it moves one row (or column) at a time.
    fn strips_scroll(&mut self, p: &PanelPlan) {
        let over = |cx: &Self, r: URect| !r.is_empty() && cx.ui.rect_contains_pointer(er(r));
        if p.back_max_scroll > 0.0 && over(self, p.back_rect) {
            let length = if p.edge.is_side() { p.back_rect.h } else { p.back_rect.w };
            let d = self.wheel_points(length);
            if d != 0.0 {
                let next = (p.back_scroll - d).clamp(0.0, p.back_max_scroll);
                self.out.push(Act::Quiet(Command::PanelStrips { owner: p.owner, edge: p.edge, reel_rows: None, reel_scroll: None, back_scroll: Some(next) }));
            }
        }
        if p.reel_total > p.reel_visible && over(self, p.reel_rect) {
            let d = self.wheel();
            if d != 0.0 {
                let next = if d < 0.0 { p.reel_scroll + 1 } else { p.reel_scroll.saturating_sub(1) }.min(p.reel_total - p.reel_visible);
                self.out.push(Act::Quiet(Command::PanelStrips { owner: p.owner, edge: p.edge, reel_rows: None, reel_scroll: Some(next as u16), back_scroll: None }));
            }
        }
    }

    /// The divider between the reel and the rest of the panel. Dragged, it
    /// shows one row (or column) more or less for each row's thickness.
    fn reel_divider(&mut self, p: &PanelPlan, strip_color: Color32) {
        let th = self.th;
        let side = p.edge.is_side();
        let d = p.reel_divider;
        let movable = p.reel_total > 1;
        let hit = if side { URect::new(d.x, d.y - 2.0, d.w, d.h + 4.0) } else { URect::new(d.x - 2.0, d.y, d.w + 4.0, d.h) };
        let mut resp = self.hit(hit, ("reel-divider", p.owner, p.edge), if movable { Sense::drag() } else { Sense::hover() });
        if movable {
            resp = resp.on_hover_cursor(if side { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal });
        }
        let lit = movable && (resp.hovered() || resp.dragged());
        let (c, w) = (er(d).center(), if side { vec2(d.w * 0.5, 0.0) } else { vec2(0.0, d.h * 0.5) });
        if lit {
            self.fill(d, th.accent(matches!(p.owner, PanelOwner::View(_))).gamma_multiply(0.6));
        } else {
            self.ui.painter().line_segment([c - w, c + w], Stroke::new(2.0, strip_color));
        }
        let resp = self.help(resp, "Drag to show more or fewer rows of panel tabs");
        self.name(&resp, egui::Role::Splitter, "Divider of the panel tabs");
        if resp.drag_started() {
            self.out.push(Act::Checkpoint);
        }
        if let (true, Some(pos)) = (resp.dragged(), self.pointer()) {
            let (from, thick, at) = if side { (p.reel_rect.y, th.metrics.tab_h, pos.y) } else { (p.reel_rect.x, th.metrics.strip, pos.x) };
            let rows = ((at - from) / thick).round().clamp(1.0, p.reel_total as f32) as usize;
            if rows != p.reel_visible {
                self.out.push(Act::Quiet(Command::PanelStrips { owner: p.owner, edge: p.edge, reel_rows: Some(rows as u8), reel_scroll: None, back_scroll: None }));
            }
        }
        self.undo_if_called_off(&resp);
    }

    fn panel(&mut self, p: &PanelPlan) {
        let th = self.th;
        let internal = matches!(p.owner, PanelOwner::View(_));
        let accent = th.accent(internal);
        let Some(model) = self.ws.panels(p.owner).and_then(|s| s.get(p.edge)) else { return };
        let side = p.edge.is_side();
        if p.open {
            if !self.skin.is_some_and(|sk| sk.paint(self.ui, "panel", "rest", er(p.rect), if internal { Some(260.0) } else { None })) {
                self.fill(p.rect, if internal { th.colors.ipanel.0 } else { th.colors.panel.0 });
            }
            if self.hit(p.rect, ("panel", p.owner, p.edge), Sense::click()).secondary_clicked() {
                let items = self.menus().panel(p.owner, p.edge, model.mode);
                self.open_menu(items);
            }
            let strip_color = if internal { th.colors.istrip.0 } else { th.colors.strip.0 };
            // Vertical panel tabs are written rotated: the back of a side panel, the reel of a top or bottom one.
            for (strip, tabs, rotated) in [(p.back_rect, &p.back, side), (p.reel_rect, &p.reel, !side)] {
                if tabs.is_empty() {
                    continue;
                }
                self.fill(strip, strip_color);
                // A scrolled back cuts off the tabs at its ends, for the eye and for the pointer.
                let clip = self.ui.clip_rect();
                self.ui.set_clip_rect(clip.intersect(er(strip)));
                for t in tabs {
                    let Some(tab) = model.stack.get(t.tab) else { continue };
                    let active = model.stack.active_id() == Some(t.tab);
                    let resp = self.hit(t.rect, ("ptab", t.tab.0), Sense::click_and_drag());
                    self.name(&resp, egui::Role::Tab, &tab.title);
                    let lifted = self.gest.tab_drag.as_ref().is_some_and(|d| d.tabs.contains(&t.tab));
                    let pstate = if active { "active" } else if resp.hovered() { "hover" } else { "rest" };
                    let hue = if internal { Some(260.0) } else { None };
                    let skinned = !lifted && self.skin.is_some_and(|sk| sk.paint(self.ui, "ptab", pstate, er(t.rect).shrink(1.5), hue));
                    if !skinned && (active || resp.hovered()) {
                        self.ui.painter().rect_filled(er(t.rect).shrink(1.5), 3.0, accent.gamma_multiply(if active { 0.30 } else { 0.15 }));
                    }
                    if self.gest.selected.contains(&t.tab) {
                        self.ui.painter().rect_stroke(er(t.rect).shrink(1.5), 3.0, Stroke::new(1.5, accent), StrokeKind::Inside);
                    }
                    let color = if active && !lifted { th.colors.text.0 } else { th.colors.dim.0 };
                    if rotated {
                        self.text_rotated(t.rect, &tab.title, color);
                    } else {
                        self.text(t.rect, &tab.title, color, Align2::CENTER_CENTER);
                    }
                    if resp.clicked() {
                        self.tab_click(t.tab);
                    }
                    self.tab_drag(&resp, t.tab, &tab.title, strip_color);
                }
                self.ui.set_clip_rect(clip);
            }
            self.strips_scroll(p);
            if !p.reel.is_empty() {
                self.reel_divider(p, strip_color);
            }
            if let Some(tab) = model.stack.active_tab() {
                for s in &p.sections {
                    let Some(sec) = tab.sections.iter().find(|x| x.id == s.section) else { continue };
                    let resp = self.hit(s.header, ("section", s.section.0), Sense::click_and_drag());
                    self.name(&resp, egui::Role::Button, &sec.title);
                    self.fill(s.header, th.colors.section.0.gamma_multiply(if resp.hovered() || resp.dragged() { 1.6 } else { 1.0 }));
                    if s.collapsed && !side {
                        self.text_rotated(s.header, &sec.title, th.colors.text.0);
                    } else {
                        self.fold_mark(s.header, s.collapsed, th.colors.dim.0);
                        let label = URect::new(s.header.x + 12.0, s.header.y, (s.header.w - 12.0).max(0.0), s.header.h);
                        self.text(label, &sec.title, th.colors.text.0, Align2::LEFT_CENTER);
                    }
                    if resp.clicked() {
                        self.cmd(Command::SectionCollapse { section: s.section, collapsed: !s.collapsed });
                    }
                    self.section_drag(&resp, p, s.section, accent);
                    // An app with code draws the section; otherwise faint lines stand in for it.
                    let instance = match p.owner {
                        PanelOwner::Frame(f) => self.ws.instance_of_frame(f),
                        PanelOwner::View(t) => self.ws.view(t).and_then(|(iare, _)| self.ws.instance_of_iare(iare)),
                    };
                    let def = instance.and_then(|i| self.ws.instances.get(&i)).and_then(|i| self.cat.app(&i.app));
                    if let (Some(instance), Some(d), false) = (instance, def, s.collapsed) {
                        let req = crate::host::ViewReq { instance, app: d, id: s.section.0, kind: "section", title: &sec.title, section: true, rect: er(s.body), focused: false, keys: false };
                        if self.hosts.view(self.ui, self.th, req).is_some() {
                            continue;
                        }
                    }
                    let body = er(s.body).shrink(8.0);
                    let mut y = body.top() + 4.0;
                    while y < body.bottom() && body.width() > 20.0 {
                        self.ui.painter().line_segment([pos2(body.left(), y), pos2(body.left() + body.width() * 0.7, y)], Stroke::new(1.0, th.colors.faint.0));
                        y += 14.0;
                    }
                }
            }
        }
        // The handle: click to open or close, drag to size.
        let cursor = if side { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical };
        let resp = self.hit(p.handle_hit, ("handle", p.owner, p.edge), Sense::click_and_drag()).on_hover_cursor(cursor);
        let lit = resp.hovered() || resp.dragged();
        let hue = if internal { Some(260.0) } else { None };
        if !self.skin.is_some_and(|sk| sk.paint(self.ui, "handle", if lit { "hover" } else { "rest" }, er(p.handle), hue)) {
            self.ui.painter().rect_filled(er(p.handle), 3.0, accent.gamma_multiply(if lit { 1.0 } else { 0.55 }));
        }
        let resp = self.help(resp, "Panel handle: click to open or close, drag to size");
        if resp.clicked() {
            self.cmd(Command::PanelToggle { owner: p.owner, edge: p.edge });
        }
        if resp.drag_started() {
            self.out.push(Act::Checkpoint);
        }
        if let (true, Some(pos)) = (resp.dragged(), self.pointer()) {
            let size = match p.edge {
                Edge::Left => pos.x - p.rect.x,
                Edge::Right => p.rect.right() - pos.x,
                Edge::Top => pos.y - p.rect.y,
                Edge::Bottom => p.rect.bottom() - pos.y,
            };
            let open = size >= 40.0;
            self.out.push(Act::Quiet(Command::PanelConfig { owner: p.owner, edge: p.edge, open: Some(open), size: open.then_some(size), mode: None, collapsible: None }));
        }
        self.undo_if_called_off(&resp);
    }

    /// A section header dragged along its panel: the section is put back
    /// in before the first section whose middle lies past the pointer.
    fn section_drag(&mut self, resp: &Response, p: &PanelPlan, section: SectionId, accent: Color32) {
        if !(resp.dragged() || resp.drag_stopped()) {
            return;
        }
        let Some(pos) = self.pointer() else { return };
        let side = p.edge.is_side();
        // Where a section begins and ends along the panel.
        let span = |s: &SectionPlan| if side { (s.header.y, s.header.bottom().max(s.body.bottom())) } else { (s.header.x, s.header.right()) };
        let others: Vec<&SectionPlan> = p.sections.iter().filter(|s| s.section != section).collect();
        let along = if side { pos.y } else { pos.x };
        let index = others.iter().filter(|s| (span(s).0 + span(s).1) / 2.0 < along).count();
        let at = match (others.get(index), others.last()) {
            (Some(next), _) => span(next).0,
            (None, Some(last)) => span(last).1,
            (None, None) => return,
        };
        let b = er(p.body);
        let line = if side { [pos2(b.left(), at), pos2(b.right(), at)] } else { [pos2(at, b.top()), pos2(at, b.bottom())] };
        let painter = self.ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique(("section-drag", self.window.0))));
        painter.line_segment(line, Stroke::new(3.0, accent));
        self.ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if self.dropped(resp) {
            self.cmd(Command::SectionMove { section, index });
        }
    }

    // ----- borders between areas ---------------------------------------------------------

    fn splitter(&mut self, s: &SplitterPlan, internal: bool) {
        let vertical = s.axis == Axis::Vertical;
        let grow = 2.0;
        let hit = if vertical { URect::new(s.rect.x - grow, s.rect.y, s.rect.w + 2.0 * grow, s.rect.h) } else { URect::new(s.rect.x, s.rect.y - grow, s.rect.w, s.rect.h + 2.0 * grow) };
        let cursor = if vertical { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical };
        let resp = self.hit(hit, ("split", s.owner, &s.path, s.index), Sense::click_and_drag()).on_hover_cursor(cursor);
        self.name(&resp, egui::Role::Splitter, if internal { "Border between internal areas" } else { "Border between areas" });
        if internal {
            self.fill(s.rect, self.th.colors.igap.0);
        }
        if resp.hovered() || resp.dragged() {
            self.fill(s.rect, self.th.accent(internal).gamma_multiply(0.6));
        }
        if resp.drag_started() {
            self.out.push(Act::Checkpoint);
        }
        if resp.dragged() && s.extent > 0.0 {
            let d = resp.drag_delta();
            let px = if vertical { d.x } else { d.y };
            if px != 0.0 {
                self.out.push(Act::Quiet(Command::TileResize { owner: s.owner, path: s.path.clone(), index: s.index, delta: px / s.extent }));
            }
        }
        self.undo_if_called_off(&resp);
        if resp.secondary_clicked() {
            let items = self.menus().edge(s, internal);
            self.open_menu(items);
        }
    }

    // ----- corners: split and join -----------------------------------------------------------

    /// The four corner caps of an area. A plain drag acts on the app area,
    /// a drag with Ctrl on the internal area.
    fn corners(&mut self, leaf: Leaf, rect: URect, a: &AreaPlan) {
        let size = self.th.metrics.corner;
        for (n, corner) in Corner::ALL.into_iter().enumerate() {
            let resp = self.hit(corner.rect_in(&rect, size), ("corner", leaf, n), Sense::click_and_drag());
            if resp.drag_started() {
                self.gest.drag_internal = self.ctrl && leaf.is_internal();
                self.gest.zone = None;
            }
            let busy = resp.dragged() || resp.drag_stopped();
            let internal = if busy { self.gest.drag_internal } else { self.ctrl && leaf.is_internal() };
            let target = if internal { leaf } else { Leaf::Area(a.area) };
            if resp.hovered() || busy {
                let c = er(corner.rect_in(&rect, size));
                let (x, y) = (if corner.is_left() { c.left() } else { c.right() }, if corner.is_top() { c.top() } else { c.bottom() });
                let (dx, dy) = (if corner.is_left() { size } else { -size }, if corner.is_top() { size } else { -size });
                let tri = vec![pos2(x, y), pos2(x + dx, y), pos2(x, y + dy)];
                self.ui.painter().add(Shape::convex_polygon(tri, self.th.accent(internal), Stroke::NONE));
            }
            if busy {
                self.corner_drag(&resp, target, corner);
            }
            let resp = self.help(resp, "Corner: drag inward to split, outward to join. With Ctrl it acts on the internal area");
            if resp.secondary_clicked() {
                let items = self.menus().corner(target);
                self.open_menu(items);
            }
        }
    }

    fn corner_drag(&mut self, resp: &Response, target: Leaf, corner: Corner) {
        let (Some(p), Some(r)) = (self.pointer(), self.plan.leaf_rect(target)) else { return };
        let accent = self.th.accent(target.is_internal());
        let painter = self.ui.painter().clone();
        if r.contains(p.x, p.y) {
            // Inside: a split. The zone under the pointer (the nearest edge)
            // decides the direction; it changes only once the pointer is
            // clearly inside another zone.
            let nearest = r.nearest_edge(p.x, p.y);
            let zone = match self.gest.zone {
                Some((l, z)) if l == target && z != nearest && r.distance_to(nearest, p.x, p.y) + 12.0 > r.distance_to(z, p.x, p.y) => z,
                _ => nearest,
            };
            self.gest.zone = Some((target, zone));
            let d = r.w.min(r.h) / 2.0;
            let (tl, tr, bl, br) = (pos2(r.x, r.y), pos2(r.right(), r.y), pos2(r.x, r.bottom()), pos2(r.right(), r.bottom()));
            let poly = match zone {
                Edge::Top => vec![tl, tr, tr + vec2(-d, d), tl + vec2(d, d)],
                Edge::Bottom => vec![bl, br, br + vec2(-d, -d), bl + vec2(d, -d)],
                Edge::Left => vec![tl, bl, bl + vec2(d, -d), tl + vec2(d, d)],
                Edge::Right => vec![tr, br, br + vec2(-d, -d), tr + vec2(-d, d)],
            };
            painter.add(Shape::convex_polygon(poly, accent.gamma_multiply(0.12), Stroke::NONE));
            // Near the top or bottom edge the cut is vertical (left and right);
            // near the left or right edge it is horizontal (top and bottom).
            // The new part is the one that holds the corner the drag began in.
            let (axis, frac, new_first, line) = if zone.is_side() {
                let f = if corner.is_top() { (p.y - r.y) / r.h } else { (r.bottom() - p.y) / r.h };
                (Axis::Horizontal, f, corner.is_top(), [pos2(r.x, p.y), pos2(r.right(), p.y)])
            } else {
                let f = if corner.is_left() { (p.x - r.x) / r.w } else { (r.right() - p.x) / r.w };
                (Axis::Vertical, f, corner.is_left(), [pos2(p.x, r.y), pos2(p.x, r.bottom())])
            };
            let far_enough = resp.interact_pointer_pos().is_some() && (p - corner_pos(&r, corner)).length() > 24.0;
            if far_enough {
                painter.line_segment(line, Stroke::new(2.0, accent));
                if self.dropped(resp) {
                    self.cmd(Command::TileSplit { leaf: target, axis, frac, new_first });
                }
            }
        } else {
            // Outside: a join. The neighbour under the pointer is absorbed.
            let other = match target {
                Leaf::Area(_) => self.plan.area_at(p.x, p.y).map(|a| Leaf::Area(a.area)),
                Leaf::Iare(_) => self.plan.iare_at(p.x, p.y).map(|i| Leaf::Iare(i.iare)),
            };
            let Some(other) = other.filter(|o| self.adjacent(target, *o)) else { return };
            if let Some(or) = self.plan.leaf_rect(other) {
                painter.rect_filled(er(or), 0.0, self.th.colors.veil.0);
                painter.rect_stroke(er(or), 0.0, Stroke::new(2.0, accent), StrokeKind::Inside);
            }
            if self.dropped(resp) {
                self.cmd(Command::TileJoin { keep: target, absorb: other });
            }
        }
    }

    /// Do two leaves share a whole edge?
    fn adjacent(&self, a: Leaf, b: Leaf) -> bool {
        match (a, b) {
            (Leaf::Area(x), Leaf::Area(y)) => self.ws.window(self.window).is_some_and(|w| w.tiling.adjacent(x.0, y.0)),
            (Leaf::Iare(x), Leaf::Iare(y)) => self.ws.iares.get(&x).and_then(|i| self.ws.frames.get(&i.frame)).is_some_and(|f| f.tiling.adjacent(x.0, y.0)),
            _ => false,
        }
    }
}

fn corner_pos(r: &URect, corner: Corner) -> Pos2 {
    pos2(if corner.is_left() { r.x } else { r.right() }, if corner.is_top() { r.y } else { r.bottom() })
}
