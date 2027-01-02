//! The same app on a thread and as a program of its own: the shell sees no difference.

use egui::{Event, PointerButton, Rect, Ui, pos2, vec2};
use metalcore::Metal;
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use umodo_host::*;

struct Counter(i32);

impl App for Counter {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("counter", "Counter", "hash", 100.0, "Counts");
        m.areas.push(AreaKind::new("main", "Count", "hash", ""));
        m
    }
    fn open(&mut self, _: &mut Cx, _: Area, _: &str, state: &Value) {
        self.0 = state["n"].as_i64().unwrap_or(0) as i32;
    }
    fn save(&self, _: Area) -> Value {
        json!({ "n": self.0 })
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, _: &View) {
        if ui.btn("plus", &format!("Count is {}", self.0), "One more").clicked() {
            self.0 += 1;
            cx.context("counted");
            if let Ok(v) = cx.call("double", json!(self.0)) {
                cx.toast("hash", v.to_string());
            }
        }
    }
    fn run(&mut self, _: &mut Cx, r: &Run) -> bool {
        self.0 += r.args.number("by").unwrap_or(1.0) as i32;
        true
    }
}

struct Double;
impl Services for Double {
    fn call(&self, what: &str, with: Value) -> Result<Value, String> {
        if what == "double" { Ok(json!(with.as_i64().unwrap_or(0) * 2)) } else { Err("no".into()) }
    }
}

fn frame(n: u64, events: Vec<Event>) -> ToApp {
    let r = Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 100.0));
    ToApp::Frame(Frame { window: 1, n, size: vec2(400.0, 300.0), ppp: 1.0, time: n as f64 / 60.0, focused: true, max_texture: 4096, events, places: vec![Place { area: 7, since: 7, kind: "main".into(), part: Part::Main, rect: r, clip: r, focus: true, room: [0.0; 2], alone: false, flat: false, eye: None, still: false }], drag: None, let_go: false, texts: true, vkc0: false })
}

fn drawn(l: &Link) -> Drawn {
    loop {
        if let FromApp::Drawn(d) = l.from.recv_timeout(Duration::from_secs(20)).expect("an answer") {
            return *d;
        }
    }
}

fn try_it(l: Link) {
    l.say(ToApp::Hello(Hello { quiet: true, ..Default::default() }));
    l.say(ToApp::Open(Opened { area: 7, kind: "main".into(), state: json!({ "n": 3 }) }));
    l.say(frame(1, vec![]));
    let d = drawn(&l);
    let (_, at) = d.texts.iter().find(|t| t.0 == "Count is 3").expect("its text").clone();
    assert!(at.min.x > 100.0 && !d.base.is_empty() && !d.set.is_empty());
    let at = at.center();
    l.say(frame(2, vec![Event::PointerMoved(at)]));
    drawn(&l);
    for (n, pressed) in [(3, true), (4, false)] {
        l.say(frame(n, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]));
    }
    drawn(&l);
    let d = drawn(&l);
    assert!(d.says.iter().any(|s| matches!(s, Say::Toast { text, .. } if text == "8")), "{:?}", d.says);
    assert!(d.says.contains(&Say::Contexts(vec!["counter:counted".into()])), "{:?}", d.says);
    l.say(ToApp::Run(Run { command: "add".into(), args: json!({ "by": 6 }).into(), area: Some(7) }));
    l.say(frame(5, vec![]));
    assert!(drawn(&l).texts.iter().any(|t| t.0 == "Count is 10"));
    l.say(ToApp::Save(7));
    loop {
        if let FromApp::Saved { area: 7, state } = l.from.recv_timeout(Duration::from_secs(20)).unwrap() {
            assert_eq!(state, json!({ "n": 10 }));
            break;
        }
    }
    // Whoever watches sees that it has nothing to do any more.
    let since = std::time::Instant::now();
    while umodo_host::pulse::all().iter().any(|p| p.at().is_some()) {
        assert!(since.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn main() {
    if std::env::var("UMODO_TEST_APP").is_ok() {
        return serve(|| Box::new(Counter(0)));
    }
    try_it(start("counter", || Box::new(Counter(0)), Arc::new(Double), Arc::new(|| ())));
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.env("UMODO_TEST_APP", "1");
    let l = spawn("both", c, Arc::new(Double), Arc::new(|| ())).unwrap();
    let all = umodo_host::pulse::all();
    assert!(all.iter().any(|p| p.app == "both" && p.program.is_some_and(|n| n != std::process::id())));
    drop(all);
    try_it(l);
    println!("test on_a_thread_and_as_a_process ... ok");
}
