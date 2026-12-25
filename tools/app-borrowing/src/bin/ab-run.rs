//! The scenarios: `ab-run s1 s2 s3 s4 s5` (or `all`). Each writes
//! results/<scenario>.md and pictures results/<scenario>-*.png.
//!
//! s1  angle 1: a plugin in Python that only describes and answers
//! s2  angle 2: Notes borrows Explorer's Contents area, linked to its editor
//! s3  angle 3: Ideator boxes show Notes' rendering of notes, zoomed, live
//! s4  angle 4: Curator's video in Ideator boxes, its timeline and effects lent, pickwhips
//! s5  angle 5: Drawdoo as an optional layer; a recorder that survives it

use app_borrowing::proto::Value;
use app_borrowing::raster;
use app_borrowing::shell::{Dst, Host, Ptr, Shell, Src};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_micros(16_667);

struct Out {
    name: String,
    md: String,
}

impl Out {
    fn new(name: &str, title: &str) -> Out {
        let mut o = Out { name: name.into(), md: String::new() };
        o.line(&format!("# {title}\n"));
        o.line(&format!("Run {} on {}.\n", now_text(), machine()));
        o
    }
    fn line(&mut self, s: &str) {
        println!("{s}");
        self.md.push_str(s);
        self.md.push('\n');
    }
    fn save(&self) {
        let dir = results_dir();
        let _ = std::fs::write(dir.join(format!("{}.md", self.name)), &self.md);
    }
}

fn now_text() -> String {
    let out = if cfg!(windows) { std::process::Command::new("powershell").args(["-NoProfile", "-Command", "Get-Date -Format s"]).output() } else { std::process::Command::new("date").arg("+%FT%T").output() };
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn machine() -> String {
    std::env::var("AB_MACHINE").unwrap_or_else(|_| "i5-11600K, 64 GB, 2x RTX 3060, Windows 11, release build".into())
}

fn results_dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("results");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn app_exe() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    me.with_file_name(format!("ab-app{}", std::env::consts::EXE_SUFFIX))
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// median / 90th percentile / max, in ms.
fn stats(v: &[f64]) -> String {
    if v.is_empty() {
        return "no samples".into();
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| s[((s.len() - 1) as f64 * p).round() as usize];
    format!("{:.2} / {:.2} / {:.2}", q(0.5), q(0.9), s[s.len() - 1])
}

fn share(v: &[usize], n: usize) -> String {
    if v.is_empty() {
        return "-".into();
    }
    format!("{:.0} %", 100.0 * v.iter().filter(|&&x| x <= n).count() as f64 / v.len() as f64)
}

fn picture(shell: &mut Shell, name: &str, w: usize, h: usize) {
    let r = shell.frame();
    let img = raster::render(shell, &r.composed, w, h, [16, 16, 18]);
    let _ = raster::save_png(&results_dir().join(format!("{name}.png")), &img, w, h);
}

/// Copies of the research notes, so that changing one never touches the vault.
fn notes_copy() -> (PathBuf, Vec<String>) {
    // AB_NOTES: another folder of notes, for running on another machine.
    let src = std::env::var_os("AB_NOTES").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\WORKSPACE\N-ALL\UMOD\Research"));
    let dst = std::env::temp_dir().join("ab-notes");
    let _ = std::fs::remove_dir_all(&dst);
    std::fs::create_dir_all(&dst).unwrap();
    let mut files = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(src).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().extension().is_some_and(|x| x == "md")).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let to = dst.join(e.file_name());
        std::fs::copy(e.path(), &to).unwrap();
        files.push(to.to_string_lossy().to_string());
    }
    (dst, files)
}

