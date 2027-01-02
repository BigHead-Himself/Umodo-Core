//! Apps that don't run: the core starts them when they have something to do, says meanwhile which of their contexts hold, and
//! ends those that nobody uses. All of it is one test, since the apps that run are those of the whole program.

use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use umodo_core::{Core, Home, desk, services};
use umodo_sdk::meanwhile::{At, Fits};
use umodo_sdk::{Context, Cx, Limit, Manifest, Meanwhile, SetBy, Setting, While};
use umodo_shell::quiet::Quiet;
use umodo_try::{Bare, World, rest, tell, until};

const MINUTE: i64 = 60_000_000;

/// What the app leaves to the core, how often it has started, and what it has heard.
static LEAVES: Mutex<Option<Meanwhile>> = Mutex::new(None);
static STARTS: AtomicUsize = AtomicUsize::new(0);
static HEARD: Mutex<Vec<String>> = Mutex::new(vec![]);

struct Kettle;

impl umodo_sdk::run::App for Kettle {
    fn manifest(&self) -> Manifest {
        Manifest {
            contexts: vec![Context::new("kettle:tea", "Tea time", ""), Context::new("kettle:hot", "The water is hot", "Nobody else can know").awake()],
            settings: vec![Setting::new("Kettle", "cups", "Cups", "", SetBy::Number { min: 0.0, max: 9.0, step: 1.0, unit: String::new() }, 2)],
            ..Manifest::new("kettle", "Kettle", "coffee", 120.0, "")
        }
    }
    fn start(&mut self, _: &mut Cx) {
        STARTS.fetch_add(1, SeqCst);
    }
    fn event(&mut self, _: &mut Cx, name: &str, with: &Value) {
        HEARD.lock().unwrap().push(if with.is_null() { name.into() } else { format!("{name} {with}") });
    }
    fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
        cx.context("kettle:hot");
        None
    }
    fn view(&mut self, ui: &mut umodo_sdk::ui::Ui, _: &mut Cx, _: &umodo_sdk::run::View) {
        ui.label("A kettle");
    }
    fn meanwhile(&mut self, _: &mut Cx) -> Option<Meanwhile> {
        LEAVES.lock().unwrap().clone()
    }
}

fn kettle() -> Box<dyn umodo_sdk::run::App> {
    Box::new(Kettle)
}

fn leaves(m: Meanwhile) {
    *LEAVES.lock().unwrap() = Some(m);
}

fn starts() -> usize {
    STARTS.load(SeqCst)
}

fn heard(what: &str) -> bool {
    HEARD.lock().unwrap().iter().any(|h| h.starts_with(what))
}

fn runs(q: &Quiet) -> bool {
    q.shell.apps.running.contains_key("kettle")
}

/// A second goes by.
fn second(c: &Arc<Core>, q: &mut Quiet) {
    c.look_after_apps();
    rest(q);
}

/// Seconds go by until the app runs, or until it doesn't.
fn seconds(c: &Arc<Core>, q: &mut Quiet, run: bool) {
    for _ in 0..40 {
        second(c, q);
        if runs(q) == run {
            return;
        }
    }
    panic!("it {}", if run { "never started" } else { "never ended" });
}

