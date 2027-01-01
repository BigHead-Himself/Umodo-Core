//! Settings: every setting of Umodo and its apps in one place, as pages, as files, and variables.

use crate::kit::{control, large_control, page, row, typed};
use boxcore::code::{self, Mark};
use egui::{Rect, Ui, pos2, vec2};
use metalcore::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use umodo_core::core;
use umodo_core::settings::{self, Was};
use umodo_host::*;

#[derive(Clone, Debug)]
struct Page {
    app: String,
    find: String,
    seek: String,
    /// The setting that the section at the right is about: app and name.
    active: Option<(String, String)>,
    go: Option<String>,
    /// The values that it had, and which state of the settings that is about.
    was: ((u64, String, String), Vec<Was>),
    /// How wide the columns of the section are, with three of them and with two.
    shares: [Vec<f32>; 2],
}

impl Default for Page {
    fn default() -> Page {
        Page { app: String::new(), find: String::new(), seek: String::new(), active: None, go: None, was: Default::default(), shares: [vec![1.0; 3], vec![1.0; 2]] }
    }
}

#[derive(Clone, Debug, Default)]
struct Code {
    app: String,
    /// The setting that it was opened for.
    name: Option<String>,
    /// Its line is to be brought into sight.
    go: bool,
    text: String,
    disk: String,
    /// The text that `trouble` is about.
    checked: String,
    trouble: Option<String>,
    /// What is odd about it, although it is clear what is meant.
    odd: Vec<String>,
}

#[derive(Default)]
pub struct SettingsApp {
    pages: BTreeMap<Area, Page>,
    files: BTreeMap<Area, Code>,
    new: (String, String),
}

fn icon_of(app: &str) -> String {
    if app == "umodo" { "layout-grid".into() } else { core().of(app, |m| m.icon.clone()).unwrap_or_else(|| "puzzle".into()) }
}

/// A value as it is read: "120%", "On", "Dark".
fn say(s: &Setting, v: &Value) -> String {
    match (&s.by, v) {
        (_, Value::Null) => "Nothing".into(),
        (_, Value::Bool(b)) => if *b { "On".into() } else { "Off".into() },
        (_, Value::String(x)) if x.is_empty() => "Empty".into(),
        (SetBy::Choice(_), Value::String(x)) => theme::pretty(x),
        (SetBy::Number { unit, .. }, v) => {
            let gap = if unit.is_empty() || unit == "%" || unit == "°" { "" } else { " " };
            format!("{}{gap}{unit}", v.as_f64().unwrap_or(0.0))
        }
        (_, Value::String(x)) => x.clone(),
        (_, v) => v.to_string(),
    }
}

/// Who has changed it, and when: "yesterday, 14:05 · you".
fn since(w: &Was) -> String {
    if w.t == 0 {
        return "at first".into();
    }
    let who = match w.by.as_str() {
        settings::USER => "you".into(),
        settings::UNKNOWN => "in the file".into(),
        "doo" => "a doo".into(),
        a => { let a = a.trim_start_matches("app:"); core().of(a, |m| m.title.clone()).unwrap_or_else(|| theme::pretty(a)) }
    };
    let on = if w.device.is_empty() || w.device == core().settings.device() { String::new() } else { format!(" on {}", w.device) };
    format!("{} · {who}{on}", umodo_core::ago(w.t, &umodo_formats::time::Now::here()))
}

/// What it is on each device, if that isn't the same: "Here: 150%. All others: 100%."
fn everywhere(app: &str, s: &Setting) -> String {
    let c = &core().settings;
    let mut l = vec![];
    if c.is_only_here(app, &s.name) {
        l.push(format!("Here: {}.", say(s, &c.get(app, &s.name))));
    }
    l.extend(c.elsewhere(app, &s.name).iter().map(|(d, v)| format!("{d}: {}.", say(s, v))));
    l.push(format!("All others: {}.", say(s, &c.shared(app, &s.name))));
    l.join(" ")
}

