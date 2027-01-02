//! A space: a folder whose files are the boxes of one canvas. Where they lie is in `_space/idex/_.ican`, and what is in them in
//! files of their own. An hwire between two boxes makes one page of them, and cutting it takes the page apart again: what is
//! seen is what is on disk.

use crate::file::{Doc, Form, ending, free, name_of, page_at};
use crate::flat::Goes;
use crate::page::{Block, Do, Kind, Page, Sel, Spot};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Instant, SystemTime};
use umodo_formats::address::{Address, path_text};
use umodo_formats::doc::File;
use umodo_formats::history::History;
use umodo_formats::ids;
use umodo_formats::types::canvas::{Canvas, Line, LineType, Pages, Thing};
use umodo_formats::types::common::{Head, Link};

// ---- Pages that are open.

/// A page that is open, in one place or in several.
pub struct Live {
    pub doc: Doc,
    /// Its title is being typed: its file isn't renamed with every letter.
    pub busy: bool,
    pub trouble: Option<String>,
    changed: (u64, Instant),
    looked: Instant,
}

pub type Shared = Rc<RefCell<Live>>;

/// What came of looking after a page.
#[derive(Debug, PartialEq)]
pub enum Kept {
    Nothing,
    Saved,
    /// Its file has another name now, or its first one.
    Renamed,
    /// Somebody else has changed it.
    Reread,
    Trouble(String),
}

impl Live {
    pub fn new(doc: Doc) -> Shared {
        Rc::new(RefCell::new(Live { changed: (doc.page.version, Instant::now()), looked: Instant::now(), busy: false, trouble: None, doc }))
    }

    /// Writes down what has been still for a moment, or all of it, and takes in what others wrote.
    pub fn keep(&mut self, all: bool) -> Kept {
        let v = self.doc.page.version;
        if self.changed.0 != v {
            self.changed = (v, Instant::now());
        }
        let busy = std::mem::take(&mut self.busy);
        let still = self.changed.1.elapsed().as_secs_f32();
        let title = !busy && self.doc.wants_name();
        if (self.doc.is_changed() || title) && (all || still > 0.8) {
            let was = self.doc.path.clone();
            let r = self.doc.save().and_then(|_| if busy && !all { Ok(false) } else { self.doc.name_after_title() });
            // Not again and again, if it can't be written.
            self.changed.1 = Instant::now();
            let new = r.as_ref().err() != self.trouble.as_ref();
            self.trouble = r.err();
            return match &self.trouble {
                Some(e) if new => Kept::Trouble(e.clone()),
                _ if self.doc.path != was => Kept::Renamed,
                _ => Kept::Saved,
            };
        }
        if self.looked.elapsed().as_secs_f32() > 1.0 {
            self.looked = Instant::now();
            if self.doc.is_old() && self.doc.look_again().is_ok() {
                return Kept::Reread;
            }
        }
        Kept::Nothing
    }
}

/// All pages that are open. A file is only open once, wherever it shows.
#[derive(Default)]
pub struct Docs(Vec<Weak<RefCell<Live>>>);

impl Docs {
    pub fn get(&mut self, p: &Path) -> Result<Shared, String> {
        let at = page_at(p);
        if let Some(l) = self.all().into_iter().find(|l| l.try_borrow().is_ok_and(|l| l.doc.path.as_deref() == Some(&at))) {
            return Ok(l);
        }
        let l = Live::new(Doc::open(p)?);
        self.0.push(Rc::downgrade(&l));
        Ok(l)
    }

    pub fn put(&mut self, d: Doc) -> Shared {
        let l = Live::new(d);
        self.0.push(Rc::downgrade(&l));
        l
    }

    pub fn all(&mut self) -> Vec<Shared> {
        self.0.retain(|w| w.strong_count() > 0);
        self.0.iter().filter_map(Weak::upgrade).collect()
    }
}

// ---- The space.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    /// A page, or a file that is shown as one.
    Page,
    Space,
}

/// Something in the folder that is a box, or a tree of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// What the canvas calls it: its path in the space.
    pub name: String,
    pub path: PathBuf,
    pub what: Sort,
    pub size: u64,
    pub time: Option<SystemTime>,
}

/// A box of a page: the page, and the key of the box's line in it.
#[derive(Clone)]
pub struct Place {
    pub page: Shared,
    pub key: u64,
}

struct Step {
    what: String,
    canvas: Canvas,
    /// Texts as they were. None: there was no such file.
    texts: Vec<(PathBuf, Option<Vec<u8>>)>,
    /// Files that went elsewhere: from where, and to where.
    moved: Vec<(PathBuf, PathBuf)>,
    /// Pages that have another file now: which one before, and which one after.
    pages: Vec<(PathBuf, PathBuf)>,
}

pub struct Space {
    pub root: PathBuf,
    pub file: File<Canvas>,
    pub entries: Vec<Entry>,
    /// Its ordinary folders, also those without anything in them: "Trip", "Trip/Pictures".
    pub folders: Vec<String>,
    /// Something is drawn on its canvas itself.
    pub drawn: bool,
    /// Another number after each change.
    pub version: u64,
    saved: u64,
    changed: Instant,
    scanned: Option<Instant>,
    read: Instant,
    seen: Option<SystemTime>,
    undo: Vec<Step>,
    redo: Vec<Step>,
}

