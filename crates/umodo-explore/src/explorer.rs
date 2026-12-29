//! The state of a Contents area: what is searched, how it is shown, what is selected, and the commands on it.

use crate::item::{InfoKind, Item};
use crate::pictures::Pictures;
use crate::shelf::{Saved, Shelf, ask_of};
use crate::source::{Ask, Found, Source, Tree};
use crate::views::Lay;
use egui::Rect;
use serde_json::{Value as Json, json};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use umodo_formats::time::Now;
use umodo_formats::types::info::{Seek, Show, ShowMore, View, ViewKind};
use umodo_sdk::{Command, Context, Cx, How, Load, Run};

/// Something that the app can do with items.
#[derive(Clone, Debug, Default)]
pub struct Action {
    pub name: String,
    pub icon: String,
    pub title: String,
    pub keys: String,
    pub danger: bool,
    /// After a line in the menu.
    pub line: bool,
    /// Kinds of items that it is for. Without any, all.
    pub kinds: Vec<String>,
}

impl Action {
    pub fn new(name: &str, icon: &str, title: &str, keys: &str) -> Action {
        Action { name: name.into(), icon: icon.into(), title: title.into(), keys: keys.into(), ..Default::default() }
    }
    pub fn line(mut self) -> Self {
        self.line = true;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn only(mut self, kinds: &[&str]) -> Self {
        self.kinds = kinds.iter().map(|k| k.to_string()).collect();
        self
    }
}

/// What somebody did, for the app to carry out.
#[derive(Clone, Debug)]
pub enum Did {
    Open(Item, How),
    /// An action of the app, or one that all have: "new", "duplicate", "delete", "hide", "toggle", "copy", "cut", "paste".
    Act(String, Vec<Item>),
    /// An info gets another value.
    Set(Vec<String>, String, Json),
    /// Things go to another folder, tag or context. True: they stay where they were too.
    Move(Vec<String>, Tree, String, bool),
    /// Something else was dropped on a place in a tree, or on the results ("").
    Dropped(Load, Tree, String),
    /// Something else is selected.
    Picked,
    /// What the area is saved with has changed.
    Changed,
    NewFolder(Tree, String),
    AskAi,
}

/// Draws a thing for the preview.
pub type Look = Rc<dyn Fn(&mut egui::Ui, &Item) -> bool>;

pub(crate) struct Edit {
    pub id: String,
    pub info: String,
    pub text: String,
    pub fresh: bool,
}

/// How many rows are fetched at once.
pub(crate) const PAGE: usize = 100;

pub struct Explorer {
    pub source: Box<dyn Source>,
    pub seek: Seek,
    pub ask: Ask,
    pub shelf: Rc<RefCell<Shelf>>,
    pub pictures: Rc<RefCell<Pictures>>,
    pub actions: Vec<Action>,
    /// Views that the app draws itself: their names, titles and icons.
    pub extra: Vec<(String, String, String)>,
    /// The one of them that is on.
    pub custom: Option<String>,
    /// Buttons at the end of the Item Selector: name, icon, text, tooltip, and whether it is lit. A click is an action
    /// of that name.
    pub end: Vec<(String, String, String, String, bool)>,
    /// What the "New" button says, and its tooltip. None: there is none.
    pub new: Option<(String, String)>,
    pub selected: BTreeSet<String>,
    pub active: Option<Item>,
    /// The one under the mouse.
    pub over: Option<Item>,
    /// What it says when there is nothing at all.
    pub nothing: (String, String),
    /// Folders can be made and renamed.
    pub folders: bool,
    /// Going to a folder shows only what is right in it.
    pub one_level: bool,
    /// What is searched is searched only right here too, not in what is below.
    pub only_here: bool,
    /// Draws what a thing looks like, in the room that there is. False: its picture or its icon will do.
    pub look: Option<Look>,
    pub(crate) found: Option<Arc<dyn Found>>,
    asked: Option<(Ask, u64, String)>,
    pub(crate) rows: HashMap<usize, Vec<Item>>,
    pub(crate) lay: Lay,
    pub(crate) cursor: Option<usize>,
    anchor: usize,
    pub(crate) reveal: bool,
    pub(crate) edit: Option<Edit>,
    /// Groups and folders that are closed or open: the others are as they are at first.
    pub(crate) turned: HashSet<String>,
    pub(crate) inside: HashMap<String, Arc<dyn Found>>,
    pub(crate) tab: usize,
    pub(crate) marquee: Option<(egui::Pos2, BTreeSet<String>)>,
    pub(crate) preview: bool,
    pub(crate) focus_find: bool,
    pub(crate) focus_at: bool,
    pub(crate) at_edit: Option<String>,
    pub(crate) naming: Option<String>,
    pub(crate) pop: Option<&'static str>,
    pub(crate) open_folds: HashSet<String>,
    pub(crate) lanes: Option<(f64, f64)>,
    pub(crate) results: Option<Rect>,
    history: Vec<(Ask, Seek)>,
    here: usize,
    pub(crate) did: Vec<Did>,
}

impl Explorer {
    pub fn new(source: Box<dyn Source>, shelf: Rc<RefCell<Shelf>>, pictures: Rc<RefCell<Pictures>>) -> Explorer {
        let mut e = Explorer {
            source,
            seek: Seek::default(),
            ask: Ask::default(),
            shelf,
            pictures,
            actions: vec![],
            extra: vec![],
            custom: None,
            end: vec![],
            new: None,
            selected: BTreeSet::new(),
            active: None,
            over: None,
            nothing: ("Nothing here yet".into(), String::new()),
            folders: false,
            one_level: false,
            only_here: false,
            look: None,
            found: None,
            asked: None,
            rows: HashMap::new(),
            lay: Lay::default(),
            cursor: None,
            anchor: 0,
            reveal: false,
            edit: None,
            turned: HashSet::new(),
            inside: HashMap::new(),
            tab: 0,
            marquee: None,
            preview: false,
            focus_find: false,
            focus_at: false,
            at_edit: None,
            naming: None,
            pop: None,
            open_folds: HashSet::new(),
            lanes: None,
            results: None,
            history: vec![],
            here: 0,
            did: vec![],
        };
        let first = e.shelf.borrow().seeks.first().cloned();
        if let Some(s) = first {
            e.take(&s);
        }
        e
    }

