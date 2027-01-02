//! What a search has found, in the order and the groups in which somebody wants to see it.
//!
//! Most lists are files in an order that the index knows already, with a few other items in front, and nothing is put in
//! order that nobody looks at. Only groups, several keys and worked-out ones need all results at once.

use crate::ask::Ask;
use crate::bind::State;
use crate::brought::Thing;
use crate::bundle::{Asked, Bundle, bundles, title};
use crate::find::{Say, is_known};
use crate::items::{Id, infos_json};
use crate::see::{Get, Rank, Ref, See, sign};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use seekore::bits::{Bits, Set};
use seekore::disk::Disk;
use seekore::found::{self, Found, Hit};
use seekore::hurry::together;
use seekore::plan::{Key, Plan};
use seekore::seeker;
use serde_json::{Map, Value as Json};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;
use umodo_formats::arrange::{By, Step, What};
use umodo_formats::fold::fold;
use umodo_formats::query::{Query, Search, Twins, natural};
use umodo_formats::time::{Micros, Now, Unit};
use umodo_formats::value::Value;

/// One line of a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// If it is an item.
    pub id: Option<Id>,
    /// What kind of item: "song". Of an info: its key.
    pub kind: String,
    pub title: String,
    /// The infos that were asked for, or all of its own.
    pub infos: Map<String, Json>,
    /// If it is a file or folder on this device.
    pub file: Option<seeker::Row>,
    /// Where it was, or is on another device, if it isn't here. Or what it is a part of.
    pub path: Option<String>,
    /// If it is a part of a file: "page=3".
    pub part: Option<String>,
    /// Its file was on this device, and is gone.
    pub missing: bool,
    /// If an app has brought it: whose it is, and what.
    pub thing: Option<(Arc<str>, Arc<Thing>)>,
}

/// Rows that belong together: all of a year, an album, a size.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Empty for those that have no value.
    pub title: String,
    pub value: Json,
    /// Where the next step begins, if it is a step.
    pub to: Option<Json>,
    /// Its first row, and how many there are.
    pub start: usize,
    pub count: usize,
    pub groups: Vec<Group>,
}

/// Some rows of a result, and all that is about the same moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub total: usize,
    pub rows: Vec<Row>,
    /// Of the whole list, not only of these rows.
    pub groups: Arc<Vec<Group>>,
    /// How wide the bundles are that infos were put in.
    pub step: Option<Step>,
}

/// More levels of groups than this are left out.
const LEVELS: usize = 4;
const NONE: u32 = u32::MAX;

#[derive(Default)]
pub struct Results {
    show: Vec<What>,
    /// Those that stand in front, in their order.
    first: Vec<Ref>,
    /// The files behind them.
    files: Files,
    bundles: Vec<Bundle>,
    groups: Arc<Vec<Group>>,
    step: Option<Step>,
    total: usize,
}

#[derive(Default)]
enum Files {
    #[default]
    None,
    /// As they were found.
    Same,
    Own(Found),
}

/// By something that the index can put files in order by.
pub fn by_index(b: &By) -> Option<found::Sort> {
    use found::By as To;
    let What::Info(p) = &b.what else { return None };
    if !p.is_own() || b.step.is_some() {
        return None;
    }
    let by = match Key::read(&p.steps[0].name)? {
        Key::Name | Key::Stem => To::Name,
        Key::Path => To::Path,
        Key::Ext => To::Ext,
        Key::Size => To::Size,
        Key::Modified => To::Modified,
        Key::Created => To::Created,
        _ => return None,
    };
    Some(found::Sort { by, down: b.down, folders_first: false })
}

/// The keys that come first, and what the index can do behind them.
fn parts(sort: &[By]) -> (&[By], found::Sort) {
    match sort.split_last().and_then(|(l, rest)| Some((rest, by_index(l)?))) {
        Some(x) => x,
        None => (sort, found::Sort::default()),
    }
}

