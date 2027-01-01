//! Automenus: what fills parts of menus by itself. Seven are built in; others are programs in any language that print the
//! same JSON.

use crate::core::Core;
use crate::doos::Doo;
use crate::home::{Home, files};
use crate::sys::Window;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use umodo_formats::types::menu::{Autos as Said, Thing};
use umodo_formats::types::metal::{Control, More, Part};
use umodo_formats::types::run::{Call, Does, Input};

#[derive(Clone, Debug)]
pub struct Auto {
    /// "umodo:windows", or its file's name.
    pub name: String,
    pub title: String,
    pub icon: String,
    pub about: String,
    pub inputs: Vec<Input>,
    /// None: built in.
    pub doo: Option<Doo>,
}

type Key = (String, String);

#[derive(Default)]
pub struct Autos {
    pub all: RwLock<Vec<Auto>>,
    last: Mutex<HashMap<Key, Vec<Thing>>>,
    busy: Mutex<Vec<Key>>,
    /// For [`Autos::lately`]: when, at which mark, and what.
    drawn: Mutex<HashMap<Key, (Instant, u64, Vec<Thing>)>>,
    pub mark: AtomicU64,
}

/// So long an editor shows what an automenu found before it asks again.
const LATELY: Duration = Duration::from_millis(500);

fn input(name: &str, title: &str, kind: &str, usual: Value, choices: &[(&str, &str)]) -> Input {
    let mut v = json!({"input": name, "title": title, "type": kind});
    if !usual.is_null() {
        v["default"] = usual;
    }
    if !choices.is_empty() {
        v["choices"] = choices.iter().map(|(c, t)| json!({"choice": c, "title": t})).collect();
    }
    serde_json::from_value(v).unwrap_or_default()
}

/// The ones that are built in.
fn built() -> Vec<Auto> {
    let one = |name: &str, title: &str, icon: &str, about: &str, inputs: Vec<Input>| Auto { name: format!("umodo:{name}"), title: title.into(), icon: icon.into(), about: about.into(), inputs, doo: None };
    vec![
        one("folder", "Contents of a folder", "folder-open", "The files and folders in a folder on disk, with their icons.", vec![
            input("path", "Folder", "file", json!("~"), &[]),
            input("show", "Show", "choice", json!("all"), &[("all", "All"), ("files", "Files"), ("folders", "Folders")]),
            input("hidden", "Hidden ones too", "yes-no", json!(false), &[]),
            input("sort", "Order", "choice", json!("name"), &[("name", "Name"), ("changed", "Last changed"), ("size", "Size"), ("type", "Type")]),
        ]),
        one("windows", "Open windows", "app-window", "Every window that is open, with the icon of its program. A click goes to it.", vec![
            input("group", "By program", "yes-no", json!(false), &[]),
            input("own", "Umodo's windows too", "yes-no", json!(true), &[]),
            input("sort", "Order", "choice", json!("used"), &[("used", "Last used"), ("program", "Program"), ("title", "Title")]),
        ]),
        one("vaults", "Obsidian vaults", "gem", "The vaults on this computer, open or not, with the icons of their folders.", vec![
            input("show", "Show", "choice", json!("all"), &[("all", "All"), ("open", "Open ones"), ("closed", "Closed ones")]),
        ]),
        one("apps", "Umodo's apps", "layout-grid", "A click goes to the window that has the app, or opens a new one with it.", vec![
            input("show", "Show", "choice", json!("all"), &[("all", "All"), ("core", "Core apps"), ("main", "Main apps"), ("running", "Running")]),
        ]),
        one("launcher", "The Launcher's buttons", "rocket", "What the Launcher shows, in the order and with the names that it has there. Or, for an app, its areas and the workspaces that were saved of it.", vec![
            input("of", "Of the app", "text", Value::Null, &[]),
        ]),
        one("clipboard", "Clipboard history", "clipboard-list", "What was copied before, each in a pane of its own. A click pastes it.", vec![
            input("show", "Show", "choice", json!("all"), &[("all", "All"), ("text", "Texts"), ("picture", "Pictures"), ("files", "Files"), ("link", "Links"), ("pinned", "Pinned")]),
        ]),
        one("excel-sheets", "Excel's sheets", "sheet", "The sheets of the workbook in front, while Excel is the active window and its bridge is there.", vec![
            input("show", "Show", "choice", json!("visible"), &[("visible", "Visible only"), ("hidden", "Hidden only"), ("both", "Both")]),
        ]),
    ]
}

