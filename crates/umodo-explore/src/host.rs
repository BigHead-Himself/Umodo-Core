//! For an app whose areas show results: it keeps an [`Explorer`] for each area that is open.

use crate::explorer::{Did, Explorer};
use umodo_sdk::explore::{Fold, InfoKind, Item, Kind};
use crate::pictures::Pictures;
use crate::shelf::{Saved, Shelf};
use crate::source::{Ask, Found, Listed, Relation, Source, Tree};
use egui::Ui;
use serde_json::Value as Json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use umodo_formats::time::Now;
use umodo_host::{Area, Cx, Part, Run, View};

/// A list that several areas show at once.
pub type Shared = Rc<RefCell<Listed>>;

impl Source for Shared {
    fn kinds(&self) -> Vec<Kind> {
        self.borrow().kinds()
    }
    fn infos(&self, kind: &str) -> Vec<InfoKind> {
        self.borrow().infos(kind)
    }
    fn mark(&self) -> u64 {
        self.borrow().mark()
    }
    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        self.borrow_mut().find(ask, now)
    }
    fn trees(&self) -> Vec<Tree> {
        self.borrow().trees()
    }
    fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold> {
        self.borrow_mut().below(tree, path)
    }
    fn values(&mut self, ask: &Ask, info: &str) -> Vec<(Json, usize)> {
        self.borrow_mut().values(ask, info)
    }
    fn twin(&self) -> Option<Box<dyn Source>> {
        Some(Box::new(self.clone()))
    }
    fn get(&self, id: &str) -> Option<Item> {
        self.borrow().get(id)
    }
    fn linked(&self, id: &str) -> Vec<(Relation, Item)> {
        self.borrow().linked(id)
    }
    fn links(&self, l: &[Item]) -> Vec<crate::source::Link> {
        self.borrow().links(l)
    }
    fn takes_infos(&self, kind: &str) -> bool {
        self.borrow().takes_infos(kind)
    }
    fn usual(&self, kind: &str) -> Option<String> {
        self.borrow().usual(kind)
    }
    fn acts(&self, kind: &str) -> (Vec<crate::Action>, Vec<String>) {
        self.borrow().acts(kind)
    }
    fn ties(&self, kind: &str) -> Vec<(Relation, String)> {
        self.borrow().ties(kind)
    }
}

type Make = Box<dyn Fn(&str, Rc<RefCell<Shelf>>, Rc<RefCell<Pictures>>) -> Explorer>;

/// The areas with results of an app.
pub struct Explores {
    make: Make,
    pub shelf: Rc<RefCell<Shelf>>,
    pub pictures: Rc<RefCell<Pictures>>,
    pub areas: BTreeMap<Area, Explorer>,
    /// The kinds of areas that show results.
    kinds: Vec<String>,
    /// The one that was used last.
    pub last: Option<Area>,
    /// The saved searches whose hotkeys the shell knows.
    keys: Option<u64>,
}

impl Explores {
    /// `kinds`: the names of the areas that show results. `seeks`: the searches that the app comes with.
    pub fn new(kinds: &[&str], make: impl Fn(&str, Rc<RefCell<Shelf>>, Rc<RefCell<Pictures>>) -> Explorer + 'static) -> Explores {
        Explores { make: Box::new(make), shelf: Default::default(), pictures: Default::default(), areas: BTreeMap::new(), kinds: kinds.iter().map(|k| k.to_string()).collect(), last: None, keys: None }
    }

    /// The searches that the app comes with, and those in the folder of the app's saved searches.
    pub fn shelve(&mut self, folder: Option<&std::path::Path>, seeks: Vec<Saved>) {
        *self.shelf.borrow_mut() = Shelf::load(folder, seeks, vec![]);
    }

    pub fn open(&mut self, area: Area, kind: &str, state: &Json) {
        if self.kinds.iter().any(|k| k == kind) {
            let mut e = (self.make)(kind, self.shelf.clone(), self.pictures.clone());
            e.load(state);
            e.did();
            self.areas.insert(area, e);
        }
    }

