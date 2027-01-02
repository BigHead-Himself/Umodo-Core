//! Apps that take longer to draw than there is time between two frames.

use egui::{Event, PointerButton, Pos2, Rect, Ui};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use umodo_host::*;
use umodo_shell::NoDesk;
use umodo_shell::quiet::Quiet;

/// What the app has seen: the events of each frame, and where its area was.
#[derive(Default)]
struct Seen {
    frames: Vec<(Rect, Vec<Event>)>,
    takes: Duration,
}

struct Slow(Arc<Mutex<Seen>>);

impl App for Slow {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("slow", "Slow", "snail", 40.0, "Takes its time");
        m.areas.push(AreaKind::new("main", "Main", "snail", "All of it").bare().panel(Panel::at(Edge::Left).with(Division::new(200.0, &["side"]))));
        m.sections = vec![Section::new("side", "Side", "list", "Beside it")];
        m
    }
    fn view(&mut self, ui: &mut Ui, _: &mut Cx, v: &View) {
        if v.part != &Part::Main {
            return;
        }
        let (r, events) = (ui.max_rect(), ui.input(|i| i.events.clone()));
        ui.label("Slow");
        let takes = {
            let mut s = self.0.lock().unwrap();
            s.frames.push((r, events));
            s.takes
        };
        let start = Instant::now();
        while start.elapsed() < takes && !busy::is_over() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// What a button of a question gets.
fn button(label: &str, command: &str, with: serde_json::Value) -> (String, String, String, Args) {
    (label.into(), String::new(), command.into(), Args(with))
}

/// Its window, in which nobody waits longer than the shell does for a user.
fn open(takes: u64) -> (Quiet, Arc<Mutex<Seen>>) {
    let seen: Arc<Mutex<Seen>> = Default::default();
    let mut q = Quiet::new(1000.0, 600.0, Hello::default(), Arc::new(NoDesk));
    let s = seen.clone();
    let start = move |bell| {
        let s = s.clone();
        Ok(umodo_host::start("slow", move || Box::new(Slow(s)), Arc::new(NoServices), bell))
    };
    q.shell.install(Slow(seen.clone()).manifest(), Arc::new(start));
    q.shell.open_window("slow");
    q.settle();
    q.at(600.0, 300.0);
    q.shell.apps.patient = false;
    let mut s = seen.lock().unwrap();
    s.takes = Duration::from_millis(takes);
    s.frames.clear();
    drop(s);
    (q, seen)
}

fn finish(q: &mut Quiet) {
    for _ in 0..400 {
        q.frame();
        if !q.shell.busy() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("it never comes to an end");
}

#[test]
fn what_was_done_is_not_worked_off_later() {
    let (mut q, seen) = open(90);
    let at = |n: i32| (400.0 + (n * 7 % 300) as f32, 200.0 + n as f32);
    // Far more frames than it can draw, with a click now and then.
    let (mut downs, mut last) = (vec![], Pos2::ZERO);
    for n in 0..60 {
        let (x, y) = at(n);
        q.stage.mouse(x, y);
        last = Pos2::new(x, y);
        if n % 20 == 5 {
            q.stage.button(x, y, PointerButton::Primary, true);
            downs.push(true);
        } else if n % 20 == 9 {
            q.stage.button(x, y, PointerButton::Primary, false);
            downs.push(false);
        }
        q.frame();
    }
    let (then, late) = {
        let s = seen.lock().unwrap();
        (s.frames.len(), !s.frames.iter().any(|f| f.1.contains(&Event::PointerMoved(last))))
    };
    assert!(then < 45, "it can't have drawn {then} times");
    finish(&mut q);
    let s = seen.lock().unwrap();
    // The one that it was at, and one with all that has happened since. (Then egui asks for some more, without any news.)
    let after: Vec<&Vec<Event>> = s.frames[then..].iter().map(|f| &f.1).filter(|e| !e.is_empty()).collect();
    assert!(after.len() <= 2, "{} more frames with news after the mouse had stopped", after.len());
    assert!(!late || after.last().unwrap().contains(&Event::PointerMoved(last)), "the last news aren't about where the mouse is");
    // Nothing is lost, and all in its order.
    let all: Vec<&Event> = s.frames.iter().flat_map(|f| &f.1).collect();
    let got: Vec<bool> = all.iter().filter_map(|e| if let Event::PointerButton { pressed, .. } = e { Some(*pressed) } else { None }).collect();
    assert_eq!(got, downs);
    let moves: Vec<f32> = all.iter().filter_map(|e| if let Event::PointerMoved(p) = e { Some(p.y) } else { None }).collect();
    assert!(moves.is_sorted(), "{moves:?}");
}

/// Nobody draws after the last window was closed, and the app is still busy with it then.
#[test]
fn what_is_drawn_for_a_window_ends_with_it() {
    let (mut q, seen) = open(600_000);
    q.stage.mouse(500.0, 300.0);
    q.frame();
    assert!(q.shell.busy());
    let (w, start) = (q.win, Instant::now());
    q.shell.close_window(w);
    q.shell.tell();
    seen.lock().unwrap().takes = Duration::ZERO;
    q.shell.open_window("slow");
    q.win = q.shell.windows[0].id;
    finish(&mut q);
    assert!(q.win != w && q.says("Slow"));
    assert!(start.elapsed() < Duration::from_secs(10));
    // What it had drawn for the other one came too late.
    assert!(!q.shell.apps.running["slow"].pictures.contains_key(&w));
}

#[test]
fn an_edge_moves_together_with_what_is_beside_it() {
    let (mut q, seen) = open(40);
    let line = |q: &Quiet| q.shell.live[&q.win].geo.inner[0].sides[0].line.unwrap().center();
    let from = line(&q);
    q.stage.mouse(from.x, from.y);
    q.frame();
    q.stage.button(from.x, from.y, PointerButton::Primary, true);
    q.frame();
    // egui takes it for a drag once the mouse has gone some way.
    q.stage.mouse(from.x + 20.0, from.y);
    q.frame();
    let off = line(&q).x - (from.x + 20.0);
    for n in 1..=25 {
        let x = from.x + 20.0 + 130.0 * (n as f32 * 0.35).sin();
        q.stage.mouse(x, from.y);
        q.frame();
        assert!((line(&q).x - x - off).abs() < 1.5, "the edge is at {} when the mouse is at {x}", line(&q).x);
        let main = q.shell.live[&q.win].geo.inner[0].main;
        let drawn = seen.lock().unwrap().frames.last().unwrap().0;
        assert!((drawn.min.x - main.min.x).abs() < 0.5, "what the app shows begins at {}, its area at {}", drawn.min.x, main.min.x);
    }
    q.stage.button(from.x, from.y, PointerButton::Primary, false);
    finish(&mut q);
}

#[test]
fn what_never_ends_can_be_stopped() {
    let (mut q, seen) = open(600_000);
    q.stage.mouse(610.0, 310.0);
    for _ in 0..4 {
        q.frame();
    }
    assert!(q.shell.busy());
    let ask = |q: &mut Quiet, text: &str| q.shell.ask_about("slow", "hourglass", text, vec![button("Stop it", "stop-app", serde_json::json!({ "app": "slow" })), button("Wait", "", Default::default())]);
    ask(&mut q, "It has just begun");
    ask(&mut q, "It isn't answering");
    // It is asked once, and stays until somebody answers, whatever else is said meanwhile.
    (0..9).for_each(|n| q.shell.toast("info", format!("Line {n}"), None));
    for _ in 0..3 {
        q.stage.ctx.request_repaint();
        q.wait(30.0);
    }
    assert!(q.stage.find("It has just begun").is_none() && q.stage.find("Line 8").is_none());
    q.need("It isn't answering");
    q.click("Stop it");
    assert!(q.stage.find("It isn't answering").is_none());
    q.need("It was stopped. What was open in it is still here.");
    let mut s = seen.lock().unwrap();
    s.takes = Duration::ZERO;
    s.frames.clear();
    drop(s);
    q.click("Start it again");
    finish(&mut q);
    assert!(!seen.lock().unwrap().frames.is_empty());
    // Nobody needs to answer what is over.
    ask(&mut q, "It isn't answering");
    q.shell.unask("slow");
    assert!(q.shell.toasts.is_empty());
}
