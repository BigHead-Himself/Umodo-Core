//! The Space Overview: everything in the space as a tree. It takes the place of a file explorer.

use super::{Idex, Surface};
use boxcore::file::{Doc, Form, file_name, free, name_of};
use boxcore::flat::OBJECT;
use boxcore::page::{Kind, Page};
use boxcore::space::{Sort, Space, by_name};
use egui::{FontId, Rect, ScrollArea, Sense, Ui, pos2, vec2};
use metalcore::*;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};
use umodo_core::core;
use umodo_formats::types::info::{Search, Seek};
use umodo_formats::types::work::Ui as Uis;
use umodo_sdk::*;

/// What can be shown packed or open: name, icon, what it opens.
const PACKS: [(&str, &str, &str); 6] = [
    ("Drawdoos", "pencil-line", "Each drawing of the space"),
    ("Staks", "layers", "The boxes of each stak"),
    ("Boxes", "square-stack", "What boxes show: pictures, tables, files"),
    ("Titles", "heading", "The titles in the texts"),
    ("Spaces", "shapes", "What is in the spaces inside of this one"),
    ("Content", "text", "The texts themselves"),
];
const DRAW: usize = 0;
const STAKS: usize = 1;
const BOXES: usize = 2;
const TITLES: usize = 3;
const SPACES: usize = 4;
const CONTENT: usize = 5;

/// Infos that can stand in columns: name, how wide.
const INFOS: [(&str, f32); 4] = [("Kind", 62.0), ("Size", 58.0), ("Changed", 74.0), ("Tags", 80.0)];

/// A page as the tree needs it, read once and kept until its file changes.
#[derive(Default)]
struct Seen {
    time: Option<SystemTime>,
    /// Of a page that is open: its version.
    live: Option<u64>,
    boxes: Vec<Bit>,
}

/// A box of a page.
#[derive(Clone, Default)]
struct Bit {
    id: Option<String>,
    level: u32,
    title: String,
    tags: Vec<String>,
    shows: Vec<(&'static str, String)>,
    titles: Vec<(u32, String)>,
    text: String,
}

/// A row of the tree.
#[derive(Clone, Default)]
struct Row {
    /// Who it is, while branches open and close.
    name: String,
    deep: usize,
    icon: &'static str,
    title: String,
    /// A piece of text with a match in the middle: how it is written.
    said: bool,
    path: PathBuf,
    id: Option<String>,
    kind: &'static str,
    size: Option<u64>,
    time: Option<SystemTime>,
    tags: String,
    /// It has something under it. True: and it shows.
    open: Option<bool>,
    space: bool,
}

pub(crate) struct Overview {
    find: String,
    open: [bool; 6],
    /// Branches that were opened or closed by hand.
    folds: BTreeMap<String, bool>,
    /// Only this one, and what is under it.
    pub solo: Option<String>,
    infos: [bool; 4],
    /// By which info: 0 is the order of the layers, 1 the name, then those above. And: backwards.
    sort: (usize, bool),
    seen: HashMap<PathBuf, Seen>,
    rows: Vec<Row>,
    has: [bool; 6],
    built: Option<(Instant, u64)>,
    /// Still something to read.
    more: bool,
    chosen: Option<String>,
    folder: Option<String>,
    saving: Option<(bool, String)>,
    kept: Option<(PathBuf, Instant, Vec<(PathBuf, Seek)>)>,
}

impl Default for Overview {
    fn default() -> Self {
        Overview {
            find: String::new(), open: [false, true, false, false, false, false], folds: BTreeMap::new(), solo: None, infos: [false; 4], sort: (0, false), seen: HashMap::new(), rows: vec![], has: [false; 6], built: None, more: false, chosen: None,
            folder: None, saving: None, kept: None,
        }
    }
}

fn bits(p: &Page) -> Vec<Bit> {
    let mut out = vec![];
    for b in p.boxes() {
        let mut x = Bit { id: p.blocks[b.own.start].line.id.clone(), level: b.level, title: p.blocks[b.own.start].text.text().replace(OBJECT, "").trim().to_string(), tags: p.blocks[b.own.start].line.tags.clone(), ..Default::default() };
        for l in &p.blocks[b.own.start + 1..b.own.end] {
            match l.kind {
                Kind::Title => x.titles.push((l.level(), l.text.text().trim().to_string())),
                Kind::Embed => {
                    let of = l.line.file.as_ref().and_then(|f| f.address()).unwrap_or("");
                    let t = if l.text.is_empty() { name_of(Path::new(of)) } else { l.text.text().to_string() };
                    x.shows.push((if l.line.ui.is_some() { "panels-top-left" } else { icon_of(Path::new(of)) }, t));
                }
                Kind::Table => x.shows.push(("table", "Table".into())),
                k if k.is_words() => {
                    let t = l.text.text().replace(OBJECT, "");
                    if !t.trim().is_empty() && x.text.len() < 100_000 {
                        if !x.text.is_empty() { x.text.push(' ') }
                        x.text.push_str(t.trim());
                    }
                }
                _ => {}
            }
            // Tags in the text count like those of the box.
            let mut at = 0;
            for (n, look) in l.text.runs() {
                if look.tag {
                    let t = l.text.slice(at..at + n).text().trim_start_matches('#').to_string();
                    if !t.is_empty() && !x.tags.contains(&t) { x.tags.push(t) }
                }
                at += n;
            }
        }
        out.push(x);
    }
    out
}

/// The icon of a kind of file.
fn icon_of(p: &Path) -> &'static str {
    match boxcore::file::ending(p).as_str() {
        "boxy" | "stak" => "file-text",
        "md" | "txt" => "notebook-text",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" => "image",
        "mp4" | "mkv" | "mov" | "webm" => "film",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" => "music",
        "csv" | "tsv" | "xlsx" | "xlsm" => "table",
        "draw" => "pencil-line",
        "py" | "rs" | "js" | "ts" | "ps1" | "sh" | "lua" => "file-code",
        "seek" => "search",
        "" => "folder",
        _ => "file",
    }
}

