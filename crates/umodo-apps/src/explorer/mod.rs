//! Explorer: all files of this computer and everything else that Umodo knows, found while one types.

pub(crate) mod files;
mod things;

use crate::code;
use egui::{Sense, Ui, pos2, vec2};
use files::{All, is_file_kind, kind_of};
use metalcore::widgets::draw::{line, put};
use metalcore::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use umodo_core::sys::Clip;
use umodo_core::{core, index};
use umodo_explore::*;
use umodo_formats::types::info::ViewKind;
use umodo_host::*;

/// What is in a file, for the preview.
#[derive(Clone, Default)]
enum Inside {
    #[default]
    Waiting,
    Text(String, String),
    /// How many folders and files, and the first of them.
    Folder(usize, usize, Vec<(String, bool)>),
    Nothing,
}

/// What was looked into: when each was changed, and what is in it.
type Seen = Arc<Mutex<HashMap<String, (String, Inside)>>>;

const MOST: usize = 64 << 10;

fn look_into(path: &str, folder: bool) -> Inside {
    let p = index::path(path);
    if folder {
        let mut l: Vec<(String, bool)> = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().is_dir())).collect();
        l.sort_by_key(|x| (!x.1, x.0.to_lowercase()));
        let folders = l.iter().filter(|x| x.1).count();
        let files = l.len() - folders;
        l.truncate(200);
        return Inside::Folder(folders, files, l);
    }
    #[cfg(windows)]
    if umodo_core::os::win::is_offline(&p) {
        return Inside::Nothing;
    }
    let read = || -> std::io::Result<Vec<u8>> {
        use std::io::Read;
        let mut b = vec![];
        std::fs::File::open(&p)?.take(MOST as u64).read_to_end(&mut b)?;
        Ok(b)
    };
    let Ok(b) = read() else { return Inside::Nothing };
    // Text has no zeros in it.
    if b.is_empty() || b.contains(&0) {
        return Inside::Nothing;
    }
    let s = String::from_utf8_lossy(&b).replace("\r\n", "\n").replace('\r', "\n");
    if s.chars().take(2000).filter(|c| *c == '\u{fffd}').count() > 20 {
        return Inside::Nothing;
    }
    Inside::Text(s.trim_start_matches('\u{feff}').to_string(), p.extension().unwrap_or_default().to_string_lossy().to_lowercase())
}

/// Draws what is in a file. False: a picture or an icon says as much.
fn draw(ui: &mut Ui, i: &Item, seen: &Seen, w: &Waker) -> bool {
    if i.picture.is_some() || !(is_file_kind(&i.kind)) {
        return false;
    }
    let mark = format!("{}{}", i.text("modified"), i.infos.get("size").map(Value::to_string).unwrap_or_default());
    let now = {
        let mut m = seen.lock().unwrap();
        match m.get(&i.id) {
            Some((k, x)) if *k == mark => x.clone(),
            old => {
                let old = old.map_or(Inside::Waiting, |o| o.1.clone());
                if m.len() > 100 {
                    m.clear();
                }
                m.insert(i.id.clone(), (mark.clone(), old.clone()));
                let (seen, w, id, folder) = (seen.clone(), w.clone(), i.id.clone(), i.folder);
                std::thread::spawn(move || {
                    let x = look_into(&id, folder);
                    seen.lock().unwrap().insert(id, (mark, x));
                    w.wake();
                });
                old
            }
        }
    };
    let t = th(ui);
    let wide = ui.available_width();
    let high = ui.available_height().max(60.0);
    match now {
        Inside::Waiting | Inside::Nothing => return false,
        Inside::Text(s, ext) => {
            egui::Frame::new().fill(t.c.inset).corner_radius(t.round_small()).inner_margin(6.0).show(ui, |ui| {
                egui::ScrollArea::both().id_salt(("inside", &i.id)).max_height(high).min_scrolled_height(high).auto_shrink([false, true]).show(ui, |ui| {
                    if ext == "md" {
                        ui.set_max_width(wide - 20.0);
                        ui.md(&s);
                    } else {
                        let job = code::colored(&t, &t.mono(), &s, code::lang(&ext), f32::INFINITY);
                        let g = ui.ctx().fonts_mut(|f| f.layout_job(job));
                        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(r.min, g, t.c.text);
                    }
                });
            });
        }
        Inside::Folder(folders, files, l) => {
            let n = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
            ui.faint(&match (folders, files) { (0, 0) => "Empty".into(), (0, f) => n(f, "file"), (d, 0) => n(d, "folder"), (d, f) => format!("{}, {}", n(d, "folder"), n(f, "file")) });
            let row = t.row() * 0.86;
            egui::ScrollArea::vertical().id_salt(("inside", &i.id)).max_height(high).auto_shrink([false, true]).show_rows(ui, row, l.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (name, folder) in &l[range] {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), row), Sense::hover());
                    let k = kind_of(name, *folder);
                    let f = files::FILES.iter().find(|f| f.0 == k).unwrap();
                    icons::paint(ui.painter(), pos2(r.min.x + 9.0, r.center().y), f.2, 13.0, if f.3 >= 0.0 { t.hue(f.3) } else { t.c.muted });
                    let g = line(ui, name, t.small(), t.c.text, r.width() - 24.0);
                    put(ui.painter(), r.with_min_x(r.min.x + 21.0), g, t.c.text);
                }
            });
        }
    }
    true
}

