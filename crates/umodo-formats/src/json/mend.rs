//! Puts JSON right in which a bracket, a quote, a colon or a comma is missing or one too many, wherever that is.
//!
//! The forgiving reader says where it can't go on. Then a sign is put in or taken out at the places before that, and the text
//! is read again each time. The best is what can be read to the end, whose lines are indented as deep as they are nested, in
//! which little else has to be repaired, and which fits the type of the file. So a bracket that is missing in an indented file
//! goes where the indentation says, although the reader only notices at the end of the file.

use super::{Broken, Reader, Repair};
use serde_json::Value;
use std::cmp::Reverse;

/// More faults than this aren't put right, nor is a text of which more would be a guess than this and one in so many lines.
const FAULTS: usize = 4;
const LINES: usize = 20;
/// So many places before the one where the reader gave up.
const PLACES: usize = 24;
/// A sign is put in or taken out so many times at most, and in long texts less often: so many letters are read in all.
const TRIES: usize = 400;
const LETTERS: usize = 60_000_000;

pub(super) type Read = Result<(Value, Vec<Repair>), Broken>;

/// The forgiving reader's word for a text that ends too early.
pub(super) const LEFT_OPEN: &str = "closed a bracket that was left open at the end";

/// The text as the forgiving reader reads it, and what it knew when it gave up.
struct Try {
    read: Read,
    /// How far it came.
    at: usize,
    /// Where words and signs begin and end, as far as it came.
    borders: Vec<usize>,
    /// Where the last value within each open bracket begins.
    starts: Vec<usize>,
}

impl Try {
    fn new(text: &str) -> Try {
        let mut r = Reader::new(text);
        let v = r.whole();
        Try { at: r.at, read: v.map(|v| (v, r.repairs)), borders: r.borders, starts: r.starts }
    }

    /// It can be read, and nothing says that it is nested otherwise than it was meant.
    fn is_good(&self) -> bool {
        self.read.as_ref().is_ok_and(|(_, l)| !l.iter().any(|r| r.what == LEFT_OPEN))
    }

    /// The more the better.
    fn worth(&self, text: &str) -> Worth {
        match &self.read {
            Ok((_, l)) => (true, Reverse(crooked(text).0), Reverse(l.len()), 0),
            Err(_) => (false, Reverse(0), Reverse(0), self.at),
        }
    }
}

type Worth = (bool, Reverse<usize>, Reverse<usize>, usize);

