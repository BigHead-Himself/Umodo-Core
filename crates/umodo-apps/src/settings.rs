//! Settings: every setting of Umodo and its apps in one place, as pages, as files, and variables.

use crate::kit::{control, page, row};
use egui::{Ui, vec2};
use metalcore::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use umodo_core::core;
use umodo_sdk::*;

#[derive(Clone, Debug, Default)]
struct Page {
    app: String,
    find: String,
    seek: String,
    /// The setting that the section at the right is about: app and name.
    active: Option<(String, String)>,
    go: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct Code {
    app: String,
    text: String,
    disk: String,
    trouble: Option<String>,
}

#[derive(Default)]
pub struct SettingsApp {
    pages: BTreeMap<Area, Page>,
    files: BTreeMap<Area, Code>,
    new: (String, String),
}

fn icon_of(app: &str) -> String {
    if app == "umodo" { "layout-grid".into() } else { core().app(app).map_or("puzzle".into(), |m| m.icon) }
}

/// Something was set: whatever depends on it follows at once.
fn after(app: &str, name: &str) {
    let c = core();
    match (app, name) {
        ("umodo", "theme" | "mode" | "zoom" | "tips") => c.look_again(),
        ("umodo", "doos-without") => c.reload(),
        ("umodo", "clipboard-most") => c.clips.most.store(c.settings.get(app, name).as_f64().unwrap_or(200.0) as usize, std::sync::atomic::Ordering::Relaxed),
        _ => {}
    }
}

impl SettingsApp {
    fn main(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let p = self.pages.entry(v.area).or_default();
        let all = core().settings.all();
        let mut apps: Vec<(String, String)> = vec![];
        for a in &all {
            if !apps.iter().any(|x| x.0 == a.0) {
                apps.push((a.0.clone(), a.1.clone()));
            }
        }
        v.first_row(ui, |ui| {
            let mut n = apps.iter().position(|a| a.0 == p.app).map(|n| n + 1).or(Some(0));
            let icons: Vec<String> = apps.iter().map(|a| icon_of(&a.0)).collect();
            Drop::new(std::iter::once(Choice::new("settings", "All settings")).chain(apps.iter().zip(&icons).map(|(a, i)| Choice::new(i.as_str(), a.1.as_str())))).wide(150.0).show(ui, &mut n);
            p.app = n.and_then(|n| n.checked_sub(1)).map_or(String::new(), |n| apps[n].0.clone());
            Field::new(&mut p.find).icon("search").faint("Search settings").clear().wide((ui.available_width() - 4.0).min(420.0)).id(egui::Id::unique(("settings-find", v.area))).show(ui);
        });
        let words: Vec<String> = p.find.to_lowercase().split_whitespace().map(str::to_string).collect();
        let changed_only = p.seek == "changed";
        let l: Vec<&(String, String, Setting)> = all.iter().filter(|(a, t, s)| (p.app.is_empty() || *a == p.app) && (!changed_only || core().settings.own(a, &s.name).is_some()) && s.name != "order" && { let x = format!("{t} {} {} {} {}", s.title, s.about, s.group, s.name).to_lowercase(); words.iter().all(|w| x.contains(w)) }).collect();
        let go = p.go.take();
        page(ui, "settings", 720.0, |ui| {
            if l.is_empty() {
                show::nothing(ui, "search-x", if changed_only { "Nothing was changed" } else { "No setting is called that" }, "");
            }
            let mut at = (String::new(), String::new());
            let mut i = 0;
            while i < l.len() {
                let (app, title, s) = l[i];
                if at.0 != *app && p.app.is_empty() {
                    ui.add_space(8.0);
                    ui.head(&icon_of(app), title);
                }
                at = (app.clone(), s.group.clone());
                let mut j = i;
                while j < l.len() && l[j].0 == *app && l[j].2.group == s.group {
                    j += 1;
                }
                let id = format!("{app}/{}", s.group);
                nest("", &s.group).id(&id).show(ui, |ui| {
                    for (app, _, s) in &l[i..j] {
                        let own = core().settings.own(app, &s.name);
                        let mut val = core().settings.get(app, &s.name);
                        let r = row(ui, &s.title, &s.about, own.is_some(), |ui| {
                            let w = ui.available_width();
                            if own.is_some() && ui.ico("rotate-ccw", "As it was at first").clicked() {
                                let _ = core().settings.set(app, &s.name, None);
                                after(app, &s.name);
                            }
                            if control(ui, &s.by, &mut val, w - if own.is_some() { 28.0 } else { 0.0 }) {
                                if let Err(e) = core().settings.set(app, &s.name, Some(val.clone())) {
                                    cx.toast("circle-alert", e);
                                }
                                after(app, &s.name);
                            }
                        });
                        if go.as_ref() == Some(&s.name) {
                            r.scroll_to_me(Some(egui::Align::Center));
                            p.active = Some((app.clone(), s.name.clone()));
                        }
                        if r.clicked() || r.hovered() && p.active.is_none() {
                            p.active = Some((app.clone(), s.name.clone()));
                        }
                    }
                });
                ui.add_space(4.0);
                i = j;
            }
        });
    }

