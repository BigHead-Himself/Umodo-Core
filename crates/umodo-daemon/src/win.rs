//! The Windows side of the daemon: the low-level keyboard and mouse hooks,
//! the menu window at the cursor that never takes the focus, reading the
//! active window, and sending keys and text.
//!
//! Everything runs on one thread with a message loop: the hooks are called
//! on it, the menu window belongs to it, and the hooks hand their findings
//! over as thread messages, so the hook functions return at once.

use crate::draw::Picture;
use crate::hotkey::{Key, KeyEvent, Matcher, Trigger};
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::Graphics::Gdi as G;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading as T;
use windows_sys::Win32::UI::HiDpi as D;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

/// Marks the keys Umodo sends itself, so that the hook lets them pass.
const OURS: usize = 0x554D_4F44;

/// Thread messages from the hooks to the loop.
const WM_HOTKEY_FIRED: u32 = W::WM_APP + 1;
const WM_MENU_KEY: u32 = W::WM_APP + 2;
const WM_MENU_CLOSE: u32 = W::WM_APP + 3;
const WM_SEND_KEYS: u32 = W::WM_APP + 4;
/// Posted by other threads to wake the loop (a doo has finished).
pub const WM_WAKE: u32 = W::WM_APP + 5;
const WM_MOUSELEAVE: u32 = 0x02A3;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Makes the program aware of each screen's scaling, so that positions are
/// real pixels. Call once at the start.
pub fn dpi_aware() {
    unsafe {
        D::SetProcessDpiAwarenessContext(D::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn thread_id() -> u32 {
    unsafe { T::GetCurrentThreadId() }
}

/// Wakes the loop of a thread that runs `run` or `pump`.
pub fn wake(thread: u32) {
    unsafe {
        W::PostThreadMessageW(thread, WM_WAKE, 0, 0);
    }
}

/// Ends the loop of a thread that runs `run` or `pump`.
pub fn quit(thread: u32) {
    unsafe {
        W::PostThreadMessageW(thread, W::WM_QUIT, 0, 0);
    }
}

// ----- the active window ---------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub class: String,
    pub pid: u32,
    /// The program's file name, as "notepad.exe", and its full path.
    pub exe: Option<String>,
    pub path: Option<String>,
    /// Left, top, right, bottom on the screen, in pixels.
    pub rect: [i32; 4],
}

/// The window the user is working in.
pub fn active_window() -> Option<WindowInfo> {
    let h = unsafe { W::GetForegroundWindow() };
    (!h.is_null()).then(|| window_info(h as isize)).flatten()
}

pub fn window_info(hwnd: isize) -> Option<WindowInfo> {
    let h = hwnd as F::HWND;
    if unsafe { W::IsWindow(h) } == 0 {
        return None;
    }
    let mut buf = [0u16; 512];
    let n = unsafe { W::GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    let n = unsafe { W::GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    let mut pid = 0u32;
    unsafe { W::GetWindowThreadProcessId(h, &mut pid) };
    let mut r = F::RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { W::GetWindowRect(h, &mut r) };
    let path = process_path(pid);
    let exe = path.as_ref().and_then(|p| std::path::Path::new(p).file_name()).map(|n| n.to_string_lossy().into_owned());
    Some(WindowInfo { hwnd, title, class, pid, exe, path, rect: [r.left, r.top, r.right, r.bottom] })
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = T::OpenProcess(T::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = T::QueryFullProcessImageNameW(p, T::PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut size);
        F::CloseHandle(p);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..size as usize]))
    }
}

// ----- sending keys and text ----------------------------------------------------------

fn key_input(vk: u16, scan: u16, flags: u32, extra: usize) -> K::INPUT {
    K::INPUT { r#type: K::INPUT_KEYBOARD, Anonymous: K::INPUT_0 { ki: K::KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: extra } } }
}

fn send(inputs: &[K::INPUT]) -> u32 {
    if inputs.is_empty() {
        return 0;
    }
    unsafe { K::SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<K::INPUT>() as i32) }
}

/// Sends keys going down (true) or up, as if typed. `ours` marks them so that
/// the hook lets them pass; tests send keys that are not marked. Returns how
/// many went out (0 when the system blocks it, as on the locked screen).
pub fn send_keys(keys: &[(Key, bool)], ours: bool) -> u32 {
    let extended = |vk: u16| matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0xA3 | 0xA5);
    let inputs: Vec<K::INPUT> = keys
        .iter()
        .map(|(k, down)| {
            let scan = unsafe { K::MapVirtualKeyW(k.0 as u32, K::MAPVK_VK_TO_VSC) } as u16;
            let mut flags = if *down { 0 } else { K::KEYEVENTF_KEYUP };
            if extended(k.0) {
                flags |= K::KEYEVENTF_EXTENDEDKEY;
            }
            key_input(k.0, scan, flags, if ours { OURS } else { 0 })
        })
        .collect();
    send(&inputs)
}

