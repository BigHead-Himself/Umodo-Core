//! Omni: a place for the areas and sections of any app, side by side. It has no content of its own, only what is needed to
//! fill it and to keep what was built.

use crate::kit;
use egui::{Rect, Sense, Ui, pos2, vec2};
use metalcore::widgets::draw::{line, put};
use metalcore::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::SystemTime;
use umodo_core::core;
use umodo_formats::doc::File;
use umodo_formats::types::work::{self, Areas};
use umodo_host::*;

/// Something that fits into an area here: an area of an app, or one of its sections alone.
#[derive(Clone)]
struct Fits {
    app: String,
    /// "contents", or "contents/folders" for a section.
    kind: String,
    title: String,
    icon: String,
    about: String,
    of: String,
    hue: f32,
}

#[derive(Default)]
pub struct Omni {
    /// What is typed in each empty area, and which of the results is chosen.
    find: BTreeMap<Area, (String, usize)>,
    tree: String,
    open: BTreeSet<String>,
    /// The name for the arrangement that is to be saved, and whether only its areas are.
    name: Option<(String, bool)>,
    again: Option<(PathBuf, String)>,
    saved: Vec<(PathBuf, SystemTime, work::Work)>,
}

fn folder() -> PathBuf {
    core().home.assets("workspaces").join("app-omni")
}

/// All areas of all apps, with their sections behind them if asked for.
fn all(sections: bool) -> Vec<Fits> {
    let mut l = vec![];
    for m in core().apps.read().unwrap().iter().filter(|m| !matches!(m.name.as_str(), "omni" | "umodo" | "launcher")) {
        for a in m.areas.iter().filter(|a| !a.hidden) {
            let one = |kind: String, title: &str, icon: &str, about: &str, of: String| Fits { app: m.name.clone(), kind, title: title.into(), icon: icon.into(), about: about.into(), of, hue: m.hue };
            l.push(one(a.name.clone(), &a.title, &a.icon, &a.about, m.title.clone()));
            if sections {
                let mut seen = BTreeSet::new();
                for x in a.panels.iter().flat_map(|p| &p.divisions).flat_map(|d| d.active.iter().chain(&d.inactive).chain(&d.hidden)) {
                    if let Some(s) = m.section(x).filter(|s| !s.bare && seen.insert(s.name.clone())) {
                        l.push(one(format!("{}/{}", a.name, s.name), &s.title, &s.icon, &s.about, format!("{}, {}", m.title, a.title)));
                    }
                }
            }
        }
    }
    l
}

