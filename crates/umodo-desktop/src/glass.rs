//! A window over the screen, for an app that draws there. It is see-through wherever nothing is shown, and the graphics card
//! paints it (DirectComposition), as it paints the other windows. It never takes the keyboard from the program below.
//!
//! These are two windows. The mouse passes through the one that is seen. The other one can't be seen, has the shape of what is
//! shown, and takes the mouse there. So a click beside goes to what lies below, and a program that catches the mouse itself can
//! tell by the class of the window under it ([`Over::CLASS`]) that it isn't meant.

use crate::{Tell, Teller};
use egui::epaint::ClippedPrimitive;
use egui::{CursorIcon, Event, Modifiers, MouseWheelUnit, PointerButton, Rect, pos2, vec2};
use egui_wgpu::wgpu::{self, CurrentSurfaceTexture as Got};
use egui_wgpu::{RenderState, ScreenDescriptor};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use umodo_host::Over;
use windows::Win32::Graphics::DirectComposition as C;
use windows::core::Interface;
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::Graphics::Gdi as G;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

/// The class of the one that is seen.
const SEEN: &str = "UmodoOverSeen";

/// What the mouse did, in pixels of the window.
#[derive(Clone, Copy, Debug)]
enum Did {
    Move(f32, f32),
    Leave,
    Button(PointerButton, bool, f32, f32),
    Wheel(f32, f32),
    /// It was dragged to another place.
    Moved,
}

/// Where something is that isn't on the window.
const FAR: f32 = -9999.0;

/// A window that can be dragged: the one that is seen over it, and while the left button is down, where it was pressed on the
/// desktop, where the window was then, and whether it has moved.
struct Grip {
    seen: isize,
    from: Option<([i32; 2], [i32; 2], bool)>,
}

enum Pull {
    Begins,
    Goes,
    Ends,
}

thread_local! {
    static DID: RefCell<Vec<(isize, Did)>> = const { RefCell::new(vec![]) };
    static BELL: RefCell<Option<Teller>> = const { RefCell::new(None) };
    static CURSOR: Cell<W::HCURSOR> = const { Cell::new(null_mut()) };
    /// The buttons that are down.
    static DOWN: Cell<u8> = const { Cell::new(0) };
    static GRIPS: RefCell<Vec<(isize, Grip)>> = const { RefCell::new(vec![]) };
}

fn place(h: F::HWND) -> [i32; 4] {
    let mut r = F::RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { W::GetWindowRect(h, &mut r) };
    [r.left, r.top, r.right, r.bottom]
}

fn put(h: F::HWND, x: i32, y: i32) {
    unsafe { W::SetWindowPos(h, null_mut(), x, y, 0, 0, W::SWP_NOSIZE | W::SWP_NOZORDER | W::SWP_NOACTIVATE) };
}

