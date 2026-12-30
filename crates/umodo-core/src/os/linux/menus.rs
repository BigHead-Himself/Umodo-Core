//! The menus' pictures: windows on the layer shell (KDE Plasma, Hyprland, Sway, niri, COSMIC), above every other window and
//! never given the keyboard. On GNOME, which has no such windows, the extension shows them. Also what the desktop tells every
//! program: its screens, and the keymap.

use super::{BELL, HERE, Kind, gnome, here, poll};
use crate::core::Core;
use crate::menus::Ask;
use crate::menus::front::{Front, Happened, Overlay, Stand};
use egui::{ColorImage, PointerButton};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, FrameCallbackData};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keymap, Keysym, Modifiers, RawModifiers};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use std::cell::RefCell;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, EventQueue, QueueHandle};

/// The mouse is over a menu, so a click isn't one beside it.
pub static INSIDE: AtomicBool = AtomicBool::new(false);

struct Wayland {
    queue: EventQueue<State>,
    state: State,
}

struct State {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor: CompositorState,
    layers: Option<LayerShell>,
    shm: Shm,
    pool: SlotPool,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    keymap: Option<String>,
    /// It is another one than before.
    fresh: bool,
    shown: Vec<Shown>,
    happened: Vec<(isize, Happened)>,
}

struct Shown {
    id: isize,
    window: LayerSurface,
    at: (i32, i32),
    size: (i32, i32),
    scale: i32,
    configured: bool,
    /// The desktop has answered for the first time: before that, it takes no picture.
    ready: bool,
    painted: bool,
}

