//! Folders, tags and contexts as trees: the sections at the side, and the view that shows things below what they are in.

use crate::explorer::{Did, Explorer};
use umodo_sdk::explore::{Fold, Item};
use crate::grow::{Leaf, Row, way_to};
use crate::source::{Ask, Tree};
use crate::views::hue_of;
use egui::{Id, Sense, Stroke, StrokeKind, Ui};
use metalcore::draw::line;
use metalcore::{Btn, Col, Field, Metal, Node, Outline, Spot, Theme, Tips, Twig, outline, pop, th};
use serde_json::{Value as Json, json};
use umodo_formats::time::Now;
use umodo_formats::types::info::ViewKind;
use umodo_host::{Carry, Cx, Load};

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
            w.open.extend(way_to(&at).into_iter().map(|p| (tree, p)));
            w.seen[k] = Some(at.clone());
            w.turn += 1;
        }
        let rows = self.section_rows(ui.ctx(), &mut w, tree, &now);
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
        let (mut turned, mut more) = (None, false);
        let out = Outline::new(id, &cols).no_head().reveal(to).more(t.row()).show(ui, &twigs, |ui, s| match &rows[s.n].leaf {
            Leaf::Fold(f) => {
                if self.fold(ui, cx, &t, s, tree, f, &rows[s.n], false) {
                    turned = Some(f.path.clone());
                }
            }
            Leaf::Item(i) => self.leaf(ui, cx, &t, s, i),
            Leaf::More(n) => more |= rest(ui, &t, s, *n),
        }, |_, _| {});
        if more {
            w.more[k] = w.more[k].max(1) * 4;
            w.turn += 1;
        }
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

    pub(crate) fn tree(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        let o = self.opts();
        let table = o.on("table");
        let rows = self.tree_rows(ui.ctx(), now);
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
                let s = match &r.leaf { Leaf::Fold(f) => &f.title, Leaf::Item(i) => &i.title, Leaf::More(_) => "" };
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
        let (mut turned, mut more) = (None, false);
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
                Leaf::More(n) => more |= rest(ui, t, s, *n),
            }
        }, |r, n| {
            if is_table {
                view.borrow().column_menu(r, &cols[n].name, &mut later);
            }
        });
        if let Some(p) = turned {
            self.turn_fold(p);
        }
        if more {
            self.grow_on();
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

/// The last row of a place that has more in it than is shown, `n` things if somebody has counted them. True: more is to be shown.
fn rest(ui: &mut Ui, t: &Theme, s: &Spot, n: usize) -> bool {
    let resp = ui.interact(s.open, Id::unique(("more", ui.scope_id(), s.n)), Sense::click());
    outline::row_back(ui, t, s.all, false, resp.hovered());
    let title = if n == 0 { "Show more".to_string() } else { format!("{n} more") };
    Node { open: None, icon: "ellipsis", color: t.c.muted, title: &title, ink: t.c.text_2, font: t.font() }.paint(ui, s.name);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &title));
    resp.clicked()
}
