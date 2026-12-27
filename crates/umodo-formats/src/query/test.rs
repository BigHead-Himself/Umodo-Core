//! Comparing one value with what a search asks for.

use super::{Fit, Op, Pattern, Piece, Test};
use crate::fold::{Exact, fold_as, word_starts};
use crate::time::{Now, Span};
use crate::value::{Kind, Reading, Value};
use memchr::memmem::Finder;
use regex::Regex;

/// A [`Pattern`] made ready to be tried on many texts.
#[derive(Clone, Debug)]
pub struct TextMatcher {
    exact: Exact,
    how: How,
}

#[derive(Clone, Debug)]
enum How {
    Never,
    In(Box<Finder<'static>>),
    Word(String),
    Whole(String),
    Start(String),
    End(String),
    /// On the folded text.
    Wild(Regex),
    /// On the text as it is.
    Regex(Regex),
}

impl TextMatcher {
    pub fn new(p: &Pattern) -> TextMatcher {
        let exact = p.exact;
        if p.fit == Fit::Regex {
            let how =
                regex::RegexBuilder::new(p.plain().unwrap_or("")).case_insensitive(!exact.case).size_limit(20 << 20).build().map_or(How::Never, How::Regex);
            return TextMatcher { exact, how };
        }
        if p.has_wildcards() {
            return TextMatcher { exact, how: Regex::new(&wild(p)).map_or(How::Never, How::Wild) };
        }
        let s = fold_as(p.plain().unwrap_or(""), exact);
        let how = match p.fit {
            Fit::In | Fit::Regex => How::In(Box::new(Finder::new(&s).into_owned())),
            Fit::Word => How::Word(s),
            Fit::Whole => How::Whole(s),
            Fit::Start => How::Start(s),
            Fit::End => How::End(s),
        };
        TextMatcher { exact, how }
    }

    pub fn matches(&self, text: &str) -> bool {
        match &self.how {
            How::Regex(r) => return r.is_match(text),
            How::Never => return false,
            _ => {}
        }
        self.folded(&fold_as(text, self.exact))
    }

    /// The same for a text that has been folded the way this pattern wants it.
    pub fn folded(&self, t: &str) -> bool {
        match &self.how {
            How::In(f) => f.find(t.as_bytes()).is_some(),
            How::Whole(s) => t == s,
            How::Start(s) => t.starts_with(s.as_str()),
            How::End(s) => t.ends_with(s.as_str()),
            How::Word(s) => !s.is_empty() && t.match_indices(s.as_str()).any(|(i, _)| word_starts(t, i) && word_starts(t, i + s.len())),
            How::Wild(r) | How::Regex(r) => r.is_match(t),
            How::Never => false,
        }
    }

    pub fn exact(&self) -> Exact {
        self.exact
    }

    /// A regular expression is tried on the text as it is, never on a folded one.
    pub fn is_regex(&self) -> bool {
        matches!(self.how, How::Regex(_))
    }
}

/// Wildcards as a regular expression over folded text, with `/` for separators.
fn wild(p: &Pattern) -> String {
    let mut re = String::from("(?s)^");
    if matches!(p.fit, Fit::End) {
        re.push_str(".*");
    }
    // `a/**/b` is also a/b: between two separators, ** stands for any number of folders, or for none.
    let (mut after, mut skip) = (!matches!(p.fit, Fit::End), false);
    for (i, x) in p.pieces.iter().enumerate() {
        match x {
            Piece::Text(s) => {
                let s = if std::mem::take(&mut skip) { &s[1..] } else { s };
                re.push_str(&regex::escape(&fold_as(s, p.exact)));
                after = if s.is_empty() { after } else { s.ends_with(['/', '\\']) };
                continue;
            }
            Piece::Any if after && matches!(p.pieces.get(i + 1), Some(Piece::Text(s)) if s.starts_with(['/', '\\'])) => {
                re.push_str(r"(?:.*[/\\])?");
                skip = true;
                continue;
            }
            Piece::Some => re.push_str(r"[^/\\]*"),
            Piece::Any => re.push_str(".*"),
            Piece::One => re.push_str(r"[^/\\]"),
        }
        after = false;
    }
    if !matches!(p.fit, Fit::Start) {
        re.push('$');
    }
    re
}

/// A [`Test`] made ready to be tried on many values.
#[derive(Clone, Debug)]
pub struct Matcher {
    now: Now,
    what: What,
}

#[derive(Clone, Debug)]
enum What {
    Has,
    Empty,
    Like(TextMatcher, Reading, bool),
    Compare(Op, Reading, String),
    Between(Reading, Reading, String, String),
}

impl Matcher {
    pub fn new(t: &Test, now: &Now) -> Matcher {
        let what = match t {
            Test::Has => What::Has,
            Test::Empty => What::Empty,
            Test::Like(p) => {
                // `rating:4` is a number too, but `whole:4` and `4*` are only about the text.
                let r = p.plain().filter(|_| p.fit == Fit::In).map_or_else(Reading::default, |s| Reading::new(s, now));
                What::Like(TextMatcher::new(p), r, p.fit == Fit::In)
            }
            Test::Compare(op, s) => What::Compare(*op, Reading::new(s, now), fold_as(s, Exact::default())),
            Test::Between(a, b) => What::Between(Reading::new(a, now), Reading::new(b, now), fold_as(a, Exact::default()), fold_as(b, Exact::default())),
        };
        Matcher { now: now.clone(), what }
    }

