//! The Overview: everything in the space as a tree, in a panel. It takes the place of a file explorer. It goes by the page or
//! the canvas that was used last, and there can be several, each with its own search, filters and columns.

use super::space_tree::{All, CONTENT, STAKS, Things, To, What, text_of};
use super::{Idex, Surface};
use boxcore::file::{ending, free, name_of};
use boxcore::page::{Kind as Line, Page, Sel, Spot};
use boxcore::space::{Place, Shared, Space, rel};
use egui::{Ui, pos2};
use metalcore::show;
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use umodo_core::core;
use umodo_explore::mini::{Here, hop_to, key_of};
use umodo_explore::*;
use umodo_formats::types::draw::Drawing;
use umodo_formats::types::info::Seek;
use umodo_host::*;

/// What is open now.
#[derive(Clone, Debug, PartialEq)]
struct Now {
    path: PathBuf,
    id: Option<String>,
    title: String,
    icon: &'static str,
    /// Where it is scrolled to.
    at: Value,
}

#[derive(Default)]
pub(crate) struct Overview {
    tree: Option<Rc<RefCell<Things>>>,
    shelf: Rc<RefCell<Shelf>>,
    pictures: Rc<RefCell<Pictures>>,
    all: BTreeMap<String, Explorer>,
    /// How those are that haven't been seen yet.
    kept: Map<String, Value>,
    /// What each of them has selected because it is open.
    follows: HashMap<String, String>,
    /// The one that the window with the infos is about.
    asked: String,
    /// The one that was clicked last: keys are for it.
    hand: Option<String>,
    /// A page has slid in, or its canvas again (true).
    slid: Option<bool>,
    /// The branch that is alone since the page slid in.
    alone: Option<String>,
    /// A new folder gets its name as soon as it is there.
    names: Option<(String, PathBuf)>,
}

/// The saved searches of a space are small files in it. Hops had no folder of their own once.
fn shelf_of(root: &Path) -> Shelf {
    let dir = root.join("_space/idex");
    for p in umodo_core::home::files(&dir, &["seek"], &[]) {
        let hop = umodo_formats::doc::File::<Seek>::load(&p).is_ok_and(|f| f.data.search.as_ref().and_then(|s| s.find.as_deref()).is_some_and(|f| f.starts_with("path:")));
        if hop && p.parent() == Some(&dir) && std::fs::create_dir_all(dir.join("Hops")).is_ok() {
            let _ = std::fs::rename(&p, free(&dir.join("Hops"), &name_of(&p), ".seek"));
        }
    }
    Shelf::load(Some(&dir), vec![], vec![])
}

impl Overview {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty() && self.kept.is_empty()
    }

    pub fn save(&self) -> Value {
        let mut m = self.kept.clone();
        for (k, e) in &self.all {
            m.insert(k.clone(), e.save());
        }
        Value::Object(m)
    }

    pub fn load(&mut self, v: &Value) {
        if self.is_empty() && let Some(m) = v.as_object() {
            self.kept = m.clone();
        }
    }

    /// Another space has another tree, and other saved searches.
    fn go_to(&mut self, root: &Path) -> Rc<RefCell<Things>> {
        if let Some(t) = self.tree.as_ref().filter(|t| t.borrow().root == root) {
            return t.clone();
        }
        let t = Rc::new(RefCell::new(Things::new(root)));
        self.tree = Some(t.clone());
        *self.shelf.borrow_mut() = shelf_of(root);
        for e in self.all.values_mut() {
            e.source = Box::new(All(t.clone()));
            e.again();
        }
        self.follows.clear();
        t
    }

    /// The one that a section shows, made when it is seen for the first time.
    fn take(&mut self, name: &str, tree: &Rc<RefCell<Things>>) -> Explorer {
        if let Some(e) = self.all.remove(name) {
            return e;
        }
        let mut e = Explorer::new(Box::new(All(tree.clone())), self.shelf.clone(), self.pictures.clone()).as_mini();
        e.view_mut().sort = vec!["layer".into()];
        e.locked = true;
        e.folders = true;
        e.nothing = ("This space is empty".into(), "Write something on its canvas, or put files into its folder.".into());
        e.missed = Some(Action::new("texts", "text-search", "Look into the texts too", "").about("Opens the content: what is written in the boxes is searched as well"));
        // Open, rename and delete are there already.
        e.lacks = ["duplicate", "cut", "copy", "paste", "beside", "rename:text", "delete:text", "delete:title", "delete:object"].map(String::from).to_vec();
        e.actions = vec![
            Action::new("slide", "panel-bottom-open", "Slide to it: canvas or page", "").only(&["stak", "box", "embed", "title", "text", "note"]),
            Action::new("copy-path", "link", "Copy the path", ""),
            Action::new("show", "folder-search", "Show in the system's explorer", ""),
        ];
        if let Some(m) = &mut e.mini {
            m.goes = true;
            m.tools = vec![
                Action::new("new-box", "square-plus", "New Box", "").about("A box in this space: on the canvas that is open, or as a new page"),
                Action::new("new-folder", "folder-plus", "New Folder", "").about("An ordinary folder: what is in it stays on the canvas"),
            ];
        }
        if let Some(j) = self.kept.remove(name) {
            e.load(&j);
        }
        e.did();
        e
    }
}

