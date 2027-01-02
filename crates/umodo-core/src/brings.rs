//! The things of apps in the index. An app says in its manifest which types of things it has, and the index knows them from then on.
//! Whoever searches for one of them wants it from the app: that one is started if it has to be, hears what is wanted, and brings
//! it, until nobody looks for it any more.

use crate::core::Core;
use crate::finds::Finds;
use crate::services::For;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, Weak};
use std::time::{Duration, Instant};
use umodex::Umodex;
use umodex::brought::{Thing, Type, Wanted};
use umodo_explore::Source;
use umodo_formats::value::Kind;
use umodo_host::Waker;
use umodo_sdk::explore::{self, Did, Item, ItemType, Shown};
use umodo_sdk::run::To;
use umodo_thin as thin;

/// So long an app has for its start, before whoever waits for its things hears that they don't come.
const SOON: Duration = Duration::from_secs(10);

/// What an app was told to bring, when, and for which index: it can be opened anew.
struct Told {
    all: Vec<Wanted>,
    at: Instant,
    to: Weak<Umodex>,
}

/// The types of all apps, each with its app.
pub type Types = Arc<Vec<(String, ItemType)>>;

#[derive(Default)]
pub struct Brings {
    told: Mutex<BTreeMap<String, Told>>,
    types: RwLock<Types>,
}

impl Brings {
    fn told(&self) -> MutexGuard<'_, BTreeMap<String, Told>> {
        self.told.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The apps of which something is wanted now.
    pub(crate) fn apps(&self) -> BTreeSet<String> {
        self.told().iter().filter(|t| !t.1.all.is_empty()).map(|t| t.0.clone()).collect()
    }
}

/// What the values of an info are, by how it is shown.
fn kind_of(s: &Shown) -> Kind {
    match s {
        Shown::Text | Shown::Code | Shown::Keys | Shown::Tags => Kind::Text,
        Shown::Number(_) | Shown::Stars | Shown::Progress => Kind::Number,
        Shown::Size => Kind::Size,
        Shown::Flag => Kind::YesNo,
        Shown::Time => Kind::Time,
        Shown::Duration => Kind::Duration,
        Shown::Color => Kind::Color,
        Shown::Choice(_) => Kind::Choice,
    }
}

fn type_of(app: &str, t: &ItemType) -> Type {
    Type {
        app: app.into(),
        name: t.name.clone(),
        when: t.when.clone(),
        until: t.until.clone(),
        timed: t.timed,
        items: t.items,
        usual: t.usual.clone(),
        infos: t.infos.iter().map(|i| (i.name.clone(), kind_of(&i.shown))).collect(),
        orders: t.orders(),
    }
}

fn thing_of(t: &ItemType, i: Item) -> Thing {
    let mut look = json!({});
    for (k, v) in [("icon", json!(i.icon)), ("picture", json!(i.picture)), ("hue", json!(i.hue)), ("at", json!(i.at)), ("dim", json!(i.dim)), ("folder", json!(i.folder))] {
        if !matches!(&v, Value::Null | Value::Bool(false)) && v != "" {
            look[k] = v;
        }
    }
    let of = i.id.split_once('@').map(|x| x.0).filter(|s| umodex::id(s).is_some()).unwrap_or("").to_string();
    let path = if t.files { i.id.replace('\\', "/") } else { String::new() };
    Thing { kind: t.name.clone(), title: i.title, infos: i.infos.into_iter().collect(), path, of, look, key: i.id }
}

impl Core {
    /// All types of things that the apps have, each with its app.
    pub fn types(&self) -> Types {
        self.brings.types.read().unwrap().clone()
    }

    /// The type of this name, and the app that has it.
    pub fn type_of(&self, kind: &str) -> Option<(String, ItemType)> {
        self.types().iter().find(|t| t.1.name == kind).cloned()
    }

    /// There are other apps than before.
    pub(crate) fn know_types(&self, gone: &[String]) {
        let all = self.apps.read().unwrap().iter().flat_map(|m| m.types.iter().map(|t| (m.name.clone(), t.clone()))).collect();
        *self.brings.types.write().unwrap() = Arc::new(all);
        if let Some(u) = self.index.if_open() {
            gone.iter().for_each(|app| u.types(app, vec![]));
            self.say_types(&u);
        }
    }

    /// The index knows the types of all apps from now on.
    pub(crate) fn say_types(&self, u: &Umodex) {
        let mut by: BTreeMap<String, Vec<Type>> = BTreeMap::new();
        self.types().iter().for_each(|(app, t)| by.entry(app.clone()).or_default().push(type_of(app, t)));
        by.into_iter().for_each(|(app, l)| u.types(&app, l));
    }

