//! The rows of trees: folders, tags or contexts with what is in those that are open, or nothing but what was found, below the
//! folders that it is in.
//!
//! Nothing here goes through all folders that there are: there can be hundreds of thousands. What is open is read, as much of it
//! as somebody can look at, and what was found already knows where it is.

use crate::explorer::Explorer;
use crate::source::{Ask, Source, Tree, is_in, places};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};
use umodo_formats::query::natural;
use umodo_formats::time::Now;
use umodo_sdk::busy;
use umodo_sdk::explore::{Fold, Item};

/// At first, so many things of one folder are shown, so many of those that were found, and so many rows in all, out of so many
/// folders. A click on the last row shows more.
const THINGS: usize = 1000;
const HITS: usize = 3000;
const ROWS: usize = 20_000;
const LOOKED: usize = 4000;

/// What a row of a tree stands for.
#[derive(Clone, Debug)]
pub(crate) enum Leaf {
    Fold(Fold),
    Item(Box<Item>),
    /// There is more here than is shown: so many things, or 0 if nobody has counted them.
    More(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub depth: usize,
    pub leaf: Leaf,
    pub open: bool,
    /// Something is in it.
    pub arrow: bool,
}

impl Row {
    fn thing(depth: usize, i: Item) -> Row {
        Row { depth, open: false, arrow: false, leaf: Leaf::Item(Box::new(i)) }
    }
    pub fn more(depth: usize, n: usize) -> Row {
        Row { depth, open: false, arrow: false, leaf: Leaf::More(n) }
    }
    pub fn item(&self) -> Option<&Item> {
        match &self.leaf { Leaf::Item(i) => Some(i), _ => None }
    }
    pub fn fold(&self) -> Option<&Fold> {
        match &self.leaf { Leaf::Fold(f) => Some(f), _ => None }
    }
    /// What it is known by while rows come and go.
    pub fn key(&self) -> String {
        match &self.leaf { Leaf::Item(i) => crate::mini::key_of(i), Leaf::Fold(f) => f.path.clone(), Leaf::More(_) => String::new() }
    }
}

/// All that a path is in.
fn up(path: &str) -> impl Iterator<Item = &str> {
    path.char_indices().filter(|c| c.1 == '/' && c.0 > 0).map(|c| &path[..c.0])
}

/// The same, for whoever opens the way to a place.
pub(crate) fn way_to(path: &str) -> Vec<String> {
    up(path).map(String::from).collect()
}

/// What a source made, which part of it alone is shown, and the rows of it.
pub(crate) type Outlined = (Rc<Vec<crate::source::Branch>>, Option<String>, Rc<Vec<Row>>);

/// Rows, as long as nothing has changed that they are made of.
pub(crate) struct Kept<K> {
    of: Option<(K, u64)>,
    rows: Rc<Vec<Row>>,
    made: Option<Instant>,
    took: Duration,
}

impl<K> Default for Kept<K> {
    fn default() -> Self {
        Kept { of: None, rows: Default::default(), made: None, took: Duration::ZERO }
    }
}

impl<K: PartialEq> Kept<K> {
    /// None: they have to be made. `mark`: another number when things have changed by themselves. That can go on all the time, and
    /// rows that take long aren't made for each of them: it takes no more than a thirtieth of the time.
    pub fn get(&self, of: &K, mark: u64, ctx: &egui::Context) -> Option<Rc<Vec<Row>>> {
        let (_, last) = self.of.as_ref().filter(|o| o.0 == *of)?;
        if *last != mark {
            let wait = if self.took < Duration::from_millis(10) { Duration::ZERO } else { (self.took * 30).min(Duration::from_secs(10)) };
            let left = wait.saturating_sub(self.made?.elapsed());
            if left.is_zero() {
                return None;
            }
            ctx.request_repaint_after(left);
        }
        Some(self.rows.clone())
    }

