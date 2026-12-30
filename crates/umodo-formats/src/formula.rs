//! Formulas: values worked out from infos, in the search (`=size/children > 1mb`), as a column of a seek, in a wire
//! between two controls.
//!
//! ```text
//! width * height / 1000000
//! if(rating >= 4, "keep", "look again")
//! modified - created > 7d
//! round(p.album.duration / 1m) & " min"
//! ```
//!
//! * Names are infos, in the form of [`crate::infos`]; a name with spaces stands in square brackets, `[birth year]`.
//!   A hyphen between letters belongs to the name (`birth-year`); as a minus it needs spaces around it.
//! * Numbers may have a unit of size or time (`5mb`, `7d`), `2026-07-15` is a date, texts stand in quotes.
//! * `+ - * / ^`, `mod`, `&` (joins texts), `= != < <= > >=`, `and or not`.
//! * What isn't there is nothing: whatever is worked out with it is nothing, and no comparison with it is true.

use crate::infos::InfoPath;
use crate::time::{Now, Span, Time, read_duration};
use crate::value::{Value, number};
use std::cmp::Ordering;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum Formula {
    Value(V),
    Info(InfoPath),
    Not(Box<Formula>),
    Minus(Box<Formula>),
    Two(Op, Box<Formula>, Box<Formula>),
    Call(&'static str, Vec<Formula>),
}

/// What a formula works with.
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Nothing,
    Number(f64),
    Text(String),
    Flag(bool),
    /// Microseconds since 1970.
    Time(i64),
    Duration(i64),
    List(Vec<V>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Or,
    And,
    Same,
    Not,
    Less,
    LessOrSame,
    More,
    MoreOrSame,
    Join,
    Add,
    Take,
    Times,
    Over,
    Mod,
    Power,
}

impl Op {
    fn say(self) -> (&'static str, u8) {
        match self {
            Op::Or => ("or", 10),
            Op::And => ("and", 20),
            Op::Same => ("=", 30),
            Op::Not => ("!=", 30),
            Op::Less => ("<", 30),
            Op::LessOrSame => ("<=", 30),
            Op::More => (">", 30),
            Op::MoreOrSame => (">=", 30),
            Op::Join => ("&", 40),
            Op::Add => ("+", 50),
            Op::Take => ("-", 50),
            Op::Times => ("*", 60),
            Op::Over => ("/", 60),
            Op::Mod => ("mod", 60),
            Op::Power => ("^", 80),
        }
    }
}

/// Name, least and most values it takes, what it does.
pub const FUNCTIONS: &[(&str, usize, usize, &str)] = &[
    ("if", 2, 3, "if(what, then, else)"),
    ("sum", 1, 99, "all numbers together"),
    ("average", 1, 99, "the mean"),
    ("min", 1, 99, "the smallest"),
    ("max", 1, 99, "the largest"),
    ("count", 0, 99, "how many values there are"),
    ("first", 1, 99, "the first one that is there"),
    ("round", 1, 2, "round(number, digits)"),
    ("floor", 1, 1, "down to a whole number"),
    ("ceiling", 1, 1, "up to a whole number"),
    ("abs", 1, 1, "without its sign"),
    ("sqrt", 1, 1, "the square root"),
    ("length", 1, 1, "how many characters a text has"),
    ("lower", 1, 1, "in small letters"),
    ("upper", 1, 1, "in capitals"),
    ("contains", 2, 2, "contains(text, part): capitals and accents don't count"),
    ("replace", 3, 3, "replace(text, what, with)"),
    ("before", 2, 2, "before(text, sign): what stands before it"),
    ("after", 2, 2, "after(text, sign): what stands behind it"),
    ("number", 1, 1, "a text read as a number"),
    ("text", 1, 1, "anything as a text"),
    ("date", 1, 1, "a text read as a time"),
    ("now", 0, 0, "this moment"),
    ("today", 0, 0, "the start of this day"),
    ("age", 1, 1, "how long ago a time was"),
    ("format", 2, 2, "format(time, \"yyyy-MM-dd HH:mm\")"),
    ("year", 1, 1, "the year of a time"),
    ("month", 1, 1, "the month, 1 to 12"),
    ("day", 1, 1, "the day of the month"),
    ("days", 1, 1, "a duration in days"),
    ("hours", 1, 1, "a duration in hours"),
    ("has", 1, 1, "is there any value?"),
];

/// Where a formula is wrong, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong {
    pub at: usize,
    pub say: String,
}

