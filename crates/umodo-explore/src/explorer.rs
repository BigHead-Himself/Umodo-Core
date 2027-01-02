//! The state of a Contents area: what is searched, how it is shown, what is selected, and the commands on it.

use umodo_sdk::explore::{InfoKind, Item};
use crate::pictures::Pictures;
use crate::shelf::{Last, Saved, Shelf};
use crate::source::{Ask, Found, Source, Tree, WHEN};
use crate::views::Lay;
pub use umodo_sdk::explore::{Action, Did};
use crate::want::Want;
use egui::Rect;
use serde_json::{Value as Json, json};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use umodo_formats::query::{Query, parse};
use umodo_formats::time::Now;
use umodo_sdk::kit::Period;
use umodo_formats::types::info::{Filter, InfoLook, Place, Search, Seek, Show, ShowMore, View, ViewKind};
use umodo_host::{Chosen, Command, Context, Cx, How, Run};

/// What was looked at once, to go back to.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Step {
    /// When it was left, in microseconds.
    pub at: i64,
    pub ask: Ask,
    pub seek: Seek,
    pub on: BTreeSet<String>,
    pub any: bool,
    pub custom: Option<String>,
}

/// Draws a thing for the preview.
pub type Look = Rc<dyn Fn(&mut egui::Ui, &Item) -> bool>;

pub(crate) struct Edit {
    pub id: String,
    pub info: String,
    pub text: String,
    pub fresh: bool,
    /// All things that get the value, if it isn't only this one.
    pub also: Vec<String>,
}

/// How many rows are fetched at once.
pub(crate) const PAGE: usize = 100;

pub struct Explorer {
    pub source: Box<dyn Source>,
    pub seek: Seek,
    pub ask: Ask,
    pub shelf: Rc<RefCell<Shelf>>,
    /// The quick filters that are on, by their names, and whether one of them is enough.
    pub on: BTreeSet<String>,
    pub any: bool,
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
    /// Says which things are sounds and films, and where their files are: they play in the preview.
    pub sounds: Option<crate::plays::Sounds>,
    pub(crate) open: Option<crate::plays::Open>,
    pub(crate) way: crate::plays::Way,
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
    pub(crate) tab: usize,
    pub(crate) marquee: Option<(egui::Pos2, BTreeSet<String>)>,
    pub(crate) preview: bool,
    pub(crate) focus_find: bool,
    pub(crate) focus_at: bool,
    pub(crate) at_edit: Option<String>,
    /// How high the search bar is while it has several lines.
    pub(crate) tall: Option<f32>,
    pub(crate) saving: Option<crate::seeks::Saving>,
    pub(crate) seeks: crate::seeks::Seeks,
    pub(crate) hops: crate::seeks::Seeks,
    pub(crate) quick: crate::quick::Quick,
    pub(crate) chooser: crate::infos::Chooser,
    pub(crate) prompt: Option<crate::ask::Prompt>,
    pub(crate) twigs: crate::grow::Twigs,
    pub(crate) grown: crate::grow::Grown,
    /// The values of the infos that things are filtered by, until something else is asked for.
    pub(crate) facets: HashMap<String, Rc<Vec<(Json, usize)>>>,
    pub(crate) pop: Option<&'static str>,
    pub(crate) open_folds: HashSet<String>,
    pub(crate) lanes: Option<(f64, f64)>,
    /// The lowest and the highest value of an info, for looks that depend on them.
    pub(crate) ranges: HashMap<String, (f64, f64)>,
    /// The rows of the tree, while the results are shown as one.
    pub(crate) order: Option<Rc<Vec<crate::grow::Row>>>,
    pub(crate) totals: crate::table::Totals,
    /// Somebody wants to choose what is shown.
    pub(crate) wants_infos: bool,
    /// How often something else was found.
    pub(crate) finds: u64,
    /// A search with the mark of its source, and the type that it names.
    named: RefCell<((String, u64), String)>,
    /// Since when it is this that is asked for.
    pub(crate) found_at: std::time::Instant,
    pub(crate) made: crate::charts::Made,
    /// The part of a chart that is looked at alone.
    pub(crate) dive: Vec<String>,
    /// The parts of a chart that its legend hides, and the chart that this belongs to.
    pub(crate) hidden: ((ViewKind, String), HashSet<usize>),
    /// The menu that is open is about a mark of the chart, not about its ground.
    pub(crate) mark_menu: bool,
    /// The node that stays where somebody has dragged it, if the menu is about it, and the one that is to be let go.
    pub(crate) pinned: Option<usize>,
    pub(crate) unpin: Option<usize>,
    /// Filters that somebody has added.
    pub(crate) added: Vec<String>,
    pub(crate) know: crate::look::Know,
    /// It only shows what is chosen elsewhere, and has no results of its own.
    pub alone: bool,
    /// What was chosen when that was said last: the active thing, how many, and the first and the last of them.
    said: (String, usize, String, String),
    /// It is a Mini-Expo.
    pub mini: Option<crate::mini::Mini>,
    pub(crate) minis: crate::mini::Minis,
    /// The type of things isn't chosen: all of them are looked for.
    pub locked: bool,
    /// Whoever has it here shows itself which time is asked for.
    pub own_period: bool,
    /// What usually can be done with things, but not with these: "duplicate", "cut", "copy", "paste", "rename", "beside",
    /// "delete". "delete:title": not with things of this kind.
    pub lacks: Vec<String>,
    /// What can be done when nothing was found: name, icon, title and tooltip of a button. A click is [`Did::Act`].
    pub missed: Option<Action>,
    /// The rows of a tree that the source has made, as they were drawn last.
    pub(crate) outlined: Option<crate::grow::Outlined>,
    /// When the infos to choose from were last in sight.
    pub(crate) infos_at: f64,
    pub(crate) results: Option<Rect>,
    pub(crate) history: Vec<Step>,
    /// When the step that is shown was noted, until it is written down.
    pub(crate) noted: Option<std::time::Instant>,
    /// The type of things that was looked at, and how: whatever changes that is there again when it is looked at the next time.
    looked: Option<(String, Last)>,
    looked_at: Option<std::time::Instant>,
    /// How a saved search looks that asks for something special. That goes with it, and isn't how the type of things looks.
    lent: Option<Last>,
    /// The caret is in the search or in the address.
    pub(crate) in_search: bool,
    /// The active thing has others under it.
    pub(crate) on_branch: bool,
    /// The things can only be looked at.
    pub read_only: bool,
    /// The views were gone through with the wheel while their key is held.
    pub(crate) wheeled: bool,
    pub(crate) here: usize,
    pub(crate) did: Vec<Did>,
    /// The area that it is in.
    pub(crate) area: umodo_host::Area,
}