    /// `since`: when somebody began to make them.
    pub fn keep(&mut self, of: K, mark: u64, since: Instant, rows: Vec<Row>) -> Rc<Vec<Row>> {
        *self = Kept { of: Some((of, mark)), rows: Rc::new(rows), made: Some(Instant::now()), took: since.elapsed() };
        self.rows.clone()
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
}

/// The places that are shown, and what the source keeps to hear of changes in them.
#[derive(Default)]
pub(crate) struct Follows {
    at: (Tree, Vec<String>),
    hears: Option<Box<dyn Fn() -> bool>>,
}

impl Follows {
    /// True: the source looks at other places from now on. What was read of them before that can be different by now.
    fn look_at(&mut self, s: &mut dyn Source, tree: Tree, l: Vec<String>) -> bool {
        let at = (tree, l);
        if self.at == at && self.hears.as_ref().is_some_and(|h| h()) {
            return false;
        }
        self.hears = s.follow(tree, &at.1);
        self.at = at;
        self.hears.is_some()
    }
}

/// A tree that grows out of its folders.
struct Growth<'a> {
    /// Which one, and what the things in it have to be like.
    ask: Ask,
    /// What is in the folders is shown too, also what is in none of them, and before the folders beside it.
    items: bool,
    loose: bool,
    first: bool,
    /// So many times as much as at first.
    more: usize,
    /// Whether a folder is open that lies so deep.
    open: &'a dyn Fn(&str, usize) -> bool,
}

impl Growth<'_> {
    /// What is in a place. `follows` hears of changes in it from then on.
    fn rows(&self, s: &mut dyn Source, at: &str, follows: &mut Follows, now: &Now) -> Vec<Row> {
        let mut out = vec![];
        // Once more if something may have happened before anybody heard of it. The same places are open then.
        for _ in 0..3 {
            out.clear();
            let mut seen = vec![];
            self.go(s, at, 0, now, &mut out, &mut seen);
            if self.is_full(&out, &seen) {
                out.push(Row::more(0, 0));
            }
            if busy::is_over() || !follows.look_at(s, self.ask.tree, seen) {
                break;
            }
        }
        out
    }

    /// It counts what was done for the rows too: thousands of folders with nothing in them make few of them, and take as long.
    fn is_full(&self, out: &[Row], seen: &[String]) -> bool {
        out.len() >= ROWS * self.more || seen.len() >= LOOKED * self.more || busy::is_over()
    }

    /// Folders first, unless things are to come before them.
    fn go(&self, s: &mut dyn Source, at: &str, depth: usize, now: &Now, out: &mut Vec<Row>, seen: &mut Vec<String>) {
        seen.push(at.into());
        let things = |s: &mut dyn Source, out: &mut Vec<Row>, seen: &[String]| {
            if !self.items || at.is_empty() && !self.loose || self.is_full(out, seen) {
                return;
            }
            let (l, rest) = s.right_in(&Ask { at: at.into(), ..self.ask.clone() }, THINGS * self.more, now);
            out.extend(l.into_iter().map(|i| Row::thing(depth, i)));
            if rest > 0 {
                out.push(Row::more(depth, rest));
            }
        };
        if self.first {
            things(s, out, seen);
        }
        for f in s.below(self.ask.tree, at) {
            if self.is_full(out, seen) {
                return;
            }
            let arrow = f.deeper || self.items && f.count != Some(0);
            let open = arrow && depth < 40 && (self.open)(&f.path, depth);
            let path = f.path.clone();
            out.push(Row { depth, open, arrow, leaf: Leaf::Fold(f) });
            if open {
                self.go(s, &path, depth + 1, now, out, seen);
            }
        }
        if !self.first {
            things(s, out, seen);
        }
    }
}

/// What the numbers beside folders say: how much is in them, how many hits are below them, or nothing.
#[derive(Clone, Copy, PartialEq)]
enum Count {
    All,
    Hits,
    No,
}

/// What the tree of hits is like.
struct Shape<'a> {
    tree: Tree,
    /// Everything is in this place.
    at: &'a str,
    /// Folders that somebody has closed.
    shut: &'a HashSet<String>,
    /// Things come before the folders beside them.
    first: bool,
    count: Count,
}

/// What was found, as a tree: everything below the folders that it is in, and no other folders.
#[derive(Default)]
struct Hits {
    folds: BTreeMap<String, Fold>,
    inside: BTreeMap<String, Vec<Item>>,
}

impl Hits {
    /// `loose`: what is in none of the folders stands beside them.
    fn add(&mut self, i: Item, tree: Tree, at: &str, loose: bool) {
        // Folders of a disk are things too, and known by their paths.
        if i.folder && tree == Tree::Folders {
            self.folds.insert(i.id.clone(), Fold { path: i.id, title: i.title, icon: i.icon, hue: i.hue, count: None, deeper: true });
            return;
        }
        let mut l = places(&i, tree);
        l.retain(|p| tree == Tree::Folders || at.is_empty() || is_in(p, at, None));
        if l.is_empty() && loose {
            l.push(String::new());
        }
        for p in l {
            self.inside.entry(p).or_default().push(i.clone());
        }
    }

