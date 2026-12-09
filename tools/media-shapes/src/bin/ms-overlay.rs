//! A video playing inside a drawdoo object on the desktop, the way Drawdoo shows drawdoos today: a see-through
//! window over the whole screen, updated from a processor bitmap with UpdateLayeredWindowIndirect (only the part
//! that changed). Per video frame: the frame copied into the bitmap through the shape's coverage (the clip,
//! computed once per shape), then the window updated. The window is click-through and drawn at 1 % opacity, so
//! nothing visible happens on screen during the test; the cost does not depend on the opacity.
//!
//! ms-overlay <results folder>

use core_drawing::raster::Image;
use draw_core::shape::{Feather, Look, Rgbai};
use draw_core::tess::{Options, tessellate};
use media_shapes::{stats, video_frame};
use std::ffi::c_void;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation as F;
use windows_sys::Win32::Graphics::Gdi as G;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi as D;
use windows_sys::Win32::UI::WindowsAndMessaging as W;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn proc_(h: F::HWND, m: u32, w: F::WPARAM, l: F::LPARAM) -> F::LRESULT {
    if m == W::WM_MOUSEACTIVATE {
        return W::MA_NOACTIVATE as F::LRESULT;
    }
    unsafe { W::DefWindowProcW(h, m, w, l) }
}

