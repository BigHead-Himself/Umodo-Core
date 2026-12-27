//! The search syntax: what is typed into the search bar, stands in a `.seek`, and is sent to Umodex.
//!
//! ```text
//! creative @comment rating:>4 parent(url:* bookmark:true)
//! @disk size:>100mb depth:3 ext:blend;aep
//! <@file !"!" | @folder size:>50mb> path:WORKSPACE count:200
//! ```
//!
//! * Terms with a space between them must all fit. `!` in front turns one around.
//! * ` | ` with spaces means or, between everything on its left and everything on its right. `a|b` without spaces is
//!   one term: a or b. `;` separates alternatives in a value: `ext:jpg;png`. `< >` hold terms together.
//! * A plain word is looked for in the name; with a `/` or `\` in it, in the path. `*` and `?` stand for any
//!   characters or for one, and then the whole name must fit; `**` goes across folders.
//! * `@` is a kind of item, `#` a tag, `key:value` an info. `parent( )`, `child( )`, `sibling( )` and `relative( )`, or
//!   `p( ) c( ) s( ) r( )`, hold a search for the items connected to it. `p.album.year:1965` is an info of one of them.
//! * Quotes keep spaces and signs as they are; two of them in quotes are one.
//!
//! [`parse`] never fails: a text that is still being typed is a search too. What it couldn't make sense of is in
//! [`Search::hints`], and [`explain`] says in plain words what a search was understood as.

mod say;
mod test;
pub mod words;

pub use say::explain;
pub use test::{Matcher, TextMatcher, natural};

use crate::arrange::Step;
use crate::fold::Exact;
use crate::infos::{self, InfoPath};
use std::ops::Range;

/// What fits.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Query {
    /// Everything fits.
    #[default]
    Any,
    All(Vec<Query>),
    One(Vec<Query>),
    Not(Box<Query>),
    /// `@song`, `@song;album`
    Kind(Vec<String>),
    /// `#work`; a tag holds those below it too: `#work` finds `#work/2026`.
    Tag(Vec<String>),
    /// A plain word.
    Text(Pattern),
    /// `key:value;value`
    Key {
        key: String,
        tests: Vec<Test>,
    },
    /// `parent(…)`
    Near {
        relation: Relation,
        of: Box<Query>,
    },
    /// `=size/children > 1mb`
    Formula(String),
}

impl Query {
    /// `p.album.year:1965` said with what things are connected with: `parent(@album year:1965)`.
    pub fn near(path: &InfoPath, tests: &[Test]) -> Query {
        // What it is connected with can be meant by its name: `p.album:blues`.
        let title = |kind: &str| {
            let l = tests.iter().map(|t| match t {
                Test::Has => Query::Any,
                Test::Like(p) => Query::Text(p.clone()),
                t => Query::Key { key: "title".into(), tests: vec![t.clone()] },
            });
            let kind = Query::Kind(vec![kind.to_string()]);
            if tests.contains(&Test::Has) { kind } else { all(vec![kind, one(l.collect())]) }
        };
        fn go(steps: &[infos::Step], tests: &[Test], title: &dyn Fn(&str) -> Query) -> Query {
            let Some((s, rest)) = steps.split_first() else { return Query::Any };
            let near = |of: Query| Query::Near { relation: s.relation, of: Box::new(of) };
            if !rest.is_empty() {
                return near(all(vec![Query::Kind(vec![s.name.clone()]), go(rest, tests, title)]));
            }
            let own = Query::Key { key: words::file_key(&s.name).map_or_else(|| words::key_stem(&s.name), |k| k.name.to_string()), tests: tests.to_vec() };
            one(vec![if s.relation == Relation::Relative { own } else { near(own) }, near(title(&s.name))])
        }
        go(&path.steps, tests, &title)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Relation {
    Parent,
    Child,
    Sibling,
    /// Any of the three, or a connection that doesn't say what it is.
    Relative,
    /// A parent, or a parent of a parent, and so on.
    Ancestor,
    Descendant,
}

impl Relation {
    pub const ALL: [Relation; 6] = [Relation::Parent, Relation::Child, Relation::Sibling, Relation::Relative, Relation::Ancestor, Relation::Descendant];

    pub fn word(self) -> &'static str {
        match self {
            Relation::Parent => "parent",
            Relation::Child => "child",
            Relation::Sibling => "sibling",
            Relation::Relative => "relative",
            Relation::Ancestor => "ancestor",
            Relation::Descendant => "descendant",
        }
    }

    pub fn read(w: &str) -> Option<Relation> {
        Some(match w.to_ascii_lowercase().as_str() {
            "parent" | "p" => Relation::Parent,
            "child" | "c" => Relation::Child,
            "sibling" | "s" => Relation::Sibling,
            "relative" | "r" => Relation::Relative,
            "ancestor" => Relation::Ancestor,
            "descendant" => Relation::Descendant,
            _ => return None,
        })
    }

    /// Seen from the other side.
    pub fn back(self) -> Relation {
        match self {
            Relation::Parent => Relation::Child,
            Relation::Child => Relation::Parent,
            Relation::Ancestor => Relation::Descendant,
            Relation::Descendant => Relation::Ancestor,
            other => other,
        }
    }
}

/// A piece of text to look for.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pattern {
    pub pieces: Vec<Piece>,
    pub fit: Fit,
    pub exact: Exact,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    /// `*`: any characters, but not across a `/`.
    Some,
    /// `**`: any characters.
    Any,
    /// `?`: one character.
    One,
}

