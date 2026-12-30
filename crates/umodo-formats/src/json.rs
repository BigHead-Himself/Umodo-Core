//! JSON as Umodo writes it, and as people and AIs hand it in.
//!
//! * [`print`]: the one way Umodo's JSON files look: two spaces of indentation, but anything that fits on a line
//!   stays on one line, so that a point is `[10, 20]` and not four lines. The same content always gives the same
//!   text, so files diff well.
//! * [`line`]: one line of a JSONL file, without spaces.
//! * [`read`]: strict JSON first; if that fails, a forgiving reader that understands the usual slips (comments,
//!   trailing or missing commas, single or curly quotes, Windows paths with single backslashes, a Markdown fence
//!   around the whole, a bracket or a quote that is missing somewhere) and says what it had to repair. Nothing is guessed
//!   silently.

mod mend;

use mend::LEFT_OPEN;
use serde_json::{Map, Number, Value};
use std::fmt::Write;

/// How wide a line may get before it is broken up.
const WIDTH: usize = 110;

/// A JSON file's text, ending with a newline.
pub fn print(v: &Value) -> String {
    let mut out = String::new();
    put(v, 0, 0, true, &mut out);
    out.push('\n');
    out
}

/// One line of a JSONL file, without the newline.
pub fn line(v: &Value) -> String {
    let mut out = String::new();
    flat(v, false, &mut out);
    out
}

fn number(n: &Number, out: &mut String) {
    // 1.0 and 1 are the same number to every reader but Rust's; write it one way.
    if n.is_f64() {
        let f = n.as_f64().unwrap_or(0.0);
        if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
            let _ = write!(out, "{}", f as i64);
            return;
        }
    }
    let _ = write!(out, "{n}");
}

fn string(s: &str, out: &mut String) {
    if s.bytes().all(|b| b >= b' ' && b != b'"' && b != b'\\') {
        out.push('"');
        out.push_str(s);
        out.push('"');
        return;
    }
    // serde_json escapes only what JSON requires, and leaves é or 日本 readable.
    out.push_str(&serde_json::to_string(s).expect("a string is always JSON"));
}

fn flat(v: &Value, spaced: bool, out: &mut String) {
    flat_to(v, spaced, out, usize::MAX);
}

/// On one line, unless `out` gets longer than `end`. Then it stops, and says false.
fn flat_to(v: &Value, spaced: bool, out: &mut String, end: usize) -> bool {
    match v {
        Value::Number(n) => number(n, out),
        Value::String(s) => string(s, out),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(if spaced { ", " } else { "," });
                }
                if !flat_to(x, spaced, out, end) {
                    return false;
                }
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push_str(if spaced { ", " } else { "," });
                }
                string(k, out);
                out.push_str(if spaced { ": " } else { ":" });
                if !flat_to(x, spaced, out, end) {
                    return false;
                }
            }
            out.push('}');
        }
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Null => out.push_str("null"),
    }
    out.len() <= end
}

fn put(v: &Value, indent: usize, used: usize, top: bool, out: &mut String) {
    let many = match v {
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
        _ => false,
    };
    if !many {
        return flat(v, true, out);
    }
    if !top {
        let start = out.len();
        // A sign takes four bytes at the most.
        if flat_to(v, true, out, start + 4 * WIDTH) && indent + used + out[start..].chars().count() < WIDTH {
            return;
        }
        out.truncate(start);
    }
    let pad = " ".repeat(indent + 2);
    match v {
        Value::Array(a) => {
            // A long list of short things (points, words) fills its lines instead of taking one each.
            let short = a.iter().all(|x| match x {
                Value::Array(p) => p.len() <= 6 && p.iter().all(|n| n.is_number()),
                Value::Object(_) => false,
                Value::String(s) => s.len() <= 24,
                _ => true,
            });
            out.push_str("[\n");
            if short {
                let mut col = 0;
                let mut one = String::new();
                for (i, x) in a.iter().enumerate() {
                    one.clear();
                    flat(x, true, &mut one);
                    if i + 1 < a.len() {
                        one.push(',');
                    }
                    let n = one.chars().count();
                    if col == 0 {
                        out.push_str(&pad);
                        col = pad.len();
                    } else if col + 1 + n > WIDTH {
                        out.push('\n');
                        out.push_str(&pad);
                        col = pad.len();
                    } else {
                        out.push(' ');
                        col += 1;
                    }
                    out.push_str(&one);
                    col += n;
                }
                out.push('\n');
            } else {
                for (i, x) in a.iter().enumerate() {
                    out.push_str(&pad);
                    put(x, indent + 2, 1, false, out);
                    out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
                }
            }
            out.push_str(&" ".repeat(indent));
            out.push(']');
        }
        Value::Object(m) => {
            out.push_str("{\n");
            for (i, (k, x)) in m.iter().enumerate() {
                out.push_str(&pad);
                let start = out.len();
                string(k, out);
                out.push_str(": ");
                put(x, indent + 2, out[start..].chars().count() + 1, false, out);
                out.push_str(if i + 1 < m.len() { ",\n" } else { "\n" });
            }
            out.push_str(&" ".repeat(indent));
            out.push('}');
        }
        _ => unreachable!(),
    }
}

