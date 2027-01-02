//! The Explorer, for apps whose things can be searched, filtered, sorted and shown in many ways. The app says which types of things
//! it has, brings them when somebody looks for them, and says what can be done with them. Everything else is in the core: it finds
//! things of all apps, shows them, and says what somebody did. What an area of an app shows is a search that finds the same in
//! Umodo's Explorer.

mod bring;
mod item;
mod things;
mod timed;

pub use bring::*;
pub use item::*;
pub use things::*;
pub use timed::Timed;

use crate::cx::{Cx, Run};
use crate::node;
use crate::run::{Back, View};
use crate::say::Area;
use crate::ui::Ui;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};

/// What kinds of things a list has, and which infos they have.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    pub kinds: Vec<Kind>,
    pub infos: Vec<InfoKind>,
    /// What they can be browsed by.
    pub trees: Vec<Tree>,
    /// Folders that are there although nothing is in them.
    pub folders: Vec<Fold>,
    /// Words are looked for in names, tags and texts, not in all the other infos.
    pub names: bool,
}

/// Things that only one app knows, and nobody finds outside of it: what it puts together for one view, such as the lines of a log.
/// What others can look for too has a type ([`ItemType`]). The core keeps them: only what has changed goes there.
#[derive(Default)]
pub struct Listed {
    about: About,
    list: u64,
    /// What tells each thing that is there from others.
    had: Vec<u64>,
    said: Option<About>,
    news: Vec<Back>,
}

impl Deref for Listed {
    type Target = About;
    fn deref(&self) -> &About {
        &self.about
    }
}

impl DerefMut for Listed {
    fn deref_mut(&mut self) -> &mut About {
        &mut self.about
    }
}

impl Listed {
    pub fn new(kinds: Vec<Kind>, infos: Vec<InfoKind>, trees: &[Tree]) -> Listed {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let about = About { kinds, infos, trees: trees.to_vec(), ..Default::default() };
        Listed { about, list: NEXT.fetch_add(1, SeqCst), ..Default::default() }
    }

    /// All things that there are now.
    pub fn set(&mut self, items: Vec<Item>) {
        let new: Vec<u64> = items.iter().map(Item::mark).collect();
        let (had, is) = (self.had.len(), new.len());
        let at = self.had.iter().zip(&new).take_while(|(a, b)| a == b).count();
        if at == had && at == is {
            return;
        }
        let end = self.had[at..].iter().rev().zip(new[at..].iter().rev()).take_while(|(a, b)| a == b).count();
        let put = items.into_iter().skip(at).take(is - at - end).collect();
        self.news.push(Back::Things { list: self.list, at, cut: had - at - end, put });
        self.had = new;
    }

    /// How many things there are.
    pub fn len(&self) -> usize {
        self.had.len()
    }
    pub fn is_empty(&self) -> bool {
        self.had.is_empty()
    }

    fn tell(&mut self, outs: &mut Vec<Back>) {
        if self.said.as_ref() != Some(&self.about) {
            self.said = Some(self.about.clone());
            outs.push(Back::List { list: self.list, about: Some(Box::new(self.about.clone())) });
        }
        outs.append(&mut self.news);
    }
}

/// A list that several areas can show at once.
pub type Shared = Rc<RefCell<Listed>>;

/// A view that the app describes itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub name: String,
    pub title: String,
    pub icon: String,
}

/// A button at the end of the Item Selector. A click is an action of its name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct End {
    pub name: String,
    pub icon: String,
    pub text: String,
    pub about: String,
    pub lit: bool,
}

/// What the app says of an area with results.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// The list that it shows. 0: what the index has of `kinds`.
    pub list: u64,
    /// The types that it shows things of: names of [`ItemType`]s, those of other apps too. The search says which of them.
    pub kinds: Vec<String>,
    /// What it says when there is nothing at all.
    pub nothing: (String, String),
    pub actions: Vec<Action>,
    pub own: Vec<Own>,
    pub end: Vec<End>,
    /// What the "New" button says, and its tooltip. Without that there is none.
    pub new: Option<(String, String)>,
    /// What can be done when nothing was found. A click is an action of its name.
    pub missed: Option<Action>,
    /// What usually can be done with things, but not with these: "duplicate", "cut", "copy", "paste", "rename", "beside",
    /// "delete". "delete:title": not with things of this kind.
    pub lacks: Vec<String>,
    /// Folders can be made and renamed.
    pub folders: bool,
    /// Going to a folder shows only what is right in it.
    pub one_level: bool,
    /// The type of things isn't chosen: all of them are looked for.
    pub locked: bool,
    /// The things can only be looked at.
    pub read_only: bool,
    /// The app shows itself which time the search says, and sets it.
    pub own_period: bool,
}