    // ---- What is asked, and what comes back.

    /// Shows a saved search.
    pub fn take(&mut self, s: &Saved) {
        self.seek = s.seek.clone();
        self.ask = ask_of(&s.seek);
        self.custom = s.extra.clone();
        self.tab = 0;
        self.lanes = None;
        self.turned.clear();
        self.did.push(Did::Changed);
    }

    /// Which saved search this is, unchanged.
    pub fn is(&self, s: &Saved) -> bool {
        let mut a = ask_of(&s.seek);
        a.kind = self.ask.kind.clone();
        self.custom == s.extra && self.seek.view == s.seek.view && self.seek.show == s.seek.show && a == self.ask
    }

    /// The saved search that is shown now.
    pub fn shown(&self) -> Option<String> {
        self.shelf.borrow().seeks.iter().find(|s| self.is(s)).map(|s| s.name.clone())
    }

    /// Whether only what is right in a place is shown. A search in a folder looks at everything below it, unless
    /// somebody wants it otherwise.
    pub fn is_here_only(&self) -> bool {
        self.ask.levels == Some(0) && (!self.one_level || self.only_here || self.ask.find.trim().is_empty())
    }

    pub fn turn_here_only(&mut self) {
        let on = !self.is_here_only();
        self.ask.levels = on.then_some(0);
        self.only_here = on && !self.ask.find.trim().is_empty();
        self.did.push(Did::Changed);
    }

    pub(crate) fn full_ask(&self) -> Ask {
        let mut a = self.ask.clone();
        if !self.is_here_only() {
            a.levels = a.levels.filter(|l| *l > 0);
        }
        let more = self.shelf.borrow().text();
        if !more.is_empty() {
            a.find = if a.find.trim().is_empty() { more } else { format!("{} {more}", a.find) };
        }
        let v = self.seek.view.clone().unwrap_or_default();
        a.sort = v.sort;
        a.group = v.group;
        if v.r#as == Some(ViewKind::Board) && a.group.is_empty() {
            a.group = vec!["kind".into()];
        }
        a
    }