pub struct ExplorerApp {
    all: All,
    ex: Explores,
    waker: Rc<RefCell<Option<Waker>>>,
    /// Files that were cut, until they are pasted.
    cut: Vec<PathBuf>,
    /// What came of work on files, for the window that is told of it.
    done: Arc<Mutex<Vec<Done>>>,
    /// The folder of an area, and whether nothing can be changed in it.
    fixed: HashMap<Area, (String, bool)>,
    /// What the areas with nothing but a preview follow.
    previews: HashMap<Area, Follow>,
}

struct Done {
    area: Area,
    icon: &'static str,
    say: String,
    /// What to select once the index knows it.
    pick: Option<String>,
    rename: bool,
}

/// Something to be done as soon as the index has heard of a file.
struct Wait {
    area: Area,
    id: String,
    rename: bool,
    until: std::time::Instant,
}

impl Default for ExplorerApp {
    fn default() -> Self {
        let all = All::default();
        let seen = Seen::default();
        let waker: Rc<RefCell<Option<Waker>>> = Default::default();
        let (from, s, w) = (all.clone(), seen, waker.clone());
        let ex = Explores::new(&["contents"], move |_, shelf, pics| {
            let mut e = Explorer::new(Box::new(from.clone()), shelf, pics);
            e.new = Some(("New folder".into(), "A folder in the one that is shown".into()));
            // Things of apps can be files too.
            let types = core().types();
            let files: Vec<&str> = files::FILES.iter().map(|f| f.0).chain(types.iter().filter(|t| t.1.files).map(|t| &*t.1.name)).collect();
            e.actions = vec![
                Action::new("show", "folder-search", "Show in the system's explorer", "Ctrl+Shift+E").only(&files),
                Action::new("system", "external-link", "Open with the system's program", "Shift+Enter").only(&files),
                Action::new("go", "folder-symlink", "Go to its folder", "G").only(&files),
                Action::new("new-file", "file-plus", "New text file", "Ctrl+Shift+N").only(&files),
            ];
            e.nothing = ("Nothing here".into(), "This folder is empty.".into());
            e.folders = true;
            e.one_level = true;
            let (s, w) = (s.clone(), w.clone());
            e.sounds = Some(Rc::new(|i| matches!(i.kind.as_str(), "audio" | "video").then(|| PathBuf::from(&i.id))));
            e.look = Some(Rc::new(move |ui, i| match &*w.borrow() { Some(w) => draw(ui, i, &s, w), None => false }));
            e
        });
        ExplorerApp { all, ex, waker, cut: vec![], done: Default::default(), fixed: Default::default(), previews: Default::default() }
    }
}

thread_local! {
    static WAITS: RefCell<Vec<Wait>> = const { RefCell::new(vec![]) };
}