/// Something the forgiving reader had to put right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repair {
    pub line: usize,
    pub what: String,
    /// It was guessed, or something was left out: somebody should look at it, and the text as it was is worth keeping.
    pub unsure: bool,
}

/// Text that isn't JSON even with goodwill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    pub line: usize,
    pub column: usize,
    pub what: String,
}

impl std::fmt::Display for Broken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}, column {}: {}", self.line, self.column, self.what)
    }
}

/// Strict JSON only (duplicate keys: the last one wins, as in every reader).
pub fn read_strict(text: &str) -> Result<Value, Broken> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(text).map_err(|e| Broken { line: e.line(), column: e.column(), what: e.to_string() })
}

/// JSON with the usual slips, but not with one that nobody can read without guessing. For a look at what a text is.
pub fn glance(text: &str) -> Result<Value, Broken> {
    slips(text).map(|r| r.0)
}

/// The same with what had to be repaired.
pub(crate) fn slips(text: &str) -> Result<(Value, Vec<Repair>), Broken> {
    match read_strict(text) {
        Ok(v) if !suspicious_path(text) => Ok((v, vec![])),
        _ => Reader::new(text).read(),
    }
}

/// JSON as it comes, with what had to be repaired.
pub fn read(text: &str) -> Result<(Value, Vec<Repair>), Broken> {
    read_as(text, &|_| 0)
}

/// The same for a certain type of file. `faults`: how much of a value doesn't fit that type. It decides where a missing
/// bracket goes if that isn't clear otherwise.
pub fn read_as(text: &str, faults: &dyn Fn(&Value) -> usize) -> Result<(Value, Vec<Repair>), Broken> {
    // Fast and exact when the text is right, which it nearly always is. Paths with single backslashes can be valid
    // JSON by accident ("C:\new" has a line break in it), so a text with a suspicious one takes the careful way.
    if !suspicious_path(text)
        && let Ok(v) = read_strict(text)
    {
        return Ok((v, vec![]));
    }
    mend::mend(text, faults)
}

/// `"C:\` or `"\\server\` written with single backslashes.
fn suspicious_path(text: &str) -> bool {
    let b = text.as_bytes();
    let mut from = 0;
    while let Some(p) = memfind(&b[from..], b":\\") {
        let i = from + p;
        if i >= 2 && b[i - 1].is_ascii_alphabetic() && b[i - 2] == b'"' && b.get(i + 2) != Some(&b'\\') {
            return true;
        }
        from = i + 2;
    }
    false
}

fn memfind(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

/// A number, and whether JSON writes it so. `+5`, `.5` and `007` are numbers too.
fn read_number(w: &str) -> Option<(Number, bool)> {
    if let Ok(n) = serde_json::from_str::<Number>(w) {
        return Some((n, true));
    }
    let w = w.strip_prefix('+').unwrap_or(w);
    if !w.bytes().all(|c| b"0123456789+-.eE".contains(&c)) {
        return None;
    }
    let n = w.parse::<f64>().ok()?;
    let whole = n.fract() == 0. && n.abs() < 9e15 && !w.contains('.');
    Some((if whole { Number::from(n as i64) } else { Number::from_f64(n)? }, false))
}

struct Reader<'a> {
    s: &'a [u8],
    text: &'a str,
    at: usize,
    repairs: Vec<Repair>,
    depth: usize,
    /// For `mend`: where words and signs begin and end, and where the last value within each open bracket begins.
    borders: Vec<usize>,
    starts: Vec<usize>,
}

