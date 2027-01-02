//! Where items come from, and how they are searched, sorted and grouped when they are all in memory.

use umodo_sdk::explore::{Action, Fold, InfoKind, Item, Kind, Of, Shown};
pub use umodo_sdk::explore::Tree;
use crate::want::Want;
use serde_json::Value as Json;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use umodo_formats::arrange::{By, What};
use umodo_formats::formula::{self, Formula};
pub use umodo_formats::query::Relation;
use umodo_formats::query::{self, Matcher, Query, Test, TextMatcher, natural};
use umodo_formats::time::Now;
use umodo_formats::value::Value;

/// What is asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    /// As it is typed into the search bar.
    pub find: String,
    /// The kind of items, or "" for all.
    pub kind: String,
    pub tree: Tree,
    /// The folder, tag or context in that tree.
    pub at: String,
    /// How many levels below it; None is all of them.
    pub levels: Option<u32>,
    /// Tags that things must have, or must not.
    pub tags: Vec<(String, bool)>,
    /// One of those tags is enough.
    pub any: bool,
    /// What infos have to be like.
    pub wants: Vec<(String, Want)>,
    pub sort: Vec<String>,
    pub group: Vec<String>,
}

fn quoted(s: &str) -> String {
    if s.contains([' ', ';', '"', '(', ')', '|']) { format!("\"{}\"", s.replace('"', "")) } else { s.into() }
}

/// A search that others can be written beside: "a | b c" would be a, or b and c.
pub(crate) fn grouped(s: &str) -> String {
    let s = s.trim();
    if s.contains('|') { format!("<{s}>") } else { s.into() }
}

impl Ask {
    /// All of it but the order, as a text for the search bar.
    pub fn text(&self) -> String {
        let mut l = vec![];
        if !self.kind.is_empty() && !self.find.contains('@') {
            l.push(format!("@{}", self.kind));
        }
        if !self.find.trim().is_empty() {
            l.push(grouped(&self.find));
        }
        if !self.at.is_empty() {
            l.push(match (self.tree, self.levels) {
                (Tree::Folders, Some(0)) => format!("parent:{}", quoted(&self.at)),
                (Tree::Folders, _) => quoted(&format!("{}\\", self.at.trim_end_matches(['/', '\\']))),
                (Tree::Tags, _) => format!("#{}", quoted(&self.at)),
                (Tree::Contexts, _) => format!("contexts:{}", quoted(&self.at)),
            });
        }
        let yes: Vec<String> = self.tags.iter().filter(|t| t.1).map(|t| format!("#{}", quoted(&t.0))).collect();
        if !yes.is_empty() {
            l.push(if self.any { grouped(&yes.join(" | ")) } else { yes.join(" ") });
        }
        l.extend(self.tags.iter().filter(|t| !t.1).map(|t| format!("!#{}", quoted(&t.0))));
        l.extend(self.wants.iter().filter(|w| !w.1.is_nothing()).map(|(k, w)| w.text(k)));
        l.join(" ")
    }

    /// What an info has to be like, or nothing at all.
    pub fn want(&self, info: &str) -> Want {
        self.wants.iter().find(|w| w.0 == info).map(|w| w.1.clone()).unwrap_or_default()
    }

    pub fn set_want(&mut self, info: &str, w: Want) {
        match self.wants.iter_mut().find(|x| x.0 == info) {
            Some(x) => x.1 = w,
            None => self.wants.push((info.into(), w)),
        }
        self.wants.retain(|x| !x.1.is_nothing());
    }
}

/// Things that belong together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub title: String,
    pub value: Json,
    pub start: usize,
    pub count: usize,
    pub groups: Vec<Group>,
}

/// The name under which searches ask for the time of things, whatever the info is called that says it.
pub const WHEN: &str = "when";

/// Why there may be more than what was found.
#[derive(Clone, Debug, PartialEq)]
pub enum Lacks {
    /// The disks are being read.
    Disks,
    /// These apps are asked for their things.
    Apps(Vec<String>),
    /// Something doesn't come, and why.
    Trouble(String),
    /// Nobody knows things of this kind. Perhaps the other one was meant.
    Unknown(String, Option<String>),
}

