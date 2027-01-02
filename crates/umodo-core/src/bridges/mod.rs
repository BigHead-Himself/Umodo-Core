//! Bridges: thin links to other programs. A bridge says which contexts its program is in, and offers doos that act in it.
//!
//! It is a program that talks in lines of JSON, over its own input and output or over a socket on this computer:
//! - Umodo asks `{"id":7,"run":"sheets","with":{}}`, and gets `{"id":7,"gives":{…}}` or `{"id":7,"problem":"…"}`;
//! - the bridge says `{"contexts":["excel:in-cell"]}`, `{"event":"blender:saved"}`, `{"hello":{"version":"5.2"}}`.

mod ws;

use crate::core::Core;
use crate::doos::quiet;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use umodo_formats::types::own::{Package, Starts};
use umodo_formats::types::run::Input;

#[derive(Clone, Debug)]
pub struct Bridge {
    pub name: String,
    pub title: String,
    pub icon: String,
    pub about: String,
    pub version: String,
    pub folder: PathBuf,
    pub manifest: Package,
    /// The programs that it belongs to: "excel.exe".
    pub programs: Vec<String>,
    pub off: bool,
    /// What each of its doos has to be allowed: "program:change".
    pub needs: BTreeMap<String, String>,
    /// The part of it that lies where its program looks for add-ons.
    pub addon: Option<Addon>,
    /// What to do in the program when the bridge doesn't answer.
    pub help: String,
}

impl Bridge {
    /// It runs as long as Umodo does, whatever programs are open.
    pub fn is_always_there(&self) -> bool {
        self.manifest.starts == Some(Starts::WithUmodo)
    }
}

/// Files that a program needs in a folder of its own.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Addon {
    /// The folder in the package.
    pub from: String,
    /// Where they go on each system. "*" stands for every folder there is, and "{vaults}" for the vaults of Obsidian.
    pub to: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// It answers.
    Linked,
    /// Its program isn't open.
    Closed,
    /// The program is open, and nothing is heard.
    Silent,
    Off,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Linked => "linked",
            State::Closed => "closed",
            State::Silent => "silent",
            State::Off => "off",
        }
    }
}

type Say = Arc<Mutex<Box<dyn Write + Send>>>;

struct Link {
    /// Several windows of a program can have a link of the same name: which one this is.
    id: u64,
    say: Say,
    child: Option<Child>,
    since: Instant,
    /// What it said about itself.
    hello: Value,
}

#[derive(Default)]
pub struct Bridges {
    pub all: RwLock<Vec<Bridge>>,
    links: Mutex<BTreeMap<String, Link>>,
    wait: Mutex<BTreeMap<u64, Sender<Result<Value, String>>>>,
    /// When each one was heard last, and what it says: name, whether it was said to it, text.
    pub messages: RwLock<Vec<(i64, String, bool, String)>>,
    /// The programs that are open, in small letters.
    pub open: RwLock<std::collections::BTreeSet<String>>,
    /// In a made-up world: how each one is.
    pub play: RwLock<BTreeMap<String, State>>,
    /// Which one was told last that its program is in front.
    front: Mutex<Option<String>>,
    /// When a bridge was started in vain last, and why.
    pub wrong: RwLock<BTreeMap<String, (Instant, String)>>,
    n: AtomicU64,
    pub mark: AtomicU64,
    pub port: AtomicU64,
}

