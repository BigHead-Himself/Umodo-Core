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
use umodo_formats::types::own::Package;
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
}

type Say = Arc<Mutex<Box<dyn Write + Send>>>;

struct Link {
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
            name: i.name, version: i.version, folder: i.folder, manifest: i.manifest, off: i.off,
        }).collect();
        *self.all.write().unwrap() = l;
        self.mark.fetch_add(1, Ordering::Relaxed);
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
        if let Some(l) = self.links.lock().unwrap().remove(name)
            && let Some(mut c) = l.child
        {
            let _ = c.kill();
            let _ = c.wait();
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
        self.links.lock().unwrap().insert(b.name.clone(), Link { say: Arc::new(Mutex::new(Box::new(i))), child: Some(child), since: Instant::now(), hello: Value::Null });
        self.mark.fetch_add(1, Ordering::Relaxed);
        let name = b.name.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(o).lines().map_while(Result::ok) {
                hear(&name, &l);
            }
            gone(&name);
        });
        Ok(())
    }

    /// How long the link is there.
    pub fn linked_for(&self, name: &str) -> Option<Duration> {
        self.links.lock().unwrap().get(name).map(|l| l.since.elapsed())
    }

    fn joined(&self, name: &str, say: Say, hello: Value) {
        self.links.lock().unwrap().insert(name.into(), Link { say, child: None, since: Instant::now(), hello });
        self.note(name, false, "connected");
    }
}

fn gone(name: &str) {
    if !crate::core::has_core() {
        return;
    }
    let core = crate::core::core();
    core.bridges.close(name);
    core.bridges.note(name, false, "gone");
    core.say(name, vec![]);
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
    let name = v["bridge"].as_str().unwrap_or("").to_string();
    s.set_read_timeout(None)?;
    begin(&name, Arc::new(Mutex::new(Box::new(s))), v["hello"].clone());
    for l in r.lines().map_while(Result::ok) {
        hear(&name, &l);
    }
    gone(&name);
    Ok(())
}

fn begin(name: &str, say: Say, hello: Value) {
    if crate::core::has_core() {
        crate::core::core().bridges.joined(name, say, hello);
    }
}
