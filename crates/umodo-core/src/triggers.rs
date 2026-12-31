//! Triggers: something happens, and doos run. Time and contexts are watched here; everything else by programs that are
//! kept running.

use crate::core::Core;
use crate::doos::quiet;
use crate::home::{Home, files};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use umodo_formats::doc::File;
use umodo_formats::types::doo::When;
use umodo_formats::types::run::{Day, Does};

#[derive(Clone, Debug)]
pub struct Trigger {
    /// Its file's name without the ending.
    pub name: String,
    pub path: PathBuf,
    pub title: String,
    pub doc: When,
    pub from: String,
    pub trouble: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct State {
    last: i64,
    /// It held when it was looked at last.
    held: bool,
    since: i64,
    /// When it ran last, for those that rest after it.
    ran: Option<i64>,
    failed: u32,
    seen: Vec<String>,
}

#[derive(Default)]
pub struct Triggers {
    pub all: RwLock<Vec<Trigger>>,
    state: Mutex<BTreeMap<String, State>>,
    programs: Mutex<BTreeMap<String, Child>>,
    pub mark: AtomicU64,
}

/// How often one may fail before it is switched off.
pub const FAILS: u32 = 3;

impl Triggers {
    pub fn load(&self, h: &Home) {
        let mut l = vec![];
        for (root, from) in h.all("triggers") {
            for p in files(&root, &["uwhen"], &[]) {
                let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                l.push(match File::<When>::load(&p) {
                    Ok(f) => Trigger { title: f.data.head.title.clone().unwrap_or(name.clone()), name, path: p, doc: f.data, from: from.clone(), trouble: None },
                    Err(e) => Trigger { title: name.clone(), name, path: p, doc: When { off: true, ..Default::default() }, from: from.clone(), trouble: Some(e.to_string()) },
                });
            }
        }
        *self.all.write().unwrap() = l;
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }

    pub fn get(&self, name: &str) -> Option<Trigger> {
        self.all.read().unwrap().iter().find(|t| t.name == name).cloned()
    }

    pub fn save(&self, core: &Core, name: &str, doc: When) -> Result<(), String> {
        let p = self.get(name).map_or_else(|| core.home.assets("triggers").join(format!("{name}.uwhen")), |t| t.path);
        let mut f = File::<When>::load(&p).unwrap_or_else(|_| File::new(doc.clone()));
        f.data = doc;
        f.save(&p)?;
        self.load(&core.home);
        Ok(())
    }

    /// Contexts, tracks or variables have changed.
    pub fn look(&self, core: &Core) {
        self.go(core, None);
    }

    /// Something was announced: "drawdoo:saved".
    pub fn heard(&self, core: &Core, event: &str, with: &Map<String, Value>) {
        for t in self.all.read().unwrap().iter().filter(|t| t.doc.on.event.as_deref() == Some(event)) {
            self.fire(core, t, with.clone());
        }
    }

    /// Looks at those that wait for a time, a track or a file.
    pub fn tick(&self, core: &Arc<Core>) {
        self.go(core, Some(()));
        self.keep(core);
    }

