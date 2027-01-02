//! Settings: what can be set, as each app declares it, and what was set, a file for each app. A value counts on all devices, or
//! only on one of them: then it stands under `when`, with the name of that device. What was set before stays known: beside each
//! file lies its history, as beside everything else that people change.

use crate::home::Home;
use bindcore::context::SYSTEM;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use umodo_formats::doc::{File, NotRead};
use umodo_formats::history::{self, History, bare};
use umodo_formats::types::common::{Head, OneOrMany};
use umodo_formats::types::own::{SetWhen, Settings as Doc};
use umodo_formats::types::run::Holds;
use umodo_formats::types::track::{Moment, Record};
use umodo_host::Setting;

/// Whoever changes settings in Umodo's windows.
pub const USER: &str = "user";
/// Whoever wrote into a file without telling Umodo.
pub const UNKNOWN: &str = "unknown";

/// A slider that is dragged is one step in the history. It is over when nothing has changed for so long.
const STILL: Duration = Duration::from_millis(1500);
/// So many steps stay known for each file.
const STEPS: usize = 3000;

/// What a setting was on this device, and since when.
#[derive(Clone, Debug, PartialEq)]
pub struct Was {
    /// Nothing: as it was at first.
    pub value: Option<Value>,
    /// Microseconds since 1970.
    pub t: i64,
    /// [`USER`], "app:mindoo", "doo", [`UNKNOWN`].
    pub by: String,
    /// The device that it was changed on.
    pub device: String,
}

/// What is set for one app.
#[derive(Clone, Debug, Default, PartialEq)]
struct Set {
    all: Map<String, Value>,
    /// What somebody has written into the file for systems like this one.
    system: Map<String, Value>,
    devices: BTreeMap<String, Map<String, Value>>,
    /// Why the file can't be read. What could be read last counts until then.
    trouble: Option<String>,
    /// How long the file is, and when it was written.
    seen: Option<(u64, i64)>,
}

impl Set {
    fn of(d: &Doc) -> Set {
        let mut s = Set { all: d.set.clone(), ..Default::default() };
        for w in &d.when {
            // Conditions that come and go, such as the program in front, are for hotkeys and menus.
            if (Holds { system: None, device: None, ..w.when.clone() }) != Holds::default() || !w.when.system.as_ref().is_none_or(|s| s.all().iter().any(|s| s.eq_ignore_ascii_case(SYSTEM))) {
                continue;
            }
            let more = || w.set.iter().map(|(k, v)| (k.clone(), v.clone()));
            match &w.when.device {
                Some(l) => l.all().iter().for_each(|d| s.devices.entry(d.clone()).or_default().extend(more())),
                None => s.system.extend(more()),
            }
        }
        s
    }

    /// What counts on a device.
    fn get(&self, device: &str, name: &str) -> Option<&Value> {
        self.devices.get(device).and_then(|m| m.get(name)).or_else(|| self.system.get(name)).or_else(|| self.all.get(name))
    }

    fn names(&self) -> BTreeSet<&String> {
        self.all.keys().chain(self.system.keys()).chain(self.devices.values().flat_map(|m| m.keys())).collect()
    }
}

/// What a setting was for all devices, and for this one alone.
type Old = (Option<Value>, Option<Value>);

/// What can be taken back.
struct Back {
    app: String,
    name: String,
    was: Old,
    /// It was only about the value, not about where it counts.
    value: bool,
    last: Instant,
}

/// A change that isn't in the history yet, since it may go on.
struct Step {
    app: String,
    name: String,
    by: String,
    /// What was in the file before it, and what is in it now.
    before: Value,
    now: Value,
    history: History,
    last: Instant,
}

type Follow = Box<dyn Fn(&str, &str, &str) + Send + Sync>;

#[derive(Default)]
pub struct Settings {
    folder: PathBuf,
    /// Where this device keeps the last version of each file that was right.
    right: PathBuf,
    /// The name of this device.
    device: String,
    defs: RwLock<Vec<(String, String, Setting)>>,
    set: RwLock<BTreeMap<String, Set>>,
    undo: Mutex<Vec<Back>>,
    step: Mutex<Option<Step>>,
    /// What those were when their app started that only count from the next start on.
    began: RwLock<HashMap<(String, String), Value>>,
    follow: OnceLock<Follow>,
    /// Counts up with every change.
    pub mark: AtomicU64,
}

