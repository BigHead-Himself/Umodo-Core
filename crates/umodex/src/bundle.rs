//! Infos looked at as items: `@rating parent(progress:*)`, `@city`, `@ext in:C:/Work`, `@tag`, `@info of:song`.
//!
//! Where a search asks for a kind of items that doesn't exist, but there is an info of that name, its values are what is
//! found. Equal ones are one result, which knows all the things that have it; numbers and times can be put in bundles:
//! `@progress aggregate(0.1)`. What the search says besides is about the value if it is a text, and about the things that
//! have it if it names an info, a tag or a kind.

use crate::bind::State;
use crate::find::Say;
use crate::see::{Rank, Ref, See, sign};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use seekore::bits::Bits;
use seekore::disk::Disk;
use seekore::found::Hit;
use seekore::hurry::together;
use seekore::plan::{self, Plan};
use serde_json::{Map, Value as Json};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use umodo_formats::arrange::Step;
use umodo_formats::infos::InfoPath;
use umodo_formats::query::words::{FILE_KEYS, file_key, file_kind, is_disk, key_stem, kind_stem};
use umodo_formats::query::{Matcher, Op, Query, Relation, Search, Test, TextMatcher};
use umodo_formats::time::{Now, utc_text};
use umodo_formats::value::Value;

/// So many bundles at most, if nobody says how wide they should be.
const MOST: usize = 100;

/// Infos with the same value, or with values that lie close together.
#[derive(Clone, Debug)]
pub struct Bundle {
    /// The info, as it is written: "rating".
    pub kind: String,
    pub from: Value,
    /// Where the next bundle begins, if there is more than one value in it.
    pub to: Option<Value>,
    /// What has these values.
    pub of: Vec<Ref>,
    /// What else is known about it.
    pub more: Map<String, Json>,
}

/// "4", "0.5..0.6", "2026-12"
pub fn title(from: &Value, to: Option<&Value>) -> String {
    match (from, to) {
        (Value::Number(_) | Value::Amount(..) | Value::Duration(_), Some(to)) => format!("{}..{}", from.say(), to.say()),
        (v, _) => v.say(),
    }
}

impl Bundle {
    pub fn title(&self) -> String {
        match self.more.get("title").and_then(Json::as_str) {
            Some(t) => t.into(),
            None => title(&self.from, self.to.as_ref()),
        }
    }

    /// Its own infos. None: this is asked of what it belongs to.
    pub fn own(&self, key: &str) -> Option<Vec<Value>> {
        Some(match key {
            "title" | "name" => vec![Value::Text(self.title())],
            "value" | "from" => vec![self.from.clone()],
            "to" => self.to.iter().cloned().collect(),
            "count" => vec![Value::Number(self.count() as f64)],
            "kind" => vec![Value::Text(self.kind.clone())],
            k => match self.more.get(k)? {
                Json::Array(l) => l.iter().map(|v| Value::read(v, None)).collect(),
                v => vec![Value::read(v, None)],
            },
        })
    }

    /// How many things have it.
    pub fn count(&self) -> usize {
        self.more.get("count").and_then(Json::as_u64).map_or(self.of.len(), |n| n as usize)
    }

    pub fn infos(&self) -> Map<String, Json> {
        let mut m = Map::new();
        if self.kind != "info" {
            m.insert("value".into(), self.from.write());
            if let Some(t) = &self.to {
                m.insert("to".into(), t.write());
            }
        }
        m.insert("count".into(), self.count().into());
        m.extend(self.more.iter().filter(|x| x.0 != "title").map(|(k, v)| (k.clone(), v.clone())));
        m
    }
}

/// Where the infos come from.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    /// What was said of items.
    Said(String),
    /// What every file has.
    File(plan::Key, &'static str),
    /// All infos that there are.
    Infos,
}

/// A search for infos.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    from: Vec<Source>,
    rest: Query,
}

/// What an info has to be like.
enum Cond {
    Any,
    Never,
    All(Vec<Cond>),
    One(Vec<Cond>),
    Not(Box<Cond>),
    Text(TextMatcher),
    Value(Vec<Matcher>),
    /// The thing that has it has to fit: the place in the list of these searches.
    Owner(usize),
}