    fn go(&self, core: &Core, timed: Option<()>) {
        let now = core.now();
        let clock = now.local();
        let world = core.world.read().unwrap().clone();
        let mut fire = vec![];
        {
            let all = self.all.read().unwrap();
            let mut states = self.state.lock().unwrap();
            for t in all.iter().filter(|t| !t.doc.off && t.trouble.is_none()) {
                let on = &t.doc.on;
                if on.system.as_ref().is_some_and(|s| !s.all().iter().any(|s| s.eq_ignore_ascii_case(bindcore::SYSTEM))) {
                    continue;
                }
                let first = !states.contains_key(&t.name);
                let s = states.entry(t.name.clone()).or_insert_with(|| State { last: now.at, ..Default::default() });
                let day = on.days.is_empty() || on.days.iter().any(|d| day(d) == clock.weekday().to_monday_zero_offset());
                let mut held = None;
                if let (Some(at), Some(())) = (&on.at, timed) {
                    let m = at.split_once(':').and_then(|(h, m)| Some(h.parse::<i32>().ok()? * 60 + m.parse::<i32>().ok()?));
                    held = Some(day && m == Some(clock.hour() as i32 * 60 + clock.minute() as i32));
                } else if let (Some(e), Some(())) = (&on.every, timed) {
                    let every = e.micros().unwrap_or(3_600_000_000).max(1_000_000);
                    if day && now.at - s.last >= every {
                        s.last = now.at;
                        fire.push((t.clone(), Map::new()));
                    }
                    continue;
                } else if let Some(track) = &on.track {
                    let v = world.tracks.get(track).or_else(|| world.variables.get(track));
                    let is = bindcore::is_like(v, on.is.as_ref(), &now) || world.said.contains(track);
                    if is && s.since == 0 {
                        s.since = now.at;
                    } else if !is {
                        s.since = 0;
                    }
                    held = Some(is && on.r#for.as_ref().is_none_or(|f| now.at - s.since >= f.micros().unwrap_or(0)));
                } else if let (Some(f), Some(())) = (&on.finds, timed) {
                    // New files of a folder: "in:downloads ext:pdf".
                    let l = finds(core, f);
                    let new: Vec<String> = l.iter().filter(|p| !s.seen.contains(p)).cloned().collect();
                    s.seen = l;
                    if !first {
                        fire.extend(new.into_iter().map(|p| (t.clone(), [("file".to_string(), json!(p))].into_iter().collect())));
                    }
                    continue;
                }
                if let Some(h) = held {
                    if h && !s.held && !first {
                        fire.push((t.clone(), Map::new()));
                    }
                    s.held = h;
                }
            }
        }
        for (t, with) in fire {
            self.fire(core, &t, with);
        }
    }

    /// Runs what it does, if its contexts hold and it has rested long enough.
    fn fire(&self, core: &Core, t: &Trigger, with: Map<String, Value>) {
        let now = core.now().at;
        if t.doc.off || core.quiet.load(Ordering::Relaxed) || !core.holds(&t.doc.when) {
            return;
        }
        {
            let mut s = self.state.lock().unwrap();
            let s = s.entry(t.name.clone()).or_default();
            if t.doc.rest.as_ref().is_some_and(|r| s.ran.is_some_and(|x| now - x < r.micros().unwrap_or(0))) {
                return;
            }
            s.ran = Some(now);
        }
        if t.doc.asks_first {
            let mut w = with;
            w.insert("title".into(), json!(t.title));
            w.insert("trigger".into(), json!(t.name));
            core.menus.ask(crate::menus::Ask::Show { name: "Ask First".into(), with: w });
            return;
        }
        self.run(t, with);
    }

    fn run(&self, t: &Trigger, with: Map<String, Value>) {
        if !crate::core::has_core() {
            return;
        }
        let core = crate::core::core().clone();
        let t = t.clone();
        std::thread::spawn(move || {
            let _ = core.try_trigger(&t, with);
        });
    }

    pub fn failed(&self, name: &str, yes: bool) -> u32 {
        let mut s = self.state.lock().unwrap();
        let s = s.entry(name.into()).or_default();
        s.failed = if yes { s.failed + 1 } else { 0 };
        s.failed
    }

    /// Starts the programs that listen by themselves, and ends those that aren't needed any more.
    fn keep(&self, core: &Arc<Core>) {
        let all: Vec<Trigger> = self.all.read().unwrap().iter().filter(|t| !t.doc.off && t.doc.on.program.is_some()).cloned().collect();
        let mut run = self.programs.lock().unwrap();
        run.retain(|n, c| {
            let on = all.iter().any(|t| t.name == *n);
            if !on {
                let _ = c.kill();
                let _ = c.wait();
            }
            on && c.try_wait().is_ok_and(|s| s.is_none())
        });
        for t in all {
            if run.contains_key(&t.name) {
                continue;
            }
            let Some(Does::Doo(n)) = &t.doc.on.program else { continue };
            let Some(d) = core.doos.get(n) else { continue };
            let Ok(mut c) = d.program() else { continue };
            quiet(&mut c);
            if let Ok(mut child) = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
                let out = child.stdout.take().unwrap();
                let (core, t2) = (Arc::downgrade(core), t.clone());
                std::thread::spawn(move || {
                    for l in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                        let Some(core) = core.upgrade() else { break };
                        let with = match serde_json::from_str::<Value>(&l) { Ok(Value::Object(m)) => m, _ => [("line".to_string(), json!(l))].into_iter().collect() };
                        core.triggers.fire(&core, &t2, with);
                    }
                });
                run.insert(t.name.clone(), child);
            }
        }
    }

