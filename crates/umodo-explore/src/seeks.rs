//! Saved searches: the menu that saves one, and the section that shows them, in three forms.

use crate::explorer::Explorer;
use crate::mini::{HOPS, Here};
use crate::shelf::{PARTS, Saved, Shelf};
use egui::{Rect, Sense, Ui, pos2, vec2};
use metalcore::pop::{self, Ended};
use metalcore::{Btn, Col, Field, HeadDid, Metal, Node, Outline, Pop, Tips, Twig, flow, icons, nest, outline, pick, seg, th, toggle};
use serde_json::{Value as Json, json};
use std::collections::BTreeSet;
use umodo_formats::types::work::Ui as Panels;
use umodo_host::{Carry, Cx, Load, View};

/// How saved searches are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Form {
    #[default]
    Row,
    Bricks,
    Tree,
}

const FORMS: [(Form, &str, &str); 3] = [(Form::Row, "rectangle-ellipsis", "Row form"), (Form::Bricks, "brick-wall", "Bricks form"), (Form::Tree, "list-tree", "Tree form")];

/// Columns of the tree besides those that are always there.
const MORE: [(&str, &str, f32); 4] = [("type", "Type", 80.0), ("made", "Date created", 90.0), ("keys", "Hotkey", 80.0), ("word", "Word", 80.0)];

#[derive(Default)]
pub(crate) struct Seeks {
    /// Folders that are open in the tree.
    open: BTreeSet<String>,
    find: String,
    /// The one that gets another name: which, how it is called now, and whether that has only begun.
    naming: Option<(String, String, bool)>,
    more: BTreeSet<String>,
    sort: Option<(String, bool)>,
    /// It is about hops, the places to come back to.
    pub hops: bool,
    /// The one that has just been made. It is brought into sight.
    made: Option<String>,
}

impl Seeks {
    /// The folder that all of them are in.
    fn base(&self) -> &'static str {
        if self.hops { HOPS } else { "" }
    }
}

/// The menu "Save Seek" while it is open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Saving {
    /// The one that is changed. None: a new one.
    of: Option<String>,
    folder: String,
    name: String,
    icon: String,
    /// The search, the infos, the view and the panels.
    parts: [bool; 4],
    says: bool,
    word: String,
    keys: String,
    twice: bool,
    fresh: bool,
    /// How the panels of the area are, as soon as that is known.
    pub panels: Option<Json>,
    /// It is a hop, which comes back to this; and whether it also scrolls to where that is now.
    hop: Option<Here>,
    scroll: bool,
}

impl Saving {
    /// Only this part is saved: 0 the search, 1 the infos, 2 the view, 3 the panels.
    pub fn only(&mut self, part: usize) {
        self.parts = std::array::from_fn(|n| n == part);
    }
}

/// What is to be done with one of them.
enum Todo {
    /// Opens the menu that saves what is shown now, or closes it.
    Save,
    Show(Saved),
    /// It saves what is shown now instead.
    Over(Saved),
    Change(String),
    /// Begins to write another name.
    Name(String, String),
    Move(String, String),
    Delete(String),
    NewFolder(String),
    /// Files from elsewhere are put here too.
    Bring(Vec<String>, String),
}

/// What stands in a row of buttons.
enum Piece {
    Save,
    Add,
    Turn,
    Line,
    Seek(Box<Saved>),
    Folder(String),
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path).trim_end_matches(".seek")
}

impl Explorer {
    /// The same with the hops in the place of the saved searches.
    pub(crate) fn as_hops(&mut self, f: impl FnOnce(&mut Explorer)) {
        std::mem::swap(&mut self.seeks, &mut self.hops);
        self.seeks.hops = true;
        f(self);
        std::mem::swap(&mut self.seeks, &mut self.hops);
    }

    /// Opens the menu that saves what is open now.
    fn save_hop(&mut self) {
        let Some(h) = self.mini.as_ref().and_then(|m| m.here.clone()) else { return };
        self.saving = Some(Saving { folder: HOPS.into(), name: h.title.clone(), icon: h.icon.clone(), scroll: h.at.is_some(), hop: Some(h), fresh: true, ..Default::default() });
    }

    /// Opens the menu that saves what is shown now, or that changes one that is there.
    pub fn save_seek(&mut self, of: Option<&str>) {
        if self.shelf.borrow().folder.is_none() {
            return;
        }
        let old = of.and_then(|id| self.shelf.borrow().get(id));
        self.saving = Some(match old {
            Some(o) => Saving {
                of: of.map(String::from),
                hop: crate::mini::is_hop(&o).then(|| { let (path, at) = crate::mini::hop_to(&o); Here { title: o.name.clone(), icon: o.icon.clone(), find: format!("path:\"{path}\""), at } }),
                scroll: crate::mini::hop_to(&o).1.is_some(),
                folder: o.folder.clone(),
                parts: o.parts(),
                says: o.seek.word.is_some(),
                word: o.seek.word.clone().unwrap_or_default(),
                keys: o.seek.hotkey.clone().unwrap_or_default(),
                twice: o.seek.twice,
                name: o.name,
                icon: o.icon,
                fresh: true,
                panels: None,
            },
            None => {
                let kind = self.kind();
                let icon = self.source.kinds().into_iter().find(|k| k.name == kind).map_or("search".into(), |k| k.icon);
                Saving { icon, parts: [true, true, true, false], fresh: true, ..Default::default() }
            }
        });
    }

