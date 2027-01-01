//! What the Launcher shows, and the Launcher that each app has: what its buttons open, the folders that somebody has put them
//! into, and the menu that they are shown as. The menu is made anew from what is chosen, until somebody edits it: then it is a
//! file like any other menu.

use crate::core::Core;
use crate::home::files;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;
use umodo_formats::doc::File;
use umodo_formats::types::common::{Color, Things};
use umodo_formats::types::menu::{Auto, Band, Category, Curve, Face, Menu, MenuType, Pie, Ring, Slice, Thing};
use umodo_formats::types::metal::{Control, More, Part, Side, Tiles};
use umodo_formats::types::run::{Call, Does};
use umodo_formats::types::work::Work;
use umodo_host::AppKind;

/// The app that all of this is a setting of.
const APP: &str = "launcher";
/// The automenu that finds the buttons.
pub const AUTO: &str = "umodo:launcher";
/// What it is called in the menus that are made here.
const NAME: &str = "launcher";
/// Where everything is that is in no folder.
pub const OTHERS: &str = "Others";

/// What a button opens.
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// An app, or one of its areas.
    App { app: String, area: String },
    /// A saved workspace: of the window ("window"), of an app ("app/explorer") or of an area ("inner/explorer/contents").
    Work { what: String, name: String },
    /// The settings of an app.
    Settings(String),
    /// On phones, an app beside this one.
    Link(String),
}

#[derive(Clone, Debug)]
pub struct Entry {
    /// By which order, folders and what is hidden speak of it: "explorer", "menus/editor", "work/app-explorer/Reading".
    pub id: String,
    pub to: To,
    pub title: String,
    pub icon: String,
    pub about: String,
    pub hue: f32,
    pub running: bool,
    /// What it is for.
    pub kind: &'static str,
}

/// The kinds, in their order, with their icons.
const KINDS: &[(&str, &str)] = &[("Main apps", "layout-grid"), ("Core", "cpu"), ("Set up", "settings-2"), ("Yours", "user"), ("Other Umobi apps", "smartphone"), ("Areas", "panels-top-left"), ("Workspaces", "bookmark"), ("Settings of", "settings")];
const SET_UP: &[&str] = &["settings", "bridges", "plugins", "moapps", "themes"];

fn list(v: Value) -> Vec<String> {
    serde_json::from_value(v).unwrap_or_default()
}

/// What is chosen for the Launcher (`of` is empty) or for that of an app. That of an app is shown as the Launcher is, until
/// something else is chosen for it.
pub fn chosen(core: &Core, of: &str, key: &str) -> Value {
    if of.is_empty() {
        return core.settings.get(APP, key);
    }
    match core.settings.get(APP, "apps")[of][key].clone() {
        Value::Null if key == "type" => match core.settings.text(APP, key).as_str() { "own" => json!("standard"), t => json!(t) },
        Value::Null if key == "group" => core.settings.get(APP, key),
        v => v,
    }
}

pub fn choose(core: &Core, of: &str, key: &str, v: Value) -> Result<(), String> {
    let r = if of.is_empty() {
        core.settings.set(APP, key, Some(v).filter(|v| !v.is_null()))
    } else {
        let mut all = core.settings.get(APP, "apps").as_object().cloned().unwrap_or_default();
        let one = all.entry(of).or_insert_with(|| json!({}));
        if !one.is_object() {
            *one = json!({});
        }
        let one = one.as_object_mut().unwrap();
        if v.is_null() {
            one.shift_remove(key);
        } else {
            one.insert(key.into(), v);
        }
        all.retain(|_, v| v.as_object().is_some_and(|m| !m.is_empty()));
        core.settings.set(APP, "apps", Some(Value::Object(all)).filter(|a| a.as_object().is_some_and(|a| !a.is_empty())))
    };
    // What its automenu found is something else now.
    core.autos.mark.fetch_add(1, Ordering::Relaxed);
    r
}

// ----- what there is ------------------------------------------------------------------------------------------