    pub fn end(&self) {
        for (_, mut c) in std::mem::take(&mut *self.programs.lock().unwrap()) {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Core {
    /// Runs a trigger now, whatever it waits for.
    pub fn try_trigger(self: &Arc<Self>, t: &Trigger, with: Map<String, Value>) -> Result<Map<String, Value>, String> {
        let id = self.log.begin(&t.name, "trigger", self.now().at);
        let since = std::time::Instant::now();
        let (case, does) = self.case_of(&t.doc);
        let r = self.run_now(&does, &with);
        let about = [case.as_str(), with.get("file").and_then(Value::as_str).unwrap_or("")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(": ");
        self.log.end(id, r.as_ref().map(|_| (since.elapsed(), about)).map_err(|e| e.clone()));
        let n = self.triggers.failed(&t.name, r.is_err());
        if n >= FAILS {
            let mut d = t.doc.clone();
            d.off = true;
            let _ = self.triggers.save(self, &t.name, d);
            self.triggers.failed(&t.name, false);
            self.toast("circle-alert", format!("\"{}\" failed {FAILS} times and was switched off", t.title));
        }
        r
    }

    /// Which case of a trigger holds now: what it is called, and what runs.
    pub fn case_of(&self, w: &When) -> (String, Does) {
        match w.cases.iter().enumerate().find(|c| self.holds(&c.1.when)) {
            Some((n, c)) => (c.title.clone().unwrap_or(format!("Case {}", n + 1)), c.does.clone()),
            None => (String::new(), w.does.clone()),
        }
    }

    /// No trigger runs for this long; without a time, until somebody turns them on again.
    pub fn silence(&self, on: bool, long: Option<i64>) {
        self.quiet.store(on, Ordering::Relaxed);
        self.quiet_until.store(long.filter(|_| on).map_or(0, |l| self.now().at + l), Ordering::Relaxed);
        self.triggers.mark.fetch_add(1, Ordering::Relaxed);
    }

    /// Looks after triggers, the clipboard and the window in front, until the program ends.
    pub fn watch(self: &Arc<Self>) {
        let c = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut n = 0u64;
            let mut copied = None;
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let Some(c) = c.upgrade() else { break };
                n += 1;
                let now = c.sys.copied();
                if copied.replace(now).is_some_and(|b| b != now) && c.settings.get("umodo", "clipboard-history") != json!(false) && let Some(x) = c.sys.clip() {
                    let from = c.sys.front().map_or(String::new(), |w| w.app);
                    c.clips.add(&x, &from, c.now().at);
                }
                let until = c.quiet_until.load(Ordering::Relaxed);
                if until != 0 && c.now().at >= until {
                    c.silence(false, None);
                }
                if n % 4 == 0 {
                    c.triggers.tick(&c);
                }
                if n % 4 == 1 {
                    c.settings.calm(false);
                }
                if n % 8 == 2 {
                    c.settings.look();
                }
                if n % 8 == 4 {
                    c.bridges.look(&c);
                }
                if n % 8 == 6 {
                    c.look_at_versions();
                }
                if n % 20 == 0 {
                    c.mind_the_look();
                }
                if n % 240 == 0 {
                    c.counts.keep();
                }
                // Once soon after the start, and then once a day.
                if n % (4 * 86_400) == 40 && c.settings.is_on("umodo", "catalog") {
                    c.packages.fetch(&c);
                    c.look_at_packages();
                    c.update_by_itself();
                }
            }
        });
    }
}

fn day(d: &Day) -> i8 {
    Day::ALL.iter().position(|x| x == d).unwrap_or(0) as i8
}

/// The files that "in:folder ext:pdf,docx" finds; the search of everything on the disk comes with the Explorer.
fn finds(core: &Core, f: &str) -> Vec<String> {
    let mut folder = None;
    let mut ends: Vec<String> = vec![];
    let mut words: Vec<String> = vec![];
    for w in f.split_whitespace() {
        if let Some(p) = w.strip_prefix("in:").or(w.strip_prefix("path:")) {
            let p = p.trim_matches('"');
            folder = Some(match p.to_lowercase().as_str() { "downloads" => crate::autos::place(core, "~/Downloads"), "desktop" => crate::autos::place(core, "~/Desktop"), "documents" => crate::autos::place(core, "~/Documents"), "pictures" => crate::autos::place(core, "~/Pictures"), _ => crate::autos::place(core, p) });
        } else if let Some(e) = w.strip_prefix("ext:") {
            ends.extend(e.split([',', ';']).map(str::to_lowercase));
        } else if !w.starts_with('@') {
            words.push(w.to_lowercase());
        }
    }
    let Some(folder) = folder else { return vec![] };
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            e.path().is_file() && (ends.is_empty() || ends.iter().any(|x| n.ends_with(&format!(".{x}")))) && words.iter().all(|w| n.contains(w.as_str())) && !n.ends_with(".crdownload") && !n.ends_with(".part") && !n.ends_with(".tmp")
        })
        .map(|e| e.path().to_string_lossy().into_owned())
        .collect()
}