/// What was found.
pub trait Found {
    fn total(&self) -> usize;
    fn rows(&self, r: Range<usize>) -> Vec<Item>;
    fn groups(&self) -> Arc<Vec<Group>>;
    /// The search was not understood in some place.
    fn trouble(&self) -> Option<String> {
        None
    }
    /// Why there may be more. None: this is all.
    fn lacks(&self) -> Option<Lacks> {
        None
    }
    /// It isn't known yet what there is.
    fn waits(&self) -> bool {
        matches!(self.lacks(), Some(Lacks::Disks | Lacks::Apps(_)))
    }
    /// The values of an info that are numbers, and how many things have a value at all. `sum`: they are only added up; then there
    /// can be fewer of them, and the size of what is in a folder that was found too isn't among them.
    fn numbers(&self, info: &str, _sum: bool) -> (Vec<f64>, usize) {
        let (mut all, mut have) = (vec![], 0);
        let n = self.total();
        for a in (0..n).step_by(500) {
            let l = self.rows(a..(a + 500).min(n));
            have += l.iter().filter(|i| i.get(info) != Json::Null).count();
            all.extend(l.iter().filter_map(|i| i.number(info)));
        }
        (all, have)
    }
    /// In which row something is, if that can be told quickly.
    fn place(&self, id: &str) -> Option<usize> {
        let n = self.total().min(20000);
        (0..n).step_by(500).find_map(|a| self.rows(a..(a + 500).min(n)).iter().position(|i| i.id == id).map(|k| a + k))
    }
}

/// Where items come from.
pub trait Source {
    fn kinds(&self) -> Vec<Kind>;
    fn infos(&self, kind: &str) -> Vec<InfoKind>;
    /// Another number when something has changed.
    fn mark(&self) -> u64;
    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found>;
    /// The trees that there are.
    fn trees(&self) -> Vec<Tree>;
    /// The folders right below one, or the uppermost for "".
    fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold>;
    /// At most so many of the things right in the place that is asked about, not deeper, and how many more there are. In a tree of
    /// folders, those aren't among them. This is asked for each folder that is open: it must not take longer if there are many others.
    fn right_in(&mut self, ask: &Ask, most: usize, now: &Now) -> (Vec<Item>, usize) {
        let f = self.find(&Ask { levels: Some(0), group: vec![], ..ask.clone() }, now);
        let (mut l, rest) = (f.rows(0..most), f.total().saturating_sub(most));
        l.retain(|i| !i.folder || ask.tree != Tree::Folders);
        (l, rest)
    }
    /// Somebody looks at what is right in these places. As long as what comes back is held, [`Source::mark`] is another number when
    /// something in them has changed; asked, it says whether it still hears of that. None: the mark tells of every change anyway.
    fn follow(&mut self, _tree: Tree, _places: &[String]) -> Option<Box<dyn Fn() -> bool>> {
        None
    }
    /// The values that things of a kind have for an info, with how many of those that are asked for have each: 0 where there
    /// are such things, but not among them.
    fn values(&mut self, ask: &Ask, info: &str) -> Vec<(Json, usize)>;
    fn get(&self, id: &str) -> Option<Item>;
    /// The same things for one more list, which asks for something else at the same time.
    fn twin(&self) -> Option<Box<dyn Source>> {
        None
    }
    /// The results as a tree, if things are in each other in a way that only the source knows: boxes in staks, titles in texts.
    /// `on`: which of the [`Source::packs`] are open. `turned`: the keys of the rows that aren't as they are at first.
    fn outline(&mut self, _ask: &Ask, _on: &[bool], _turned: &HashSet<String>, _now: &Now) -> Option<Rc<Vec<Branch>>> {
        None
    }
    /// What can be shown as one thing, or with everything that is in it. Such sources have no address.
    fn packs(&self) -> Vec<Pack> {
        vec![]
    }
    /// The things that one is linked with, and how.
    fn linked(&self, _id: &str) -> Vec<(Relation, Item)> {
        vec![]
    }
    /// How things that are shown together are linked with each other.
    fn links(&self, l: &[Item]) -> Vec<Link> {
        said_links(l)
    }
    /// Things of a kind can be given infos with any name.
    fn takes_infos(&self, _kind: &str) -> bool {
        false
    }
    /// The info that says when things of a kind are, for those that belong to a time, such as events: they are looked for by it.
    fn period(&self, kind: &str) -> Option<String> {
        const NAMES: [&str; 7] = ["start", "from", "begin", "when", "time", "at", "date"];
        self.infos(kind).into_iter().find(|k| k.shown == Shown::Time && NAMES.contains(&k.name.as_str())).map(|k| k.name)
    }
    /// The time that is meant where a search for things of this kind says none: there is no end of them. "today"
    fn usual(&self, _kind: &str) -> Option<String> {
        None
    }
    /// What can be done with things of this kind beside what can be done with all of them, and what of that can't be done.
    fn acts(&self, _kind: &str) -> (Vec<Action>, Vec<String>) {
        Default::default()
    }
    /// What things of a kind are connected with: how, and the kind of the others. Infos of those can be shown and searched too.
    fn ties(&self, _kind: &str) -> Vec<(Relation, String)> {
        vec![]
    }
}