impl Settings {
    pub fn open(h: &Home) -> Settings {
        let s = Settings { folder: h.settings_folder(), right: h.local("settings").join("valid"), device: h.device_name(), ..Default::default() };
        s.reload();
        s
    }

    /// From now on, `f` is told the app and the name of whatever changes, wherever it is changed, and who did it, if somebody
    /// did it in Umodo. The first two are empty if it is something that this device doesn't go by.
    pub fn on_change(&self, f: impl Fn(&str, &str, &str) + Send + Sync + 'static) {
        let _ = self.follow.set(Box::new(f));
    }

    pub fn path(&self, app: &str) -> PathBuf {
        self.folder.join(format!("{app}.json"))
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    /// Reads all files again.
    pub fn reload(&self) {
        self.read(false);
    }

    /// Reads the files that somebody has written in without Umodo.
    pub fn look(&self) {
        self.read(true);
    }

    fn read(&self, only_new: bool) {
        let mut new = BTreeMap::new();
        for e in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let app = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let seen = size(&p);
            let had = self.set.read().unwrap().get(&app).cloned();
            if only_new && had.as_ref().is_some_and(|s| s.seen == seen) {
                new.insert(app, had.unwrap());
                continue;
            }
            let s = match right(&p) {
                Ok(f) => {
                    self.keep(&app, &f);
                    Set::of(&f.data)
                }
                // One with a mistake in it changes nothing. If it was there before Umodo started, what this device kept counts.
                Err(e) => Set { trouble: Some(e), ..had.unwrap_or_else(|| last(&p, &self.right).map(|d| Set::of(&d)).unwrap_or_default()) },
            };
            new.insert(app, Set { seen, ..s });
        }
        let old = std::mem::replace(&mut *self.set.write().unwrap(), new.clone());
        if old == new {
            return;
        }
        self.mark.fetch_add(1, Ordering::Relaxed);
        let none = Set::default();
        for app in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
            let (a, b) = (old.get(app).unwrap_or(&none), new.get(app).unwrap_or(&none));
            for n in a.names().into_iter().chain(b.names()).collect::<BTreeSet<_>>() {
                if a.get(&self.device, n) != b.get(&self.device, n) {
                    self.tell(app, n, "");
                }
            }
        }
        // What other devices have shows too.
        self.tell("", "", "");
    }

    /// Keeps a version that is right, for the day when the file isn't.
    fn keep(&self, app: &str, f: &File<Doc>) {
        let (p, text) = (self.right.join(format!("{app}.json")), f.text());
        if std::fs::read_to_string(&p).ok().as_ref() != Some(&text) && let Err(e) = umodo_formats::disk::write(&p, &text) {
            eprintln!("{e}");
        }
    }

    fn tell(&self, app: &str, name: &str, by: &str) {
        if let Some(f) = self.follow.get() {
            f(app, name, by);
        }
    }

    /// Why the file of an app can't be read, if so.
    pub fn trouble(&self, app: &str) -> Option<String> {
        self.set.read().unwrap().get(app)?.trouble.clone()
    }

    /// What an app can be set to. It starts now, with what is set.
    pub fn define(&self, app: &str, title: &str, all: Vec<Setting>) {
        let late: Vec<String> = all.iter().filter(|s| s.restart).map(|s| s.name.clone()).collect();
        let mut d = self.defs.write().unwrap();
        d.retain(|x| x.0 != app);
        d.extend(all.into_iter().map(|s| (app.to_string(), title.to_string(), s)));
        drop(d);
        self.starts(app, late);
    }

    /// An app has started: what is set now counts for it.
    pub fn started(&self, app: &str) {
        let late = self.defs.read().unwrap().iter().filter(|d| d.0 == app && d.2.restart).map(|d| d.2.name.clone()).collect();
        self.starts(app, late);
    }

    fn starts(&self, app: &str, late: Vec<String>) {
        let now: Vec<_> = late.into_iter().map(|n| ((app.to_string(), n.clone()), self.get(app, &n))).collect();
        self.began.write().unwrap().extend(now);
    }

    /// Whether it was changed since its app started, and only counts from the next start on.
    pub fn waits(&self, app: &str, name: &str) -> bool {
        let began = self.began.read().unwrap().get(&(app.to_string(), name.to_string())).cloned();
        began.is_some_and(|b| b != self.get(app, name))
    }

    /// App, the app's title, and the setting.
    pub fn all(&self) -> Vec<(String, String, Setting)> {
        self.defs.read().unwrap().clone()
    }

    pub fn usual(&self, app: &str, name: &str) -> Value {
        self.defs.read().unwrap().iter().find(|d| d.0 == app && d.2.name == name).map_or(Value::Null, |d| d.2.usual.clone())
    }

    /// What somebody has set, if anything: for this device, or for all.
    pub fn own(&self, app: &str, name: &str) -> Option<Value> {
        self.set.read().unwrap().get(app)?.get(&self.device, name).cloned()
    }

    pub fn get(&self, app: &str, name: &str) -> Value {
        self.own(app, name).unwrap_or_else(|| self.usual(app, name))
    }

    pub fn is_on(&self, app: &str, name: &str) -> bool {
        self.get(app, name).as_bool().unwrap_or(false)
    }

    pub fn text(&self, app: &str, name: &str) -> String {
        self.get(app, name).as_str().unwrap_or("").to_string()
    }

    // ----- where it counts ------------------------------------------------------------------------------------------------

    fn old(&self, app: &str, name: &str) -> Old {
        let l = self.set.read().unwrap();
        let s = l.get(app);
        (s.and_then(|s| s.all.get(name)).cloned(), s.and_then(|s| s.devices.get(&self.device)?.get(name)).cloned())
    }

    /// Whether this device has a value of its own.
    pub fn is_only_here(&self, app: &str, name: &str) -> bool {
        self.old(app, name).1.is_some()
    }

    /// What it is on the devices that have nothing of their own.
    pub fn shared(&self, app: &str, name: &str) -> Value {
        self.old(app, name).0.unwrap_or_else(|| self.usual(app, name))
    }

    /// The other devices with a value of their own.
    pub fn elsewhere(&self, app: &str, name: &str) -> Vec<(String, Value)> {
        let l = self.set.read().unwrap();
        l.get(app).into_iter().flat_map(|s| &s.devices).filter(|d| *d.0 != self.device).filter_map(|(d, m)| Some((d.clone(), m.get(name)?.clone()))).collect()
    }

    /// From now on, it is as it is now only on this device; or it is again what it is on all others.
    pub fn only_here(&self, app: &str, name: &str, on: bool) -> Result<(), String> {
        let (all, _) = self.old(app, name);
        let now = self.get(app, name);
        self.put(app, name, (all, on.then_some(now)), USER)
    }

    /// Another device has nothing of its own any more.
    pub fn forget(&self, app: &str, name: &str, device: &str) -> Result<(), String> {
        self.write(app, name, USER, |d| put_in(d, device, name, None))
    }

    // ----- changing it ----------------------------------------------------------------------------------------------------

    /// Sets it at once, and keeps it: for this device if it has a value of its own, else for all. `None`: as it was at first.
    pub fn set(&self, app: &str, name: &str, v: Option<Value>) -> Result<(), String> {
        self.set_by(app, name, v, USER)
    }

    /// The same, and who does it: "app:mindoo".
    pub fn set_by(&self, app: &str, name: &str, v: Option<Value>, by: &str) -> Result<(), String> {
        let (all, here) = self.old(app, name);
        let to = match here {
            Some(_) => (all, Some(v.unwrap_or_else(|| self.usual(app, name)))),
            None => (v, None),
        };
        self.put(app, name, to, by)
    }

    fn put(&self, app: &str, name: &str, mut to: Old, by: &str) -> Result<(), String> {
        let was = self.old(app, name);
        to.0 = to.0.filter(|v| v.is_null() || *v != self.usual(app, name));
        if was == to {
            return Ok(());
        }
        let value = to.1.is_some() == was.1.is_some();
        self.bring(app, name, to, by)?;
        let mut u = self.undo.lock().unwrap();
        // A slider that is dragged is one step.
        match u.last_mut() {
            Some(l) if l.app == app && l.name == name && l.value && value && l.last.elapsed() < STILL => l.last = Instant::now(),
            _ => u.push(Back { app: app.into(), name: name.into(), was, value, last: Instant::now() }),
        }
        Ok(())
    }

    fn bring(&self, app: &str, name: &str, to: Old, by: &str) -> Result<(), String> {
        self.write(app, name, by, |d| {
            match to.0 {
                Some(v) => { d.set.insert(name.into(), v); }
                None => { d.set.shift_remove(name); }
            }
            put_in(d, &self.device, name, to.1);
        })
    }

    /// Somebody has written the whole file, in Umodo's own editor.
    pub fn save_text(&self, app: &str, text: &str) -> Result<(), String> {
        let p = self.path(app);
        let before = match right(&p) {
            Ok(f) => bare(&f.json()),
            // What was right last is in the history.
            Err(_) => History::load(&p, None).map_or_else(|_| json!({}), |h| told(&h)),
        };
        let t = history::written(&p);
        umodo_formats::disk::write(&p, text)?;
        if let Ok(f) = right(&p) {
            self.goes_on(app, "", USER, (before, t), bare(&f.json()));
        }
        self.look();
        self.calm(true);
        Ok(())
    }

    /// Changes the file of an app. One with a mistake in it stays as it is: somebody is writing in it, and wants to keep that.
    fn write(&self, app: &str, name: &str, by: &str, f: impl FnOnce(&mut Doc)) -> Result<(), String> {
        let p = self.path(app);
        let there = p.exists();
        let mut file = match there {
            true => right(&p).map_err(|e| format!("Nothing can be set while there is a mistake in {app}.json, {e}"))?,
            false => File::new(Doc { head: Head::new("settings", 1), of: app.into(), set: Map::new(), when: vec![] }),
        };
        let before = if there { bare(&file.json()) } else { json!({}) };
        f(&mut file.data);
        if bare(&file.json()) == before {
            return Ok(());
        }
        let t = history::written(&p);
        file.save(&p)?;
        self.goes_on(app, name, by, (before, t), bare(&file.json()));
        let new = Set { seen: size(&p), ..Set::of(&file.data) };
        let was = self.own(app, name);
        self.set.write().unwrap().insert(app.into(), new);
        self.mark.fetch_add(1, Ordering::Relaxed);
        let same = was == self.own(app, name);
        self.tell(if same { "" } else { app }, if same { "" } else { name }, by);
        Ok(())
    }

    /// Takes the last change back: which one it was.
    pub fn undo(&self) -> Option<(String, String)> {
        let b = self.undo.lock().unwrap().pop()?;
        self.bring(&b.app, &b.name, b.was, USER).ok()?;
        Some((b.app, b.name))
    }

    // ----- what it was before ---------------------------------------------------------------------------------------------

    /// A change was saved: it belongs to the one before it, or a new step begins. With what was in the file before it goes when
    /// that was written.
    fn goes_on(&self, app: &str, name: &str, by: &str, (before, t): (Value, Option<i64>), now: Value) {
        let mut step = self.step.lock().unwrap();
        if let Some(s) = &mut *step && s.app == app && s.name == name && s.by == by && s.now == before && s.last.elapsed() < STILL {
            (s.now, s.last) = (now, Instant::now());
            return;
        }
        if let Some(s) = step.take() {
            self.note(s);
        }
        // A history that can't be read isn't written over.
        let Ok(mut history) = History::load(&self.path(app), None) else { return };
        catch_up(&mut history, t, &before);
        *step = Some(Step { app: app.into(), name: name.into(), by: by.into(), before, now, history, last: Instant::now() });
    }

    /// The history with this step in it, as far as it has come.
    fn with(&self, s: &Step) -> History {
        let mut h = s.history.clone();
        if let Some(r) = h.note(&s.before, &s.now, &s.by, "set", format!("set {}", s.name).trim()) {
            r.device = Some(self.device.clone());
        }
        h
    }

    fn note(&self, s: Step) {
        let p = self.path(&s.app);
        if let Ok(f) = right(&p) {
            self.keep(&s.app, &f);
        }
        let mut h = self.with(&s);
        shorten(&mut h);
        if let Err(e) = h.save(&p) {
            eprintln!("{}: {e}", p.display());
        }
    }

    /// Writes the last step down once nothing has changed for a while, or at once.
    pub fn calm(&self, at_once: bool) {
        let mut step = self.step.lock().unwrap();
        if step.as_ref().is_some_and(|s| at_once || s.last.elapsed() >= STILL) && let Some(s) = step.take() {
            self.note(s);
        }
    }

    /// What it was on this device, from the newest value, which is the one that counts now, to the oldest that is known.
    pub fn past(&self, app: &str, name: &str) -> Vec<Was> {
        let p = self.path(app);
        // What is still going on isn't written down yet.
        let going = self.step.lock().unwrap().as_ref().filter(|s| s.app == app).map(|s| self.with(s));
        let all_there = going.is_none();
        let Ok(mut h) = going.map_or_else(|| History::load(&p, None), Ok) else { return vec![] };
        if let Ok(f) = right(&p) && catch_up(&mut h, history::written(&p), &bare(&f.json())) && all_there {
            let _ = h.save(&p);
        }
        // Only steps that say something about it need to be looked at in full.
        let last = name.rsplit('/').next().unwrap_or(name);
        let about = |s: &Record| s.changes.iter().any(|c| c.added.is_some() || c.removed.is_some() || c.was.keys().chain(c.now.keys()).any(|k| !k.starts_with("set/") || k.contains(last)));
        let (mut v, mut out) = (json!({}), Vec::<Was>::new());
        let first = Was { value: None, t: 0, by: String::new(), device: String::new() };
        let usual = self.usual(app, name);
        let same = |a: &Option<Value>, b: &Option<Value>| a.as_ref().unwrap_or(&usual) == b.as_ref().unwrap_or(&usual);
        for s in &h.steps {
            history::apply(&mut v, &s.changes);
            if !about(s) {
                continue;
            }
            let now = counts(&v, name, &self.device);
            if !same(out.last().map_or(&first.value, |w| &w.value), &now) {
                if out.is_empty() {
                    out.push(first.clone());
                }
                out.push(Was { value: now, t: s.t.micros().unwrap_or(0), by: s.by.clone().unwrap_or_default(), device: s.device.clone().unwrap_or_default() });
            }
        }
        out.reverse();
        out
    }

    pub fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }

    pub fn json(&self, app: &str) -> Value {
        let mut m = Map::new();
        for (a, _, s) in self.defs.read().unwrap().iter().filter(|d| d.0 == app) {
            m.insert(s.name.clone(), self.get(a, &s.name));
        }
        // What an app keeps for itself, without a row in Settings.
        for n in self.set.read().unwrap().get(app).into_iter().flat_map(|s| s.names()) {
            if !m.contains_key(n) && let Some(v) = self.own(app, n) {
                m.insert(n.clone(), v);
            }
        }
        json!(m)
    }
}

