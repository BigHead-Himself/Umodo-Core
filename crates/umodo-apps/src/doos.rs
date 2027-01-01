//! Doos: every script and program that hotkeys, menus and triggers can run, with a place to try and to write them.

use crate::code::{self, Mark};
use crate::kit::{self, control, go_to, set_by, typed, used_by, who};
use egui::{Rect, Sense, Ui, vec2};
use metalcore::widgets::draw::{line, put};
use metalcore::*;
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use umodo_core::core;
use umodo_core::doos::{Doo, Ran, sidecar};
use umodo_explore::{Action, Did, Explorer, Explores, Fold, InfoKind, Item, Kind, Listed, Saved, Shared, Shown, Tree};
use umodo_formats::types::doo::GoodFor;
use umodo_formats::types::info::ViewKind;
use umodo_formats::types::run::{Input, Output, ValueSpec};
use umodo_formats::value::Kind as Of;
use umodo_host::*;

const GOOD: &[(GoodFor, &str, &str, &str, f32)] = &[
    (GoodFor::Node, "node", "Node", "waypoints", 200.0),
    (GoodFor::Menu, "menu", "Menu", "square-menu", 285.0),
    (GoodFor::Effect, "effect", "Effect", "sparkles", 320.0),
    (GoodFor::Hotkey, "hotkey", "Hotkey", "keyboard", 40.0),
];

/// Languages for new doos: ending, title, icon, and what is in the file at first.
const NEW: &[(&str, &str, &str, &str)] = &[
    ("py", "Python", "file-code-2", "import json\nimport sys\n\ngiven = json.load(sys.stdin)\ntext = given.get(\"text\", \"\")\n\nprint(json.dumps({\"text\": text.upper()}))\n"),
    ("ps1", "PowerShell", "square-terminal", "$given = [Console]::In.ReadToEnd() | ConvertFrom-Json\n$text = \"$($given.text)\"\n\n@{ text = $text.ToUpper() } | ConvertTo-Json -Compress\n"),
    ("js", "JavaScript", "file-json-2", "const given = JSON.parse(require(\"fs\").readFileSync(0, \"utf8\") || \"{}\");\nconst text = given.text ?? \"\";\n\nconsole.log(JSON.stringify({ text: text.toUpperCase() }));\n"),
    ("ahk", "AutoHotkey", "keyboard", "#Requires AutoHotkey v2.0\n#SingleInstance Off\ntext := EnvGet(\"UMODO_IN_TEXT\")\n\nFileAppend '{\"text\": \"' StrUpper(text) '\"}', \"*\", \"UTF-8\"\n"),
    ("cmd", "Batch", "square-terminal", "@echo off\necho %UMODO_IN_TEXT%\n"),
    ("udoos", "Group of doos", "workflow", "{\n  \"umodo\": \"doos/1\",\n  \"nodes\": [\n    {\"node\": \"copy\", \"does\": \"umodo:copy\", \"at\": [80, 60]}\n  ],\n  \"wires\": [\n    {\"from\": \"in.text\", \"to\": \"copy.text\"}\n  ],\n  \"inputs\": [\n    {\"input\": \"text\", \"title\": \"Text\"}\n  ]\n}\n"),
];

struct Job {
    stop: AtomicBool,
    done: Mutex<Option<Result<Ran, String>>>,
    since: Instant,
}

/// A doo as it is tried out here.
#[derive(Default)]
struct Try {
    with: Map<String, Value>,
    live: bool,
    job: Option<Arc<Job>>,
    /// Something changed while it was running.
    again: bool,
    last: Option<Result<Ran, String>>,
}

impl Try {
    fn go(&mut self, name: &str) {
        if self.job.is_some() {
            self.again = true;
            return;
        }
        let j = Arc::new(Job { stop: AtomicBool::new(false), done: Mutex::new(None), since: Instant::now() });
        self.job = Some(j.clone());
        let (n, w) = (name.to_string(), self.with.clone());
        std::thread::spawn(move || {
            let r = core().try_doo(&n, &w, &|| j.stop.load(Ordering::Relaxed));
            *j.done.lock().unwrap() = Some(r);
        });
    }

    /// Takes the result once it is there.
    fn look(&mut self, name: &str) {
        let done = self.job.as_ref().and_then(|j| j.done.lock().unwrap().take());
        if let Some(r) = done {
            self.last = Some(r);
            self.job = None;
            if std::mem::take(&mut self.again) {
                self.go(name);
            }
        }
    }

    fn stop(&mut self) {
        self.again = false;
        if let Some(j) = &self.job {
            j.stop.store(true, Ordering::Relaxed);
        }
    }
}

struct Code {
    name: String,
    path: PathBuf,
    text: String,
    on_disk: String,
    changed: Option<Instant>,
    go: Option<usize>,
    caret: bool,
}

#[derive(Default)]
struct New {
    area: Area,
    name: String,
    lang: usize,
    fresh: bool,
}

pub struct Doos {
    list: Shared,
    ex: Explores,
    marks: kit::Marks,
    tries: BTreeMap<String, Try>,
    codes: BTreeMap<Area, Code>,
    new: Option<New>,
    /// A doo whose name is to be written as soon as it is shown.
    name: Option<String>,
}

fn end(d: &Doo) -> String {
    d.path.extension().map_or(String::new(), |e| e.to_string_lossy().to_ascii_lowercase())
}