    fn setting(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some((app, name)) = self.pages.get(&area).and_then(|p| p.active.clone()) else {
            show::nothing(ui, "settings-2", "No setting is chosen", "Click one to see all about it.");
            return;
        };
        let Some((_, title, s)) = core().settings.all().into_iter().find(|x| x.0 == app && x.2.name == name) else { return };
        flow::scroll_y(ui, "setting", |ui| {
            ui.head("", &s.title);
            ui.faint(&format!("{title} · {}", s.group));
            ui.md(&s.about);
            ui.add_space(6.0);
            let own = core().settings.own(&app, &name);
            nest("info", "Values").fixed().show(ui, |ui| {
                ui.ent("circle-dot", &format!("Now: {}", say(&core().settings.get(&app, &name))));
                ui.ent("circle", &format!("At first: {}", say(&s.usual)));
                if let SetBy::Number { min, max, unit, .. } = &s.by {
                    ui.ent("ruler", &format!("From {min} to {max} {unit}"));
                }
                ui.only_if(own.is_some(), |ui| {
                    if ui.btn("rotate-ccw", "As it was at first", "").clicked() {
                        let _ = core().settings.set(&app, &name, None);
                        after(&app, &name);
                    }
                });
            });
            ui.add_space(4.0);
            nest("braces", "In files and doos").fixed().show(ui, |ui| {
                let key = format!("{app}/{name}");
                if ui.btn("copy", &key, "Copies its key, for doos and hotkeys").clicked() {
                    cx.copy(key);
                }
                if ui.btn("file-json-2", "Open the file", "All that was set for this app").clicked() {
                    cx.open("file", How::Tab, Some(area), json!({"app": app}));
                }
            });
        });
    }

    fn file(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let f = self.files.entry(v.area).or_default();
        if f.app.is_empty() {
            f.app = "umodo".into();
        }
        let path = core().settings.path(&f.app);
        let disk = std::fs::read_to_string(&path).unwrap_or_default();
        if disk != f.disk {
            // Changed elsewhere: only what isn't being typed is replaced.
            if f.text == f.disk {
                f.text = disk.clone();
            }
            f.disk = disk;
        }
        if f.text.is_empty() {
            f.text = format!("{{\n  \"umodo\": \"settings/1\",\n  \"of\": \"{}\",\n  \"set\": {{}}\n}}\n", f.app);
        }
        v.first_row(ui, |ui| {
            let all = core().settings.all();
            let mut apps: Vec<(String, String)> = all.iter().map(|a| (a.0.clone(), a.1.clone())).collect();
            apps.dedup();
            let icons: Vec<String> = apps.iter().map(|a| icon_of(&a.0)).collect();
            let mut n = apps.iter().position(|a| a.0 == f.app);
            Drop::new(apps.iter().zip(&icons).map(|(a, i)| Choice::new(i.as_str(), a.1.as_str()))).wide(150.0).show(ui, &mut n);
            if let Some(n) = n && apps[n].0 != f.app {
                *f = Code { app: apps[n].0.clone(), ..Default::default() };
                return;
            }
            let dirty = f.text != f.disk;
            ui.only_if(dirty && f.trouble.is_none(), |ui| {
                if ui.add(Btn::new("Save").icon("save").main().hot("Ctrl+S")).clicked() || ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                    match std::fs::write(&path, &f.text) {
                        Ok(()) => {
                            core().settings.reload();
                            core().look_again();
                            f.disk = f.text.clone();
                        }
                        Err(e) => cx.toast("circle-alert", e.to_string()),
                    }
                }
            });
            if ui.btn("external-link", "Open elsewhere", "In the program that usually opens it").clicked() {
                if !path.exists() {
                    let _ = std::fs::write(&path, &f.text);
                }
                let _ = core().sys.open(&path.to_string_lossy());
            }
        });
        f.trouble = serde_json::from_str::<Value>(&f.text).err().map(|e| format!("Line {}: {e}", e.line()));
        if let Some(e) = &f.trouble {
            let t = th(ui);
            ui.colored(e, t.c.danger_text);
        }
        code(ui, &mut f.text, "settings-file");
    }