/// What a formula asks for while it is worked out.
pub trait Infos {
    /// All values of an info.
    fn get(&self, path: &InfoPath) -> Vec<Value>;
}

impl<F: Fn(&InfoPath) -> Vec<Value>> Infos for F {
    fn get(&self, path: &InfoPath) -> Vec<Value> {
        self(path)
    }
}

pub fn parse(text: &str) -> Result<Formula, Wrong> {
    let mut p = Parser { s: text, at: 0, depth: 0 };
    let f = p.level(0)?;
    p.space();
    if p.at < text.len() {
        return Err(p.wrong("there is something here that belongs to nothing"));
    }
    Ok(f)
}

struct Parser<'a> {
    s: &'a str,
    at: usize,
    depth: usize,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.s[self.at..]
    }

    fn wrong(&self, say: &str) -> Wrong {
        Wrong { at: self.at, say: say.into() }
    }

    fn space(&mut self) {
        self.at += self.rest().len() - self.rest().trim_start().len();
    }

    fn sign(&mut self) -> Option<Op> {
        self.space();
        let r = self.rest();
        let word = |w: &str| {
            r.get(..w.len()).is_some_and(|x| x.eq_ignore_ascii_case(w))
                && !r[w.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_' || c == '(' && w == "mod")
        };
        for (w, op) in [("or", Op::Or), ("and", Op::And), ("mod", Op::Mod)] {
            if word(w) {
                return Some(op);
            }
        }
        [
            ("!=", Op::Not),
            ("<>", Op::Not),
            ("<=", Op::LessOrSame),
            (">=", Op::MoreOrSame),
            ("==", Op::Same),
            ("=", Op::Same),
            ("<", Op::Less),
            (">", Op::More),
            ("&", Op::Join),
            ("+", Op::Add),
            ("-", Op::Take),
            ("*", Op::Times),
            ("/", Op::Over),
            ("^", Op::Power),
        ]
        .into_iter()
        .find(|(w, _)| r.starts_with(w))
        .map(|x| x.1)
    }

    /// Everything that binds at least as tightly as `min`.
    fn level(&mut self, min: u8) -> Result<Formula, Wrong> {
        self.depth += 1;
        if self.depth > 100 {
            return Err(self.wrong("too many brackets in each other"));
        }
        let mut left = self.single()?;
        while let Some(op) = self.sign() {
            let (word, level) = op.say();
            if level < min {
                break;
            }
            let r = self.rest();
            self.at += if r.starts_with("==") || r.starts_with("<>") { 2 } else { word.len() };
            // 2^3^2 is 2^9; everything else goes from left to right.
            let right = self.level(if op == Op::Power { level } else { level + 1 })?;
            left = Formula::Two(op, Box::new(left), Box::new(right));
        }
        self.depth -= 1;
        Ok(left)
    }

    fn single(&mut self) -> Result<Formula, Wrong> {
        self.space();
        let r = self.rest();
        let Some(c) = r.chars().next() else { return Err(self.wrong("something is missing here")) };
        match c {
            '(' => {
                self.at += 1;
                let f = self.level(0)?;
                self.close()?;
                Ok(f)
            }
            '-' => {
                self.at += 1;
                Ok(match self.level(70)? {
                    Formula::Value(V::Number(n)) => Formula::Value(V::Number(-n)),
                    Formula::Value(V::Duration(n)) => Formula::Value(V::Duration(-n)),
                    f => Formula::Minus(Box::new(f)),
                })
            }
            '!' if !r.starts_with("!=") => {
                self.at += 1;
                Ok(Formula::Not(Box::new(self.level(70)?)))
            }
            '"' | '\'' => {
                let mut out = String::new();
                let mut chars = r.char_indices().skip(1).peekable();
                while let Some((i, x)) = chars.next() {
                    if x == c {
                        if chars.peek().is_some_and(|n| n.1 == c) {
                            chars.next();
                        } else {
                            self.at += i + 1;
                            return Ok(Formula::Value(V::Text(out)));
                        }
                    }
                    out.push(x);
                }
                Err(self.wrong("this text never ends"))
            }
            '[' => {
                let end = r.find(']').ok_or_else(|| self.wrong("a ] is missing"))?;
                let path = InfoPath::read(&r[1..end]).ok_or_else(|| self.wrong("this isn't the name of an info"))?;
                self.at += end + 1;
                Ok(Formula::Info(path))
            }
            c if c.is_ascii_digit() || (c == '.' && r[1..].starts_with(|c: char| c.is_ascii_digit())) => self.number(),
            c if c.is_alphabetic() => self.word(),
            _ => Err(self.wrong("this can't stand here")),
        }
    }

    fn close(&mut self) -> Result<(), Wrong> {
        self.space();
        if self.rest().starts_with(')') {
            self.at += 1;
            Ok(())
        } else {
            Err(self.wrong("a ) is missing"))
        }
    }

    fn number(&mut self) -> Result<Formula, Wrong> {
        let r = self.rest();
        // A date is one thing, not a subtraction.
        let b = r.as_bytes();
        if b.len() >= 10 && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() }) {
            let end = r.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '.' | '+'))).unwrap_or(r.len());
            if let Some(end) = [end, 10].into_iter().find(|&e| Time::read(&r[..e]).is_some()) {
                let date = Formula::Call("date", vec![Formula::Value(V::Text(r[..end].to_string()))]);
                self.at += end;
                return Ok(date);
            }
        }
        let digits = r.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '_')).unwrap_or(r.len());
        let n: f64 = r[..digits].replace('_', "").parse().map_err(|_| self.wrong("this isn't a number"))?;
        let unit = r[digits..].find(|c: char| !c.is_ascii_alphabetic() && c != '%').unwrap_or(r.len() - digits);
        let word = &r[digits..digits + unit];
        let v = if word.is_empty() {
            V::Number(n)
        } else if word == "%" {
            V::Number(n / 100.0)
        } else if let Some((s, _)) = crate::value::read_size(&r[..digits + unit]).filter(|_| !matches!(word, "b" | "k" | "m" | "g" | "t" | "p")) {
            V::Number(s)
        } else if let Some((d, _)) = read_duration(&r[..digits + unit]) {
            V::Duration(d)
        } else {
            return Err(Wrong { at: self.at + digits, say: format!("{word} isn't a unit; there are kb mb gb tb, s m h d w mo y, and %") });
        };
        self.at += digits + unit;
        Ok(Formula::Value(v))
    }

    fn word(&mut self) -> Result<Formula, Wrong> {
        let r = self.rest();
        let mut end = 0;
        for (i, c) in r.char_indices() {
            let next = r[i + c.len_utf8()..].chars().next();
            // A hyphen or a dot belongs to the name if a letter follows it.
            if c.is_alphanumeric() || c == '_' || (matches!(c, '-' | '.') && next.is_some_and(char::is_alphabetic)) {
                end = i + c.len_utf8();
            } else {
                break;
            }
        }
        let name = r[..end].to_string();
        let low = name.to_ascii_lowercase();
        if r[end..].starts_with('(') {
            let Some(&(f, least, most, _)) =
                FUNCTIONS.iter().find(|f| f.0 == low || matches!((f.0, low.as_str()), ("average", "mean" | "avg") | ("ceiling", "ceil") | ("length", "len")))
            else {
                let near = crate::query::words::closest(&low, FUNCTIONS.iter().map(|f| f.0)).map_or(String::new(), |c| format!("; did you mean {c}?"));
                return Err(self.wrong(&format!("there is no function {name}{near}")));
            };
            let start = self.at;
            self.at += end + 1;
            let mut args = vec![];
            self.space();
            if self.rest().starts_with(')') {
                self.at += 1;
            } else {
                loop {
                    args.push(self.level(0)?);
                    self.space();
                    if self.rest().starts_with([',', ';']) {
                        self.at += 1;
                        continue;
                    }
                    self.close()?;
                    break;
                }
            }
            if args.len() < least || args.len() > most {
                return Err(Wrong {
                    at: start,
                    say: format!("{f} takes {}, not {}", if least == most { least.to_string() } else { format!("{least} to {most}") }, args.len()),
                });
            }
            return Ok(Formula::Call(f, args));
        }
        self.at += end;
        Ok(match low.as_str() {
            "true" | "yes" => Formula::Value(V::Flag(true)),
            "false" | "no" => Formula::Value(V::Flag(false)),
            "nothing" => Formula::Value(V::Nothing),
            "not" => Formula::Not(Box::new(self.level(30)?)),
            _ => Formula::Info(InfoPath::read(&name).ok_or_else(|| self.wrong("this isn't the name of an info"))?),
        })
    }
}