/// How one thing belongs to another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bond {
    /// The first one holds the second one: a folder a file, an album a song.
    Child,
    Sibling,
    /// The text of the first one names the second one.
    Text,
    Other,
}

/// A link between two things of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub how: Bond,
}

/// The links that things tell themselves: by the folder that each is in, and by lists of titles or IDs that are called
/// children, parents, siblings and links.
pub fn said_links(l: &[Item]) -> Vec<Link> {
    let ids: HashMap<&str, usize> = l.iter().enumerate().map(|(n, i)| (i.id.as_str(), n)).collect();
    let mut titles: HashMap<&str, usize> = HashMap::new();
    l.iter().enumerate().for_each(|(n, i)| _ = titles.entry(&i.title).or_insert(n));
    let mut out = vec![];
    for (n, i) in l.iter().enumerate() {
        if let Some(f) = ids.get(i.at.as_str()).filter(|_| !i.at.is_empty()) {
            out.push(Link { from: *f, to: n, how: Bond::Child });
        }
        for (info, how) in [("parents", Bond::Child), ("children", Bond::Child), ("siblings", Bond::Sibling), ("links", Bond::Other)] {
            for s in i.list(info) {
                let Some(o) = ids.get(s.as_str()).or(titles.get(s.as_str())) else { continue };
                out.push(if info == "parents" { Link { from: *o, to: n, how } } else { Link { from: n, to: *o, how } });
            }
        }
    }
    out.retain(|k| k.from != k.to);
    out
}

/// A row of a tree that a source makes itself.
#[derive(Clone, Debug)]
pub struct Branch {
    pub depth: usize,
    pub item: Item,
    /// Whether it shows what is in it. None: nothing is in it, or it is packed.
    pub open: Option<bool>,
}

/// Something that can be shown packed or open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pack {
    pub name: String,
    pub icon: String,
    /// What shows when it is open.
    pub about: String,
    /// It is open at first.
    pub open: bool,
    /// Why there is nothing to open. Empty: there is something.
    pub none: String,
}

/// A search, ready to be tried on many items.
pub struct Finder {
    q: Q,
    now: Now,
    /// The words that are looked for, as they are compared.
    pub words: Vec<String>,
    /// Words are looked for in names, tags and texts, not in all the other infos.
    pub names: bool,
}

enum Q {
    Any,
    Never,
    All(Vec<Q>),
    One(Vec<Q>),
    Not(Box<Q>),
    Kind(Vec<String>),
    Tag(Vec<String>),
    Text(TextMatcher, bool),
    Key(String, Vec<Matcher>, bool),
    Formula(Box<Formula>),
}

