//! Where items come from, and how they are searched, sorted and grouped when they are all in memory.

use crate::item::{Fold, InfoKind, Item, Kind, Shown};
use serde_json::Value as Json;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;
use umodo_formats::arrange::{By, What};
use umodo_formats::formula::{self, Formula};
use umodo_formats::infos::InfoPath;
use umodo_formats::query::{self, Matcher, Query, Test, TextMatcher, natural};
use umodo_formats::time::Now;
use umodo_formats::value::Value;

/// The kinds of trees that things can be browsed by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tree {
    #[default]
    Folders,
    Tags,
    Contexts,
}

impl Tree {
    pub fn title(self) -> &'static str {
        ["Folders", "Tags", "Contexts"][self as usize]
    }
    pub fn icon(self) -> &'static str {
        ["folder", "tag", "crosshair"][self as usize]
    }
    pub fn info(self) -> &'static str {
        ["folder", "tags", "contexts"][self as usize]
    }
}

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
    /// Infos, and the values of which they must have one.
    pub values: Vec<(String, Vec<String>)>,
    /// From and to, in microseconds, for an info that is a moment.
    pub times: Option<(String, i64, i64)>,
    pub sort: Vec<String>,
    pub group: Vec<String>,
}

fn quoted(s: &str) -> String {
    if s.contains([' ', ';', '"', '(', ')', '|']) { format!("\"{}\"", s.replace('"', "")) } else { s.into() }
}

impl Ask {
    /// All of it but the order, as a text for the search bar.
    pub fn text(&self) -> String {
        let mut l = vec![];
        if !self.kind.is_empty() && !self.find.contains('@') {
            l.push(format!("@{}", self.kind));
        }
        if !self.find.trim().is_empty() {
            l.push(if self.find.contains('|') { format!("({})", self.find.trim()) } else { self.find.trim().to_string() });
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
            l.push(if self.any && yes.len() > 1 { format!("({})", yes.join(" | ")) } else { yes.join(" ") });
        }
        l.extend(self.tags.iter().filter(|t| !t.1).map(|t| format!("!#{}", quoted(&t.0))));
        l.extend(self.values.iter().filter(|v| !v.1.is_empty()).map(|(k, v)| format!("{k}:{}", v.iter().map(|v| quoted(v)).collect::<Vec<_>>().join(";"))));
        l.join(" ")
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

/// What was found.
pub trait Found {
    fn total(&self) -> usize;
    fn rows(&self, r: Range<usize>) -> Vec<Item>;
    fn groups(&self) -> Arc<Vec<Group>>;
    /// The search was not understood in some place.
    fn trouble(&self) -> Option<String> {
        None
    }
    /// It isn't known yet what there is.
    fn waits(&self) -> bool {
        false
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
    /// The values that an info has, with how many things have each.
    fn values(&mut self, info: &str) -> Vec<(Json, usize)>;
    fn get(&self, id: &str) -> Option<Item>;
}

/// A search, ready to be tried on many items.
pub struct Finder {
    q: Q,
    now: Now,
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

struct Of<'a>(&'a Item);

impl formula::Infos for Of<'_> {
    fn get(&self, p: &InfoPath) -> Vec<Value> {
        match self.0.get(&p.to_string()) {
            Json::Null => vec![],
            Json::Array(a) => a.iter().map(|x| Value::read(x, None)).collect(),
            j => vec![Value::read(&j, None)],
        }
    }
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
        Finder { q: go(&query::parse(text).query, now), now: now.clone() }
    }

    pub fn fits(&self, i: &Item) -> bool {
        self.go(&self.q, i)
    }

    fn go(&self, q: &Q, i: &Item) -> bool {
        match q {
            Q::Any => true,
            Q::Never => false,
            Q::All(l) => l.iter().all(|q| self.go(q, i)),
            Q::One(l) => l.iter().any(|q| self.go(q, i)),
            Q::Not(q) => !self.go(q, i),
            Q::Kind(k) => k.iter().any(|k| k == "any" || i.kind.eq_ignore_ascii_case(k)),
            Q::Tag(t) => t.iter().any(|t| has_tag(i, t)),
            Q::Text(m, path) => {
                m.matches(&i.title) || (*path || !i.at.is_empty()) && m.matches(&format!("{}/{}", i.at, i.title)) || i.infos.values().any(|v| match v {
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

    pub fn items(&self) -> &Arc<Vec<Item>> {
        &self.items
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

fn is_in(at: &str, of: &str, levels: Option<u32>) -> bool {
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
        let f = Finder::new(&ask.find, now);
        let searching = !ask.find.trim().is_empty();
        let fits = |i: &Item| {
            (ask.kind.is_empty() || i.kind == ask.kind)
                && (ask.at.is_empty() && ask.levels.is_none() || places(i, ask.tree).iter().any(|p| is_in(p, &ask.at, ask.levels)))
                && (ask.tags.is_empty() || {
                    let yes = || ask.tags.iter().filter(|t| t.1);
                    ask.tags.iter().filter(|t| !t.1).all(|t| !has_tag(i, &t.0)) && (yes().next().is_none() || if ask.any { yes().any(|t| has_tag(i, &t.0)) } else { yes().all(|t| has_tag(i, &t.0)) })
                })
                && ask.values.iter().all(|(k, v)| v.is_empty() || {
                    let has = match i.get(k) { Json::Array(a) => a, j => vec![j] };
                    has.iter().any(|h| v.contains(&plain(h)))
                })
                && ask.times.as_ref().is_none_or(|(k, a, b)| Value::read(&i.get(k), None).span(&now.zone).is_some_and(|s| s.to > *a && s.from < *b))
                && (!searching || f.fits(i))
        };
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
            if let Some(s) = crate::item::say_step(g, v, now) {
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

    fn values(&mut self, info: &str) -> Vec<(Json, usize)> {
        let mut m: BTreeMap<String, (Json, usize)> = BTreeMap::new();
        for i in self.items.iter() {
            for v in match i.get(info) { Json::Array(a) => a, Json::Null => continue, j => vec![j] } {
                m.entry(plain(&v)).or_insert((v, 0)).1 += 1;
            }
        }
        let mut l: Vec<(Json, usize)> = m.into_values().collect();
        if let Some(Shown::Choice(c)) = self.infos.iter().find(|k| k.name == info).map(|k| &k.shown) {
            l.sort_by_key(|v| c.iter().position(|c| c.0 == plain(&v.0)).unwrap_or(usize::MAX));
        } else {
            l.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| natural(&plain(&a.0), &plain(&b.0))));
        }
        l
    }
}

/// A value as a text without quotes.
pub fn plain(j: &Json) -> String {
    match j {
        Json::String(s) => s.clone(),
        j => j.to_string(),
    }
}