#[test]
fn what_goes_on_without_an_app() {
    let w = World::with("meanwhile", vec![kettle]);
    let c = w.core.clone();
    let now = c.now().at;
    let mut q = w.window("launcher", "main", json!({}));
    let say = |who: &str, what: &str, with: Value| services::call(&c, who, what, with).unwrap_or_else(|e| panic!("{what}: {e}"));

    // One that is new is started once, and says what it wants. Until then it stays. Then nobody uses it.
    assert!(!runs(&q));
    second(&c, &mut q);
    assert!(runs(&q) && starts() == 1);
    *c.whiles.stays.lock().unwrap() = Some(Duration::ZERO);
    for _ in 0..3 {
        second(&c, &mut q);
    }
    assert!(runs(&q) && c.left().get("kettle").is_none());
    *c.whiles.stays.lock().unwrap() = None;
    leaves(Meanwhile { holds: vec![While::new("tea", now - MINUTE, now + MINUTE), While::new("kettle:later", now + MINUTE, now + 9 * MINUTE)], at: Some(now + 5 * MINUTE), ..Default::default() });
    tell(&mut q, "kettle", "boil", Value::Null);
    until(&mut q, "it has said what it wants", |_| say("", "meanwhile", json!({}))["kettle"]["at"] == json!(now + 5 * MINUTE));
    assert_eq!(w.held("kettle:"), ["kettle:hot", "kettle:tea"]);
    // It stays for a moment after it was started, and for some minutes after it was open.
    second(&c, &mut q);
    assert!(runs(&q));
    *c.whiles.stays.lock().unwrap() = Some(Duration::ZERO);
    seconds(&c, &mut q, false);

    // Its contexts go on. What only the app itself can know doesn't.
    second(&c, &mut q);
    assert_eq!(w.held("kettle:"), ["kettle:tea"]);
    c.stand_still("2026-11-18T14:32");
    second(&c, &mut q);
    assert_eq!((w.held("kettle:"), starts()), (vec!["kettle:later".to_string()], 1));

    // At the time that it has asked for it is started, and told.
    leaves(Meanwhile { things: vec!["event".into()], tracks: vec!["food.meal".into()], ..Default::default() });
    c.stand_still("2026-11-18T14:36");
    second(&c, &mut q);
    until(&mut q, "it has heard that it is time", |_| heard(&format!("due {{\"at\":{}}}", now + 5 * MINUTE)));
    until(&mut q, "and says what comes next", |_| say("", "meanwhile", json!({}))["kettle"]["things"] == json!(["event"]));
    assert_eq!(starts(), 2);
    seconds(&c, &mut q, false);

    // Something else than what it goes by changes, then an event does.
    let id = say("calendar", "item.say", json!({"acts": [{"is": "project", "set": {"title": "Greenhouse"}}]}));
    assert!(id[0].is_string());
    for _ in 0..3 {
        second(&c, &mut q);
    }
    assert_eq!(starts(), 2);
    say("calendar", "item.say", json!({"acts": [{"is": "event", "set": {"title": "Tea with Mira", "start": "2026-11-18T16:00:00Z"}}]}));
    seconds(&c, &mut q, true);
    assert_eq!(starts(), 3);
    seconds(&c, &mut q, false);
    // The same for a track.
    say("mofoods", "track.add", json!({"kind": "mood", "v": "good"}));
    second(&c, &mut q);
    assert_eq!(starts(), 3);
    say("mofoods", "track.add", json!({"kind": "food.meal", "v": {"name": "Soup"}}));
    seconds(&c, &mut q, true);
    seconds(&c, &mut q, false);
    assert_eq!(starts(), 4);

    // A setting that somebody else changes: it starts, or hears of it if it runs already. Its own changes it knows.
    say("settings", "set", json!({"app": "kettle", "name": "cups", "value": 3}));
    seconds(&c, &mut q, true);
    assert!(!heard("settings"));
    say("kettle", "set", json!({"name": "cups", "value": 4}));
    rest(&mut q);
    assert!(!heard("settings"));
    say("settings", "set", json!({"app": "kettle", "name": "cups", "value": 5}));
    until(&mut q, "it has heard of the setting", |_| heard("settings"));
    seconds(&c, &mut q, false);

    // While something of it is open, and while it is at something, it stays.
    let n = starts();
    let first = q.win;
    q.shell.open("kettle", "main", umodo_host::How::Window, None, Value::Null);
    q.newest(600.0, 400.0);
    rest(&mut q);
    for _ in 0..3 {
        second(&c, &mut q);
    }
    assert!(runs(&q) && starts() == n + 1);
    let second_one = std::mem::replace(&mut q.win, first);
    q.shell.close_window(second_one);
    rest(&mut q);
    leaves(Meanwhile { busy: true, ..Default::default() });
    tell(&mut q, "kettle", "boil", Value::Null);
    until(&mut q, "it is busy", |_| say("", "meanwhile", json!({}))["kettle"]["busy"] == true);
    for _ in 0..3 {
        second(&c, &mut q);
    }
    assert!(runs(&q));

    // Umodo ends while it is busy, and something is due until it is there again.
    c.end();
    drop(q);
    let n = starts();
    let again = |at: &str| {
        let c = Core::open(Home::open(&w.home).unwrap(), Arc::new(Bare), vec![umodo_thin::whole(kettle().manifest())]);
        c.stand_still(at);
        *c.whiles.stays.lock().unwrap() = Some(Duration::ZERO);
        let mut q = Quiet::new(900.0, 600.0, Default::default(), Arc::new(desk::Of(c.clone())));
        let s: Arc<dyn umodo_host::Services> = Arc::new(services::For(c.clone(), "kettle".into()));
        q.shell.install(umodo_thin::whole(kettle().manifest()), Arc::new(move |bell| Ok(umodo_thin::run("kettle", kettle, s.clone(), bell))));
        let wants = q.wants.clone();
        c.listen(move |f| wants.lock().unwrap().push(f));
        q.shell.open_window("kettle");
        let first = q.shell.windows[0].id;
        q.shell.close_window(first);
        (c, q)
    };
    let (c, mut q) = again("2026-11-18T14:40");
    let was = starts();
    assert!(was <= n + 1);
    second(&c, &mut q);
    assert!(runs(&q), "what it was busy with goes on");
    let at = c.now().at + 2 * MINUTE;
    leaves(Meanwhile { at: Some(at), ..Default::default() });
    tell(&mut q, "kettle", "boiled", Value::Null);
    until(&mut q, "it waits", |_| c.left()["kettle"]["at"] == json!(at));
    seconds(&c, &mut q, false);
    c.end();
    let n = starts();
    let (c, mut q) = again("2026-11-18T18:00");
    leaves(Meanwhile::default());
    second(&c, &mut q);
    until(&mut q, "it hears of what was due meanwhile", |_| heard(&format!("due {{\"at\":{at}}}")));
    assert!(starts() > n);
    seconds(&c, &mut q, false);

    // So much of a track since midnight.
    let day = |h: i64, m: i64| c.now().at - (18 - h) * 60 * MINUTE + m * MINUTE;
    for (m, minutes, app, title) in [(0, 10, "Blender", "harbor.blend"), (10, 20, "Notepad", "a letter"), (30, 0, "Chess", "a glance"), (31, 30, "Chess", "a game")] {
        let r = json!({"kind": "sight", "t": day(5, m), "d": minutes * MINUTE + 10_000_000, "v": {"app": app, "title": title}});
        services::call(&c, "kettle", "track.add", r).unwrap();
    }
    services::call(&c, "kettle", "track.add", json!({"kind": "said", "t": day(5, 41), "d": 5 * MINUTE, "v": {"project": "Club"}})).unwrap();
    let limit = |context: &str, l: Limit| Limit { context: context.into(), track: "sight".into(), ..l };
    c.leave("kettle", Meanwhile {
        limits: vec![
            limit("all", Limit::default()),
            limit("enough", Limit { minutes: 61.0, ..Default::default() }),
            limit("games", Limit { only: vec![Fits::new(At::App, "Chess")], shortest: 20.0, ..Default::default() }),
            limit("left", Limit { without: vec![Fits::new(At::Title, "harbor")], said: Some(("said".into(), "project".into())), shortest: 20.0, ..Default::default() }),
        ],
        ..Default::default()
    });
    let held = || c.world.read().unwrap().said.iter().filter(|x| x.starts_with("kettle:")).cloned().collect::<Vec<_>>();
    assert_eq!(held(), ["kettle:all/60", "kettle:games/30", "kettle:left/45"]);
    // A minute more of it, and it is enough for the other one too.
    services::call(&c, "kettle", "track.add", json!({"kind": "sight", "t": day(6, 10), "d": MINUTE, "v": {"app": "Notepad", "title": "the same letter"}})).unwrap();
    second(&c, &mut q);
    assert_eq!(held(), ["kettle:all/61", "kettle:enough/61", "kettle:games/30", "kettle:left/46"]);

    // Whether anything is noted down, the core knows by itself.
    let pause = |until: Value| services::call(&c, "kettle", "track.pause", json!({"until": until})).unwrap();
    let paused = || c.world.read().unwrap().said.contains("tracker:paused");
    pause(json!(true));
    assert!(paused());
    pause(Value::Null);
    assert!(!paused());

    // Only the app can know that the water is hot. As long as a hotkey asks for it, it runs.
    let n = starts();
    second(&c, &mut q);
    assert!(!runs(&q));
    let id = c.keys.add(serde_json::from_value(json!({"hotkey": "F13", "when": ["kettle:hot"], "does": [{"toast": "Tea!"}]})).unwrap()).unwrap();
    c.reload_keys();
    seconds(&c, &mut q, true);
    until(&mut q, "it says that it is hot", |_| held().contains(&"kettle:hot".to_string()));
    for _ in 0..3 {
        second(&c, &mut q);
    }
    assert!(runs(&q) && starts() == n + 1);
    c.keys.remove(&id).unwrap();
    c.reload_keys();
    seconds(&c, &mut q, false);
    c.end();
}