/// The order that people expect: capitals don't count, and `2` comes before `10`.
pub fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    umodo_formats::query::natural(&a.to_lowercase(), &b.to_lowercase())
}

/// Files that belong to others, or that no person wants to see on a canvas.
pub(crate) fn is_beside(name: &str, all: &[String]) -> bool {
    let low = name.to_lowercase();
    if name.starts_with(['.', '~', '$']) || matches!(low.as_str(), "desktop.ini" | "thumbs.db" | "_.stak" | "_.boxy") || low.ends_with(".tcore") || low.ends_with(".tmp") || low.ends_with(".proxy") {
        return true;
    }
    for end in [".boxy", ".udoo"] {
        // What a person said about a file, and what a program says about itself.
        if let Some(of) = low.strip_suffix(end)
            && all.iter().any(|o| o.to_lowercase() == of || end == ".udoo" && o.len() > of.len() && o.to_lowercase().strip_prefix(of).is_some_and(|r| r.starts_with('.') && !r.ends_with(".udoo") && !r.ends_with(".boxy")))
        {
            return true;
        }
    }
    false
}

fn scan(root: &Path, dir: &Path, deep: usize, out: &mut Vec<Entry>, folders: &mut Vec<String>) {
    let Ok(l) = std::fs::read_dir(dir) else { return };
    let mut l: Vec<(String, bool, std::fs::DirEntry)> = l.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.file_type().is_ok_and(|t| t.is_dir()), e)).collect();
    l.sort_by(|a, b| by_name(&a.0, &b.0));
    let names: Vec<String> = l.iter().map(|x| x.0.clone()).collect();
    for (name, folder, e) in &l {
        if out.len() > 4000 || is_beside(name, &names) || name == "_space" {
            continue;
        }
        let p = e.path();
        let mut add = |p: &Path, what: Sort| {
            let m = std::fs::metadata(p).ok();
            out.push(Entry { name: rel(root, p), path: p.into(), what, size: m.as_ref().map_or(0, |m| m.len()), time: m.and_then(|m| m.modified().ok()) });
        };
        if *folder {
            if p.join("_space").is_dir() {
                add(&p, Sort::Space);
            } else if let Some(i) = ["_.stak", "_.boxy"].iter().map(|n| p.join(n)).find(|i| i.is_file()) {
                add(&i, Sort::Page);
            } else if deep < 8 {
                folders.push(rel(root, &p));
                scan(root, &p, deep + 1, out, folders);
            }
        } else {
            add(&p, Sort::Page);
        }
    }
}

/// A path as the canvas says it.
pub fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

fn grab(p: &Path) -> (PathBuf, Option<Vec<u8>>) {
    (p.into(), std::fs::read(p).ok())
}

impl Space {
    /// The folder of the space that something is in.
    pub fn of(p: &Path) -> Option<PathBuf> {
        p.ancestors().find(|a| a.join("_space").is_dir()).map(Path::to_path_buf)
    }

    /// What the canvas calls something that lies in the space. What was written around a file is that file's box.
    pub fn called(&self, p: &Path) -> String {
        let n = rel(&self.root, p);
        n.strip_suffix(".boxy").filter(|n| self.root.join(n).is_file()).map(str::to_string).unwrap_or(n)
    }

    /// Makes a folder a space.
    pub fn make(root: &Path) -> Result<(), String> {
        let at = root.join("_space");
        std::fs::create_dir_all(at.join("idex")).map_err(|e| format!("{} can't be made: {e}", at.display()))?;
        let id = at.join("id.json");
        if !id.exists() {
            let name = root.file_name().unwrap_or_default().to_string_lossy();
            umodo_formats::disk::write(&id, &format!("{}\n", serde_json::to_string_pretty(&serde_json::json!({"umodo": "space/1", "title": name, "id": ids::long(), "made": umodo_formats::time::utc_text(umodo_formats::time::Now::here().at)})).unwrap_or_default()))?;
        }
        Ok(())
    }

    pub fn open(root: &Path) -> Result<Space, String> {
        let mut s = Space::begin(root)?;
        s.look(true);
        Ok(s)
    }

    /// The same without looking what is in its folder: for a page that only wants to know how pages look here.
    pub fn begin(root: &Path) -> Result<Space, String> {
        if !root.is_dir() {
            return Err(format!("{} isn't there", root.display()));
        }
        let at = root.join("_space/idex/_.ican");
        let file = if at.exists() { File::<Canvas>::load(&at).map_err(|e| e.to_string())? } else { File::new(Canvas { head: Head { umodo: "ican/1".into(), ..Default::default() }, ..Default::default() }) };
        let mut s = Space { root: root.into(), file, entries: vec![], folders: vec![], drawn: false, version: 1, saved: 1, changed: Instant::now(), scanned: None, read: Instant::now(), seen: None, undo: vec![], redo: vec![] };
        s.seen = std::fs::metadata(s.path()).ok().and_then(|m| m.modified().ok());
        Ok(s)
    }

    /// Its folder has another name now.
    pub fn moved_to(&mut self, to: &Path) {
        let was = std::mem::replace(&mut self.root, to.into());
        let turn = |p: &mut PathBuf| if let Ok(r) = p.strip_prefix(&was) { *p = to.join(r) };
        self.entries.iter_mut().for_each(|e| turn(&mut e.path));
        for s in self.undo.iter_mut().chain(&mut self.redo) {
            s.texts.iter_mut().for_each(|t| turn(&mut t.0));
            s.moved.iter_mut().chain(&mut s.pages).for_each(|m| { turn(&mut m.0); turn(&mut m.1); });
        }
    }

