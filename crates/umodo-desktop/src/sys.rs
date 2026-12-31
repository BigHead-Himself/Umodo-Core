//! What winit doesn't do with windows on Windows, or does in a way that gets in the way of hotkeys.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input as I;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
use windows_sys::Win32::UI::WindowsAndMessaging as W;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

/// What Umodo's own keys carry, so that its hook for hotkeys leaves them alone. As in `umodo-core`.
const OURS: usize = 0x554D_4F44;

pub fn handle(w: &Window) -> Option<isize> {
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// winit asks the system for the raw keys of the keyboard. While a window of a program that does so is in front, the system
/// passes over the program's hook for hotkeys, and none of them ran in Umodo's own windows. Nothing here needs those keys.
pub fn no_raw_keys() {
    let keyboard = I::RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: I::RIDEV_REMOVE, hwndTarget: null_mut() };
    unsafe { I::RegisterRawInputDevices(&keyboard, 1, size_of::<I::RAWINPUTDEVICE>() as u32) };
}

/// Brings a window to the front and gives it the keyboard.
///
/// winit's `focus_window` presses the left Alt key for that, which is as good as a real one to every program that listens
/// to the keyboard: with CapsLock still held from CapsLock+Space, that was the hotkey CapsLock+Left Alt.
pub fn front(w: &Window) {
    let Some(h) = handle(w).map(|h| h as HWND) else { return };
    unsafe {
        if W::IsWindowVisible(h) == 0 || W::IsIconic(h) != 0 || is_front(h) {
            return;
        }
        W::SetForegroundWindow(h);
        if is_front(h) {
            return;
        }
        // The system only lets a program do this that had the last key: one that does nothing.
        let key = |flags| K::INPUT { r#type: K::INPUT_KEYBOARD, Anonymous: K::INPUT_0 { ki: K::KEYBDINPUT { wVk: 0xE8, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: OURS } } };
        let keys = [key(0), key(K::KEYEVENTF_KEYUP)];
        K::SendInput(2, keys.as_ptr(), size_of::<K::INPUT>() as i32);
        W::SetForegroundWindow(h);
        let there = W::GetForegroundWindow();
        if is_front(h) || there.is_null() || W::IsHungAppWindow(there) != 0 {
            return;
        }
        // Or one that shares the keyboard with the program in front.
        let (other, own) = (W::GetWindowThreadProcessId(there, null_mut()), GetCurrentThreadId());
        if other != own && AttachThreadInput(own, other, 1) != 0 {
            W::BringWindowToTop(h);
            W::SetForegroundWindow(h);
            AttachThreadInput(own, other, 0);
        }
    }
}

fn is_front(h: HWND) -> bool {
    unsafe { W::GetForegroundWindow() == h }
}

/// Lets a window belong to another one: it stays above it, and goes away with it when that is put away or destroyed.
pub fn own(w: &Window, owner: Option<&Window>) {
    if let Some(h) = handle(w) {
        unsafe { W::SetWindowLongPtrW(h as HWND, W::GWLP_HWNDPARENT, owner.and_then(handle).unwrap_or(0)) };
    }
}

/// Puts a window among those that stay above all others, or takes it out. Those that it belongs to and those that belong to
/// it leave with it.
pub fn top(w: &Window, on: bool) {
    if let Some(h) = handle(w) {
        unsafe { W::SetWindowPos(h as HWND, if on { W::HWND_TOPMOST } else { W::HWND_NOTOPMOST }, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE | W::SWP_NOOWNERZORDER) };
    }
}

/// Puts a window right above another one, if it is below it. The system keeps the order of windows that belong together, but
/// it doesn't mend one that is wrong, as after `top`.
pub fn above(w: &Window, other: &Window) {
    let (Some(h), Some(o)) = (handle(w).map(|h| h as HWND), handle(other).map(|h| h as HWND)) else { return };
    unsafe {
        let mut n = W::GetWindow(o, W::GW_HWNDNEXT);
        while !n.is_null() && n != h {
            n = W::GetWindow(n, W::GW_HWNDNEXT);
        }
        if n == h {
            // Null is the same as HWND_TOP.
            W::SetWindowPos(h, W::GetWindow(o, W::GW_HWNDPREV), 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE | W::SWP_NOOWNERZORDER);
        }
    }
}

/// The windows that go with an app, and whether recordings show each.
type Windows = Vec<(isize, bool)>;

thread_local! {
    /// By the number of the message that is about the app.
    static ASKED: RefCell<BTreeMap<u32, Windows>> = const { RefCell::new(BTreeMap::new()) };
}

/// Another program can want the windows that go with an app in a copy of the screen, or out of it, for a moment: a program
/// of the app that cuts out a piece of the screen. It posts the registered message "Umodo.in-recordings.<app>" to a window
/// of the class "Umodo", with 1 (in), 2 (out) or 0 (as it was) as its wParam.
pub fn mind(app: &str, windows: Windows) {
    let name: Vec<u16> = format!("Umodo.in-recordings.{app}\0").encode_utf16().collect();
    let n = unsafe { W::RegisterWindowMessageW(name.as_ptr()) };
    if n != 0 {
        ASKED.with(|a| a.borrow_mut().insert(n, windows));
    }
}

/// Looks at a message before the window that it is for gets it. True: that was all.
pub fn heard(m: *const std::ffi::c_void) -> bool {
    let m = unsafe { &*(m as *const W::MSG) };
    ASKED.with(|a| {
        let a = a.borrow();
        let Some(l) = a.get(&m.message) else { return false };
        for (h, usual) in l {
            let on = match m.wParam {
                1 => true,
                2 => false,
                _ => *usual,
            };
            unsafe { W::SetWindowDisplayAffinity(*h as HWND, if on { W::WDA_NONE } else { W::WDA_EXCLUDEFROMCAPTURE }) };
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboards_raw_keys_are_left_alone() {
        use winit::platform::windows::EventLoopBuilderExtWindows;
        let _events = winit::event_loop::EventLoop::<()>::with_user_event().with_any_thread(true).build().unwrap();
        let keyboard = || unsafe {
            let mut l = [I::RAWINPUTDEVICE { usUsagePage: 0, usUsage: 0, dwFlags: 0, hwndTarget: null_mut() }; 16];
            let mut n = l.len() as u32;
            let n = I::GetRegisteredRawInputDevices(l.as_mut_ptr(), &mut n, size_of::<I::RAWINPUTDEVICE>() as u32);
            assert_ne!(n, u32::MAX);
            l[..n as usize].iter().any(|d| (d.usUsagePage, d.usUsage) == (1, 6))
        };
        assert!(keyboard(), "winit doesn't ask for them any more: no_raw_keys can go");
        no_raw_keys();
        assert!(!keyboard());
    }
}