/// How a text must fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Fit {
    /// Anywhere in it; with wildcards the whole of it.
    #[default]
    In,
    Whole,
    /// As a whole word.
    Word,
    Start,
    End,
    Regex,
}

impl Pattern {
    pub fn text(s: &str) -> Pattern {
        Pattern { pieces: if s.is_empty() { vec![] } else { vec![Piece::Text(s.into())] }, ..Default::default() }
    }

    /// The text, if there is no wildcard in it.
    pub fn plain(&self) -> Option<&str> {
        match self.pieces.as_slice() {
            [] => Some(""),
            [Piece::Text(s)] => Some(s),
            _ => None,
        }
    }

    pub fn has_wildcards(&self) -> bool {
        self.pieces.iter().any(|p| !matches!(p, Piece::Text(_)))
    }

    /// Does it speak of the path? (It has a separator in it.)
    pub fn is_path(&self) -> bool {
        self.fit != Fit::Regex && self.pieces.iter().any(|p| matches!(p, Piece::Text(s) if s.contains(['/', '\\'])))
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }
}

/// What a value is compared with.
#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    /// `key:*`: there is a value.
    Has,
    /// `key:""`: there is none.
    Empty,
    /// `key:value`: a text has it in it, a number is it, a time falls into it.
    Like(Pattern),
    Compare(Op, String),
    /// `key:a..b`, both ends included.
    Between(String, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Less,
    LessOrSame,
    More,
    MoreOrSame,
    Same,
}

impl Op {
    pub fn sign(self) -> &'static str {
        match self {
            Op::Less => "<",
            Op::LessOrSame => "<=",
            Op::More => ">",
            Op::MoreOrSame => ">=",
            Op::Same => "=",
        }
    }
}

/// `dupe:size;name`: only results that share the size and the name with another result. `unique:` is the opposite,
/// `distinct:` keeps one of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Twins {
    Dupe,
    Unique,
    Distinct,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    pub query: Query,
    /// `count:200`: no more than that many.
    pub count: Option<usize>,
    pub twins: Option<(Twins, Vec<String>)>,
    /// `aggregate(0.1)`, `aggregate(month)`: infos as items, put in bundles of that size, one item for each.
    pub aggregate: Option<Step>,
    /// `range(>0.5)`: only values in it.
    pub range: Option<Test>,
    pub hints: Vec<Hint>,
    /// What each part of the text is, for coloring it.
    pub parts: Vec<(Range<usize>, Part)>,
}

impl Search {
    pub fn is_empty(&self) -> bool {
        self.query == Query::Any && self.twins.is_none() && self.range.is_none()
    }
}

/// Something to tell whoever typed the search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub at: Range<usize>,
    pub say: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Text,
    Kind,
    Tag,
    Key,
    Value,
    Relation,
    /// `!`, `|`, `<`, `>`, `;`
    Sign,
    Formula,
}

/// Reads a search.
pub fn parse(text: &str) -> Search {
    let mut p = Parser {
        s: text,
        at: 0,
        groups: 0,
        calls: 0,
        out: Search { query: Query::Any, count: None, twins: None, aggregate: None, range: None, hints: vec![], parts: vec![] },
    };
    let mut found = vec![];
    loop {
        if let Some(q) = p.any() {
            found.push(q);
        }
        if p.at >= p.s.len() {
            break;
        }
        // A closing sign that nothing opened.
        let c = p.peek().unwrap();
        p.hint(p.at..p.at + 1, format!("nothing was opened that this {c} could close"));
        p.at += c.len_utf8();
    }
    p.out.query = all(found);
    p.out
}

fn all(v: Vec<Query>) -> Query {
    let mut out = vec![];
    for q in v {
        match q {
            Query::Any => {}
            Query::All(l) => out.extend(l),
            q => out.push(q),
        }
    }
    match out.len() {
        0 => Query::Any,
        1 => out.pop().unwrap(),
        _ => Query::All(out),
    }
}

fn one(v: Vec<Query>) -> Query {
    let mut out = vec![];
    for q in v {
        match q {
            Query::One(l) => out.extend(l),
            q => out.push(q),
        }
    }
    if out.len() == 1 { out.pop().unwrap() } else { Query::One(out) }
}

/// Words in front of a value that say how it must fit.
fn modifier(word: &str, p: &mut Pattern) -> bool {
    match words::key_stem(word).as_str() {
        "case" | "match-case" => p.exact.case = true,
        "accents" | "diacritics" | "match-diacritics" => p.exact.accents = true,
        "whole" | "exact" | "wfn" | "whole-filename" | "wholefilename" => p.fit = Fit::Whole,
        "word" | "ww" | "whole-word" | "wholeword" => p.fit = Fit::Word,
        "start" | "starts" | "start-with" | "startwith" | "starts-with" => p.fit = Fit::Start,
        "end" | "ends" | "end-with" | "endwith" | "ends-with" => p.fit = Fit::End,
        "regex" | "regexp" => p.fit = Fit::Regex,
        _ => return false,
    }
    true
}