/// Can twins be found by what the index knows?
fn index_twins(s: &Search) -> bool {
    s.twins.as_ref().is_some_and(|t| t.1.iter().all(|k| Key::read(k).is_some()))
}

/// What the disks are searched for if nothing on them matters.
pub fn no_plan() -> Plan {
    Plan::new(&Search { query: Query::Kind(vec!["nothing-on-disk".into()]), ..Default::default() }, &Now::here())
}

/// What the disks are searched for.
pub fn plan(s: &Search, asked: Option<&Asked>, now: &Now) -> Plan {
    let query = asked.map_or_else(|| s.query.clone(), Asked::files);
    let twins = s.twins.clone().filter(|_| asked.is_none() && index_twins(s));
    // Which ones count is only known when all are in their order.
    Plan::new(&Search { query, twins, ..Default::default() }, now)
}

pub fn index_sort(ask: &Ask) -> found::Sort {
    parts(&ask.sort).1
}

/// By name, or what else its title is.
fn by_title(see: &See, l: &mut Vec<Ref>, down: bool) {
    let mut t: Vec<(String, String, Ref)> = together(|| l.par_iter().with_min_len(256).map(|r| (see.title(*r), *r)).map(|(t, r)| (fold(&t), t, r)).collect());
    together(|| t.par_sort_by(|a, b| natural(&a.0, &b.0).then_with(|| (&a.1, a.2).cmp(&(&b.1, b.2)))));
    if down {
        t.reverse();
    }
    *l = t.into_iter().map(|x| x.2).collect();
}

/// The place of a result by one key: of several values the one that comes first.
fn rank(see: &See, r: Ref, g: &Get, by: &By) -> Option<Rank> {
    let l = see.values(r, g).into_iter().filter_map(|v| match &by.step {
        Some(s) => s.of(&v, see.now).map(|x| Rank::of(&x.0, see.now)),
        None => Some(see.rank(r, &by.what, &v)),
    });
    l.reduce(|a, b| if (a.order(&b) == Ordering::Greater) == by.down { a } else { b })
}

/// Puts results in order; those that are the same stay as they were. What has no value stands behind what has one.
fn order(see: &See, l: &mut Vec<Ref>, by: &[By]) {
    if by.is_empty() || l.len() < 2 {
        return;
    }
    let gets: Vec<(Get, &By)> = by.iter().map(|b| (see.get(&b.what), b)).collect();
    let k = by.len();
    let all: &[Ref] = l;
    let ranks: Vec<Option<Rank>> = together(|| all.par_iter().with_min_len(256).flat_map_iter(|r| gets.iter().map(|(g, b)| rank(see, *r, g, b))).collect());
    let mut at: Vec<u32> = (0..l.len() as u32).collect();
    let place = |a: &u32, b: &u32| {
        let (a, b) = (*a as usize * k, *b as usize * k);
        (0..k).fold(Ordering::Equal, |o, i| {
            o.then_with(|| match (&ranks[a + i], &ranks[b + i]) {
                (Some(x), Some(y)) if by[i].down => y.order(x),
                (Some(x), Some(y)) => x.order(y),
                (x, y) => y.is_some().cmp(&x.is_some()),
            })
        })
    };
    together(|| at.par_sort_by(place));
    *l = at.into_iter().map(|i| l[i as usize]).collect();
}

/// The groups of one level: for each result the numbers of those that it is in.
struct Level {
    /// In their order.
    groups: Vec<(Value, Option<Value>)>,
    /// Where the numbers of each result begin.
    at: Vec<u32>,
    of: Vec<u32>,
}