    /// A key that has no value at all.
    pub fn matches_nothing(&self) -> bool {
        matches!(self.what, What::Empty)
    }

    pub fn matches(&self, v: &Value) -> bool {
        // A list fits if one of its values does.
        if let Value::Json(serde_json::Value::Array(a)) = v {
            return if a.is_empty() { self.matches_nothing() } else { a.iter().any(|x| self.matches(&Value::read(x, None))) };
        }
        match &self.what {
            What::Has => !matches!(v, Value::Text(s) if s.is_empty()) && !matches!(v, Value::Json(serde_json::Value::Null)),
            What::Empty => matches!(v, Value::Text(s) if s.is_empty()) || matches!(v, Value::Json(serde_json::Value::Null)),
            What::Like(p, r, plain) => {
                if *plain {
                    match v {
                        // 4 is 4 and 4.0, but not 14 or 4.5.
                        Value::Number(n) | Value::Amount(n, _) => {
                            if let Some((a, _)) = r.number.filter(|_| !has_unit(r)) {
                                return *n == a;
                            }
                            // A size has units: a file of 1536 bytes is found by size:1.5kb.
                            if let Some((a, b)) = r.size {
                                return a <= *n && *n < b;
                            }
                        }
                        Value::Flag(b) => return r.flag == Some(*b),
                        Value::Time(..) | Value::Between(..) => {
                            if let (Some(s), Some(t)) = (v.span(&self.now.zone), r.time) {
                                return s.meets(&t);
                            }
                            if let (Some(s), Some(a)) = (v.span(&self.now.zone), r.age) {
                                return s.meets(&Span { from: a, to: self.now.at + 1 });
                            }
                        }
                        Value::Duration(d) => {
                            if let Some((a, b)) = r.duration {
                                return a <= *d && *d < b;
                            }
                        }
                        _ => {}
                    }
                }
                p.matches(&v.say())
            }
            What::Compare(op, r, s) => self.compare(v, *op, r, s),
            What::Between(a, b, sa, sb) => self.compare(v, Op::MoreOrSame, a, sa) && self.compare(v, Op::LessOrSame, b, sb),
        }
    }

    /// The whole numbers that fit, from and up to but not including, if the test is about nothing but numbers. An index
    /// can go through millions of sizes with it. None: every value has to be tried.
    pub fn whole_numbers(&self) -> Option<std::ops::Range<u64>> {
        let at = |x: f64| if x <= 0.0 { 0 } else { x.min(1.8e19) as u64 };
        let from = |x: f64| at(x.ceil());
        let one = |op: Op, r: &Reading| {
            let a = r.number.filter(|_| !has_unit(r)).or(r.size)?.0;
            Some(match op {
                Op::Less => 0..from(a),
                Op::LessOrSame if a < 0.0 => 0..0,
                Op::LessOrSame => 0..at(a.floor()) + 1,
                Op::More if a < 0.0 => 0..u64::MAX,
                Op::More => at(a.floor()) + 1..u64::MAX,
                Op::MoreOrSame => from(a)..u64::MAX,
                Op::Same if a < 0.0 || a.fract() != 0.0 => 0..0,
                Op::Same => at(a)..at(a) + 1,
            })
        };
        match &self.what {
            What::Has => Some(0..u64::MAX),
            What::Empty => Some(0..0),
            What::Like(_, r, true) => {
                if r.number.is_some() && !has_unit(r) {
                    return one(Op::Same, r);
                }
                r.size.map(|(a, b)| from(a)..from(b))
            }
            What::Like(..) => None,
            What::Compare(op, r, _) => one(*op, r),
            What::Between(a, b, ..) => {
                let (a, b) = (one(Op::MoreOrSame, a)?, one(Op::LessOrSame, b)?);
                Some(a.start.max(b.start)..a.end.min(b.end))
            }
        }
    }

