//! A stand-in for the core with draw-core as its service, driving the thin Drawdoo (another program, over its
//! standard input and output) through scripted gestures: how long each input takes from the core back to the
//! core's drawing, what travels, and what happens when Drawdoo is killed or frozen mid-gesture, when two apps
//! write to one drawing. Results: results/core-service.md and results/core-frame.png.
//!
//! cd-core <drawdoo-thin.exe> <canonical folder> <results folder>

use core_drawing::raster::{Image, TexImg};
use draw_core::mesh::{Mesh, Tex};
use draw_core::service::{FromApp, InputEv, PROTOCOL, Service, ToApp, wire};
use draw_core::shape::{Drawing, Shape};
use draw_core::tess::Options;
use std::fmt::Write as _;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// A message from the app, when it arrived and its size; None: the app's output ended.
type Arrived = Option<(FromApp, usize, Instant)>;

struct Link {
    child: Child,
    to: Sender<ToApp>,
    from: Receiver<Arrived>,
}

fn spawn(exe: &Path) -> Link {
    let err = match std::env::var("CD_CORE_APP_LOG") {
        Ok(p) => std::fs::OpenOptions::new().create(true).append(true).open(p).map(Stdio::from).unwrap_or(Stdio::null()),
        Err(_) => Stdio::null(),
    };
    let mut child = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(err).spawn().expect("spawn drawdoo-thin");
    let stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (to, to_rx) = channel::<ToApp>();
    let (from_tx, from) = channel::<Arrived>();
    // Writer thread: the core never blocks on a pipe.
    std::thread::spawn(move || {
        let mut w = BufWriter::with_capacity(1 << 16, stdin);
        while let Ok(m) = to_rx.recv() {
            if wire::write(&mut w, &m).is_err() {
                break;
            }
        }
    });
    // Reader thread.
    std::thread::spawn(move || {
        let mut r = BufReader::with_capacity(1 << 16, stdout);
        loop {
            match wire::read::<_, FromApp>(&mut r) {
                Ok((m, n)) => {
                    if from_tx.send(Some((m, n, Instant::now()))).is_err() {
                        break;
                    }
                }
                Err(_) => {
                    let _ = from_tx.send(None);
                    break;
                }
            }
        }
    });
    Link { child, to, from }
}

struct Core {
    svc: Service,
    doc: String,
    app_id: u16,
    overlay: Vec<Mesh>,
    bytes_in: usize,
    rejected: usize,
}

impl Core {
    /// Applies one message from the app; returns Done's (seq, app's us) when it is one.
    fn apply(&mut self, m: FromApp, n: usize) -> Option<(u64, f64)> {
        self.bytes_in += n;
        match m {
            FromApp::Put { doc, shapes, removed, order, commit } => {
                let ap = self.svc.put(self.app_id, &doc, shapes, &removed, order.as_deref(), commit.as_deref());
                self.rejected += ap.rejected.len();
            }
            FromApp::Preview { doc, shapes } => {
                let ap = self.svc.preview(self.app_id, &doc, shapes);
                self.rejected += ap.rejected.len();
            }
            FromApp::Overlay { meshes } => self.overlay = meshes,
            FromApp::Done { seq, us } => return Some((seq, us)),
            _ => {}
        }
        None
    }