fn kind_of(p: &Path) -> &'static str {
    match boxcore::file::ending(p).as_str() {
        "stak" => "stak",
        "boxy" => "box",
        "md" => "note",
        "draw" => "drawdoo",
        "py" | "rs" | "js" | "ts" | "ps1" | "sh" | "lua" => "code",
        "csv" | "tsv" | "xlsx" | "xlsm" => "table",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" => "picture",
        "mp4" | "mkv" | "mov" | "webm" => "film",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" => "sound",
        "seek" => "search",
        _ => "file",
    }
}

fn say_size(n: u64) -> String {
    match n {
        0..1_000 => format!("{n} B"),
        1_000..1_000_000 => format!("{:.0} KB", n as f64 / 1e3),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}

/// Pieces of a text around the words that are looked for, at most a few.
fn pieces(text: &str, words: &[String]) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    if words.is_empty() {
        let n = c.len().min(150);
        return if n == 0 { vec![] } else { vec![format!("{}{}", c[..n].iter().collect::<String>(), if n < c.len() { "…" } else { "" })] };
    }
    // Letter by letter, so that places are the same in both.
    let low: Vec<char> = c.iter().map(|x| umodo_formats::fold::fold(&x.to_string()).chars().next().unwrap_or(*x)).collect();
    let word: Vec<char> = words[0].chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i + word.len() <= low.len() && out.len() < 4 {
        if low[i..i + word.len()] == word[..] {
            let (a, b) = (i.saturating_sub(40), (i + word.len() + 60).min(c.len()));
            out.push(format!("{}{}{}", if a > 0 { "…" } else { "" }, c[a..b].iter().collect::<String>().trim(), if b < c.len() { "…" } else { "" }));
            i = b;
        } else {
            i += 1;
        }
    }
    out
}