/// What a saved workspace is of, and what it is called, by its path below the folder of all of them.
pub fn work_at(path: &str) -> To {
    let p = path.trim_end_matches(".uwork").replace('\\', "/");
    let l: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
    let name = l.last().copied().unwrap_or("").to_string();
    let what = match (l.first().and_then(|a| a.strip_prefix("app-")), l.len()) {
        (Some(a), 2) => format!("app/{a}"),
        (Some(a), 4) if l[2] == "areas" => format!("inner/{a}/{}", l[1]),
        _ => "window".into(),
    };
    To::Work { what, name }
}

/// The path of a saved workspace, without its ending.
fn path_of(what: &str, name: &str) -> String {
    match what.split_once('/') {
        Some(("app", a)) => format!("app-{a}/{name}"),
        Some((_, a)) => format!("app-{a}/areas/{name}"),
        None => format!("global/{name}"),
    }
}

/// The saved workspaces, with the areas that those of an area begin with.
fn works(core: &Core) -> Vec<(String, String, String)> {
    // Their files are only read again once they are other ones.
    static READ: LazyLock<Mutex<HashMap<PathBuf, (Option<SystemTime>, String)>>> = LazyLock::new(Default::default);
    let mut l: Vec<(String, String, String)> = vec![];
    for root in [core.home.assets("workspaces"), core.home.shipped_folder().join("workspaces")] {
        for p in files(&root, &["uwork"], &[]) {
            let Some(To::Work { what, name }) = p.strip_prefix(&root).ok().map(|r| work_at(&r.to_string_lossy())) else { continue };
            if l.iter().any(|x| (&x.0, &x.1) == (&what, &name)) {
                continue;
            }
            let at = p.metadata().and_then(|m| m.modified()).ok();
            let mut read = READ.lock().unwrap();
            if read.get(&p).is_none_or(|r| r.0 != at) {
                read.insert(p.clone(), (at, title_of(&p)));
            }
            let title = Some(read[&p].1.clone()).filter(|t| !t.is_empty()).unwrap_or(name.clone());
            l.push((what, name, title));
        }
    }
    l.sort_by(|a, b| umodo_formats::query::natural(&a.2, &b.2));
    l
}

fn title_of(p: &Path) -> String {
    File::<Work>::load(p).ok().and_then(|f| f.data.head.title).unwrap_or_default()
}

