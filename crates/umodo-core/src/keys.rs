//! Hotkeys: the sets that came with programs, those of apps, and somebody's own with all changes.

use crate::home::{Home, files};
use bindcore::{Code, Set, Table};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use umodo_formats::doc::File;
use umodo_formats::types::common::{Head, Things};
use umodo_formats::types::doo::{Change, Keys as KeySet};
use umodo_formats::types::run::{Context, Does, Hotkey};
use umodo_host::Manifest;
use umodo_shell::keys::plain;

/// Somebody's own hotkeys, and what they have changed about others.
pub const MINE: &str = "Mine";

#[derive(Default)]
pub struct HotKeys {
    /// Those that work in every program.
    pub global: RwLock<Arc<Table>>,
    /// Those and the ones of Umodo's own areas.
    pub all: RwLock<Arc<Table>>,
    apps: RwLock<Vec<Set>>,
    mine: RwLock<PathBuf>,
    pub mark: AtomicU64,
    /// Only keys that no keyboard has, F13 to F24, are taken from other programs. For tries beside one's daily work.
    pub tame: AtomicBool,
}

/// Takes the next keys for a field that sets a hotkey. Meanwhile no hotkey runs.
#[derive(Default)]
pub struct Recorder {
    on: AtomicBool,
    /// What is held now, in the order that it went down; the most that was held at once; what came of it.
    keys: Mutex<(Vec<Code>, Vec<Code>, Option<String>)>,
}

/// The key left of 1, whatever is printed on it.
const LEFT_OF_1: Code = Code(bindcore::PLACE + 0x29);

/// "Ctrl+Shift+G": of keys that are there twice, either one, unless it is alone or an AltGr.
fn written(l: &[Code]) -> String {
    l.iter().map(|c| if l.len() == 1 || c.0 == 0xA5 { *c } else { c.any_side() }.name()).collect::<Vec<_>>().join("+")
}

impl Recorder {
    pub fn begin(&self) {
        *self.keys.lock().unwrap() = Default::default();
        self.on.store(true, Ordering::Relaxed);
    }
    pub fn end(&self) {
        self.on.store(false, Ordering::Relaxed);
    }
    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// A key went down or up. True: it is taken, and nobody else gets it.
    pub fn feed(&self, code: Code, place: Option<Code>, down: bool) -> bool {
        if !self.is_on() {
            return false;
        }
        let c = if place == Some(LEFT_OF_1) { LEFT_OF_1 } else { code };
        let mut k = self.keys.lock().unwrap();
        // A plain click ends it, wherever it goes.
        if c == Code(1) && k.0.is_empty() {
            return false;
        }
        if c.is_wheel() || down {
            if !k.0.contains(&c) {
                k.0.push(c);
                k.1 = k.0.clone();
            }
        }
        if c.is_wheel() || !down {
            if k.1.contains(&c) {
                k.2 = Some(written(&k.1));
                self.on.store(false, Ordering::Relaxed);
            } else {
                // It was down before.
                return false;
            }
        }
        true
    }

    /// What is held so far.
    pub fn so_far(&self) -> String {
        written(&self.keys.lock().unwrap().0)
    }
    /// What was pressed, once.
    pub fn take(&self) -> Option<String> {
        self.keys.lock().unwrap().2.take()
    }
}

/// The commands of an app as a set of hotkeys: "drawdoo/pen".
pub fn of_app(m: &Manifest) -> Set {
    let mut keys = KeySet { head: Head { title: Some(m.title.clone()), icon: Some(m.icon.clone()), ..Head::new("keys", 1) }, ..Default::default() };
    for c in &m.commands {
        for (n, k) in c.keys.iter().enumerate() {
            let mut when: Vec<Context> = vec![];
            // A command of the whole app works in all of its areas; one of Umodo itself, or one that says so, everywhere.
            if !c.everywhere && (!c.area.is_empty() || m.name != "umodo") {
                let area = if c.area.is_empty() { m.name.clone() } else { format!("{}/{}", m.name, c.area) };
                when.push(Context::Is(Box::new(umodo_formats::types::run::Holds { area: Some(area), ..Default::default() })));
            }
            when.extend(c.when.iter().map(|w| Context::Name(w.clone())));
            let id = format!("{}{}{}", c.name, if c.area.is_empty() { String::new() } else { format!("-{}", c.area) }, if n > 0 { format!("-{}", n + 1) } else { String::new() });
            let mut infos = umodo_formats::types::common::Infos::default();
            infos.put("folder", if c.group.is_empty() { m.title.clone() } else { format!("{}/{}", m.title, c.group) });
            keys.keys.push(Hotkey { infos, hotkey: Some(plain(k)), id: Some(id), does: Some(Does::Doo(format!("{}:{}", m.name, c.name))), when, title: Some(c.title.clone()), about: Some(c.about.clone()).filter(|a| !a.is_empty()), ..Default::default() });
        }
    }
    Set { name: m.name.clone(), path: PathBuf::new(), user: false, keys }
}