/// The file of an app; or the mistake in it, with its line.
fn right(p: &Path) -> Result<File<Doc>, String> {
    checked(File::load(p))
}

/// Whether a text can be the settings of an app. If so, what is odd about it although it is clear what is meant: "line 3: put
/// in a missing comma". If not, the mistake in it: "line 12: a } is missing after 5".
pub fn check(text: &str) -> Result<Vec<String>, String> {
    checked(File::read(text)).map(|f| f.notes.iter().map(|n| format!("{}: {}", n.at, n.say)).collect())
}

fn checked(f: Result<File<Doc>, NotRead>) -> Result<File<Doc>, String> {
    let f = f.map_err(|e| e.to_string())?;
    let Some(m) = f.mistake() else { return Ok(f) };
    // It is said as what was done about it. Here, nothing is.
    let sign = |c: &str| match c { "," => "a comma".into(), ":" => "a colon".into(), "\"" => "a quotation mark".into(), c => format!("a {c}") };
    let say = if let Some((c, rest)) = m.say.strip_prefix("put in a missing ").and_then(|s| s.split_at_checked(1)) {
        format!("{} is missing{rest}", sign(c))
    } else if let Some((c, rest)) = m.say.strip_prefix("took out a ").and_then(|s| s.split_once(" that was")) {
        format!("{} is{rest}", sign(c))
    } else {
        m.say.replace("closed a bracket that was", "a bracket was")
    };
    Err(format!("{}: {say}", m.at))
}