fn put(cx: &mut Cx, r: Result<(), String>) {
    if let Err(e) = r {
        cx.toast("circle-alert", e);
    }
}

/// At both ends of the column with the controls there is room for an icon, so that no control moves when one of them comes.
const END: f32 = 30.0;

impl SettingsApp {
    fn main(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let p = self.pages.entry(v.area).or_default();
        let set = &core().settings;
        let all = set.all();
        let mut apps: Vec<(String, String)> = vec![];
        for a in &all {
            if !apps.iter().any(|x| x.0 == a.0) {
                apps.push((a.0.clone(), a.1.clone()));
            }
        }
        v.first_row(ui, |ui| { let all = ui.available_width(); flow::middle(ui, |ui| {
            let mut n = apps.iter().position(|a| a.0 == p.app).map(|n| n + 1).or(Some(0));
            let icons: Vec<String> = apps.iter().map(|a| icon_of(&a.0)).collect();
            Drop::new(std::iter::once(Choice::new("settings", "All settings")).chain(apps.iter().zip(&icons).map(|(a, i)| Choice::new(i.as_str(), a.1.as_str())))).wide(150.0).show(ui, &mut n);
            p.app = n.and_then(|n| n.checked_sub(1)).map_or(String::new(), |n| apps[n].0.clone());
            let room = all - 150.0 - ui.spacing().item_spacing.x * 2.0;
            Field::new(&mut p.find).icon("search").faint("Search settings").clear().wide(room.clamp(90.0, 420.0)).id(egui::Id::unique(("settings-find", v.area))).show(ui);
        }) });
        let words: Vec<String> = p.find.to_lowercase().split_whitespace().map(str::to_string).collect();
        let (changed_only, apart_only) = (p.seek == "changed", p.seek == "devices");
        let fits = |(a, t, s): &(String, String, Setting)| {
            if !p.app.is_empty() && *a != p.app || s.name == "order" || changed_only && set.own(a, &s.name).is_none() || apart_only && !(set.is_only_here(a, &s.name) || !set.elsewhere(a, &s.name).is_empty()) {
                return false;
            }
            let choices = if let SetBy::Choice(l) = &s.by { l.join(" ") } else { String::new() };
            let x = format!("{t} {} {} {} {} {choices} {}", s.title, s.about, s.group, s.name, say(s, &set.get(a, &s.name))).to_lowercase();
            words.iter().all(|w| x.contains(w))
        };
        let l: Vec<&(String, String, Setting)> = all.iter().filter(|x| fits(x)).collect();
        let go = p.go.take();
        page(ui, "settings", 720.0, |ui| {
            let t = th(ui);
            if l.is_empty() {
                match p.seek.as_str() {
                    "changed" if words.is_empty() => show::nothing(ui, "circle-dot", "Nothing was changed", "All settings are as they were at first."),
                    "devices" if words.is_empty() => show::nothing(ui, "monitor-smartphone", "All devices have the same settings", "In the panel of a setting, \"Only on this device\" gives this one a value of its own."),
                    _ => show::nothing(ui, "search-x", "No setting is called that", ""),
                }
            }
            for (app, title) in apps.iter().filter(|a| p.app.is_empty() || a.0 == p.app) {
                let Some(e) = set.trouble(app) else { continue };
                flow::middle(ui, |ui| {
                    ui.colored(&format!("{title}: there is a mistake in the settings file, {e}. The last valid version is in use."), t.c.danger_text);
                });
                flow::middle(ui, |ui| if ui.btn("file-json-2", "Open the file", "Nothing can be changed here until the file is right").clicked() {
                    cx.open("file", How::Tab, Some(v.area), json!({"app": app}));
                });
            }
            let mut at = String::new();
            let mut i = 0;
            while i < l.len() {
                let (app, title, s) = l[i];
                if at != *app && p.app.is_empty() {
                    ui.add_space(8.0);
                    flow::middle(ui, |ui| ui.head(&icon_of(app), title));
                }
                at = app.clone();
                let mut j = i;
                while j < l.len() && l[j].0 == *app && l[j].2.group == s.group {
                    j += 1;
                }
                let id = format!("{app}/{}", s.group);
                nest("", &s.group).id(&id).show(ui, |ui| {
                    for (app, title, s) in &l[i..j] {
                        let me = (app.clone(), s.name.clone());
                        let (mut val, here) = (set.get(app, &s.name), set.is_only_here(app, &s.name));
                        let differs = val != s.usual;
                        let mut about = if apart_only { everywhere(app, s) } else { s.about.clone() };
                        if s.restart {
                            about += &format!(" Works after a restart of {title}.");
                        }
                        let (from, back) = (ui.cursor().min, ui.painter().add(egui::Shape::Noop));
                        let r = row(ui, &s.title, about.trim(), differs, |ui| {
                            let all = Rect::from_min_size(ui.available_rect_before_wrap().min, vec2(ui.available_width(), t.row()));
                            let c = flow::within(ui, all.shrink2(vec2(END, 0.0)), "control", |ui| {
                                flow::middle(ui, |ui| if control(ui, &s.by, &mut val, all.width() - 2.0 * END) {
                                    put(cx, set.set(app, &s.name, Some(val.clone())));
                                });
                                ui.min_rect()
                            });
                            ui.allocate_rect(all.union(c), egui::Sense::hover());
                            let end = |x: f32| Rect::from_min_size(pos2(x, all.min.y), vec2(END, all.height()));
                            if here && flow::within(ui, end(all.min.x), "here", |ui| ui.ico("monitor", &format!("Only on this device. All others: {}", say(s, &set.shared(app, &s.name))))).clicked() {
                                p.active = Some(me.clone());
                            }
                            if differs && flow::within(ui, end(all.max.x - END + 4.0), "first", |ui| ui.ico("rotate-ccw", &format!("As it was at first: {}", say(s, &s.usual)))).clicked() {
                                put(cx, set.set(app, &s.name, None));
                            }
                            if set.waits(app, &s.name) {
                                let below = Rect::from_min_size(pos2(all.min.x, all.union(c).max.y + 4.0), all.size());
                                if flow::within(ui, below, "restart", |ui| flow::middle(ui, |ui| ui.add(Btn::new("Restart now").icon("refresh-cw").main()))).clicked() {
                                    core().start_again(app);
                                }
                                ui.allocate_rect(below, egui::Sense::hover());
                            }
                        });
                        if p.active.as_ref() == Some(&me) {
                            let all = Rect::from_min_max(from - vec2(4.0, 0.0), pos2(from.x + ui.available_width() + 4.0, ui.cursor().min.y - 1.0));
                            ui.painter().set(back, egui::Shape::rect_filled(all, t.round(), t.c.accent.gamma_multiply(0.09)));
                        }
                        if go.as_ref() == Some(&s.name) {
                            r.scroll_to_me(Some(egui::Align::Center));
                            p.active = Some(me.clone());
                        }
                        if r.clicked() || r.hovered() && p.active.is_none() {
                            p.active = Some(me);
                        }
                    }
                });
                ui.add_space(4.0);
                i = j;
            }
        });
    }