    /// When its folder was looked through the last time.
    pub fn looked(&self) -> Option<Instant> {
        self.scanned
    }

    pub fn path(&self) -> PathBuf {
        self.root.join("_space/idex/_.ican")
    }

    /// Everything that is drawn on its canvas is in one file.
    pub fn drawing(root: &Path) -> PathBuf {
        root.join("_space/idex/_.draw")
    }

    pub fn name(&self) -> String {
        self.root.file_name().unwrap_or_default().to_string_lossy().into()
    }

    pub fn canvas(&self) -> &Canvas {
        &self.file.data
    }

    /// How its pages look, for all that a page doesn't say itself.
    pub fn pages(&self) -> Pages {
        self.file.data.pages.clone().unwrap_or_default()
    }

    /// Sets how its pages look, in one step for what is changed bit by bit.
    pub fn dress(&mut self, f: impl FnOnce(&mut Pages)) {
        let mut p = self.pages();
        f(&mut p);
        if p != self.pages() {
            self.slide("Look of the pages", |c| c.pages = Some(p).filter(|p| *p != Pages::default()));
        }
    }

    /// Changes something again and again, as while a slider is dragged: one step for all of it.
    pub fn slide(&mut self, what: &str, f: impl FnOnce(&mut Canvas)) {
        if self.redo.is_empty() && self.undo.last().is_some_and(|s| s.what == what) && self.changed.elapsed().as_secs_f32() < 1.0 {
            self.quietly(f);
        } else {
            self.change(what, f);
        }
    }

    /// Looks what is in the folder, now and then. True: something is new, gone, or has another name.
    pub fn look(&mut self, now: bool) -> bool {
        if !now && self.scanned.is_some_and(|s| s.elapsed().as_secs_f32() < 1.5) {
            return false;
        }
        self.scanned = Some(Instant::now());
        self.reread();
        self.drawn = Space::drawing(&self.root).is_file();
        let (mut l, mut folders) = (vec![], vec![]);
        scan(&self.root, &self.root, 0, &mut l, &mut folders);
        let same = l.len() == self.entries.len() && l.iter().zip(&self.entries).all(|(a, b)| a.name == b.name && a.what == b.what) && folders == self.folders;
        if !same {
            // One is gone and another one of its kind is new: it was renamed.
            let gone: Vec<String> = self.entries.iter().filter(|e| !l.iter().any(|n| n.name == e.name)).map(|e| e.name.clone()).collect();
            let new: Vec<String> = l.iter().filter(|n| !self.entries.iter().any(|e| e.name == n.name)).map(|n| n.name.clone()).collect();
            if let ([a], [b]) = (&gone[..], &new[..])
                && ending(Path::new(a)) == ending(Path::new(b))
            {
                self.renamed(a, b);
            }
        }
        (self.entries, self.folders) = (l, folders);
        !same
    }

    /// The same for a page or a canvas that is open: now and then, and without a look at the folder. True: there is something else in it.
    pub fn freshen(&mut self) -> bool {
        let was = self.version;
        if self.read.elapsed().as_secs_f32() > 1.5 {
            self.reread();
        }
        self.version != was
    }

    /// Takes in what somebody else has written into the file of the canvas. As long as something here isn't written down yet, it
    /// waits: both come together when it is.
    pub fn reread(&mut self) {
        self.read = Instant::now();
        let p = self.path();
        let Some(time) = std::fs::metadata(&p).ok().and_then(|m| m.modified().ok()) else { return };
        if Some(time) == self.seen || self.saved != self.version {
            return;
        }
        // While somebody is still writing it, only a part of it is there.
        let young = time.elapsed().is_ok_and(|t| t.as_secs() < 3);
        if let Some(f) = File::<Canvas>::load(&p).ok().filter(|f| !young || f.mistake().is_none()) {
            (self.file, self.seen) = (f, Some(time));
            self.version += 1;
            self.saved = self.version;
        }
    }

    /// Writes the canvas down.
    pub fn save(&mut self, now: bool) -> Result<bool, String> {
        if self.saved == self.version || !now && self.changed.elapsed().as_secs_f32() < 0.8 {
            return Ok(false);
        }
        self.changed = Instant::now();
        let p = self.path();
        std::fs::create_dir_all(p.parent().unwrap_or(&self.root)).map_err(|e| e.to_string())?;
        self.file.save(&p)?;
        self.seen = std::fs::metadata(&p).ok().and_then(|m| m.modified().ok());
        self.saved = self.version;
        Ok(true)
    }

    pub fn is_changed(&self) -> bool {
        self.saved != self.version
    }

    // ---- Back and forth.

    fn step(&self, what: &str) -> Step {
        Step { what: what.into(), canvas: self.file.data.clone(), texts: vec![], moved: vec![], pages: vec![] }
    }

    fn done(&mut self, s: Step) {
        self.redo.clear();
        self.undo.push(s);
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.version += 1;
        self.changed = Instant::now();
    }

    /// Changes the canvas in one step that can be taken back.
    pub fn change(&mut self, what: &str, f: impl FnOnce(&mut Canvas)) {
        let s = self.step(what);
        f(&mut self.file.data);
        self.done(s);
    }