fn level(see: &See, l: &[Ref], by: &By) -> Level {
    type Values = Vec<(String, Rank, Value, Option<Value>)>;
    let get = see.get(&by.what);
    // (Shorter ones can come twice, in the night in which the clocks are set back.)
    let by_days = matches!(by.step, Some(Step::Time(_, u)) if u >= Unit::Day);
    let part = |l: &[Ref]| {
        let (mut known, mut values, mut count, mut of) = (FxHashMap::<String, u32>::default(), Values::new(), vec![], vec![]);
        // Where groups of times begin and end. Working out the group of each of a million files takes a second.
        let mut spans: BTreeMap<Micros, (Micros, u32)> = Default::default();
        for r in l {
            let before = of.len();
            let time = if by_days { see.moment(*r, &get) } else { None };
            if let Some((_, (_, n))) = time.and_then(|t| spans.range(..=t).next_back().filter(|s| t < s.1.0)) {
                of.push(*n);
                count.push(1);
                continue;
            }
            for v in see.values(*r, &get) {
                let (a, b) = match &by.step {
                    Some(s) => s.of(&v, see.now).unwrap_or((v, None)),
                    None => (v, None),
                };
                let s = sign(&a);
                let n = *known.entry(s.clone()).or_insert_with(|| {
                    let place = if by.step.is_some() { Rank::of(&a, see.now) } else { see.rank(*r, &by.what, &a) };
                    values.push((s, place, a, b));
                    values.len() as u32 - 1
                });
                if !of[before..].contains(&n) {
                    of.push(n);
                }
            }
            count.push((of.len() - before) as u32);
            if let (Some(_), [n]) = (time, &of[before..]) {
                let (_, _, a, b) = &values[*n as usize];
                let begin = |v: &Value| v.span(&see.now.zone).map(|s| s.from);
                if let (Some(a), Some(b)) = (begin(a), b.as_ref().and_then(begin)) {
                    spans.insert(a, (b, *n));
                }
            }
        }
        (values, count, of)
    };
    let parts: Vec<(Values, Vec<u32>, Vec<u32>)> = together(|| l.par_chunks(4096).map(part).collect());
    // The same groups in all parts.
    let mut known: FxHashMap<String, u32> = Default::default();
    let mut groups: Vec<(Rank, Value, Option<Value>)> = vec![];
    let (mut at, mut of) = (vec![0u32], vec![]);
    for (values, count, l) in parts {
        let nr: Vec<u32> = values
            .into_iter()
            .map(|(s, place, a, b)| {
                *known.entry(s).or_insert_with(|| {
                    groups.push((place, a, b));
                    groups.len() as u32 - 1
                })
            })
            .collect();
        of.extend(l.into_iter().map(|n| nr[n as usize]));
        for c in count {
            at.push(at.last().unwrap() + c);
        }
    }
    let mut sorted: Vec<u32> = (0..groups.len() as u32).collect();
    sorted.sort_by(|a, b| {
        let o = groups[*a as usize].0.order(&groups[*b as usize].0);
        if by.down { o.reverse() } else { o }
    });
    let mut place = vec![0; groups.len()];
    sorted.iter().enumerate().for_each(|(i, n)| place[*n as usize] = i as u32);
    of.iter_mut().for_each(|n| *n = place[*n as usize]);
    let mut groups: Vec<Option<(Value, Option<Value>)>> = groups.into_iter().map(|g| Some((g.1, g.2))).collect();
    Level { groups: sorted.into_iter().map(|n| groups[n as usize].take().unwrap()).collect(), at, of }
}