impl State {
    /// Is it a search for infos and not for things? Only if there are no things of that kind.
    pub fn infos_asked(&self, q: &Query) -> Option<Asked> {
        let kinds = |q: &Query| match q {
            Query::Kind(l) => Some(l.clone()),
            Query::One(l) => l.iter().map(|q| if let Query::Kind(l) = q { Some(l.clone()) } else { None }).collect::<Option<Vec<_>>>().map(|l| l.concat()),
            _ => None,
        };
        let (names, rest) = match q {
            Query::All(l) => {
                let i = l.iter().position(|q| kinds(q).is_some())?;
                let rest: Vec<Query> = l.iter().enumerate().filter(|x| x.0 != i).map(|x| x.1.clone()).collect();
                (kinds(&l[i])?, if rest.len() == 1 { rest.into_iter().next().unwrap() } else { Query::All(rest) })
            }
            q => (kinds(q)?, Query::Any),
        };
        let one = |name: &String| -> Option<Source> {
            let stem = kind_stem(name);
            let things = || self.items.kinds.find(&stem).is_some_and(|k| self.items.being[k as usize].iter().any(|n| self.items.list[*n as usize].is_there()));
            if is_disk(name).is_some() || file_kind(name).is_some() || self.brought.types.contains_key(&stem) || things() { None } else { self.source_of(name) }
        };
        let from: Vec<Source> = names.iter().map(one).collect::<Option<Vec<_>>>()?;
        (!from.is_empty()).then_some(Asked { from, rest })
    }

    /// Where the values of an info come from. None: nothing has it.
    fn source_of(&self, name: &str) -> Option<Source> {
        let stem = kind_stem(name);
        if stem == kind_stem("info") {
            return Some(Source::Infos);
        }
        // The key may be written in the plural, or the search.
        let key = key_stem(name);
        let known = |k: &str| self.items.keys.find(k).is_some_and(|k| self.items.having.get(k as usize).is_some_and(|l| !l.is_empty()));
        let said = if known(&key) || matches!(stem.as_str(), "tag" | "kind" | "by") {
            Some(if known(&key) { key.clone() } else { stem.clone() })
        } else {
            self.items.written.iter().map(|w| key_stem(w)).find(|w| kind_stem(w) == stem && known(w))
        };
        if let Some(k) = said {
            return Some(Source::Said(k));
        }
        let f = file_key(name).or_else(|| FILE_KEYS.iter().find(|f| kind_stem(f.name) == stem))?;
        Some(Source::File(plan::Key::read(f.name)?, f.name))
    }

    /// The values of an info among what fits a search, whatever else has this name.
    pub(crate) fn values_asked(&self, info: &str, of: Query) -> Option<Asked> {
        let rest = if of == Query::Any { of } else { Query::Near { relation: Relation::Parent, of: Box::new(of) } };
        Some(Asked { from: vec![self.source_of(info)?], rest })
    }
}

impl Asked {
    /// The files that have to be watched for this. None: what is on the disks doesn't matter.
    pub fn files(&self) -> Query {
        if self.from.iter().any(|s| matches!(s, Source::File(..))) { self.rest_of_files() } else { Query::Kind(vec!["nothing-on-disk".into()]) }
    }

    /// The conditions that are surely about the files that have the info.
    fn rest_of_files(&self) -> Query {
        let of_file = |q: &Query| matches!(q, Query::Key { key, .. } if file_key(key).is_some_and(|f| !self.is_own(f.name)));
        match &self.rest {
            q if of_file(q) => q.clone(),
            Query::All(l) => Query::All(l.iter().filter(|q| of_file(q)).cloned().collect()),
            _ => Query::Any,
        }
    }

    /// Is it the info itself that this key asks for?
    fn is_own(&self, key: &str) -> bool {
        let k = key_stem(key);
        k == "value"
            || self.from.iter().any(|s| match s {
                Source::Said(n) => *n == k,
                Source::File(_, n) => file_key(key).is_some_and(|f| f.name == *n),
                Source::Infos => false,
            })
    }

    fn cond(&self, q: &Query, now: &Now, owners: &mut Vec<Query>) -> Cond {
        let mut owner = |q: Query| {
            owners.push(q);
            Cond::Owner(owners.len() - 1)
        };
        match q {
            Query::Any => Cond::Any,
            Query::All(l) => Cond::All(l.iter().map(|q| self.cond(q, now, owners)).collect()),
            Query::One(l) => Cond::One(l.iter().map(|q| self.cond(q, now, owners)).collect()),
            Query::Not(q) => Cond::Not(Box::new(self.cond(q, now, owners))),
            Query::Text(p) if !p.is_path() => Cond::Text(TextMatcher::new(p)),
            Query::Key { key, tests } if self.is_own(key) => Cond::Value(tests.iter().filter(|t| **t != Test::Empty).map(|t| Matcher::new(t, now)).collect()),
            Query::Near { relation: Relation::Parent | Relation::Relative, of } => owner((**of).clone()),
            Query::Near { relation: Relation::Ancestor, of } => owner(Query::One(vec![(**of).clone(), q.clone()])),
            Query::Near { .. } => Cond::Never,
            q => owner(q.clone()),
        }
    }
}

