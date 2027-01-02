//! Helpers of apps: programs that go on while their app doesn't run. All of it is one test, since there is one core to come to.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;
use umodo_sdk::{Command, Context, Cx, Manifest, Meanwhile, Run, SetBy, Setting};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, run, tell, until};

static WANTS: Mutex<Vec<String>> = Mutex::new(vec![]);
static STARTS: AtomicUsize = AtomicUsize::new(0);
/// What the app was told: events, and commands.
static HEARD: Mutex<Vec<String>> = Mutex::new(vec![]);

struct Scribe;

impl umodo_sdk::run::App for Scribe {
    fn manifest(&self) -> Manifest {
        let c = |name: &str| Command::new(name, name, "pen", &[]).everywhere();
        Manifest {
            commands: vec![c("write"), c("stop"), c("read")],
            contexts: vec![Context::new("scribe:writing", "Something is written", "Its value is what")],
            settings: vec![Setting::new("Scribe", "ink", "Ink", "", SetBy::Switch, true)],
            ..Manifest::new("scribe", "Scribe", "pen", 120.0, "")
        }
    }
    fn start(&mut self, _: &mut Cx) {
        STARTS.fetch_add(1, SeqCst);
    }
    fn event(&mut self, _: &mut Cx, name: &str, with: &Value) {
        HEARD.lock().unwrap().push(format!("{name} {with}"));
    }
    fn run(&mut self, _: &mut Cx, r: &Run) -> bool {
        HEARD.lock().unwrap().push(format!("run {} {}", r.command, r.args.0));
        true
    }
    fn view(&mut self, ui: &mut umodo_sdk::ui::Ui, _: &mut Cx, _: &umodo_sdk::run::View) {
        ui.label("A scribe");
    }
    fn meanwhile(&mut self, _: &mut Cx) -> Option<Meanwhile> {
        Some(Meanwhile { helper: WANTS.lock().unwrap().clone(), ..Default::default() })
    }
}

fn scribe() -> Box<dyn umodo_sdk::run::App> {
    Box::new(Scribe)
}

/// Whether the app was told this since it was asked for it last.
fn heard(what: &str) -> bool {
    let mut l = HEARD.lock().unwrap();
    let n = l.len();
    l.retain(|h| h != what);
    l.len() < n
}

fn runs(q: &Quiet) -> bool {
    q.shell.apps.running.contains_key("scribe")
}

/// The other side of the line.
struct Helper {
    s: TcpStream,
    r: BufReader<TcpStream>,
}

impl Helper {
    fn at(door: &Path) -> Helper {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(door).unwrap()).unwrap();
        let s = TcpStream::connect(("127.0.0.1", v["port"].as_u64().unwrap() as u16)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut h = Helper { r: BufReader::new(s.try_clone().unwrap()), s };
        h.say(json!({"word": v["word"], "helper": "scribe", "takes": ["write", "stop"]}));
        h
    }
    fn say(&mut self, v: Value) {
        writeln!(self.s, "{v}").unwrap();
    }
    /// The next line that it hears. Null: nobody is there any more.
    fn hears(&mut self) -> Value {
        let mut l = String::new();
        match self.r.read_line(&mut l) {
            Ok(n) if n > 0 => serde_json::from_str(&l).unwrap(),
            Ok(_) => Value::Null,
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset || e.kind() == std::io::ErrorKind::ConnectionAborted => Value::Null,
            Err(e) => panic!("it hears nothing: {e}"),
        }
    }
}

/// This program once more, as the core has started it.
#[test]
#[ignore = "the other test starts it"]
fn i_am_the_helper() {
    let Some(door) = std::env::args().skip_while(|a| a != "--skip").nth(1) else { return };
    let mut h = Helper::at(Path::new(&door));
    h.say(json!({"contexts": ["writing/diary"]}));
    // Until it is told to stop, or Umodo is gone.
    while !matches!(h.hears(), v if v.is_null() || v["run"] == "stop") {}
}