pub(crate) fn items() -> (Vec<Item>, Vec<Fold>) {
    let c = core();
    let uses = c.uses();
    let good = |l: &[GoodFor]| json!(l.iter().map(|g| g.tag()).collect::<Vec<_>>());
    let mut l = vec![];
    for d in c.doos.all.read().unwrap().iter() {
        let e = end(d);
        let kind = match e.as_str() { "udoos" => "group", "exe" => "program", _ => "doo" };
        let (n, last) = c.log.of(&d.name);
        let used = uses.get(&d.name).map_or(0, Vec::len);
        let state = if d.twice { "twice" } else if d.trouble.is_some() { "wrong" } else { match last.as_ref().map(|r| r.ok) { Some(None) => "running", Some(Some(false)) => "failed", Some(Some(true)) => "ok", None => "new" } };
        let id = if d.twice { d.path.to_string_lossy().into_owned() } else { d.name.clone() };
        let mut i = Item::new(kind, id, d.title.clone(), &d.icon)
            .at(d.at.clone())
            .dim(d.twice)
            .info("file", d.path.file_name().unwrap_or_default().to_string_lossy().into_owned())
            .info("language", code::lang(&e).title)
            .info("good-for", good(&d.good_for))
            .info("about", d.about.clone())
            .info("tags", json!(d.tags))
            .info("from", who(&d.from).0)
            .info("state", state)
            .info("used", json!(used))
            .info("runs", json!(n))
            .info("rating", d.doc.head.infos.0.get("rating").cloned().unwrap_or(Value::Null));
        if let Some(r) = last {
            i = i.info("last-run", json!(umodo_formats::time::utc_text(r.at))).info("took", json!(r.took as f64 / 1e6));
            if r.ok == Some(false) {
                i = i.info("trouble", r.say);
            }
        }
        if let Some(t) = &d.trouble {
            i = i.info("trouble", t.clone());
        }
        let _ = Shown::Flag;
        l.push(i);
    }
    let mut native = |name: String, title: String, icon: String, of: &str, about: String| {
        let used = uses.get(&name).map_or(0, Vec::len);
        l.push(Item::new("operator", name.clone(), title, &icon).at(format!("Built in/{of}")).info("file", name).info("language", "Built in").info("about", about).info("from", of.to_string()).info("state", "new").info("used", json!(used)));
    };
    for b in umodo_core::BUILT {
        native(format!("umodo:{}", b.name), b.title.into(), b.icon.into(), "Umodo", b.about.into());
    }
    for b in c.bridges.all.read().unwrap().iter() {
        for d in &b.manifest.doos {
            native(d.name.clone(), d.title.clone().unwrap_or(d.name.clone()), d.icon.clone().unwrap_or(b.icon.clone()), &b.title, d.about.clone().unwrap_or_default());
        }
    }
    for m in c.apps.read().unwrap().iter() {
        for x in m.commands.iter().filter(|c| !c.quiet) {
            native(format!("{}:{}", m.name, x.name), x.title.clone(), if x.icon.is_empty() { m.icon.clone() } else { x.icon.clone() }, &m.title, x.about.clone());
        }
    }
    let root = c.home.assets("doos");
    let mut folders = vec![];
    fn go(p: &std::path::Path, root: &std::path::Path, out: &mut Vec<Fold>) {
        for e in std::fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
            if let Ok(r) = e.path().strip_prefix(root) {
                out.push(Fold { path: r.to_string_lossy().replace('\\', "/"), ..Default::default() });
            }
            go(&e.path(), root, out);
        }
    }
    go(&root, &root, &mut folders);
    (l, folders)
}

pub(crate) fn infos() -> Vec<InfoKind> {
    vec![
        InfoKind::text("about", "What it does", "align-left").wide(240.0).edit(),
        InfoKind::text("language", "Language", "code-xml").filter().wide(100.0),
        InfoKind { edit: false, ..InfoKind::new("good-for", "Good for", "badge-check", Shown::Tags) }.wide(130.0).filter(),
        InfoKind::new("used", "Used by", "link", Shown::Number(String::new())).about("How many hotkeys, menus, triggers and groups run it"),
        InfoKind::new("runs", "Runs", "hash", Shown::Number(String::new())),
        InfoKind::choice("state", "Last run", "flag", &[("ok", "Fine", "check", 140.0), ("failed", "Failed", "circle-alert", 5.0), ("running", "Running", "loader", 210.0), ("wrong", "Can't be read", "file-warning", 5.0), ("twice", "Same name twice", "copy", 40.0), ("new", "Never", "minus", -1.0)]),
        InfoKind::new("last-run", "When", "clock", Shown::Time),
        InfoKind::new("took", "Took", "timer", Shown::Duration).unseen(),
        InfoKind::text("file", "File", "file").unseen(),
        InfoKind::text("from", "Comes from", "package").filter().unseen(),
        InfoKind::text("trouble", "What went wrong", "circle-alert").unseen(),
        InfoKind::tags().unseen(),
        InfoKind::stars().unseen(),
    ]
}

impl Default for Doos {
    fn default() -> Self {
        let l = Listed::new(vec![Kind::new("doo", "Doos", "play", ""), Kind::new("group", "Groups", "workflow", ""), Kind::new("program", "Programs", "app-window", ""), Kind::new("operator", "Built in", "box", "")], infos(), &[Tree::Folders, Tree::Tags]);
        let list: Shared = Rc::new(RefCell::new(l));
        let from = list.clone();
        let ex = Explores::new(&["explore"], move |_, shelf, pics| {
            let mut e = Explorer::new(Box::new(from.clone()), shelf, pics);
            e.new = Some(("New doo".into(), "A script in any language".into()));
            e.folders = true;
            e.actions = vec![
                Action::new("run", "play", "Run", "Ctrl+Enter"),
                Action::new("code", "code-xml", "Code", "Ctrl+Shift+E"),
                Action::new("elsewhere", "external-link", "Open in the code editor", ""),
                Action::new("show", "folder-search", "Show on disk", ""),
            ];
            e.nothing = ("No doos".into(), "A doo is a script or a program that hotkeys, menus and triggers can run.".into());
            e
        });
        Doos { list, ex, marks: Default::default(), tries: Default::default(), codes: Default::default(), new: None, name: None }
    }
}

impl Doos {
    fn keep(&mut self) {
        let c = core();
        if self.marks.new(&[c.doos.mark(), c.log.mark.load(Ordering::Relaxed), c.keys.mark(), c.menus.mark(), c.triggers.mark(), c.bridges.mark()]) {
            let (l, f) = items();
            let mut s = self.list.borrow_mut();
            s.folders = f;
            s.set(l);
        }
        for (n, t) in self.tries.iter_mut() {
            t.look(n);
        }
        for x in self.codes.values_mut() {
            if x.changed.is_some_and(|c| c.elapsed() > Duration::from_millis(700)) {
                x.save();
            }
        }
    }