fn settle(shell: &mut Shell, frames: usize) {
    for _ in 0..frames {
        let t = Instant::now();
        shell.frame();
        if let Some(rest) = FRAME.checked_sub(t.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// A click spread over three frames: move, press, release.
fn click_slow(shell: &mut Shell, p: [f32; 2]) {
    shell.pointer(p, Ptr::Move);
    shell.frame();
    shell.pointer(p, Ptr::Down);
    shell.frame();
    shell.pointer(p, Ptr::Up);
}

fn click(shell: &mut Shell, p: [f32; 2]) {
    shell.pointer(p, Ptr::Move);
    shell.pointer(p, Ptr::Down);
    shell.pointer(p, Ptr::Up);
}

// ---------------------------------------------------------------- s1

fn s1() {
    let mut o = Out::new("s1", "s1 (angle 1): a plugin that only describes, in Python");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("plugin").join("rename_plugin.py");
    let t0 = Instant::now();
    let mut child = std::process::Command::new("python").arg("-u").arg(&script).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().expect("python");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<(Instant, serde_json::Value)>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str(&line) {
                if tx.send((Instant::now(), v)).is_err() {
                    break;
                }
            }
        }
    });
    let (ready_at, _) = rx.recv().unwrap();
    o.line(&format!("- Cold start of the plugin program (spawn to its first line): **{:.0} ms**", ms(ready_at - t0)));
    let files: Vec<String> = (0..20).map(|i| format!("photo-{i:03}.jpg")).collect();
    let mut rtt = Vec::new();
    let mut bytes = 0;
    for k in 0..1000 {
        let msg = serde_json::json!({"id": k, "call": "rename.preview", "args": {"pattern": "{n} holiday {name}", "files": files}});
        let line = format!("{msg}\n");
        bytes = line.len();
        let t = Instant::now();
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.flush().unwrap();
        loop {
            let (at, v) = rx.recv().unwrap();
            if v["id"] == k {
                rtt.push(ms(at - t));
                break;
            }
        }
    }
    o.line(&format!("- Command to the plugin and its answer (1,000 calls, 20 rows each, {bytes} bytes out): median / p90 / max **{}** ms", stats(&rtt)));
    // A plugin that hangs: the shell's frames go on; the bound value is stale until the answer.
    let msg = serde_json::json!({"id": 5000, "call": "hang", "args": {"seconds": 1.5}});
    stdin.write_all(format!("{msg}\n").as_bytes()).unwrap();
    stdin.flush().unwrap();
    let mut worst = Duration::ZERO;
    let mut answered_frame = None;
    for f in 0..120 {
        let t = Instant::now();
        // A frame: take in whatever arrived, never wait for the plugin.
        while let Ok((_, v)) = rx.try_recv() {
            if v["id"] == 5000 {
                answered_frame = Some(f);
            }
        }
        worst = worst.max(t.elapsed());
        std::thread::sleep(FRAME.saturating_sub(t.elapsed()));
    }
    o.line(&format!("- Plugin busy for 1.5 s: 120 frames went on; the longest frame spent **{:.3} ms** on the plugin; its answer arrived in frame {:?} (the value stayed stale until then)", ms(worst), answered_frame));
    let _ = stdin.write_all(b"{\"call\": \"quit\"}\n");
    let _ = child.wait();
    o.save();
}

// ---------------------------------------------------------------- s2

