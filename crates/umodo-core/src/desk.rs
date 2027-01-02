//! What the windows of Umodo ask the core for: hotkeys as they were changed, workspaces, files and doos.

use crate::core::Core;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use umodo_formats::doc::File;
use umodo_formats::keys::Keys;
use umodo_formats::types::run::{Context, Does, Holds, HotkeyType};
use umodo_formats::types::work::Work;
use umodo_host::{Args, Area};
use umodo_shell::keys::{Hot, plain};
use umodo_shell::sheet::{Line, Runs};
use umodo_shell::shell::{Added, Desk, Versions};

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

    fn sheet(&self, apps: &[String]) -> Option<Vec<Line>> {
        let (t, now) = (self.0.keys.all(), self.0.now());
        let world = self.0.world.read().unwrap();
        let wrong: BTreeSet<&str> = t.wrong.iter().map(|w| w.0.as_str()).collect();
        Some(t.all.iter().filter(|b| !b.off && !wrong.contains(b.id.as_str())).filter_map(|b| {
            let h = &b.hotkey;
            let keys = Keys::read(&plain(h.hotkey.as_deref()?)).ok()?;
            let of = t.sets[b.set].name.split('/').next().unwrap_or("").to_string();
            // A command of an app or of the windows, and not a hotkey that somebody or a package brought.
            let command = !b.user && self.0.keys.is_of_app(&b.id);
            let its = command && of != "umodo";
            let (mut area, mut when, mut holds) = (String::new(), vec![], true);
            for c in &b.when {
                match c {
                    Context::Name(n) => when.push(umodo_shell::sheet::context(n, if its { &of } else { "" })),
                    Context::Is(is) => {
                        // Those of other programs don't work in these windows.
                        if is.app.as_ref().is_some_and(|a| !a.all().iter().any(|a| a.to_lowercase().starts_with("umodo"))) {
                            return None;
                        }
                        area = is.area.as_deref().unwrap_or(&area).to_lowercase();
                        when.extend(is.text_field.map(|on| if on { "core:text-field".to_string() } else { "!core:text-field".into() }));
                        let rest = Holds { app: None, area: None, text_field: None, ..(**is).clone() };
                        holds &= rest == Holds::default() || world.holds(&Context::Is(Box::new(rest)), &now);
                    }
                }
            }
            let of = if !area.is_empty() { area.split('/').next().unwrap_or("").to_string() } else if its { of } else { String::new() };
            if !area.is_empty() && !apps.contains(&of) {
                return None;
            }
            let does: Vec<String> = match &h.title {
                Some(t) if command => vec![t.clone()],
                _ => [&h.does, &h.does_twice, &h.does_after].into_iter().flatten().map(|d| self.0.say_does(d)).collect(),
            };
            // A name that somebody gave it stands before what it is about.
            let about = [h.title.as_ref().filter(|t| !does.contains(t)), h.about.as_ref()].into_iter().flatten().cloned().collect::<Vec<_>>().join(": ");
            let run = match &h.does {
                Some(Does::Doo(d)) if let Some((app, command)) = d.split_once(':').filter(|(a, _)| *a == "umodo" || apps.iter().any(|x| x == a)) => Runs::Command { app: if app == "umodo" { String::new() } else { app.into() }, command: command.into() },
                d => Runs::Does(serde_json::to_value(d).unwrap_or_default()),
            };
            let kind = if b.kind == HotkeyType::Press { String::new() } else { bindcore::table::kind_name(&b.kind).to_lowercase() };
            let folder = h.infos.0.get("folder").and_then(Value::as_str).unwrap_or("").to_string();
            Some(Line { id: b.id.clone(), of, folder, keys, said: String::new(), kind, does, about, area, when, holds, run })
        }).collect())
    }

    fn remember(&self, what: &str, value: &Value) {
        let f = self.0.home.local("windows").join(format!("{what}.json"));
        if f.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) {
            let _ = std::fs::write(f, value.to_string());
        }
    }

    fn remembered(&self, what: &str) -> Value {
        std::fs::read(self.0.home.local("windows").join(format!("{what}.json"))).ok().and_then(|s| serde_json::from_slice(&s).ok()).unwrap_or_default()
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

    fn added(&self, to: &str) -> Vec<Added> {
        // Asked with every picture: it is made once, when the packages were looked at.
        self.0.packages.adds.read().unwrap().iter().filter(|a| a.to == to && (a.when.is_empty() || self.0.holds(&a.when))).map(|a| a.button.clone()).collect()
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

    fn hand_over(&self, app: &str, command: &str, args: &Args) -> bool {
        self.0.helpers.hand_over(app, command, &args.0)
    }
}

/// The arguments of a command as a map.
pub fn args(v: Value) -> Args {
    Args(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Home, sys::Nothing};

    /// The hotkeys of the windows are in the list with those of the apps, and can be changed and switched off as they can.
    #[test]
    fn hotkeys_of_the_windows_can_be_changed() {
        let root = std::env::temp_dir().join(format!("umodo-desk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let c = Core::open(Home::open(&root).unwrap(), Arc::new(Nothing), vec![]);
        let desk = Of(c.clone());
        let id = "umodo/new-app-tab";
        assert!(c.keys.is_of_app(id) && !c.keys.is_of_app("umodo/launcher"), "the launcher's works in every program");
        assert!(c.keys.global().get(id).is_none() && c.keys.global().get("umodo/launcher").is_some());
        let own = || umodo_shell::keys::of(&umodo_shell::commands::manifest()).into_iter().filter(|h| h.command == "new-app-tab").map(|mut h| { h.app.clear(); h }).collect::<Vec<_>>();
        let keys = || (desk.sheet(&[]).unwrap().into_iter().find(|l| l.id == id).map(|l| (umodo_shell::keys::shown(&l.keys), l.does.concat())), desk.hotkeys(own()).first().map(|h| umodo_shell::keys::shown(&h.keys)));
        assert_eq!(keys(), (Some(("Ctrl+N".into(), "New app tab".into())), Some("Ctrl+N".into())));
        c.keys.alter(id, |h| h.hotkey = Some("Ctrl+Alt+T".into())).unwrap();
        c.reload_keys();
        assert_eq!(keys(), (Some(("Ctrl+Alt+T".into(), "New app tab".into())), Some("Ctrl+Alt+T".into())));
        c.keys.alter(id, |h| h.off = true).unwrap();
        c.reload_keys();
        assert_eq!(keys(), (None, None));
        c.keys.back(id).unwrap();
        c.reload_keys();
        assert!(keys().0.is_some_and(|k| k.0 == "Ctrl+N"));
        assert_eq!(c.say_doo("umodo:tiling").0, "Tiling mode");
        c.end();
        let _ = std::fs::remove_dir_all(&root);
    }

    /// What a plugin adds to a place is there while the plugin is on and its contexts hold, in the order that it says.
    #[test]
    fn packages_add_buttons_to_the_windows() {
        let root = std::env::temp_dir().join(format!("umodo-adds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let c = Core::open(Home::open(&root).unwrap(), Arc::new(Nothing), vec![]);
        let desk = Of(c.clone());
        let to = umodo_shell::shell::BESIDE_SAVED;
        assert!(desk.added(to).is_empty());
        let d = root.join("packages/plugins/tidy/1.0.0");
        std::fs::create_dir_all(&d).unwrap();
        let adds = json!([
            {"to": to, "title": "Second", "does": "umodo:palette", "order": 2},
            {"to": to, "icon": "hash", "does": ["umodo:launcher", {"doo": "tidy/up.ps1"}]},
            {"to": "idex:page-bar", "title": "Elsewhere", "does": "umodo:palette"},
            {"to": to, "title": "Sometimes", "does": "umodo:palette", "when": ["tidy:much"], "order": 3},
            {"to": to, "title": "Runs nothing"},
        ]);
        std::fs::write(d.join("manifest.json"), json!({"umodo": "package/1", "title": "Tidy", "about": "Tidies up", "icon": "brush", "package": "tidy", "type": "plugin", "version": "1.0.0", "adds": adds}).to_string()).unwrap();
        c.look_at_packages();
        let all = || desk.added(to).into_iter().map(|a| (a.id, a.icon, a.title, a.about)).collect::<Vec<_>>();
        let of = |id: &str, icon: &str, title: &str| (id.to_string(), icon.to_string(), title.to_string(), "Tidies up".to_string());
        let (first, second) = (of("tidy/1", "hash", "Tidy"), of("tidy/0", "brush", "Second"));
        assert_eq!(all(), [first.clone(), second.clone()]);
        assert_eq!(desk.added(to)[0].does, json!(["umodo:launcher", {"doo": "tidy/up.ps1"}]));
        c.say("tidy", vec!["tidy:much".into()]);
        assert_eq!(all(), [first, second, of("tidy/3", "brush", "Sometimes")]);
        c.switch_package("tidy", false).unwrap();
        assert!(all().is_empty());
        c.end();
        let _ = std::fs::remove_dir_all(&root);
    }
}
