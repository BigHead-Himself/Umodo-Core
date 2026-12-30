//! What the windows of Umodo ask the core for: hotkeys as they were changed, workspaces, files and doos.

use crate::core::Core;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use umodo_formats::doc::File;
use umodo_formats::keys::Keys;
use umodo_formats::types::run::Does;
use umodo_formats::types::work::Work;
use umodo_sdk::{Args, Area};
use umodo_shell::keys::{Hot, plain};
use umodo_shell::shell::{Desk, Versions};

pub struct Of(pub Arc<Core>);

impl Of {
    /// "window", "app/explorer", "inner/explorer".
    fn folder(&self, what: &str) -> PathBuf {
        let w = self.0.home.assets("workspaces");
        match what.split_once('/') {
            Some(("app", a)) => w.join(format!("app-{a}")),
            Some((_, a)) => w.join(format!("app-{a}")).join("areas"),
            None => w.join("global"),
        }
    }
    fn shipped(&self, what: &str) -> PathBuf {
        let w = self.0.home.shipped_folder().join("workspaces");
        match what.split_once('/') {
            Some(("app", a)) => w.join(format!("app-{a}")),
            Some((_, a)) => w.join(format!("app-{a}")).join("areas"),
            None => w.join("global"),
        }
    }
}

impl Desk for Of {
    fn hotkeys(&self, from_apps: Vec<Hot>) -> Vec<Hot> {
        let t = self.0.keys.all();
        let mut out = vec![];
        let mut n = std::collections::HashMap::<(String, String, String), usize>::new();
        for mut h in from_apps {
            // The same name as in `keys::of_app`.
            let k = n.entry((h.app.clone(), h.command.clone(), h.area.clone())).or_insert(0);
            *k += 1;
            let app = if h.app.is_empty() { "umodo" } else { &h.app };
            let id = format!("{app}/{}{}{}", h.command, if h.area.is_empty() { String::new() } else { format!("-{}", h.area) }, if *k > 1 { format!("-{k}") } else { String::new() });
            match t.get(&id) {
                Some(b) if b.off => continue,
                Some(b) => {
                    if let Some(keys) = b.hotkey.hotkey.as_ref().and_then(|k| Keys::read(&plain(k)).ok()) {
                        h.keys = keys;
                    }
                    out.push(h);
                }
                None => out.push(h),
            }
        }
        out
    }

    fn run(&self, what: &str, args: &Value, _from: Option<Area>) -> Result<Value, String> {
        let c = &self.0;
        let m = args.as_object().cloned().unwrap_or_default();
        if what == "open" || what == "open-file" {
            let p = args["path"].as_str().unwrap_or("");
            return match c.app_for(std::path::Path::new(p)) {
                Some((app, kind)) => Ok(json!({"app": app, "kind": kind, "how": args["how"].as_str().unwrap_or("best"), "state": {"path": p}})),
                None => c.sys.open(p).map(|_| Value::Null),
            };
        }
        let d = match args.get("does") {
            Some(d) if what == "does" => serde_json::from_value(d.clone()).map_err(|e| e.to_string())?,
            _ if crate::core::BUILT.iter().any(|b| b.name == what) => Does::Doo(format!("umodo:{what}")),
            _ => Does::Doo(what.into()),
        };
        c.run(&d, m);
        Ok(Value::Null)
    }

    fn saved(&self, what: &str) -> Vec<String> {
        let mut l: Vec<String> = [self.folder(what), self.shipped(what)].iter().flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>()).filter(|p| p.extension().is_some_and(|e| e == "uwork")).map(|p| p.file_stem().unwrap_or_default().to_string_lossy().into_owned()).filter(|n| !n.starts_with('_')).collect();
        l.sort_by(|a, b| umodo_formats::query::natural(a, b));
        l.dedup();
        l
    }

    fn save(&self, what: &str, name: &str, work: &Work) -> Result<(), String> {
        let f = self.folder(what);
        std::fs::create_dir_all(&f).map_err(|e| e.to_string())?;
        let n: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
        File::new(work.clone()).save(&f.join(format!("{n}.uwork"))).map(|_| ())
    }

    fn load(&self, what: &str, name: &str) -> Option<Work> {
        [self.folder(what), self.shipped(what)].iter().find_map(|f| File::<Work>::load(&f.join(format!("{name}.uwork"))).ok()).map(|f| f.data)
    }

    fn contexts(&self) -> Vec<String> {
        self.0.world.read().unwrap().said.iter().cloned().collect()
    }

    fn setting(&self, name: &str) -> Value {
        self.0.settings.get("umodo", name)
    }

    fn mouse(&self) -> Option<((i32, i32), [i32; 4], f32)> {
        let m = self.0.sys.mouse();
        let s = self.0.sys.screen(m);
        (s.work[2] > s.work[0]).then_some((m, s.work, s.scale))
    }

    fn versions(&self, app: &str) -> Versions {
        self.0.versions.read().unwrap().get(app).cloned().unwrap_or_default()
    }

    fn switch(&self, app: &str, version: &str) {
        // The app that is closed for it needs the windows, which are what is asking here.
        let (c, app, version) = (self.0.clone(), app.to_string(), version.to_string());
        std::thread::spawn(move || {
            if let Err(e) = c.switch_version(&app, &version) {
                c.toast("circle-alert", e);
            }
        });
    }

    fn here(&self, at: Option<(&str, &BTreeSet<String>)>) {
        let c = &self.0;
        c.in_front.store(at.is_some(), Ordering::Relaxed);
        {
            let mut w = c.world.write().unwrap();
            w.area = at.map_or(String::new(), |a| a.0.to_string());
            w.text_field = at.is_some_and(|a| a.1.contains("core:text-field"));
        }
        c.say("windows", at.map_or(vec![], |a| a.1.iter().cloned().collect()));
    }

    fn gone(&self, app: &str) {
        self.0.say(app, vec![]);
    }
}

/// The arguments of a command as a map.
pub fn args(v: Value) -> Args {
    Args(v)
}