/// What a manifest says besides what all packages do.
fn more(m: &Package, folder: &std::path::Path, key: &str) -> Value {
    let _ = m;
    std::fs::read_to_string(folder.join("bridge.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map_or(Value::Null, |v| v[key].clone())
}

impl Bridges {
    pub fn load(&self, core: &Core) {
        let l: Vec<Bridge> = core.installed().into_iter().filter(|i| i.kind == "bridge").map(|i| Bridge {
            title: i.manifest.head.title.clone().unwrap_or(i.name.clone()),
            icon: i.manifest.head.icon.clone().unwrap_or("plug".into()),
            about: i.manifest.head.about.clone().unwrap_or_default(),
            programs: serde_json::from_value(more(&i.manifest, &i.folder, "programs")).unwrap_or_default(),
            needs: serde_json::from_value(more(&i.manifest, &i.folder, "needs")).unwrap_or_default(),
            addon: serde_json::from_value(more(&i.manifest, &i.folder, "add-on")).ok(),
            help: more(&i.manifest, &i.folder, "help").as_str().unwrap_or("").into(),
            name: i.name, version: i.version, folder: i.folder, manifest: i.manifest, off: i.off,
        }).collect();
        *self.all.write().unwrap() = l;
        self.mark.fetch_add(1, Ordering::Relaxed);
        // A made-up world says how its programs are.
        if core.stands_at().is_some() && let Some(v) = std::fs::read_to_string(core.home.local("cache").join("bridges.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
            *self.play.write().unwrap() = v["states"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), [State::Linked, State::Closed, State::Silent, State::Off].into_iter().find(|s| s.word() == v)?))).collect();
            *self.messages.write().unwrap() = v["messages"].as_array().into_iter().flatten().filter_map(|m| Some((umodo_formats::time::read_utc(m[0].as_str()?)?, m[1].as_str()?.to_string(), m[2].as_bool()?, m[3].as_str()?.to_string()))).collect();
            let said = v["contexts"].as_object().cloned().unwrap_or_default();
            for (k, l) in said {
                core.say(&k, l.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect());
            }
        }
    }

    pub fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }

    pub fn get(&self, name: &str) -> Option<Bridge> {
        self.all.read().unwrap().iter().find(|b| b.name == name).cloned()
    }

    /// It is installed and on.
    pub fn has(&self, name: &str) -> bool {
        self.all.read().unwrap().iter().any(|b| b.name == name && !b.off)
    }

    pub fn is_linked(&self, name: &str) -> bool {
        self.links.lock().unwrap().contains_key(name)
    }

    pub fn hello(&self, name: &str) -> Value {
        self.links.lock().unwrap().get(name).map_or(Value::Null, |l| l.hello.clone())
    }

    pub fn contexts(&self) -> Vec<(String, String, String)> {
        self.all.read().unwrap().iter().flat_map(|b| serde_json::to_value(&b.manifest.contexts).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()).map(|c| { let t = |k: &str| c[k].as_str().unwrap_or("").to_string(); (t("name"), t("title"), t("about")) }).collect()
    }

    /// The title and the icon of one of its doos.
    pub fn say(&self, who: &str, what: &str) -> Option<(String, String)> {
        let l = self.all.read().unwrap();
        let b = l.iter().find(|b| b.name == who)?;
        let d = b.manifest.doos.iter().find(|d| d.name == format!("{who}:{what}"))?;
        Some((d.title.clone().unwrap_or(metalcore::theme::pretty(what)), d.icon.clone().unwrap_or(b.icon.clone())))
    }

    pub fn inputs(&self, who: &str, what: &str) -> Vec<Input> {
        let l = self.all.read().unwrap();
        l.iter().find(|b| b.name == who).and_then(|b| b.manifest.doos.iter().find(|d| d.name == format!("{who}:{what}"))).map(|d| d.inputs.clone()).unwrap_or_default()
    }

    fn note(&self, name: &str, to: bool, text: &str) {
        let mut l = self.messages.write().unwrap();
        if l.len() > 500 {
            l.drain(..100);
        }
        l.push((umodo_formats::time::now(), name.into(), to, text.chars().take(400).collect()));
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub fn close(&self, name: &str) {
        if let Some(l) = self.links.lock().unwrap().remove(name) {
            // Its input ends, and so does it. That gives it time to let go of its program.
            drop(l.say);
            if let Some(mut c) = l.child {
                std::thread::spawn(move || {
                    for _ in 0..40 {
                        if matches!(c.try_wait(), Ok(Some(_))) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    let _ = c.kill();
                    let _ = c.wait();
                });
            }
        }
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub fn end(&self) {
        let l: Vec<String> = self.links.lock().unwrap().keys().cloned().collect();
        l.iter().for_each(|n| self.close(n));
    }

    /// Asks a bridge to do something in its program, and waits for the answer.
    pub fn run(&self, who: &str, what: &str, with: Map<String, Value>) -> Result<Map<String, Value>, String> {
        let b = self.get(who).ok_or_else(|| format!("The bridge \"{who}\" isn't installed"))?;
        if b.off {
            return Err(format!("The bridge to {} is off", b.title));
        }
        if let Some(n) = b.needs.get(what) && crate::core::has_core() && crate::core::core().denied(who, n) {
            let say = crate::packages::ASKS.iter().find(|a| a.0 == n).map_or(n.as_str(), |a| a.1);
            return Err(format!("The bridge to {} isn't allowed to: {}", b.title, say.to_lowercase()));
        }
        if !self.is_linked(who) {
            self.start(&b)?;
        }
        let id = self.n.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = channel();
        self.wait.lock().unwrap().insert(id, tx);
        let line = json!({"id": id, "run": what, "with": with}).to_string();
        self.note(who, true, &line);
        let say = self.links.lock().unwrap().get(who).map(|l| l.say.clone()).ok_or_else(|| format!("{} isn't connected", b.title))?;
        let sent = {
            let mut w = say.lock().unwrap();
            writeln!(w, "{line}").and_then(|_| w.flush())
        };
        if let Err(e) = sent {
            self.close(who);
            return Err(format!("{} isn't connected any more: {e}", b.title));
        }
        let r = rx.recv_timeout(Duration::from_secs(15));
        self.wait.lock().unwrap().remove(&id);
        match r {
            Ok(Ok(Value::Object(m))) => Ok(m),
            Ok(Ok(Value::Null)) => Ok(Map::new()),
            Ok(Ok(v)) => Ok([("out".to_string(), v)].into_iter().collect()),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(format!("{} didn't answer", b.title)),
        }
    }

    /// Starts a bridge that is a program of its own; the others come by themselves when their program is open.
    pub fn start(&self, b: &Bridge) -> Result<(), String> {
        let runs = &b.manifest.runs;
        let sys = format!("{}-{}", std::env::consts::OS, if std::env::consts::ARCH == "x86_64" { "x64" } else { std::env::consts::ARCH });
        let words = runs.get(&sys).or(runs.get(std::env::consts::OS)).or(runs.get("any")).ok_or_else(|| format!("{} isn't open, or its add-on isn't on", b.title))?;
        let m: Map<String, Value> = [("folder".to_string(), json!(b.folder.to_string_lossy()))].into_iter().collect();
        let w: Vec<String> = words.iter().map(|w| metalcore::files::fill(w, &m)).collect();
        let mut c = Command::new(&w[0]);
        c.args(&w[1..]).current_dir(&b.folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        quiet(&mut c);
        let mut child = c.spawn().map_err(|e| format!("{} can't be started: {e}", w[0]))?;
        let (i, o) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let id = self.n.fetch_add(1, Ordering::Relaxed) + 1;
        self.links.lock().unwrap().insert(b.name.clone(), Link { id, say: Arc::new(Mutex::new(Box::new(i))), child: Some(child), since: Instant::now(), hello: Value::Null });
        self.mark.fetch_add(1, Ordering::Relaxed);
        self.front.lock().unwrap().take();
        let name = b.name.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(o).lines().map_while(Result::ok) {
                hear(&name, &l);
            }
            gone(&name, id);
        });
        Ok(())
    }

    fn tell(&self, name: &str, what: Value) {
        let say = self.links.lock().unwrap().get(name).map(|l| l.say.clone());
        if let Some(say) = say {
            let mut w = say.lock().unwrap();
            let _ = writeln!(w, "{what}").and_then(|_| w.flush());
        }
    }

    pub fn state(&self, b: &Bridge) -> State {
        if let Some(s) = self.play.read().unwrap().get(&b.name) {
            return *s;
        }
        if b.off {
            State::Off
        } else if self.is_linked(&b.name) {
            State::Linked
        } else if b.is_always_there() || self.is_open(&b.programs) {
            State::Silent
        } else {
            State::Closed
        }
    }

    pub fn is_open(&self, programs: &[String]) -> bool {
        let o = self.open.read().unwrap();
        programs.iter().any(|p| o.contains(&p.to_lowercase()))
    }

    /// Asks it something that every bridge can answer, and says how long that took.
    pub fn test(&self, name: &str) -> Result<Duration, String> {
        let t = Instant::now();
        self.run(name, "ping", Map::new())?;
        Ok(t.elapsed())
    }

    /// Looks which programs are open, starts and ends the bridges that are programs of their own, and says once when there
    /// is a bridge for a program that has none.
    pub fn look(&self, core: &Arc<Core>) {
        let open: std::collections::BTreeSet<String> = core.sys.windows().iter().map(|w| w.app.to_lowercase()).collect();
        if *self.open.read().unwrap() != open {
            *self.open.write().unwrap() = open.clone();
            self.mark.fetch_add(1, Ordering::Relaxed);
            core.wake_apps();
        }
        for b in self.all.read().unwrap().clone() {
            let (linked, there) = (self.is_linked(&b.name), b.is_always_there() || self.is_open(&b.programs));
            if b.off || b.manifest.runs.is_empty() {
                continue;
            }
            if linked && !there {
                self.close(&b.name);
                core.say(&b.name, vec![]);
                self.say_who(core);
            } else if !linked && there && self.wrong.read().unwrap().get(&b.name).is_none_or(|w| w.0.elapsed() > Duration::from_secs(30)) {
                let e = self.start(&b).err().unwrap_or_else(|| "It ended by itself".into());
                self.wrong.write().unwrap().insert(b.name.clone(), (Instant::now(), e));
                self.say_who(core);
            }
        }
        // They only look around often while their program is in front.
        let now = core.sys.front().map_or(String::new(), |w| w.app.to_lowercase());
        let new = self.all.read().unwrap().iter().find(|b| b.programs.iter().any(|p| p.to_lowercase() == now)).map_or(String::new(), |b| b.name.clone());
        let old = self.front.lock().unwrap().replace(new.clone());
        if old.as_ref() != Some(&new) {
            self.tell(&old.unwrap_or_default(), json!({"front": false}));
            self.tell(&new, json!({"front": true}));
        }
        // Programs without their bridge.
        if core.stands_at().is_some() || !core.settings.is_on("bridges", "offers") {
            return;
        }
        let mut said: Vec<String> = serde_json::from_value(core.settings.get("bridges", "said")).unwrap_or_default();
        let new = core.packages.offers.read().unwrap().iter().filter(|o| o.kind == "bridge" && self.is_open(&o.fits) && !said.contains(&o.name)).cloned().collect::<Vec<_>>();
        for o in new.into_iter().filter(|o| self.get(&o.name).is_none()) {
            said.push(o.name.clone());
            let _ = core.settings.set("bridges", "said", Some(json!(said)));
            core.ask_toast("plug", &format!("There is a bridge between Umodo and {}", o.title), vec![("Install", "bridges", "get", json!({"name": o.name})), ("Never for this one", "bridges", "never", json!({"name": o.name}))]);
        }
    }

    /// Says which programs can be reached.
    pub fn say_who(&self, core: &Core) {
        let l = self.all.read().unwrap().iter().filter(|b| self.is_linked(&b.name)).map(|b| format!("bridges:connected/{}", b.name)).collect();
        core.say("bridges", l);
    }

    /// Where the add-on of a bridge goes on this computer.
    pub fn places(&self, core: &Core, b: &Bridge) -> Vec<PathBuf> {
        let Some(a) = &b.addon else { return vec![] };
        let l = a.to.get(std::env::consts::OS).cloned().unwrap_or_default();
        l.iter().flat_map(|p| spread(core, p)).collect()
    }

    /// Whether the add-on lies there as it came with the bridge.
    pub fn is_put(&self, core: &Core, b: &Bridge) -> bool {
        let Some(a) = &b.addon else { return true };
        let from = b.folder.join(&a.from);
        let l = self.places(core, b);
        !l.is_empty() && l.iter().all(|to| crate::home::files(&from, &[], &[]).iter().all(|f| {
            let name = f.strip_prefix(&from).unwrap();
            std::fs::read(f).ok() == std::fs::read(to.join(name)).ok()
        }))
    }

    /// Puts the add-on where its program looks for it: after installing, and when it is repaired.
    pub fn put(&self, core: &Core, b: &Bridge) -> Result<Vec<PathBuf>, String> {
        let Some(a) = &b.addon else { return Ok(vec![]) };
        let from = b.folder.join(&a.from);
        let l = self.places(core, b);
        if l.is_empty() {
            return Err(format!("{} wasn't found on this computer", b.title));
        }
        for to in &l {
            for f in crate::home::files(&from, &[], &[]) {
                let p = to.join(f.strip_prefix(&from).unwrap());
                std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::copy(&f, &p)).map_err(|e| format!("{}: {e}", p.display()))?;
            }
            // Where it finds Umodo.
            std::fs::write(to.join("umodo-place.json"), json!({"file": core.home.local("settings").join("bridges.json")}).to_string()).map_err(|e| format!("{}: {e}", to.display()))?;
            after(b, to)?;
        }
        Ok(l)
    }

    /// Takes the add-on out of its program again.
    pub fn take(&self, core: &Core, b: &Bridge) {
        let Some(a) = &b.addon else { return };
        let from = b.folder.join(&a.from);
        for to in self.places(core, b) {
            let _ = std::fs::remove_file(to.join("umodo-place.json"));
            for f in crate::home::files(&from, &[], &[]) {
                let f = to.join(f.strip_prefix(&from).unwrap());
                let _ = std::fs::remove_file(&f);
                // Folders go too, but only if nothing else is in them.
                for d in f.ancestors().skip(1).take_while(|d| d.starts_with(&to)) {
                    let _ = std::fs::remove_dir(d);
                }
            }
            let _ = switched(b, &to, false);
        }
    }

    /// How long the link is there.
    pub fn linked_for(&self, name: &str) -> Option<Duration> {
        self.links.lock().unwrap().get(name).map(|l| l.since.elapsed())
    }

    fn joined(&self, name: &str, id: u64, say: Say, hello: Value) {
        self.links.lock().unwrap().insert(name.into(), Link { id, say, child: None, since: Instant::now(), hello });
        self.front.lock().unwrap().take();
        self.wrong.write().unwrap().remove(name);
        self.note(name, false, "connected");
    }
}