/// Those of them that work in every program.
fn everywhere(m: &Manifest) -> Option<Set> {
    let l: Vec<umodo_host::Command> = m.commands.iter().filter(|c| c.everywhere).cloned().collect();
    (!l.is_empty()).then(|| of_app(&Manifest { commands: l, ..m.clone() }))
}

impl HotKeys {
    pub fn load(&self, h: &Home, apps: &[Arc<Manifest>], layout: &dyn Fn(char) -> Option<Code>) {
        *self.mine.write().unwrap() = h.assets("hotkeys").join(format!("{MINE}.ukeys"));
        // The windows have commands too, as an app has.
        *self.apps.write().unwrap() = apps.iter().map(|m| of_app(m)).chain([of_app(&umodo_shell::commands::manifest())]).collect();
        let mut sets: Vec<Set> = vec![];
        let mut own: Vec<Set> = vec![];
        for (root, from) in h.all("hotkeys") {
            for p in files(&root, &["ukeys"], &[]) {
                let Ok(f) = File::<KeySet>::load(&p) else { continue };
                let rel = p.strip_prefix(&root).unwrap_or(&p).with_extension("").to_string_lossy().replace('\\', "/");
                let user = from.is_empty();
                let s = Set { name: if user || from == "umodo" { rel } else if rel == from { from.clone() } else { format!("{from}/{rel}") }, path: p, user, keys: f.data };
                if user { own.push(s) } else { sets.push(s) }
            }
        }
        let mut global = Table::new(sets.iter().cloned().chain(apps.iter().filter_map(|m| everywhere(m))).chain(own.iter().cloned()).collect(), layout);
        if self.tame.load(Ordering::Relaxed) {
            for b in &mut global.all {
                b.off |= b.key.is_none_or(|k| !(0x7C..=0x87).contains(&k.0));
            }
        }
        *self.global.write().unwrap() = Arc::new(global);
        let all: Vec<Set> = sets.into_iter().chain(self.apps.read().unwrap().iter().cloned()).chain(own).collect();
        *self.all.write().unwrap() = Arc::new(Table::new(all, layout));
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub fn all(&self) -> Arc<Table> {
        self.all.read().unwrap().clone()
    }
    pub fn global(&self) -> Arc<Table> {
        self.global.read().unwrap().clone()
    }
    /// Whether one of those that work everywhere depends on somebody typing in a field.
    pub fn asks_field(&self) -> bool {
        self.global().all.iter().any(|b| b.when.iter().any(|w| serde_json::to_string(w).is_ok_and(|s| s.contains("text-field"))))
    }
    pub fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }

    /// Whether a hotkey is a command of one of Umodo's own areas, or of its windows. Those that work in every program are called
    /// "umodo/…" too.
    pub fn is_of_app(&self, id: &str) -> bool {
        id.split_once('/').is_some_and(|(s, n)| self.apps.read().unwrap().iter().any(|a| a.name == s && (s != "umodo" || a.keys.keys.good().any(|k| k.id.as_deref() == Some(n)))))
    }

    /// The file with somebody's own hotkeys.
    pub fn mine(&self) -> PathBuf {
        self.mine.read().unwrap().clone()
    }