    /// Asks again if anything has changed.
    pub fn refresh(&mut self, now: &Now) {
        let a = self.full_ask();
        let mark = self.source.mark();
        let day = now.local().date().to_string();
        if self.asked.as_ref().is_some_and(|x| x.0 == a && x.1 == mark && x.2 == day) {
            return;
        }
        let other = self.asked.as_ref().is_none_or(|x| x.0 != a);
        self.found = Some(self.source.find(&a, now));
        self.rows.clear();
        self.inside.clear();
        if other {
            self.reveal = false;
            if self.asked.is_some() {
                self.remember();
            } else {
                self.history = vec![(self.ask.clone(), self.seek.clone())];
            }
        }
        self.asked = Some((a, mark, day));
        // What is selected may be gone, or has changed.
        self.selected = std::mem::take(&mut self.selected).into_iter().filter(|id| self.source.get(id).is_some()).collect();
        if let Some(a) = &self.active {
            self.active = self.source.get(&a.id);
        }
        if let Some(a) = &self.active {
            self.cursor = self.found.as_ref().and_then(|f| f.place(&a.id));
        }
    }

    /// Something in the source is different although its mark is not.
    pub fn again(&mut self) {
        self.asked = None;
    }

    fn remember(&mut self) {
        self.history.truncate(self.here + 1);
        // Typing goes on in the same step.
        let bare = |a: &Ask| Ask { find: String::new(), ..a.clone() };
        let n = self.history.len();
        if n > 1 && bare(&self.history[n - 1].0) == bare(&self.ask) && self.ask.find.starts_with(&self.history[n - 1].0.find) {
            self.history[n - 1] = (self.ask.clone(), self.seek.clone());
        } else {
            self.history.push((self.ask.clone(), self.seek.clone()));
            if self.history.len() > 100 {
                self.history.remove(0);
            }
        }
        self.here = self.history.len() - 1;
    }

    pub fn can_go(&self, by: i32) -> bool {
        let to = self.here as i32 + by;
        to >= 0 && (to as usize) < self.history.len()
    }

    pub fn go(&mut self, by: i32) {
        if self.can_go(by) {
            self.go_to((self.here as i32 + by) as usize);
        }
    }

    pub(crate) fn go_to(&mut self, n: usize) {
        self.here = n;
        (self.ask, self.seek) = self.history[n].clone();
        // Not a step of its own.
        let a = self.full_ask();
        if let Some(x) = &mut self.asked {
            x.0 = a.clone();
            x.1 = u64::MAX;
        }
        self.did.push(Did::Changed);
    }

    pub(crate) fn steps(&self) -> (Vec<String>, usize) {
        (self.history.iter().map(|(a, _)| { let t = a.text(); if t.is_empty() { "Everything".into() } else { t } }).collect(), self.here)
    }

    pub fn total(&self) -> usize {
        self.found.as_ref().map_or(0, |f| f.total())
    }

    pub fn row(&mut self, i: usize) -> Option<Item> {
        let f = self.found.clone()?;
        let p = i / PAGE;
        if self.rows.len() > 60 && !self.rows.contains_key(&p) {
            self.rows.clear();
        }
        self.rows.entry(p).or_insert_with(|| f.rows(p * PAGE..(p + 1) * PAGE)).get(i % PAGE).cloned()
    }

    /// All that was found, up to a number.
    pub fn all(&self, most: usize) -> Vec<Item> {
        self.found.as_ref().map_or(vec![], |f| f.rows(0..most))
    }

    // ---- How it is shown.

    pub fn view(&self) -> View {
        self.seek.view.clone().unwrap_or_default()
    }

    pub fn view_mut(&mut self) -> &mut View {
        self.seek.view.get_or_insert_with(Default::default)
    }

    pub fn kind_of_view(&self) -> ViewKind {
        self.seek.view.as_ref().and_then(|v| v.r#as.clone()).unwrap_or(ViewKind::Table)
    }

    pub fn show_as(&mut self, v: ViewKind) {
        self.custom = None;
        let w = self.view_mut();
        if w.r#as.as_ref() != Some(&v) {
            w.size = None;
        }
        w.r#as = Some(v);
        self.reveal = true;
        self.did.push(Did::Changed);
    }