/// For each search about things: the items that fit, and the entries of each disk.
struct Owners(Vec<(Bits, Vec<Bits>)>);

impl Owners {
    fn fits(&self, i: usize, r: Ref, n: Option<u32>) -> bool {
        match (r.hit(), n) {
            (Some(h), _) => self.0[i].1[h.disk].get(h.entry),
            (None, Some(n)) => self.0[i].0.get(n),
            _ => false,
        }
    }
}

fn fits(c: &Cond, v: &Value, r: Ref, n: Option<u32>, o: &Owners) -> bool {
    match c {
        Cond::Any => true,
        Cond::Never => false,
        Cond::All(l) => l.iter().all(|c| fits(c, v, r, n, o)),
        Cond::One(l) => l.iter().any(|c| fits(c, v, r, n, o)),
        Cond::Not(c) => !fits(c, v, r, n, o),
        Cond::Text(m) => m.matches(&v.say()),
        Cond::Value(l) => l.iter().any(|t| t.matches(v)),
        Cond::Owner(i) => o.fits(*i, r, n),
    }
}

/// Equal values, with all that have them.
#[derive(Default)]
struct Same(FxHashMap<String, (Value, Vec<Ref>)>);

impl Same {
    fn add(&mut self, v: Value, r: Ref) {
        self.put(sign(&v), v, vec![r]);
    }

    fn put(&mut self, sign: String, v: Value, mut l: Vec<Ref>) {
        match self.0.entry(sign) {
            Entry::Vacant(x) => drop(x.insert((v, l))),
            Entry::Occupied(mut x) => {
                let x = x.get_mut();
                // Written differently, `Rome` and `rome`: always the same one is shown.
                if v.say() < x.0.say() {
                    x.0 = v;
                }
                x.1.append(&mut l);
            }
        }
    }

    fn with(mut self, o: Same) -> Same {
        if self.0.len() < o.0.len() {
            return o.with(self);
        }
        o.0.into_iter().for_each(|(k, (v, l))| self.put(k, v, l));
        self
    }

    fn list(self) -> Vec<(Value, Vec<Ref>)> {
        self.0.into_values().collect()
    }
}

/// The infos that a search asks for, and how wide the bundles are that they were put in. The items are not to be held
/// when this is called.
pub fn bundles(say: &Say, asked: &Asked, s: &Search, disks: &[&Disk], now: &Now) -> (Vec<Bundle>, Step) {
    let mut owners = vec![];
    let cond = if asked.from.iter().all(|s| *s == Source::Infos) { Cond::Never } else { asked.cond(&asked.rest, now, &mut owners) };
    // Looking for files asks for the items in between.
    let files: Vec<Vec<Bits>> = owners
        .iter()
        .map(|q| {
            let plan = Plan::new(&Search { query: q.clone(), count: None, twins: None, aggregate: None, range: None, hints: vec![], parts: vec![] }, now);
            disks.iter().map(|d| d.look(&plan, say, None).found(&plan)).collect()
        })
        .collect();
    let state = say.state();
    let see = See { state: &state, disks, now, bundles: &[] };
    let owners = Owners(owners.iter().zip(files).map(|(q, f)| (state.all_items(&state.want(q, now), now, disks), f)).collect());
    let range = s.range.as_ref().map(|t| Matcher::new(t, now));
    let mut out = vec![];
    let mut used = Step::Each;
    for from in &asked.from {
        let (kind, list) = match from {
            Source::Infos => {
                out.extend(infos(&state, &asked.rest).into_iter().filter(|b| about(&asked.rest, b, now)));
                continue;
            }
            Source::Said(stem) => (
                state.items.keys.find(stem).map_or(stem.clone(), |k| state.items.written[k as usize].clone()),
                said(&see, stem, &cond, &owners, range.as_ref()),
            ),
            Source::File(key, name) => (name.to_string(), of_files(&see, *key, &cond, &owners, range.as_ref())),
        };
        let list: Vec<(Value, Vec<Ref>)> = list.list();
        let step = s.aggregate.unwrap_or_else(|| Step::fit(&list.iter().map(|x| x.0.clone()).collect::<Vec<_>>(), MOST, now));
        if step != Step::Each {
            used = step;
            let mut wide: FxHashMap<String, (Value, Option<Value>, Vec<Ref>)> = Default::default();
            for (v, l) in list {
                // What doesn't fit into any bundle stays by itself.
                let (a, b) = step.of(&v, now).unwrap_or((v, None));
                wide.entry(sign(&a)).or_insert((a, b, vec![])).2.extend(l);
            }
            out.extend(wide.into_values().map(|(from, to, of)| Bundle { kind: kind.clone(), from, to, of, more: Map::new() }));
        } else {
            out.extend(list.into_iter().map(|(from, of)| Bundle { kind: kind.clone(), from, to: None, of, more: Map::new() }));
        }
    }
    together(|| {
        out.par_iter_mut().for_each(|b| {
            b.of.sort_unstable();
            b.of.dedup();
        })
    });
    let mut out: Vec<(Rank, Bundle)> = out.into_iter().map(|b| (Rank::of(&b.from, now), b)).collect();
    together(|| out.par_sort_by(|a, b| a.0.order(&b.0).then_with(|| a.1.kind.cmp(&b.1.kind))));
    (out.into_iter().map(|x| x.1).collect(), used)
}