/// Folders that a pattern stands for: "%APPDATA%/Blender Foundation/Blender/*/scripts/startup".
fn spread(core: &Core, p: &str) -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = vec![PathBuf::new()];
    if let Some(rest) = p.strip_prefix("{vaults}/") {
        let _ = core;
        return crate::autos::vaults().into_iter().map(|v| v.0.join(rest)).collect();
    }
    let parts: Vec<&str> = p.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        let part = match part.strip_prefix('%').and_then(|x| x.strip_suffix('%')) {
            Some(v) => std::env::var(v).unwrap_or_default(),
            None if *part == "~" => std::env::var("HOME").or(std::env::var("USERPROFILE")).unwrap_or_default(),
            None if i == 0 && part.is_empty() => "/".into(),
            None => part.to_string(),
        };
        l = if part.contains('*') {
            let (a, b) = part.split_once('*').unwrap();
            l.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path())).filter(|d| d.is_dir() && d.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with(a) && n.ends_with(b) })).collect()
        } else {
            l.into_iter().map(|d| d.join(&part)).collect()
        };
        // What comes before the last "*" has to be there; the rest is made.
        if !parts[i + 1..].iter().any(|x| x.contains('*')) && part.contains('*') {
            l.retain(|d| d.is_dir());
        }
    }
    // Without a "*", the program's own folder has to be there: the first one below the variable.
    if !p.contains('*') {
        l.retain(|d| d.ancestors().nth(parts.len().saturating_sub(3)).is_some_and(|a| a.is_dir()));
    }
    l
}

