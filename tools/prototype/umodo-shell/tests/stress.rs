//! What the hand-over costs: a list of 100,000 rows and a canvas of 1,000
//! moving boxes, drawn by an app on a thread and by an app that is a
//! separate program. The numbers are printed (`--nocapture`) and written to
//! `target/shots/stress.txt`; the test fails only if the hand-over breaks.
//!
//! The harness has no event loop: it is polled, so an answer counts up to
//! one shell frame late.

mod common;
use common::*;
use egui_kittest::Harness;
use std::fmt::Write as _;
use std::time::{Duration, Instant};
use umodo_layout::{Command, InstanceId};
use umodo_shell::{Act, Shell};

fn open<'a>(app: &str) -> (Harness<'a, Shell>, InstanceId) {
    let mut shell = shell();
    let area = shell.session.ws.focus.expect("something is focused").area;
    shell.perform(Act::Cmd(Command::AppOpen { app: app.into(), area, tab: None }));
    let (_, instance) = find_app(&shell, app);
    let mut h = harness(shell);
    wait_until(&mut h, "the app has drawn or failed to start", |s| s.hosts.status(instance).is_some_and(|st| st.has_picture || !st.running));
    let st = h.state().hosts.status(instance).expect("hosted");
    assert!(st.running, "{app} did not start: {:?}", st.why);
    (h, instance)
}

/// Draws frames as fast as the harness can until `done` holds.
fn poll(h: &mut Harness<'_, Shell>, what: &str, done: impl Fn(&Shell) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        h.step();
        if done(h.state()) {
            return;
        }
        std::thread::sleep(Duration::from_micros(200));
    }
    panic!("gave up waiting until {what}");
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn kb(bytes: f64) -> f64 {
    bytes / 1024.0
}

/// Scrolls the list twenty times: how long each answer takes, and how much it carries.
fn list(app: &str, out: &mut String) {
    let (mut h, instance) = open(app);
    let at = center(content_of(h.state(), "list"));
    let (mut latency, mut payload, mut wire, mut draw, mut convert) = (Vec::new(), 0u64, 0u64, 0u32, 0u32);
    for _ in 0..20 {
        let before = h.state().hosts.status(instance).expect("hosted");
        wheel(&mut h, at, -3.0);
        poll(&mut h, "the list answered", |s| s.hosts.status(instance).is_some_and(|st| st.frames > before.frames));
        h.step();
        let after = h.state().hosts.status(instance).expect("hosted");
        latency.push(after.latency);
        payload += after.payload_total - before.payload_total;
        wire += after.bytes - before.bytes;
        draw = draw.max(after.draw_micros);
        convert = convert.max(after.convert_micros);
    }
    shot(&mut h, &format!("26-stress-list-{app}"));
    let avg = latency.iter().sum::<Duration>() / latency.len() as u32;
    let max = latency.iter().max().copied().unwrap_or_default();
    let _ = writeln!(
        out,
        "{app}, list of 100,000 rows, scrolled 20 times: answered in {:.1} ms on average, {:.1} at most; {:.0} kB of triangles per picture ({:.0} kB through the pipe); the app drew it in {:.2} ms at most, the shell took it over in {:.2} ms at most",
        ms(avg),
        ms(max),
        kb(payload as f64 / 20.0),
        kb(wire as f64 / 20.0),
        draw as f64 / 1e3,
        convert as f64 / 1e3,
    );
}

/// Lets the canvas move for three seconds: how many pictures arrive, how
/// large they are, and how long each side takes with one.
fn canvas(app: &str, out: &mut String) {
    let (mut h, instance) = open(app);
    let iare = h.state().session.ws.focus.and_then(|f| f.iare).expect("the app's internal area has the focus");
    h.state_mut().perform(Act::Cmd(Command::ViewOpen { kind: "canvas".into(), iare, tab: None }));
    let start = h.state().hosts.status(instance).expect("hosted");
    poll(&mut h, "the canvas is drawn", |s| s.hosts.status(instance).is_some_and(|st| st.frames > start.frames + 2));
    let first = h.state().hosts.status(instance).expect("hosted");
    let t0 = Instant::now();
    let (mut steps, mut step_time, mut draw, mut convert) = (0u32, Duration::ZERO, Vec::new(), Vec::new());
    while t0.elapsed() < Duration::from_secs(3) {
        let s = Instant::now();
        h.step();
        step_time += s.elapsed();
        steps += 1;
        let st = h.state().hosts.status(instance).expect("hosted");
        draw.push(st.draw_micros);
        convert.push(st.convert_micros);
        std::thread::sleep(Duration::from_millis(2));
    }
    let secs = t0.elapsed().as_secs_f64();
    let last = h.state().hosts.status(instance).expect("hosted");
    let frames = (last.frames - first.frames).max(1);
    assert!(frames > 30, "the canvas kept moving: {frames} pictures in {secs:.1} s");
    shot(&mut h, &format!("27-stress-canvas-{app}"));
    let avg = |v: &[u32]| v.iter().map(|x| *x as f64).sum::<f64>() / v.len().max(1) as f64 / 1e3;
    let max = |v: &[u32]| v.iter().copied().max().unwrap_or(0) as f64 / 1e3;
    let _ = writeln!(
        out,
        "{app}, canvas of 1,000 moving boxes: {frames} pictures in {secs:.1} s ({:.0} a second), {:.0} kB of triangles each ({:.0} kB through the pipe); the app draws one in {:.2} ms on average ({:.2} at most), the shell takes it over in {:.2} ms ({:.2}); a whole shell frame takes {:.2} ms",
        frames as f64 / secs,
        kb((last.payload_total - first.payload_total) as f64 / frames as f64),
        kb((last.bytes - first.bytes) as f64 / frames as f64),
        avg(&draw),
        max(&draw),
        avg(&convert),
        max(&convert),
        ms(step_time) / steps as f64,
    );
}

#[test]
fn the_hand_over_carries_a_long_list_and_a_busy_canvas_on_a_thread_and_from_a_program() {
    let mut out = String::new();
    for app in ["stress", "stress-program"] {
        list(app, &mut out);
        canvas(app, &mut out);
    }
    println!("{out}");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/shots");
    std::fs::create_dir_all(&dir).expect("the shots folder can be made");
    std::fs::write(dir.join("stress.txt"), &out).expect("the numbers can be written");
}
