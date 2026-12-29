//! Launcher: opens other apps, their areas, workspaces and settings.

use crate::kit::tile;
use egui::{Ui, vec2};
use metalcore::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use umodo_core::core;
use umodo_sdk::*;

#[derive(Default)]
pub struct Launcher {
    find: BTreeMap<Area, String>,
    fresh: BTreeMap<Area, bool>,
    n: usize,
}

#[derive(Clone)]
enum To {
    App(String, String),
    Work(String),
    Set(String, String),
    File(String),
}

impl Launcher {
    /// In the order that somebody has dragged them to.
    fn apps(&self) -> Vec<std::sync::Arc<Manifest>> {
        let mut l: Vec<std::sync::Arc<Manifest>> = core().apps.read().unwrap().iter().filter(|m| m.name != "launcher").cloned().collect();
        let order: Vec<String> = serde_json::from_value(core().settings.get("launcher", "order")).unwrap_or_default();
        l.sort_by_key(|m| order.iter().position(|o| *o == m.name).unwrap_or(999));
        l
    }

    fn go(&self, cx: &mut Cx, to: &To, how: How, from: Area) {
        match to {
            To::App(a, k) => cx.open_in(a, k, how, Some(from), Value::Null),
            To::Work(n) => cx.run("", "load-workspace", json!({"what": "window", "name": n})),
            To::Set(a, n) => cx.open_in("settings", "main", how, Some(from), json!({"app": a, "name": n})),
            To::File(p) => cx.open_file(p, how, Some(from)),
        }
        note(to);
    }

    fn found(&self, find: &str) -> Vec<(To, String, String, String)> {
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
        let hit = |s: &str| { let s = s.to_lowercase(); words.iter().all(|w| s.contains(w)) };
        let first = words.first().cloned().unwrap_or_default();
        let mut l: Vec<(usize, (To, String, String, String))> = vec![];
        for m in self.apps() {
            let rank = |t: &str, base: usize| base + if t.to_lowercase().starts_with(&first) { 0 } else if t.to_lowercase().split_whitespace().any(|w| w.starts_with(&first)) { 1 } else { 2 };
            if hit(&m.title) {
                l.push((rank(&m.title, 0), (To::App(m.name.clone(), String::new()), m.icon.clone(), m.title.clone(), "App".into())));
            }
            for a in m.areas.iter().filter(|a| !a.hidden && hit(&format!("{} {}", m.title, a.title)) && m.areas.len() > 1) {
                l.push((rank(&a.title, 3), (To::App(m.name.clone(), a.name.clone()), a.icon.clone(), a.title.clone(), m.title.clone())));
            }
        }
        for p in umodo_core::home::files(&core().home.assets("workspaces").join("global"), &["uwork"], &[]) {
            let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            if hit(&n) {
                l.push((6, (To::Work(n.clone()), "panels-top-left".into(), n, "Workspace".into())));
            }
        }
        for (a, t, s) in core().settings.all() {
            if hit(&format!("{t} {}", s.title)) {
                l.push((8, (To::Set(a, s.name.clone()), "settings-2".into(), s.title.clone(), format!("{t}: setting"))));
            }
        }
        l.sort_by_key(|x| x.0);
        l.into_iter().map(|x| x.1).take(60).collect()
    }