/// Obsidian keeps a list of the plugins that are on.
fn switched(b: &Bridge, to: &std::path::Path, on: bool) -> Result<(), String> {
    if b.name != "obsidian" {
        return Ok(());
    }
    let p = to.parent().and_then(|p| p.parent()).ok_or("The vault has no settings")?.join("community-plugins.json");
    let mut l: Vec<String> = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let id = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if l.contains(&id) == on {
        return Ok(());
    }
    l.retain(|x| *x != id);
    if on {
        l.push(id);
    }
    std::fs::write(&p, serde_json::to_string_pretty(&l).unwrap()).map_err(|e| e.to_string())
}

/// What some programs want besides files.
fn after(b: &Bridge, to: &std::path::Path) -> Result<(), String> {
    switched(b, to, true)?;
    #[cfg(windows)]
    if b.name == "premiere" {
        crate::os::win::cep_without_signature()?;
    }
    Ok(())
}

fn gone(name: &str, id: u64) {
    if !crate::core::has_core() {
        return;
    }
    let core = crate::core::core();
    // Another window of the program has taken over.
    if core.bridges.links.lock().unwrap().get(name).is_some_and(|l| l.id != id) {
        return;
    }
    core.bridges.close(name);
    core.bridges.note(name, false, "gone");
    core.say(name, vec![]);
    core.bridges.say_who(core);
    core.wake_apps();
}