/// Everything that it could show, also what somebody has hidden.
pub fn every(core: &Core, of: &str) -> Vec<Entry> {
    let open = core.open_apps();
    let apps = core.apps.read().unwrap().clone();
    let app = |n: &str| apps.iter().find(|m| m.name == n);
    let kind_of = |m: &umodo_host::Manifest| match m.kind { AppKind::Main => "Main apps", AppKind::User => "Yours", _ if SET_UP.contains(&m.name.as_str()) => "Set up", _ => "Core" };
    let area = |id: &str, kind: Option<&'static str>| {
        let (a, k) = id.split_once('/')?;
        let m = app(a)?;
        let k = m.area(k)?;
        Some(Entry { id: id.into(), to: To::App { app: a.into(), area: k.name.clone() }, title: k.title.clone(), icon: if k.icon.is_empty() { m.icon.clone() } else { k.icon.clone() }, about: if kind.is_some() { k.about.clone() } else { format!("{}\n{}", m.title, k.about) }, hue: k.hue.unwrap_or(m.hue), running: false, kind: kind.unwrap_or(kind_of(m)) })
    };
    let work = |(what, name, title): (String, String, String)| {
        let mut p = what.splitn(3, '/').skip(1);
        let m = p.next().and_then(app);
        let k = m.and_then(|m| m.area(p.next()?));
        let about = match (m, k) { (_, Some(k)) => format!("A workspace of {}", k.title), (Some(m), _) => format!("A workspace of {}", m.title), _ => "A workspace of the window".into() };
        Entry { id: format!("work/{}", path_of(&what, &name)), icon: k.map_or("panels-top-left".into(), |k| k.icon.clone()), about, hue: m.map_or(35.0, |m| m.hue), running: false, kind: "Workspaces", to: To::Work { what, name }, title }
    };
    let mut l: Vec<Entry> = vec![];
    if of.is_empty() {
        l.extend(apps.iter().filter(|m| m.name != APP).map(|m| Entry { id: m.name.clone(), to: To::App { app: m.name.clone(), area: String::new() }, title: m.title.clone(), icon: m.icon.clone(), about: m.about.clone(), hue: m.hue, running: open.contains(&m.name), kind: kind_of(m) }));
        // What somebody has made a button of its own.
        let more = list(chosen(core, "", "more"));
        l.extend(more.iter().filter_map(|id| area(id, None)));
        if more.iter().any(|m| m.starts_with("work/")) {
            l.extend(works(core).into_iter().map(work).filter(|w| more.contains(&w.id)));
        }
        l.extend(others(core));
        return l;
    }
    let Some(m) = app(of) else { return l };
    l.extend(m.areas.iter().filter(|a| !a.hidden).filter_map(|a| area(&format!("{of}/{}", a.name), Some("Areas"))));
    if m.accepts == umodo_host::Accepts::Own && of != "idex" && let Some(i) = app("idex") {
        l.extend(i.areas.iter().filter(|a| matches!(a.name.as_str(), "page" | "canvas")).filter_map(|a| area(&format!("idex/{}", a.name), Some("Areas"))));
    }
    if of == "settings" {
        // Its main area once more for each app, with that app chosen.
        l.extend(apps.iter().filter(|m| m.name != "settings").map(|m| Entry { id: format!("settings:{}", m.name), to: To::Settings(m.name.clone()), title: m.title.clone(), icon: m.icon.clone(), about: format!("The settings of {}", m.title), hue: m.hue, running: false, kind: "Settings of" }));
    }
    let its = |w: &str| w.strip_prefix("app/").or_else(|| w.strip_prefix("inner/").and_then(|a| a.split('/').next())) == Some(of);
    l.extend(works(core).into_iter().filter(|w| its(&w.0)).map(work));
    l
}

/// What it shows, in the order that somebody has dragged them to.
pub fn entries(core: &Core, of: &str) -> Vec<Entry> {
    let (hidden, order) = (list(chosen(core, of, "hidden")), list(chosen(core, of, "order")));
    let mut l = every(core, of);
    l.retain(|e| !hidden.contains(&e.id));
    l.sort_by_key(|e| order.iter().position(|o| *o == e.id).unwrap_or(usize::MAX));
    l
}

/// Every workspace that was saved, whatever it is of.
pub fn all_works(core: &Core) -> Vec<Entry> {
    let apps = core.apps.read().unwrap().clone();
    let of = |w: &str| w.split('/').nth(1).and_then(|a| apps.iter().find(|m| m.name == a)).cloned();
    works(core).into_iter().map(|(what, name, title)| { let m = of(&what); Entry { id: format!("work/{}", path_of(&what, &name)), icon: "panels-top-left".into(), about: m.as_ref().map_or("Workspace".into(), |m| format!("{}: workspace", m.title)), hue: m.map_or(35.0, |m| m.hue), running: false, kind: "Workspaces", to: To::Work { what, name }, title } }).collect()
}

/// On a phone, the apps beside this one that have the same main folder.
fn others(core: &Core) -> Vec<Entry> {
    use umodo_formats::types::own::Package;
    if core.home.who.is_empty() {
        return vec![];
    }
    let hue = |app: &str| core.of(app, |m| m.hue).unwrap_or(215.0);
    let all = files(&core.home.root.join("apps"), &["json"], &[]).into_iter().filter_map(|p| Some(File::<Package>::load(&p).ok()?.data));
    all.filter(|p| p.package != core.home.who).filter_map(|p| {
        let title = p.head.title.clone().unwrap_or(p.package.clone());
        Some(Entry { id: format!("link:{}", p.package), to: To::Link(p.runs.get("phone")?.first()?.clone()), title: title.trim_start_matches("Umobi ").into(), icon: p.head.icon.clone().unwrap_or("smartphone".into()), about: p.head.about.clone().unwrap_or_default(), hue: hue(&p.package), running: false, kind: "Other Umobi apps" })
    }).collect()
}

