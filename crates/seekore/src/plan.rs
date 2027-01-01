//! From the text of a search to what has to be looked at in the index.

use crate::disk::{Disk, attr};
use memchr::memmem::Finder;
use rustc_hash::FxHashSet;
use std::ops::Range;
use umodo_formats::fold::{Exact, fold, fold_as};
use umodo_formats::formula::{self, Formula};
use umodo_formats::infos::InfoPath;
use umodo_formats::query::{Fit, Matcher, Pattern, Piece, Query, Relation, Search, Test, TextMatcher, Twins, words};
use umodo_formats::time::Now;

/// A search, made ready. It can be used on any number of disks.
#[derive(Clone, Debug)]
pub struct Plan {
    pub(crate) node: Node,
    pub(crate) now: Now,
    /// No more than that many.
    pub count: Option<usize>,
    pub twins: Option<(Twins, Vec<Key>)>,
}

/// What a search depends on, from the least to the most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Needs {
    /// Only on the file that has changed.
    Itself,
    /// Also on the folders above it, which have another size then.
    Folders,
    /// On its path too: if a folder is moved, all that is in it has to be looked at.
    Path,
    /// On any other file.
    All,
}

#[derive(Clone, Debug)]
pub(crate) enum Node {
    All,
    Nothing,
    And(Vec<Node>),
    Or(Vec<Node>),
    Not(Box<Node>),
    Name(NameTest),
    Path(PathTest),
    /// Below a folder that fits.
    In(PathTest),
    /// A file with one of these extensions.
    Ext(FxHashSet<Box<[u8]>>),
    /// Is one of these, see [`attr`].
    Is(u16),
    File,
    Empty,
    /// One of the things that every file has.
    Key(Key, Matcher),
    /// Connected with an entry that fits; and the same as it was asked, for items that aren't on a disk.
    Near(Relation, Box<Node>, Box<Query>),
    Formula(Box<Formula>),
    Content(TextMatcher),
    /// Found already.
    Known(crate::bits::Bits),
    /// Something that only Umodex knows.
    Other(Query),
}

/// What every file has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Name,
    Stem,
    Ext,
    Path,
    ParentName,
    Size,
    Modified,
    Created,
    Depth,
    Length,
    Children,
}

impl Key {
    /// By any of the names that the search knows for it.
    pub fn read(name: &str) -> Option<Key> {
        Some(match words::file_key(name)?.name {
            "name" => Key::Name,
            "stem" => Key::Stem,
            "ext" => Key::Ext,
            "path" => Key::Path,
            "parent-name" => Key::ParentName,
            "size" => Key::Size,
            "modified" => Key::Modified,
            "created" => Key::Created,
            "depth" => Key::Depth,
            "name-length" => Key::Length,
            "children" => Key::Children,
            _ => return None,
        })
    }
}

/// A text that a name must fit.
#[derive(Clone, Debug)]
pub(crate) struct NameTest {
    /// These bytes are in the packed text of all names that fit; the number of 0 bytes at its start.
    pub find: Option<(Finder<'static>, usize)>,
    /// And no others have them.
    pub sure: bool,
    pub test: TextMatcher,
}

impl NameTest {
    pub fn new(p: &Pattern) -> NameTest {
        let test = TextMatcher::new(p);
        let exact = p.exact != Exact::default();
        let needle = |zero: bool, s: &str, end: bool| {
            let mut b = Vec::with_capacity(s.len() + 2);
            if zero {
                b.push(0);
            }
            b.extend_from_slice(fold(s).as_bytes());
            if end {
                b.push(0);
            }
            // An empty text is at the start and at the end of every name.
            (!s.is_empty() || (zero && end)).then(|| (Finder::new(&b).into_owned(), usize::from(zero)))
        };
        if p.fit == Fit::Regex {
            return NameTest { find: None, sure: false, test };
        }
        let any = |x: &Piece| matches!(x, Piece::Some | Piece::Any);
        let (find, sure) = match p.pieces.as_slice() {
            [a] if any(a) => (None, true),
            [] | [Piece::Text(_)] => {
                let s = p.plain().unwrap_or("");
                match p.fit {
                    Fit::Start => (needle(true, s, false), true),
                    Fit::End => (needle(false, s, true), true),
                    Fit::Whole => (needle(true, s, true), true),
                    Fit::Word => (needle(false, s, false), false),
                    _ => (needle(false, s, false), true),
                }
            }
            [a, Piece::Text(s)] if any(a) && p.fit == Fit::In => (needle(false, s, true), true),
            [Piece::Text(s), b] if any(b) && p.fit == Fit::In => (needle(true, s, false), true),
            [a, Piece::Text(s), b] if any(a) && any(b) && p.fit == Fit::In => (needle(false, s, false), true),
            l => {
                // The longest text in it leads to the names that are worth a try.
                let last = l.len() - 1;
                let long = l.iter().enumerate().filter_map(|(i, x)| if let Piece::Text(s) = x { Some((i, s)) } else { None }).max_by_key(|x| x.1.len());
                let ends = !matches!(p.fit, Fit::Start);
                let starts = !matches!(p.fit, Fit::End);
                (long.and_then(|(i, s)| needle(i == 0 && starts, s, i == last && ends)), false)
            }
        };
        NameTest { find, sure: sure && !exact, test }
    }