impl Wayland {
    fn connect() -> Result<Wayland, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland session: {e}"))?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let shm = Shm::bind(&globals, &qh).map_err(|e| e.to_string())?;
        let mut state = State {
            registry_state: RegistryState::new(&globals),
            seat_state: SeatState::new(&globals, &qh),
            output_state: OutputState::new(&globals, &qh),
            compositor: CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?,
            layers: LayerShell::bind(&globals, &qh).ok(),
            pool: SlotPool::new(1 << 20, &shm).map_err(|e| e.to_string())?,
            shm,
            keyboard: None,
            pointer: None,
            keymap: None,
            fresh: false,
            shown: vec![],
            happened: vec![],
        };
        // The first answers name the seat and the screens, the second round their keymap.
        for _ in 0..2 {
            queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        }
        let mut w = Wayland { queue, state };
        w.until(|s| s.keymap.is_some(), Duration::from_secs(1));
        Ok(w)
    }

    /// Reads and handles what comes until something is so; false if it took too long.
    fn until(&mut self, done: impl Fn(&State) -> bool, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        loop {
            let _ = self.queue.dispatch_pending(&mut self.state);
            if done(&self.state) {
                return true;
            }
            let _ = self.queue.flush();
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            if let Some(read) = self.queue.prepare_read()
                && poll(&[read.connection_fd().as_raw_fd()], Some(left))[0]
            {
                let _ = read.read();
            }
        }
    }

    /// Waits for the desktop or the bell, and handles what came. False: the desktop is gone.
    fn wait(&mut self, limit: Option<Duration>) -> bool {
        let _ = self.queue.dispatch_pending(&mut self.state);
        let _ = self.queue.flush();
        if self.state.happened.is_empty()
            && let Some(read) = self.queue.prepare_read()
            && poll(&[read.connection_fd().as_raw_fd(), BELL.fd()], limit)[0]
            && read.read().is_err_and(|e| !matches!(&e, wayland_client::backend::WaylandError::Io(e) if e.kind() == std::io::ErrorKind::WouldBlock))
        {
            return false;
        }
        BELL.hush();
        self.queue.dispatch_pending(&mut self.state).is_ok()
    }

    fn screens(&self) -> Vec<([i32; 4], i32)> {
        let o = &self.state.output_state;
        o.outputs().filter_map(|x| o.info(&x)).filter_map(|i| {
            let ((x, y), (w, h)) = (i.logical_position.unwrap_or(i.location), i.logical_size?);
            Some(([x, y, x + w, y + h], i.scale_factor.max(1)))
        }).collect()
    }

    /// The screen at a point, and its corner.
    fn screen_at(&self, p: (i32, i32)) -> Option<(wl_output::WlOutput, (i32, i32))> {
        let o = &self.state.output_state;
        o.outputs().find_map(|x| {
            let i = o.info(&x)?;
            let ((l, t), (w, h)) = (i.logical_position.unwrap_or(i.location), i.logical_size?);
            (p.0 >= l && p.1 >= t && p.0 < l + w && p.1 < t + h).then_some((x, (l, t)))
        })
    }

    /// Shows a picture (premultiplied blue, green, red, alpha) with its corner at a point of the desktop.
    fn show(&mut self, id: isize, img: &ColorImage, at: (i32, i32), scale: i32) -> Result<(), String> {
        let qh = self.queue.handle();
        let (w, h) = (img.size[0] as i32, img.size[1] as i32);
        let n = self.state.shown.iter().position(|s| s.id == id);
        if !n.is_some_and(|n| self.state.shown[n].at == at && self.state.shown[n].size == (w, h)) {
            let there = self.screen_at((at.0 + w / scale / 2, at.1 + h / scale / 2)).or_else(|| self.screen_at(at));
            let n = match n {
                Some(n) => n,
                None => {
                    let layers = self.state.layers.as_ref().ok_or("this desktop has no layer shell")?;
                    let surface = self.state.compositor.create_surface(&qh);
                    let window = layers.create_layer_surface(&qh, surface, Layer::Overlay, Some("umodo-menu"), there.as_ref().map(|s| &s.0));
                    window.set_anchor(Anchor::TOP | Anchor::LEFT);
                    window.set_exclusive_zone(-1);
                    window.set_keyboard_interactivity(KeyboardInteractivity::None);
                    self.state.shown.push(Shown { id, window, at, size: (0, 0), scale, configured: false, ready: false, painted: false });
                    self.state.shown.len() - 1
                }
            };
            let corner = there.map_or((0, 0), |s| s.1);
            let s = &mut self.state.shown[n];
            (s.at, s.size, s.scale, s.configured) = (at, (w, h), scale, false);
            s.window.set_margin(at.1 - corner.1, 0, 0, at.0 - corner.0);
            s.window.set_size((w / scale) as u32, (h / scale) as u32);
            s.window.commit();
            // A new one has to be answered. Later KDE only answers when the size really changes.
            let limit = if s.ready { 60 } else { 3000 };
            self.until(|s| s.shown.iter().find(|s| s.id == id).is_none_or(|s| s.configured), Duration::from_millis(limit));
        }
        let state = &mut self.state;
        let Some(s) = state.shown.iter_mut().find(|s| s.id == id) else { return Err("the desktop closed the window".into()) };
        if !s.ready {
            return Err("the desktop doesn't answer".into());
        }
        let (buffer, canvas) = state.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888).map_err(|e| e.to_string())?;
        for (to, p) in canvas.chunks_exact_mut(4).zip(&img.pixels) {
            to.copy_from_slice(&[p.b(), p.g(), p.r(), p.a()]);
        }
        let surface = s.window.wl_surface();
        surface.set_buffer_scale(scale);
        surface.damage_buffer(0, 0, w, h);
        surface.frame(&qh, FrameCallbackData(surface.clone()));
        buffer.attach_to(surface).map_err(|e| e.to_string())?;
        s.painted = false;
        s.window.commit();
        let _ = self.queue.flush();
        Ok(())
    }

    fn hide(&mut self, id: isize) {
        self.state.shown.retain(|s| s.id != id);
        self.state.happened.retain(|h| h.0 != id);
        if self.state.shown.is_empty() {
            INSIDE.store(false, Ordering::Relaxed);
        }
        let _ = self.queue.flush();
    }
}