fn has_tag(i: &Item, t: &str) -> bool {
    let low = t.trim_start_matches('#').to_lowercase();
    i.list("tags").iter().any(|x| { let x = x.to_lowercase(); x == low || x.strip_prefix(&low).is_some_and(|r| r.starts_with('/')) })
}

impl Finder {
    pub fn new(text: &str, now: &Now) -> Finder {
        fn go(q: &Query, now: &Now) -> Q {
            match q {
                Query::Any => Q::Any,
                Query::All(l) => Q::All(l.iter().map(|q| go(q, now)).collect()),
                Query::One(l) => Q::One(l.iter().map(|q| go(q, now)).collect()),
                Query::Not(q) => Q::Not(Box::new(go(q, now))),
                Query::Kind(k) => Q::Kind(k.iter().map(|k| k.to_lowercase()).collect()),
                Query::Tag(t) => Q::Tag(t.clone()),
                Query::Text(p) => Q::Text(TextMatcher::new(p), p.is_path()),
                Query::Key { key, tests } => Q::Key(key.clone(), tests.iter().map(|t| Matcher::new(t, now)).collect(), tests.contains(&Test::Empty)),
                Query::Formula(f) => formula::parse(f).map_or(Q::Never, |f| Q::Formula(Box::new(f))),
                Query::Near { .. } => Q::Never,
            }
        }
        fn words(q: &Query, out: &mut Vec<String>) {
            match q {
                Query::All(l) | Query::One(l) => l.iter().for_each(|q| words(q, out)),
                Query::Text(p) => out.extend(p.plain().filter(|s| !s.is_empty()).map(umodo_formats::fold::fold)),
                _ => {}
            }
        }
        let q = query::parse(text).query;
        let mut l = vec![];
        words(&q, &mut l);
        Finder { q: go(&q, now), now: now.clone(), words: l, names: false }
    }

    pub fn fits(&self, i: &Item) -> bool {
        self.go(&self.q, i, ("", ""))
    }

    /// The same for a thing that has a text in it, given as it is and folded.
    pub fn fits_text(&self, i: &Item, text: (&str, &str)) -> bool {
        self.go(&self.q, i, text)
    }

    fn go(&self, q: &Q, i: &Item, text: (&str, &str)) -> bool {
        match q {
            Q::Any => true,
            Q::Never => false,
            Q::All(l) => l.iter().all(|q| self.go(q, i, text)),
            Q::One(l) => l.iter().any(|q| self.go(q, i, text)),
            Q::Not(q) => !self.go(q, i, text),
            Q::Kind(k) => k.iter().any(|k| k == "any" || i.kind.eq_ignore_ascii_case(k)),
            Q::Tag(t) => t.iter().any(|t| has_tag(i, t)),
            Q::Text(m, path) if self.names => {
                !text.0.is_empty() && if m.is_regex() || m.exact() != Default::default() { m.matches(text.0) } else { m.folded(text.1) } || m.matches(&i.title) || *path && m.matches(&format!("{}/{}", i.at, i.title)) || i.list("tags").iter().any(|t| m.matches(t))
            }
            Q::Text(m, path) => {
                !text.0.is_empty() && if m.is_regex() || m.exact() != Default::default() { m.matches(text.0) } else { m.folded(text.1) } || m.matches(&i.title) || (*path || !i.at.is_empty()) && m.matches(&format!("{}/{}", i.at, i.title)) || i.infos.values().any(|v| match v {
                    Json::String(s) => s.len() < 400 && m.matches(s),
                    Json::Array(a) => a.iter().any(|x| x.as_str().is_some_and(|s| m.matches(s))),
                    _ => false,
                })
            }
            Q::Key(k, tests, empty) => match i.get(k) {
                Json::Null => *empty,
                j => { let v = Value::read(&j, None); tests.iter().any(|t| t.matches(&v)) }
            },
            Q::Formula(f) => f.run(&Of(i), &self.now).is_true(),
        }
    }
}