/// So long nothing is shown where apps are asked for their things, before it says that they are.
pub(crate) const APPS_ANSWER: std::time::Duration = std::time::Duration::from_millis(400);

/// "Mindoo", "Mindoo and Tracker"
pub(crate) fn and(l: &[String]) -> String {
    match l { [] => String::new(), [one] => one.clone(), [l @ .., last] => format!("{} and {last}", l.join(", ")) }
}

/// A search without the one part of it that this is, and what that part says.
fn take_part<T>(find: &str, of: impl Fn(&Query) -> Option<T>) -> (String, Option<T>) {
    match parse(find.trim()).query {
        Query::All(mut l) => {
            let at: Vec<usize> = (0..l.len()).filter(|n| of(&l[*n]).is_some()).collect();
            let [at] = at[..] else { return (find.to_string(), None) };
            let is = of(&l.remove(at));
            (if l.len() == 1 { l[0].to_string() } else { Query::All(l).to_string() }, is)
        }
        q => of(&q).map_or((find.to_string(), None), |x| (String::new(), Some(x))),
    }
}

/// A search without the time that it says, and that time.
pub(crate) fn take_when(find: &str) -> (String, Option<Want>) {
    let want = |q: &Query| match q {
        Query::Key { key, .. } if key == WHEN => Want::read(&q.to_string())?.into_iter().next().map(|w| w.1),
        _ => None,
    };
    if find.contains(WHEN) { take_part(find, want) } else { (find.to_string(), None) }
}

/// A search without the types of things that it asks for, and these: "event;meal".
pub(crate) fn take_kind(find: &str) -> (String, Option<String>) {
    if !find.contains('@') {
        return (find.to_string(), None);
    }
    take_part(find, |q| match q { Query::Kind(l) => Some(l.join(";")), _ => None })
}

impl Explorer {
    pub fn new(source: Box<dyn Source>, shelf: Rc<RefCell<Shelf>>, pictures: Rc<RefCell<Pictures>>) -> Explorer {
        let mut e = Explorer {
            source,
            seek: Seek::default(),
            ask: Ask::default(),
            shelf,
            on: BTreeSet::new(),
            any: false,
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
            sounds: None,
            open: None,
            way: Default::default(),
            found: None,
            asked: None,
            rows: HashMap::new(),
            lay: Lay::default(),
            cursor: None,
            anchor: 0,
            reveal: false,
            edit: None,
            turned: HashSet::new(),
            tab: 0,
            marquee: None,
            preview: false,
            focus_find: false,
            focus_at: false,
            at_edit: None,
            tall: None,
            saving: None,
            seeks: Default::default(),
            hops: Default::default(),
            quick: Default::default(),
            chooser: Default::default(),
            prompt: None,
            twigs: Default::default(),
            grown: Default::default(),
            facets: HashMap::new(),
            pop: None,
            open_folds: HashSet::new(),
            lanes: None,
            ranges: HashMap::new(),
            order: None,
            totals: Default::default(),
            wants_infos: false,
            finds: 0,
            named: Default::default(),
            found_at: std::time::Instant::now(),
            made: Default::default(),
            dive: vec![],
            hidden: ((ViewKind::Table, String::new()), HashSet::new()),
            mark_menu: false,
            pinned: None,
            unpin: None,
            added: vec![],
            know: Default::default(),
            alone: false,
            said: Default::default(),
            mini: None,
            minis: Default::default(),
            locked: false,
            own_period: false,
            infos_at: -9.0,
            lacks: vec![],
            missed: None,
            outlined: None,
            results: None,
            history: vec![],
            noted: None,
            looked: None,
            looked_at: None,
            lent: None,
            in_search: false,
            on_branch: false,
            read_only: false,
            wheeled: false,
            here: 0,
            did: vec![],
            area: Default::default(),
        };
        let first = e.shelf.borrow().start().cloned();
        if let Some(s) = &first {
            e.put(s);
        }
        let last = e.shelf.borrow().look(&e.ask.kind).cloned();
        if let Some(l) = last && first.is_none_or(|s| s.asks_all()) {
            e.look_as(l);
        }
        e
    }

    // ---- Each type of things as it was looked at last.

    /// How things are looked at now.
    fn look_now(&self) -> Last {
        let mut view = self.seek.view.clone();
        if let Some(c) = &self.custom {
            view.get_or_insert_with(Default::default).options.insert(OWN.into(), json!(c));
        }
        Last { view, show: self.seek.show.clone() }
    }

    fn look_as(&mut self, l: Last) {
        (self.custom, self.seek.view) = own_view(&l.view);
        self.seek.show = l.show;
        self.tab = 0;
        self.lanes = None;
    }

    /// How the things of this type usually look, as the app says.
    pub(crate) fn usual_look(&self) -> Last {
        let s = self.shelf.borrow().usual(&self.kind()).cloned();
        let mut view = s.as_ref().and_then(|s| s.seek.view.clone());
        if let Some(c) = s.and_then(|s| s.extra) {
            view.get_or_insert_with(Default::default).options.insert(OWN.into(), json!(c));
        }
        Last { view, show: vec![] }
    }