impl Idex {
    pub(super) fn overview(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let area = self.last.filter(|a| self.all.contains_key(a)).unwrap_or(v.area);
        let Some(root) = self.space_of(area) else {
            return show::nothing(ui, "folder-tree", "No space yet", "Write something, or open a page or a canvas: everything beside it shows here.");
        };
        let Ok(space) = self.space(&root) else { return };
        if space.borrow_mut().look(false) {
            self.over.built = None;
        }
        let here = match self.all.get(&area) {
            Some(Surface::Page(p)) => {
                let l = p.page.borrow();
                let id = p.view.active.and_then(|k| l.doc.page.get(k)).and_then(|b| b.line.id.clone());
                l.doc.path.clone().map(|p| (p, id))
            }
            Some(Surface::Canvas(b)) => b.view.active.as_deref().and_then(|n| b.view.item(n)).map(|i| (i.path.clone(), i.id.clone())),
            None => None,
        };
        let o = &mut self.over;
        let first = v.first_row(ui, |ui| {
            let mut hit = false;
            for (n, (name, icon, about)) in PACKS.iter().enumerate() {
                let has = o.has[n];
                let r = ui.only_if(has, |ui| {
                    let on = o.open[n];
                    ui.add(Btn::new("").icon(*icon).on(on).tip(if on { format!("Pack {name}") } else { format!("Open {name}\n{about}") }))
                });
                if !has {
                    r.on_disabled_hover_text(format!("{name}: there are none in this space"));
                } else if r.clicked() {
                    o.open[n] = !o.open[n];
                    hit = true;
                }
            }
            let m = ui.add(Btn::new("").icon("info").flat().arrow().tip("Which infos stand beside the names"));
            pop::menu(&m, |ui| {
                pop::menu_title(ui, "Infos");
                for (n, i) in INFOS.iter().enumerate() {
                    if pop::menu_check(ui, o.infos[n], i.0, "").clicked() { o.infos[n] = !o.infos[n] }
                }
                pop::menu_line(ui);
                pop::menu_title(ui, "Order");
                for (n, i) in [(0, "As the layers are"), (1, "Name"), (3, "Size"), (4, "Changed")] {
                    if pop::menu_check(ui, o.sort.0 == n, i, "").clicked() {
                        o.sort = if o.sort.0 == n { (n, !o.sort.1) } else { (n, n >= 3) };
                        hit = true;
                    }
                }
            });
            hit
        });
        if first {
            o.built = None;
        }
        let was = o.find.clone();
        Field::new(&mut o.find).faint("Search this space").icon("search").clear().wide(ui.available_width()).show(ui);
        if o.find != was {
            o.built = None;
        }
        if o.solo.is_some() && ui.add(Btn::new("Everything again").icon("list-filter").on(true).wide(ui.available_width()).tip("Only one branch is shown")).clicked() {
            o.solo = None;
            o.built = None;
        }
        self.strips(ui, cx, area, &root, here.clone());
        let o = &mut self.over;
        let mut new_box = false;
        ui.horizontal(|ui| {
            new_box = ui.btn("square-plus", "New Box", "In this space").clicked();
            if ui.btn("folder-plus", "New Folder", "An ordinary folder: what is in it stays on the canvas").clicked() {
                o.folder = Some(String::new());
            }
        });
        if let Some(n) = &mut o.folder {
            let f = Field::new(n).faint("Name of the folder").focus(true).wide(ui.available_width()).show(ui);
            if f.entered && let Some(n) = file_name(n) {
                let p = free(&root, &n, "");
                match std::fs::create_dir(&p) {
                    Ok(()) => core().step("New folder", &[p]),
                    Err(e) => cx.toast("folder-x", e.to_string()),
                }
                o.folder = None;
                o.built = None;
            } else if f.done {
                o.folder = None;
            }
        }
        if new_box {
            match self.all.get_mut(&area) {
                Some(Surface::Canvas(_)) => self.add(ui, cx, area, None, None),
                _ => cx.open("page", How::Tab, Some(area), json!({ "in": root })),
            }
        }
        self.build(ui, &space.borrow(), &here);
        self.rows(ui, cx, area, &here);
    }