impl V {
    pub fn from(v: &Value, now: &Now) -> V {
        match v {
            Value::Number(n) | Value::Amount(n, _) => V::Number(*n),
            Value::Flag(b) => V::Flag(*b),
            Value::Duration(d) => V::Duration(*d),
            Value::Time(..) | Value::Between(..) => v.span(&now.zone).map_or(V::Nothing, |s| V::Time(s.from)),
            Value::Json(serde_json::Value::Null) => V::Nothing,
            Value::Json(serde_json::Value::Array(a)) => V::List(a.iter().map(|x| V::from(&Value::read(x, None), now)).collect()),
            v => V::Text(v.say()),
        }
    }

    pub fn value(&self) -> Option<Value> {
        Some(match self {
            V::Nothing => return None,
            V::Number(n) => Value::Number(*n),
            V::Text(s) => Value::Text(s.clone()),
            V::Flag(b) => Value::Flag(*b),
            V::Time(t) => {
                let s = crate::time::utc_text(*t);
                Value::Time(Time::read(&s)?, s)
            }
            V::Duration(d) => Value::Duration(*d),
            V::List(l) => Value::Json(l.iter().filter_map(V::value).map(|v| v.write()).collect()),
        })
    }

    pub fn is_true(&self) -> bool {
        match self {
            V::Nothing => false,
            V::Flag(b) => *b,
            V::Number(n) => *n != 0.0,
            V::Text(s) => !s.is_empty(),
            V::List(l) => l.iter().any(V::is_true),
            V::Time(_) | V::Duration(_) => true,
        }
    }