/// What a setting of Umodo is, for a program that doesn't open the main folder.
pub fn at_once(root: &Path, name: &str) -> Option<Value> {
    let p = root.join("your-stuff/setup/settings/umodo.json");
    let device = Home::name_in(root);
    let d = right(&p).map(|f| f.data).ok().or_else(|| last(&p, &root.join("local/settings/valid")))?;
    Set::of(&d).get(&device, name).cloned()
}

/// Sets what a device alone has, or takes it away.
fn put_in(d: &mut Doc, device: &str, name: &str, v: Option<Value>) {
    let is = |h: &Holds| h.device.is_some() && (Holds { device: None, ..h.clone() }) == Holds::default();
    let has = |h: &Holds| h.device.as_ref().is_some_and(|l| l.all().iter().any(|x| x == device));
    // One that several devices share: this one goes its own way.
    let shared: Vec<SetWhen> = d.when.iter().filter(|w| is(&w.when) && has(&w.when) && w.when.device.as_ref().unwrap().all().len() > 1).cloned().collect();
    for w in shared {
        let rest: Vec<String> = w.when.device.as_ref().unwrap().all().iter().filter(|x| *x != device).cloned().collect();
        let i = d.when.iter().position(|x| *x == w).unwrap();
        d.when[i].when.device = Some(OneOrMany::Many(rest));
        d.when.insert(i + 1, SetWhen { when: alone(device), set: w.set });
    }
    for w in d.when.iter_mut().filter(|w| is(&w.when) && has(&w.when)) {
        w.set.shift_remove(name);
    }
    if let Some(v) = v {
        match d.when.iter_mut().rev().find(|w| w.when == alone(device)) {
            Some(w) => { w.set.insert(name.into(), v); }
            None => d.when.push(SetWhen { when: alone(device), set: [(name.to_string(), v)].into_iter().collect() }),
        }
    }
    d.when.retain(|w| !(is(&w.when) && w.set.is_empty()));
}