    /// Whether the view is as it usually is for things of this type.
    pub(crate) fn is_usual_view(&self) -> bool {
        self.look_now().view.unwrap_or_default() == self.usual_look().view.unwrap_or_default()
    }

    /// The next time, things of this type are looked at as they are now.
    fn remember(&mut self) {
        // What is chosen from in a small list is always looked at the same way.
        if self.mini.is_some() {
            return;
        }
        let (kind, usual, mut now) = (self.kind(), self.usual_look(), self.look_now());
        if let Some(lent) = &self.lent {
            let base = self.shelf.borrow().look(&kind).cloned();
            now = now.since(lent, base.as_ref().unwrap_or(&usual));
        }
        let own = !now.is(&usual);
        self.shelf.borrow_mut().set_look(&kind, own.then_some(now));
        self.looked_at = Some(std::time::Instant::now());
    }

    /// Writes down what somebody changes about how things are looked at. Whether that still has to be done.
    pub(crate) fn keep_look(&mut self) -> bool {
        let now = self.look_now();
        match &self.looked {
            Some((kind, l)) if *kind == self.kind() => if *l != now {
                self.remember();
            } else if self.looked_at.is_some_and(|t| t.elapsed().as_secs_f32() > 2.0) {
                self.looked_at = None;
                self.shelf.borrow_mut().keep_looks();
            },
            _ => {}
        }
        self.looked = Some((self.kind(), now));
        self.looked_at.is_some()
    }

    /// Shows the things of this type as they were looked at last. The first time, as the app says, and if it doesn't, as the
    /// ones before.
    pub(crate) fn as_last(&mut self) {
        let kind = self.kind();
        let l = { let s = self.shelf.borrow(); s.look(&kind).cloned().or_else(|| s.usual(&kind).filter(|u| u.kind() == kind).map(|_| self.usual_look())) };
        let l = l.unwrap_or_else(|| {
            // What these things don't have can't be a column, an order or an axis.
            let infos = self.source.infos(&kind);
            let has = |s: &String| { let n = s.trim_end_matches(" desc").split(" by ").next().unwrap_or(s); matches!(n, "title" | "count") || n.contains(['.', '=']) || infos.iter().any(|k| k.name == n) };
            let mut l = self.look_now();
            l.show.clear();
            if let Some(v) = &mut l.view {
                v.sort.retain(has);
                v.group.retain(has);
                v.y.retain(has);
                for x in [&mut v.x, &mut v.color, &mut v.dot] {
                    *x = x.take().filter(has);
                }
            }
            l
        });
        self.look_as(l);
        self.turned.clear();
        self.lent = None;
        // Only what somebody changes from here on is kept.
        self.looked = Some((kind, self.look_now()));
    }

    /// Things of any type, for instance what is in a folder, as they were looked at last. The first time, they are a list by
    /// name: days and kinds are for searches.
    pub fn any_kind(&mut self) {
        if self.ask.kind.is_empty() && self.lent.is_none() {
            return;
        }
        self.ask.kind.clear();
        let known = { let s = self.shelf.borrow(); s.look("").is_some() || s.usual("").is_some() };
        self.as_last();
        if !known {
            self.view_mut().group.clear();
            self.view_mut().sort.clear();
            self.looked = Some((String::new(), self.look_now()));
        }
        self.did.push(Did::Changed);
    }

    // ---- What is asked, and what comes back.

    /// Shows a saved search. What isn't saved with it stays as it is.
    pub fn take(&mut self, s: &Saved) {
        self.note();
        self.put(s);
        if s.path.is_none() || s.seek.view.is_some() || !s.seek.show.is_empty() {
            if s.asks_all() {
                self.lent = None;
                self.remember();
            } else {
                self.lent = Some(self.look_now());
            }
            self.looked = Some((self.kind(), self.look_now()));
        }
        self.note();
        self.shelf.borrow_mut().visit(&s.id());
        self.did.push(Did::Changed);
    }

    fn put(&mut self, s: &Saved) {
        let own = s.path.is_none();
        let was = self.kind();
        if own || s.seek.search.is_some() {
            (self.ask, self.on, self.any) = self.read_search(&s.seek.search.clone().unwrap_or_default());
        }
        if !own && s.seek.view.is_none() && self.kind() != was {
            self.as_last();
        }
        if own || !s.seek.show.is_empty() {
            self.seek.show = s.seek.show.clone();
        }
        if own || s.seek.view.is_some() {
            let (custom, view) = own_view(&s.seek.view);
            self.custom = s.extra.clone().or(custom);
            self.seek.view = view;
            self.tab = 0;
            self.lanes = None;
            self.turned.clear();
        }
        if let Some(ui) = &s.seek.ui && let Ok(umodo_formats::types::work::Ui::Area(a)) = serde_json::from_value(json!(ui)) {
            self.did.push(Did::Arrange(json!(a)));
        }
    }

    /// What a saved search asks for, and which quick filters are on with it.
    fn read_search(&self, q: &Search) -> (Ask, BTreeSet<String>, bool) {
        let mut find = q.find.clone().unwrap_or_default().trim().to_string();
        let mut a = Ask::default();
        // The type of things has a place of its own.
        if let Some(rest) = find.strip_prefix('@') {
            let (k, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            if self.source.kinds().iter().any(|x| x.name == k) {
                (a.kind, find) = (k.to_string(), rest.trim_start().to_string());
            }
        }
        // Where there is only one type, it is that one.
        if a.kind.is_empty() && !find.contains('@') && let [k] = &self.source.kinds()[..] {
            a.kind = k.name.clone();
        }
        // So has the time, where there is a strip for it.
        let kind = if a.kind.is_empty() { take_kind(&find).1.unwrap_or_default() } else { a.kind.clone() };
        if self.source.period(&kind).as_deref() == Some(WHEN) && let (rest, Some(w)) = take_when(&find) {
            find = rest;
            a.wants.push((WHEN.into(), w));
        }
        if let Some(at) = q.r#in.first() {
            (a.tree, a.at) = match at.split_once(':') {
                Some(("tags", t)) => (Tree::Tags, t.into()),
                Some(("contexts", t)) => (Tree::Contexts, t.into()),
                _ => (Tree::Folders, at.clone()),
            };
        }
        a.levels = q.levels;
        let mut on = BTreeSet::new();
        for f in q.filters.iter().filter(|f| f.on) {
            let text = f.find.clone().unwrap_or_default();
            if f.filter == "tags" && let Some((l, any)) = read_tags(&text) {
                (a.tags, a.any) = (l, any);
            } else if let Some(l) = Want::read(&text).filter(|l| l.len() == 1 && l[0].0 == f.filter) {
                a.wants.extend(l);
            } else if self.shelf.borrow().filters.iter().any(|x| x.filter == f.filter) {
                on.insert(f.filter.clone());
            } else if !text.trim().is_empty() {
                find = format!("{find} {text}").trim().to_string();
            }
        }
        a.find = find;
        (a, on, q.any)
    }