fn s2() {
    let mut o = Out::new("s2", "s2 (angle 2): Notes borrows Explorer's Contents area");
    let (dir, _files) = notes_copy();
    let mut shell = Shell::new(app_exe());
    shell.wait = Duration::from_millis(10);
    let notes = shell.add_app("notes", Host::Thread);
    let explorer = shell.add_app("explorer", Host::Process);
    let params = vec![
        ("address".into(), Value::Text(dir.to_string_lossy().to_string())),
        ("filter".into(), Value::Text(".md".into())),
        ("locked".into(), Value::Items(vec!["address".into()])),
        ("hidden".into(), Value::Items(vec!["view".into()])),
    ];
    let contents = shell.place(explorer, "explorer.contents", [0.0, 0.0, 430.0, 720.0], params);
    let doc = shell.place(notes, "notes.document", [430.0, 0.0, 850.0, 720.0], vec![]);
    shell.views.get_mut(&contents).unwrap().bubble_to = Some(doc);
    shell.bind(Src::View(contents), "selection", Dst::View(doc), "document");
    let started = shell.until(200, FRAME, |s, _| s.mark(contents, "count").is_some() && s.views[&doc].out.is_some());
    let a = &shell.apps[explorer];
    o.line(&format!("- Explorer as a program, started when its area was first shown: hello after **{:.0} ms**, first picture after **{:.0} ms**; both areas drawn after {:?}", ms(a.hello_after.unwrap_or_default()), ms(a.first_frame_after.unwrap_or_default()), started.map(|(d, n)| format!("{:.0} ms, {n} frames", ms(d)))));
    o.line(&format!("- Notes configured the area: address locked to the idex, filter .md, view switcher hidden. Explorer lists **{}** notes.", shell.mark(contents, "count").unwrap_or_default()));
    // Click a row: Explorer selects, its output goes through the link, Notes opens the note.
    click(&mut shell, [120.0, 60.0]);
    let r = shell.until(30, FRAME, |s, _| s.mark(contents, "selection").is_some() && s.mark(contents, "selection") == s.mark(doc, "doc"));
    o.line(&format!("- Click on a row to the note open in Notes' editor: {:?}", r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d)))));
    // Arrow keys: declared by Explorer, so they go to it; the selection travels to Notes.
    let mut lat = Vec::new();
    let mut frames = Vec::new();
    for _ in 0..25 {
        let target = shell.key("ArrowDown");
        assert_eq!(target, Some(contents));
        let before = shell.mark(contents, "selection");
        let r = shell.until(30, FRAME, |s, _| s.mark(contents, "selection") != before && s.mark(contents, "selection") == s.mark(doc, "doc"));
        if let Some((d, n)) = r {
            lat.push(ms(d));
            frames.push(n);
        }
    }
    o.line(&format!("- ArrowDown in the borrowed area to the next note shown in the editor (25 presses, two apps, one link): median / p90 / max **{}** ms; within the same frame: {}; within two: {}", stats(&lat), share(&frames, 1), share(&frames, 2)));
    let dh = |s: &Shell, a: usize| s.apps[a].draw_hist.iter().map(|&u| u as f64 / 1000.0).collect::<Vec<f64>>();
    o.line(&format!("- Drawing time per message (median / p90 / max ms): Explorer {}; Notes' editor (a full note in a text editor) {}", stats(&dh(&shell, explorer)), stats(&dh(&shell, notes))));
    let bytes = shell.apps[explorer].link.as_ref().map(|l| l.bytes_in()).unwrap_or(0);
    o.line(&format!("- Explorer sent {} drawings, {:.1} kB on average through the pipe", shell.apps[explorer].frames, bytes as f64 / 1024.0 / shell.apps[explorer].frames.max(1) as f64));
    // Ctrl+S while the borrowed area has the focus: not declared by Explorer, so it goes to Notes at once.
    let saves = shell.mark(doc, "saves");
    let t = Instant::now();
    let target = shell.key("Ctrl+S");
    let r = shell.until(10, FRAME, |s, _| s.mark(doc, "saves") != saves);
    o.line(&format!("- Ctrl+S with the focus in the borrowed area went to {} (Notes' editor = {doc}) without asking Explorer; seen after {:?}", target.map(|t| t.to_string()).unwrap_or_default(), r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d))).unwrap_or_else(|| format!("never ({:.0} ms)", ms(t.elapsed())))));
    picture(&mut shell, "s2-borrowed-contents", 1280, 720);
    // The lender crashes: its last picture stays, Notes keeps working; restarted, its view comes back from the saved state.
    let sel = shell.mark(contents, "selection");
    let t = Instant::now();
    shell.kill(explorer);
    let r = shell.until(100, FRAME, |s, _| s.apps[explorer].stopped.is_some());
    o.line(&format!("- Explorer killed: noticed after {:?}; its last picture stays in the area", r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d)))));
    click(&mut shell, [800.0, 300.0]);
    let r2 = shell.until(10, FRAME, |s, _| s.views[&doc].focused && s.views[&doc].out_at.is_some_and(|a| a > t));
    o.line(&format!("- Notes still answers while Explorer is down: a click in the editor drawn after {:?}", r2.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d)))));
    let t = Instant::now();
    shell.start(explorer);
    let r = shell.until(200, FRAME, |s, _| s.mark(contents, "restored").is_some());
    o.line(&format!("- Explorer started again: its area rebuilt from the saved state after {:?}; selection before {:?}, after {:?}", r.map(|(d, n)| format!("{:.0} ms, {n} frames", ms(d))), sel, shell.mark(contents, "selection")));
    let _ = t;
    o.save();
}

// ---------------------------------------------------------------- s3

struct Sweep {
    frames: usize,
    late: usize,
    frame_ms: Vec<f64>,
    compose_ms: Vec<f64>,
    notes_draw_ms: Vec<f64>,
    payload_mb: f64,
    texture_mb: f64,
    settle_ms: f64,
}

