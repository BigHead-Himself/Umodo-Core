//! Settings: what can be set, as each app declares it, and what was set, a file for each app.

use crate::home::Home;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};
use umodo_formats::doc::File;
use umodo_formats::types::common::Head;
use umodo_formats::types::own::Settings as Doc;
use umodo_sdk::Setting;

#[derive(Default)]
pub struct Settings {
    folder: PathBuf,
    defs: RwLock<Vec<(String, String, Setting)>>,
    set: RwLock<BTreeMap<String, Map<String, Value>>>,
    undo: Mutex<Vec<(String, String, Option<Value>)>>,
    /// Counts up with every change.
    pub mark: AtomicU64,
}

impl Settings {
    pub fn open(h: &Home) -> Settings {
        let s = Settings { folder: h.settings_folder(), ..Default::default() };
        s.reload();
        s
    }

    pub fn path(&self, app: &str) -> PathBuf {
        self.folder.join(format!("{app}.json"))
    }

    /// Reads all files again: somebody may have written in them.
    pub fn reload(&self) {
        let mut all = BTreeMap::new();
        for e in std::fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|e| e == "json") && let Ok(f) = File::<Doc>::load(&p) {
                let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                all.insert(name, f.data.set);
            }
        }
        *self.set.write().unwrap() = all;
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    /// What an app can be set to.
    pub fn define(&self, app: &str, title: &str, all: Vec<Setting>) {
        let mut d = self.defs.write().unwrap();
        d.retain(|x| x.0 != app);
        d.extend(all.into_iter().map(|s| (app.to_string(), title.to_string(), s)));
    }

    /// App, the app's title, and the setting.
    pub fn all(&self) -> Vec<(String, String, Setting)> {
        self.defs.read().unwrap().clone()
    }

    pub fn usual(&self, app: &str, name: &str) -> Value {
        self.defs.read().unwrap().iter().find(|d| d.0 == app && d.2.name == name).map_or(Value::Null, |d| d.2.usual.clone())
    }

    /// What somebody has set, if anything.
    pub fn own(&self, app: &str, name: &str) -> Option<Value> {
        self.set.read().unwrap().get(app)?.get(name).cloned()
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

    /// Sets it at once, and keeps it. `None`: as it was at first.
    pub fn set(&self, app: &str, name: &str, v: Option<Value>) -> Result<(), String> {
        let before = self.own(app, name);
        if before == v {
            return Ok(());
        }
        self.write(app, name, v)?;
        let mut u = self.undo.lock().unwrap();
        // A slider that is dragged is one step.
        if !u.last().is_some_and(|l| l.0 == app && l.1 == name) {
            u.push((app.into(), name.into(), before));
        }
        Ok(())
    }

    fn write(&self, app: &str, name: &str, v: Option<Value>) -> Result<(), String> {
        let p = self.path(app);
        let mut f = File::<Doc>::load(&p).unwrap_or_else(|_| File::new(Doc { head: Head::new("settings", 1), of: app.into(), set: Map::new(), when: vec![] }));
        let v = v.filter(|v| *v != self.usual(app, name) || v.is_null());
        match &v {
            Some(v) => { f.data.set.insert(name.into(), v.clone()); }
            None => { f.data.set.shift_remove(name); }
        }
        f.save(&p)?;
        let mut all = self.set.write().unwrap();
        *all.entry(app.into()).or_default() = f.data.set.clone();
        self.mark.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Takes the last change back: which one it was.
    pub fn undo(&self) -> Option<(String, String)> {
        let (app, name, v) = self.undo.lock().unwrap().pop()?;
        self.write(&app, &name, v).ok()?;
        Some((app, name))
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
        for (k, v) in self.set.read().unwrap().get(app).into_iter().flatten() {
            m.entry(k.clone()).or_insert_with(|| v.clone());
        }
        json!(m)
    }
}