/// What stands behind a space in a formula that isn't in brackets.
enum Behind {
    /// Something that doesn't belong to it.
    Other,
    /// It goes on so many bytes later.
    More(usize),
    /// A sign, and nothing after it yet.
    Sign(usize),
}

/// `said`: the formula so far. `next`: what follows the space. A sign that stands alone between spaces joins what is on its
/// sides: `size / length > 5000`. In a group, a > that nothing follows closes the group.
fn behind(said: &str, next: &str, group: bool) -> Behind {
    const JOINS: &[&str] = &["+", "-", "*", "/", "^", "&", "=", "==", "!=", "<>", "<", "<=", ">", ">=", "mod", "and", "or"];
    let over = |after: &str| after.is_empty() || after.starts_with(['|', ')', '>']);
    if said.is_empty() || group && said.ends_with('>') {
        return Behind::Other;
    }
    if said.ends_with(['+', '-', '*', '/', '^', '&', '=', '<', '>']) || said == "not" || said.ends_with(" not") {
        return if over(next) { Behind::Other } else { Behind::More(0) };
    }
    let sign = next.split(char::is_whitespace).next().unwrap_or("");
    let after = next[sign.len()..].trim_start();
    match JOINS.contains(&sign) {
        true if after.is_empty() && !(group && sign == ">") => Behind::Sign(sign.len()),
        true if !over(after) => Behind::More(next.len() - after.len()),
        _ => Behind::Other,
    }
}

/// Would what stands behind this formula be read as a part of it?
fn goes_on(formula: &str, next: &str) -> bool {
    !matches!(behind(formula, next, false), Behind::Other)
}

/// `album.year:1965` is only a text, but was perhaps meant to be more.
fn pathlike(s: &str) -> Option<String> {
    let s = s.split(char::is_whitespace).next()?;
    let (names, value) = s.split_once(':')?;
    let word = |w: &str| w.len() > 1 && w.starts_with(char::is_alphabetic) && w.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
    let path = names.contains('.') && names.split('.').all(word) && !value.is_empty() && !value.starts_with(['/', '\\']);
    path.then(|| format!("this is searched as text; an info of what it is connected with is written r.{s}"))
}