/// What the automenu says of it: the same as the Launcher shows.
pub fn things(core: &Core, of: &str) -> Vec<Thing> {
    entries(core, of).into_iter().map(|e| {
        let doo = |doo: &str, with: Value| Call { doo: Some(doo.into()), with: with.as_object().cloned().unwrap_or_default(), ..Default::default() };
        let does = match &e.to {
            To::App { app, area } if area.is_empty() => doo("umodo:open-app", json!({"app": app, "how": "window"})),
            To::App { app, area } => doo("umodo:open-app", json!({"app": app, "area": area, "how": "window"})),
            To::Work { what, name } => Call { workspace: Some(format!("{}.uwork", path_of(what, name))), ..Default::default() },
            To::Settings(app) => doo("umodo:settings", json!({"app": app})),
            To::Link(l) => Call { open: Some(l.clone()), ..Default::default() },
        };
        let mut with: Map<String, Value> = [("id".to_string(), json!(e.id)), ("kind".into(), json!(e.kind)), ("hue".into(), json!(e.hue)), ("running".into(), json!(e.running))].into_iter().collect();
        if let To::App { app, area } = &e.to && area.is_empty() {
            with.insert("app".into(), json!(app));
        }
        Thing { title: Some(e.title), icon: Some(e.icon), tip: Some(e.about).filter(|a| !a.is_empty()), category: Some(e.kind.into()), does: Some(Does::With(Box::new(does))), with, ..Default::default() }
    }).collect()
}

// ----- folders ------------------------------------------------------------------------------------------------

/// The menu that somebody has edited, if that is what is chosen.
pub fn own(core: &Core, of: &str) -> Option<crate::menus::MenuFile> {
    (chosen(core, of, "type") == "own").then(|| chosen(core, of, "menu")).and_then(|m| core.menus.get(m.as_str()?)).filter(|m| m.trouble.is_none())
}

/// The automenu in a menu that has the buttons of a Launcher.
pub fn auto_in(m: &Menu) -> Option<&Auto> {
    m.autos.good().find(|a| match &a.runs { Does::Doo(d) => d == AUTO, Does::With(c) => c.doo.as_deref() == Some(AUTO), _ => false })
}

/// The groups that somebody has made, as they are in its settings or in the menu that they have edited.
pub fn folders(core: &Core, of: &str) -> Vec<Category> {
    match own(core, of) {
        Some(m) => auto_in(&m.doc).map(|a| a.categories.clone()).unwrap_or_default(),
        None => serde_json::from_value(chosen(core, of, "folders")).unwrap_or_default(),
    }
}