/// What has to be known before anything is shown.
pub fn keymap_and_screens() -> Result<(String, Vec<([i32; 4], i32)>), String> {
    let w = Wayland::connect()?;
    let screens = w.screens();
    Ok((w.state.keymap.clone().ok_or("the desktop has no keyboard")?, screens))
}

// ----- one picture ----------------------------------------------------------------------------------------------------

struct Layered {
    way: Rc<RefCell<Wayland>>,
    id: isize,
}

/// Where a pixel is, in the desktop's points, and how many pixels a point has.
fn points(at: (i32, i32)) -> ((i32, i32), i32) {
    let Some(h) = here() else { return (at, 1) };
    let l = h.screens.read().unwrap();
    let s = l.iter().find(|(r, s)| at.0 >= r[0] * s && at.1 >= r[1] * s && at.0 < r[2] * s && at.1 < r[3] * s).or(l.first()).map_or(1, |s| s.1);
    ((at.0.div_euclid(s), at.1.div_euclid(s)), s)
}

impl Overlay for Layered {
    fn show(&mut self, img: &ColorImage, at: (i32, i32)) {
        let (at, scale) = points(at);
        if let Err(e) = self.way.borrow_mut().show(self.id, img, at, scale) {
            eprintln!("a menu can't be shown: {e}");
        }
    }
    fn hide(&mut self) {
        self.way.borrow_mut().hide(self.id);
    }
    fn id(&self) -> isize {
        self.id
    }
}

struct Lent {
    desk: zbus::blocking::Proxy<'static>,
    id: isize,
    /// Pictures go through files in memory, two in turn.
    file: PathBuf,
    turn: u8,
}

impl Overlay for Lent {
    fn show(&mut self, img: &ColorImage, at: (i32, i32)) {
        let (at, scale) = points(at);
        self.turn ^= 1;
        let f = self.file.with_extension(self.turn.to_string());
        let bytes: Vec<u8> = img.pixels.iter().flat_map(|p| [p.b(), p.g(), p.r(), p.a()]).collect();
        let (w, h) = (img.size[0] as i32, img.size[1] as i32);
        let done = std::fs::write(&f, bytes).map_err(|e| e.to_string()).and_then(|_| self.desk.call::<_, _, ()>("Show", &(self.id as i32, f.to_string_lossy().as_ref(), at.0, at.1, w, h, scale)).map_err(|e| e.to_string()));
        if let Err(e) = done {
            eprintln!("a menu can't be shown: {e}");
        }
    }
    fn hide(&mut self) {
        let _ = self.desk.call::<_, _, ()>("Hide", &(self.id as i32));
        INSIDE.store(false, Ordering::Relaxed);
    }
    fn id(&self) -> isize {
        self.id
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        self.hide();
        for n in 0..2 {
            let _ = std::fs::remove_file(self.file.with_extension(n.to_string()));
        }
    }
}

struct Screens {
    way: Rc<RefCell<Wayland>>,
    kind: Kind,
    next: isize,
}

impl Stand for Screens {
    fn overlay(&mut self) -> Result<Box<dyn Overlay>, String> {
        self.next += 1;
        if self.kind == Kind::Gnome {
            return Ok(Box::new(Lent { desk: gnome::desk()?, id: self.next, file: super::runtime().join(format!("menu-{}", self.next)), turn: 0 }));
        }
        if self.way.borrow().state.layers.is_none() {
            return Err("this desktop has no layer shell, so a menu can't stay above its windows".into());
        }
        Ok(Box::new(Layered { way: self.way.clone(), id: self.next }))
    }
}