/// All in memory, as the apps that come with Umodo have their things.
#[derive(Default)]
pub struct Listed {
    pub kinds: Vec<Kind>,
    pub infos: Vec<InfoKind>,
    pub trees: Vec<Tree>,
    items: Arc<Vec<Item>>,
    /// Folders that are there although nothing is in them.
    pub folders: Vec<Fold>,
    /// Words are looked for in names, tags and texts, not in all the other infos.
    pub names: bool,
    mark: u64,
    counted: HashMap<Tree, BTreeMap<String, usize>>,
}

impl Listed {
    pub fn new(kinds: Vec<Kind>, infos: Vec<InfoKind>, trees: &[Tree]) -> Listed {
        Listed { kinds, infos, trees: trees.to_vec(), ..Default::default() }
    }

    pub fn set(&mut self, items: Vec<Item>) {
        if *self.items != items {
            self.items = Arc::new(items);
            self.mark += 1;
            self.counted.clear();
        }
    }

    /// Something else than the things is different.
    pub fn again(&mut self) {
        self.mark += 1;
        self.counted.clear();
    }

    /// From the `at`th on, `cut` things are taken out, and these are put there.
    pub fn change(&mut self, at: usize, cut: usize, put: Vec<Item>) {
        let l = Arc::make_mut(&mut self.items);
        let at = at.min(l.len());
        let end = (at + cut).min(l.len());
        l.splice(at..end, put);
        self.mark += 1;
        self.counted.clear();
    }

    pub fn items(&self) -> &Arc<Vec<Item>> {
        &self.items
    }

    /// Tells of each thing whether it is one of those that are asked for.
    pub fn tester<'a>(&'a self, ask: &'a Ask, now: &'a Now) -> impl Fn(&Item) -> bool + 'a {
        let f = self.text_tester(ask, now);
        move |i: &Item| f(i, ("", ""))
    }

    /// The same for things that have a text in them.
    pub fn text_tester<'a>(&'a self, ask: &'a Ask, now: &'a Now) -> impl Fn(&Item, (&str, &str)) -> bool + 'a {
        let f = Finder { names: self.names, ..Finder::new(&ask.find, now) };
        let searching = !ask.find.trim().is_empty();
        let wants: Vec<_> = ask.wants.iter().map(|(k, w)| (k, w.ready(now), self.infos.iter().find(|x| x.name == *k))).collect();
        move |i: &Item, text: (&str, &str)| {
            (ask.kind.is_empty() || i.kind == ask.kind)
                && (ask.at.is_empty() && ask.levels.is_none() || {
                    // What is in no place at all is right at the top.
                    let l = places(i, ask.tree);
                    ask.at.is_empty() && l.is_empty() || l.iter().any(|p| is_in(p, &ask.at, ask.levels))
                })
                && (ask.tags.is_empty() || {
                    let yes = || ask.tags.iter().filter(|t| t.1);
                    ask.tags.iter().filter(|t| !t.1).all(|t| !has_tag(i, &t.0)) && (yes().next().is_none() || if ask.any { yes().any(|t| has_tag(i, &t.0)) } else { yes().all(|t| has_tag(i, &t.0)) })
                })
                && wants.iter().all(|(k, w, of)| w.fits(i, k, *of))
                && (!searching || f.fits_text(i, text))
        }
    }

    fn count(&mut self, tree: Tree) -> &BTreeMap<String, usize> {
        let (items, folders) = (self.items.clone(), &self.folders);
        self.counted.entry(tree).or_insert_with(|| {
            let mut m: BTreeMap<String, usize> = BTreeMap::new();
            for i in items.iter() {
                let mut seen: Vec<String> = vec![];
                for p in places(i, tree) {
                    // It counts in all folders above too, but only once in each.
                    let mut to = String::new();
                    for part in p.split('/').filter(|p| !p.is_empty()) {
                        if !to.is_empty() {
                            to.push('/');
                        }
                        to.push_str(part);
                        if !seen.contains(&to) {
                            seen.push(to.clone());
                            *m.entry(to.clone()).or_default() += 1;
                        }
                    }
                }
            }
            if tree == Tree::Folders {
                for f in folders {
                    m.entry(f.path.clone()).or_default();
                }
            }
            m
        })
    }
}