    fn say(&self) -> String {
        match self {
            V::Nothing => String::new(),
            V::Number(n) => number(*n).to_string(),
            V::Text(s) => s.clone(),
            v => v.value().map_or(String::new(), |v| v.say()),
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            V::Number(n) => Some(*n),
            V::Flag(b) => Some(f64::from(u8::from(*b))),
            V::Text(s) => crate::value::read_amount(s).map(|x| x.0),
            V::List(l) if l.len() == 1 => l[0].number(),
            _ => None,
        }
    }
}

impl Formula {
    pub fn run(&self, infos: &dyn Infos, now: &Now) -> V {
        match self {
            Formula::Value(v) => v.clone(),
            Formula::Info(p) => {
                let mut l: Vec<V> = infos.get(p).iter().map(|v| V::from(v, now)).collect();
                match l.len() {
                    0 => V::Nothing,
                    1 => l.pop().unwrap(),
                    _ => V::List(l),
                }
            }
            Formula::Not(f) => V::Flag(!f.run(infos, now).is_true()),
            Formula::Minus(f) => match f.run(infos, now) {
                V::Duration(d) => V::Duration(-d),
                v => v.number().map_or(V::Nothing, |n| V::Number(-n)),
            },
            Formula::Two(Op::Or, a, b) => {
                let x = a.run(infos, now);
                if x.is_true() { V::Flag(true) } else { V::Flag(b.run(infos, now).is_true()) }
            }
            Formula::Two(Op::And, a, b) => V::Flag(a.run(infos, now).is_true() && b.run(infos, now).is_true()),
            Formula::Two(op, a, b) => two(*op, &a.run(infos, now), &b.run(infos, now)),
            Formula::Call("if", a) => {
                if a[0].run(infos, now).is_true() {
                    a[1].run(infos, now)
                } else {
                    a.get(2).map_or(V::Nothing, |f| f.run(infos, now))
                }
            }
            Formula::Call(name, a) => call(name, &a.iter().map(|f| f.run(infos, now)).collect::<Vec<_>>(), now),
        }
    }

    /// Every info it asks for.
    pub fn infos(&self) -> Vec<&InfoPath> {
        match self {
            Formula::Value(_) => vec![],
            Formula::Info(p) => vec![p],
            Formula::Not(f) | Formula::Minus(f) => f.infos(),
            Formula::Two(_, a, b) => a.infos().into_iter().chain(b.infos()).collect(),
            Formula::Call(_, a) => a.iter().flat_map(Formula::infos).collect(),
        }
    }

    /// Does it come to something else as time goes on?
    pub fn is_timely(&self) -> bool {
        match self {
            Formula::Value(_) | Formula::Info(_) => false,
            Formula::Not(f) | Formula::Minus(f) => f.is_timely(),
            Formula::Two(_, a, b) => a.is_timely() || b.is_timely(),
            Formula::Call(name, a) => matches!(*name, "now" | "today" | "age") || a.iter().any(Formula::is_timely),
        }
    }