#[test]
fn what_goes_on_beside_an_app() {
    let w = World::with("helper", vec![scribe]);
    let c = w.core.clone();
    umodo_core::bridges::listen(&c).unwrap();
    let door = w.home.join("local/settings/bridges.json");
    let mut q = w.window("launcher", "main", json!({}));
    w.second(&mut q);
    until(&mut q, "it has said what it wants", |_| w.call("", "meanwhile", json!({}))["scribe"].is_object());
    w.ends(&mut q, "scribe");
    assert_eq!(STARTS.load(SeqCst), 1);

    // What its helper says holds, and the app doesn't have to run for it.
    let mut h = Helper::at(&door);
    h.say(json!({"contexts": ["writing/letter"]}));
    until(&mut q, "its context holds", |_| w.held("scribe:") == ["scribe:writing/letter"]);
    w.second(&mut q);
    assert_eq!((w.held("scribe:"), runs(&q)), (vec!["scribe:writing/letter".to_string()], false));

    // A command that it takes goes to it, and another one to the app.
    run(&mut q, "scribe", "write", json!({"what": "a letter"}));
    assert_eq!(h.hears(), json!({"run": "write", "with": {"what": "a letter"}}));
    assert!(!runs(&q));
    run(&mut q, "scribe", "read", json!({"what": "a book"}));
    until(&mut q, "the app has it", |_| heard("run read {\"what\":\"a book\"}"));
    assert!(!heard("run write {\"what\":\"a letter\"}") && STARTS.load(SeqCst) == 2);
    w.ends(&mut q, "scribe");

    // It can ask for what its app can ask for.
    h.say(json!({"id": 7, "call": "setting", "with": {"name": "ink"}}));
    assert_eq!(h.hears(), json!({"id": 7, "gives": true}));
    h.say(json!({"id": "eight", "call": "nonsense"}));
    assert!(h.hears()["problem"].as_str().is_some_and(|p| p.contains("nonsense")));
    q.shell.has_notes = true;
    h.say(json!({"call": "note", "with": {"name": "state", "text": "It is written", "corner": true}}));
    until(&mut q, "there is a line over all windows", |q| q.shell.notes.iter().any(|n| n.app == "scribe" && n.note.text == "It is written" && n.note.corner));

    // What only matters while the app runs doesn't start it, and everything else does.
    h.say(json!({"event": "now", "with": {"page": 1}, "wakes": false}));
    h.say(json!({"id": 9, "call": "helper"}));
    assert_eq!(h.hears(), json!({"id": 9, "gives": {"there": true}}));
    rest(&mut q);
    assert!(!runs(&q));
    h.say(json!({"event": "now", "with": {"page": 2}}));
    until(&mut q, "it is started for an event", |_| heard("now {\"page\":2}"));
    assert!(!heard("now {\"page\":1}") && STARTS.load(SeqCst) == 3);
    h.say(json!({"event": "now", "with": {"page": 3}, "wakes": false}));
    h.say(json!({"run": "read", "with": {"what": "page 3"}}));
    until(&mut q, "it hears all of it while it runs", |_| heard("run read {\"what\":\"page 3\"}"));
    assert!(heard("now {\"page\":3}"));
    // Nobody has opened it, so it doesn't stay for long.
    w.ends(&mut q, "scribe");

    // Another one takes its place. Who doesn't know the word, or helps an app that isn't there, comes to nothing.
    let mut k = Helper::at(&door);
    assert_eq!(h.hears(), Value::Null);
    until(&mut q, "what the first one said is over", |_| w.held("scribe:").is_empty());
    k.say(json!({"contexts": ["writing/list"]}));
    until(&mut q, "it is the other one's turn", |_| w.held("scribe:") == ["scribe:writing/list"]);
    let port = c.bridges.port.load(SeqCst) as u16;
    let word = serde_json::from_str::<Value>(&std::fs::read_to_string(&door).unwrap()).unwrap()["word"].clone();
    for first in [json!({"word": "abracadabra", "helper": "scribe"}), json!({"word": word, "helper": "nobody"})] {
        let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut x = Helper { r: BufReader::new(s.try_clone().unwrap()), s };
        x.say(first);
        assert_eq!(x.hears(), Value::Null);
    }
    assert_eq!(w.call("", "world", json!({}))["helpers"], json!(["scribe"]));

    // When it is gone, nothing of it holds any more, the app hears of it, and has to do everything itself.
    tell(&mut q, "scribe", "hello", Value::Null);
    drop(k);
    until(&mut q, "the app knows", |_| heard("helper {\"there\":false}"));
    assert!(w.held("scribe:").is_empty() && !c.helpers.is_there("scribe"));
    run(&mut q, "scribe", "write", json!({}));
    until(&mut q, "the app writes", |_| heard("run write {}"));

    // The core starts it for as long as the app wants it, but not at once after it was gone.
    let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    *WANTS.lock().unwrap() = [&me, "i_am_the_helper", "--exact", "--ignored", "--skip", "{door}"].map(String::from).to_vec();
    tell(&mut q, "scribe", "hello", Value::Null);
    until(&mut q, "it wants one", |_| c.left()["scribe"]["helper"].is_array());
    w.ends(&mut q, "scribe");
    for _ in 0..3 {
        w.second(&mut q);
    }
    assert!(!c.helpers.is_there("scribe"));
    *c.helpers.again.lock().unwrap() = Some(Duration::ZERO);
    // One without hotkeys leaves it to the Umodo that has them.
    c.settings.set("umodo", "hotkeys-on", Some(json!(false))).unwrap();
    w.second(&mut q);
    std::thread::sleep(Duration::from_millis(500));
    assert!(!c.helpers.is_there("scribe"));
    c.settings.set("umodo", "hotkeys-on", None).unwrap();
    w.second(&mut q);
    *c.helpers.again.lock().unwrap() = None;
    until(&mut q, "its helper is there", |_| w.held("scribe:") == ["scribe:writing/diary"]);
    assert!(!runs(&q));
    run(&mut q, "scribe", "stop", json!({}));
    until(&mut q, "it has stopped", |_| !c.helpers.is_there("scribe"));
    assert!(w.held("scribe:").is_empty() && !runs(&q));

    // The app can have it started at once, and the core lets go of it when Umodo ends.
    let words = json!({"starts": WANTS.lock().unwrap().clone()});
    w.call("scribe", "helper", words);
    until(&mut q, "it is there again", |_| c.helpers.is_there("scribe"));
    c.end();
    until(&mut q, "nobody is linked", |_| !c.helpers.is_there("scribe"));
}
