//! What trakore notes down about this device while Umodo runs, and what apps ask of it: `track.read`, `track.add` and so on.

use crate::core::Core;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use trakore::{HOUR, KINDS, MINUTE, Rec, Rules, SECOND, Tracks};
use umodo_formats::types::common::Head;
use umodo_formats::types::track::{Shape, TrackHead};
use umodo_host::{SetBy, Setting, ToApp};

/// The window in front is another one, or has another title: when, the program, the title.
type Front = (i64, String, String);

#[derive(Default)]
pub struct Recorder {
    to: Mutex<Option<Sender<Front>>>,
    /// Since the last minute.
    pub keys: AtomicU32,
    pub clicks: AtomicU32,
    pub turns: AtomicU32,
    /// Nothing is noted down until then. The largest number: until somebody says otherwise.
    paused: AtomicI64,
    pub on: AtomicBool,
    /// Apps that have asked for something about tracks: they want to hear of what is new.
    asked: Mutex<BTreeSet<String>>,
}

impl Recorder {
    /// Told by the system's side.
    pub fn front(&self, app: &str, title: &str) {
        if let Some(t) = &*self.to.lock().unwrap() {
            let _ = t.send((umodo_formats::time::now(), app.into(), title.into()));
        }
    }
}

pub fn settings() -> Vec<Setting> {
    let keep = SetBy::Choice(["always", "days 365", "days 90", "days 30", "summary", "memory", "never"].map(String::from).to_vec());
    let mut l: Vec<Setting> = KINDS.iter().filter(|k| k.group == "Devices" || k.group == "Health" && k.name.starts_with("body.")).map(|k| {
        Setting::new(if k.group == "Devices" { "What is noted down" } else { "Health" }, k.name, k.title, &format!("{} \"Summary\" keeps how much there was in each hour, \"memory\" only what holds now.", k.about), keep.clone(), "always")
    }).collect();
    l.extend([
        Setting::new("What is left out", "without-apps", "Programs", "Nothing is noted down while one of these is in front. Separated by commas.", SetBy::Text, "keepass, keepassxc, 1password, bitwarden"),
        Setting::new("What is left out", "without-titles", "Words in titles", "Windows whose titles have one of these, such as private windows of a browser.", SetBy::Text, "inprivate, incognito, private browsing"),
        Setting::new("What is left out", "without-sites", "Sites", "Pages of these sites. Separated by commas.", SetBy::Text, ""),
        Setting::new("What is left out", "without-folders", "Folders", "Documents in these folders. Separated by commas.", SetBy::Text, ""),
        Setting::new("Recording", "away", "Away after", "Without keys and mouse for so long, nobody is there.", SetBy::Number { min: 1.0, max: 60.0, step: 1.0, unit: "min".into() }, 3),
        Setting::new("Recording", "on", "Track this device", "Which program is in front, whether somebody is there, how much is typed and clicked.", SetBy::Switch, true),
    ]);
    l
}