    fn rows(&self, s: &mut dyn Source, how: &Shape) -> Vec<Row> {
        let (tree, at) = (how.tree, how.at);
        // Above these, nothing is shown: the place that was searched, or the nearest of those that the tree begins with.
        let tops = if at.is_empty() { s.below(tree, "") } else { vec![] };
        let parts = |p: &str| p.split('/').count();
        let deep = if at.is_empty() { 0 } else { parts(at.trim_end_matches('/')) };
        let mut all: HashSet<&str> = HashSet::new();
        for p in self.folds.keys().chain(self.inside.keys()).map(String::as_str).filter(|p| !p.is_empty()) {
            let top = tops.iter().filter(|t| is_in(p, &t.path, None)).map(|t| t.path.len()).max().unwrap_or(0);
            all.extend(up(p).chain([p]).filter(|u| u.len() >= top && parts(u) > deep));
        }
        let above = |p: &str| p.rsplit_once('/').map_or(String::new(), |x| x.0.to_string());
        // Folders that aren't on a disk can look like something.
        let mut known: HashMap<String, Fold> = tops.iter().map(|f| (f.path.clone(), f.clone())).collect();
        if !is_on_disk(tree, s) {
            let parents: HashSet<String> = all.iter().map(|p| above(p)).filter(|p| !p.is_empty()).collect();
            parents.iter().take(200).for_each(|p| known.extend(s.below(tree, p).into_iter().map(|f| (f.path.clone(), f))));
        }
        // How many hits are below each: things that have several tags are in each of them.
        let mut hits: HashMap<&str, usize> = HashMap::new();
        if how.count == Count::Hits {
            self.inside.iter().for_each(|(p, l)| up(p).chain([p.as_str()]).for_each(|u| *hits.entry(u).or_default() += l.len()));
            self.folds.keys().for_each(|p| up(p).for_each(|u| *hits.entry(u).or_default() += 1));
        }
        let mut below: HashMap<String, Vec<Fold>> = HashMap::new();
        for p in all {
            let mut f = self.folds.get(p).or(known.get(p)).cloned().unwrap_or_else(|| Fold { path: p.into(), title: p.rsplit('/').next().unwrap_or(p).into(), icon: tree.icon().into(), ..Default::default() });
            if how.count != Count::All {
                f.count = hits.get(p).copied();
            }
            let u = if tops.iter().any(|t| t.path == p) { String::new() } else { above(p) };
            below.entry(if parts(&u) > deep { u } else { String::new() }).or_default().push(f);
        }
        let place = |f: &Fold| tops.iter().position(|t| t.path == f.path).unwrap_or(usize::MAX);
        below.values_mut().for_each(|l| l.sort_by(|a, b| place(a).cmp(&place(b)).then_with(|| natural(&a.title.to_lowercase(), &b.title.to_lowercase()))));
        let mut things: HashMap<&str, Vec<&Item>> = HashMap::new();
        for (p, l) in &self.inside {
            things.entry(if parts(p) > deep { p } else { "" }).or_default().extend(l);
        }
        let mut out = vec![];
        Tied { how, below, things }.go("", 0, &mut out);
        out
    }
}

/// The folders and the things in each place.
struct Tied<'a> {
    how: &'a Shape<'a>,
    below: HashMap<String, Vec<Fold>>,
    things: HashMap<&'a str, Vec<&'a Item>>,
}

impl Tied<'_> {
    fn go(&self, at: &str, depth: usize, out: &mut Vec<Row>) {
        let things = || self.things.get(at).into_iter().flatten().map(|i| Row::thing(depth, (*i).clone()));
        if self.how.first {
            out.extend(things());
        }
        for f in self.below.get(at).into_iter().flatten() {
            let arrow = self.below.contains_key(&f.path) || self.things.contains_key(f.path.as_str());
            let open = arrow && !self.how.shut.contains(&f.path);
            out.push(Row { depth, open, arrow, leaf: Leaf::Fold(f.clone()) });
            if open {
                self.go(&f.path, depth + 1, out);
            }
        }
        if !self.how.first {
            out.extend(things());
        }
    }
}

/// Whether the folders are those of the disks: files have an index, and don't have to be looked through folder by folder.
fn is_on_disk(tree: Tree, s: &dyn Source) -> bool {
    tree == Tree::Folders && s.kinds().iter().any(|k| k.name == "folder")
}

// ---- The view.

/// What the rows of the view are made of: what is asked for, how many levels are open at first, whether things come first, which part
/// alone is shown, and how often somebody has opened or closed something.
#[derive(PartialEq)]
struct Of {
    ask: Ask,
    levels: usize,
    first: bool,
    solo: Option<String>,
    turn: u64,
}

