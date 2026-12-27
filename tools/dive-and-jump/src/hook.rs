//! Windows: the two keys for dragging, seen before any other program sees them.
//!
//! A program with a hook of its own, such as AutoHotkey, can keep a key to itself, and then no window ever gets it.
//! Windows asks the hook that was set last first. So this one is set again each second while the window is in front,
//! and AutoHotkey, started later or reloaded, only gets ahead of it for that long.
//!
//! What to do with the input is decided in `hold.rs`, the same as in the Linux helper. Whatever isn't a drag is handed
//! on in its order, so that the hotkeys of the other program go on working: a key that was held back is sent again.
//! Input for other windows isn't looked at.

use crate::hold::{Button, ESC, GRAVE, Holding, In, Out};
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Marks what is sent from here ("umod"), so that it isn't looked at twice.
const MINE: usize = 0x756D_6F64;
/// Added to the codes of ordinary keys, so that none of them is taken for one of the keys `hold.rs` knows.
const OTHER: u16 = 1000;

struct State {
    hold: Holding,
    /// Keys that are down, to tell a press from a repeat.
    down: Vec<u16>,
    /// Buttons that went down on something else than the content of the window.
    elsewhere: Vec<Button>,
    /// What the key left of 1 is on this keyboard.
    grave: u16,
    out: Sender<Out>,
    start: Instant,
}

thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

/// Sets the hooks, on a thread of their own: Windows waits for them with every key, so nothing may be drawn there.
/// What comes out is what the window has to do.
pub fn listen() -> Option<Receiver<Out>> {
    hear_keys();
    let (out, inbox) = channel();
    let (tell, told) = channel();
    std::thread::spawn(move || {
        STATE.set(Some(State { hold: Holding::default(), down: vec![], elsewhere: vec![], grave: VK_OEM_3, out, start: Instant::now() }));
        let mut hooks = set();
        let _ = tell.send(hooks.is_some());
        if hooks.is_none() {
            return;
        }
        unsafe {
            SetTimer(std::ptr::null_mut(), 0, 1000, None);
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                let busy = STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.hold.holds_mouse()));
                if m.message == WM_TIMER && !busy && ours(GetForegroundWindow()) {
                    // First the new ones, then the old ones go, so that nothing slips through.
                    if let Some(new) = set() {
                        for h in hooks.replace(new).into_iter().flatten() {
                            UnhookWindowsHookEx(h);
                        }
                    }
                }
            }
        }
    });
    told.recv().unwrap_or(false).then_some(inbox)
}

/// winit asks for raw input from the keyboard. While a window of such a program is in front, Windows skips its keyboard
/// hook, and with it every hook that was set before it, so that no hotkey of any program works. The keys of the window
/// don't come from raw input, so it can go. The mouse has no such trouble.
fn hear_keys() {
    let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_REMOVE, hwndTarget: std::ptr::null_mut() };
    unsafe { RegisterRawInputDevices(&keyboard, 1, size_of::<RAWINPUTDEVICE>() as u32) };
}

fn set() -> Option<[HHOOK; 2]> {
    unsafe {
        let me = GetModuleHandleW(std::ptr::null());
        let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), me, 0);
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), me, 0);
        if keys.is_null() || mouse.is_null() {
            for h in [keys, mouse].into_iter().filter(|h| !h.is_null()) {
                UnhookWindowsHookEx(h);
            }
            return None;
        }
        Some([keys, mouse])
    }
}

fn ours(w: HWND) -> bool {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(w, &mut id) != 0 && id == GetCurrentProcessId() }
}

/// Whether a point of the screen is on the content of the window in front, not on its title bar or on another window.
fn inside(at: POINT) -> bool {
    unsafe {
        let w = GetForegroundWindow();
        let (mut p, mut r) = (at, RECT::default());
        ours(WindowFromPoint(at)) && ScreenToClient(w, &mut p) != 0 && GetClientRect(w, &mut r) != 0 && p.x >= 0 && p.y >= 0 && p.x < r.right && p.y < r.bottom
    }
}

/// `None`: not for this window, or sent by a program that marks what it sends, as AutoHotkey does. Its hotkeys send
/// the key again that they caught, so looking at that would go round in circles.
fn look<T>(injected: bool, mark: usize, f: impl FnOnce(&mut State) -> T) -> Option<T> {
    if injected && mark != 0 {
        return None;
    }
    let front = ours(unsafe { GetForegroundWindow() });
    STATE.with(|s| {
        let mut s = s.try_borrow_mut().ok()?;
        let s = s.as_mut()?;
        if !front {
            // The window lost the keyboard: what was held is forgotten.
            if s.hold.holds_mouse() {
                let _ = s.out.send(Out::End);
            }
            s.hold = Holding::default();
            s.down.clear();
            s.elsewhere.clear();
            return None;
        }
        Some(f(s))
    })
}

/// Says what came of one input. True: it goes on as it is. False: it was held back, or sent again in the right order.
fn answer(input: In, out: Vec<Out>, to: &Sender<Out>, again: &mut Vec<In>) -> bool {
    if out == [Out::Pass(input)] {
        return true;
    }
    for o in out {
        match o {
            Out::Pass(i) => again.push(i),
            Out::Drag { .. } | Out::By(_) | Out::End => drop(to.send(o)),
            Out::Slide(_) | Out::Mask => {}
        }
    }
    false
}