/// Puts results into groups, and says where each of them is. What has several values is in several of them.
fn grouped(see: &See, l: Vec<Ref>, by: &[By]) -> (Vec<Ref>, Vec<Group>) {
    let by = &by[..by.len().min(LEVELS)];
    if by.is_empty() {
        return (l, vec![]);
    }
    let levels: Vec<Level> = by.iter().map(|b| level(see, &l, b)).collect();
    // One with two genres of three decades is in six groups.
    let each = |i: usize| {
        let of: [&[u32]; LEVELS] = std::array::from_fn(|n| match levels.get(n).map(|v| &v.of[v.at[i] as usize..v.at[i + 1] as usize]) {
            None => &[0][..],
            Some([]) => &[NONE],
            Some(l) => l,
        });
        (0..of.iter().map(|l| l.len()).product()).map(move |mut c| {
            let k = of.map(|l| {
                let g = l[c % l.len()];
                c /= l.len();
                g
            });
            (k, i as u32)
        })
    };
    let mut all: Vec<([u32; LEVELS], u32)> = together(|| (0..l.len()).into_par_iter().with_min_len(4096).flat_map_iter(each).collect());
    together(|| all.par_sort_unstable());
    fn make(all: &[([u32; LEVELS], u32)], start: usize, n: usize, levels: &[Level]) -> Vec<Group> {
        let Some(l) = levels.get(n) else { return vec![] };
        let mut out = vec![];
        let mut at = 0;
        while at < all.len() {
            let g = all[at].0[n];
            let len = all[at..].partition_point(|x| x.0[n] == g);
            let (from, to) = l.groups.get(g as usize).map_or((None, None), |x| (Some(&x.0), x.1.as_ref()));
            out.push(Group {
                title: from.map_or(String::new(), |f| title(f, to)),
                value: from.map_or(Json::Null, Value::write),
                to: to.map(Value::write),
                start: start + at,
                count: len,
                groups: make(&all[at..at + len], start + at, n + 1, levels),
            });
            at += len;
        }
        out
    }
    let groups = make(&all, 0, 0, &levels);
    (all.into_iter().map(|x| l[x.1 as usize]).collect(), groups)
}

/// Those that share the values of these infos with others, or don't. What lacks one of them has no twins and is left out.
fn twins(see: &See, l: Vec<Ref>, how: Twins, keys: &[String]) -> Vec<Ref> {
    let gets: Vec<Get> = keys.iter().filter_map(|k| What::read(k).ok()).map(|w| see.get(&w)).collect();
    let of = |r: &Ref| {
        let one = |g: &Get| {
            let mut v: Vec<String> = see.values(*r, g).iter().map(sign).collect();
            v.sort();
            (!v.is_empty()).then(|| v.join("\u{1}"))
        };
        gets.iter().map(one).collect::<Option<Vec<_>>>().map(|l| l.join("\u{2}"))
    };
    let signs: Vec<Option<String>> = together(|| l.par_iter().with_min_len(256).map(of).collect());
    let mut count: FxHashMap<&str, u32> = Default::default();
    signs.iter().flatten().for_each(|s| *count.entry(s).or_default() += 1);
    let mut seen: FxHashSet<&str> = Default::default();
    l.iter()
        .zip(&signs)
        .filter(|(_, s)| {
            s.as_deref().is_some_and(|s| match how {
                Twins::Dupe => count[s] > 1,
                Twins::Unique => count[s] == 1,
                Twins::Distinct => seen.insert(s),
            })
        })
        .map(|x| *x.0)
        .collect()
}

impl State {
    /// Items that aren't files on this device and fit.
    fn own(&self, s: &Search, now: &Now, disks: &[&Disk]) -> Vec<Ref> {
        let w = self.want(&s.query, now);
        // Files that aren't here only come up when it is about what is said, not in every search for a name.
        let said = w.asks_items();
        let here = |n: u32| {
            let p = self.placed(n);
            p.stamp != 0 && disks.iter().any(|d| d.stamp == p.stamp)
        };
        let only = |n: u32| (!here(n) || self.is_part(n)) && (said || self.items.list[n as usize].of.as_ref().is_none_or(|o| o.file.1.is_none()));
        self.some_items(&w, now, disks, only).iter().map(Ref::item).collect()
    }
}

