//! Packages: apps, plugins, bridges and themes that can be got. Until there is a server, the catalogue comes with the
//! program, and what it offers is made on this computer.

use crate::core::Core;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::sync::atomic::{AtomicU64, Ordering};
use umodo_thin::{self as thin, Way};
use umodo_formats::doc::File;
use umodo_formats::types::common::Head;
use umodo_formats::types::own::{Package, Setup, Uses};
use umodo_host::Manifest;
use umodo_shell::apps::Starter;
use umodo_shell::shell::Added;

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
    /// Pictures of it at work: files beside the catalogue.
    pub pictures: Vec<String>,
    /// For plugins: the apps that they are for.
    pub fits: Vec<String>,
    /// "windows", "linux", "macos", "android", "ios". Empty: all of them.
    pub systems: Vec<String>,
    /// Its source can be read.
    pub open: bool,
    pub versions: Vec<Version>,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    pub version: String,
    pub at: String,
    pub says: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Comment {
    pub by: String,
    pub stars: u32,
    pub text: String,
}

/// What a package can ask for: its word, what people read, its icon, and what of the core needs it.
pub const ASKS: &[(&str, &str, &str, &[&str])] = &[
    ("program:read", "Read what is open in it", "eye", &[]),
    ("program:change", "Change what is open in it", "pencil", &[]),
    ("program:code", "Run code in it", "code", &[]),
    ("files:read", "Read your files", "file-search", &["read"]),
    ("files:write", "Change your files", "file-pen", &["write", "trash"]),
    ("run", "Run doos and open programs", "play", &["run", "open"]),
    ("clipboard", "Read and set the clipboard", "clipboard", &["clip", "copy"]),
    ("windows", "See which windows are open", "app-window", &["windows"]),
    ("web", "Use the internet", "globe", &[]),
    ("keys", "Press keys for you", "keyboard", &["send"]),
    ("settings", "Change settings of Umodo", "settings", &["set"]),
];

/// How far a package has been got.
#[derive(Clone, Debug, PartialEq)]
pub enum Getting {
    /// This much of it, from 0 to 1.
    At(f32),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub name: String,
    pub kind: String,
    pub version: String,
    pub folder: PathBuf,
    pub off: bool,
    pub manifest: Package,
    pub denies: Vec<String>,
    pub keeps: bool,
}

/// Something that a package adds to a place of Umodo's windows.
#[derive(Clone, Debug, PartialEq)]
pub struct Addition {
    pub to: String,
    pub when: Vec<umodo_formats::types::run::Context>,
    pub button: Added,
}

#[derive(Default)]
pub struct Packages {
    pub offers: RwLock<Vec<Offer>>,
    pub mark: AtomicU64,
    /// What is being got now, by its name.
    pub getting: RwLock<BTreeMap<String, Getting>>,
    /// Names whose download is to stop.
    stop: RwLock<Vec<String>>,
    /// Apps that are programs of their own and that the windows know: their names and folders.
    pub(crate) apps: RwLock<BTreeMap<String, PathBuf>>,
    denies: RwLock<BTreeMap<String, Vec<String>>>,
    /// What the packages that are on add to places of the windows, in their order.
    pub(crate) adds: RwLock<Vec<Addition>>,
}

