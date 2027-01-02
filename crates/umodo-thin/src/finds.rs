//! The areas with results of a thin app. What they show comes from the index, or from a list that only the app knows. The app says what
//! can be done with it, and it is found and shown here.

use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use crate::Index;
use std::sync::Arc;
use umodo_explore::{Explorer, Explores, Listed, Shared, Source};
use umodo_sdk::explore::{Did, Do, Setup, Sight};
use umodo_sdk::run::{Back, To};
use umodo_sdk::{Area, Cx, Manifest};

pub(crate) struct Finds {
    pub ex: Explores,
    index: Arc<dyn Index>,
    lists: HashMap<u64, Shared>,
    /// The areas that show things of the index, and of which types.
    kinds: HashMap<Area, Vec<String>>,
    /// How much the app has let happen in each area.
    heard: HashMap<Area, u64>,
    /// What the app knows of each area.
    sights: HashMap<Area, Sight>,
    /// What areas were saved with, until the app has said how they are.
    pub states: HashMap<Area, Value>,
}

/// What comes with areas that show results: their sections, commands and contexts. What the app calls the same is its own, and a
/// hotkey that one of its commands has there does nothing else.
pub fn whole(mut m: Manifest) -> Manifest {
    let all: Vec<(String, Vec<String>)> = m.areas.iter().filter(|a| a.finds).map(|a| (a.name.clone(), a.lacks.clone())).collect();
    if all.is_empty() {
        return m;
    }
    let own = std::mem::take(&mut m.sections);
    m.sections = umodo_explore::sections().into_iter().filter(|s| !own.iter().any(|o| o.name == s.name)).collect();
    m.sections.extend(own);
    let own = std::mem::take(&mut m.commands);
    for (area, lacks) in &all {
        let has_no = |c: &str| lacks.iter().any(|l| l == c || l.ends_with('-') && c.starts_with(l.as_str()));
        let here = || own.iter().filter(|o| o.area.is_empty() || o.area == *area);
        m.commands.extend(umodo_explore::commands(&[area]).into_iter().filter(|c| !has_no(&c.name) && !here().any(|o| o.name == c.name)).map(|mut c| {
            c.keys.retain(|k| !here().any(|o| o.keys.contains(k)));
            c
        }));
    }
    m.commands.extend(own);
    let own = std::mem::take(&mut m.contexts);
    m.contexts = umodo_explore::contexts().into_iter().filter(|c| !own.iter().any(|o| o.name == c.name)).collect();
    m.contexts.extend(own);
    m
}

fn set(e: &mut Explorer, s: Setup) {
    e.nothing = s.nothing;
    e.actions = s.actions;
    e.extra = s.own.into_iter().map(|o| (o.name, o.title, o.icon)).collect();
    e.end = s.end.into_iter().map(|b| (b.name, b.icon, b.text, b.about, b.lit)).collect();
    (e.new, e.missed, e.lacks) = (s.new, s.missed, s.lacks);
    (e.folders, e.one_level, e.locked, e.read_only, e.own_period) = (s.folders, s.one_level, s.locked, s.read_only, s.own_period);
}

impl Finds {
    pub fn new(index: Arc<dyn Index>) -> Finds {
        let ex = Explores::new(&[], |_, shelf, pictures| Explorer::new(Box::new(Listed::default()), shelf, pictures));
        Finds { ex, index, lists: Default::default(), kinds: Default::default(), heard: Default::default(), sights: Default::default(), states: Default::default() }
    }

    fn list(&mut self, n: u64) -> &Shared {
        self.lists.entry(n).or_insert_with(|| Rc::new(RefCell::new(Listed::default())))
    }