impl Reader<'_> {
    fn new(text: &str) -> Reader<'_> {
        Reader { s: text.as_bytes(), text, at: 0, repairs: vec![], depth: 0, borders: vec![], starts: vec![] }
    }

    fn read(mut self) -> Result<(Value, Vec<Repair>), Broken> {
        let v = self.whole()?;
        Ok((v, self.repairs))
    }

    fn whole(&mut self) -> Result<Value, Broken> {
        self.start();
        let v = self.value()?;
        self.space()?;
        self.end_fence();
        self.space()?;
        if self.at < self.s.len() {
            // A second value after the first: JSONL handed in as JSON is a different mistake, so say it plainly.
            return Err(self.broken("there is more text after the end of the JSON (is this a JSONL file, one object per line?)"));
        }
        Ok(v)
    }

    fn place(&self, at: usize) -> (usize, usize) {
        let before = &self.s[..at.min(self.s.len())];
        let line = before.iter().filter(|&&c| c == b'\n').count() + 1;
        let col = before.iter().rev().take_while(|&&c| c != b'\n').count() + 1;
        (line, col)
    }

    fn broken(&self, what: &str) -> Broken {
        let (line, column) = self.place(self.at);
        Broken { line, column, what: what.into() }
    }

    fn fixed(&mut self, at: usize, what: &str) {
        let line = self.place(at).0;
        // One entry per line and kind is enough to find it.
        if !self.repairs.iter().any(|r| r.line == line && r.what == what) {
            self.repairs.push(Repair { line, what: what.into(), unsure: false });
        }
    }

    /// The same for something that was guessed, or that isn't in what was read.
    fn guessed(&mut self, at: usize, what: &str) {
        self.fixed(at, what);
        if let Some(r) = self.repairs.iter_mut().rfind(|r| r.what == what) {
            r.unsure = true;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.at).copied()
    }

    fn starts(&self, w: &str) -> bool {
        self.s[self.at..].starts_with(w.as_bytes())
    }

    fn start(&mut self) {
        if self.starts("\u{feff}") {
            self.at += 3;
        }
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
        if self.starts("```") {
            self.fixed(self.at, "took off the Markdown fence (```) around the JSON");
            while !matches!(self.peek(), None | Some(b'\n')) {
                self.at += 1;
            }
        }
    }

    fn end_fence(&mut self) {
        if self.starts("```") {
            self.at += 3;
        }
    }

    fn space(&mut self) -> Result<(), Broken> {
        self.borders.push(self.at);
        let done = self.skip();
        self.borders.push(self.at);
        done
    }

    fn skip(&mut self) -> Result<(), Broken> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r' | b'\n') => self.at += 1,
                Some(b'/') if self.starts("//") => {
                    self.guessed(self.at, "dropped a // comment (use an \"about\" key instead: it is kept)");
                    while !matches!(self.peek(), None | Some(b'\n')) {
                        self.at += 1;
                    }
                }
                Some(b'/') if self.starts("/*") => {
                    self.guessed(self.at, "dropped a /* */ comment (use an \"about\" key instead: it is kept)");
                    match memfind(&self.s[self.at..], b"*/") {
                        Some(p) => self.at += p + 2,
                        None => return Err(self.broken("a comment that never ends")),
                    }
                }
                Some(0xC2) if self.starts("\u{a0}") => self.at += 2,
                _ => return Ok(()),
            }
        }
    }

    fn value(&mut self) -> Result<Value, Broken> {
        self.space()?;
        if self.depth > 120 {
            return Err(self.broken("nested too deeply"));
        }
        match self.peek() {
            None => Err(self.broken("the text ends where a value should be")),
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"' | b'\'') => Ok(Value::String(self.string()?)),
            Some(0xE2) if self.starts("“") || self.starts("”") || self.starts("‘") || self.starts("’") => Ok(Value::String(self.string()?)),
            Some(c) if c.is_ascii_alphanumeric() || b"-+.#_".contains(&c) => self.bare(),
            Some(_) => Err(self.broken("this can't start a value")),
        }
    }

    /// A value without quotes: a number, yes or no, or a word whose quotes were forgotten.
    fn bare(&mut self) -> Result<Value, Broken> {
        let from = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || b"-+.#_%".contains(&c) || c == b':' && self.s.get(self.at + 1).is_some_and(u8::is_ascii_digit))
        {
            self.at += 1;
        }
        let w = &self.text[from..self.at];
        let v = match w {
            "true" => return Ok(Value::Bool(true)),
            "false" => return Ok(Value::Bool(false)),
            "null" => return Ok(Value::Null),
            "True" | "yes" | "TRUE" => Value::Bool(true),
            "False" | "no" | "FALSE" => Value::Bool(false),
            "None" | "undefined" | "NaN" | "Infinity" | "NULL" => Value::Null,
            _ => match read_number(w) {
                Some((n, true)) => return Ok(Value::Number(n)),
                Some((n, false)) => Value::Number(n),
                None if w.as_bytes().windows(2).any(|x| x.iter().all(|c| b"-+.".contains(c))) => {
                    self.at = from;
                    return Err(self.broken("not a number"));
                }
                None => {
                    let what = format!("put quotes around {w}");
                    let v = Value::String(w.into());
                    self.guessed(from, &what);
                    return Ok(v);
                }
            },
        };
        let what = format!("read {w} as {v}");
        self.fixed(from, &what);
        Ok(v)
    }

    fn word(&mut self) -> &str {
        let from = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
            self.at += 1;
        }
        &self.text[from..self.at]
    }

    fn string(&mut self) -> Result<String, Broken> {
        let from = self.at;
        let curly = self.s[self.at] == 0xE2;
        let close: &[&str] = if curly {
            &["”", "“", "’", "‘", "\""]
        } else if self.s[self.at] == b'\'' {
            &["'"]
        } else {
            &["\""]
        };
        if curly {
            self.fixed(from, "read curly quotes as straight ones");
            self.at += 3;
        } else {
            if self.s[self.at] == b'\'' {
                self.fixed(from, "read single quotes as double ones");
            }
            self.at += 1;
        }
        // "C:\Users\me" with single backslashes: every backslash in it is meant as one.
        let rest = &self.s[self.at..];
        let path = rest.len() > 3 && rest[0].is_ascii_alphabetic() && rest[1] == b':' && rest[2] == b'\\' && rest[3] != b'\\';
        let mut out = String::new();
        let mut bare = path;
        loop {
            let Some(c) = self.peek() else {
                self.at = from;
                return Err(self.broken("a text that never ends (a missing \")"));
            };
            if let Some(q) = close.iter().find(|q| self.starts(q)) {
                self.at += q.len();
                break;
            }
            if c != b'\\' {
                if c == b'\n' {
                    self.fixed(self.at, "kept a line break inside a text (write it as \\n)");
                }
                let ch = self.text[self.at..].chars().next().unwrap();
                out.push(ch);
                self.at += ch.len_utf8();
                continue;
            }
            let next = self.s.get(self.at + 1).copied();
            if path {
                // Doubled ones and an escaped quote still mean what they mean.
                match next {
                    Some(b'\\') => self.at += 2,
                    Some(b'"') if !self.path_ends_here() => {
                        out.push('"');
                        self.at += 2;
                        continue;
                    }
                    _ => self.at += 1,
                }
                out.push('\\');
                continue;
            }
            match next {
                Some(b'n') => out.push('\n'),
                Some(b't') => out.push('\t'),
                Some(b'r') => out.push('\r'),
                Some(b'b') => out.push('\u{8}'),
                Some(b'f') => out.push('\u{c}'),
                Some(c @ (b'"' | b'\\' | b'/' | b'\'')) => out.push(c as char),
                Some(b'u') => {
                    if let Some((ch, len)) = self.unicode() {
                        out.push(ch);
                        self.at += len;
                    } else {
                        bare = true;
                        out.push('\\');
                        self.at += 1;
                    }
                    continue;
                }
                _ => {
                    bare = true;
                    out.push('\\');
                    self.at += 1;
                    continue;
                }
            }
            self.at += 2;
        }
        if bare {
            self.fixed(from, "kept single backslashes in a text (in JSON they are doubled; paths can use / instead)");
        }
        Ok(out)
    }

    /// In a path written with single backslashes, `\"` closes the text when nothing but the end of a value follows.
    fn path_ends_here(&self) -> bool {
        let mut i = self.at + 2;
        while matches!(self.s.get(i), Some(b' ' | b'\t' | b'\r')) {
            i += 1;
        }
        matches!(self.s.get(i), None | Some(b',' | b'}' | b']' | b'\n'))
    }

    /// `\u00e9`, or a pair of them; its length in the text.
    fn unicode(&self) -> Option<(char, usize)> {
        let hex = |at: usize| -> Option<u32> { u32::from_str_radix(self.text.get(at..at + 4)?, 16).ok() };
        let a = hex(self.at + 2)?;
        if (0xD800..0xDC00).contains(&a) {
            if self.text.get(self.at + 6..self.at + 8) == Some("\\u") {
                let b = hex(self.at + 8)?;
                if (0xDC00..0xE000).contains(&b) {
                    return Some((char::from_u32(0x10000 + ((a - 0xD800) << 10) + (b - 0xDC00))?, 12));
                }
            }
            return Some(('\u{fffd}', 6));
        }
        Some((char::from_u32(a).unwrap_or('\u{fffd}'), 6))
    }

    /// After an element: a comma, the end, or a comma that was forgotten.
    fn next(&mut self, close: u8) -> Result<bool, Broken> {
        self.space()?;
        match self.peek() {
            Some(b',') => {
                let comma = self.at;
                self.at += 1;
                self.space()?;
                while self.peek() == Some(b',') {
                    self.fixed(self.at, "dropped a second comma");
                    self.at += 1;
                    self.space()?;
                }
                if self.peek() == Some(close) {
                    self.fixed(comma, "dropped the comma after the last element");
                    self.at += 1;
                    return Ok(false);
                }
                Ok(true)
            }
            Some(c) if c == close => {
                self.at += 1;
                Ok(false)
            }
            None => {
                self.guessed(self.at, LEFT_OPEN);
                Ok(false)
            }
            Some(b'"' | b'{' | b'[' | b'-' | b'0'..=b'9' | b't' | b'f' | b'n') => {
                self.fixed(self.at, "put in a missing comma");
                Ok(true)
            }
            Some(_) => Err(self.broken("expected a comma or the closing bracket")),
        }
    }

    fn array(&mut self) -> Result<Value, Broken> {
        self.at += 1;
        self.depth += 1;
        self.starts.push(self.at);
        let mut out = vec![];
        self.space()?;
        if self.peek() == Some(b']') {
            self.at += 1;
        } else {
            loop {
                self.begins();
                out.push(self.value()?);
                if !self.next(b']')? {
                    break;
                }
            }
        }
        self.depth -= 1;
        self.starts.pop();
        Ok(Value::Array(out))
    }

    /// The next value begins here, or after the space that follows.
    fn begins(&mut self) {
        let gap = self.s[self.at..].iter().take_while(|c| c.is_ascii_whitespace()).count();
        if let Some(s) = self.starts.last_mut() {
            *s = self.at + gap;
        }
    }

    fn object(&mut self) -> Result<Value, Broken> {
        self.at += 1;
        self.depth += 1;
        self.starts.push(self.at);
        let mut out = Map::new();
        self.space()?;
        if self.peek() == Some(b'}') {
            self.at += 1;
        } else {
            loop {
                self.space()?;
                let from = self.at;
                let key = match self.peek() {
                    Some(b'"' | b'\'') => self.string()?,
                    Some(0xE2) => self.string()?,
                    Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                        let w = self.word().to_string();
                        self.fixed(from, "put quotes around a key");
                        w
                    }
                    _ => return Err(self.broken("expected a key in quotes")),
                };
                self.space()?;
                match self.peek() {
                    Some(b':') => self.at += 1,
                    Some(b'=') => {
                        self.fixed(self.at, "read = as :");
                        self.at += 1;
                    }
                    _ => return Err(self.broken("expected a : after the key")),
                }
                self.begins();
                self.space()?;
                if matches!(self.peek(), Some(b',' | b'}')) {
                    let what = format!("left out \"{key}\", which has no value");
                    self.guessed(from, &what);
                    if !self.next(b'}')? {
                        break;
                    }
                    continue;
                }
                let v = self.value()?;
                if out.contains_key(&key) {
                    let what = format!("the key \"{key}\" is there twice; kept the last one");
                    self.guessed(from, &what);
                }
                out.insert(key, v);
                if !self.next(b'}')? {
                    break;
                }
            }
        }
        self.depth -= 1;
        self.starts.pop();
        Ok(Value::Object(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn short_things_stay_on_one_line() {
        let v = json!({"umodo":"draw/1","objects":[{"object":"line","points":[[10,10],[200.0,10.5]]}],"empty":[],"none":{}});
        assert_eq!(
            print(&v),
            "{\n  \"umodo\": \"draw/1\",\n  \"objects\": [{\"object\": \"line\", \"points\": [[10, 10], [200, 10.5]]}],\n  \"empty\": [],\n  \"none\": {}\n}\n"
        );
        assert_eq!(line(&v["objects"][0]), r#"{"object":"line","points":[[10,10],[200,10.5]]}"#);
    }

    #[test]
    fn long_lists_of_points_fill_their_lines() {
        let pts: Vec<Value> = (0..60).map(|i| json!([i, i * 2])).collect();
        let text = print(&json!({ "points": pts }));
        assert!(text.lines().count() < 12, "{text}");
        assert!(text.lines().all(|l| l.chars().count() <= WIDTH + 1));
        assert_eq!(read_strict(&text).unwrap()["points"].as_array().unwrap().len(), 60);
    }

    #[test]
    fn printing_what_was_read_changes_nothing() {
        let mut rng = fastrand::Rng::with_seed(7);
        for _ in 0..2000 {
            let v = any(&mut rng, 0);
            let text = print(&v);
            let back = read_strict(&text).unwrap();
            assert_eq!(print(&back), text);
            assert_eq!(read_strict(&line(&v)).unwrap(), back);
            // The careful reader reads right JSON exactly like the strict one.
            let mut r = Reader::new(&text);
            assert_eq!(r.value().unwrap(), back);
            assert_eq!(r.repairs, vec![]);
        }
    }

    fn any(rng: &mut fastrand::Rng, depth: usize) -> Value {
        match rng.u8(0..if depth > 4 { 5 } else { 8 }) {
            0 => Value::Null,
            1 => json!(rng.bool()),
            2 => json!(rng.i64(-1000..100000)),
            3 => json!(rng.f64() * 1000.0 - 300.0),
            4 | 5 => {
                let words = ["plain", "tab\there", "quote \" and \\", "é 日本 🎵", "C:/a b", "line\nbreak", "", "\u{1}"];
                json!(words[rng.usize(0..words.len())])
            }
            6 => Value::Array((0..rng.usize(0..9)).map(|_| any(rng, depth + 1)).collect()),
            _ => Value::Object((0..rng.usize(0..7)).map(|i| (format!("key-{i}{}", rng.u8(0..9)), any(rng, depth + 1))).collect()),
        }
    }

    #[test]
    fn the_usual_slips_are_repaired_and_reported() {
        let text = "```json\n{\n  // a note\n  title: 'Trip',\n  \"path\": \"C:\\Users\\new\\table.csv\",\n  \"on\": True,\n  \"n\": +.5,\n  \"list\": [1, 2,, 3,]\n  \"curly\": “yes”\n}\n```";
        let (v, repairs) = read(text).unwrap();
        assert_eq!(v, json!({"title":"Trip","path":"C:\\Users\\new\\table.csv","on":true,"n":0.5,"list":[1,2,3],"curly":"yes"}));
        assert!(repairs.len() >= 9, "{repairs:#?}");
        assert_eq!(repairs.iter().find(|r| r.what.contains("missing comma")).unwrap().line, 9);
    }

    #[test]
    fn a_path_that_is_json_by_accident_is_read_as_meant() {
        let (v, repairs) = read(r#"{"file": "C:\new\test"}"#).unwrap();
        assert_eq!(v["file"], "C:\\new\\test");
        assert_eq!(repairs.len(), 1);
        let (v, repairs) = read(r#"{"file": "C:\\new\\test", "folder": "D:\\"}"#).unwrap();
        assert_eq!((v["file"].as_str(), v["folder"].as_str(), repairs.len()), (Some("C:\\new\\test"), Some("D:\\"), 0));
        let (v, _) = read("{\"folder\": \"D:\\stuff\\\"}").unwrap();
        assert_eq!(v["folder"], "D:\\stuff\\");
    }

    #[test]
    fn what_cannot_be_read_says_where() {
        let e = read("{\n  \"a\": 1,\n  \"b\": so many words without quotes\n}").unwrap_err();
        assert_eq!((e.line, e.what.contains("comma")), (3, true), "{e}");
        assert!(read("{\"a\":1}\n{\"b\":2}\n").unwrap_err().what.contains("JSONL"));
        assert!(read(&"[".repeat(5000)).is_err());
        assert_eq!(read("{\"a\": [1, 2").unwrap().0, json!({"a":[1,2]}));
    }
}