/// The values of a key, of all items that fit.
fn said(see: &See, stem: &str, cond: &Cond, owners: &Owners, range: Option<&Matcher>) -> Same {
    let key = see.state.key(stem);
    let has = |n: &u32| see.state.items.list[*n as usize].is_there();
    let l: Vec<u32> = if matches!(stem, "kind" | "by") {
        (0..see.state.items.list.len() as u32).filter(has).collect()
    } else {
        see.state.having(&key).into_iter().filter(has).collect()
    };
    let one = |mut out: Same, n: &u32| {
        let r = see.of(*n);
        let l = crate::find::values(see.state, *n, &key);
        for v in if stem == "tag" { with_parents(l) } else { l } {
            if range.is_none_or(|t| t.matches(&v)) && fits(cond, &v, r, Some(*n), owners) {
                out.add(v, r);
            }
        }
        out
    };
    together(|| l.par_iter().fold(Same::default, one).reduce(Same::default, Same::with))
}

/// The values of something that every file has.
fn of_files(see: &See, key: plan::Key, cond: &Cond, owners: &Owners, range: Option<&Matcher>) -> Same {
    let mut all = Same::default();
    for (disk, d) in see.disks.iter().enumerate() {
        // If one of the searches has to fit, only what it has found is looked at.
        let few = match cond {
            Cond::Owner(i) => Some(&owners.0[*i].1[disk]),
            Cond::All(l) => l.iter().filter_map(|c| if let Cond::Owner(i) = c { Some(&owners.0[*i].1[disk]) } else { None }).min_by_key(|b| b.count()),
            _ => None,
        };
        let one = |mut out: Same, entry: u32| {
            if let Some(v) = d.value(key, entry) {
                let r = Ref::file(Hit { disk, entry });
                if range.is_none_or(|t| t.matches(&v)) && fits(cond, &v, r, None, owners) {
                    out.add(v, r);
                }
            }
            out
        };
        let found = together(|| match few {
            Some(b) => b.iter().collect::<Vec<_>>().into_par_iter().fold(Same::default, one).reduce(Same::default, Same::with),
            None => (0..d.len() as u32).into_par_iter().filter(|e| d.is_there(*e)).fold(Same::default, one).reduce(Same::default, Same::with),
        });
        all = all.with(found);
    }
    all
}

/// What is tagged `jazz/vocal` is tagged `jazz` too.
fn with_parents(tags: Vec<Value>) -> Vec<Value> {
    let mut all = vec![];
    for t in tags.iter().map(Value::say) {
        let t = t.trim_start_matches('#');
        for end in t.match_indices('/').map(|x| x.0).chain([t.len()]) {
            let v = Value::Text(t[..end].to_string());
            if !all.contains(&v) {
                all.push(v);
            }
        }
    }
    all
}

// ---- The infos themselves ----