fn seeks() -> Vec<Saved> {
    vec![
        Saved::new("Recent", "history", ViewKind::Table, "@file dm:last30days", "modified;folder;size;rating;tags").about("What was changed last, on all disks").sort("-modified").group("modified by day desc"),
        Saved::new("All files", "hard-drive", ViewKind::Table, "@file", "folder;size;modified").about("Every file of this computer, by name"),
        Saved::new("Pictures", "image", ViewKind::Bricks, "@image", "size;modified").about("All pictures, the newest first").sort("-modified").size(120.0),
        Saved::new("Sound", "music", ViewKind::Table, "@audio", "artist;album;length;rating;folder").about("Music and other sound").sort("artist; album; track"),
        Saved::new("Videos", "film", ViewKind::Table, "@video", "length;width;height;size;modified;folder").sort("-modified"),
        Saved::new("Documents", "file-text", ViewKind::Table, "<@document | @note>", "modified;size;folder;tags").sort("-modified"),
        Saved::new("Large files", "weight", ViewKind::Treemap, "@file size:>1mb count:300", "size;folder").about("What takes the most room").sort("-size").axes("", "size").color("kind"),
        Saved::new("Rated", "star", ViewKind::Table, "rating:*", "rating;kind;tags;folder").about("Everything that has stars").sort("-rating"),
        Saved::new("Tags", "tag", ViewKind::Table, "@tag", "count").about("All tags, with how many things have them").sort("-count"),
    ]
}

impl ExplorerApp {
    fn say(&self, cx: &mut Cx, r: Result<String, String>) {
        match r {
            Ok(s) if s.is_empty() => {}
            Ok(s) => cx.toast("check", s),
            Err(e) => cx.toast("circle-alert", e),
        }
    }

    /// The folder that something new goes to.
    fn folder(&mut self, area: Area) -> Option<PathBuf> {
        let e = self.ex.get(area)?;
        (e.ask.tree == Tree::Folders && !e.ask.at.is_empty()).then(|| index::path(&e.ask.at)).or_else(|| e.active.as_ref().filter(|i| is_file_kind(&i.kind)).map(|i| index::path(&i.at))).filter(|p| p.is_dir())
    }

    /// Does something with files in another thread, because it can take long.
    fn work(&self, cx: &Cx, area: Area, icon: &'static str, f: impl FnOnce() -> Result<(String, Option<PathBuf>, bool), String> + Send + 'static) {
        let (done, w) = (self.done.clone(), cx.waker.clone());
        std::thread::spawn(move || {
            let d = match f() {
                Ok((say, pick, rename)) => Done { area, icon, say, pick: pick.map(|p| p.to_string_lossy().replace('\\', "/")), rename },
                Err(e) => Done { area, icon: "circle-alert", say: e, pick: None, rename: false },
            };
            done.lock().unwrap().push(d);
            w.wake();
        });
    }