/// What is to be seen in an area with results.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sight {
    /// The saved search that is shown.
    pub shown: Option<String>,
    /// The view of the app's own that is on.
    pub own: Option<String>,
    /// The time that the search says, as it is written there: "this-week", "2026-12-26..2026-12-28". None: it says none.
    pub when: Option<String>,
    /// The thing that is selected, and how many are.
    pub active: Option<Item>,
    pub many: usize,
    /// How much of what the app let happen there has happened ([`Do`]).
    pub heard: Option<u64>,
}

/// What an app lets happen in an area with results.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Do {
    /// Selects the thing with this id.
    Pick(String),
    /// Shows the saved search of this name.
    Show(String),
    /// Puts another time into the search: "2026-12". "": none.
    When(String),
    #[serde(other)]
    Unknown,
}

/// What an app and the core say to each other about its areas with results.
#[derive(Default)]
pub struct Wire {
    pub(crate) sights: BTreeMap<Area, Sight>,
    /// How much the app has let happen in each area.
    pub(crate) said: BTreeMap<Area, u64>,
    pub(crate) did: Vec<(Area, Did)>,
    pub(crate) outs: Vec<Back>,
}

impl Wire {
    /// The core has said what is to be seen in an area. What the app has changed since then is newer.
    pub(crate) fn sees(&mut self, area: Area, mut now: Sight) {
        if let Some(was) = self.sights.get(&area).filter(|_| now.heard.is_some_and(|n| n < self.said.get(&area).copied().unwrap_or(0))) {
            (now.shown, now.own, now.when) = (was.shown.clone(), was.own.clone(), was.when.clone());
        }
        self.sights.insert(area, now);
    }
}

/// An area with results.
pub struct Explorer {
    list: Option<Shared>,
    setup: Setup,
    said: Option<Setup>,
}

impl Deref for Explorer {
    type Target = Setup;
    fn deref(&self) -> &Setup {
        &self.setup
    }
}

impl DerefMut for Explorer {
    fn deref_mut(&mut self) -> &mut Setup {
        &mut self.setup
    }
}

impl Explorer {
    /// One that shows things of these types, each of them if the search says no other.
    pub fn of(kinds: &[&str]) -> Explorer {
        let setup = Setup { kinds: kinds.iter().map(|k| k.to_string()).collect(), ..Default::default() };
        Explorer { list: None, setup, said: None }
    }

    /// One for a list that nobody finds outside of the app.
    pub fn new(list: &Shared) -> Explorer {
        let setup = Setup { list: list.borrow().list, ..Default::default() };
        Explorer { list: Some(list.clone()), setup, said: None }
    }

    /// What it says when there is nothing at all.
    pub fn nothing(mut self, title: &str, text: &str) -> Self {
        self.setup.nothing = (title.into(), text.into());
        self
    }

    /// A view that the app describes itself: [`Explores::own`] says when it is on.
    pub fn with_own(mut self, name: &str, title: &str, icon: &str) -> Self {
        self.setup.own.push(Own { name: name.into(), title: title.into(), icon: icon.into() });
        self
    }

    /// The "New" button. A click is the action "new".
    pub fn with_new(mut self, text: &str, tip: &str) -> Self {
        self.setup.new = Some((text.into(), tip.into()));
        self
    }

    fn tell(&mut self, area: Area, outs: &mut Vec<Back>) {
        if let Some(l) = &self.list {
            l.borrow_mut().tell(outs);
        }
        if self.said.as_ref() != Some(&self.setup) {
            self.said = Some(self.setup.clone());
            outs.push(Back::Explorer { area, setup: Box::new(self.setup.clone()) });
        }
    }
}

/// The areas with results of an app.
pub struct Explores {
    make: Box<dyn Fn(&str) -> Explorer>,
    /// The kinds of areas that show results.
    kinds: Vec<String>,
    seeks: Vec<Saved>,
    areas: BTreeMap<Area, Explorer>,
    /// The one that was used last.
    pub last: Option<Area>,
    wire: Option<Arc<Mutex<Wire>>>,
}

impl Explores {
    /// `kinds`: the names of the areas that show results. `seeks`: the searches that the app comes with.
    pub fn new(kinds: &[&str], seeks: Vec<Saved>, make: impl Fn(&str) -> Explorer + 'static) -> Explores {
        Explores { make: Box::new(make), kinds: kinds.iter().map(|k| k.to_string()).collect(), seeks, areas: BTreeMap::new(), last: None, wire: None }
    }

    /// Other searches than the app came with so far. An area that shows one of them goes on with what it asked for until then.
    pub fn set_seeks(&mut self, l: Vec<Saved>) {
        if self.seeks != l {
            self.seeks = l;
            if let Some(mut w) = self.wire() {
                w.outs.push(Back::Seeks { all: self.seeks.clone() });
            }
        }
    }