impl Autos {
    pub fn load(&self, h: &Home) {
        let mut l = built();
        for (root, from) in h.all("automenus") {
            for p in files(&root, crate::doos::RUNS, &[]) {
                let d = Doo::read(&p, &root, &from);
                l.push(Auto { name: d.name.clone(), title: d.title.clone(), icon: d.icon.clone(), about: d.about.clone(), inputs: d.inputs.clone(), doo: Some(d) });
            }
        }
        *self.all.write().unwrap() = l;
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub fn get(&self, name: &str) -> Option<Auto> {
        let l = self.all.read().unwrap();
        l.iter().find(|a| a.name == name || a.name.strip_prefix("umodo:") == Some(name)).or_else(|| l.iter().find(|a| a.name.rsplit_once('.').is_some_and(|x| x.0 == name))).cloned()
    }

    /// What it found last, at once. It runs again meanwhile, and `news` is called if something is different.
    pub fn ask(&self, core: &Arc<Core>, name: &str, with: &Map<String, Value>, news: impl FnOnce() + Send + 'static) -> Vec<Thing> {
        let Some(a) = self.get(name) else {
            return vec![Thing { title: Some(format!("There is no automenu \"{name}\"")), icon: Some("circle-alert".into()), off: true, ..Default::default() }];
        };
        let quick = a.doo.is_none() && !matches!(a.name.as_str(), "umodo:excel-sheets");
        if quick {
            return found(core, &a, with).unwrap_or_else(|e| vec![trouble(e)]);
        }
        let key = (a.name.clone(), Value::Object(with.clone()).to_string());
        let before = self.last.lock().unwrap().get(&key).cloned();
        let mut busy = self.busy.lock().unwrap();
        if !busy.contains(&key) {
            busy.push(key.clone());
            let (core, with, old) = (core.clone(), with.clone(), before.clone());
            std::thread::spawn(move || {
                let l = found(&core, &a, &with).unwrap_or_else(|e| vec![trouble(e)]);
                let new = old.as_ref() != Some(&l);
                core.autos.last.lock().unwrap().insert(key.clone(), l);
                core.autos.busy.lock().unwrap().retain(|k| *k != key);
                if new {
                    core.autos.mark.fetch_add(1, Ordering::Relaxed);
                    news();
                }
            });
        }
        before.unwrap_or_default()
    }

    /// The same for what is drawn again with every move of the mouse, such as an editor: what was found a moment ago is good
    /// enough there.
    pub fn lately(&self, core: &Arc<Core>, name: &str, with: &Map<String, Value>, news: impl FnOnce() + Send + 'static) -> Vec<Thing> {
        let key = (name.to_string(), Value::Object(with.clone()).to_string());
        let mark = self.mark.load(Ordering::Relaxed);
        if let Some((at, m, l)) = self.drawn.lock().unwrap().get(&key) && *m == mark && at.elapsed() < LATELY {
            return l.clone();
        }
        let l = self.ask(core, name, with, news);
        let mut drawn = self.drawn.lock().unwrap();
        drawn.retain(|_, d| d.0.elapsed() < LATELY * 10);
        drawn.insert(key, (Instant::now(), mark, l.clone()));
        l
    }

    /// How its things look and what they do, unless the menu says so.
    pub fn slot(&self, name: &str) -> Part {
        let clip = name.trim_start_matches("umodo:") == "clipboard";
        let mut p = Part { what: Some((Control::Button, json!("{title}"))), more: More { icon: Some("{icon}".into()), tip: Some("{tip}".into()), ..Default::default() } };
        if clip {
            p.more.lines = Some(3);
        }
        p
    }
}

fn trouble(e: String) -> Thing {
    Thing { title: Some(e.lines().next().unwrap_or("").into()), tip: Some(e), icon: Some("circle-alert".into()), off: true, ..Default::default() }
}

/// Runs one and waits for what it finds.
pub fn found(core: &Arc<Core>, a: &Auto, with: &Map<String, Value>) -> Result<Vec<Thing>, String> {
    let mut all = Map::new();
    for i in &a.inputs {
        if let Some(v) = with.get(&i.input).or(i.value.default.as_ref()) {
            all.insert(i.input.clone(), v.clone());
        }
    }
    let text = |k: &str| all.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let on = |k: &str| all.get(k).and_then(Value::as_bool).unwrap_or(false);
    if let Some(d) = &a.doo {
        let r = d.run(&all, &|| false)?;
        let said: Said = serde_json::from_value(Value::Object(r.out)).map_err(|e| format!("What it printed isn't an automenu's answer: {e}"))?;
        return match said.problem {
            Some(p) if said.found.is_empty() => Err(p),
            _ => Ok(said.found.iter().map(metalcore::files::thing_of).map(file_thing).collect()),
        };
    }
    let call = |doo: &str, with: Value| Some(Does::With(Box::new(Call { doo: Some(doo.into()), with: with.as_object().cloned().unwrap_or_default(), ..Default::default() })));
    match a.name.as_str() {
        "umodo:folder" => {
            let p = place(core, &text("path"));
            let (hidden, show, sort) = (on("hidden"), text("show"), text("sort"));
            let mut l: Vec<(PathBuf, std::fs::Metadata, String)> = std::fs::read_dir(&p).map_err(|e| format!("{}: {e}", p.display()))?.flatten().filter_map(|e| { let m = e.path().metadata().ok()?; Some((e.path(), m, e.file_name().to_string_lossy().into_owned())) }).collect();
            l.retain(|(_, m, n)| (hidden || !is_hidden(n, m)) && match show.as_str() { "files" => !m.is_dir(), "folders" => m.is_dir(), _ => true });
            let ext = |n: &str| n.rsplit_once('.').map_or(String::new(), |x| x.1.to_lowercase());
            l.sort_by(|a, b| {
                b.1.is_dir().cmp(&a.1.is_dir()).then_with(|| match sort.as_str() {
                    "changed" => b.1.modified().ok().cmp(&a.1.modified().ok()),
                    "size" => b.1.len().cmp(&a.1.len()),
                    "type" => ext(&a.2).cmp(&ext(&b.2)),
                    _ => std::cmp::Ordering::Equal,
                }).then_with(|| umodo_formats::query::natural(&a.2, &b.2))
            });
            Ok(l.into_iter().map(|(p, m, n)| {
                let f = p.to_string_lossy().into_owned();
                let title = if m.is_dir() { n.clone() } else { shortcut(&p, &n).unwrap_or(n.clone()) };
                Thing { title: Some(title), icon: Some(f.clone()), tip: Some(if m.is_dir() { n.clone() } else { format!("{n}\n{}", umodo_formats::value::size_text(m.len() as f64)) }), does: call("umodo:open", json!({"path": f})), file: Some(f), ..Default::default() }
            }).collect())
        }
        "umodo:windows" => {
            let own = on("own");
            let mine = std::process::id();
            let mut l: Vec<Window> = core.sys.windows().into_iter().filter(|w| own || w.pid != mine).collect();
            let name = |w: &Window| w.app.strip_suffix(".exe").unwrap_or(&w.app).to_string();
            match text("sort").as_str() {
                "program" => l.sort_by(|a, b| umodo_formats::query::natural(&a.app, &b.app).then_with(|| umodo_formats::query::natural(&a.title, &b.title))),
                "title" => l.sort_by(|a, b| umodo_formats::query::natural(&a.title, &b.title)),
                _ => {}
            }
            let mut out: Vec<Thing> = l.iter().map(|w| Thing { title: Some(w.title.clone()), icon: Some(if w.path.is_empty() { "app-window".into() } else { w.path.clone() }), tip: Some(format!("{}\n{}{}", w.title, metalcore::theme::pretty(&name(w)), if w.minimized { ", minimized" } else { "" })), category: on("group").then(|| metalcore::theme::pretty(&name(w))), does: call("umodo:focus-window", json!({"window": w.id.to_string()})), with: [("window".to_string(), json!(w.id.to_string())), ("app".to_string(), json!(w.app))].into_iter().collect(), ..Default::default() }).collect();
            if on("group") {
                let order: Vec<String> = out.iter().fold(vec![], |mut l, t| { let c = t.category.clone().unwrap_or_default(); if !l.contains(&c) { l.push(c); } l });
                out.sort_by_key(|t| order.iter().position(|o| Some(o) == t.category.as_ref()));
            }
            Ok(out)
        }
        "umodo:vaults" => {
            let show = text("show");
            let l = vaults();
            if l.is_empty() {
                return Err("No vault was found on this computer".into());
            }
            Ok(l.into_iter().filter(|v| match show.as_str() { "open" => v.1, "closed" => !v.1, _ => true }).map(|(p, open)| {
                let f = p.to_string_lossy().into_owned();
                let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                Thing { title: Some(n), icon: Some(f.clone()), tip: Some(format!("{f}{}", if open { "\nOpen in Obsidian" } else { "" })), does: Some(Does::With(Box::new(Call { open: Some(format!("obsidian://open?path={}", encode(&f))), ..Default::default() }))), infos: umodo_formats::types::common::Infos([("open".to_string(), json!(open))].into_iter().collect()), file: Some(f), ..Default::default() }
            }).collect())
        }
        "umodo:apps" => {
            let show = text("show");
            let open: Vec<String> = core.open_apps();
            let l = core.apps.read().unwrap();
            Ok(l.iter().filter(|m| match show.as_str() { "core" => m.kind == umodo_host::AppKind::Core, "main" => m.kind != umodo_host::AppKind::Core, "running" => open.contains(&m.name), _ => true }).map(|m| Thing { title: Some(m.title.clone()), icon: Some(m.icon.clone()), tip: Some(format!("{}\n{}", m.about, if open.contains(&m.name) { "Goes to the window that has it" } else { "Opens a window with it" })), does: call("umodo:open-app", json!({"app": m.name, "how": "window"})), with: [("app".to_string(), json!(m.name)), ("running".to_string(), json!(open.contains(&m.name)))].into_iter().collect(), ..Default::default() }).collect())
        }
        crate::launcher::AUTO => Ok(crate::launcher::things(core, &text("of"))),
        "umodo:clipboard" => {
            let show = text("show");
            let now = core.now();
            let l = core.clips.all.read().unwrap();
            if l.is_empty() {
                return Err("Nothing was copied yet".into());
            }
            Ok(l.iter().filter(|e| match show.as_str() { "" | "all" => true, "pinned" => e.pinned, k => e.kind() == k }).map(|e| {
                let icon = match e.kind() { "picture" => "image", "files" => "files", "link" => "link", "color" => "palette", _ => "text" };
                let from = e.from.strip_suffix(".exe").unwrap_or(&e.from);
                let note = format!("{}{}{}", crate::ago(e.at, &now), if from.is_empty() { "" } else { " · " }, metalcore::theme::pretty(from));
                let mut with: Map<String, Value> = [("clip".to_string(), json!(e.id)), ("note".to_string(), json!(note)), ("kind".to_string(), json!(e.kind()))].into_iter().collect();
                if !e.picture.is_empty() {
                    with.insert("picture".into(), json!(core.clips.path(e).to_string_lossy()));
                }
                let title = if e.kind() == "text" { e.text.trim().lines().take(6).collect::<Vec<_>>().join("\n").chars().take(400).collect() } else { e.title() };
                Thing { title: Some(title), icon: Some(icon.into()), tip: Some(if e.text.is_empty() { note } else { e.text.chars().take(1200).collect() }), does: call("umodo:paste-clip", json!({"clip": e.id})), with, ..Default::default() }
            }).collect())
        }
        "umodo:excel-sheets" => {
            let front = core.world.read().unwrap().app.clone();
            if !front.eq_ignore_ascii_case("excel.exe") {
                return Err("Excel isn't the active window".into());
            }
            if !core.bridges.has("excel") {
                return Err("The bridge to Excel isn't installed".into());
            }
            let r = core.bridges.run("excel", "sheets", Map::new())?;
            let show = text("show");
            let l = r.get("sheets").and_then(Value::as_array).cloned().unwrap_or_default();
            Ok(l.iter().filter(|s| match show.as_str() { "hidden" => s["hidden"] == true, "both" => true, _ => s["hidden"] != true }).map(|s| {
                let n = s["name"].as_str().unwrap_or("").to_string();
                let hidden = s["hidden"] == true;
                Thing { icon: Some(if hidden { "eye-off" } else if s["kind"] == "chart" { "chart-column" } else { "sheet" }.into()), tip: Some(format!("{n}{}", if hidden { "\nHidden: a click shows it" } else if s["active"] == true { "\nThe one in front" } else { "" })), does: call("excel:go-to-sheet", json!({"sheet": n})), with: [("sheet".to_string(), json!(n)), ("hidden".to_string(), json!(hidden)), ("active".to_string(), s["active"].clone())].into_iter().collect(), title: Some(n), ..Default::default() }
            }).collect())
        }
        n => Err(format!("There is no automenu \"{n}\"")),
    }
}

/// What people see of a shortcut: its name without the ending, or the one that its program gave it.
fn shortcut(p: &Path, name: &str) -> Option<String> {
    if let Some(n) = name.strip_suffix(".desktop") {
        let s = std::fs::read_to_string(p).unwrap_or_default();
        return Some(s.lines().find_map(|l| l.strip_prefix("Name=")).unwrap_or(n).trim().to_string());
    }
    name.strip_suffix(".lnk").or(name.strip_suffix(".url")).map(str::to_string)
}

/// A file that an automenu only named gets what files have.
fn file_thing(mut t: Thing) -> Thing {
    if let Some(f) = t.file.clone() {
        t.title.get_or_insert_with(|| f.rsplit(['/', '\\']).next().unwrap_or(&f).to_string());
        t.icon.get_or_insert(f.clone());
        if t.does.is_none() {
            t.does = Some(Does::With(Box::new(Call { open: Some(f), ..Default::default() })));
        }
    }
    t
}

fn is_hidden(name: &str, m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x6 != 0 {
            return true;
        }
    }
    let _ = m;
    name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini")
}