/// Where a thing is in a tree.
pub fn places(i: &Item, tree: Tree) -> Vec<String> {
    match tree {
        Tree::Folders => vec![i.at.clone()],
        Tree::Tags => i.list("tags"),
        Tree::Contexts => i.list("contexts"),
    }
}

/// Whether a place is this one or in it, at most so many levels deeper.
pub(crate) fn is_in(at: &str, of: &str, levels: Option<u32>) -> bool {
    if of.is_empty() {
        return levels.is_none_or(|l| at.split('/').filter(|p| !p.is_empty()).count() as u32 <= l);
    }
    let Some(rest) = at.get(..of.len()).filter(|s| s.eq_ignore_ascii_case(of)).map(|_| &at[of.len()..]) else { return false };
    (rest.is_empty() || rest.starts_with('/')) && levels.is_none_or(|l| rest.matches('/').count() as u32 <= l)
}

struct Sorted {
    items: Arc<Vec<Item>>,
    order: Vec<u32>,
    groups: Arc<Vec<Group>>,
    trouble: Option<String>,
}

impl Found for Sorted {
    fn total(&self) -> usize {
        self.order.len()
    }
    fn rows(&self, r: Range<usize>) -> Vec<Item> {
        self.order[r.start.min(self.order.len())..r.end.min(self.order.len())].iter().map(|i| self.items[*i as usize].clone()).collect()
    }
    fn groups(&self) -> Arc<Vec<Group>> {
        self.groups.clone()
    }
    fn trouble(&self) -> Option<String> {
        self.trouble.clone()
    }
}

/// Sorts what stands beside each other: folders first, and then by infos. What doesn't have them is last.
pub fn sort<'a, T>(l: &mut [T], by: &[String], now: &Now, item: impl Fn(&T) -> &'a Item) {
    let by: Vec<By> = by.iter().filter_map(|s| By::read(s).ok()).collect();
    l.sort_by(|a, b| {
        let (a, b) = (item(a), item(b));
        b.folder.cmp(&a.folder).then_with(|| by.iter().map(|b2| compare(&value_of(a, &b2.what, now), &value_of(b, &b2.what, now), now, b2.down)).find(|o| *o != Ordering::Equal).unwrap_or(Ordering::Equal)).then_with(|| natural(&a.title.to_lowercase(), &b.title.to_lowercase()))
    });
}

/// The values that something is sorted or grouped by.
fn value_of(i: &Item, w: &What, now: &Now) -> Value {
    match w {
        What::Info(p) => Value::read(&i.get(&p.to_string()), None),
        What::Formula(f) => f.run(&Of(i), now).value().unwrap_or(Value::Json(Json::Null)),
    }
}

fn is_nothing(v: &Value) -> bool {
    matches!(v, Value::Json(Json::Null)) || matches!(v, Value::Text(s) if s.is_empty())
}

/// By what they are: numbers by size, moments by time, texts as people sort them. Nothing comes last.
pub fn compare(a: &Value, b: &Value, now: &Now, down: bool) -> Ordering {
    match (is_nothing(a), is_nothing(b)) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        _ => {}
    }
    let o = if let (Some(x), Some(y)) = (a.span(&now.zone), b.span(&now.zone)) {
        x.from.cmp(&y.from)
    } else if let (Some(x), Some(y)) = (a.number(), b.number()) {
        x.total_cmp(&y)
    } else {
        natural(&a.say().to_lowercase(), &b.say().to_lowercase())
    };
    if down { o.reverse() } else { o }
}