/// The rows of a view that is a tree.
#[derive(Default)]
pub(crate) struct Grown {
    kept: Kept<Of>,
    follows: Follows,
    /// Folders that somebody has closed while only what was found is shown. The others are open then.
    shut: HashSet<String>,
    turn: u64,
    /// So many times as much as at first is shown.
    more: usize,
}

impl Grown {
    /// Something else is asked for.
    pub fn anew(&mut self) {
        self.shut.clear();
        self.more = 1;
    }
}

impl Explorer {
    /// Whether only some of the things are looked for.
    fn is_searching(&self) -> bool {
        !self.ask.find.trim().is_empty() || self.active_filters() > 0
    }

    /// The rows of the view: the folders below the place that is shown, and the things in those that are open.
    pub(crate) fn tree_rows(&mut self, ctx: &egui::Context, now: &Now) -> Rc<Vec<Row>> {
        let (ask, on) = (self.full_ask(), self.packs_on());
        let solo = self.mini.as_ref().and_then(|m| m.solo.clone());
        if let Some(l) = self.source.outline(&ask, &on, &self.open_folds, now) {
            // As long as nothing changes, they aren't made again.
            if let Some(o) = &self.outlined && Rc::ptr_eq(&o.0, &l) && o.1 == solo {
                return o.2.clone();
            }
            let rows = l.iter().map(|b| Row { depth: b.depth, open: b.open == Some(true), arrow: b.open.is_some(), leaf: Leaf::Item(Box::new(b.item.clone())) }).collect();
            let rows = Rc::new(self.soloed(rows));
            self.outlined = Some((l, self.mini.as_ref().and_then(|m| m.solo.clone()), rows.clone()));
            return rows;
        }
        let o = self.opts();
        let mut of = Of { ask, levels: o.num("open") as usize, first: o.is("single", "first"), solo, turn: self.grown.turn };
        if let Some(l) = self.grown.kept.get(&of, self.finds, ctx) {
            return l;
        }
        let since = Instant::now();
        let rows = if self.is_searching() { self.hit_rows(of.first) } else { self.grown_rows(&of, now) };
        let rows = self.soloed(rows);
        of.solo = self.mini.as_ref().and_then(|m| m.solo.clone());
        self.grown.kept.keep(of, self.finds, since, rows)
    }

    /// Everything that there is, in folders that are open or closed.
    fn grown_rows(&mut self, of: &Of, now: &Now) -> Vec<Row> {
        let levels = if of.levels >= 10 { usize::MAX } else { of.levels };
        let opened = &self.open_folds;
        let g = Growth { ask: of.ask.clone(), items: true, loose: true, first: of.first, more: self.grown.more.max(1), open: &|p, depth| (depth < levels) != opened.contains(p) };
        g.rows(&mut *self.source, &of.ask.at, &mut self.grown.follows, now)
    }

    /// What was found: nobody searches once more for it.
    fn hit_rows(&mut self, first: bool) -> Vec<Row> {
        self.grown.follows = Default::default();
        let Some(f) = self.found.clone() else { return vec![] };
        let (tree, total, most) = (self.ask.tree, f.total(), HITS * self.grown.more.max(1));
        let mut h = Hits::default();
        f.rows(0..most).into_iter().for_each(|i| h.add(i, tree, &self.ask.at, true));
        let count = if total <= most { Count::Hits } else { Count::No };
        let mut out = h.rows(&mut *self.source, &Shape { tree, at: &self.ask.at, shut: &self.grown.shut, first, count });
        if total > most {
            out.push(Row::more(0, total - most));
        }
        out
    }

    /// Opens what is closed, or closes what is open.
    pub(crate) fn turn_fold(&mut self, key: String) {
        let of_hits = self.source.packs().is_empty() && self.is_searching();
        let l = if of_hits { &mut self.grown.shut } else { &mut self.open_folds };
        if !l.remove(&key) {
            l.insert(key);
        }
        self.grown.turn += 1;
    }

    /// All folders: closed, or as they are at first.
    pub(crate) fn turn_folds(&mut self, open: bool) {
        self.open_folds.clear();
        self.grown.shut.clear();
        if !open && self.source.packs().is_empty() && self.is_searching() {
            self.grown.shut = self.grown.kept.rows().iter().filter_map(Row::fold).map(|f| f.path.clone()).collect();
        }
        self.grown.turn += 1;
    }

    /// The tree goes on below its last row.
    pub(crate) fn grow_on(&mut self) {
        self.grown.more = self.grown.more.max(1) * 4;
        self.grown.turn += 1;
    }
}

