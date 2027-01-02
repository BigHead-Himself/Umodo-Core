//! What the windows themselves can do, from hotkeys, menus and the command palette.

use crate::model::*;
use crate::shell::*;
use tmec::Id;
use umodo_host::*;

/// The commands of the shell, as an app has them.
pub fn manifest() -> Manifest {
    COMMANDS.clone()
}

/// One of them.
pub fn command(name: &str) -> Option<&'static Command> {
    COMMANDS.commands.iter().find(|c| c.name == name)
}

static COMMANDS: std::sync::LazyLock<Manifest> = std::sync::LazyLock::new(all);

fn all() -> Manifest {
    let mut m = Manifest::new("umodo", "Umodo", "app-window", 163.0, "Windows, areas, tabs and panels");
    let mut add = |group: &str, all: &[(&str, &str, &str, &[&str], &str)]| {
        for (name, title, icon, keys, about) in all {
            m.commands.push(Command::new(name, title, icon, keys).group(group).about(about));
        }
    };
    add("Help", &[
        ("palette", "Command palette", "terminal", &["Ctrl+Shift+P"], "Finds everything that can be done here"),
        ("cheat-sheet", "Hotkeys of this app", "keyboard", &[], "What the keys do here. Also with Esc and Alt together"),
        ("settings", "Settings", "settings", &["Ctrl+Comma"], "The settings of this app"),
    ]);
    add("Tabs", &[
        ("new-app-tab", "New app tab", "plus", &["Ctrl+N"], "Another app in this area"),
        ("close-app-tab", "Close app tab", "x", &["Ctrl+W"], ""),
        ("reopen-app-tab", "Reopen app tab", "undo-2", &["Ctrl+Shift+T"], ""),
        ("new-inner-tab", "New inner tab", "plus", &["Rm+N"], "Another area of this app, in the same place"),
        ("close-inner-tab", "Close inner tab", "x", &["Rm+W"], ""),
        ("reopen-inner-tab", "Reopen inner tab", "undo-2", &["Rm+T"], ""),
        ("next-inner-tab", "Next inner tab", "arrow-right", &["Ctrl+PageDown"], ""),
        ("previous-inner-tab", "Previous inner tab", "arrow-left", &["Ctrl+PageUp"], ""),
        ("next-app-tab", "Next app tab", "arrow-right", &["Ctrl+Tab"], ""),
        ("previous-app-tab", "Previous app tab", "arrow-left", &["Ctrl+Shift+Tab"], ""),
        ("inner-tab-bar", "Show or hide inner tabs", "eye", &[], ""),
        ("app-tab-bar", "Show or hide app tabs", "eye", &[], ""),
    ]);
    add("Areas", &[
        ("tiling", "Tiling mode", "layout-dashboard", &[], "Shows the bullets that add and split areas. Also with a tap on Shift"),
        ("undo-tiling", "Undo change of areas", "undo-2", &["Ctrl+Alt+Z"], ""),
        ("next-inner", "Next inner area", "square-arrow-right", &["vkc0+E"], ""),
        ("previous-inner", "Previous inner area", "square-arrow-left", &["vkc0+Q"], ""),
        ("next-app", "Next app area", "square-arrow-right", &["Esc+E"], ""),
        ("previous-app", "Previous app area", "square-arrow-left", &["Esc+Q"], ""),
        ("full-screen", "Full screen", "maximize", &["F11", "Shift+Space"], "The window takes the whole screen"),
        ("minimize", "Put the window away", "minus", &[], "It waits in the taskbar"),
        ("full-area", "Full window", "maximize-2", &["Ctrl+F11", "Ctrl+Space"], "What is under the mouse takes the whole window"),
        ("fly", "Send flying", "external-link", &[], "The area gets a window of its own"),
        ("link-area", "Link the area", "spline", &[], "It shows what is chosen in the one beside it that was used last, or the other way around. Also by dragging its spiral"),
        ("unlink-area", "Take the links of the area away", "unlink", &[], "It keeps what it shows, whatever is chosen elsewhere. Also with Ctrl+click on its spiral"),
    ]);
    add("Panels", &[
        ("inner-panels", "Hide or show all panels", "panels-top-left", &["vkc0+Tab"], ""),
        ("app-panels", "Hide or show the app's panels", "panels-top-left", &["Esc+Tab"], ""),
        ("inner-left", "Left panel", "panel-left", &["vkc0+A"], ""),
        ("inner-right", "Right panel", "panel-right", &["vkc0+D"], ""),
        ("inner-top", "Top panel", "panel-top", &["vkc0+W"], ""),
        ("inner-bottom", "Bottom panel", "panel-bottom", &["vkc0+S"], ""),
        ("app-left", "Left panel of the app", "panel-left", &["Esc+A"], ""),
        ("app-right", "Right panel of the app", "panel-right", &["Esc+D"], ""),
        ("app-top", "Top panel of the app", "panel-top", &["Esc+W"], ""),
        ("app-bottom", "Bottom panel of the app", "panel-bottom", &["Esc+S"], ""),
    ]);
    add("Windows and workspaces", &[
        ("new-window", "New window", "app-window", &["Ctrl+Shift+N"], ""),
        ("new-workspace", "New workspace", "plus", &[], ""),
        ("close-workspace", "Close workspace", "x", &[], ""),
        ("next-workspace", "Next workspace", "arrow-right", &["Ctrl+Alt+Right"], ""),
        ("previous-workspace", "Previous workspace", "arrow-left", &["Ctrl+Alt+Left"], ""),
        ("save-workspace", "Save this workspace", "save", &[], ""),
    ]);
    add("Size", &[
        ("larger", "Larger", "zoom-in", &["Ctrl+Plus"], "Everything in Umodo gets larger"),
        ("smaller", "Smaller", "zoom-out", &["Ctrl+-"], ""),
        ("usual-size", "Usual size", "scan", &["Ctrl+0"], ""),
    ]);
    for n in 1..=4 {
        m.commands.push(Command::new(&format!("inner-saved-{n}"), &format!("Saved workspace {n} of this area"), "bookmark", &[&format!("vkc0+F{n}")]).group("Windows and workspaces").quiet());
        m.commands.push(Command::new(&format!("app-saved-{n}"), &format!("Saved workspace {n} of this app"), "bookmark", &[&format!("Esc+F{n}")]).group("Windows and workspaces").quiet());
    }
    m
}

