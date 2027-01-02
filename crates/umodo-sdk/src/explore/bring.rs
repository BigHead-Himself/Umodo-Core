//! The things of an app in Umodo's index. The app says once which types of things it has ([`ItemType`], in its manifest), and
//! whoever searches for one of them by its name, `@recodoo` in the Explorer, in a note, in an area of the app itself, finds them.
//! The app is asked for them as long as somebody looks for them, and only what has changed goes to the core.

use super::item::{InfoKind, Item, Shown};
use super::things::Action;
use crate::run::Back;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// A type of things that an app has.
///
/// Each of them has an id that stays the same. `<id of an item>@<anything>` is one of the times of an item, such as an event that
/// comes each week: what was said about the item holds for each of them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ItemType {
    /// As a search says it: "recodoo".
    pub name: String,
    /// Of many of them: "Recodoos".
    pub title: String,
    pub icon: String,
    pub hue: Option<f32>,
    pub about: String,
    /// Where the list of types has it: "Journal", "Umodo", "Time", "Data".
    pub group: String,
    pub infos: Vec<InfoKind>,
    /// The info that says when it was or will be: that is what `when:` asks for.
    pub when: String,
    /// The info that says until when, or how long it takes.
    pub until: String,
    /// There are too many of them, or there is no end of them: the app is asked for those of a stretch of time.
    pub timed: bool,
    /// The time for searches that name none: "today". Without one, the app is asked for each of them once then, as an event that comes
    /// each week is one event.
    pub usual: String,
    /// The id of each is the path of a file or folder.
    pub files: bool,
    /// The app keeps them as items (`item.say`), so the index has them anyway: the app isn't asked for them.
    pub items: bool,
    /// What can be done with them wherever they are found. The app hears of it: see `App::did`.
    pub actions: Vec<Action>,
    /// What usually can be done with things, but not with these: see `Setup::lacks`.
    pub lacks: Vec<String>,
}

impl ItemType {
    /// `group`: "Journal", "Umodo", "Time", "Data".
    pub fn new(name: &str, title: &str, icon: &str, group: &str, infos: Vec<InfoKind>) -> ItemType {
        ItemType { name: name.into(), title: title.into(), icon: icon.into(), group: group.into(), infos, ..Default::default() }
    }
    pub fn about(mut self, s: &str) -> Self {
        self.about = s.into();
        self
    }
    pub fn hue(mut self, h: f32) -> Self {
        self.hue = Some(h);
        self
    }
    /// The infos that say when it was, and until when or how long ("" if none does).
    pub fn at(mut self, when: &str, until: &str) -> Self {
        (self.when, self.until) = (when.into(), until.into());
        self
    }
    /// Those of a stretch of time are asked for. `usual`: the one for searches that name none; "": each of them once.
    pub fn timed(mut self, usual: &str) -> Self {
        (self.timed, self.usual) = (true, usual.into());
        self
    }
    /// Its ids are paths.
    pub fn files(mut self) -> Self {
        self.files = true;
        self
    }
    /// They are items that the index has anyway.
    pub fn items(mut self) -> Self {
        self.items = true;
        self
    }
    pub fn actions(mut self, l: Vec<Action>) -> Self {
        self.actions = l;
        self
    }
    pub fn lacks(mut self, l: &[&str]) -> Self {
        self.lacks = l.iter().map(|s| s.to_string()).collect();
        self
    }

    /// Infos whose values have an order of their own.
    pub fn orders(&self) -> Vec<(String, Vec<String>)> {
        let one = |i: &InfoKind| if let Shown::Choice(l) = &i.shown { Some((i.name.clone(), l.iter().map(|c| c.0.clone()).collect())) } else { None };
        self.infos.iter().filter_map(one).collect()
    }
}

/// What somebody looks for: all things of a type, or those of a stretch of time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub kind: String,
    /// The stretch, in microseconds since 1970: whole days. Without one of them, it is open there.
    pub from: Option<i64>,
    pub to: Option<i64>,
}

/// What an app brings of something that is wanted.
#[derive(Default)]
pub struct Bring {
    wanted: Wanted,
    mark: Option<u64>,
    /// What the core has of it: the mark of each thing by its id.
    had: HashMap<String, u64>,
    /// The core knows that this is all.
    whole: bool,
    said: Option<String>,
    new: Option<Vec<Item>>,
    more: bool,
    trouble: Option<String>,
}

impl Bring {
    pub fn new(wanted: Wanted) -> Bring {
        Bring { wanted, ..Default::default() }
    }

    pub fn wanted(&self) -> &Wanted {
        &self.wanted
    }

    /// The type that is asked for.
    pub fn kind(&self) -> &str {
        &self.wanted.kind
    }

