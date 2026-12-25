//! The menu's window on the layer shell (KDE Plasma, Hyprland, Sway, niri,
//! COSMIC): above every other window, and never given the keyboard. Also the
//! keymap that the desktop hands to every program.

use super::Pointer;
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
use std::collections::VecDeque;
use std::os::fd::{AsRawFd, RawFd};
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, EventQueue, QueueHandle};

pub struct Wayland {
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
    shown: Option<Shown>,
    pointed: VecDeque<Pointer>,
}

struct Shown {
    window: LayerSurface,
    at: (i32, i32),
    size: (i32, i32),
    configured: bool,
    painted: bool,
}

/// Waits until one of the files has something to read; whether the first has.
fn poll(fds: &[RawFd], limit: Option<Duration>) -> bool {
    let mut p: Vec<libc::pollfd> = fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    let ms = limit.map_or(-1, |d| d.as_millis().max(1) as i32);
    unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, ms) };
    p[0].revents & libc::POLLIN != 0
}

impl Wayland {
    pub fn connect() -> Result<Wayland, String> {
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
            shown: None,
            pointed: VecDeque::new(),
        };
        // The first answers name the seat and the screens, the second round their keymap.
        for _ in 0..2 {
            queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        }
        let mut w = Wayland { queue, state };
        w.until(|s| s.keymap.is_some(), Duration::from_secs(1));
        Ok(w)
    }

    pub fn has_layers(&self) -> bool {
        self.state.layers.is_some()
    }

    pub fn keymap(&self) -> Option<String> {
        self.state.keymap.clone()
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
            if let Some(read) = self.queue.prepare_read() {
                if poll(&[read.connection_fd().as_raw_fd()], Some(left)) {
                    let _ = read.read();
                }
            }
        }
    }

    /// Handles what has already come.
    pub fn dispatch(&mut self) {
        let _ = self.queue.flush();
        if let Some(read) = self.queue.prepare_read() {
            let _ = read.read();
        }
        let _ = self.queue.dispatch_pending(&mut self.state);
    }

    /// Waits for the desktop or the bell.
    pub fn wait(&mut self, bell: RawFd) {
        let _ = self.queue.flush();
        if let Some(read) = self.queue.prepare_read() {
            if poll(&[read.connection_fd().as_raw_fd(), bell], None) {
                let _ = read.read();
            }
        }
    }

    pub fn take_pointer(&mut self) -> Option<Pointer> {
        self.state.pointed.pop_front()
    }

    /// The screen at a point, with its corner and scale.
    fn screen_at(&self, p: (i32, i32)) -> Option<(wl_output::WlOutput, (i32, i32), i32)> {
        self.state.output_state.outputs().find_map(|o| {
            let i = self.state.output_state.info(&o)?;
            let ((x, y), (w, h)) = (i.logical_position.unwrap_or(i.location), i.logical_size?);
            (p.0 >= x && p.1 >= y && p.0 < x + w && p.1 < y + h).then_some((o, (x, y), i.scale_factor))
        })
    }

    pub fn scale_at(&self, p: (i32, i32)) -> i32 {
        self.screen_at(p).map_or(1, |s| s.2.max(1))
    }

    /// Shows a picture (premultiplied blue, green, red, alpha) with its corner
    /// at a point of the desktop. Comes back when it has been on the screen.
    pub fn show(&mut self, pixels: &[u8], (w, h): (i32, i32), at: (i32, i32), scale: i32) -> Result<(), String> {
        let qh = self.queue.handle();
        let same = self.state.shown.as_ref().is_some_and(|s| s.at == at && s.size == (w, h));
        if !same {
            if self.state.shown.is_none() {
                let layers = self.state.layers.as_ref().ok_or("this desktop has no layer shell")?;
                let inside = (at.0 + w / scale / 2, at.1 + h / scale / 2);
                let screen = self.screen_at(inside);
                let surface = self.state.compositor.create_surface(&qh);
                let window = layers.create_layer_surface(&qh, surface, Layer::Overlay, Some("umodo-menu"), screen.as_ref().map(|s| &s.0));
                window.set_anchor(Anchor::TOP | Anchor::LEFT);
                window.set_exclusive_zone(-1);
                window.set_keyboard_interactivity(KeyboardInteractivity::None);
                self.state.shown = Some(Shown { window, at, size: (0, 0), configured: false, painted: false });
            }
            let corner = self.screen_at(at).map_or((0, 0), |s| s.1);
            let s = self.state.shown.as_mut().expect("made above");
            (s.at, s.size, s.configured) = (at, (w, h), false);
            s.window.set_margin(at.1 - corner.1, 0, 0, at.0 - corner.0);
            s.window.set_size((w / scale) as u32, (h / scale) as u32);
            s.window.commit();
            // KDE only answers when the size really changes, so this doesn't wait for ever.
            self.until(|s| s.shown.as_ref().is_none_or(|s| s.configured), Duration::from_millis(100));
        }
        let state = &mut self.state;
        let Some(s) = state.shown.as_mut() else { return Err("the desktop closed the window".into()) };
        let (buffer, canvas) = state.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888).map_err(|e| e.to_string())?;
        canvas[..pixels.len()].copy_from_slice(pixels);
        let surface = s.window.wl_surface();
        surface.set_buffer_scale(scale);
        surface.damage_buffer(0, 0, w, h);
        surface.frame(&qh, FrameCallbackData(surface.clone()));
        buffer.attach_to(surface).map_err(|e| e.to_string())?;
        s.painted = false;
        s.window.commit();
        self.until(|s| s.shown.as_ref().is_none_or(|s| s.painted), Duration::from_millis(100));
        Ok(())
    }

    pub fn hide(&mut self) {
        self.state.shown = None;
        self.state.pointed.clear();
        let _ = self.queue.flush();
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        if let Some(s) = &mut self.shown {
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
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.shown = None;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface, _: LayerSurfaceConfigure, _: u32) {
        if let Some(s) = &mut self.shown {
            s.configured = true;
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
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

/// The menu's window never has the keyboard; only the keymap is of interest.
impl KeyboardHandler for State {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {}
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {}
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: Modifiers, _: RawModifiers, _: u32) {}
    fn update_keymap(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, keymap: Keymap<'_>) {
        self.keymap = Some(keymap.as_string());
    }
}

impl PointerHandler for State {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            let (x, y) = (e.position.0 as f32, e.position.1 as f32);
            match e.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => self.pointed.push_back(Pointer::Move(x, y)),
                PointerEventKind::Release { button: 0x110, .. } => self.pointed.push_back(Pointer::Click(x, y)),
                PointerEventKind::Leave { .. } => self.pointed.push_back(Pointer::Out),
                _ => {}
            }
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