    /// Changes it without a step of its own: while something is dragged, and for what Umodo itself decides.
    pub fn quietly(&mut self, f: impl FnOnce(&mut Canvas)) {
        f(&mut self.file.data);
        self.version += 1;
        self.changed = Instant::now();
    }

    /// How many steps there are to take back.
    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    pub fn can_go(&self, forth: bool) -> Option<&str> {
        if forth { self.redo.last() } else { self.undo.last() }.map(|s| s.what.as_str())
    }

    pub fn go_back(&mut self, forth: bool, docs: &mut Docs) -> Option<String> {
        let s = if forth { self.redo.pop() } else { self.undo.pop() }?;
        let mut now = self.step(&s.what);
        now.texts = s.texts.iter().map(|t| grab(&t.0)).collect();
        now.moved = s.moved.iter().rev().map(|(a, b)| (b.clone(), a.clone())).collect();
        now.pages = s.pages.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
        for (from, to) in s.moved.iter().rev() {
            if let Some(d) = from.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::rename(to, from);
        }
        for (p, was) in &s.texts {
            match was {
                Some(b) => {
                    if let Some(d) = p.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(p, b);
                }
                None => drop(std::fs::remove_file(p)),
            }
        }
        // A folder that is left empty was made for this.
        for (p, _) in &s.texts {
            if let Some(d) = p.parent().filter(|d| *d != self.root) {
                let _ = std::fs::remove_dir(d);
            }
        }
        for (before, after) in &s.pages {
            for l in docs.all() {
                let mut l = l.borrow_mut();
                if l.doc.path.as_deref() == Some(after)
                    && let Ok(d) = Doc::open(before)
                {
                    l.doc.become_of(d);
                }
            }
        }
        self.file.data = s.canvas;
        self.version += 1;
        self.changed = Instant::now();
        self.look(true);
        if forth { self.undo.push(now) } else { self.redo.push(now) }
        Some(s.what)
    }

    // ---- What lies where.

    pub fn thing(&self, name: &str, id: Option<&str>) -> Option<&Thing> {
        self.file.data.things.good().find(|t| is(t, name, id))
    }