    /// The type of things that is looked for: the one that is chosen, or what the search names, which can be several: "event;meal".
    pub fn kind(&self) -> String {
        if !self.ask.kind.is_empty() || !self.ask.find.contains('@') {
            return self.ask.kind.clone();
        }
        let mut was = self.named.borrow_mut();
        let now = (self.ask.find.clone(), self.source.mark());
        if was.0 != now {
            let kinds = self.source.kinds();
            let named = take_kind(&self.ask.find).1.filter(|n| n.split(';').all(|n| kinds.iter().any(|k| k.name == n)));
            *was = (now, named.unwrap_or_default());
        }
        was.1.clone()
    }

    /// The time that the search says, as it is written there: "this-week".
    pub fn when(&self) -> Option<String> {
        let set = Some(self.ask.want(WHEN)).filter(|w| !w.is_nothing());
        let w = set.or_else(|| take_when(&self.ask.find).1)?;
        Some(w.text(WHEN).trim_start_matches("when:").to_string())
    }

    /// Puts another time into the search. "": none.
    pub fn set_when(&mut self, text: &str) {
        self.ask.find = take_when(&self.ask.find).0;
        let w = Want::read(&format!("{WHEN}:{text}")).filter(|_| !text.is_empty()).and_then(|l| l.into_iter().next());
        self.ask.set_want(WHEN, w.map(|w| w.1).unwrap_or_default());
        self.did.push(Did::Changed);
    }