    fn put(&mut self, cx: &mut Cx, area: Area, l: Vec<PathBuf>, to: PathBuf, copy: bool) {
        self.work(cx, area, if copy { "copy" } else { "folder-input" }, move || {
            let n = l.len();
            let new = if copy { core().copy_files(&l, &to)? } else { core().move_files(&l, &to)? };
            let what = if n == 1 { l[0].file_name().unwrap_or_default().to_string_lossy().into_owned() } else { format!("{n} things") };
            let at = to.file_name().map_or(to.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
            Ok((format!("{what} {} to {at}", if copy { "copied" } else { "moved" }), new.into_iter().next(), false))
        });
    }

    fn open(&mut self, cx: &mut Cx, area: Area, i: &Item, how: How) {
        let of = things::app_of(&i.kind);
        if let Some(d) = i.id.strip_prefix("value/") {
            // An info: everything that has this value.
            let (k, v) = d.split_once('/').unwrap_or((d, ""));
            let find = match k { "tag" => format!("#\"{}\"", v.trim_start_matches('#')), "kind" => format!("@{v}"), "info" => format!("{v}:*"), k => format!("{k}:=\"{v}\"") };
            let Some(e) = self.list(area) else { return cx.open("contents", how, Some(area), json!({ "seek": {}, "find": find })) };
            e.ask = Ask { find, ..Default::default() };
            e.view_mut().r#as = Some(ViewKind::Table);
            e.view_mut().sort = vec![];
            e.seek.show = vec![];
            cx.changed(area);
        } else if let Some(app) = of {
            let rest = i.id.split_once('/').map_or("", |x| x.1).to_string();
            let (app, kind, state) = match i.kind.as_str() {
                "app" => (rest, String::new(), Value::Null),
                "menu" => (app.into(), "editor".into(), json!({"menu": i.id})),
                "doo" | "group" => (app.into(), "code".into(), json!({"doo": i.id})),
                "theme" => (app.into(), "explore".into(), json!({"name": rest})),
                "setting" => (app.into(), "main".into(), json!({"setting": rest})),
                "plugin" => (app.into(), "explore".into(), json!({"name": rest})),
                "context" => (app.into(), "explore".into(), json!({"search": format!("contexts:\"{rest}\"")})),
                _ => (app.into(), "explore".into(), json!({"active": i.id})),
            };
            cx.open_in(&app, &kind, how, Some(area), state);
        } else if i.folder {
            if how == How::Best && let Some(e) = self.list(area) {
                if matches!(e.ask.kind.as_str(), "" | "folder" | "disk") {
                    e.any_kind();
                }
                e.ask.find.clear();
                e.go_in(Tree::Folders, &i.id);
                cx.changed(area);
            } else {
                cx.open("contents", how, Some(area), json!({"path": i.id}));
            }
        } else if is_file_kind(&i.kind) {
            let r = core().open_any(&i.id).map(|_| String::new());
            self.say(cx, r);
        }
    }

    /// Where a thing is, if it is a file or a folder.
    fn path(&self, kind: &str, id: &str) -> Option<PathBuf> {
        let of_app = id.starts_with('@');
        let p = if of_app { self.all.0.borrow().now(|f| f.file_of(id)) } else { is_file_kind(kind).then(|| id.to_string()) };
        p.map(|p| index::path(&p))
    }

    fn act(&mut self, cx: &mut Cx, area: Area, what: &str, l: Vec<Item>) {
        let paths: Vec<PathBuf> = l.iter().filter_map(|i| self.path(&i.kind, &i.id)).collect();
        if paths.is_empty() && !matches!(what, "new" | "new-file" | "paste") {
            if let Some(i) = l.first() {
                cx.toast("info", format!("{} are changed in their own app", files::FILES.iter().map(|f| (f.0, f.1)).chain(things::KINDS.iter().map(|k| (k.0, k.1))).find(|k| k.0 == i.kind).map_or("These", |k| k.1)));
            }
            return;
        }
        match what {
            "new" | "new-file" => {
                let Some(to) = self.folder(area) else {
                    cx.toast("folder", "Go to a folder first: a new one needs a place");
                    return;
                };
                let file = what == "new-file";
                self.work(cx, area, "folder-plus", move || {
                    let p = if file { core().make_file(&to, "New file", ".txt")? } else { core().make_folder(&to, "New folder")? };
                    Ok((String::new(), Some(p), true))
                });
            }
            "duplicate" => self.work(cx, area, "copy-plus", move || core().duplicate_files(&paths).map(|l| (String::new(), l.into_iter().next(), false))),
            "delete" => self.work(cx, area, "trash-2", move || {
                for p in &paths {
                    core().sys.trash(p)?;
                }
                Ok((if paths.len() == 1 { format!("{} is in the trash", paths[0].file_name().unwrap_or_default().to_string_lossy()) } else { format!("{} things are in the trash", paths.len()) }, None, false))
            }),
            "copy" | "cut" => {
                let n = paths.len();
                self.cut = if what == "cut" { paths.clone() } else { vec![] };
                let r = core().sys.copy(&Clip { files: paths, ..Default::default() }).map(|_| format!("{} {}", if n == 1 { "One file".to_string() } else { format!("{n} files") }, if what == "cut" { "cut" } else { "copied" }));
                self.say(cx, r);
            }
            "paste" => {
                let files = core().sys.clip().map(|c| c.files).unwrap_or_default();
                match self.folder(area) {
                    Some(to) if !files.is_empty() => {
                        let cut = !self.cut.is_empty() && self.cut == files;
                        self.cut.clear();
                        self.put(cx, area, files, to, !cut);
                    }
                    Some(_) => cx.toast("clipboard", "There are no files on the clipboard"),
                    None => cx.toast("folder", "Go to a folder first"),
                }
            }
            "show" => { let r = core().sys.show(&paths[0]).map(|_| String::new()); self.say(cx, r) }
            "system" => for p in paths.iter().take(12) { let r = core().sys.open(&p.to_string_lossy()).map(|_| String::new()); self.say(cx, r) },
            "go" => {
                let id = paths[0].to_string_lossy().replace('\\', "/");
                let at = index::split(&id).0.to_string();
                let Some(e) = self.list(area) else { return cx.open("contents", How::Best, Some(area), json!({ "path": id })) };
                e.ask.find.clear();
                e.any_kind();
                e.go_in(Tree::Folders, &at);
                e.pick(&id);
                cx.changed(area);
            }
            _ => {}
        }
    }

    fn set(&mut self, cx: &mut Cx, area: Area, ids: Vec<String>, info: &str, v: Value) {
        if info == "title" {
            let (Some(p), Some(name)) = (ids.first().map(|i| index::path(i)), v.as_str().map(str::to_string)) else { return };
            self.work(cx, area, "pencil", move || core().rename_file(&p, &name).map(|p| (String::new(), Some(p), false)));
            return;
        }
        let none = umodo_core::finds::is_none(info, &v);
        let r = core().say_about(&ids, if info == "tags" { "tag" } else { info }, (!none).then_some(v));
        if r.is_ok() && let Some(e) = self.ex.get(area) {
            e.again();
        }
        self.say(cx, r.map(|_| String::new()));
    }

    fn did(&mut self, cx: &mut Cx) {
        for (area, d) in self.ex.did(cx) {
            // What apps have to do with their things, and what is said about these.
            let sets = matches!(d, Did::Set(..));
            let d = self.all.0.borrow().now(|f| f.did(d));
            if sets && let Some(e) = self.ex.get(area) {
                e.again();
            }
            let d = match d {
                Ok(Some(d)) => d,
                Ok(None) => continue,
                Err(e) => {
                    cx.toast("circle-alert", e);
                    continue;
                }
            };
            match d {
                Did::Open(i, how) => self.open(cx, area, &i, how),
                Did::Act(what, l) => self.act(cx, area, &what, l),
                Did::Set(ids, info, v) => self.set(cx, area, ids, &info, v),
                Did::Move(ids, Tree::Folders, to, copy) => self.put(cx, area, ids.iter().filter(|i| umodex::id(i).is_none()).map(|i| index::path(i)).collect(), index::path(&to), copy),
                Did::Move(ids, Tree::Tags, tag, _) => {
                    for id in ids {
                        let mut l = self.ex.get(area).and_then(|e| e.source.get(&id)).map(|i| i.list("tags")).unwrap_or_default();
                        if !l.contains(&tag) {
                            l.push(tag.clone());
                        }
                        self.set(cx, area, vec![id], "tags", json!(l));
                    }
                }
                Did::NewFolder(Tree::Folders, at) => {
                    let at = index::path(&at);
                    self.work(cx, area, "folder-plus", move || core().make_folder(&at, "New folder").map(|p| (String::new(), Some(p), true)));
                }
                Did::Dropped(l, Tree::Folders, at) if l.kind == "files" => {
                    let to = if at.is_empty() { self.folder(area) } else { Some(index::path(&at)) };
                    match to {
                        Some(to) => self.put(cx, area, l.items.iter().map(PathBuf::from).collect(), to, true),
                        None => cx.toast("folder", "Go to a folder first"),
                    }
                }
                _ => {}
            }
        }
        for d in std::mem::take(&mut *self.done.lock().unwrap()) {
            if !d.say.is_empty() {
                let text = d.say.clone();
                if d.icon == "circle-alert" || d.icon == "trash-2" { cx.toast(d.icon, text) } else { cx.undo_toast(d.icon, &text, "undo", Value::Null) }
            }
            if let Some(id) = d.pick {
                WAITS.with(|w| w.borrow_mut().push(Wait { area: d.area, id, rename: d.rename, until: std::time::Instant::now() + std::time::Duration::from_secs(5) }));
            }
        }
        // The index hears of a new file a moment later.
        let l = WAITS.with(|w| std::mem::take(&mut *w.borrow_mut()));
        let mut rest = vec![];
        for x in l {
            let Some(e) = self.ex.get(x.area) else { continue };
            if e.source.get(&x.id).is_some() {
                e.again();
                e.refresh(&cx.now());
                e.pick(&x.id);
                if x.rename {
                    e.rename();
                }
            } else if std::time::Instant::now() < x.until {
                rest.push(x);
            }
        }
        if !rest.is_empty() {
            let w = cx.waker.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(30));
                w.wake();
            });
            WAITS.with(|w| w.borrow_mut().extend(rest));
        }
    }

    /// The list in an area. A preview has none.
    fn list(&mut self, area: Area) -> Option<&mut Explorer> {
        self.ex.get(area).filter(|e| !e.alone)
    }

    /// Where what an area shows is chosen: in the area itself, or in the list that it follows.
    fn from(&self, area: Area) -> Option<Area> {
        if self.ex.areas.contains_key(&area) {
            return Some(area);
        }
        match self.previews.get(&area) {
            None | Some(Follow::Last) => self.ex.first(),
            Some(Follow::Area { area, .. }) => Some(*area).filter(|a| self.ex.areas.contains_key(a)),
            Some(_) => None,
        }
    }

    /// The preview in an area of its own.
    fn preview(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let now = cx.now();
        match self.from(area).and_then(|a| self.ex.get(a)) {
            Some(e) if !e.alone || e.active.is_some() => {
                e.refresh(&now);
                e.preview(ui, cx);
            }
            Some(_) => show::nothing(ui, "eye", "Nothing is chosen", "It shows what is chosen in the list that it is linked with."),
            None if self.previews.get(&area) == Some(&Follow::Nothing) => {
                show::nothing(ui, "spline", "It isn't linked yet", "Linked with a list, of files or of anything else, it shows what is chosen there.");
                ui.vertical_centered(|ui| {
                    if ui.add(Btn::new("Link").icon("spline").main().tip("With the list beside it that was used last. Its spiral, in the corner, can be dragged onto any other")).clicked() {
                        cx.run("", "link-area", json!({ "area": area }));
                    }
                });
            }
            None => show::nothing(ui, "eye", "Nothing to look at yet", "It shows what is chosen in the Contents of the Explorer."),
        }
    }
}