    /// Puts a box somewhere. `placed`: by hand.
    pub fn place(c: &mut Canvas, name: &str, id: Option<&str>, f: impl FnOnce(&mut Thing)) {
        if let Some(t) = c.things.good_mut().find(|t| is(t, name, id)) {
            return f(t);
        }
        let mut t = Thing { r#box: Some(name.into()), id: id.map(Into::into), ..Default::default() };
        f(&mut t);
        c.things.0.push(umodo_formats::types::common::Thing::Good(t));
    }

    /// A file has another name: what the canvas says about it goes on with it.
    pub fn renamed(&mut self, was: &str, now: &str) {
        if was == now {
            return;
        }
        self.quietly(|c| rename(c, was, now));
    }

    // ---- Wires that make pages.

    /// Puts a box, with all that is under it, below another one. Two pages become one, on disk too.
    pub fn join(&mut self, parent: &Place, child: &Place) -> Result<(), String> {
        if Rc::ptr_eq(&parent.page, &child.page) {
            let mut l = parent.page.borrow_mut();
            let p = &mut l.doc.page;
            let boxes = p.boxes();
            let at = |k: u64| boxes.iter().find(|b| b.key == k).ok_or("It isn't there any more");
            let (a, b) = (at(parent.key)?, at(child.key)?);
            if (b.own.start..b.end).contains(&a.own.start) {
                return Err("A box can't be under itself".into());
            }
            p.does(Spot::new(child.key, 0).into(), Do::Under { parent: parent.key, at: usize::MAX });
            return Ok(());
        }
        let (mut p, mut c) = (parent.page.borrow_mut(), child.page.borrow_mut());
        for d in [&mut p.doc, &mut c.doc] {
            if let Some(why) = &d.page.locked {
                return Err(why.clone());
            }
            d.save()?;
        }
        let mut s = self.step("Wire");
        let was = [p.doc.path.clone(), c.doc.path.clone()];
        s.texts = [&p.doc, &c.doc].iter().flat_map(|d| d.path.iter().filter(|_| d.form == Form::Own).flat_map(|f| [grab(f), grab(&History::beside(f))])).collect();
        let whole = c.doc.page.blocks.first().is_some_and(|b| b.key == child.key);
        // A file that isn't a page of its own becomes the content of a box.
        for (d, all) in [(&mut p.doc, true), (&mut c.doc, whole)] {
            if all && matches!(d.form, Form::Markdown | Form::Code)
                && let Some(f) = d.path.clone()
            {
                d.become_of(Doc::shown(&f));
            }
        }
        let keys = [parent.key, child.key];
        let (pk, ck) = (alive(&p.doc.page, keys[0]), alive(&c.doc.page, keys[1]));
        let (from, to) = (c.doc.folder().to_path_buf(), p.doc.folder().to_path_buf());
        let own_p: Vec<PathBuf> = p.doc.own_files().iter().map(|f| to.join(f)).collect();
        let mut branch = branch(&c.doc.page, ck);
        // Its files come along.
        let mut there: Vec<(PathBuf, PathBuf)> = vec![];
        for b in &mut branch {
            let Some(f) = own_file(b, &from) else { continue };
            if from != to {
                let new = if to.join(&f).exists() { free(&to, &name_of(Path::new(&f)), &format!(".{}", ending(Path::new(&f)))) } else { to.join(&f) };
                for (a, z) in with_companions(&from.join(&f), &new) {
                    if let Err(e) = std::fs::rename(&a, &z) {
                        there.iter().rev().for_each(|(a, z)| drop(std::fs::rename(z, a)));
                        return Err(held(&f, &e));
                    }
                    there.push((a, z));
                }
                b.line.file = Some(Link::At(new.file_name().unwrap_or_default().to_string_lossy().into()));
            } else {
                there.push((from.join(&f), from.join(&f)));
            }
        }
        branch.iter_mut().for_each(|b| rebase(b, &from, &to));
        let ids: Vec<Option<String>> = branch.iter().map(|b| b.line.id.clone()).collect();
        // Into the page.
        let steps = p.doc.page.version;
        let mut new_keys = vec![];
        p.doc.page.change("Wire", Sel::default(), |p| {
            let boxes = p.boxes();
            let Some(at) = boxes.iter().find(|b| b.key == pk) else { return };
            let (level, mut i) = (at.level, at.end);
            for mut b in branch {
                b.key = 0;
                b.raw = None;
                b.row = None;
                if b.kind == Kind::Box {
                    b.line.level = Some(b.level() + level + 1);
                }
                new_keys.push(p.put(i, b));
                i += 1;
            }
        });
        if p.doc.page.version == steps || new_keys.is_empty() {
            return Err("It isn't there any more".into());
        }
        if let Err(e) = p.doc.save() {
            let _ = p.doc.page.go_back(false, Sel::default());
            there.iter().rev().for_each(|(a, z)| drop(std::fs::rename(z, a)));
            return Err(e);
        }
        // Out of where it was.
        if whole {
            if c.doc.form == Form::Own
                && let Some(f) = &was[1]
            {
                let _ = std::fs::remove_file(f);
                let _ = std::fs::remove_file(History::beside(f));
                if is_folder(f) {
                    let _ = std::fs::remove_dir(f.parent().unwrap_or(Path::new("")));
                }
            }
        } else {
            c.doc.page.change("Wire", Sel::default(), |p| {
                if let Some(b) = p.boxes().into_iter().find(|b| b.key == ck) {
                    p.blocks.drain(b.own.start..b.end);
                }
            });
            c.doc.save()?;
        }
        // Where everything is now.
        let end = p.doc.folder().to_path_buf();
        s.moved = there.iter().map(|(a, z)| (a.clone(), end.join(z.file_name().unwrap_or_default()))).filter(|(a, z)| a != z).collect();
        s.moved.extend(own_p.iter().map(|f| (f.clone(), end.join(f.file_name().unwrap_or_default()))).filter(|(a, z)| a != z));
        for (d, w) in [(&p.doc, &was[0]), (&c.doc, &was[1])] {
            if let (Some(w), Some(n)) = (w, &d.path) {
                if w != n {
                    s.pages.push((w.clone(), n.clone()));
                    s.texts.extend([(n.clone(), None), (History::beside(n), None)]);
                }
            }
        }
        let root = self.root.clone();
        let name = |p: &Option<PathBuf>| p.as_deref().map(|p| rel(&root, p)).unwrap_or_default();
        let (pn, cn, new) = (name(&was[0]), name(&was[1]), name(&p.doc.path));
        let now: Vec<Option<String>> = new_keys.iter().map(|k| p.doc.page.get(*k).and_then(|b| b.line.id.clone())).collect();
        let cut = name(&c.doc.path);
        {
            let c = &mut self.file.data;
            rename(c, &pn, &new);
            if !whole {
                // What stays there may be in another file now.
                rename(c, &cn, &cut);
            }
            let cn = if whole { &cn } else { &cut };
            for (i, (a, b)) in ids.iter().zip(&now).enumerate() {
                let id = if i == 0 && whole { None } else { a.as_deref() };
                if b.is_some() && (id.is_some() || i == 0 && whole) {
                    repoint(c, cn, id, &new, b.as_deref());
                }
            }
        }
        if whole {
            // Whoever still shows the page that is gone shows the one that it is in now.
            c.doc.gone();
        }
        drop((p, c));
        self.done(s);
        self.look(true);
        Ok(())
    }

    /// Takes a box, with all that is under it, out of its page. It becomes a page or a file of its own, beside the one that it
    /// was in. Its name on the canvas from now on.
    pub fn cut(&mut self, docs: &mut Docs, child: &Place) -> Result<String, String> {
        let mut c = child.page.borrow_mut();
        if let Some(why) = &c.doc.page.locked {
            return Err(why.clone());
        }
        c.doc.save()?;
        let boxes = c.doc.page.boxes();
        let me = boxes.iter().find(|b| b.key == child.key).filter(|b| b.level > 0).ok_or("It isn't under another box")?.clone();
        let mut s = self.step("Cut");
        let was = c.doc.path.clone().ok_or("It has no file yet")?;
        s.texts = vec![grab(&was), grab(&History::beside(&was))];
        let from = c.doc.folder().to_path_buf();
        let home = if is_folder(&was) { from.parent().unwrap_or(&from).to_path_buf() } else { from.clone() };
        let own_before: Vec<String> = c.doc.own_files();
        let mut branch = branch(&c.doc.page, child.key);
        let ids: Vec<Option<String>> = branch.iter().map(|b| b.line.id.clone()).collect();
        // Files that other boxes of the page show too stay there.
        let rest: Vec<String> = c.doc.page.blocks.iter().enumerate().filter(|(i, _)| !(me.own.start..me.end).contains(i)).filter_map(|(_, b)| own_file(b, &from)).collect();
        let mut there: Vec<(PathBuf, PathBuf)> = vec![];
        for b in &mut branch {
            let Some(f) = own_file(b, &from).filter(|f| !rest.contains(f)) else { continue };
            if home == from {
                continue;
            }
            let new = if home.join(&f).exists() { free(&home, &name_of(Path::new(&f)), &format!(".{}", ending(Path::new(&f)))) } else { home.join(&f) };
            for (a, z) in with_companions(&from.join(&f), &new) {
                if let Err(e) = std::fs::rename(&a, &z) {
                    there.iter().rev().for_each(|(a, z)| drop(std::fs::rename(z, a)));
                    return Err(held(&f, &e));
                }
                there.push((a, z));
            }
            b.line.file = Some(Link::At(new.file_name().unwrap_or_default().to_string_lossy().into()));
        }
        branch.iter_mut().for_each(|b| rebase(b, &from, &home));
        // Nothing but a file needs no page.
        let bare = match &branch[..] {
            // What was set for a doo, and what its wires are called by, has its place only in a page.
            [t, b] if b.kind == Kind::Embed && b.line.id.is_none() && b.line.with.is_empty() && !b.line.keeps => own_file(b, &home).filter(|f| t.text.is_empty() || t.text.text() == name_of(Path::new(f))),
            _ => None,
        };
        let (name, new_ids) = match bare {
            Some(f) => (rel(&self.root, &home.join(f)), vec![]),
            None => {
                for (i, b) in branch.iter_mut().enumerate() {
                    b.key = 0;
                    if i == 0 {
                        b.line.id = None;
                    }
                }
                let mut d = Doc::new(&home);
                d.page.change("Cut", Sel::default(), |p| {
                    p.blocks.clear();
                    for b in branch {
                        p.put(usize::MAX, b);
                    }
                    p.blocks.first_mut().map(|b| Arc::make_mut(b).line.level = Some(0));
                });
                let own: Vec<PathBuf> = d.own_files().iter().map(|f| home.join(f)).collect();
                if let Err(e) = d.save() {
                    there.iter().rev().for_each(|(a, z)| drop(std::fs::rename(z, a)));
                    return Err(e);
                }
                let at = d.path.clone().unwrap_or_default();
                let end = d.folder().to_path_buf();
                there.iter_mut().for_each(|x| if own.contains(&x.1) { x.1 = end.join(x.1.file_name().unwrap_or_default()) });
                s.texts.extend([(at.clone(), None), (History::beside(&at), None)]);
                let l = d.page.blocks.iter().map(|b| b.line.id.clone()).collect();
                let n = rel(&self.root, &at);
                docs.put(d);
                (n, l)
            }
        };
        c.doc.page.change("Cut", Sel::default(), |p| {
            if let Some(b) = p.boxes().into_iter().find(|b| b.key == child.key) {
                p.blocks.drain(b.own.start..b.end);
            }
        });
        c.doc.save()?;
        let now = c.doc.path.clone().unwrap_or_default();
        let end = c.doc.folder().to_path_buf();
        if end != from {
            there.extend(own_before.iter().map(|f| (from.join(f), end.join(f))).filter(|(_, z)| z.exists()));
        }
        if now != was {
            s.pages.push((was.clone(), now.clone()));
            s.texts.extend([(now.clone(), None), (History::beside(&now), None)]);
        }
        s.moved = there;
        let (a, b) = (rel(&self.root, &was), rel(&self.root, &now));
        {
            let c = &mut self.file.data;
            rename(c, &a, &b);
            repoint(c, &b, ids[0].as_deref(), &name, None);
            for (i, id) in ids.iter().enumerate().skip(1) {
                if let (Some(id), Some(Some(new))) = (id, new_ids.get(i)) {
                    repoint(c, &b, Some(id), &name, Some(new));
                }
            }
        }
        drop(c);
        self.done(s);
        self.look(true);
        Ok(name)
    }

    /// Deletes boxes: their files go to the recycle bin, their lines out of their pages. The boxes under one of a page go up.
    pub fn delete(&mut self, l: &[Place], trash: &dyn Fn(&Path) -> Result<(), String>) -> Result<(), String> {
        let mut s = self.step(if l.len() == 1 { "Delete box" } else { "Delete boxes" });
        let mut names: Vec<(String, Option<String>)> = vec![];
        let mut wrong = None;
        for x in l {
            let mut d = x.page.borrow_mut();
            let whole = d.doc.page.blocks.first().is_some_and(|b| b.key == x.key);
            let _ = d.doc.save();
            let Some(at) = d.doc.path.clone() else {
                d.doc.gone();
                continue;
            };
            let name = rel(&self.root, &at);
            let keep = |s: &mut Step, p: &Path| {
                if !s.texts.iter().any(|t| t.0 == p) && std::fs::metadata(p).is_ok_and(|m| m.len() < 64_000_000) {
                    s.texts.push(grab(p));
                }
            };
            let mut throw = |s: &mut Step, p: &Path| {
                keep(s, p);
                if p.exists() && let Err(e) = trash(p) {
                    wrong = Some(e);
                }
            };
            if whole {
                let own: Vec<PathBuf> = d.doc.own_files().iter().map(|f| d.doc.folder().join(f)).collect();
                let folder = is_folder(&at);
                for f in own.iter().filter(|_| folder || d.doc.form == Form::Own) {
                    throw(&mut s, f);
                }
                keep(&mut s, &History::beside(&at));
                throw(&mut s, &at);
                let _ = std::fs::remove_file(History::beside(&at));
                if folder {
                    let _ = std::fs::remove_dir(at.parent().unwrap_or(Path::new("")));
                }
                names.push((name, None));
                d.doc.gone();
                continue;
            }
            keep(&mut s, &at);
            keep(&mut s, &History::beside(&at));
            let from = d.doc.folder().to_path_buf();
            let Some(b) = d.doc.page.boxes().into_iter().find(|b| b.key == x.key) else { continue };
            let id = d.doc.page.blocks[b.own.start].line.id.clone();
            let mine: Vec<String> = d.doc.page.blocks[b.own.clone()].iter().filter_map(|b| own_file(b, &from)).collect();
            d.doc.page.does(Spot::new(x.key, 0).into(), Do::RemoveBox);
            for f in mine.iter().filter(|f| !d.doc.own_files().contains(f)) {
                throw(&mut s, &from.join(f));
            }
            let own = d.doc.own_files();
            d.doc.save()?;
            names.push((name.clone(), id));
            let now = d.doc.path.clone().unwrap_or_default();
            if now != at {
                s.pages.push((at.clone(), now.clone()));
                s.texts.extend([(now.clone(), None), (History::beside(&now), None)]);
                let end = d.doc.folder().to_path_buf();
                s.moved.extend(own.iter().map(|f| (from.join(f), end.join(f))).filter(|(a, z)| a != z));
                let new = rel(&self.root, &now);
                rename(&mut self.file.data, &name, &new);
                names.iter_mut().filter(|n| n.0 == name).for_each(|n| n.0 = new.clone());
            }
        }
        let c = &mut self.file.data;
        let its = |t: &Thing| names.iter().any(|(n, id)| is(t, n, id.as_deref()) || id.is_none() && (t.r#box.as_deref() == Some(n) || t.screen.as_deref() == Some(n)));
        let dead: Vec<String> = names.iter().map(|(n, id)| id.clone().unwrap_or(n.clone())).chain(c.things.good().filter(|t| t.screen.is_some() && its(t)).filter_map(|t| t.id.clone())).collect();
        retain(c, |t| !its(t));
        unwire(c, &dead);
        self.done(s);
        self.look(true);
        wrong.map_or(Ok(()), Err)
    }

    /// Deletes things that are only on the canvas: frames and parts of apps.
    pub fn delete_things(&mut self, ids: &[String]) {
        self.change(if ids.len() == 1 { "Delete" } else { "Delete several" }, |c| {
            retain(c, |t| !t.name().is_some_and(|n| ids.iter().any(|i| i == n)));
            unwire(c, ids);
        });
    }

    /// A line between two things that makes no page.
    pub fn wire(&mut self, from: &str, to: &str, kind: LineType) -> Result<(), String> {
        if from == to {
            return Err("It would end where it begins".into());
        }
        let there = |a: &str, b: &str| self.file.data.wires.good().any(|w| w.from == a && w.to == b && w.r#type.unwrap_or(LineType::Relation) == kind);
        if there(from, to) || there(to, from) && kind != LineType::Flow {
            return Err("They are wired already".into());
        }
        let l = Line { from: from.into(), to: to.into(), id: Some(self.new_id()), r#type: (kind != LineType::Relation).then_some(kind), ..Default::default() };
        self.change("Wire", |c| c.wires.0.push(umodo_formats::types::common::Thing::Good(l)));
        Ok(())
    }

    /// A name that nothing on the canvas has.
    pub fn new_id(&self) -> String {
        let c = &self.file.data;
        ids::short(4, |s| c.things.good().any(|t| t.id.as_deref() == Some(s)) || c.wires.good().any(|w| w.id.as_deref() == Some(s)))
    }
}

/// Whether this is what the canvas says about a box.
pub fn is(t: &Thing, name: &str, id: Option<&str>) -> bool {
    t.r#box.as_deref() == Some(name) && t.id.as_deref() == id
}

fn retain(c: &mut Canvas, f: impl Fn(&Thing) -> bool) {
    c.things.0.retain(|t| if let umodo_formats::types::common::Thing::Good(t) = t { f(t) } else { true });
}

/// Without lines that end at what is gone.
fn unwire(c: &mut Canvas, dead: &[String]) {
    let gone = |e: &str| dead.iter().any(|d| d == e || e.strip_prefix(d.as_str()).is_some_and(|r| r.starts_with('.') && !r.contains('/')));
    c.wires.0.retain(|w| if let umodo_formats::types::common::Thing::Good(w) = w { !gone(&w.from) && !gone(&w.to) } else { true });
}

fn rename(c: &mut Canvas, was: &str, now: &str) {
    if was == now || was.is_empty() {
        return;
    }
    // Something may be left there from a file of that name that is long gone.
    if c.things.good().any(|t| t.r#box.as_deref() == Some(was)) {
        retain(c, |t| t.r#box.as_deref() != Some(now));
    }
    c.things.good_mut().filter(|t| t.r#box.as_deref() == Some(was)).for_each(|t| t.r#box = Some(now.into()));
    c.things.good_mut().filter(|t| t.screen.as_deref() == Some(was)).for_each(|t| t.screen = Some(now.into()));
    c.things.good_mut().filter(|t| t.r#in.as_deref() == Some(was)).for_each(|t| t.r#in = Some(now.into()));
    c.wires.good_mut().for_each(|w| [&mut w.from, &mut w.to].into_iter().for_each(|e| end_at(e, was, now)));
}

/// The end of a wire goes along with what it is at, also where it is an input or an output of that: "Upper.py.text".
fn end_at(e: &mut String, was: &str, now: &str) {
    if e == was {
        *e = now.into();
    } else if let Some((n, of)) = e.rsplit_once('.').filter(|x| x.0 == was) {
        let _ = n;
        *e = format!("{now}.{of}");
    }
}

/// A box is another one now: it went from one page to another.
fn repoint(c: &mut Canvas, name: &str, id: Option<&str>, now: &str, new: Option<&str>) {
    let was = id.unwrap_or(name).to_string();
    let is_now = new.unwrap_or(now).to_string();
    if let Some(t) = c.things.good_mut().find(|t| is(t, name, id)) {
        t.r#box = Some(now.into());
        t.id = new.map(Into::into);
    }
    c.wires.good_mut().for_each(|w| [&mut w.from, &mut w.to].into_iter().for_each(|e| end_at(e, &was, &is_now)));
    c.things.good_mut().filter(|t| t.r#in.as_deref() == Some(was.as_str())).for_each(|t| t.r#in = Some(is_now.clone()));
}

fn is_folder(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("_."))
}

/// The key of a box, or of the page itself if it was made anew.
fn alive(p: &Page, key: u64) -> u64 {
    if p.get(key).is_some_and(|b| b.kind == Kind::Box) { key } else { p.blocks.first().map_or(0, |b| b.key) }
}

/// A box and all that is under it, as if it stood alone: its level is 0.
fn branch(p: &Page, key: u64) -> Vec<Block> {
    let boxes = p.boxes();
    let Some(b) = boxes.iter().find(|b| b.key == key) else { return vec![] };
    (b.own.start..b.end)
        .map(|i| {
            let mut x = (*p.blocks[i]).clone();
            if x.kind == Kind::Box {
                let level = boxes.iter().find(|o| o.own.start == i).map_or(0, |o| o.level - b.level);
                x.line.level = Some(level);
            }
            x
        })
        .filter(|x| !(x.key == u64::MAX && x.text.is_empty()))
        .collect()
}

/// The file of an embed, if it lies beside the page.
pub fn own_file(b: &Block, dir: &Path) -> Option<String> {
    if b.kind != Kind::Embed {
        return None;
    }
    let a = b.line.file.as_ref()?.address()?;
    (!a.contains(['/', '\\', ':']) && dir.join(a).is_file()).then(|| a.to_string())
}

/// A file and what belongs to it: what a program says about itself, and the history of a drawing.
fn with_companions(from: &Path, to: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = vec![(from.to_path_buf(), to.to_path_buf())];
    for end in [".udoo", ".tcore", ".proxy"] {
        let add = |p: &Path| {
            let mut n = p.as_os_str().to_os_string();
            n.push(end);
            PathBuf::from(n)
        };
        if add(from).is_file() {
            out.push((add(from), add(to)));
        }
    }
    out
}

fn held(name: &str, e: &std::io::Error) -> String {
    match ending(Path::new(name)).as_str() {
        "xlsx" | "xlsm" | "xls" => "Excel won't let us wire this up.".into(),
        "docx" | "doc" => "Word won't let us wire this up.".into(),
        "blend" => "Blender won't let us wire this up.".into(),
        _ => format!("{name} can't be moved, probably because a program has it open: {e}"),
    }
}

/// Links that were said from one folder, said from another one.
pub fn rebase(b: &mut Block, from: &Path, to: &Path) {
    if from == to {
        return;
    }
    let turn = |a: &str| -> Option<String> {
        if a.is_empty() || a.starts_with("name:") || a.contains("://") {
            return None;
        }
        // What lies beside it came along already.
        let p = match Address::read(a) {
            x @ Address::Near(_) => x.path(from, &|_: &str| None::<PathBuf>)?,
            _ => return None,
        };
        if !p.exists() && to.join(a).exists() {
            return None;
        }
        Some(match Address::from_to(to, &p) {
            Address::Near(r) => r,
            _ => path_text(&p),
        })
    };
    if let Some(l) = &b.line.file
        && let Some(n) = l.address().and_then(turn)
    {
        b.line.file = Some(Link::At(n));
    }
    let all = |f: &mut crate::flat::Flat| {
        if f.runs().iter().any(|r| r.1.link.is_some()) {
            f.change(0..f.len(), |l| {
                if let Some(Goes { to: Some(a), .. }) = &mut l.link
                    && let Some(n) = a.address().and_then(turn)
                {
                    *a = Link::At(n);
                }
            });
        }
    };
    all(&mut b.text);
    b.cells.iter_mut().flatten().for_each(all);
}
