//! An app that is a program of its own is packed, and comes, goes and is switched off while Umodo runs. This program is
//! the test and the app.

use metalcore::Metal;
use serde_json::{Value, json};
use std::process;
use umodo_sdk::*;
use umodo_try::{World, rest, until};

struct Counter(i64);

impl App for Counter {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("counter", "Counter", "hash", 100.0, "Counts what you tell it");
        m.areas.push(AreaKind::new("main", "Count", "hash", "").sized(300.0, 200.0));
        m.commands.push(Command::new("more", "One more", "plus", &["Space"]).everywhere());
        m.contexts.push(Context::new("high", "More than three", ""));
        m.awake = true;
        m
    }
    fn open(&mut self, _: &mut Cx, _: Area, _: &str, state: &Value) {
        self.0 = state["n"].as_i64().unwrap_or(self.0);
    }
    fn view(&mut self, ui: &mut egui::Ui, _: &mut Cx, _: &View) {
        ui.btn("plus", &format!("Count is {}", self.0), "One more");
    }
    fn run(&mut self, cx: &mut Cx, _: &Run) -> bool {
        self.0 += 1;
        cx.beat();
        true
    }
    fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
        if self.0 > 3 {
            cx.context("high");
        }
        None
    }
}

fn main() {
    let me = std::env::current_exe().unwrap();
    if std::env::args().any(|a| a == "--manifest") || me.components().any(|c| c.as_os_str() == "packages") {
        return serve(|| Box::new(Counter(3)));
    }
    let w = World::new("packs");
    let mut q = w.window("launcher", "main", json!({}));
    let say = process::Command::new(env!("CARGO_BIN_EXE_umodo-pack")).arg(&me).arg("--to").arg(&w.home).args(["--version", "0.2.0"]).output().unwrap();
    assert!(say.status.success(), "{}", String::from_utf8_lossy(&say.stderr));
    let at = w.home.join("packages/apps/main/counter/0.2.0");
    let m: Value = serde_json::from_slice(&std::fs::read(at.join("manifest.json")).unwrap()).unwrap();
    assert_eq!((m["type"].as_str(), m["starts"].as_str(), m["areas"][0]["title"].as_str()), (Some("app"), Some("with-umodo"), Some("Count")));

    // Umodo is told, and has it at once.
    w.call("", "reload", Value::Null);
    until(&mut q, "it runs", |q| q.shell.apps.running.contains_key("counter"));
    q.shell.open("counter", "", How::Tab, None, Value::Null);
    until(&mut q, "it can be seen", |q| q.stage.find("Count is 3").is_some());
    let high = || w.held("counter:").contains(&"counter:high".into());
    assert!(!high());
    q.shell.run("counter", "more", Args::default(), None);
    until(&mut q, "it counts", |q| q.stage.find("Count is 4").is_some());
    until(&mut q, "the core hears it", |_| high());

    // Switched off it ends, and what it had said is over. What was open stays.
    let c = w.core.clone();
    let t = std::thread::spawn(move || c.switch_package("counter", false));
    until(&mut q, "it is off", |q| !q.shell.apps.known.contains_key("counter"));
    t.join().unwrap().unwrap();
    rest(&mut q);
    assert!(!high() && !q.shell.apps.running.contains_key("counter"));
    q.need("\"counter\" isn't installed");
    let c = w.core.clone();
    std::thread::spawn(move || c.switch_package("counter", true)).join().unwrap().unwrap();
    until(&mut q, "it is back", |q| q.stage.find("Count is 3").is_some());

    // One that was made with other messages isn't started, and says why.
    let app = at.join("app.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&app).unwrap()).unwrap();
    v["link"] = json!(1);
    std::fs::write(&app, v.to_string()).unwrap();
    for on in [false, true] {
        let c = w.core.clone();
        let t = std::thread::spawn(move || c.switch_package("counter", on));
        until(&mut q, "it is switched", |q| q.shell.apps.known.contains_key("counter") == on);
        t.join().unwrap().unwrap();
    }
    until(&mut q, "it says why it can't be used", |q| q.shell.apps.gone.get("counter").is_some_and(|w| w.contains("another version of Umodo")));

    // Taken away, with a program that runs.
    let c = w.core.clone();
    let t = std::thread::spawn(move || c.remove_package("counter", true));
    until(&mut q, "it is gone", |q| !q.shell.apps.known.contains_key("counter"));
    t.join().unwrap().unwrap();
    assert!(!at.exists());
    drop(q);
    let _ = std::fs::remove_dir_all(&w.home);
    println!("test it_comes_and_goes ... ok");
}