impl Results {
    /// Puts together what the disks have found (see [`plan`]) and what else fits. The items must not be held when this is
    /// called.
    pub fn make(ask: &Ask, s: &Search, say: &Say, disks: &[&Disk], found: &Found, now: &Now) -> Results {
        let count = s.count.unwrap_or(usize::MAX);
        let asked = say.state().infos_asked(&s.query);
        let show = ask.show.clone();
        if let Some(a) = asked {
            let (bundles, step) = bundles(say, &a, s, disks, now);
            let state = say.state();
            let see = See { state: &state, disks, now, bundles: &bundles };
            let mut l: Vec<Ref> = (0..bundles.len()).map(Ref::bundle).collect();
            order(&see, &mut l, &ask.sort);
            l.truncate(count);
            let (first, groups) = grouped(&see, l, &ask.group);
            return Results { show, total: first.len(), first, files: Files::None, groups: groups.into(), bundles, step: Some(step) };
        }
        let state = say.state();
        let see = See { state: &state, disks, now, bundles: &[] };
        let (lead, base) = parts(&ask.sort);
        let by_infos = s.twins.is_some() && !index_twins(s);
        // What isn't here has no size or name of a file, and so no twins of that sort.
        let mut own = if s.twins.is_some() && !by_infos { vec![] } else { state.own(s, now, disks) };
        by_title(&see, &mut own, base.by == found::By::Name && base.down);
        if base.by != found::By::Name {
            order(&see, &mut own, &ask.sort[lead.len()..]);
        }
        let mut out = Results { show, ..Default::default() };
        let quick = ask.group.is_empty() && !by_infos;
        if quick && lead.is_empty() {
            (out.first, out.files) = (own, Files::Same);
        } else if let Some((first, rest)) = quick.then(|| in_front(&see, &own, found, &ask.sort, lead.len())).flatten() {
            (out.first, out.files) = (first, rest.map_or(Files::Same, Files::Own));
        } else {
            // All of them, in the order of the last key.
            let files = found.rows(disks, 0..found.total).unwrap_or_default();
            let mut l: Vec<Ref> = own.into_iter().chain(files.into_iter().map(Ref::file)).collect();
            order(&see, &mut l, lead);
            if by_infos {
                let (how, keys) = s.twins.as_ref().unwrap();
                l = twins(&see, l, *how, keys);
            }
            l.truncate(count);
            let (l, groups) = grouped(&see, l, &ask.group);
            (out.first, out.groups) = (l, groups.into());
        }
        let files = match &out.files {
            Files::None => 0,
            Files::Same => found.total,
            Files::Own(f) => f.total,
        };
        out.total = (out.first.len() + files).min(count);
        out
    }

    /// These rows of the list, and what else there is to know; `open` is what it was made from. None if a disk was tidied
    /// since: search again.
    pub fn page(&self, state: &State, disks: &[&Disk], open: Option<&Found>, rows: Range<usize>) -> Option<Page> {
        let now = Now::here();
        let see = See { state, disks, now: &now, bundles: &self.bundles };
        let show: Vec<(String, Get)> = self.show.iter().map(|w| (w.to_string(), see.get(w))).collect();
        let rows = rows.start.min(self.total)..rows.end.min(self.total);
        let n = self.first.len();
        let mut l: Vec<Ref> = self.first[rows.start.min(n)..rows.end.min(n)].to_vec();
        if rows.end > n {
            let files = match &self.files {
                Files::Own(f) => Some(f),
                _ => open,
            };
            l.extend(files?.rows(disks, rows.start.max(n) - n..rows.end - n)?.into_iter().map(Ref::file));
        }
        let rows = l.into_iter().map(|r| see.row(r, &show)).collect();
        Some(Page { total: self.total, rows, groups: self.groups.clone(), step: self.step.filter(|s| *s != Step::Each) })
    }
}

/// What the values of an info add up to, or how they are spread, is worked out from these.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Numbers {
    pub all: Vec<f64>,
    /// How many results have a value at all, of whatever sort.
    pub have: usize,
}

