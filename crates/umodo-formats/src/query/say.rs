//! A search written out again, as text to type and in plain words.

use super::words;
use super::{Fit, Op, Pattern, Piece, Query, Relation, Search, Test, Twins};
use crate::arrange::Step;
use crate::infos::InfoPath;
use crate::time::{Now, Span, say as say_time};
use crate::value::{Kind, Reading, size_text};
use std::fmt;

// ---- As text to type ----

/// Which signs end a text here, so that it needs quotes.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Word,
    Value,
}

/// Safe without quotes anywhere.
fn safe(s: &str) -> bool {
    s.chars().all(|c| {
        c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '\\' | ',' | '+' | '~' | '\'' | '&' | '%' | '$' | '{' | '}' | '[' | ']' | '^' | '`')
    })
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn text(p: &Pattern, place: Place) -> String {
    if p.fit == Fit::Regex {
        let s = p.plain().unwrap_or("");
        let plain = !s.is_empty()
            && !s.starts_with("//")
            && !s.ends_with('\\')
            && !s.contains(['"', '>', ';', '|', ':'])
            && !s.contains(char::is_whitespace)
            && super::closing(&format!("{s})")) == Some(s.len());
        return if plain { s.to_string() } else { quoted(s) };
    }
    if p.pieces.is_empty() {
        return "\"\"".into();
    }
    // `C:/Users`: the colon of a drive needs no quotes.
    let drive = |s: &str| s.len() > 2 && s.as_bytes()[0].is_ascii_alphabetic() && s[1..].starts_with(":/") && safe(&s[2..]);
    let word = matches!(p.pieces.as_slice(), [Piece::Text(s)] if place == Place::Word && matches!(s.as_str(), "OR" | "AND" | "NOT"));
    p.pieces
        .iter()
        .map(|x| match x {
            Piece::Some => "*".to_string(),
            Piece::Any => "**".to_string(),
            Piece::One => "?".to_string(),
            Piece::Text(s) if !word && (safe(s) || drive(s)) && !s.starts_with("//") && !(place == Place::Value && s.contains("..")) => s.clone(),
            Piece::Text(s) => quoted(s),
        })
        .collect()
}

fn name(s: &str) -> String {
    if safe(s) { s.to_string() } else { quoted(s) }
}

fn modifiers(p: &Pattern) -> String {
    let mut out = String::new();
    if p.exact.case {
        out.push_str("case:");
    }
    if p.exact.accents {
        out.push_str("accents:");
    }
    out.push_str(match p.fit {
        Fit::In => "",
        Fit::Whole => "whole:",
        Fit::Word => "word:",
        Fit::Start => "start:",
        Fit::End => "end:",
        Fit::Regex => "regex:",
    });
    out
}

impl fmt::Display for Test {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let operand = |s: &str| {
            let p = Pattern { pieces: vec![Piece::Text(s.into())], ..Default::default() };
            text(&p, Place::Value)
        };
        match self {
            Test::Has => write!(f, "*"),
            Test::Empty => write!(f, "\"\""),
            Test::Like(p) => write!(f, "{}{}", modifiers(p), text(p, Place::Value)),
            Test::Compare(op, s) => write!(f, "{}{}", op.sign(), operand(s)),
            Test::Between(a, b) => write!(f, "{a}..{b}"),
        }
    }
}

fn key_text(k: &str) -> String {
    let path = InfoPath::read_key(k).is_some();
    if k.chars().all(|c| c.is_alphanumeric() || c == '-' || path && c == '.') && k.chars().count() > 1 && k.starts_with(char::is_alphabetic) {
        k.into()
    } else {
        quoted(k)
    }
}

impl Query {
    fn needs_group(&self) -> bool {
        matches!(self, Query::All(_) | Query::One(_))
    }