    fn wire(&self) -> Option<MutexGuard<'_, Wire>> {
        self.wire.as_ref().map(|w| w.lock().unwrap())
    }

    /// To be called for every area of the app that is opened. True: it is one with results.
    pub fn open(&mut self, cx: &mut Cx, area: Area, kind: &str) -> bool {
        if !self.kinds.iter().any(|k| k == kind) {
            return false;
        }
        let wire = cx.wire.clone();
        let mut w = wire.lock().unwrap();
        if self.wire.is_none() {
            self.wire = Some(wire.clone());
            w.outs.push(Back::Seeks { all: self.seeks.clone() });
        }
        let mut e = (self.make)(kind);
        e.tell(area, &mut w.outs);
        self.areas.insert(area, e);
        true
    }

    pub fn close(&mut self, area: Area) {
        let Some(e) = self.areas.remove(&area) else { return };
        if self.last == Some(area) {
            self.last = None;
        }
        // A list that nobody else here has is gone with it.
        let gone = e.list.filter(|l| Rc::strong_count(l) == 1).map(|_| e.setup.list);
        if let Some(mut w) = self.wire() {
            w.sights.remove(&area);
            w.said.remove(&area);
            w.did.retain(|d| d.0 != area);
            w.outs.extend(gone.map(|list| Back::List { list, about: None }));
        }
    }

    pub fn has(&self, area: Area) -> bool {
        self.areas.contains_key(&area)
    }

    pub fn areas(&self) -> impl Iterator<Item = Area> + '_ {
        self.areas.keys().copied()
    }

    /// What the app says of an area, to change it.
    pub fn get(&mut self, area: Area) -> Option<&mut Explorer> {
        self.areas.get_mut(&area)
    }

    /// The area with results that was used last, or the first one.
    pub fn first(&self) -> Option<Area> {
        self.last.or_else(|| self.areas.keys().next().copied())
    }

    /// Puts the results or one of the usual sections in its place. False: a view of the app's own belongs there.
    pub fn view(&mut self, ui: &mut Ui, v: &View) -> bool {
        let Some(e) = self.areas.get_mut(&v.area) else { return false };
        if v.focus {
            self.last = Some(v.area);
        }
        if let Some(w) = &self.wire {
            e.tell(v.area, &mut w.lock().unwrap().outs);
        }
        ui.put("explore", node::Explore {});
        !v.is_main() || self.own(v.area).is_none()
    }

    /// Runs one of the Explorer's commands, such as "item-down". Those that `App::run` doesn't know get there by themselves.
    pub fn run(&mut self, r: &Run) {
        if let Some(mut w) = self.wire() {
            w.outs.push(Back::Run { run: r.clone() });
        }
    }

    /// What somebody did in all areas since the last time, as far as the app has to do something about it.
    pub fn did(&mut self) -> Vec<(Area, Did)> {
        let Some(mut w) = self.wire() else { return vec![] };
        let (mine, others) = std::mem::take(&mut w.did).into_iter().partition(|d| self.areas.contains_key(&d.0));
        w.did = others;
        mine
    }

    fn sight<T>(&self, area: Area, f: impl FnOnce(&Sight) -> T) -> Option<T> {
        self.wire()?.sights.get(&area).map(f)
    }

    /// Whether it is known what is to be seen there. At the very first, it isn't yet.
    pub fn knows(&self, area: Area) -> bool {
        self.sight(area, |_| ()).is_some()
    }

    /// The thing that is selected in an area, or in the one used last.
    pub fn active(&self, area: Option<Area>) -> Option<Item> {
        let a = area.filter(|a| self.has(*a)).or(self.first())?;
        self.sight(a, |s| s.active.clone())?
    }

    /// The saved search that an area shows.
    pub fn shown(&self, area: Area) -> Option<String> {
        self.sight(area, |s| s.shown.clone())?
    }

    /// The view of the app's own that is on in an area.
    pub fn own(&self, area: Area) -> Option<String> {
        self.sight(area, |s| s.own.clone())?
    }

    /// The time that the search of an area says, as it is written there.
    pub fn when(&self, area: Area) -> Option<String> {
        self.sight(area, |s| s.when.clone())?
    }

    /// Puts another time into the search of an area: "2026-12". "": none.
    pub fn set_when(&self, area: Area, when: &str) {
        self.say(area, Do::When(when.into()));
        if let Some(mut w) = self.wire() {
            w.sights.entry(area).or_default().when = (!when.is_empty()).then(|| when.into());
        }
    }

    fn say(&self, area: Area, what: Do) {
        if let Some(mut w) = self.wire().filter(|_| self.has(area)) {
            *w.said.entry(area).or_default() += 1;
            w.outs.push(Back::Do { area, what });
        }
    }

    /// Selects a thing.
    pub fn pick(&self, area: Area, id: &str) {
        self.say(area, Do::Pick(id.into()));
    }

    /// Shows one of the saved searches.
    pub fn show(&self, area: Area, seek: &str) {
        self.say(area, Do::Show(seek.into()));
        if let (Some(mut w), Some(x)) = (self.wire(), self.seeks.iter().find(|x| x.name == seek)) {
            let s = w.sights.entry(area).or_default();
            (s.shown, s.own, s.when) = (Some(seek.into()), x.extra.clone(), x.when().map(String::from));
        }
    }
}