    /// For names that `find` has found, or for all if there is nothing to find.
    #[inline]
    pub fn fits(&self, names: &crate::names::Names, i: usize) -> bool {
        if self.sure {
            return true;
        }
        if self.on_folded() { self.test.folded(names.folded_str(i)) } else { self.test.matches(&names.say(i)) }
    }

    /// The name that it asks for, if only one whole name can fit: folded.
    pub fn whole(&self) -> Option<&[u8]> {
        self.find.as_ref()?.0.needle().strip_prefix(&[0])?.strip_suffix(&[0]).filter(|n| !n.is_empty())
    }

    /// A part of a path that is empty or `*`.
    pub fn test_is_all(&self) -> bool {
        self.sure && self.find.is_none()
    }

    fn on_folded(&self) -> bool {
        self.test.exact() == Exact::default() && !self.test.is_regex()
    }
}

/// A text that a path must fit, part by part.
#[derive(Clone, Debug)]
pub struct PathTest {
    pub(crate) steps: Vec<Step>,
    /// It starts at the root, and not at any folder.
    pub(crate) rooted: bool,
    /// It starts with a disk, as in `C:/Work`.
    pub(crate) drive: bool,
    /// Everything below what fits does too.
    pub(crate) below: bool,
    /// The same for a path as one text.
    whole: TextMatcher,
    /// Only `whole` can tell.
    pub(crate) slow: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum Step {
    Name(NameTest),
    /// `**/`: any number of folders.
    Deep,
}

impl PathTest {
    /// `folder`: the text names whole folders, as in `in:Work/Umodo`.
    pub fn new(p: &Pattern, folder: bool) -> PathTest {
        // Both separators are the same.
        let mut p = p.clone();
        for x in &mut p.pieces {
            if let Piece::Text(s) = x {
                *s = s.replace('\\', "/");
            }
        }
        if folder && let Some(Piece::Text(s)) = p.pieces.last_mut() {
            let n = s.trim_end_matches('/').len();
            // "/" alone is the root.
            s.truncate(n);
        }
        let plain = !p.has_wildcards() && p.fit == Fit::In && !folder;
        // `/work/*.png`: a folder that is called work, wherever it lies, as in `/work`. Whole paths of folders begin with a
        // `/` too (`in:/etc`), and those are meant.
        if !plain
            && !folder
            && p.fit == Fit::In
            && let Some(Piece::Text(s)) = p.pieces.first_mut()
        {
            *s = s.trim_start_matches('/').to_string();
            if s.is_empty() && p.pieces.len() > 1 {
                p.pieces.remove(0);
            }
        }
        let start = if let Some(Piece::Text(s)) = p.pieces.first() { s.as_str() } else { "" };
        let drive =
            start.len() >= 2 && start.as_bytes()[0].is_ascii_alphabetic() && start.as_bytes()[1] == b':' && start.as_bytes().get(2).is_none_or(|c| *c == b'/');
        let rooted =
            !plain && (start.starts_with('/') || drive || matches!(p.fit, Fit::Whole | Fit::Start)) || (folder && start.is_empty() && !p.has_wildcards());

        // The parts between the separators.
        let mut parts: Vec<Vec<Piece>> = vec![vec![]];
        for x in &p.pieces {
            match x {
                Piece::Text(s) => {
                    for (i, t) in s.split('/').enumerate() {
                        if i > 0 {
                            parts.push(vec![]);
                        }
                        if !t.is_empty() {
                            parts.last_mut().unwrap().push(Piece::Text(t.into()));
                        }
                    }
                }
                x => parts.last_mut().unwrap().push(x.clone()),
            }
        }
        let last = parts.len() - 1;
        let mut slow = !matches!(p.fit, Fit::In | Fit::Whole);
        let steps: Vec<Step> = parts
            .iter()
            .enumerate()
            .map(|(i, l)| {
                if l.as_slice() == [Piece::Any] {
                    return Step::Deep;
                }
                if l.contains(&Piece::Any) {
                    slow = true;
                }
                let fit = match (plain, i) {
                    (true, 0) if last == 0 => Fit::In,
                    (true, 0) => Fit::End,
                    (true, i) if i == last => Fit::Start,
                    _ if l.iter().any(|x| !matches!(x, Piece::Text(_))) => Fit::In,
                    _ => Fit::Whole,
                };
                Step::Name(NameTest::new(&Pattern { pieces: l.clone(), fit, exact: p.exact }))
            })
            .collect();
        // `a/**` alone at the end: everything below a, but not a itself.
        if matches!(steps.last(), Some(Step::Deep)) {
            slow = true;
        }
        let whole = if plain {
            TextMatcher::new(&p)
        } else {
            let mut q = p.clone();
            if !q.has_wildcards() && q.fit == Fit::In {
                q.fit = Fit::Whole;
            }
            if !rooted {
                // From any folder on: the text that is tried has a / in front.
                q = Pattern {
                    pieces: [Piece::Any, Piece::Text("/".into())].into_iter().chain(p.pieces.clone()).collect(),
                    fit: if p.fit == Fit::Whole { Fit::In } else { p.fit },
                    exact: p.exact,
                };
            }
            TextMatcher::new(&q)
        };
        PathTest { steps, rooted, drive, below: plain, whole, slow }
    }