/// Keeps them, and shows them.
pub fn keep_folders(core: &Core, of: &str, l: Vec<Category>) -> Result<(), String> {
    let Some(m) = own(core, of) else {
        choose(core, of, "folders", if l.is_empty() { Value::Null } else { serde_json::to_value(&l).unwrap_or_default() })?;
        return if chosen(core, of, "group") == "in-my-folders" { Ok(()) } else { choose(core, of, "group", json!("in-my-folders")) };
    };
    let mut doc = (*m.doc).clone();
    let Some(name) = auto_in(&doc).map(|a| a.auto.clone()) else { return Err("This menu has no buttons of the Launcher".into()) };
    with_folders(&mut doc, &name, l);
    core.menus.save(core, &m.name, &doc)?;
    core.autos.mark.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

/// Changes the categories of an automenu. Where each has a slot of its own, new ones get one, and those that are gone lose
/// theirs.
fn with_folders(m: &mut Menu, name: &str, l: Vec<Category>) {
    use umodo_formats::types::common::Thing as One;
    let Some(One::Good(a)) = m.autos.0.iter_mut().find(|a| matches!(a, One::Good(a) if a.auto == name)) else { return };
    let was: Vec<Category> = std::mem::replace(&mut a.categories, l.clone());
    a.empty = true;
    // The same place under another name.
    let same = |n: &str| {
        let at = was.iter().position(|c| c.category == n)?;
        if l.iter().any(|c| c.category == n) {
            return Some(n.to_string());
        }
        let c = l.get(at).filter(|c| was.len() == l.len() && !was.iter().any(|w| w.category == c.category))?;
        Some(c.category.clone())
    };
    let is = |p: &Part| p.is(Control::Auto).and_then(Value::as_str) == Some(name) && !p.more.shows.is_empty();
    let mut there: Vec<String> = vec![];
    // True: nothing is left in it.
    let mut one = |p: &mut Part| {
        if !is(p) {
            return false;
        }
        p.more.shows = p.more.shows.iter().filter_map(|s| same(s)).collect();
        there.extend(p.more.shows.iter().cloned());
        p.more.shows.is_empty()
    };
    let slot = |n: &str| slot_of(&[n], true, Side::Down);
    fn band(b: &mut Band<umodo_formats::types::menu::Slots>, one: &mut dyn FnMut(&mut Part) -> bool) -> bool {
        match b { Band::Slot(p) => one(p), Band::Row(r) => { r.row.retain_mut(|p| !one(p)); r.row.is_empty() } }
    }
    let new = |there: &[String]| -> Vec<String> { l.iter().map(|c| c.category.clone()).filter(|c| !there.contains(c)).collect() };
    match m.r#type.unwrap_or(MenuType::Standard) {
        MenuType::Standard => {
            fn go(t: &mut Tiles<Part>, one: &mut dyn FnMut(&mut Part) -> bool) -> bool {
                match t {
                    Tiles::Slot(p) => one(p),
                    Tiles::Row(r) => { r.row.retain_mut(|p| !one(p)); r.row.is_empty() }
                    Tiles::Column(c) => { c.column.retain_mut(|p| !one(p)); c.column.is_empty() }
                    Tiles::Beside(b) => { b.beside.retain_mut(|t| !go(t, one)); b.widths.clear(); b.beside.is_empty() }
                    Tiles::Stacked(b) => { b.stacked.retain_mut(|t| !go(t, one)); b.stacked.is_empty() }
                }
            }
            if let Some(t) = &mut m.layout && !go(t, &mut one) && !there.is_empty() {
                let new = new(&there);
                if !new.is_empty() {
                    let old = std::mem::replace(t, Tiles::Slot(Part::default()));
                    let mut l = match old { Tiles::Stacked(s) => s.stacked, t => vec![t] };
                    l.extend(new.iter().map(|n| Tiles::Slot(slot_of(&[n], true, Side::Right))));
                    *t = Tiles::Stacked(umodo_formats::types::metal::Stacked { stacked: l, pane: Default::default() });
                }
            }
        }
        MenuType::Wings => {
            for f in m.left.iter_mut().chain(&mut m.right) {
                f.steps.retain_mut(|s| !band(s, &mut one));
            }
            m.left.retain(|f| !f.steps.is_empty());
            m.right.retain(|f| !f.steps.is_empty());
            for n in new(&there) {
                let side = if m.left.len() < m.right.len() { &mut m.left } else { &mut m.right };
                side.push(Face { steps: vec![Band::Slot(Box::new(slot(&n)))], ..Default::default() });
            }
            m.left.iter_mut().chain(&mut m.right).for_each(|f| f.share = None);
        }
        MenuType::Shine => {
            for p in &mut m.pies {
                p.rays.retain_mut(|s| !band(s, &mut one));
                p.heads.retain_mut(|s| !band(s, &mut one));
            }
            m.pies.retain(|p| !p.rays.is_empty() || !p.heads.is_empty());
            m.pies.extend(new(&there).iter().map(|n| Pie { rays: vec![Band::Slot(Box::new(slot(n)))], ..Default::default() }));
        }
        MenuType::Rings => {
            for r in &mut m.rings {
                r.curves.retain_mut(|b| !match b { Band::Slot(p) => one(p), Band::Row(r) => { r.row.retain_mut(|p| !one(p)); r.row.is_empty() } });
            }
            m.rings.retain(|r| !r.curves.is_empty());
            let new = new(&there);
            if !new.is_empty() || m.rings.is_empty() || l.len() != was.len() {
                // All of them share the circle anew.
                if let Some(first) = m.rings.first_mut() {
                    first.curves.extend(new.iter().map(|n| Band::Slot(Box::new(slot(n)))));
                    let n = first.curves.len() as f64;
                    for (i, b) in first.curves.iter_mut().enumerate() {
                        let row = match std::mem::replace(b, Band::Slot(Box::default())) { Band::Slot(p) => vec![*p], Band::Row(r) => r.row };
                        *b = Band::Row(Curve { row, arc: Some([i as f64 / n, (i + 1) as f64 / n]), ..Default::default() });
                    }
                    m.slices = first.curves.iter().filter_map(|b| match b { Band::Row(r) => r.arc, _ => None }).map(|arc| Slice { arc, ring: Some(0), most: None }).collect();
                } else {
                    m.rings = vec![Ring { curves: new.iter().map(|n| Band::Slot(Box::new(slot(n)))).collect(), ..Default::default() }];
                    m.slices.clear();
                }
            }
        }
    }
}