    /// All about one setting: what it is for, what it is and where, its place in the file, and what it was before.
    fn setting(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(p) = self.pages.get_mut(&area) else { return };
        let set = &core().settings;
        let Some((app, title, s)) = p.active.as_ref().and_then(|a| set.all().into_iter().find(|x| x.0 == a.0 && x.2.name == a.1)) else {
            show::nothing(ui, "settings-2", "No setting is chosen", "Click one to see all about it.");
            return;
        };
        let now = (set.mark(), app.clone(), s.name.clone());
        if p.was.0 != now {
            p.was = (now, set.past(&app, &s.name));
        }
        let was = &p.was.1;
        flow::scroll_y(ui, "setting", |ui| {
            // Beside each other where there is room, as in a panel at the bottom.
            match ui.available_width() {
                w if w > 780.0 => flow::columns(ui, "three", &mut p.shares[0], 230.0, |ui, n| [value, places, before][n](ui, cx, area, &app, &title, &s, was)),
                w if w > 520.0 => flow::columns(ui, "two", &mut p.shares[1], 230.0, |ui, n| {
                    if n == 0 { value(ui, cx, area, &app, &title, &s, was) } else {
                        places(ui, cx, area, &app, &title, &s, was);
                        before(ui, cx, area, &app, &title, &s, was)
                    }
                }),
                _ => [value, places, before].into_iter().for_each(|f| f(ui, cx, area, &app, &title, &s, was)),
            }
        });
    }