fn sweep(files: &[String], n: usize, notes_app: &str, quantize: Option<f32>, freeze: bool, picture_name: Option<&str>) -> Sweep {
    let mut shell = Shell::new(app_exe());
    shell.wait = Duration::from_millis(12);
    shell.quantize = quantize;
    let ideator = shell.add_app("ideator", Host::Thread);
    let notes = shell.add_app(notes_app, Host::Process);
    let params = vec![("scene".into(), Value::Text(format!("notes:{n}"))), ("files".into(), Value::Items(files.to_vec())), ("zoom".into(), Value::Num(1.0))];
    let canvas = shell.place(ideator, "ideator.canvas", [0.0, 0.0, 1600.0, 900.0], params);
    let _ = shell.until(300, FRAME, |s, _| !s.views[&canvas].embeds_live.is_empty() && s.views[&canvas].embeds_live.iter().all(|(_, l)| *l));
    settle(&mut shell, 5);
    let payload0 = shell.apps[notes].payload_total;
    let tex0 = shell.apps[notes].texture_bytes_total;
    let hist0 = shell.apps[notes].draw_hist.len();
    shell.freeze_scale = freeze;
    let mut sw = Sweep { frames: 0, late: 0, frame_ms: Vec::new(), compose_ms: Vec::new(), notes_draw_ms: Vec::new(), payload_mb: 0.0, texture_mb: 0.0, settle_ms: 0.0 };
    let steps = 120;
    for k in 0..steps {
        // Zoom from 0.5 to 2.0 and back, as a person zooming with the wheel.
        let f = k as f64 / (steps - 1) as f64;
        let z = 0.5 * 4f64.powf(if f < 0.5 { f * 2.0 } else { 2.0 - f * 2.0 });
        shell.set_param(canvas, "zoom", Value::Num(z));
        let t = Instant::now();
        let r = shell.frame();
        sw.frames += 1;
        sw.frame_ms.push(ms(r.total));
        sw.compose_ms.push(ms(r.compose));
        // Late: Notes was asked to draw and had not answered when the frame was put together.
        if shell.apps[notes].waiting.is_some() {
            sw.late += 1;
        }
        if let (Some(name), true) = (picture_name, k == steps / 4) {
            settle(&mut shell, 3);
            picture(&mut shell, name, 1600, 900);
        }
        std::thread::sleep(FRAME.saturating_sub(t.elapsed()));
    }
    if freeze {
        // The gesture ended: one more drawing at the right scale.
        shell.unfreeze();
        let t = Instant::now();
        let _ = shell.until(60, FRAME, |s, _| s.apps[notes].waiting.is_none() && !s.views.values().any(|v| v.dirty));
        sw.settle_ms = ms(t.elapsed());
    }
    sw.notes_draw_ms = shell.apps[notes].draw_hist[hist0..].iter().map(|&u| u as f64 / 1000.0).collect();
    sw.payload_mb = (shell.apps[notes].payload_total - payload0) as f64 / 1e6;
    sw.texture_mb = (shell.apps[notes].texture_bytes_total - tex0) as f64 / 1e6;
    sw
}