    /// Saved searches of this space, and places to come back to. Each is a small file in the space.
    fn strips(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, root: &Path, here: Option<(PathBuf, Option<String>)>) {
        let dir = root.join("_space/idex");
        let o = &mut self.over;
        if o.kept.as_ref().is_none_or(|k| k.0 != dir || k.1.elapsed().as_secs() > 3) {
            let l = umodo_core::home::files(&dir, &["seek"], &[]).into_iter().filter_map(|p| umodo_formats::doc::File::<Seek>::load(&p).ok().map(|f| (p, f.data))).collect();
            o.kept = Some((dir.clone(), Instant::now(), l));
        }
        let all: Vec<(PathBuf, Seek)> = o.kept.as_ref().map(|k| k.2.clone()).unwrap_or_default();
        let find = |s: &Seek| s.search.as_ref().and_then(|s| s.find.clone()).unwrap_or_default();
        let mut go = None;
        for (hop, icon, title, tip) in [(false, "bookmark", "Seeks", "Saves this search, with what is open and what is packed"), (true, "rocket", "Hops", "Saves the page or box that is open now, to come back to it")] {
            let l: Vec<&(PathBuf, Seek)> = all.iter().filter(|s| find(&s.1).starts_with("path:") == hop).collect();
            let word = if l.is_empty() { String::new() } else { l.len().to_string() };
            nest(icon, title).id(("strip", title)).closed().info(&word).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                    for (p, s) in &l {
                        let r = ui.add(Btn::new(name_of(p)).on(!hop && find(s) == o.find && !o.find.is_empty()));
                        if r.clicked() {
                            if hop {
                                let f = find(s);
                                let (to, id) = f.trim_start_matches("path:").trim_matches('"').split_once('#').map_or((f.trim_start_matches("path:").trim_matches('"').to_string(), None), |(a, b)| (a.to_string(), Some(b.to_string())));
                                go = Some((root.join(to), id));
                            } else {
                                o.find = find(s);
                                if let Some(Uis::Area(a)) = &s.ui && let Some(open) = a.state.get("open").and_then(|v| v.as_array()) {
                                    for (n, x) in PACKS.iter().enumerate() { o.open[n] = open.iter().any(|v| v == x.0) }
                                }
                                o.built = None;
                            }
                        }
                        pop::context_menu(&r, |ui| if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() {
                            let _ = core().sys.trash(p);
                            o.kept = None;
                        });
                    }
                    let can = if hop { here.is_some() } else { !o.find.is_empty() };
                    ui.only_if(can, |ui| if ui.ico("plus", if can { tip } else if hop { "Open a page first" } else { "Search for something first" }).clicked() {
                        o.saving = Some((hop, if hop { here.as_ref().map(|h| name_of(&h.0)).unwrap_or_default() } else { o.find.clone() }));
                    });
                });
                if let Some((h, n)) = &mut o.saving && *h == hop {
                    let f = Field::new(n).faint("Name").focus(true).wide(ui.available_width()).show(ui);
                    if f.entered && let Some(name) = file_name(n) {
                        let mut s = Seek::default();
                        s.head.umodo = "seek/1".into();
                        let text = match (&here, hop) {
                            (Some((p, id)), true) => format!("path:\"{}{}\"", boxcore::space::rel(root, p), id.as_ref().map_or(String::new(), |i| format!("#{i}"))),
                            _ => o.find.clone(),
                        };
                        s.search = Some(Search { find: Some(text), ..Default::default() });
                        if !hop {
                            let mut a = umodo_formats::types::work::Area { app: Some("idex".into()), part: Some("overview".into()), ..Default::default() };
                            a.state.insert("open".into(), json!(PACKS.iter().enumerate().filter(|p| o.open[p.0]).map(|p| p.1.0).collect::<Vec<_>>()));
                            s.ui = Some(Uis::Area(Box::new(a)));
                        }
                        if let Err(e) = umodo_formats::doc::File::new(s).save(&free(&dir, &name, ".seek")) {
                            cx.toast("triangle-alert", e);
                        }
                        (o.saving, o.kept) = (None, None);
                    } else if f.done {
                        o.saving = None;
                    }
                }
            });
        }
        if let Some((p, id)) = go {
            self.go(cx, area, &p, &id.map_or(String::new(), |i| format!("box={i}")), false);
        }
    }

    /// Makes the rows anew if something has changed, a little at a time.
    fn build(&mut self, ui: &Ui, s: &Space, here: &Option<(PathBuf, Option<String>)>) {
        let live: HashMap<PathBuf, (boxcore::space::Shared, u64)> = self.docs.all().into_iter().filter_map(|d| { let x = d.try_borrow().ok().and_then(|l| l.doc.path.clone().map(|p| (p, l.doc.page.version))); x.map(|x| (x.0, (d, x.1))) }).collect();
        let mark = live.values().map(|l| l.1).fold(s.version, u64::wrapping_add);
        let o = &mut self.over;
        // While somebody types, it follows a little later.
        let wait = if o.find.is_empty() { 1.0 } else { 2.0 };
        if !o.more && o.built.is_some_and(|b| b.1 == mark || b.0.elapsed().as_secs_f32() < wait) {
            if o.built.is_some_and(|b| b.1 != mark) {
                ui.ctx().request_repaint_after_secs(wait);
            }
            return;
        }
        let begun = Instant::now();
        o.more = false;
        // What is under a stak or a box is read only if it shows.
        let words: Vec<String> = umodo_formats::fold::fold(&o.find).split_whitespace().map(str::to_string).collect();
        let look = o.open[TITLES] || o.open[BOXES] || o.open[CONTENT] || o.open[STAKS] || !words.is_empty();
        let mut spaces = vec![(s.root.clone(), s.entries.clone())];
        if o.open[SPACES] || !words.is_empty() {
            let mut n = 0;
            while n < spaces.len() && spaces.len() < 200 {
                for e in spaces[n].1.clone().iter().filter(|e| e.what == Sort::Space) {
                    if let Ok(x) = Space::open(&e.path) { spaces.push((e.path.clone(), x.entries)) }
                }
                n += 1;
            }
        }
        for e in spaces.iter().flat_map(|s| &s.1).filter(|e| e.what == Sort::Page) {
            let page = matches!(boxcore::file::ending(&e.path).as_str(), "stak" | "boxy" | "md" | "txt");
            if !look || !page && !o.open[CONTENT] || e.size > 2_000_000 {
                continue;
            }
            let now = live.get(&e.path);
            let old = o.seen.get(&e.path).is_none_or(|x| match now { Some(n) => x.live != Some(n.1), None => x.live.is_some() || x.time != e.time });
            if !old {
                continue;
            }
            if begun.elapsed().as_millis() > 12 {
                o.more = true;
                break;
            }
            let x = match now {
                Some((d, v)) => d.try_borrow().map(|l| Seen { time: e.time, live: Some(*v), boxes: if l.doc.form == Form::Shown { vec![] } else { bits(&l.doc.page) } }).unwrap_or_default(),
                None => Seen { time: e.time, live: None, boxes: Doc::open(&e.path).ok().filter(|d| d.form != Form::Shown).map(|d| bits(&d.page)).unwrap_or_default() },
            };
            o.seen.insert(e.path.clone(), x);
        }
        // Which buttons have something to open.
        let any = |f: &dyn Fn(&Bit) -> bool| o.seen.values().any(|x| x.boxes.iter().any(f));
        let all = &spaces[0].1;
        o.has = [
            all.iter().any(|e| kind_of(&e.path) == "drawdoo"),
            all.iter().any(|e| kind_of(&e.path) == "stak"),
            o.seen.is_empty() || any(&|b| !b.shows.is_empty()),
            o.seen.is_empty() || any(&|b| !b.titles.is_empty()),
            all.iter().any(|e| e.what == Sort::Space),
            o.seen.is_empty() || any(&|b| !b.text.is_empty()),
        ];
        let order: HashMap<String, usize> = s.canvas().things.good().enumerate().filter_map(|(n, t)| t.r#box.clone().map(|b| (b, n))).collect();
        let mut rows = vec![];
        put(o, &mut rows, &spaces, 0, 0, &order, &words);
        if let Some(solo) = &o.solo {
            match rows.iter().position(|r| r.name == *solo) {
                Some(i) => {
                    let d = rows[i].deep;
                    let end = rows[i + 1..].iter().position(|r| r.deep <= d).map_or(rows.len(), |n| i + 1 + n);
                    rows = rows.drain(i..end).map(|mut r| { r.deep -= d; r }).collect();
                }
                None => o.solo = None,
            }
        }
        // The one that is open is in sight.
        if let Some((p, id)) = here {
            o.chosen = rows.iter().find(|r| r.path == *p && r.id == *id && !r.said).or_else(|| rows.iter().find(|r| r.path == *p)).map(|r| r.name.clone());
        }
        o.rows = rows;
        o.built = Some((Instant::now(), mark));
        if o.more {
            ui.ctx().request_repaint();
        }
    }

    fn rows(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, here: &Option<(PathBuf, Option<String>)>) {
        let t = th(ui);
        let o = &mut self.over;
        let high = 22.0;
        let now = cx.now();
        let beside: f32 = INFOS.iter().enumerate().filter(|i| o.infos[i.0]).map(|i| i.1.1).sum();
        if beside > 0.0 {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            let mut x = r.max.x - beside;
            for (_, i) in INFOS.iter().enumerate().filter(|i| o.infos[i.0]) {
                ui.painter().text(pos2(x + 4.0, r.center().y), egui::Align2::LEFT_CENTER, i.0, FontId::proportional(t.size.small), t.c.faint);
                x += i.1;
            }
        }
        if o.rows.is_empty() {
            return show::nothing(ui, "folder-open", if o.find.is_empty() { "This space is empty" } else { "Nothing like that here" }, "");
        }
        if let Some((p, id)) = here {
            // Only when another one was opened.
            if !o.rows.iter().any(|r| Some(&r.name) == o.chosen.as_ref() && r.path == *p && r.id == *id) {
                o.chosen = o.rows.iter().find(|r| r.path == *p && r.id == *id && !r.said).or_else(|| o.rows.iter().find(|r| r.path == *p)).map(|r| r.name.clone());
            }
        }
        let mut go = None;
        let mut fold = None;
        let mut solo = None;
        ScrollArea::vertical().id_salt("space overview").auto_shrink([false, false]).show_rows(ui, high, o.rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for n in range {
                let row = &o.rows[n];
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::click_and_drag());
                metalcore::fingers::held_first(&resp);
                let on = o.chosen.as_ref() == Some(&row.name);
                if on || resp.hovered() {
                    ui.painter().rect_filled(r.shrink2(vec2(1.0, 1.0)), 4.0, if on { t.c.hover } else { t.c.row_hover });
                }
                let x = r.min.x + 4.0 + row.deep as f32 * 13.0;
                for d in 0..row.deep {
                    let x = r.min.x + 10.0 + d as f32 * 13.0;
                    ui.painter().vline(x, r.y_range(), egui::Stroke::new(1.0, t.c.border.gamma_multiply(0.5)));
                }
                let mut left = x + 14.0;
                if let Some(open) = row.open {
                    let a = Rect::from_center_size(pos2(x + 6.0, r.center().y), vec2(14.0, high));
                    crate::kit::icon(ui, a.shrink2(vec2(1.0, (high - 12.0) / 2.0)), if open { "chevron-down" } else { "chevron-right" }, t.c.faint);
                    if ui.interact(a, resp.id.with("fold"), Sense::click()).clicked() {
                        fold = Some((row.name.clone(), !open));
                    }
                }
                let c = if row.said { t.c.faint } else if on { t.c.text_strong } else { t.c.text };
                if !row.said {
                    crate::kit::icon(ui, Rect::from_center_size(pos2(left + 7.0, r.center().y), vec2(14.0, 14.0)), row.icon, if row.space { t.c.accent } else { t.c.faint });
                    left += 19.0;
                }
                let over = resp.hovered() || resp.contains_pointer();
                let right = r.max.x - beside - if over && row.open.is_some() { 20.0 } else { 2.0 };
                let g = ui.painter().layout_job({
                    let mut j = egui::text::LayoutJob::simple_singleline(row.title.clone(), FontId::proportional(if row.said { t.size.small } else { t.size.text }), c);
                    j.wrap = egui::text::TextWrapping::truncate_at_width((right - left).max(10.0));
                    j
                });
                let cut = g.elided;
                ui.painter().galley(pos2(left, r.center().y - g.size().y / 2.0), g, c);
                let mut x = r.max.x - beside;
                for (n, i) in INFOS.iter().enumerate().filter(|i| o.infos[i.0]) {
                    let s = match n {
                        0 => row.kind.to_string(),
                        1 => row.size.map_or(String::new(), say_size),
                        2 => row.time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(String::new(), |d| umodo_core::ago(d.as_micros() as i64, &now)),
                        _ => row.tags.clone(),
                    };
                    let mut j = egui::text::LayoutJob::simple_singleline(s, FontId::proportional(t.size.small), t.c.faint);
                    j.wrap = egui::text::TextWrapping::truncate_at_width(i.1 - 6.0);
                    let g = ui.painter().layout_job(j);
                    ui.painter().galley(pos2(x + 4.0, r.center().y - g.size().y / 2.0), g, t.c.faint);
                    x += i.1;
                }
                if over && row.open.is_some() {
                    let b = Rect::from_center_size(pos2(r.max.x - beside - 11.0, r.center().y), vec2(16.0, 16.0));
                    let s = ui.interact(b, resp.id.with("solo"), Sense::click());
                    let on = o.solo.as_ref() == Some(&row.name);
                    ui.painter().rect_filled(b, 3.0, if on { t.c.accent } else if s.hovered() { t.c.hover } else { t.c.inset });
                    ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "S", FontId::proportional(10.0), t.c.text_strong);
                    if s.clicked() {
                        solo = Some(if on { None } else { Some(row.name.clone()) });
                    }
                    s.tip("Solo: only this, and what is under it");
                }
                if resp.clicked() {
                    go = Some((row.clone(), ui.input(|i| i.modifiers.ctrl)));
                }
                cx.drag(&resp, || Load { kind: "files".into(), icon: row.icon.into(), text: row.title.clone(), items: vec![row.path.to_string_lossy().into()], ..Default::default() });
                if cut {
                    resp.tip(&row.title);
                }
            }
        });
        if let Some((n, open)) = fold {
            o.folds.insert(n, open);
            o.built = None;
        }
        if let Some(s) = solo {
            o.solo = s;
            o.built = None;
        }
        if let Some((row, other)) = go {
            o.chosen = Some(row.name.clone());
            let part = row.id.as_ref().map_or(String::new(), |i| format!("box={i}"));
            if row.space {
                return cx.open("canvas", How::Best, Some(area), json!({ "path": row.path }));
            }
            let canvas = self.board(area).is_some();
            match (canvas, other) {
                // The other surface.
                (true, true) => cx.say(Say::Become { area, kind: "page".into(), state: json!({ "path": row.path, "part": part }) }),
                (false, true) => cx.say(Say::Become { area, kind: "canvas".into(), state: json!({ "path": Space::of(&row.path), "show": row.path, "box": row.id }) }),
                _ if self.all.contains_key(&area) => self.go(cx, area, &row.path, &part, false),
                _ => cx.open("page", How::Best, None, json!({ "path": row.path, "part": part })),
            }
        }
    }
}

