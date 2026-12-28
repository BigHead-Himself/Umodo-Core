//! Moapps: gets, updates and removes apps, and runs those that somebody is making.

use crate::catalog::{Entry, Goods, Shop};
use egui::{Ui, Vec2, vec2};
use metalcore::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use umodo_core::core;
use umodo_core::packages::{Installed, Offer};
use umodo_formats::doc::File;
use umodo_formats::types::own::Package;
use umodo_sdk::*;

pub const NAME: &str = "moapps";

struct Apps;

pub fn category_icon(c: &str) -> &'static str {
    match c {
        "Life" => "sun",
        "Media" => "clapperboard",
        "Writing" => "pen-line",
        "Work" => "briefcase",
        "Money" => "wallet",
        "Making" => "hammer",
        "Files" => "folder",
        "Science" => "flask-conical",
        "Games" => "gamepad-2",
        "Web" => "globe",
        "Core" => "cpu",
        "Bridges" => "cable",
        _ => "shapes",
    }
}

impl Goods for Apps {
    fn more(&self) -> Vec<Entry> {
        let c = core();
        c.apps.read().unwrap().iter().filter(|m| m.kind == AppKind::Core).map(|m| Entry {
            offer: Offer { name: m.name.clone(), kind: "app".into(), title: m.title.clone(), icon: m.icon.clone(), hue: m.hue as f64, about: m.about.clone(), by: "Umodo".into(), version: umodo_core::home::VERSION.into(), category: "Core".into(), brings: brings(m), ..Default::default() },
            have: None, newer: false, part: true,
        }).collect()
    }
    fn categories(&self, e: &Entry) -> Vec<(String, String)> {
        let c = if e.offer.category.is_empty() { "Others" } else { &e.offer.category };
        vec![(c.into(), category_icon(c).into())]
    }
    fn page(&mut self, ui: &mut Ui, _: &mut Cx, e: &Entry, _: Area) {
        shows(ui, e);
    }
}

/// What an app has, as the catalogue says it.
fn brings(m: &Manifest) -> Vec<String> {
    let mut l: Vec<String> = m.areas.iter().filter(|a| !a.hidden).map(|a| format!("area:{}", a.title)).collect();
    l.extend(m.contexts.iter().map(|c| format!("context:{}", c.title)));
    l
}

/// "What it brings": areas, doos, contexts and types of items, before getting it.
pub fn shows(ui: &mut Ui, e: &Entry) {
    let mut l = e.offer.brings.clone();
    if let Some(m) = e.have.as_ref().and_then(umodo_core::Core::app_of) {
        l = brings(&m);
        l.extend(e.offer.brings.iter().filter(|b| !b.starts_with("area:") && !b.starts_with("context:")).cloned());
    }
    if l.is_empty() {
        return;
    }
    nest("puzzle", "What it brings").info(&l.len().to_string()).show(ui, |ui| {
        for (kind, title, icon, hue) in [("area", "Areas", "layout-panel-left", 160.0), ("menu", "Menus", "square-menu", 45.0), ("doo", "Doos", "play", 220.0), ("context", "Contexts", "crosshair", 280.0), ("item", "Types of items", "shapes", 20.0), ("hotkey", "Hotkeys", "keyboard", 190.0)] {
            let of: Vec<&str> = l.iter().filter_map(|b| b.strip_prefix(kind)?.strip_prefix(':')).collect();
            if of.is_empty() {
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                ui.faint(title);
                for b in of {
                    show::chip(ui, icon, b, Some(hue));
                }
            });
        }
    });
}

/// An app that somebody is making: a folder with a manifest.
#[derive(Clone)]
struct Own {
    folder: PathBuf,
    package: Result<Package, String>,
}

pub struct Moapps {
    shop: Shop,
    /// Which apps of one's own run now.
    runs: BTreeMap<String, bool>,
    find: String,
    kinds: [bool; 2],
}

impl Default for Moapps {
    fn default() -> Self {
        Moapps { shop: Shop::new(&["app"], "app", "layout-grid"), runs: Default::default(), find: String::new(), kinds: [true, true] }
    }
}

fn folders() -> Vec<String> {
    serde_json::from_value(core().settings.get(NAME, "own-apps")).unwrap_or_default()
}