impl Shell {
    /// The window, the app area and the inner area that a command is about.
    fn here(&self, area: Option<Area>) -> Option<(Win, Id, Id)> {
        if let Some((w, _, s, _)) = area.and_then(|a| self.find(a)) {
            return Some((w, self.window(w)?.works.iter().find_map(|k| k.group_of(s).filter(|_| k.inner.contains_key(&s)))?, s));
        }
        let w = self.window(self.front).or(self.windows.first())?;
        let k = w.now();
        let s = k.focus.filter(|s| k.inner.contains_key(s)).or(k.inner.keys().next().copied())?;
        Some((w.id, k.group_of(s)?, s))
    }

    /// Those of the shell's own commands that make sense without a window, while only the icon beside the clock is there.
    fn does_alone(&mut self, command: &str, args: &Args) -> bool {
        match command {
            "open-workspace" | "load-workspace" => self.load_as_said(None, args),
            "quit" => self.asks.push(Ask::End),
            "new-window" => drop(self.open_window(LAUNCHER)),
            "palette" => {
                let win = self.open_window(LAUNCHER);
                self.open_palette(win);
            }
            _ => return false,
        }
        true
    }

    fn load_as_said(&mut self, at: Option<(Win, Id, Id)>, args: &Args) {
        let (what, name) = (args.text("what").to_string(), args.text("name").to_string());
        let how = args.0.get("how").and_then(|h| serde_json::from_value(h.clone()).ok()).unwrap_or(How::Here);
        self.load(at, if what.is_empty() { "window" } else { &what }, &name, how);
    }