    /// Changes something about a hotkey. Of one that a program brings, only what is different is written down.
    pub fn alter(&self, id: &str, f: impl FnOnce(&mut Hotkey)) -> Result<(), String> {
        let t = self.all();
        let b = t.get(id).ok_or("It isn't there any more")?;
        let mut to = b.hotkey.clone();
        f(&mut to);
        if b.user {
            return self.change(id, to);
        }
        // No contexts at all are an empty one, since what is left out stays as it was.
        if to.when.is_empty() {
            to.when.push(Context::Is(Default::default()));
        }
        let was = t.sets[b.set].keys.keys.each().find(|x| x.0 == b.n).map(|x| serde_json::to_value(x.1).unwrap_or_default()).unwrap_or_default();
        let mut d = serde_json::to_value(&to).unwrap_or_default();
        if let Some(m) = d.as_object_mut() {
            m.retain(|k, v| was.get(k.as_str()) != Some(v) && !(k == "when" && was.get("when").is_none() && *v == serde_json::json!([{}])));
        }
        let d: Hotkey = serde_json::from_value(d).map_err(|e| e.to_string())?;
        if d == Hotkey::default() { self.back(id) } else { self.change(id, d) }
    }

    fn edit(&self, f: impl FnOnce(&mut KeySet)) -> Result<(), String> {
        let p = self.mine.read().unwrap().clone();
        let mut d = File::<KeySet>::load(&p).unwrap_or_else(|_| File::new(KeySet { head: Head::new("keys", 1), ..Default::default() }));
        f(&mut d.data);
        d.save(&p).map(|_| ())
    }

    /// Changes a hotkey: its own file isn't touched if a program brought it.
    pub fn change(&self, id: &str, to: Hotkey) -> Result<(), String> {
        let t = self.all();
        if let Some(b) = t.get(id).filter(|b| b.user) {
            let s = &t.sets[b.set];
            let mut d = File::<KeySet>::load(&s.path).map_err(|e| format!("{e:?}"))?;
            if let Some(h) = d.data.keys.good_mut().nth(b.n) {
                let id = h.id.clone();
                *h = to;
                h.id = id;
            }
            return d.save(&s.path).map(|_| ());
        }
        self.edit(|k| {
            let rest: Vec<Change> = k.changes.good().filter(|c| c.of != id).cloned().collect();
            k.changes = Things::from(rest);
            k.changes.push(Change { of: id.into(), to });
        })
    }

    /// As the program brought it.
    pub fn back(&self, id: &str) -> Result<(), String> {
        self.edit(|k| {
            let rest: Vec<Change> = k.changes.good().filter(|c| c.of != id).cloned().collect();
            k.changes = Things::from(rest);
        })
    }

    pub fn is_changed(&self, id: &str) -> bool {
        self.all().sets.iter().filter(|s| s.user).any(|s| s.keys.changes.good().any(|c| c.of == id))
    }

    /// A new one: its id.
    pub fn add(&self, mut h: Hotkey) -> Result<String, String> {
        let id = h.id.clone().unwrap_or_else(|| umodo_formats::ids::short(5, |_| false));
        h.id = Some(id.clone());
        self.edit(|k| k.keys.push(h))?;
        Ok(format!("{MINE}/{id}"))
    }

    /// Deletes one's own; those of programs are only switched off.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        let t = self.all();
        let Some(b) = t.get(id) else { return Err("It isn't there any more".into()) };
        if !b.user {
            return self.change(id, Hotkey { off: true, ..Default::default() });
        }
        let s = &t.sets[b.set];
        let mut d = File::<KeySet>::load(&s.path).map_err(|e| format!("{e:?}"))?;
        let rest: Vec<Hotkey> = d.data.keys.good().enumerate().filter(|(n, _)| *n != b.n).map(|x| x.1.clone()).collect();
        d.data.keys = Things::from(rest);
        d.save(&s.path).map(|_| ())
    }
}

#[cfg(test)]
mod tests {

    /// Both are called "umodo/…", and a hotkey with the name of a command takes the place of the command's own one.
    #[test]
    fn umodos_own_hotkeys_dont_take_those_of_its_windows() {
        let own: serde_json::Value = serde_json::from_str(include_str!("../assets/hotkeys/umodo.ukeys")).unwrap();
        let m = umodo_shell::commands::manifest();
        for k in own["keys"].as_array().unwrap() {
            let id = k["id"].as_str().unwrap();
            assert!(m.commands.iter().all(|c| c.name != id), "{id} is a command of the windows as well");
        }
    }
}