    fn main(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let t = th(ui);
        let running = core().open_apps();
        let find = self.find.entry(v.area).or_default();
        let fresh = self.fresh.insert(v.area, false).unwrap_or(true) && v.focus;
        let before = find.clone();
        let typed = Field::new(find).icon("search").faint("Search apps and areas").clear().wide(ui.available_width().min(520.0)).focus(fresh).show(ui);
        if !v.focus {
            self.fresh.insert(v.area, true);
        }
        let find = self.find[&v.area].clone();
        if find != before {
            self.n = 0;
        }
        ui.add_space(4.0);
        if !find.is_empty() {
            let l = self.found(&find);
            let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
            if down {
                self.n = (self.n + 1).min(l.len().saturating_sub(1));
            }
            if up {
                self.n = self.n.saturating_sub(1);
            }
            if typed.entered && let Some(x) = l.get(self.n) {
                self.go(cx, &x.0, How::Here, v.area);
                self.find.insert(v.area, String::new());
                return;
            }
            flow::scroll_y(ui, "found", |ui| {
                if l.is_empty() {
                    show::nothing(ui, "search-x", "Nothing is called that", "Files are found by the Explorer, commands with Ctrl+Shift+P.");
                }
                for (i, (to, icon, title, of)) in l.iter().enumerate() {
                    let r = ui.add(Btn::new(title.as_str()).icon(icon.as_str()).left().wide(ui.available_width()).on(i == self.n).main());
                    ui.painter().text(r.rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, of, t.small(), t.c.muted);
                    if r.clicked() {
                        self.go(cx, to, How::Here, v.area);
                    }
                    if r.middle_clicked() {
                        self.go(cx, to, How::Tab, v.area);
                    }
                }
            });
            return;
        }
        let kinds = core().settings.text("launcher", "group") == "by-kind";
        let gone = hidden();
        let apps: Vec<std::sync::Arc<Manifest>> = self.apps().into_iter().filter(|m| !gone.contains(&m.name)).collect();
        let apps: Vec<&Manifest> = apps.iter().map(|m| &**m).collect();
        flow::scroll_y(ui, "apps", |ui| {
            let groups: Vec<(&str, Vec<&Manifest>)> = if kinds {
                let set = ["settings", "bridges", "plugins", "moapps", "themes"];
                vec![("Main apps", apps.iter().copied().filter(|m| m.kind == AppKind::Main).collect()), ("Core", apps.iter().copied().filter(|m| m.kind == AppKind::Core && !set.contains(&m.name.as_str())).collect()), ("Set up", apps.iter().copied().filter(|m| set.contains(&m.name.as_str())).collect()), ("Yours", apps.iter().copied().filter(|m| m.kind == AppKind::User).collect())]
            } else { vec![("", apps.clone())] };
            for (title, l) in groups.into_iter().filter(|g| !g.1.is_empty()) {
                if !title.is_empty() {
                    ui.head("", title);
                }
                let size = vec2(92.0, 82.0);
                let mut moved = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
                    for m in &l {
                        let r = tile(ui, &m.icon, &m.title, &m.about, m.hue, running.contains(&m.name), size);
                        cx.drag(&r, || Load { kind: "app".into(), icon: m.icon.clone(), text: m.title.clone(), items: vec![m.name.clone()], ..Default::default() });
                        if let Some(d) = cx.dropped(&r, &["app"]) {
                            moved = d.items.first().cloned().map(|a| (a, m.name.clone()));
                        }
                        if r.clicked() {
                            self.go(cx, &To::App(m.name.clone(), String::new()), How::Here, v.area);
                        }
                        if r.middle_clicked() {
                            self.go(cx, &To::App(m.name.clone(), String::new()), How::Tab, v.area);
                        }
                        pop::context_menu(&r, |ui| {
                            for (icon, text, how) in [("square-plus", "Open in a new tab", How::Tab), ("app-window", "Open in a new window", How::Window), ("panel-right", "Open beside", How::Beside)] {
                                if pop::menu_item(ui, icon, text, "").clicked() {
                                    self.go(cx, &To::App(m.name.clone(), String::new()), how, v.area);
                                }
                            }
                            pop::menu_line(ui);
                            for a in m.areas.iter().filter(|a| !a.hidden) {
                                if pop::menu_item(ui, &a.icon, &a.title, "").clicked() {
                                    self.go(cx, &To::App(m.name.clone(), a.name.clone()), How::Here, v.area);
                                }
                            }
                            let works = umodo_core::home::files(&core().home.assets("workspaces").join(&m.name), &["uwork"], &[]);
                            if !works.is_empty() {
                                pop::menu_line(ui);
                            }
                            for p in works {
                                let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                                if pop::menu_item(ui, "panels-top-left", &n, "").clicked() {
                                    cx.run("", "load-workspace", json!({"what": m.name, "name": n}));
                                }
                            }
                            pop::menu_line(ui);
                            if pop::menu_item(ui, "eye-off", "Hide from here", "").clicked() {
                                let mut l = hidden();
                                l.push(m.name.clone());
                                let _ = core().settings.set("launcher", "hidden", Some(json!(l)));
                                cx.undo_toast("eye-off", format!("{} is still found by searching", m.title), "show", json!({"app": m.name}));
                            }
                            if pop::menu_item(ui, "store", "Show in Moapps", "").clicked() {
                                cx.open_in("moapps", "explore", How::Here, Some(v.area), json!({"page": m.name}));
                            }
                            if pop::menu_item(ui, "settings", "Settings", "").clicked() {
                                cx.open_in("settings", "main", How::Here, Some(v.area), json!({"app": m.name}));
                            }
                            if running.contains(&m.name) && pop::menu_item(ui, "power", "Quit", "").clicked() {
                                cx.run("", "quit-app", json!({"app": m.name}));
                            }
                        });
                    }
                });
                if let Some((a, to)) = moved {
                    let mut names: Vec<String> = apps.iter().map(|m| m.name.clone()).filter(|n| *n != a).collect();
                    let at = names.iter().position(|n| *n == to).unwrap_or(names.len());
                    names.insert(at, a);
                    let _ = core().settings.set("launcher", "order", Some(json!(names)));
                }
                ui.add_space(6.0);
            }
            let others = others();
            if !others.is_empty() {
                ui.head("smartphone", "Other Umobi apps");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 6.0);
                    for (title, icon, about, link, hue) in others {
                        if tile(ui, &icon, title.trim_start_matches("Umobi "), &about, hue, false, vec2(92.0, 82.0)).clicked()
                            && let Err(e) = core().sys.open(&link)
                        {
                            cx.toast("circle-alert", e);
                        }
                    }
                });
            }
        });
    }
}