impl App for ExplorerApp {
    fn manifest(&self) -> Manifest {
        let when = "explorer:here";
        let mut m = Manifest {
            areas: vec![
                area("contents", "Contents", "folder-search", "All files, and everything else that Umodo knows, with a search", &[Tree::Folders, Tree::Tags, Tree::Contexts], &["preview"]).gives(&["file", "doo"]),
                AreaKind::new("preview", "Preview", "eye", "What is chosen in the Explorer, or in the list that it is linked with, large").takes(&["item"]).follows(),
            ],
            sections: sections(),
            commands: commands(&["contents"]),
            contexts: contexts(),
            start: "contents".into(),
            settings: vec![
                Setting::new("Index", "folders", "Only these folders", "With ; between them: C:/Work; D:/Music. Empty: all disks of this computer.", SetBy::Text, json!("")),
                Setting::new("Index", "without", "Without these folders", "Names or whole paths, with ; between them: node_modules; C:/Windows/WinSxS.", SetBy::Text, json!("")),
                Setting::new("Index", "loose-disks", "Disks that can be taken out", "Also what is on USB sticks and other disks while they are plugged in.", SetBy::Switch, json!(true)),
                Setting::new("Index", "far-disks", "Disks of other computers", "Also what is on disks in the network.", SetBy::Switch, json!(false)),
                Setting::new("Index", "look-inside", "Look into files", "Artist and length of music, the size of pictures, titles and tags of notes.", SetBy::Switch, json!(true)),
                Setting::new("Index", "lists-stay", "Lists of files stay in memory", "Otherwise they leave it when nobody has searched for ten minutes, and the next search takes a moment longer.", SetBy::Switch, json!(false)),
                Setting::new("Results", "hidden", "Hidden files", "Shows files and folders that the system hides.", SetBy::Switch, json!(false)),
            ],
            tips: vec!["Everything that can be typed into the search is on one page: press F1 in the search bar.".into(), "Space shows what a file looks like, without opening it.".into()],
            ..Manifest::new("explorer", "Explorer", "folder-search", 200.0, "Finds files and everything else, shows it in many ways, and keeps it in order")
        };
        m.commands.extend([
            Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).when(when).area("contents").group("Edit").about("Moves, copies, new names and new files"),
            Command::new("redo", "Make it again", "redo-2", &["Ctrl+Y", "Ctrl+Shift+Z"]).when(when).area("contents").group("Edit"),
            Command::new("up", "One folder up", "corner-left-up", &["Backspace", "Alt+Up"]).when(when).area("contents").group("Search"),
            Command::new("here-only", "Only what is right here", "corner-down-right", &["H"]).when(when).area("contents").group("Search"),
            Command::new("show", "Show in the system's explorer", "folder-search", &["Ctrl+Shift+E"]).when(when).area("contents").group("Items"),
            Command::new("system", "Open with the system's program", "external-link", &["Shift+Enter"]).when(when).area("contents").group("Items"),
            Command::new("go", "Go to its folder", "folder-symlink", &["G"]).when(when).area("contents").group("Items"),
            Command::new("new-file", "New text file", "file-plus", &["Ctrl+Shift+N"]).when(when).area("contents").group("Items"),
            Command::new("hidden", "Hidden files", "eye-off", &["Ctrl+H"]).when(when).area("contents").group("View").about("Shows or hides what the system hides"),
            Command::new("next", "Next", "arrow-right", &["D", "Right"]).area("preview").group("Items").quiet(),
            Command::new("previous", "The one before", "arrow-left", &["A", "Left"]).area("preview").group("Items").quiet(),
            Command::new("play", "Play or pause", "play", &["Space"]).when("explorer:plays").area("preview").group("Preview"),
            Command::new("play-back", "A step back", "step-back", &["Left"]).when("explorer:plays").area("preview").group("Preview"),
            Command::new("play-on", "A step forward", "step-forward", &["Right"]).when("explorer:plays").area("preview").group("Preview"),
            Command::new("play-again", "Over and over", "repeat", &["Ctrl+L"]).when("explorer:plays").area("preview").group("Preview"),
        ]);
        m
    }

    fn start(&mut self, cx: &mut Cx) {
        *self.waker.borrow_mut() = Some(cx.waker.clone());
        self.all.0.borrow_mut().start(cx.waker.clone());
        self.ex.shelve(Some(&core().home.assets("seeks").join("explorer")), seeks());
        // It is ready by the time that somebody looks.
        core().index();
    }

    fn open(&mut self, _: &mut Cx, area: Area, kind: &str, state: &Value) {
        // A preview without a link still has what it showed.
        if kind == "preview" && let Ok(l) = serde_json::from_value::<Vec<Chosen>>(state["shows"].clone()) {
            self.previews.insert(area, Follow::Nothing);
            self.ex.alone(area, "contents").choose(&l);
        }
        let mut state = state.clone();
        // As it was saved: the folder, and how it is looked at.
        if state["seek"].is_object() && let Some(p) = state["path"].as_str() {
            state["at"] = p.replace('\\', "/").into();
            state.as_object_mut().unwrap().shift_remove("path");
        }
        self.ex.open(area, kind, &state);
        let Some(e) = self.list(area) else { return };
        if let Some(p) = state["path"].as_str() {
            let p = p.replace('\\', "/");
            e.any_kind();
            e.ask = Ask::default();
            if index::path(&p).is_dir() || !p.contains('/') {
                e.go_in(Tree::Folders, p.trim_end_matches('/'));
            } else if p.ends_with(".seek") {
                if let Ok(f) = umodo_formats::doc::File::<umodo_formats::types::info::Seek>::load(std::path::Path::new(&p)) {
                    e.take(&Saved { name: index::split(&p).1.trim_end_matches(".seek").into(), seek: f.data, ..Default::default() });
                }
            } else {
                e.go_in(Tree::Folders, index::split(&p).0);
                e.pick(&p);
            }
        }
        if let Some(s) = state["seek"].as_str() {
            let l = self.ex.shelf.borrow().seeks.clone();
            let name = s.trim_end_matches(".seek");
            if let (Some(s), Some(e)) = (l.iter().find(|x| x.name == name), self.ex.get(area)) {
                e.take(s);
            }
        }
    }

    fn close(&mut self, _: &mut Cx, area: Area) {
        self.ex.close(area);
        self.fixed.remove(&area);
        self.previews.remove(&area);
        self.all.0.borrow_mut().end(0);
    }

    fn follow(&mut self, cx: &mut Cx, area: Area, what: &Follow) {
        let was = self.previews.insert(area, what.clone());
        match what {
            // A list of this app is looked at itself.
            Follow::Last => self.ex.close(area),
            Follow::Area { area: of, .. } if self.list(*of).is_some() => self.ex.close(area),
            Follow::Area { what, .. } => self.ex.alone(area, "contents").choose(what),
            // It goes on showing what it showed.
            Follow::Nothing if !self.ex.areas.contains_key(&area) => {
                let l = match was {
                    Some(Follow::Area { what, .. }) => what,
                    Some(Follow::Last) => self.ex.first().and_then(|a| self.ex.get(a)).map(|e| e.picked()).unwrap_or_default(),
                    _ => vec![],
                };
                if !l.is_empty() {
                    self.ex.alone(area, "contents").choose(&l);
                }
            }
            _ => (),
        }
        cx.changed(area);
    }

    fn save(&self, area: Area) -> Value {
        if let Some(f) = self.previews.get(&area) {
            // What is chosen elsewhere isn't this area's.
            let l = self.ex.areas.get(&area).filter(|_| *f == Follow::Nothing).map(|e| e.picked()).unwrap_or_default();
            return if l.is_empty() { Value::Null } else { json!({ "shows": l }) };
        }
        let mut v = self.ex.save(area);
        // A folder is a path, so that whoever keeps it can write it down as an address.
        if v.get("tree").is_none() && let Some(p) = v["at"].as_str().filter(|p| !p.is_empty()).map(str::to_string) {
            v["path"] = p.into();
            v.as_object_mut().unwrap().shift_remove("at");
        }
        v
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.did(cx);
        let l: Vec<(Area, String)> = self.ex.areas.iter().filter(|(_, e)| !e.alone).map(|(a, e)| (*a, e.title())).collect();
        for (a, t) in l {
            cx.title(a, t, "");
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        {
            let mut s = self.all.0.borrow_mut();
            s.things.keep();
            s.hide(core().settings.is_on("explorer", "hidden"));
        }
        if v.kind == "preview" {
            self.preview(ui, cx, v.area);
        } else {
            if let Some(e) = self.ex.areas.get_mut(&v.area) {
                let at = if e.ask.tree == Tree::Folders { e.ask.at.as_str() } else { "" };
                let f = self.fixed.entry(v.area).or_default();
                if f.0 != at {
                    *f = (at.into(), at.contains('/') && !umodo_core::files::can_change(&index::path(at)));
                }
                e.read_only = f.1;
            }
            self.ex.view(ui, cx, v);
        }
        self.did(cx);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let from = match r.area { Some(a) => self.from(a), None => self.ex.first() };
        let ok = match r.command.as_str() {
            "play" | "play-back" | "play-on" | "play-again" => from.is_some() && self.ex.run(cx, &Run { area: from, ..r.clone() }),
            "next" | "previous" => {
                let command = if r.command == "next" { "item-next" } else { "item-before" };
                match r.area.and_then(|a| self.previews.get(&a)) {
                    // In a list of another app.
                    Some(Follow::Area { area, app, .. }) if !self.ex.areas.contains_key(area) => cx.run(app, command, json!({ "from": area })),
                    Some(Follow::Nothing) => (),
                    _ => { self.ex.run(cx, &Run { command: command.into(), area: from, ..r.clone() }); }
                }
                true
            }
            "undo" | "redo" => {
                match core().go_back(r.command == "redo") {
                    Some(s) => cx.toast("undo-2", s),
                    None => cx.toast("undo-2", if r.command == "undo" { "There is nothing to take back" } else { "There is nothing to make again" }),
                }
                true
            }
            "hidden" => {
                let on = core().settings.is_on("explorer", "hidden");
                let _ = core().settings.set("explorer", "hidden", Some(json!(!on)));
                cx.toast(if on { "eye-off" } else { "eye" }, if on { "Hidden files are hidden again" } else { "Hidden files are shown" });
                true
            }
            "up" | "here-only" => {
                let Some(a) = r.area.or(self.ex.last) else { return false };
                if let Some(e) = self.ex.get(a) {
                    if r.command == "here-only" {
                        e.turn_here_only();
                    } else if !e.ask.at.is_empty() {
                        let was = e.ask.at.clone();
                        let to = index::split(&was).0.to_string();
                        e.go_in(e.ask.tree, &to);
                        e.pick(&was);
                    }
                }
                cx.changed(a);
                true
            }
            _ => self.ex.run(cx, r),
        };
        self.did(cx);
        ok
    }

}