/// Puts a button into a folder, or takes it out of all of them.
pub fn put_in(core: &Core, of: &str, id: &str, folder: Option<&str>) -> Result<(), String> {
    let plain = crate::menus::front::plain_name;
    let mut l = folders(core, of);
    // It can be there by the name of its app or by what people see, too.
    let names: Vec<String> = things(core, of).iter().find(|t| t.with.get("id") == Some(&json!(id))).map(crate::menus::front::names_of).unwrap_or(vec![id.into()]).iter().map(|n| plain(n)).collect();
    for c in &mut l {
        c.entries.retain(|e| !names.contains(&plain(e)));
    }
    if let Some(c) = l.iter_mut().find(|c| Some(c.category.as_str()) == folder) && !c.rest {
        c.entries.push(id.into());
    }
    keep_folders(core, of, l)
}

/// Puts a button beside another one: after it if it came from before it.
pub fn put_beside(core: &Core, of: &str, id: &str, to: &str) -> Result<(), String> {
    if id == to {
        return Ok(());
    }
    let mut l: Vec<String> = entries(core, of).into_iter().map(|e| e.id).collect();
    let (from, at) = (l.iter().position(|x| x == id), l.iter().position(|x| x == to));
    l.retain(|x| x != id);
    let n = l.iter().position(|x| x == to).map_or(l.len(), |n| n + from.zip(at).is_some_and(|(f, a)| f < a) as usize);
    l.insert(n, id.into());
    // Those that are hidden or gone keep their places behind them.
    l.extend(list(chosen(core, of, "order")).into_iter().filter(|x| !l.contains(x)).collect::<Vec<_>>());
    choose(core, of, "order", json!(l))
}

/// A name that no folder has yet.
pub fn free_name(l: &[Category], base: &str) -> String {
    let there = |n: &str| n == OTHERS || l.iter().any(|c| c.category == n);
    if !there(base) { base.into() } else { (2..).map(|n| format!("{base} {n}")).find(|n| !there(n)).unwrap() }
}

// ----- the menu -----------------------------------------------------------------------------------------------

/// The slot of its automenu that shows these groups.
fn slot_of(shows: &[&str], first: bool, grows: Side) -> Part {
    let mut p = Part::new(Control::Auto, NAME);
    p.more = More { grows: Some(grows), category_first: first, shows: shows.iter().map(|s| s.to_string()).collect(), faint: Some("Drag something here".into()), ..Default::default() };
    p
}