/// Types text into the window that has the keyboard, whatever the keyboard
/// layout. The hook lets these keys pass.
pub fn send_text(text: &str) -> u32 {
    let mut inputs = Vec::new();
    for unit in text.encode_utf16() {
        inputs.push(key_input(0, unit, K::KEYEVENTF_UNICODE, OURS));
        inputs.push(key_input(0, unit, K::KEYEVENTF_UNICODE | K::KEYEVENTF_KEYUP, OURS));
    }
    send(&inputs)
}

// ----- the hooks ---------------------------------------------------------------------

/// What the hooks hand to the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookMsg {
    /// A hotkey fired, by its place in the list given to `Hooks::install`.
    Hotkey(usize),
    /// A key meant for the open menu. `repeat`: the key is held down.
    MenuKey { key: Key, shift: bool, repeat: bool },
    /// The menu should close: a click outside it, or a key it does not use.
    MenuClose,
    /// Keys are waiting to be sent: take them with `take_sends`.
    SendKeys,
    /// Another thread woke the loop.
    Wake,
}

struct OpenMenu {
    keys: HashSet<u16>,
    rect: [i32; 4],
}

struct HookState {
    matcher: Matcher,
    thread: u32,
    menu: Option<OpenMenu>,
    /// Keys held down, as typed.
    down: HashSet<u16>,
    /// Keys whose going down the menu took: their repeats and going up go to it too.
    taken: HashSet<u16>,
    sends: Vec<(Key, bool)>,
    fired_at: Option<Instant>,
}

impl HookState {
    fn post(&self, msg: u32, w: usize, l: isize) {
        unsafe {
            W::PostThreadMessageW(self.thread, msg, w, l);
        }
    }

    /// Whether the key event goes no further.
    fn key(&mut self, key: Key, down: bool, injected: bool) -> bool {
        if injected && !self.matcher.accept_injected {
            return false;
        }
        let event = KeyEvent { key, down, injected };
        if !down {
            self.down.remove(&key.0);
            if self.taken.remove(&key.0) {
                return true;
            }
            return self.apply(event);
        }
        let repeat = !self.down.insert(key.0);
        let shift = [0x10, 0xA0, 0xA1].iter().any(|c| self.down.contains(c));
        if self.taken.contains(&key.0) {
            if self.menu.is_some() {
                self.post(WM_MENU_KEY, key.0 as usize, shift as isize | 2);
            }
            return true;
        }
        if let Some(menu) = &self.menu {
            if !repeat && !key.is_modifier() {
                if menu.keys.contains(&key.0) {
                    self.taken.insert(key.0);
                    self.post(WM_MENU_KEY, key.0 as usize, shift as isize);
                    return true;
                }
                // A key the menu does not use closes it and does its own job.
                self.menu = None;
                self.post(WM_MENU_CLOSE, 0, 0);
            }
        }
        self.apply(event)
    }