/// How people call a program: "Blender" for "blender.exe".
pub fn program(app: &str) -> String {
    let low = app.to_lowercase();
    let stem = low.strip_suffix(".exe").unwrap_or(&low);
    let known = [("msedge", "Edge"), ("winword", "Word"), ("excel", "Excel"), ("powerpnt", "PowerPoint"), ("code", "VS Code"), ("afterfx", "After Effects"), ("windowsterminal", "Terminal"), ("devenv", "Visual Studio"), ("explorer", "Windows Explorer"), ("firefox", "Firefox"), ("chrome", "Chrome"), ("adobe premiere pro", "Premiere Pro"), ("mmc", "Management Console"), ("umodo", "Umodo")];
    if let Some(k) = known.iter().find(|k| k.0 == stem) {
        return k.1.into();
    }
    let s = app.strip_suffix(".exe").or(app.strip_suffix(".EXE")).unwrap_or(app);
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// The file that a title names with its whole path, as Blender does: "* scene.blend [C:\Work\scene.blend] - Blender".
fn document(title: &str) -> Option<String> {
    let at = title.char_indices().zip(title.chars().skip(1).chain([' '])).zip(title.chars().skip(2).chain([' ', ' '])).find(|(((_, a), b), c)| a.is_ascii_alphabetic() && *b == ':' && matches!(c, '\\' | '/')).map(|(((n, _), _), _)| n);
    let at = at.or_else(|| title.find("[/").map(|n| n + 1))?;
    let rest = &title[at..];
    let end = rest.find([']', '|', '"', '*', '<', '>']).or_else(|| rest.find(" - ")).unwrap_or(rest.len());
    let p = rest[..end].trim().replace('\\', "/");
    p.rsplit('/').next().is_some_and(|n| n.contains('.')).then_some(p)
}

impl Core {
    pub(crate) fn track_rules(&self) {
        let v = self.settings.json("trakore");
        let r = Rules::read(v.as_object().unwrap_or(&Map::new()));
        let mut old = self.tracks.rules.write().unwrap();
        if *old != r {
            *old = r;
        }
    }

    /// Says to the apps that read tracks that there is something new in them. `from`: everything before that moment is as it was.
    fn tracks_new(&self, track: &str, from: Option<i64>) {
        let (t, to) = (track.to_string(), self.recorder_of_tracks.asked.lock().unwrap().clone());
        if to.is_empty() {
            return;
        }
        self.window(move |s| {
            for app in to.iter().filter(|a| s.apps.running.contains_key(*a)).cloned().collect::<Vec<_>>() {
                s.apps.say(&app, ToApp::Event { name: "tracks".into(), with: json!({"track": t, "from": from}) });
            }
        });
    }

    pub fn tracking_paused(&self) -> Option<i64> {
        let p = self.recorder_of_tracks.paused.load(Relaxed);
        (p > self.now().at).then_some(p)
    }

    /// Notes down what happens on this device, until Umodo ends. Installations that stand still in time don't.
    pub fn track(self: &Arc<Core>) {
        if self.stands_at().is_some() || self.recorder_of_tracks.on.swap(true, Relaxed) {
            return;
        }
        let (to, from) = channel::<Front>();
        *self.recorder_of_tracks.to.lock().unwrap() = Some(to);
        let c = self.clone();
        std::thread::Builder::new().name("tracks".into()).spawn(move || Watch::new(c).go(from)).ok();
    }

    /// Ends what still lasts: nobody knows what happens from here on.
    pub(crate) fn track_no_more(&self) {
        *self.recorder_of_tracks.to.lock().unwrap() = None;
        if self.recorder_of_tracks.on.swap(false, Relaxed) {
            end_states(&self.tracks, umodo_formats::time::now());
        }
    }
}

/// Closes the states of this device's own recording that still hold.
fn end_states(t: &Tracks, at: i64) {
    for a in t.all().into_iter().filter(|a| a.device() == t.device && a.source() == "core" && a.shape == Shape::State) {
        let Some(last) = t.read(&a.track, at - 40 * trakore::DAY, at.max(1), at + 1).into_iter().last() else { continue };
        if last.end() > at {
            let _ = t.add("core", &a.kind, Rec::new(at.max(last.t + 1), 0, Value::Null), None);
        }
    }
}

struct Watch {
    core: Arc<Core>,
    /// What was written last for the program in front, and whether somebody was there.
    front: Value,
    there: Option<bool>,
    last: (String, String),
    minute: i64,
    hour: i64,
    looked: i64,
    /// When the last record of each state begins.
    states: BTreeMap<&'static str, i64>,
    /// When apps were told of new records last, and since when there are some that they don't know of.
    told: i64,
    news: Option<i64>,
}

/// Apps aren't told of new records more often than that: some programs change their titles all the time.
const TELLS: i64 = 2 * SECOND;

impl Watch {
    fn new(core: Arc<Core>) -> Watch {
        Watch { core, front: Value::Null, there: None, last: Default::default(), minute: 0, hour: 0, looked: 0, states: Default::default(), told: 0, news: None }
    }

    fn alive(&self) -> std::path::PathBuf {
        self.core.home.local("cache").join("trakore-alive")
    }

    fn go(mut self, from: std::sync::mpsc::Receiver<Front>) {
        // Umodo didn't end in peace: what lasted then ended when it was seen last.
        if let Some(t) = std::fs::read_to_string(self.alive()).ok().and_then(|s| s.trim().parse::<i64>().ok()) {
            end_states(&self.core.tracks, t);
        }
        if let Some(w) = self.core.sys.front() {
            self.last = (w.app, w.title);
        }
        loop {
            let at = match from.recv_timeout(Duration::from_secs(1)) {
                Ok((t, app, title)) => {
                    self.last = (app, title);
                    t
                }
                Err(RecvTimeoutError::Timeout) => umodo_formats::time::now(),
                Err(_) => {
                    let _ = std::fs::remove_file(self.alive());
                    return;
                }
            };
            if let Some(from) = self.look(at) {
                self.core.tracks_new("", Some(from));
            }
        }
    }

    /// Something is so from a moment on. What was so before ends with that, so it can't be earlier: who goes away a minute after the
    /// last key was pressed ends what has come to the front since then too.
    fn state(&mut self, kind: &'static str, at: i64, now: i64, v: Value) {
        let t = &self.core.tracks;
        let last = *self.states.entry(kind).or_insert_with(|| t.read(&format!("{}/core/{kind}", t.device), now - 40 * trakore::DAY, now.max(1), now + 1).last().map_or(0, |r| if r.end() > now { r.t } else { r.end() }));
        let at = at.max(last + 1);
        self.states.insert(kind, at);
        self.note(kind, Rec::new(at, 0, v));
    }

    fn note(&mut self, kind: &str, r: Rec) {
        self.core.whiles.heard_track(kind);
        self.news = Some(self.news.map_or(r.t, |n| n.min(r.t)));
        let main = trakore::known(kind).map_or("", |k| k.main);
        let v = match &r.v { Value::Bool(b) => json!(b), Value::Null => Value::Null, _ => json!(r.what(main)) };
        self.core.world.write().unwrap().tracks.insert(kind.into(), v);
        if let Err(e) = self.core.tracks.add("core", kind, r, None) {
            eprintln!("trakore: {e}");
        }
    }

    /// Notes down what is different. Some: from that moment on there are new records, and it is time to say so.
    fn look(&mut self, now: i64) -> Option<i64> {
        let c = self.core.clone();
        if now / SECOND != self.looked / SECOND {
            c.track_rules();
        }
        self.looked = now;
        let off = !c.settings.is_on("trakore", "on") || c.tracking_paused().is_some();
        let idle = c.sys.idle().map_or(0, |d| d.as_micros() as i64);
        let away = (c.settings.get("trakore", "away").as_f64().unwrap_or(3.0).max(1.0) * MINUTE as f64) as i64;
        let there = idle < away;
        let since = if there { now } else { now - idle };
        let (app, title) = self.last.clone();
        let doc = document(&title).unwrap_or_default();
        let front = if off || !there || app.is_empty() || c.tracks.rules.read().unwrap().leaves_out(&app, &title, &doc, "") {
            Value::Null
        } else {
            let mut m = json!({"app": program(&app), "program": app, "title": title});
            if !doc.is_empty() {
                m["document"] = json!(doc);
            }
            m
        };
        let now_there = if off { None } else { Some(there) };
        if front != self.front {
            self.state("app.focus", if front.is_null() { since } else { now }, now, front.clone());
            self.front = front;
        }
        if now_there != self.there {
            self.state("device.active", since, now, now_there.map_or(Value::Null, |t| json!(t)));
            self.there = now_there;
            c.triggers.look(&c);
        }
        if now / MINUTE != self.minute {
            let r = &c.recorder_of_tracks;
            let (k, l, t) = (r.keys.swap(0, Relaxed), r.clicks.swap(0, Relaxed), r.turns.swap(0, Relaxed));
            if self.minute != 0 && !off && k + l + t > 0 {
                self.note("input.activity", Rec::new(self.minute * MINUTE, MINUTE, json!({"keys": k, "clicks": l, "turns": t})));
            }
            self.minute = now / MINUTE;
            let _ = std::fs::write(self.alive(), now.to_string());
        }
        if now / HOUR != self.hour {
            self.hour = now / HOUR;
            if let Err(e) = c.tracks.tidy(now) {
                eprintln!("trakore: {e}");
            }
        }
        if (now - self.told).abs() < TELLS {
            return None;
        }
        let from = self.news.take()?;
        self.told = now;
        Some(from)
    }
}

/// `track.*`: what apps ask for.
pub fn serve(core: &Arc<Core>, who: &str, what: &str, with: Value) -> Result<Value, String> {
    if !who.is_empty() {
        let mut l = core.recorder_of_tracks.asked.lock().unwrap();
        if !l.contains(who) {
            l.insert(who.into());
        }
    }
    let t = &core.tracks;
    let now = core.now().at;
    let text = |k: &str| with[k].as_str().unwrap_or("").to_string();
    let number = |k: &str| with[k].as_i64();
    let (from, to) = (number("from").unwrap_or(0), number("to").unwrap_or(now));
    let named = |k: &str| -> Vec<String> {
        let mut l: Vec<String> = with[k].as_array().into_iter().flatten().filter_map(Value::as_str).flat_map(|w| t.meant(w)).collect();
        l.sort();
        l.dedup();
        l
    };
    let rec = || Rec { t: number("t").unwrap_or(now), d: number("d").unwrap_or(0), v: with["v"].clone(), by: with["by"].as_str().map(String::from) };
    Ok(match what {
        "track.all" => json!(t.all().iter().map(|a| a.json()).collect::<Vec<_>>()),
        "track.device" => json!(t.device),
        "track.read" => Value::Object(named("tracks").into_iter().map(|n| { let l = t.read(&n, from, to, now); (n, json!(l.iter().map(Rec::json).collect::<Vec<_>>())) }).collect()),
        "track.hours" => Value::Object(named("tracks").into_iter().map(|n| { let l = t.hours(&n, from, to, now); (n, json!(l.iter().map(|h| json!([h.t, h.v])).collect::<Vec<_>>())) }).collect()),
        "track.state" => {
            let k = text("kind");
            let last = t.state(&k).or_else(|| t.meant(&k).iter().filter_map(|n| t.read(n, now - 40 * trakore::DAY, now, now).into_iter().last()).max_by_key(|r| r.t));
            last.map_or(Value::Null, |r| r.json())
        }
        "track.add" => {
            let head = TrackHead {
                head: Head { title: with["title"].as_str().map(String::from), icon: with["icon"].as_str().map(String::from), ..Default::default() },
                shape: serde_json::from_value(with["shape"].clone()).ok(),
                unit: with["unit"].as_str().map(String::from),
                ..Default::default()
            };
            let mut l = vec![];
            for r in with["records"].as_array().map(|a| a.iter().filter_map(Rec::of_json).collect()).unwrap_or_else(|| vec![rec()]) {
                l.push(json!(t.add(who, &text("kind"), r, Some(&head))?));
            }
            core.whiles.changed_track(&text("kind"));
            core.tracks_new(&text("kind"), None);
            if with["records"].is_array() { Value::Array(l) } else { l.pop().unwrap_or_default() }
        }
        "track.put" | "track.drop" => {
            let at = number("at").ok_or("Which record? `at` says when it began")?;
            let n = t.put(&text("track"), at, (what == "track.put").then(rec))?;
            core.whiles.changed_track(text("track").rsplit('/').next().unwrap_or(""));
            core.tracks_new(&text("track"), None);
            json!(n)
        }
        "track.alter" => {
            t.alter(&text("track"), |h| {
                for (k, to) in [("title", &mut h.head.title), ("icon", &mut h.head.icon)] {
                    if let Some(s) = with[k].as_str() {
                        *to = Some(s.into());
                    }
                }
            })?;
            core.whiles.changed_track(text("track").rsplit('/').next().unwrap_or(""));
            core.tracks_new(&text("track"), None);
            Value::Null
        }
        "track.forget" => {
            let n = t.forget(&named("tracks"), from, to, now)?;
            t.look();
            core.whiles.changed_track("");
            core.tracks_new("", None);
            json!(n)
        }
        "track.pause" => {
            // `until` as a moment; true: until somebody goes on; null: it goes on.
            let until = match &with["until"] { Value::Bool(true) => i64::MAX, v => v.as_i64().unwrap_or(0) };
            core.recorder_of_tracks.paused.store(until, Relaxed);
            core.say_what_holds();
            core.tracks_new("", None);
            Value::Null
        }
        "track.paused" => json!(core.tracking_paused()),
        "track.pin" => { t.pin(&text("name"), from, to)?; Value::Null }
        "track.unpin" => { t.unpin(&text("name"))?; Value::Null }
        o => return Err(format!("There is no service \"{o}\"")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::Sys;
    use crate::Home;

    /// Somebody who last touched a key so long ago.
    #[derive(Default)]
    struct Person(AtomicI64);
    impl Sys for Person {
        fn idle(&self) -> Option<Duration> {
            Some(Duration::from_micros(self.0.load(Relaxed) as u64))
        }
    }

    /// A watch that nobody else tells anything. Times are seconds after the beginning.
    struct Try {
        root: std::path::PathBuf,
        who: Arc<Person>,
        w: Watch,
    }

    const BEGIN: i64 = 1_790_000_000 * SECOND;

    impl Try {
        fn new(name: &str) -> Try {
            let root = std::env::temp_dir().join(format!("umodo-tracks-{name}-test-{}", std::process::id()));
            std::fs::create_dir_all(root.join("your-stuff")).unwrap();
            std::fs::write(root.join("umodo.json"), "{\"umodo\":\"main/1\"}").unwrap();
            let who = Arc::new(Person::default());
            let core = Core::open(Home::open(&root).unwrap(), who.clone(), vec![]);
            Try { w: Watch::new(core), root, who }
        }

        /// So many seconds after the beginning, a window is in front, and the last key was pressed a while ago.
        fn at(&mut self, s: f64, app: &str, title: &str, idle: f64) -> Option<f64> {
            self.w.last = (app.into(), title.into());
            self.who.0.store((idle * SECOND as f64) as i64, Relaxed);
            self.w.look(BEGIN + (s * SECOND as f64) as i64).map(|t| (t - BEGIN) as f64 / SECOND as f64)
        }

        /// When something began, and for how long it was so.
        fn records(&self, kind: &str) -> Vec<(i64, i64, String)> {
            let t = &self.w.core.tracks;
            let to = BEGIN + HOUR;
            t.read(&format!("{}/core/{kind}", t.device), BEGIN - HOUR, to, to).into_iter().map(|r| ((r.t - BEGIN) / SECOND, r.d / SECOND, r.v["app"].as_str().map_or(r.v.to_string(), String::from))).collect()
        }
    }

    impl Drop for Try {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn whoever_goes_away_ends_what_came_last() {
        let mut t = Try::new("away");
        t.at(0.0, "blender.exe", "scene", 0.0);
        // A window comes by itself five seconds after the last key, and nobody is there any more.
        t.at(10.0, "explorer.exe", "Downloads", 5.0);
        t.at(100.0, "explorer.exe", "Downloads", 95.0);
        t.at(190.0, "explorer.exe", "Downloads", 185.0);
        let is = |t: i64, d: i64, v: &str| (t, d, v.to_string());
        assert_eq!(t.records("app.focus"), [is(0, 10, "Blender"), is(10, 0, "Windows Explorer")]);
        assert_eq!(t.records("device.active"), [is(0, 5, "true"), is(5, 3595, "false")]);
        // Somebody moves the mouse for a moment: what the system says about that can be a little older than the look.
        t.at(1000.0, "explorer.exe", "Downloads", 0.4);
        t.at(1180.0, "explorer.exe", "Downloads", 180.4);
        assert_eq!(t.records("app.focus")[2..], [is(1000, 0, "Windows Explorer")]);
        assert_eq!(t.records("device.active")[1..], [is(5, 995, "false"), is(1000, 0, "true"), is(1000, 2599, "false")]);
        // So it is after a new start, when the last key is older than the end of what was written down before it.
        let core = t.w.core.clone();
        end_states(&core.tracks, BEGIN + 1190 * SECOND);
        t.w = Watch::new(core);
        t.at(1200.0, "explorer.exe", "Downloads", 200.4);
        assert_eq!(t.records("device.active")[3..], [is(1000, 189, "false"), is(1190, 2409, "false")]);
    }

    #[test]
    fn apps_hear_of_everything_that_is_new() {
        let mut t = Try::new("news");
        assert_eq!(t.at(0.0, "blender.exe", "scene", 0.0), Some(0.0));
        // There is a look every second, and one whenever a window comes to the front.
        let heard: Vec<(f64, f64)> = (1..=12).map(|n| n as f64 / 2.0).filter_map(|s| Some((s, t.at(s, "code.exe", &format!("{s}"), 0.0)?))).collect();
        assert_eq!(heard, [(2.0, 0.5), (4.0, 2.5), (6.0, 4.5)], "not with each of them, but of all of them");
        // What comes right after they were told is told with one of the next looks, though nothing else happens.
        assert_eq!(t.at(6.3, "blender.exe", "scene", 0.0), None);
        assert_eq!(t.at(7.3, "blender.exe", "scene", 0.0), None);
        assert_eq!(t.at(8.3, "blender.exe", "scene", 0.0), Some(6.3));
        // And nothing if nothing is new, until the minute is over in which something was typed.
        assert!((9..40).all(|s| t.at(s as f64, "blender.exe", "scene", 0.0).is_none()));
        // An end that lies in the past is new from there on.
        assert_eq!(t.at(250.0, "blender.exe", "scene", 200.0), Some(50.0));
    }

    #[test]
    fn names() {
        assert_eq!(program("blender.exe"), "Blender");
        assert_eq!(program("AfterFX.exe"), "After Effects");
        assert_eq!(document("* scene.blend [C:\\Work\\Harbor\\scene.blend] - Blender 5.2").as_deref(), Some("C:/Work/Harbor/scene.blend"));
        assert_eq!(document("C:\\Work\\a.txt - Notepad++").as_deref(), Some("C:/Work/a.txt"));
        assert_eq!(document("Trip to Lisbon - Page"), None);
    }
}