    /// Tells the apps what is wanted of them now, if that is something else than before.
    pub(crate) fn see_wanted(self: &Arc<Core>) {
        let Some(u) = self.index.if_open() else { return };
        let to = Arc::downgrade(&u);
        // It is held until the windows have it: what comes later is later for the app too.
        let mut told = self.brings.told();
        let mut now: BTreeMap<String, Vec<Wanted>> = told.keys().map(|a| (a.clone(), vec![])).collect();
        u.wanted().into_iter().for_each(|w| now.entry(w.app.clone()).or_default().push(w));
        let mut says = vec![];
        for (app, all) in now {
            let was = told.get(&app);
            let anew = was.is_some_and(|t| !Weak::ptr_eq(&t.to, &to));
            if !anew && was.map_or(&vec![], |t| &t.all) == &all {
                continue;
            }
            let l = all.iter().map(|w| explore::Wanted { kind: w.kind.clone(), from: w.from, to: w.to }).collect();
            says.push((app.clone(), all.is_empty(), thin::message(&To::Wanted { all: l, anew })));
            match all.is_empty() {
                true => drop(told.remove(&app)),
                false => drop(told.insert(app, Told { all, at: Instant::now(), to: to.clone() })),
            }
        }
        if says.is_empty() {
            return;
        }
        let c = self.clone();
        self.window(move |s| {
            for (app, nothing, m) in says {
                // Nobody starts an app to tell it that nothing is wanted.
                if nothing && !s.apps.running.contains_key(&app) {
                    continue;
                }
                s.apps.say(&app, m);
                if let Some(why) = s.apps.gone.get(&app).filter(|_| !nothing) {
                    c.nothing_comes(&app, why);
                }
            }
        });
    }

    /// Whoever waits for the things of this app hears that they don't come, and why.
    fn nothing_comes(&self, app: &str, why: &str) {
        let Some(t) = self.brings.told().remove(app) else { return };
        let Some(u) = t.to.upgrade() else { return };
        let title = self.of(app, |m| m.title.clone()).unwrap_or_else(|| app.into());
        let why = if why.is_empty() { format!("{title} doesn't run") } else { format!("{title}: {why}") };
        t.all.iter().for_each(|w| u.cannot_bring(w, &why));
    }

    /// Once a second: an app of which something is wanted has to run.
    pub(crate) fn look_after_brings(&self, runs: impl Fn(&str) -> bool) {
        let l: Vec<String> = self.brings.told().iter().filter(|t| t.1.at.elapsed() > SOON && !runs(t.0)).map(|t| t.0.clone()).collect();
        l.iter().for_each(|app| self.nothing_comes(app, ""));
    }

    /// Somebody did something with things of an app that it doesn't show itself: it hears of that, and is started for it.
    pub fn did(&self, app: &str, what: Vec<Did>) {
        let (app, m) = (app.to_string(), thin::message(&To::Explored { area: 0, sight: Default::default(), did: what }));
        self.window(move |s| s.apps.say(&app, m));
    }
}

impl thin::Index for For {
    fn begins(&self) {
        self.0.brings.told().remove(&self.1);
        self.0.see_wanted();
    }

    fn bring(&self, of: explore::Wanted, all: bool, cut: Vec<String>, put: Vec<Item>, trouble: Option<String>) {
        let w = Wanted { app: self.1.clone(), kind: of.kind, from: of.from, to: of.to };
        // It can have changed meanwhile what is wanted.
        let to = self.0.brings.told().get(&self.1).filter(|t| t.all.contains(&w)).and_then(|t| t.to.upgrade());
        let (Some(u), Some((_, t))) = (to, self.0.type_of(&w.kind).filter(|t| t.0 == self.1)) else { return };
        match trouble {
            Some(why) => u.cannot_bring(&w, &why),
            None => u.bring(&w, all, cut, put.into_iter().map(|i| thing_of(&t, i)).collect()),
        }
    }

    fn source(&self, kinds: &[String], waker: Waker) -> Box<dyn Source> {
        Box::new(Finds::of_types(self.0.clone(), &self.1, kinds, Some(waker)))
    }

    fn did(&self, kinds: &[String], what: Did) -> Result<Option<Did>, String> {
        Finds::of_types(self.0.clone(), &self.1, kinds, None).did(what)
    }
}