    pub fn take(&mut self, cx: &mut Cx, app: &str, m: Back) {
        match m {
            Back::Seeks { all } => {
                let folder = cx.call("folder", serde_json::json!({ "of": "stuff" })).ok().and_then(|v| v.as_str().map(|s| PathBuf::from(s).join("assets/seeks").join(app)));
                self.ex.shelve(folder.as_deref(), all);
            }
            Back::List { list, about: None } => drop(self.lists.remove(&list)),
            Back::List { list, about: Some(a) } => {
                let mut l = self.list(list).borrow_mut();
                (l.kinds, l.infos, l.trees, l.folders, l.names) = (a.kinds, a.infos, a.trees, a.folders, a.names);
                l.again();
            }
            Back::Things { list, at, cut, mut put } => {
                for p in put.iter_mut().filter_map(|i| i.picture.as_mut()).filter(|p| !p.is_empty()) {
                    *p = umodo_explore::pic::whole(cx, p).to_string_lossy().into_owned();
                }
                self.list(list).borrow_mut().change(at, cut, put)
            }
            Back::Explorer { area, setup } => {
                if !self.ex.areas.contains_key(&area) {
                    let from: Box<dyn Source> = if setup.kinds.is_empty() { Box::new(self.list(setup.list).clone()) } else { self.index.source(&setup.kinds, cx.waker.clone()) };
                    let mut e = Explorer::new(from, self.ex.shelf.clone(), self.ex.pictures.clone());
                    e.area(area);
                    if !setup.kinds.is_empty() {
                        self.kinds.insert(area, setup.kinds.clone());
                    }
                    set(&mut e, *setup);
                    let state = self.states.remove(&area).unwrap_or_default();
                    e.load(&state);
                    // One of the saved searches, by its name.
                    if let Some(s) = state["seek"].as_str().and_then(|n| self.ex.shelf.borrow().seeks.iter().find(|s| s.name == n).cloned()) {
                        e.take(&s);
                    }
                    e.did();
                    self.ex.areas.insert(area, e);
                } else if let Some(e) = self.ex.areas.get_mut(&area) {
                    set(e, *setup);
                }
            }
            Back::Do { area, what } => {
                let Some(e) = self.ex.areas.get_mut(&area) else { return };
                *self.heard.entry(area).or_default() += 1;
                match what {
                    Do::Pick(id) => e.pick(&id),
                    Do::Show(name) => {
                        let seek = self.ex.shelf.borrow().seeks.iter().find(|s| s.name == name).cloned();
                        if let Some(s) = seek {
                            e.take(&s);
                        }
                    }
                    Do::When(text) => e.set_when(&text),
                    Do::Unknown => (),
                }
            }
            _ => (),
        }
    }

    pub fn close(&mut self, area: Area) {
        self.ex.close(area);
        self.kinds.remove(&area);
        self.heard.remove(&area);
        self.sights.remove(&area);
        self.states.remove(&area);
    }

    /// What an area is saved with: how the results are, and what the app adds to that.
    pub fn save(&self, area: Area, own: Option<&Value>) -> Value {
        let Some(e) = self.ex.areas.get(&area) else { return own.cloned().unwrap_or_default() };
        let mut all = e.save();
        if let (Some(all), Some(Value::Object(own))) = (all.as_object_mut(), own) {
            all.extend(own.clone());
        }
        all
    }

    /// What the app doesn't know yet.
    pub fn news(&mut self, cx: &mut Cx) -> Vec<To> {
        let mut did: BTreeMap<Area, Vec<Did>> = BTreeMap::new();
        for (a, d) in self.ex.did(cx) {
            // Whoever has the things does something with them.
            let d = match self.kinds.get(&a) { Some(kinds) => self.index.did(kinds, d), None => Ok(Some(d)) };
            match d {
                Ok(d) => did.entry(a).or_default().extend(d),
                Err(e) => cx.toast("circle-alert", e),
            }
        }
        let mut out = vec![];
        for (area, e) in &self.ex.areas {
            let now = Sight { shown: e.shown(), own: e.custom.clone(), when: e.when(), active: e.active.clone(), many: e.selected.len(), heard: Some(self.heard.get(area).copied().unwrap_or(0)) };
            let did = did.remove(area).unwrap_or_default();
            if did.is_empty() && self.sights.get(area) == Some(&now) {
                continue;
            }
            self.sights.insert(*area, now.clone());
            out.push(To::Explored { area: *area, sight: Box::new(now), did });
        }
        out
    }
}
