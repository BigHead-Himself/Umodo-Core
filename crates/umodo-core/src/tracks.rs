//! What trakore notes down about this device while Umodo runs, and what apps ask of it: `track.read`, `track.add` and so on.

use crate::core::Core;
use serde_json::{Map, Value, json};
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

    /// Says to all apps that there is something new in tracks. `from`: everything before that moment is as it was.
    fn tracks_new(&self, track: &str, from: Option<i64>) {
        let t = track.to_string();
        self.window(move |s| s.apps.say_all(&ToApp::Event { name: "tracks".into(), with: json!({"track": t, "from": from}) }));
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
    told: i64,
}

impl Watch {
    fn new(core: Arc<Core>) -> Watch {
        Watch { core, front: Value::Null, there: None, last: Default::default(), minute: 0, hour: 0, told: 0 }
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
            self.look(at);
        }
    }

    fn note(&self, kind: &str, r: Rec) {
        let main = trakore::known(kind).map_or("", |k| k.main);
        let v = match &r.v { Value::Bool(b) => json!(b), Value::Null => Value::Null, _ => json!(r.what(main)) };
        self.core.world.write().unwrap().tracks.insert(kind.into(), v);
        if let Err(e) = self.core.tracks.add("core", kind, r, None) {
            eprintln!("trakore: {e}");
        }
    }

    fn look(&mut self, now: i64) {
        let c = self.core.clone();
        if now / SECOND != self.told / SECOND {
            c.track_rules();
        }
        let off = !c.settings.is_on("trakore", "on") || c.tracking_paused().is_some();
        let idle = c.sys.idle().map_or(0, |d| d.as_micros() as i64);
        let away = (c.settings.get("trakore", "away").as_f64().unwrap_or(3.0).max(1.0) * MINUTE as f64) as i64;
        let there = idle < away;
        let was = self.front.clone();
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
        if front != was {
            self.note("app.focus", Rec::new(if front.is_null() { since } else { now }, 0, front.clone()));
            self.front = front;
        }
        if now_there != self.there {
            self.note("device.active", Rec::new(since, 0, now_there.map_or(Value::Null, |t| json!(t))));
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
        if self.front != was && now - self.told > 2 * SECOND {
            c.tracks_new("app.focus", Some(self.told));
        }
        self.told = now;
    }
}

/// `track.*`: what apps ask for.
pub fn serve(core: &Arc<Core>, who: &str, what: &str, with: Value) -> Result<Value, String> {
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
            core.tracks_new(&text("kind"), None);
            if with["records"].is_array() { Value::Array(l) } else { l.pop().unwrap_or_default() }
        }
        "track.put" | "track.drop" => {
            let at = number("at").ok_or("Which record? `at` says when it began")?;
            let n = t.put(&text("track"), at, (what == "track.put").then(rec))?;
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
            core.tracks_new(&text("track"), None);
            Value::Null
        }
        "track.forget" => {
            let n = t.forget(&named("tracks"), from, to, now)?;
            t.look();
            core.tracks_new("", None);
            json!(n)
        }
        "track.pause" => {
            // `until` as a moment; true: until somebody goes on; null: it goes on.
            let until = match &with["until"] { Value::Bool(true) => i64::MAX, v => v.as_i64().unwrap_or(0) };
            core.recorder_of_tracks.paused.store(until, Relaxed);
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

    #[test]
    fn names() {
        assert_eq!(program("blender.exe"), "Blender");
        assert_eq!(program("AfterFX.exe"), "After Effects");
        assert_eq!(document("* scene.blend [C:\\Work\\Harbor\\scene.blend] - Blender 5.2").as_deref(), Some("C:/Work/Harbor/scene.blend"));
        assert_eq!(document("C:\\Work\\a.txt - Notepad++").as_deref(), Some("C:/Work/a.txt"));
        assert_eq!(document("Trip to Lisbon - Page"), None);
    }
}