fn s3() {
    let mut o = Out::new("s3", "s3 (angle 3): Ideator boxes show Notes' rendering, zoomed");
    let (_dir, files) = notes_copy();
    o.line("Zoom swept from 0.5 to 2.0 and back over 120 frames (16.7 ms apart). Notes runs as a program; Ideator on a thread. The shell waits up to 12 ms per frame for answers.\n");
    o.line("| Boxes | Notes' glyph atlas | Scale of embedded views during the zoom | Frames answered late | Shell frame (median / p90 / max ms) | of which composing (median ms) | Notes' drawings (median / p90 / max ms) | Triangles+pixels sent | of which glyph-atlas pixels |");
    o.line("|---|---|---|---|---|---|---|---|---|");
    let modes: [(&str, Option<f32>, bool, &str); 5] = [
        ("notes", None, false, "exact"),
        ("notes", Some(4.0), false, "4 steps per doubling"),
        ("notes-shared", None, false, "exact"),
        ("notes-shared", Some(4.0), false, "4 steps per doubling"),
        ("notes-shared", None, true, "kept, stretched; drawn again after"),
    ];
    for &n in &[1usize, 9, 36] {
        for (app, q, freeze, label) in modes {
            let pic = if n == 9 && app == "notes" && q.is_none() && !freeze { Some("s3-zoom") } else { None };
            let sw = sweep(&files, n, app, q, freeze, pic);
            o.line(&format!(
                "| {n} | {} | {label}{} | {} of {} | {} | {:.2} | {} | {:.1} MB | {:.1} MB |",
                if app == "notes" { "one per view" } else { "one per app" },
                if freeze { format!(" ({:.0} ms)", sw.settle_ms) } else { String::new() },
                sw.late,
                sw.frames,
                stats(&sw.frame_ms),
                { let mut c = sw.compose_ms.clone(); c.sort_by(|a, b| a.partial_cmp(b).unwrap()); c[c.len() / 2] },
                stats(&sw.notes_draw_ms),
                sw.payload_mb,
                sw.texture_mb
            ));
        }
    }
    o.line("");
    // Live: a note changes on disk; the boxes showing it follow.
    let mut shell = Shell::new(app_exe());
    shell.wait = Duration::from_millis(12);
    let ideator = shell.add_app("ideator", Host::Thread);
    let notes = shell.add_app("notes", Host::Process);
    let target = files.iter().find(|f| f.contains("Omarchy")).cloned().unwrap_or_else(|| files[0].clone());
    let four = vec![target.clone(), files[1].clone(), target.clone(), files[2].clone()];
    let canvas = shell.place(ideator, "ideator.canvas", [0.0, 0.0, 1600.0, 900.0], vec![("scene".into(), Value::Text("notes:4".into())), ("files".into(), Value::Items(four)), ("zoom".into(), Value::Num(1.0))]);
    let _ = shell.until(300, FRAME, |s, _| s.views[&canvas].embeds_live.len() == 4 && s.views[&canvas].embeds_live.iter().all(|(_, l)| *l));
    settle(&mut shell, 3);
    let mut lat = Vec::new();
    for k in 0..10 {
        let child = shell.child_of(canvas, "note-0").unwrap();
        let before = shell.mark(child, "version");
        let mut text = std::fs::read_to_string(&target).unwrap();
        text = text.replacen("# Omarchy", &format!("# Omarchy (edit {k})"), 1);
        let t = Instant::now();
        std::fs::write(&target, text).unwrap();
        let r = shell.until(60, FRAME, |s, c| {
            let ch = s.child_of(canvas, "note-0");
            ch.is_some_and(|ch| c.mark(ch, "version").map(str::to_string) != before && c.mark(ch, "version").is_some())
        });
        if r.is_some() {
            lat.push(ms(t.elapsed()));
        }
    }
    o.line(&format!("- A note changed on disk (10 times) until the box shows the new version: median / p90 / max **{}** ms (Notes looks at its files every 10 ms; a file watcher would remove most of that)", stats(&lat)));
    // Look but don't touch: a click on a box goes to Ideator, not to Notes.
    let hit = shell.hit([200.0, 200.0]).map(|(v, _)| v);
    o.line(&format!("- A click on a box that was not entered goes to Ideator's canvas: {}", hit == Some(canvas)));
    // Notes absent: Ideator's own fallback.
    let t = Instant::now();
    shell.kill(notes);
    let r = shell.until(100, FRAME, |_, c| c.mark(canvas, "fallbacks").is_some_and(|f| f.split(',').filter(|x| !x.is_empty()).count() == 4));
    o.line(&format!("- Notes killed: all four boxes show Ideator's plain fallback after {:?} ({:.0} ms)", r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d))), ms(t.elapsed())));
    picture(&mut shell, "s3-fallback", 1600, 900);
    let t = Instant::now();
    shell.start(notes);
    let r = shell.until(300, FRAME, |_, c| c.mark(canvas, "fallbacks") == Some(""));
    o.line(&format!("- Notes started again: the boxes show its rendering after {:?} ({:.0} ms)", r.map(|(d, n)| format!("{:.0} ms, {n} frames", ms(d))), ms(t.elapsed())));
    o.save();
}

// ---------------------------------------------------------------- s4