    fn write(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let inner = |q: &Query, f: &mut fmt::Formatter<'_>| if q.needs_group() { write!(f, "<{q}>") } else { write!(f, "{q}") };
        match self {
            Query::Any => Ok(()),
            Query::All(l) => {
                for (i, q) in l.iter().enumerate() {
                    if i > 0 {
                        write!(f, " ")?;
                    }
                    // What follows must not become a part of a formula.
                    let formula = match q {
                        Query::Not(q) => q,
                        q => q,
                    };
                    match formula {
                        Query::Formula(s) if l.get(i + 1).is_some_and(|n| super::goes_on(s, &n.to_string())) => write!(f, "<{q}>")?,
                        _ => inner(q, f)?,
                    }
                }
                Ok(())
            }
            Query::One(l) => {
                for (i, q) in l.iter().enumerate() {
                    if i > 0 {
                        write!(f, " | ")?;
                    }
                    write!(f, "{q}")?;
                }
                Ok(())
            }
            Query::Not(q) => {
                write!(f, "!")?;
                inner(q, f)
            }
            Query::Kind(l) => write!(f, "@{}", l.iter().map(|s| name(s)).collect::<Vec<_>>().join(";")),
            Query::Tag(l) => write!(f, "#{}", l.iter().map(|s| name(s)).collect::<Vec<_>>().join(";")),
            Query::Text(p) => write!(f, "{}{}", modifiers(p), text(p, Place::Word)),
            Query::Key { key, tests } => {
                // The way to fit stands before the key, and counts for all its values.
                let how = tests.iter().find_map(|t| if let Test::Like(p) = t { Some(modifiers(p)) } else { None }).unwrap_or_default();
                let values: Vec<String> = tests.iter().map(|t| if let Test::Like(p) = t { text(p, Place::Value) } else { t.to_string() }).collect();
                write!(f, "{how}{}:{}", key_text(key), values.join(";"))
            }
            Query::Near { relation, of } => write!(f, "{}({of})", relation.word()),
            Query::Formula(s) => write!(f, "={s}"),
        }
    }
}

impl fmt::Display for Query {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f)
    }
}

impl fmt::Display for Search {
    /// The search in its tidy form; [`super::parse`] reads the same search out of it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = vec![];
        let more = self.count.is_some() || self.twins.is_some() || self.aggregate.is_some() || self.range.is_some();
        if self.query != Query::Any {
            let one = matches!(self.query, Query::One(_));
            out.push(if more && one { format!("<{}>", self.query) } else { self.query.to_string() });
        }
        if let Some(a) = self.aggregate {
            out.push(format!("aggregate({a})"));
        }
        if let Some(r) = &self.range {
            out.push(format!("range({r})"));
        }
        if let Some((t, keys)) = &self.twins {
            let w = match t {
                Twins::Dupe => "dupe",
                Twins::Unique => "unique",
                Twins::Distinct => "distinct",
            };
            out.push(format!("{w}:{}", keys.iter().map(|k| name(k)).collect::<Vec<_>>().join(";")));
        }
        if let Some(n) = self.count {
            out.push(format!("count:{n}"));
        }
        write!(f, "{}", out.join(" "))
    }
}

// ---- In plain words ----

/// What the search looks for, in plain English, with the dates and sizes that its words stand for.
pub fn explain(s: &Search, now: &Now) -> String {
    let mut out = match &s.query {
        Query::Any => "Everything".to_string(),
        q => capital(&phrase(q, now)),
    };
    if let Some(a) = s.aggregate {
        out += &match a {
            Step::Each => ", each value by itself".to_string(),
            Step::Number(_) => format!(", in steps of {a}"),
            Step::Letters(_) => format!(", bundled by the first {a}"),
            Step::Time(..) => format!(", bundled by {a}"),
        };
    }
    if let Some(r) = &s.range {
        out += &format!(", only values {}", test(r, None, now, false));
    }
    if let Some((t, keys)) = &s.twins {
        let k = keys.iter().map(|k| known(k).0).collect::<Vec<_>>().join(" and ");
        out += &match t {
            Twins::Dupe => format!(", only those that share {k} with another"),
            Twins::Unique => format!(", only those that share {k} with no other"),
            Twins::Distinct => format!(", one for each {}", k.trim_start_matches("the ")),
        };
    }
    if let Some(n) = s.count {
        out += &format!(", at most {n}");
    }
    out + "."
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

fn list(v: &[String], word: &str) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [a @ .., b] => format!("{} {word} {b}", a.join(", ")),
    }
}

fn many(kind: &str) -> String {
    let k = words::key_stem(kind).replace('-', " ");
    if let Some(d) = words::is_disk(kind) {
        return if d == "disk" { "files and folders".into() } else { format!("{d}s") };
    }
    if k.ends_with('s') || !k.chars().all(|c| c.is_alphabetic() || c == ' ') {
        return k;
    }
    match k.as_str() {
        "audio" | "code" => return format!("{k} files"),
        "compressed" => return "compressed files".into(),
        "executable" => return "programs".into(),
        _ => {}
    }
    match k.strip_suffix('y') {
        Some(b) if !b.ends_with(['a', 'e', 'o', 'u']) => format!("{b}ies"),
        _ if k.ends_with(['x', 'z']) || k.ends_with("ch") || k.ends_with("sh") => format!("{k}es"),
        _ => format!("{k}s"),
    }
}

