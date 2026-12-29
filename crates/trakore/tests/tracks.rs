use serde_json::{Map, Value, json};
use std::path::PathBuf;
use trakore::*;
use umodo_formats::time::read_utc;

struct Folder(PathBuf);
impl Folder {
    fn new(n: &str) -> Folder {
        let p = std::env::temp_dir().join(format!("trakore-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Folder(p)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn at(s: &str) -> i64 {
    read_utc(s).unwrap()
}

fn app(a: &str) -> Value {
    json!({"app": a, "title": format!("something in {a}")})
}

#[test]
fn states_become_spans() {
    let f = Folder::new("spans");
    let t = Tracks::open(&f.0, "PC Main");
    let now = at("2026-12-01T01:00:00Z");
    for (s, v) in [("2026-11-30T22:00:00Z", app("Blender")), ("2026-11-30T23:30:00Z", app("Explorer")), ("2026-11-30T23:40:00Z", Value::Null), ("2026-12-01T00:30:00Z", app("Blender"))] {
        t.add("core", "app.focus", Rec::new(at(s), 0, v), None).unwrap();
    }
    let track = "pc-main/core/app.focus";
    assert_eq!(t.months_of(track), ["2026-11", "2026-12"]);
    let l = t.read(track, at("2026-11-30T23:00:00Z"), now, now);
    let say = |l: &[Rec]| l.iter().map(|r| format!("{} {}", r.what("app"), r.d / MINUTE)).collect::<Vec<_>>();
    // What had begun before is there, nothing where nobody knows, and the last one goes on until now.
    assert_eq!(say(&l), ["Blender 90", "Explorer 10", "Blender 30"]);
    // Another program reads the same.
    let u = Tracks::open(&f.0, "pc-main");
    assert_eq!(u.read(track, 0, now, now).len(), 3);
    assert_eq!(u.about(track).unwrap().title, "Programs");
    assert_eq!(u.state("app.focus"), None);
    assert_eq!(t.state("app.focus").unwrap().what("app"), "Blender");
    // Hours.
    let h = t.hours(track, at("2026-11-30T22:00:00Z"), now, now);
    assert_eq!(h.iter().map(|h| h.v.values().map(|v| (*v / MINUTE as f64) as i64).collect::<Vec<_>>()).collect::<Vec<_>>(), [vec![60], vec![30, 10], vec![30]]);
}

#[test]
fn records_change_and_go() {
    let f = Folder::new("change");
    let t = Tracks::open(&f.0, "pc");
    let day = at("2026-11-18T08:00:00Z");
    let a = t.add("training", "training.set", Rec::new(day, 30 * SECOND, json!({"exercise": "Squat", "reps": 12})), None).unwrap().unwrap();
    let b = t.add("training", "training.set", Rec::new(day, 40 * SECOND, json!({"exercise": "Squat", "reps": 10})), None).unwrap().unwrap();
    assert_eq!(b, a + 1);
    let track = "pc/training/training.set";
    let c = t.put(track, a, Some(Rec::new(day - HOUR, 30 * SECOND, json!({"exercise": "Squat", "reps": 11})))).unwrap().unwrap();
    assert_eq!(c, day - HOUR);
    let l = t.read(track, 0, day + DAY, day + DAY);
    assert_eq!(l.iter().map(|r| r.v["reps"].as_i64().unwrap()).collect::<Vec<_>>(), [11, 10]);
    t.put(track, b, None).unwrap();
    assert!(t.put(track, b, None).is_err());
    assert!(t.put("phone/training/training.set", b, None).is_err());
    assert_eq!(Tracks::open(&f.0, "pc").read(track, 0, day + DAY, day + DAY).len(), 1);
    // The last one goes, and its file too.
    t.put(track, c, None).unwrap();
    assert!(t.months_of(track).is_empty());
}

#[test]
fn forgetting_cuts() {
    let f = Folder::new("forget");
    let t = Tracks::open(&f.0, "pc");
    let day = at("2026-11-18T08:00:00Z");
    let now = day + 5 * HOUR;
    t.add("core", "app.focus", Rec::new(day, 0, app("Blender")), None).unwrap();
    t.add("core", "app.focus", Rec::new(day + 2 * HOUR, 0, app("Diary")), None).unwrap();
    t.add("core", "app.focus", Rec::new(day + 3 * HOUR, 0, app("Mail")), None).unwrap();
    t.add("tracker", "tracker.project", Rec::new(day, 4 * HOUR, json!({"project": "Film"})), None).unwrap();
    let l = ["pc/core/app.focus".to_string(), "pc/tracker/tracker.project".to_string()];
    t.forget(&l, day + HOUR, day + 3 * HOUR + 30 * MINUTE, now).unwrap();
    let say = |n: usize, m: &str| Tracks::open(&f.0, "pc").read(&l[n], 0, now, now).iter().map(|r| format!("{} {}+{}", r.what(m), (r.t - day) / MINUTE, r.d / MINUTE)).collect::<Vec<_>>();
    assert_eq!(say(0, "app"), ["Blender 0+60", "Mail 210+90"]);
    assert_eq!(say(1, "project"), ["Film 0+60", "Film 210+30"]);
    let text = std::fs::read_to_string(f.0.join("pc/core/app.focus/2026-11.jsonl")).unwrap();
    assert!(!text.contains("Diary"));
}

#[test]
fn rules_keep_and_months_are_packed() {
    let f = Folder::new("rules");
    let t = Tracks::open(&f.0, "pc");
    let mut m = Map::new();
    for (k, v) in [("app.focus", "days 30"), ("input.activity", "summary"), ("web.page", "never"), ("media", "memory"), ("without-apps", "KeePass, secret.exe"), ("without-folders", "C:\\Diary")] {
        m.insert(k.into(), json!(v));
    }
    m.insert("media.play".into(), json!("memory"));
    *t.rules.write().unwrap() = Rules::read(&m);
    let r = t.rules.read().unwrap().clone();
    assert!(r.leaves_out("keepass.exe", "", "", "") && r.leaves_out("notes.exe", "x", "C:/diary/May.txt", "") && !r.leaves_out("notes.exe", "x", "C:/diary.txt", ""));
    let now = at("2026-12-20T12:00:00Z");
    for d in 0..60 {
        let t0 = now - d * DAY - HOUR;
        t.add("core", "app.focus", Rec::new(t0, 0, app("Blender")), None).unwrap();
        t.add("core", "app.focus", Rec::new(t0 + 30 * MINUTE, 0, Value::Null), None).unwrap();
        t.add("core", "input.activity", Rec::new(t0, MINUTE, json!({"keys": 10, "clicks": 2})), None).unwrap();
    }
    assert_eq!(t.add("core", "web.page", Rec::new(now, 0, json!({"site": "example.org"})), None).unwrap(), None);
    t.add("core", "media.play", Rec::new(now, 0, json!({"title": "Sinnerman"})), None).unwrap();
    assert_eq!(t.state("media.play").unwrap().what("title"), "Sinnerman");
    t.pin("recodoo-1", now - 45 * DAY, now - 44 * DAY).unwrap();
    let all = |k: &str| t.hours(k, 0, now, now).iter().map(|h| h.v.values().sum::<f64>()).sum::<f64>();
    let (focus, keys) = (all("pc/core/app.focus"), all("pc/core/input.activity"));
    t.tidy(now).unwrap();
    t.tidy(now).unwrap();
    let t = Tracks::open(&f.0, "pc");
    let l = t.read("pc/core/app.focus", 0, now, now);
    // Thirty days, and the one that is pinned.
    assert_eq!(l.len(), 31, "{:?}", l.iter().map(|r| (now - r.t) / DAY).collect::<Vec<_>>());
    // Two days, and the same.
    assert_eq!(t.read("pc/core/input.activity", 0, now, now).len(), 3);
    assert!(f.0.join("pc/core/app.focus/2026-11.jsonl.zst").exists() && !f.0.join("pc/core/app.focus/2026-11.jsonl").exists());
    // The hours outlive the records.
    let all = |k: &str| t.hours(k, 0, now, now).iter().map(|h| h.v.values().sum::<f64>()).sum::<f64>();
    assert_eq!((all("pc/core/app.focus"), all("pc/core/input.activity")), (focus, keys));
    // A packed month can still be written into.
    t.add("core", "app.focus", Rec::new(at("2026-11-25T03:00:00Z"), 0, app("Mail")), None).unwrap();
    assert_eq!(t.read("pc/core/app.focus", at("2026-11-25T02:00:00Z"), at("2026-11-25T04:00:00Z"), now).iter().filter(|r| r.what("app") == "Mail").count(), 1);
}