    fn variables(&mut self, ui: &mut Ui, cx: &mut Cx) {
        page(ui, "variables", 720.0, |ui| {
            ui.faint("Values that hotkeys, menus, triggers and doos set and ask for, as `{name}` or in a formula.");
            ui.add_space(4.0);
            let vars = core().world.read().unwrap().variables.clone();
            let mut set: Vec<(String, Option<Value>)> = vec![];
            let w = ui.available_width();
            for (k, val) in &vars {
                ui.horizontal(|ui| {
                    let mut name = k.clone();
                    let f = Field::new(&mut name).wide(w * 0.34).id(egui::Id::unique(("var", k))).show(ui);
                    let mut text = val.as_str().map_or_else(|| val.to_string(), str::to_string);
                    let g = Field::new(&mut text).wide(w * 0.5).id(egui::Id::unique(("value", k))).show(ui);
                    if f.done && name != *k && !name.is_empty() {
                        set.push((k.clone(), None));
                        set.push((name, Some(val.clone())));
                    }
                    if g.done {
                        set.push((k.clone(), Some(read(&text))));
                    }
                    if ui.ico("trash-2", "Forget it").clicked() {
                        set.push((k.clone(), None));
                    }
                });
            }
            // The last row is always empty, for a new one.
            ui.horizontal(|ui| {
                Field::new(&mut self.new.0).wide(w * 0.34).faint("New variable").id(egui::Id::unique("var-new")).show(ui);
                let g = Field::new(&mut self.new.1).wide(w * 0.5).faint("Value").id(egui::Id::unique("value-new")).show(ui);
                if (g.entered || ui.ico("plus", "Add it").clicked()) && !self.new.0.is_empty() {
                    let (k, x) = std::mem::take(&mut self.new);
                    set.push((k, Some(read(&x))));
                }
            });
            if !set.is_empty() {
                let mut world = core().world.write().unwrap();
                for (k, x) in set {
                    match x { Some(x) => { world.variables.insert(k, x); } None => { world.variables.remove(&k); } }
                }
                let all: serde_json::Map<String, Value> = world.variables.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                drop(world);
                if let Err(e) = std::fs::write(core().home.local("settings").join("variables.json"), Value::Object(all).to_string()) {
                    cx.toast("circle-alert", e.to_string());
                }
            }
        });
    }
}

fn read(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_else(|_| json!(s))
}

fn say(v: &Value) -> String {
    match v { Value::Null => "nothing".into(), Value::Bool(b) => if *b { "on".into() } else { "off".into() }, Value::String(s) if s.is_empty() => "empty".into(), Value::String(s) => theme::pretty(s), v => v.to_string() }
}

/// A field for code that fills the rest of the area.
pub fn code(ui: &mut Ui, text: &mut String, id: &str) -> egui::Response {
    let t = th(ui);
    let r = ui.available_size();
    egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).max_height(r.y).show(ui, |ui| {
        let lines = ((r.y / (t.size.mono * 1.35)) as usize).max(8).max(text.lines().count() + 1);
        Field::new(text).lines(lines).wide(r.x.max(300.0) - 12.0).font(t.mono()).tab_types().id(egui::Id::unique(("code", id))).show(ui).response
    }).inner
}