    fn write(&self, f: &mut fmt::Formatter<'_>, min: u8) -> fmt::Result {
        let level = match self {
            Formula::Two(op, ..) => op.say().1,
            // `not a = b` turns the whole comparison around.
            Formula::Not(_) => 25,
            Formula::Minus(_) => 70,
            Formula::Value(V::Number(n)) if *n < 0.0 => 70,
            Formula::Value(V::Duration(n)) if *n < 0 => 70,
            _ => 90,
        };
        if level < min {
            write!(f, "(")?;
        }
        match self {
            Formula::Value(V::Text(s)) => write!(f, "\"{}\"", s.replace('"', "\"\""))?,
            Formula::Value(V::Duration(d)) => {
                // One unit is one number; several are a sum.
                let s = crate::time::duration_text(*d);
                let units = s.chars().filter(|c| c.is_ascii_alphabetic()).count() - usize::from(s.ends_with("ms") || s.ends_with("us"));
                if units == 1 { write!(f, "{s}")? } else { write!(f, "{}us", d)? }
            }
            Formula::Value(V::Nothing) => write!(f, "nothing")?,
            Formula::Value(v) => write!(f, "{}", v.say())?,
            Formula::Info(p) => {
                let s = p.to_string();
                let plain = s.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) && matches!(parse(&s), Ok(Formula::Info(ref q)) if q == p);
                if plain { write!(f, "{s}")? } else { write!(f, "[{s}]")? }
            }
            Formula::Not(a) => {
                write!(f, "not ")?;
                a.write(f, 30)?;
            }
            Formula::Minus(a) => {
                write!(f, "-")?;
                a.write(f, 80)?;
            }
            Formula::Two(op, a, b) => {
                let (word, l) = op.say();
                let (la, lb) = if *op == Op::Power { (l + 1, l) } else { (l, l + 1) };
                a.write(f, la)?;
                write!(f, " {word} ")?;
                b.write(f, lb)?;
            }
            Formula::Call("date", a) if matches!(a.as_slice(), [Formula::Value(V::Text(s))] if matches!(parse(s), Ok(Formula::Call("date", ref b)) if b == a)) =>
            {
                let Formula::Value(V::Text(s)) = &a[0] else { unreachable!() };
                write!(f, "{s}")?;
            }
            Formula::Call(name, a) => {
                write!(f, "{name}(")?;
                for (i, x) in a.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    x.write(f, 0)?;
                }
                write!(f, ")")?;
            }
        }
        if level < min { write!(f, ")") } else { Ok(()) }
    }
}

impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, 0)
    }
}

fn two(op: Op, a: &V, b: &V) -> V {
    let num = |f: fn(f64, f64) -> f64| match (a.number(), b.number()) {
        (Some(x), Some(y)) => Some(f(x, y)).filter(|n| n.is_finite()).map_or(V::Nothing, V::Number),
        _ => V::Nothing,
    };
    match op {
        Op::Join => V::Text(a.say() + &b.say()),
        _ if *a == V::Nothing || *b == V::Nothing => {
            // Only what is meant as a question about nothing is answered: x = nothing.
            match op {
                Op::Same => V::Flag(a == b),
                Op::Not => V::Flag(a != b),
                Op::Less | Op::LessOrSame | Op::More | Op::MoreOrSame => V::Flag(false),
                _ => V::Nothing,
            }
        }
        Op::Same => V::Flag(order(a, b) == Some(Ordering::Equal)),
        Op::Not => V::Flag(order(a, b) != Some(Ordering::Equal)),
        Op::Less => V::Flag(order(a, b).is_some_and(Ordering::is_lt)),
        Op::LessOrSame => V::Flag(order(a, b).is_some_and(Ordering::is_le)),
        Op::More => V::Flag(order(a, b).is_some_and(Ordering::is_gt)),
        Op::MoreOrSame => V::Flag(order(a, b).is_some_and(Ordering::is_ge)),
        Op::Add => match (a, b) {
            (V::Time(t), V::Duration(d)) | (V::Duration(d), V::Time(t)) => V::Time(t.saturating_add(*d)),
            (V::Duration(x), V::Duration(y)) => V::Duration(x.saturating_add(*y)),
            _ => num(|x, y| x + y),
        },
        Op::Take => match (a, b) {
            (V::Time(x), V::Time(y)) => V::Duration(x.saturating_sub(*y)),
            (V::Time(t), V::Duration(d)) => V::Time(t.saturating_sub(*d)),
            (V::Duration(x), V::Duration(y)) => V::Duration(x.saturating_sub(*y)),
            _ => num(|x, y| x - y),
        },
        Op::Times => match (a, b) {
            (V::Duration(d), n) | (n, V::Duration(d)) => n.number().map_or(V::Nothing, |n| V::Duration((*d as f64 * n) as i64)),
            _ => num(|x, y| x * y),
        },
        Op::Over => match (a, b) {
            (V::Duration(x), V::Duration(y)) => {
                if *y == 0 {
                    V::Nothing
                } else {
                    V::Number(*x as f64 / *y as f64)
                }
            }
            (V::Duration(d), n) => n.number().filter(|n| *n != 0.0).map_or(V::Nothing, |n| V::Duration((*d as f64 / n) as i64)),
            _ => num(|x, y| x / y),
        },
        Op::Mod => num(f64::rem_euclid),
        Op::Power => num(f64::powf),
        Op::Or | Op::And => unreachable!(),
    }
}