/// Lets a window that can be dragged follow the mouse, which is at `x`, `y` on it. None: it isn't dragged.
fn pull(h: F::HWND, msg: u32, x: i32, y: i32) -> Option<Pull> {
    let at = place(h);
    let now = [at[0] + x, at[1] + y];
    let (seen, to, what) = GRIPS.with(|g| {
        let mut g = g.borrow_mut();
        let one = &mut g.iter_mut().find(|g| g.0 == h as isize)?.1;
        match msg {
            W::WM_LBUTTONDOWN => {
                one.from = Some((now, [at[0], at[1]], false));
                None
            }
            W::WM_MOUSEMOVE => {
                let (from, was, moves) = one.from.as_mut()?;
                let by = [now[0] - from[0], now[1] - from[1]];
                let begins = !*moves && by[0].abs().max(by[1].abs()) > 5;
                *moves |= begins;
                moves.then_some((one.seen, Some([was[0] + by[0], was[1] + by[1]]), if begins { Pull::Begins } else { Pull::Goes }))
            }
            _ => one.from.take()?.2.then_some((one.seen, None, Pull::Ends)),
        }
    })?;
    if let Some([x, y]) = to {
        put(h, x, y);
        put(seen as F::HWND, x, y);
    }
    Some(what)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn error(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}

unsafe extern "system" fn on_catch(h: F::HWND, msg: u32, w: F::WPARAM, l: F::LPARAM) -> F::LRESULT {
    let say = |d: Did| {
        DID.with(|q| q.borrow_mut().push((h as isize, d)));
        BELL.with(|b| b.borrow().iter().for_each(|b| drop(b.0.send_event(Tell::Glass))));
    };
    let at = || ((l & 0xFFFF) as i16 as f32, ((l >> 16) & 0xFFFF) as i16 as f32);
    let button = |b: PointerButton, bit: u8, down: bool| {
        let all = DOWN.with(|d| { d.set(if down { d.get() | bit } else { d.get() & !bit }); d.get() });
        // What is dragged goes on beside the window.
        unsafe { if down { K::SetCapture(h); } else if all == 0 { K::ReleaseCapture(); } }
        say(Did::Button(b, down, at().0, at().1));
    };
    if matches!(msg, W::WM_LBUTTONDOWN | W::WM_MOUSEMOVE | W::WM_LBUTTONUP | W::WM_CAPTURECHANGED) {
        match pull(h, msg, at().0 as i32, at().1 as i32) {
            // What was pressed there isn't clicked.
            Some(Pull::Begins) => say(Did::Move(FAR, FAR)),
            Some(Pull::Goes) => (),
            Some(Pull::Ends) => {
                DOWN.with(|d| d.set(d.get() & !1));
                unsafe { K::ReleaseCapture() };
                say(Did::Button(PointerButton::Primary, false, FAR, FAR));
                say(Did::Moved);
            }
            None => return hear(h, msg, w, l, say, at, button),
        }
        return 0;
    }
    hear(h, msg, w, l, say, at, button)
}

/// What the mouse does on a window that isn't dragged.
fn hear(h: F::HWND, msg: u32, w: F::WPARAM, l: F::LPARAM, say: impl Fn(Did), at: impl Fn() -> (f32, f32), button: impl Fn(PointerButton, u8, bool)) -> F::LRESULT {
    match msg {
        // Clicked, the program below keeps the keyboard.
        W::WM_MOUSEACTIVATE => return W::MA_NOACTIVATE as F::LRESULT,
        W::WM_SETCURSOR => {
            unsafe { W::SetCursor(CURSOR.get()) };
            return 1;
        }
        W::WM_MOUSEMOVE => {
            let mut t = K::TRACKMOUSEEVENT { cbSize: size_of::<K::TRACKMOUSEEVENT>() as u32, dwFlags: K::TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            unsafe { K::TrackMouseEvent(&mut t) };
            say(Did::Move(at().0, at().1));
        }
        // WM_MOUSELEAVE
        0x02A3 => say(Did::Leave),
        W::WM_LBUTTONDOWN => button(PointerButton::Primary, 1, true),
        W::WM_LBUTTONUP => button(PointerButton::Primary, 1, false),
        W::WM_RBUTTONDOWN => button(PointerButton::Secondary, 2, true),
        W::WM_RBUTTONUP => button(PointerButton::Secondary, 2, false),
        W::WM_MBUTTONDOWN => button(PointerButton::Middle, 4, true),
        W::WM_MBUTTONUP => button(PointerButton::Middle, 4, false),
        W::WM_MOUSEWHEEL => say(Did::Wheel(0.0, ((w >> 16) & 0xFFFF) as i16 as f32 / 120.0)),
        W::WM_MOUSEHWHEEL => say(Did::Wheel(-(((w >> 16) & 0xFFFF) as i16 as f32) / 120.0, 0.0)),
        _ => return unsafe { W::DefWindowProcW(h, msg, w, l) },
    }
    0
}

unsafe extern "system" fn on_seen(h: F::HWND, msg: u32, w: F::WPARAM, l: F::LPARAM) -> F::LRESULT {
    unsafe { W::DefWindowProcW(h, msg, w, l) }
}

/// A window of the system that is destroyed with this.
struct Own(F::HWND);

impl Drop for Own {
    fn drop(&mut self) {
        unsafe { W::DestroyWindow(self.0) };
    }
}

fn window(class: &str, more: u32, at: [i32; 4], does: W::WNDPROC) -> Result<Own, String> {
    unsafe {
        let (name, m) = (wide(class), GetModuleHandleW(null()));
        let c = W::WNDCLASSEXW { cbSize: size_of::<W::WNDCLASSEXW>() as u32, lpfnWndProc: does, hInstance: m, lpszClassName: name.as_ptr(), ..std::mem::zeroed() };
        W::RegisterClassExW(&c);
        let style = W::WS_EX_LAYERED | W::WS_EX_NOACTIVATE | W::WS_EX_TOPMOST | W::WS_EX_TOOLWINDOW | more;
        let h = W::CreateWindowExW(style, name.as_ptr(), wide("Umodo over the screen").as_ptr(), W::WS_POPUP, at[0], at[1], at[2] - at[0], at[3] - at[1], null_mut(), null_mut(), m, null());
        if h.is_null() { Err(error("A window over the screen can't be made")) } else { Ok(Own(h)) }
    }
}

pub struct Glass {
    surface: wgpu::Surface<'static>,
    /// What the graphics card paints on, as long as the window is there.
    _paper: (C::IDCompositionVisual, C::IDCompositionTarget, C::IDCompositionDevice),
    seen: Own,
    catch: Own,
    /// The part of the desktop that it covers, in pixels: left, top, right, bottom. And how many of them a point has.
    pub at: [i32; 4],
    pub scale: f32,
    pub events: Vec<Event>,
    mods: Modifiers,
    /// Where it takes the mouse.
    shape: Option<Vec<[i32; 4]>>,
    pub hidden: bool,
    shown: bool,
    /// The mouse is on it.
    pub inside: bool,
    /// Somebody has dragged it to where it is.
    pub moved: bool,
}

impl Drop for Glass {
    fn drop(&mut self) {
        self.grip(false);
    }
}

impl Glass {
    pub fn new(render: &RenderState, bell: &Teller, at: [i32; 4], scale: f32) -> Result<Glass, String> {
        BELL.with(|b| *b.borrow_mut() = Some(bell.clone()));
        let seen = window(SEEN, W::WS_EX_NOREDIRECTIONBITMAP | W::WS_EX_TRANSPARENT, at, Some(on_seen))?;
        let catch = window(Over::CLASS, 0, at, Some(on_catch))?;
        unsafe {
            W::SetLayeredWindowAttributes(seen.0, 0, 255, W::LWA_ALPHA);
            // There for the mouse, and nobody can see it.
            W::SetLayeredWindowAttributes(catch.0, 0, 1, W::LWA_ALPHA);
        }
        let paper = || unsafe {
            let d: C::IDCompositionDevice = C::DCompositionCreateDevice2(None)?;
            let t = d.CreateTargetForHwnd(windows::Win32::Foundation::HWND(seen.0), true)?;
            let v = d.CreateVisual()?;
            t.SetRoot(&v)?;
            windows::core::Result::Ok((v, t, d))
        };
        let paper = paper().map_err(|e| format!("The screen can't be painted on: {e}"))?;
        let surface = unsafe { render.instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(paper.0.as_raw())) }.map_err(|e| e.to_string())?;
        let g = Glass { surface, _paper: paper, seen, catch, at, scale, events: vec![], mods: Modifiers::NONE, shape: None, hidden: false, shown: false, inside: false, moved: false };
        g.set_up(render);
        unsafe { g._paper.2.Commit() }.map_err(|e| e.to_string())?;
        Ok(g)
    }

    fn set_up(&self, render: &RenderState) {
        let [w, h] = self.pixels();
        self.surface.configure(&render.device, &wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: render.target_format,
            width: w,
            height: h,
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 1,
            alpha_mode: wgpu::CompositeAlphaMode::PreMultiplied,
            view_formats: vec![],
            color_space: Default::default(),
        });
    }

    /// Whether the left button drags it.
    pub fn grip(&self, on: bool) {
        let h = self.id();
        GRIPS.with(|g| {
            let mut g = g.borrow_mut();
            match g.iter().position(|g| g.0 == h) {
                Some(n) if !on => drop(g.remove(n)),
                None if on => g.push((h, Grip { seen: self.seen(), from: None })),
                _ => (),
            }
        });
    }

    /// Puts it somewhere else, as large as it is.
    pub fn go(&mut self, at: [i32; 4]) {
        [self.seen.0, self.catch.0].into_iter().for_each(|h| put(h, at[0], at[1]));
        self.at = at;
    }

    /// The window that is seen.
    pub fn seen(&self) -> isize {
        self.seen.0 as isize
    }

    pub fn pixels(&self) -> [u32; 2] {
        [(self.at[2] - self.at[0]).max(1) as u32, (self.at[3] - self.at[1]).max(1) as u32]
    }

    /// Its size in points.
    pub fn size(&self) -> egui::Vec2 {
        let [w, h] = self.pixels();
        vec2(w as f32, h as f32) / self.scale
    }

    /// Recordings of the screen leave it out, or show it.
    pub fn hide(&mut self, hidden: bool) {
        if hidden != self.hidden {
            self.hidden = hidden;
            unsafe { W::SetWindowDisplayAffinity(self.seen.0, if hidden { W::WDA_EXCLUDEFROMCAPTURE } else { W::WDA_NONE }) };
        }
    }

    /// Above the other windows that stay on top.
    pub fn raise(&self) {
        for h in [self.seen.0, self.catch.0] {
            unsafe { W::SetWindowPos(h, W::HWND_TOPMOST, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE) };
        }
    }

    /// Something that the app says about the keys or the mouse. They come from it, since this window never gets the keyboard.
    pub fn told(&mut self, e: Event) {
        match &e {
            Event::Key { modifiers, .. } | Event::PointerButton { modifiers, .. } => self.mods = *modifiers,
            Event::ModifiersChanged(m) => self.mods = *m,
            _ => (),
        }
        self.heard(e);
    }

    fn heard(&mut self, e: Event) {
        if matches!((&e, self.events.last()), (Event::PointerMoved(_), Some(Event::PointerMoved(_)))) {
            self.events.pop();
        }
        self.events.push(e);
    }

    /// What the mouse did in these windows since the last time. True for each that has something new.
    pub fn mouse<'a>(all: impl Iterator<Item = &'a mut Glass>) -> Vec<isize> {
        let did = DID.with(|q| std::mem::take(&mut *q.borrow_mut()));
        let mut new = vec![];
        if did.is_empty() {
            return new;
        }
        for g in all {
            let h = g.catch.0 as isize;
            let (k, mods) = (g.scale, g.mods);
            let at = |x: f32, y: f32| pos2(x / k, y / k);
            for (_, d) in did.iter().filter(|d| d.0 == h) {
                let e = match *d {
                    Did::Moved => {
                        (g.at, g.moved) = (place(g.catch.0), true);
                        Event::PointerGone
                    }
                    Did::Move(x, y) => Event::PointerMoved(at(x, y)),
                    Did::Leave => Event::PointerGone,
                    Did::Button(button, pressed, x, y) => Event::PointerButton { pos: at(x, y), button, pressed, modifiers: mods },
                    Did::Wheel(x, y) => Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(x, y), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: mods },
                };
                g.inside = !matches!(d, Did::Leave | Did::Moved);
                g.heard(e);
                new.push(h);
            }
        }
        new.dedup();
        new
    }

    pub fn id(&self) -> isize {
        self.catch.0 as isize
    }

    /// It takes the mouse here, and nowhere else.
    pub fn take(&mut self, all: &[Rect]) {
        let px = |v: f32| (v * self.scale).round() as i32;
        let shape: Vec<[i32; 4]> = all.iter().filter(|r| r.is_positive()).map(|r| [px(r.min.x), px(r.min.y), px(r.max.x), px(r.max.y)]).collect();
        if self.shape.as_ref() == Some(&shape) {
            return;
        }
        unsafe {
            let sum = G::CreateRectRgn(0, 0, 0, 0);
            for r in &shape {
                let one = G::CreateRectRgn(r[0], r[1], r[2], r[3]);
                G::CombineRgn(sum, sum, one, G::RGN_OR);
                G::DeleteObject(one);
            }
            // The system owns the region from now on.
            W::ShowWindow(self.catch.0, if shape.is_empty() { W::SW_HIDE } else { W::SW_SHOWNOACTIVATE });
            G::SetWindowRgn(self.catch.0, sum, 0);
        }
        self.shape = Some(shape);
    }

    /// Paints what is to be seen. The textures have to be there already.
    pub fn paint(&mut self, render: &RenderState, what: &[ClippedPrimitive]) {
        let frame = match self.surface.get_current_texture() {
            Got::Success(f) | Got::Suboptimal(f) => f,
            _ => {
                self.set_up(render);
                match self.surface.get_current_texture() {
                    Got::Success(f) | Got::Suboptimal(f) => f,
                    _ => return,
                }
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let screen = ScreenDescriptor { size_in_pixels: self.pixels(), pixels_per_point: self.scale };
        let mut to = render.device.create_command_encoder(&Default::default());
        let more = render.renderer.write().update_buffers(&render.device, &render.queue, &mut to, what, &screen);
        {
            let target = wgpu::RenderPassColorAttachment { view: &view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store }, depth_slice: None };
            let pass = to.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(target)], ..Default::default() });
            render.renderer.read().render(&mut pass.forget_lifetime(), what, &screen);
        }
        render.queue.submit(more.into_iter().chain([to.finish()]));
        render.queue.present(frame);
        if !self.shown {
            self.shown = true;
            unsafe { W::ShowWindow(self.seen.0, W::SW_SHOWNOACTIVATE) };
            self.raise();
        }
    }
}