/// The rows of one space, with those of the spaces in it.
fn put(o: &Overview, out: &mut Vec<Row>, all: &[(PathBuf, Vec<boxcore::space::Entry>)], n: usize, deep: usize, order: &HashMap<String, usize>, words: &[String]) {
    let (root, l) = &all[n];
    let mut l: Vec<&boxcore::space::Entry> = l.iter().filter(|e| !o.open[DRAW] || kind_of(&e.path) != "never").collect();
    let title = |e: &boxcore::space::Entry| name_of(&e.path);
    match o.sort.0 {
        0 => l.sort_by_key(|e| std::cmp::Reverse(order.get(&e.name).copied().map_or(0, |n| n + 1))),
        3 => l.sort_by_key(|e| e.size),
        4 => l.sort_by_key(|e| e.time),
        _ => l.sort_by(|a, b| by_name(&title(a), &title(b))),
    }
    if o.sort.1 {
        l.reverse();
    }
    // Ordinary folders are branches, before everything else.
    let mut folders: Vec<String> = vec![];
    for e in &l {
        let mut at = e.name.as_str();
        if e.name.ends_with("/_.stak") || e.name.ends_with("/_.boxy") {
            at = e.name.rsplit_once('/').unwrap().0;
        }
        while let Some((d, _)) = at.rsplit_once('/') {
            if !folders.iter().any(|f| f == d) { folders.push(d.into()) }
            at = d;
        }
    }
    folders.sort_by(|a, b| by_name(a, b));
    let ctx = In { o, all, order, words, root };
    level(&ctx, out, &l, &folders, "", deep);
}

