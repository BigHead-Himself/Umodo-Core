//! Windows: whether vkc0, the key left of 1, is held, also when another program keeps it to itself.
//!
//! A hotkey program such as AutoHotkey has a hook that swallows its keys, and then no window ever gets them. Windows asks
//! the hook first that was set last. So this one is set again each second while the window is in front, and hands every key
//! on: it only looks. Keys for other windows aren't looked at.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc::channel};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Where the key is on the keyboard. What is printed on it, and so its code, differs from country to country.
const LEFT_OF_1: u32 = 0x29;

type Held = (Arc<AtomicBool>, egui::Context);

thread_local!(static HELD: RefCell<Option<Held>> = const { RefCell::new(None) });

/// Sets the hook, on a thread of its own: Windows waits for it with every key, so nothing may be drawn there.
pub fn vkc0(ctx: egui::Context) -> Option<Arc<AtomicBool>> {
    hear_keys();
    let held = Arc::new(AtomicBool::new(false));
    let (tell, told) = channel();
    let own = held.clone();
    std::thread::spawn(move || {
        HELD.set(Some((own, ctx)));
        let mut hook = set();
        let _ = tell.send(!hook.is_null());
        if hook.is_null() {
            return;
        }
        unsafe {
            SetTimer(std::ptr::null_mut(), 0, 1000, None);
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                if m.message != WM_TIMER {
                    continue;
                }
                if !in_front() {
                    now(false); // the window lost the keyboard
                    continue;
                }
                // First the new one, then the old one goes, so that nothing slips through.
                let new = set();
                if !new.is_null() {
                    UnhookWindowsHookEx(std::mem::replace(&mut hook, new));
                }
            }
        }
    });
    told.recv().unwrap_or(false).then_some(held)
}

/// winit asks for raw input from the keyboard. While a window of such a program is in front, Windows skips its keyboard
/// hook, and with it every hook that was set before it, so that no hotkey of any program works. The keys of the window
/// don't come from raw input, so it can go.
fn hear_keys() {
    let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_REMOVE, hwndTarget: std::ptr::null_mut() };
    unsafe { RegisterRawInputDevices(&keyboard, 1, size_of::<RAWINPUTDEVICE>() as u32) };
}

fn set() -> HHOOK {
    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), GetModuleHandleW(std::ptr::null()), 0) }
}

fn in_front() -> bool {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut id) != 0 && id == GetCurrentProcessId() }
}

fn now(down: bool) {
    HELD.with_borrow(|h| {
        if let Some((held, ctx)) = h
            && held.swap(down, Ordering::Relaxed) != down
        {
            // The window may never hear of that key.
            ctx.request_repaint();
        }
    });
}

unsafe extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let e = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
    // What AutoHotkey sends is marked, and isn't the hand on the key.
    let sent = e.flags & LLKHF_INJECTED != 0 && e.dwExtraInfo != 0;
    if code == HC_ACTION as i32 && e.scanCode == LEFT_OF_1 && e.flags & LLKHF_EXTENDED == 0 && !sent && in_front() {
        now(e.flags & LLKHF_UP == 0);
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
}
