//! A layer-shell surface on the overlay layer: what Umodo's menus and
//! Drawdoo's drawing layer would be on KDE, Hyprland, Sway, niri or COSMIC
//! (GNOME doesn't offer the protocol). It shows
//! - a rectangle at given global coordinates, above every window, with the
//!   keyboard taken or not (`--keyboard none` = the app below keeps typing);
//! - with `--click-through`, clicks pass to the windows below;
//! - with `--fullscreen`, a see-through layer over the whole output that
//!   learns where the pointer is as soon as the pointer is over it.
//!
//! Prints how long each step took.

use crate::Args;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, QueueHandle};

struct Probe {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: Option<SlotPool>,
    layer: Option<LayerSurface>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    width: u32,
    height: u32,
    fullscreen: bool,
    started: Instant,
    configured: bool,
    first_frame: bool,
    exit: bool,
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

pub fn run(args: &Args) -> Result<(), String> {
    let started = Instant::now();
    let fullscreen = args.flag("fullscreen");
    let (gx, gy) = (args.num("x", 100i32), args.num("y", 100i32));
    let (w, h) = (args.num("w", 320u32), args.num("h", 200u32));
    let seconds = args.num("seconds", 5u64);
    let keyboard = match args.get("keyboard").unwrap_or("none") {
        "exclusive" => KeyboardInteractivity::Exclusive,
        "ondemand" => KeyboardInteractivity::OnDemand,
        _ => KeyboardInteractivity::None,
    };

    let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland session: {e}"))?;
    let (globals, mut queue) = registry_queue_init(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| format!("wl_compositor: {e}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|_| "this compositor has no layer shell (GNOME doesn't; KDE, Hyprland, Sway, niri and COSMIC do)".to_string())?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm: {e}"))?;
    let mut probe = Probe {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool: None,
        layer: None,
        keyboard: None,
        pointer: None,
        width: w,
        height: h,
        fullscreen,
        started,
        configured: false,
        first_frame: false,
        exit: false,
    };
    // Learn the outputs (their place in the global space) before placing anything.
    queue.roundtrip(&mut probe).map_err(|e| e.to_string())?;
    let mut target: Option<(wl_output::WlOutput, (i32, i32))> = None;
    for o in probe.output_state.outputs() {
        if let Some(info) = probe.output_state.info(&o) {
            let (ox, oy) = info.logical_position.unwrap_or(info.location);
            let (ow, oh) = info.logical_size.unwrap_or((i32::MAX, i32::MAX));
            println!("output {:?} at ({ox}, {oy}) size {ow}x{oh} scale {}", info.name, info.scale_factor);
            if target.is_none() && gx >= ox && gy >= oy && gx < ox.saturating_add(ow) && gy < oy.saturating_add(oh) {
                target = Some((o.clone(), (ox, oy)));
            }
        }
    }
    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("umodo-probe"), target.as_ref().map(|(o, _)| o));
    if fullscreen {
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, 0);
        layer.set_exclusive_zone(-1);
    } else {
        let (ox, oy) = target.as_ref().map(|(_, p)| *p).unwrap_or((0, 0));
        layer.set_anchor(Anchor::TOP | Anchor::LEFT);
        layer.set_margin(gy - oy, 0, 0, gx - ox);
        layer.set_size(w, h);
    }
    layer.set_keyboard_interactivity(keyboard);
    if args.flag("click-through") {
        let region = Region::new(&compositor).map_err(|e| e.to_string())?;
        layer.wl_surface().set_input_region(Some(region.wl_region()));
    }
    layer.commit();
    probe.layer = Some(layer);
    probe.pool = Some(SlotPool::new((w * h * 4) as usize, &probe.shm).map_err(|e| e.to_string())?);
    println!("{:>8.2} ms  layer surface requested", ms(started));
    let until = Instant::now() + Duration::from_secs(seconds);
    while !probe.exit && Instant::now() < until {
        queue.blocking_dispatch(&mut probe).map_err(|e| e.to_string())?;
    }
    println!("{:>8.2} ms  done", ms(started));
    Ok(())
}

impl Probe {
    fn draw(&mut self, qh: &QueueHandle<Self>) {
        let (Some(layer), Some(pool)) = (self.layer.as_ref(), self.pool.as_mut()) else { return };
        let (w, h) = (self.width.max(1), self.height.max(1));
        let Ok((buffer, canvas)) = pool.create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Argb8888) else { return };
        let fullscreen = self.fullscreen;
        canvas.chunks_exact_mut(4).enumerate().for_each(|(i, px)| {
            let (x, y) = ((i as u32) % w, (i as u32) / w);
            let frame = x < 3 || y < 3 || x + 3 >= w || y + 3 >= h;
            // Premultiplied ARGB, little-endian.
            let argb: u32 = if fullscreen {
                if frame { 0x80FF8C00 } else { 0x08000000 }
            } else if frame {
                0xFFFF8C00
            } else {
                0xEB202020
            };
            px.copy_from_slice(&argb.to_le_bytes());
        });
        layer.wl_surface().damage_buffer(0, 0, w as i32, h as i32);
        layer.wl_surface().frame(qh, FrameCallbackData(layer.wl_surface().clone()));
        let _ = buffer.attach_to(layer.wl_surface());
        layer.commit();
    }
}

impl CompositorHandler for Probe {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {
        if !self.first_frame {
            self.first_frame = true;
            println!("{:>8.2} ms  first frame shown (frame callback)", ms(self.started));
        }
        // Keep asking for frames, so the loop wakes up and can time out.
        self.draw(qh);
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for Probe {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for Probe {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }
    fn configure(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: &LayerSurface, configure: LayerSurfaceConfigure, _: u32) {
        if configure.new_size.0 > 0 {
            self.width = configure.new_size.0;
        }
        if configure.new_size.1 > 0 {
            self.height = configure.new_size.1;
        }
        if !self.configured {
            self.configured = true;
            println!("{:>8.2} ms  configured {}x{}", ms(self.started), self.width, self.height);
            self.draw(qh);
        }
    }
}

impl SeatHandler for Probe {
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

impl KeyboardHandler for Probe {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        println!("{:>8.2} ms  keyboard focus taken by the overlay", ms(self.started));
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: &wl_surface::WlSurface, _: u32) {
        println!("{:>8.2} ms  keyboard focus left the overlay", ms(self.started));
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, event: KeyEvent) {
        println!("{:>8.2} ms  key {:?} {:?}", ms(self.started), event.keysym, event.utf8);
        if event.keysym == Keysym::Escape {
            self.exit = true;
        }
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_keyboard::WlKeyboard, _: u32, _: Modifiers, _: RawModifiers, _: u32) {}
}

impl PointerHandler for Probe {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for event in events {
            match event.kind {
                PointerEventKind::Enter { .. } => {
                    println!("{:>8.2} ms  pointer entered at {:?} (surface coordinates)", ms(self.started), event.position)
                }
                PointerEventKind::Press { button, .. } => {
                    println!("{:>8.2} ms  click {button:#x} at {:?}", ms(self.started), event.position);
                    self.exit = true;
                }
                _ => {}
            }
        }
    }
}

impl ShmHandler for Probe {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(Probe);

impl ProvidesRegistryState for Probe {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(Probe);
