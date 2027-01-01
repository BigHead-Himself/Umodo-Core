//! Checks how the windows stand to each other and to recordings of the screen, on real ones beside the screens:
//! `cargo run -p umodo-desktop --example order`. With `front`, instead: that a window gets to the front without a key that
//! hotkeys could take for theirs. It takes the keyboard for a moment. Only on Windows.

#[cfg(not(windows))]
fn main() {}

#[path = "../../umodo-shell/examples/look/demo.rs"]
#[cfg(windows)]
mod demo;

#[cfg(windows)]
fn main() {
    checks::main();
}

#[cfg(windows)]
mod checks {
    use super::demo;
    use serde_json::{Value, json};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use umodo_desktop::Teller;
    use umodo_host::{Hello, How, NoServices, Win};
    use umodo_shell::{NoDesk, Shell};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging as W;

    /// What the system says about a window.
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Is {
        h: isize,
        owner: isize,
        top: bool,
        recorded: bool,
    }

    /// The windows of this program, from the front to the back.
    fn all() -> Vec<Is> {
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
            unsafe {
                let mut p = 0;
                W::GetWindowThreadProcessId(h, &mut p);
                let mut class = [0u16; 32];
                let n = W::GetClassNameW(h, class.as_mut_ptr(), 32) as usize;
                if p == GetCurrentProcessId() && String::from_utf16_lossy(&class[..n]) == "Umodo" && W::IsWindowVisible(h) != 0 {
                    let mut a = 0;
                    W::GetWindowDisplayAffinity(h, &mut a);
                    let top = W::GetWindowLongPtrW(h, W::GWL_EXSTYLE) as u32 & W::WS_EX_TOPMOST != 0;
                    (*(l as *mut Vec<Is>)).push(Is { h: h as isize, owner: W::GetWindow(h, W::GW_OWNER) as isize, top, recorded: a == 0 });
                }
            }
            1
        }
        let mut l: Vec<Is> = vec![];
        unsafe { W::EnumWindows(Some(each), &mut l as *mut _ as LPARAM) };
        l
    }

    fn of(h: isize) -> Is {
        *all().iter().find(|w| w.h == h).expect("the window is still there")
    }

    /// Does something on the thread of the windows, and waits until it shows.
    fn on<T: Send + 'static>(t: &Teller, f: impl FnOnce(&mut Shell) -> T + Send + 'static) -> T {
        let (to, from) = channel();
        t.with(move |s| drop(to.send(f(s))));
        let v = from.recv_timeout(Duration::from_secs(5)).expect("the windows answer");
        std::thread::sleep(Duration::from_millis(400));
        v
    }

    /// Opens a pop-up from a window. What the shell calls it, and what the system does.
    fn pop(t: &Teller, from: Win, app: &'static str, kind: &'static str, state: Value) -> (Win, isize) {
        let before = all();
        let w = on(t, move |s| {
            s.front = from;
            s.open(app, kind, How::PopUp, None, state);
            s.windows.last().unwrap().id
        });
        std::thread::sleep(Duration::from_millis(600));
        (w, all().iter().find(|w| !before.iter().any(|b| b.h == w.h)).expect("there is a new window").h)
    }

    fn order(t: &Teller) {
        let main = (on(t, |s| s.windows[0].id), all()[0].h);
        let flying = pop(t, main.0, "trees", "picture", json!({"at": "mouse"}));
        let over = pop(t, flying.0, "launcher", "main", Value::Null);
        assert_eq!((of(flying.1).owner, of(over.1).owner, of(main.1).owner), (0, flying.1, 0));
        assert!(of(flying.1).top && of(over.1).top && !of(main.1).top);
        let above = |a: isize, b: isize| {
            let l = all();
            l.iter().position(|w| w.h == a) < l.iter().position(|w| w.h == b)
        };
        assert!(above(over.1, flying.1));
        // A click on the lower one brings it as far to the front as it can get.
        let raise = |h: isize| unsafe { W::SetWindowPos(h as HWND, W::HWND_TOP, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE) };
        raise(flying.1);
        assert!(above(over.1, flying.1), "it isn't covered");
        println!("pinned: ok");
        let pin = |w: Win, on_: bool| on(t, move |s| s.window_mut(w).unwrap().top = on_);
        pin(flying.0, false);
        assert!(!of(flying.1).top && !of(over.1).top, "{:?}", all());
        assert!(above(over.1, flying.1), "{:?}", all());
        raise(flying.1);
        assert!(above(over.1, flying.1));
        pin(flying.0, true);
        assert!(of(flying.1).top && of(over.1).top, "{:?}", all());
        assert!(above(over.1, flying.1));
        pin(flying.0, false);
        println!("not pinned: ok");

        // Recordings.
        assert!(all().iter().all(|w| w.recorded));
        on(t, |s| s.in_recordings.insert("trees".into(), false));
        assert_eq!([main.1, flying.1, over.1].map(|h| of(h).recorded), [true, false, false]);
        let third = pop(t, over.0, "launcher", "main", Value::Null);
        assert_eq!((of(third.1).owner, of(third.1).recorded), (over.1, false));
        // Another program wants them in a picture for a moment.
        let name: Vec<u16> = "Umodo.in-recordings.trees\0".encode_utf16().collect();
        let say = |how: usize| {
            unsafe { W::PostMessageW(main.1 as HWND, W::RegisterWindowMessageW(name.as_ptr()), how, 0) };
            std::thread::sleep(Duration::from_millis(60));
            [main.1, flying.1, over.1, third.1].map(|h| of(h).recorded)
        };
        assert_eq!(say(1), [true; 4]);
        assert_eq!(say(0), [true, false, false, false]);
        on(t, |s| s.in_recordings.insert("trees".into(), true));
        assert_eq!(say(2), [true, false, false, false]);
        assert_eq!(say(0), [true; 4]);
        println!("recordings: ok");

        // The one that others belong to is closed: they stay.
        let f = flying.0;
        on(t, move |s| s.close_window(f));
        assert_eq!((of(over.1).owner, of(third.1).owner), (main.1, over.1));
        assert!(!all().iter().any(|w| w.h == flying.1));
        println!("closed: ok");

        // The mouse goes over the border of a window, and on to something else: drawing that window leaves the cursor alone.
        let mut r = RECT::default();
        unsafe { W::GetClientRect(over.1 as HWND, &mut r) };
        let (h, y) = (over.1, r.bottom / 2);
        let arrow = || unsafe { W::LoadCursorW(std::ptr::null_mut(), W::IDC_ARROW) } as isize;
        let cursor = move |t: &Teller| on(t, move |_| unsafe { W::GetCursor() } as isize);
        on(t, move |_| unsafe {
            W::SetCursor(arrow() as _);
            W::SendMessageW(h as HWND, W::WM_MOUSEMOVE, 0, (y << 16 | 1) as LPARAM)
        });
        assert_ne!(cursor(t), arrow(), "at the border, there is the cursor for it");
        on(t, move |_| unsafe {
            W::SendMessageW(h as HWND, 0x02A3, 0, 0); // WM_MOUSELEAVE
            W::SetCursor(arrow() as _)
        } as isize);
        for _ in 0..5 {
            on(t, |s| s.windows.iter_mut().for_each(|w| w.maximized = false));
            assert_eq!(cursor(t), arrow(), "the cursor of a border that the mouse has left");
        }
        // Back inside, it isn't the one for the border.
        let mid = (y << 16 | r.right / 2) as LPARAM;
        on(t, move |_| unsafe { W::SendMessageW(h as HWND, W::WM_MOUSEMOVE, 0, mid) });
        assert_eq!(cursor(t), arrow());
        println!("cursor: ok");
    }

    static KEYS: Mutex<Vec<(u32, usize)>> = Mutex::new(vec![]);
    static HOOK: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "system" fn key(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if n >= 0 {
            let k = unsafe { &*(l as *const W::KBDLLHOOKSTRUCT) };
            if k.flags & W::LLKHF_INJECTED != 0 {
                KEYS.lock().unwrap().push((k.vkCode, k.dwExtraInfo));
            }
        }
        unsafe { W::CallNextHookEx(HOOK.load(SeqCst) as _, n, w, l) }
    }

    fn front(t: &Teller) {
        let was = unsafe { W::GetForegroundWindow() } as isize;
        on(t, |_| HOOK.store(unsafe { W::SetWindowsHookExW(W::WH_KEYBOARD_LL, Some(key), std::ptr::null_mut(), 0) } as usize, SeqCst));
        let main = on(t, |s| s.windows[0].id);
        KEYS.lock().unwrap().clear();
        let mut there = 0;
        for _ in 0..5 {
            // The program that was in front before is in front again.
            unsafe { W::SetForegroundWindow(was as HWND) };
            std::thread::sleep(Duration::from_millis(200));
            let w = pop(t, main, "trees", "picture", json!({"at": "mouse"}));
            there += (unsafe { W::GetForegroundWindow() } as isize == w.1) as i32;
            on(t, move |s| s.close_window(w.0));
        }
        on(t, |_| unsafe { W::UnhookWindowsHookEx(HOOK.load(SeqCst) as _) });
        // From a window that is partly beyond the edge of its monitor, the next one opens wholly on it.
        let flying = pop(t, main, "trees", "picture", json!({"at": "mouse"}));
        let place = |h: isize| {
            let mut r = RECT::default();
            unsafe { W::GetWindowRect(h as HWND, &mut r) };
            r
        };
        let r = place(flying.1);
        let (wide, high) = unsafe { (W::GetSystemMetrics(W::SM_CXSCREEN), W::GetSystemMetrics(W::SM_CYSCREEN)) };
        unsafe { W::SetWindowPos(flying.1 as HWND, std::ptr::null_mut(), wide - (r.right - r.left) * 3 / 5, high - (r.bottom - r.top) * 3 / 5, 0, 0, W::SWP_NOSIZE | W::SWP_NOZORDER | W::SWP_NOACTIVATE) };
        std::thread::sleep(Duration::from_millis(300));
        let over = pop(t, flying.0, "launcher", "main", Value::Null);
        let (r, o) = (place(flying.1), place(over.1));
        unsafe { W::SetForegroundWindow(was as HWND) };
        println!("flying {:?}, over it {:?}, screen {wide} x {high}", (r.left, r.top, r.right, r.bottom), (o.left, o.top, o.right, o.bottom));
        assert!(o.left >= 0 && o.top >= 0 && o.right <= wide && o.bottom <= high, "all of it can be seen");
        assert!(o.left < r.right && o.right > r.left && o.top < r.bottom && o.bottom > r.top, "it is over the other one");
        assert!(of(over.1).top && of(over.1).owner == flying.1);
        let keys = std::mem::take(&mut *KEYS.lock().unwrap());
        println!("in front {there} times of 5; keys made up: {keys:x?}");
        assert!(there == 5 && keys.iter().all(|k| *k == (0xE8, 0x554D_4F44)));
    }

    pub fn main() {
        let takes = std::env::args().any(|a| a == "front");
        umodo_desktop::run(umodo_desktop::Options { shy: !takes, ..Default::default() }, |t| {
            let bell = t.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                let r = std::panic::catch_unwind(|| if takes { front(&t) } else { order(&t) });
                println!("{}", if r.is_ok() { "all is as it should be" } else { "FAILED" });
                std::process::exit(r.is_err() as i32);
            });
            let mut s = Shell::new(Hello::default(), Arc::new(move || bell.ring()), Arc::new(NoDesk));
            s.add(Arc::new(NoServices), || Box::new(demo::Launcher::default()));
            s.add(Arc::new(NoServices), || Box::new(demo::Trees::default()));
            s.add(Arc::new(NoServices), || Box::new(demo::Idex));
            s.open_window("trees");
            s
        })
        .unwrap();
    }
}