impl Results {
    /// The values of this info that are numbers, without making a row of each result. `sum`: they are only added up; then they can be
    /// fewer, and the size of what is in a folder that was found too isn't among them. None if a disk was tidied since.
    pub fn numbers(&self, state: &State, disks: &[&Disk], open: &Found, what: &What, sum: bool) -> Option<Numbers> {
        let now = Now::here();
        let see = See { state, disks, now: &now, bundles: &self.bundles };
        let get = see.get(what);
        let files = match &self.files {
            Files::None => None,
            Files::Same => Some(open),
            Files::Own(f) => Some(f),
        };
        // Somebody may have asked for so many and no more.
        let first = &self.first[..self.first.len().min(self.total)];
        let mut on = files.map_or(Some(Cow::Owned(vec![Set::Few(vec![]); disks.len()])), |f| f.first(disks, self.total - first.len()))?;
        // What has several values is in several groups, but there is only one of it.
        if first.iter().any(|r| r.hit().is_some()) {
            let mut l: Vec<Bits> = disks.iter().map(|d| Bits::none(d.len())).collect();
            on.iter().zip(&mut l).for_each(|(on, l)| on.iter().for_each(|e| l.set(e)));
            first.iter().filter_map(|r| r.hit()).for_each(|h| l[h.disk].set(h.entry));
            on = l.into_iter().map(Set::from).collect();
        }
        let mut all: Vec<Ref> = first.iter().copied().filter(|r| r.hit().is_none()).collect();
        let size = matches!(what, What::Info(p) if p.is_own() && Key::read(&p.steps[0].name) == Some(Key::Size));
        let mut out = Numbers::default();
        if size && sum {
            out.all = disks.iter().zip(on.iter()).map(|(d, l)| d.size_of(l) as f64).collect();
            out.have = on.iter().map(Set::count).sum();
        } else if let Some(l) = only_items(&see, what) {
            all.extend(l.into_iter().map(|n| see.of(n)).filter(|r| r.hit().is_some_and(|h| on[h.disk].get(h.entry))));
        } else {
            for (disk, l) in on.iter().enumerate() {
                let values = |entry| if size { vec![Value::Number(disks[disk].size(entry) as f64)] } else { see.values(Ref::file(Hit { disk, entry }), &get) };
                out = out.and(together(|| l.par().fold(Numbers::default, |n, e| n.with(values(e))).reduce(Numbers::default, Numbers::and)));
            }
        }
        all.sort_unstable();
        all.dedup();
        Some(out.and(together(|| {
            all.par_iter().with_min_len(256).fold(Numbers::default, |n, r| n.with(see.values(*r, &get))).reduce(Numbers::default, Numbers::and)
        })))
    }
}

impl Numbers {
    fn with(mut self, l: Vec<Value>) -> Numbers {
        self.have += usize::from(!l.is_empty());
        self.all.extend(l.iter().filter_map(Value::summand));
        self
    }

    fn and(mut self, mut o: Numbers) -> Numbers {
        if self.all.len() < o.all.len() {
            std::mem::swap(&mut self, &mut o);
        }
        self.all.append(&mut o.all);
        self.have += o.have;
        self
    }
}

/// `open` is always what it was made from.
impl Results {
    pub fn total(&self) -> usize {
        self.total
    }

    pub fn groups(&self) -> Arc<Vec<Group>> {
        self.groups.clone()
    }

    /// The files behind those that stand in front.
    fn rest<'a>(&'a self, open: &'a Found) -> Option<&'a Found> {
        match &self.files {
            Files::None => None,
            Files::Same => Some(open),
            Files::Own(f) => Some(f),
        }
    }

    /// In which row this is.
    pub fn place(&self, disks: &[&Disk], open: &Found, r: Ref) -> Option<usize> {
        if let Some(i) = self.first.iter().position(|x| *x == r) {
            return Some(i);
        }
        Some(self.first.len() + self.rest(open)?.row_of(disks, r.hit()?)?).filter(|i| *i < self.total)
    }

    /// Puts so many rows in their order. Nobody has to wait for these afterwards.
    pub(crate) fn begin(&self, disks: &[&Disk], open: &Found, rows: usize) {
        if let Some(f) = self.rest(open) {
            f.rows(disks, 0..rows.saturating_sub(self.first.len()));
        }
    }

    /// Are these rows there at once?
    pub(crate) fn is_ready(&self, open: &Found, rows: Range<usize>) -> bool {
        let (n, to) = (self.first.len(), rows.end.min(self.total));
        self.rest(open).is_none_or(|f| f.is_ready(rows.start.max(n) - n..to.max(n) - n))
    }