    fn file(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let f = self.files.entry(v.area).or_default();
        if f.app.is_empty() {
            f.app = "umodo".into();
        }
        let set = &core().settings;
        let path = set.path(&f.app);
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
        v.first_row(ui, |ui| flow::middle(ui, |ui| {
            let mut apps: Vec<(String, String)> = set.all().iter().map(|a| (a.0.clone(), a.1.clone())).collect();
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
                if ui.add(Btn::new("Save").icon("save").main().hot("Ctrl+S")).clicked() || dirty && f.trouble.is_none() && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                    match set.save_text(&f.app, &f.text) {
                        Ok(()) => f.disk = f.text.clone(),
                        Err(e) => cx.toast("circle-alert", e),
                    }
                }
            });
            if ui.btn("external-link", "Open elsewhere", "In the program that usually opens it").clicked() {
                if !path.exists() {
                    let _ = std::fs::write(&path, &f.text);
                }
                let _ = core().sys.open(&path.to_string_lossy());
            }
        }));
        if f.checked != f.text {
            f.checked = f.text.clone();
            (f.trouble, f.odd) = settings::check(&f.text).map_or_else(|e| (Some(e), vec![]), |l| (None, l));
        }
        let mut marks: Vec<Mark> = f.odd.iter().filter_map(|o| Some(Mark { line: code::line_of(o, "")?, text: o.clone(), wrong: false })).collect();
        if let Some(e) = &f.trouble {
            let t = th(ui);
            let mut say: String = e.clone();
            if let Some(c) = say.get(..1).map(str::to_uppercase) {
                say.replace_range(..1, &c);
            }
            flow::middle(ui, |ui| show::entry(ui, "triangle-alert", &format!("{say}. The last valid version is in use."), t.font(), t.c.danger_text));
            if let Some(line) = code::line_of(e, "") {
                marks.push(Mark { line, text: say, wrong: true });
            }
        }
        // The setting that somebody asked for, on its line.
        let line = f.name.as_ref().and_then(|n| line_in(&f.text, n));
        if let Some(line) = line {
            let text = set.all().into_iter().find(|x| x.0 == f.app && Some(&x.2.name) == f.name.as_ref()).map_or_else(String::new, |x| x.2.title);
            marks.push(Mark { line, text, wrong: false });
        }
        let go = std::mem::take(&mut f.go).then_some(line).flatten();
        code::edit(ui, ("settings-file", v.area), &mut f.text, "json", &marks, go);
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
                    let f = typed(ui, ("var", k), &mut name, "Name", 1, w * 0.34);
                    let mut text = val.as_str().map_or_else(|| val.to_string(), str::to_string);
                    let g = typed(ui, ("value", k), &mut text, "Value", 1, w * 0.5);
                    if f && !name.is_empty() {
                        set.push((k.clone(), None));
                        set.push((name, Some(val.clone())));
                    }
                    if g {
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

/// The line, from 0, on which the value of a setting stands that counts on this device; without one, where all of them stand.
fn line_in(text: &str, name: &str) -> Option<usize> {
    let key = name.replace('~', "~0").replace('/', "~1");
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let here = |w: &Value| match &w["when"]["device"] { Value::Array(l) => l.iter().any(|d| d == core().settings.device()), d => d == core().settings.device() };
    let own = v["when"].as_array().into_iter().flatten().enumerate().filter(|(_, w)| here(w) && w["set"].get(name).is_some()).map(|(n, _)| format!("/when/{n}/set/{key}")).last();
    let at = [own.unwrap_or_default(), format!("/set/{key}"), "/set".into()];
    at.iter().filter(|a| !a.is_empty()).find_map(|a| umodo_formats::schema::line_of(text, a)).map(|n| n - 1)
}

/// What a setting is for, and what it is now.
fn value(ui: &mut Ui, cx: &mut Cx, _: Area, app: &str, title: &str, s: &Setting, _: &[Was]) {
    let set = &core().settings;
    let mut val = set.get(app, &s.name);
    let t = th(ui);
    ui.add_space(2.0);
    ui.vertical_centered(|ui| {
        let one = |ui: &mut Ui, s: &str, f: egui::FontId, c: egui::Color32| ui.add(egui::Label::new(egui::RichText::new(s).font(f).color(c)).wrap().halign(egui::Align::Center));
        one(ui, &s.title, t.title(), t.c.text_strong);
        one(ui, &format!("{title} · {}", s.group), t.small(), t.c.muted);
        one(ui, &s.about, t.font(), t.c.text);
    });
    ui.add_space(4.0);
    let w = ui.available_width();
    flow::middle(ui, |ui| if large_control(ui, &s.by, &mut val, w) {
        put(cx, set.set(app, &s.name, Some(val.clone())));
    });
    flow::middle(ui, |ui| ui.only_if(val != s.usual, |ui| if ui.btn("rotate-ccw", &format!("Default: {}", say(s, &s.usual)), "Makes it as it was at first").clicked() {
        put(cx, set.set(app, &s.name, None));
    }));
    if s.restart {
        flow::middle(ui, |ui| ui.faint(&format!("Works after a restart of {title}")));
        let waits = set.waits(app, &s.name);
        let b = Btn::new("Restart now").icon("refresh-cw").tip(if waits { "What was set now begins to work" } else { "It is as it was set already" });
        if flow::middle(ui, |ui| ui.add(if waits { b.main() } else { b })).clicked() {
            core().start_again(app);
        }
    }
    ui.add_space(4.0);
}

/// Where it counts, and where it stands.
fn places(ui: &mut Ui, cx: &mut Cx, area: Area, app: &str, _: &str, s: &Setting, _: &[Was]) {
    let set = &core().settings;
    let name = &s.name;
    nest("monitor-smartphone", "Devices").id("devices").show(ui, |ui| {
        let mut here = set.is_only_here(app, name);
        if flow::middle(ui, |ui| toggle::switch(ui, &mut here, "Only on this device").tip(format!("This device is called {}", set.device()))).clicked() {
            put(cx, set.only_here(app, name, here));
        }
        let others = set.elsewhere(app, name);
        if here || !others.is_empty() {
            let one = |ui: &mut Ui, d: &str, v: &Value| flow::ends(ui, |ui| ui.ent("monitor", d), |ui| ui.strong_text(&say(s, v)));
            for (d, v) in &others {
                flow::fill_row(ui, |_| (), |ui, w| { ui.scope(|ui| { ui.set_max_width(w); one(ui, d, v) }) }, |ui| if ui.ico("x", &format!("{d} gets the value of all others again")).clicked() {
                    put(cx, set.forget(app, name, d));
                });
            }
            let v = set.shared(app, name);
            flow::fill_row(ui, |_| (), |ui, w| { ui.scope(|ui| { ui.set_max_width(w); one(ui, "All others", &v) }) }, |ui| flow::gap(ui, th(ui).row()));
        }
    });
    nest("file-json-2", "In the settings file").id("key").show(ui, |ui| {
        let key = format!("{app}/{name}");
        let mut copy = false;
        if flow::fill_row(ui, |_| (), |ui, w| ui.add(Btn::new(name.as_str()).icon("file-json-2").wide(w).tip("Opens the file at this line")).clicked(), |ui| copy = ui.ico("copy", &format!("Copies \"{key}\", its key for doos and hotkeys")).clicked()) {
            cx.open("file", How::Tab, Some(area), json!({"app": app, "name": name}));
        }
        if copy {
            cx.copy(key);
        }
    });
}

/// The values it had, the newest first.
fn before(ui: &mut Ui, cx: &mut Cx, _: Area, app: &str, _: &str, s: &Setting, was: &[Was]) {
    let set = &core().settings;
    nest("history", "Earlier values").id("before").show(ui, |ui| {
        let Some((now, was)) = was.split_first() else {
            flow::middle(ui, |ui| ui.faint("It was never changed"));
            return;
        };
        let what = |w: &Was| w.value.clone().unwrap_or_else(|| s.usual.clone());
        let words = ui.available_width() > 400.0;
        let one = |ui: &mut Ui, w: &Was, on: bool| {
            let t = th(ui);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                show::entry(ui, "", &say(s, &what(w)), if on { t.strong() } else { t.font() }, if on { t.c.text_strong } else { t.c.text });
                ui.faint(&since(w));
            })
        };
        flow::ends(ui, |ui| one(ui, now, true), |ui| ui.faint("Now"));
        for w in was.iter().take(100) {
            let b = Btn::new(if words { "Take this one again" } else { "" }).icon("undo-2").tip(if words { "" } else { "Take this one again" });
            if flow::ends(ui, |ui| one(ui, w, false), |ui| ui.add(b)).1.clicked() {
                put(cx, set.set(app, &s.name, w.value.clone()));
            }
        }
    });
}

