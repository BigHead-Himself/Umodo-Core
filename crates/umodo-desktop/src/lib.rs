//! The windows of the shell as windows of the system: winit makes them, wgpu draws them.

#[cfg(windows)]
mod sys;

use egui::{Context, ViewportId, vec2};
use egui_wgpu::{RendererOptions, WgpuConfiguration, WgpuSetup, winit::Painter};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use umodo_sdk::Win;
use umodo_shell::{Ask, Shell};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{CursorIcon, Fullscreen, Icon, ResizeDirection, WindowId, WindowLevel};

/// What other threads tell the one that the windows are on.
pub enum Tell {
    /// An app has something new.
    Bell,
    /// A window is to be drawn, after a while.
    Paint(ViewportId, Duration),
    /// Something that only the thread of the windows can do.
    Do(Box<dyn FnOnce(&mut Shell) + Send>),
    Quit,
}

/// Tells the thread of the windows things, from any other.
#[derive(Clone)]
pub struct Teller(EventLoopProxy<Tell>);

impl Teller {
    pub fn ring(&self) {
        let _ = self.0.send_event(Tell::Bell);
    }
    pub fn with(&self, f: impl FnOnce(&mut Shell) + Send + 'static) {
        let _ = self.0.send_event(Tell::Do(Box::new(f)));
    }
    pub fn quit(&self) {
        let _ = self.0.send_event(Tell::Quit);
    }
}

/// How the windows are run.
#[derive(Default)]
pub struct Options {
    /// Goes on when the last window is closed: hotkeys and triggers still work.
    pub stays: Option<Box<dyn Fn() -> bool>>,
    /// The icon of the windows, as RGBA with its width.
    pub icon: Option<(Vec<u8>, u32)>,
    /// Windows are beside the screens, and don't take the keyboard: for tries on a desktop that is in use.
    pub shy: bool,
    /// Gets what is open a little while after it has changed, and at the end.
    pub saved: Option<Box<dyn FnMut(&Shell)>>,
}

struct One {
    window: Arc<winit::window::Window>,
    state: egui_winit::State,
    viewport: ViewportId,
    /// When it is to be drawn next.
    next: Option<Instant>,
    /// It has been drawn, so it can be seen.
    shown: bool,
    /// The edge under the mouse, by which the window can be sized.
    edge: Option<ResizeDirection>,
    /// Its cursor is still the one for an edge.
    arrows: bool,
    hidden: bool,
    /// The window that it belongs to.
    owner: Option<Win>,
    /// It stays above the windows of all programs.
    top: bool,
    /// Recordings of the screen show it.
    recorded: bool,
}

struct Desktop {
    shell: Shell,
    ctx: Context,
    painter: Painter,
    windows: HashMap<Win, One>,
    options: Options,
    started: Instant,
    /// How long the first window took.
    pub first: Option<Duration>,
    /// When what is open was last given to `saved`.
    kept: Instant,
}

/// Runs the windows of a shell until the last one is closed, or for good. `make` gets what rings when an app has something new.
pub fn run(options: Options, make: impl FnOnce(Teller) -> Shell) -> Result<(), String> {
    let started = Instant::now();
    let mut events = EventLoop::<Tell>::with_user_event();
    #[cfg(windows)]
    {
        use winit::platform::windows::EventLoopBuilderExtWindows;
        events.with_dpi_aware(true).with_msg_hook(sys::heard);
    }
    let events = events.build().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    sys::no_raw_keys();
    let teller = Teller(events.create_proxy());
    let shell = make(teller.clone());
    let ctx = Context::default();
    ctx.options_mut(|o| {
        // The keys for this are the shell's own.
        o.zoom_with_keyboard = false;
        o.max_passes = std::num::NonZeroUsize::new(3).unwrap();
    });
    let paint = teller.clone();
    ctx.set_request_repaint_callback(move |info| {
        let _ = paint.0.send_event(Tell::Paint(info.viewport_id, info.delay));
    });
    let mut config = WgpuConfiguration::default();
    config.surface.desired_maximum_frame_latency = Some(1);
    if let WgpuSetup::CreateNew(new) = &mut config.wgpu_setup {
        // What the system has itself comes first: it starts quickest, and works beside everything else.
        #[cfg(windows)]
        if std::env::var_os("WGPU_BACKEND").is_none() {
            new.instance_descriptor.backends = egui_wgpu::wgpu::Backends::DX12;
        }
        new.power_preference = egui_wgpu::wgpu::PowerPreference::LowPower;
    }
    let painter = pollster::block_on(Painter::new(ctx.clone(), config, false, RendererOptions::default()));
    let mut desktop = Desktop { shell, ctx, painter, windows: HashMap::new(), options, started, first: None, kept: Instant::now() };
    events.run_app(&mut desktop).map_err(|e| e.to_string())
}

