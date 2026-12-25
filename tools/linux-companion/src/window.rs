//! A plain window that writes down everything it gets, for unattended tests:
//! focus, keys with their text, wheel, clicks and pointer, each with the time
//! (ms since 1970, to compare with `ulp play --verbose` and `ulp nav`).

use crate::Args;
use smithay_client_toolkit::activation::{ActivationHandler, ActivationState, RequestData};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, FrameCallbackData};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::xdg::XdgShell;
use smithay_client_toolkit::shell::xdg::window::{Window, WindowConfigure, WindowDecorations, WindowHandler};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, QueueHandle};

struct Log {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    window: Window,
    activation: Option<ActivationState>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    size: (u32, u32),
    default: (u32, u32),
    color: u32,
    motion: bool,
    typed: Arc<Mutex<String>>,
    exit: bool,
}

fn log(text: std::fmt::Arguments) {
    println!("{} {text}", crate::epoch_ms());
}

pub fn run(args: &Args) -> Result<(), String> {
    let title = args.get("title").unwrap_or("umodo-probe window").to_string();
    let (w, h) = (args.num("w", 640u32), args.num("h", 400u32));
    let seconds = args.num("seconds", 20u64);
    let color = u32::from_str_radix(args.get("color").unwrap_or("FF204060"), 16).map_err(|e| e.to_string())?;
    let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland session: {e}"))?;
    let (globals, mut queue) = registry_queue_init(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let shell = XdgShell::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let activation = ActivationState::bind(&globals, &qh).ok();
    let window = shell.create_window(compositor.create_surface(&qh), WindowDecorations::RequestServer, &qh);
    window.set_title(title);
    let app_id = args.get("app-id").unwrap_or("app.umodo.ProbeWindow");
    window.set_app_id(app_id);
    if args.flag("fullscreen") {
        window.set_fullscreen(None);
    }
    window.commit();
    if let Some(a) = &activation {
        a.request_token(&qh, RequestData { seat_and_serial: None, surface: Some(window.wl_surface().clone()), app_id: Some(app_id.into()), udata: () });
    }
    let pool = SlotPool::new((w * h * 4) as usize, &shm).map_err(|e| e.to_string())?;
    let typed = Arc::new(Mutex::new(String::new()));
    let mut state = Log {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        window,
        activation,
        keyboard: None,
        pointer: None,
        size: (w, h),
        default: (w, h),
        color,
        motion: args.flag("motion"),
        typed: typed.clone(),
        exit: false,
    };
    // A timer thread ends it, since the loop below only wakes up when events come.
    let summary = move || log(format_args!("typed {:?}", typed.lock().unwrap()));
    let at_end = summary.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds));
        at_end();
        std::process::exit(0);
    });
    let started = Instant::now();
    while !state.exit {
        queue.blocking_dispatch(&mut state).map_err(|e| e.to_string())?;
    }
    log(format_args!("closed after {:.1} s", started.elapsed().as_secs_f64()));
    summary();
    Ok(())
}

impl Log {
    fn draw(&mut self, qh: &QueueHandle<Self>) {
        let (w, h) = self.size;
        let Ok((buffer, canvas)) = self.pool.create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888) else { return };
        let px = self.color.to_le_bytes();
        canvas.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&px));
        let s = self.window.wl_surface();
        s.damage_buffer(0, 0, w as i32, h as i32);
        s.frame(qh, FrameCallbackData(s.clone()));
        let _ = buffer.attach_to(s);
        self.window.commit();
    }
}

impl CompositorHandler for Log {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        log(format_args!("frame shown"));
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for Log {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl WindowHandler for Log {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.exit = true;
    }
    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &Window, c: WindowConfigure, _: u32) {
        self.size = (c.new_size.0.map_or(self.default.0, |v| v.get()), c.new_size.1.map_or(self.default.1, |v| v.get()));
        self.draw(qh);
    }
}

impl ActivationHandler for Log {
    type RequestUdata = ();
    fn new_token(&mut self, token: String, _: &RequestData<()>) {
        if let Some(a) = &self.activation {
            a.activate::<Log>(self.window.wl_surface(), token);
        }
    }
}

impl SeatHandler for Log {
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

impl KeyboardHandler for Log {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        log(format_args!("keyboard focus on"));
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        log(format_args!("keyboard focus off"));
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, e: KeyEvent) {
        if let Some(t) = &e.utf8 {
            self.typed.lock().unwrap().push_str(t);
        }
        log(format_args!("key down {} {:?}", e.keysym.name().unwrap_or("?"), e.utf8));
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, e: KeyEvent) {
        log(format_args!("key up {}", e.keysym.name().unwrap_or("?")));
    }
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, m: Modifiers, _: RawModifiers, _: u32) {
        log(format_args!("modifiers{}{}{}{}{}", if m.ctrl { " ctrl" } else { "" }, if m.alt { " alt" } else { "" }, if m.shift { " shift" } else { "" }, if m.logo { " logo" } else { "" }, if m.caps_lock { " CAPS-LOCK-ON" } else { "" }));
    }
}

impl PointerHandler for Log {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            match &e.kind {
                PointerEventKind::Enter { .. } => log(format_args!("pointer entered at {:?}", e.position)),
                PointerEventKind::Leave { .. } => log(format_args!("pointer left")),
                PointerEventKind::Motion { .. } if self.motion => log(format_args!("pointer at {:?}", e.position)),
                PointerEventKind::Press { button, .. } => log(format_args!("button down {button:#x} at {:?}", e.position)),
                PointerEventKind::Release { button, .. } => log(format_args!("button up {button:#x} at {:?}", e.position)),
                PointerEventKind::Axis { vertical, .. } => log(format_args!("wheel {:?}", vertical)),
                _ => {}
            }
        }
    }
}

impl ShmHandler for Log {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(Log);

impl ProvidesRegistryState for Log {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(Log);
