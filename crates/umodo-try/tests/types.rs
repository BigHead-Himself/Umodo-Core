//! Apps say which types of things they have, and whoever searches for one of these finds them: in the Explorer as in the app's own
//! area, with the same words. All of it is one test, since the apps that run are those of the whole program.

use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use umodo_sdk::explore::{Action, Bring, Did, Explorer, Explores, InfoKind, Item, ItemType, Saved, Shown};
use umodo_sdk::{Area, Cx, Manifest};
use umodo_formats::types::info::ViewKind;
use umodo_try::{Quiet, World, icon, rest, run, tell, until};

const DAY: i64 = 86_400_000_000;

static STARTS: AtomicUsize = AtomicUsize::new(0);
/// The jars: their ids, titles, how full they are, and whether they are open.
static JARS: Mutex<Vec<(&str, &str, f64, &str)>> = Mutex::new(vec![]);
/// Which stretches of time it was asked for, in days from the 18th on, and what was done with its things elsewhere.
static ASKED: Mutex<Vec<(i64, i64)>> = Mutex::new(vec![]);
static DONE: Mutex<Vec<String>> = Mutex::new(vec![]);

struct Pantry {
    ex: Explores,
    version: u64,
}

/// Noon of the day so many days after the 18th.
fn noon(c: &Cx, day: i64) -> i64 {
    c.now().at / DAY * DAY + DAY / 2 + day * DAY
}

impl Default for Pantry {
    fn default() -> Self {
        STARTS.fetch_add(1, SeqCst);
        let seeks = vec![
            Saved::new("Jars", "box", ViewKind::Table, "@jar", "fill;state"),
            Saved::new("Open jars", "box", ViewKind::Table, "@jar state:open", "fill;state"),
            Saved::new("Pours", "droplet", ViewKind::Table, "@pour when:this-week", "at;jar"),
        ];
        Pantry { ex: Explores::new(&["shelf"], seeks, |_| Explorer::of(&["jar", "pour"]).nothing("No jars", "Nobody has filled any.")), version: 0 }
    }
}

impl umodo_sdk::run::App for Pantry {
    fn manifest(&self) -> Manifest {
        let states = [("closed", "Closed", "circle", 200.0), ("open", "Open", "circle-dot", 30.0)];
        Manifest {
            areas: vec![umodo_sdk::explore::area("shelf", "Shelf", "box", "", &[], &["spy"])],
            types: vec![
                ItemType::new("jar", "Jars", "box", "Data", vec![InfoKind::new("fill", "Fill", "percent", Shown::Progress), InfoKind::choice("state", "State", "circle", &states).edit()]).hue(40.0).actions(vec![Action::new("shake", "waves", "Shake", "")]),
                ItemType::new("pour", "Pours", "droplet", "Journal", vec![InfoKind::new("at", "At", "clock", Shown::Time), InfoKind::text("jar", "Jar", "box")]).at("at", "").timed("today"),
            ],
            ..Manifest::new("pantry", "Pantry", "box", 40.0, "")
        }
    }
    fn open(&mut self, cx: &mut Cx, area: Area, kind: &str, _: &Value) {
        self.ex.open(cx, area, kind);
    }
    fn close(&mut self, _: &mut Cx, area: Area) {
        self.ex.close(area);
    }
    fn event(&mut self, _: &mut Cx, _: &str, _: &Value) {
        self.version += 1;
    }
    fn bring(&mut self, cx: &mut Cx, b: &mut Bring) {
        if !b.is_new(self.version) {
            return;
        }
        if b.kind() == "jar" {
            let l = JARS.lock().unwrap().iter().map(|j| Item::new("jar", j.0, j.1, "box").info("fill", j.2).info("state", j.3)).collect();
            return b.set(l);
        }
        // One of them each day, without an end.
        let (from, to) = b.span();
        let day = |t: i64| (t - noon(cx, 0) + DAY / 2).div_euclid(DAY);
        let (from, to) = (day(from.max(noon(cx, -900))), day(to.min(noon(cx, 900)) - 1));
        ASKED.lock().unwrap().push((from, to));
        b.set((from..=to).map(|d| Item::new("pour", format!("{d}"), format!("Pour {d}"), "droplet").info("at", umodo_formats::time::utc_text(noon(cx, d))).info("jar", "Plum jam")).collect());
    }
    fn did(&mut self, _: &mut Cx, what: Did) {
        DONE.lock().unwrap().push(match what {
            Did::Open(i, _) => format!("open {}", i.id),
            Did::Act(a, l) => format!("{a} {}", l.iter().map(|i| i.id.as_str()).collect::<Vec<_>>().join(" ")),
            Did::Set(ids, info, v) => format!("set {} {info} {v}", ids.join(" ")),
            _ => "something else".into(),
        });
    }
    fn view(&mut self, ui: &mut umodo_sdk::ui::Ui, _: &mut Cx, v: &umodo_sdk::run::View) {
        self.ex.view(ui, v);
    }
}