fn pump() {
    unsafe {
        let mut msg: W::MSG = std::mem::zeroed();
        while W::PeekMessageW(&mut msg, null_mut(), 0, 0, W::PM_REMOVE) != 0 {
            W::TranslateMessage(&msg);
            W::DispatchMessageW(&msg);
        }
    }
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "tools/media-shapes/results".into()));
    unsafe { D::SetProcessDpiAwarenessContext(D::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (sw, sh) = unsafe { (W::GetSystemMetrics(W::SM_CXSCREEN), W::GetSystemMetrics(W::SM_CYSCREEN)) };
    let mut md = String::new();
    writeln!(md, "# Video in a drawdoo on the desktop: Drawdoo's see-through window (ms-overlay)\n\nPrimary screen {sw} x {sh}. One layered window over the whole screen (WS_EX_LAYERED | TRANSPARENT | NOACTIVATE | TOPMOST), a 32-bit DIB, UpdateLayeredWindowIndirect with a dirty rectangle, as Drawdoo's `layers.rs` does. Per frame: copy through the shape's coverage (computed once), then the update. Medians (p95) of 150 frames, ms.\n").unwrap();
    writeln!(md, "| Video on screen | Copy through the shape (processor) | UpdateLayeredWindowIndirect, dirty = the video | The same, whole window | Frame total |\n|---|---|---|---|---|").unwrap();

    unsafe {
        let class = wide("MsOverlayTest");
        let wc = W::WNDCLASSEXW {
            cbSize: std::mem::size_of::<W::WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(proc_),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        W::RegisterClassExW(&wc);
        let ex = W::WS_EX_LAYERED | W::WS_EX_NOACTIVATE | W::WS_EX_TOPMOST | W::WS_EX_TOOLWINDOW | W::WS_EX_TRANSPARENT;
        let title = wide("ms-overlay test");
        let hwnd = W::CreateWindowExW(ex, class.as_ptr(), title.as_ptr(), W::WS_POPUP, 0, 0, sw, sh, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        assert!(!hwnd.is_null());
        let screen = G::GetDC(null_mut());
        let mem = G::CreateCompatibleDC(screen);
        G::ReleaseDC(null_mut(), screen);
        let mut info: G::BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<G::BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = sw;
        info.bmiHeader.biHeight = -sh;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = G::BI_RGB;
        let mut bits: *mut c_void = null_mut();
        let dib = G::CreateDIBSection(mem, &info, G::DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!dib.is_null());
        G::SelectObject(mem, dib);
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (sw * sh * 4) as usize);
        px.fill(0);
        let update = |dirty: Option<[i32; 4]>| {
            let blend = G::BLENDFUNCTION { BlendOp: G::AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: G::AC_SRC_ALPHA as u8 };
            let dst = F::POINT { x: 0, y: 0 };
            let size = F::SIZE { cx: sw, cy: sh };
            let src = F::POINT { x: 0, y: 0 };
            let rect = dirty.map(|d| F::RECT { left: d[0], top: d[1], right: d[2], bottom: d[3] });
            let info = W::UPDATELAYEREDWINDOWINFO {
                cbSize: std::mem::size_of::<W::UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: &dst,
                psize: &size,
                hdcSrc: mem,
                pptSrc: &src,
                crKey: 0,
                pblend: &blend,
                dwFlags: W::ULW_ALPHA,
                prcDirty: rect.as_ref().map_or(null(), |r| r as *const F::RECT),
            };
            W::UpdateLayeredWindowIndirect(hwnd, &info)
        };
        update(None);
        W::SetWindowPos(hwnd, W::HWND_TOPMOST, 0, 0, 0, 0, W::SWP_NOMOVE | W::SWP_NOSIZE | W::SWP_NOACTIVATE | W::SWP_SHOWWINDOW);
        pump();

        for &(vw, vh) in &[(480usize, 270usize), (960, 540), (1280, 720), (sw as usize, sh as usize)] {
            let frames: Vec<Vec<u8>> = (0..6).map(|i| video_frame(vw, vh, i * 9)).collect();
            // The shape's coverage at the frame's size, from draw-core's mesh (feathered blob), once.
            let mut s = core_drawing::shapes::blob(1, vw as f64 / 2.0, vh as f64 / 2.0, vh as f64 * 0.45, 0.25, 9, Look { stroke: Rgbai::rgba(0.0, 0.0, 0.0, 0.0), fill: Rgbai::WHITE, ..Default::default() });
            for a in &mut s.anchors {
                a.p[0] = vw as f64 / 2.0 + (a.p[0] - vw as f64 / 2.0) * (vw as f64 / vh as f64);
                a.hin[0] *= vw as f64 / vh as f64;
                a.hout[0] *= vw as f64 / vh as f64;
            }
            s.look.feather = Feather { inside: 12.0, outside: 12.0 };
            let mut cimg = Image::new(vw, vh, [0.0, 0.0, 0.0]);
            cimg.draw_out(&tessellate(&s, &Options::default()), &[], 0.0, 0.0, 1.0);
            let cov: Vec<u16> = cimg.px.iter().map(|p| (p[0].clamp(0.0, 1.0) * 255.0) as u16).collect();
            let (ox, oy) = ((sw as usize - vw) / 2, (sh as usize - vh) / 2);
            let dirty = [ox as i32, oy as i32, (ox + vw) as i32, (oy + vh) as i32];
            // 1 % opacity: coverage scaled by 3/255.
            let mut copy_t = Vec::new();
            let mut upd_t = Vec::new();
            let mut full_t = Vec::new();
            let mut tot_t = Vec::new();
            for f in 0..150 {
                let t0 = Instant::now();
                let src = &frames[f % frames.len()];
                for y in 0..vh {
                    let srow = &src[y * vw * 4..(y + 1) * vw * 4];
                    let crow = &cov[y * vw..(y + 1) * vw];
                    let d0 = ((oy + y) * sw as usize + ox) * 4;
                    let drow = &mut px[d0..d0 + vw * 4];
                    for x in 0..vw {
                        let a = crow[x] * 3 / 255; // 0..3
                        // DIB is BGRA, premultiplied.
                        drow[x * 4] = (srow[x * 4 + 2] as u16 * a / 255) as u8;
                        drow[x * 4 + 1] = (srow[x * 4 + 1] as u16 * a / 255) as u8;
                        drow[x * 4 + 2] = (srow[x * 4] as u16 * a / 255) as u8;
                        drow[x * 4 + 3] = a as u8;
                    }
                }
                let t1 = Instant::now();
                update(Some(dirty));
                let t2 = Instant::now();
                pump();
                copy_t.push((t1 - t0).as_secs_f64() * 1000.0);
                upd_t.push((t2 - t1).as_secs_f64() * 1000.0);
                tot_t.push((t2 - t0).as_secs_f64() * 1000.0);
            }
            for _ in 0..60 {
                let t = Instant::now();
                update(None);
                full_t.push(media_shapes::ms(t));
                pump();
            }
            let (c, cp, _) = stats(&copy_t[10..]);
            let (u, up, _) = stats(&upd_t[10..]);
            let (fu, fp, _) = stats(&full_t[10..]);
            let (t, tp, _) = stats(&tot_t[10..]);
            writeln!(md, "| {vw} x {vh} | {c:.2} ({cp:.2}) | {u:.2} ({up:.2}) | {fu:.2} ({fp:.2}) | {t:.2} ({tp:.2}) |").unwrap();
            px.fill(0);
            update(None);
        }
        W::DestroyWindow(hwnd);
        G::DeleteObject(dib);
        G::DeleteDC(mem);
    }
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("overlay.md"), &md).unwrap();
    print!("{md}");
}