fn alone(device: &str) -> Holds {
    Holds { device: Some(OneOrMany::One(device.into())), ..Default::default() }
}

/// What counts on a device, by the JSON of a file.
fn counts(v: &Value, name: &str, device: &str) -> Option<Value> {
    serde_json::from_value::<Doc>(v.clone()).ok().and_then(|d| Set::of(&d).get(device, name).cloned())
}

fn size(p: &Path) -> Option<(u64, i64)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), history::written(p).unwrap_or(0)))
}

/// What the steps lead to.
fn told(h: &History) -> Value {
    let mut v = json!({});
    h.steps.iter().for_each(|s| drop(history::apply(&mut v, &s.changes)));
    v
}

/// The last version of a file that was right: as this device has kept it, or as the history says.
fn last(p: &Path, kept: &Path) -> Option<Doc> {
    let kept = right(&kept.join(p.file_name()?)).ok().map(|f| f.data);
    kept.or_else(|| serde_json::from_value(told(&History::load(p, None).ok()?)).ok())
}

/// Notes what somebody has written into the file without Umodo, at `t`. The first step says what was there when the history
/// began. True: there was something. (Not `History::catch_up`: that one is for files with things in them, and doesn't mind the
/// other keys.)
fn catch_up(h: &mut History, t: Option<i64>, now: &Value) -> bool {
    let changes = history::diff(&told(h), now);
    if changes.is_empty() || now.as_object().is_none_or(|m| m.is_empty()) {
        return false;
    }
    let t = t.unwrap_or_else(umodo_formats::time::now);
    if h.steps.is_empty() {
        h.add(Record { t: Moment::Micros(t), by: Some(UNKNOWN.into()), did: Some(history::FOUND.into()), changes, ..Default::default() });
    } else {
        let since = h.last_time();
        h.add(Record { seq: None, ..history::by_hand(changes, t, since) });
    }
    true
}