    /// The infos that are shown, each with the width of its column.
    pub fn columns(&self) -> Vec<(InfoKind, f32)> {
        let all = self.source.infos(&self.ask.kind);
        if self.seek.show.is_empty() {
            // In a folder, everything has the same one.
            let here = self.one_level && self.ask.tree == Tree::Folders && !self.ask.at.is_empty() && self.is_here_only();
            return all.into_iter().filter(|k| k.seen && !(here && k.name == "folder")).map(|k| { let w = k.wide; (k, w) }).collect();
        }
        self.seek
            .show
            .iter()
            .filter_map(|s| {
                let (name, title, wide) = match s {
                    Show::Info(n) => (n.clone(), None, None),
                    Show::More(m) => (m.info.clone(), m.title.clone(), m.width),
                };
                if name == "title" {
                    return None;
                }
                let mut k = all.iter().find(|k| k.name == name).cloned().unwrap_or_else(|| InfoKind::text(&name, &pretty(&name), ""));
                if let Some(t) = title {
                    k.title = t;
                }
                let w = wide.map_or(k.wide, |w| w as f32);
                Some((k, w))
            })
            .collect()
    }

    /// Writes down which infos are shown, as they are now, to change something about them.
    pub(crate) fn pin_columns(&mut self) {
        if self.seek.show.is_empty() {
            self.seek.show = self.columns().into_iter().map(|(k, _)| Show::Info(k.name)).collect();
        }
    }

    pub(crate) fn set_width(&mut self, name: &str, w: f32) {
        self.pin_columns();
        for s in &mut self.seek.show {
            let n = match s { Show::Info(n) => n.clone(), Show::More(m) => m.info.clone() };
            if n == name {
                *s = match s.clone() {
                    Show::Info(n) => Show::More(Box::new(ShowMore { info: n, width: Some(w as f64), ..Default::default() })),
                    Show::More(m) => Show::More(Box::new(ShowMore { width: Some(w as f64), ..*m })),
                };
            }
        }
        self.did.push(Did::Changed);
    }

    pub(crate) fn turn_column(&mut self, name: &str) {
        self.pin_columns();
        let is = |s: &Show| match s { Show::Info(n) => n == name, Show::More(m) => m.info == name };
        if self.seek.show.iter().any(is) {
            self.seek.show.retain(|s| !is(s));
            if self.seek.show.is_empty() {
                self.seek.show.push(Show::Info("title".into()));
            }
        } else {
            self.seek.show.push(Show::Info(name.into()));
        }
        self.did.push(Did::Changed);
    }

    /// Sorts by an info; once more, the other way around; a third time, not at all.
    pub fn sort_by(&mut self, name: &str) {
        let v = self.view_mut();
        let down = format!("{name} desc");
        v.sort = match v.sort.first() {
            Some(s) if *s == name => vec![down],
            Some(s) if *s == down => vec![],
            _ => vec![name.into()],
        };
        self.did.push(Did::Changed);
    }

    // ---- What is selected.

    /// What a command is about: the thing under the mouse, or all that is selected if it is one of them.
    pub fn targets(&self) -> Vec<Item> {
        let chosen = || self.selected.iter().filter_map(|id| self.source.get(id)).collect::<Vec<_>>();
        match &self.over {
            Some(o) if !self.selected.contains(&o.id) => vec![o.clone()],
            _ if !self.selected.is_empty() => chosen(),
            _ => self.active.iter().cloned().collect(),
        }
    }

    pub fn pick(&mut self, id: &str) {
        if let Some(i) = self.source.get(id) {
            self.selected = [id.to_string()].into();
            self.active = Some(i);
            self.cursor = self.found.as_ref().and_then(|f| f.place(id));
            self.anchor = self.cursor.unwrap_or(0);
            self.reveal = true;
            self.did.push(Did::Picked);
        }
    }

    pub(crate) fn click(&mut self, at: usize, item: &Item, ctrl: bool, shift: bool) {
        if shift {
            let (a, b) = (self.anchor.min(at), self.anchor.max(at));
            let ids: Vec<String> = self.found.as_ref().map_or(vec![], |f| f.rows(a..b + 1)).into_iter().map(|i| i.id).collect();
            if !ctrl {
                self.selected.clear();
            }
            self.selected.extend(ids);
        } else if ctrl {
            if !self.selected.remove(&item.id) {
                self.selected.insert(item.id.clone());
            }
            self.anchor = at;
        } else {
            self.selected = [item.id.clone()].into();
            self.anchor = at;
        }
        self.cursor = Some(at);
        self.active = Some(item.clone());
        self.did.push(Did::Picked);
    }

    fn step(&mut self, dx: i32, dy: i32, extend: bool) {
        let n = self.total();
        if n == 0 {
            return;
        }
        let to = match self.cursor {
            None => 0,
            Some(c) => self.lay.next(c.min(n - 1), dx, dy, n),
        };
        if let Some(i) = self.row(to) {
            self.click(to, &i, false, extend);
            self.reveal = true;
        }
    }