fn own() -> Vec<Own> {
    folders().into_iter().map(|f| {
        let folder = PathBuf::from(f);
        Own { package: File::<Package>::load(&folder.join("manifest.json")).map(|f| f.data).map_err(|e| e.to_string()), folder }
    }).collect()
}

/// What a new app starts with.
fn template(folder: &std::path::Path, name: &str, title: &str) -> Result<(), String> {
    let w = |p: &str, s: String| -> Result<(), String> {
        let to = folder.join(p);
        std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&to, s).map_err(|e| format!("{}: {e}", to.display()))
    };
    let exe = if cfg!(windows) { format!("target/release/{name}.exe") } else { format!("target/release/{name}") };
    w("manifest.json", serde_json::to_string_pretty(&json!({"umodo": "package/1", "title": title, "about": "What it is for.", "icon": "sparkles", "package": name, "type": "app", "version": "0.1.0", "runs": {"any": [format!("{{folder}}/{exe}")]}})).unwrap())?;
    w("Cargo.toml", format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\numodo-sdk = {{ git = \"https://github.com/BigHead-Himself/Umodo-Core\" }}\n"))?;
    w("src/main.rs", format!(r#"use umodo_sdk::*;

#[derive(Default)]
struct Mine {{
    clicks: u32,
}}

impl App for Mine {{
    fn manifest(&self) -> Manifest {{
        Manifest {{
            areas: vec![AreaKind::new("main", "{title}", "sparkles", "What it is for")],
            ..Manifest::new("{name}", "{title}", "sparkles", 200.0, "What it is for")
        }}
    }}

    fn view(&mut self, ui: &mut egui::Ui, _cx: &mut Cx, _v: &View) {{
        if ui.button(format!("Clicked {{}} times", self.clicks)).clicked() {{
            self.clicks += 1;
        }}
    }}
}}

fn main() {{
    serve(Mine::default());
}}
"#))
}

impl Moapps {
    fn mine(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let c = core();
        if !c.settings.is_on(NAME, "i-make-apps") {
            show::nothing(ui, "hammer", "For those who make apps", "An app is a folder with a manifest and a program.");
            ui.vertical_centered(|ui| {
                if ui.add(Btn::new("I make apps").icon("hammer").main()).clicked() {
                    let _ = c.settings.set(NAME, "i-make-apps", Some(json!(true)));
                }
            });
            return;
        }
        v.first_row(ui, |ui| {
            let r = ui.btn("plus", "New app", "A folder with a small app that already runs");
            pop::panel(&r, |ui| {
                let id = egui::Id::unique("new app");
                let mut s: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                Field::new(&mut s).faint("What is it called?").wide(220.0).focus(true).show(ui);
                ui.data_mut(|d| d.insert_temp(id, s.clone()));
                let name: String = s.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
                let to = c.home.stuff().join("code").join(&name);
                if !name.is_empty() {
                    ui.faint(&c.home.short(&to));
                }
                if ui.add_enabled(!name.is_empty() && !to.exists(), Btn::new("Make it").icon("hammer").main()).clicked() {
                    match template(&to, &name, s.trim()) {
                        Ok(()) => self.add(to.to_string_lossy().into_owned()),
                        Err(e) => cx.toast("circle-alert", e),
                    }
                    ui.data_mut(|d| d.remove::<String>(id));
                    pop::close(ui.ctx());
                }
            });
            let r = ui.btn("folder-plus", "Add a folder", "The folder of an app that is there already");
            pop::panel(&r, |ui| {
                let id = egui::Id::unique("app folder");
                let mut s: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                Field::new(&mut s).faint("Path of the folder with its manifest.json").wide(340.0).focus(true).show(ui);
                ui.data_mut(|d| d.insert_temp(id, s.clone()));
                let ok = PathBuf::from(s.trim().trim_matches('"')).join("manifest.json").exists();
                if ui.add_enabled(ok, Btn::new("Add").icon("check").main()).clicked() {
                    self.add(s.trim().trim_matches('"').into());
                    ui.data_mut(|d| d.remove::<String>(id));
                    pop::close(ui.ctx());
                }
            });
        });
        ui.add_space(4.0);
        let l = own();
        if l.is_empty() {
            return show::nothing(ui, "hammer", "No app of your own so far", "\"New app\" makes one that already runs.");
        }
        flow::scroll_y(ui, "mine", |ui| {
            Flow::new(270.0, 112.0).show(ui, l.len(), |ui, n| self.own_card(ui, cx, v, &l[n]));
        });
    }

    fn add(&mut self, folder: String) {
        let mut l = folders();
        if !l.contains(&folder) {
            l.push(folder);
        }
        let _ = core().settings.set(NAME, "own-apps", Some(json!(l)));
    }

    fn own_card(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, o: &Own) {
        let c = core();
        nest::seg().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (title, icon, about) = match &o.package {
                Ok(p) => (p.head.title.clone().unwrap_or(p.package.clone()), p.head.icon.clone().unwrap_or("package".into()), format!("{}  ·  {}", p.version, c.home.short(&o.folder))),
                Err(e) => (o.folder.file_name().unwrap_or_default().to_string_lossy().into_owned(), "file-warning".into(), e.clone()),
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                crate::catalog::logo(ui, r, &Entry { offer: Offer { icon, hue: 200.0, ..Default::default() }, have: None, newer: false, part: false });
                ui.vertical(|ui| {
                    ui.strong_text(&title);
                    ui.add(egui::Label::new(egui::RichText::new(&about).small().color(th(ui).c.muted)).truncate());
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Ok(p) = &o.package {
                    let on = self.runs.get(&p.package).copied().unwrap_or(false);
                    if ui.add(Btn::new(if on { "Stop" } else { "Run" }).icon(if on { "square" } else { "play" }).small().on(on)).clicked() {
                        if on { self.stop(&p.package) } else { self.start(cx, v.area, o, p) }
                    }
                    if ui.add_enabled(on, Btn::new("Reload").icon("refresh-cw").small().hot("Ctrl+R")).clicked() {
                        self.stop(&p.package);
                        self.start(cx, v.area, o, p);
                    }
                    if ui.add(Btn::new("Publish").icon("upload").small().tip("Sends it to the catalogue, once there is a server")).clicked() {
                        let _ = c.publish("app", &json!({"name": p.package, "version": p.version}));
                        cx.toast("upload", format!("{title} can be published once Umodo's website is there"));
                    }
                }
                if ui.ico("folder-open", "Show its folder").clicked() {
                    let _ = c.sys.show(&o.folder);
                }
                if ui.ico("x", "Take it from this list. Its folder stays").clicked() {
                    let f = o.folder.to_string_lossy().into_owned();
                    let l: Vec<String> = folders().into_iter().filter(|x| *x != f).collect();
                    let _ = c.settings.set(NAME, "own-apps", Some(json!(l)));
                }
            });
        });
    }

    /// Asks the program what it is, and gives it to the shell as an app.
    fn start(&mut self, cx: &mut Cx, area: Area, o: &Own, p: &Package) {
        let c = core();
        let i = Installed { name: p.package.clone(), kind: "app".into(), version: p.version.clone(), folder: o.folder.clone(), off: false, manifest: p.clone(), denies: vec![], keeps: false };
        let r = (|| {
            let words = p.runs.get("any").or(p.runs.get(std::env::consts::OS)).ok_or("Its manifest doesn't say what runs")?;
            let at = [("folder".to_string(), json!(o.folder.to_string_lossy()))].into_iter().collect();
            let w: Vec<String> = words.iter().map(|w| metalcore::files::fill(w, &at)).collect();
            let out = std::process::Command::new(&w[0]).args(&w[1..]).arg("--manifest").current_dir(&o.folder).output().map_err(|e| format!("{}: {e}. Has it been built?", w[0]))?;
            std::fs::write(o.folder.join("app.json"), &out.stdout).map_err(|e| e.to_string())?;
            c.program(&i).ok_or("Its program doesn't say what it is".to_string())
        })();
        match r {
            Ok((m, starter)) => {
                let (name, m2) = (m.name.clone(), m.clone());
                c.window(move |s| s.install(m2, starter));
                self.runs.insert(name.clone(), true);
                self.note(&name, false, "started");
                cx.open_in(&name, "", How::Beside, Some(area), Value::Null);
            }
            Err(e) => {
                self.note(&p.package, true, &e);
                cx.toast("circle-alert", e);
            }
        }
    }

    fn stop(&mut self, name: &str) {
        let n = name.to_string();
        core().window(move |s| s.apps.stop(&n));
        self.runs.remove(name);
        self.note(name, false, "stopped");
    }

    fn note(&self, name: &str, wrong: bool, text: &str) {
        core().apps_said.write().unwrap().push((umodo_formats::time::now(), name.into(), wrong, text.into()));
    }

    fn messages(&mut self, ui: &mut Ui) {
        let t = th(ui);
        ui.horizontal(|ui| {
            Field::new(&mut self.find).icon("search").faint("Search messages").clear().wide(220.0).show(ui);
            ui.lit(&mut self.kinds[0], "message-square", "", "What it writes");
            ui.lit(&mut self.kinds[1], "circle-alert", "", "What went wrong");
            if ui.ico("eraser", "Empty the list").clicked() {
                core().apps_said.write().unwrap().clear();
            }
        });
        let l = core().apps_said.read().unwrap().clone();
        let find = self.find.to_lowercase();
        let now = core().now();
        flow::scroll_y(ui, "messages", |ui| {
            for (at, who, wrong, text) in l.iter().rev().filter(|m| self.kinds[m.2 as usize] && (find.is_empty() || format!("{} {}", m.1, m.3).to_lowercase().contains(&find))).take(400) {
                ui.horizontal(|ui| {
                    ui.faint(&umodo_core::ago(*at, &now));
                    ui.strong_text(who);
                    ui.colored(text, if *wrong { t.c.danger_text } else { t.c.text });
                });
            }
        });
    }
}

impl App for Moapps {
    fn manifest(&self) -> Manifest {
        let mut commands = Shop::commands("explore", "app");
        commands.push(Command::new("reload", "Reload the app that runs", "refresh-cw", &["Ctrl+R"]).area("mine").group("My apps"));
        Manifest {
            kind: AppKind::Core,
            areas: vec![
                AreaKind::new("explore", "Apps", "store", "Gets, updates and removes apps")
                    .panel(Panel::at(Edge::Left).with(Division::new(210.0, &["filters"])).closed())
                    .panel(Panel::at(Edge::Right).with(Division::new(230.0, &["downloads"])).closed()),
                AreaKind::new("mine", "My Apps", "hammer", "Runs and publishes apps that you make").panel(Panel::at(Edge::Bottom).with(Division::new(150.0, &["messages"])).closed()),
            ],
            sections: vec![
                Section::new("filters", "Filters", "filter", "Which apps are shown"),
                Section::new("downloads", "Downloads", "download", "What is being got"),
                Section::new("messages", "Messages", "message-square-text", "What the apps that run write, and what went wrong").fills(),
            ],
            commands,
            contexts: vec![
                Context::new("moapps:updates", "There are updates", "The variable moapps.updates says how many"),
                Context::new("moapps:installed", "An app is installed", "With its name after it: moapps:installed/drawdoo. It is there and on"),
            ],
            settings: vec![
                Setting::new("Making apps", "i-make-apps", "I make apps", "The area My Apps runs apps from their folders.", SetBy::Switch, false),
            ],
            tips: vec!["G gets, updates or removes the app that is picked.".into(), "An update that wants to do more than before asks first.".into()],
            ..Manifest::new(NAME, "Moapps", "store", 150.0, "Gets, updates and removes apps")
        }
    }

    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        if kind == "explore" {
            self.shop.open(a, state);
        }
    }
    fn close(&mut self, _: &mut Cx, a: Area) {
        self.shop.close(a);
    }
    fn save(&self, a: Area) -> Value {
        self.shop.save(a)
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        if r.command == "reload" {
            for o in own() {
                if let Ok(p) = &o.package && self.runs.contains_key(&p.package) {
                    self.stop(&p.package);
                    self.start(cx, r.area.unwrap_or_default(), &o, p);
                }
            }
            return true;
        }
        self.shop.run(cx, r)
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.shop.entries(&Apps);
        match v.section() {
            "filters" => self.shop.filters(ui),
            "downloads" => self.shop.downloads(ui),
            "messages" => self.messages(ui),
            _ if v.kind == "mine" => self.mine(ui, cx, v),
            _ => self.shop.view(ui, cx, v, &mut Apps),
        }
    }
}