impl App for SettingsApp {
    fn manifest(&self) -> Manifest {
        Manifest {
            kind: AppKind::Core,
            areas: vec![
                AreaKind::new("main", "Settings", "settings", "All settings, with a search").panel(Panel::at(Edge::Left).with(Division::new(190.0, &["seeks", "parts"]))).panel(Panel::at(Edge::Right).with(Division::new(270.0, &["setting"]))).up(),
                AreaKind::new("file", "Settings file", "file-json-2", "What was set, as a file").up(),
                AreaKind::new("variables", "Variables", "variable", "Values that hotkeys, menus and doos share"),
            ],
            sections: vec![Section::new("seeks", "Seeks", "bookmark", "All settings, those that were changed, or those that differ from device to device"), Section::new("parts", "Apps", "folder-tree", "Apps and their groups of settings").fills(), Section::new("setting", "Setting", "settings-2", "All about the setting that was clicked: its value, on which devices it counts, and what it was before").fills()],
            commands: vec![Command::new("find", "Search settings", "search", &["F", "Ctrl+F"]).area("main"), Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).area("main"), Command::new("of-app", "Settings of the app", "settings", &[]).about("The settings of the app that is in front").quiet()],
            tips: vec!["A dot beside a name says that it isn't as it was at first.".into()],
            ..Manifest::new("settings", "Settings", "settings", 220.0, "Every setting of Umodo and its apps")
        }
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, state: &Value) {
        let app = state["app"].as_str().unwrap_or("").to_string();
        match kind {
            "file" => {
                let name = state["name"].as_str().map(str::to_string);
                self.files.insert(a, Code { app, go: name.is_some(), name, ..Default::default() });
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
                for (k, icon, text, tip) in [("", "list", "All", ""), ("changed", "circle-dot", "Changed", "Those that aren't as they were at first"), ("devices", "monitor-smartphone", "Devices", "Those that aren't the same on all devices")] {
                    if ui.add(Btn::new(text).icon(icon).left().wide(ui.available_width()).tip(tip).on(p.seek == k)).clicked() {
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
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        match r.command.as_str() {
            "undo" => match core().settings.undo() {
                Some((a, n)) => {
                    let title = core().settings.all().into_iter().find(|x| x.0 == a && x.2.name == n).map_or_else(|| theme::pretty(&n), |x| x.2.title);
                    cx.toast("undo-2", format!("\"{title}\" is as it was before"));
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