/// Does an info fit, as such? What is known about it is asked, and nothing about things.
fn about(q: &Query, b: &Bundle, now: &Now) -> bool {
    let texts = || ["path", "lineage"].into_iter().filter_map(|k| b.more.get(k).and_then(Json::as_str)).map(str::to_string);
    match q {
        Query::Any => true,
        Query::All(l) => l.iter().all(|q| about(q, b, now)),
        Query::One(l) => l.iter().any(|q| about(q, b, now)),
        Query::Not(q) => !about(q, b, now),
        Query::Text(p) => texts().any(|t| TextMatcher::new(p).matches(&t)),
        Query::Key { key, tests } => match (key_stem(key).as_str(), b.own(&key_stem(key)).unwrap_or_default()) {
            ("of", l) => tests.iter().any(|t| matches!(t, Test::Like(p) if p.plain().is_some_and(|k| l.iter().any(|v| kind_stem(&v.say()) == kind_stem(k))))),
            (_, l) => tests.iter().any(|t| if *t == Test::Empty { l.is_empty() } else { l.iter().any(|v| Matcher::new(t, now).matches(v)) }),
        },
        _ => false,
    }
}

/// How often an info occurs, who said it last and when, and what kind of value it has.
#[derive(Default)]
struct Use {
    count: u64,
    last: (i64, u32),
    sort: Option<&'static str>,
}

fn sort_of(v: &Value) -> &'static str {
    match v {
        Value::Text(_) => "text",
        Value::Number(_) | Value::Amount(..) => "number",
        Value::Flag(_) => "yes-no",
        Value::Time(..) | Value::Between(..) => "time",
        Value::Duration(_) => "duration",
        Value::Color(_) => "color",
        Value::File(..) => "file",
        Value::Item(..) => "item",
        Value::Json(_) => "json",
    }
}

/// What a search for infos says about where to look: which kinds of things, and how far from them.
fn where_from(q: &Query) -> (Vec<String>, u32) {
    let (mut of, mut depth) = (vec![], 1);
    let mut open = vec![q];
    while let Some(q) = open.pop() {
        match q {
            Query::All(l) => open.extend(l),
            Query::Key { key, tests } if key_stem(key) == "of" => {
                of.extend(tests.iter().filter_map(|t| if let Test::Like(p) = t { p.plain().map(kind_stem) } else { None }))
            }
            Query::Key { key, tests } if key_stem(key) == "depth" => {
                let n = |s: &str| s.trim().parse::<u32>().unwrap_or(1);
                depth = tests.iter().fold(depth, |d, t| {
                    d.max(match t {
                        Test::Compare(Op::Less, s) => n(s).saturating_sub(1),
                        Test::Compare(Op::More, s) => n(s) + 1,
                        Test::Compare(_, s) | Test::Between(_, s) => n(s),
                        Test::Like(p) => n(p.plain().unwrap_or("")),
                        _ => 1,
                    })
                });
            }
            _ => {}
        }
    }
    (of, depth.min(4))
}

/// What kinds of things have which infos, and how they are connected with each other.
struct Net {
    /// Each kind as it is written.
    kinds: BTreeMap<String, String>,
    has: BTreeMap<(String, u32), Use>,
    /// With the letter that stands for the relation in a path.
    ties: BTreeMap<(String, &'static str, String), u64>,
}

fn letter(r: Relation) -> &'static str {
    match r {
        Relation::Parent | Relation::Ancestor => "p.",
        Relation::Child | Relation::Descendant => "c.",
        Relation::Sibling => "s.",
        Relation::Relative => "",
    }
}

impl State {
    fn net(&self) -> Net {
        let mut m = Net { kinds: Default::default(), has: Default::default(), ties: Default::default() };
        let kind = |n: u32| -> String {
            match self.items.list[n as usize].of.as_ref().and_then(|o| o.file.1.as_ref()) {
                _ if !self.items.kind_of(n).is_empty() => self.items.kind_of(n).into(),
                Some((_, true)) => "folder".into(),
                Some(_) => "file".into(),
                None => "item".into(),
            }
        };
        for (n, i) in (0..).zip(&self.items.list).filter(|x| x.1.is_there()) {
            let k = kind(n);
            let stem = kind_stem(&k);
            m.kinds.entry(stem.clone()).or_insert(k);
            for key in self.items.keys_of(n) {
                let Some(first) = self.items.values(n, key).next() else { continue };
                let u = m.has.entry((stem.clone(), key)).or_default();
                u.count += 1;
                u.sort = u.sort.or_else(|| Some(sort_of(&self.read(n, key, first))));
                for s in i.info(key).into_iter().flat_map(|x| x.values()) {
                    u.last = u.last.max((s.on.time, s.by));
                }
            }
            for (r, to) in i.tied() {
                let there = |n: &u32| self.items.list[*n as usize].is_there();
                let Some(to) = self.items.by_id.get(&to).map(|n| self.items.real(*n)).filter(there) else { continue };
                let (r, other) = (crate::find::relation(self.items.keys.name(r)), kind_stem(&kind(to)));
                *m.ties.entry((stem.clone(), letter(r), other.clone())).or_default() += 1;
                *m.ties.entry((other, letter(r.back()), stem.clone())).or_default() += 1;
            }
        }
        m
    }
}