unsafe extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let e = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
    let mut again = vec![];
    let mut grave = VK_OEM_3;
    let goes_on = code != HC_ACTION as i32
        || look(e.flags & LLKHF_INJECTED != 0, e.dwExtraInfo, |s| {
            let k = name(e);
            let v = if wp as u32 == WM_KEYUP || wp as u32 == WM_SYSKEYUP { 0 } else { 1 + s.down.contains(&k) as i32 };
            s.down.retain(|d| *d != k);
            if v != 0 {
                s.down.push(k);
            }
            if k == GRAVE {
                s.grave = e.vkCode as u16;
            }
            grave = s.grave;
            let out = s.hold.step(In::Key(k, v), s.start.elapsed().as_secs_f64());
            answer(In::Key(k, v), out, &s.out, &mut again)
        })
        .unwrap_or(true);
    // Not before the state is free again: Windows asks this hook about what is sent here, too.
    send(&again, e, grave);
    if goes_on { unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) } } else { 1 }
}

unsafe extern "system" fn on_mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let e = unsafe { &*(lp as *const MSLLHOOKSTRUCT) };
    let button = match wp as u32 {
        WM_LBUTTONDOWN => Some(In::Button(Button::Left, true)),
        WM_LBUTTONUP => Some(In::Button(Button::Left, false)),
        WM_RBUTTONDOWN => Some(In::Button(Button::Right, true)),
        WM_RBUTTONUP => Some(In::Button(Button::Right, false)),
        _ => None,
    };
    let mut again = vec![];
    let mut grave = VK_OEM_3;
    let goes_on = code != HC_ACTION as i32
        || (button.is_none() && wp as u32 != WM_MOUSEMOVE)
        || look(e.flags & LLMHF_INJECTED != 0, e.dwExtraInfo, |s| {
            grave = s.grave;
            let now = s.start.elapsed().as_secs_f64();
            match button {
                Some(i @ In::Button(b, down)) => {
                    if down && !inside(e.pt) {
                        s.elsewhere.push(b);
                        return true;
                    }
                    if !down && s.elsewhere.contains(&b) {
                        s.elsewhere.retain(|x| *x != b);
                        return true;
                    }
                    let out = s.hold.step(i, now);
                    answer(i, out, &s.out, &mut again)
                }
                _ => {
                    // The pointer always moves on. At the edge of the screen `pt` lies beyond it, so the way goes on too.
                    let mut was = e.pt;
                    if s.hold.holds_mouse() && unsafe { GetCursorPos(&mut was) } != 0 {
                        let i = In::Move(e.pt.x - was.x, e.pt.y - was.y);
                        let out = s.hold.step(i, now);
                        answer(i, out, &s.out, &mut vec![]);
                    }
                    true
                }
            }
        })
        .unwrap_or(true);
    send(&again, &KBDLLHOOKSTRUCT::default(), grave);
    if goes_on { unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) } } else { 1 }
}

/// The key as `hold.rs` names it: by its place for the two keys, by what it is for the modifiers.
/// Alt counts as an ordinary key here: this demo has no new staks, and Alt with the key left of 1 may be a hotkey.
fn name(e: &KBDLLHOOKSTRUCT) -> u16 {
    let extended = e.flags & LLKHF_EXTENDED != 0;
    match (e.scanCode as u16, e.vkCode as u16) {
        (ESC, _) if !extended => ESC,
        (GRAVE, _) if !extended => GRAVE,
        (_, VK_LCONTROL) => 29,
        (_, VK_RCONTROL) => 97,
        (_, VK_LSHIFT) => 42,
        (_, VK_RSHIFT) => 54,
        (_, VK_LWIN) => 125,
        (_, VK_RWIN) => 126,
        (_, vk) => OTHER + vk,
    }
}

/// Sends input again, in its order. `e` is the key that is being looked at.
fn send(again: &[In], e: &KBDLLHOOKSTRUCT, grave: u16) {
    if again.is_empty() {
        return;
    }
    let all: Vec<INPUT> = again
        .iter()
        .filter_map(|i| match *i {
            In::Key(k, v) => {
                let (vk, scan, extended) = match k {
                    ESC => (VK_ESCAPE, ESC, 0),
                    GRAVE => (grave, GRAVE, 0),
                    _ => (e.vkCode as u16, e.scanCode as u16, if e.flags & LLKHF_EXTENDED != 0 { KEYEVENTF_EXTENDEDKEY } else { 0 }),
                };
                let ki = KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: extended | if v == 0 { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: MINE };
                Some(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } })
            }
            In::Button(b, down) => {
                let flags = match (b, down) {
                    (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
                    (Button::Left, false) => MOUSEEVENTF_LEFTUP,
                    (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                    (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
                    _ => return None,
                };
                Some(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: MINE } } })
            }
            _ => None,
        })
        .collect();
    unsafe { SendInput(all.len() as u32, all.as_ptr(), size_of::<INPUT>() as i32) };
}