    fn doo(&self, area: Area) -> Option<Doo> {
        let id = match self.codes.get(&area) { Some(c) => c.name.clone(), None => self.ex.active(Some(area))?.id.clone() };
        core().doos.get(&id)
    }

    // ----- the editor -----------------------------------------------------------------------------------------------

    fn editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(id) = self.ex.active(Some(area)).map(|i| i.id.clone()) else {
            show::nothing(ui, "play", "No doo is chosen", "Click one to try it, and to see who uses it.");
            return;
        };
        let c = core();
        let t = th(ui);
        let doo = c.doos.get(&id);
        let users = c.uses_of(&id);
        let mut renamed = None;
        let mut save = None;
        flow::scroll_y(ui, "editor", |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let w = ui.available_width();
            let (title, icon) = c.say_doo(&id);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                match &doo {
                    Some(d) if d.from.is_empty() => {
                        let mut n = d.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        if self.name.as_ref() == Some(&id) {
                            self.name = None;
                            go_to(ui, "typed", ("name", &id));
                        }
                        if typed(ui, ("name", &id), &mut n, "Name", 1, w - 46.0) {
                            renamed = Some(n);
                        }
                    }
                    _ => {
                        ui.allocate_ui(vec2(w - 46.0, t.row()), |ui| ui.ent(&icon, &title));
                    }
                }
                let r = ui.add(Btn::new(users.len().to_string()).icon("link").wide(42.0).tip(if users.is_empty() { "Nothing uses it yet".to_string() } else { format!("Used in {} places. Click to make a copy that is on its own", users.len()) }));
                if r.clicked() && let Some(d) = &doo {
                    match c.copy_doo(d) {
                        Ok(n) => {
                            self.keep();
                            if let Some(e) = self.ex.get(area) {
                                e.again();
                                e.pick(&n);
                            }
                            cx.toast("copy", format!("\"{n}\" is a copy of its own"));
                        }
                        Err(e) => cx.toast("circle-alert", e),
                    }
                }
            });
            if let Some(d) = &doo {
                if !d.from.is_empty() {
                    ui.ent("package", &format!("Comes from {}", who(&d.from).0));
                }
                if let Some(e) = &d.trouble {
                    ui.colored(e, t.c.danger_text);
                }
                let mut n = d.clone();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                    for (g, _, text, icon, _) in GOOD {
                        let on = n.good_for.contains(g);
                        if ui.hbtn(on, icon, text, match g { GoodFor::Node => "It has inputs and outputs that can be wired", GoodFor::Menu => "It has controls that a menu can show", GoodFor::Effect => "It changes data, like pictures or video", GoodFor::Hotkey => "It needs nothing that has to be typed in first" }).clicked() {
                            if on { n.good_for.retain(|x| x != g) } else { n.good_for.push(*g) }
                        }
                    }
                });
                typed(ui, ("about", &id), &mut n.about, "What it does", 3, w);
                let known: Vec<String> = { let l = c.doos.all.read().unwrap(); let mut k: Vec<String> = l.iter().flat_map(|d| d.tags.clone()).collect(); k.sort(); k.dedup(); k };
                (Tags { faint: "Tags", known: &known, hue: None }).show(ui, &mut n.tags);
                if n.good_for != d.good_for || n.about != d.about || n.tags != d.tags {
                    save = Some(n);
                }
            } else {
                let about = umodo_core::BUILT.iter().find(|b| id == format!("umodo:{}", b.name)).map(|b| b.about.to_string());
                ui.faint(&about.unwrap_or_else(|| "It is built in, so it has no code to show.".into()));
            }
            self.try_it(ui, &id);
            nest("link", "Used by").show(ui, |ui| used_by(ui, cx, area, &users));
            if doo.is_some() && ui.add(Btn::new("Code").icon("code-xml").wide(w).hot("Ctrl+Shift+E")).clicked() {
                cx.open_in("", "code", How::Beside, Some(area), json!({"doo": id}));
            }
        });
        if let Some(n) = save {
            self.save(cx, &n);
        }
        if let (Some(n), Some(d)) = (renamed, doo) {
            self.rename(cx, area, &d, &n);
        }
    }

    fn rename(&mut self, cx: &mut Cx, area: Area, d: &Doo, to: &str) {
        match core().rename_doo(d, to) {
            Ok(n) => {
                if let Some(t) = self.tries.remove(&d.name) {
                    self.tries.insert(n.clone(), t);
                }
                for c in self.codes.values_mut().filter(|c| c.name == d.name) {
                    c.name = n.clone();
                    c.path = core().doos.get(&n).map_or(c.path.clone(), |d| d.path);
                }
                self.keep();
                if let Some(e) = self.ex.get(area) {
                    e.again();
                    e.pick(&n);
                }
            }
            Err(e) => cx.toast("circle-alert", e),
        }
    }

    fn save(&mut self, cx: &mut Cx, d: &Doo) {
        let c = core();
        c.step(&format!("{} is as before", d.title), &[sidecar(&d.path)]);
        if let Err(e) = c.doos.save(d) {
            cx.toast("circle-alert", e);
        }
        c.reload();
        self.keep();
    }

    /// Its controls, and what comes of them.
    fn try_it(&mut self, ui: &mut Ui, id: &str) {
        let t = th(ui);
        let inputs = core().inputs(id);
        let tr = self.tries.entry(id.to_string()).or_default();
        let mut go = false;
        nest("sliders-horizontal", "Try it").id(("try", id)).show(ui, |ui| {
            let mut changed = false;
            for i in &inputs {
                let mut v = tr.with.get(&i.input).or(i.value.default.as_ref()).cloned().unwrap_or(Value::Null);
                if self::input(ui, i, &mut v) {
                    tr.with.insert(i.input.clone(), v);
                    changed = true;
                }
            }
            let w = ui.available_width();
            let on = tr.job.is_some();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if ui.add(Btn::new(if on { "Stop" } else { "Run" }).icon(if on { "square" } else { "play" }).main().wide((w * 0.4).min(120.0)).hot(if on { "Esc" } else { "Ctrl+Enter" })).clicked() {
                    if on { tr.stop() } else { go = true }
                }
                toggle::switch(ui, &mut tr.live, "Run as values change");
            });
            go |= changed && tr.live;
        });
        if go {
            tr.go(id);
        }
        if let Some(j) = &tr.job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.faint(&format!("{:.1} s", j.since.elapsed().as_secs_f32()));
            });
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if let Some(r) = &tr.last {
            let ok = r.is_ok();
            let title = if ok { "Result" } else { "It failed" };
            nest(if ok { "flag" } else { "circle-alert" }, title).id(("result", id)).tint(if ok { 140.0 } else { 5.0 }).show_with(ui, |ui| {
                if let Ok(r) = r {
                    ui.faint(&took(r.took));
                }
            }, |ui| match r {
                Ok(r) => {
                    for (k, v) in &r.out {
                        given(ui, k, v);
                    }
                    if r.out.is_empty() && r.said.trim().is_empty() {
                        ui.faint("It gave nothing back.");
                    }
                    if !r.said.trim().is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(r.said.trim()).font(t.small()).color(t.c.muted)).wrap());
                    }
                }
                Err(e) => {
                    ui.add(egui::Label::new(egui::RichText::new(e.trim()).font(t.small()).color(t.c.danger_text)).wrap());
                }
            });
        }
    }

    // ----- its code -------------------------------------------------------------------------------------------------

    fn load(&mut self, a: Area, state: &Value) {
        let c = core();
        let d = state["doo"].as_str().and_then(|n| c.doos.get(n)).or_else(|| {
            let p = state["path"].as_str()?.trim_end_matches(".udoo").to_string();
            c.doos.get(&p)
        });
        let Some(d) = d else { return };
        let text = std::fs::read(&d.path).ok().filter(|b| b.len() < 4_000_000 && !b.contains(&0)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        // One that lies elsewhere, such as in a space, is known by its path.
        let known = c.doos.get(&d.name).is_some_and(|x| x.path == d.path);
        let name = if known { d.name.clone() } else { d.path.to_string_lossy().into_owned() };
        self.codes.insert(a, Code { name, path: d.path, on_disk: text.clone(), text, changed: None, go: state["line"].as_u64().map(|n| n.saturating_sub(1) as usize), caret: false });
    }

    fn code(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let Some(c) = self.codes.get_mut(&v.area) else {
            show::nothing(ui, "code-xml", "There is no code", "The doo isn't there any more, or none was chosen: linked with a list of doos, this shows the one that is chosen there.");
            return;
        };
        let file = c.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        cx.title(v.area, theme::pretty(if Path::new(&c.name).is_absolute() { &file } else { &c.name }), "code-xml");
        let d = core().doos.get(&c.name);
        let e = c.path.extension().map_or(String::new(), |e| e.to_string_lossy().into_owned());
        let mut marks = vec![];
        if let Some(Err(s)) = self.tries.get(&c.name).and_then(|t| t.last.as_ref()) && let Some(n) = code::line_of(s, &file) {
            marks.push(Mark { line: n, text: s.lines().next().unwrap_or("").into(), wrong: true });
        }
        if e == "exe" {
            show::nothing(ui, "app-window", "This is a program", "It has no code to show. What it takes is at the right.");
            return;
        }
        let r = code::edit(ui, ("doo", v.area), &mut c.text, &e, &marks, c.go.take());
        c.caret = r.has_focus();
        if c.text != c.on_disk {
            if r.changed() || c.changed.is_none() {
                c.changed = Some(Instant::now());
            }
            ui.ctx().request_repaint_after(Duration::from_millis(750));
        }
        // The name of another doo, below the caret.
        if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::F12)) && let Some(at) = egui::TextEdit::load_state(ui.ctx(), r.id).and_then(|s| s.cursor.char_range()) {
            let n = usize::from(at.primary.index);
            let ok = |c: char| c.is_alphanumeric() || "-_./: ".contains(c) && c != ' ';
            let l: Vec<char> = c.text.chars().collect();
            let from = (0..n.min(l.len())).rev().take_while(|i| ok(l[*i])).last().unwrap_or(n);
            let word: String = l[from..].iter().take_while(|c| ok(**c)).collect();
            if core().doos.get(&word).is_some() {
                cx.open_in("", "code", How::Tab, Some(v.area), json!({"doo": word}));
            }
        }
        let _ = d;
    }

    fn bar(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let Some(c) = self.codes.get(&v.area) else { return };
        let (name, path) = (c.name.clone(), c.path.clone());
        let unsaved = c.text != c.on_disk;
        let on = self.tries.get(&name).is_some_and(|t| t.job.is_some());
        let e = path.extension().map_or(String::new(), |e| e.to_string_lossy().into_owned());
        v.first_row(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let tight = ui.available_width() < 430.0;
            ui.ent(umodo_core::doos::icon_of(&path), &path.file_name().unwrap_or_default().to_string_lossy());
            ui.faint(if unsaved { "•" } else { code::lang(&e).title });
            // From the right, so that they end where the icons of the corner begin.
            let r = ui.available_rect_before_wrap();
            ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(r.min, vec2(r.width(), th(ui).row()))).layout(egui::Layout::right_to_left(egui::Align::Min)), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui.add(Btn::new(if tight { "" } else { "Ask an AI" }).icon("bot").tip("Copies a question about this doo, with its code, for the AI you use")).clicked() {
                    let c = &self.codes[&v.area];
                    cx.copy(format!("This is \"{}\", a script that Umodo runs. It gets its inputs as one JSON object on its standard input, and prints its outputs as one JSON object.\n\n```{}\n{}\n```\n\n", path.file_name().unwrap_or_default().to_string_lossy(), e, c.text));
                    cx.toast("bot", "The code is on the clipboard, to be pasted into a chat with an AI");
                }
                if ui.add(Btn::new(if tight { "" } else { "Open elsewhere" }).icon("external-link").tip("Opens it in the code editor of this computer")).clicked() {
                    self.elsewhere(cx, &name);
                }
                if ui.add(Btn::new(if on { "Stop" } else { "Run" }).icon(if on { "square" } else { "play" }).main().hot(if on { "Esc" } else { "Ctrl+Enter" })).clicked() {
                    self.run_code(cx, v.area);
                }
            });
        });
    }

    fn run_code(&mut self, cx: &mut Cx, a: Area) {
        let Some(c) = self.codes.get_mut(&a) else { return };
        c.save();
        let n = c.name.clone();
        let t = self.tries.entry(n.clone()).or_default();
        if t.job.is_some() { t.stop() } else { t.go(&n) }
        cx.say(Say::Section { area: a, name: "messages".into(), show: Some(true) });
    }

    fn elsewhere(&mut self, cx: &mut Cx, name: &str) {
        let c = core();
        let Some(d) = c.doos.get(name) else { return };
        let with = c.settings.text("doos", "editor");
        let r = if with.is_empty() {
            let mut p = std::process::Command::new(if cfg!(windows) { "code.cmd" } else { "code" });
            umodo_core::doos::quiet(&mut p);
            p.arg(&d.path).spawn().map(|_| ()).or_else(|_| c.sys.show(&d.path).map_err(std::io::Error::other))
        } else {
            std::process::Command::new(with).arg(&d.path).spawn().map(|_| ())
        };
        if let Err(e) = r {
            cx.toast("circle-alert", e.to_string());
        }
    }

    fn messages(&mut self, ui: &mut Ui, a: Area) {
        let t = th(ui);
        let Some(c) = self.codes.get_mut(&a) else { return };
        let file = c.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(tr) = self.tries.get(&c.name) else {
            ui.faint("What it writes while it runs comes here.");
            return;
        };
        if tr.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.faint("It is running");
            });
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        flow::scroll_y(ui, "messages", |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            match &tr.last {
                None => {
                    ui.faint("What it writes while it runs comes here.");
                }
                Some(Ok(r)) => {
                    ui.ent("check", &format!("Fine, in {}", took(r.took)));
                    for (k, v) in &r.out {
                        given(ui, k, v);
                    }
                    for l in r.said.lines() {
                        ui.add(egui::Label::new(egui::RichText::new(l).font(t.mono()).color(t.c.text_2)).selectable(true));
                    }
                }
                Some(Err(e)) => {
                    for l in e.lines() {
                        let at = code::line_of(l, &file);
                        let r = ui.add(egui::Label::new(egui::RichText::new(l).font(t.mono()).color(if at.is_some() { t.c.danger_text } else { t.c.text_2 })).sense(Sense::click()));
                        if let Some(n) = at {
                            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!("To line {}", n + 1));
                            if r.clicked() {
                                c.go = Some(n);
                            }
                        }
                    }
                }
            }
        });
    }

    /// The rows that say what it takes and gives.
    fn io(&mut self, ui: &mut Ui, cx: &mut Cx, a: Area) {
        let Some(d) = self.doo(a) else {
            ui.faint("What a doo takes and gives is shown here.");
            return;
        };
        if d.path.extension().is_some_and(|e| e == "udoos") {
            ui.faint("The inputs and outputs of a group are in its code.");
            return;
        }
        let mut n = d.clone();
        flow::scroll_y(ui, "io", |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let w = ui.available_width();
            ui.head("arrow-right-to-line", "Takes");
            let mut gone = None;
            for (x, i) in n.inputs.iter_mut().enumerate() {
                spec(ui, ("in", x), &mut i.input, &mut i.value, true, || gone = Some(x));
            }
            if let Some(x) = gone {
                n.inputs.remove(x);
            }
            if ui.add(Btn::new("Input").icon("plus").wide(w)).clicked() {
                let name = free(n.inputs.iter().map(|i| i.input.as_str()), "value");
                n.inputs.push(Input { input: name, value: ValueSpec::default() });
            }
            ui.add_space(6.0);
            ui.head("arrow-right-from-line", "Gives");
            let mut gone = None;
            for (x, o) in n.outputs.iter_mut().enumerate() {
                spec(ui, ("out", x), &mut o.output, &mut o.value, false, || gone = Some(x));
            }
            if let Some(x) = gone {
                n.outputs.remove(x);
            }
            if ui.add(Btn::new("Output").icon("plus").wide(w)).clicked() {
                let name = free(n.outputs.iter().map(|i| i.output.as_str()), "out");
                n.outputs.push(Output { output: name, value: ValueSpec::default() });
            }
        });
        if n.inputs != d.inputs || n.outputs != d.outputs {
            self.save(cx, &n);
        }
    }

    // ----- new ones -------------------------------------------------------------------------------------------------

    fn new_pop(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(mut n) = self.new.take() else { return };
        let ok = !n.name.trim().is_empty();
        let r = Pop::long("new-doo", "plus", "New doo").wide(340.0).confirm(Some("Make it")).can(ok).show(ui.ctx(), |ui| {
            let f = Field::new(&mut n.name).faint("Name").focus(std::mem::take(&mut n.fresh)).wide(ui.available_width()).show(ui);
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                for (i, l) in NEW.iter().enumerate() {
                    if ui.hbtn(n.lang == i, l.2, l.1, "").clicked() {
                        n.lang = i;
                    }
                }
            });
            f.entered
        });
        if (matches!(r.ended, Some(metalcore::widgets::pop::Ended::Done)) || r.inner) && ok {
            let c = core();
            let at = self.ex.get(n.area).filter(|e| e.ask.tree == Tree::Folders && !e.ask.at.starts_with("Built in")).map_or(String::new(), |e| e.ask.at.clone());
            let folder = c.home.assets("doos").join(at);
            let l = NEW[n.lang];
            let p = umodo_core::uses::free_name(&folder, &umodo_core::uses::clean(&n.name), &format!(".{}", l.0));
            let r = std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&p, l.3));
            if let Err(e) = r {
                cx.toast("circle-alert", e.to_string());
                return;
            }
            c.reload();
            if l.0 != "udoos" && let Some(mut d) = c.doos.get(&p.to_string_lossy()) {
                d.inputs = vec![Input { input: "text".into(), value: ValueSpec { title: Some("Text".into()), ..Default::default() } }];
                d.outputs = vec![Output { output: "text".into(), value: ValueSpec { title: Some("Text".into()), ..Default::default() } }];
                let _ = c.doos.save(&d);
                c.reload();
            }
            self.keep();
            let id = c.doos.get(&p.to_string_lossy()).map_or(String::new(), |d| d.name);
            if let Some(e) = self.ex.get(n.area) {
                e.again();
                e.pick(&id);
            }
            cx.open_in("", "code", How::Beside, Some(n.area), json!({"doo": id}));
        } else if r.ended.is_none() {
            self.new = Some(n);
        }
    }

    fn did(&mut self, cx: &mut Cx) {
        let c = core();
        for (area, d) in self.ex.did(cx) {
            match d {
                Did::Open(i, how) => {
                    if c.doos.get(&i.id).is_some() {
                        cx.open_in("", "code", if how == How::Best { How::Beside } else { how }, Some(area), json!({"doo": i.id}));
                    } else {
                        cx.say(Say::Section { area, name: "editor".into(), show: Some(true) });
                    }
                }
                Did::Set(ids, info, v) => for id in ids {
                    let Some(mut d) = c.doos.get(&id) else { continue };
                    match info.as_str() {
                        "title" => { self.rename(cx, area, &d, v.as_str().unwrap_or("")); continue }
                        "about" => d.about = v.as_str().unwrap_or("").into(),
                        "tags" => d.tags = serde_json::from_value(v.clone()).unwrap_or_default(),
                        k => d.doc.head.infos.put(k, v.clone()),
                    }
                    self.save(cx, &d);
                },
                Did::Move(ids, Tree::Folders, to, _) => {
                    for id in ids {
                        let Some(d) = c.doos.get(&id).filter(|d| d.from.is_empty()) else { continue };
                        let folder = c.home.assets("doos").join(&to);
                        let p = folder.join(d.path.file_name().unwrap_or_default());
                        c.step("The doo is where it was", &[d.path.clone(), sidecar(&d.path), p.clone(), sidecar(&p)]);
                        let r = if p.exists() { Err(std::io::Error::other("There is one with that name already")) } else { std::fs::create_dir_all(&folder).and_then(|_| std::fs::rename(&d.path, &p)) };
                        if let Err(e) = r {
                            cx.toast("circle-alert", e.to_string());
                        } else if sidecar(&d.path).exists() {
                            let _ = std::fs::rename(sidecar(&d.path), sidecar(&p));
                        }
                    }
                    c.reload();
                }
                Did::Move(ids, _, to, _) => {
                    for id in ids {
                        if let Some(mut d) = c.doos.get(&id) && !d.tags.contains(&to) {
                            d.tags.push(to.clone());
                            self.save(cx, &d);
                        }
                    }
                }
                Did::NewFolder(Tree::Folders, p) => {
                    let _ = std::fs::create_dir_all(c.home.assets("doos").join(p));
                    c.reload();
                }
                Did::Act(n, l) => match n.as_str() {
                    "new" => self.new = Some(New { area, fresh: true, ..Default::default() }),
                    "run" => for i in &l {
                        self.tries.entry(i.id.clone()).or_default().go(&i.id);
                        cx.say(Say::Section { area, name: "editor".into(), show: Some(true) });
                    },
                    "code" => for i in &l {
                        cx.open_in("", "code", How::Beside, Some(area), json!({"doo": i.id}));
                    },
                    "elsewhere" => l.iter().for_each(|i| self.elsewhere(cx, &i.id)),
                    "show" => if let Some(d) = l.first().and_then(|i| c.doos.get(&i.id)) {
                        let _ = c.sys.show(&d.path);
                    },
                    "duplicate" => for d in l.iter().filter_map(|i| c.doos.get(&i.id)) {
                        if let Err(e) = c.copy_doo(&d) {
                            cx.toast("circle-alert", e);
                        }
                    },
                    "delete" => {
                        let l: Vec<Doo> = l.iter().filter_map(|i| c.doos.get(&i.id)).filter(|d| d.from.is_empty()).collect();
                        if l.is_empty() {
                            cx.toast("circle-alert", "What came with an app is taken away with the app");
                            continue;
                        }
                        let files: Vec<PathBuf> = l.iter().flat_map(|d| [d.path.clone(), sidecar(&d.path)]).filter(|p| p.exists()).collect();
                        let used: usize = l.iter().map(|d| c.uses_of(&d.name).len()).sum();
                        c.step("The doos are back", &files);
                        for f in &files {
                            if let Err(e) = c.throw_away(f) {
                                cx.toast("circle-alert", e);
                            }
                        }
                        c.reload();
                        cx.undo_toast("trash-2", format!("{} deleted{}", l.len(), if used > 0 { format!(", {used} places still ask for it") } else { String::new() }), "undo", Value::Null);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

impl Code {
    fn save(&mut self) {
        self.changed = None;
        if self.text == self.on_disk {
            return;
        }
        core().step(&format!("{} is as before", theme::pretty(&self.name)), &[self.path.clone()]);
        if std::fs::write(&self.path, &self.text).is_ok() {
            self.on_disk = self.text.clone();
            if self.path.extension().is_some_and(|e| e == "udoos") {
                core().reload();
            }
        }
    }
}

fn free<'a>(l: impl Iterator<Item = &'a str>, base: &str) -> String {
    let l: Vec<&str> = l.collect();
    if !l.contains(&base) {
        return base.into();
    }
    (2..).map(|n| format!("{base}-{n}")).find(|n| !l.contains(&n.as_str())).unwrap()
}

pub fn took(d: Duration) -> String {
    let s = d.as_secs_f64();
    if s < 1.0 { format!("{} ms", (s * 1000.0).round()) } else if s < 60.0 { format!("{s:.1} s") } else { format!("{} min {} s", s as u64 / 60, s as u64 % 60) }
}

/// The name of an input and its control. True: changed.
pub fn input(ui: &mut Ui, i: &Input, v: &mut Value) -> bool {
    let t = th(ui);
    let title = i.value.title.clone().unwrap_or(theme::pretty(&i.input));
    let w = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let (r, l) = ui.allocate_exact_size(vec2((w * 0.36).min(130.0), t.row()), Sense::hover());
        put(ui.painter(), r, line(ui, &title, t.font(), t.c.text_2, r.width()), t.c.text_2);
        if let Some(a) = &i.value.about {
            l.tip(a);
        }
        let left = ui.available_width();
        ui.push_id(&i.input, |ui| control(ui, &set_by(i), v, left)).inner
    }).inner
}

/// A value that came out: a picture as a picture, a color as a color.
fn given(ui: &mut Ui, k: &str, v: &Value) {
    let t = th(ui);
    let text = v.as_str().map_or_else(|| v.to_string(), str::to_string);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (r, _) = ui.allocate_exact_size(vec2((ui.available_width() * 0.3).min(110.0), t.row()), Sense::hover());
        put(ui.painter(), r, line(ui, &theme::pretty(k), t.font(), t.c.muted, r.width()), t.c.muted);
        if text.starts_with('#') && let Some(c) = theme::parse(&text) {
            let (r, _) = ui.allocate_exact_size(vec2(t.row(), t.row()), Sense::hover());
            ui.painter().rect_filled(r.shrink(4.0), t.round_small(), c);
        }
        ui.add(egui::Label::new(egui::RichText::new(text.chars().take(2000).collect::<String>()).color(t.c.text)).selectable(true).wrap());
    });
    let pic = std::path::Path::new(&text);
    if umodo_core::pictures::is_picture(pic) && pic.exists() && let Some(x) = kit::texture(ui, &text, 256.0) {
        let s = x.size_vec2();
        let k = (ui.available_width() / s.x).min(200.0 / s.y).min(1.0);
        let (r, _) = ui.allocate_exact_size(s * k, Sense::hover());
        ui.painter().image(x.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
}

const TYPES: &[(Of, &str, &str)] = &[(Of::Text, "Text", "type"), (Of::Number, "Number", "hash"), (Of::YesNo, "Yes or no", "toggle-left"), (Of::Color, "Color", "palette"), (Of::File, "File", "file"), (Of::Time, "Date or time", "calendar"), (Of::Duration, "Duration", "timer")];

/// A block for one input or output.
fn spec(ui: &mut Ui, id: impl std::hash::Hash + Copy + std::fmt::Debug, name: &mut String, v: &mut ValueSpec, takes: bool, gone: impl FnOnce()) {
    let kind = v.r#type.unwrap_or(Of::Text);
    let title = v.title.clone().unwrap_or(theme::pretty(name));
    let of = TYPES.iter().find(|t| t.0 == kind);
    nest(of.map_or("circle", |t| t.2), &title).id(id).mini().closed().show_with(ui, |ui| {
        if ui.add(Btn::new("").icon("x").small().flat().tip("Take it out")).clicked() {
            gone();
        }
    }, |ui| {
        ui.push_id(id, |ui| {
            let w = ui.available_width();
            let mut n = name.clone();
            if typed(ui, "name", &mut n, "Its name in the code", 1, w) && !n.trim().is_empty() {
                *name = n.trim().to_lowercase().replace(' ', "-");
            }
            let mut s = v.title.clone().unwrap_or_default();
            if typed(ui, "title", &mut s, "What people see", 1, w) {
                v.title = Some(s).filter(|s| !s.is_empty());
            }
            let mut s = v.about.clone().unwrap_or_default();
            if typed(ui, "about", &mut s, "What it is for", 2, w) {
                v.about = Some(s).filter(|s| !s.is_empty());
            }
            let mut k = TYPES.iter().position(|t| t.0 == kind);
            Drop::new(TYPES.iter().map(|t| Choice::new(t.2, t.1))).wide(w).show(ui, &mut k);
            if let Some(k) = k && TYPES[k].0 != kind {
                v.r#type = Some(TYPES[k].0).filter(|k| *k != Of::Text);
            }
            if !takes {
                return;
            }
            toggle::switch(ui, &mut v.needed, "It must have a value");
            let i = Input { input: "Usual value".into(), value: ValueSpec { title: Some("Usually".into()), about: None, ..v.clone() } };
            let mut d = v.default.clone().unwrap_or(Value::Null);
            if input(ui, &i, &mut d) {
                v.default = Some(d).filter(|d| !d.is_null() && *d != json!(""));
            }
            if kind == Of::Number {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (what, x) in [("Lowest", &mut v.min), ("Highest", &mut v.max), ("Step", &mut v.step)] {
                        let mut s = x.map_or(String::new(), |x| x.to_string());
                        if typed(ui, what, &mut s, what, 1, (w - 8.0) / 3.0) {
                            *x = s.trim().parse().ok();
                        }
                    }
                });
                let mut s = v.unit.clone().unwrap_or_default();
                if typed(ui, "unit", &mut s, "Unit, like px", 1, w) {
                    v.unit = Some(s).filter(|s| !s.is_empty());
                }
            }
            if kind == Of::Text {
                let was: Vec<String> = v.choices.iter().map(|c| serde_json::to_value(c).ok().map(|v| v.as_str().map_or(v["choice"].as_str().unwrap_or("").to_string(), str::to_string)).unwrap_or_default()).collect();
                let mut l = was.clone();
                (Tags { faint: "Only these values", known: &[], hue: None }).show(ui, &mut l);
                if l != was {
                    v.choices = l.iter().filter_map(|s| serde_json::from_value(json!(s)).ok()).collect();
                }
            }
        });
    });
}