/// A line that a bridge said.
fn hear(name: &str, line: &str) {
    if !crate::core::has_core() {
        return;
    }
    let core = crate::core::core();
    let Ok(v) = serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}')) else { return };
    if let Some(id) = v["id"].as_u64() {
        core.bridges.note(name, false, line);
        if let Some(tx) = core.bridges.wait.lock().unwrap().remove(&id) {
            let _ = tx.send(match v.get("problem").and_then(Value::as_str) { Some(p) => Err(p.into()), None => Ok(v["gives"].clone()) });
        }
        return;
    }
    if let Some(l) = v["contexts"].as_array() {
        core.say(name, l.iter().filter_map(Value::as_str).map(|s| if s.contains(':') { s.to_string() } else { format!("{name}:{s}") }).collect());
    }
    if let Some(l) = v["variables"].as_object() {
        let mut w = core.world.write().unwrap();
        w.variables.extend(l.iter().map(|(k, v)| (format!("{name}.{k}"), v.clone())));
    }
    if let Some(e) = v["event"].as_str() {
        core.bridges.note(name, false, line);
        core.triggers.heard(core, &if e.contains(':') { e.to_string() } else { format!("{name}:{e}") }, v["with"].as_object().unwrap_or(&Map::new()));
    }
    if v["hello"].is_object() && let Some(l) = core.bridges.links.lock().unwrap().get_mut(name) {
        l.hello = v["hello"].clone();
    }
    if let Some(does) = v.get("does") && let Ok(d) = serde_json::from_value(does.clone()) {
        core.run(&d, v["with"].as_object().cloned().unwrap_or_default());
    }
}