/// What one package adds, as far as it is a button that runs something.
fn additions(i: &Installed) -> impl Iterator<Item = (f64, Addition)> {
    let head = &i.manifest.head;
    i.manifest.adds.iter().enumerate().filter_map(move |(n, a)| {
        let does = serde_json::to_value(a.does.as_ref()?).ok()?;
        let said = |l: [&Option<String>; 2], or: &str| l.into_iter().flatten().next().cloned().unwrap_or(or.into());
        let button = Added { id: format!("{}/{n}", i.name), icon: said([&a.icon, &head.icon], "puzzle"), title: said([&a.title, &head.title], &i.name), about: head.about.clone().unwrap_or_default(), does };
        Some((a.order.unwrap_or(0.0), Addition { to: a.to.clone(), when: a.when.clone(), button }))
    })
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

    fn written_uses(&self) -> Vec<Uses> {
        File::<Setup>::load(&self.setup_path()).map(|f| f.data.uses.good().cloned().collect()).unwrap_or_default()
    }

    /// The packages that stay at their version until somebody updates them.
    pub(crate) fn kept_packages(&self) -> Vec<String> {
        self.written_uses().into_iter().filter(|u| u.keeps).map(|u| u.package).collect()
    }

    pub fn installed(&self) -> Vec<Installed> {
        let uses = self.written_uses();
        self.home.each_package().into_iter().filter_map(|d| {
            let m = File::<Package>::load(&d.join("manifest.json")).ok()?.data;
            let kind = serde_json::to_value(m.r#type).ok()?.as_str()?.to_string();
            let u = uses.iter().find(|u| u.package == m.package).cloned().unwrap_or_default();
            Some(Installed { off: u.off, denies: u.denies, keeps: u.keeps, name: m.package.clone(), kind, version: m.version.clone(), folder: d, manifest: m })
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

    /// Changes what is written down about a package.
    pub fn alter_package(&self, name: &str, f: impl Fn(&mut Uses)) -> Result<(), String> {
        self.set_uses(|s| {
            if !s.uses.good().any(|u| u.package == name) {
                s.uses.push(Uses { package: name.into(), ..Default::default() });
            }
            s.uses.good_mut().filter(|u| u.package == name).for_each(&f);
        })?;
        self.look_at_packages();
        Ok(())
    }

    pub fn switch_package(self: &Arc<Core>, name: &str, on: bool) -> Result<(), String> {
        if !on {
            self.bridges.close(name);
        }
        self.alter_package(name, |u| u.off = !on)?;
        self.bridges.load(self);
        self.look_at_apps();
        self.reload();
        Ok(())
    }

    /// The plugins that are left while all others are off because of "Without plugins". None: they are as they are.
    pub fn only_plugins(&self) -> Option<Vec<String>> {
        serde_json::from_value(self.settings.get("plugins", "only")).ok()
    }

    /// Turns all plugins off for now, but these.
    pub fn without_plugins(&self, but: Option<Vec<String>>) {
        let _ = self.settings.set("plugins", "only", but.map(|b| json!(b)));
        self.look_at_packages();
        self.reload();
    }

    /// Which packages are off, and what the others may not do.
    pub fn look_at_packages(&self) {
        let l = self.installed();
        let only = self.only_plugins();
        let off = |i: &Installed| i.off || i.kind == "plugin" && only.as_ref().is_some_and(|o| !o.contains(&i.name));
        *self.home.off.write().unwrap() = l.iter().filter(|i| off(i)).map(|i| i.folder.clone()).collect();
        let mut adds: Vec<(f64, Addition)> = l.iter().filter(|i| !off(i)).flat_map(additions).collect();
        adds.sort_by(|a, b| a.0.total_cmp(&b.0));
        *self.packages.adds.write().unwrap() = adds.into_iter().map(|a| a.1).collect();
        let news = self.updates().len();
        let mut said: Vec<String> = l.iter().filter(|i| !off(i)).map(|i| format!("{}/{}", match i.kind.as_str() { "plugin" => "plugins:on", _ => "moapps:installed" }, i.name)).collect();
        if news > 0 {
            said.push("moapps:updates".into());
        }
        if only.is_some() {
            said.push("plugins:none".into());
        }
        self.world.write().unwrap().variables.insert("moapps.updates".into(), json!(news));
        self.say("packages", said);
        self.bridges.say_who(self);
        *self.packages.denies.write().unwrap() = l.into_iter().filter(|i| !i.denies.is_empty()).map(|i| (i.name, i.denies)).collect();
    }

    /// Whether something was turned off that a package asked for.
    pub fn denied(&self, who: &str, ask: &str) -> bool {
        self.packages.denies.read().unwrap().get(who).is_some_and(|d| d.iter().any(|x| x == ask))
    }

    /// Whether a package may ask the core for something.
    pub fn may(&self, who: &str, what: &str) -> Result<(), String> {
        let d = self.packages.denies.read().unwrap();
        let Some(d) = d.get(who) else { return Ok(()) };
        match ASKS.iter().find(|a| a.3.contains(&what) && d.iter().any(|x| x == a.0)) {
            Some(a) => Err(format!("{who} isn't allowed to: {}", a.1)),
            None => Ok(()),
        }
    }

    /// Gets a package in a thread of its own, and says so when it is there.
    pub fn get_soon(self: &Arc<Core>, kind: &str, name: &str) {
        let (c, kind, name) = (self.clone(), kind.to_string(), name.to_string());
        c.packages.stop.write().unwrap().retain(|n| *n != name);
        c.packages.getting.write().unwrap().insert(name.clone(), Getting::At(0.0));
        c.packages.mark.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            let title = c.packages.offer(&kind, &name).map_or(name.clone(), |o| o.title);
            let r = c.get_package(&kind, &name);
            let stopped = c.packages.stop.read().unwrap().contains(&name);
            match r {
                Ok(()) => {
                    c.packages.getting.write().unwrap().remove(&name);
                    // A bridge also has a part that belongs in its program.
                    match c.bridges.get(&name).filter(|_| kind == "bridge").map(|b| (b.addon.is_some(), c.bridges.put(&c, &b), b)) {
                        Some((true, Ok(_), b)) => c.toast("package-check", format!("{title} is installed. {}", if b.help.is_empty() { "It works once the program was started again." } else { &b.help })),
                        Some((true, Err(e), _)) => c.toast("circle-alert", format!("The bridge is here, but not in {title}: {e}")),
                        _ => c.toast("package-check", format!("{title} is installed")),
                    }
                }
                Err(_) if stopped => { c.packages.getting.write().unwrap().remove(&name); }
                Err(e) => { c.packages.getting.write().unwrap().insert(name.clone(), Getting::Failed(e)); }
            }
            c.packages.mark.fetch_add(1, Ordering::Relaxed);
            c.wake_apps();
        });
    }

    pub fn stop_getting(&self, name: &str) {
        self.packages.stop.write().unwrap().push(name.into());
        if matches!(self.packages.getting.read().unwrap().get(name), Some(Getting::Failed(_))) {
            self.packages.getting.write().unwrap().remove(name);
        }
        self.packages.mark.fetch_add(1, Ordering::Relaxed);
    }

    fn got(&self, name: &str, part: f32) -> Result<(), String> {
        if self.packages.stop.read().unwrap().iter().any(|n| n == name) {
            return Err("Stopped".into());
        }
        if let Some(g) = self.packages.getting.write().unwrap().get_mut(name) {
            *g = Getting::At(part);
        }
        self.packages.mark.fetch_add(1, Ordering::Relaxed);
        self.wake_apps();
        Ok(())
    }

    /// Puts a package in the main folder. Placeholder: with a server, its files are downloaded and their signature
    /// checked; now a package is what came with the program, or only its manifest.
    pub fn get_package(self: &Arc<Core>, kind: &str, name: &str) -> Result<(), String> {
        let o = self.packages.offer(kind, name).ok_or("It isn't in the catalogue any more")?;
        // Umodo's own apps are apart from those of others.
        let up = self.home.packages().join(if kind == "app" && o.by == "Umodo" { "apps/main" } else { folder(kind) }).join(name);
        let to = up.join(if o.version.is_empty() { "1.0.0" } else { &o.version });
        // First beside it, so that nothing is there by half.
        let half = up.join(".getting");
        let _ = std::fs::remove_dir_all(&half);
        std::fs::create_dir_all(&half).map_err(|e| e.to_string())?;
        let from = [format!("{kind}s/{name}"), format!("offers/{kind}s/{name}")].into_iter().find(|f| crate::home::shipped(f).next().is_some()).unwrap_or(format!("{kind}s/{name}"));
        let mut l: Vec<(PathBuf, Vec<u8>)> = crate::home::shipped(&from).map(|(p, data)| (PathBuf::from(p.strip_prefix(&from).unwrap().trim_start_matches('/')), data.to_vec())).collect();
        // Files that were downloaded before, or that a made-up catalogue has.
        let cache = self.home.local("cache").join("offers").join(&from);
        for p in crate::home::files(&cache, &[], &[]) {
            l.push((p.strip_prefix(&cache).unwrap().to_path_buf(), std::fs::read(&p).map_err(|e| e.to_string())?));
        }
        let n = l.len().max(1);
        for (i, (p, data)) in l.iter().enumerate() {
            let f = half.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&f, data).map_err(|e| e.to_string())?;
            if let Err(e) = self.got(name, (i + 1) as f32 / n as f32) {
                let _ = std::fs::remove_dir_all(&half);
                return Err(e);
            }
        }
        // A program that runs can't be replaced.
        self.close_app(name);
        let _ = std::fs::remove_dir_all(&to);
        std::fs::rename(&half, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        if !to.join("manifest.json").exists() {
            let m = json!({"umodo": "package/1", "title": o.title, "about": o.about, "icon": o.icon, "package": o.name, "type": if ["theme", "doo", "background"].contains(&kind) { "assets" } else { kind }, "version": if o.version.is_empty() { "1.0.0" } else { &o.version }, "share": {"by": o.by}, "asks": o.asks});
            std::fs::write(to.join("manifest.json"), serde_json::to_string_pretty(&m).unwrap()).map_err(|e| e.to_string())?;
        }
        // Older versions go once the new one is there. Of an app, the last ones stay, to go back to.
        let v = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if kind == "app" {
            self.home.run_version(name, Some(&v))?;
        }
        umodo_formats::versions::tidy(&up, &v, if kind == "app" { self.home.keep() } else { 0 });
        self.set_uses(|s| if !s.uses.good().any(|u| u.package == name) {
            s.uses.push(Uses { package: name.into(), ..Default::default() })
        })?;
        self.changed_packages();
        Ok(())
    }

    /// Everything that follows when a package came, went, or is another version now.
    pub(crate) fn changed_packages(self: &Arc<Core>) {
        self.look_at_packages();
        self.bridges.load(self);
        self.look_at_apps();
        self.reload();
    }

    /// Goes back to an older version, or on to a certain one, and stays there. Placeholder: with a server, a version that isn't
    /// here is downloaded; now only what is written about it changes.
    pub fn get_version(self: &Arc<Core>, name: &str, version: &str) -> Result<(), String> {
        let i = self.installed().into_iter().find(|i| i.name == name).ok_or("It isn't installed")?;
        if i.version == version {
            return Ok(());
        }
        let to = i.folder.parent().unwrap().join(version);
        if to.is_dir() {
            self.switch_version(name, version)?;
            return self.alter_package(name, |u| u.keeps = true);
        }
        self.close_app(name);
        std::fs::rename(&i.folder, &to).map_err(|e| format!("{}: {e}", to.display()))?;
        let p = to.join("manifest.json");
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        v["version"] = json!(version);
        std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap()).map_err(|e| e.to_string())?;
        if i.kind == "app" {
            self.home.run_version(name, Some(version))?;
        }
        self.alter_package(name, |u| u.keeps = true)?;
        self.bridges.load(self);
        self.look_at_apps();
        self.reload();
        Ok(())
    }

    /// Updates that don't ask for anything new are installed by themselves.
    pub fn update_by_itself(self: &Arc<Core>) {
        if !self.settings.is_on("umodo", "updates") {
            return;
        }
        let asks = self.settings.is_on("umodo", "ask-permissions");
        for o in self.updates().into_iter().filter(|o| !asks || self.new_asks(o).is_empty()) {
            self.get_soon(&o.kind, &o.name);
        }
    }

    /// What a newer version wants to be allowed that the one that is here didn't ask for.
    pub fn new_asks(&self, o: &Offer) -> Vec<String> {
        let had = self.installed().into_iter().find(|i| i.name == o.name).map(|i| i.manifest.asks).unwrap_or_default();
        o.asks.iter().filter(|a| !had.contains(a)).cloned().collect()
    }

    /// Takes a package away; its settings stay unless `all`.
    pub fn remove_package(self: &Arc<Core>, name: &str, all: bool) -> Result<(), String> {
        let i = self.installed().into_iter().find(|i| i.name == name).ok_or("It isn't installed")?;
        self.bridges.close(name);
        self.close_app(name);
        if let Some(b) = self.bridges.get(name) {
            self.bridges.take(self, &b);
        }
        let up = i.folder.parent().map(Path::to_path_buf).unwrap_or(i.folder.clone());
        std::fs::remove_dir_all(&up).map_err(|e| format!("{}: {e}", up.display()))?;
        self.home.run_version(name, None)?;
        if all {
            let _ = std::fs::remove_file(self.settings.path(name));
        }
        self.set_uses(|s| {
            let rest: Vec<Uses> = s.uses.good().filter(|u| u.package != name).cloned().collect();
            s.uses = rest.into();
        })?;
        self.look_at_packages();
        self.bridges.load(self);
        self.look_at_apps();
        self.reload();
        Ok(())
    }

    /// What a package that is an app says of itself, in `app.json` beside its manifest: `<app> --manifest` writes it.
    pub fn app_of(i: &Installed) -> Option<Manifest> {
        serde_json::from_str(&std::fs::read_to_string(i.folder.join("app.json")).ok()?).ok()
    }

    /// How an app in this folder talks to the core, or why it can't.
    pub fn way(folder: &std::path::Path) -> Result<Way, String> {
        let said = std::fs::read_to_string(folder.join("app.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
        thin::way(&said.unwrap_or_default())
    }

    /// How an app runs that is installed as a package: as a process of its own.
    pub fn program(self: &Arc<Core>, i: &Installed) -> Option<(Manifest, Starter)> {
        let m = Core::app_of(i)?;
        let way = match Core::way(&i.folder) {
            Ok(w) => w,
            Err(e) => return Some((m, Arc::new(move |_| Err(e.clone())))),
        };
        let runs = &i.manifest.runs;
        let sys = format!("{}-{}", std::env::consts::OS, if std::env::consts::ARCH == "x86_64" { "x64" } else { std::env::consts::ARCH });
        let words = runs.get(&sys).or(runs.get(std::env::consts::OS)).or(runs.get("any"))?.clone();
        let at: Map<String, Value> = [("folder".to_string(), json!(i.folder.to_string_lossy()))].into_iter().collect();
        let (folder, name, core) = (i.folder.clone(), m.name.clone(), self.clone());
        let start: Starter = Arc::new(move |bell| {
            let w: Vec<String> = words.iter().map(|w| metalcore::files::fill(w, &at)).collect();
            let mut c = std::process::Command::new(&w[0]);
            c.args(&w[1..]).current_dir(&folder);
            let services = Arc::new(crate::services::For(core.clone(), name.clone()));
            match way {
                Way::Thin => thin::spawn(&name, c, services, bell),
                Way::Own => umodo_host::spawn(&name, c, services, bell),
            }
            .map_err(|e| format!("{}: {e}", w[0]))
        });
        Some((m, start))
    }

    /// The apps that are installed as packages and not switched off.
    pub fn programs(self: &Arc<Core>) -> Vec<(Manifest, Starter)> {
        let l = self.installed().into_iter().filter(|i| i.kind == "app" && !i.off).filter_map(|i| Some((i.folder.clone(), self.program(&i)?))).collect::<Vec<_>>();
        *self.packages.apps.write().unwrap() = l.iter().map(|(f, (m, _))| (m.name.clone(), f.clone())).collect();
        for (app, v) in l.iter().filter_map(|(f, x)| Some((x.0.name.clone(), f.file_name()?.to_string_lossy().into_owned()))) {
            // One that came while Umodo runs: a version that comes after it waits too.
            if !self.home.runs.read().unwrap().contains_key(&app) && let Err(e) = self.home.run_version(&app, Some(&v)) {
                eprintln!("umodo.json: {e}");
            }
        }
        self.look_at_versions();
        l.into_iter().map(|x| x.1).collect()
    }

    /// Reads the main folder again, after another program has changed something in it.
    pub fn read_again(self: &Arc<Core>) {
        self.settings.reload();
        self.look_at_packages();
        self.bridges.load(self);
        self.look_at_apps();
        self.reload();
    }

    /// Apps that came, went, or were switched on or off since the last time: the windows, the settings and the hotkeys follow.
    fn look_at_apps(self: &Arc<Core>) {
        let before = self.packages.apps.read().unwrap().clone();
        let l = self.programs();
        let now = self.packages.apps.read().unwrap().clone();
        let gone: Vec<String> = before.keys().filter(|n| !now.contains_key(*n)).cloned().collect();
        let new: Vec<(Manifest, Starter)> = l.into_iter().filter(|(m, _)| before.get(&m.name) != now.get(&m.name)).collect();
        if gone.is_empty() && new.is_empty() {
            return;
        }
        {
            let mut all = self.apps.write().unwrap();
            all.retain(|a| !gone.contains(&a.name) && !new.iter().any(|n| n.0.name == a.name));
            all.extend(new.iter().map(|n| Arc::new(n.0.clone())));
        }
        for (m, _) in &new {
            self.settings.define(&m.name, &m.title, m.settings.clone());
        }
        self.know_types(&gone);
        self.window(move |s| {
            gone.iter().for_each(|n| s.uninstall(n));
            for (m, start) in new {
                s.uninstall(&m.name);
                s.install(m, start);
            }
            s.apps.wake();
        });
    }

    /// Ends the program of an app, so that its files can be replaced, and forgets it until [`Core::look_at_apps`] finds it again.
    pub(crate) fn close_app(&self, name: &str) {
        self.helpers.close(name);
        if self.packages.apps.write().unwrap().remove(name).is_none() {
            return;
        }
        let (tell, done) = std::sync::mpsc::channel();
        let n = name.to_string();
        self.window(move |s| {
            s.uninstall(&n);
            let _ = tell.send(());
        });
        // Without windows nobody answers, and nothing runs.
        let _ = done.recv_timeout(std::time::Duration::from_secs(3));
    }

    /// What there is newer than what is installed.
    pub fn updates(&self) -> Vec<Offer> {
        let l = self.packages.offers.read().unwrap();
        self.installed().iter().filter(|i| !i.keeps).filter_map(|i| l.iter().find(|o| o.name == i.name && !o.version.is_empty() && umodo_formats::versions::compare(&o.version, &i.version).is_gt()).cloned()).collect()
    }

    /// Placeholder for `POST {SERVER}/offers`: what would be sent is only put together.
    pub fn publish(&self, what: &str, with: &Value) -> Result<Value, String> {
        Ok(json!({"to": format!("{SERVER}/offers"), "what": what, "with": with, "sent": false}))
    }
}