/// All infos that things of some kinds have, and those of what they are connected with: `@info of:song depth:<=2`.
fn infos(state: &State, q: &Query) -> Vec<Bundle> {
    struct One {
        depth: usize,
        sort: Option<String>,
        about: Option<&'static str>,
        of: BTreeSet<String>,
        count: u64,
        last: (i64, u32),
    }
    let (of, depth) = where_from(q);
    let m = state.net();
    let mut out: BTreeMap<String, One> = Default::default();
    for root in m.kinds.keys().filter(|k| of.is_empty() || of.contains(k)) {
        // The paths so far, the kinds on the way, and how many ties of that sort there are.
        let mut open: Vec<(String, Vec<&String>, u64)> = vec![(String::new(), vec![root], u64::MAX)];
        for d in 1..=depth as usize {
            let mut next = vec![];
            for (path, way, through) in &open {
                let at = *way.last().unwrap();
                for ((_, key), u) in m.has.range((at.clone(), 0)..=(at.clone(), u32::MAX)) {
                    let name =
                        InfoPath { steps: vec![umodo_formats::infos::Step { relation: Relation::Relative, name: state.items.written[*key as usize].clone() }] };
                    let x = out.entry(format!("{path}{name}")).or_insert_with(|| One {
                        depth: d,
                        sort: u.sort.map(str::to_string),
                        about: None,
                        of: Default::default(),
                        count: 0,
                        last: (0, 0),
                    });
                    x.of.insert(m.kinds[root].clone());
                    x.count += u.count.min(*through);
                    x.last = x.last.max(u.last);
                }
                if out.len() > 20_000 {
                    break;
                }
                for ((a, letter, b), n) in &m.ties {
                    // Not back to where it came from: the songs of a song's album are its siblings.
                    if d < depth as usize && a == at && !way.contains(&b) {
                        next.push((format!("{path}{letter}{}.", m.kinds[b]), way.iter().copied().chain([b]).collect(), *n));
                    }
                }
            }
            open = next;
        }
    }
    if of.is_empty() || of.iter().any(|k| is_disk(k).is_some() || file_kind(k).is_some()) {
        for f in FILE_KEYS.iter().filter(|f| plan::Key::read(f.name).is_some()) {
            let sort = serde_json::to_value(f.kind).ok().and_then(|v| v.as_str().map(str::to_string));
            let x = out.entry(f.name.into()).or_insert_with(|| One { depth: 1, sort: None, about: None, of: Default::default(), count: 0, last: (0, 0) });
            (x.sort, x.about) = (sort, Some(f.about));
            x.of.insert("file".into());
        }
    }
    out.into_iter()
        .map(|(path, x)| {
            let mut more = Map::new();
            let p = InfoPath::read(&path);
            more.insert("title".into(), p.as_ref().and_then(|p| p.steps.last()).map_or(path.clone(), |s| s.name.clone()).into());
            more.insert("path".into(), path.clone().into());
            // How people see it: `↑ Album ~ Year`.
            more.insert("lineage".into(), p.map_or(path.clone(), |p| p.branch()).into());
            more.insert("of".into(), x.of.into_iter().collect());
            more.insert("depth".into(), x.depth.into());
            more.insert("count".into(), x.count.into());
            let mut put = |k: &str, v: Option<String>| v.map(|v| more.insert(k.into(), v.into()));
            put("type", x.sort);
            put("about", x.about.map(str::to_string));
            if x.last.0 > 0 {
                put("by", Some(state.items.people.name(x.last.1).to_string()));
                put("said", Some(utc_text(x.last.0)));
            }
            Bundle { kind: "info".into(), from: Value::Text(path), to: None, of: vec![], more }
        })
        .collect()
}