/// Brings a window to the front and gives it the keyboard.
fn front(w: &winit::window::Window) {
    #[cfg(windows)]
    sys::front(w);
    #[cfg(not(windows))]
    w.focus_window();
}

/// How near to its border the mouse sizes a window, in points.
const BORDER: f64 = 5.0;

impl Desktop {
    /// Gives the windows the order that the shell has them in: which belongs to which, and which stay above all others. And
    /// what recordings show of them.
    fn arrange(&mut self) {
        let of = |s: &Shell, w: Win| (s.belongs_to(w), s.on_top(w), s.recorded(w));
        let now: HashMap<Win, _> = self.windows.keys().map(|w| (*w, of(&self.shell, *w))).collect();
        // A window that is closed would take those with it that belong to it. So nothing belongs to it any more by then.
        #[cfg(windows)]
        for clear in [true, false] {
            for (w, o) in &self.windows {
                if now[w].0 != o.owner {
                    sys::own(&o.window, now[w].0.filter(|_| !clear).and_then(|w| self.windows.get(&w)).map(|o| &*o.window));
                }
            }
        }
        let other = self.windows.iter().any(|(w, o)| now[w].0 != o.owner || now[w].1 != o.top);
        for (w, o) in &mut self.windows {
            let (owner, top, recorded) = now[w];
            if self.shell.window(*w).is_none() {
                // It is about to go, as it is.
                o.owner = owner;
                continue;
            }
            if top != o.top {
                o.window.set_window_level(if top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
            }
            if recorded != o.recorded {
                o.window.set_content_protected(!recorded);
            }
            (o.owner, o.top, o.recorded) = (owner, top, recorded);
        }
        #[cfg(windows)]
        {
            if other {
                // The system moves windows that belong together at once, whatever was wanted for each.
                for on in [false, true] {
                    self.windows.values().filter(|o| o.top == on).for_each(|o| sys::top(&o.window, on));
                }
                // As they were opened, so that each comes after the one that it belongs to.
                for w in &self.shell.windows {
                    if let Some(o) = self.windows.get(&w.id) && let Some(under) = o.owner.and_then(|w| self.windows.get(&w)) {
                        sys::above(&o.window, &under.window);
                    }
                }
            }
            for app in self.shell.in_recordings.keys() {
                sys::mind(app, self.shell.popups_of(app).iter().filter_map(|w| self.windows.get(w)).filter_map(|o| Some((sys::handle(&o.window)?, o.recorded))).collect());
            }
        }
        #[cfg(not(windows))]
        let _ = other;
    }

    /// Makes the windows that the shell has and the system hasn't, and the other way around.
    fn sync(&mut self, events: &ActiveEventLoop) {
        let ids: Vec<Win> = self.shell.windows.iter().map(|w| w.id).collect();
        self.arrange();
        let gone: Vec<Win> = self.windows.keys().filter(|w| !ids.contains(w)).copied().collect();
        if !gone.is_empty() {
            gone.iter().for_each(|w| {
                self.windows.remove(w);
            });
            let left = self.windows.values().map(|o| o.viewport).collect();
            self.painter.gc_viewports(&left);
        }
        for id in ids {
            if !self.windows.contains_key(&id) {
                match self.open(events, id) {
                    // A window that can't be seen isn't asked to draw, and it is only to be seen once it is drawn.
                    Ok(()) => {
                        self.arrange();
                        self.paint(events, id)
                    }
                    Err(e) => {
                        eprintln!("A window can't be made: {e}");
                        self.shell.close_window(id);
                    }
                }
            }
        }
    }

    fn open(&mut self, events: &ActiveEventLoop, id: Win) -> Result<(), String> {
        let popup = self.shell.window(id).is_some_and(|w| w.popup);
        let fly = self.shell.beside_mouse.remove(&id);
        let mut all: Vec<egui::Rect> = events.available_monitors().map(|m| egui::Rect::from_min_size(egui::pos2(m.position().x as f32, m.position().y as f32), vec2(m.size().width as f32, m.size().height as f32))).filter(|r| r.width() > 0.0).collect();
        all.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        if let Some((n, at, size)) = self.shell.wants.remove(&id)
            && let Some(m) = all.get(n).or(all.first())
        {
            let s = size.map_or(vec2(m.width() * 0.62, m.height() * 0.7), |s| vec2(m.width() * s[0] as f32, m.height() * s[1] as f32));
            let at = at.map_or(m.center() - s / 2.0, |a| m.min + vec2(m.width() * a[0] as f32, m.height() * a[1] as f32));
            let r = egui::Rect::from_min_size(at, s);
            // A window whose monitor is gone would be nowhere.
            if all.iter().any(|m| m.intersect(r).width() > 80.0 && m.intersect(r).height() > 40.0) {
                self.shell.places.insert(id, r);
            }
        }
        self.shell.monitors = all;
        let place = self.shell.places.get(&id).copied();
        let size = place.map(|p| p.size()).or(self.shell.sizes.get(&id).copied()).unwrap_or(if popup { vec2(560.0, 440.0) } else { vec2(1180.0, 760.0) });
        let title = self.shell.window(id).map(|w| self.shell.says(w).1).unwrap_or_default();
        let (owner, top, recorded) = (self.shell.belongs_to(id), self.shell.on_top(id), self.shell.recorded(id));
        let level = if top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal };
        let mut a = winit::window::Window::default_attributes().with_window_level(level).with_content_protected(!recorded).with_title(title).with_decorations(false).with_visible(cfg!(target_os = "linux")).with_inner_size(LogicalSize::new(size.x, size.y)).with_min_inner_size(LogicalSize::new(220.0, 120.0));
        if let Some((rgba, w)) = &self.options.icon {
            a.window_icon = Icon::from_rgba(rgba.clone(), *w, rgba.len() as u32 / 4 / w).ok();
        }
        if let Some(p) = place {
            a = a.with_position(PhysicalPosition::new(p.min.x, p.min.y)).with_inner_size(PhysicalSize::new(p.width(), p.height()));
        } else if let Some((m, s, k)) = self.shell.desk.mouse().filter(|_| fly) {
            // Beside the mouse, on whichever side there is room.
            let (w, h, gap) = ((size.x * k) as i32, (size.y * k) as i32, (12.0 * k) as i32);
            let beside = |m: i32, len: i32, lo: i32, hi: i32| if m + gap + len <= hi { m + gap } else { (m - gap - len).max(lo) };
            a = a.with_position(PhysicalPosition::new(beside(m.0, w, s[0], s[2]), beside(m.1, h, s[1], s[3]).min(s[3] - h).max(s[1])));
        } else if popup {
            // Over the middle of the window that it comes from.
            if let Some(r) = owner.and_then(|o| self.windows.get(&o)).or(self.windows.values().next()).and_then(|o| Some((o.window.outer_position().ok()?, o.window.outer_size(), o.window.scale_factor()))) {
                let (w, h) = (size.x as f64 * r.2, size.y as f64 * r.2);
                let (x, y) = (r.0.x as f64 + (r.1.width as f64 - w) / 2.0, r.0.y as f64 + (r.1.height as f64 - h) / 2.0);
                // All of it can be seen, also if that window is at the edge of its monitor.
                let mid = egui::pos2(r.0.x as f32 + r.1.width as f32 / 2.0, r.0.y as f32 + r.1.height as f32 / 2.0);
                let mouse = self.shell.desk.mouse().map(|(_, s, _)| egui::Rect::from_min_max(egui::pos2(s[0] as f32, s[1] as f32), egui::pos2(s[2] as f32, s[3] as f32)));
                let on = mouse.into_iter().chain(self.shell.monitors.iter().copied()).find(|m| m.contains(mid));
                let within = |v: f64, long: f64, from: f32, to: f32| v.min(to as f64 - long).max(from as f64);
                let (x, y) = on.map_or((x, y), |m| (within(x, w, m.min.x, m.max.x), within(y, h, m.min.y, m.max.y)));
                a = a.with_position(PhysicalPosition::new(x, y));
            }
        }
        if self.options.shy {
            // Beside all screens, where nobody is disturbed.
            a = a.with_active(false).with_position(PhysicalPosition::new(-6000, 100));
        }
        #[cfg(windows)]
        {
            use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
            a = a.with_undecorated_shadow(true).with_corner_preference(CornerPreference::Round).with_class_name("Umodo");
            // It stays above the window that it belongs to.
            if let Some(h) = owner.and_then(|w| self.windows.get(&w)).and_then(|o| sys::handle(&o.window)) {
                a = a.with_owner_window(h);
            }
        }
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            a = a.with_name("umodo", "umodo");
        }
        let window = Arc::new(events.create_window(a).map_err(|e| e.to_string())?);
        let viewport = ViewportId(egui::Id::unique(("window", id)));
        pollster::block_on(self.painter.set_window(viewport, Some(window.clone()))).map_err(|e| e.to_string())?;
        let mut state = egui_winit::State::new(self.ctx.clone(), viewport, &window, Some(window.scale_factor() as f32), window.theme(), self.painter.max_texture_side());
        state.egui_input_mut().focused = false;
        if self.shell.window(id).is_some_and(|w| w.maximized) {
            window.set_maximized(true);
        }
        window.request_redraw();
        self.windows.insert(id, One { window, state, viewport, next: Some(Instant::now()), shown: false, edge: None, arrows: false, hidden: false, owner, top, recorded });
        Ok(())
    }

    fn paint(&mut self, events: &ActiveEventLoop, id: Win) {
        let Some(one) = self.windows.get_mut(&id) else { return };
        one.next = None;
        let size = one.window.inner_size();
        if size.width == 0 || size.height == 0 || one.hidden {
            return;
        }
        let raw = one.state.take_egui_input(&one.window);
        self.shell.before(&self.ctx);
        let shell = &mut self.shell;
        let out = self.ctx.run_ui(raw, |ui| shell.show(ui, id));
        one.state.handle_platform_output_with_event_loop(&one.window, events, out.platform_output);
        if let Some(e) = one.edge {
            one.window.set_cursor(CursorIcon::from(e));
        }
        let shapes = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let mut textures = out.textures_delta;
        self.painter.paint_and_update_textures(one.viewport, out.pixels_per_point, [0.05, 0.06, 0.08, 1.0], &shapes, &mut textures, vec![], &one.window);
        textures.clear();
        if !one.shown {
            one.shown = true;
            one.window.set_visible(true);
            if !self.options.shy {
                front(&one.window);
            }
            if self.first.is_none() {
                self.first = Some(self.started.elapsed());
                self.shell.first = self.first;
            }
        }
        if let Some(w) = self.shell.window(id) {
            let title = self.shell.says(w).1;
            if one.window.title() != title {
                one.window.set_title(&title);
            }
        }
        if let Some(v) = out.viewport_output.get(&one.viewport) {
            if v.repaint_delay < Duration::from_secs(3600) {
                let at = Instant::now() + v.repaint_delay;
                one.next = Some(one.next.map_or(at, |n| n.min(at)));
            }
        }
        self.asked(events);
    }

    fn asked(&mut self, events: &ActiveEventLoop) {
        for a in std::mem::take(&mut self.shell.asks) {
            let window = |w: &Win| self.windows.get(w).map(|o| o.window.clone());
            match a {
                Ask::Minimize(w) => {
                    if let Some(o) = window(&w) {
                        o.set_minimized(true);
                    }
                }
                Ask::Maximize(w) => {
                    if let Some(o) = window(&w) {
                        o.set_maximized(!o.is_maximized());
                    }
                }
                Ask::Drag(w) => {
                    if let Some(o) = self.windows.get_mut(&w) {
                        let _ = o.window.drag_window();
                        // The system takes the mouse from now on, also its button going up.
                        let at = o.state.egui_input().events.iter().rev().find_map(|e| if let egui::Event::PointerMoved(p) = e { Some(*p) } else { None });
                        o.state.egui_input_mut().events.push(egui::Event::PointerButton { pos: at.unwrap_or_default(), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
                    }
                }
                Ask::Full(w) => {
                    if let Some(o) = window(&w) {
                        o.set_fullscreen(if o.fullscreen().is_some() { None } else { Some(Fullscreen::Borderless(None)) });
                    }
                }
                Ask::Front(w) => {
                    if let Some(o) = window(&w) {
                        o.set_minimized(false);
                        front(&o);
                    }
                }
                Ask::Quit if !self.options.stays.as_ref().is_some_and(|f| f()) => events.exit(),
                Ask::Quit => (),
                Ask::End => events.exit(),
            }
        }
        self.sync(events);
        if self.windows.is_empty() && !self.options.stays.as_ref().is_some_and(|f| f()) {
            events.exit();
        }
    }

    /// Gives what is open to whoever keeps it.
    fn keep(&mut self) {
        self.kept = Instant::now();
        self.shell.changed = false;
        if let Some(f) = &mut self.options.saved {
            f(&self.shell);
        }
    }

    /// The border of the window under the mouse.
    fn border(one: &One, at: PhysicalPosition<f64>) -> Option<ResizeDirection> {
        if one.window.is_maximized() || one.window.fullscreen().is_some() {
            return None;
        }
        let size = one.window.inner_size();
        let b = BORDER * one.window.scale_factor();
        let (w, h) = (size.width as f64, size.height as f64);
        // Corners reach further, so that they are easy to hit.
        let near = |v: f64, end: f64, by: f64| if v < by { -1 } else if v > end - by { 1 } else { 0 };
        let (x, y) = (near(at.x, w, b), near(at.y, h, b));
        let (x, y) = (if y != 0 { near(at.x, w, 3.0 * b) } else { x }, if x != 0 { near(at.y, h, 3.0 * b) } else { y });
        Some(match (x, y) {
            (-1, -1) => ResizeDirection::NorthWest,
            (1, -1) => ResizeDirection::NorthEast,
            (-1, 1) => ResizeDirection::SouthWest,
            (1, 1) => ResizeDirection::SouthEast,
            (-1, 0) => ResizeDirection::West,
            (1, 0) => ResizeDirection::East,
            (0, -1) => ResizeDirection::North,
            (0, 1) => ResizeDirection::South,
            _ => return None,
        })
    }
}

impl ApplicationHandler<Tell> for Desktop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.sync(events);
    }

    fn user_event(&mut self, events: &ActiveEventLoop, t: Tell) {
        match t {
            Tell::Bell => {
                // Mostly a frame has waited for what was said, and has it already.
                self.shell.before(&self.ctx);
                if std::mem::take(&mut self.shell.apps.news) {
                    // Only what there is to see of it is drawn.
                    self.windows.values_mut().for_each(|o| o.next = Some(Instant::now()));
                }
                self.asked(events);
            }
            Tell::Paint(v, after) => {
                if let Some(o) = self.windows.values_mut().find(|o| o.viewport == v) {
                    if after < Duration::from_secs(3600) {
                        let at = Instant::now() + after;
                        o.next = Some(o.next.map_or(at, |n| n.min(at)));
                    }
                }
            }
            Tell::Do(f) => {
                f(&mut self.shell);
                self.asked(events);
                self.windows.values_mut().for_each(|o| o.next = Some(Instant::now()));
            }
            Tell::Quit => events.exit(),
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, w: WindowId, e: WindowEvent) {
        let Some(id) = self.windows.iter().find(|(_, o)| o.window.id() == w).map(|x| *x.0) else { return };
        if matches!(e, WindowEvent::RedrawRequested) {
            return self.paint(events, id);
        }
        let one = self.windows.get_mut(&id).unwrap();
        match &e {
            WindowEvent::CloseRequested => {
                self.shell.close_window(id);
                return self.asked(events);
            }
            WindowEvent::Resized(size) => {
                if let (Some(w), Some(h)) = (size.width.try_into().ok(), size.height.try_into().ok()) {
                    self.painter.on_window_resized(one.viewport, w, h);
                }
                let max = one.window.is_maximized();
                if let Some(w) = self.shell.window_mut(id) {
                    w.maximized = max;
                }
            }
            WindowEvent::Occluded(o) => one.hidden = *o,
            // The real mouse never is where these windows are, so the system says after each move that it has left. What a try
            // says about the mouse has to hold until it says something else, or nothing could be dragged.
            WindowEvent::CursorLeft { .. } if self.options.shy => return,
            // The mouse leaves over the border. If the window went on having it there, it would set the cursor for the border
            // whenever it is drawn, wherever the mouse is by then. Nor does it set another one now: the cursor belongs to
            // what the mouse has come to.
            WindowEvent::CursorLeft { .. } => one.edge = None,
            WindowEvent::CursorMoved { position, .. } => {
                let edge = Desktop::border(one, *position);
                if edge != one.edge || one.arrows != edge.is_some() {
                    (one.edge, one.arrows) = (edge, edge.is_some());
                    one.window.set_cursor(edge.map_or(CursorIcon::Default, CursorIcon::from));
                }
                if edge.is_some() {
                    // The shell has nothing to do with it there.
                    one.state.egui_input_mut().events.push(egui::Event::PointerGone);
                    one.window.request_redraw();
                    return;
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if one.edge.is_some() => {
                let _ = one.window.drag_resize_window(one.edge.unwrap());
                return;
            }
            _ => (),
        }
        if matches!(e, WindowEvent::Resized(_) | WindowEvent::Moved(_)) && !one.window.is_maximized() && one.window.is_minimized() != Some(true) {
            if let Ok(p) = one.window.outer_position() {
                let s = one.window.inner_size();
                if s.width > 0 {
                    self.shell.changed = true;
                    self.shell.places.insert(id, egui::Rect::from_min_size(egui::pos2(p.x as f32, p.y as f32), vec2(s.width as f32, s.height as f32)));
                }
            }
        }
        let r = one.state.on_window_event(&one.window, &e);
        if r.repaint {
            one.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        for o in self.windows.values_mut() {
            let Some(at) = o.next else { continue };
            if at <= now {
                // Drawn when the system is ready for it.
                o.next = None;
                o.window.request_redraw();
            } else {
                next = Some(next.map_or(at, |n| n.min(at)));
            }
        }
        if self.shell.changed && self.options.saved.is_some() {
            let at = self.kept + Duration::from_secs(2);
            if at <= now {
                self.keep();
            } else {
                next = Some(next.map_or(at, |n| n.min(at)));
            }
        }
        events.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.keep();
        self.painter.destroy();
        // On Wayland, their clipboard needs the connection that the loop of events is about to close.
        self.windows.clear();
    }
}
