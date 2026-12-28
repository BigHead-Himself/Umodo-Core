//! Packages: apps, plugins, bridges and themes that can be got. Until there is a server, the catalogue comes with the
//! program, and what it offers is made on this computer.

use crate::core::Core;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::sync::atomic::{AtomicU64, Ordering};
use umodo_formats::doc::File;
use umodo_formats::types::common::Head;
use umodo_formats::types::own::{Package, Setup, Uses};
use umodo_sdk::Manifest;
use umodo_shell::apps::Starter;

/// Where a server will say what there is.
pub const SERVER: &str = "https://catalog.umodo.invalid/v1";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Offer {
    pub name: String,
    /// "app", "plugin", "bridge", "theme", "doo".
    pub kind: String,
    pub title: String,
    pub icon: String,
    pub hue: f64,
    pub about: String,
    /// A longer text, in Markdown.
    pub text: String,
    pub by: String,
    pub version: String,
    pub category: String,
    pub tags: Vec<String>,
    pub stars: f64,
    pub votes: u64,
    pub gets: u64,
    pub size: u64,
    pub updated: String,
    /// USD; 0 is free.
    pub cost: f64,
    pub brings: Vec<String>,
    pub asks: Vec<String>,
    /// What is new in this version.
    pub news: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub name: String,
    pub kind: String,
    pub version: String,
    pub folder: PathBuf,
    pub off: bool,
    pub manifest: Package,
}

#[derive(Default)]
pub struct Packages {
    pub offers: RwLock<Vec<Offer>>,
    pub mark: AtomicU64,
}

/// The folder for a type of package.
pub fn folder(kind: &str) -> &'static str {
    match kind {
        "app" => "apps/users",
        "plugin" => "plugins",
        "bridge" => "bridges",
        "service" => "services",
        "companion" => "companions",
        _ => "assets",
    }
}

impl Packages {
    /// What the catalogue has. Placeholder: with a server, this is `GET {SERVER}/offers`, kept in `local/cache`.
    pub fn fetch(&self, core: &Core) {
        let mut l: Vec<Offer> = vec![];
        for (_, data) in crate::home::shipped("catalog") {
            if let Ok(mut o) = serde_json::from_slice::<Vec<Offer>>(data) {
                l.append(&mut o);
            }
        }
        if let Ok(s) = std::fs::read_to_string(core.home.local("cache").join("catalog.json")) && let Ok(mut o) = serde_json::from_str::<Vec<Offer>>(&s) {
            l.retain(|a| !o.iter().any(|b| a.name == b.name && a.kind == b.kind));
            l.append(&mut o);
        }
        *self.offers.write().unwrap() = l;
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }

    pub fn offer(&self, kind: &str, name: &str) -> Option<Offer> {
        self.offers.read().unwrap().iter().find(|o| o.kind == kind && o.name == name).cloned()
    }
}

impl Core {
    fn setup_path(&self) -> PathBuf {
        self.home.stuff().join("setup/setup.json")
    }

