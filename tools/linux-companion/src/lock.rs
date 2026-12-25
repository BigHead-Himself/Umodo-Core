//! "Lock in place": a window whose content stays where it is on the screen
//! while the window's edge, or the whole window, is dragged. The window has a
//! magenta left border and a cyan bar that has to stay put; `lock-watch` takes
//! pictures of one row of the screen meanwhile and says how far the bar was off.
//! - `--how resize`: the left edge is dragged. A Wayland window doesn't know
//!   where it is, but it knows that its right edge stays, so its width is enough.
//! - `--how move`: the whole window is dragged. Its place comes from a KWin script.
//! - `--how cut`: the window itself stays, as large as the screen, and only a part
//!   of it shows. Dragging moves that part (by its left border: only that edge).
//!   The rest is see-through and lets clicks through to what lies below.

use crate::Args;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::xdg::{XdgShell, XdgSurface};
use smithay_client_toolkit::shell::xdg::window::{Window, WindowConfigure, WindowDecorations, WindowHandler};
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, QueueHandle};
use wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge;

struct Lock {
    compositor: CompositorState,
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    window: Window,
    pointer: Option<wl_pointer::WlPointer>,
    seat: Option<wl_seat::WlSeat>,
    size: (u32, u32),
    first_width: u32,
    moving: bool,
    /// With `cut`: the left and right end of the part that shows.
    part: Option<(i32, i32)>,
    /// Where the drag of that part began: the pointer, the part, only its left edge.
    drag: Option<(f64, (i32, i32), bool)>,
    /// One clear row more in the picture, after every other drag (see `draw`).
    longer: bool,
    /// How far the window has moved, as far as it knows.
    moved: i32,
    drawn: usize,
    waiting: bool,
    dirty: bool,
    exit: bool,
}

const BAR: i32 = 400;
/// Top and bottom of the part that shows.
const ROWS: (i32, i32) = (150, 570);

pub fn run(args: &Args) -> Result<(), String> {
    let how = args.get("how").unwrap_or("resize");
    let (moving, cut) = (how == "move", how == "cut");
    let seconds = args.num("seconds", 8u64);
    let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland session: {e}"))?;
    let (globals, mut queue) = registry_queue_init(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let shell = XdgShell::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let window = shell.create_window(compositor.create_surface(&qh), WindowDecorations::RequestClient, &qh);
    window.set_title("umodo-probe lock");
    window.set_app_id("app.umodo.ProbeLock");
    window.set_min_size(Some((200, 100)));
    if cut {
        window.set_maximized();
    }
    window.commit();
    let pool = SlotPool::new(1280 * 800 * 4, &shm).map_err(|e| e.to_string())?;
    let mut s = Lock {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor, part: cut.then_some((290, 990)), drag: None, longer: false,
        shm, pool, window, pointer: None, seat: None, size: (700, 420), first_width: 700, moving, moved: 0, drawn: 0, waiting: false, dirty: false, exit: false,
    };
    let places = if moving { Some(crate::kwin::places("umodo-probe lock")?) } else { None };
    let mut first = None;
    let started = Instant::now();
    while !s.exit && started.elapsed() < Duration::from_secs(seconds) {
        queue.flush().map_err(|e| e.to_string())?;
        if let Some(g) = queue.prepare_read() {
            let _ = g.read();
        }
        queue.dispatch_pending(&mut s).map_err(|e| e.to_string())?;
        if let Some(rx) = &places {
            while let Ok(x) = rx.try_recv() {
                s.moved = x - *first.get_or_insert(x);
                s.dirty = true;
            }
        }
        if s.dirty && !s.waiting {
            s.draw(&qh);
        }
        std::thread::sleep(Duration::from_micros(300));
    }
    println!("drew {} pictures", s.drawn);
    Ok(())
}

impl Lock {
    fn draw(&mut self, qh: &QueueHandle<Self>) {
        self.dirty = false;
        // GNOME goes on using the old input region until the window's picture changes its size.
        let (w, h) = (self.size.0, self.size.1 + self.longer as u32);
        let Ok((buffer, canvas)) = self.pool.create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888) else { return };
        if let Some(part) = self.part {
            let line = |shown: bool| -> Vec<u8> {
                (0..w as i32).flat_map(|x| if !shown || x < part.0 || x >= part.1 { 0 } else if x < part.0 + 6 { 0xffff00ffu32 } else if (640..648).contains(&x) { 0xff00ffff } else { 0xff202430 }.to_le_bytes()).collect()
            };
            let (shown, clear) = (line(true), line(false));
            canvas.chunks_exact_mut(w as usize * 4).enumerate().for_each(|(y, r)| r.copy_from_slice(if (ROWS.0..ROWS.1).contains(&(y as i32)) { &shown } else { &clear }));
            if let Ok(region) = Region::new(&self.compositor) {
                region.add(part.0, ROWS.0, part.1 - part.0, ROWS.1 - ROWS.0);
                self.window.wl_surface().set_input_region(Some(region.wl_region()));
            }
            return self.show(buffer, qh);
        }
        let bar = if self.moving { BAR - self.moved } else { BAR + w as i32 - self.first_width as i32 };
        let row: Vec<u8> = (0..w as i32).flat_map(|x| if x < 6 { 0xffff00ffu32 } else if (bar..bar + 8).contains(&x) { 0xff00ffff } else { 0xff202430 }.to_le_bytes()).collect();
        canvas.chunks_exact_mut(w as usize * 4).for_each(|r| r.copy_from_slice(&row));
        self.show(buffer, qh);
    }

    fn show(&mut self, buffer: Buffer, qh: &QueueHandle<Self>) {
        let (w, h) = (self.size.0, self.size.1 + self.longer as u32);
        if self.part.is_some() {
            self.window.set_window_geometry(0, 0, w, self.size.1);
        }
        let s = self.window.wl_surface();
        s.damage_buffer(0, 0, w as i32, h as i32);
        s.frame(qh, FrameCallbackData(s.clone()));
        let _ = buffer.attach_to(s);
        self.window.commit();
        self.waiting = true;
        self.drawn += 1;
    }
}

impl CompositorHandler for Lock {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        self.waiting = false;
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl WindowHandler for Lock {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.exit = true;
    }
    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &Window, c: WindowConfigure, _: u32) {
        self.size = (c.new_size.0.map_or(self.size.0, |v| v.get()), c.new_size.1.map_or(self.size.1, |v| v.get()));
        // A new size has to be answered with a picture of that size, waiting or not.
        self.draw(qh);
    }
}

impl SeatHandler for Lock {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
            self.seat = Some(seat);
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for Lock {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            if let Some(part) = self.part {
                match e.kind {
                    PointerEventKind::Press { .. } => self.drag = Some((e.position.0, part, e.position.0 < part.0 as f64 + 8.0)),
                    PointerEventKind::Release { .. } => {
                        self.drag = None;
                        self.longer = !self.longer;
                        self.dirty = true;
                    }
                    PointerEventKind::Motion { .. } => {
                        if let Some((from, (l, r), edge)) = self.drag {
                            let by = (e.position.0 - from).round() as i32;
                            self.part = Some((l + by, if edge { r } else { r + by }));
                            self.dirty = true;
                        }
                    }
                    _ => {}
                }
                continue;
            }
            if let (PointerEventKind::Press { serial, .. }, Some(seat)) = (&e.kind, &self.seat) {
                if self.moving { self.window.move_(seat, *serial) } else { self.window.resize(seat, *serial, ResizeEdge::Left) }
            }
        }
    }
}

impl OutputHandler for Lock {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for Lock {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(Lock);

impl ProvidesRegistryState for Lock {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(Lock);
