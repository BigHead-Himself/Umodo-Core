//! Windows: open windows, icons, the clipboard, sending keys, catching hotkeys, and menus in front of everything.

use crate::core::Core;
use crate::menus::Ask;
use crate::menus::front::{Front, Happened, Overlay, Stand};
use crate::sys::{Clip, Screen, Sys, Window};
use super::hot::{Heard, Hooked, front, run};
use bindcore::Code;
use egui::{Color32, ColorImage, PointerButton};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::Graphics::{Dwm, Gdi as G};
use windows_sys::Win32::Media::Audio;
use windows_sys::Win32::Storage::FileSystem as Fs;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::{Com, DataExchange as Cb, Memory as M, Threading as T};
use windows_sys::Win32::UI::Accessibility as A;
use windows_sys::Win32::UI::HiDpi as D;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
use windows_sys::Win32::UI::Shell as S;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

/// Marks the keys that Umodo sends itself, so that its hook lets them pass.
const OURS: usize = 0x554D_4F44;
/// Alt and Win, on both sides.
const OPENS: [u16; 4] = [0xA4, 0xA5, 0x5B, 0x5C];
const WAKE: u32 = W::WM_APP + 5;

/// Marks what AutoHotkey sends for its own hotkeys. It is meant for programs, and not for other hotkeys: those would answer
/// it with keys that AutoHotkey hears again.
const AUTOHOTKEY: std::ops::RangeInclusive<usize> = 0xFFC3_D44D..=0xFFC3_D44F;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn error(what: &str) -> String {
    format!("{what} (error {})", unsafe { F::GetLastError() })
}

pub struct Win;