fn pantry() -> Box<dyn umodo_sdk::run::App> {
    Box::<Pantry>::default()
}

fn search(q: &mut Quiet, text: &str) {
    q.hot("Ctrl+F").hot("Ctrl+A").write(text);
    rest(q);
}

fn runs(q: &Quiet) -> bool {
    q.shell.apps.running.contains_key("pantry")
}

fn done(what: &str) -> bool {
    DONE.lock().unwrap().iter().any(|d| d == what)
}

#[test]
fn what_an_app_has_is_found_everywhere() {
    *JARS.lock().unwrap() = vec![("plum", "Plum jam", 0.5, "open"), ("lime", "Lime pickle", 1.0, "closed"), ("salt", "Salted lemons", 0.9, "closed")];
    let w = World::with("types", vec![pantry]);
    let say = |who: &str, what: &str, with: Value| w.call(who, what, with);

    // The type is known although the app has never run. It is started as soon as somebody searches for its things.
    let mut q = w.window("explorer", "contents", json!({"seek": {}, "find": "harbor"}));
    until(&mut q, "files", |q| q.says("Harbor Lights"));
    let before = STARTS.load(SeqCst);
    assert!(!runs(&q));
    search(&mut q, "@jar");
    until(&mut q, "the jars", |q| q.says("Plum jam") && q.says("Lime pickle") && q.says("Salted lemons"));
    assert!(runs(&q) && STARTS.load(SeqCst) > before);

    // All that searches can do works with them.
    search(&mut q, "@jar state:open");
    until(&mut q, "only the open one", |q| q.says("Plum jam") && !q.says("Lime pickle"));
    search(&mut q, "@jar fill:>0.8 pickle");
    until(&mut q, "only the pickle", |q| q.says("Lime pickle") && !q.says("Plum jam") && !q.says("Salted lemons"));

    // What changes is there at once, and what is gone is gone.
    search(&mut q, "@jar");
    until(&mut q, "all of them", |q| q.says("Plum jam") && q.says("Salted lemons"));
    JARS.lock().unwrap().retain(|j| j.0 != "salt");
    JARS.lock().unwrap().push(("figs", "Figs in rum", 0.2, "open"));
    tell(&mut q, "pantry", "changed", Value::Null);
    until(&mut q, "the new one, without the one that is gone", |q| q.says("Figs in rum") && !q.says("Salted lemons"));

    // Without one of the app's own words, others don't get its things into their lists: files stay files.
    search(&mut q, "@file jam");
    until(&mut q, "no jar", |q| !q.says("Figs in rum"));

    // Things that there is no end of are asked for by a stretch of time.
    search(&mut q, "@pour");
    until(&mut q, "today's", |q| q.says("Pour 0"));
    assert!(!q.says("Pour 1") && !q.says("Pour -1"));
    assert_eq!(ASKED.lock().unwrap().last(), Some(&(0, 0)));
    search(&mut q, "@pour when:2026-11-16..2026-11-20");
    until(&mut q, "five days of them", |q| (-2..=2).all(|d| q.says(&format!("Pour {d}"))));
    assert!(!q.says("Pour 3") && !q.says("Pour -3"));

    // Another program finds them too, in the same way.
    let l = say("explorer", "item.find", json!({"find": "@jar state:open"}));
    assert_eq!(l["total"], 2, "{l}");

    // A word that nobody knows isn't the same as nothing found.
    search(&mut q, "@jra");
    until(&mut q, "what may be meant", |q| q.says("Nothing is called \u{201c}jra\u{201d}") && q.says("@jar"));
    q.click("@jar");
    until(&mut q, "the jars again", |q| q.says("Plum jam") && q.says("Lime pickle"));

    // What is done with them is done by the app.
    q.click("Plum jam");
    q.hot("Enter");
    until(&mut q, "it has heard that one was opened", |_| done("open plum"));
    let c = q.stage.texts.iter().find(|t| t.0 == "Plum jam" && t.1.min.x < 1000.0).unwrap().1.center();
    q.right_click_at(c.x, c.y);
    rest(&mut q);
    assert!(!q.says("Show in the system's explorer"), "it is no file");
    q.click("Shake");
    until(&mut q, "and that one was shaken", |_| done("shake plum"));
    let finds = || umodo_core::finds::Finds::all(w.core.clone(), None);
    let left = finds().did(Did::Set(vec!["@pantry/jar/plum".into()], "state".into(), json!("closed"))).unwrap();
    assert!(left.is_none());
    until(&mut q, "what it keeps itself, it sets itself", |_| done("set plum state \"closed\""));

    // What anybody can say about anything is kept by the core, and searched with the rest.
    run(&mut q, "explorer", "rate-4", Value::Null);
    search(&mut q, "@jar rating:4");
    until(&mut q, "the one with four stars", |q| q.says("Plum jam") && !q.says("Lime pickle"));
    assert!(!DONE.lock().unwrap().iter().any(|d| d.contains("rating")));

    // The strip with the time says which one it is, and sets another one.
    search(&mut q, "@pour");
    until(&mut q, "today's again", |q| q.says("Pour 0") && !q.says("Pour 1") && q.says("Today"));
    search(&mut q, "@pour when:2026-11-16..2026-11-17");
    until(&mut q, "two days", |q| q.says("Pour -2") && q.says("Pour -1") && !q.says("Pour 0"));
    let next = icon(&q, "chevron-right").center();
    q.click_at(next.x, next.y);
    until(&mut q, "the next two days", |q| q.says("Pour 0") && q.says("Pour 1") && !q.says("Pour -1"));

    // As long as somebody looks for them, it runs. Then it ends, and the next search starts it again.
    for _ in 0..4 {
        w.second(&mut q);
    }
    assert!(runs(&q));
    search(&mut q, "harbor");
    until(&mut q, "files again", |q| q.says("Harbor Lights"));
    w.away(&mut q);
    w.ends(&mut q, "pantry");
    let n = STARTS.load(SeqCst);
    let mut q = w.window("explorer", "contents", json!({"seek": {}, "find": "@jar"}));
    until(&mut q, "the jars from an app that has started for it", |q| q.says("Plum jam"));
    assert!(STARTS.load(SeqCst) > n);

    // The app's own area shows the same with the same search.
    let mut q = w.window("pantry", "shelf", json!({}));
    until(&mut q, "the jars in the app", |q| q.says("Plum jam") && q.says("Lime pickle") && q.says("Figs in rum"));
    search(&mut q, "state:open");
    until(&mut q, "its open ones", |q| q.says("Plum jam") && q.says("Figs in rum") && !q.says("Lime pickle"));
}