    /// For the path of an entry as one text, without a `/` at the end.
    pub fn fits(&self, path: &str) -> bool {
        if self.rooted || self.below { self.whole.matches(path) } else { self.whole.matches(&format!("/{path}")) }
    }
}

impl Plan {
    pub fn new(s: &Search, now: &Now) -> Plan {
        Plan {
            node: node(&s.query, now),
            now: now.clone(),
            count: s.count,
            twins: s.twins.as_ref().map(|(t, k)| {
                let mut keys: Vec<Key> = k.iter().filter_map(|k| Key::read(k)).collect();
                if keys.is_empty() {
                    keys.push(Key::Name);
                }
                (*t, keys)
            }),
        }
    }

    pub fn read(text: &str, now: &Now) -> Plan {
        Plan::new(&umodo_formats::query::parse(text), now)
    }

    /// The same text for the same search.
    pub(crate) fn node_text(&self) -> String {
        format!("{:?}", self.node)
    }

    /// What has to be looked at again when a file changes?
    pub fn needs(&self) -> Needs {
        fn go(n: &Node) -> Needs {
            match n {
                Node::And(l) | Node::Or(l) => l.iter().map(go).max().unwrap_or(Needs::Itself),
                Node::Not(n) => go(n),
                Node::All | Node::Nothing | Node::Name(_) | Node::Ext(_) | Node::Is(_) | Node::File | Node::Content(_) => Needs::Itself,
                Node::Key(Key::Name | Key::Stem | Key::Ext | Key::Modified | Key::Created | Key::Length, _) => Needs::Itself,
                Node::Empty | Node::Key(Key::Size | Key::Children, _) => Needs::Folders,
                Node::Path(_) | Node::In(_) | Node::Key(..) | Node::Formula(_) | Node::Other(_) => Needs::Path,
                Node::Near(..) | Node::Known(_) => Needs::All,
            }
        }
        if self.twins.is_some() { Needs::All } else { go(&self.node) }
    }