/// "~/Pictures", "Base/Spaces" or a whole path.
pub fn place(core: &Core, p: &str) -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    if p.is_empty() || p == "~" {
        return home;
    }
    if let Some(r) = p.strip_prefix("~/").or(p.strip_prefix("~\\")) {
        return home.join(r);
    }
    let p = Path::new(p);
    if p.is_absolute() { p.into() } else { core.home.stuff().join(p) }
}

/// Obsidian's own list, and whether each one is open.
pub fn vaults() -> Vec<(PathBuf, bool)> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let lists = if cfg!(windows) { vec![std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("obsidian")] } else if cfg!(target_os = "macos") { vec![home.join("Library/Application Support/obsidian")] } else { vec![home.join(".config/obsidian"), home.join(".var/app/md.obsidian.Obsidian/config/obsidian"), home.join("snap/obsidian/current/.config/obsidian")] };
    let mut out: Vec<(PathBuf, bool, i64)> = vec![];
    for l in lists {
        let Some(v) = std::fs::read_to_string(l.join("obsidian.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { continue };
        for x in v["vaults"].as_object().into_iter().flatten().map(|x| x.1) {
            if let Some(p) = x["path"].as_str().map(PathBuf::from).filter(|p| p.is_dir()) {
                out.push((p, x["open"] == true, x["ts"].as_i64().unwrap_or(0)));
            }
        }
    }
    out.sort_by_key(|v| (!v.1, -v.2));
    out.into_iter().map(|v| (v.0, v.1)).collect()
}

/// For the address of a page or a program.
pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
