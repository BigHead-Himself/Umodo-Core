//! Folders, tags and contexts as trees: the sections at the side, and the view that shows things below what they are in.

use crate::explorer::{Did, Explorer};
use umodo_sdk::explore::{Fold, Item};
use crate::source::{Ask, Tree, places};
use crate::views::hue_of;
use egui::{Id, Sense, Stroke, StrokeKind, Ui};
use metalcore::draw::line;
use metalcore::{Btn, Col, Field, Metal, Node, Outline, Spot, Theme, Tips, Twig, outline, pop, th};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use umodo_formats::query::natural;
use umodo_formats::time::Now;
use umodo_formats::types::info::ViewKind;
use umodo_host::{Carry, Cx, Load};

/// What a row of a tree stands for.
#[derive(Clone, Debug)]
pub(crate) enum Leaf {
    Fold(Fold),
    Item(Box<Item>),
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub depth: usize,
    pub leaf: Leaf,
    pub open: bool,
    /// Something is in it.
    pub arrow: bool,
}

/// What a source made, which part of it alone is shown, and the rows of it.
pub(crate) type Outlined = (Rc<Vec<crate::source::Branch>>, Option<String>, Rc<Vec<Row>>);

impl Row {
    pub fn item(&self) -> Option<&Item> {
        match &self.leaf { Leaf::Item(i) => Some(i), _ => None }
    }
    /// What it is known by while rows come and go.
    pub fn key(&self) -> String {
        match &self.leaf { Leaf::Item(i) => crate::mini::key_of(i), Leaf::Fold(f) => f.path.clone() }
    }
}

/// What the rows of a section depend on.
type Key = (u64, u64, String, bool, bool);

/// The state of the sections with trees.
#[derive(Default)]
pub(crate) struct Twigs {
    find: [String; 3],
    /// What is in the folders is shown too.
    items: bool,
    /// Only contexts where hotkeys conflict.
    clash: bool,
    open: HashSet<(Tree, String)>,
    /// The place that the results were in the last time.
    seen: [Option<String>; 3],
    /// Another number when something was opened or closed.
    turn: u64,
    rows: [Option<(Key, Rc<Vec<Row>>)>; 3],
}

/// More folders than that aren't looked through for a word.
const MOST: usize = 6000;

fn up(path: &str) -> impl Iterator<Item = &str> {
    path.char_indices().filter(|c| c.1 == '/' && c.0 > 0).map(|c| &path[..c.0])
}

impl Explorer {
    /// The place that is shown, if it is one of this tree.
    fn place_in(&self, tree: Tree) -> String {
        if self.ask.tree == tree { self.ask.at.clone() } else { String::new() }
    }