struct Parser<'a> {
    s: &'a str,
    at: usize,
    groups: usize,
    calls: usize,
    out: Search,
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.s[self.at..].chars().next()
    }

    fn rest(&self) -> &str {
        &self.s[self.at..]
    }

    fn hint(&mut self, at: Range<usize>, say: impl Into<String>) {
        self.out.hints.push(Hint { at, say: say.into() });
    }

    fn part(&mut self, from: usize, part: Part) {
        if self.at > from {
            self.out.parts.push((from..self.at, part));
        }
    }

    fn space(&mut self) -> bool {
        let from = self.at;
        while self.peek().is_some_and(char::is_whitespace) {
            self.at += self.peek().unwrap().len_utf8();
        }
        self.at > from
    }

    /// Does what follows end the group or the call that we are in?
    fn ends(&self) -> bool {
        match self.peek() {
            None => true,
            Some('>') => true,
            Some(')') => self.calls > 0,
            _ => false,
        }
    }

    /// Does the `>` at the cursor close a group, rather than being part of a text? Only if a space, the end or another
    /// closing sign follows it.
    fn closes_group(&self) -> bool {
        self.groups > 0 && self.rest().trim_start_matches('>').chars().next().is_none_or(|c| c.is_whitespace() || matches!(c, '|' | ')'))
    }

    /// `OR`, `AND` and `NOT` in capitals, as words of their own.
    fn word_is(&self, w: &str) -> bool {
        self.rest().strip_prefix(w).is_some_and(|r| r.chars().next().is_some_and(char::is_whitespace))
    }

    /// Everything up to the end of the group, as alternatives of terms.
    fn any(&mut self) -> Option<Query> {
        let mut alternatives = vec![];
        let mut terms: Vec<Query> = vec![];
        let mut ors = false;
        loop {
            let spaced = self.space();
            if self.ends() {
                break;
            }
            let or = self.word_is("OR") && !terms.is_empty();
            if self.peek() == Some('|') || or {
                let from = self.at;
                let n = if or { 2 } else { self.rest().len() - self.rest().trim_start_matches('|').len() };
                self.at += n;
                self.part(from, Part::Sign);
                let _ = spaced;
                if !terms.is_empty() {
                    alternatives.push(all(std::mem::take(&mut terms)));
                }
                ors = true;
                continue;
            }
            if self.word_is("AND") && !terms.is_empty() {
                self.at += 3;
                self.part(self.at - 3, Part::Sign);
                continue;
            }
            if let Some(q) = self.unit() {
                terms.push(q);
            }
        }
        if !terms.is_empty() {
            alternatives.push(all(terms));
        }
        // `a |` is still being typed: it is just a.
        let _ = ors;
        match alternatives.len() {
            0 => None,
            _ => Some(one(alternatives)),
        }
    }

    /// Terms joined by `|` without spaces.
    fn unit(&mut self) -> Option<Query> {
        let mut out = vec![];
        loop {
            let before = self.at;
            if let Some(q) = self.term() {
                out.push(q);
            }
            let tight = self.peek() == Some('|') && !self.rest()[1..].starts_with(|c: char| c.is_whitespace() || c == '|') && self.rest().len() > 1;
            if tight {
                self.at += 1;
                self.part(self.at - 1, Part::Sign);
                continue;
            }
            if self.at == before {
                // Nothing was read: skip a character rather than stand still.
                self.at += self.peek().map_or(0, char::len_utf8);
            }
            break;
        }
        if out.is_empty() { None } else { Some(one(out)) }
    }

    fn term(&mut self) -> Option<Query> {
        let from = self.at;
        let c = self.peek()?;
        if self.word_is("NOT") {
            self.at += 3;
            self.part(from, Part::Sign);
            self.space();
            return self.term().map(not);
        }
        match c {
            '!' => {
                self.at += 1;
                self.part(from, Part::Sign);
                if self.peek().is_some_and(char::is_whitespace) {
                    self.space();
                }
                if self.ends() || self.peek() == Some('|') {
                    return None;
                }
                self.term().map(not)
            }
            '<' => {
                self.at += 1;
                self.part(from, Part::Sign);
                self.groups += 1;
                let calls = std::mem::take(&mut self.calls);
                let q = self.any();
                self.calls = calls;
                self.groups -= 1;
                if self.peek() == Some('>') {
                    self.at += 1;
                    self.part(self.at - 1, Part::Sign);
                } else {
                    self.hint(from..from + 1, "this < is still open: a > closes it");
                }
                q
            }
            '@' => {
                self.at += 1;
                let list = self.names();
                self.part(from, Part::Kind);
                if list.is_empty() { None } else { Some(Query::Kind(list)) }
            }
            '#' => {
                self.at += 1;
                let list = self.names();
                self.part(from, Part::Tag);
                if list.is_empty() { None } else { Some(Query::Tag(list)) }
            }
            '=' => match self.formula() {
                Ok(q) => q,
                Err(w) => {
                    self.at = from;
                    let mut p = Pattern::default();
                    self.pattern(&mut p, false);
                    self.part(from, Part::Text);
                    self.hint(from..self.at, format!("searched as text, because it can't be worked out: {}", w.say));
                    if p.is_empty() { None } else { Some(Query::Text(p)) }
                }
            },
            _ => {
                if let Some(q) = self.call() {
                    return q;
                }
                if let Some(q) = self.key() {
                    return q;
                }
                let mut p = Pattern::default();
                self.pattern(&mut p, false);
                self.part(from, Part::Text);
                if let Some(say) = pathlike(&self.s[from..]) {
                    self.hint(from..self.at, say);
                }
                if p.is_empty() { None } else { Some(Query::Text(p)) }
            }
        }
    }

    /// Kinds or tags: names with `;` between them, in quotes if they have spaces.
    fn names(&mut self) -> Vec<String> {
        let mut out = vec![];
        loop {
            let mut p = Pattern::default();
            self.pattern(&mut p, true);
            let name: String = p
                .pieces
                .iter()
                .map(|x| match x {
                    Piece::Text(s) => s.as_str(),
                    Piece::Some => "*",
                    Piece::Any => "**",
                    Piece::One => "?",
                })
                .collect();
            if !name.trim().is_empty() {
                out.push(name.trim().to_string());
            }
            if self.peek() != Some(';') {
                return out;
            }
            self.at += 1;
        }
    }

    /// `=` and then a formula: up to a space, but for those in brackets, and around signs that join what is on their sides.
    fn formula(&mut self) -> Result<Option<Query>, crate::formula::Wrong> {
        let from = self.at;
        self.at += 1;
        let (mut depth, mut quote) = (0usize, None);
        // A sign that nothing follows yet is still being typed.
        let mut typing = 0;
        while let Some(c) = self.peek() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '[') => quote = Some(']'),
                (None, '(') => depth += 1,
                (None, ')') if depth == 0 => break,
                (None, ')') => depth -= 1,
                (None, c) if c.is_whitespace() && depth == 0 => {
                    let next = self.rest().trim_start();
                    let gap = self.rest().len() - next.len();
                    match behind(&self.s[from + 1..self.at], next, self.groups > 0) {
                        Behind::Other => break,
                        Behind::More(n) => {
                            self.at += gap + n;
                            continue;
                        }
                        Behind::Sign(n) => {
                            typing = gap + n;
                            break;
                        }
                    }
                }
                _ => {}
            }
            self.at += c.len_utf8();
        }
        let mut f = self.s[from + 1..self.at].trim();
        // The closing signs of the groups that it is in aren't part of it.
        for _ in 0..self.groups {
            if let Some(s) = f.strip_suffix('>') {
                f = s;
                self.at -= 1;
            }
        }
        // What is still open is closed, so that the text means the same wherever it stands.
        let mut f = f.to_string();
        if f.is_empty() {
            return Ok(None);
        }
        f.extend(quote);
        f.extend(std::iter::repeat_n(')', depth));
        crate::formula::parse(&f)?;
        if typing > 0 {
            self.at += typing;
            self.hint(self.at - 1..self.at, "something has to follow this sign");
        }
        self.part(from, Part::Formula);
        Ok(Some(Query::Formula(f)))
    }

    /// `parent(…)`, `aggregate(…)`. None if it isn't one, `Some(None)` if there is nothing to look for in it.
    #[allow(clippy::option_option)]
    fn call(&mut self) -> Option<Option<Query>> {
        let from = self.at;
        let n = self.rest().find(|c: char| !c.is_ascii_alphabetic())?;
        if self.rest().as_bytes()[n] != b'(' {
            return None;
        }
        let name = self.rest()[..n].to_string();
        let relation = Relation::read(&name);
        let low = name.to_ascii_lowercase();
        if relation.is_none() && !matches!(low.as_str(), "aggregate" | "range") {
            return None;
        }
        // `c(1).txt` is a name: after the closing bracket of a call comes a space, a sign or the end.
        if let Some(close) = closing(&self.rest()[n + 1..]) {
            let after = self.rest()[n + 1 + close + 1..].chars().next();
            if after.is_some_and(|c| !c.is_whitespace() && !matches!(c, ')' | '>' | '|')) {
                return None;
            }
        }
        self.at += n + 1;
        self.part(from, Part::Relation);
        if let Some(relation) = relation {
            self.calls += 1;
            let groups = std::mem::take(&mut self.groups);
            // Things that are about the whole search mean nothing in here.
            let (count, twins) = (self.out.count.take(), self.out.twins.take());
            let q = self.any();
            if self.out.count.is_some() || self.out.twins.is_some() {
                self.hint(from..self.at, format!("count, dupe, unique and distinct are about the whole search, so they do nothing inside {name}( )"));
            }
            self.out.count = count;
            self.out.twins = twins;
            self.groups = groups;
            self.calls -= 1;
            if self.peek() == Some(')') {
                self.at += 1;
                self.part(self.at - 1, Part::Relation);
            } else {
                self.hint(from..from + n + 1, format!("{name}( is still open: a ) closes it"));
            }
            return Some(Some(Query::Near { relation, of: Box::new(q.unwrap_or(Query::Any)) }));
        }
        let end = self.rest().find(')').unwrap_or(self.rest().len());
        let inside = self.rest()[..end].trim().to_string();
        let start = self.at;
        self.at += end;
        self.part(start, Part::Value);
        if self.peek() == Some(')') {
            self.at += 1;
            self.part(self.at - 1, Part::Relation);
        }
        if low == "aggregate" {
            match Step::read(&inside) {
                Some(s) => self.out.aggregate = Some(s),
                None if inside.is_empty() => {}
                None => self.hint(start..start + end, "aggregate( ) needs the size of a step: aggregate(0.1), aggregate(10mb), aggregate(month)"),
            }
        } else if !inside.is_empty() {
            let mut p = Parser { s: &inside, at: 0, groups: 0, calls: 0, out: parse("") };
            self.out.range = p.test(&Pattern::default());
        }
        Some(None)
    }

    /// `key:value`, or `key>value`. None if it isn't one.
    #[allow(clippy::option_option)]
    fn key(&mut self) -> Option<Option<Query>> {
        let from = self.at;
        let (name, mut end) = self.key_name()?;
        let mut how = Pattern::default();
        let sign = self.s.as_bytes().get(end).copied();
        if sign == Some(b':') {
            end += 1;
        }
        let after = &self.s[end..];
        // A web address is a text.
        if sign == Some(b':') && after.starts_with("//") && words::file_key(&name).is_none() {
            return None;
        }
        self.at = end;
        self.part(from, Part::Key);
        let mut name = name;
        let mut only: Option<&'static str> = None;
        // Words that say how the value must fit stand before the key or after it: case:name:Foo, name:case:Foo.
        loop {
            let low = words::key_stem(&name);
            let taken = modifier(&name, &mut how);
            if !taken && matches!(low.as_str(), "file" | "files" | "folder" | "folders") {
                // Everything's file: and folder: are the same as @file and @folder.
                only = Some(if low.starts_with("file") { "file" } else { "folder" });
            } else if !taken {
                break;
            }
            let start = self.at;
            match self.key_name() {
                Some((n, e)) if self.s.as_bytes().get(e) == Some(&b':') && (!self.s[e + 1..].starts_with("//") || words::file_key(&n).is_some()) => {
                    name = n;
                    self.at = e + 1;
                    self.part(start, Part::Key);
                }
                _ => {
                    name.clear();
                    break;
                }
            }
        }
        let with = |q: Option<Query>| match only {
            Some(k) => {
                let kind = Query::Kind(vec![k.to_string()]);
                Some(q.map_or(kind.clone(), |q| all(vec![kind, q])))
            }
            None => q,
        };
        if name.is_empty() {
            let start = self.at;
            if how.fit == Fit::Regex {
                self.regex(&mut how)
            } else {
                self.pattern(&mut how, false)
            }
            self.part(start, Part::Value);
            return Some(with(if how.is_empty() { None } else { Some(Query::Text(how)) }));
        }
        // The key's own words for how to fit may follow it: name:regex:^a
        while let Some((n, e)) = self.key_name() {
            if self.s.as_bytes().get(e) != Some(&b':') || !modifier(&n, &mut how) {
                break;
            }
            let start = self.at;
            self.at = e + 1;
            self.part(start, Part::Key);
        }
        let key = match (words::file_key(&name), InfoPath::read_key(&name)) {
            (Some(k), _) => k.name.to_string(),
            (_, Some(p)) => p.key(),
            _ => words::key_stem(&name),
        };
        let start = self.at;
        let mut tests = vec![];
        loop {
            if let Some(t) = self.test(&how) {
                tests.push(t);
            }
            if self.peek() != Some(';') {
                break;
            }
            self.at += 1;
        }
        self.part(start, Part::Value);
        let value = self.s[start..self.at].to_string();
        Some(with(self.finish_key(key, tests, start..self.at, &value)))
    }

    /// Keys that mean something for the search itself.
    fn finish_key(&mut self, key: String, tests: Vec<Test>, at: Range<usize>, value: &str) -> Option<Query> {
        let list = |tests: &[Test]| -> Vec<String> {
            tests.iter().filter_map(|t| if let Test::Like(p) = t { p.plain().map(words::key_stem) } else { None }).collect()
        };
        match key.as_str() {
            "count" | "max" | "limit" => {
                match value.trim().parse::<usize>() {
                    Ok(n) => self.out.count = Some(n),
                    Err(_) if value.is_empty() => {}
                    Err(_) => self.hint(at, "count: needs a whole number: count:200"),
                }
                None
            }
            "dupe" | "dupes" | "duplicate" | "duplicates" | "unique" | "distinct" => {
                let t = match key.as_str() {
                    "unique" => Twins::Unique,
                    "distinct" => Twins::Distinct,
                    _ => Twins::Dupe,
                };
                let mut keys = list(&tests);
                if keys.is_empty() {
                    keys.push("name".into());
                }
                for k in &mut keys {
                    if let Some(f) = words::file_key(k) {
                        *k = f.name.to_string();
                    }
                }
                self.out.twins = Some((t, keys));
                None
            }
            "sort" | "order" | "group" | "view" | "columns" | "column" | "sort-ascending" | "sort-descending" | "zoom" => {
                self.hint(at, format!("{key}: is about how results are shown, so it belongs to the view, not to the search"));
                None
            }
            "empty" if tests.is_empty() => Some(Query::Key { key: "is".into(), tests: vec![Test::Like(Pattern::text("empty"))] }),
            "is" => {
                // attrib:rh means both; is:hidden;system means either.
                let mut each = vec![];
                for t in &tests {
                    let Test::Like(p) = t else { continue };
                    let w = words::key_stem(p.plain().unwrap_or(""));
                    if let Some(s) = words::STATES.iter().find(|s| s.0 == w || s.1.contains(&w.as_str())) {
                        each.push(Query::Key { key: "is".into(), tests: vec![Test::Like(Pattern::text(s.0))] });
                    } else if !w.is_empty() && w.chars().all(|c| words::STATES.iter().any(|s| s.2 == c)) {
                        each.push(all(w
                            .chars()
                            .map(|c| Query::Key {
                                key: "is".into(),
                                tests: vec![Test::Like(Pattern::text(words::STATES.iter().find(|s| s.2 == c).unwrap().0))],
                            })
                            .collect()));
                    } else if !w.is_empty() {
                        let near = words::closest(&w, words::STATES.iter().map(|s| s.0)).map_or(String::new(), |c| format!("; did you mean {c}?"));
                        self.hint(
                            at.clone(),
                            format!("{w} isn't one of the states a file can have ({}){near}", words::STATES.iter().map(|s| s.0).collect::<Vec<_>>().join(", ")),
                        );
                    }
                }
                // Several plain states are one test with alternatives.
                if each.len() > 1 && each.iter().all(|q| matches!(q, Query::Key { .. })) {
                    let tests = each.into_iter().flat_map(|q| if let Query::Key { tests, .. } = q { tests } else { vec![] }).collect();
                    return Some(Query::Key { key, tests });
                }
                if each.is_empty() { None } else { Some(one(each)) }
            }
            // `size:` alone is still being typed.
            _ if tests.is_empty() => None,
            _ => {
                if let Some(k) = words::file_key(&key) {
                    self.check(k, &tests, &at);
                } else if key.len() > 2 && !key.contains('.') {
                    // Not wrong, any info can have this name; but it may be a slip.
                    if let Some(c) = words::closest(&key, words::FILE_KEYS.iter().map(|k| k.name)) {
                        self.hint(at.clone(), format!("{key} isn't a key that files have; did you mean {c}?"));
                    }
                }
                // Values that must fit in different ways are tests of their own: every key then has one way for all.
                let way = |t: &Test| if let Test::Like(p) = t { Some((p.fit, p.exact)) } else { None };
                let mut groups: Vec<Vec<Test>> = vec![];
                for t in tests {
                    match groups.last_mut() {
                        Some(g) if g.iter().find_map(way).is_none_or(|w| way(&t).is_none_or(|x| x == w)) => g.push(t),
                        _ => groups.push(vec![t]),
                    }
                }
                Some(one(groups.into_iter().map(|tests| Query::Key { key: key.clone(), tests }).collect()))
            }
        }
    }

    /// Can the values be read as what the key holds?
    fn check(&mut self, k: &words::FileKey, tests: &[Test], at: &Range<usize>) {
        use crate::value::Kind;
        let now = crate::time::Now::here();
        let bad = |s: &str| -> bool {
            let r = crate::value::Reading::new(s, &now);
            match k.kind {
                Kind::Size => r.size.is_none(),
                Kind::Number => r.number.is_none(),
                Kind::Time => r.time.is_none() && r.age.is_none(),
                _ => false,
            }
        };
        let wrong = tests.iter().find_map(|t| match t {
            Test::Like(p) => p.plain().filter(|s| bad(s)).map(String::from),
            Test::Compare(_, s) => bad(s).then(|| s.clone()),
            Test::Between(a, b) => [a, b].into_iter().find(|s| !s.is_empty() && bad(s)).cloned(),
            _ => None,
        });
        if let Some(w) = wrong {
            let like = match k.kind {
                Kind::Size => "a size, like 100mb",
                Kind::Time => "a time, like 2026-07, today, last7days or <2h",
                _ => "a number",
            };
            self.hint(at.clone(), format!("{w} isn't {like}, so {}: finds nothing", k.name));
        }
    }

    /// The name of a key at the cursor, and where it ends (at the `:`, or at the `>` of `size>5mb`).
    fn key_name(&self) -> Option<(String, usize)> {
        let r = self.rest();
        if let Some(q) = r.strip_prefix('"') {
            let end = q.find('"')?;
            let after = self.at + 1 + end + 1;
            let name = &q[..end];
            return (self.s[after..].starts_with(':') && !name.trim().is_empty()).then(|| (name.to_string(), after));
        }
        if !r.starts_with(char::is_alphabetic) {
            return None;
        }
        let word = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
        let mut end = r.find(|c| !word(c))?;
        if r[end..].starts_with('.') {
            // p.album.year: an info of what it is connected with. Its names can stand in quotes.
            let mut quoted = false;
            let mut dot = false;
            end = r
                .char_indices()
                .find(|(_, c)| {
                    let ends = match c {
                        '"' if quoted || dot => {
                            quoted = !quoted;
                            false
                        }
                        c => !quoted && !word(*c) && *c != '.',
                    };
                    dot = *c == '.';
                    ends
                })?
                .0;
            InfoPath::read_key(&r[..end])?;
        }
        // One letter before the colon is a drive.
        if r[..end].chars().count() < 2 {
            return None;
        }
        let next = &r[end..];
        let more = next.starts_with(['>', '<']) && next[1..].starts_with(|c: char| c.is_ascii_digit() || c == '=');
        (next.starts_with(':') || more).then(|| (r[..end].to_string(), self.at + end))
    }

    /// One of the alternatives after a key.
    fn test(&mut self, how: &Pattern) -> Option<Test> {
        if how.fit == Fit::Regex {
            let mut p = how.clone();
            self.regex(&mut p);
            return if p.is_empty() { None } else { Some(Test::Like(p)) };
        }
        let r = self.rest();
        let op =
            [("<=", Op::LessOrSame), (">=", Op::MoreOrSame), ("<", Op::Less), (">", Op::More), ("=", Op::Same)].into_iter().find(|(s, _)| r.starts_with(s));
        if let Some((sign, op)) = op {
            // `<a size:>` : nothing follows, so the sign closes the group.
            let next = r[sign.len()..].chars().next();
            if !(sign == ">" && self.groups > 0 && next.is_none_or(|c| c.is_whitespace() || c == '>')) {
                self.at += sign.len();
                let mut p = Pattern::default();
                self.pattern(&mut p, true);
                let text = literal(&p);
                if p.pieces == [Piece::Some] || p.pieces == [Piece::Any] {
                    return Some(Test::Has);
                }
                if text.is_empty() {
                    return (op == Op::Same).then_some(Test::Empty);
                }
                if op == Op::Same && (how.exact != Exact::default() || p.has_wildcards()) {
                    return Some(Test::Like(Pattern { fit: Fit::Whole, exact: how.exact, pieces: p.pieces }));
                }
                return Some(Test::Compare(op, text));
            }
            return None;
        }
        let from = self.at;
        let mut p = how.clone();
        self.pattern(&mut p, true);
        let raw = &self.s[from..self.at];
        if raw == "\"\"" {
            return Some(Test::Empty);
        }
        if p.pieces == [Piece::Some] || p.pieces == [Piece::Any] {
            return Some(Test::Has);
        }
        // a..b, but not ../x or a../b
        if !p.has_wildcards()
            && let Some(text) = p.plain().filter(|_| !raw.contains('"'))
            && let Some((a, b)) = text.split_once("..")
        {
            let edge = |c: Option<char>| c.is_none_or(|c| !matches!(c, '/' | '\\' | '.'));
            // A colon belongs to a time of day here, 9:30, and not to another key.
            let plain =
                |s: &str| s.chars().all(|c| c.is_alphanumeric() || "-+.:%$€_".contains(c)) && (!s.contains(':') || s.starts_with(|c: char| c.is_ascii_digit()));
            if edge(a.chars().next_back()) && edge(b.chars().next()) && plain(a) && plain(b) && !(a.is_empty() && b.is_empty()) {
                return Some(match (a.is_empty(), b.is_empty()) {
                    (true, _) => Test::Compare(Op::LessOrSame, b.to_string()),
                    (_, true) => Test::Compare(Op::MoreOrSame, a.to_string()),
                    _ => Test::Between(a.to_string(), b.to_string()),
                });
            }
        }
        if p.is_empty() { None } else { Some(Test::Like(p)) }
    }

    /// Text up to the next space or sign. In a value (`listed`), `;` ends it too.
    fn pattern(&mut self, p: &mut Pattern, listed: bool) {
        let mut text = String::new();
        let mut brackets = 0usize;
        fn put(p: &mut Pattern, text: &mut String, x: Option<Piece>) {
            if !text.is_empty() {
                p.pieces.push(Piece::Text(std::mem::take(text)));
            }
            // Two stars next to each other are one: *""* is *, and *""** is **.
            match (p.pieces.last(), &x) {
                (Some(Piece::Some | Piece::Any), Some(Piece::Some)) => {}
                (Some(Piece::Some), Some(Piece::Any)) => *p.pieces.last_mut().unwrap() = Piece::Any,
                (Some(Piece::Any), Some(Piece::Any)) => {}
                _ => p.pieces.extend(x),
            }
        }
        while let Some(c) = self.peek() {
            match c {
                '"' => {
                    let from = self.at;
                    self.at += 1;
                    loop {
                        match self.peek() {
                            Some('"') if self.rest()[1..].starts_with('"') => {
                                text.push('"');
                                self.at += 2;
                            }
                            Some('"') => {
                                self.at += 1;
                                break;
                            }
                            Some(c) => {
                                text.push(c);
                                self.at += c.len_utf8();
                            }
                            None => {
                                self.hint(from..from + 1, "this quote is still open");
                                break;
                            }
                        }
                    }
                    continue;
                }
                c if c.is_whitespace() => break,
                // A | at the end of a word is one with a space behind it, or the end of a text still being typed.
                '|' => break,
                ';' if listed => break,
                '>' if self.closes_group() => break,
                '(' => brackets += 1,
                ')' if brackets > 0 => brackets -= 1,
                ')' if self.calls > 0 => break,
                '*' => {
                    self.at += 1;
                    let two = self.peek() == Some('*');
                    if two {
                        self.at += 1;
                    }
                    put(p, &mut text, Some(if two { Piece::Any } else { Piece::Some }));
                    continue;
                }
                '?' => {
                    self.at += 1;
                    put(p, &mut text, Some(Piece::One));
                    continue;
                }
                _ => {}
            }
            text.push(c);
            self.at += c.len_utf8();
        }
        put(p, &mut text, None);
    }

    /// A regular expression has signs of its own, so only a space ends it, or the bracket of the call it is in.
    fn regex(&mut self, p: &mut Pattern) {
        let mut text = String::new();
        let from = self.at;
        if self.peek() == Some('"') {
            let mut inner = Pattern::default();
            self.pattern(&mut inner, false);
            text = literal(&inner);
        } else {
            let mut brackets = 0usize;
            let mut escaped = false;
            while let Some(c) = self.peek() {
                match c {
                    c if c.is_whitespace() => break,
                    _ if escaped => {}
                    '(' => brackets += 1,
                    ')' if brackets > 0 => brackets -= 1,
                    ')' if self.calls > 0 => break,
                    '>' if brackets == 0 && self.closes_group() => break,
                    _ => {}
                }
                escaped = c == '\\' && !escaped;
                text.push(c);
                self.at += c.len_utf8();
            }
        }
        if let Err(e) = regex::Regex::new(&text) {
            let why = e.to_string();
            let why = why.lines().last().unwrap_or("").trim_start_matches("error: ").to_string();
            self.hint(from..self.at, format!("not a regular expression: {why}"));
        }
        if !text.is_empty() {
            p.pieces = vec![Piece::Text(text)];
        }
    }
}

fn not(q: Query) -> Query {
    match q {
        Query::Not(q) => *q,
        q => Query::Not(Box::new(q)),
    }
}

/// The text of a pattern whose wildcards are meant as signs.
fn literal(p: &Pattern) -> String {
    p.pieces
        .iter()
        .map(|x| match x {
            Piece::Text(s) => s.as_str(),
            Piece::Some => "*",
            Piece::Any => "**",
            Piece::One => "?",
        })
        .collect()
}

/// Where the bracket closes that was opened just before `s`.
fn closing(s: &str) -> Option<usize> {
    let (mut depth, mut quoted) = (0usize, false);
    for (i, c) in s.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted && depth == 0 => return Some(i),
            ')' if !quoted => depth -= 1,
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests;
