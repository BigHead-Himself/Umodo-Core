//! Launcher: opens apps, their areas, workspaces and settings. Each app has one of its own, for its areas and what was saved of
//! them. The buttons are a menu, of any type that the app Menus has: see [`umodo_core::launcher`].

mod show;

use crate::kit;
use crate::menus::TYPES;
use egui::{Pos2, Rect, Ui, vec2};
use metalcore::widgets::flow::Names;
use metalcore::*;
use serde_json::{Map, Value, json};
use show::Slot;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use umodo_core::core;
use umodo_core::launcher::{self, Entry, To};
use umodo_core::pictures::Icons;
use umodo_formats::types::common::Color;
use umodo_formats::types::menu::{Category, Menu, MenuType};
use umodo_formats::types::metal::{Part, Tiles};
use umodo_host::*;

/// Its own loads, which only its folders and its order understand.
const LOAD: &str = "launch";

#[derive(Default)]
pub struct Launcher {
    at: BTreeMap<Area, Here>,
    icons: Icons,
}

/// One of its areas.
#[derive(Default)]
struct Here {
    /// The app that it is about. Empty: all of them.
    of: String,
    find: String,
    /// The result that Enter opens.
    n: usize,
    /// The button that the arrow keys are on, by its slot.
    on: Option<String>,
    /// Where the buttons were the last time.
    was: Vec<(String, Rect)>,
    /// The slot that the mouse was pressed on.
    pressed: Option<String>,
    /// The values of controls that somebody has put into the menu.
    values: BTreeMap<String, Value>,
    /// The entry that the menu of the right mouse button is about.
    about: Option<String>,
    /// A menu that a button has opened, and where.
    inner: Option<(Tiles<Part>, Pos2)>,
    /// The folder that is given a name, and where.
    folder: Option<(String, Pos2)>,
    made: Option<Made>,
}

/// The menu, and all that its buttons can be.
struct Made {
    at: Instant,
    mark: u64,
    menu: Arc<Menu>,
    all: Arc<Vec<Entry>>,
}

impl Here {
    /// The menu as it is chosen. What it is made of can change without anybody saying so, as when a file goes.
    fn menu(&mut self) -> (Arc<Menu>, Arc<Vec<Entry>>) {
        let c = core();
        let mark = c.settings.mark() + c.menus.mark() + c.autos.mark.load(std::sync::atomic::Ordering::Relaxed);
        if self.made.as_ref().is_none_or(|m| m.mark != mark || m.at.elapsed().as_millis() > 500) {
            // The same menu stays the same one, so that nothing has to be laid out anew.
            let menu = launcher::shown(c, &self.of).1;
            let menu = self.made.take().map(|m| m.menu).filter(|m| **m == *menu).unwrap_or(menu);
            self.made = Some(Made { at: Instant::now(), mark, menu, all: Arc::new(launcher::every(c, &self.of)) });
        }
        let m = self.made.as_ref().unwrap();
        (m.menu.clone(), m.all.clone())
    }
}

/// Says what went wrong.
fn say_if<T>(cx: &mut Cx, r: Result<T, String>) -> Option<T> {
    r.map_err(|e| cx.toast("circle-alert", e)).ok()
}

/// Opens it, and keeps it for Last used.
fn go(cx: &mut Cx, to: &To, how: How, from: Area) {
    match to {
        To::App { app, area } => cx.open_in(app, area, how, Some(from), Value::Null),
        To::Work { what, name } => cx.run("", "load-workspace", json!({"what": what, "name": name, "how": how, "area": from})),
        To::Settings(app) => cx.open_in("settings", "main", how, Some(from), json!({"app": app})),
        To::Link(l) => drop(say_if(cx, core().sys.open(l))),
    }
    note(to);
}