impl Source for Listed {
    fn kinds(&self) -> Vec<Kind> {
        self.kinds.clone()
    }
    fn infos(&self, _: &str) -> Vec<InfoKind> {
        self.infos.clone()
    }
    fn mark(&self) -> u64 {
        self.mark
    }
    fn trees(&self) -> Vec<Tree> {
        self.trees.clone()
    }
    fn get(&self, id: &str) -> Option<Item> {
        self.items.iter().find(|i| i.id == id).cloned()
    }

    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        let fits = self.tester(ask, now);
        let mut trouble = None;
        let mut read = |l: &[String]| -> Vec<By> {
            l.iter().filter_map(|s| By::read(s).map_err(|e| trouble = Some(e)).ok()).collect()
        };
        let (group, sort) = (read(&ask.group), read(&ask.sort));
        // Choices have an order of their own.
        let rank = |b: &By, v: &Value| -> Option<usize> {
            let What::Info(p) = &b.what else { return None };
            let k = self.infos.iter().find(|k| k.name == p.to_string())?;
            let Shown::Choice(l) = &k.shown else { return None };
            let s = v.say();
            l.iter().position(|c| c.0 == s)
        };
        let order_of = |b: &By, x: &Value, y: &Value| match (rank(b, x), rank(b, y)) {
            (Some(x), Some(y)) => if b.down { y.cmp(&x) } else { x.cmp(&y) },
            _ => compare(x, y, now, b.down),
        };
        // Each entry: the values of its groups, the values it is sorted by, and its item. One with several tags is in each.
        let mut l: Vec<(Vec<Value>, Vec<Value>, u32)> = vec![];
        for (n, i) in self.items.iter().enumerate().filter(|(_, i)| fits(i)) {
            let mut keys: Vec<Vec<Value>> = vec![vec![]];
            for g in &group {
                let many: Vec<Value> = match &g.what {
                    What::Info(p) => match i.get(&p.to_string()) {
                        Json::Array(a) if !a.is_empty() => a.iter().map(|x| Value::read(x, None)).collect(),
                        j => vec![Value::read(&j, None)],
                    },
                    w => vec![value_of(i, w, now)],
                };
                let many: Vec<Value> = many.into_iter().map(|v| match &g.step { Some(s) => s.of(&v, now).map_or(v, |x| x.0), None => v }).collect();
                keys = keys.into_iter().flat_map(|k| many.iter().map(move |v| { let mut k = k.clone(); k.push(v.clone()); k })).collect();
            }
            let s: Vec<Value> = sort.iter().map(|b| value_of(i, &b.what, now)).collect();
            l.extend(keys.into_iter().map(|k| (k, s.clone(), n as u32)));
        }
        l.sort_by(|a, b| {
            for (g, (x, y)) in group.iter().zip(a.0.iter().zip(&b.0)) {
                let o = order_of(g, x, y);
                if o != Ordering::Equal {
                    return o;
                }
            }
            for (g, (x, y)) in sort.iter().zip(a.1.iter().zip(&b.1)) {
                let o = order_of(g, x, y);
                if o != Ordering::Equal {
                    return o;
                }
            }
            let (x, y) = (&self.items[a.2 as usize], &self.items[b.2 as usize]);
            y.folder.cmp(&x.folder).then_with(|| if sort.is_empty() && group.is_empty() { a.2.cmp(&b.2) } else { natural(&x.title.to_lowercase(), &y.title.to_lowercase()) })
        });
        let say = |g: &By, v: &Value| {
            if let Some(s) = umodo_sdk::explore::say_step(g, v, now) {
                return s;
            }
            let What::Info(p) = &g.what else { return v.say() };
            match self.infos.iter().find(|k| k.name == p.to_string()) {
                Some(k) if g.step.is_none() => k.say(&v.write(), now),
                _ => v.say(),
            }
        };
        fn bundle(l: &[(Vec<Value>, Vec<Value>, u32)], level: usize, group: &[By], start: usize, say: &dyn Fn(&By, &Value) -> String) -> Vec<Group> {
            let Some(g) = group.get(level) else { return vec![] };
            let mut out: Vec<Group> = vec![];
            let mut from = 0;
            while from < l.len() {
                let v = &l[from].0[level];
                let to = from + l[from..].iter().take_while(|x| x.0[level] == *v).count().max(1);
                out.push(Group { title: say(g, v), value: v.write(), start: start + from, count: to - from, groups: bundle(&l[from..to], level + 1, group, start + from, say) });
                from = to;
            }
            out
        }
        let groups = bundle(&l, 0, &group, 0, &say);
        Arc::new(Sorted { items: self.items.clone(), order: l.into_iter().map(|x| x.2).collect(), groups: Arc::new(groups), trouble })
    }

    fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold> {
        let known: HashMap<String, Fold> = self.folders.iter().map(|f| (f.path.clone(), f.clone())).collect();
        let m = self.count(tree);
        let depth = path.split('/').filter(|p| !p.is_empty()).count();
        let all: Vec<(&String, &usize)> = m.iter().filter(|(p, _)| path.is_empty() || p.starts_with(path) && p[path.len()..].starts_with('/')).collect();
        let mut out: Vec<Fold> = all
            .iter()
            .filter(|(p, _)| p.split('/').count() == depth + 1)
            .map(|(p, n)| {
                let deeper = all.iter().any(|(q, _)| q.len() > p.len() && q.starts_with(p.as_str()) && q[p.len()..].starts_with('/'));
                let f = known.get(*p).filter(|_| tree == Tree::Folders).cloned().unwrap_or_default();
                Fold { path: p.to_string(), title: if f.title.is_empty() { p.rsplit('/').next().unwrap().into() } else { f.title }, icon: if f.icon.is_empty() { tree.icon().into() } else { f.icon }, hue: f.hue, count: Some(**n), deeper }
            })
            .collect();
        out.sort_by(|a, b| natural(&a.title.to_lowercase(), &b.title.to_lowercase()));
        out
    }

    fn values(&mut self, ask: &Ask, info: &str) -> Vec<(Json, usize)> {
        let now = Now::here();
        let fits = self.tester(ask, &now);
        // With each value: how many things have it at all, and how many of those that are asked for.
        let mut m: BTreeMap<String, (Json, usize, usize)> = BTreeMap::new();
        for i in self.items.iter().filter(|i| ask.kind.is_empty() || i.kind == ask.kind) {
            let n = usize::from(fits(i));
            for v in match i.get(info) { Json::Array(a) => a, Json::Null => continue, j => vec![j] } {
                let e = m.entry(plain(&v)).or_insert((v, 0, 0));
                (e.1, e.2) = (e.1 + 1, e.2 + n);
            }
        }
        // The usual order: it stays the same whatever is asked for.
        let mut l: Vec<(Json, usize, usize)> = m.into_values().collect();
        if let Some(Shown::Choice(c)) = self.infos.iter().find(|k| k.name == info).map(|k| &k.shown) {
            l.sort_by_key(|v| c.iter().position(|c| c.0 == plain(&v.0)).unwrap_or(usize::MAX));
        } else {
            l.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| natural(&plain(&a.0), &plain(&b.0))));
        }
        l.into_iter().map(|v| (v.0, v.2)).collect()
    }
}

/// A value as a text without quotes.
pub fn plain(j: &Json) -> String {
    match j {
        Json::String(s) => s.clone(),
        j => j.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use umodo_formats::query::{Query, parse};

    #[test]
    fn a_search_with_or_stays_together() {
        let mut a = Ask { find: "4 | list".into(), at: "C:/films".into(), levels: Some(0), tags: vec![("sea".into(), true), ("harbor".into(), true)], any: true, ..Default::default() };
        let Query::All(l) = parse(&a.text()).query else { panic!("{}", a.text()) };
        assert!(l.len() == 3 && matches!(&l[0], Query::One(l) if l.len() == 2) && matches!(&l[2], Query::One(l) if l.len() == 2), "{}", a.text());
        a.any = false;
        a.find = "list".into();
        let Query::All(l) = parse(&a.text()).query else { panic!("{}", a.text()) };
        assert_eq!(l.len(), 4, "{}", a.text());
    }
}