struct In<'a> {
    o: &'a Overview,
    all: &'a [(PathBuf, Vec<boxcore::space::Entry>)],
    order: &'a HashMap<String, usize>,
    words: &'a [String],
    root: &'a Path,
}

fn folder_of(name: &str) -> &str {
    let n = name.strip_suffix("/_.stak").or(name.strip_suffix("/_.boxy")).unwrap_or(name);
    n.rsplit_once('/').map_or("", |x| x.0)
}

fn level(c: &In, out: &mut Vec<Row>, l: &[&boxcore::space::Entry], folders: &[String], at: &str, deep: usize) {
    let o = c.o;
    let has = |s: &str| { let s = umodo_formats::fold::fold(s); c.words.iter().all(|w| s.contains(w.as_str())) };
    let find = !c.words.is_empty();
    for f in folders.iter().filter(|f| f.rsplit_once('/').map_or("", |x| x.0) == at) {
        let name = format!("{}|{f}", c.root.display());
        let open = find || o.folds.get(&name).copied().unwrap_or(true);
        let n = out.len();
        out.push(Row { name, deep, icon: "folder", title: f.rsplit('/').next().unwrap_or(f).into(), path: c.root.join(f), kind: "folder", open: Some(open), ..Default::default() });
        if open {
            level(c, out, l, folders, f, deep + 1);
        }
        if find && out.len() == n + 1 {
            out.pop();
        }
    }
    for e in l.iter().filter(|e| folder_of(&e.name) == at) {
        let name = e.path.to_string_lossy().into_owned();
        let base = Row { name: name.clone(), deep, title: name_of(&e.path), path: e.path.clone(), size: Some(e.size), time: e.time, ..Default::default() };
        let start = out.len();
        if e.what == Sort::Space {
            let below = c.all.iter().position(|s| s.0 == e.path);
            let open = below.is_some() && (find || o.folds.get(&name).copied().unwrap_or(true));
            let hit = has(&base.title);
            out.push(Row { icon: "shapes", kind: "space", size: None, space: true, open: o.open[SPACES].then_some(open), ..base });
            if let Some(n) = below.filter(|_| open) {
                put(o, out, c.all, n, deep + 1, c.order, c.words);
            }
            if find && !hit && out.len() == start + 1 { out.pop(); }
            continue;
        }
        let kind = kind_of(&e.path);
        let none = vec![];
        let boxes = o.seen.get(&e.path).map_or(&none, |s| &s.boxes);
        let one = boxes.len() < 2;
        let tags = boxes.first().map(|b| b.tags.join(" ")).unwrap_or_default();
        out.push(Row { icon: if kind == "stak" { "layers" } else { icon_of(&e.path) }, kind, tags, ..base });
        let hit = has(&out[start].title) || has(&out[start].tags);
        // Titles and texts that belong to the whole of a packed stak.
        let mut opens = false;
        let open = find || o.folds.get(&name).copied().unwrap_or(true);
        let boxed = kind == "stak" && !one && (o.open[STAKS] || find);
        // Where the parents of each depth are shut.
        let mut shut: Option<u32> = None;
        for (i, b) in boxes.iter().enumerate() {
            if i > 0 && boxed {
                if shut.is_some_and(|s| b.level > s) { continue }
                shut = None;
            }
            let (row, mut d) = if i == 0 || !boxed { (start, deep + 1) } else {
                opens = true;
                if !open { break }
                let n = format!("{name}#{}", b.id.clone().unwrap_or_else(|| i.to_string()));
                let d = deep + b.level.max(1) as usize;
                let kids = boxes.get(i + 1).is_some_and(|x| x.level > b.level) || o.open[BOXES] && !b.shows.is_empty() || o.open[TITLES] && !b.titles.is_empty();
                let up = kids.then(|| find || o.folds.get(&n).copied().unwrap_or(true));
                out.push(Row { name: n, deep: d, icon: "square", title: if b.title.is_empty() { pieces(&b.text, &[]).first().map_or("Box".into(), |p| p.chars().take(40).collect()) } else { b.title.clone() }, path: e.path.clone(), id: b.id.clone(), kind: "box", tags: b.tags.join(" "), open: up, ..Default::default() });
                if up == Some(false) { shut = Some(b.level); }
                (out.len() - 1, d + 1)
            };
            let below = |out: &mut Vec<Row>, r: Row| if !find || r.said || has(&r.title) { out.push(r) };
            let had = out.len();
            let is_open = open && shut.is_none();
            if o.open[BOXES] && !b.shows.is_empty() && !(kind == "file" || kind == "picture") {
                opens = true;
                if is_open {
                    for (n, s) in b.shows.iter().enumerate() {
                        below(out, Row { name: format!("{name}#{i}:{n}"), deep: d, icon: s.0, title: s.1.clone(), path: e.path.clone(), id: b.id.clone(), kind: "embed", ..Default::default() });
                    }
                }
            }
            if o.open[TITLES] && !b.titles.is_empty() {
                opens = true;
                if is_open {
                    for (n, s) in b.titles.iter().enumerate() {
                        below(out, Row { name: format!("{name}#{i}t{n}"), deep: d + s.0.saturating_sub(1) as usize, icon: "heading", title: s.1.clone(), path: e.path.clone(), id: b.id.clone(), kind: "title", ..Default::default() });
                    }
                    d += 1;
                }
            }
            if (o.open[CONTENT] || find) && !b.text.is_empty() {
                let l = pieces(&b.text, c.words);
                opens |= !l.is_empty();
                if is_open {
                    for (n, s) in l.into_iter().enumerate() {
                        below(out, Row { name: format!("{name}#{i}c{n}"), deep: d, title: s, said: true, path: e.path.clone(), id: b.id.clone(), kind: "text", ..Default::default() });
                    }
                }
            }
            // While something is searched, a box without it goes away.
            if find && row != start && out.len() == had && !has(&b.title) && !has(&b.tags.join(" ")) && !boxes.get(i + 1).is_some_and(|x| x.level > b.level) {
                out.truncate(row);
            }
        }
        if opens {
            out[start].open = Some(open);
        }
        if find && !hit && out.len() == start + 1 {
            out.pop();
        }
    }
}