/// What was opened last, newest first.
fn recent() -> Vec<Value> {
    std::fs::read_to_string(core().home.local("settings").join("recent.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn note(to: &To) {
    let v = match to { To::App { app, area } => json!({"app": app, "kind": area}), To::Work { what, name } if what == "window" => json!({"work": name}), To::Work { what, name } => json!({"work": name, "of": what}), _ => return };
    let mut l = recent();
    l.retain(|x| *x != v);
    l.insert(0, v);
    l.truncate(30);
    let _ = std::fs::write(core().home.local("settings").join("recent.json"), json!(l).to_string());
}

fn list(v: Value) -> Vec<String> {
    serde_json::from_value(v).unwrap_or_default()
}

/// What the mouse carries of an entry. Outside of the Launcher, apps and areas open where they are let go.
fn load_of(e: &Entry, area: Area) -> Load {
    let (kind, item) = match &e.to {
        To::App { app, area } if area.is_empty() => ("app", app.clone()),
        To::App { app, area } => ("area", format!("{app}:{area}")),
        _ => (LOAD, e.id.clone()),
    };
    Load { kind: kind.into(), icon: e.icon.clone(), text: e.title.clone(), items: vec![item], with: json!({"launcher": area, "id": e.id}) }
}

/// Results of a search: what each one opens, its icon, its name, and what it belongs to.
type Found = (To, String, String, String);

fn found(of: &str, find: &str) -> Vec<Found> {
    let c = core();
    let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
    let hit = |s: &str| { let s = s.to_lowercase(); words.iter().all(|w| s.contains(w)) };
    let first = words.first().cloned().unwrap_or_default();
    let rank = |t: &str, base: usize| base + if t.to_lowercase().starts_with(&first) { 0 } else if t.to_lowercase().split_whitespace().any(|w| w.starts_with(&first)) { 1 } else { 2 };
    let mut l: Vec<(usize, Found)> = vec![];
    let one = |base: usize, e: Entry, belongs: &str| (rank(&e.title, base), (e.to, e.icon, e.title, belongs.to_string()));
    let order = list(launcher::chosen(c, of, "order"));
    let mut all = launcher::every(c, of);
    all.sort_by_key(|e| order.iter().position(|o| *o == e.id).unwrap_or(usize::MAX));
    if !of.is_empty() {
        // Only what belongs to the app.
        l.extend(all.into_iter().filter(|e| hit(&e.title)).map(|e| { let k = e.kind.trim_end_matches('s').to_string(); one(0, e, &k) }));
    } else {
        for e in all {
            if let To::App { app, area } = &e.to && area.is_empty() && let Some(m) = c.app(app) {
                l.extend(m.areas.iter().filter(|a| !a.hidden && m.areas.len() > 1 && hit(&format!("{} {}", m.title, a.title))).map(|a| (rank(&a.title, 3), (To::App { app: app.clone(), area: a.name.clone() }, a.icon.clone(), a.title.clone(), m.title.clone()))));
                if hit(&e.title) {
                    l.push(one(0, e, "App"));
                }
            } else if matches!(e.to, To::Link(_)) && hit(&e.title) {
                l.push(one(0, e, "App"));
            }
        }
        l.extend(launcher::all_works(c).into_iter().filter(|e| hit(&e.title)).map(|e| { let about = e.about.clone(); one(6, e, &about) }));
        l.extend(c.settings.all().into_iter().filter(|(_, t, s)| hit(&format!("{t} {}", s.title))).map(|(a, t, s)| (12, (To::Settings(format!("{a}/{}", s.name)), "settings-2".into(), s.title.clone(), format!("{t}: setting")))));
    }
    l.sort_by_key(|x| x.0);
    l.into_iter().map(|x| x.1).take(60).collect()
}

impl Launcher {
    fn main(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let h = self.at.entry(v.area).or_default();
        // Letters go there whenever nothing else takes them.
        let free = v.focus && h.folder.is_none() && ui.ctx().memory(|m| m.focused().is_none());
        let before = h.find.clone();
        let faint = if h.of.is_empty() { "Search apps and areas" } else { "Search areas and workspaces" };
        let wide = ui.available_width().min(520.0);
        ui.add_space(4.0);
        let typed = flow::middle(ui, |ui| Field::new(&mut h.find).icon("search").faint(faint).clear().wide(wide).focus(free).show(ui));
        if h.find != before {
            (h.n, h.on) = (0, None);
        }
        ui.add_space(6.0);
        if h.find.is_empty() {
            return self.buttons(ui, cx, v, typed.entered);
        }
        let l = found(&h.of, &h.find);
        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        if down {
            h.n = (h.n + 1).min(l.len().saturating_sub(1));
        }
        if up {
            h.n = h.n.saturating_sub(1);
        }
        let mut chosen = l.get(h.n).filter(|_| typed.entered).map(|x| (x.0.clone(), How::Here));
        let n = h.n;
        kit::page(ui, "found", 640.0, |ui| {
            let t = th(ui);
            if l.is_empty() {
                show::nothing(ui, "search-x", "Nothing is called that", "Files are found by the Explorer, commands with Ctrl+Shift+P.");
            }
            for (i, (to, icon, title, of)) in l.iter().enumerate() {
                let r = ui.add(Btn::new(title.as_str()).icon(icon.as_str()).left().wide(ui.available_width()).on(i == n).main());
                ui.painter().text(r.rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, of, t.small(), t.c.muted);
                if (up || down) && i == n {
                    r.scroll_to_me(None);
                }
                if r.clicked() {
                    chosen = Some((to.clone(), How::Here));
                }
                if r.middle_clicked() {
                    chosen = Some((to.clone(), How::Tab));
                }
            }
        });
        if let Some((to, how)) = chosen {
            match &to {
                // A setting of an app.
                To::Settings(a) if let Some((a, n)) = a.split_once('/') => cx.open_in("settings", "main", how, Some(v.area), json!({"app": a, "name": n})),
                to => go(cx, to, how, v.area),
            }
            if let Some(h) = self.at.get_mut(&v.area) {
                h.find.clear();
            }
        }
    }

    /// Puts what was let go over a slot into its folder, or beside the button that is there.
    fn put(&mut self, cx: &mut Cx, area: Area, l: &Load, on: &Slot) {
        let Some(h) = self.at.get(&area) else { return };
        let (c, of) = (core(), h.of.clone());
        let id = l.with["id"].as_str().unwrap_or("").to_string();
        if id.is_empty() || on.id.as_ref() == Some(&id) {
            return;
        }
        let folders = launcher::folders(c, &of);
        let mine = launcher::own(c, &of).is_some() || launcher::chosen(c, &of, "group") == "in-my-folders";
        if mine && let Some(g) = &on.group {
            let is = |c: &&Category| c.category == *g;
            let there = folders.iter().find(is).is_some_and(|f| f.entries.contains(&id));
            if !there && (folders.iter().any(|f| is(&f)) || g == launcher::OTHERS) {
                say_if(cx, launcher::put_in(c, &of, &id, Some(g)));
            }
        }
        if let Some(to) = &on.id {
            say_if(cx, launcher::put_beside(c, &of, &id, to));
        }
    }

    /// An area of an app with a button of its own among the apps, or without one again.
    fn make_button(&self, cx: &mut Cx, id: &str, on: bool) {
        let mut l = list(launcher::chosen(core(), "", "more"));
        l.retain(|x| x != id);
        if on {
            l.push(id.into());
        }
        say_if(cx, launcher::choose(core(), "", "more", if l.is_empty() { Value::Null } else { json!(l) }));
    }

    /// A folder that nothing is in yet, but maybe one button. It is given a name at `at`.
    fn new_folder(&mut self, cx: &mut Cx, area: Area, id: Option<&str>, at: Pos2) {
        let Some(h) = self.at.get_mut(&area) else { return };
        let mut l = launcher::folders(core(), &h.of);
        let name = launcher::free_name(&l, "New folder");
        let n = l.iter().position(|c| c.rest).unwrap_or(l.len());
        l.insert(n, Category { category: name.clone(), icon: Some("folder".into()), ..Default::default() });
        if say_if(cx, launcher::keep_folders(core(), &h.of, l)).is_some() {
            if let Some(id) = id {
                say_if(cx, launcher::put_in(core(), &h.of, id, Some(&name)));
            }
            h.folder = Some((name, at));
        }
    }

    /// The menu of the right mouse button over a button.
    fn menu_of(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, e: &Entry, at: Pos2) {
        let c = core();
        let Some(of) = self.at.get(&area).map(|h| h.of.clone()) else { return };
        let hows: &[(&str, &str, How)] = &[("corner-down-left", "Open here", How::Here), ("square-plus", "Open in a new tab", How::Tab), ("app-window", "Open in a new window", How::Window), ("panel-right", "Open beside", How::Beside)];
        let hows = match &e.to { To::Link(_) => &hows[..1], To::Work { what, .. } if what == "window" => &[hows[0], hows[2]][..], To::Work { .. } => &hows[..3], _ => hows };
        for (icon, text, how) in hows {
            if pop::menu_item(ui, icon, text, "").clicked() {
                go(cx, &e.to, *how, area);
            }
        }
        pop::menu_line(ui);
        let app = match &e.to { To::App { app, area } if area.is_empty() => c.app(app), _ => None };
        if let Some(m) = &app {
            let areas: Vec<&AreaKind> = m.areas.iter().filter(|a| !a.hidden).collect();
            let more = list(launcher::chosen(c, "", "more"));
            if areas.len() > 1 {
                pop::submenu(ui, "panels-top-left", "Its areas", |ui| {
                    for a in &areas {
                        if pop::menu_item(ui, &a.icon, &a.title, "").clicked() {
                            go(cx, &To::App { app: m.name.clone(), area: a.name.clone() }, How::Here, area);
                        }
                    }
                });
                pop::submenu(ui, "grid-2x2-plus", "Buttons for its areas", |ui| {
                    for a in &areas {
                        let id = format!("{}/{}", m.name, a.name);
                        let on = more.contains(&id);
                        if pop::menu_check(ui, on, &a.title, "").clicked() {
                            self.make_button(cx, &id, !on);
                        }
                    }
                });
            }
            let works: Vec<Entry> = launcher::every(c, &m.name).into_iter().filter(|e| matches!(e.to, To::Work { .. })).collect();
            if !works.is_empty() {
                pop::submenu(ui, "bookmark", "Its workspaces", |ui| {
                    for w in &works {
                        if pop::menu_item(ui, &w.icon, &w.title, "").clicked() {
                            go(cx, &w.to, How::Here, area);
                        }
                    }
                });
            }
        }
        let folders: Vec<Category> = launcher::folders(c, &of).into_iter().filter(|f| !f.rest).collect();
        pop::submenu(ui, "folder", "Put into a folder", |ui| {
            for f in &folders {
                let on = f.entries.contains(&e.id);
                if pop::menu_check(ui, on, &f.category, "").clicked() {
                    say_if(cx, launcher::put_in(c, &of, &e.id, Some(&f.category).filter(|_| !on).map(|x| x.as_str())));
                }
            }
            if !folders.is_empty() {
                pop::menu_line(ui);
            }
            if pop::menu_item(ui, "folder-plus", "New folder", "").clicked() {
                self.new_folder(cx, area, Some(&e.id), at);
            }
        });
        pop::menu_line(ui);
        if of.is_empty() && !matches!(e.to, To::Link(_)) && app.is_none() {
            if pop::menu_item(ui, "eye-off", "Take this button away", "").clicked() {
                self.make_button(cx, &e.id, false);
            }
        } else if pop::menu_item(ui, "eye-off", "Hide from here", "").clicked() {
            let mut l = list(launcher::chosen(c, &of, "hidden"));
            l.push(e.id.clone());
            say_if(cx, launcher::choose(c, &of, "hidden", json!(l)));
            cx.undo_toast("eye-off", format!("{} is still found by searching", e.title), "show", json!({"app": e.id, "of": of}));
        }
        if let Some(m) = &app {
            if pop::menu_item(ui, "settings", "Settings", "").clicked() {
                cx.open_in("settings", "main", How::Here, Some(area), json!({"app": m.name}));
            }
            if pop::menu_item(ui, "store", "Show in Moapps", "").clicked() {
                cx.open_in("moapps", "explore", How::Here, Some(area), json!({"page": m.name}));
            }
            if e.running {
                pop::menu_line(ui);
                if pop::menu_item(ui, "power", "Quit", "").clicked() {
                    cx.run("", "quit-app", json!({"app": m.name}));
                }
            }
        }
    }

    /// The name of a folder, how it looks, and where it is among the others.
    fn folder(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(h) = self.at.get_mut(&area) else { return };
        let (of, Some((name, at))) = (h.of.clone(), h.folder.clone()) else { return };
        let mut l = launcher::folders(core(), &of);
        let Some(n) = l.iter().position(|c| c.category == name) else { return h.folder = None };
        let before = l.clone();
        let (mut gone, mut to) = (false, None);
        let last = l.iter().filter(|c| !c.rest).count() - 1;
        let r = Pop::quick(("folder of the launcher", area)).at(at).wide(236.0).show(ui.ctx(), |ui| {
            let t = th(ui);
            let f = &mut l[n];
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Some(i) = kit::icon_picker(ui, "folder-icon", f.icon.as_deref().unwrap_or(""), "Its icon") {
                    f.icon = Some(i).filter(|i| !i.is_empty());
                }
                let mut s = f.category.clone();
                if name.starts_with("New folder") && !ui.is_sizing_pass() && ui.data_mut(|d| { let k = ui.scope_id().with(&name); !std::mem::replace(d.get_temp_mut_or_default::<bool>(k), true) }) {
                    kit::go_to(ui, "typed", "folder-name");
                }
                let wide = ui.available_width();
                if kit::typed(ui, "folder-name", &mut s, "Its name", 1, wide) && !s.trim().is_empty() && s != launcher::OTHERS && !before.iter().any(|c| c.category == s.trim()) {
                    f.category = s.trim().into();
                }
            });
            let mut color = f.tint.as_ref().and_then(|c| theme::parse(&c.0)).unwrap_or(t.c.accent_2);
            let had = color;
            Setv::new("palette", "Color").color(ui, &mut color, Some(t.c.accent_2));
            if color != had {
                f.tint = Some(Color(theme::write(color))).filter(|_| color != t.c.accent_2);
            }
            flow::middle(ui, |ui| {
                if ui.add_enabled(n > 0, Btn::new("").icon("arrow-left").tip("Before the one before it")).clicked() {
                    to = Some(n - 1);
                }
                if ui.add_enabled(n < last, Btn::new("").icon("arrow-right").tip("After the next one")).clicked() {
                    to = Some(n + 1);
                }
                gone = ui.btn("folder-x", "Take apart", "What is in it stays, without a folder").clicked();
            });
        });
        let name = l[n].category.clone();
        if let Some(to) = to {
            l.swap(n, to);
        }
        if gone {
            l.remove(n);
        }
        h.folder = Some((name, at)).filter(|_| !gone && r.ended.is_none());
        if l != before {
            say_if(cx, launcher::keep_folders(core(), &of, l));
        }
    }

    fn last_used(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let of = self.at.get(&v.area).map(|h| h.of.clone()).unwrap_or_default();
        let mut l: Vec<(To, String, String, String)> = vec![];
        for x in recent() {
            let t = |k: &str| x[k].as_str().unwrap_or("").to_string();
            if let Some(m) = x["app"].as_str().and_then(|a| core().app(a)) {
                let a = m.area(&t("kind")).cloned();
                if of.is_empty() || a.is_some() && m.name == of {
                    l.push((To::App { app: t("app"), area: t("kind") }, a.as_ref().map_or(m.icon.clone(), |a| a.icon.clone()), a.as_ref().map_or(m.title.clone(), |a| a.title.clone()), a.map_or(String::new(), |_| m.title.clone())));
                }
            } else if x["work"].is_string() {
                let what = x["of"].as_str().unwrap_or("window").to_string();
                if of.is_empty() || what.split('/').nth(1) == Some(&of) {
                    l.push((To::Work { what, name: t("work") }, "panels-top-left".into(), t("work"), "Workspace".into()));
                }
            }
        }
        if l.is_empty() {
            ui.vertical_centered(|ui| ui.faint("What you open from here comes back here."));
        }
        flow::strip(ui, "recent", |ui| {
            for (to, icon, title, about) in &l {
                if ui.add(Btn::new(title.as_str()).icon(icon.as_str()).tip(about.as_str())).clicked() {
                    go(cx, to, How::Here, v.area);
                }
            }
        });
    }

    /// Which menu it is, and what its groups are.
    fn view_bar(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        enum Act { Set(&'static str, &'static str), Hidden, Edit }
        let c = core();
        let Some(of) = self.at.get(&v.area).map(|h| h.of.clone()) else { return };
        let (own, file) = (launcher::own(c, &of), launcher::chosen(c, &of, "menu"));
        let kind = launcher::type_of(launcher::chosen(c, &of, "type").as_str().unwrap_or(""));
        let group = launcher::chosen(c, &of, "group");
        let hidden = list(launcher::chosen(c, &of, "hidden"));
        // What each does, its icon and name, what it is for, whether it is on, and whether others can be on instead.
        let mut l: Vec<(Act, &str, String, &str, Option<bool>)> = vec![];
        for (k, title, icon, _) in TYPES {
            let word = match k { MenuType::Standard => "standard", MenuType::Wings => "wings", MenuType::Shine => "shine", MenuType::Rings => "rings" };
            let about = match k { MenuType::Standard => "Large buttons in rows", MenuType::Wings => "Straight steps to the left and right", MenuType::Shine => "Rays all around", MenuType::Rings => "Curves in rings" };
            l.push((Act::Set("type", word), icon, title.to_string(), about, Some(own.is_none() && *k == kind)));
        }
        if let Some(n) = file.as_str().filter(|n| c.menus.get(n).is_some()) {
            l.push((Act::Set("type", "own"), "square-pen", c.menus.title(n), "The menu that you have edited", Some(own.is_some())));
        }
        let first = l.len();
        let kinds = if of.is_empty() { "Main apps, those of the core, and those to set it up" } else { "Areas, and saved workspaces" };
        for (k, text, icon, tip) in [("together", "Together", "layout-grid", "Without groups"), ("by-kind", "By kind", "shapes", kinds), ("in-my-folders", "In my folders", "folders", "Groups that you make")] {
            l.push((Act::Set("group", k), icon, text.into(), tip, Some(own.is_none() && group == k)));
        }
        let last = l.len();
        if !hidden.is_empty() {
            l.push((Act::Hidden, "eye-off", format!("{} hidden", hidden.len()), "Shows them again", None));
        }
        l.push((Act::Edit, "pencil", "Edit in Menus".into(), "A menu with these buttons, to change as you like", None));
        v.first_row(ui, |ui| {
            const GAP: f32 = 4.0;
            const BETWEEN: f32 = 10.0;
            ui.spacing_mut().item_spacing.x = GAP;
            let needs: Vec<f32> = l.iter().map(|b| Btn::new(b.2.as_str()).icon(b.1).needs(ui)).collect();
            let names = flow::names(&needs, Btn::new("").icon("x").needs(ui), GAP, ui.available_width() - 2.0 * (BETWEEN + GAP));
            flow::middle(ui, |ui| for (n, (act, icon, text, tip, on)) in l.iter().enumerate() {
                if n == first || n == last {
                    ui.add_space(BETWEEN);
                }
                let say = if names == Names::Whole { tip.to_string() } else { format!("{text}\n{tip}") };
                let mut b = Btn::new(if names == Names::Icons { "" } else { text.as_str() }).icon(*icon).tip(say);
                if let Names::Cut(m) = names { b = b.most(m) }
                if let Some(on) = on { b = b.on(*on) }
                // An edited menu has the groups that are in its file.
                let r = ui.add_enabled(own.is_none() || !(first..last).contains(&n), b);
                match act {
                    Act::Set(key, to) => if r.clicked() {
                        say_if(cx, launcher::choose(c, &of, key, json!(to)));
                    },
                    Act::Hidden => drop(pop::menu(&r, |ui| {
                        for e in launcher::every(c, &of).iter().filter(|e| hidden.contains(&e.id)) {
                            if pop::menu_item(ui, &e.icon, &e.title, "").clicked() {
                                show_again(cx, &of, &e.id);
                            }
                        }
                    })),
                    Act::Edit => if r.clicked() && let Some(n) = say_if(cx, launcher::to_file(c, &of)) {
                        cx.open_in("menus", "editor", How::Best, Some(v.area), json!({"menu": n}));
                    },
                }
            });
        });
    }
}