    pub(crate) fn saving_pop(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(mut s) = self.saving.take() else { return };
        if s.fresh {
            cx.arrangement(self.area);
        }
        if let Some(ui) = cx.arranged(self.area) {
            s.panels = Some(ui);
        }
        let first: Vec<String> = [s.icon.clone()].into_iter().chain(self.source.kinds().into_iter().map(|k| k.icon)).chain(["search", "bookmark", "star", "heart", "flag", "clock", "calendar", "house", "briefcase", "archive"].map(String::from)).collect();
        let mut seen = BTreeSet::new();
        let first: Vec<String> = first.into_iter().filter(|i| seen.insert(i.clone())).collect();
        let none = !s.parts.iter().any(|p| *p);
        let taken = !s.name.trim().is_empty() && { let sh = self.shelf.borrow(); let id = sh.id_of(&s.folder, &s.name); s.of.as_deref().is_none_or(|o| !o.eq_ignore_ascii_case(&id)) && sh.seeks.iter().any(|x| x.path.is_some() && x.id().eq_ignore_ascii_case(&id)) };
        let mut entered = false;
        const WIDE: f32 = 400.0;
        let hop = s.hop.clone();
        let title = match (hop.is_some(), s.of.is_some()) { (false, false) => "Save Seek", (false, true) => "Change Seek", (true, false) => "Save Hop", (true, true) => "Change Hop" };
        let none = none && hop.is_none();
        let p = Pop::long(("save-seek", ui.scope_id()), if hop.is_some() { "rocket" } else { "search" }, title)
            .at(Explorer::pop_at(ui.max_rect(), WIDE))
            .wide(WIDE)
            .confirm(Some("Save"))
            .can(!s.name.trim().is_empty())
            .show(ui.ctx(), |ui| {
                let t = th(ui);
                ui.spacing_mut().item_spacing.y = 7.0;
                ui.horizontal(|ui| {
                    if let Some(i) = pick::icon_button(ui, "seek-icon", "", "Icon", &first) {
                        s.icon = i;
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(t.row() + 4.0, t.row()), Sense::hover());
                    icons::paint(ui.painter(), r.center(), &s.icon, t.size.text * 1.7, t.c.accent_2_light);
                    let w = ui.available_width();
                    let f = Field::new(&mut s.name).faint("Name").wide(w).focus(s.fresh).show(ui);
                    if f.has_focus() {
                        s.fresh = false;
                    }
                    entered = f.entered;
                });
                if taken {
                    warn(ui, "There already is one of that name here. It will be replaced.");
                }
                if let Some(h) = &hop {
                    seg().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.ent(&h.icon, &h.title);
                        ui.add_enabled_ui(h.at.is_some(), |ui| toggle::switch(ui, &mut s.scroll, "Save Scroll Position").tip("It comes back to where it is scrolled to now, instead of to its beginning")).inner.on_disabled_hover_text("What is open can't be scrolled to a place");
                    });
                } else {
                seg().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let texts = [
                        ("Save Search", "The address, the search bar and the filters"),
                        ("Save Infos", "Which infos are shown. If only this is on, it is one of the presets of the Info Selector for this type of things"),
                        ("Save View", "The view, how large things are, sorting and grouping. If only this is on, it is one of the presets of the View Selector for this type of things"),
                        ("Save UI", "The panels: which are open, how wide they are, and what is in them"),
                    ];
                    for (n, (title, tip)) in texts.iter().enumerate() {
                        toggle::switch(ui, &mut s.parts[n], title).tip(*tip);
                    }
                    if none {
                        warn(ui, "Nothing would be saved: switch on at least one of these.");
                    }
                });
                }
                seg().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    toggle::switch(ui, &mut s.says, "Save Macro").tip("A word in the search bar brings this back");
                    if s.says {
                        ui.md(if hop.is_some() { "Write a word to come back here." } else { "Write a word to restore this same search setup again, according to the switches above." });
                        let w = ui.available_width();
                        Field::new(&mut s.word).faint("abracadabra").wide(w).show(ui);
                    }
                });
                pick::hotkey(ui, &mut s.keys, &mut s.twice, false);
            });
        s.fresh &= p.ended.is_none();
        match p.ended {
            Some(Ended::Left) => {}
            None if !entered => self.saving = Some(s),
            _ if s.name.trim().is_empty() => self.saving = Some(s),
            _ if none => {
                cx.toast("triangle-alert", "Nothing to save: switch on the search, the infos, the view or the UI");
                self.saving = Some(s);
            }
            _ => match self.keep(&s) {
                Ok(name) => cx.undo_toast("bookmark", format!("Saved as \"{name}\""), "seek-undo", Json::Null),
                Err(e) => {
                    cx.toast("triangle-alert", e);
                    self.saving = Some(s);
                }
            },
        }
    }

    /// Saves what the menu says. Gives its name.
    fn keep(&mut self, s: &Saving) -> Result<String, String> {
        let mut seek = self.as_seek();
        let kind = self.kind();
        seek.item = Some(kind).filter(|k| !k.is_empty());
        if let Some(h) = &s.hop {
            seek = crate::mini::hop_seek(h, s.scroll);
        }
        if s.parts[3] {
            seek.ui = s.panels.clone().and_then(|u| serde_json::from_value(u).ok()).map(|a| Panels::Area(Box::new(a)));
        }
        if let Some(o) = s.of.as_ref().filter(|_| s.hop.is_none()).and_then(|id| self.shelf.borrow().get(id)) {
            // What it holds already stays as it is.
            let [search, infos, view, panels] = o.parts();
            if search { seek.search = o.seek.search.clone() }
            if infos { seek.show = o.seek.show.clone() }
            if view { seek.view = o.seek.view.clone() }
            if panels { seek.ui = o.seek.ui.clone() }
            if search || infos || view { seek.item = Some(o.kind().to_string()).filter(|k| !k.is_empty()) }
        }
        if s.hop.is_none() {
            let [search, infos, view, panels] = s.parts;
            if search { seek.item = None } else { seek.search = None }
            if !infos { seek.show.clear() }
            if !view { seek.view = None }
            if !panels { seek.ui = None }
        }
        let word = s.word.trim();
        seek.word = (s.says && !word.is_empty()).then(|| word.to_string());
        seek.hotkey = (!s.keys.ends_with('+') && umodo_formats::keys::Keys::read(&s.keys).is_ok()).then(|| s.keys.clone());
        seek.twice = s.twice && seek.hotkey.is_some();
        let name = crate::shelf::file_name(&s.name);
        let id = self.shelf.borrow_mut().save(&s.folder, &name, &s.icon, seek, s.of.as_deref())?;
        let l = if s.hop.is_some() { &mut self.hops } else { &mut self.seeks };
        l.open.extend(s.folder.match_indices('/').map(|(n, _)| s.folder[..n].to_string()).chain([s.folder.clone()]));
        l.made = Some(id);
        Ok(name)
    }

    fn seek_do(&mut self, cx: &mut Cx, what: Todo) {
        let r = match what {
            Todo::Save => {
                if self.saving.is_some() { self.saving = None } else if self.seeks.hops { self.save_hop() } else { self.save_seek(None) }
                return;
            }
            Todo::Show(s) => {
                if s.path.is_some() { self.take_told(cx, &s) } else { self.take(&s) }
                return;
            }
            Todo::Change(id) => {
                self.save_seek(Some(&id));
                return;
            }
            Todo::Name(id, name) => {
                self.seeks.naming = Some((id, name, true));
                return;
            }
            Todo::Over(s) if self.seeks.hops => {
                let Some(h) = self.mini.as_ref().and_then(|m| m.here.clone()) else { return };
                let mut seek = crate::mini::hop_seek(&h, crate::mini::hop_to(&s).1.is_some());
                (seek.word, seek.hotkey, seek.twice) = (s.seek.word.clone(), s.seek.hotkey.clone(), s.seek.twice);
                self.shelf.borrow_mut().save(&s.folder, &s.name, &s.icon, seek, None).map(|_| ("save", format!("\"{}\" comes back to \"{}\" now", s.name, h.title)))
            }
            Todo::Over(s) => {
                let mut seek = self.as_seek();
                let [search, infos, view, _] = s.parts();
                if !search { seek.search = None }
                if !infos { seek.show.clear() }
                if !view { seek.view = None }
                (seek.ui, seek.item, seek.word, seek.hotkey, seek.twice) = (s.seek.ui.clone(), s.seek.item.clone(), s.seek.word.clone(), s.seek.hotkey.clone(), s.seek.twice);
                self.shelf.borrow_mut().save(&s.folder, &s.name, &s.icon, seek, None).map(|_| ("save", format!("\"{}\" is what is shown now", s.name)))
            }
            Todo::Move(id, to) => {
                let r = self.shelf.borrow_mut().move_to(&id, &to);
                self.seeks.open.insert(to.clone());
                r.map(|_| ("folder-input", if to.is_empty() { format!("\"{}\" is in no folder now", last(&id)) } else { format!("\"{}\" is in \"{}\" now", last(&id), last(&to)) }))
            }
            Todo::Delete(id) => {
                let Some(path) = self.shelf.borrow_mut().leaving(&id) else { return };
                let r = cx.call("trash", json!({ "path": path.to_string_lossy() }));
                self.shelf.borrow_mut().reload();
                r.map(|_| ("trash-2", format!("\"{}\" deleted", last(&id))))
            }
            Todo::NewFolder(at) => {
                let r = self.shelf.borrow_mut().make_folder(&at, "New folder");
                r.map(|id| {
                    self.seeks.open.insert(at);
                    self.seeks.naming = Some((id.clone(), last(&id).into(), true));
                    self.seeks.made = Some(id.clone());
                    ("folder-plus", format!("\"{}\" is there", last(&id)))
                })
            }
            Todo::Bring(l, to) => {
                let r: Result<Vec<String>, String> = l.iter().filter(|p| p.to_lowercase().ends_with(".seek")).map(|p| self.shelf.borrow_mut().bring(std::path::Path::new(p), &to)).collect();
                match r {
                    Ok(l) if l.is_empty() => Err("Only saved searches (.seek) can be put here".into()),
                    r => r.map(|l| ("bookmark", if l.len() == 1 { format!("\"{}\" is among the seeks", last(&l[0])) } else { format!("{} are among the seeks", l.len()) })),
                }
            }
        };
        match r {
            Ok((icon, text)) => cx.undo_toast(icon, text, "seek-undo", Json::Null),
            Err(e) => cx.toast("triangle-alert", e),
        }
    }

    /// Puts saved searches from elsewhere among those of this app.
    pub fn bring_seeks(&mut self, cx: &mut Cx, paths: Vec<String>) {
        self.seek_do(cx, Todo::Bring(paths, String::new()));
    }

    fn seek_menu(&self, ui: &mut Ui, s: &Saved, todo: &mut Option<Todo>) {
        let id = s.id();
        pop::menu_title(ui, &s.name);
        let hops = self.seeks.hops;
        if pop::menu_item(ui, if hops { "rocket" } else { "eye" }, if hops { "Go there" } else { "Show it" }, "").clicked() {
            *todo = Some(Todo::Show(s.clone()));
        }
        if s.path.is_none() {
            return;
        }
        if pop::menu_item(ui, "save", if hops { "Come back to what is open now instead" } else { "Save what is shown now under this name" }, "").clicked() {
            *todo = Some(Todo::Over(s.clone()));
        }
        if pop::menu_item(ui, "sliders-horizontal", "Change it", "").clicked() {
            *todo = Some(Todo::Change(id.clone()));
        }
        if pop::menu_item(ui, "pencil", "Rename", "").clicked() {
            *todo = Some(Todo::Name(id.clone(), s.name.clone()));
        }
        self.move_menu(ui, &id, &s.folder, todo);
        pop::menu_line(ui);
        if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() {
            *todo = Some(Todo::Delete(id));
        }
    }

    fn move_menu(&self, ui: &mut Ui, id: &str, at: &str, todo: &mut Option<Todo>) {
        let base = self.seeks.base();
        let ours = |f: &str| if base.is_empty() { f != HOPS && !f.starts_with("Hops/") } else { f.starts_with("Hops/") };
        let l: Vec<String> = self.shelf.borrow().folders.iter().filter(|f| ours(f) && *f != at && *f != id && !f.starts_with(&format!("{id}/"))).cloned().collect();
        if l.is_empty() && at == base {
            return;
        }
        pop::submenu(ui, "folder-input", "Move to", |ui| {
            if at != base && pop::menu_item(ui, "corner-left-up", "No folder", "").clicked() {
                *todo = Some(Todo::Move(id.into(), base.into()));
            }
            for f in l {
                if pop::menu_item(ui, "folder", &f.replace('/', " / "), "").clicked() {
                    *todo = Some(Todo::Move(id.into(), f));
                }
            }
        });
    }

    fn folder_menu(&self, ui: &mut Ui, id: &str, todo: &mut Option<Todo>) {
        pop::menu_title(ui, last(id));
        if pop::menu_item(ui, "folder-plus", "Add a folder in it", "").clicked() {
            *todo = Some(Todo::NewFolder(id.into()));
        }
        if pop::menu_item(ui, "pencil", "Rename", "").clicked() {
            *todo = Some(Todo::Name(id.into(), last(id).into()));
        }
        self.move_menu(ui, id, id.rsplit_once('/').map_or("", |x| x.0), todo);
        pop::menu_line(ui);
        if pop::menu_danger(ui, "trash-2", "Delete with all that is in it", "").clicked() {
            *todo = Some(Todo::Delete(id.into()));
        }
    }

    /// What is in a folder, as a menu.
    fn folder_drop(&self, ui: &mut Ui, at: &str, todo: &mut Option<Todo>) {
        let (folders, seeks) = self.shelf.borrow().below(at);
        if folders.is_empty() && seeks.is_empty() {
            ui.faint("Nothing is in it yet. Drag seeks onto it.");
        }
        for f in &folders {
            pop::submenu(ui, "folder", last(f), |ui| self.folder_drop(ui, f, todo));
        }
        for s in &seeks {
            if pop::menu_item(ui, if self.is(s) { "check" } else { &s.icon }, &s.name, "").tip(self.about_seek(s)).clicked() {
                *todo = Some(Todo::Show(s.clone()));
            }
        }
    }

    /// Whether it is what is shown now. Of a hop: whether that is open.
    fn is_on(&self, s: &Saved) -> bool {
        if !crate::mini::is_hop(s) {
            return self.is(s);
        }
        self.mini.as_ref().and_then(|m| m.here.as_ref()).is_some_and(|h| s.seek.search.as_ref().and_then(|x| x.find.as_ref()) == Some(&h.find))
    }

    /// What a saved search does, for its tooltip.
    fn about_seek(&self, s: &Saved) -> String {
        if s.path.is_none() {
            return if s.about.is_empty() { "Shows this search".into() } else { s.about.clone() };
        }
        let parts = s.parts();
        let l: Vec<&str> = PARTS.iter().zip(parts).filter(|p| p.1).map(|p| p.0.0).collect();
        let mut out = if crate::mini::is_hop(s) {
            let (path, at) = crate::mini::hop_to(s);
            format!("Goes to {path}{}", if at.is_some() { ", where it was scrolled to" } else { "" })
        } else {
            format!("Brings back: {}", l.join(", ").to_lowercase())
        };
        if let Some(k) = &s.seek.hotkey {
            out.push_str(&format!("\nHotkey: {k}{}", if s.seek.twice { ", pressed twice" } else { "" }));
        }
        if let Some(w) = &s.seek.word {
            out.push_str(&format!("\nWord in the search bar: {w}"));
        }
        out
    }

    // ---- The section.

    pub(crate) fn seeks_section(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let form = if !v.flat { Form::Tree } else if ui.available_height() >= th(ui).row() * 1.9 { Form::Bricks } else { Form::Row };
        self.seeks_as(ui, cx, form, false);
    }

    /// `turns`: a button goes on to the next form. True if it was clicked.
    pub(crate) fn seeks_as(&mut self, ui: &mut Ui, cx: &mut Cx, form: Form, turns: bool) -> bool {
        let mut todo = None;
        let turned = if form == Form::Tree { self.seeks_tree(ui, cx, turns, &mut todo) } else { self.seeks_flat(ui, cx, form, turns, &mut todo) };
        if form != Form::Tree {
            self.naming_pop(ui, cx);
        }
        if let Some(d) = todo {
            self.seek_do(cx, d);
        }
        turned
    }

    fn seeks_flat(&mut self, ui: &mut Ui, cx: &mut Cx, form: Form, turns: bool, todo: &mut Option<Todo>) -> bool {
        let base = self.seeks.base();
        let made = self.seeks.made.take();
        let (mut folders, seeks, can) = { let s = self.shelf.borrow(); let (f, l) = s.below(base); (f, l, s.folder.is_some()) };
        folders.retain(|f| f != HOPS);
        let mut l = vec![];
        if can {
            l.extend([Piece::Save, Piece::Add]);
        }
        if turns {
            l.push(Piece::Turn);
        }
        if !l.is_empty() {
            l.push(Piece::Line);
        }
        // Those that the app brings are first.
        let (own, others): (Vec<Saved>, Vec<Saved>) = seeks.into_iter().partition(|s| s.path.is_none());
        l.extend(own.into_iter().map(|s| Piece::Seek(Box::new(s))));
        l.extend(folders.into_iter().map(Piece::Folder));
        l.extend(others.into_iter().map(|s| Piece::Seek(Box::new(s))));
        let icon = Btn::new("").icon("x").needs(ui);
        let round = self.save_high(&th(ui), form);
        let needs: Vec<(f32, bool)> = l.iter().map(|p| match p {
            Piece::Save => (round, false),
            Piece::Add | Piece::Turn => (icon, false),
            Piece::Line => (5.0, false),
            Piece::Seek(s) => (Btn::new(s.name.as_str()).icon(s.icon.as_str()).needs(ui).min(260.0), true),
            Piece::Folder(f) => (Btn::new(last(f)).icon("folder").arrow().needs(ui).min(260.0), true),
        }).collect();
        ui.spacing_mut().item_spacing.x = 3.0;
        let mut turned = false;
        let high = th(ui).row() + ui.spacing().item_spacing.y;
        let sum = needs.iter().map(|n| n.0 + 3.0).sum::<f32>() - 3.0;
        let room = ui.available_width();
        let start = ui.available_rect_before_wrap();
        let mut one = |ui: &mut Ui, n: usize, w: f32| turned |= self.piece(ui, cx, &l[n], w, form, todo);
        ui.spacing_mut().interact_size.y = round;
        // What has just been made is brought into sight, or the folder that it is in.
        let made = made.and_then(|id| l.iter().position(|p| match p { Piece::Seek(s) => s.id() == id, Piece::Folder(f) => id == *f || id.starts_with(&format!("{f}/")), _ => false }));
        if form == Form::Row && sum > room {
            // The buttons for all of them stay where they are, and the seeks scroll beside them.
            let from = l.iter().position(|p| matches!(p, Piece::Line)).map_or(0, |n| n + 1);
            ui.horizontal_top(|ui| {
                ui.horizontal(|ui| needs.iter().enumerate().take(from).for_each(|(n, w)| one(ui, n, w.0)));
                flow::strip(ui, "seeks", |ui| for (n, w) in needs.iter().enumerate().skip(from) {
                    let at = ui.cursor().min;
                    one(ui, n, w.0);
                    if made == Some(n) {
                        ui.scroll_to_rect(Rect::from_min_max(at, ui.min_rect().max), None);
                    }
                });
            });
        } else {
            if let Some(n) = made {
                flow::bring(ui, "seeks", n);
            }
            let rows = if form == Form::Row { 1 } else { ((start.height() + 6.0) / high).floor().max(1.0) as usize };
            flow::bricks(ui, "seeks", &needs, rows, &mut one);
        }
        turned
    }

    /// How high the round button is that saves: no higher than the others in several rows, and where there is little room.
    fn save_high(&self, t: &metalcore::Theme, form: Form) -> f32 {
        if form == Form::Row && self.mini.is_none() { Btn::around(t) } else { t.row() }
    }

    fn piece(&self, ui: &mut Ui, cx: &mut Cx, p: &Piece, w: f32, form: Form, todo: &mut Option<Todo>) -> bool {
        match p {
            Piece::Save => {
                let hops = self.seeks.hops;
                let can = !hops || self.mini.as_ref().is_some_and(|m| m.here.is_some());
                let b = Btn::new("").icon("arrow-up").big().high(self.save_high(&th(ui), form)).on(self.saving.as_ref().is_some_and(|s| s.hop.is_some() == hops));
                let b = if hops { b.tip(if can { "Save what is open now, to come back to it" } else { "Nothing is open that one could come back to" }) } else { b.tip("Save this search as a seek").hot("Ctrl+S") };
                if ui.add_enabled(can, b).clicked() {
                    *todo = Some(Todo::Save);
                }
            }
            Piece::Add => {
                if ui.ico("folder-plus", "Add Folder").clicked() {
                    *todo = Some(Todo::NewFolder(self.seeks.base().into()));
                }
            }
            Piece::Turn => {
                let (_, icon, tip) = FORMS.iter().find(|f| f.0 == form).copied().unwrap_or(FORMS[0]);
                return ui.ico(icon, tip).clicked();
            }
            Piece::Line => {
                nest::divider(ui);
            }
            Piece::Seek(s) => {
                let r = ui.add(Btn::new(s.name.as_str()).icon(s.icon.as_str()).on(self.is_on(s)).wide(w).drag().tip(self.about_seek(s)));
                if r.clicked() {
                    *todo = Some(Todo::Show((**s).clone()));
                }
                if s.path.is_some() {
                    cx.drag(&r, || Load { kind: "seek".into(), icon: s.icon.clone(), text: s.name.clone(), items: vec![s.id()], ..Default::default() });
                }
                pop::context_menu(&r, |ui| self.seek_menu(ui, s, todo));
            }
            Piece::Folder(f) => {
                let over = |r: &egui::Response, cx: &Cx| cx.over(r, &["seek", "items"]).is_some();
                let b = Btn::new(last(f)).icon("folder").arrow().wide(w).drag();
                let r = ui.add(b.tip("A folder of seeks"));
                if over(&r, cx) {
                    pop::outline(ui, r.rect, th(ui).c.accent);
                }
                self.drop_in(&r, cx, f, todo);
                cx.drag(&r, || Load { kind: "seek".into(), icon: "folder".into(), text: last(f).into(), items: vec![f.clone()], ..Default::default() });
                pop::context_menu(&r, |ui| self.folder_menu(ui, f, todo));
                pop::menu(&r, |ui| self.folder_drop(ui, f, todo));
            }
        }
        false
    }

    /// Something that is let go over a folder goes into it.
    fn drop_in(&self, r: &egui::Response, cx: &Cx, folder: &str, todo: &mut Option<Todo>) {
        if let Some(l) = cx.dropped(r, &["seek", "items"]) {
            *todo = match l.kind.as_str() {
                "seek" => l.items.into_iter().next().filter(|id| id != folder).map(|id| Todo::Move(id, folder.into())),
                _ => Some(Todo::Bring(l.items, folder.into())),
            };
        }
    }

    /// Another name, where there is no room to write it in place.
    fn naming_pop(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some((id, mut s, mut fresh)) = self.seeks.naming.take() else { return };
        let mut entered = false;
        let at = ui.max_rect();
        let p = Pop::long(("seek-name", ui.scope_id()), "pencil", if id.ends_with(".seek") { "Rename Seek" } else { "Name of the Folder" }).at(pos2((at.center().x - 150.0).max(6.0), at.max.y + 10.0)).wide(300.0).confirm(Some("Rename")).can(!s.trim().is_empty()).show(ui.ctx(), |ui| {
            let w = ui.available_width();
            let f = Field::new(&mut s).faint("Name").wide(w).focus(fresh).show(ui);
            fresh &= !f.has_focus();
            entered = f.entered;
        });
        match p.ended {
            Some(Ended::Left) => {}
            None if !entered => self.seeks.naming = Some((id, s, fresh)),
            _ => self.rename_seek(cx, &id, &s),
        }
    }

    fn rename_seek(&mut self, cx: &mut Cx, id: &str, name: &str) {
        if name.trim().is_empty() || name.trim() == last(id) {
            return;
        }
        if let Err(e) = self.shelf.borrow_mut().rename(id, name) {
            cx.toast("triangle-alert", e);
        }
    }

    fn seeks_tree(&mut self, ui: &mut Ui, cx: &mut Cx, turns: bool, todo: &mut Option<Todo>) -> bool {
        let t = th(ui);
        let id = ui.scope_id().with("seeks");
        let mut turned = false;
        let w = ui.available_width();
        Field::new(&mut self.seeks.find).icon("search").faint(if self.seeks.hops { "Search hops" } else { "Search seeks" }).clear().wide(w).show(ui);
        let can = self.shelf.borrow().folder.is_some();
        if can || turns {
            flow::middle(ui, |ui| {
                if can {
                    self.piece(ui, cx, &Piece::Save, 0.0, Form::Tree, todo);
                    self.piece(ui, cx, &Piece::Add, 0.0, Form::Tree, todo);
                }
                turned = turns && self.piece(ui, cx, &Piece::Turn, 0.0, Form::Tree, todo);
            });
        }
        let words: Vec<String> = self.seeks.find.to_lowercase().split_whitespace().map(String::from).collect();
        let mut rows: Vec<(usize, Result<Saved, (String, bool)>)> = vec![];
        list(&self.shelf.borrow(), &self.seeks, &words, self.seeks.base(), 0, &mut rows);
        let mut cols = vec![
            Col::new("name", "", "Name", 90.0),
            Col::new("visits", "eye", "", 28.0).tip("How many times it was run"),
            Col::new("results", "(R)", "", 32.0).tip("How many results it had the last time"),
            Col::new("saves", "circle-dot", "", 42.0).tip("What it brings back"),
        ];
        cols.extend(MORE.iter().filter(|m| self.seeks.more.contains(m.0)).map(|m| Col::new(m.0, "", m.1, m.2)));
        let twigs: Vec<Twig> = rows.iter().map(|(d, x)| Twig { depth: *d, arrow: x.is_err() }).collect();
        let kinds = self.source.kinds();
        let now = cx.now();
        let mut turn = None;
        let mut naming = self.seeks.naming.take();
        let mut named = None;
        let mut fold = None;
        let sort = self.seeks.sort.clone();
        // What has just been made is brought into sight.
        let made = self.seeks.made.take().and_then(|id| rows.iter().position(|r| match &r.1 { Ok(s) => s.id() == id, Err((f, _)) => *f == id }));
        let me = &*self;
        let out = Outline::new(id, &cols).sort(sort.as_ref().map(|s| (s.0.as_str(), s.1))).more(t.row()).reveal(made).show(ui, &twigs, |ui, spot| {
            let (key, icon, title, open) = match &rows[spot.n].1 {
                Ok(s) => (s.id(), s.icon.as_str(), s.name.as_str(), None),
                Err((f, open)) => (f.clone(), if *open { "folder-open" } else { "folder" }, last(f), Some(*open)),
            };
            let r = ui.interact(spot.open, id.with(("row", &key)), Sense::click_and_drag());
            metalcore::fingers::held_first(&r);
            let on = rows[spot.n].1.as_ref().is_ok_and(|s| me.is_on(s));
            let over = open.is_some() && cx.over(&r, &["seek", "items"]).is_some();
            outline::row_back(ui, &t, spot.all, on || over, r.hovered());
            if let Some((_, text, fresh)) = naming.as_mut().filter(|n| n.0 == key) {
                Node { open, icon, color: t.c.accent_2_light, title: "", ink: t.c.text, font: t.font() }.paint(ui, spot.name);
                let f = flow::within(ui, spot.name.with_min_x(spot.name.min.x + 33.0), "naming", |ui| Field::new(text).wide(ui.available_width()).focus(*fresh).show(ui));
                *fresh &= !f.has_focus();
                if f.entered || f.done && !*fresh {
                    named = Some((key.clone(), text.clone()));
                }
                return;
            }
            let color = if open.is_some() { t.c.accent_2_light } else { t.c.text_2 };
            Node { open, icon, color, title, ink: if on { t.c.text_strong } else { t.c.text }, font: t.font() }.paint(ui, spot.name);
            match &rows[spot.n].1 {
                Ok(s) => {
                    let (visits, results) = me.shelf.borrow().count(&key);
                    outline::cell(ui, spot.cells[0], &if visits > 0 { visits.to_string() } else { String::new() }, t.small(), t.c.muted);
                    outline::cell(ui, spot.cells[1], &results.filter(|_| s.parts()[0]).map_or(String::new(), |n| n.to_string()), t.small(), t.c.muted);
                    let mut dots: Vec<f32> = PARTS.iter().zip(s.parts()).filter(|p| p.1).map(|p| p.0.1).collect();
                    if s.seek.word.is_some() {
                        dots.push(0.0);
                    }
                    let q = spot.cells[2];
                    for (n, h) in dots.iter().enumerate() {
                        ui.painter().circle_filled(pos2(q.center().x + (n as f32 - (dots.len() as f32 - 1.0) / 2.0) * 7.5, q.center().y), 2.7, t.hue(*h));
                    }
                    for (c, q) in cols.iter().zip([Rect::NOTHING].iter().chain(&spot.cells)).skip(4) {
                        let text = match c.name.as_str() {
                            "type" => kinds.iter().find(|k| k.name == s.kind()).map_or("Any".into(), |k| k.title.clone()),
                            "made" if s.made > 0 => umodo_sdk::explore::say_time(&json!(umodo_formats::time::utc_text(s.made)), &now),
                            "keys" => s.seek.hotkey.clone().unwrap_or_default(),
                            "word" => s.seek.word.clone().unwrap_or_default(),
                            _ => String::new(),
                        };
                        outline::cell(ui, *q, &text, t.small(), t.c.muted);
                    }
                    if r.clicked() {
                        *todo = Some(Todo::Show(s.clone()));
                    }
                    pop::context_menu(&r, |ui| me.seek_menu(ui, s, todo));
                    if s.path.is_some() {
                        cx.drag(&r, || Load { kind: "seek".into(), icon: s.icon.clone(), text: s.name.clone(), items: vec![key.clone()], ..Default::default() });
                    }
                    let mut tip = me.about_seek(s);
                    if s.seek.word.is_some() && !tip.contains("Word") {
                        tip.push_str("\nMacro");
                    }
                    r.tip_head(&s.icon, &s.name, tip);
                }
                Err((f, open)) => {
                    if r.clicked() {
                        fold = Some((f.clone(), !*open));
                    }
                    me.drop_in(&r, cx, f, todo);
                    cx.drag(&r, || Load { kind: "seek".into(), icon: "folder".into(), text: last(f).into(), items: vec![f.clone()], ..Default::default() });
                    pop::context_menu(&r, |ui| me.folder_menu(ui, f, todo));
                }
            }
        }, |r, _| {
            pop::context_menu(r, |ui| {
                pop::menu_title(ui, "Columns");
                for (name, title, _) in MORE {
                    if pop::menu_check(ui, me.seeks.more.contains(name), title, "").clicked() {
                        turn = Some(name);
                    }
                }
            });
        });
        // Out of all folders.
        if todo.is_none() {
            let base = self.seeks.base();
            self.drop_in(&out.ground, cx, base, todo);
            if let Some(Todo::Move(id, to)) = todo && id.rsplit_once('/').map_or("", |x| x.0) == to.as_str() {
                *todo = None;
            }
        }
        if rows.is_empty() {
            ui.vertical_centered(|ui| ui.faint(if words.is_empty() { "Nothing is saved yet." } else { "Nothing is called so." }));
        }
        if let Some((f, open)) = fold {
            if open { self.seeks.open.insert(f); } else { self.seeks.open.remove(&f); }
        }
        if let Some(n) = turn && !self.seeks.more.remove(n) {
            self.seeks.more.insert(n.into());
        }
        if let Some(HeadDid::Sort(n)) = out.did {
            let c = cols[n].name.clone();
            self.seeks.sort = match self.seeks.sort.take() {
                Some((s, false)) if s == c => Some((c, true)),
                Some((s, true)) if s == c => None,
                _ => Some((c, false)),
            };
        }
        match named {
            Some((id, s)) => self.rename_seek(cx, &id, &s),
            None if ui.input(|i| i.key_pressed(egui::Key::Escape)) => {}
            None => self.seeks.naming = naming,
        }
        turned
    }

    /// The hotkeys that somebody gave to saved searches, as the shell wants them.
    pub(crate) fn seek_hotkeys(shelf: &Shelf) -> Vec<(String, String, umodo_host::Args)> {
        shelf.seeks.iter().filter_map(|s| {
            let k = s.seek.hotkey.clone().filter(|_| s.path.is_some())?;
            Some((format!("{k}{}", if s.seek.twice { " twice" } else { "" }), "seek-take".to_string(), json!({ "seek": s.id() }).into()))
        }).collect()
    }
}