/// The cursor while the mouse is on one of these windows.
pub fn set_cursor(icon: CursorIcon) {
    use CursorIcon as I;
    let name = match icon {
        I::PointingHand => W::IDC_HAND,
        I::Text | I::VerticalText => W::IDC_IBEAM,
        I::Crosshair | I::Cell => W::IDC_CROSS,
        I::Move | I::AllScroll | I::Grab | I::Grabbing => W::IDC_SIZEALL,
        I::NoDrop | I::NotAllowed => W::IDC_NO,
        I::Help => W::IDC_HELP,
        I::Progress => W::IDC_APPSTARTING,
        I::Wait => W::IDC_WAIT,
        I::ResizeHorizontal | I::ResizeColumn | I::ResizeEast | I::ResizeWest => W::IDC_SIZEWE,
        I::ResizeVertical | I::ResizeRow | I::ResizeNorth | I::ResizeSouth => W::IDC_SIZENS,
        I::ResizeNeSw | I::ResizeNorthEast | I::ResizeSouthWest => W::IDC_SIZENESW,
        I::ResizeNwSe | I::ResizeNorthWest | I::ResizeSouthEast => W::IDC_SIZENWSE,
        _ => W::IDC_ARROW,
    };
    let c = if icon == I::None { null_mut() } else { unsafe { W::LoadCursorW(null_mut(), name) } };
    if CURSOR.replace(c) != c {
        unsafe { W::SetCursor(c) };
    }
}