/// The type of a menu by the name that it has in the settings.
pub fn type_of(name: &str) -> MenuType {
    match name { "wings" => MenuType::Wings, "shine" => MenuType::Shine, "rings" => MenuType::Rings, _ => MenuType::Standard }
}

/// A group of buttons, and how many are in it.
type Group = (Category, usize);

fn groups(core: &Core, of: &str, l: &[Entry], keep: bool) -> Vec<Group> {
    let one = |name: &str, icon: &str, entries: Vec<String>| Category { category: name.into(), icon: Some(icon.into()), entries, ..Default::default() };
    match chosen(core, of, "group").as_str() {
        Some("by-kind") => {
            // Said by the kind, so that what comes later has its place as well.
            let mut g: Vec<Group> = KINDS.iter().map(|k| (one(k.0, k.1, vec![k.0.into()]), l.iter().filter(|e| e.kind == k.0).count())).filter(|g| g.1 > 0).collect();
            if g.len() < 2 { g.clear() } else if let Some(g) = g.first_mut() { g.0.rest = true }
            g
        }
        Some("in-my-folders") => {
            let mine = folders(core, of);
            if mine.is_empty() {
                return vec![];
            }
            let of = |e: &Entry| mine.iter().position(|c| c.entries.contains(&e.id));
            let mut g: Vec<Group> = mine.iter().enumerate().map(|(n, c)| (c.clone(), l.iter().filter(|e| of(e) == Some(n)).count())).collect();
            let rest = l.iter().filter(|e| of(e).is_none()).count();
            if (rest > 0 || keep) && !mine.iter().any(|c| c.rest) {
                g.push((Category { rest: true, ..one(OTHERS, "inbox", vec![]) }, rest));
            }
            g
        }
        _ => vec![],
    }
}

/// Without groups, a radial menu still has several parts: what is in each of them, clockwise from the top.
fn parts(l: &[Entry], n: usize) -> Vec<Group> {
    const SIDES: [&str; 8] = ["Top", "Top right", "Right", "Bottom right", "Bottom", "Bottom left", "Left", "Top left"];
    let name = |i: usize| match n { 4 => SIDES[i * 2].to_string(), 8 => SIDES[i].into(), _ => format!("Part {}", i + 1) };
    (0..n).map(|i| {
        let ids: Vec<String> = l.iter().enumerate().filter(|(k, _)| k * n / l.len().max(1) == i).map(|(_, e)| e.id.clone()).collect();
        (Category { category: name(i), rest: i + 1 == n, entries: ids.clone(), ..Default::default() }, ids.len())
    }).collect()
}