fn order(a: &V, b: &V) -> Option<Ordering> {
    match (a, b) {
        (V::List(l), x) if !matches!(x, V::List(_)) => l.iter().find_map(|v| order(v, x).filter(|o| o.is_eq())).or_else(|| l.first().and_then(|v| order(v, x))),
        (x, l @ V::List(_)) if !matches!(x, V::List(_)) => order(l, x).map(Ordering::reverse),
        (V::Time(x), V::Time(y)) | (V::Duration(x), V::Duration(y)) => Some(x.cmp(y)),
        (V::Text(x), V::Text(y)) => Some(crate::query::natural(&crate::fold::fold(x), &crate::fold::fold(y))),
        (V::Text(s), V::Time(_)) => Time::read(s).map(|t| V::Time(t.span(&jiff::tz::TimeZone::UTC).from)).and_then(|t| order(&t, b)),
        (V::Text(s), V::Duration(d)) => read_duration(s).map(|x| x.0.cmp(d)),
        (V::Time(_) | V::Duration(_), V::Text(_)) => order(b, a).map(Ordering::reverse),
        _ => a.number()?.partial_cmp(&b.number()?),
    }
}

fn call(name: &str, a: &[V], now: &Now) -> V {
    // Lists and single values alike: sum(c.price) and sum(1, 2, 3).
    let flat = || -> Vec<&V> {
        a.iter().flat_map(|v| if let V::List(l) = v { l.iter().collect::<Vec<_>>() } else { vec![v] }).filter(|v| **v != V::Nothing).collect()
    };
    let n = |f: fn(f64) -> f64| a[0].number().map(f).filter(|n| n.is_finite()).map_or(V::Nothing, V::Number);
    let text = |i: usize| if a[i] == V::Nothing { None } else { Some(a[i].say()) };
    let date = |f: fn(jiff::civil::DateTime) -> f64| match as_time(&a[0], now) {
        Some(t) => jiff::Timestamp::from_microsecond(t).map_or(V::Nothing, |t| V::Number(f(now.zone.to_datetime(t)))),
        None => V::Nothing,
    };
    match name {
        "sum" | "average" => {
            let l = flat();
            if !l.is_empty() && l.iter().all(|v| matches!(v, V::Duration(_))) {
                let s: i64 = l.iter().map(|v| if let V::Duration(d) = v { *d } else { 0 }).sum();
                return V::Duration(if name == "sum" { s } else { s / l.len() as i64 });
            }
            let l: Vec<f64> = l.iter().filter_map(|v| v.number()).collect();
            let s: f64 = l.iter().sum();
            if name == "sum" {
                V::Number(s)
            } else if l.is_empty() {
                V::Nothing
            } else {
                V::Number(s / l.len() as f64)
            }
        }
        "min" | "max" => {
            let mut best: Option<&V> = None;
            for v in flat() {
                let better = best.is_none_or(|b| order(v, b).is_some_and(|o| if name == "min" { o.is_lt() } else { o.is_gt() }));
                if better {
                    best = Some(v);
                }
            }
            best.cloned().unwrap_or(V::Nothing)
        }
        "count" => V::Number(flat().len() as f64),
        "first" => flat().first().map_or(V::Nothing, |v| (*v).clone()),
        "round" => {
            let k = 10f64.powi(a.get(1).and_then(V::number).unwrap_or(0.0) as i32);
            a[0].number().map_or(V::Nothing, |x| V::Number((x * k).round() / k))
        }
        "floor" => n(f64::floor),
        "ceiling" => n(f64::ceil),
        "abs" => {
            if let V::Duration(d) = a[0] {
                V::Duration(d.abs())
            } else {
                n(f64::abs)
            }
        }
        "sqrt" => n(f64::sqrt),
        "length" => text(0).map_or(V::Nothing, |s| V::Number(s.chars().count() as f64)),
        "lower" => text(0).map_or(V::Nothing, |s| V::Text(s.to_lowercase())),
        "upper" => text(0).map_or(V::Nothing, |s| V::Text(s.to_uppercase())),
        "contains" => V::Flag(match (text(0), text(1)) {
            (Some(x), Some(y)) => crate::fold::fold(&x).contains(&crate::fold::fold(&y)),
            _ => false,
        }),
        "replace" => match (text(0), text(1)) {
            (Some(x), Some(y)) if !y.is_empty() => V::Text(x.replace(&y, &a[2].say())),
            (Some(x), _) => V::Text(x),
            _ => V::Nothing,
        },
        "before" | "after" => match (text(0), text(1)) {
            (Some(x), Some(y)) => V::Text(match x.split_once(&y) {
                Some((b, e)) => if name == "before" { b } else { e }.to_string(),
                None => {
                    if name == "before" {
                        x
                    } else {
                        String::new()
                    }
                }
            }),
            _ => V::Nothing,
        },
        "number" => n(|x| x),
        "text" => V::Text(a[0].say()),
        "date" => as_time(&a[0], now).map_or(V::Nothing, V::Time),
        "now" => V::Time(now.at),
        "today" => crate::time::read_when("today", now).map_or(V::Nothing, |s: Span| V::Time(s.from)),
        "age" => as_time(&a[0], now).map_or(V::Nothing, |t| V::Duration(now.at - t)),
        "format" => match (as_time(&a[0], now), text(1)) {
            (Some(t), Some(how)) => V::Text(crate::time::format(t, &how, &now.zone)),
            _ => V::Nothing,
        },
        "year" => date(|d| f64::from(d.year())),
        "month" => date(|d| f64::from(d.month())),
        "day" => date(|d| f64::from(d.day())),
        "days" | "hours" => match &a[0] {
            V::Duration(d) => V::Number(*d as f64 / if name == "days" { crate::time::DAY } else { crate::time::HOUR } as f64),
            _ => V::Nothing,
        },
        "has" => V::Flag(!flat().is_empty()),
        _ => V::Nothing,
    }
}