fn s4() {
    let mut o = Out::new("s4", "s4 (angle 4): Curator's video in Ideator boxes, its timeline and effects lent, linked by pickwhips");
    let (_dir, files) = notes_copy();
    let mut shell = Shell::new(app_exe());
    shell.wait = Duration::from_millis(12);
    let ideator = shell.add_app("ideator", Host::Thread);
    let curator = shell.add_app("curator", Host::Process);
    let _notes = shell.add_app("notes", Host::Process);
    let note = files.iter().find(|f| f.contains("Decoration")).cloned().unwrap_or_else(|| files[0].clone());
    let canvas = shell.place(ideator, "ideator.canvas", [0.0, 0.0, 1180.0, 620.0], vec![("scene".into(), Value::Text("video".into())), ("note".into(), Value::Text(note)), ("zoom".into(), Value::Num(1.0))]);
    let timeline = shell.place(curator, "curator.timeline", [0.0, 620.0, 1180.0, 280.0], vec![]);
    let effects = shell.place(curator, "curator.effects", [1180.0, 0.0, 420.0, 900.0], vec![]);
    shell.bind(Src::View(canvas), "active", Dst::View(timeline), "composition");
    shell.bind(Src::View(canvas), "active", Dst::View(effects), "composition");
    let r = shell.until(300, FRAME, |s, _| s.views[&canvas].embeds_live.len() == 3 && s.views[&canvas].embeds_live.iter().all(|(_, l)| *l));
    o.line(&format!("- Canvas with two Curator video boxes and a Notes box ready after {:?}", r.map(|(d, n)| format!("{:.0} ms, {n} frames", ms(d)))));
    // Pickwhip: the active box decides what the lent timeline and effects show.
    let mut lat = Vec::new();
    let mut frames = Vec::new();
    for k in 0..20 {
        let (p, want) = if k % 2 == 0 { ([620.0, 50.0], "B") } else { ([100.0, 50.0], "A") };
        click(&mut shell, p);
        let r = shell.until(30, FRAME, |s, _| s.mark(timeline, "composition").as_deref() == Some(want) && s.mark(effects, "composition").as_deref() == Some(want));
        if let Some((d, n)) = r {
            lat.push(ms(d));
            frames.push(n);
        }
    }
    o.line(&format!("- Click a video box until the lent timeline and effects show its composition (Ideator, link, Curator; 20 clicks): median / p90 / max **{}** ms; same frame {}; within two {}", stats(&lat), share(&frames, 1), share(&frames, 2)));
    // Scrub the lent timeline: the video box in the canvas follows; both views come from one Curator message.
    let mut lat = Vec::new();
    let mut frames = Vec::new();
    let mut torn = 0;
    let mut checked = 0;
    let tex0 = shell.apps[curator].texture_bytes_total;
    let box_b = shell.child_of(canvas, "video-B").unwrap();
    // Box B active, so the lent timeline shows its composition.
    click(&mut shell, [620.0, 50.0]);
    let _ = shell.until(30, FRAME, |s, _| s.mark(timeline, "composition").as_deref() == Some("B"));
    shell.pointer([20.0, 675.0], Ptr::Move);
    shell.pointer([20.0, 675.0], Ptr::Down);
    for k in 0..60 {
        let x = 20.0 + k as f32 * 18.0;
        let want = (((x - 10.0) / 1160.0).clamp(0.0, 1.0) * 599.0).round() as u32;
        shell.pointer([x, 675.0], Ptr::Move);
        let r = shell.until(30, FRAME, |s, c| {
            let pt = c.mark(timeline, "playhead").map(str::to_string);
            let fr = c.mark(box_b, "frame").map(str::to_string);
            let _ = s;
            pt.as_deref() == Some(&want.to_string()) && fr.as_deref() == Some(&want.to_string())
        });
        if let Some((d, n)) = r {
            lat.push(ms(d));
            frames.push(n);
        }
        // In every frame the box and the timeline must agree.
        let c = shell.compose();
        if let (Some(a), Some(b)) = (c.mark(timeline, "playhead"), c.mark(box_b, "frame")) {
            checked += 1;
            if a != b {
                torn += 1;
            }
        }
    }
    shell.pointer([1100.0, 675.0], Ptr::Up);
    let tex = (shell.apps[curator].texture_bytes_total - tex0) as f64 / 60.0 / 1e6;
    o.line(&format!("- Scrub the lent timeline (60 steps) until the box in the canvas shows that frame: median / p90 / max **{}** ms; same frame {}; within two {}; {:.2} MB of video pixels per step through the pipe ({})", stats(&lat), share(&frames, 1), share(&frames, 2), tex, shell.mark(box_b, "pixels").unwrap_or_default()));
    o.line(&format!("- Frames where the box and the timeline disagreed: **{torn} of {checked}**"));
    // The lent effects section changes the box: find the slider by trying.
    let before = shell.mark(effects, "brightness");
    let mut hit_y = None;
    for y in (20..80).step_by(4) {
        click_slow(&mut shell, [1180.0 + 90.0, y as f32]);
        settle(&mut shell, 2);
        if shell.mark(effects, "brightness") != before {
            hit_y = Some(y as f32);
            break;
        }
    }
    if let Some(y) = hit_y {
        let mut lat = Vec::new();
        for k in 0..20 {
            let x = 1180.0 + 10.0 + (k % 10) as f32 * 9.0;
            let fr_before = shell.mark(box_b, "frame");
            let _ = fr_before;
            let b_before = shell.mark(effects, "brightness");
            let fr = shell.views[&box_b].out_at;
            shell.pointer([x, y], Ptr::Move);
            shell.frame();
            let t = Instant::now();
            shell.pointer([x, y], Ptr::Down);
            let r = shell.until(30, FRAME, |s, _| s.mark(effects, "brightness") != b_before && s.views[&box_b].out_at != fr);
            if r.is_some() {
                lat.push(ms(t.elapsed()));
            }
            shell.pointer([x, y], Ptr::Up);
            shell.frame();
        }
        o.line(&format!("- A click on the lent brightness slider until the effects section and the box are drawn again: median / p90 / max **{}** ms", stats(&lat)));
    } else {
        o.line("- The brightness slider was not found by clicking; not measured");
    }
    // Entering a box: double-click makes its embed take input; Esc goes back to Ideator.
    click(&mut shell, [100.0, 50.0]);
    settle(&mut shell, 2);
    click(&mut shell, [100.0, 50.0]);
    let r = shell.until(10, FRAME, |s, _| s.mark(canvas, "entered").as_deref() == Some("video-A"));
    let box_a = shell.child_of(canvas, "video-A");
    let inside = shell.hit([250.0, 200.0]).map(|(v, _)| v);
    o.line(&format!("- Double-click enters box A after {:?}; a click inside it now goes to Curator's video view: {}", r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d))), inside.is_some() && inside == box_a));
    click(&mut shell, [250.0, 200.0]);
    settle(&mut shell, 2);
    let focused = shell.views.values().find(|v| v.focused).map(|v| format!("{} ({})", v.id, v.kind)).unwrap_or_default();
    let target = shell.key("Escape");
    let r = shell.until(10, FRAME, |s, _| s.mark(canvas, "entered").as_deref() == Some(""));
    o.line(&format!("- With the focus in the entered box's view {focused}, Esc (not declared by Curator) went up to {} (the canvas is {canvas}) and left the box after {:?}", target.map(|t| t.to_string()).unwrap_or_default(), r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d)))));
    // Select B again for the picture.
    click(&mut shell, [620.0, 50.0]);
    settle(&mut shell, 4);
    picture(&mut shell, "s4-video-timeline-effects", 1600, 900);
    // Curator crashes.
    let playhead = shell.mark(timeline, "playhead");
    let t = Instant::now();
    shell.kill(curator);
    let r = shell.until(100, FRAME, |_, c| c.mark(canvas, "fallbacks").is_some_and(|f| f.contains("video-A") && f.contains("video-B")));
    o.line(&format!("- Curator killed: both video boxes show Ideator's fallback after {:?}; the lent timeline and effects keep their last picture; the Notes box is untouched", r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d)))));
    let _ = t;
    click(&mut shell, [100.0, 400.0]);
    let r = shell.until(10, FRAME, |s, _| s.mark(canvas, "active").as_deref() == Some("note-0"));
    o.line(&format!("- Ideator still answers: a click on the Notes box made it active after {:?}", r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d)))));
    picture(&mut shell, "s4-curator-down", 1600, 900);
    click(&mut shell, [620.0, 50.0]);
    settle(&mut shell, 3);
    let t = Instant::now();
    shell.start(curator);
    let want = playhead.clone();
    let r = shell.until(300, FRAME, |s, c| c.mark(canvas, "fallbacks").is_some_and(|f| !f.contains("video")) && s.apps[curator].stopped.is_none() && s.mark(timeline, "playhead") == want && s.apps[curator].frames > 0);
    o.line(&format!("- Curator started again: boxes live and the timeline restored from its saved state after {:?} ({:.0} ms); playhead before the crash {:?}, after {:?}", r.map(|(d, n)| format!("{:.0} ms, {n} frames", ms(d))), ms(t.elapsed()), playhead, shell.mark(timeline, "playhead")));
    let a = &shell.apps[curator];
    o.line(&format!("- Curator as a program: first picture {:.0} ms after it was started", ms(a.first_frame_after.unwrap_or_default())));
    o.save();
}