/// `songs with a rating above 4, whose parent is …`
fn phrase(q: &Query, now: &Now) -> String {
    match q {
        Query::One(l) if l.iter().any(has_kind) || l.iter().any(|q| matches!(q, Query::All(_))) => {
            list(&l.iter().map(|q| phrase(q, now)).collect::<Vec<_>>(), "or")
        }
        Query::All(l) => {
            let kinds: Vec<&Query> = l.iter().filter(|q| matches!(q, Query::Kind(_))).collect();
            let noun = match kinds.first() {
                Some(Query::Kind(k)) => list(&k.iter().map(|k| many(k)).collect::<Vec<_>>(), "or"),
                _ => "things".to_string(),
            };
            let first = l.iter().position(|q| matches!(q, Query::Kind(_)));
            let rest: Vec<String> = l.iter().enumerate().filter(|(i, _)| Some(*i) != first).map(|(_, q)| clause(q, now, false)).collect();
            format!("{noun} {}", list(&rest, "and"))
        }
        Query::Kind(k) => list(&k.iter().map(|k| many(k)).collect::<Vec<_>>(), "or"),
        Query::Any => "anything".into(),
        q => format!("things {}", clause(q, now, false)),
    }
}

fn has_kind(q: &Query) -> bool {
    match q {
        Query::Kind(_) => true,
        Query::All(l) => l.iter().any(has_kind),
        _ => false,
    }
}

fn say_pattern(p: &Pattern, now_not: bool, of: &str) -> String {
    say_patterns(&[p], now_not, of)
}

/// Several that fit in the same way: `with “a” or “b” in the name`.
fn say_patterns(all: &[&Pattern], now_not: bool, of: &str) -> String {
    let p = all[0];
    let t = list(&all.iter().map(|p| literal(p)).collect::<Vec<_>>(), if p.has_wildcards() || p.fit == Fit::Regex { "or" } else { "” or “" })
        .replace(" ” or “ ", "” or “")
        .replace(", ", "”, “");
    let exact = match (p.exact.case, p.exact.accents) {
        (true, true) => " (capitals and accents count)",
        (true, false) => " (capitals count)",
        (false, true) => " (accents count)",
        _ => "",
    };
    let s = match (p.fit, p.has_wildcards(), now_not) {
        (Fit::Regex, _, false) => format!("whose {of} fits the regular expression {t}"),
        (Fit::Regex, _, true) => format!("whose {of} doesn't fit the regular expression {t}"),
        (_, true, false) => format!("whose {of} has the form {t}"),
        (_, true, true) => format!("whose {of} hasn't the form {t}"),
        (Fit::In, _, false) => format!("with “{t}” in the {of}"),
        (Fit::In, _, true) => format!("without “{t}” in the {of}"),
        (Fit::Word, _, false) => format!("with the word “{t}” in the {of}"),
        (Fit::Word, _, true) => format!("without the word “{t}” in the {of}"),
        (Fit::Whole, _, false) => format!("whose {of} is “{t}”"),
        (Fit::Whole, _, true) => format!("whose {of} isn't “{t}”"),
        (Fit::Start, _, false) => format!("whose {of} starts with “{t}”"),
        (Fit::Start, _, true) => format!("whose {of} doesn't start with “{t}”"),
        (Fit::End, _, false) => format!("whose {of} ends with “{t}”"),
        (Fit::End, _, true) => format!("whose {of} doesn't end with “{t}”"),
    };
    s + exact
}

fn literal(p: &Pattern) -> String {
    super::literal(p)
}