/// On a phone, the apps beside this one that have the same main folder: title, icon, what it is, the link that opens it, and its hue.
fn others() -> Vec<(String, String, String, String, f32)> {
    use umodo_formats::doc::File;
    use umodo_formats::types::own::Package;
    let h = &core().home;
    if h.who.is_empty() {
        return vec![];
    }
    let hue = |app: &str| core().of(app, |m| m.hue).unwrap_or(215.0);
    let all = umodo_core::home::files(&h.root.join("apps"), &["json"], &[]).into_iter().filter_map(|p| Some(File::<Package>::load(&p).ok()?.data));
    all.filter(|p| p.package != h.who).filter_map(|p| Some((p.head.title.clone().unwrap_or(p.package.clone()), p.head.icon.clone().unwrap_or("smartphone".into()), p.head.about.clone().unwrap_or_default(), p.runs.get("phone")?.first()?.clone(), hue(&p.package)))).collect()
}

/// Apps that somebody doesn't want to see here.
fn hidden() -> Vec<String> {
    serde_json::from_value(core().settings.get("launcher", "hidden")).unwrap_or_default()
}

/// What was opened last, newest first.
fn recent() -> Vec<Value> {
    std::fs::read_to_string(core().home.local("settings").join("recent.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn note(to: &To) {
    let v = match to { To::App(a, k) => json!({"app": a, "kind": k}), To::Work(n) => json!({"work": n}), To::File(p) => json!({"path": p}), To::Set(..) => return };
    let mut l = recent();
    l.retain(|x| *x != v);
    l.insert(0, v);
    l.truncate(30);
    let _ = std::fs::write(core().home.local("settings").join("recent.json"), json!(l).to_string());
}

impl App for Launcher {
    fn manifest(&self) -> Manifest {
        Manifest {
            kind: AppKind::Core,
            areas: vec![AreaKind::new("main", "Launcher", "rocket", "Opens apps, areas, workspaces and settings").panel(Panel::at(Edge::Bottom).with(Division::new(92.0, &["last-used"])).closed()).panel(Panel::at(Edge::Top).with(Division::bar("view")).closed())],
            sections: vec![Section::new("last-used", "Last used", "clock", "What was opened last, the newest first"), Section::new("view", "View", "layout-grid", "How the apps are shown").bare()],
            contexts: vec![Context::new("launcher:open", "Launcher is open", "The Launcher is shown somewhere")],
            settings: vec![Setting::new("Buttons", "group", "Groups", "All apps together, or by what they are for.", SetBy::Choice(vec!["together".into(), "by-kind".into()]), "together"), Setting::new("Buttons", "order", "Order", "The apps in the order they were dragged to.", SetBy::Text, Value::Null), Setting::new("Buttons", "hidden", "Hidden", "Apps that aren't shown here. Searching still finds them.", SetBy::Text, Value::Null)],
            commands: vec![Command::new("show", "Show a hidden app", "eye", &[]).quiet()],
            tips: vec!["Three letters and Enter open any app.".into(), "Drag an app to where it should be.".into()],
            ..Manifest::new("launcher", "Launcher", "rocket", 35.0, "Opens other apps")
        }
    }

    fn open(&mut self, _: &mut Cx, a: Area, _: &str, _: &Value) {
        self.fresh.insert(a, true);
    }
    fn close(&mut self, _: &mut Cx, a: Area) {
        self.fresh.remove(&a);
        self.find.remove(&a);
    }

    fn run(&mut self, _: &mut Cx, r: &Run) -> bool {
        if r.command != "show" {
            return false;
        }
        let mut l = hidden();
        l.retain(|a| Some(a.as_str()) != r.args.0["app"].as_str());
        let _ = core().settings.set("launcher", "hidden", Some(json!(l)));
        true
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        cx.context("launcher:open");
        match v.section() {
            "last-used" => {
                let l = recent();
                if l.is_empty() {
                    ui.faint("What you open from here comes back here.");
                }
                flow::scroll_x(ui, "recent", |ui| {
                    ui.horizontal(|ui| {
                        for x in &l {
                            let t = |k: &str| x[k].as_str().unwrap_or("").to_string();
                            let (to, icon, title, about) = if x["app"].is_string() {
                                let Some(m) = core().app(&t("app")) else { continue };
                                let a = m.area(&t("kind")).cloned();
                                (To::App(t("app"), t("kind")), a.as_ref().map_or(m.icon.clone(), |a| a.icon.clone()), a.as_ref().map_or(m.title.clone(), |a| a.title.clone()), a.map_or(String::new(), |_| m.title.clone()))
                            } else if x["work"].is_string() { (To::Work(t("work")), "panels-top-left".into(), t("work"), "Workspace".into()) } else { (To::File(t("path")), "file".into(), t("path").rsplit(['/', '\\']).next().unwrap_or("").to_string(), String::new()) };
                            if ui.add(Btn::new(title).icon(icon).tip(about)).clicked() {
                                self.go(cx, &to, How::Here, v.area);
                            }
                        }
                    });
                });
            }
            "view" => {
                let by = core().settings.text("launcher", "group") == "by-kind";
                v.first_row(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (k, text, icon) in [("together", "Together", "layout-grid"), ("by-kind", "By kind", "folders")] {
                        if ui.hbtn((k == "by-kind") == by, icon, text, "").clicked() {
                            let _ = core().settings.set("launcher", "group", Some(json!(k)));
                        }
                    }
                    if ui.btn("pencil", "Edit in Menus", "A menu with these apps, to change as you like").clicked() {
                        cx.open_in("menus", "editor", How::Best, Some(v.area), json!({"menu": "Umodo"}));
                    }
                });
            }
            _ => self.main(ui, cx, v),
        }
    }
}