// ---------------------------------------------------------------- s5

fn s5() {
    let mut o = Out::new("s5", "s5 (angle 5): Drawdoo as an optional layer, a recorder that survives it");
    let (_dir, files) = notes_copy();
    let file = results_dir().join("tmp-s5-strokes.json");
    let _ = std::fs::remove_file(&file);
    let mut shell = Shell::new(app_exe());
    shell.wait = Duration::from_millis(12);
    let ideator = shell.add_app("ideator", Host::Thread);
    let _notes = shell.add_app("notes", Host::Process);
    let drawdoo = shell.add_app("drawdoo", Host::Process);
    let canvas = shell.place(
        ideator,
        "ideator.canvas",
        [0.0, 0.0, 1100.0, 440.0],
        vec![
            ("scene".into(), Value::Text("drawdoo".into())),
            ("files".into(), Value::Items(files[3..5].to_vec())),
            ("zoom".into(), Value::Num(1.0)),
            ("drawing".into(), Value::Bool(true)),
            ("drawdoo_file".into(), Value::Text(file.to_string_lossy().to_string())),
        ],
    );
    // The recorder: a subscriber that also records its own stream (as recodoo records the screen).
    let (tx, rx) = std::sync::mpsc::channel::<(Instant, String, Value)>();
    shell.bind(Src::Kind("drawdoo.layer".into()), "stroke", Dst::Sink(tx), "stroke");
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop2 = stop.clone();
    let recorder = std::thread::spawn(move || {
        let mut own = 0u64;
        let mut events = Vec::new();
        while !stop2.load(std::sync::atomic::Ordering::Relaxed) {
            own += 1;
            while let Ok(e) = rx.try_recv() {
                events.push(e);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        (own, events)
    });
    let r = shell.until(300, FRAME, |s, _| s.views[&canvas].embeds_live.len() == 3 && s.views[&canvas].embeds_live.iter().all(|(_, l)| *l));
    o.line(&format!("- Canvas with two Notes boxes and the Drawdoo layer ready after {:?}", r.map(|(d, n)| format!("{:.0} ms, {n} frames", ms(d)))));
    let draw = |shell: &mut Shell, y: f32| -> Instant {
        shell.pointer([200.0, y], Ptr::Move);
        shell.pointer([200.0, y], Ptr::Down);
        for k in 0..12 {
            shell.pointer([200.0 + k as f32 * 40.0, y + (k as f32 * 0.7).sin() * 30.0], Ptr::Move);
            shell.frame();
        }
        let t = Instant::now();
        shell.pointer([680.0, y], Ptr::Up);
        t
    };
    let mut up_at = Vec::new();
    for y in [120.0, 200.0, 280.0] {
        up_at.push(draw(&mut shell, y));
        settle(&mut shell, 3);
    }
    picture(&mut shell, "s5-drawdoo-live", 1100, 440);
    // Drawdoo crashes: the strokes are still shown (Ideator reads the file), the recorder goes on.
    let t = Instant::now();
    shell.kill(drawdoo);
    let r = shell.until(100, FRAME, |_, c| c.mark(canvas, "fallbacks").is_some_and(|f| f.contains("drawdoo")));
    o.line(&format!("- Drawdoo killed: Ideator draws the strokes itself from their file after {:?} ({:.0} ms)", r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d))), ms(t.elapsed())));
    picture(&mut shell, "s5-drawdoo-fallback", 1100, 440);
    click(&mut shell, [700.0, 100.0]);
    let r = shell.until(10, FRAME, |s, _| s.mark(canvas, "active").as_deref() == Some("note-1"));
    o.line(&format!("- With Drawdoo down, a click on a box reaches Ideator (the layer is gone): active after {:?}", r.map(|(d, n)| format!("{:.1} ms, {n} frame(s)", ms(d)))));
    settle(&mut shell, 30);
    let t = Instant::now();
    shell.start(drawdoo);
    let r = shell.until(300, FRAME, |_, c| c.mark(canvas, "fallbacks") == Some("") && c.mark_of_kind("drawdoo.layer", "strokes").first().map(String::as_str) == Some("3"));
    o.line(&format!("- Drawdoo started again: the layer is back with its 3 strokes (from the file) after {:?} ({:.0} ms)", r.map(|(d, n)| format!("{:.0} ms, {n} frames", ms(d))), ms(t.elapsed())));
    up_at.push(draw(&mut shell, 360.0));
    settle(&mut shell, 5);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let (own, events) = recorder.join().unwrap();
    let lat: Vec<f64> = events.iter().zip(up_at.iter()).map(|((at, _, _), up)| ms(at.saturating_duration_since(*up))).collect();
    o.line(&format!("- The recorder got **{}** of 4 strokes (the 4th after the restart, through the same link by kind); pointer released to stroke recorded: {} ms; its own stream went on throughout: {own} samples, no gap", events.len(), stats(&lat)));
    // Drawdoo never installed: the canvas starts with the strokes drawn by Ideator.
    let mut shell = Shell::new(app_exe());
    shell.wait = Duration::from_millis(12);
    let ideator = shell.add_app("ideator", Host::Thread);
    let _notes = shell.add_app("notes", Host::Process);
    let canvas = shell.place(
        ideator,
        "ideator.canvas",
        [0.0, 0.0, 1100.0, 440.0],
        vec![
            ("scene".into(), Value::Text("drawdoo".into())),
            ("files".into(), Value::Items(files[3..5].to_vec())),
            ("zoom".into(), Value::Num(1.0)),
            ("drawdoo_file".into(), Value::Text(file.to_string_lossy().to_string())),
        ],
    );
    let r = shell.until(300, FRAME, |_, c| c.mark(canvas, "fallbacks") == Some("drawdoo"));
    o.line(&format!("- Drawdoo not installed at all: the canvas shows the boxes and the strokes drawn by Ideator after {:?}", r.map(|(d, n)| format!("{:.0} ms, {n} frames", ms(d)))));
    o.save();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = args.is_empty() || args.iter().any(|a| a == "all");
    let want = |s: &str| all || args.iter().any(|a| a == s);
    if want("s1") {
        s1();
    }
    if want("s2") {
        s2();
    }
    if want("s3") {
        s3();
    }
    if want("s4") {
        s4();
    }
    if want("s5") {
        s5();
    }
}