/// A condition, or its opposite.
fn clause(q: &Query, now: &Now, not: bool) -> String {
    let no = if not { "not " } else { "" };
    match q {
        Query::Any => String::new(),
        Query::Not(q) => clause(q, now, !not),
        Query::All(_) | Query::One(_) if not => format!("but not {}", phrase(q, now)),
        Query::All(l) => list(&l.iter().map(|q| clause(q, now, false)).collect::<Vec<_>>(), "and"),
        Query::One(l)
            if l.iter().all(|q| matches!(q, Query::Text(p) if !p.is_path() && !p.has_wildcards() && p.fit == Fit::In && p.exact == Default::default())) =>
        {
            let all: Vec<&Pattern> = l.iter().filter_map(|q| if let Query::Text(p) = q { Some(p) } else { None }).collect();
            say_patterns(&all, false, "name")
        }
        Query::One(l) => format!("({})", list(&l.iter().map(|q| clause(q, now, false)).collect::<Vec<_>>(), "or")),
        Query::Kind(k) => format!("that are {no}{}", list(&k.iter().map(|k| many(k)).collect::<Vec<_>>(), "or")),
        Query::Tag(t) => format!("{no}tagged {}", list(&t.iter().map(|t| format!("#{t}")).collect::<Vec<_>>(), "or")),
        Query::Text(p) => say_pattern(p, not, if p.is_path() { "path" } else { "name" }),
        Query::Formula(f) => format!("for which {f} is {}", if not { "false" } else { "true" }),
        Query::Near { relation, of } => {
            let what = phrase(of, now);
            let some = matches!(**of, Query::Any);
            match (relation, not, some) {
                (Relation::Relative, false, _) => format!("connected to {what}"),
                (Relation::Relative, true, _) => format!("not connected to {what}"),
                (Relation::Ancestor, false, _) => format!("somewhere below {what}"),
                (Relation::Ancestor, true, _) => format!("not below {what}"),
                (r, false, true) => format!("that have a {}", r.word()),
                (r, true, true) => format!("without a {}", r.word()),
                (r, false, _) => format!("with a {} among {what}", r.word()),
                (r, true, _) => format!("without a {} among {what}", r.word()),
            }
        }
        Query::Key { key, tests } => key_clause(key, tests, now, not),
    }
}

fn known(key: &str) -> (String, Option<Kind>) {
    match (words::file_key(key), InfoPath::read_key(key)) {
        (Some(k), _) => (k.say.to_string(), Some(k.kind)),
        (_, Some(p)) => (p.say(), p.steps.last().and_then(|s| words::file_key(&s.name)).map(|k| k.kind).filter(|k| *k != Kind::Text)),
        _ => (format!("the {}", key.replace('-', " ")), None),
    }
}

fn key_clause(key: &str, tests: &[Test], now: &Now, not: bool) -> String {
    let (say, kind) = known(key);
    let bare = say.trim_start_matches("the ");
    let nt = if not { "not " } else { "" };
    match (key, tests) {
        ("is", _) => {
            let l: Vec<String> = tests.iter().filter_map(|t| if let Test::Like(p) = t { p.plain().map(String::from) } else { None }).collect();
            return format!("that are {nt}{}", list(&l, "or"));
        }
        ("ext", _) => {
            let l: Vec<String> = tests.iter().map(|t| if let Test::Like(p) = t { format!(".{}", literal(p)) } else { t.to_string() }).collect();
            return format!("{} the extension {}", if not { "without" } else { "with" }, list(&l, "or"));
        }
        ("in", _) => {
            let l: Vec<String> = tests.iter().map(|t| if let Test::Like(p) = t { literal(p) } else { t.to_string() }).collect();
            return format!("{nt}below the folder {}", list(&l, "or"));
        }
        ("content", _) => {
            let l: Vec<String> = tests.iter().map(|t| if let Test::Like(p) = t { format!("“{}”", literal(p)) } else { t.to_string() }).collect();
            return format!("{} {} in the file itself", if not { "without" } else { "with" }, list(&l, "or"));
        }
        ("path" | "name" | "stem" | "parent-name", [Test::Like(p)]) => return say_pattern(p, not, bare),
        (_, [Test::Like(p), ..]) if kind.is_none() && tests.iter().all(|t| matches!(t, Test::Like(q) if q.has_wildcards() == p.has_wildcards() && q.plain().is_none_or(|s| { let r = Reading::new(s, now); r.number.is_none() && r.time.is_none() && r.flag.is_none() && r.duration.is_none() }))) => {
            let all: Vec<&Pattern> = tests.iter().filter_map(|t| if let Test::Like(p) = t { Some(p) } else { None }).collect();
            return say_patterns(&all, not, bare);
        }
        (_, [Test::Has]) => return format!("{} {}", if not { "without" } else { "that have" }, article(bare)),
        (_, [Test::Empty]) => return format!("{} {}", if not { "that have" } else { "without" }, article(bare)),
        _ => {}
    }
    let l: Vec<String> = tests.iter().map(|t| test(t, kind, now, false)).collect();
    if kind == Some(Kind::Time) {
        return format!("{nt}{say} {}", list(&l, "or"));
    }
    format!("whose {bare} {} {}", if not { "isn't" } else { "is" }, list(&l, "or"))
}

