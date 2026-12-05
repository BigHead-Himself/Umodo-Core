//! The core's input path with Drawdoo as a thin app (results/hook.md):
//! 1. contexts the core tests itself because it holds the drawings (draw-core): a point within reach, the
//!    curve within reach, inside a shape; per pointer event, on the user's drawdoos;
//! 2. a real low-level keyboard hook in the core: it decides alone whether a key goes to Drawdoo (never asking
//!    Drawdoo), hands it over, and Drawdoo answers; with Drawdoo frozen, the hook goes on deciding in
//!    microseconds and gives the keys back to the system; Drawdoo's menu opened by the core (no round trip)
//!    and a chosen item sent as a command.
//!
//! Safety: the hook acts only on key events this program sends itself (marked in dwExtraInfo) with virtual-key
//! codes no keyboard has (0x97 to 0x99); every other event passes untouched at once.
//!
//! cd-hook <drawdoo-thin.exe> <canonical folder> <results folder>

use draw_core::curve;
use draw_core::shape::{Drawing, Shape};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn load(dir: &Path) -> Vec<Shape> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.to_string_lossy().ends_with(".canon.json")
                && let Ok(d) = serde_json::from_slice::<Drawing>(&std::fs::read(&p).unwrap())
            {
                v.extend(d.shapes);
            }
        }
    }
    v
}

/// A uniform grid over points (or segments, by their bounds), for "anything within r of here?".
struct Grid {
    cell: f64,
    x0: f64,
    y0: f64,
    w: usize,
    h: usize,
    bins: Vec<Vec<u32>>,
}