/// The menu that shows the buttons as it was chosen. `keep`: it becomes a file, where what comes later needs a place, too.
pub fn made(core: &Core, of: &str, keep: bool) -> Menu {
    let l = entries(core, of);
    let app = core.app(of);
    let mut m = Menu::default();
    m.head.umodo = "menu/1".into();
    m.head.title = Some(app.as_ref().map_or("Launcher".into(), |a| format!("Launcher of {}", a.title)));
    m.head.icon = Some("rocket".into());
    let kind = type_of(chosen(core, of, "type").as_str().unwrap_or(""));
    let mut g = groups(core, of, &l, keep);
    let named = !g.is_empty();
    let mut a = Auto { auto: NAME.into(), runs: match &app { None => Does::Doo(AUTO.into()), Some(_) => Does::With(Box::new(Call { doo: Some(AUTO.into()), with: [("of".to_string(), json!(of))].into_iter().collect(), ..Default::default() })) }, empty: named && chosen(core, of, "group") == "in-my-folders", ..Default::default() };
    if kind != MenuType::Standard {
        m.r#type = Some(kind);
        let mut c = Part::new(Control::Label, "");
        c.more.icon = Some(app.as_ref().map_or("umodo".into(), |a| a.icon.clone()));
        c.more.tint = app.as_ref().map(|a| Color(metalcore::theme::write(metalcore::theme::hsv(a.hue, 48.0, 62.0))));
        (m.center, m.center_size) = (Some(c), Some(64.0));
    }
    match kind {
        MenuType::Standard => {
            a.slot = Some(Part { what: Some((Control::Button, json!("{title}"))), more: More { icon: Some("{icon}".into()), tip: Some("{tip}".into()), r#as: Some("tile".into()), ..Default::default() } });
            m.layout = Some(Tiles::Slot(slot_of(&[], named, Side::Right)));
            m.width = keep.then_some(580.0);
        }
        MenuType::Wings => {
            // Both sides are about as long.
            if g.len() < 2 {
                let half = l.len().div_ceil(2);
                g = [("Left", &l[..half]), ("Right", &l[half..])].map(|(n, l)| (Category { category: n.into(), entries: l.iter().map(|e| e.id.clone()).collect(), rest: n == "Right", ..Default::default() }, l.len())).into();
            }
            let first = named && g[0].0.category != "Left";
            let long = |g: &Group| g.1.max(1) + first as usize;
            let all: usize = g.iter().map(long).sum();
            let at = (1..g.len()).min_by_key(|k| (2 * g[..*k].iter().map(long).sum::<usize>()).abs_diff(all)).unwrap_or(1);
            let face = |g: &Group| Face { steps: vec![Band::Slot(Box::new(slot_of(&[&g.0.category], first, Side::Down)))], share: Some(long(g) as f64), most: Some(14), ..Default::default() };
            (m.left, m.right) = (g[..at].iter().map(face).collect(), g[at..].iter().map(face).collect());
        }
        MenuType::Shine => {
            let first = g.len() > 1;
            if !first {
                g = parts(&l, l.len().clamp(1, 8));
            }
            m.pies = g.iter().map(|g| Pie { rays: vec![Band::Slot(Box::new(slot_of(&[&g.0.category], first, Side::Down)))], ..Default::default() }).collect();
        }
        MenuType::Rings if g.len() > 1 => {
            // Each has its share of the circle, and none too little of it.
            let all: f64 = g.iter().map(|g| (g.1 + 1).max(2) as f64).sum();
            let mut at = 0.0;
            let arcs: Vec<[f64; 2]> = g.iter().map(|g| { let a = at; at += (g.1 + 1).max(2) as f64 / all; [a, at.min(1.0)] }).map(|a| a.map(|x| (x * 10000.0).round() / 10000.0)).collect();
            m.rings = vec![Ring { curves: g.iter().zip(&arcs).map(|(g, arc)| Band::Row(Curve { row: vec![slot_of(&[&g.0.category], true, Side::Down)], arc: Some(*arc), ..Default::default() })).collect(), ..Default::default() }];
            m.slices = arcs.iter().map(|arc| Slice { arc: *arc, ring: Some(0), most: None }).collect();
        }
        MenuType::Rings => {
            g.clear();
            m.rings = vec![Ring { curves: vec![Band::Slot(Box::new(slot_of(&[], false, Side::Down)))], ..Default::default() }];
        }
    }
    a.categories = g.into_iter().map(|g| g.0).collect();
    m.autos = Things(vec![umodo_formats::types::common::Thing::Good(a)]);
    m
}

/// What it is shown as now: the menu that somebody has edited, or the one that is made of what is chosen.
pub fn shown(core: &Core, of: &str) -> (String, Arc<Menu>) {
    match own(core, of) {
        Some(m) => (m.name, m.doc),
        None => (format!("launcher:{of}"), Arc::new(made(core, of, false))),
    }
}

/// Makes a file of what is shown, to be edited in Menus like any other. If it is one already, that is it.
pub fn to_file(core: &Core, of: &str) -> Result<String, String> {
    if let Some(m) = own(core, of) {
        return Ok(m.name);
    }
    let m = made(core, of, true);
    let base = m.head.title.clone().unwrap_or_default();
    let name = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base} {n}"))).find(|n| core.menus.get(n).is_none()).unwrap();
    core.menus.save(core, &name, &m)?;
    choose(core, of, "menu", json!(name))?;
    choose(core, of, "type", json!("own"))?;
    Ok(name)
}