fn as_time(v: &V, now: &Now) -> Option<i64> {
    match v {
        V::Time(t) => Some(*t),
        V::Text(s) => crate::time::read_when(s, now).map(|s| s.from),
        V::Number(n) => Time::read(&n.to_string()).map(|t| t.span(&now.zone).from),
        V::List(l) => l.first().and_then(|v| as_time(v, now)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn times_as_text() {
        assert_eq!(run("format(created, \"EEEE, d MMMM yyyy 'at' h:mm a\")"), "Thursday, 1 January 2026 at 12:00 AM");
        assert_eq!(run("format(modified, 'yy/MM/dd HH:mm:ss')"), "26/01/10 12:00:00");
        assert_eq!(run("format('no time', 'yyyy')"), "");
    }

    fn run(f: &str) -> String {
        let data = json!({
            "size": 3145728, "children": 3, "rating": 4, "birth-year": 1980, "title": "Bob Dylan", "created": "2026-01-01", "modified": "2026-01-10T12:00:00Z",
            "price": [2, 3.5, 4], "album.duration": {"duration": "42m"}, "empty": "", "cost": {"amount": 12, "unit": "EUR"}
        });
        let infos = |p: &InfoPath| -> Vec<Value> {
            let key = p.steps.iter().map(|s| crate::query::words::key_stem(&s.name)).collect::<Vec<_>>().join(".");
            match data.get(&key) {
                Some(serde_json::Value::Array(a)) => a.iter().map(|v| Value::read(v, None)).collect(),
                Some(v) => vec![Value::read(v, None)],
                None => vec![],
            }
        };
        match parse(f) {
            Ok(x) => {
                let s = x.to_string();
                assert_eq!(parse(&s).as_ref(), Ok(&x), "{f} -> {s}");
                x.run(&infos, &Now::fixed("2026-12-26T13:45:10Z")).say()
            }
            Err(e) => format!("{}: {}", e.at, e.say),
        }
    }

    #[test]
    fn working_things_out() {
        for (f, want) in [
            ("1 + 2 * 3", "7"),
            ("(1 + 2) * 3", "9"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("10 - 3 - 2", "5"),
            ("7 mod 3", "1"),
            ("1/0", ""),
            ("50%", "0.5"),
            ("size / children > 1mb", "false"),
            ("size / children >= 1mb", "true"),
            ("birth-year + 10", "1990"),
            ("[birth year] + 10", "1990"),
            ("rating - 1", "3"),
            ("if(rating >= 4, \"keep\", 'look again')", "keep"),
            ("modified - created > 7d", "true"),
            ("days(modified - created)", "9.5"),
            ("created + 1w", "2026-01-08T00:00:00Z"),
            ("round(p.album.duration / 1m) & \" min\"", "42 min"),
            ("sum(price)", "9.5"),
            ("average(price)", "3.1666666666666665"),
            ("max(price)", "4"),
            ("count(price)", "3"),
            ("price = 3.5", "true"),
            ("missing + 1", ""),
            ("missing > 1", "false"),
            ("missing = nothing", "true"),
            ("has(missing) or has(size)", "true"),
            ("not has(missing)", "true"),
            ("first(missing, title)", "Bob Dylan"),
            ("contains(title, \"DYLAN\")", "true"),
            ("before(title, \" \") & \"!\"", "Bob!"),
            ("upper(title)", "BOB DYLAN"),
            ("length(title)", "9"),
            ("year(modified)", "2026"),
            ("created < 2026-02-01", "true"),
            ("today() - 2026-12-25 = 1d", "true"),
            ("cost * 2", "24"),
            ("not rating = 4", "false"),
            ("title = \"bob dylan\"", "true"),
            ("\"say \"\"hi\"\"\"", "say \"hi\""),
            ("1.5h + 30m", "2h"),
            ("a.b.d", ""),
            ("true and not false", "true"),
            ("-(1 + 2)", "-3"),
            ("2026-07-15", "2026-07-15T00:00:00Z"),
        ] {
            assert_eq!(run(f), want, "{f}");
        }
    }

    #[test]
    fn what_is_wrong_is_said() {
        for (f, want) in [
            ("1 +", "something is missing"),
            ("(1", "a ) is missing"),
            ("roud(1)", "did you mean round"),
            ("\"abc", "never ends"),
            ("5 x", "belongs to nothing"),
            ("5zz", "isn't a unit"),
            ("if(1)", "takes 2 to 3"),
            ("", "missing"),
            ("* 2", "can't stand here"),
            ("[a", "a ] is missing"),
        ] {
            assert!(run(f).contains(want), "{f}: {}", run(f));
        }
        assert!(parse(&"(".repeat(10_000)).is_err());
    }

    #[test]
    fn any_formula_is_written_so_that_it_reads_the_same() {
        let mut rng = fastrand::Rng::with_seed(2);
        for _ in 0..20_000 {
            let f = any(&mut rng, 0);
            let s = f.to_string();
            assert_eq!(parse(&s).as_ref(), Ok(&f), "{s}");
        }
    }

    fn any(rng: &mut fastrand::Rng, depth: usize) -> Formula {
        let sub = |rng: &mut fastrand::Rng| Box::new(any(rng, depth + 1));
        match rng.u8(0..if depth > 3 { 4 } else { 9 }) {
            0 => Formula::Value(V::Number(f64::from(rng.i32(0..100)) / 4.0)),
            1 => Formula::Value(
                [V::Text("a \"b\"".into()), V::Flag(true), V::Nothing, V::Duration(90 * 60_000_000), V::Duration(7 * crate::time::DAY)][rng.usize(0..5)]
                    .clone(),
            ),
            2 => Formula::Info(InfoPath::read(["size", "birth year", "p.album.rating", "\"a.b\"", "or", "true", "x1"][rng.usize(0..7)]).unwrap()),
            3 => Formula::Call("date", vec![Formula::Value(V::Text("2026-07-15".into()))]),
            4 => Formula::Not(sub(rng)),
            5 => match *sub(rng) {
                Formula::Value(V::Number(n)) => Formula::Value(V::Number(-n)).pipe(|f| if n == 0.0 { Formula::Value(V::Number(1.0)) } else { f }),
                Formula::Value(V::Duration(n)) => Formula::Value(V::Duration(-n)),
                f => Formula::Minus(Box::new(f)),
            },
            6 => Formula::Call("max", vec![*sub(rng), *sub(rng)]),
            _ => {
                let op = [
                    Op::Or,
                    Op::And,
                    Op::Same,
                    Op::Not,
                    Op::Less,
                    Op::LessOrSame,
                    Op::More,
                    Op::MoreOrSame,
                    Op::Join,
                    Op::Add,
                    Op::Take,
                    Op::Times,
                    Op::Over,
                    Op::Mod,
                    Op::Power,
                ][rng.usize(0..15)];
                Formula::Two(op, sub(rng), sub(rng))
            }
        }
    }

    trait Pipe: Sized {
        fn pipe(self, f: impl FnOnce(Self) -> Self) -> Self {
            f(self)
        }
    }
    impl Pipe for Formula {}
}