    /// Puts all rows in their order. Whoever asks for the first ones meanwhile needn't wait.
    pub(crate) fn order_all(&self, disks: &[&Disk], open: &Found) {
        if let Some(f) = self.rest(open) {
            f.order_all(disks);
        }
    }
}

/// The items that have an info of which only they can have one, because somebody said it: of a million files, these are few. None:
/// it is known about all files, or worked out.
fn only_items(see: &See, w: &What) -> Option<Vec<u32>> {
    let What::Info(p) = w else { return None };
    let k = see.state.key(&p.steps[0].name);
    if !p.is_own() || k.file.is_some() || is_known(&k.stem) || see.way(p).is_kind() {
        return None;
    }
    let mut l = see.state.having(&k);
    l.retain(|n| see.state.items.list[*n as usize].is_there());
    Some(l)
}

/// If it is sorted by infos first: those that have them, in their order, then the other items; and the other files, which
/// the index can put in order by itself. None: this can't be done without looking at everything.
fn in_front(see: &See, own: &[Ref], found: &Found, sort: &[By], lead: usize) -> Option<(Vec<Ref>, Option<Found>)> {
    let mut l: Vec<u32> = vec![];
    for b in &sort[..lead] {
        l.extend(only_items(see, &b.what)?);
    }
    l.sort_unstable();
    l.dedup();
    let gets: Vec<Get> = sort[..lead].iter().map(|b| see.get(&b.what)).collect();
    let here: FxHashSet<Ref> = own.iter().copied().collect();
    let is_here = |r: &Ref| match r.hit() {
        Some(h) => found.on[h.disk].get(h.entry),
        None => here.contains(r),
    };
    let has = |r: &Ref| gets.iter().any(|g| !see.values(*r, g).is_empty());
    let mut front: Vec<Ref> = together(|| l.into_par_iter().with_min_len(256).map(|n| see.of(n)).filter(is_here).filter(has).collect());
    front.sort_unstable();
    front.dedup();
    by_title(see, &mut front, false);
    order(see, &mut front, sort);
    let taken: FxHashSet<Ref> = front.iter().copied().collect();
    let rest = front.iter().any(|r| r.hit().is_some()).then(|| {
        let mut f = found.copy();
        front.iter().filter_map(|r| r.hit()).for_each(|h| f.on[h.disk].clear(h.entry));
        f.changed(None);
        f
    });
    front.extend(own.iter().filter(|r| !taken.contains(r)));
    Some((front, rest))
}

impl See<'_> {
    /// A result as a line of a list, with these infos, or with all of its own.
    pub fn row(&self, r: Ref, show: &[(String, Get)]) -> Row {
        let mut row = self.whole_row(r, show);
        if show.is_empty() {
            row.infos.retain(|k, _| !crate::facts::is_long(k));
        }
        row
    }

    /// The same with those infos too that are left out in lists because they are long.
    pub fn whole_row(&self, r: Ref, show: &[(String, Get)]) -> Row {
        let mut row = Row { title: self.title(r), ..Default::default() };
        if let Some(b) = r.is_bundle() {
            row.kind = self.bundles[b].kind.clone();
            row.infos = self.bundles[b].infos();
        }
        if let Some(n) = self.item(r) {
            let i = &self.state.items.list[n as usize];
            (row.id, row.kind) = (Some(i.id), self.state.items.kind_of(n).into());
            row.infos = infos_json(&self.state.items, n);
            row.thing = self.state.thing_of(n).cloned();
            if r.hit().is_none() {
                (row.path, row.missing) = (self.state.path_of(n), self.state.is_missing(n));
                row.part = i.of.as_ref().and_then(|o| o.part.1.clone());
            }
        }
        row.file = r.hit().map(|h| seeker::Row::of(self.disks[h.disk], h));
        if !show.is_empty() {
            row.infos = show.iter().filter_map(|(k, g)| Some((k.clone(), See::json(&self.values(r, g))?))).collect();
        }
        row
    }
}