/// How often each was put here.
fn used() -> BTreeMap<String, u64> {
    std::fs::read_to_string(core().home.local("settings").join("omni.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn note(f: &Fits) {
    let mut m = used();
    *m.entry(format!("{}/{}", f.app, f.kind)).or_default() += 1;
    let _ = std::fs::write(core().home.local("settings").join("omni.json"), json!(m).to_string());
}

/// How the areas lie, small.
fn tiles(ui: &Ui, a: &Areas<work::Area>, r: Rect) {
    let t = th(ui);
    let several = |l: &[Areas<work::Area>], shares: &[f64], beside: bool| {
        let n = l.len().max(1);
        let sum: f64 = if shares.len() == n { shares.iter().sum() } else { n as f64 };
        let mut at = 0.0f64;
        for (i, x) in l.iter().enumerate() {
            let k = if shares.len() == n { shares[i] } else { 1.0 };
            let (from, to) = ((at / sum) as f32, ((at + k) / sum) as f32);
            at += k;
            let q = if beside { Rect::from_min_max(pos2(r.min.x + r.width() * from, r.min.y), pos2(r.min.x + r.width() * to, r.max.y)) } else { Rect::from_min_max(pos2(r.min.x, r.min.y + r.height() * from), pos2(r.max.x, r.min.y + r.height() * to)) };
            tiles(ui, x, q);
        }
    };
    match a {
        Areas::Beside(b) => several(&b.beside, &b.widths, true),
        Areas::Stacked(b) => several(&b.stacked, &b.heights, false),
        Areas::One(x) => {
            let q = r.shrink(1.0);
            let x = x.tabs.get(x.tab.unwrap_or(0) as usize).unwrap_or(x);
            let m = x.app.as_deref().filter(|a| *a != "omni").and_then(|a| core().app(a));
            let c = m.as_ref().map_or(t.c.muted, |m| t.hue(m.hue));
            ui.painter().rect(q, 2.0, theme::mix(t.c.inset, c, if m.is_some() { 0.28 } else { 0.05 }), egui::Stroke::new(1.0, theme::mix(t.c.inset, c, 0.55)), egui::StrokeKind::Inside);
            if let Some(m) = &m {
                let a = x.area.as_deref().and_then(|n| m.areas.iter().find(|a| a.name == n || a.title.eq_ignore_ascii_case(n)));
                let size = q.width().min(q.height()).min(16.0) - 2.0;
                if size > 6.0 {
                    icons::paint(ui.painter(), q.center(), a.map_or(&m.icon, |a| &a.icon), size, t.c.text);
                }
            }
        }
    }
}

/// The areas of a saved arrangement.
fn areas(w: &work::Work) -> Option<&Areas<work::Area>> {
    w.areas.as_ref().or_else(|| match &w.apps { Some(Areas::One(a)) => a.areas.as_ref(), _ => None })
}

fn names(a: &Areas<work::Area>, l: &mut Vec<String>) {
    match a {
        Areas::Beside(b) => b.beside.iter().for_each(|x| names(x, l)),
        Areas::Stacked(b) => b.stacked.iter().for_each(|x| names(x, l)),
        Areas::One(x) => {
            let x = x.tabs.get(x.tab.unwrap_or(0) as usize).unwrap_or(x);
            let m = x.app.as_deref().and_then(|a| core().app(a));
            let t = m.as_ref().map(|m| x.area.as_deref().and_then(|n| m.areas.iter().find(|a| a.name == n || a.title.eq_ignore_ascii_case(n))).map_or(m.title.clone(), |a| if a.title == m.title { a.title.clone() } else { format!("{} ({})", a.title, m.title) }));
            l.push(t.unwrap_or("Empty".into()));
        }
    }
}

impl Omni {
    fn put(&mut self, cx: &mut Cx, f: &Fits, how: How, from: Area) {
        note(f);
        cx.open_in(&f.app, &f.kind, how, Some(from), Value::Null);
        self.find.remove(&from);
    }

    /// An area that nothing is in yet.
    fn empty(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let t = th(ui);
        let free = v.focus && ui.ctx().memory(|m| m.focused().is_none());
        let (mut find, mut n) = self.find.get(&v.area).cloned().unwrap_or_default();
        let before = find.clone();
        let wide = ui.available_width();
        let typed = Field::new(&mut find).icon("search").faint("Search areas, sections and files").clear().wide(wide.min(560.0)).focus(free).show(ui);
        if find != before {
            n = 0;
        }
        ui.add_space(4.0);
        if find.trim().is_empty() {
            self.find.insert(v.area, (find, 0));
            return self.grid(ui, cx, v);
        }
        // Areas and sections first, then files.
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
        let first = words.first().cloned().unwrap_or_default();
        let hit = |s: &str| { let s = s.to_lowercase(); words.iter().all(|w| s.contains(w)) };
        let mut l: Vec<(usize, Fits)> = all(true).into_iter().filter(|f| hit(&format!("{} {}", f.title, f.of))).map(|f| (if f.title.to_lowercase().starts_with(&first) { 0 } else { 2 } + if f.kind.contains('/') { 1 } else { 0 }, f)).collect();
        l.sort_by_key(|x| x.0);
        l.truncate(40);
        let index = core().index();
        if index.is_none() {
            ui.ctx().request_repaint_after_secs(0.1);
        }
        let files: Vec<(String, String, bool)> = index.as_ref().map(|u| u.search(format!("{find} !is:hidden !is:system").as_str(), 0..40).rows).unwrap_or_default().into_iter().filter_map(|r| r.file).map(|f| (f.path.trim_end_matches('/').to_string(), f.name.clone(), f.is_folder())).collect();
        let len = l.len() + files.len();
        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        if down {
            n = (n + 1).min(len.saturating_sub(1));
        }
        if up {
            n = n.saturating_sub(1);
        }
        let mut go: Option<(usize, How)> = typed.entered.then_some((n, How::Here)).filter(|_| len > 0);
        flow::scroll_y(ui, ("found", v.area), |ui| {
            if len == 0 && index.is_some() {
                show::nothing(ui, "search-x", "Nothing is called that", "Areas and sections of all apps are found here, and all files.");
            }
            let mut row = |ui: &mut Ui, i: usize, icon: &str, title: &str, of: &str, hue: Option<f32>| {
                let r = ui.add(Btn::new(title).icon(icon).left().wide(ui.available_width()).on(i == n).main().tint(hue.map_or(t.c.muted, |h| t.hue(h))));
                let g = line(ui, of, t.small(), t.c.muted, (r.rect.width() * 0.5).max(40.0));
                put(ui.painter(), Rect::from_min_max(pos2(r.rect.max.x - 8.0 - g.size().x, r.rect.min.y), r.rect.max), g, t.c.muted);
                if i == n && (up || down) {
                    r.scroll_to_me(None);
                }
                if r.clicked() {
                    go = Some((i, if ui.input(|i| i.modifiers.ctrl) { How::Tab } else { How::Here }));
                }
                if r.middle_clicked() {
                    go = Some((i, How::Behind));
                }
                r
            };
            for (i, (_, f)) in l.iter().enumerate() {
                let r = row(ui, i, &f.icon, &f.title, &f.of, Some(f.hue));
                cx.drag(&r, || load(f));
            }
            if !files.is_empty() {
                ui.head("files", "Files");
            }
            for (i, (path, name, folder)) in files.iter().enumerate() {
                let (at, _) = umodo_core::index::split(path);
                row(ui, l.len() + i, if *folder { "folder" } else { "file" }, name, at, None);
            }
            if index.is_none() {
                ui.faint("The files are still being read");
            }
        });
        self.find.insert(v.area, (find, n));
        if let Some((i, how)) = go {
            match l.get(i) {
                Some((_, f)) => self.put(cx, &f.clone(), how, v.area),
                None => {
                    cx.open_file(&files[i - l.len()].0, how, Some(v.area));
                    self.find.remove(&v.area);
                }
            }
        }
    }

    /// Those that somebody puts here most, then all by their apps.
    fn grid(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let l = all(false);
        let m = used();
        let mut most: Vec<(u64, &Fits)> = l.iter().filter_map(|f| m.get(&format!("{}/{}", f.app, f.kind)).map(|n| (*n, f))).collect();
        most.sort_by_key(|x| std::cmp::Reverse(x.0));
        most.truncate(8);
        let mut go = None;
        let mut row = |ui: &mut Ui, cx: &mut Cx, l: &[&Fits], of: bool| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for f in l {
                    let r = kit::tile(ui, &f.icon, &f.title, &format!("{}{}", if of { format!("{}. ", f.of) } else { String::new() }, f.about), f.hue, false, vec2(92.0, 74.0));
                    cx.drag(&r, || load(f));
                    if r.clicked() {
                        go = Some(((*f).clone(), How::Here));
                    }
                    if r.middle_clicked() {
                        go = Some(((*f).clone(), How::Behind));
                    }
                }
            });
        };
        flow::scroll_y(ui, ("grid", v.area), |ui| {
            if !most.is_empty() {
                ui.head("history", "Used most here");
                row(ui, cx, &most.iter().map(|x| x.1).collect::<Vec<_>>(), true);
            }
            let mut from = 0;
            while from < l.len() {
                let to = l[from..].iter().position(|f| f.app != l[from].app).map_or(l.len(), |n| from + n);
                ui.head(&core().of(&l[from].app, |m| m.icon.clone()).unwrap_or_default(), &l[from].of);
                row(ui, cx, &l[from..to].iter().collect::<Vec<_>>(), false);
                from = to;
            }
        });
        if let Some((f, how)) = go {
            self.put(cx, &f, how, v.area);
        }
    }

    /// Apps, their areas, and the sections of those.
    fn areas(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        v.first_row(ui, |ui| { Field::new(&mut self.tree).icon("search").faint("Search").clear().wide(ui.available_width()).show(ui); });
        let words: Vec<String> = self.tree.to_lowercase().split_whitespace().map(str::to_string).collect();
        let hit = |s: &str| { let s = s.to_lowercase(); words.iter().all(|w| s.contains(w)) };
        let l = all(true);
        let mut go = None;
        flow::scroll_y(ui, "tree", |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut leaf = |ui: &mut Ui, cx: &mut Cx, f: &Fits, deep: f32, more: Option<bool>| -> bool {
                let mut turned = false;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.add_space(deep * 16.0);
                    match more {
                        Some(open) => turned = ui.add(Btn::new("").icon(if open { "chevron-down" } else { "chevron-right" }).small().flat()).clicked(),
                        None => ui.add_space(20.0),
                    }
                    let r = ui.add(Btn::new(f.title.as_str()).icon(f.icon.as_str()).left().flat().wide(ui.available_width()).tint(th(ui).hue(f.hue)).tip(&f.about));
                    cx.drag(&r, || load(f));
                    if r.clicked() {
                        go = Some((f.clone(), How::Best));
                    }
                    if r.middle_clicked() {
                        go = Some((f.clone(), How::Behind));
                    }
                    pop::context_menu(&r, |ui| {
                        for (icon, text, how) in [("square-plus", "Open in a new tab", How::Tab), ("panel-right", "Open beside", How::Beside), ("panel-bottom", "Open below", How::Below), ("app-window", "Open in a new window", How::Window)] {
                            if pop::menu_item(ui, icon, text, "").clicked() {
                                go = Some((f.clone(), how));
                            }
                        }
                    });
                });
                turned
            };
            for m in core().apps.read().unwrap().clone() {
                let of: Vec<&Fits> = l.iter().filter(|f| f.app == m.name && (words.is_empty() || hit(&format!("{} {} {}", f.title, f.of, m.title)))).collect();
                if of.is_empty() {
                    continue;
                }
                let open = !words.is_empty() || self.open.contains(&m.name);
                let one = Fits { app: m.name.clone(), kind: String::new(), title: m.title.clone(), icon: m.icon.clone(), about: m.about.clone(), of: String::new(), hue: m.hue };
                if leaf(ui, cx, &one, 0.0, Some(open)) && !self.open.remove(&m.name) {
                    self.open.insert(m.name.clone());
                }
                if !open {
                    continue;
                }
                for f in of.iter().filter(|f| !f.kind.contains('/') || !words.is_empty() && !of.iter().any(|g| f.kind.starts_with(&format!("{}/", g.kind)))) {
                    let key = format!("{}/{}", f.app, f.kind);
                    let kids: Vec<&&Fits> = of.iter().filter(|g| g.kind.starts_with(&format!("{}/", f.kind))).collect();
                    let open = !words.is_empty() || self.open.contains(&key);
                    if leaf(ui, cx, f, 1.0, (!kids.is_empty()).then_some(open)) && !self.open.remove(&key) {
                        self.open.insert(key);
                    }
                    if open {
                        for g in kids {
                            leaf(ui, cx, g, 2.0, None);
                        }
                    }
                }
            }
        });
        if let Some((f, how)) = go {
            self.put(cx, &f, how, v.area);
        }
    }

    fn read(&mut self) {
        let l: Vec<(PathBuf, SystemTime)> = umodo_core::home::files(&folder(), &["uwork"], &[]).into_iter().map(|p| { let t = p.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH); (p, t) }).collect();
        if l.len() != self.saved.len() || l.iter().zip(&self.saved).any(|(a, b)| a.0 != b.0 || a.1 != b.1) {
            self.saved = l.into_iter().filter_map(|(p, t)| Some((p.clone(), t, File::<work::Work>::load(&p).ok()?.data))).collect();
            self.saved.sort_by(|a, b| umodo_formats::query::natural(&a.0.to_string_lossy(), &b.0.to_string_lossy()));
        }
    }

    fn arrangements(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.read();
        let t = th(ui);
        let mut gone = None;
        let mut over = None;
        flow::scroll_x(ui, "arrangements", |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (n, (p, _, w)) in self.saved.iter().enumerate() {
                    let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let (r, resp) = ui.allocate_exact_size(vec2(118.0, 82.0), Sense::click());
                    let hot = resp.hovered();
                    ui.painter().rect_filled(r, t.round_small(), if hot { t.c.raised_2 } else { t.c.raised });
                    let q = Rect::from_min_size(r.min + vec2(5.0, 5.0), vec2(r.width() - 10.0, r.height() - 26.0));
                    if let Some(a) = areas(w) {
                        tiles(ui, a, q);
                    }
                    let g = line(ui, &name, t.small(), t.c.text, r.width() - 10.0);
                    let x = r.center().x - g.size().x / 2.0;
                    put(ui.painter(), Rect::from_min_max(pos2(x, r.max.y - 20.0), r.max), g, t.c.text);
                    let mut l = vec![];
                    if let Some(a) = areas(w) {
                        names(a, &mut l);
                    }
                    let keys = if n < 4 { format!("\nEsc+F{}", n + 1) } else { String::new() };
                    let resp = resp.tip(&format!("{}{keys}", l.join(", ")));
                    if resp.clicked() {
                        cx.run("", "open-workspace", json!({"what": "app/omni", "name": name}));
                    }
                    pop::context_menu(&resp, |ui| {
                        if pop::menu_item(ui, "save", "Save this one here", "").clicked() {
                            over = Some(name.clone());
                        }
                        if pop::menu_item(ui, "pencil", "Give it another name", "").clicked() {
                            self.again = Some((p.clone(), name.clone()));
                        }
                        pop::menu_line(ui);
                        if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() {
                            gone = Some(p.clone());
                        }
                    });
                }
                let r = kit::tile(ui, "bookmark-plus", "Save this one", "Keeps the areas, their sizes and what is open in them", 35.0, false, vec2(92.0, 82.0));
                if r.clicked() {
                    self.name = Some((String::new(), false));
                }
                if self.saved.is_empty() {
                    ui.faint("Arrangements that you save are shown here, each as a small picture.");
                }
            });
        });
        if let Some(name) = over {
            cx.run("", "save-workspace", json!({"what": "app", "name": name}));
        }
        if let Some(p) = gone {
            let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            core().step(&format!("Deleting {name}"), &[p.clone()]);
            match core().sys.trash(&p) {
                Ok(_) => cx.undo_toast("trash-2", format!("{name} deleted"), "undo", Value::Null),
                Err(e) => cx.toast("circle-alert", e),
            }
        }
        if let Some((mut name, mut bare)) = self.name.take() {
            let ok = !name.trim().is_empty();
            let r = Pop::long("save arrangement", "bookmark-plus", "Save this arrangement").confirm(Some("Save")).can(ok).show(ui.ctx(), |ui| {
                let d = Field::new(&mut name).faint("Name").wide(260.0).focus(!ok).show(ui);
                toggle::check(ui, &mut bare, "Only the areas").on_hover_text("Without what is open in them");
                d.entered
            });
            let enter = r.inner && ok;
            match r.ended {
                None if !enter => self.name = Some((name, bare)),
                Some(pop::Ended::Left) => {}
                _ => cx.run("", "save-workspace", json!({"what": "app", "name": name.trim(), "bare": bare})),
            }
        }
        if let Some((p, mut name)) = self.again.take() {
            let ok = !name.trim().is_empty();
            let r = Pop::long("name arrangement", "pencil", "Another name").confirm(Some("Rename")).can(ok).show(ui.ctx(), |ui| Field::new(&mut name).faint("Name").wide(260.0).show(ui).entered);
            let enter = r.inner && ok;
            match r.ended {
                None if !enter => self.again = Some((p, name)),
                Some(pop::Ended::Left) => {}
                _ => if let Err(e) = core().rename_file(&p, &format!("{}.uwork", umodo_core::uses::clean(name.trim()))) {
                    cx.toast("circle-alert", e);
                },
            }
        }
        let _ = v;
    }
}