impl Idex {
    /// What an area shows, for the row of it and for a hop that comes back to it.
    fn open_now(&mut self, area: Area) -> Option<Now> {
        match self.all.get(&area)? {
            Surface::Page(p) => {
                let l = p.page.borrow();
                let path = l.doc.path.clone()?;
                let b = p.view.active.and_then(|k| l.doc.page.get(k));
                let whole = b.is_none_or(|b| l.doc.page.blocks.first().is_some_and(|f| f.key == b.key));
                let title = b.filter(|_| !whole).map(|b| b.text.text().to_string()).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| name_of(&path));
                Some(Now { id: b.filter(|_| !whole).and_then(|b| b.line.id.clone()), title, icon: if l.doc.page.is_stak() { "layers" } else { "box" }, at: json!({ "scroll": p.view.scroll }), path })
            }
            Surface::Canvas(b) => {
                let at = json!({ "middle": [b.view.middle.x, b.view.middle.y], "zoom": b.view.zoom });
                match b.view.active.as_deref().and_then(|n| b.view.item(n)).filter(|i| !i.file.is_empty()) {
                    Some(i) => Some(Now { path: i.path.clone(), id: i.id.clone(), title: i.title.clone(), icon: "box", at }),
                    None => {
                        let s = b.space.borrow();
                        Some(Now { path: s.root.clone(), id: None, title: s.name(), icon: "shapes", at })
                    }
                }
            }
        }
    }

    /// The area that all of this is about: the page or canvas that was used last.
    fn over_area(&self, v: &View) -> Area {
        self.last.filter(|a| self.all.contains_key(a)).unwrap_or(v.area)
    }

    pub(super) fn overview(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let area = self.over_area(v);
        let Some(root) = self.space_of(area) else {
            return show::nothing(ui, "folder-tree", "No space yet", "Write something, or open a page or a canvas: everything beside it shows here.");
        };
        let Ok(space) = self.space(&root) else { return };
        space.borrow_mut().look(false);
        let now = self.open_now(area);
        let live: HashMap<PathBuf, Shared> = self.docs.all().into_iter().filter_map(|d| { let p = d.try_borrow().ok()?.doc.path.clone()?; Some((p, d)) }).collect();
        let o = &mut self.over;
        let name = v.section().to_string();
        let tree = o.go_to(&root);
        let mut e = o.take(&name, &tree);
        {
            let mut t = tree.borrow_mut();
            t.look(&space.borrow(), &live, !e.ask.find.trim().is_empty());
            if t.more {
                ui.ctx().request_repaint();
            } else if t.later {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(700));
            }
        }
        // Keys are for what was clicked last.
        if ui.input(|i| i.pointer.any_pressed()) {
            if ui.rect_contains_pointer(ui.max_rect()) {
                o.hand = Some(name.clone());
            } else if o.hand.as_ref() == Some(&name) {
                o.hand = None;
            }
        }
        // A stak whose page slides in is open and alone, until its canvas comes back.
        let id = now.as_ref().and_then(|n| tree.borrow().id_of(&n.path, n.id.as_deref()));
        if let Some(canvas) = o.slid && (canvas || id.is_some()) {
            o.slid = None;
            let stak = now.as_ref().and_then(|n| tree.borrow().id_of(&n.path, None)).and_then(|i| e.source.get(&i)).filter(|i| i.kind == "stak" && !canvas);
            let key = stak.as_ref().map(key_of);
            let before = std::mem::replace(&mut o.alone, key.clone());
            for x in std::iter::once(&mut e).chain(o.all.values_mut()) {
                if key.is_some() {
                    x.turn_pack("Staks", true);
                }
                if let Some(m) = &mut x.mini && (key.is_some() || m.solo.is_some() && m.solo == before) {
                    m.solo = key.clone();
                }
            }
        }
        if let Some(m) = &mut e.mini {
            m.here = now.as_ref().map(|n| {
                let at = rel(&root, &n.path);
                let find = format!("path:\"{}{}\"", if at.is_empty() { "." } else { &at }, n.id.as_ref().map_or(String::new(), |i| format!("#{i}")));
                Here { title: n.title.clone(), icon: n.icon.into(), find, at: Some(n.at.clone()) }
            });
        }
        // What is open is selected, but only when another thing was opened.
        let packed = !e.is_open_pack(STAKS);
        if let Some(id) = if packed { now.as_ref().and_then(|n| tree.borrow().id_of(&n.path, None)) } else { id } && o.follows.get(&name) != Some(&id) {
            o.follows.insert(name.clone(), id.clone());
            e.refresh(&cx.now());
            e.pick(&id);
        }
        let new = o.names.as_ref().filter(|x| x.0 == name).and_then(|x| tree.borrow().id_of(&x.1, None));
        if let Some(id) = new {
            o.names = None;
            e.refresh(&cx.now());
            e.pick(&id);
            e.rename();
        }
        if e.alone(ui, cx, v) {
            o.asked = name.clone();
        }
        if e.is_open_pack(CONTENT) {
            e.missed = None;
        } else if e.missed.is_none() {
            e.missed = Some(Action::new("texts", "text-search", "Look into the texts too", "").about("Opens the content: what is written in the boxes is searched as well"));
        }
        let did = e.did();
        o.all.insert(name.clone(), e);
        for d in did {
            self.over_did(ui, cx, area, &root, &name, d);
        }
    }

    /// The Info Selector, for the Overview that asked for it.
    pub(super) fn over_infos(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let area = self.over_area(v);
        let o = &mut self.over;
        let name = if o.all.contains_key(&o.asked) { o.asked.clone() } else { o.all.keys().next().cloned().unwrap_or_default() };
        let Some(mut e) = o.all.remove(&name) else {
            return show::nothing(ui, "list-checks", "Nothing to choose yet", "It is about the Overview: open that first.");
        };
        e.choose_infos(ui, cx, v);
        let did = e.did();
        o.all.insert(name, e);
        if !did.is_empty() {
            cx.changed(area);
        }
    }

    /// A key while the Overview is what was clicked last. True: it was meant for it.
    pub(super) fn over_key(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let to = match r.command.as_str() {
            "delete" => "item-delete",
            "rename" => "item-rename",
            "enter" => "item-open",
            "go-up" => "item-up",
            "go-down" => "item-down",
            "search" => "find",
            _ => return false,
        };
        let Some(e) = self.over.hand.as_ref().and_then(|n| self.over.all.get_mut(n)) else { return false };
        e.run(cx, &Run { command: to.into(), ..r.clone() })
    }

    fn over_did(&mut self, ui: &Ui, cx: &mut Cx, area: Area, root: &Path, name: &str, d: Did) {
        let to = |s: &Idex, id: &str| s.over.tree.as_ref().and_then(|t| t.borrow().to(id).cloned());
        match d {
            Did::Open(i, how) => {
                let Some(t) = to(self, &i.id) else { return };
                if t.what == What::Folder {
                    if let Some(e) = self.over.all.get_mut(name) {
                        e.turn(&key_of(&i));
                    }
                    return;
                }
                // The row that was clicked stays selected, although only its box is open then.
                let row = self.over.tree.as_ref().and_then(|x| x.borrow().id_of(&t.path, t.id.as_deref()));
                self.over.follows.extend(row.map(|r| (name.to_string(), r)));
                self.over_go(cx, area, &t, how);
            }
            Did::Act(what, l) => {
                let l: Vec<To> = l.iter().filter_map(|i| to(self, &i.id)).collect();
                self.over_act(ui, cx, area, root, name, &what, l);
            }
            Did::Set(ids, info, v) => {
                let l: Vec<To> = ids.iter().filter_map(|i| to(self, i)).collect();
                if info == "title" {
                    if let (Some(t), Some(n)) = (l.first(), v.as_str()) {
                        self.over_rename(cx, t, n.trim());
                    }
                } else {
                    self.over_set(cx, &l, &info, v);
                }
            }
            Did::Move(ids, Tree::Folders, at, copy) => {
                let l: Vec<To> = ids.iter().filter_map(|i| to(self, i)).collect();
                let at = to(self, &at).map_or(root.to_path_buf(), |t| t.path);
                self.over_move(cx, &l, &at, copy);
            }
            Did::Dropped(l, Tree::Folders, at) if l.kind == "files" => {
                let at = to(self, &at).map_or(root.to_path_buf(), |t| t.path);
                let r = core().copy_files(&l.items.iter().map(PathBuf::from).collect::<Vec<_>>(), &at);
                if let Err(e) = r {
                    cx.toast("circle-alert", e);
                }
                self.look_again();
            }
            Did::Hop(s) => {
                let (to, at) = hop_to(&s);
                self.hop(cx, area, root, &to, at.as_ref());
            }
            Did::Changed => cx.changed(area),
            _ => {}
        }
    }

    /// All open spaces look through their folders at once.
    fn look_again(&mut self) {
        for s in self.spaces.iter().filter_map(Weak::upgrade) {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.look(true);
            }
        }
    }

    /// Goes to something: on the canvas or the page that is open, in a tab of its own, or to the other surface as sliding does.
    fn over_go(&mut self, cx: &mut Cx, area: Area, t: &To, how: How) {
        let there = self.all.contains_key(&area);
        let new = matches!(how, How::Tab | How::Window);
        let part = match (t.what, &t.id) {
            (What::Title, _) => format!("title-of={};{}", t.id.clone().unwrap_or(format!("={}", t.nth)), t.nth),
            (_, Some(id)) => format!("box={id}"),
            _ => String::new(),
        };
        if t.what == What::Space {
            return cx.open("canvas", if new { How::Tab } else { How::Best }, Some(area), json!({ "path": t.path }));
        }
        let own = t.path == Space::drawing(&t.root);
        if t.what == What::Object || own {
            // What is drawn on the canvas is shown there; other drawings open by themselves.
            if !own {
                return self.go(cx, area, &t.path, "", new);
            }
            if let Some(b) = self.board(area).filter(|b| b.space.borrow().root == t.root) {
                if let Some([x, y]) = t.at {
                    let zoom = b.view.zoom.max(0.5);
                    b.view.look_at(pos2(x as f32, y as f32), zoom);
                }
                return;
            }
            return cx.open("canvas", if new { How::Tab } else { How::Best }, Some(area), json!({ "path": t.root }));
        }
        match how {
            How::Beside if there => {
                let about = self.docs.get(&t.path).ok().map(|p| {
                    let key = { let l = p.borrow(); super::moving::box_in(&l.doc.page, &part).unwrap_or(l.doc.page.blocks[0].key) };
                    (p, key)
                });
                if self.board(area).is_some() {
                    self.sets(cx, area, "page", json!({ "path": t.path, "part": part, "slid": true }), about);
                } else {
                    let id = t.id.clone().filter(|_| t.what != What::Page);
                    self.sets(cx, area, "canvas", json!({ "path": Space::of(&t.path).unwrap_or(t.root.clone()), "show": t.path, "box": id, "slid": true }), about);
                }
            }
            _ if there => {
                // On a canvas, a title is where its box is.
                let part = match &t.id { Some(id) if self.board(area).is_some() => format!("box={id}"), _ => part };
                self.go(cx, area, &t.path, &part, new);
            }
            _ => cx.open("page", How::Best, None, json!({ "path": t.path, "part": part })),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn over_act(&mut self, ui: &Ui, cx: &mut Cx, area: Area, root: &Path, name: &str, what: &str, l: Vec<To>) {
        match what {
            "new-box" => match self.all.get(&area) {
                Some(Surface::Canvas(_)) => self.add(ui, cx, area, None, None),
                _ => cx.open("page", How::Tab, Some(area), json!({ "in": root })),
            },
            "new-folder" => {
                // Into the folder that is selected, or beside everything else.
                let at = self.over.all.get(name).and_then(|e| e.active.as_ref()).and_then(|i| self.over.tree.as_ref()?.borrow().to(&i.id).filter(|t| t.what == What::Folder).map(|t| t.path.clone()));
                match core().make_folder(&at.unwrap_or(root.into()), "New folder") {
                    Ok(p) => {
                        self.over.names = Some((name.into(), p));
                        self.look_again();
                    }
                    Err(e) => cx.toast("folder-x", e),
                }
            }
            "texts" => if let Some(e) = self.over.all.get_mut(name) {
                e.turn_pack("Content", true);
            },
            "slide" => if let Some(t) = l.first() {
                self.over_go(cx, area, t, How::Beside);
            },
            "copy-path" => {
                let l: Vec<String> = l.iter().map(|t| text_of(&t.path)).collect();
                cx.copy(&l.join("\n"));
                cx.toast("copy", if l.len() == 1 { "Path copied".to_string() } else { format!("{} paths copied", l.len()) });
            }
            "show" => if let Some(t) = l.first() && let Err(e) = core().sys.show(&t.path) {
                cx.toast("circle-alert", e);
            },
            "delete" => self.over_delete(cx, area, &l),
            _ => {}
        }
    }

    /// Changes the page that something is on, and writes it down.
    fn on_page<R>(&mut self, cx: &mut Cx, p: &Path, f: impl FnOnce(&mut Page) -> Option<R>) -> Option<R> {
        let page = match self.docs.get(p) {
            Ok(d) => d,
            Err(e) => {
                cx.toast("file-x", e);
                return None;
            }
        };
        let r = f(&mut page.borrow_mut().doc.page);
        self.keep(cx, true);
        self.look_again();
        r
    }

    fn over_rename(&mut self, cx: &mut Cx, t: &To, name: &str) {
        let own = matches!(ending(&t.path).as_str(), "stak" | "boxy");
        let set = |p: &mut Page, key: u64, what: &str, name: &str| p.set(key, what, Sel::from(Spot::new(key, 0)), |b| b.text = name.into());
        match t.what {
            What::Text => {}
            // The file of a page has the name of its title.
            What::Page | What::Box if own => {
                self.on_page(cx, &t.path, |p| {
                    let key = if t.what == What::Page { p.blocks.first()?.key } else { box_at(p, t)?.0 };
                    set(p, key, "Title", name);
                    Some(())
                });
            }
            What::Title | What::Embed => {
                self.on_page(cx, &t.path, |p| {
                    let key = line_at(p, t)?;
                    set(p, key, "Title", name);
                    Some(())
                });
            }
            What::Object => {
                let r = umodo_formats::doc::File::<Drawing>::load(&t.path).map_err(|e| e.to_string()).and_then(|mut f| {
                    if let Some(o) = f.data.objects.good_mut().find(|o| o.id == t.id) {
                        (o.name, o.named) = (Some(name.into()), true);
                    }
                    f.save(&t.path).map(|_| ())
                });
                if let Err(e) = r {
                    cx.toast("circle-alert", e);
                }
                self.look_again();
            }
            _ => match core().rename_file(&t.path, name) {
                Ok(to) => self.over_moved(&t.path, &to),
                Err(e) => cx.toast("circle-alert", e),
            },
        }
    }

    /// A file or a folder has another place now: whoever has it open, and the canvases that show it, know it by that.
    fn over_moved(&mut self, was: &Path, now: &Path) {
        for l in self.docs.all() {
            if let Ok(mut l) = l.try_borrow_mut() && l.doc.path.as_ref().is_some_and(|p| p.starts_with(was)) {
                l.doc.moved_to(was, now);
            }
        }
        for s in self.spaces.iter().filter_map(Weak::upgrade) {
            let Ok(mut s) = s.try_borrow_mut() else { continue };
            if s.root.starts_with(was) {
                let to = now.join(s.root.strip_prefix(was).unwrap_or(Path::new("")));
                s.moved_to(&to);
            } else if was.starts_with(&s.root) {
                let l: Vec<String> = s.entries.iter().filter(|e| e.path.starts_with(was)).map(|e| e.name.clone()).collect();
                for n in l {
                    let at = s.root.join(&n);
                    let to = at.strip_prefix(was).map_or(now.to_path_buf(), |r| if r.as_os_str().is_empty() { now.to_path_buf() } else { now.join(r) });
                    let to = rel(&s.root, &to);
                    s.renamed(&n, &to);
                }
                s.look(true);
            }
        }
    }

    fn over_move(&mut self, cx: &mut Cx, l: &[To], at: &Path, copy: bool) {
        // The page of a folder is the whole folder.
        let l: Vec<PathBuf> = l.iter().filter(|t| matches!(t.what, What::Folder | What::Space | What::Page)).map(|t| if t.path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("_.")) { t.path.parent().unwrap_or(&t.path).into() } else { t.path.clone() }).filter(|p: &PathBuf| p.parent() != Some(at) && !at.starts_with(p)).collect();
        if l.is_empty() {
            return;
        }
        self.keep(cx, true);
        match if copy { core().copy_files(&l, at) } else { core().move_files(&l, at) } {
            Ok(new) if !copy => l.iter().zip(&new).for_each(|(a, b)| self.over_moved(a, b)),
            Ok(_) => self.look_again(),
            Err(e) => {
                cx.toast("circle-alert", e);
                self.look_again();
            }
        }
    }

    /// Tags and other infos: those of boxes stand in their pages, those of all other files in the index.
    fn over_set(&mut self, cx: &mut Cx, l: &[To], info: &str, v: Value) {
        for t in l {
            let boxed = t.what == What::Box || t.what == What::Page && matches!(ending(&t.path).as_str(), "stak" | "boxy");
            if boxed && matches!(info, "tags" | "rating") {
                self.on_page(cx, &t.path, |p| {
                    let key = if t.what == What::Page { p.blocks.first()?.key } else { box_at(p, t)?.0 };
                    let root = p.blocks.first()?.key == key;
                    let tags: Vec<String> = v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
                    let stars = v.as_f64().filter(|n| *n > 0.0).map_or(Value::Null, |n| json!(n as u32));
                    let sel = Sel::from(Spot::new(key, 0));
                    if root {
                        p.change("Infos", sel, |p| {
                            let mut h = p.head.clone();
                            if info == "tags" { h.head.tags = tags.clone() } else { h.head.infos.put("rating", stars.clone()) }
                            p.head = h;
                        });
                    }
                    p.set(key, "Infos", sel, |b| if info == "tags" { b.line.tags = tags } else { b.line.infos.put("rating", stars) });
                    Some(())
                });
            } else if matches!(t.what, What::Page | What::Folder | What::Space) {
                let none = v.is_null() || v.as_array().is_some_and(|a| a.is_empty()) || info == "rating" && v.as_f64() == Some(0.0);
                if let Err(e) = core().say_about(&[text_of(&t.path)], if info == "tags" { "tag" } else { info }, (!none).then(|| v.clone())) {
                    cx.toast("circle-alert", e);
                }
            }
        }
    }

    fn over_delete(&mut self, cx: &mut Cx, area: Area, l: &[To]) {
        let trash = |p: &Path| core().sys.trash(p);
        let mut wrong = None;
        // Boxes and pages by the space that they are in: it can take it back.
        let mut spaces: BTreeMap<PathBuf, Vec<Place>> = BTreeMap::new();
        for t in l {
            match t.what {
                What::Page if t.path == Space::drawing(&t.root) => wrong = trash(&t.path).err().or(wrong),
                What::Page | What::Box => match self.docs.get(&t.path) {
                    Ok(page) => {
                        let key = { let d = page.borrow(); if t.what == What::Page { d.doc.page.blocks.first().map(|b| b.key) } else { box_at(&d.doc.page, t).map(|b| b.0) } };
                        if let Some(key) = key {
                            spaces.entry(t.root.clone()).or_default().push(Place { page, key });
                        }
                    }
                    Err(e) => wrong = Some(e),
                },
                What::Folder | What::Space => wrong = trash(&t.path).err().or(wrong),
                What::Embed => {
                    self.on_page(cx, &t.path, |p| {
                        let key = line_at(p, t)?;
                        p.change("Delete", Sel::from(p.first()), |p| p.blocks.retain(|b| b.key != key));
                        Some(())
                    });
                }
                _ => {}
            }
        }
        for (root, l) in spaces {
            match self.space(&root) {
                Ok(s) => wrong = s.borrow_mut().delete(&l, &trash).err().or(wrong),
                Err(e) => wrong = Some(e),
            }
        }
        if let Some(e) = wrong {
            cx.toast("circle-alert", e);
        }
        self.look_again();
        cx.changed(area);
    }

    /// Back to what was open when a hop was saved, and to where it was scrolled if that was saved too.
    fn hop(&mut self, cx: &mut Cx, area: Area, root: &Path, to: &str, at: Option<&Value>) {
        let (file, id) = to.split_once('#').map_or((to, None), |(a, b)| (a, Some(b)));
        let middle = at.and_then(|a| Some((pos2(a["middle"][0].as_f64()? as f32, a["middle"][1].as_f64()? as f32), a["zoom"].as_f64()? as f32)));
        if file == "." {
            match self.board(area).filter(|b| b.space.borrow().root == root) {
                Some(b) => if let Some((m, z)) = middle { b.view.look_at(m, z) },
                None => cx.open("canvas", How::Best, Some(area), json!({ "path": root, "at": at })),
            }
            return;
        }
        let Some(p) = boxcore::file::same_page(&root.join(file)) else { return cx.toast("file-question", format!("{file} isn't there any more")) };
        self.go(cx, area, &p, &id.map_or(String::new(), |i| format!("box={i}")), false);
        if let (Some(b), Some((m, z))) = (self.board(area), middle) {
            b.to = None;
            b.view.look_at(m, z);
        } else if let (Some(a), Some(y)) = (self.paper(area), at.and_then(|a| a["scroll"].as_f64())) {
            (a.view.to, a.view.scroll_to) = (None, Some(y as f32));
        }
    }

    /// A page took the place of its canvas, or the other way round.
    pub(super) fn slid(&mut self, canvas: bool) {
        self.over.slid = Some(canvas);
    }
}