/// The title as the system has it noted. The usual way asks the window itself if it is one of Umodo's own, and its thread
/// may be waiting for the one that wants to know: an app draws while its window waits for the picture.
fn title(h: F::HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { W::InternalGetWindowText(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn info(h: F::HWND) -> Window {
    unsafe {
        let mut buf = [0u16; 512];
        let title = title(h);
        let n = W::GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32);
        let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let mut pid = 0;
        W::GetWindowThreadProcessId(h, &mut pid);
        let mut path = process(pid).unwrap_or_default();
        if path.ends_with("ApplicationFrameHost.exe") {
            // The program of the store is in a window inside of this one.
            struct Look(u32, u32);
            unsafe extern "system" fn each(h: F::HWND, l: F::LPARAM) -> i32 {
                let l = unsafe { &mut *(l as *mut Look) };
                let mut p = 0;
                unsafe { W::GetWindowThreadProcessId(h, &mut p) };
                if p != l.0 {
                    l.1 = p;
                    return 0;
                }
                1
            }
            let mut l = Look(pid, 0);
            W::EnumChildWindows(h, Some(each), &mut l as *mut Look as F::LPARAM);
            if let Some(p) = Some(l.1).filter(|p| *p != 0).and_then(process) {
                path = p;
            }
        }
        let mut r: F::RECT = std::mem::zeroed();
        // Without the shadow that is part of the window for the system.
        if Dwm::DwmGetWindowAttribute(h, Dwm::DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as *mut _, size_of::<F::RECT>() as u32) != 0 {
            W::GetWindowRect(h, &mut r);
        }
        let app = Path::new(&path).file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        Window { id: h as i64, title, app, path, class, rect: [r.left, r.top, r.right, r.bottom], minimized: W::IsIconic(h) != 0, pid }
    }
}

fn process(pid: u32) -> Option<String> {
    unsafe {
        let p = T::OpenProcess(T::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = T::QueryFullProcessImageNameW(p, T::PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n);
        F::CloseHandle(p);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// Whether people see it as a window: not a tool, not hidden by the system, with a title.
fn is_window(h: F::HWND) -> bool {
    unsafe {
        if W::IsWindowVisible(h) == 0 || title(h).is_empty() {
            return false;
        }
        let ex = W::GetWindowLongPtrW(h, W::GWL_EXSTYLE) as u32;
        let owner = W::GetWindow(h, W::GW_OWNER);
        if ex & W::WS_EX_TOOLWINDOW != 0 || (ex & W::WS_EX_NOACTIVATE != 0 && ex & W::WS_EX_APPWINDOW == 0) || (!owner.is_null() && ex & W::WS_EX_APPWINDOW == 0) {
            return false;
        }
        // An empty window that programs of Windows 11 keep for their menus.
        let mut class = [0u16; 64];
        let n = W::GetClassNameW(h, class.as_mut_ptr(), 64);
        if String::from_utf16_lossy(&class[..n.max(0) as usize]).contains("PopupWindowSiteBridge") {
            return false;
        }
        let mut cloaked = 0u32;
        Dwm::DwmGetWindowAttribute(h, Dwm::DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as *mut _, 4);
        cloaked == 0
    }
}

fn to_picture(icon: W::HICON) -> Option<ColorImage> {
    unsafe {
        let mut i: W::ICONINFO = std::mem::zeroed();
        if W::GetIconInfo(icon, &mut i) == 0 {
            return None;
        }
        let img = bitmap(i.hbmColor, i.hbmMask);
        G::DeleteObject(i.hbmColor);
        G::DeleteObject(i.hbmMask);
        img
    }
}

unsafe fn pixels(b: G::HBITMAP, w: i32, h: i32) -> Option<Vec<u8>> {
    unsafe {
        let dc = G::GetDC(null_mut());
        let mut info: G::BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = G::BITMAPINFOHEADER { biSize: size_of::<G::BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: G::BI_RGB, ..std::mem::zeroed() };
        let mut v = vec![0u8; (w * h * 4) as usize];
        let n = G::GetDIBits(dc, b, 0, h as u32, v.as_mut_ptr() as *mut _, &mut info, G::DIB_RGB_COLORS);
        G::ReleaseDC(null_mut(), dc);
        (n != 0).then_some(v)
    }
}

unsafe fn bitmap(color: G::HBITMAP, mask: G::HBITMAP) -> Option<ColorImage> {
    unsafe {
        let mut b: G::BITMAP = std::mem::zeroed();
        if G::GetObjectW(color, size_of::<G::BITMAP>() as i32, &mut b as *mut _ as *mut _) == 0 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight);
        let mut v = pixels(color, w, h)?;
        if v.chunks(4).all(|p| p[3] == 0) {
            // An old icon: what is see-through is in its mask.
            let m = if mask.is_null() { None } else { pixels(mask, w, h) };
            for (i, p) in v.chunks_mut(4).enumerate() {
                p[3] = if m.as_ref().is_some_and(|m| m[i * 4] != 0) { 0 } else { 255 };
            }
        }
        Some(ColorImage::new([w as usize, h as usize], v.chunks(4).map(|p| Color32::from_rgba_unmultiplied(p[2], p[1], p[0], p[3])).collect()))
    }
}

fn send(l: &[K::INPUT]) {
    if !l.is_empty() {
        unsafe { K::SendInput(l.len() as u32, l.as_ptr(), size_of::<K::INPUT>() as i32) };
    }
}

/// A key that does nothing.
fn nothing() -> [K::INPUT; 2] {
    [key(0xE8, 0, 0), key(0xE8, 0, K::KEYEVENTF_KEYUP)]
}

/// Presses keys as if nothing was held by hand, which would change what they mean.
fn by_itself(l: impl IntoIterator<Item = K::INPUT>) {
    let held: Vec<u16> = [0xA0u16, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C].into_iter().filter(|v| unsafe { K::GetAsyncKeyState(*v as i32) } < 0).collect();
    let mut all: Vec<K::INPUT> = held.iter().filter_map(|v| stroke(Code(*v), false)).collect();
    all.extend(l);
    all.extend(held.iter().filter_map(|v| stroke(Code(*v), true)));
    if held.iter().any(|v| OPENS.contains(v)) {
        all.extend(nothing());
    }
    send(&all);
}

fn key(vk: u16, scan: u16, flags: u32) -> K::INPUT {
    K::INPUT { r#type: K::INPUT_KEYBOARD, Anonymous: K::INPUT_0 { ki: K::KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}

fn mouse(flags: u32, data: i32) -> K::INPUT {
    K::INPUT { r#type: K::INPUT_MOUSE, Anonymous: K::INPUT_0 { mi: K::MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: OURS } } }
}

fn stroke(c: Code, down: bool) -> Option<K::INPUT> {
    let up = if down { 0 } else { K::KEYEVENTF_KEYUP };
    Some(match c.0 {
        1 => mouse(if down { K::MOUSEEVENTF_LEFTDOWN } else { K::MOUSEEVENTF_LEFTUP }, 0),
        2 => mouse(if down { K::MOUSEEVENTF_RIGHTDOWN } else { K::MOUSEEVENTF_RIGHTUP }, 0),
        4 => mouse(if down { K::MOUSEEVENTF_MIDDLEDOWN } else { K::MOUSEEVENTF_MIDDLEUP }, 0),
        n @ (5 | 6) => mouse(if down { K::MOUSEEVENTF_XDOWN } else { K::MOUSEEVENTF_XUP }, n as i32 - 4),
        0x0F10 | 0x0F11 if down => mouse(K::MOUSEEVENTF_WHEEL, if c.0 == 0x0F10 { 120 } else { -120 }),
        0x0F12 | 0x0F13 if down => mouse(K::MOUSEEVENTF_HWHEEL, if c.0 == 0x0F13 { 120 } else { -120 }),
        0x0F00 => key(0x5B, 0, up | K::KEYEVENTF_EXTENDEDKEY),
        0x0F02 => key(0x0D, 0x1C, up | K::KEYEVENTF_EXTENDEDKEY),
        n if n >= 0x1000 => key(0, n - 0x1000, up | K::KEYEVENTF_SCANCODE),
        n if n < 0x100 => {
            let scan = unsafe { K::MapVirtualKeyW(n as u32, K::MAPVK_VK_TO_VSC) } as u16;
            let far = matches!(n, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0xA3 | 0xA5);
            key(n, scan, up | if far { K::KEYEVENTF_EXTENDEDKEY } else { 0 })
        }
        _ => return None,
    })
}

/// A text letter by letter, and these keys for each new line.
fn typing(text: &str, line: &[(Code, bool)]) -> Vec<K::INPUT> {
    let line: Vec<K::INPUT> = line.iter().filter_map(|(c, d)| stroke(*c, *d)).collect();
    let mut l = vec![];
    for u in text.replace("\r\n", "\n").encode_utf16() {
        if u == 10 {
            l.extend(&line);
        } else {
            l.extend([key(0, u, K::KEYEVENTF_UNICODE), key(0, u, K::KEYEVENTF_UNICODE | K::KEYEVENTF_KEYUP)]);
        }
    }
    l
}

/// Forms of what is on the clipboard that mean nothing without the program that it was copied in.
const TIED: [&str; 9] = ["DataObject", "Ole Private Data", "Link Source", "Link Source Descriptor", "ObjectLink", "OwnerLink", "Native", "Embed Source", "Object Descriptor"];
/// What tells programs that watch the clipboard to leave it alone: Windows' history, its cloud, and everybody else.
const SECRET: [&str; 3] = ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];

/// Every form in which it is there, apart from those that aren't simply bytes, and those that Windows makes of the others by itself.
/// Programs make some of them only now, so there is an end to it.
unsafe fn forms() -> Vec<(u32, Vec<u8>)> {
    let (since, mut room) = (Instant::now(), 200usize << 20);
    let mut l: Vec<(u32, Vec<u8>)> = vec![];
    let mut f = unsafe { Cb::EnumClipboardFormats(0) };
    while f != 0 && since.elapsed() < Duration::from_millis(400) {
        let mut b = [0u16; 64];
        let n = if f >= 0xC000 { unsafe { Cb::GetClipboardFormatNameW(f, b.as_mut_ptr(), 64) } } else { 0 };
        let skip = match f {
            1..=3 | 7 | 9 | 14 | 16 | 0x80..=0x8F | 0x200..=0x3FF => true,
            DIB | DIB5 => l.iter().any(|x| matches!(x.0, DIB | DIB5)),
            _ => TIED.contains(&String::from_utf16_lossy(&b[..n.max(0) as usize]).as_str()),
        };
        if !skip && let Some(v) = unsafe { taken(f) }.filter(|v| v.len() <= room) {
            room -= v.len();
            l.push((f, v));
        }
        f = unsafe { Cb::EnumClipboardFormats(f) };
    }
    l
}

/// Opens the clipboard, which another program may be using right now.
fn clipboard<R>(f: impl FnOnce() -> R) -> Option<R> {
    for _ in 0..12 {
        if unsafe { Cb::OpenClipboard(null_mut()) } != 0 {
            let r = f();
            unsafe { Cb::CloseClipboard() };
            return Some(r);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

fn format(name: &str) -> u32 {
    unsafe { Cb::RegisterClipboardFormatW(wide(name).as_ptr()) }
}

unsafe fn taken(f: u32) -> Option<Vec<u8>> {
    unsafe {
        let h = Cb::GetClipboardData(f);
        if h.is_null() {
            return None;
        }
        let p = M::GlobalLock(h);
        if p.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(p as *const u8, M::GlobalSize(h)).to_vec();
        M::GlobalUnlock(h);
        Some(v)
    }
}

unsafe fn put(f: u32, data: &[u8]) {
    unsafe {
        let h = M::GlobalAlloc(M::GMEM_MOVEABLE, data.len().max(1));
        if h.is_null() {
            return;
        }
        let p = M::GlobalLock(h);
        std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
        M::GlobalUnlock(h);
        Cb::SetClipboardData(f, h);
    }
}

const TEXT: u32 = 13;
const FILES: u32 = 15;
const DIB: u32 = 8;
const DIB5: u32 = 17;

/// A picture as programs put it on the clipboard: a header, and rows from the bottom.
fn read_dib(v: &[u8]) -> Option<ColorImage> {
    let n = |i: usize| v.get(i..i + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
    let (head, w, h) = (n(0)? as usize, n(4)?, n(8)?);
    let bits = u16::from_le_bytes(v.get(14..16)?.try_into().ok()?) as usize;
    let how = n(16)?;
    let mut at = head;
    if how == 3 && head == 40 {
        at += 12;
    }
    if !(bits == 24 || bits == 32) || w <= 0 || h == 0 || w > 30000 || h.abs() > 30000 {
        return None;
    }
    let (w, high) = (w as usize, h.unsigned_abs() as usize);
    let row = (w * bits / 8).next_multiple_of(4);
    let d = v.get(at..at + row * high)?;
    let clear = bits == 32 && d.chunks(4).all(|p| p[3] == 0);
    let mut px = Vec::with_capacity(w * high);
    for y in 0..high {
        let r = if h > 0 { high - 1 - y } else { y };
        for p in d[r * row..r * row + w * bits / 8].chunks(bits / 8) {
            px.push(if bits == 32 && !clear { Color32::from_rgba_unmultiplied(p[2], p[1], p[0], p[3]) } else { Color32::from_rgb(p[2], p[1], p[0]) });
        }
    }
    Some(ColorImage::new([w, high], px))
}

impl Win {
    /// Gives a window its share of the screen: "left", "up-right", "left-two-thirds".
    fn place(&self, h: F::HWND, how: &str) -> Result<(), String> {
        let [x, y, w, t] = crate::sys::share(how)?;
        unsafe {
            if W::IsZoomed(h) != 0 || W::IsIconic(h) != 0 {
                W::ShowWindow(h, W::SW_RESTORE);
            }
            let mut out: F::RECT = std::mem::zeroed();
            W::GetWindowRect(h, &mut out);
            let s = self.screen(((out.left + out.right) / 2, (out.top + out.bottom) / 2)).work;
            // Windows draws a border around them that nobody sees.
            let mut seen = out;
            Dwm::DwmGetWindowAttribute(h, Dwm::DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut seen as *mut _ as *mut _, size_of::<F::RECT>() as u32);
            let (sw, sh) = ((s[2] - s[0]) as f32, (s[3] - s[1]) as f32);
            let (l, u) = (s[0] + (x * sw) as i32 - (seen.left - out.left), s[1] + (y * sh) as i32 - (seen.top - out.top));
            let (r, d) = (s[0] + ((x + w) * sw) as i32 + (out.right - seen.right), s[1] + ((y + t) * sh) as i32 + (out.bottom - seen.bottom));
            W::SetWindowPos(h, null_mut(), l, u, r - l, d - u, W::SWP_NOZORDER | W::SWP_NOACTIVATE);
        }
        Ok(())
    }
}

impl Sys for Win {
    fn windows(&self) -> Vec<Window> {
        unsafe extern "system" fn each(h: F::HWND, l: F::LPARAM) -> i32 {
            if is_window(h) {
                unsafe { &mut *(l as *mut Vec<Window>) }.push(info(h));
            }
            1
        }
        let mut l: Vec<Window> = vec![];
        unsafe { W::EnumWindows(Some(each), &mut l as *mut _ as F::LPARAM) };
        l
    }

    fn front(&self) -> Option<Window> {
        let h = unsafe { W::GetForegroundWindow() };
        (!h.is_null()).then(|| info(h))
    }

    fn focus(&self, id: i64) -> Result<(), String> {
        let h = id as F::HWND;
        unsafe {
            if W::IsWindow(h) == 0 {
                return Err("The window isn't there any more".into());
            }
            if W::IsIconic(h) != 0 {
                W::ShowWindow(h, W::SW_RESTORE);
            }
            W::SetForegroundWindow(h);
            if W::GetForegroundWindow() != h {
                // The system only lets a program do this that had the last key: one that does nothing.
                send(&nothing());
                let other = W::GetWindowThreadProcessId(W::GetForegroundWindow(), null_mut());
                let own = T::GetCurrentThreadId();
                T::AttachThreadInput(own, other, 1);
                W::BringWindowToTop(h);
                W::SetForegroundWindow(h);
                T::AttachThreadInput(own, other, 0);
            }
        }
        Ok(())
    }

    fn close(&self, id: i64) -> Result<(), String> {
        unsafe { W::PostMessageW(id as F::HWND, W::WM_CLOSE, 0, 0) };
        Ok(())
    }

    fn arrange(&self, id: i64, how: &str) -> Result<(), String> {
        let h = id as F::HWND;
        unsafe {
            match how {
                "minimize" => W::ShowWindow(h, W::SW_MINIMIZE),
                "maximize" => W::ShowWindow(h, W::SW_MAXIMIZE),
                "restore" => W::ShowWindow(h, W::SW_RESTORE),
                "top" => {
                    let on = W::GetWindowLongPtrW(h, W::GWL_EXSTYLE) as u32 & W::WS_EX_TOPMOST != 0;
                    W::SetWindowPos(h, if on { W::HWND_NOTOPMOST } else { W::HWND_TOPMOST }, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE)
                }
                o => return self.place(h, o),
            };
        }
        Ok(())
    }

    fn icon(&self, path: &Path, size: u32) -> Option<ColorImage> {
        unsafe {
            Com::CoInitializeEx(null(), Com::COINIT_APARTMENTTHREADED as u32);
            let own = |file: &[u16], n: i32| {
                let mut h: W::HICON = null_mut();
                let got = W::PrivateExtractIconsW(file.as_ptr(), n, size as i32, size as i32, &mut h, null_mut(), 1, 0);
                (got > 0 && got != u32::MAX && !h.is_null()).then_some(h)
            };
            // The shell only knows paths with backslashes.
            let at = path.to_string_lossy().replace('/', "\\");
            let w = wide(&at);
            let ends = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let mut icon = None;
            // A shortcut shows what it leads to, without the arrow.
            let to = if ["lnk", "url"].contains(&ends.as_str()) { super::shell::picture(path) } else { Some((path.to_path_buf(), 0)).filter(|_| ["exe", "dll", "ico"].contains(&ends.as_str())) };
            if let Some((p, n)) = to {
                let mut f = wide(&p.to_string_lossy());
                if f.len() < 260 {
                    f.resize(260, 0);
                    icon = own(&f, n);
                }
            }
            if icon.is_none() && let Some(b) = super::shell::icon(&at, size) {
                let img = bitmap(b as G::HBITMAP, null_mut());
                G::DeleteObject(b as G::HBITMAP);
                if img.is_some() {
                    return img;
                }
            }
            // This one fails if several ask at the same time.
            static ONE: Mutex<()> = Mutex::new(());
            let _one = ONE.lock();
            let mut i: S::SHFILEINFOW = std::mem::zeroed();
            if icon.is_none() && size > 32 && S::SHGetFileInfoW(w.as_ptr(), 0, &mut i, size_of::<S::SHFILEINFOW>() as u32, S::SHGFI_ICONLOCATION) != 0 && i.szDisplayName[0] != 0 && i.szDisplayName[0] != b'*' as u16 {
                icon = own(&i.szDisplayName, i.iIcon);
            }
            if icon.is_none() && S::SHGetFileInfoW(w.as_ptr(), 0, &mut i, size_of::<S::SHFILEINFOW>() as u32, S::SHGFI_ICON | if size <= 16 { S::SHGFI_SMALLICON } else { S::SHGFI_LARGEICON }) != 0 {
                icon = Some(i.hIcon).filter(|h| !h.is_null());
            }
            let h = icon?;
            let img = to_picture(h);
            W::DestroyIcon(h);
            img
        }
    }

    fn open(&self, path: &str) -> Result<(), String> {
        let folder = Path::new(path).parent().filter(|p| p.is_dir()).map(|p| wide(&p.to_string_lossy()));
        let r = unsafe { S::ShellExecuteW(null_mut(), null(), wide(path).as_ptr(), null(), folder.as_ref().map_or(null(), |f| f.as_ptr()), W::SW_SHOWNORMAL) } as isize;
        if r > 32 { Ok(()) } else if r == 2 || r == 3 { Err(format!("{path} isn't there")) } else if r == 31 { Err(format!("No program opens {path}")) } else { Err(format!("{path} can't be opened (error {r})")) }
    }

    fn start(&self, program: &str, args: &str, admin: bool) -> Result<(), String> {
        let folder = Path::new(program).parent().filter(|p| p.is_dir()).map(|p| wide(&p.to_string_lossy()));
        let r = unsafe { S::ShellExecuteW(null_mut(), if admin { wide("runas").as_ptr() } else { null() }, wide(program).as_ptr(), wide(args).as_ptr(), folder.as_ref().map_or(null(), |f| f.as_ptr()), W::SW_SHOWNORMAL) } as isize;
        // 5: whoever was asked said no.
        if r > 32 || admin && r == 5 { Ok(()) } else if r == 2 || r == 3 { Err(format!("There is no program \"{program}\"")) } else { Err(format!("{program} can't be started (error {r})")) }
    }

    fn folders(&self) -> Vec<(i64, PathBuf)> {
        super::shell::folders(|id| info(id as F::HWND).title)
    }

    fn shortcuts(&self, folder: &Path) {
        use super::shell::{link, opens};
        let win = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into()));
        let own = |f: &str| Some(win.join(f)).filter(|p| p.is_file());
        let shell = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("PowerShell\\7\\pwsh.exe")).filter(|p| p.is_file());
        let l = [("File Explorer", own("explorer.exe")), ("Browser", opens("http")), ("Notepad", own("System32\\notepad.exe")), ("Calculator", own("System32\\calc.exe")), ("Command Prompt", own("System32\\cmd.exe")), ("PowerShell", shell.or(own("System32\\WindowsPowerShell\\v1.0\\powershell.exe"))), ("Task Manager", own("System32\\Taskmgr.exe")), ("Control Panel", own("System32\\control.exe"))];
        for (name, to) in l {
            if let Some(to) = to {
                let _ = link(&folder.join(format!("{name}.lnk")), &to, "");
            }
        }
        for (name, what, picture) in [("Settings", "ms-settings:", "ImmersiveControlPanel\\SystemSettings.exe"), ("Clock", "ms-clock:", "System32\\timedate.cpl"), ("Paint", "ms-paint:", "")] {
            let icon = own(picture).map_or(String::new(), |p| format!("IconFile={}\r\nIconIndex=0\r\n", p.display()));
            let _ = std::fs::write(folder.join(format!("{name}.url")), format!("[InternetShortcut]\r\nURL={what}\r\n{icon}"));
        }
    }

    fn show(&self, path: &Path) -> Result<(), String> {
        let a = format!("/select,\"{}\"", path.to_string_lossy().replace('/', "\\"));
        let r = unsafe { S::ShellExecuteW(null_mut(), null(), wide("explorer.exe").as_ptr(), wide(&a).as_ptr(), null(), W::SW_SHOWNORMAL) } as isize;
        if r > 32 { Ok(()) } else { Err(error("The folder can't be shown")) }
    }

    fn trash(&self, path: &Path) -> Result<(), String> {
        let mut from: Vec<u16> = path.to_string_lossy().replace('/', "\\").encode_utf16().collect();
        from.extend([0, 0]);
        let mut o: S::SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
        o.wFunc = S::FO_DELETE;
        o.pFrom = from.as_ptr();
        o.fFlags = (S::FOF_ALLOWUNDO | S::FOF_NOCONFIRMATION | S::FOF_SILENT | S::FOF_NOERRORUI) as u16;
        let r = unsafe { S::SHFileOperationW(&mut o) };
        if r == 0 && !path.exists() { Ok(()) } else { Err(format!("{} can't be deleted (error {r})", path.display())) }
    }

    fn keys(&self, l: &[(Code, bool)]) {
        by_itself(l.iter().filter_map(|(c, d)| stroke(*c, *d)));
    }

    fn replay(&self, l: &[(Code, bool)]) {
        let opens = l.iter().any(|(c, down)| !down && OPENS.contains(&c.0));
        // Alt and Win that go up by themselves would open a menu.
        let first = if opens { nothing().to_vec() } else { vec![] };
        send(&first.into_iter().chain(l.iter().filter_map(|(c, d)| stroke(*c, *d))).collect::<Vec<_>>());
    }

    fn types(&self, text: &str, line: &[(Code, bool)]) {
        by_itself(typing(text, line));
    }

    fn clip(&self) -> Option<Clip> {
        clipboard(|| unsafe {
            let mut c = Clip::default();
            let has = |f: u32| Cb::IsClipboardFormatAvailable(f) != 0;
            // Password managers say that nobody should keep it.
            c.secret = has(format("ExcludeClipboardContentFromMonitorProcessing")) || has(format("Clipboard Viewer Ignore")) || taken(format("CanIncludeInClipboardHistory")).is_some_and(|v| v.iter().all(|b| *b == 0));
            if has(FILES) && let Some(v) = taken(FILES) && v.len() > 20 {
                let at = u32::from_le_bytes(v[0..4].try_into().unwrap()) as usize;
                let w: Vec<u16> = v[at.min(v.len())..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                c.files = w.split(|c| *c == 0).take_while(|s| !s.is_empty()).map(|s| PathBuf::from(String::from_utf16_lossy(s))).collect();
            }
            if has(TEXT) && let Some(v) = taken(TEXT) {
                let w: Vec<u16> = v.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
                c.text = Some(String::from_utf16_lossy(&w));
            }
            if c.text.is_none() && c.files.is_empty() {
                let v = if has(DIB) { taken(DIB) } else if has(DIB5) { taken(DIB5) } else { None };
                c.picture = v.and_then(|v| read_dib(&v)).map(Arc::new);
            }
            c
        })
    }

    fn whole_clip(&self) -> Option<Clip> {
        let raw = clipboard(|| unsafe { forms() })?;
        Some(Clip { raw, ..self.clip()? })
    }

    fn copy(&self, c: &Clip) -> Result<(), String> {
        clipboard(|| unsafe {
            Cb::EmptyClipboard();
            c.raw.iter().for_each(|(f, v)| put(*f, v));
            if c.secret {
                SECRET.iter().for_each(|f| put(format(f), &[0; 4]));
            }
            if !c.raw.is_empty() {
                return;
            }
            if let Some(t) = &c.text {
                let v: Vec<u8> = wide(&t.replace("\r\n", "\n").replace('\n', "\r\n")).iter().flat_map(|u| u.to_le_bytes()).collect();
                put(TEXT, &v);
            }
            if !c.files.is_empty() {
                let mut v = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
                for f in &c.files {
                    v.extend(wide(&f.to_string_lossy().replace('/', "\\")).iter().flat_map(|u| u.to_le_bytes()));
                }
                v.extend([0, 0]);
                put(FILES, &v);
            }
            if let Some(p) = &c.picture {
                let [w, h] = p.size;
                let mut v: Vec<u8> = vec![];
                for x in [40i32, w as i32, h as i32] {
                    v.extend(x.to_le_bytes());
                }
                v.extend([1, 0, 32, 0]);
                v.extend([0; 24]);
                for y in (0..h).rev() {
                    for q in &p.pixels[y * w..(y + 1) * w] {
                        let [r, g, b, a] = q.to_srgba_unmultiplied();
                        v.extend([b, g, r, a]);
                    }
                }
                put(DIB, &v);
            }
        })
        .ok_or("Another program is using the clipboard".into())
    }

    fn copied(&self) -> u64 {
        unsafe { Cb::GetClipboardSequenceNumber() as u64 }
    }

    fn mouse(&self) -> (i32, i32) {
        let mut p = F::POINT { x: 0, y: 0 };
        unsafe { W::GetCursorPos(&mut p) };
        (p.x, p.y)
    }

    fn move_mouse(&self, x: i32, y: i32) {
        unsafe { W::SetCursorPos(x, y) };
    }

    fn screen(&self, at: (i32, i32)) -> Screen {
        unsafe {
            let m = G::MonitorFromPoint(F::POINT { x: at.0, y: at.1 }, G::MONITOR_DEFAULTTONEAREST);
            let mut i: G::MONITORINFO = std::mem::zeroed();
            i.cbSize = size_of::<G::MONITORINFO>() as u32;
            G::GetMonitorInfoW(m, &mut i);
            let (mut x, mut y) = (96u32, 96u32);
            D::GetDpiForMonitor(m, D::MDT_EFFECTIVE_DPI, &mut x, &mut y);
            let r = |r: F::RECT| [r.left, r.top, r.right, r.bottom];
            Screen { work: r(i.rcWork), whole: r(i.rcMonitor), scale: x as f32 / 96.0 }
        }
    }

    fn idle(&self) -> Option<std::time::Duration> {
        let mut l = K::LASTINPUTINFO { cbSize: size_of::<K::LASTINPUTINFO>() as u32, dwTime: 0 };
        let ok = unsafe { K::GetLastInputInfo(&mut l) };
        (ok != 0).then(|| std::time::Duration::from_millis(unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount() }.wrapping_sub(l.dwTime) as u64))
    }

    fn light(&self) -> Option<bool> {
        use windows_sys::Win32::System::Registry as R;
        let (mut v, mut n) = (0u32, 4u32);
        let ok = unsafe { R::RegGetValueW(R::HKEY_CURRENT_USER, wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(), wide("AppsUseLightTheme").as_ptr(), R::RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut v as *mut u32 as *mut _, &mut n) };
        (ok == 0).then_some(v == 1)
    }
    fn still(&self) -> Option<bool> {
        let mut on = 1i32;
        let ok = unsafe { W::SystemParametersInfoW(W::SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
        (ok != 0).then_some(on == 0)
    }
    fn notify(&self, title: &str, text: &str) -> bool {
        message(title, text)
    }
    fn sound(&self, wav: Arc<[u8]>) {
        // What plays has to stay where it is until the next one.
        static PLAYS: Mutex<Option<Arc<[u8]>>> = Mutex::new(None);
        let mut l = PLAYS.lock().unwrap();
        unsafe {
            Audio::PlaySoundW(null(), null_mut(), 0);
            Audio::PlaySoundW(wav.as_ptr().cast(), null_mut(), Audio::SND_MEMORY | Audio::SND_ASYNC | Audio::SND_NODEFAULT);
        }
        *l = Some(wav);
    }
    fn layout(&self, c: char) -> Option<Code> {
        let v = unsafe { K::VkKeyScanW(c.to_ascii_lowercase() as u16) };
        (v != -1).then(|| Code(v as u16 & 0xFF))
    }
}

// ----- hotkeys --------------------------------------------------------------------------------------------------------

thread_local! {
    static HOOK: RefCell<Option<Hooked>> = const { RefCell::new(None) };
}

static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
static MENU_THREAD: AtomicU32 = AtomicU32::new(0);

/// Wakes the thread when a hotkey waits for something not to happen.
fn clock(h: &Hooked) {
    if let Some(n) = h.next() {
        unsafe { W::SetTimer(null_mut(), 0, n.clamp(1.0, 1000.0) as u32, None) };
    }
}

/// Whether one of Umodo's own windows is in front.
fn own_window() -> bool {
    let mut id = 0;
    unsafe { W::GetWindowThreadProcessId(W::GetForegroundWindow(), &mut id) };
    id == std::process::id()
}

fn feed(h: &mut Hooked, code: Code, place: Option<Code>, down: bool, at: (i32, i32), types: Option<char>, inside: bool) -> bool {
    h.own(own_window());
    let taken = h.feed(code, place, down, at, types, inside);
    clock(h);
    taken
}

/// Alt and Win open a menu when they are let go, unless another key went down meanwhile. They don't know of keys that
/// were taken for a hotkey.
fn mind_menus() {
    if OPENS.iter().any(|v| unsafe { K::GetAsyncKeyState(*v as i32) } < 0) {
        send(&nothing());
    }
}

/// Whether the caret stands in the window in front.
fn has_caret() -> bool {
    unsafe {
        let mut g: W::GUITHREADINFO = std::mem::zeroed();
        g.cbSize = size_of::<W::GUITHREADINFO>() as u32;
        W::GetGUIThreadInfo(W::GetWindowThreadProcessId(W::GetForegroundWindow(), null_mut()), &mut g) != 0 && (!g.hwndCaret.is_null() || g.flags & W::GUI_CARETBLINKING != 0)
    }
}

fn hooked(f: impl FnOnce(&mut Hooked) -> bool) -> bool {
    // Should it be busy (it never is), the key passes.
    HOOK.with(|h| h.try_borrow_mut().ok().and_then(|mut h| h.as_mut().map(f)).unwrap_or(false))
}

unsafe extern "system" fn on_key(code: i32, w: F::WPARAM, l: F::LPARAM) -> F::LRESULT {
    if code == W::HC_ACTION as i32 {
        let k = unsafe { &*(l as *const W::KBDLLHOOKSTRUCT) };
        let down = matches!(w as u32, W::WM_KEYDOWN | W::WM_SYSKEYDOWN);
        if k.dwExtraInfo != OURS && !AUTOHOTKEY.contains(&k.dwExtraInfo) && k.vkCode != 0xE7 {
            let far = k.flags & W::LLKHF_EXTENDED != 0;
            let c = Code(if k.vkCode == 0x0D && far { 0x0F02 } else { k.vkCode as u16 });
            let place = (!far && k.scanCode < 0x80).then(|| Code(0x1000 + k.scanCode as u16));
            let types = down.then(|| typed(k)).flatten();
            if down {
                hooked(|h| { h.core.recorder_of_tracks.keys.fetch_add(1, Ordering::Relaxed); false });
            }
            if hooked(|h| feed(h, c, place, down, (0, 0), types, false)) {
                if down {
                    mind_menus();
                }
                return 1;
            }
        }
        // Other programs with hotkeys don't get the keys of Umodo's windows. AutoHotkey would keep vkc0 and Esc, if it has
        // hotkeys that they lead, and there would be no diving any more.
        if own_window() {
            return 0;
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, w, l) }
}

/// The letter that a key types now, for hotstrings.
fn typed(k: &W::KBDLLHOOKSTRUCT) -> Option<char> {
    unsafe {
        let down = |v: i32| K::GetAsyncKeyState(v) < 0;
        if (down(0x11) && !down(0xA5)) || (down(0x12) && !down(0xA5)) || down(0x5B) || down(0x5C) {
            return None;
        }
        if k.vkCode == 0x0D {
            return Some('\n');
        }
        let mut s = [0u8; 256];
        if down(0x10) {
            s[0x10] = 0x80;
        }
        if down(0xA5) {
            s[0x11] = 0x80;
            s[0x12] = 0x80;
        }
        s[0x14] = K::GetKeyState(0x14) as u8 & 1;
        let layout = K::GetKeyboardLayout(W::GetWindowThreadProcessId(W::GetForegroundWindow(), null_mut()));
        let mut b = [0u16; 4];
        // 4: without changing what an accent that was typed before does.
        let n = K::ToUnicodeEx(k.vkCode, k.scanCode, s.as_ptr(), b.as_mut_ptr(), 4, 4, layout);
        (n == 1).then(|| char::from_u32(b[0] as u32)).flatten().filter(|c| !c.is_control() || *c == '\t')
    }
}

unsafe extern "system" fn on_mouse(code: i32, w: F::WPARAM, l: F::LPARAM) -> F::LRESULT {
    if code == W::HC_ACTION as i32 {
        let m = unsafe { &*(l as *const W::MSLLHOOKSTRUCT) };
        let at = (m.pt.x, m.pt.y);
        let high = (m.mouseData >> 16) as i16;
        let c = match w as u32 {
            W::WM_LBUTTONDOWN => Some((1, true)),
            W::WM_LBUTTONUP => Some((1, false)),
            W::WM_RBUTTONDOWN => Some((2, true)),
            W::WM_RBUTTONUP => Some((2, false)),
            W::WM_MBUTTONDOWN => Some((4, true)),
            W::WM_MBUTTONUP => Some((4, false)),
            W::WM_XBUTTONDOWN => Some((4 + high as u16, true)),
            W::WM_XBUTTONUP => Some((4 + high as u16, false)),
            W::WM_MOUSEWHEEL => Some((if high > 0 { 0x0F10 } else { 0x0F11 }, true)),
            W::WM_MOUSEHWHEEL => Some((if high > 0 { 0x0F13 } else { 0x0F12 }, true)),
            _ => None,
        };
        if m.dwExtraInfo != OURS && !AUTOHOTKEY.contains(&m.dwExtraInfo) {
            match c {
                Some((c, down)) => {
                    if down {
                        hooked(|h| { let r = &h.core.recorder_of_tracks; if c < 0x0F00 { &r.clicks } else { &r.turns }.fetch_add(1, Ordering::Relaxed); false });
                    }
                    let inside = on_menu(at);
                    let taken = hooked(|h| {
                        let open = !h.core.menus.open.read().unwrap().is_empty();
                        let taken = feed(h, Code(c), None, down, at, None, inside);
                        // The keyboard's owner notices clicks beside a menu.
                        if open && down && c < 0x0F00 && !inside && !h.to_menu {
                            h.core.menus.ask(Ask::Outside);
                        }
                        taken
                    });
                    if taken {
                        if down {
                            mind_menus();
                        }
                        return 1;
                    }
                }
                None => {
                    hooked(|h| {
                        h.moved(at.0 as f64, at.1 as f64);
                        false
                    });
                }
            }
        }
    }
    unsafe { W::CallNextHookEx(null_mut(), code, w, l) }
}

fn on_menu(at: (i32, i32)) -> bool {
    unsafe {
        let h = W::WindowFromPoint(F::POINT { x: at.0, y: at.1 });
        let mut b = [0u16; 16];
        let n = W::GetClassNameW(h, b.as_mut_ptr(), 16);
        String::from_utf16_lossy(&b[..n.max(0) as usize]) == CLASS
    }
}

unsafe extern "system" fn on_front(_: A::HWINEVENTHOOK, event: u32, h: F::HWND, object: i32, _: i32, _: u32, _: u32) {
    if event == W::EVENT_OBJECT_NAMECHANGE && (object != 0 || h != unsafe { W::GetForegroundWindow() }) {
        return;
    }
    HOOK.with(|k| {
        if let Ok(k) = k.try_borrow()
            && let Some(k) = k.as_ref()
            && let Some(w) = Win.front()
        {
            front(&k.core, w);
        }
    });
}

/// Catches keys and the mouse, runs what hotkeys do, and shows menus.
pub fn start(core: &Arc<Core>, tray: bool) -> Result<(), String> {
    let (tx, rx) = channel();
    let (ok, done) = channel();
    let c = core.clone();
    std::thread::Builder::new().name("hotkeys".into()).spawn(move || catch(c, tx, ok)).map_err(|e| e.to_string())?;
    done.recv().map_err(|e| e.to_string())??;
    let c = core.clone();
    std::thread::Builder::new().name("runs hotkeys".into()).spawn(move || run(c, rx)).map_err(|e| e.to_string())?;
    let (tx, rx) = channel();
    core.menus.listen(tx, || unsafe {
        W::PostThreadMessageW(MENU_THREAD.load(Ordering::Relaxed), WAKE, 0, 0);
    });
    let c = core.clone();
    std::thread::Builder::new().name("menus".into()).spawn(move || menus(c, rx, tray)).map_err(|e| e.to_string())?;
    Ok(())
}

/// The hotkeys have changed.
pub fn again() {
    unsafe { W::PostThreadMessageW(HOOK_THREAD.load(Ordering::Relaxed), WAKE, 0, 0) };
}

/// The windows of AutoHotkey's scripts.
fn scripts() -> Vec<isize> {
    let class = wide("AutoHotkey");
    let mut l = vec![];
    let mut h = null_mut();
    loop {
        h = unsafe { W::FindWindowExW(null_mut(), h, class.as_ptr(), null()) };
        if h.is_null() || l.len() > 99 {
            return l;
        }
        l.push(h as isize);
    }
}

fn hooks() -> [W::HHOOK; 2] {
    unsafe {
        let m = GetModuleHandleW(null());
        [W::SetWindowsHookExW(W::WH_KEYBOARD_LL, Some(on_key), m, 0), W::SetWindowsHookExW(W::WH_MOUSE_LL, Some(on_mouse), m, 0)]
    }
}

fn catch(core: Arc<Core>, out: Sender<Heard>, ok: Sender<Result<(), String>>) {
    unsafe {
        D::SetThreadDpiAwarenessContext(D::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        T::SetThreadPriority(T::GetCurrentThread(), T::THREAD_PRIORITY_TIME_CRITICAL);
        HOOK_THREAD.store(T::GetCurrentThreadId(), Ordering::Relaxed);
        if let Some(w) = Win.front() {
            front(&core, w);
        }
        HOOK.with(|h| *h.borrow_mut() = Some(Hooked::new(&core, out, has_caret)));
        let mut caught = hooks();
        if caught.iter().any(|h| h.is_null()) {
            let _ = ok.send(Err(error("Keys can't be caught")));
            return;
        }
        let e1 = A::SetWinEventHook(W::EVENT_SYSTEM_FOREGROUND, W::EVENT_SYSTEM_FOREGROUND, null_mut(), Some(on_front), 0, 0, W::WINEVENT_OUTOFCONTEXT);
        let e2 = A::SetWinEventHook(W::EVENT_OBJECT_NAMECHANGE, W::EVENT_OBJECT_NAMECHANGE, null_mut(), Some(on_front), 0, 0, W::WINEVENT_OUTOFCONTEXT);
        core.hooked.store(true, Ordering::Relaxed);
        let _ = ok.send(Ok(()));
        let mut msg: W::MSG = std::mem::zeroed();
        // The program that began to catch keys last gets them first. AutoHotkey keeps what leads hotkeys of its own, so
        // Umodo has to come before it, and gives it all that leads nothing here.
        let look = W::SetTimer(null_mut(), 0, 2000, None);
        let (mut others, mut rounds) = (scripts(), 0);
        hooked(|h| { h.beside(!others.is_empty()); false });
        while W::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == W::WM_TIMER && msg.wParam == look {
                let now = scripts();
                rounds += 1;
                let again = !now.is_empty() && (now != others || rounds % 3 == 0);
                if hooked(|h| { h.beside(!now.is_empty()); again && h.is_idle() }) {
                    let new = hooks();
                    if new.iter().all(|h| !h.is_null()) {
                        for h in std::mem::replace(&mut caught, new) {
                            W::UnhookWindowsHookEx(h);
                        }
                    }
                    others = now;
                }
            } else if msg.message == W::WM_TIMER {
                W::KillTimer(null_mut(), msg.wParam);
                hooked(|h| {
                    h.tick();
                    clock(h);
                    false
                });
            } else if msg.message == WAKE {
                hooked(|h| {
                    h.again();
                    false
                });
            } else {
                W::TranslateMessage(&msg);
                W::DispatchMessageW(&msg);
            }
        }
        W::KillTimer(null_mut(), look);
        for h in caught {
            W::UnhookWindowsHookEx(h);
        }
        A::UnhookWinEvent(e1);
        A::UnhookWinEvent(e2);
        HOOK.with(|h| *h.borrow_mut() = None);
        core.hooked.store(false, Ordering::Relaxed);
    }
}

// ----- menus ----------------------------------------------------------------------------------------------------------

const CLASS: &str = "UmodoMenu";

thread_local! {
    static EVENTS: RefCell<Vec<(isize, Happened)>> = const { RefCell::new(vec![]) };
}

struct Popup(F::HWND);

unsafe extern "system" fn on_popup(h: F::HWND, msg: u32, w: F::WPARAM, l: F::LPARAM) -> F::LRESULT {
    let say = |e: Happened| EVENTS.with(|q| q.borrow_mut().push((h as isize, e)));
    let p = || ((l & 0xFFFF) as i16 as f32, ((l >> 16) & 0xFFFF) as i16 as f32);
    match msg {
        // Clicked, the program below keeps the keyboard.
        W::WM_MOUSEACTIVATE => return W::MA_NOACTIVATE as F::LRESULT,
        W::WM_MOUSEMOVE => {
            let mut t = K::TRACKMOUSEEVENT { cbSize: size_of::<K::TRACKMOUSEEVENT>() as u32, dwFlags: K::TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            unsafe { K::TrackMouseEvent(&mut t) };
            say(Happened::Move(p().0, p().1));
        }
        0x02A3 => say(Happened::Leave),
        W::WM_LBUTTONDOWN | W::WM_LBUTTONUP | W::WM_RBUTTONDOWN | W::WM_RBUTTONUP | W::WM_MBUTTONDOWN | W::WM_MBUTTONUP => {
            say(Happened::Move(p().0, p().1));
            let b = match msg { W::WM_LBUTTONDOWN | W::WM_LBUTTONUP => PointerButton::Primary, W::WM_RBUTTONDOWN | W::WM_RBUTTONUP => PointerButton::Secondary, _ => PointerButton::Middle };
            let down = matches!(msg, W::WM_LBUTTONDOWN | W::WM_RBUTTONDOWN | W::WM_MBUTTONDOWN);
            unsafe { if down { K::SetCapture(h); } else { K::ReleaseCapture(); } }
            say(Happened::Button(b, down));
        }
        W::WM_MOUSEWHEEL => say(Happened::Wheel(((w >> 16) & 0xFFFF) as i16 as f32 / 120.0)),
        _ => return unsafe { W::DefWindowProcW(h, msg, w, l) },
    }
    0
}

impl Popup {
    fn new() -> Result<Popup, String> {
        unsafe {
            let class = wide(CLASS);
            let m = GetModuleHandleW(null());
            let c = W::WNDCLASSEXW { cbSize: size_of::<W::WNDCLASSEXW>() as u32, lpfnWndProc: Some(on_popup), hInstance: m, hCursor: W::LoadCursorW(null_mut(), W::IDC_ARROW), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            W::RegisterClassExW(&c);
            let h = W::CreateWindowExW(W::WS_EX_LAYERED | W::WS_EX_NOACTIVATE | W::WS_EX_TOPMOST | W::WS_EX_TOOLWINDOW, class.as_ptr(), wide("Umodo menu").as_ptr(), W::WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), m, null());
            if h.is_null() { Err(error("The window of the menu can't be made")) } else { Ok(Popup(h)) }
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe { W::DestroyWindow(self.0) };
    }
}

impl Overlay for Popup {
    fn id(&self) -> isize {
        self.0 as isize
    }

    fn show(&mut self, img: &ColorImage, at: (i32, i32)) {
        unsafe {
            let [w, h] = img.size.map(|v| v as i32);
            let screen = G::GetDC(null_mut());
            let mem = G::CreateCompatibleDC(screen);
            let mut i: G::BITMAPINFO = std::mem::zeroed();
            i.bmiHeader = G::BITMAPINFOHEADER { biSize: size_of::<G::BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: G::BI_RGB, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let dib = G::CreateDIBSection(mem, &i, G::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if !dib.is_null() && !bits.is_null() {
                let to = std::slice::from_raw_parts_mut(bits as *mut u8, img.pixels.len() * 4);
                for (o, p) in to.chunks_exact_mut(4).zip(&img.pixels) {
                    o.copy_from_slice(&[p.b(), p.g(), p.r(), p.a()]);
                }
                let old = G::SelectObject(mem, dib);
                let blend = G::BLENDFUNCTION { BlendOp: G::AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: G::AC_SRC_ALPHA as u8 };
                W::UpdateLayeredWindow(self.0, screen, &F::POINT { x: at.0, y: at.1 }, &F::SIZE { cx: w, cy: h }, mem, &F::POINT { x: 0, y: 0 }, 0, &blend, W::ULW_ALPHA);
                G::SelectObject(mem, old);
                G::DeleteObject(dib);
            }
            G::DeleteDC(mem);
            G::ReleaseDC(null_mut(), screen);
            if W::IsWindowVisible(self.0) == 0 {
                W::SetWindowPos(self.0, W::HWND_TOPMOST, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE | W::SWP_SHOWWINDOW);
            }
        }
    }

    fn hide(&mut self) {
        unsafe { W::ShowWindow(self.0, W::SW_HIDE) };
    }
}

struct Desktop;

impl Stand for Desktop {
    fn overlay(&mut self) -> Result<Box<dyn Overlay>, String> {
        Ok(Box::new(Popup::new()?))
    }

    fn behind(&mut self, r: [i32; 4]) -> Option<ColorImage> {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if w <= 0 || h <= 0 || w > 6000 || h > 4000 {
            return None;
        }
        unsafe {
            let screen = G::GetDC(null_mut());
            let mem = G::CreateCompatibleDC(screen);
            let b = G::CreateCompatibleBitmap(screen, w, h);
            let old = G::SelectObject(mem, b);
            G::BitBlt(mem, 0, 0, w, h, screen, r[0], r[1], G::SRCCOPY);
            G::SelectObject(mem, old);
            let v = pixels(b, w, h);
            G::DeleteObject(b);
            G::DeleteDC(mem);
            G::ReleaseDC(null_mut(), screen);
            Some(ColorImage::new([w as usize, h as usize], v?.chunks(4).map(|p| Color32::from_rgb(p[2], p[1], p[0])).collect()))
        }
    }
}

// ----- the icon beside the clock --------------------------------------------------------------------------------------

const TRAY: u32 = W::WM_APP + 9;
/// The window that the icon belongs to. Messages come from it.
static TRAY_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// The icon beside the clock: a click brings the window, a right click shows the menu "Tray".
struct Tray(F::HWND, W::HICON);

unsafe extern "system" fn on_tray(h: F::HWND, msg: u32, w: F::WPARAM, l: F::LPARAM) -> F::LRESULT {
    if msg == TRAY {
        let core = crate::core::core();
        match (l & 0xFFFF) as u32 {
            W::WM_LBUTTONUP => {
                let _ = crate::services::call(core, "", "front", serde_json::Value::Null);
            }
            S::NIN_BALLOONUSERCLICK => core.clicked_message(),
            W::WM_RBUTTONUP => crate::menus::show(core, "Tray", serde_json::Map::new()),
            _ => {}
        }
        return 0;
    }
    static AGAIN: OnceLock<u32> = OnceLock::new();
    if msg == *AGAIN.get_or_init(|| unsafe { W::RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) }) {
        // The taskbar has started anew.
        let i = unsafe { W::GetWindowLongPtrW(h, W::GWLP_USERDATA) } as W::HICON;
        note(h, i, S::NIM_ADD);
    }
    unsafe { W::DefWindowProcW(h, msg, w, l) }
}

fn note(h: F::HWND, i: W::HICON, what: S::NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut d: S::NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = size_of::<S::NOTIFYICONDATAW>() as u32;
        (d.hWnd, d.uID, d.hIcon, d.uCallbackMessage) = (h, 1, i, TRAY);
        d.uFlags = S::NIF_ICON | S::NIF_MESSAGE | S::NIF_TIP | S::NIF_SHOWTIP;
        fill(&mut d.szTip, "Umodo");
        S::Shell_NotifyIconW(what, &d);
    }
}

/// As much of a text as fits, with a zero at the end.
fn fill(to: &mut [u16], s: &str) {
    let l: Vec<u16> = s.encode_utf16().take(to.len() - 1).chain(std::iter::once(0)).collect();
    to[..l.len()].copy_from_slice(&l);
}

/// A message beside the clock, from the icon there.
fn message(title: &str, text: &str) -> bool {
    let h = TRAY_WINDOW.load(Ordering::Relaxed) as F::HWND;
    if h.is_null() {
        return false;
    }
    unsafe {
        let mut d: S::NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = size_of::<S::NOTIFYICONDATAW>() as u32;
        (d.hWnd, d.uID, d.uFlags) = (h, 1, S::NIF_INFO);
        // Umodo has sounds of its own.
        d.dwInfoFlags = S::NIIF_USER | S::NIIF_LARGE_ICON | S::NIIF_NOSOUND;
        // Windows reads it after the call, and shows nothing if it is gone by then. So there is one that stays.
        static ICON: OnceLock<isize> = OnceLock::new();
        d.hBalloonIcon = *ICON.get_or_init(|| to_icon(&metalcore::logo(W::GetSystemMetrics(W::SM_CXICON).max(32) as u32)) as isize) as W::HICON;
        // Without a text there is no message.
        let (title, text) = if text.is_empty() { ("Umodo", title) } else { (title, text) };
        fill(&mut d.szInfoTitle, title);
        fill(&mut d.szInfo, text);
        S::Shell_NotifyIconW(S::NIM_MODIFY, &d) != 0
    }
}

impl Tray {
    fn new() -> Option<Tray> {
        unsafe {
            let class = wide("UmodoTray");
            let m = GetModuleHandleW(null());
            let c = W::WNDCLASSEXW { cbSize: size_of::<W::WNDCLASSEXW>() as u32, lpfnWndProc: Some(on_tray), hInstance: m, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            W::RegisterClassExW(&c);
            let h = W::CreateWindowExW(0, class.as_ptr(), wide("Umodo").as_ptr(), W::WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), m, null());
            if h.is_null() {
                return None;
            }
            let i = to_icon(&metalcore::logo(W::GetSystemMetrics(W::SM_CXSMICON).max(16) as u32));
            W::SetWindowLongPtrW(h, W::GWLP_USERDATA, i as isize);
            note(h, i, S::NIM_ADD);
            TRAY_WINDOW.store(h as isize, Ordering::Relaxed);
            Some(Tray(h, i))
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        TRAY_WINDOW.store(0, Ordering::Relaxed);
        note(self.0, self.1, S::NIM_DELETE);
        unsafe {
            W::DestroyWindow(self.0);
            W::DestroyIcon(self.1);
        }
    }
}

/// An icon of the system from a picture.
fn to_icon(p: &ColorImage) -> W::HICON {
    unsafe {
        let [w, h] = p.size.map(|v| v as i32);
        let mut b: Vec<u8> = vec![40, 0, 0, 0];
        b.extend(w.to_le_bytes());
        // Twice as high: the mask is below.
        b.extend((2 * h).to_le_bytes());
        b.extend([1, 0, 32, 0]);
        b.extend([0; 24]);
        for y in (0..h as usize).rev() {
            for q in &p.pixels[y * w as usize..(y + 1) * w as usize] {
                let [r, g, bl, a] = q.to_srgba_unmultiplied();
                b.extend([bl, g, r, a]);
            }
        }
        b.extend(vec![0u8; ((w as usize).div_ceil(32) * 4) * h as usize]);
        W::CreateIconFromResourceEx(b.as_ptr(), b.len() as u32, 1, 0x0003_0000, w, h, 0)
    }
}

fn menus(core: Arc<Core>, rx: Receiver<Ask>, tray: bool) {
    unsafe {
        D::SetThreadDpiAwarenessContext(D::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        MENU_THREAD.store(T::GetCurrentThreadId(), Ordering::Relaxed);
        Com::CoInitializeEx(null(), Com::COINIT_APARTMENTTHREADED as u32);
        let mut msg: W::MSG = std::mem::zeroed();
        W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_NOREMOVE);
        let mut f = Front::new(core, Box::new(Desktop));
        let _tray = if tray { Tray::new() } else { None };
        let mut wait = None;
        loop {
            let ms = wait.map_or(T::INFINITE, |d: Duration| d.as_millis().clamp(1, 60_000) as u32);
            W::MsgWaitForMultipleObjectsEx(0, null(), ms, W::QS_ALLINPUT, W::MWMO_INPUTAVAILABLE);
            while W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_REMOVE) != 0 {
                if msg.message == W::WM_QUIT {
                    return;
                }
                W::TranslateMessage(&msg);
                W::DispatchMessageW(&msg);
            }
            while let Ok(a) = rx.try_recv() {
                let end = matches!(a, Ask::End);
                f.ask(a);
                if end {
                    return;
                }
            }
            for (id, e) in EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut())) {
                f.happened(id, e);
            }
            wait = f.draw_due();
        }
    }
}

/// Programs that this one starts don't get its own input and output besides theirs. One that outlives it would keep them open,
/// and whoever reads there would wait for that one.
pub fn keep_own_lines() {
    use std::os::windows::io::AsRawHandle;
    for h in [std::io::stdin().as_raw_handle(), std::io::stdout().as_raw_handle(), std::io::stderr().as_raw_handle()] {
        unsafe { F::SetHandleInformation(h, F::HANDLE_FLAG_INHERIT, 0) };
    }
}

/// Whether a file is only a link, and where it goes.
pub fn is_offline(p: &Path) -> bool {
    let a = unsafe { Fs::GetFileAttributesW(wide(&p.to_string_lossy()).as_ptr()) };
    a != Fs::INVALID_FILE_ATTRIBUTES && a & Fs::FILE_ATTRIBUTE_OFFLINE != 0
}

/// Lets Adobe's programs load add-ons that Adobe hasn't signed, for this person only.
pub fn cep_without_signature() -> Result<(), String> {
    use windows_sys::Win32::System::Registry as R;
    let v = wide("1");
    for n in 11..=13 {
        let e = unsafe { R::RegSetKeyValueW(R::HKEY_CURRENT_USER, wide(&format!(r"Software\Adobe\CSXS.{n}")).as_ptr(), wide("PlayerDebugMode").as_ptr(), R::REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2) };
        if e != 0 {
            return Err(std::io::Error::from_raw_os_error(e as i32).to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_lines_are_keys() {
        let line = [(Code::SHIFT, true), (Code(0x0D), true), (Code(0x0D), false), (Code::SHIFT, false)];
        // The key or the letter, and whether it goes down.
        let l: Vec<(u16, bool)> = typing("é\r\n\nb", &line).iter().map(|i| unsafe { i.Anonymous.ki }).map(|k| (if k.wVk == 0 { k.wScan } else { k.wVk }, k.dwFlags & K::KEYEVENTF_KEYUP == 0)).collect();
        let keys = [(0x10, true), (0x0D, true), (0x0D, false), (0x10, false)];
        let (first, last) = ([(0xE9, true), (0xE9, false)], [(0x62, true), (0x62, false)]);
        assert_eq!(l, [&first[..], &keys, &keys, &last].concat());
    }

    /// An app asks which windows there are while it draws, and the thread of Umodo's own window waits for that picture.
    #[test]
    fn windows_are_listed_while_the_thread_of_one_is_busy() {
        let (made, there) = channel();
        let (done, over) = channel::<()>();
        let busy = std::thread::spawn(move || {
            let h = unsafe { W::CreateWindowExW(W::WS_EX_APPWINDOW, wide("STATIC").as_ptr(), wide("Busy window").as_ptr(), W::WS_POPUP | W::WS_VISIBLE, -31000, -31000, 40, 40, null_mut(), null_mut(), null_mut(), null()) };
            made.send(h as isize).unwrap();
            // It takes no message meanwhile.
            let _ = over.recv_timeout(Duration::from_secs(20));
            unsafe { W::DestroyWindow(h) };
        });
        let id = there.recv().unwrap();
        assert_ne!(id, 0);
        let (say, hear) = channel();
        std::thread::spawn(move || say.send(Win.windows()));
        let l = hear.recv_timeout(Duration::from_secs(5));
        let _ = done.send(());
        busy.join().unwrap();
        let l = l.expect("it waited for the window's thread");
        assert!(l.iter().any(|w| w.id == id as i64 && w.title == "Busy window"), "{:?}", l.iter().map(|w| &w.title).collect::<Vec<_>>());
    }
}