fn load(f: &Fits) -> Load {
    Load { kind: "area".into(), icon: f.icon.clone(), text: f.title.clone(), items: vec![format!("{}:{}", f.app, f.kind)], ..Default::default() }
}

impl App for Omni {
    fn manifest(&self) -> Manifest {
        Manifest {
            kind: AppKind::Core,
            areas: vec![AreaKind::new("empty", "Empty", "square-dashed", "Offers the areas of all apps")],
            sections: vec![Section::new("areas", "Areas", "panels-top-left", "All apps with their areas and sections, to be put here").fills(), Section::new("arrangements", "Arrangements", "layout-template", "Areas that belong together, as they were saved")],
            panels: vec![Panel::at(Edge::Left).with(Division::new(250.0, &["areas"])).closed(), Panel::at(Edge::Top).with(Division::new(112.0, &["arrangements"]))],
            commands: vec![Command::new("undo", "Take the last change back", "undo-2", &[]).quiet()],
            accepts: Accepts::Any,
            start: "empty".into(),
            tips: vec!["Any area of any app fits here, and so does a single section.".into(), "Esc+F1 to Esc+F4 open the first four arrangements.".into()],
            ..Manifest::new("omni", "Omni", "blocks", 262.0, "Puts areas of any apps side by side")
        }
    }

    fn close(&mut self, _: &mut Cx, area: Area) {
        self.find.remove(&area);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        if r.command != "undo" {
            return false;
        }
        if let Some(s) = core().go_back(false) {
            cx.toast("undo-2", s);
        }
        true
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        match v.section() {
            "areas" => self.areas(ui, cx, v),
            "arrangements" => self.arrangements(ui, cx, v),
            _ => self.empty(ui, cx, v),
        }
    }
}