/// The box of a page that a row is about: its key, and the lines that belong to it.
fn box_at(p: &Page, t: &To) -> Option<(u64, std::ops::Range<usize>)> {
    let l = p.boxes();
    let b = match &t.id { Some(id) => l.iter().find(|b| p.blocks[b.own.start].line.id.as_ref() == Some(id)), None => l.get(t.nth) }?;
    Some((b.key, b.own.clone()))
}

/// The title or the embed that a row is about.
fn line_at(p: &Page, t: &To) -> Option<u64> {
    let own = match &t.id { Some(_) => box_at(p, t)?.1, None => p.boxes().first()?.own.clone() };
    let is = |k: Line| if t.what == What::Title { k == Line::Title } else { matches!(k, Line::Embed | Line::Table) };
    p.blocks[own.start + 1..own.end].iter().filter(|b| is(b.kind)).nth(t.nth).map(|b| b.key)
}

/// The same, as a link says it: "title-of=<id of the box>;<which one>".
pub(super) fn title_at(p: &Page, part: &str) -> Option<u64> {
    let (id, nth) = part.rsplit_once(';')?;
    let to = To { what: What::Title, path: PathBuf::new(), root: PathBuf::new(), id: (!id.starts_with('=')).then(|| id.to_string()), nth: nth.parse().ok()?, at: None };
    line_at(p, &to)
}