/// Of a long history, only what came of the oldest steps stays.
fn shorten(h: &mut History) {
    let Some(n) = h.steps.len().checked_sub(STEPS).filter(|n| *n > STEPS / 10) else { return };
    let old = h.first(n);
    let t = old.last_time();
    h.trim(STEPS);
    h.steps.insert(0, Record { t: Moment::Micros(t), seq: h.steps.first().and_then(|s| s.seq).map(|s| s - 1), by: Some(UNKNOWN.into()), did: Some(history::FOUND.into()), changes: history::diff(&json!({}), &told(&old)), ..Default::default() });
}

#[cfg(test)]
mod tests {
    use super::*;
    use umodo_host::SetBy;

    fn at(root: &Path, device: &str) -> Settings {
        let s = Settings { folder: root.into(), right: root.join(device), device: device.into(), ..Default::default() };
        s.reload();
        let one = |n: &str, u: Value| Setting::new("Look", n, n, "", SetBy::Text, u);
        s.define("a", "A", vec![one("zoom", json!(100)), one("theme", json!("Umodo")).restart()]);
        s
    }

    fn folder(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("umodo-settings-test-{}", std::process::id())).join(name);
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn one_device_on_its_own() {
        let root = folder("devices");
        let (desk, lap) = (at(&root, "desk"), at(&root, "lap"));
        desk.set("a", "zoom", Some(json!(120))).unwrap();
        lap.look();
        assert_eq!(lap.get("a", "zoom"), json!(120), "what is set counts everywhere");

        lap.only_here("a", "zoom", true).unwrap();
        lap.set("a", "zoom", Some(json!(150))).unwrap();
        desk.look();
        assert_eq!((desk.get("a", "zoom"), lap.get("a", "zoom")), (json!(120), json!(150)));
        assert_eq!(desk.elsewhere("a", "zoom"), [("lap".to_string(), json!(150))]);
        assert!(lap.is_only_here("a", "zoom") && !desk.is_only_here("a", "zoom") && lap.shared("a", "zoom") == json!(120));

        // The others go on without it, and what is as at first there says so too.
        desk.set("a", "zoom", Some(json!(90))).unwrap();
        lap.look();
        assert_eq!(lap.get("a", "zoom"), json!(150));
        lap.set("a", "zoom", None).unwrap();
        assert_eq!((lap.get("a", "zoom"), lap.shared("a", "zoom")), (json!(100), json!(90)));
        lap.only_here("a", "zoom", false).unwrap();
        assert_eq!(lap.get("a", "zoom"), json!(90));
        lap.undo().unwrap();
        assert_eq!((lap.get("a", "zoom"), lap.is_only_here("a", "zoom")), (json!(100), true));

        // One that two devices share in the file.
        std::fs::write(root.join("a.json"), r#"{"umodo": "settings/1", "of": "a", "set": {}, "when": [{"when": {"device": ["desk", "lap"]}, "set": {"zoom": 70, "theme": "Ink"}}, {"when": {"system": "none"}, "set": {"zoom": 1}}]}"#).unwrap();
        (desk.look(), lap.look());
        assert_eq!((desk.get("a", "zoom"), lap.get("a", "zoom")), (json!(70), json!(70)));
        lap.set("a", "zoom", Some(json!(80))).unwrap();
        desk.look();
        assert_eq!((desk.get("a", "zoom"), lap.get("a", "zoom"), lap.get("a", "theme")), (json!(70), json!(80), json!("Ink")));
        desk.forget("a", "zoom", "lap").unwrap();
        lap.look();
        assert_eq!((lap.get("a", "zoom"), lap.get("a", "theme")), (json!(100), json!("Ink")));
    }

    #[test]
    fn what_it_was_before() {
        let root = folder("past");
        let s = at(&root, "desk");
        for z in [110, 115, 120] {
            s.set("a", "zoom", Some(json!(z))).unwrap();
        }
        s.calm(true);
        s.set_by("a", "zoom", Some(json!(80)), "app:b").unwrap();
        let values = |s: &Settings| s.past("a", "zoom").into_iter().map(|w| (w.value.unwrap_or_default(), w.by)).collect::<Vec<_>>();
        let of = |v: Value, by: &str| (v, by.to_string());
        assert_eq!(values(&s), [of(json!(80), "app:b"), of(json!(120), "user"), of(Value::Null, "")], "a slider that was dragged is one step");
        assert_eq!(s.past("a", "zoom")[0].device, "desk");
        // Where it counts is no value.
        s.only_here("a", "zoom", true).unwrap();
        assert_eq!(values(&s).len(), 3);
        s.only_here("a", "zoom", false).unwrap();

        // Somebody writes in the file, and it counts at once.
        let text = std::fs::read_to_string(root.join("a.json")).unwrap();
        std::fs::write(root.join("a.json"), text.replace("80", "800")).unwrap();
        s.look();
        assert_eq!(s.get("a", "zoom"), json!(800));
        assert_eq!(values(&s)[..2], [of(json!(800), UNKNOWN), of(json!(80), "app:b")]);

        // With a mistake in it, what counted last still does, also after a restart; and nobody writes over it.
        std::fs::write(root.join("a.json"), "{\"umodo\": \"settings/1\", \"set\": {\"zoom\": 9").unwrap();
        s.look();
        assert_eq!(s.trouble("a").unwrap(), "line 1: a bracket was left open at the end");
        assert_eq!((s.get("a", "zoom"), at(&root, "desk").get("a", "zoom")), (json!(800), json!(800)));
        assert!(s.set("a", "zoom", Some(json!(50))).unwrap_err().contains("mistake"));
        assert!(std::fs::read_to_string(root.join("a.json")).unwrap().ends_with("\"zoom\": 9"));
        std::fs::write(root.join("a.json"), "{\"umodo\": \"settings/1\", \"of\": \"a\",\n\"set\": 9}").unwrap();
        s.look();
        assert!(s.trouble("a").is_some_and(|t| t.starts_with("line 2: ")), "{:?}", s.trouble("a"));
        // A comma too many is no mistake that anybody would have to guess about.
        std::fs::write(root.join("a.json"), "{\"umodo\": \"settings/1\", \"of\": \"a\", \"set\": {\"zoom\": 9,}}").unwrap();
        s.look();
        assert_eq!((s.trouble("a"), s.get("a", "zoom")), (None, json!(9)));

        // Somebody writes the whole file in Umodo.
        assert_eq!(check("{\"umodo\": \"settings/1\", \"set\": {\n\"zoom\": 7,\n\"of\": \"a\"}").unwrap_err(), "line 2: a } is missing after \"zoom\": 7");
        assert_eq!(check("{\"umodo\": \"settings/1\", \"of\": \"a\", \"set\": {\n\"zoom\": 7\n\"theme\": \"Ink\"}}").unwrap(), ["line 3: put in a missing comma"]);
        s.save_text("a", "{\"umodo\": \"settings/1\", \"of\": \"a\", \"set\": {\"zoom\": 7}}").unwrap();
        assert_eq!((s.get("a", "zoom"), &values(&s)[..2]), (json!(7), &[of(json!(7), "user"), of(json!(9), UNKNOWN)][..]));
        // What is still going on is there too, and stays one step.
        s.set("a", "zoom", Some(json!(6))).unwrap();
        assert_eq!(values(&s)[0], of(json!(6), "user"));
        s.set("a", "zoom", Some(json!(5))).unwrap();
        assert_eq!(values(&s)[..2], [of(json!(5), "user"), of(json!(7), "user")]);
    }

    #[test]
    fn what_waits_for_a_restart() {
        let root = folder("restart");
        let s = at(&root, "desk");
        s.set("a", "zoom", Some(json!(50))).unwrap();
        s.set("a", "theme", Some(json!("Ink"))).unwrap();
        assert!(!s.waits("a", "zoom") && s.waits("a", "theme"));
        s.set("a", "theme", None).unwrap();
        assert!(!s.waits("a", "theme"), "it is as it was when it started");
        s.set("a", "theme", Some(json!("Ink"))).unwrap();
        s.started("a");
        assert!(!s.waits("a", "theme"));
    }

    #[test]
    fn long_histories_stay_short() {
        let root = folder("long");
        let p = root.join("a.json");
        std::fs::write(&p, "{}").unwrap();
        let mut h = History::load(&p, None).unwrap();
        let of = |n: usize| json!({"umodo": "settings/1", "of": "a", "set": {"zoom": n, "theme": if n > 5 { "Ink" } else { "Umodo" }}});
        catch_up(&mut h, None, &of(0));
        for n in 1..STEPS * 6 / 5 {
            h.note(&of(n - 1), &of(n), USER, "set", "");
        }
        let all = told(&h);
        shorten(&mut h);
        assert_eq!((h.steps.len(), told(&h)), (STEPS + 1, all));
        h.save(&p).unwrap();
        assert_eq!(told(&History::load(&p, None).unwrap()), told(&h));
    }
}