impl App for SettingsApp {
    fn manifest(&self) -> Manifest {
        Manifest {
            kind: AppKind::Core,
            areas: vec![
                AreaKind::new("main", "Settings", "settings", "All settings, with a search").panel(Panel::at(Edge::Left).with(Division::new(190.0, &["seeks", "parts"]))).panel(Panel::at(Edge::Right).with(Division::new(250.0, &["setting"]))).up(),
                AreaKind::new("file", "Settings file", "file-json-2", "What was set, as a file").up(),
                AreaKind::new("variables", "Variables", "variable", "Values that hotkeys, menus and doos share"),
            ],
            sections: vec![Section::new("seeks", "Seeks", "bookmark", "All settings, or only those that were changed"), Section::new("parts", "Apps", "folder-tree", "Apps and their groups of settings"), Section::new("setting", "Setting", "settings-2", "All about the setting that was clicked")],
            commands: vec![Command::new("find", "Search settings", "search", &["F", "Ctrl+F"]).area("main"), Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).area("main"), Command::new("of-app", "Settings of the app", "settings", &[]).about("The settings of the app that is in front").quiet()],
            tips: vec!["A dot beside a name says that it was changed.".into()],
            ..Manifest::new("settings", "Settings", "settings", 220.0, "Every setting of Umodo and its apps")
        }
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, state: &Value) {
        let app = state["app"].as_str().unwrap_or("").to_string();
        match kind {
            "file" => {
                self.files.insert(a, Code { app, ..Default::default() });
            }
            "main" => {
                let name = state["name"].as_str().map(str::to_string);
                if let Some(m) = core().app(&app) {
                    cx.title(a, format!("Settings of {}", m.title), "settings");
                }
                self.pages.insert(a, Page { find: name.as_ref().and_then(|n| core().settings.all().into_iter().find(|s| s.0 == app && s.2.name == *n)).map_or(String::new(), |s| s.2.title), app, go: name, ..Default::default() });
            }
            _ => {}
        }
    }
    fn close(&mut self, _: &mut Cx, a: Area) {
        self.pages.remove(&a);
        self.files.remove(&a);
    }
    fn save(&self, a: Area) -> Value {
        self.pages.get(&a).map(|p| json!({"app": p.app})).or_else(|| self.files.get(&a).map(|f| json!({"app": f.app}))).unwrap_or_default()
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        match (v.kind, v.section()) {
            ("main", "seeks") => {
                let p = self.pages.entry(v.area).or_default();
                for (k, icon, text) in [("", "list", "All"), ("changed", "circle-dot", "Changed")] {
                    if ui.add(Btn::new(text).icon(icon).left().wide(ui.available_width()).on(p.seek == k)).clicked() {
                        p.seek = k.into();
                    }
                }
                if ui.add(Btn::new("Hotkeys").icon("keyboard").left().wide(ui.available_width()).tip("Opens the app Hotkeys")).clicked() {
                    cx.open_in("hotkeys", "", How::Best, Some(v.area), Value::Null);
                }
                if ui.add(Btn::new("Variables").icon("variable").left().wide(ui.available_width())).clicked() {
                    cx.open("variables", How::Tab, Some(v.area), Value::Null);
                }
            }
            ("main", "parts") => {
                let p = self.pages.entry(v.area).or_default();
                let mut at: (String, String) = Default::default();
                flow::scroll_y(ui, "parts", |ui| {
                    for (app, title, s) in core().settings.all() {
                        if at.0 != app {
                            at = (app.clone(), String::new());
                            if ui.add(Btn::new(title).icon(icon_of(&app)).left().wide(ui.available_width()).on(p.app == app).flat()).clicked() {
                                p.app = if p.app == app { String::new() } else { app.clone() };
                                p.find.clear();
                            }
                        }
                        if at.1 != s.group {
                            at.1 = s.group.clone();
                            ui.horizontal(|ui| {
                                ui.add_space(18.0);
                                if ui.add(Btn::new(s.group.clone()).left().small().wide(ui.available_width()).flat()).clicked() {
                                    p.app = app.clone();
                                    p.find.clear();
                                    p.go = Some(s.name.clone());
                                }
                            });
                        }
                    }
                });
            }
            ("main", "setting") => self.setting(ui, cx, v.area),
            ("file", _) => self.file(ui, cx, v),
            ("variables", _) => self.variables(ui, cx),
            _ => self.main(ui, cx, v),
        }
        let _ = vec2(0.0, 0.0);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        match r.command.as_str() {
            "undo" => match core().settings.undo() {
                Some((a, n)) => {
                    after(&a, &n);
                    cx.toast("undo-2", format!("{} is as it was before", theme::pretty(&n)));
                }
                None => cx.toast("undo-2", "Nothing was changed before"),
            },
            "find" => {
                if let Some(a) = r.area {
                    cx.say(Say::Focus(a));
                }
            }
            _ => return false,
        }
        true
    }
}