    /// The tree of folders, tags or contexts, with a search of its own above it.
    pub(crate) fn branch_section(&mut self, ui: &mut Ui, cx: &mut Cx, tree: Tree) {
        let t = th(ui);
        let k = tree as usize;
        let now = cx.now();
        let mut w = std::mem::take(&mut self.twigs);
        ui.spacing_mut().item_spacing.y = 5.0;
        let folders = self.folders && tree == Tree::Folders;
        let clashes = tree == Tree::Contexts && self.hotkeys().is_some();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let icon = Btn::new("").icon("x").needs(ui) + 4.0;
            let words = Btn::new("Any").needs(ui).max(Btn::new("All").needs(ui)) + 4.0;
            let more = match tree {
                Tree::Contexts => if clashes { icon } else { 0.0 },
                Tree::Tags => words,
                Tree::Folders => icon + if folders { icon } else { 0.0 },
            };
            let wide = ui.available_width() - more;
            Field::new(&mut w.find[k]).icon("search").faint(["Search folders", "Search tags", "Search contexts"][k]).clear().wide(wide).show(ui);
            match tree {
                Tree::Contexts if clashes => { ui.lit(&mut w.clash, "merge", "", "Only contexts where hotkeys conflict"); }
                Tree::Contexts => {}
                Tree::Tags => {
                    let any = self.ask.any;
                    let tip = if any { "One of the chosen tags is enough. A click: things need all of them" } else { "Things need all of the chosen tags. A click: one of them is enough" };
                    if ui.add(Btn::new(if any { "Any" } else { "All" }).on(any).wide(words - 4.0).tip(tip)).clicked() {
                        self.ask.any = !any;
                        self.did.push(Did::Changed);
                    }
                }
                Tree::Folders => {
                    ui.lit(&mut w.items, "files", "", "Show the items in the folders too");
                    if folders && ui.add(Btn::new("").icon("folder-plus").tip("Add Folder")).clicked() {
                        self.did.push(Did::NewFolder(tree, self.place_in(tree)));
                    }
                }
            }
        });
        // Where the results are opens by itself.
        let at = self.place_in(tree);
        let went = w.seen[k].as_ref() != Some(&at);
        if went {
            w.open.extend(up(&at).map(|p| (tree, p.to_string())));
            w.seen[k] = Some(at.clone());
            w.turn += 1;
        }
        let rows = self.section_rows(&mut w, tree, &now);
        if rows.is_empty() {
            let none = if !w.find[k].trim().is_empty() {
                "Nothing is called so."
            } else if w.clash && tree == Tree::Contexts {
                "No hotkeys conflict."
            } else {
                ["No folders yet.", "No tags yet. T gives a thing its tags.", "No contexts yet."][k]
            };
            ui.vertical_centered(|ui| ui.faint(none));
        }
        let twigs: Vec<Twig> = rows.iter().map(|r| Twig { depth: r.depth, arrow: r.arrow }).collect();
        let to = (went && !at.is_empty()).then(|| rows.iter().position(|r| matches!(&r.leaf, Leaf::Fold(f) if f.path == at))).flatten();
        let id = ui.scope_id().with(("branches", k));
        let cols = [Col::new("title", "", "", 10.0)];
        let mut turned = None;
        let out = Outline::new(id, &cols).no_head().reveal(to).more(t.row()).show(ui, &twigs, |ui, s| match &rows[s.n].leaf {
            Leaf::Fold(f) => {
                if self.fold(ui, cx, &t, s, tree, f, &rows[s.n], false) {
                    turned = Some(f.path.clone());
                }
            }
            Leaf::Item(i) => self.leaf(ui, cx, &t, s, i),
        }, |_, _| {});
        if let Some(p) = turned {
            let key = (tree, p);
            if !w.open.remove(&key) {
                w.open.insert(key);
            }
            w.turn += 1;
        }
        pop::context_menu(&out.ground, |ui| {
            if folders && pop::menu_item(ui, "folder-plus", "Add Folder", "").clicked() {
                self.did.push(Did::NewFolder(tree, String::new()));
            }
            if pop::menu_item(ui, "chevrons-down-up", "Close all", "").clicked() {
                w.open.retain(|o| o.0 != tree);
                w.turn += 1;
            }
            if pop::menu_item(ui, "layers", "Show everything", "").clicked() {
                self.go_in(tree, "");
            }
        });
        self.twigs = w;
    }

    fn section_rows(&mut self, w: &mut Twigs, tree: Tree, now: &Now) -> Rc<Vec<Row>> {
        let k = tree as usize;
        let find = w.find[k].trim().to_string();
        let items = tree == Tree::Contexts || w.items && tree == Tree::Folders;
        let clash = w.clash && tree == Tree::Contexts;
        let key: Key = (self.source.mark(), w.turn, find.clone(), items, clash);
        if let Some((old, l)) = &w.rows[k] && *old == key {
            return l.clone();
        }
        let mut out = vec![];
        if find.is_empty() && !clash {
            self.grow(tree, "", 0, items, &w.open, now, &mut out);
        } else {
            self.found_rows(tree, &find, items, clash, now, &mut out);
        }
        let l = Rc::new(out);
        w.rows[k] = Some((key, l.clone()));
        l
    }

    /// What is in a place of a tree, and in what is open there: folders first.
    #[allow(clippy::too_many_arguments)]
    fn grow(&mut self, tree: Tree, at: &str, depth: usize, items: bool, open: &HashSet<(Tree, String)>, now: &Now, out: &mut Vec<Row>) {
        if depth > 40 || out.len() > 20000 {
            return;
        }
        for f in self.source.below(tree, at) {
            let on = open.contains(&(tree, f.path.clone()));
            let path = f.path.clone();
            let arrow = f.deeper || items && f.count != Some(0);
            out.push(Row { depth, open: on && arrow, arrow, leaf: Leaf::Fold(f) });
            if on && arrow {
                self.grow(tree, &path, depth + 1, items, open, now, out);
            }
        }
        // Things that are in no folder stand at the top level, but not beside disks: there, everything else that there is isn't a file.
        if items && (!at.is_empty() || tree == Tree::Folders && !self.on_disk()) {
            out.extend(self.right_in(tree, at, now).into_iter().map(|i| Row { depth, open: false, arrow: false, leaf: Leaf::Item(Box::new(i)) }));
        }
    }

    /// The type of things that hotkeys are here, if there are any: their info "state" says which have the same keys as another.
    fn hotkeys(&self) -> Option<&'static str> {
        if self.source.infos("").iter().any(|i| i.name == "state") { Some("") } else { self.source.kinds().iter().any(|k| k.name == "hotkey").then_some("hotkey") }
    }

    /// Whether the folders are those of the disks: files have an index, and don't have to be looked through folder by folder.
    fn on_disk(&self) -> bool {
        self.source.kinds().iter().any(|k| k.name == "folder")
    }

    /// The things that are right in a place, not deeper.
    fn right_in(&mut self, tree: Tree, at: &str, now: &Now) -> Vec<Item> {
        let a = Ask { tree, at: at.into(), levels: Some(0), sort: vec!["title".into()], ..Default::default() };
        let f = self.source.find(&a, now);
        f.rows(0..1000).into_iter().filter(|i| !i.folder).collect()
    }

    /// Only what has a word in its name, below all that it is in.
    fn found_rows(&mut self, tree: Tree, find: &str, items: bool, clash: bool, now: &Now, out: &mut Vec<Row>) {
        let word = find.to_lowercase();
        let mut folds: BTreeMap<String, Fold> = Default::default();
        let mut inside: BTreeMap<String, Vec<Item>> = Default::default();
        if tree == Tree::Folders && self.on_disk() {
            let f = self.source.find(&Ask { find: find.into(), kind: "folder".into(), ..Default::default() }, now);
            for i in f.rows(0..300) {
                let path = if i.at.is_empty() { i.title.clone() } else { format!("{}/{}", i.at, i.title) };
                folds.insert(path.clone(), Fold { path, title: i.title, icon: i.icon, hue: i.hue, count: None, deeper: true });
            }
        } else {
            let mut l: Vec<Fold> = self.source.below(tree, "");
            let mut looked = 0;
            while let Some(f) = l.pop() {
                looked += 1;
                if f.deeper && looked < MOST {
                    l.extend(self.source.below(tree, &f.path));
                }
                if !clash && f.title.to_lowercase().contains(&word) {
                    folds.insert(f.path.clone(), f);
                }
            }
        }
        if items || clash {
            let (text, kind) = if clash { (format!("state:clash {find}"), self.hotkeys().unwrap_or("")) } else { (find.to_string(), "") };
            let f = self.source.find(&Ask { find: text, kind: kind.into(), ..Default::default() }, now);
            for i in f.rows(0..500).into_iter().filter(|i| !i.folder) {
                for p in places(&i, tree) {
                    inside.entry(p).or_default().push(i.clone());
                }
            }
        }
        // Everything above what was found is there too, from the nearest of the places that the tree begins with.
        let tops = self.source.below(tree, "");
        let is_in = |p: &str, at: &str| p.strip_prefix(at).is_some_and(|r| r.is_empty() || r.starts_with('/'));
        let mut all: HashSet<String> = folds.keys().cloned().chain(inside.keys().filter(|p| !p.is_empty()).cloned()).collect();
        for p in all.clone() {
            let top = tops.iter().filter(|t| is_in(&p, &t.path)).map(|t| t.path.len()).max().unwrap_or(0);
            all.extend(up(&p).filter(|u| u.len() >= top).map(String::from));
        }
        let mut below: BTreeMap<String, Vec<Fold>> = Default::default();
        for p in &all {
            if let Some(t) = tops.iter().find(|t| t.path == *p) {
                below.entry(String::new()).or_default().push(t.clone());
                continue;
            }
            let (parent, name) = p.rsplit_once('/').unwrap_or(("", p));
            let f = folds.get(p).cloned().unwrap_or_else(|| Fold { path: p.clone(), title: name.into(), icon: tree.icon().into(), ..Default::default() });
            below.entry(parent.into()).or_default().push(f);
        }
        let place = |f: &Fold| tops.iter().position(|t| t.path == f.path).unwrap_or(usize::MAX);
        below.values_mut().for_each(|l| l.sort_by(|a, b| place(a).cmp(&place(b)).then_with(|| natural(&a.title.to_lowercase(), &b.title.to_lowercase()))));
        fn go(at: &str, depth: usize, below: &BTreeMap<String, Vec<Fold>>, inside: &BTreeMap<String, Vec<Item>>, out: &mut Vec<Row>) {
            for f in below.get(at).into_iter().flatten() {
                let arrow = below.contains_key(&f.path) || inside.contains_key(&f.path);
                out.push(Row { depth, open: arrow, arrow, leaf: Leaf::Fold(f.clone()) });
                go(&f.path, depth + 1, below, inside, out);
            }
            out.extend(inside.get(at).into_iter().flatten().map(|i| Row { depth, open: false, arrow: false, leaf: Leaf::Item(Box::new(i.clone())) }));
        }
        go("", 0, &below, &inside, out);
    }

    /// A thing in one of the sections with trees.
    fn leaf(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, s: &Spot, i: &Item) {
        let resp = ui.interact(s.open, Id::unique(("leaf", ui.scope_id(), &i.id, s.n)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        outline::row_back(ui, t, s.all, self.selected.contains(&i.id), resp.hovered());
        let (_, cut) = Node { open: None, icon: &i.icon, color: i.hue.map_or(t.c.text_2, |h| t.hue(h)), title: &i.title, ink: if i.dim { t.c.faint } else { t.c.text }, font: t.font() }.paint(ui, s.name);
        self.behave(ui, cx, &resp, usize::MAX, i, &[], None);
        if cut {
            resp.tip(&i.title);
        }
    }

    /// A folder, a tag or a context in a row of a tree. `inline`: a click opens it; otherwise it is where one goes. True: it is to be
    /// opened, or closed.
    #[allow(clippy::too_many_arguments)]
    fn fold(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, s: &Spot, tree: Tree, f: &Fold, row: &Row, inline: bool) -> bool {
        let resp = ui.interact(s.open, Id::unique(("fold", ui.scope_id(), tree as usize, &f.path)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        let chosen = (!inline && tree == Tree::Tags).then(|| self.ask.tags.iter().find(|x| x.0 == f.path).map(|x| x.1)).flatten();
        let here = !inline && self.ask.tree == tree && self.ask.at == f.path;
        outline::row_back(ui, t, s.all, here || chosen == Some(true), resp.hovered());
        if chosen == Some(false) {
            ui.painter().rect_stroke(s.all.shrink(0.5), t.round_small(), Stroke::new(1.0, t.c.danger), StrokeKind::Inside);
        }
        let c = f.hue.map_or(if tree == Tree::Folders { t.c.folder } else { t.hue(hue_of(&f.title)) }, |h| t.hue(h));
        let count = f.count.map_or(String::new(), |c| c.to_string());
        let solo = inline && row.arrow && self.mini.is_some();
        let g = line(ui, if solo { "" } else { &count }, t.small(), t.c.muted, 60.0);
        let w = if solo { 14.0 } else { g.size().x };
        metalcore::draw::put(ui.painter(), s.name.with_min_x(s.name.max.x - w - 3.0), g, t.c.muted);
        let icon = if tree == Tree::Tags { "●" } else if row.open && f.icon == "folder" { "folder-open" } else { &f.icon };
        let (_, cut) = Node { open: row.arrow.then_some(row.open), icon, color: c, title: &f.title, ink: t.c.text, font: t.font() }.paint(ui, s.name.with_max_x(s.name.max.x - w - 10.0));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, true, &f.title));
        let on_arrow = row.arrow && resp.interact_pointer_pos().is_some_and(|p| p.x < s.arrow().max.x);
        let over = resp.contains_pointer();
        if solo {
            self.solo(ui, t, s.name, &f.path, over);
        }
        let mut turn = false;
        if resp.clicked() {
            if inline || on_arrow {
                turn = true;
            } else if tree == Tree::Tags {
                self.take_tag(ui, &f.path, chosen.is_some());
            } else {
                self.go_in(tree, if here { "" } else { &f.path });
            }
        }
        if resp.double_clicked() && !on_arrow && !inline && tree != Tree::Tags {
            turn = row.arrow && !row.open;
            self.go_in(tree, &f.path);
        }
        // Things that are dropped on it go there. A tag that is dropped on another one is inside of it from then on.
        let kinds: &[&str] = match tree { Tree::Tags => &["items", "files", "tags"], Tree::Folders if self.folders => &["items", "files", "folder"], _ => &["items", "files"] };
        if cx.over(&resp, kinds).is_some() {
            ui.painter().rect_stroke(s.all, t.round_small(), Stroke::new(2.0, t.c.accent), StrokeKind::Inside);
        }
        if let Some(l) = cx.dropped(&resp, kinds) {
            let into_itself = l.kind == tree.info() && l.items.iter().any(|i| *i == f.path || f.path.starts_with(&format!("{i}/")));
            let known = l.items.iter().all(|i| self.source.get(i).is_some());
            if into_itself {
            } else if l.kind == "tags" {
                l.items.iter().for_each(|from| self.tag_into(from, &f.path, &cx.now()));
            } else if known {
                let copy = ui.input(|i| i.modifiers.command) || tree != Tree::Folders;
                self.did.push(Did::Move(l.items, tree, f.path.clone(), copy));
            } else {
                self.did.push(Did::Dropped(l, tree, f.path.clone()));
            }
        }
        cx.drag(&resp, || Load { kind: tree.info().into(), icon: f.icon.clone(), text: f.title.clone(), items: vec![f.path.clone()], with: Json::Null });
        self.fold_menu(&resp, tree, f, chosen);
        let whole = if f.path.contains('/') { f.path.replace('/', " / ") } else { f.title.clone() };
        if tree == Tree::Tags && !inline {
            resp.tip(format!("{whole}\nA click shows what has it, Ctrl adds it to the others, Alt leaves out what has it"));
        } else if cut {
            resp.tip(whole);
        }
        turn
    }

    /// Tags add up: a click chooses one, Ctrl one more, Alt leaves out what has it.
    fn take_tag(&mut self, ui: &Ui, tag: &str, had: bool) {
        let m = ui.input(|i| i.modifiers);
        let alone = !m.command && !m.alt;
        let only = self.ask.tags.len() == 1;
        self.ask.tags.retain(|x| x.0 != tag && !alone);
        if !had || m.alt || alone && !only {
            self.ask.tags.push((tag.into(), !m.alt));
        }
        self.did.push(Did::Changed);
    }

    /// Whatever has a tag has it inside another one from now on: "live" in "rock" is "rock/live".
    fn tag_into(&mut self, from: &str, to: &str, now: &Now) {
        let new = format!("{to}/{}", from.rsplit('/').next().unwrap_or(from));
        let f = self.source.find(&Ask { tree: Tree::Tags, at: from.into(), ..Default::default() }, now);
        let mut l: Vec<(Vec<String>, Vec<String>)> = vec![];
        for i in f.rows(0..20000) {
            let mut tags: Vec<String> = vec![];
            for s in i.list("tags") {
                let s = if s == from { new.clone() } else { s.strip_prefix(from).filter(|r| r.starts_with('/')).map_or(s.clone(), |r| format!("{new}{r}")) };
                if !tags.contains(&s) {
                    tags.push(s);
                }
            }
            match l.iter_mut().find(|x| x.0 == tags) {
                Some(x) => x.1.push(i.id),
                None => l.push((tags, vec![i.id])),
            }
        }
        self.did.extend(l.into_iter().map(|(tags, ids)| Did::Set(ids, "tags".into(), json!(tags))));
        for t in &mut self.ask.tags {
            if t.0 == from {
                t.0 = new.clone();
            }
        }
    }

    fn fold_menu(&mut self, resp: &egui::Response, tree: Tree, f: &Fold, chosen: Option<bool>) {
        let folders = self.folders && tree == Tree::Folders;
        let mut did = None;
        pop::context_menu(resp, |ui| {
            pop::menu_title(ui, &f.title);
            if pop::menu_item(ui, "folder-search", "Show only this", "").clicked() { did = Some(0) }
            if tree == Tree::Tags {
                if pop::menu_item(ui, "plus", "Things need it too", "").clicked() { did = Some(4) }
                if pop::menu_item(ui, "minus", "Leave out what has it", "").clicked() { did = Some(5) }
                if chosen.is_some() && pop::menu_item(ui, "x", "It doesn't matter", "").clicked() { did = Some(6) }
            }
            if folders {
                if pop::menu_item(ui, "folder-plus", "Add a folder in it", "").clicked() { did = Some(1) }
                if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() { did = Some(2) }
            }
            if pop::menu_item(ui, "copy", "Copy its path", "").clicked() { did = Some(3) }
        });
        let path = f.path.clone();
        match did {
            Some(0) if tree == Tree::Tags => self.ask.tags = vec![(path, true)],
            Some(0) => self.go_in(tree, &path),
            Some(1) => self.did.push(Did::NewFolder(tree, path)),
            Some(2) => self.did.push(Did::Act("delete".into(), vec![Item::new("folder", path.clone(), f.title.clone(), "folder")])),
            Some(3) => self.did.push(Did::Act("copy-text".into(), vec![Item { title: path, ..Default::default() }])),
            Some(n) => {
                self.ask.tags.retain(|x| x.0 != path);
                if n < 6 {
                    self.ask.tags.push((path, n == 4));
                }
            }
            None => return,
        }
        self.did.push(Did::Changed);
    }

    /// Shows what is in a place of a tree.
    pub fn go_in(&mut self, tree: Tree, path: &str) {
        self.ask.tree = tree;
        self.ask.at = path.into();
        self.only_here = false;
        if self.one_level && tree == Tree::Folders {
            self.ask.levels = (!path.is_empty()).then_some(0);
        }
        self.at_edit = None;
        self.did.push(Did::Changed);
    }

    // ---- The view.

    /// The rows of the view: the folders below the place that is shown, and the things in those that are open.
    pub(crate) fn tree_rows(&mut self, now: &Now) -> Rc<Vec<Row>> {
        let (ask, on) = (self.full_ask(), self.packs_on());
        if let Some(l) = self.source.outline(&ask, &on, &self.open_folds, now) {
            let solo = self.mini.as_ref().and_then(|m| m.solo.clone());
            // As long as nothing changes, they aren't made again.
            if let Some(o) = &self.outlined && Rc::ptr_eq(&o.0, &l) && o.1 == solo {
                return o.2.clone();
            }
            let rows = l.iter().map(|b| Row { depth: b.depth, open: b.open == Some(true), arrow: b.open.is_some(), leaf: Leaf::Item(Box::new(b.item.clone())) }).collect();
            let rows = Rc::new(self.soloed(rows));
            self.outlined = Some((l, self.mini.as_ref().and_then(|m| m.solo.clone()), rows.clone()));
            return rows;
        }
        let rows = self.grown_rows(now);
        Rc::new(self.soloed(rows))
    }

    /// The rows of a tree that grows out of folders, tags or contexts.
    fn grown_rows(&mut self, now: &Now) -> Vec<Row> {
        let o = self.opts();
        let (levels, first) = (o.num("open") as usize, o.is("single", "first"));
        let levels = if levels >= 10 { usize::MAX } else { levels };
        let searching = !self.ask.find.trim().is_empty() || self.active_filters() > 0;
        let base = self.full_ask();
        struct How { levels: usize, first: bool, searching: bool }
        fn go(e: &mut Explorer, base: &Ask, at: &str, depth: usize, how: &How, now: &Now, out: &mut Vec<Row>) {
            if depth > 24 || out.len() > 20000 {
                return;
            }
            if !e.inside.contains_key(at) {
                let a = Ask { at: at.into(), levels: Some(0), group: vec![], ..base.clone() };
                let f = e.source.find(&a, now);
                e.inside.insert(at.into(), f);
            }
            let f = e.inside[at].clone();
            let things = f.rows(0..2000).into_iter().filter(|i| !i.folder).map(|i| Row { depth, open: false, arrow: false, leaf: Leaf::Item(Box::new(i)) });
            if how.first {
                out.extend(things.collect::<Vec<_>>());
            }
            for f in e.source.below(base.tree, at) {
                let open = how.searching || (depth < how.levels) != e.open_folds.contains(&f.path);
                let path = f.path.clone();
                let mark = out.len();
                out.push(Row { depth, open, arrow: true, leaf: Leaf::Fold(f) });
                if open {
                    go(e, base, &path, depth + 1, how, now, out);
                }
                // While searching, folders without a hit aren't there.
                if how.searching && out.len() == mark + 1 {
                    out.pop();
                }
            }
            if !how.first {
                let f = e.inside[at].clone();
                out.extend(f.rows(0..2000).into_iter().filter(|i| !i.folder).map(|i| Row { depth, open: false, arrow: false, leaf: Leaf::Item(Box::new(i)) }));
            }
        }
        let mut out = vec![];
        let at = self.ask.at.clone();
        go(self, &base, &at, 0, &How { levels, first, searching }, now, &mut out);
        out
    }

    pub(crate) fn tree(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        let o = self.opts();
        let table = o.on("table");
        let rows = self.tree_rows(now);
        self.order = Some(rows.clone());
        self.lay = Default::default();
        let shown = self.columns();
        let beside: Vec<_> = shown.iter().filter(|c| !table || c.0.place.is_some()).cloned().collect();
        let mut columns: Vec<_> = shown.into_iter().filter(|c| table && c.0.place.is_none()).collect();
        let bar = beside.iter().any(|c| c.0.place == Some(umodo_formats::types::info::Place::Bar));
        let high = (self.size() * 1.1).max(t.row()) + if bar { t.size.small * 1.6 } else { 0.0 };
        let (mut name, room) = (170.0, ui.available_width());
        if table && self.is_free(&columns) && columns.iter().map(|c| c.1).sum::<f32>() + name > room {
            let need = rows.iter().take(200).map(|r| {
                let s = match &r.leaf { Leaf::Fold(f) => &f.title, Leaf::Item(i) => &i.title };
                r.depth as f32 * outline::STEP + metalcore::draw::line(ui, s, t.font(), t.c.text, room).size().x
            }).fold(0.0, f32::max) + 62.0;
            name = crate::table::give_way(&mut columns, need, room);
        }
        let mut cols = vec![Col::new("title", "", "Name", self.title_width().unwrap_or(name))];
        cols.extend(columns.iter().map(|(k, w)| Col::new(k.name.as_str(), k.icon.as_str(), k.title.as_str(), *w).tip(k.about.as_str())));
        let sort = self.view().sort.first().cloned().unwrap_or_default();
        let sort = sort.strip_suffix(" desc").map_or((sort.as_str(), false), |s| (s, true));
        let twigs: Vec<Twig> = rows.iter().map(|r| Twig { depth: r.depth, arrow: r.arrow }).collect();
        let tree = self.ask.tree;
        self.cursor = self.active.as_ref().and_then(|a| rows.iter().position(|r| r.item().is_some_and(|i| i.id == a.id)));
        self.on_branch = self.cursor.is_some_and(|n| rows[n].arrow);
        if table && ui.rect_contains_pointer(egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), t.row()))) {
            cx.context("explorer:on-header");
        }
        let reveal = std::mem::take(&mut self.reveal).then(|| self.active.as_ref().and_then(|a| rows.iter().position(|r| r.item().is_some_and(|i| i.id == a.id)))).flatten();
        let id = ui.scope_id().with("tree");
        let mut w = Outline::new(id, &cols).row(high).more(30.0).sort((!sort.0.is_empty()).then_some(sort)).reveal(reveal);
        w = if table { w.keep(true) } else { w.no_head() };
        if !o.on("lines") {
            w = w.no_lines();
        }
        let mut later: Vec<Box<dyn FnOnce(&mut Explorer)>> = vec![];
        let mut turned = None;
        let is_table = cols.len() > 1;
        let view = std::cell::RefCell::new(&mut *self);
        let out = w.show(ui, &twigs, |ui, s| {
            let mut e = view.borrow_mut();
            match &rows[s.n].leaf {
                Leaf::Fold(f) => {
                    if e.fold(ui, cx, t, s, tree, f, &rows[s.n], true) {
                        turned = Some(f.path.clone());
                    }
                }
                Leaf::Item(i) => {
                    if e.twig(ui, cx, t, now, s, i, &rows[s.n], &beside, &columns) {
                        turned = Some(rows[s.n].key());
                    }
                }
            }
        }, |r, n| {
            if is_table {
                view.borrow().column_menu(r, &cols[n].name, &mut later);
            }
        });
        if let Some(p) = turned && !self.open_folds.remove(&p) {
            self.open_folds.insert(p);
        }
        if let Some(d) = out.did {
            self.head_does(ui, &cols, d);
        }
        later.into_iter().for_each(|f| f(self));
        if out.ground.clicked() {
            self.selected.clear();
            self.did.push(Did::Picked);
        }
        self.ground_menu(&out.ground);
        self.drop_on(cx, &out.ground);
        self.wheel_sizes(ui);
    }

    /// A thing in a row of the view. True: what is in it is to be shown, or not any more.
    #[allow(clippy::too_many_arguments)]
    fn twig(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, s: &Spot, i: &Item, row: &Row, beside: &[(crate::InfoKind, f32)], cells: &[(crate::InfoKind, f32)]) -> bool {
        let resp = ui.interact(s.open, Id::unique(("item", ui.scope_id(), &i.id, s.n)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        let places: Vec<_> = cells.iter().zip(&s.cells).map(|(c, r)| (c.0.clone(), *r)).collect();
        let on_arrow = row.arrow && resp.interact_pointer_pos().is_some_and(|p| p.x < s.arrow().max.x);
        if !on_arrow {
            self.behave(ui, cx, &resp, s.n, i, &places, None);
        }
        let turn = on_arrow && resp.clicked();
        let over = resp.contains_pointer();
        outline::row_back(ui, t, s.all, self.selected.contains(&i.id), over);
        let mut r = s.name.with_min_x(s.name.min.x + outline::STEP - 3.0);
        if row.arrow {
            metalcore::icons::paint(ui.painter(), s.arrow().center(), if row.open { "chevron-down" } else { "chevron-right" }, 14.0, t.c.muted);
            self.solo(ui, t, s.name, &row.key(), over);
            r.max.x -= 22.0;
        }
        let cut = self.name_line(ui, t, now, r, i, beside, over, ViewKind::Tree);
        // What scrolls goes on below the names, which stay.
        let clip = ui.clip_rect();
        if s.cells.first().is_some_and(|c| c.min.x < s.name.max.x) {
            ui.shrink_clip_rect(egui::Rect::everything_right_of(s.name.max.x + 2.0));
        }
        for ((k, _), r) in cells.iter().zip(&s.cells) {
            if r.max.x > ui.clip_rect().min.x && r.min.x < ui.clip_rect().max.x {
                self.info(ui, t, *r, k, i, over, now, true);
            }
        }
        ui.set_clip_rect(clip);
        if cut {
            resp.tip(&i.title);
        }
        turn
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_that_a_place_is_in() {
        assert_eq!(super::up("a/b/c").collect::<Vec<_>>(), ["a", "a/b"]);
        assert_eq!(super::up("a").count(), 0);
        assert_eq!(super::up("/home/x").collect::<Vec<_>>(), ["/home"]);
    }
}