    /// Does one of the shell's own commands. False: it isn't one.
    pub fn does(&mut self, command: &str, args: &Args, area: Option<Area>) -> bool {
        if command == "stop-app" {
            self.stop(args.text("app"));
            return true;
        }
        let Some((win, group, slot)) = self.here(area) else { return self.does_alone(command, args) };
        let round = |n: usize, len: usize, by: i32| ((n as i32 + by).rem_euclid(len.max(1) as i32)) as usize;
        match command {
            "palette" => self.open_palette(win),
            // From the page or canvas that shows it: into what is in one of its boxes.
            "dive-into" => {
                let (Some(a), Some(key)) = (args.0.get("area").and_then(serde_json::Value::as_u64), args.0.get("key").and_then(serde_json::Value::as_str)) else { return true };
                self.dive_into(a, key);
            }
            "cheat-sheet" => self.cheat_sheet(win, group, slot),
            "settings" => {
                let app = self.work(win).map(|k| k.apps[&group].now().app.clone()).unwrap_or_default();
                self.open("settings", "", How::PopUp, None, serde_json::json!({ "app": app }));
            }
            "link-area" | "unlink-area" => {
                let given = |k: &str| args.0.get(k).and_then(serde_json::Value::as_u64);
                let Some(area) = given("area").or_else(|| Some(self.work(win)?.inner.get(&slot)?.now().area)) else { return true };
                if command == "link-area" { self.connect(area, given("to")) } else { self.disconnect(area) }
            }
            "new-app-tab" => self.new_app_tab(win, group),
            "close-app-tab" => {
                let n = self.work(win).map_or(0, |k| k.apps[&group].active);
                self.close_app(win, group, n);
            }
            "reopen-app-tab" => self.reopen_app(),
            "new-inner-tab" => self.new_inner_tab(win, slot),
            "close-inner-tab" => {
                let n = self.work(win).map_or(0, |k| k.inner[&slot].active);
                self.close_inner(win, slot, n);
            }
            "reopen-inner-tab" => self.reopen_inner(),
            "next-inner-tab" | "previous-inner-tab" => {
                let by = if command.starts_with("next") { 1 } else { -1 };
                if let Some(i) = self.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                    i.active = round(i.active, i.tabs.len(), by);
                }
                self.changed();
            }
            "next-app-tab" | "previous-app-tab" => {
                let by = if command.starts_with("next") { 1 } else { -1 };
                if let Some(k) = self.work(win) {
                    let a = &k.apps[&group];
                    let to = round(a.active, a.tabs.len(), by);
                    k.switch(group, to);
                }
                self.changed();
            }
            "inner-tab-bar" => {
                if let Some(i) = self.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                    i.bar.shown = Some(!i.bar.shows(i.tabs.len()));
                }
                self.changed();
            }
            "app-tab-bar" => {
                if let Some(a) = self.work(win).and_then(|k| k.apps.get_mut(&group)) {
                    a.bar.shown = Some(!a.bar.shows(a.tabs.len()));
                }
                self.changed();
            }
            "tiling" => {
                if let Some(k) = self.work(win) {
                    k.hand.bullets = !k.hand.bullets;
                }
            }
            "undo-tiling" => self.untile(win),
            "next-inner" | "previous-inner" | "next-app" | "previous-app" => {
                let by = if command.starts_with("next") { 1 } else { -1 };
                let apps = command.ends_with("app");
                // In the order in which they lie: from the top left, by rows.
                let mut all: Vec<(Id, Id, egui::Rect)> = self.live.get(&win).map(|l| l.geo.inner.iter().map(|i| (i.slot, i.group, i.rect)).collect()).unwrap_or_default();
                all.sort_by(|a, b| (a.2.min.y, a.2.min.x).partial_cmp(&(b.2.min.y, b.2.min.x)).unwrap());
                let to = if apps {
                    let mut groups: Vec<Id> = vec![];
                    all.iter().for_each(|a| if !groups.contains(&a.1) { groups.push(a.1) });
                    let n = groups.iter().position(|g| *g == group).unwrap_or(0);
                    groups.get(round(n, groups.len(), by)).and_then(|g| self.window(win)?.now().apps[g].now().last)
                } else {
                    let n = all.iter().position(|a| a.0 == slot).unwrap_or(0);
                    all.get(round(n, all.len(), by)).map(|a| a.0)
                };
                if let Some(s) = to {
                    self.used(win, s);
                }
            }
            "full-screen" => {
                let full = self.window(win).is_some_and(|w| w.now().full.is_some());
                match full {
                    true => self.work(win).unwrap().full = None,
                    false => self.asks.push(Ask::Full(win)),
                }
            }
            "minimize" => self.asks.push(Ask::Minimize(win)),
            "full-area" => {
                if let Some(k) = self.work(win) {
                    if k.full.take().is_some() {
                        return true;
                    }
                }
                let at = self.live.get(&win).and_then(|l| l.at);
                let full = self.live.get(&win).and_then(|l| at.map(|p| crate::view::under(&l.geo, p))).flatten().unwrap_or(Full::Inner(slot));
                self.work(win).unwrap().full = Some(full);
            }
            "fly" => self.fly(win, slot),
            "inner-panels" | "app-panels" => {
                if let Some(w) = self.window_mut(win) {
                    if command == "inner-panels" {
                        w.bare = !w.bare;
                    } else {
                        let k = w.now_mut();
                        let p = &mut k.apps.get_mut(&group).unwrap().now_mut().panels;
                        let open = p.0.iter().any(|s| s.is_open());
                        p.0.iter_mut().for_each(|s| s.turn(!open));
                    }
                }
                self.changed();
            }
            "inner-left" | "inner-right" | "inner-top" | "inner-bottom" | "app-left" | "app-right" | "app-top" | "app-bottom" => {
                let (level, side) = command.split_once('-').unwrap();
                let e = match side { "left" => Edge::Left, "right" => Edge::Right, "top" => Edge::Top, _ => Edge::Bottom };
                if let Some(p) = self.panels(win, group, (level == "inner").then_some(slot)) {
                    let s = p.side_mut(e);
                    s.turn(!s.is_open());
                }
                self.changed();
            }
            "new-window" => {
                self.open_window(LAUNCHER);
            }
            "new-workspace" => self.new_work(win),
            "close-workspace" => self.close_work(win, None),
            "next-workspace" | "previous-workspace" => {
                let by = if command.starts_with("next") { 1 } else { -1 };
                if let Some(w) = self.window_mut(win) {
                    w.active = round(w.active, w.works.len(), by);
                }
                self.changed();
            }
            "save-workspace" => {
                let level = match args.text("what") { "app" => Level::App(group), "inner" => Level::Inner(slot), _ => Level::Window };
                let name = args.text("name").trim().to_string();
                let name = if name.is_empty() {
                    let all = self.desk.saved(&self.what(win, level));
                    (1..).map(|n| format!("Workspace {n}")).find(|n| !all.contains(n)).unwrap()
                } else { name };
                self.save(win, level, &name, args.0.get("bare").and_then(|b| b.as_bool()) == Some(true));
            }
            "open-workspace" | "load-workspace" => {
                // From the Launcher, what it says in `area` is where that is.
                let at = args.0.get("area").and_then(serde_json::Value::as_u64).and_then(|a| self.here(Some(a))).unwrap_or((win, group, slot));
                self.load_as_said(Some(at), args);
            }
            "larger" | "smaller" | "usual-size" => {
                let z = match command { "larger" => (self.zoom * 1.1).min(3.0), "smaller" => (self.zoom / 1.1).max(0.5), _ => 1.0 };
                self.zoom = (z * 100.0).round() / 100.0;
                self.changed();
            }
            "launcher" => {
                self.open(LAUNCHER, "", How::PopUp, None, serde_json::Value::Null);
            }
            "tell-hotkeys" => self.new_hotkeys(),
            "quit" => self.asks.push(Ask::End),
            "quit-app" => self.quit_app(args.text("app")),
            _ => {
                if let Some((level, n)) = command.split_once("-saved-") {
                    let what = self.what(win, if level == "app" { Level::App(group) } else { Level::Inner(slot) });
                    let all = self.desk.saved(&what);
                    if let Some(name) = n.parse::<usize>().ok().and_then(|n| all.get(n - 1)).cloned() {
                        self.load(Some((win, group, slot)), &what, &name, How::Here);
                    }
                    return true;
                }
                return false;
            }
        }
        true
    }

    /// The area gets a window of its own, as large as it was.
    pub fn fly(&mut self, win: Win, slot: Id) {
        let size = self.live.get(&win).and_then(|l| l.geo.slot(slot)).map(|g| g.rect.size());
        let Some(k) = self.work(win) else { return };
        let Some(i) = k.inner.get(&slot) else { return };
        let (n, tab) = (i.active, i.now().clone());
        let app = tab.of().to_string();
        self.close_inner(win, slot, n);
        self.forget_closed();
        let mut w = self.make(|m| m.work(&app, "", serde_json::Value::Null));
        w.inner.values_mut().next().unwrap().tabs = vec![tab];
        let new = self.add_window(w, true);
        if let Some(s) = size {
            self.sizes.insert(new, s);
        }
    }

    /// What the workspaces of a level are called where they are saved.
    pub(crate) fn what(&self, win: Win, level: Level) -> String {
        let Some(k) = self.window(win).map(|w| w.now()) else { return String::new() };
        match level {
            Level::Window => "window".into(),
            Level::App(g) => format!("app/{}", k.apps.get(&g).map_or("", |a| &a.now().app)),
            Level::Inner(s) => k.inner.get(&s).map(|i| i.now()).map_or("inner//".into(), |t| format!("inner/{}/{}", t.of(), if t.is_list() { "" } else { &t.kind })),
        }
    }

    /// Saves a workspace, or only an area of it. `bare`: without what is open in the areas.
    pub fn save(&mut self, win: Win, level: Level, name: &str, bare: bool) {
        let what = self.what(win, level);
        let known = |n: &str| self.apps.manifest(n);
        let Some(k) = self.window(win).map(|w| w.now()) else { return };
        let mut w = umodo_formats::types::work::Work::default();
        w.head.title = Some(name.into());
        match level {
            Level::Window => w.apps = Some(write(k, &known)),
            Level::App(g) => w.apps = Some(umodo_formats::types::work::Areas::One(write_app_area(k, g, &known))),
            Level::Inner(s) => w.areas = Some(umodo_formats::types::work::Areas::One(write_area(k, s, &known))),
        }
        if bare {
            w = without_state(&w);
        }
        match self.desk.save(&what, name, &w) {
            Ok(()) => self.toast("bookmark", format!("Saved as \"{name}\""), None),
            Err(e) => self.toast("circle-alert", e, None),
        }
    }

    /// Opens a workspace that was saved: in place of what is there, in a tab beside it, or in a window of its own.
    pub fn load(&mut self, at: Option<(Win, Id, Id)>, what: &str, name: &str, how: How) {
        let Some(w) = self.desk.load(what, name) else { return self.toast("circle-alert", format!("\"{name}\" can't be read"), None) };
        let at = at.filter(|_| !matches!(how, How::Window | How::PopUp));
        if what == "window" {
            return self.open_work(&w, at.map(|a| a.0));
        }
        // "inner/explorer/contents" says of which app it is.
        let app = what.split('/').nth(1).unwrap_or("").to_string();
        if let (Some(a), true) = (&w.apps, what.starts_with("app/")) {
            let mut new = self.make(|m| m.read(a));
            Self::own_words(&self.words(), new.tabs_mut());
            let g = *new.apps.keys().next().unwrap();
            if let Some((win, group, _)) = at {
                // It takes the place of the app tab that is shown.
                if let (Some(t), Some(k)) = (new.take_app(g, 0), self.work(win)) {
                    let n = k.apps[&group].active;
                    k.note();
                    k.put_app(group, t);
                    if how != How::Tab {
                        k.take_app(group, n);
                    }
                }
            } else {
                self.add_window(new, false);
            }
        } else if let Some(umodo_formats::types::work::Areas::One(a)) = &w.areas {
            let mut new = self.make(|m| m.read_inner(a, &app));
            Self::own_words(&self.words(), new.tabs.iter_mut());
            let here = at.and_then(|(win, group, _)| Some(self.work(win)?.apps[&group].now().app.clone())).unwrap_or_default();
            match at {
                None => {
                    let mut w = self.make(|m| m.work(&app, "", serde_json::Value::Null));
                    *w.inner.values_mut().next().unwrap() = new;
                    self.add_window(w, false);
                }
                Some((win, group, _)) if here == LAUNCHER || !self.accepts(&here, &app) => {
                    // It brings its app along, in place of what was there.
                    let t = self.make(|m| m.app(&app));
                    if let Some(k) = self.work(win) {
                        let was = k.apps[&group].active;
                        k.note();
                        k.add_app(group, t, new);
                        if how != How::Tab || here == LAUNCHER {
                            k.take_app(group, was);
                        }
                        let last = k.apps[&group].tabs.len() - 1;
                        k.switch(group, last);
                    }
                }
                Some((win, _, slot)) => {
                    if let Some(i) = self.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                        if how == How::Tab && !i.now().is_list() {
                            i.tabs.extend(new.tabs);
                            i.active = i.tabs.len() - 1;
                        } else {
                            let bar = i.bar.clone();
                            *i = Inner { bar, ..new };
                        }
                    }
                }
            }
        }
        self.changed();
    }
}

/// A workspace that only has its areas.
fn without_state(w: &umodo_formats::types::work::Work) -> umodo_formats::types::work::Work {
    fn go(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                m.shift_remove("state");
                m.shift_remove("opens");
                m.values_mut().for_each(go);
            }
            serde_json::Value::Array(l) => l.iter_mut().for_each(go),
            _ => (),
        }
    }
    let mut v = serde_json::to_value(w).unwrap_or_default();
    go(&mut v);
    serde_json::from_value(v).unwrap_or_else(|_| w.clone())
}

/// What a workspace is saved of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Window,
    App(Id),
    Inner(Id),
}