    /// Does it ask for something that only Umodex knows?
    pub fn needs_store(&self) -> bool {
        fn go(n: &Node) -> bool {
            match n {
                Node::And(l) | Node::Or(l) => l.iter().any(go),
                Node::Not(n) => go(n),
                Node::Other(_) | Node::Near(..) => true,
                _ => false,
            }
        }
        go(&self.node)
    }
}

fn any_of(mut l: Vec<Node>) -> Node {
    if l.iter().any(|n| matches!(n, Node::All)) {
        return Node::All;
    }
    l.retain(|n| !matches!(n, Node::Nothing));
    match l.len() {
        0 => Node::Nothing,
        1 => l.pop().unwrap(),
        _ => Node::Or(l),
    }
}

fn all_of(mut l: Vec<Node>) -> Node {
    if l.iter().any(|n| matches!(n, Node::Nothing)) {
        return Node::Nothing;
    }
    l.retain(|n| !matches!(n, Node::All));
    match l.len() {
        0 => Node::All,
        1 => l.pop().unwrap(),
        _ => Node::And(l),
    }
}

fn not(n: Node) -> Node {
    match n {
        Node::All => Node::Nothing,
        Node::Nothing => Node::All,
        Node::Not(n) => *n,
        n => Node::Not(Box::new(n)),
    }
}

pub(crate) fn node(q: &Query, now: &Now) -> Node {
    match q {
        Query::Any => Node::All,
        Query::All(l) => all_of(l.iter().map(|q| node(q, now)).collect()),
        Query::One(l) => any_of(l.iter().map(|q| node(q, now)).collect()),
        Query::Not(q) => not(node(q, now)),
        Query::Text(p) if p.is_path() => Node::Path(PathTest::new(p, false)),
        Query::Text(p) => name(p),
        Query::Kind(l) => any_of(
            l.iter()
                .map(|k| match (words::is_disk(k), words::file_kind(k)) {
                    (Some("file"), _) => Node::File,
                    (Some("folder"), _) => Node::Is(attr::FOLDER),
                    (Some(_), _) => Node::All,
                    (None, Some(f)) => Node::Ext(f.ext.iter().map(|e| e.as_bytes().into()).collect()),
                    (None, None) => Node::Other(Query::Kind(vec![k.clone()])),
                })
                .collect(),
        ),
        Query::Key { key, tests } if InfoPath::read_key(key).is_some() => {
            // An info of what it is connected with. Folders are the parents of files without anybody saying so; everything
            // else that is connected, Umodex knows.
            let path = InfoPath::read_key(key).unwrap();
            let fits = |t: Vec<Test>| any_of(vec![node(&Query::near(&path, &t), now), Node::Other(Query::Key { key: key.clone(), tests: t })]);
            let some: Vec<Test> = tests.iter().filter(|t| **t != Test::Empty).cloned().collect();
            let mut l = vec![];
            if some.len() < tests.len() {
                l.push(not(fits(vec![Test::Has])));
            }
            if !some.is_empty() {
                l.push(fits(some));
            }
            any_of(l)
        }
        Query::Key { key, tests } => {
            let Some(k) = words::file_key(key) else { return Node::Other(q.clone()) };
            any_of(tests.iter().map(|t| of_key(k.name, t, now)).collect())
        }
        Query::Near { relation, of } => match node(of, now) {
            Node::Nothing => Node::Nothing,
            n => Node::Near(*relation, Box::new(n), of.clone()),
        },
        Query::Formula(f) => match formula::parse(f) {
            Ok(f) if f.infos().iter().all(|p| p.is_own() && Key::read(&p.branch()).is_some()) => Node::Formula(Box::new(f)),
            Ok(_) => Node::Other(q.clone()),
            Err(_) => Node::Nothing,
        },
        q => Node::Other(q.clone()),
    }
}

fn name(p: &Pattern) -> Node {
    let t = NameTest::new(p);
    // `*` and an empty text: every name fits.
    if p.fit != Fit::Regex && p.pieces.iter().all(|x| matches!(x, Piece::Some | Piece::Any)) && !matches!(p.fit, Fit::Whole | Fit::Word) {
        return Node::All;
    }
    Node::Name(t)
}

fn of_key(key: &str, t: &Test, now: &Now) -> Node {
    match (key, t) {
        ("name", Test::Like(p)) => name(p),
        ("path", Test::Like(p)) if p.fit == Fit::In || p.fit == Fit::Whole => Node::Path(PathTest::new(p, false)),
        ("in", Test::Like(p)) => Node::In(PathTest::new(p, true)),
        ("in", _) => Node::Nothing,
        ("ext", Test::Like(p)) => {
            // An extension is meant as a whole, with or without its dot.
            let mut p = p.clone();
            if let Some(Piece::Text(s)) = p.pieces.first_mut() {
                *s = s.trim_start_matches('.').to_string();
            }
            match p.plain() {
                Some(s) if p.exact == Exact::default() && matches!(p.fit, Fit::In | Fit::Whole) => {
                    Node::Ext([fold(s).into_bytes().into()].into_iter().collect())
                }
                _ => {
                    if p.fit == Fit::In && !p.has_wildcards() {
                        p.fit = Fit::Whole;
                    }
                    Node::Key(Key::Ext, Matcher::new(&Test::Like(p), now))
                }
            }
        }
        ("is", Test::Like(p)) => {
            let w = fold_as(p.plain().unwrap_or(""), Exact::default());
            let state = words::STATES.iter().find(|s| s.0 == w || s.1.contains(&w.as_str()) || (w.len() == 1 && w.starts_with(s.2)));
            match state.map(|s| s.0) {
                Some("hidden") => Node::Is(attr::HIDDEN),
                Some("system") => Node::Is(attr::SYSTEM),
                Some("read-only") => Node::Is(attr::READ_ONLY),
                Some("compressed") => Node::Is(attr::COMPRESSED),
                Some("encrypted") => Node::Is(attr::ENCRYPTED),
                Some("offline") => Node::Is(attr::OFFLINE),
                Some("link") => Node::Is(attr::LINK),
                Some("temporary") => Node::Is(attr::TEMPORARY),
                Some("folder") => Node::Is(attr::FOLDER),
                Some("file") => Node::File,
                Some("empty") => Node::Empty,
                _ => Node::Nothing,
            }
        }
        ("is", _) => Node::Nothing,
        ("content", Test::Like(p)) => Node::Content(TextMatcher::new(p)),
        ("content", _) => Node::Nothing,
        (k, t) => match Key::read(k) {
            Some(k) => Node::Key(k, Matcher::new(t, now)),
            None => Node::Nothing,
        },
    }
}

/// Does it ask for connections between entries?
pub(crate) fn connects(n: &Node) -> bool {
    match n {
        Node::Near(..) => true,
        Node::And(l) | Node::Or(l) => l.iter().any(connects),
        Node::Not(n) => connects(n),
        _ => false,
    }
}

/// How long it takes to look at all entries for it, roughly: the quick ones go first, and the slow ones then only see
/// what is left.
pub(crate) fn cost(n: &Node, d: &Disk) -> u32 {
    match n {
        Node::All | Node::Nothing | Node::Known(_) => 0,
        Node::Is(_) | Node::File | Node::Empty => 1,
        Node::Name(t) if t.find.is_some() => 2,
        Node::Key(Key::Size | Key::Modified | Key::Created, m) if m.whole_numbers().is_some() || m.moments().is_some() => 1,
        Node::Key(Key::Depth | Key::Children, _) | Node::Ext(_) => 3,
        Node::Path(p) | Node::In(p) => {
            if p.slow {
                200
            } else {
                4 + p.steps.len() as u32
            }
        }
        Node::And(l) | Node::Or(l) => l.iter().map(|n| cost(n, d)).sum(),
        Node::Not(n) => cost(n, d),
        Node::Near(_, n, _) => 5 + cost(n, d),
        Node::Name(_) | Node::Key(..) => 100,
        Node::Formula(_) => 300,
        Node::Other(_) => 400,
        Node::Content(_) => 100_000,
    }
}

/// The whole numbers or moments that a test asks for.
pub(crate) fn stretch(key: Key, m: &Matcher) -> Option<Range<u64>> {
    match key {
        Key::Modified | Key::Created => {
            let r = m.moments()?;
            // The index knows full seconds. 0 stands for a time that isn't known.
            let up = |t: i64| t.div_euclid(1_000_000) + i64::from(t.rem_euclid(1_000_000) != 0);
            let at = |t: i64| up(t).clamp(1, 1 << 33) as u64;
            Some(at(r.start)..at(r.end))
        }
        Key::Size | Key::Depth | Key::Length | Key::Children => m.whole_numbers(),
        _ => None,
    }
}
