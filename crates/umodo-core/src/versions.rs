//! Which version of the core and of each app runs, out of those that are beside each other. `umodo.json` says it, unless the
//! newest is always to be opened.

use crate::core::Core;
use crate::home::{Home, VERSION};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use umodo_formats::doc::File;
use umodo_formats::types::own::Main;
use umodo_formats::types::run::Does;
use umodo_formats::versions::{tidy, within};
pub use umodo_shell::shell::Versions;

/// The versions of an app that go with this core. None does: all of them, and the app says why it can't be used.
fn fitting(up: &Path) -> Vec<String> {
    let all = within(up);
    if all.len() < 2 {
        return all;
    }
    let l: Vec<String> = all.iter().filter(|v| Core::way(&up.join(v)).is_ok()).cloned().collect();
    if l.is_empty() { all } else { l }
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl Home {
    /// The program of one version of the core.
    pub fn program(root: &Path, version: &str) -> Option<PathBuf> {
        Some(root.join("core").join(version).join("code").join(if cfg!(windows) { "umodo.exe" } else { "umodo" })).filter(|p| !version.is_empty() && p.is_file())
    }

    /// The versions of the core that can be started, the oldest first.
    pub fn cores(root: &Path) -> Vec<String> {
        within(&root.join("core")).into_iter().filter(|v| Home::program(root, v).is_some()).collect()
    }

    /// Whether the newest versions are always opened. This is asked before the settings are there.
    pub fn always_newest(root: &Path) -> bool {
        crate::settings::at_once(root, "newest") == Some(Value::Bool(true))
    }

    /// The program that is started: the newest one, or that of the version that `umodo.json` names.
    pub fn chosen(root: &Path) -> Option<PathBuf> {
        let said = || File::<Main>::load(&root.join("umodo.json")).ok().and_then(|f| Home::program(root, &f.data.core));
        let newest = || Home::cores(root).last().and_then(|v| Home::program(root, v));
        if Home::always_newest(root) { newest() } else { said().or_else(newest) }
    }

    /// The version of an app that runs. `up` is the folder with all of them.
    pub(crate) fn runs(&self, up: &Path) -> Option<String> {
        let said = self.runs.read().unwrap().get(&name(up)).filter(|v| up.join(v).is_dir()).cloned();
        said.or_else(|| fitting(up).pop())
    }

    fn change_main(&self, f: impl FnOnce(&mut Main)) -> Result<(), String> {
        let p = self.root.join("umodo.json");
        let mut m = File::<Main>::load(&p).map_err(|e| e.to_string())?;
        let before = (m.data.core.clone(), m.data.packages.clone());
        f(&mut m.data);
        if before != (m.data.core.clone(), m.data.packages.clone()) {
            m.save(&p)?;
        }
        Ok(())
    }

    /// From now on this version of an app runs. None: it is gone.
    pub(crate) fn run_version(&self, app: &str, version: Option<&str>) -> Result<(), String> {
        let put = |l: &mut BTreeMap<String, String>| match version {
            Some(v) => drop(l.insert(app.into(), v.into())),
            None => drop(l.remove(app)),
        };
        put(&mut self.runs.write().unwrap());
        self.change_main(|m| put(&mut m.packages))
    }

    /// Decides when Umodo starts which version of each app runs, and writes it down: one that comes later waits until somebody
    /// chooses it. `keeps`: the apps that stay at their version in any case.
    pub(crate) fn choose(&self, keeps: &[String]) -> Result<(), String> {
        let newest = Home::always_newest(&self.root);
        let apps = self.packages().join("apps");
        let mut runs = BTreeMap::new();
        let r = self.change_main(|m| {
            for up in ["main", "users"].map(|k| apps.join(k)).iter().flat_map(|k| within(k).into_iter().map(|a| k.join(a)).collect::<Vec<_>>()) {
                let (app, mut l) = (name(&up), fitting(&up));
                let said = m.packages.get(&app).filter(|v| l.contains(v) && (!newest || keeps.contains(&app))).cloned();
                if let Some(v) = said.or_else(|| l.pop()) {
                    m.packages.insert(app.clone(), v.clone());
                    runs.insert(app, v);
                }
            }
            let me = std::env::current_exe().and_then(|p| p.canonicalize()).ok();
            if me.is_some() && me == Home::program(&self.root, VERSION).and_then(|p| p.canonicalize().ok()) {
                m.core = VERSION.into();
                tidy(&self.root.join("core"), VERSION, m.keep.unwrap_or(3) as usize);
            }
        });
        *self.runs.write().unwrap() = runs;
        r
    }

    /// How many older versions stay beside the one that runs.
    pub(crate) fn keep(&self) -> usize {
        File::<Main>::load(&self.root.join("umodo.json")).ok().and_then(|f| f.data.keep).unwrap_or(3) as usize
    }
}

impl Core {
    /// Looks again which versions there are, and shows it.
    pub fn look_at_versions(self: &Arc<Core>) {
        let mut all = BTreeMap::new();
        let cores = Home::cores(&self.home.root);
        if cores.iter().any(|v| v == VERSION) {
            all.insert(String::new(), Versions { now: VERSION.into(), all: cores });
        }
        for (app, folder) in self.packages.apps.read().unwrap().iter() {
            if let Some(up) = folder.parent() {
                all.insert(app.clone(), Versions { now: name(folder), all: fitting(up) });
            }
        }
        if *self.versions.read().unwrap() != all {
            *self.versions.write().unwrap() = all;
            self.wake_apps();
        }
    }

    /// Goes on with another version of an app, or of Umodo itself (""): it is started again, as it was.
    pub fn switch_version(self: &Arc<Core>, app: &str, version: &str) -> Result<(), String> {
        let no = || format!("Version {version} isn't there any more");
        if app.is_empty() {
            Home::program(&self.home.root, version).ok_or_else(no)?;
            self.home.change_main(|m| m.core = version.into())?;
            *self.next.write().unwrap() = Some(version.into());
            self.run(&Does::Doo("umodo:restart".into()), Map::new());
            return Ok(());
        }
        let i = self.installed().into_iter().find(|i| i.name == app).ok_or("It isn't installed")?;
        let up = i.folder.parent().ok_or_else(no)?;
        if !up.join(version).is_dir() {
            return Err(no());
        }
        if i.keeps && fitting(up).last().is_some_and(|l| l == version) {
            self.alter_package(app, |u| u.keeps = false)?;
        }
        self.close_app(app);
        self.home.run_version(app, Some(version))?;
        self.changed_packages();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions_wait_until_they_are_chosen() {
        let root = std::env::temp_dir().join(format!("umodo-choose-{}", std::process::id()));
        let open = || {
            let h = Home::open(&root).unwrap();
            h.choose(&["stays".into()]).unwrap();
            h
        };
        let app = |a: &str, v: &str, link: u32| {
            let d = root.join("packages/apps/main").join(a).join(v);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("app.json"), json!({"link": link}).to_string()).unwrap();
        };
        let core = |v: &str| {
            std::fs::create_dir_all(root.join("core").join(v).join("code")).unwrap();
            std::fs::write(root.join("core").join(v).join("code").join(if cfg!(windows) { "umodo.exe" } else { "umodo" }), "").unwrap();
        };
        let runs = |h: &Home| h.each_package().iter().map(|p| h.short(p).replace("packages/apps/main/", "")).collect::<Vec<_>>();
        let started = || name(Home::chosen(&root).unwrap().parent().unwrap().parent().unwrap());
        app("one", "0.1.0", umodo_host::LINK);
        app("stays", "0.1.0", umodo_host::LINK);
        core(VERSION);
        let h = open();
        app("one", "0.1.1-test.1", umodo_host::LINK);
        app("one", "0.1.1-test.2", umodo_host::LINK);
        app("one", "0.2.0", 1);
        // One with a contract is offered as long as the core has all of it.
        let said = |v: &str, contract: u32| std::fs::write(root.join("packages/apps/main/thin").join(v).join("app.json"), json!({"contract": contract, "name": "thin"}).to_string()).unwrap();
        for (v, contract) in [("0.1.0", 1), ("0.2.0", umodo_host::run::CONTRACT), ("0.3.0", umodo_host::run::CONTRACT + 1)] {
            app("thin", v, 0);
            said(v, contract);
        }
        assert_eq!(fitting(&root.join("packages/apps/main/thin")), ["0.1.0", "0.2.0"]);
        std::fs::remove_dir_all(root.join("packages/apps/main/thin")).unwrap();
        app("stays", "0.1.1", umodo_host::LINK);
        core("9.0.0");
        assert_eq!(runs(&h), ["one/0.1.0", "stays/0.1.0"]);
        let h = open();
        assert_eq!(runs(&h), ["one/0.1.0", "stays/0.1.0"], "nor do they take over with the next start");
        assert_eq!(started(), VERSION);
        assert_eq!(fitting(&root.join("packages/apps/main/one")), ["0.1.0", "0.1.1-test.1", "0.1.1-test.2"], "one for another core isn't offered");
        h.run_version("one", Some("0.1.1-test.1")).unwrap();
        assert_eq!(runs(&open()), ["one/0.1.1-test.1", "stays/0.1.0"]);

        let set = root.join("your-stuff/setup/settings/umodo.json");
        std::fs::write(&set, r#"{"umodo": "settings/1", "of": "umodo", "set": {"newest": true}}"#).unwrap();
        assert_eq!(runs(&open()), ["one/0.1.1-test.2", "stays/0.1.0"], "but for the one that is to stay");
        assert_eq!(started(), "9.0.0");
        std::fs::remove_file(&set).unwrap();
        assert_eq!(runs(&open()), ["one/0.1.1-test.2", "stays/0.1.0"]);

        // Should the version be gone that was chosen, there is another one.
        std::fs::remove_dir_all(root.join("packages/apps/main/one/0.1.1-test.2")).unwrap();
        std::fs::remove_dir_all(root.join("core").join(VERSION)).unwrap();
        assert_eq!(runs(&h), ["one/0.1.1-test.1", "stays/0.1.0"]);
        assert_eq!(started(), "9.0.0");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