    fn apply(&mut self, event: KeyEvent) -> bool {
        let v = self.matcher.feed(event);
        if let Some(i) = v.fired {
            self.fired_at = Some(Instant::now());
            self.post(WM_HOTKEY_FIRED, i, 0);
        }
        if !v.send.is_empty() {
            self.sends.extend(v.send);
            self.post(WM_SEND_KEYS, 0, 0);
        }
        v.swallow
    }
}

thread_local! {
    static HOOK: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if code == W::HC_ACTION as i32 {
        let k = unsafe { &*(lparam as *const W::KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != OURS {
            let down = matches!(wparam as u32, W::WM_KEYDOWN | W::WM_SYSKEYDOWN);
            let injected = k.flags & W::LLKHF_INJECTED != 0;
            // Should the state be busy (it never is), the key passes.
            let swallow = HOOK.with(|h| h.try_borrow_mut().ok().and_then(|mut h| h.as_mut().map(|s| s.key(Key(k.vkCode as u16), down, injected))).unwrap_or(false));
            if swallow {
                return 1;
            }
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    if code == W::HC_ACTION as i32 && matches!(wparam as u32, W::WM_LBUTTONDOWN | W::WM_RBUTTONDOWN | W::WM_MBUTTONDOWN) {
        let m = unsafe { &*(lparam as *const W::MSLLHOOKSTRUCT) };
        HOOK.with(|h| {
            if let Ok(mut h) = h.try_borrow_mut() {
                if let Some(s) = h.as_mut() {
                    let outside = s.menu.as_ref().is_some_and(|menu| {
                        let [l, t, r, b] = menu.rect;
                        !(m.pt.x >= l && m.pt.x < r && m.pt.y >= t && m.pt.y < b)
                    });
                    if outside {
                        s.menu = None;
                        s.post(WM_MENU_CLOSE, 0, 0);
                    }
                }
            }
        });
    }
    unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
}

/// The keyboard and mouse hooks of this thread. The thread must run `run` or
/// `pump`; the hooks are removed when this is dropped.
pub struct Hooks {
    keyboard: W::HHOOK,
    mouse: W::HHOOK,
}

impl Hooks {
    /// `accept_injected`: let keys sent by other programs fire hotkeys
    /// (for tests). Keys Umodo sends itself never do.
    pub fn install(triggers: Vec<Trigger>, accept_injected: bool) -> Result<Hooks, String> {
        let mut matcher = Matcher::new(triggers);
        matcher.accept_injected = accept_injected;
        let state = HookState { matcher, thread: thread_id(), menu: None, down: HashSet::new(), taken: HashSet::new(), sends: Vec::new(), fired_at: None };
        HOOK.with(|h| *h.borrow_mut() = Some(state));
        unsafe {
            let module = GetModuleHandleW(null());
            let keyboard = W::SetWindowsHookExW(W::WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
            if keyboard.is_null() {
                return Err(format!("the keyboard hook could not be installed (error {})", F::GetLastError()));
            }
            let mouse = W::SetWindowsHookExW(W::WH_MOUSE_LL, Some(mouse_proc), module, 0);
            if mouse.is_null() {
                W::UnhookWindowsHookEx(keyboard);
                return Err(format!("the mouse hook could not be installed (error {})", F::GetLastError()));
            }
            Ok(Hooks { keyboard, mouse })
        }
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        unsafe {
            W::UnhookWindowsHookEx(self.keyboard);
            W::UnhookWindowsHookEx(self.mouse);
        }
        HOOK.with(|h| *h.borrow_mut() = None);
    }
}

/// Tells the hooks that a menu is open: the keys it takes, and where it is on
/// the screen (a click outside closes it).
pub fn menu_opened(keys: impl IntoIterator<Item = Key>, rect: [i32; 4]) {
    HOOK.with(|h| {
        if let Some(s) = h.borrow_mut().as_mut() {
            s.menu = Some(OpenMenu { keys: keys.into_iter().map(|k| k.0).collect(), rect });
        }
    });
}

pub fn menu_closed() {
    HOOK.with(|h| {
        if let Some(s) = h.borrow_mut().as_mut() {
            s.menu = None;
        }
    });
}

/// The keys the hooks want sent (a prefix key alone, the mask key).
pub fn take_sends() -> Vec<(Key, bool)> {
    HOOK.with(|h| h.borrow_mut().as_mut().map(|s| std::mem::take(&mut s.sends)).unwrap_or_default())
}

/// When the last hotkey fired, as the hook saw it.
pub fn fired_at() -> Option<Instant> {
    HOOK.with(|h| h.borrow().as_ref().and_then(|s| s.fired_at))
}

// ----- the menu window -------------------------------------------------------------------

/// What happens on the menu window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupEvent {
    Hover(Option<usize>),
    Choose(usize),
}

/// Something for the loop: from the hooks, or from the menu window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Hook(HookMsg),
    Popup(PopupEvent),
}

struct PopupData {
    hwnd: isize,
    items: Vec<[f32; 4]>,
    hover: Option<usize>,
    tracking: bool,
}

thread_local! {
    static POPUPS: RefCell<Vec<PopupData>> = const { RefCell::new(Vec::new()) };
    static EVENTS: RefCell<VecDeque<PopupEvent>> = const { RefCell::new(VecDeque::new()) };
}

const CLASS: &str = "UmodoMenu";

fn register_class() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| unsafe {
        let name = wide(CLASS);
        let class = W::WNDCLASSEXW {
            cbSize: std::mem::size_of::<W::WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(popup_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: null_mut(),
            hCursor: W::LoadCursorW(null_mut(), W::IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name.as_ptr(),
            hIconSm: null_mut(),
        };
        W::RegisterClassExW(&class);
    });
}

fn with_popup<R>(hwnd: F::HWND, f: impl FnOnce(&mut PopupData) -> R) -> Option<R> {
    POPUPS.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.iter_mut().find(|d| d.hwnd == hwnd as isize).map(f)))
}

fn push_event(e: PopupEvent) {
    EVENTS.with(|q| q.borrow_mut().push_back(e));
}

unsafe extern "system" fn popup_proc(hwnd: F::HWND, msg: u32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
    let point = || ((lparam & 0xFFFF) as i16 as f32, ((lparam >> 16) & 0xFFFF) as i16 as f32);
    let item_at = |d: &PopupData, (x, y): (f32, f32)| d.items.iter().position(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]);
    match msg {
        // Clicked, the menu stays out of the way: the app keeps the focus.
        W::WM_MOUSEACTIVATE => return W::MA_NOACTIVATE as F::LRESULT,
        W::WM_MOUSEMOVE => {
            let p = point();
            let changed = with_popup(hwnd, |d| {
                if !d.tracking {
                    let mut t = K::TRACKMOUSEEVENT { cbSize: std::mem::size_of::<K::TRACKMOUSEEVENT>() as u32, dwFlags: K::TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe { K::TrackMouseEvent(&mut t) };
                    d.tracking = true;
                }
                let now = item_at(d, p);
                (now != d.hover).then(|| {
                    d.hover = now;
                    now
                })
            });
            if let Some(Some(h)) = changed {
                push_event(PopupEvent::Hover(h));
            }
            return 0;
        }
        WM_MOUSELEAVE => {
            let changed = with_popup(hwnd, |d| {
                d.tracking = false;
                d.hover.take().is_some()
            });
            if changed == Some(true) {
                push_event(PopupEvent::Hover(None));
            }
            return 0;
        }
        W::WM_LBUTTONUP => {
            let p = point();
            if let Some(Some(i)) = with_popup(hwnd, |d| item_at(d, p)) {
                push_event(PopupEvent::Choose(i));
            }
            return 0;
        }
        _ => {}
    }
    unsafe { W::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A window for menus: always on top, never the active window, no taskbar
/// button, see-through where the picture is.
pub struct Popup {
    hwnd: F::HWND,
    at: (i32, i32),
    size: (i32, i32),
}

impl Popup {
    pub fn new() -> Result<Popup, String> {
        register_class();
        let class = wide(CLASS);
        let title = wide("Umodo menu");
        let ex = W::WS_EX_LAYERED | W::WS_EX_NOACTIVATE | W::WS_EX_TOPMOST | W::WS_EX_TOOLWINDOW;
        let hwnd = unsafe { W::CreateWindowExW(ex, class.as_ptr(), title.as_ptr(), W::WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null()) };
        if hwnd.is_null() {
            return Err(format!("the menu window could not be made (error {})", unsafe { F::GetLastError() }));
        }
        POPUPS.with(|p| p.borrow_mut().push(PopupData { hwnd: hwnd as isize, items: Vec::new(), hover: None, tracking: false }));
        Ok(Popup { hwnd, at: (0, 0), size: (0, 0) })
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd as isize
    }

    /// Shows the picture with its top left corner at `at` (screen pixels),
    /// or draws it again where it is.
    pub fn show(&mut self, pic: &Picture, at: (i32, i32)) {
        unsafe {
            let screen = G::GetDC(null_mut());
            let mem = G::CreateCompatibleDC(screen);
            let mut info: G::BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<G::BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = pic.width;
            info.bmiHeader.biHeight = -pic.height; // rows from the top
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = G::BI_RGB;
            let mut bits: *mut core::ffi::c_void = null_mut();
            let dib = G::CreateDIBSection(mem, &info, G::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if !dib.is_null() && !bits.is_null() {
                std::ptr::copy_nonoverlapping(pic.pixels.as_ptr(), bits as *mut u8, pic.pixels.len());
                let old = G::SelectObject(mem, dib);
                let blend = G::BLENDFUNCTION { BlendOp: G::AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: G::AC_SRC_ALPHA as u8 };
                let dst = F::POINT { x: at.0, y: at.1 };
                let size = F::SIZE { cx: pic.width, cy: pic.height };
                let src = F::POINT { x: 0, y: 0 };
                W::UpdateLayeredWindow(self.hwnd, screen, &dst, &size, mem, &src, 0, &blend, W::ULW_ALPHA);
                G::SelectObject(mem, old);
                G::DeleteObject(dib);
            }
            G::DeleteDC(mem);
            G::ReleaseDC(null_mut(), screen);
            if W::IsWindowVisible(self.hwnd) == 0 {
                W::SetWindowPos(self.hwnd, W::HWND_TOPMOST, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE | W::SWP_SHOWWINDOW);
            }
        }
        self.at = at;
        self.size = (pic.width, pic.height);
        let items = pic.items.clone();
        with_popup(self.hwnd, |d| d.items = items);
    }

    pub fn hide(&mut self) {
        unsafe { W::ShowWindow(self.hwnd, W::SW_HIDE) };
        with_popup(self.hwnd, |d| {
            d.hover = None;
            d.tracking = false;
        });
    }

    pub fn visible(&self) -> bool {
        unsafe { W::IsWindowVisible(self.hwnd) != 0 }
    }

    /// Left, top, right, bottom on the screen.
    pub fn rect(&self) -> [i32; 4] {
        [self.at.0, self.at.1, self.at.0 + self.size.0, self.at.1 + self.size.1]
    }

    /// The window's extended style bits.
    pub fn ex_style(&self) -> u32 {
        unsafe { W::GetWindowLongPtrW(self.hwnd, W::GWL_EXSTYLE) as u32 }
    }

    /// Posts a click of the main button at a point of the window, as the
    /// system would deliver it, without moving the real pointer.
    pub fn post_click(&self, x: i32, y: i32) {
        let l = ((y as isize & 0xFFFF) << 16) | (x as isize & 0xFFFF);
        unsafe {
            W::PostMessageW(self.hwnd, W::WM_MOUSEMOVE, 0, l);
            W::PostMessageW(self.hwnd, W::WM_LBUTTONDOWN, 1, l);
            W::PostMessageW(self.hwnd, W::WM_LBUTTONUP, 0, l);
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        let h = self.hwnd as isize;
        POPUPS.with(|p| p.borrow_mut().retain(|d| d.hwnd != h));
        unsafe { W::DestroyWindow(self.hwnd) };
    }
}

pub fn foreground() -> isize {
    unsafe { W::GetForegroundWindow() as isize }
}

pub fn cursor() -> (i32, i32) {
    let mut p = F::POINT { x: 0, y: 0 };
    unsafe { W::GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Pixels per point on the screen at this point (1.5 at 150%).
pub fn scale_at(p: (i32, i32)) -> f32 {
    unsafe {
        let mon = G::MonitorFromPoint(F::POINT { x: p.0, y: p.1 }, G::MONITOR_DEFAULTTONEAREST);
        let (mut x, mut y) = (96u32, 96u32);
        D::GetDpiForMonitor(mon, D::MDT_EFFECTIVE_DPI, &mut x, &mut y);
        x as f32 / 96.0
    }
}

/// Where to put a menu picture so that the menu's corner sits at the point,
/// kept inside the work area of that screen (clear of the taskbar).
pub fn place(pic: &Picture, p: (i32, i32)) -> (i32, i32) {
    let (mx, my) = (pic.panel[0] as i32, pic.panel[1] as i32);
    let (pw, ph) = (pic.panel[2] as i32, pic.panel[3] as i32);
    let work = unsafe {
        let mon = G::MonitorFromPoint(F::POINT { x: p.0, y: p.1 }, G::MONITOR_DEFAULTTONEAREST);
        let mut info: G::MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<G::MONITORINFO>() as u32;
        G::GetMonitorInfoW(mon, &mut info);
        info.rcWork
    };
    let mut x = p.0 + 2;
    let mut y = p.1 + 2;
    if x + pw > work.right {
        x = (p.0 - pw - 2).max(work.left);
    }
    if y + ph > work.bottom {
        y = (work.bottom - ph).max(work.top);
    }
    (x - mx, y - my)
}

// ----- the loop ------------------------------------------------------------------------------

fn hook_msg(msg: &W::MSG) -> Option<HookMsg> {
    if !msg.hwnd.is_null() {
        return None;
    }
    Some(match msg.message {
        WM_HOTKEY_FIRED => HookMsg::Hotkey(msg.wParam),
        WM_MENU_KEY => HookMsg::MenuKey { key: Key(msg.wParam as u16), shift: msg.lParam & 1 != 0, repeat: msg.lParam & 2 != 0 },
        WM_MENU_CLOSE => HookMsg::MenuClose,
        WM_SEND_KEYS => HookMsg::SendKeys,
        WM_WAKE => HookMsg::Wake,
        _ => return None,
    })
}

/// Handles one message; false when the loop should end.
fn handle(msg: &W::MSG, f: &mut impl FnMut(Event) -> bool) -> bool {
    if msg.message == W::WM_QUIT {
        return false;
    }
    if let Some(m) = hook_msg(msg) {
        if !f(Event::Hook(m)) {
            return false;
        }
    } else {
        unsafe {
            W::TranslateMessage(msg);
            W::DispatchMessageW(msg);
        }
    }
    while let Some(e) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
        if !f(Event::Popup(e)) {
            return false;
        }
    }
    true
}

/// The message loop: runs until `f` returns false or `quit` is called.
pub fn run(mut f: impl FnMut(Event) -> bool) {
    let mut msg: W::MSG = unsafe { std::mem::zeroed() };
    loop {
        let got = unsafe { W::GetMessageW(&mut msg, null_mut(), 0, 0) };
        if got <= 0 || !handle(&msg, &mut f) {
            return;
        }
    }
}

/// The message loop for at most `timeout`; false if it ran out of time.
pub fn pump(timeout: Duration, mut f: impl FnMut(Event) -> bool) -> bool {
    let end = Instant::now() + timeout;
    let mut msg: W::MSG = unsafe { std::mem::zeroed() };
    loop {
        while unsafe { W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_REMOVE) } != 0 {
            if !handle(&msg, &mut f) {
                return true;
            }
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        unsafe { W::MsgWaitForMultipleObjects(0, null(), 0, left.as_millis().min(50) as u32, W::QS_ALLINPUT) };
    }
}