    /// What is searched now, as it is saved.
    pub fn as_search(&self) -> Search {
        let a = &self.ask;
        let kind = if a.kind.is_empty() { String::new() } else { format!("@{}", a.kind) };
        let find = format!("{kind} {}", a.find.trim()).trim().to_string();
        let filter = |name: &str, text: String| Filter { filter: name.into(), find: Some(text), on: true, ..Default::default() };
        let mut filters = vec![];
        if !a.tags.is_empty() {
            filters.push(filter("tags", Ask { tags: a.tags.clone(), any: a.any, ..Default::default() }.text()));
        }
        filters.extend(a.wants.iter().filter(|w| !w.1.is_nothing()).map(|(k, w)| filter(k, w.text(k))));
        filters.extend(self.shelf.borrow().filters.iter().filter(|f| self.on.contains(&f.filter)).map(|f| Filter { on: true, ..f.clone() }));
        let at = match a.tree { Tree::Folders => a.at.clone(), Tree::Tags => format!("tags:{}", a.at), Tree::Contexts => format!("contexts:{}", a.at) };
        Search { find: Some(find).filter(|f| !f.is_empty()), r#in: if a.at.is_empty() { vec![] } else { vec![at] }, levels: a.levels, filters, any: self.any, ..Default::default() }
    }

    /// All that is set now, as a saved search. The panels aren't among it.
    pub fn as_seek(&self) -> Seek {
        let mut v = self.view();
        if let Some(c) = &self.custom {
            v.options.insert(OWN.into(), json!(c));
        }
        // The infos that are usually shown can be others one day.
        let show = if self.seek.show.is_empty() { self.columns().into_iter().map(|(k, _)| Show::Info(k.name)).collect() } else { self.seek.show.clone() };
        Seek { head: umodo_formats::types::common::Head::new("seek", 1), search: Some(self.as_search()), show, view: Some(v), ..Default::default() }
    }

    /// Whether what a saved search has saved is just what is shown now.
    pub fn is(&self, s: &Saved) -> bool {
        let own = s.path.is_none();
        let q = s.seek.search.as_ref();
        let [search, infos, view, _] = s.parts();
        if !own && !(search || infos || view) {
            return false;
        }
        let (custom, as_saved) = own_view(&s.seek.view);
        let custom = s.extra.clone().or(custom);
        (!own && !search || self.same_search(&(self.ask.clone(), self.on.clone(), self.any), &self.read_search(&q.cloned().unwrap_or_default())))
            && (!own && !infos || self.seek.show == s.seek.show)
            && (!own && !view || self.custom == custom && self.seek.view == as_saved)
    }

    /// Whether two searches are the same, or the same but for the time. Another day, week, month or year is still the same search
    /// while somebody goes from one to the next.
    fn same_search(&self, a: &(Ask, BTreeSet<String>, bool), b: &(Ask, BTreeSet<String>, bool)) -> bool {
        if a == b {
            return true;
        }
        let (x, y) = (a.0.want(WHEN), b.0.want(WHEN));
        if x == y {
            return false;
        }
        let of = |w: &Want| {
            let text = if w.is_nothing() { self.source.usual(&self.kind())? } else { w.text(WHEN).trim_start_matches("when:").to_string() };
            Period::of(&text, &Now::here()).map(|p| p.scale)
        };
        let bare = |s: &(Ask, BTreeSet<String>, bool)| {
            let mut s = s.clone();
            s.0.set_want(WHEN, Want::default());
            s
        };
        bare(a) == bare(b) && of(&x).is_some_and(|s| Some(s) == of(&y))
    }

    /// The saved search that is shown now.
    pub fn shown(&self) -> Option<String> {
        self.shown_saved().map(|s| s.name)
    }
    /// What is shown, in a word or two: a saved search, a place, words that are looked for, or a type of things.
    pub fn title(&self) -> String {
        let find = self.ask.find.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(s) = self.shown() {
            s
        } else if !self.ask.at.is_empty() {
            self.ask.at.rsplit('/').next().unwrap_or("").to_string()
        } else if !find.is_empty() && find != format!("@{}", self.kind()) {
            find
        } else {
            let kind = self.kind();
            self.source.kinds().into_iter().find(|k| k.name == kind && !k.name.is_empty()).map_or("Everywhere".into(), |k| k.title)
        }
    }
    fn shown_saved(&self) -> Option<Saved> {
        let s = self.shelf.borrow();
        s.seeks.iter().find(|s| (s.path.is_none() || s.parts()[0]) && self.is(s)).cloned()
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
        let more = self.shelf.borrow().text(&self.on, self.any);
        if !more.is_empty() {
            a.find = if a.find.trim().is_empty() { more } else { format!("{} {more}", a.find) };
        }
        let v = self.seek.view.clone().unwrap_or_default();
        a.sort = v.sort;
        a.group = v.group;
        match v.r#as {
            Some(ViewKind::Board) if a.group.is_empty() => a.group = vec!["kind".into()],
            // Its folders are its groups.
            Some(ViewKind::Tree) if self.source.packs().is_empty() => a.group.clear(),
            _ => {}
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
        if self.alone {
            // Nothing is searched. What isn't known here stays as it was said.
            self.active = self.active.take().map(|i| self.source.get(&i.id).unwrap_or(i));
            self.asked = Some((a, mark, day));
            return;
        }
        let other = self.asked.as_ref().is_none_or(|x| x.0 != a);
        self.found = Some(self.source.find(&a, now));
        if other {
            self.found_at = std::time::Instant::now();
        }
        self.finds += 1;
        self.ranges.clear();
        self.rows.clear();
        self.facets.clear();
        if other {
            self.reveal = false;
            self.grown.anew();
            self.note();
        }
        // How many things a saved search finds is shown beside it, unless the time is another one.
        let same = |s: &Saved| self.ask.want(WHEN) == self.read_search(&s.seek.search.clone().unwrap_or_default()).0.want(WHEN);
        if self.found.as_ref().is_some_and(|f| !f.waits()) && let Some(s) = self.shown_saved().filter(same) {
            let n = self.total() as u64;
            self.shelf.borrow_mut().found(&s.id(), n);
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

    /// Closes a branch of a tree that a source makes itself, or opens it again. `key`: as [`crate::mini::key_of`] says it.
    pub fn turn(&mut self, key: &str) {
        self.turn_fold(key.into());
        self.did.push(Did::Changed);
    }

    /// All that somebody would want back, as it is now.
    pub(crate) fn step_now(&self) -> Step {
        Step { at: umodo_formats::time::Now::here().at, ask: self.ask.clone(), seek: self.seek.clone(), on: self.on.clone(), any: self.any, custom: self.custom.clone() }
    }

    /// Writes down what is looked at, to come back to it, unless it is what was written down last.
    pub(crate) fn note(&mut self) {
        let s = self.step_now();
        let same = |a: &Step, b: &Step| (&a.ask, &a.seek, &a.on, a.any, &a.custom) == (&b.ask, &b.seek, &b.on, b.any, &b.custom);
        if let Some(n) = self.history.get(self.here) && same(n, &s) {
            return;
        }
        // Typing goes on in the same step.
        let bare = |s: &Step| Step { at: 0, ask: Ask { find: String::new(), ..s.ask.clone() }, ..s.clone() };
        let goes_on = self.here > 0 && self.history.get(self.here).is_some_and(|l| same(&bare(l), &bare(&s)) && s.ask.find.starts_with(&l.ask.find));
        if !goes_on {
            self.keep_step();
        }
        self.history.truncate(self.here + 1);
        self.noted = Some(std::time::Instant::now());
        match self.history.last_mut() {
            Some(l) if goes_on => *l = s,
            _ => {
                self.history.push(s);
                if self.history.len() > 300 {
                    self.history.remove(0);
                }
            }
        }
        self.here = self.history.len() - 1;
    }

    /// Writes the last step down for the time after a restart.
    pub(crate) fn keep_step(&mut self) {
        let Some(s) = self.noted.take().and(self.history.get(self.here)).cloned() else { return };
        // What everything begins with says nothing.
        if s.ask == Ask::default() && s.on.is_empty() {
            return;
        }
        let now = self.step_now();
        self.set_step(s.clone());
        let mut seek = self.as_seek();
        seek.item = Some(s.ask.kind).filter(|k| !k.is_empty());
        self.set_step(now);
        let at = self.shelf.borrow_mut().past.keep(s.at, &seek);
        self.history[self.here].at = at;
    }

    fn set_step(&mut self, s: Step) {
        (self.ask, self.seek, self.on, self.any, self.custom) = (s.ask, s.seek, s.on, s.any, s.custom);
    }

    /// Back to a search of another time, whose file is there.
    pub(crate) fn go_past(&mut self, at: i64) {
        let s = self.shelf.borrow_mut().past.get(at);
        if let Some(s) = s {
            self.take(&s);
            self.did.push(Did::Changed);
        }
    }

    /// What a saved search asks for.
    pub(crate) fn ask_of(&self, s: &Saved) -> Ask {
        self.read_search(&s.seek.search.clone().unwrap_or_default()).0
    }

    /// The saved search before or after the one that is shown, in the order of the bar.
    fn step_seek(&mut self, cx: &mut Cx, by: i32) {
        let mut l: Vec<Saved> = self.shelf.borrow().seeks.iter().filter(|s| !crate::mini::is_hop(s)).cloned().collect();
        l.sort_by_key(|s| (s.path.is_some(), !s.folder.is_empty()));
        if l.is_empty() {
            return;
        }
        let at = self.shown_saved().and_then(|s| l.iter().position(|x| x.id() == s.id()));
        let n = match at { Some(n) => (n as i32 + by).rem_euclid(l.len() as i32) as usize, None if by > 0 => 0, None => l.len() - 1 };
        self.take_told(cx, &l[n]);
    }

    pub fn can_go(&self, by: i32) -> bool {
        let to = self.here as i32 + by;
        to >= 0 && (to as usize) < self.history.len()
    }

    pub fn go(&mut self, by: i32) {
        // What was only set differently since then is a step too.
        self.note();
        if self.can_go(by) {
            self.go_to((self.here as i32 + by) as usize);
        }
    }

    pub(crate) fn go_to(&mut self, n: usize) {
        self.here = n;
        self.set_step(self.history[n].clone());
        self.did.push(Did::Changed);
    }

    /// The values of an info for the filters: all that there are, with how many things have each if everything else that is
    /// set stays as it is.
    pub(crate) fn facet(&mut self, info: &str) -> Rc<Vec<(Json, usize)>> {
        if let Some(l) = self.facets.get(info) {
            return l.clone();
        }
        let mut a = self.full_ask();
        a.set_want(info, Want::default());
        let l = Rc::new(self.source.values(&a, info));
        self.facets.insert(info.into(), l.clone());
        l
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
        let all = self.source.infos(&self.kind());
        if self.seek.show.is_empty() {
            // In a folder, everything has the same one.
            let here = self.one_level && self.ask.tree == Tree::Folders && !self.ask.at.is_empty() && self.is_here_only();
            return all.into_iter().filter(|k| k.seen && !(here && k.name == "folder")).map(|k| { let w = k.wide; (k, w) }).collect();
        }
        self.seek
            .show
            .iter()
            .filter_map(|s| {
                let (name, title, wide, more) = match s {
                    Show::Info(n) => (n.clone(), None, None, None),
                    Show::More(m) => (m.info.clone(), m.title.clone(), m.width, Some(m)),
                };
                if name == "title" {
                    return None;
                }
                let mut k = all.iter().find(|k| k.name == name).cloned().unwrap_or_else(|| self.info_named(&name));
                if let Some(t) = title {
                    k.title = t;
                }
                if let Some(m) = more {
                    (k.place, k.look, k.longest) = (m.place.clone().filter(|p| *p != Place::Column), m.look.clone().filter(|l| *l != InfoLook::Text || crate::table::usual_look(&k).is_some()), m.longest);
                }
                let w = wide.map_or(k.wide, |w| w as f32);
                Some((k, w))
            })
            .collect()
    }

    /// How an info is shown that isn't among those of the type: one of a linked thing, or one that is worked out.
    pub fn info_named(&self, name: &str) -> InfoKind {
        if let Some(f) = name.strip_prefix('=') {
            return InfoKind::text(name, f.trim(), "zap").about("Worked out by a formula");
        }
        match umodo_formats::infos::InfoPath::read(name).filter(|p| !p.is_own()) {
            Some(p) => {
                // It is shown as it is where it comes from.
                let l = &p.steps;
                let k = self.source.infos(&l[l.len() - 2].name).into_iter().find(|k| k.name == l[l.len() - 1].name);
                InfoKind { name: name.into(), title: p.branch(), edit: false, ..k.unwrap_or_else(|| InfoKind::text(name, "", "waypoints")) }
            }
            None => InfoKind::text(name, &pretty(name), ""),
        }
    }

    /// The view that this type of things has at first.
    pub(crate) fn default_view(&mut self) {
        let l = Last { show: self.seek.show.clone(), ..self.usual_look() };
        self.look_as(l);
    }

    /// Writes down which infos are shown, as they are now, to change something about them.
    pub(crate) fn pin_columns(&mut self) {
        if self.seek.show.is_empty() {
            self.seek.show = self.columns().into_iter().map(|(k, _)| Show::Info(k.name)).collect();
        }
    }

    /// Changes how one of the infos is shown. The name of the things can be one too.
    pub(crate) fn set_shown(&mut self, name: &str, f: impl FnOnce(&mut ShowMore)) {
        self.pin_columns();
        if name == "title" && !self.seek.show.iter().any(|s| s.path() == name) {
            self.seek.show.insert(0, Show::Info("title".into()));
        }
        if let Some(s) = self.seek.show.iter_mut().find(|s| s.path() == name) {
            let mut m = match s.clone() { Show::Info(n) => ShowMore { info: n, ..Default::default() }, Show::More(m) => *m };
            f(&mut m);
            // What is as usual is only a name.
            *s = if m == (ShowMore { info: m.info.clone(), ..Default::default() }) { Show::Info(m.info) } else { Show::More(Box::new(m)) };
        }
        self.did.push(Did::Changed);
    }

    pub(crate) fn set_width(&mut self, name: &str, w: f32) {
        self.set_shown(name, |m| m.width = Some(w as f64));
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

    /// The area that it is in, before anything of it is drawn.
    pub fn area(&mut self, a: umodo_host::Area) {
        self.area = a;
    }

    /// What is chosen here, if that is something else than the last time.
    pub(crate) fn news(&mut self) -> Option<Vec<Chosen>> {
        let (on, l) = (self.active.as_ref().map_or("", |i| i.id.as_str()), &self.selected);
        let now = (on, l.len(), l.first().map_or("", |s| s), l.last().map_or("", |s| s));
        if now == (self.said.0.as_str(), self.said.1, self.said.2.as_str(), self.said.3.as_str()) {
            return None;
        }
        self.said = (now.0.into(), now.1, now.2.into(), now.3.into());
        Some(self.picked())
    }

    /// What is chosen here, as the preview shows it: the active thing first, and not more than a hundred.
    pub fn picked(&self) -> Vec<Chosen> {
        let many = self.selected.len() > 1;
        let first = self.active.iter().filter(|i| !many || self.selected.contains(&i.id)).cloned();
        let rest = self.selected.iter().filter(|id| many && self.active.as_ref().is_none_or(|a| a.id != **id)).take(99).filter_map(|id| self.source.get(id));
        first.chain(rest).map(|i| Chosen { kind: i.kind, id: i.id, title: i.title }).collect()
    }

    /// Shows what is chosen somewhere else, in a list of whatever app. Things that aren't known here have a title and an icon.
    pub fn choose(&mut self, l: &[Chosen]) {
        let kinds = self.source.kinds();
        self.active = l.first().map(|c| self.source.get(&c.id).unwrap_or_else(|| {
            Item::new(&c.kind, &c.id, &c.title, kinds.iter().find(|k| k.name == c.kind).map_or("box", |k| &k.icon))
        }));
        self.selected = l.iter().map(|c| c.id.clone()).collect();
    }

    /// `at`: its row. Things in the trees at the side have none.
    pub(crate) fn click(&mut self, at: usize, item: &Item, ctrl: bool, shift: bool) {
        let aside = at == usize::MAX;
        if shift && !aside {
            let (a, b) = (self.anchor.min(at), self.anchor.max(at));
            let ids: Vec<String> = match &self.order {
                Some(l) => l.iter().take(b + 1).skip(a).filter_map(|r| r.item()).map(|i| i.id.clone()).collect(),
                None => self.found.as_ref().map_or(vec![], |f| f.rows(a..b + 1)).into_iter().map(|i| i.id).collect(),
            };
            if !ctrl {
                self.selected.clear();
            }
            self.selected.extend(ids);
        } else {
            if !(ctrl || shift) {
                self.selected = [item.id.clone()].into();
            } else if !self.selected.remove(&item.id) {
                self.selected.insert(item.id.clone());
            }
            if !aside {
                self.anchor = at;
            }
        }
        self.cursor = if aside { self.found.as_ref().and_then(|f| f.place(&item.id)) } else { Some(at) };
        self.active = Some(item.clone());
        self.did.push(Did::Picked);
    }

    fn step(&mut self, dx: i32, dy: i32, extend: bool) {
        // In a tree, from one thing to the next, past the folders that they are in.
        if let Some(l) = self.order.clone() {
            let by = dx + dy;
            let mut at = self.cursor.map_or(if by < 0 { l.len() as i32 } else { -1 }, |c| c as i32);
            loop {
                at += by.signum();
                let Some(r) = usize::try_from(at).ok().and_then(|n| l.get(n)) else { return };
                if let Some(i) = r.item() {
                    let i = i.clone();
                    self.click(at as usize, &i, false, extend);
                    self.reveal = true;
                    return;
                }
            }
        }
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

    /// From one result to the next or the one before, however they lie.
    fn along(&mut self, by: i32) {
        if self.order.is_some() {
            return self.step(0, by, false);
        }
        let to = match self.cursor {
            None => 0,
            Some(c) => (c as i64 + by as i64).clamp(0, self.total().saturating_sub(1) as i64) as usize,
        };
        if let Some(i) = self.row(to) {
            self.click(to, &i, false, false);
            self.reveal = true;
        }
    }

    pub fn clear_filters(&mut self) {
        self.ask.tags.clear();
        self.ask.wants.clear();
        self.on.clear();
        self.did.push(Did::Changed);
    }

    /// How many filters are on besides the search bar.
    pub fn active_filters(&self) -> usize {
        self.ask.tags.len() + self.ask.wants.len() + self.on.len()
    }

    /// The filters that are on, as a text for the search bar.
    pub(crate) fn filters_text(&self) -> String {
        let a = Ask { tags: self.ask.tags.clone(), any: self.ask.any, wants: self.ask.wants.clone(), ..Default::default() }.text();
        let b = self.shelf.borrow().text(&self.on, self.any);
        format!("{a} {b}").trim().to_string()
    }

    pub fn rename(&mut self) {
        if let Some(i) = self.targets().into_iter().next() {
            self.edit = Some(Edit { id: i.id, info: "title".into(), text: i.title, fresh: true, also: vec![] });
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
            "item-next" => self.along(1),
            "item-before" => self.along(-1),
            "more-up" => self.step(0, -1, true),
            "more-down" => self.step(0, 1, true),
            "item-open" | "item-open-tab" => {
                let how = if r.command == "item-open" { How::Best } else { How::Tab };
                for i in self.targets().into_iter().take(12) {
                    self.did.push(Did::Open(i, how));
                }
            }
            "item-preview" => self.preview = !self.preview,
            "preview-keep" => self.keep_seen(cx),
            "play" | "play-back" | "play-on" | "play-again" => self.play_key(&r.command),
            "views" => self.pop = if self.pop == Some("views") { None } else { Some("views") },
            "seek-previous" => self.step_seek(cx, -1),
            "seek-next" => self.step_seek(cx, 1),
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
                    self.edit = Some(Edit { text: i.list("tags").join(", "), id: i.id, info: "tags".into(), fresh: true, also: vec![] });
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
            "seek-undo" => { self.shelf.borrow_mut().undo(); }
            "rerun" => self.again(),
            "infos" => if let Some(a) = r.area { cx.fly(a, "infos", crate::infos::SIZE) },
            "quick-filters" => self.pop = if self.pop == Some("filters") { None } else { Some("filters") },
            "clear-filters" => self.clear_filters(),
            "save-seek" => self.save_seek(None),
            "seek-take" => {
                let s = self.shelf.borrow().get(r.args.get("seek").as_str().unwrap_or(""));
                if let Some(s) = s {
                    self.take_told(cx, &s);
                }
            }
            "ask-ai" => match self.prompt.take() {
                Some(p) => p.leave(cx),
                None => self.prompt = Some(crate::ask::Prompt::new(crate::ask::About::Search)),
            },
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
                }
                self.turn_folds(open);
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
                } else if self.actions.iter().any(|a| a.name == c) || self.targets().first().is_some_and(|i| self.source.acts(&i.kind).0.iter().any(|a| a.name == c)) {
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
        let view = match &self.custom { Some(c) => c.clone(), None => json!(self.kind_of_view()).as_str().unwrap_or("table").to_string() };
        cx.context(&format!("explorer:view/{view}"));
        cx.context(&format!("explorer:item-type/{}", Some(self.kind()).filter(|k| !k.is_empty()).as_deref().unwrap_or("any")));
        for (on, name) in [(self.in_search, "in-search"), (self.on_branch || self.active.as_ref().is_some_and(|i| i.folder), "on-branch"), (self.read_only, "read-only")] {
            if on {
                cx.context(&format!("explorer:{name}"));
            }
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
        let filters = self.as_search().filters;
        let mut out = json!({ "seek": self.seek, "find": a.find, "kind": a.kind, "tree": a.tree as usize, "at": a.at, "levels": a.levels, "custom": self.custom, "active": active, "filters": filters, "any": self.any, "tall": self.tall, "added": self.added, "minis": self.save_minis(), "mini": self.mini.as_ref().map(crate::mini::write) });
        // Only what isn't as usual.
        out.as_object_mut().unwrap().retain(|k, v| k == "seek" || k == "levels" && !v.is_null() || !(v.is_null() || [json!(""), json!(0), json!([]), json!({}), json!(false)].contains(v)));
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
            let q = Search { filters: serde_json::from_value(j["filters"].clone()).unwrap_or_default(), ..Default::default() };
            let (a, on, _) = self.read_search(&q);
            (self.ask.tags, self.ask.any, self.ask.wants, self.on, self.any) = (a.tags, a.any, a.wants, on, j["any"] == json!(true));
            if !a.find.is_empty() {
                self.ask.find = format!("{} {}", self.ask.find, a.find).trim().into();
            }
            self.tall = j["tall"].as_f64().map(|h| h as f32);
            self.added = serde_json::from_value(j["added"].clone()).unwrap_or_default();
        }
        self.load_minis(&j["minis"]);
        if let Some(m) = &mut self.mini {
            crate::mini::read(m, &j["mini"]);
        }
        if let Some(a) = j["active"].as_str() {
            self.pick(&a.strip_prefix("./").map_or(a.to_string(), |r| format!("{}/{r}", self.ask.at)));
        }
        if let Some(f) = j["search"].as_str() {
            self.ask.find = f.into();
        }
    }
}

/// The option of a saved view that names the app's own view.
const OWN: &str = "own-view";

/// The app's own view that a saved one stands for, and the rest of it.
fn own_view(v: &Option<View>) -> (Option<String>, Option<View>) {
    let mut v = v.clone();
    let own = v.as_mut().and_then(|v| v.options.remove(OWN)).and_then(|j| j.as_str().map(String::from));
    (own, v)
}

/// Tags as `Ask::text` writes them: "#a #b !#c", or "<#a | #b>" if one of them is enough.
fn read_tags(s: &str) -> Option<(Vec<(String, bool)>, bool)> {
    use umodo_formats::query::{Query, parse};
    let mut l = vec![];
    let mut any = false;
    // Files of the first versions have other signs around them.
    let s = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')).unwrap_or(s);
    let q = match parse(s).query { Query::All(l) => l, q => vec![q] };
    for q in q {
        match q {
            Query::Tag(t) => l.extend(t.into_iter().map(|t| (t, true))),
            Query::Not(q) => match *q { Query::Tag(t) => l.extend(t.into_iter().map(|t| (t, false))), _ => return None },
            Query::One(q) => {
                any = true;
                for q in q {
                    match q { Query::Tag(t) => l.extend(t.into_iter().map(|t| (t, true))), _ => return None }
                }
            }
            _ => return None,
        }
    }
    Some((l, any))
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
    l.extend(one("preview-keep", "Keep it in the preview, or let it go", "lock", &["P"], "explorer:here", "Items"));
    l.extend(one("play", "Play or pause", "play", &["Space"], "explorer:here", "Preview").into_iter().map(|c| c.when("explorer:plays")));
    for (name, title, icon, key) in [("play-back", "A step back", "step-back", "Left"), ("play-on", "A step forward", "step-forward", "Right"), ("play-again", "Over and over", "repeat", "Ctrl+L")] {
        l.extend(one(name, title, icon, &[key], "explorer:over-preview", "Preview").into_iter().map(|c| c.when("explorer:plays")));
    }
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
    l.extend(one("ask-ai", "Ask AI", "bot", &["Ctrl+I"], "explorer:here", "Search"));
    l.extend(one("seek-previous", "Previous saved search", "book-up", &["RMouse+Q"], "explorer:here", "Search"));
    l.extend(one("seek-next", "Next saved search", "book-down", &["RMouse+E"], "explorer:here", "Search"));
    l.extend(one("views", "Views", "layout-grid", &["V"], "explorer:here", "View").into_iter().map(|c| c.about("With the wheel while the key is held, one goes through them")));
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
        Context::new("explorer:item-type", "Type of the results", "explorer:item-type/image: the results are of this type. explorer:item-type/any: of any type"),
        Context::new("explorer:view", "View of the results", "explorer:view/table: the results are shown in this view"),
        Context::new("explorer:in-search", "Caret in the search", "The caret is in the search bar or in the address bar"),
        Context::new("explorer:on-header", "Over the header", "The mouse is over the header of a table or of a tree with columns"),
        Context::new("explorer:on-branch", "The active item is a branch", "It has others under it"),
        Context::new("explorer:over-preview", "Over the preview", "The mouse is over what the selected thing looks like"),
        Context::new("explorer:plays", "A sound or a film", "The preview shows something that can be played. core:playing: it plays"),
        Context::new("explorer:read-only", "Only to look at", "The results can't be changed here"),
    ]
}