fn show_again(cx: &mut Cx, of: &str, id: &str) {
    let mut l = list(launcher::chosen(core(), of, "hidden"));
    l.retain(|a| a != id);
    say_if(cx, launcher::choose(core(), of, "hidden", if l.is_empty() { Value::Null } else { json!(l) }));
}

impl App for Launcher {
    fn manifest(&self) -> Manifest {
        let panels = |a: AreaKind| a.panel(Panel::at(Edge::Bottom).with(Division::new(92.0, &["last-used"])).closed()).panel(Panel::at(Edge::Top).with(Division::bar("view")).closed());
        let text = |name: &str, title: &str, about: &str| Setting::new("Buttons", name, title, about, SetBy::Text, Value::Null);
        Manifest {
            kind: AppKind::Core,
            areas: vec![panels(AreaKind::new("main", "Launcher", "rocket", "Opens apps, areas, workspaces and settings")), panels(AreaKind::new("areas", "Launcher", "rocket", "Opens the areas of an app, and the workspaces that were saved of it")).hidden()],
            sections: vec![Section::new("last-used", "Last used", "clock", "What was opened last, the newest first"), Section::new("view", "View", "layout-grid", "How the buttons are shown").bare()],
            contexts: vec![Context::new("launcher:open", "Launcher is open", "The Launcher is shown somewhere")],
            settings: vec![
                Setting::new("Buttons", "type", "Type of menu", "How the buttons lie: in rows, or around a circle.", SetBy::Choice(["standard", "wings", "shine", "rings", "own"].map(Into::into).into()), "standard"),
                Setting::new("Buttons", "group", "Groups", "All together, by what they are for, or in folders of your own.", SetBy::Choice(["together", "by-kind", "in-my-folders"].map(Into::into).into()), "together"),
                text("folders", "Folders", "The folders that you have made, and what is in each of them."),
                text("order", "Order", "The buttons in the order they were dragged to."),
                text("hidden", "Hidden", "Apps that aren't shown here. Searching still finds them."),
                text("more", "Buttons for areas", "Areas of apps that have a button of their own among the apps."),
                text("menu", "Edited menu", "The menu that is shown if the type is \"own\"."),
                text("apps", "Launchers of apps", "The same for the Launcher that each app has, as far as it is another one."),
            ],
            commands: vec![Command::new("show", "Show a hidden app", "eye", &[]).quiet()],
            tips: vec!["Three letters and Enter open any app.".into(), "Drag a button to where it should be.".into(), "The panel at the top has radial menus, and folders of your own.".into()],
            ..Manifest::new("launcher", "Launcher", "rocket", 35.0, "Opens other apps")
        }
    }

    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        let of = if kind == "areas" { state["app"].as_str().unwrap_or("").to_string() } else { String::new() };
        self.at.insert(a, Here { of, ..Default::default() });
    }

    fn close(&mut self, _: &mut Cx, a: Area) {
        self.at.remove(&a);
    }

    fn save(&self, a: Area) -> Value {
        self.at.get(&a).filter(|h| !h.of.is_empty()).map_or(Value::Null, |h| json!({"app": h.of}))
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        if r.command != "show" {
            return false;
        }
        show_again(cx, r.args.0["of"].as_str().unwrap_or(""), r.args.0["app"].as_str().unwrap_or(""));
        true
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        cx.context("launcher:open");
        match v.section() {
            "last-used" => self.last_used(ui, cx, v),
            "view" => self.view_bar(ui, cx, v),
            _ => self.main(ui, cx, v),
        }
    }
}

/// Runs what isn't a button of the Launcher, in a menu that somebody has edited.
fn run(does: &umodo_formats::types::run::Does, with: Map<String, Value>) {
    core().run(does, with);
}