impl App for Doos {
    fn manifest(&self) -> Manifest {
        let mut sections = umodo_explore::sections();
        sections.insert(0, Section::new("editor", "Doo Editor", "play", "What it is, a place to try it, and who uses it").fills());
        sections.push(Section::new("bar", "Code bar", "code-xml", "Runs it, and opens it elsewhere").bare());
        sections.push(Section::new("io", "Inputs and Outputs", "arrow-left-right", "What it takes, and what it gives").fills());
        sections.push(Section::new("messages", "Messages", "message-square-text", "What it writes while it runs. A click on an error goes to its line").fills());
        let mut cmds = umodo_explore::commands(&["explore"]);
        cmds.push(Command::new("run", "Run", "play", &["Ctrl+Enter"]).group("Items").about("Runs the doo with the values in Try it"));
        cmds.push(Command::new("stop", "Stop", "square", &["Esc"]).area("code").group("Items"));
        cmds.push(Command::new("code", "Code", "code-xml", &["Ctrl+Shift+E"]).area("explore").group("Items").about("Shows the code of the doo"));
        cmds.push(Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).area("explore").group("Edit"));
        cmds.push(Command::new("redo", "Make it again", "redo-2", &["Ctrl+Y"]).area("explore").group("Edit"));
        let mut contexts = umodo_explore::contexts();
        contexts.push(Context::new("doos:running", "A doo is running", "A doo that was started here hasn't ended yet"));
        contexts.push(Context::new("doos:failed", "A doo failed", "The last run of the doo in sight failed"));
        contexts.push(Context::new("doos:in-code", "In code", "The caret is in a box with code"));
        Manifest {
            kind: AppKind::Core,
            areas: vec![
                umodo_explore::area("explore", "Doos", "play", "All scripts and programs that can be run", &[Tree::Folders, Tree::Tags], &["editor"]).up().gives(&["doo"]),
                AreaKind::new("code", "Code", "code-xml", "The code of a doo, and what it takes and gives").takes(&["doo"])
                    .panel(Panel::at(Edge::Top).with(Division::bar("bar")))
                    .panel(Panel::at(Edge::Right).with(Division::new(260.0, &["io"])).closed())
                    .panel(Panel::at(Edge::Bottom).with(Division::new(150.0, &["messages"])).closed()),
            ],
            sections,
            commands: cmds,
            contexts,
            settings: vec![Setting::new("Code", "editor", "Code editor", "The program that \"Open elsewhere\" starts. Empty: Visual Studio Code, if it is there.", SetBy::Text, "")],
            tips: vec!["A doo is any file that can be run: Python, PowerShell, JavaScript, AutoHotkey, a program.".into(), "Tab moves lines of code in, Ctrl+/ turns them into comments.".into()],
            ..Manifest::new("doos", "Doos", "play", 215.0, "Scripts and programs that hotkeys, menus and triggers run")
        }
    }

    fn start(&mut self, _: &mut Cx) {
        self.ex.shelve(Some(&core().home.assets("seeks").join("doos")), vec![
            Saved::new("Table", "table-2", ViewKind::Table, "!@operator", "").about("Your doos, and those that came with apps"),
            Saved::new("By type", "badge-check", ViewKind::Table, "!@operator", "about;language;used;state").group("good-for").about("By what they are good for"),
            Saved::new("Most used", "chart-bar", ViewKind::Bars, "!@operator runs:>0", "runs").sort("-runs").axes("title", "runs").about("Those that ran most often"),
            Saved::new("Groups", "workflow", ViewKind::Table, "@group", "about;used;state").about("Doos that are wired together"),
            Saved::new("Trouble", "triangle-alert", ViewKind::Table, "state:failed;wrong;twice", "state;trouble;last-run;used").about("Those that failed the last time, or can't be read"),
            Saved::new("Built in", "box", ViewKind::Table, "@operator", "about;from;used").group("from").about("What Umodo, its apps and bridges can do by themselves"),
        ]);
    }

    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        self.keep();
        if kind == "code" { self.load(a, state) } else { self.ex.open(a, kind, state) }
    }
    fn close(&mut self, _: &mut Cx, a: Area) {
        if let Some(mut c) = self.codes.remove(&a) {
            c.save();
        }
        self.ex.close(a);
    }
    fn save(&self, a: Area) -> Value {
        match self.codes.get(&a) {
            Some(c) => json!({"doo": c.name}),
            None => self.ex.save(a),
        }
    }

    /// The code of the doo that is chosen in the list that this is linked with.
    fn follow(&mut self, cx: &mut Cx, a: Area, what: &Follow) {
        let Follow::Area { what, .. } = what else { return };
        let Some(c) = what.first().filter(|c| core().doos.get(&c.id).is_some()) else { return };
        match self.codes.get_mut(&a) {
            Some(x) if x.name == c.id => return,
            Some(x) => x.save(),
            None => (),
        }
        self.load(a, &json!({ "doo": c.id }));
        cx.changed(a);
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.keep();
        if self.tries.values().any(|t| t.job.is_some()) {
            cx.context("doos:running");
        }
        if self.tries.values().any(|t| matches!(t.last, Some(Err(_)))) {
            cx.context("doos:failed");
        }
        if self.codes.values().any(|c| c.caret) {
            cx.context("doos:in-code");
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        if v.kind == "code" {
            match v.section() {
                "bar" => self.bar(ui, cx, v),
                "io" => self.io(ui, cx, v.area),
                "messages" => self.messages(ui, v.area),
                _ => self.code(ui, cx, v),
            }
            return;
        }
        if !self.ex.view(ui, cx, v) && v.section() == "editor" {
            self.editor(ui, cx, v.area);
        }
        if v.is_main() && self.new.as_ref().is_some_and(|n| n.area == v.area) {
            self.new_pop(ui, cx);
        }
        self.did(cx);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        match (r.command.as_str(), r.area) {
            ("run", Some(a)) if self.codes.contains_key(&a) => self.run_code(cx, a),
            ("stop", _) => self.tries.values_mut().for_each(Try::stop),
            ("undo" | "redo", _) => match core().go_back(r.command == "redo") {
                Some(s) => cx.toast("undo-2", s),
                None => cx.toast("undo-2", "There is nothing more to take back"),
            },
            _ => {
                let yes = self.ex.run(cx, r);
                self.did(cx);
                return yes;
            }
        }
        true
    }
}