    pub fn close(&mut self, area: Area) {
        if let Some(mut e) = self.areas.remove(&area) {
            e.keep_step();
            self.shelf.borrow_mut().keep_looks();
        }
        if self.last == Some(area) {
            self.last = None;
        }
    }

    pub fn save(&self, area: Area) -> Json {
        self.areas.get(&area).map_or(Json::Null, |e| e.save())
    }

    pub fn get(&mut self, area: Area) -> Option<&mut Explorer> {
        self.areas.get_mut(&area)
    }

    /// For an area that only shows what is chosen elsewhere. `kind`: of which kind of areas it looks at things.
    pub fn alone(&mut self, area: Area, kind: &str) -> &mut Explorer {
        self.areas.entry(area).or_insert_with(|| {
            let mut e = (self.make)(kind, self.shelf.clone(), self.pictures.clone());
            e.alone = true;
            e.area = area;
            e
        })
    }

    /// The area with results that was used last, or the first one.
    pub fn first(&self) -> Option<Area> {
        self.last.or_else(|| self.areas.iter().find(|(_, e)| !e.alone).map(|(a, _)| *a))
    }

    /// Draws the results or one of the usual sections. False: this part is the app's own.
    pub fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) -> bool {
        let mark = self.shelf.borrow().mark;
        if self.keys != Some(mark) {
            self.keys = Some(mark);
            cx.hotkeys("explorer:here", Explorer::seek_hotkeys(&self.shelf.borrow()));
        }
        if !self.shelf.borrow().past.is_open() {
            let mb = cx.call("setting", serde_json::json!({ "app": "umodo", "name": "searches-kept" })).ok().and_then(|v| v.as_f64()).unwrap_or(10.0);
            // An app without a folder of its own keeps them only as long as it runs.
            let own = Some(cx.own()).filter(|p| p.is_absolute()).map(|p| p.join("searches"));
            self.shelf.borrow_mut().past = crate::past::Past::open(own.as_deref(), (mb.max(0.0) * 1e6) as u64);
        }
        let Some(e) = self.areas.get_mut(&v.area) else { return false };
        e.area = v.area;
        if v.focus {
            self.last = Some(v.area);
        }
        if v.is_main() {
            e.main(ui, cx);
            // A view of the app's own.
            return e.custom.is_none();
        }
        match v.part {
            Part::Head(s) => e.section_head(ui, s),
            _ => match v.section() {
                "" => false,
                s => e.section(ui, cx, s, v),
            },
        }
    }

    pub fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let area = r.area.filter(|a| self.areas.contains_key(a)).or(self.first());
        area.and_then(|a| self.areas.get_mut(&a)).is_some_and(|e| e.run(cx, r))
    }

    /// What somebody did in all areas since the last time.
    pub fn did(&mut self, cx: &mut Cx) -> Vec<(Area, Did)> {
        let mut out = vec![];
        for (a, e) in &mut self.areas {
            // Others can follow what is chosen here.
            if !e.alone && let Some(l) = e.news() {
                cx.chosen(*a, l);
            }
            for d in e.did() {
                match d {
                    Did::Changed => cx.changed(*a),
                    Did::Arrange(ui) => cx.arrange(*a, ui),
                    // Texts for the clipboard are the same for all apps.
                    Did::Act(n, l) if n == "copy-text" => cx.copy(l.first().map_or("", |i| &i.title)),
                    d => out.push((*a, d)),
                }
            }
        }
        out
    }

    /// The thing that is selected in an area, or in the one used last.
    pub fn active(&self, area: Option<Area>) -> Option<&Item> {
        area.and_then(|a| self.areas.get(&a)).or_else(|| self.areas.get(&self.first()?)).and_then(|e| e.active.as_ref())
    }
}