    pub fn clear_filters(&mut self) {
        self.ask.tags.clear();
        self.ask.values.clear();
        self.ask.times = None;
        self.shelf.borrow_mut().filters.iter_mut().for_each(|f| f.on = false);
        self.did.push(Did::Changed);
    }

    /// How many filters are on besides the search bar.
    pub fn active_filters(&self) -> usize {
        self.ask.tags.len() + self.ask.values.iter().filter(|v| !v.1.is_empty()).count() + usize::from(self.ask.times.is_some()) + self.shelf.borrow().filters.iter().filter(|f| f.on).count()
    }

    pub fn rename(&mut self) {
        if let Some(i) = self.targets().into_iter().next() {
            self.edit = Some(Edit { id: i.id, info: "title".into(), text: i.title, fresh: true });
        }
    }

    // ---- What the shell asks for.

    /// Runs one of the commands of [`commands`]. False: it isn't one of them.
    pub fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let shift = r.args.get("extend").as_bool() == Some(true);
        let act = |s: &mut Explorer, name: &str| {
            let t = s.targets();
            if !t.is_empty() || matches!(name, "new" | "paste") {
                s.did.push(Did::Act(name.into(), t));
            }
        };
        match r.command.as_str() {
            "item-up" => self.step(0, -1, shift),
            "item-down" => self.step(0, 1, shift),
            "item-left" => self.step(-1, 0, shift),
            "item-right" => self.step(1, 0, shift),
            "more-up" => self.step(0, -1, true),
            "more-down" => self.step(0, 1, true),
            "item-open" | "item-open-tab" => {
                let how = if r.command == "item-open" { How::Best } else { How::Tab };
                for i in self.targets().into_iter().take(12) {
                    self.did.push(Did::Open(i, how));
                }
            }
            "item-preview" => self.preview = !self.preview,
            "item-new" => act(self, "new"),
            "item-rename" => self.rename(),
            "item-duplicate" => act(self, "duplicate"),
            "item-delete" => act(self, "delete"),
            "item-toggle" => act(self, "toggle"),
            "item-copy" => act(self, "copy"),
            "item-cut" => act(self, "cut"),
            "item-paste" => act(self, "paste"),
            "item-tags" => {
                if let Some(i) = self.targets().into_iter().next() {
                    self.edit = Some(Edit { text: i.list("tags").join(", "), id: i.id, info: "tags".into(), fresh: true });
                }
            }
            "item-path" => {
                let l: Vec<String> = self.targets().iter().map(|i| if i.at.is_empty() { i.title.clone() } else { format!("{}/{}", i.at, i.title) }).collect();
                cx.toast("copy", if l.len() == 1 { "Path copied".to_string() } else { format!("{} paths copied", l.len()) });
                self.did.push(Did::Act("copy-text".into(), vec![Item { title: l.join("\n"), ..Default::default() }]));
            }
            "select-all" => {
                self.selected = self.all(20000).into_iter().map(|i| i.id).collect();
                self.did.push(Did::Picked);
            }
            "find" => self.focus_find = true,
            "address" => {
                self.focus_at = true;
                self.at_edit = Some(self.ask.at.clone());
            }
            "search-back" => self.go(-1),
            "search-forward" => self.go(1),
            "rerun" => self.again(),
            "infos" => self.pop = if self.pop == Some("infos") { None } else { Some("infos") },
            "quick-filters" => self.pop = if self.pop == Some("filters") { None } else { Some("filters") },
            "clear-filters" => self.clear_filters(),
            "save-seek" => self.naming = Some(String::new()),
            "open-all" | "close-all" => {
                // At first all groups are open, and all folders are closed.
                self.turned.clear();
                let open = r.command == "open-all";
                if !open {
                    fn go(l: &[crate::source::Group], at: &str, to: &mut HashSet<String>) {
                        for g in l {
                            let k = format!("{at}/{}", g.title);
                            go(&g.groups, &k, to);
                            to.insert(k);
                        }
                    }
                    if let Some(f) = &self.found {
                        go(&f.groups(), "", &mut self.turned);
                    }
                    self.open_folds.clear();
                }
            }
            c => {
                if let Some(n) = c.strip_prefix("rate-").and_then(|n| n.parse::<u32>().ok()) {
                    let ids: Vec<String> = self.targets().into_iter().map(|i| i.id).collect();
                    if !ids.is_empty() {
                        self.did.push(Did::Set(ids, "rating".into(), json!(n)));
                    }
                } else if let Some(n) = c.strip_prefix("view-").and_then(|n| n.parse::<usize>().ok()) {
                    if let Some(v) = crate::views::ALL.get(n - 1) {
                        self.show_as(v.0.clone());
                    }
                } else if let Some(n) = c.strip_prefix("seek-").and_then(|n| n.parse::<usize>().ok()) {
                    let s = self.shelf.borrow().seeks.get(n - 1).cloned();
                    if let Some(s) = s {
                        self.take(&s);
                    }
                } else if self.actions.iter().any(|a| a.name == c) {
                    act(self, c);
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// Tells the shell which contexts hold.
    pub fn say_contexts(&self, cx: &mut Cx) {
        // A view of the app's own has no results to move through.
        if self.custom.is_some() {
            return;
        }
        if let Some(i) = &self.over {
            cx.context(&format!("explorer:over-item/{}", i.kind));
        } else if self.results.is_some() {
            cx.context("explorer:over-empty");
        }
        if !self.selected.is_empty() {
            cx.context("explorer:selection");
            // Which types of items, as far as a hotkey can want to know.
            for k in self.selected.iter().take(200).filter_map(|id| self.source.get(id)).map(|i| i.kind).collect::<BTreeSet<_>>() {
                cx.context(&format!("explorer:selection/{k}"));
            }
        }
        cx.context("explorer:here");
    }

    /// What somebody did since the last time.
    pub fn did(&mut self) -> Vec<Did> {
        std::mem::take(&mut self.did)
    }

    // ---- Saving.

    pub fn save(&self) -> Json {
        let a = &self.ask;
        // What is in the folder is named from there on, so that all of it can be somewhere else one day.
        let active = self.active.as_ref().map(|x| x.id.as_str()).filter(|id| *id != a.at).map(|id| match id.strip_prefix(&a.at).and_then(|r| r.strip_prefix('/')) {
            Some(r) if !a.at.is_empty() => format!("./{r}"),
            _ => id.to_string(),
        });
        let mut out = json!({ "seek": self.seek, "find": a.find, "kind": a.kind, "tree": a.tree as usize, "at": a.at, "levels": a.levels, "custom": self.custom, "active": active });
        // Only what isn't as usual.
        out.as_object_mut().unwrap().retain(|k, v| k == "seek" || k == "levels" && !v.is_null() || !(v.is_null() || *v == json!("") || *v == json!(0)));
        out
    }

    pub fn load(&mut self, j: &Json) {
        if let Ok(s) = serde_json::from_value::<Seek>(j["seek"].clone()) {
            self.seek = s;
        }
        let text = |k: &str| j[k].as_str().unwrap_or("").to_string();
        if j.is_object() && j.get("seek").is_some() {
            self.ask = Ask { find: text("find"), kind: text("kind"), at: text("at"), levels: j["levels"].as_u64().map(|l| l as u32), tree: [Tree::Folders, Tree::Tags, Tree::Contexts][j["tree"].as_u64().unwrap_or(0).min(2) as usize], ..Default::default() };
            self.custom = j["custom"].as_str().map(String::from);
        }
        if let Some(a) = j["active"].as_str() {
            self.pick(&a.strip_prefix("./").map_or(a.to_string(), |r| format!("{}/{r}", self.ask.at)));
        }
        if let Some(f) = j["search"].as_str() {
            self.ask.find = f.into();
        }
    }
}

/// "made-by" is "Made by".
pub use metalcore::theme::pretty;

/// The commands that come with it, for the areas that have it.
pub fn commands(areas: &[&str]) -> Vec<Command> {
    let one = |name: &str, title: &str, icon: &str, keys: &[&str], when: &str, group: &str| {
        let mut l = vec![];
        for a in areas {
            let c = Command::new(name, title, icon, keys).area(a).group(group);
            l.push(if when.is_empty() { c } else { c.when(when) });
        }
        l
    };
    let over = "explorer:over-item";
    let mut l = vec![];
    l.extend(one("item-open", "Open", "arrow-up-right", &["E", "Enter"], "explorer:here", "Items"));
    l.extend(one("item-open-tab", "Open in a new tab", "square-plus", &["Ctrl+E"], "explorer:here", "Items"));
    l.extend(one("item-preview", "Look at it", "eye", &["Space"], "explorer:here", "Items"));
    l.extend(one("item-new", "New", "plus", &["N"], "explorer:here", "Items"));
    l.extend(one("item-rename", "Rename", "pencil", &["F2"], "explorer:here", "Items"));
    l.extend(one("item-duplicate", "Duplicate", "copy-plus", &["Ctrl+D"], "explorer:here", "Items"));
    l.extend(one("item-delete", "Delete", "trash-2", &["X", "Delete"], "explorer:here", "Items"));
    l.extend(one("item-tags", "Tags", "tag", &["T"], "explorer:here", "Items"));
    l.extend(one("item-toggle", "On / off", "power", &["O"], "explorer:here", "Items"));
    l.extend(one("item-copy", "Copy", "copy", &["Ctrl+C"], "explorer:here", "Items"));
    l.extend(one("item-cut", "Cut", "scissors", &["Ctrl+X"], "explorer:here", "Items"));
    l.extend(one("item-paste", "Paste", "clipboard-paste", &["Ctrl+V"], "explorer:here", "Items"));
    l.extend(one("item-path", "Copy the path", "link", &["Ctrl+Shift+C"], over, "Items"));
    for n in 0..=5 {
        l.extend(one(&format!("rate-{n}"), &if n == 0 { "No stars".to_string() } else { format!("{n} star{}", if n == 1 { "" } else { "s" }) }, "star", &[&n.to_string()], over, "Items").into_iter().map(Command::quiet));
    }
    for (name, title, icon, keys) in [("item-up", "Up", "arrow-up", ["Up", "W"]), ("item-down", "Down", "arrow-down", ["Down", "S"]), ("item-left", "Left", "arrow-left", ["Left", "A"]), ("item-right", "Right", "arrow-right", ["Right", "D"])] {
        l.extend(one(name, title, icon, &keys, "explorer:here", "Items").into_iter().map(Command::quiet));
    }
    l.extend(one("more-up", "Select upwards", "arrow-up", &["Shift+Up"], "explorer:here", "Items").into_iter().map(Command::quiet));
    l.extend(one("more-down", "Select downwards", "arrow-down", &["Shift+Down"], "explorer:here", "Items").into_iter().map(Command::quiet));
    l.extend(one("select-all", "Select all", "list-checks", &["Ctrl+A"], "explorer:here", "Items"));
    l.extend(one("find", "Find", "search", &["F", "Ctrl+F"], "", "Search"));
    l.extend(one("address", "Address", "folder-search", &["F4", "Ctrl+L"], "", "Search"));
    l.extend(one("search-back", "Previous search", "arrow-left", &["Alt+Left", "Q"], "explorer:here", "Search"));
    l.extend(one("search-forward", "Next search", "arrow-right", &["Alt+Right"], "explorer:here", "Search"));
    l.extend(one("rerun", "Search again", "refresh-cw", &["F5", "R"], "explorer:here", "Search"));
    l.extend(one("infos", "Which infos are shown", "info", &["I"], "explorer:here", "Search"));
    l.extend(one("quick-filters", "Quick filters", "funnel", &["Shift+F"], "explorer:here", "Search"));
    l.extend(one("clear-filters", "No filters", "funnel-x", &["Alt+F"], "explorer:here", "Search"));
    l.extend(one("save-seek", "Save this search", "bookmark-plus", &["Ctrl+S"], "explorer:here", "Search"));
    l.extend(one("open-all", "Open all groups", "chevrons-up-down", &["Shift+D"], "explorer:here", "View"));
    l.extend(one("close-all", "Close all groups", "chevrons-down-up", &["Shift+A"], "explorer:here", "View"));
    for (n, v) in crate::views::ALL.iter().enumerate().take(9) {
        l.extend(one(&format!("view-{}", n + 1), v.1, v.2, &[&format!("Alt+{}", n + 1)], "explorer:here", "View").into_iter().map(Command::quiet));
    }
    l
}

pub fn contexts() -> Vec<Context> {
    vec![
        Context::new("explorer:here", "Over results", "The mouse is over an area with results"),
        Context::new("explorer:over-item", "Over an item", "The mouse is over a result. explorer:over-item/doo: over one of this type"),
        Context::new("explorer:over-empty", "Over an empty place", "The mouse is over results, but on none of them"),
        Context::new("explorer:selection", "Something is selected", "One or more results are selected. explorer:selection/image: one of this type"),
    ]
}