/// Opens the door for add-ons inside of other programs. Where it is, and the word they have to say first, is in
/// `local/settings/bridges.json`, which only this person can read.
pub fn listen(core: &Arc<Core>) -> Result<u16, String> {
    let l = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let word = format!("{}{}", umodo_formats::ids::long(), umodo_formats::ids::short(8, |_| false));
    let v = json!({"port": port, "word": word}).to_string();
    // Add-ons know the main folder from when they were installed; the second place is for those that can't.
    std::fs::write(core.home.local("settings").join("bridges.json"), &v).map_err(|e| e.to_string())?;
    core.bridges.port.store(port as u64, Ordering::Relaxed);
    let c = Arc::downgrade(core);
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            if c.upgrade().is_none() {
                break;
            }
            let word = word.clone();
            std::thread::spawn(move || {
                let _ = meet(s, &word);
            });
        }
    });
    Ok(port)
}

fn meet(s: TcpStream, word: &str) -> std::io::Result<()> {
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut first = [0u8; 4];
    s.peek(&mut first)?;
    if &first == b"GET " {
        // Adobe's add-ons only speak WebSocket.
        return ws::meet(s, word);
    }
    let mut r = BufReader::new(s.try_clone()?);
    let mut l = String::new();
    r.read_line(&mut l)?;
    let v: Value = serde_json::from_str(l.trim()).unwrap_or_default();
    if v["word"] != word {
        return Ok(());
    }
    // Umodo itself, started once more, or a script: one question, one answer.
    if let Some(what) = v["call"].as_str() {
        let a = if crate::core::has_core() { crate::services::call(crate::core::core(), "", what, v["with"].clone()) } else { Err("Umodo is still starting".into()) };
        let a = match a { Ok(v) => json!({"gives": v}), Err(e) => json!({"problem": e}) };
        let mut s = s;
        return writeln!(s, "{a}");
    }
    s.set_read_timeout(None)?;
    if let Some(app) = v["helper"].as_str() {
        return crate::helpers::meet(s, r, app, &v);
    }
    let name = v["bridge"].as_str().unwrap_or("").to_string();
    let id = begin(&name, Arc::new(Mutex::new(Box::new(s))), v["hello"].clone());
    for l in r.lines().map_while(Result::ok) {
        hear(&name, &l);
    }
    gone(&name, id);
    Ok(())
}

fn begin(name: &str, say: Say, hello: Value) -> u64 {
    if !crate::core::has_core() {
        return 0;
    }
    let c = crate::core::core();
    if c.bridges.get(name).is_none_or(|b| b.off) {
        return 0;
    }
    let id = c.bridges.n.fetch_add(1, Ordering::Relaxed) + 1;
    c.bridges.joined(name, id, say, hello);
    c.bridges.say_who(c);
    c.wake_apps();
    id
}