fn warn(ui: &mut Ui, text: &str) {
    let t = th(ui);
    ui.horizontal(|ui| {
        ui.ent("triangle-alert", "");
        ui.add(egui::Label::new(egui::RichText::new(text).font(t.small()).color(t.c.danger_text)).wrap());
    });
}

/// The rows of the tree: folders come first, and what is in them if they are open. With words, all that has one of them in its
/// name, with the folders that it is in.
fn list(shelf: &Shelf, s: &Seeks, words: &[String], at: &str, depth: usize, out: &mut Vec<(usize, Result<Saved, (String, bool)>)>) {
    let fits = |name: &str| { let n = name.to_lowercase(); words.iter().all(|w| n.contains(w.as_str())) };
    let (folders, mut seeks) = shelf.below(at);
    for f in folders.into_iter().filter(|f| f != HOPS) {
        let open = s.open.contains(&f) || !words.is_empty();
        let from = out.len();
        out.push((depth, Err((f.clone(), open))));
        if open {
            // A folder whose own name fits shows all that is in it.
            list(shelf, s, if fits(last(&f)) { &[] } else { words }, &f, depth + 1, out);
        }
        if !words.is_empty() && out.len() == from + 1 && !fits(last(&f)) {
            out.pop();
        }
    }
    if let Some((by, down)) = &s.sort {
        let key = |x: &Saved| -> (u64, String) {
            let c = shelf.count(&x.id());
            match by.as_str() {
                "visits" => (c.0, String::new()),
                "results" => (c.1.unwrap_or(0), String::new()),
                "saves" => (x.parts().iter().filter(|p| **p).count() as u64, String::new()),
                "made" => (x.made as u64, String::new()),
                "type" => (0, x.kind().into()),
                "keys" => (0, x.seek.hotkey.clone().unwrap_or_default()),
                "word" => (0, x.seek.word.clone().unwrap_or_default()),
                _ => (0, x.name.to_lowercase()),
            }
        };
        seeks.sort_by(|a, b| { let o = key(a).cmp(&key(b)); if *down { o.reverse() } else { o } });
    }
    out.extend(seeks.into_iter().filter(|x| fits(&x.name)).map(|x| (depth, Ok(x))));
}

/// Whether a saved search only holds infos, or only a view: these are presets.
pub(crate) fn preset_of(s: &Saved, part: usize, kind: &str) -> bool {
    let p = s.parts();
    s.path.is_some() && p[part] && p.iter().filter(|x| **x).count() == 1 && (s.kind().is_empty() || s.kind() == kind)
}