    /// The same for moments, in microseconds.
    pub fn moments(&self) -> Option<std::ops::Range<i64>> {
        const NEVER: std::ops::Range<i64> = 0..0;
        let one = |op: Op, r: &Reading| {
            if let Some(w) = r.time {
                return Some(match op {
                    Op::Less => i64::MIN..w.from,
                    Op::More => w.to..i64::MAX,
                    Op::LessOrSame => i64::MIN..w.to,
                    Op::MoreOrSame => w.from..i64::MAX,
                    Op::Same => w.from..w.to,
                });
            }
            let a = r.age?;
            Some(match op {
                Op::More | Op::MoreOrSame => i64::MIN..a,
                Op::Less | Op::LessOrSame => a..self.now.at + 1,
                Op::Same => a..a + 1,
            })
        };
        match &self.what {
            What::Has => Some(i64::MIN..i64::MAX),
            What::Empty => Some(NEVER),
            What::Like(_, r, true) => r.time.map(|t| t.from..t.to).or(r.age.map(|a| a..self.now.at + 1)),
            What::Like(..) => None,
            What::Compare(op, r, _) => one(*op, r),
            What::Between(a, b, ..) => {
                let (a, b) = (one(Op::MoreOrSame, a)?, one(Op::LessOrSame, b)?);
                Some(a.start.max(b.start)..a.end.min(b.end))
            }
        }
    }

    fn compare(&self, v: &Value, op: Op, r: &Reading, s: &str) -> bool {
        fn by<T: PartialOrd>(op: Op, x: T, a: T, b: T, step: bool) -> bool {
            // With a step (1 KB, July) the bound is a stretch: more than it is past its end, less is before its start.
            match op {
                Op::Less => x < a,
                Op::More => {
                    if step {
                        x >= b
                    } else {
                        x > b
                    }
                }
                Op::LessOrSame => {
                    if step {
                        x < b
                    } else {
                        x <= b
                    }
                }
                Op::MoreOrSame => x >= a,
                Op::Same => {
                    if step {
                        a <= x && x < b
                    } else {
                        x == a
                    }
                }
            }
        }
        match v {
            Value::Number(n) | Value::Amount(n, _) => {
                if let Some((a, b)) = r.number.filter(|_| !has_unit(r)) {
                    return by(op, *n, a, b, false);
                }
                // `size:>1kb` means more than 1024 bytes; only `size:1kb` is about the step.
                if let Some((a, _)) = r.size {
                    return by(op, *n, a, a, false);
                }
            }
            Value::Flag(b) => return r.flag.is_some_and(|f| op == Op::Same && f == *b),
            Value::Duration(d) => {
                if let Some((a, _)) = r.duration {
                    return by(op, *d, a, a, false);
                }
            }
            _ => {}
        }
        if (!matches!(v, Value::Text(_)) || r.number.is_none())
            && let Some(t) = v.span(&self.now.zone)
        {
            if let Some(want) = r.time {
                return match op {
                    Op::Less => t.from < want.from,
                    Op::More => t.to > want.to,
                    Op::LessOrSame => t.from < want.to,
                    Op::MoreOrSame => t.to > want.from,
                    Op::Same => want.from <= t.from && t.to <= want.to,
                };
            }
            if let Some(a) = r.age {
                // How old it is, so more is earlier.
                return match op {
                    Op::More | Op::MoreOrSame => t.from < a,
                    Op::Less | Op::LessOrSame => t.to > a && t.from <= self.now.at,
                    Op::Same => t.has(a),
                };
            }
        }
        if let (Some(x), Some((a, b))) = (v.number(), r.number) {
            return by(op, x, a, b, false);
        }
        if let (Some(x), Some((a, _))) = (v.duration(), r.duration) {
            return by(op, x, a, a, false);
        }
        // Two texts: by the alphabet, numbers in them by their size.
        let t = fold_as(&v.say(), Exact::default());
        let o = natural(&t, s);
        match op {
            Op::Less => o.is_lt(),
            Op::More => o.is_gt() && !t.starts_with(s),
            Op::LessOrSame => o.is_le() || t.starts_with(s),
            Op::MoreOrSame => o.is_ge(),
            Op::Same => o.is_eq(),
        }
    }
}

/// `5mb` rather than `5`.
fn has_unit(r: &Reading) -> bool {
    matches!(r.size, Some((x, y)) if y - x > 1.0)
}

/// `file2` before `file10`.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let digits = |s: &[u8], from: usize| -> (usize, usize) {
                let start = from + s[from..].iter().take_while(|c| **c == b'0').count();
                (start, start + s[start..].iter().take_while(|c| c.is_ascii_digit()).count())
            };
            let ((x, xe), (y, ye)) = (digits(a, i), digits(b, j));
            let o = (xe - x).cmp(&(ye - y)).then_with(|| a[x..xe].cmp(&b[y..ye]));
            if o.is_ne() {
                return o;
            }
            (i, j) = (xe, ye);
        } else {
            if a[i] != b[j] {
                return a[i].cmp(&b[j]);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// What a key that files have is, for values given as plain numbers.
#[allow(dead_code)]
pub fn kind_of(key: &str) -> Option<Kind> {
    super::words::file_key(key).map(|k| k.kind)
}