/// Lines that are indented otherwise than the first one that is nested as deep, or no further than what they are in; and where
/// the first word of the first such line is.
fn crooked(text: &str) -> (usize, Option<usize>) {
    let b = text.as_bytes();
    let (mut i, mut from, mut depth) = (0, Some(0), 0usize);
    let mut seen: Vec<Option<usize>> = vec![];
    let mut out = (0, None);
    while i < b.len() {
        match b[i] {
            b'\n' => from = Some(i + 1),
            b' ' | b'\t' | b'\r' => {}
            c => {
                if let Some(f) = from.take() {
                    // A line that begins with closing brackets is as deep as the outermost of them.
                    let closes = b[i..].iter().take_while(|c| matches!(c, b'}' | b']')).count();
                    let d = depth.saturating_sub(closes);
                    if seen.len() <= d {
                        seen.resize(d + 1, None);
                    }
                    let fits = match seen[d] {
                        Some(as_deep) => as_deep == i - f,
                        None => seen[..d].iter().flatten().all(|outside| *outside < i - f),
                    };
                    if fits {
                        seen[d] = Some(i - f);
                    } else {
                        out = (out.0 + 1, out.1.or(Some(i)));
                    }
                }
                match c {
                    b'"' => {
                        i += 1;
                        while i < b.len() && b[i] != b'"' {
                            i += 1 + usize::from(b[i] == b'\\');
                        }
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
        }
        i += 1;
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Put(usize, char),
    Take(usize),
}

impl Change {
    fn on(self, text: &str) -> String {
        match self {
            Change::Put(at, c) => format!("{}{c}{}", &text[..at], &text[at..]),
            Change::Take(at) => format!("{}{}", &text[..at], &text[at + 1..]),
        }
    }

    fn say(self, text: &str) -> Repair {
        let (at, what) = match self {
            Change::Put(at, c) => (at, format!("put in a missing {c}")),
            Change::Take(at) => (at, format!("took out a {} that was one too many", &text[at..=at])),
        };
        let before = &text[..at];
        let on_line = before.rsplit('\n').next().unwrap_or("").trim();
        let short: String = on_line.chars().rev().take(30).collect::<Vec<_>>().into_iter().rev().collect();
        let place = if short.is_empty() { "at the beginning of the line".into() } else { format!("after {short}") };
        Repair { line: before.matches('\n').count() + 1, what: format!("{what} {place}"), unsure: true }
    }
}

/// What could put the text right, the likeliest first.
fn changes(text: &str, t: &Try) -> Vec<Change> {
    let b = text.as_bytes();
    let mut places: Vec<usize> = t.borders.iter().copied().filter(|p| *p <= t.at).collect();
    places.dedup();
    // The reader stands before what it can't read, or in it.
    places.push(t.at);
    places.reverse();
    places.dedup();
    let mut near: Vec<usize> = places.iter().copied().take(PLACES).collect();
    if let (_, Some(line)) = crooked(text) {
        let end = text[..line].trim_end().len();
        near.extend([line, end, end - usize::from(text[..end].ends_with(','))]);
    }
    let mut out = vec![];
    for p in &near {
        out.extend(['"', '}', ']', '{', '[', ':', ','].map(|c| Change::Put(*p, c)));
    }
    // A list or an object without its first bracket is noticed after its first value.
    out.extend(t.starts.iter().rev().flat_map(|p| [Change::Put(*p, '['), Change::Put(*p, '{')]));
    // One with its first bracket twice is only noticed at its end.
    out.extend(t.starts.iter().rev().filter(|p| matches!(b.get(**p), Some(b'[' | b'{'))).map(|p| Change::Take(*p)));
    // A text without its end goes on to the next quote. It ended before a sign, or at the end of a line.
    let texts: Vec<usize> = places.iter().copied().filter(|p| b.get(*p) == Some(&b'"')).take(3).collect();
    for from in texts {
        // One that never ends is where the reader stopped.
        let to = if from == t.at { text.len() } else { t.at };
        let ends = (from + 1..to).rev().filter(|p| matches!(b[*p], b',' | b':' | b'}' | b']' | b'\n'));
        out.extend(ends.take(16).map(|p| Change::Put(p, '"')));
    }
    let signs = near.iter().flat_map(|p| [*p, p.wrapping_sub(1)]).filter(|p| b.get(*p).is_some_and(|c| b"\"{}[]:,".contains(c)));
    out.extend(signs.map(Change::Take));
    // `-1..5`
    let number = b.iter().enumerate().skip(t.at).take_while(|(_, c)| b"0123456789+-.eE".contains(c));
    out.extend(number.filter(|(_, c)| b"+-.".contains(c)).map(|(i, _)| Change::Take(i)));
    let mut seen = vec![];
    out.retain(|c| {
        text.is_char_boundary(match c {
            Change::Put(p, _) | Change::Take(p) => *p,
        }) && !seen.contains(c)
            && {
                seen.push(*c);
                true
            }
    });
    out
}

/// `first`: what the forgiving reader says. `faults`: how much of a value doesn't fit what it should be.
pub(super) fn mend(text: &str, faults: &dyn Fn(&Value) -> usize) -> Read {
    let first = Try::new(text);
    // One object after the other isn't one with a fault.
    let lines = first.read.is_err() && first.starts.is_empty() && text[first.at..].starts_with(['{', '[']);
    if first.is_good() || lines || !text.trim_start().starts_with(['{', '[', '"', '`']) {
        return first.read;
    }
    let tries = (LETTERS / text.len().max(1)).min(TRIES);
    let (mut now, mut t) = (text.to_string(), first);
    let mut done: Vec<Repair> = vec![];
    while done.len() < FAULTS && !t.is_good() {
        let mut best: Vec<(Worth, Change, Try)> = vec![];
        let mut least = t.worth(&now);
        for c in changes(&now, &t).into_iter().take(tries) {
            let text = c.on(&now);
            let next = Try::new(&text);
            let worth = next.worth(&text);
            if worth > least {
                best.clear();
                least = worth;
            }
            // As good as the best so far, which is better than nothing.
            if worth == least && worth > t.worth(&now) {
                best.push((worth, c, next));
            }
        }
        // Of several that look as good, the one that fits the type of the file.
        let pick = best.into_iter().min_by_key(|(_, _, t)| t.read.as_ref().map_or(0, |(v, _)| faults(v)));
        let Some((_, c, next)) = pick else { break };
        done.push(c.say(&now));
        now = c.on(&now);
        t = next;
    }
    match t.read {
        Ok((v, repairs)) if done.len() + repairs.iter().filter(|r| r.unsure).count() <= FAULTS + text.lines().count() / LINES => {
            done.extend(repairs);
            done.sort_by_key(|r| r.line);
            Ok((v, done))
        }
        // As it was said of the text as it came.
        _ => Reader::new(text).read(),
    }
}

#[cfg(test)]
mod tests {
    use crate::json::{glance, print, read};
    use serde_json::json;

    /// Each text with one fault or two, and what was put right.
    #[test]
    fn what_is_missing_goes_where_it_belongs() {
        let whole = json!({
            "umodo": "menu/1",
            "share": {"by": "somebody", "license": "MIT", "version": "1.2.0", "web": "https://example.org/menus/files.umenu", "from": "an older one"},
            "layout": {"beside": [{"column": [{"button": "Copy path", "does": "copy-path"}, {"button": "Paste"}]}, {"row": [{"slider": 5}, {}]}]},
            "keys": [{"hotkey": "Ctrl+G", "does": "go"}],
            "note": "It says: a, b"
        });
        let good = print(&whole);
        assert!(good.contains("\n    \"from\": \"an older one\"\n  },\n  \"layout\""), "{good}");
        for (was, is, say) in [
            // A bracket, in the middle of a line, or the only thing on it.
            ("\"paste\"", "", ""),
            ("{\"button\": \"Paste\"}", "{\"button\": \"Paste\"", "put in a missing } after"),
            ("{\"button\": \"Paste\"}", "\"button\": \"Paste\"}", "put in a missing { after"),
            ("{\"button\": \"Paste\"}]", "{\"button\": \"Paste\"}", "put in a missing ] after"),
            ("[{\"button\": \"Copy path\"", "{\"button\": \"Copy path\"", "put in a missing [ after"),
            ("older one\"\n  },\n", "older one\"\n  ,\n", "put in a missing }"),
            ("older one\"\n  },\n", "older one\",\n", "put in a missing } after \"from\": \"an older one\""),
            ("\"share\": {", "\"share\":", "put in a missing { after \"share\":"),
            // Quotes, at each end of a key and of a text, also of one with signs in it, and of the last one.
            ("\"license\": \"MIT\"", "license\": \"MIT\"", "put in a missing \""),
            ("\"license\": \"MIT\"", "\"license: \"MIT\"", "put in a missing \" after \"license"),
            ("\"license\": \"MIT\"", "\"license\": MIT\"", "put in a missing \" after \"license\":"),
            ("\"license\": \"MIT\"", "\"license\": \"MIT", "put in a missing \" after \"license\": \"MIT"),
            ("a, b\"", "a, b", "put in a missing \" after \"note\": \"It says: a, b"),
            // Signs between.
            ("\"by\": ", "\"by\" ", "put in a missing : after \"by\""),
            ("\"by\": ", "\"by\":: ", "took out a : that was one too many after \"by\":"),
            ("\"MIT\",", "\"MIT\"\",", "took out a \" that was one too many after \"license\": \"MIT"),
            ("{\"slider\": 5}", "{\"slider\": 5}}", "took out a } that was one too many"),
            ("{\"slider\": 5}", "{\"slider\": --5}", "took out a - that was one too many"),
            ("  },\n  \"layout", "  },\n  },\n  \"layout", "took out a }"),
        ] {
            assert!(was == "\"paste\"" || good.contains(was), "{was}");
            let bad = good.replacen(was, is, 1);
            let (v, repairs) = read(&bad).unwrap_or_else(|e| panic!("{e}\n{bad}"));
            let want = if is.contains("--5") { json!(-5) } else { json!(5) };
            assert_eq!(v["layout"]["beside"][1]["row"][0]["slider"], want, "{is}");
            let mut v = v;
            v["layout"]["beside"][1]["row"][0]["slider"] = json!(5);
            assert_eq!(v, whole, "{is}\n{repairs:?}\n{bad}");
            assert!(say.is_empty() || repairs.iter().any(|r| r.unsure && r.what.contains(say)), "{is}: {repairs:?}");
            // On a line of its own, as in files with one object per line.
            let one = crate::json::line(&whole);
            let (was, is) = (was.replace("\": ", "\":").replace("\n  ", ""), is.replace("\": ", "\":").replace("\n  ", ""));
            if one.contains(&was) && !is.ends_with("one\",\n") && !is.contains("},},") {
                let bad = one.replacen(&was, &is, 1);
                let (v, _) = read(&bad).unwrap_or_else(|e| panic!("{e}\n{bad}"));
                assert_eq!(v["keys"], whole["keys"], "{bad}");
            }
        }
        // Two at once, far from each other.
        let bad = good.replacen("{\"button\": \"Paste\"}", "{\"button\": \"Paste\"", 1).replacen("\"note\": ", "note\": ", 1);
        let (v, repairs) = read(&bad).unwrap();
        assert_eq!((v, repairs.len()), (whole, 2), "{repairs:?}");
    }

    #[test]
    fn what_is_no_json_stays_so() {
        for text in [
            "",
            "Dear all, here is {what} you asked for: [1, 2]",
            "{\"a\":1}\n{\"b\":2}\n",
            "[1]\n[2]\n",
            "{ this is [ not at all ( what } it : should , be \" is it",
            "}{][,:",
            "{\"a\": }}}}}}}}]]]]]]]] {{{{{{{ \"b\" \"c\" \"d\" ::::: 5",
        ] {
            assert!(read(text).is_err(), "{text} was read as {:?}", read(text));
            assert!(glance(text).is_err(), "{text}");
        }
        // A look at a text doesn't guess.
        assert!(glance("{\"a\": {\"b\": 1, \"c\": [2}}").is_err() && read("{\"a\": {\"b\": 1, \"c\": [2}}").is_ok());
        // Whatever comes, it is over soon.
        let mut rng = fastrand::Rng::with_seed(3);
        for _ in 0..200 {
            let n = rng.usize(0..400);
            let text: String = (0..n).map(|_| *rng.choice(b"{{{}}[[]],,::\"\"\"abc 12.-\n\\/").unwrap() as char).collect();
            let _ = read(&format!("{{{text}"));
        }
    }

    #[test]
    fn a_large_file_with_a_fault() {
        let objects: Vec<_> = (0..20_000).map(|i| json!({"object": "line", "id": format!("o{i}"), "points": [[i, 1], [i, 2]]})).collect();
        let whole = json!({"umodo": "draw/1", "objects": objects});
        let good = print(&whole);
        let bad = good.replacen("\"id\": \"o15000\", \"points\": [[15000, 1], [15000, 2]]", "\"id\": \"o15000\", \"points\": [[15000, 1], [15000, 2]", 1);
        assert!(bad.len() == good.len() - 1);
        let from = std::time::Instant::now();
        assert_eq!(read(&bad).unwrap().0, whole);
        println!("{} KB with a fault: {} ms", bad.len() / 1024, from.elapsed().as_millis());
    }
}