    pub fn installed(&self) -> Vec<Installed> {
        let uses = File::<Setup>::load(&self.setup_path()).map(|f| f.data.uses.good().cloned().collect::<Vec<Uses>>()).unwrap_or_default();
        self.home.each_package().into_iter().filter_map(|d| {
            let m = File::<Package>::load(&d.join("manifest.json")).ok()?.data;
            let kind = serde_json::to_value(m.r#type).ok()?.as_str()?.to_string();
            Some(Installed { off: uses.iter().any(|u| u.package == m.package && u.off), name: m.package.clone(), kind, version: m.version.clone(), folder: d, manifest: m })
        }).collect()
    }

    fn set_uses(&self, f: impl FnOnce(&mut Setup)) -> Result<(), String> {
        let p = self.setup_path();
        let mut d = File::<Setup>::load(&p).unwrap_or_else(|_| File::new(Setup { head: Head::new("setup", 1), uses: Default::default() }));
        f(&mut d.data);
        d.save(&p)?;
        self.packages.mark.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub fn switch_package(&self, name: &str, on: bool) -> Result<(), String> {
        self.set_uses(|s| {
            if !s.uses.good().any(|u| u.package == name) {
                s.uses.push(Uses { package: name.into(), ..Default::default() });
            }
            s.uses.good_mut().filter(|u| u.package == name).for_each(|u| u.off = !on);
        })?;
        self.bridges.load(self);
        Ok(())
    }

    /// Puts a package in the main folder. Placeholder: with a server, its files are downloaded and their signature
    /// checked; now a package is what came with the program, or only its manifest.
    pub fn get_package(&self, kind: &str, name: &str) -> Result<(), String> {
        let o = self.packages.offer(kind, name).ok_or("It isn't in the catalogue any more")?;
        let to = self.home.packages().join(folder(kind)).join(name).join(if o.version.is_empty() { "1.0.0" } else { &o.version });
        std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        let from = format!("{}s/{name}", if kind == "app" { "user-app" } else { kind });
        let mut any = false;
        for (p, data) in crate::home::shipped(&from) {
            let f = to.join(p.strip_prefix(&from).unwrap().trim_start_matches('/'));
            std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&f, data).map_err(|e| e.to_string())?;
            any = true;
        }
        if !any || !to.join("manifest.json").exists() {
            let m = json!({"umodo": "package/1", "title": o.title, "about": o.about, "icon": o.icon, "package": o.name, "type": if kind == "theme" || kind == "doo" { "assets" } else { kind }, "version": if o.version.is_empty() { "1.0.0" } else { &o.version }, "share": {"by": o.by}, "asks": o.asks});
            std::fs::write(to.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap()).map_err(|e| e.to_string())?;
        }
        // Older versions go once the new one is there.
        for e in std::fs::read_dir(to.parent().unwrap()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && *p != to) {
            let _ = std::fs::remove_dir_all(e);
        }
        self.set_uses(|s| if !s.uses.good().any(|u| u.package == name) {
            s.uses.push(Uses { package: name.into(), ..Default::default() })
        })?;
        self.bridges.load(self);
        self.reload();
        Ok(())
    }

    /// Takes a package away; its settings stay unless `all`.
    pub fn remove_package(&self, name: &str, all: bool) -> Result<(), String> {
        let i = self.installed().into_iter().find(|i| i.name == name).ok_or("It isn't installed")?;
        self.bridges.close(name);
        let up = i.folder.parent().map(Path::to_path_buf).unwrap_or(i.folder.clone());
        std::fs::remove_dir_all(&up).map_err(|e| format!("{}: {e}", up.display()))?;
        if all {
            let _ = std::fs::remove_file(self.settings.path(name));
        }
        self.set_uses(|s| {
            let rest: Vec<Uses> = s.uses.good().filter(|u| u.package != name).cloned().collect();
            s.uses = rest.into();
        })?;
        self.bridges.load(self);
        self.reload();
        Ok(())
    }

    /// What a package that is an app says of itself, in `app.json` beside its manifest: `<app> --manifest` writes it.
    pub fn app_of(i: &Installed) -> Option<Manifest> {
        serde_json::from_str(&std::fs::read_to_string(i.folder.join("app.json")).ok()?).ok()
    }

    /// How an app runs that is installed as a package: as a process of its own.
    pub fn program(self: &Arc<Core>, i: &Installed) -> Option<(Manifest, Starter)> {
        let m = Core::app_of(i)?;
        let runs = &i.manifest.runs;
        let sys = format!("{}-{}", std::env::consts::OS, if std::env::consts::ARCH == "x86_64" { "x64" } else { std::env::consts::ARCH });
        let words = runs.get(&sys).or(runs.get(std::env::consts::OS)).or(runs.get("any"))?.clone();
        let at: Map<String, Value> = [("folder".to_string(), json!(i.folder.to_string_lossy()))].into_iter().collect();
        let (folder, name, core) = (i.folder.clone(), m.name.clone(), self.clone());
        let start: Starter = Arc::new(move |bell| {
            let w: Vec<String> = words.iter().map(|w| metalcore::files::fill(w, &at)).collect();
            let mut c = std::process::Command::new(&w[0]);
            c.args(&w[1..]).current_dir(&folder);
            umodo_sdk::spawn(c, Arc::new(crate::services::For(core.clone(), name.clone())), bell).map_err(|e| format!("{}: {e}", w[0]))
        });
        Some((m, start))
    }

    /// The apps that are installed as packages and not switched off.
    pub fn programs(self: &Arc<Core>) -> Vec<(Manifest, Starter)> {
        self.installed().iter().filter(|i| i.kind == "app" && !i.off).filter_map(|i| self.program(i)).collect()
    }

    /// What there is newer than what is installed.
    pub fn updates(&self) -> Vec<Offer> {
        let l = self.packages.offers.read().unwrap();
        self.installed().iter().filter_map(|i| l.iter().find(|o| o.name == i.name && !o.version.is_empty() && umodo_formats::query::natural(&o.version, &i.version).is_gt()).cloned()).collect()
    }

    /// Placeholder for `POST {SERVER}/offers`: what would be sent is only put together.
    pub fn publish(&self, what: &str, with: &Value) -> Result<Value, String> {
        Ok(json!({"to": format!("{SERVER}/offers"), "what": what, "with": with, "sent": false}))
    }
}