// ---- The sections at the side.

/// What the rows of a section are made of: how often something was opened or closed, what is searched, whether things are shown too,
/// and only those whose hotkeys conflict.
type Key = (u64, String, bool, bool);

/// The state of the sections with trees.
#[derive(Default)]
pub(crate) struct Twigs {
    pub find: [String; 3],
    /// What is in the folders is shown too.
    pub items: bool,
    /// Only contexts where hotkeys conflict.
    pub clash: bool,
    pub open: HashSet<(Tree, String)>,
    /// The place that the results were in the last time.
    pub seen: [Option<String>; 3],
    /// Another number when something was opened or closed.
    pub turn: u64,
    /// So many times as much as at first is shown.
    pub more: [usize; 3],
    kept: [Kept<Key>; 3],
    follows: [Follows; 3],
}

/// More folders than that aren't looked through for a word.
const MOST: usize = 6000;

impl Explorer {
    pub(crate) fn section_rows(&mut self, ctx: &egui::Context, w: &mut Twigs, tree: Tree, now: &Now) -> Rc<Vec<Row>> {
        let k = tree as usize;
        let find = w.find[k].trim().to_string();
        let items = tree == Tree::Contexts || w.items && tree == Tree::Folders;
        let clash = w.clash && tree == Tree::Contexts;
        let (key, mark): (Key, u64) = ((w.turn, find.clone(), items, clash), self.source.mark());
        if let Some(l) = w.kept[k].get(&key, mark, ctx) {
            return l;
        }
        let since = Instant::now();
        let more = w.more[k].max(1);
        let rows = if find.is_empty() && !clash {
            let ask = Ask { tree, sort: vec!["title".into()], ..Default::default() };
            let g = Growth { ask, items, loose: tree == Tree::Folders, first: false, more, open: &|p, _| w.open.contains(&(tree, p.to_string())) };
            g.rows(&mut *self.source, "", &mut w.follows[k], now)
        } else {
            w.follows[k] = Default::default();
            self.found_rows(tree, &find, items, clash, more, now)
        };
        w.kept[k].keep(key, mark, since, rows)
    }

    /// The type of things that hotkeys are here, if there are any: their info "state" says which have the same keys as another.
    pub(crate) fn hotkeys(&self) -> Option<&'static str> {
        if self.source.infos("").iter().any(|i| i.name == "state") { Some("") } else { self.source.kinds().iter().any(|k| k.name == "hotkey").then_some("hotkey") }
    }

    /// Only what has a word in its name, below all that it is in.
    fn found_rows(&mut self, tree: Tree, find: &str, items: bool, clash: bool, more: usize, now: &Now) -> Vec<Row> {
        let word = find.to_lowercase();
        let (mut hits, mut rest) = (Hits::default(), 0);
        if is_on_disk(tree, &*self.source) {
            let f = self.source.find(&Ask { find: find.into(), kind: "folder".into(), ..Default::default() }, now);
            f.rows(0..300 * more).into_iter().for_each(|i| hits.add(i, tree, "", false));
            rest += f.total().saturating_sub(300 * more);
        } else {
            let mut l: Vec<Fold> = self.source.below(tree, "");
            let mut looked = 0;
            while let Some(f) = l.pop() {
                looked += 1;
                if f.deeper && looked < MOST && !busy::is_over() {
                    l.extend(self.source.below(tree, &f.path));
                }
                if !clash && f.title.to_lowercase().contains(&word) {
                    hits.folds.insert(f.path.clone(), f);
                }
            }
        }
        if items || clash {
            let (text, kind) = if clash { (format!("state:clash {find}"), self.hotkeys().unwrap_or("")) } else { (find.to_string(), "") };
            let f = self.source.find(&Ask { find: text, kind: kind.into(), ..Default::default() }, now);
            f.rows(0..500 * more).into_iter().filter(|i| !i.folder).for_each(|i| hits.add(i, tree, "", false));
            rest += f.total().saturating_sub(500 * more);
        }
        let mut out = hits.rows(&mut *self.source, &Shape { tree, at: "", shut: &HashSet::new(), first: false, count: Count::All });
        if rest > 0 {
            out.push(Row::more(0, rest));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_that_a_place_is_in() {
        assert_eq!(super::up("a/b/c").collect::<Vec<_>>(), ["a", "a/b"]);
        assert_eq!(super::up("a").count(), 0);
        assert_eq!(super::up("/home/x").collect::<Vec<_>>(), ["/home"]);
    }
}