    /// Those of a stretch of time are asked for. Otherwise all of them, each once.
    pub fn is_timed(&self) -> bool {
        self.wanted.from.is_some() || self.wanted.to.is_some()
    }

    /// From when to when. Where it is open, the other end is as far away as time goes.
    pub fn span(&self) -> (i64, i64) {
        (self.wanted.from.unwrap_or(i64::MIN), self.wanted.to.unwrap_or(i64::MAX))
    }

    /// Whether things have to be brought again: not if what they are made from is as it was the last time. This is asked each time
    /// that the app does something, so it has to be quick.
    pub fn is_new(&mut self, made_from: impl Hash) -> bool {
        let mut h = DefaultHasher::new();
        made_from.hash(&mut h);
        let m = h.finish();
        self.mark.replace(m) != Some(m)
    }

    /// All things that there are now, or those of the time that is asked for.
    pub fn set(&mut self, all: Vec<Item>) {
        (self.new, self.more, self.trouble) = (Some(all), false, None);
    }

    /// Those that are there so far. The rest takes longer: it is asked for again each time that the app does something
    /// (`cx.beat`), whatever `is_new` was told.
    pub fn set_some(&mut self, so_far: Vec<Item>) {
        (self.new, self.more, self.trouble, self.mark) = (Some(so_far), true, None, None);
    }

    /// Nothing can be brought, and why. It is shown where somebody looks for it.
    pub fn trouble(&mut self, why: impl Into<String>) {
        self.trouble = Some(why.into());
    }

    /// The core has nothing of it any more.
    pub(crate) fn anew(&mut self) {
        *self = Bring::new(std::mem::take(&mut self.wanted));
    }

    /// What the core has to hear now.
    pub(crate) fn news(&mut self) -> Option<Back> {
        let of = self.wanted.clone();
        let other = self.trouble != self.said;
        self.said.clone_from(&self.trouble);
        match (&self.trouble, &self.new) {
            (Some(t), _) => return other.then(|| Back::Bring { of, all: false, cut: vec![], put: vec![], trouble: Some(t.clone()) }),
            (None, None) => return None,
            _ => (),
        }
        let mut put = self.new.take().unwrap_or_default();
        let marks: HashMap<String, u64> = put.iter().map(|i| (i.id.clone(), i.mark())).collect();
        // The first time that everything is there, the core hears it as a whole.
        let all = !self.more && !self.whole;
        let mut cut: Vec<String> = vec![];
        if !all {
            cut.extend(self.had.keys().filter(|k| !marks.contains_key(*k)).cloned());
            cut.sort();
            put.retain(|i| self.had.get(&i.id) != Some(&marks[&i.id]));
        }
        let some = all || other || !cut.is_empty() || !put.is_empty();
        self.whole |= all;
        self.had = marks;
        some.then_some(Back::Bring { of, all, cut, put, trouble: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_different_is_brought() {
        let item = |id: &str, title: &str| Item::new("meal", id, title, "");
        let mut b = Bring::new(Wanted { kind: "meal".into(), ..Default::default() });
        let say = |b: &mut Bring| match b.news() {
            Some(Back::Bring { all, cut, put, trouble, .. }) => Some((all, cut.join(" "), put.iter().map(|i| i.title.clone()).collect::<Vec<_>>().join(" "), trouble)),
            _ => None,
        };
        let is = |all: bool, cut: &str, put: &str| Some((all, cut.to_string(), put.to_string(), None));
        assert_eq!(say(&mut b), None);
        assert!(b.is_new(1));
        b.set_some(vec![item("a", "Soup")]);
        assert_eq!(say(&mut b), is(false, "", "Soup"));
        assert!(b.is_new(1), "there is more of it");
        b.set(vec![item("a", "Soup"), item("b", "Rice")]);
        assert_eq!(say(&mut b), is(true, "", "Soup Rice"));
        assert!(!b.is_new(1) && b.is_new(2));
        b.set(vec![item("b", "Brown rice"), item("c", "Tea")]);
        assert_eq!(say(&mut b), is(false, "a", "Brown rice Tea"));
        b.set(vec![item("b", "Brown rice"), item("c", "Tea")]);
        assert_eq!(say(&mut b), None);
        b.trouble("No folder");
        assert_eq!(say(&mut b), Some((false, String::new(), String::new(), Some("No folder".into()))));
        assert_eq!(say(&mut b), None);
        b.set(vec![item("b", "Brown rice"), item("c", "Tea")]);
        assert_eq!(say(&mut b), is(false, "", ""), "the trouble is over");
        b.set(vec![]);
        assert_eq!(say(&mut b), is(false, "b c", ""));
        b.anew();
        assert!(b.is_new(2));
        b.set(vec![]);
        assert_eq!(say(&mut b), is(true, "", ""), "it is known that there is nothing");
    }
}