pub fn run(core: Arc<Core>, rx: Receiver<Ask>) {
    let way = match Wayland::connect() {
        Ok(w) => Rc::new(RefCell::new(w)),
        Err(e) => return eprintln!("no menus: {e}"),
    };
    let kind = super::kind();
    let mut f = Front::new(core, Box::new(Screens { way: way.clone(), kind, next: 0 }));
    let mut wait = None;
    loop {
        if !way.borrow_mut().wait(wait) {
            // The desktop has started anew, or it closed the connection. Menus that are open are shown again.
            match Wayland::connect() {
                Ok(w) => *way.borrow_mut() = w,
                Err(e) => return eprintln!("no menus any more: {e}"),
            }
        }
        while let Ok(a) = rx.try_recv() {
            let end = matches!(a, Ask::End);
            f.ask(a);
            if end {
                return;
            }
        }
        let mut l = std::mem::take(&mut way.borrow_mut().state.happened);
        l.append(&mut gnome::HAPPENED.lock().unwrap());
        for (id, e) in l {
            f.happened(id, e);
        }
        if std::mem::take(&mut way.borrow_mut().state.fresh) {
            let map = way.borrow().state.keymap.clone();
            if let Some(m) = map {
                // The hotkeys are read again, which may take a moment.
                std::thread::spawn(move || super::keyboard::changed(&m));
            }
        }
        wait = f.draw_due();
    }
}

// ----- what the desktop says ------------------------------------------------------------------------------------------

impl State {
    /// Everybody else hears of the screens as they are now.
    fn told(&self) {
        // Not while the connection is only being made.
        let Some(Ok(h)) = HERE.get() else { return };
        let o = &self.output_state;
        let l: Vec<([i32; 4], i32)> = o.outputs().filter_map(|x| o.info(&x)).filter_map(|i| {
            let ((x, y), (w, h)) = (i.logical_position.unwrap_or(i.location), i.logical_size?);
            Some(([x, y, x + w, y + h], i.scale_factor.max(1)))
        }).collect();
        if !l.is_empty() {
            *h.screens.write().unwrap() = l;
        }
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, s: &wl_surface::WlSurface, _: u32) {
        if let Some(s) = self.shown.iter_mut().find(|x| x.window.wl_surface() == s) {
            s.painted = true;
        }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.told();
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.told();
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.told();
    }
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, l: &LayerSurface) {
        self.shown.retain(|s| s.window.wl_surface() != l.wl_surface());
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, l: &LayerSurface, _: LayerSurfaceConfigure, _: u32) {
        if let Some(s) = self.shown.iter_mut().find(|s| s.window.wl_surface() == l.wl_surface()) {
            (s.configured, s.ready) = (true, true);
        }
    }
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, c: Capability) {
        match c {
            Capability::Keyboard => self.keyboard = None,
            Capability::Pointer => self.pointer = None,
            _ => {}
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

/// The menus never have the keyboard; only the keymap is of interest.
impl KeyboardHandler for State {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {}
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: Modifiers, _: RawModifiers, _: u32) {}
    fn update_keymap(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, keymap: Keymap<'_>) {
        let new = keymap.as_string();
        self.fresh |= self.keymap.as_ref().is_some_and(|k| *k != new);
        self.keymap = Some(new);
    }
}

impl PointerHandler for State {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            let Some(s) = self.shown.iter().find(|s| *s.window.wl_surface() == e.surface) else { continue };
            let (x, y) = (e.position.0 as f32 * s.scale as f32, e.position.1 as f32 * s.scale as f32);
            let which = |b: u32| match b { 0x111 => PointerButton::Secondary, 0x112 => PointerButton::Middle, _ => PointerButton::Primary };
            let what = match e.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => Happened::Move(x, y),
                PointerEventKind::Press { button, .. } => Happened::Button(which(button), true),
                PointerEventKind::Release { button, .. } => Happened::Button(which(button), false),
                PointerEventKind::Leave { .. } => Happened::Leave,
                // Down is more here, and up everywhere else.
                PointerEventKind::Axis { vertical, .. } if vertical.absolute != 0.0 => Happened::Wheel(-(vertical.absolute / 15.0) as f32),
                _ => continue,
            };
            INSIDE.store(what != Happened::Leave, Ordering::Relaxed);
            self.happened.push((s.id, what));
        }
    }
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(State);

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(State);