fn article(s: &str) -> String {
    let an = s.starts_with(['a', 'e', 'i', 'o']) || (s.starts_with('u') && !s.starts_with("ur") && !s.starts_with("us"));
    format!("{} {s}", if an { "an" } else { "a" })
}

fn test(t: &Test, kind: Option<Kind>, now: &Now, _not: bool) -> String {
    let value = |s: &str| -> String {
        let r = Reading::new(s, now);
        match kind {
            Some(Kind::Size) => r.size.map_or(s.to_string(), |(a, _)| size_text(a)),
            _ => s.to_string(),
        }
    };
    let plain_time = matches!(kind, Some(Kind::Time));
    match t {
        Test::Has => "anything".into(),
        Test::Empty => "empty".into(),
        Test::Like(p) => {
            let s = literal(p);
            let r = Reading::new(&s, now);
            if plain_time {
                return r.time.map(|t| stretch(t, now)).or_else(|| r.age.map(|a| format!("after {}", say_time(a, &now.zone)))).unwrap_or(s);
            }
            if kind == Some(Kind::Size) {
                return match r.size {
                    Some((a, b)) if b.is_infinite() => format!("{} or more", size_text(a)),
                    Some((a, b)) if b - a > 1.0 => format!("from {} to under {}", size_text(a), size_text(b)),
                    Some((a, _)) => size_text(a),
                    None => s,
                };
            }
            if r.number.is_some() || kind == Some(Kind::Number) || r.flag.is_some() || r.duration.is_some() {
                return s;
            }
            if let Some(t) = r.time {
                return stretch(t, now);
            }
            match p.fit {
                _ if p.has_wildcards() => format!("like {s}"),
                Fit::In => format!("“{s}” or has it in it"),
                Fit::Whole => format!("exactly “{s}”"),
                Fit::Word => format!("“{s}” or has the word in it"),
                Fit::Start => format!("something that starts with “{s}”"),
                Fit::End => format!("something that ends with “{s}”"),
                Fit::Regex => format!("something that fits the regular expression {s}"),
            }
        }
        Test::Compare(op, s) => {
            let r = Reading::new(s, now);
            if plain_time || (kind.is_none() && r.time.is_some() && r.number.is_none()) {
                if let Some(t) = r.time {
                    return match op {
                        Op::Less => format!("before {}", say_time(t.from, &now.zone)),
                        Op::LessOrSame => format!("before {}", say_time(t.to, &now.zone)),
                        Op::More => format!("from {} on", say_time(t.to, &now.zone)),
                        Op::MoreOrSame => format!("from {} on", say_time(t.from, &now.zone)),
                        Op::Same => stretch(t, now),
                    };
                }
                if let Some(a) = r.age {
                    let when = say_time(a, &now.zone);
                    // The age of it is compared, so more is earlier.
                    return if matches!(op, Op::More | Op::MoreOrSame) {
                        format!("more than {s} ago (before {when})")
                    } else {
                        format!("less than {s} ago (after {when})")
                    };
                }
            }
            let v = value(s);
            match op {
                Op::Less => format!("below {v}"),
                Op::LessOrSame => format!("{v} or less"),
                Op::More => format!("above {v}"),
                Op::MoreOrSame => format!("{v} or more"),
                Op::Same => format!("exactly {v}"),
            }
        }
        Test::Between(a, b) => {
            let (ra, rb) = (Reading::new(a, now), Reading::new(b, now));
            if let (Some(x), Some(y), true) = (ra.time, rb.time, plain_time || ra.number.is_none()) {
                return stretch(Span { from: x.from, to: y.to }, now);
            }
            format!("from {} to {}", value(a), value(b))
        }
    }
}

/// A stretch of time: `on Sat 26 Dec 2026`, `from Mon 14 Dec 2026 to Sun 20 Dec 2026`.
fn stretch(t: Span, now: &Now) -> String {
    use crate::time::DAY;
    let from = say_time(t.from, &now.zone);
    let days = (t.to - t.from) as f64 / DAY as f64;
    let whole = !from.contains(',') && !say_time(t.to, &now.zone).contains(',');
    if whole && (0.9..1.1).contains(&days) {
        return format!("on {from}");
    }
    if whole {
        return format!("from {from} to {}", say_time(t.to - 1, &now.zone).split(',').next().unwrap());
    }
    format!("from {from} to {}", say_time(t.to, &now.zone))
}