    /// Draws the drawing as the core would each frame (meshes from the cache, the changed ones made again).
    fn compose(&mut self) -> (usize, f64) {
        let t = Instant::now();
        let outs = self.svc.compose(&self.doc);
        let tris: usize = outs.iter().map(|o| o.tris()).sum::<usize>() + self.overlay.iter().map(|m| m.tris()).sum::<usize>();
        (tris, t.elapsed().as_secs_f64() * 1e6)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Kind {
    MoveInGesture,
    Move,
    Button,
    Key,
    Wheel,
}

struct Rec {
    kind: Kind,
    total_us: f64,
    app_us: f64,
    core_us: f64,
    bytes: usize,
}

fn vk(c: char) -> u16 {
    c.to_ascii_uppercase() as u16
}

/// Gestures as input events (positions in the drawing's space).
fn script() -> Vec<InputEv> {
    let mut s = Vec::new();
    let mv = |s: &mut Vec<InputEv>, x: f64, y: f64| s.push(InputEv::Move { x, y });
    let path = |s: &mut Vec<InputEv>, a: (f64, f64), b: (f64, f64), n: usize| {
        for k in 1..=n {
            let t = k as f64 / n as f64;
            s.push(InputEv::Move { x: a.0 + (b.0 - a.0) * t, y: a.1 + (b.1 - a.1) * t });
        }
    };
    let click = |s: &mut Vec<InputEv>| {
        s.push(InputEv::Button { b: 0, down: true });
        s.push(InputEv::Button { b: 0, down: false });
    };
    // Lines with the left button.
    for i in 0..4 {
        let y = 120.0 + i as f64 * 70.0;
        mv(&mut s, 100.0, y);
        s.push(InputEv::Button { b: 0, down: true });
        path(&mut s, (100.0, y), (420.0, y + 40.0), 16);
        s.push(InputEv::Button { b: 0, down: false });
        click(&mut s);
    }
    // Rectangles with D.
    for i in 0..3 {
        let (x, y) = (560.0 + i as f64 * 220.0, 160.0);
        mv(&mut s, x, y);
        s.push(InputEv::Key { vk: vk('d'), down: true });
        path(&mut s, (x, y), (x + 80.0, y + 60.0), 16);
        s.push(InputEv::Key { vk: vk('d'), down: false });
        click(&mut s);
    }
    // Free-hand circles with Q.
    for i in 0..2 {
        let (cx, cy) = (300.0 + i as f64 * 300.0, 560.0);
        mv(&mut s, cx + 90.0, cy);
        s.push(InputEv::Key { vk: vk('q'), down: true });
        for k in 1..=72 {
            let a = k as f64 / 72.0 * std::f64::consts::TAU;
            mv(&mut s, cx + 90.0 * a.cos(), cy + 70.0 * a.sin());
        }
        s.push(InputEv::Key { vk: vk('q'), down: false });
        click(&mut s);
    }
    // Arrows with Z.
    for i in 0..2 {
        let (x, y) = (900.0 + i as f64 * 150.0, 450.0);
        mv(&mut s, x, y);
        s.push(InputEv::Key { vk: vk('z'), down: true });
        path(&mut s, (x, y), (x + 120.0, y + 160.0), 16);
        s.push(InputEv::Key { vk: vk('z'), down: false });
        click(&mut s);
    }
    // Drag the first line's start point, then the first rectangle's corner area.
    for (a, b) in [((100.0, 120.0), (60.0, 90.0)), ((420.0, 160.0), (470.0, 200.0))] {
        mv(&mut s, a.0 + 30.0, a.1 + 30.0);
        mv(&mut s, a.0, a.1);
        s.push(InputEv::Button { b: 0, down: true });
        path(&mut s, a, b, 24);
        s.push(InputEv::Button { b: 0, down: false });
    }
    // The wheel over a point (its curvature).
    mv(&mut s, 60.0, 90.0);
    for k in 0..12 {
        s.push(InputEv::Wheel { notches: if k < 6 { 1.0 } else { -1.0 } });
    }
    s
}

fn classify(ev: &InputEv, held: bool) -> Kind {
    match ev {
        InputEv::Move { .. } => {
            if held {
                Kind::MoveInGesture
            } else {
                Kind::Move
            }
        }
        InputEv::Button { .. } => Kind::Button,
        InputEv::Key { .. } => Kind::Key,
        InputEv::Wheel { .. } => Kind::Wheel,
        InputEv::Char(_) => Kind::Key,
    }
}

/// Waits for Done(seq), applying everything that comes meanwhile; None if the app ended or the time ran out.
fn wait_done(core: &mut Core, link: &Link, seq: u64, timeout: Duration) -> Option<f64> {
    let until = Instant::now() + timeout;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match link.from.recv_timeout(left) {
            Ok(Some((m, n, _))) => {
                if let Some((s, us)) = core.apply(m, n)
                    && s == seq
                {
                    return Some(us);
                }
            }
            Ok(None) => return None,
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

fn hello(link: &Link, core: &mut Core, drawing: Drawing) {
    // Hello from the app first.
    if let Ok(Some((m, n, _))) = link.from.recv_timeout(Duration::from_secs(10)) {
        core.bytes_in += n;
        let _ = m;
    }
    let _ = link.to.send(ToApp::Welcome { protocol: PROTOCOL, core: "cd-core".into(), app_id: core.app_id });
    let _ = link.to.send(ToApp::Snapshot { doc: core.doc.clone(), drawing, seq: 0 });
    // Its Open.
    let _ = link.from.recv_timeout(Duration::from_secs(10));
}

fn stats(v: &mut [f64]) -> (f64, f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (v[v.len() / 2], v[(v.len() * 95 / 100).min(v.len() - 1)], v[v.len() - 1])
}

fn load_drawing(p: &Path) -> Drawing {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

/// The drawing as the core holds it, without previews, as comparable JSON (shapes by id).
fn drawing_json(svc: &Service, doc: &str) -> String {
    let d = &svc.docs[doc];
    let mut v: Vec<(u64, String)> = d.drawing.shapes.iter().map(|s| (s.id, serde_json::to_string(s).unwrap())).collect();
    v.sort();
    v.into_iter().map(|x| x.1).collect::<Vec<_>>().join("\n")
}

fn run_script(core: &mut Core, link: &Link, evs: &[InputEv], recs: &mut Vec<Rec>) -> bool {
    let mut held = false;
    for (i, ev) in evs.iter().enumerate() {
        let seq = i as u64 + 1;
        match ev {
            InputEv::Button { down, .. } | InputEv::Key { down, .. } => held = *down,
            _ => {}
        }
        let kind = classify(ev, held);
        let b0 = core.bytes_in;
        let t = Instant::now();
        let _ = link.to.send(ToApp::Input { seq, ev: *ev });
        let Some(app_us) = wait_done(core, link, seq, Duration::from_secs(5)) else { return false };
        let t_core = Instant::now();
        let _ = core.compose();
        let core_us = t_core.elapsed().as_secs_f64() * 1e6;
        recs.push(Rec { kind, total_us: t.elapsed().as_secs_f64() * 1e6, app_us, core_us, bytes: core.bytes_in - b0 });
    }
    true
}

fn report(md: &mut String, title: &str, recs: &[Rec]) {
    writeln!(md, "\n### {title}\n").ok();
    writeln!(md, "| Input | Count | From the core back to its drawing (median / p95 / max ms) | Drawdoo's part (median ms) | Core: shapes taken and drawn (median ms) | Bytes from Drawdoo (median) |").ok();
    writeln!(md, "|---|---|---|---|---|---|").ok();
    let mut kinds: Vec<Kind> = recs.iter().map(|r| r.kind).collect();
    kinds.sort();
    kinds.dedup();
    for k in kinds {
        let sel: Vec<&Rec> = recs.iter().filter(|r| r.kind == k).collect();
        let mut tot: Vec<f64> = sel.iter().map(|r| r.total_us / 1000.0).collect();
        let mut app: Vec<f64> = sel.iter().map(|r| r.app_us / 1000.0).collect();
        let mut co: Vec<f64> = sel.iter().map(|r| r.core_us / 1000.0).collect();
        let mut by: Vec<f64> = sel.iter().map(|r| r.bytes as f64).collect();
        let (t50, t95, tmax) = stats(&mut tot);
        writeln!(md, "| {:?} | {} | {:.2} / {:.2} / {:.2} | {:.3} | {:.3} | {:.0} |", k, sel.len(), t50, t95, tmax, stats(&mut app).0, stats(&mut co).0, stats(&mut by).0).ok();
    }
    let mut slow: Vec<&Rec> = recs.iter().filter(|r| r.total_us > 1000.0).collect();
    slow.sort_by(|a, b| b.total_us.partial_cmp(&a.total_us).unwrap());
    if !slow.is_empty() {
        let list: Vec<String> = slow.iter().take(6).map(|r| format!("{:?} {:.2} ms (Drawdoo {:.2}, core {:.2}, {} bytes)", r.kind, r.total_us / 1000.0, r.app_us / 1000.0, r.core_us / 1000.0, r.bytes)).collect();
        writeln!(md, "
Slowest: {}.", list.join("; ")).ok();
    }
}

fn render_frame(core: &mut Core, path: &Path) {
    let outs: Vec<draw_core::tess::Out> = core.svc.compose(&core.doc).into_iter().cloned().collect();
    let mut im = Image::checker(1280, 720, [0.11, 0.115, 0.13], [0.15, 0.155, 0.17], 10);
    let pics: Vec<TexImg> = Vec::new();
    for o in &outs {
        im.draw_out(o, &pics, 0.0, 0.0, 1.0);
    }
    for m in &core.overlay {
        if m.tex == Tex::None {
            im.draw(m, None, 0.0, 0.0, 1.0);
        }
    }
    im.text("THE CORE DRAWS THE DRAWDOO (DRAW-CORE) AND DRAWDOO'S MARKS (ITS OWN MESHES)", 10, 700, 1, [0.9, 0.9, 0.9]);
    im.save_png(path).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let exe = PathBuf::from(&a[1]);
    let canon = PathBuf::from(&a[2]);
    let res = PathBuf::from(&a[3]);
    std::fs::create_dir_all(&res).ok();
    let work = std::env::temp_dir().join("cd-core");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    let mut md = String::new();
    writeln!(md, "# The core with draw-core as a service, and a thin Drawdoo in another program\n").ok();
    writeln!(md, "Closed loop: the core sends one input, Drawdoo handles it and sends what changed (canonical shapes, its marks), then Done; the core takes the shapes and draws the drawing (cached meshes, changed ones made again). Release builds, this PC.").ok();

    // ------------------------------------------------------------------ A. speed on an empty drawing
    let evs = script();
    for (label, threaded) in [("files written on the core's loop", false), ("files written by a thread of their own", true)] {
        let (svc, _h) = if threaded {
            let (s, h) = Service::new(Options::default()).with_writer();
            (s, Some(h))
        } else {
            (Service::new(Options::default()), None)
        };
        let mut core = Core { svc, doc: "a".into(), app_id: 1, overlay: Vec::new(), bytes_in: 0, rejected: 0 };
        let _ = std::fs::remove_file(work.join("a.json"));
        core.svc.open("a", Some(work.join("a.json")));
        let link = spawn(&exe);
        hello(&link, &mut core, Drawing::default());
        let mut recs = Vec::new();
        let t = Instant::now();
        let ok = run_script(&mut core, &link, &evs, &mut recs);
        let wall = t.elapsed().as_secs_f64();
        report(&mut md, &format!("A. A new drawing ({label}): {} inputs (lines, rectangles, free-hand circles, arrows, point drags, wheel), {} in {:.2} s", evs.len(), if ok { "all handled" } else { "STOPPED" }, wall), &recs);
        let st = core.svc.stats;
        writeln!(md, "
Shapes in the drawing: {}; tessellated {} times, {} cache hits, {:.1} ms tessellating in all; rejected shapes: {}. Commits: {}, {:.2} ms of the core's loop each.", core.svc.docs["a"].drawing.shapes.len(), st.tessellated, st.cache_hits, st.tess_us / 1000.0, core.rejected, st.writes, st.write_us / 1000.0 / st.writes.max(1) as f64).ok();
        if !threaded {
            render_frame(&mut core, &res.join("core-frame.png"));
        }
        drop(link);
    }

    // ------------------------------------------------------------------ A2. the same on a big real drawdoo
    let mut biggest: Option<(usize, PathBuf)> = None;
    if let Ok(rd) = std::fs::read_dir(&canon) {
        for e in rd.flatten() {
            let p = e.path();
            if p.to_string_lossy().ends_with(".canon-ext.json") {
                let d = load_drawing(&p);
                if biggest.as_ref().is_none_or(|b| d.shapes.len() > b.0) {
                    biggest = Some((d.shapes.len(), p));
                }
            }
        }
    }
    if let Some((n, p)) = biggest {
        let start = load_drawing(&p);
        let mut core = Core { svc: Service::new(Options::default()), doc: "b".into(), app_id: 1, overlay: Vec::new(), bytes_in: 0, rejected: 0 };
        core.svc.open("b", None);
        // The core holds it under the app's ids (as if Drawdoo had put it).
        let mut local = start.clone();
        for s in &mut local.shapes {
            s.id &= 0x0000_FFFF_FFFF_FFFF;
        }
        core.svc.put(1, "b", local.shapes.clone(), &[], None, None);
        let link = spawn(&exe);
        let snap = core.svc.docs["b"].drawing.clone();
        hello(&link, &mut core, snap);
        let mut recs = Vec::new();
        let t = Instant::now();
        let ok = run_script(&mut core, &link, &evs, &mut recs);
        report(&mut md, &format!("A2. The same inputs over the user's largest drawdoo ({n} shapes at the start), {} in {:.2} s", if ok { "all handled" } else { "STOPPED" }, t.elapsed().as_secs_f64()), &recs);
        drop(link);
    }

    // ------------------------------------------------------------------ B. Drawdoo killed mid-gesture
    {
        let mut core = Core { svc: Service::new(Options::default()), doc: "k".into(), app_id: 1, overlay: Vec::new(), bytes_in: 0, rejected: 0 };
        core.svc.open("k", Some(work.join("k.json")));
        let mut link = spawn(&exe);
        hello(&link, &mut core, Drawing::default());
        // Two finished lines (their last Put carries a commit when the editor saved).
        let mut first: Vec<InputEv> = Vec::new();
        for i in 0..2 {
            let y = 100.0 + i as f64 * 80.0;
            first.push(InputEv::Move { x: 100.0, y });
            first.push(InputEv::Button { b: 0, down: true });
            for k in 1..=10 {
                first.push(InputEv::Move { x: 100.0 + 30.0 * k as f64, y: y + 4.0 * k as f64 });
            }
            first.push(InputEv::Button { b: 0, down: false });
            first.push(InputEv::Button { b: 0, down: true });
            first.push(InputEv::Button { b: 0, down: false });
        }
        let mut recs = Vec::new();
        run_script(&mut core, &link, &first, &mut recs);
        let before = drawing_json(&core.svc, "k");
        // A third line, half drawn: previews only.
        let mut seq = 10_000;
        for ev in [InputEv::Move { x: 100.0, y: 300.0 }, InputEv::Button { b: 0, down: true }, InputEv::Move { x: 200.0, y: 320.0 }, InputEv::Move { x: 300.0, y: 340.0 }] {
            seq += 1;
            let _ = link.to.send(ToApp::Input { seq, ev });
            wait_done(&mut core, &link, seq, Duration::from_secs(5));
        }
        let previews = core.svc.docs["k"].previews.len();
        let _ = core.compose();
        // Kill it.
        let t_kill = Instant::now();
        let _ = link.child.kill();
        let detect_ms;
        loop {
            match link.from.recv_timeout(Duration::from_secs(5)) {
                Ok(Some((m, n, _))) => {
                    core.apply(m, n);
                }
                _ => {
                    detect_ms = t_kill.elapsed().as_secs_f64() * 1000.0;
                    break;
                }
            }
        }
        let dropped = core.svc.drop_app(1);
        core.overlay.clear();
        let after = drawing_json(&core.svc, "k");
        let same = before == after;
        let (_, compose_us) = core.compose();
        let on_disk: Option<Drawing> = std::fs::read(work.join("k.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        // Restart and resync.
        let t_re = Instant::now();
        link = spawn(&exe);
        let snap = core.svc.docs["k"].drawing.clone();
        hello(&link, &mut core, snap);
        seq += 1;
        let _ = link.to.send(ToApp::Input { seq, ev: InputEv::Move { x: 500.0, y: 500.0 } });
        let back = wait_done(&mut core, &link, seq, Duration::from_secs(10)).is_some();
        let restart_ms = t_re.elapsed().as_secs_f64() * 1000.0;
        // A new line after the restart: does Drawdoo know the two old ones (it extends from its own copy)?
        let mut more = Vec::new();
        more.push(InputEv::Move { x: 600.0, y: 100.0 });
        more.push(InputEv::Button { b: 0, down: true });
        for k in 1..=8 {
            more.push(InputEv::Move { x: 600.0 + 20.0 * k as f64, y: 100.0 });
        }
        more.push(InputEv::Button { b: 0, down: false });
        more.push(InputEv::Button { b: 0, down: true });
        more.push(InputEv::Button { b: 0, down: false });
        let base = seq;
        let mut ok = true;
        for (i, ev) in more.iter().enumerate() {
            let s = base + 1 + i as u64;
            let _ = link.to.send(ToApp::Input { seq: s, ev: *ev });
            ok &= wait_done(&mut core, &link, s, Duration::from_secs(5)).is_some();
        }
        let shapes_after = core.svc.docs["k"].drawing.shapes.len();
        writeln!(md, "\n### B. Drawdoo killed mid-gesture\n").ok();
        writeln!(md, "- Before the kill: 2 finished lines in the drawing, a third being drawn ({previews} preview shape(s)).").ok();
        writeln!(md, "- The core noticed the end of Drawdoo's output {detect_ms:.1} ms after the kill; it dropped {dropped} preview(s) and Drawdoo's marks; the drawing is {} the one before the gesture; drawn again in {:.2} ms.", if same { "exactly" } else { "NOT" }, compose_us / 1000.0).ok();
        writeln!(md, "- On disk (written at each commit): {} shapes.", on_disk.map(|d| d.shapes.len()).unwrap_or(0)).ok();
        writeln!(md, "- Restarted, snapshot sent, first input handled: {} in {:.0} ms (start of the program included). A new line after it: {}; shapes now {shapes_after}.", if back { "yes" } else { "NO" }, restart_ms, if ok { "drawn" } else { "FAILED" }).ok();
        drop(link);
    }

    // ------------------------------------------------------------------ C. Drawdoo frozen
    {
        let mut core = Core { svc: Service::new(Options::default()), doc: "f".into(), app_id: 1, overlay: Vec::new(), bytes_in: 0, rejected: 0 };
        core.svc.open("f", None);
        let link = spawn(&exe);
        hello(&link, &mut core, Drawing::default());
        let mut recs = Vec::new();
        let evs: Vec<InputEv> = vec![InputEv::Move { x: 100.0, y: 100.0 }, InputEv::Button { b: 0, down: true }, InputEv::Move { x: 200.0, y: 140.0 }];
        run_script(&mut core, &link, &evs, &mut recs);
        // Freeze it (3 s) mid-gesture, and keep making frames at 60 a second meanwhile.
        let freeze_seq = 500;
        let _ = link.to.send(ToApp::Input { seq: freeze_seq, ev: InputEv::Char('\u{F8FF}') });
        let t0 = Instant::now();
        let mut frames: Vec<f64> = Vec::new();
        let mut declared_ms = -1.0;
        let mut unresponsive = false;
        let mut held_back = 0;
        let mut back_ms = -1.0;
        while t0.elapsed() < Duration::from_millis(4000) {
            let f0 = Instant::now();
            // Take what arrived, never waiting.
            while let Ok(Some((m, n, _))) = link.from.try_recv() {
                if let Some((s, _)) = core.apply(m, n)
                    && s == freeze_seq
                    && back_ms < 0.0
                {
                    back_ms = t0.elapsed().as_secs_f64() * 1000.0;
                }
            }
            if !unresponsive && back_ms < 0.0 && t0.elapsed() > Duration::from_millis(250) {
                // The watchdog: Drawdoo gives up the input; its preview and marks go.
                unresponsive = true;
                declared_ms = t0.elapsed().as_secs_f64() * 1000.0;
                core.svc.drop_app(1);
                core.overlay.clear();
            }
            if unresponsive && back_ms < 0.0 {
                // A mouse move that would have gone to Drawdoo goes to the system instead.
                held_back += 1;
            }
            let _ = core.compose();
            frames.push(f0.elapsed().as_secs_f64() * 1000.0);
            std::thread::sleep(Duration::from_millis(16));
        }
        // It answered again: resync.
        let snap = core.svc.docs["f"].drawing.clone();
        let _ = link.to.send(ToApp::Snapshot { doc: "f".into(), drawing: snap, seq: 1 });
        let ok = {
            let _ = link.to.send(ToApp::Input { seq: 600, ev: InputEv::Move { x: 300.0, y: 300.0 } });
            wait_done(&mut core, &link, 600, Duration::from_secs(5)).is_some()
        };
        let (f50, f95, fmax) = stats(&mut frames);
        writeln!(md, "\n### C. Drawdoo frozen for 3 s mid-gesture\n").ok();
        writeln!(md, "- The core kept drawing: {} frames, each {:.3} ms median, {:.3} ms p95, {:.3} ms at most (it never waits for an app).", frames.len(), f50, f95, fmax).ok();
        writeln!(md, "- The watchdog took the input back from Drawdoo after {declared_ms:.0} ms without an answer; {held_back} frames' worth of input went to the system meanwhile; Drawdoo's preview and marks were dropped.").ok();
        writeln!(md, "- Drawdoo answered again after {back_ms:.0} ms; resynced by a snapshot; next input handled: {}.", if ok { "yes" } else { "NO" }).ok();
        drop(link);
    }

    // ------------------------------------------------------------------ D. two apps writing one drawing
    {
        let mut core = Core { svc: Service::new(Options::default()), doc: "t".into(), app_id: 1, overlay: Vec::new(), bytes_in: 0, rejected: 0 };
        core.svc.open("t", None);
        let link = spawn(&exe);
        hello(&link, &mut core, Drawing::default());
        // Drawdoo draws three lines (its ids 1, 2, 3); a second app (an Ideator stand-in) puts shapes with the same
        // local ids 1, 2, 3.
        let mut evs = Vec::new();
        for i in 0..3 {
            let y = 100.0 + i as f64 * 50.0;
            evs.push(InputEv::Move { x: 100.0, y });
            evs.push(InputEv::Button { b: 0, down: true });
            evs.push(InputEv::Move { x: 300.0, y: y + 10.0 });
            evs.push(InputEv::Button { b: 0, down: false });
            evs.push(InputEv::Button { b: 0, down: true });
            evs.push(InputEv::Button { b: 0, down: false });
        }
        let mut recs = Vec::new();
        run_script(&mut core, &link, &evs, &mut recs);
        let other: Vec<Shape> = (1..=3)
            .map(|i| {
                let mut l = draw_core::shape::Look::default();
                l.stroke = draw_core::shape::Rgbai::rgba(1.0, 0.5, 0.0, 1.0);
                core_drawing::shapes::smooth(i, &[[500.0, 100.0 * i as f64], [700.0, 100.0 * i as f64 + 30.0]], false, 3.0, l)
            })
            .collect();
        let ap = core.svc.put(2, "t", other, &[], None, Some("ideator added three lines"));
        let _ = link.to.send(ToApp::Changed { doc: "t".into(), shapes: ap.changed.clone(), removed: vec![], seq: 1 });
        let ids: Vec<u64> = core.svc.docs["t"].drawing.shapes.iter().map(|s| s.id).collect();
        let mut uniq = ids.clone();
        uniq.sort();
        uniq.dedup();
        writeln!(md, "\n### D. Two apps writing one drawing\n").ok();
        writeln!(md, "- Drawdoo drew 3 lines (its own ids), a second app put 3 shapes with the same local ids: {} shapes, {} distinct ids (each app's number in the top 16 bits of the id).", ids.len(), uniq.len()).ok();
        drop(link);
    }

    std::fs::write(res.join("core-service.md"), &md).unwrap();
    print!("{md}");
}