impl Grid {
    fn new(boxes: &[[f64; 4]], cell: f64) -> Grid {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for q in boxes {
            b[0] = b[0].min(q[0]);
            b[1] = b[1].min(q[1]);
            b[2] = b[2].max(q[2]);
            b[3] = b[3].max(q[3]);
        }
        let w = (((b[2] - b[0]) / cell).ceil() as usize).max(1);
        let h = (((b[3] - b[1]) / cell).ceil() as usize).max(1);
        let mut g = Grid { cell, x0: b[0], y0: b[1], w, h, bins: vec![Vec::new(); w * h] };
        for (i, q) in boxes.iter().enumerate() {
            let (c0, r0) = g.at(q[0], q[1]);
            let (c1, r1) = g.at(q[2], q[3]);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    g.bins[r * w + c].push(i as u32);
                }
            }
        }
        g
    }
    fn at(&self, x: f64, y: f64) -> (usize, usize) {
        let c = (((x - self.x0) / self.cell).floor().max(0.0) as usize).min(self.w - 1);
        let r = (((y - self.y0) / self.cell).floor().max(0.0) as usize).min(self.h - 1);
        (c, r)
    }
    fn near(&self, x: f64, y: f64, r: f64, out: &mut Vec<u32>) {
        out.clear();
        let (c0, r0) = self.at(x - r, y - r);
        let (c1, r1) = self.at(x + r, y + r);
        for rr in r0..=r1 {
            for cc in c0..=c1 {
                out.extend_from_slice(&self.bins[rr * self.w + cc]);
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

fn contexts(md: &mut String, canon: &Path) {
    let shapes = load(canon);
    // The user's drawdoos are in different places on a 3-screen desktop: lay them side by side as one big drawing.
    let mut anchors: Vec<[f64; 2]> = Vec::new();
    let mut segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
    let mut polys: Vec<(Vec<[f64; 2]>, [f64; 4])> = Vec::new();
    for s in &shapes {
        for a in &s.anchors {
            anchors.push(a.p);
        }
        let f = curve::flatten(s, 0.5, 0.0, &|_| false);
        let pts = f.points();
        for k in 0..f.pieces() {
            segs.push((pts[k], pts[(k + 1) % pts.len()]));
        }
        if f.closed && pts.len() >= 3 {
            polys.push((pts.clone(), f.bounds()));
        }
    }
    let boxes_a: Vec<[f64; 4]> = anchors.iter().map(|p| [p[0], p[1], p[0], p[1]]).collect();
    let boxes_s: Vec<[f64; 4]> = segs.iter().map(|(a, b)| [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]).collect();
    let t = Instant::now();
    let ga = Grid::new(&boxes_a, 32.0);
    let gs = Grid::new(&boxes_s, 32.0);
    let build_ms = t.elapsed().as_secs_f64() * 1000.0;
    let mut bb = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for q in &boxes_s {
        bb[0] = bb[0].min(q[0]);
        bb[1] = bb[1].min(q[1]);
        bb[2] = bb[2].max(q[2]);
        bb[3] = bb[3].max(q[3]);
    }
    let mut rng = fastrand::Rng::with_seed(7);
    let qs: Vec<[f64; 2]> = (0..100_000).map(|_| [bb[0] + rng.f64() * (bb[2] - bb[0]), bb[1] + rng.f64() * (bb[3] - bb[1])]).collect();
    let near_point = |p: [f64; 2], r: f64, idx: Option<&Grid>, tmp: &mut Vec<u32>| -> bool {
        match idx {
            None => anchors.iter().any(|a| (a[0] - p[0]).hypot(a[1] - p[1]) <= r),
            Some(g) => {
                g.near(p[0], p[1], r, tmp);
                tmp.iter().any(|&i| {
                    let a = anchors[i as usize];
                    (a[0] - p[0]).hypot(a[1] - p[1]) <= r
                })
            }
        }
    };
    let seg_d = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| curve::nearest(&[a, b], false, p).0;
    let near_curve = |p: [f64; 2], r: f64, idx: Option<&Grid>, tmp: &mut Vec<u32>| -> bool {
        match idx {
            None => segs.iter().any(|(a, b)| seg_d(p, *a, *b) <= r),
            Some(g) => {
                g.near(p[0], p[1], r, tmp);
                tmp.iter().any(|&i| {
                    let (a, b) = segs[i as usize];
                    seg_d(p, a, b) <= r
                })
            }
        }
    };
    let inside_any = |p: [f64; 2]| polys.iter().any(|(pts, b)| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3] && curve::inside(pts, p));
    let mut tmp = Vec::new();
    let time = |f: &mut dyn FnMut([f64; 2]) -> bool| -> (f64, usize) {
        let t = Instant::now();
        let mut hits = 0;
        for q in &qs {
            if f(*q) {
                hits += 1;
            }
        }
        (t.elapsed().as_secs_f64() * 1e6 / qs.len() as f64, hits)
    };
    let (pb, hb) = time(&mut |q| near_point(q, 12.0, None, &mut tmp));
    let (pg, hg) = time(&mut |q| near_point(q, 12.0, Some(&ga), &mut tmp));
    let (cb, _) = time(&mut |q| near_curve(q, 6.0, None, &mut tmp));
    let (cg, _) = time(&mut |q| near_curve(q, 6.0, Some(&gs), &mut tmp));
    let (ib, ih) = time(&mut |q| inside_any(q));
    writeln!(md, "## 1. Contexts the core tests itself (it holds the drawings)\n").ok();
    writeln!(md, "All the user's drawdoos at once ({} shapes, {} anchors, {} straight pieces of curve, {} closed shapes), 100,000 random pointer places:\n", shapes.len(), anchors.len(), segs.len(), polys.len()).ok();
    writeln!(md, "| Context | Every shape tried (µs per event) | With a 32 px grid (µs) |").ok();
    writeln!(md, "|---|---|---|").ok();
    writeln!(md, "| A point within 12 px (a context block's slider) | {pb:.2} | {pg:.3} ({} hits; grid agrees: {}) |", hb, hb == hg).ok();
    writeln!(md, "| The curve within 6 px | {cb:.2} | {cg:.3} |").ok();
    writeln!(md, "| Inside a closed shape (bounds first) | {ib:.2} ({ih} hits) | |").ok();
    writeln!(md, "\nThe grids took {build_ms:.2} ms to build (again when the drawing changes, or only the changed shapes' cells).").ok();
}

#[cfg(windows)]
mod live {
    use super::*;
    use draw_core::service::{FromApp, InputEv, MenuItem, PROTOCOL, ToApp, wire};
    use draw_core::shape::{Bevel, Glow, Look, Rgbai};
    use draw_core::tess::{self, Options};
    use std::io::{BufReader, BufWriter};
    use std::process::{Command, Stdio};
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;
    use windows_sys::Win32::Foundation as F;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse as K;
    use windows_sys::Win32::UI::WindowsAndMessaging as W;

    const MARK: usize = 0x0C0D_E001;
    const VK_DRAWDOO: u16 = 0x97;
    const VK_MENU: u16 = 0x98;
    const VK_CHOOSE: u16 = 0x99;

    /// Drawdoo owns the input (the watchdog clears it).
    static OWNS: AtomicBool = AtomicBool::new(true);
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static SWALLOWED: AtomicU64 = AtomicU64::new(0);
    static PASSED: AtomicU64 = AtomicU64::new(0);
    static NS_SUM: AtomicU64 = AtomicU64::new(0);
    static NS_MAX: AtomicU64 = AtomicU64::new(0);
    static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);

    thread_local! {
        static TX: std::cell::RefCell<Option<Sender<(u16, bool, Instant)>>> = const { std::cell::RefCell::new(None) };
    }

    unsafe extern "system" fn proc_(code: i32, wparam: F::WPARAM, lparam: F::LPARAM) -> F::LRESULT {
        let t0 = Instant::now();
        if code == W::HC_ACTION as i32 {
            let k = unsafe { &*(lparam as *const W::KBDLLHOOKSTRUCT) };
            if k.dwExtraInfo == MARK && (VK_DRAWDOO as u32..=VK_CHOOSE as u32).contains(&k.vkCode) {
                CALLS.fetch_add(1, Relaxed);
                let vk = k.vkCode as u16;
                let down = matches!(wparam as u32, W::WM_KEYDOWN | W::WM_SYSKEYDOWN);
                // The decision, from the core's own state only: Drawdoo's declared key while it owns the input;
                // the menu keys always (the core's Menus app).
                let take = if vk == VK_DRAWDOO { OWNS.load(Relaxed) } else { true };
                if take {
                    TX.with(|t| {
                        if let Some(tx) = t.borrow().as_ref() {
                            let _ = tx.send((vk, down, t0));
                        }
                    });
                    SWALLOWED.fetch_add(1, Relaxed);
                    let ns = t0.elapsed().as_nanos() as u64;
                    NS_SUM.fetch_add(ns, Relaxed);
                    NS_MAX.fetch_max(ns, Relaxed);
                    return 1;
                }
                PASSED.fetch_add(1, Relaxed);
                let ns = t0.elapsed().as_nanos() as u64;
                NS_SUM.fetch_add(ns, Relaxed);
                NS_MAX.fetch_max(ns, Relaxed);
            }
        }
        unsafe { W::CallNextHookEx(null_mut(), code, wparam, lparam) }
    }

    fn send_key(vk: u16, down: bool) {
        let flags = if down { 0 } else { K::KEYEVENTF_KEYUP };
        let inp = K::INPUT { r#type: K::INPUT_KEYBOARD, Anonymous: K::INPUT_0 { ki: K::KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: MARK } } };
        unsafe { K::SendInput(1, &inp, std::mem::size_of::<K::INPUT>() as i32) };
    }

    fn stats(v: &mut [f64]) -> (f64, f64, f64) {
        if v.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (v[v.len() / 2], v[(v.len() * 95 / 100).min(v.len() - 1)], v[v.len() - 1])
    }

    struct App {
        to: Sender<ToApp>,
        from: Receiver<Option<(FromApp, Instant)>>,
        child: std::process::Child,
    }

    fn spawn(exe: &Path) -> App {
        let mut child = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("spawn");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (to, rx) = channel::<ToApp>();
        let (tx, from) = channel();
        std::thread::spawn(move || {
            let mut w = BufWriter::new(stdin);
            while let Ok(m) = rx.recv() {
                if wire::write(&mut w, &m).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            loop {
                match wire::read::<_, FromApp>(&mut r) {
                    Ok((m, _)) => {
                        let _ = tx.send(Some((m, Instant::now())));
                    }
                    Err(_) => {
                        let _ = tx.send(None);
                        break;
                    }
                }
            }
        });
        App { to, from, child }
    }

    fn wait_done(app: &App, seq: u64, timeout: Duration, menus: &mut Vec<(String, Vec<MenuItem>)>) -> Option<Instant> {
        let until = Instant::now() + timeout;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match app.from.recv_timeout(left) {
                Ok(Some((FromApp::Done { seq: s, .. }, t))) if s == seq => return Some(t),
                Ok(Some((FromApp::Menu { id, items }, _))) => menus.push((id, items)),
                Ok(Some(_)) => {}
                _ => return None,
            }
        }
    }

    /// The core draws an app's menu with its theme (draw-core): a panel and one rounded item per entry.
    fn draw_menu(items: &[MenuItem], at: [f64; 2]) -> (usize, usize) {
        let mut l = Look::default();
        l.stroke = Rgbai::rgba(0.7, 0.85, 1.0, 0.6);
        l.fill = Rgbai::rgba(0.12, 0.14, 0.2, 0.96);
        l.glow = Glow { size: 10.0, color: [0.0, 0.0, 0.0, 0.5] };
        let mut shapes = vec![core_drawing::shapes::widths(core_drawing::shapes::rounded_rect(1, at[0], at[1], 180.0, 12.0 + items.len() as f64 * 34.0, 10.0, l), 1.0)];
        for (i, _) in items.iter().enumerate() {
            let mut li = Look::default();
            li.stroke = Rgbai::NONE;
            li.fill = Rgbai::rgba(0.22, 0.3, 0.45, 1.0);
            li.bevel_in = Bevel { size: 4.0, depth: 0.6 };
            shapes.push(core_drawing::shapes::widths(core_drawing::shapes::rounded_rect(10 + i as u64, at[0] + 6.0, at[1] + 6.0 + i as f64 * 34.0, 168.0, 30.0, 6.0, li), 0.0));
        }
        let mut tris = 0;
        for s in &shapes {
            tris += tess::tessellate(s, &Options::default()).tris();
        }
        (shapes.len(), tris)
    }

    pub fn run(md: &mut String, exe: &Path) {
        // The hook thread.
        let (tx, rx) = channel::<(u16, bool, Instant)>();
        let hook_thread = std::thread::spawn(move || unsafe {
            TX.with(|t| *t.borrow_mut() = Some(tx));
            HOOK_THREAD.store(GetCurrentThreadId(), Relaxed);
            let h = W::SetWindowsHookExW(W::WH_KEYBOARD_LL, Some(proc_), GetModuleHandleW(std::ptr::null()), 0);
            if h.is_null() {
                return;
            }
            let mut msg: W::MSG = std::mem::zeroed();
            while W::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                W::TranslateMessage(&msg);
                W::DispatchMessageW(&msg);
            }
            W::UnhookWindowsHookEx(h);
        });
        std::thread::sleep(Duration::from_millis(200));
        let app = spawn(exe);
        let mut menus: Vec<(String, Vec<MenuItem>)> = Vec::new();
        let _ = app.from.recv_timeout(Duration::from_secs(5));
        let _ = app.to.send(ToApp::Welcome { protocol: PROTOCOL, core: "cd-hook".into(), app_id: 1 });
        let _ = app.to.send(ToApp::Snapshot { doc: "h".into(), drawing: Drawing::default(), seq: 0 });
        // Its Open, Keys and Menu.
        let until = Instant::now() + Duration::from_secs(5);
        while menus.is_empty() && Instant::now() < until {
            if let Ok(Some((FromApp::Menu { id, items }, _))) = app.from.recv_timeout(Duration::from_millis(200)) {
                menus.push((id, items));
            }
        }
        // ---------------------------------------------------------------- keys to Drawdoo
        let mut to_hook = Vec::new();
        let mut hook_to_done = Vec::new();
        let mut seq = 0u64;
        for i in 0..200 {
            let down = i % 2 == 0;
            let t_send = Instant::now();
            send_key(VK_DRAWDOO, down);
            let Ok((vk, d, t_hook)) = rx.recv_timeout(Duration::from_secs(2)) else { break };
            seq += 1;
            let _ = app.to.send(ToApp::Input { seq, ev: InputEv::Key { vk, down: d } });
            if let Some(t_done) = wait_done(&app, seq, Duration::from_secs(2), &mut menus) {
                to_hook.push(t_hook.duration_since(t_send).as_secs_f64() * 1000.0);
                hook_to_done.push(t_done.duration_since(t_hook).as_secs_f64() * 1000.0);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        let calls1 = CALLS.load(Relaxed);
        let ns1 = NS_SUM.load(Relaxed) as f64 / calls1.max(1) as f64;
        let (a50, a95, amax) = stats(&mut to_hook);
        let (b50, b95, bmax) = stats(&mut hook_to_done);
        writeln!(md, "\n## 2. A real keyboard hook in the core, Drawdoo in another program\n").ok();
        writeln!(md, "- {} key events: SendInput to the core's hook {:.3} ms median ({:.3} p95, {:.3} max); hook to Drawdoo's Done (handed over by the core's loop, Drawdoo's editor, its answer) {:.3} ms median ({:.3} p95, {:.3} max).", to_hook.len(), a50, a95, amax, b50, b95, bmax).ok();
        writeln!(md, "- The hook's own time per event (the decision from the core's state, handing the key to the core's loop): {:.1} µs on average, {:.1} µs at most.", ns1 / 1000.0, NS_MAX.load(Relaxed) as f64 / 1000.0).ok();
        // ---------------------------------------------------------------- the menu, opened by the core
        let items = menus.iter().find(|m| m.0 == "drawdoo.looks").map(|m| m.1.clone()).unwrap_or_default();
        let mut open = Vec::new();
        for k in 0..20 {
            let t_send = Instant::now();
            send_key(VK_MENU, true);
            let Ok((_, _, t_hook)) = rx.recv_timeout(Duration::from_secs(2)) else { break };
            let (n, tris) = draw_menu(&items, [400.0, 300.0 + k as f64]);
            let ready = Instant::now();
            open.push((ready.duration_since(t_hook).as_secs_f64() * 1000.0, ready.duration_since(t_send).as_secs_f64() * 1000.0, n, tris));
            send_key(VK_MENU, false);
            let _ = rx.recv_timeout(Duration::from_secs(2));
        }
        let mut o1: Vec<f64> = open.iter().map(|x| x.0).collect();
        let mut o2: Vec<f64> = open.iter().map(|x| x.1).collect();
        // Choose "Glitch": the core sends Drawdoo the item's command.
        let mut cmd = Vec::new();
        for _ in 0..20 {
            send_key(VK_CHOOSE, true);
            let Ok((_, _, t_hook)) = rx.recv_timeout(Duration::from_secs(2)) else { break };
            seq += 1;
            let name = items.get(1).map(|i| i.command.clone()).unwrap_or_default();
            let _ = app.to.send(ToApp::Command { seq, name });
            if let Some(t_done) = wait_done(&app, seq, Duration::from_secs(2), &mut menus) {
                cmd.push(t_done.duration_since(t_hook).as_secs_f64() * 1000.0);
            }
            send_key(VK_CHOOSE, false);
            let _ = rx.recv_timeout(Duration::from_secs(2));
        }
        let (m50, _, mmax) = stats(&mut o1);
        let (m2, _, _) = stats(&mut o2);
        let (c50, _, cmax) = stats(&mut cmd);
        writeln!(md, "- Drawdoo's looks menu ({} items, declared by Drawdoo once at the start): the core opened it {} times without asking Drawdoo: hook to menu triangles ready {:.3} ms median ({:.3} max), {:.3} ms from the key sent; {} shapes, {} triangles, drawn with the theme each time (no cache).", items.len(), open.len(), m50, mmax, m2, open.first().map(|x| x.2).unwrap_or(0), open.first().map(|x| x.3).unwrap_or(0)).ok();
        writeln!(md, "- An item chosen (Glitch): command to Drawdoo and its Done {:.3} ms median ({:.3} max).", c50, cmax).ok();
        // ---------------------------------------------------------------- Drawdoo frozen
        seq += 1;
        let freeze_seq = seq;
        let _ = app.to.send(ToApp::Input { seq: freeze_seq, ev: InputEv::Char('\u{F8FF}') });
        let calls0 = CALLS.load(Relaxed);
        let (ns0, sw0, pa0) = (NS_SUM.load(Relaxed), SWALLOWED.load(Relaxed), PASSED.load(Relaxed));
        NS_MAX.store(0, Relaxed);
        let t0 = Instant::now();
        let mut forwarded_waiting = 0;
        let mut given_back_ms = -1.0;
        let mut came_back_ms = -1.0;
        let mut i = 0;
        while t0.elapsed() < Duration::from_millis(3600) {
            send_key(VK_DRAWDOO, i % 2 == 0);
            i += 1;
            // Keys the hook took go to Drawdoo's queue (it does not answer).
            while let Ok((vk, d, _)) = rx.try_recv() {
                seq += 1;
                let _ = app.to.send(ToApp::Input { seq, ev: InputEv::Key { vk, down: d } });
                forwarded_waiting += 1;
            }
            // Drawdoo's answers.
            while let Ok(Some((m, _))) = app.from.try_recv() {
                if let FromApp::Done { seq: s, .. } = m
                    && s == freeze_seq
                    && came_back_ms < 0.0
                {
                    came_back_ms = t0.elapsed().as_secs_f64() * 1000.0;
                }
            }
            // The watchdog: no answer for 250 ms, the input goes back to the system.
            if given_back_ms < 0.0 && came_back_ms < 0.0 && t0.elapsed() > Duration::from_millis(250) {
                OWNS.store(false, Relaxed);
                given_back_ms = t0.elapsed().as_secs_f64() * 1000.0;
            }
            if came_back_ms >= 0.0 && !OWNS.load(Relaxed) {
                // It answers again: resync, and it owns the input again.
                let _ = app.to.send(ToApp::Snapshot { doc: "h".into(), drawing: Drawing::default(), seq: 1 });
                OWNS.store(true, Relaxed);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let calls = CALLS.load(Relaxed) - calls0;
        let ns = (NS_SUM.load(Relaxed) - ns0) as f64 / calls.max(1) as f64;
        let swallowed = SWALLOWED.load(Relaxed) - sw0;
        let passed = PASSED.load(Relaxed) - pa0;
        writeln!(md, "- Drawdoo frozen 3 s: {} key events meanwhile; the hook took {:.1} µs on average ({:.1} µs at most), never waiting; {} went to Drawdoo's queue before the watchdog gave the input back after {:.0} ms, {} passed to the system after it; Drawdoo answered again after {:.0} ms and got the input back.", calls, ns / 1000.0, NS_MAX.load(Relaxed) as f64 / 1000.0, forwarded_waiting.min(swallowed as i32), given_back_ms, passed, came_back_ms).ok();
        // Done.
        let mut app = app;
        let _ = app.child.kill();
        let tid = HOOK_THREAD.load(Relaxed);
        unsafe {
            W::PostThreadMessageW(tid, W::WM_QUIT, 0, 0);
        }
        let _ = hook_thread.join();
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let exe = PathBuf::from(&a[1]);
    let canon = PathBuf::from(&a[2]);
    let res = PathBuf::from(&a[3]);
    std::fs::create_dir_all(&res).ok();
    let mut md = String::new();
    writeln!(md, "# The core's input path: contexts, a real hook, Drawdoo's menu\n").ok();
    contexts(&mut md, &canon);
    #[cfg(windows)]
    live::run(&mut md, &exe);
    std::fs::write(res.join("hook.md"), &md).unwrap();
    print!("{md}");
}
