//! Checks a file against its JSON Schema, and says in plain words what is wrong and where.
//!
//! The schemas are made from the Rust types ([`crate::types`]) and are ordinary JSON Schema 2020-12, so editors and other
//! tools can use them. This reader knows the part of the standard that they use. It is here, rather than a general one,
//! for its messages: whoever wrote the file, often an AI, has to be able to put it right with them.

use crate::merge::same;
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Grade {
    /// Umodo can't use this part of the file.
    Wrong,
    /// Umodo doesn't know this; it is kept as it is.
    Unknown,
    /// Works, but is probably not what was meant.
    Odd,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub grade: Grade,
    /// Where: `/hotkeys/3/type`. Empty for the whole file.
    pub at: String,
    pub say: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let g = match self.grade {
            Grade::Wrong => "wrong",
            Grade::Unknown => "unknown",
            Grade::Odd => "odd",
        };
        write!(f, "{g} at {}: {}", if self.at.is_empty() { "the top" } else { &self.at }, self.say)
    }
}

/// A schema that nothing fits: of a key that can't stand there. Its description says why.
pub fn never(schema: &Value) -> bool {
    schema.get("not").and_then(Value::as_object).is_some_and(|m| m.is_empty())
}

/// Said of a text that doesn't fit the pattern of its key. Whoever knows better what is wrong with it says that instead.
pub const NO_FIT: &str = "hasn't the form that is needed here";

pub fn check(schema: &Value, v: &Value) -> Vec<Problem> {
    let c = Checker { root: schema };
    let mut out = vec![];
    c.value(schema, v, "", &mut out, 0);
    out
}

struct Checker<'a> {
    root: &'a Value,
}

/// `a text`, `a number`: how a type is called in messages.
fn called(t: &str) -> &str {
    match t {
        "string" => "a text",
        "number" => "a number",
        "integer" => "a whole number",
        "boolean" => "true or false",
        "array" => "a list [ ]",
        "object" => "an object { }",
        "null" => "null",
        other => other,
    }
}

fn type_of(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn is_type(v: &Value, t: &str) -> bool {
    match t {
        "integer" => v.as_f64().is_some_and(|n| n.fract() == 0.0),
        t => type_of(v) == t,
    }
}

/// `1 slot`, `2 slots`.
pub fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn short(v: &Value) -> String {
    let s = crate::json::line(v);
    if s.chars().count() > 60 { s.chars().take(57).collect::<String>() + "…" } else { s }
}

impl<'a> Checker<'a> {
    fn follow(&self, mut s: &'a Value) -> &'a Value {
        for _ in 0..20 {
            let Some(r) = s.get("$ref").and_then(Value::as_str) else { break };
            match r.strip_prefix('#').and_then(|p| self.root.pointer(p)) {
                Some(t) => s = t,
                None => break,
            }
        }
        s
    }

    fn value(&self, schema: &'a Value, v: &Value, at: &str, out: &mut Vec<Problem>, depth: usize) {
        if depth > 200 {
            return;
        }
        let wrong = |out: &mut Vec<Problem>, say: String| out.push(Problem { grade: Grade::Wrong, at: at.into(), say });
        if never(schema) {
            wrong(out, schema.get("description").and_then(Value::as_str).unwrap_or("can't stand here").into());
            return;
        }
        let s = self.follow(schema);
        // Beside a $ref there can be keys that are needed or can't stand here; both count.
        if schema.get("$ref").is_some()
            && !std::ptr::eq(s, schema)
            && let Value::Object(m) = v
        {
            for (k, p) in schema.get("properties").and_then(Value::as_object).into_iter().flatten().filter(|(k, p)| never(p) && m.contains_key(*k)) {
                self.value(p, &m[k], &format!("{at}/{k}"), out, depth + 1);
            }
            for k in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|k| !m.contains_key(*k)) {
                wrong(out, format!("\"{k}\" is missing"));
            }
        }
        if let Some(Value::Array(all)) = s.get("allOf") {
            all.iter().for_each(|x| self.value(x, v, at, out, depth + 1));
        }
        for word in ["anyOf", "oneOf"] {
            if let Some(Value::Array(any)) = s.get(word) {
                // Words with a description each: a choice of words, written at length.
                let words: Option<Vec<&str>> = any.iter().map(|x| x.get("const").and_then(Value::as_str)).collect();
                match words.filter(|w| !w.is_empty()) {
                    Some(words) => self.word(&words, v, at, out),
                    None => self.best(any, v, at, out, depth),
                }
            }
        }
        if let Some(t) = s.get("type") {
            let types: Vec<&str> = match t {
                Value::String(t) => vec![t],
                Value::Array(l) => l.iter().filter_map(Value::as_str).collect(),
                _ => vec![],
            };
            if !types.is_empty() && !types.iter().any(|t| is_type(v, t)) {
                let want: Vec<&str> = types.iter().filter(|t| **t != "null").map(|t| called(t)).collect();
                wrong(out, format!("should be {}, but it is {}: {}", want.join(" or "), called(type_of(v)), short(v)));
                return;
            }
        }
        if let Some(c) = s.get("const")
            && !same(c, v)
        {
            wrong(out, format!("should be {}, not {}", short(c), short(v)));
        }
        if let Some(Value::Array(e)) = s.get("enum")
            && !e.iter().any(|x| same(x, v))
        {
            let words: Vec<&str> = e.iter().filter_map(Value::as_str).collect();
            self.word(&words, v, at, out);
        }
        match v {
            Value::Number(n) => {
                let n = n.as_f64().unwrap_or(0.0);
                if let Some(m) = s.get("minimum").and_then(Value::as_f64).filter(|m| n < *m) {
                    wrong(out, format!("{n} is too small; it can be {m} at the least"));
                }
                if let Some(m) = s.get("maximum").and_then(Value::as_f64).filter(|m| n > *m) {
                    wrong(out, format!("{n} is too large; it can be {m} at the most"));
                }
            }
            Value::String(t) => {
                if let Some(p) = s.get("pattern").and_then(Value::as_str)
                    && regex::Regex::new(p).is_ok_and(|r| !r.is_match(t))
                {
                    let like = s.get("examples").and_then(|e| e.get(0)).map_or(String::new(), |e| format!(", like {}", short(e)));
                    wrong(out, format!("{} {NO_FIT}{like}", short(v)));
                }
            }
            Value::Array(l) => {
                let first = s.get("prefixItems").and_then(Value::as_array);
                for (i, x) in l.iter().enumerate() {
                    let one = first.and_then(|f| f.get(i)).or_else(|| s.get("items"));
                    if let Some(one) = one.filter(|o| o.is_object()) {
                        self.value(one, x, &format!("{at}/{i}"), out, depth + 1);
                    }
                }
                if let Some(m) = s.get("minItems").and_then(Value::as_u64).filter(|m| (l.len() as u64) < *m) {
                    wrong(out, format!("needs {m} values, but has {}", l.len()));
                }
                if let Some(m) = s.get("maxItems").and_then(Value::as_u64).filter(|m| (l.len() as u64) > *m) {
                    wrong(out, format!("can have {m} values at the most, but has {}", l.len()));
                }
            }
            Value::Object(m) => self.object(s, m, at, out, depth),
            _ => {}
        }
    }

    fn word(&self, words: &[&str], v: &Value, at: &str, out: &mut Vec<Problem>) {
        if !v.as_str().is_some_and(|w| words.contains(&w)) {
            let near =
                v.as_str().and_then(|w| crate::query::words::closest(w, words.iter().copied())).map_or(String::new(), |c| format!("; did you mean {c}?"));
            out.push(Problem { grade: Grade::Wrong, at: at.into(), say: format!("{} isn't one of: {}{near}", short(v), words.join(", ")) });
        }
    }

    fn object(&self, s: &'a Value, m: &Map<String, Value>, at: &str, out: &mut Vec<Problem>, depth: usize) {
        let none = Map::new();
        let known = s.get("properties").and_then(Value::as_object).unwrap_or(&none);
        if let Some(Value::Array(need)) = s.get("required") {
            for k in need.iter().filter_map(Value::as_str).filter(|k| !m.contains_key(*k)) {
                let about = known
                    .get(k)
                    .map(|p| self.follow(p))
                    .and_then(|p| known.get(k).and_then(|q| q.get("description")).or_else(|| p.get("description")))
                    .and_then(Value::as_str);
                let about = about.map_or(String::new(), |a| format!(" ({})", a.lines().next().unwrap_or("").trim_end_matches('.')));
                // A key written slightly wrong is both missing and unknown: say it once, as the slip that it is.
                let slip = m.keys().filter(|x| !known.contains_key(*x)).find(|x| crate::query::words::closest(x, [k]).is_some());
                if let Some(x) = slip {
                    out.push(Problem { grade: Grade::Wrong, at: format!("{at}/{x}"), say: format!("the key is called \"{k}\"") });
                } else {
                    out.push(Problem { grade: Grade::Wrong, at: at.into(), say: format!("\"{k}\" is missing{about}") });
                }
            }
        }
        let more = s.get("additionalProperties");
        for (k, x) in m {
            let here = || format!("{at}/{}", k.replace('~', "~0").replace('/', "~1"));
            if let Some(p) = known.get(k) {
                self.value(p, x, &here(), out, depth + 1);
            } else if let Some(p) = more.filter(|p| p.is_object()) {
                self.value(p, x, &here(), out, depth + 1);
            } else if !(k.contains(':') || more == Some(&Value::Bool(true)) || known.is_empty()) && !out.iter().any(|p| p.at == here()) {
                let near = crate::query::words::closest(k, known.keys().map(String::as_str)).map_or(String::new(), |c| format!("; did you mean \"{c}\"?"));
                out.push(Problem { grade: Grade::Unknown, at: here(), say: format!("Umodo doesn't know the key \"{k}\" here, and keeps it as it is{near}") });
            }
        }
    }

    /// One of several forms: the one that fits, or else the one that was most likely meant.
    fn best(&self, any: &'a [Value], v: &Value, at: &str, out: &mut Vec<Problem>, depth: usize) {
        let mut found: Option<(usize, Vec<Problem>)> = None;
        for x in any {
            let mut p = vec![];
            self.value(x, v, at, &mut p, depth + 1);
            if p.is_empty() {
                return;
            }
            // A word that can't stand here says more about what was meant than one that is missing, and there is nothing else
            // to say then.
            let barred = x.get("properties").and_then(Value::as_object).into_iter().flatten().filter(|(k, s)| never(s) && v.get(k.as_str()).is_some());
            let mut b = vec![];
            barred.for_each(|(k, s)| self.value(s, v, &format!("{at}/{k}"), &mut b, depth + 1));
            if !b.is_empty() {
                if found.as_ref().is_none_or(|f| f.0 > 900) {
                    found = Some((900, b));
                }
                continue;
            }
            // What is wrong deep inside means that the form was right; a missing key or another type at the top means
            // that it wasn't.
            let s = self.follow(x);
            let need = |s: &Value| {
                s.get("required").and_then(Value::as_array).map_or(0, |r| r.iter().filter_map(Value::as_str).filter(|k| v.get(*k).is_none()).count())
            };
            let need = need(s) + if std::ptr::eq(s, x) { 0 } else { need(x) };
            let fits = s.get("type").and_then(Value::as_str).is_none_or(|t| is_type(v, t));
            let wrong = p.iter().filter(|q| q.grade == Grade::Wrong).count();
            let score = usize::from(!fits) * 10_000 + need * 1000 + wrong * 10 + p.len();
            if found.as_ref().is_none_or(|f| score < f.0) {
                found = Some((score, p));
            }
        }
        let Some((score, p)) = found else { return };
        if score >= 1000 {
            // Nothing fits even roughly: name the forms rather than the faults of one of them.
            let forms: Vec<String> = any
                .iter()
                .filter_map(|x| {
                    let s = self.follow(x);
                    if let Some(k) = s.get("required").and_then(|r| r.get(0)).and_then(Value::as_str) {
                        return Some(format!("{{\"{k}\": …}}"));
                    }
                    s.get("type").and_then(Value::as_str).map(|t| called(t).to_string()).or_else(|| s.get("title").and_then(Value::as_str).map(String::from))
                })
                .collect();
            let mut forms = forms;
            forms.dedup();
            if forms.len() > 1 {
                out.push(Problem {
                    grade: Grade::Wrong,
                    at: at.into(),
                    say: format!("{} is none of the forms that can stand here: {}", short(v), forms.join(", ")),
                });
                return;
            }
        }
        out.extend(p);
    }
}

/// On which line of `text` the value stands that a path like `/hotkeys/3/type` leads to.
pub fn line_of(text: &str, at: &str) -> Option<usize> {
    let mut i = 0;
    let b = text.as_bytes();
    let line = |i: usize| b[..i].iter().filter(|c| **c == b'\n').count() + 1;
    fn space(b: &[u8], i: &mut usize) {
        while b.get(*i).is_some_and(|c| c.is_ascii_whitespace()) {
            *i += 1;
        }
    }
    fn text_end(b: &[u8], i: &mut usize) -> Option<()> {
        *i += 1;
        loop {
            match b.get(*i)? {
                b'\\' => *i += 2,
                b'"' => {
                    *i += 1;
                    return Some(());
                }
                _ => *i += 1,
            }
        }
    }
    fn skip(b: &[u8], i: &mut usize) -> Option<()> {
        space(b, i);
        match b.get(*i)? {
            b'"' => text_end(b, i),
            b'{' | b'[' => {
                let mut depth = 0;
                loop {
                    match b.get(*i)? {
                        b'"' => {
                            text_end(b, i)?;
                            continue;
                        }
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            if depth == 0 {
                                *i += 1;
                                return Some(());
                            }
                        }
                        _ => {}
                    }
                    *i += 1;
                }
            }
            _ => {
                while b.get(*i).is_some_and(|c| !matches!(c, b',' | b'}' | b']') && !c.is_ascii_whitespace()) {
                    *i += 1;
                }
                Some(())
            }
        }
    }
    for step in at.split('/').skip(1) {
        let step = step.replace("~1", "/").replace("~0", "~");
        space(b, &mut i);
        let list = *b.get(i)? == b'[';
        i += 1;
        let mut n = 0usize;
        loop {
            space(b, &mut i);
            if list {
                if step.parse() == Ok(n) {
                    break;
                }
            } else {
                let from = i;
                if *b.get(i)? != b'"' {
                    return None;
                }
                text_end(b, &mut i)?;
                let key: String = serde_json::from_str(&text[from..i]).ok()?;
                space(b, &mut i);
                i += 1;
                if key == step {
                    break;
                }
            }
            skip(b, &mut i)?;
            space(b, &mut i);
            if *b.get(i)? != b',' {
                return None;
            }
            i += 1;
            n += 1;
        }
    }
    space(b, &mut i);
    Some(line(i))
}

/// The schema of a type, tidied for publishing. `part` is "head" or "line" for files with one object per line, which have
/// a schema for each of the two.
pub fn publish<T: schemars::JsonSchema>(name: &str, version: u32, title: &str, about: &str, part: Option<&str>) -> Value {
    let mut generator = schemars::generate::SchemaSettings::draft2020_12().into_generator();
    let root = generator.root_schema_for::<T>().to_value();
    let mut out = Map::new();
    out.insert("$schema".into(), json!("https://json-schema.org/draft/2020-12/schema"));
    let (file, one) = match part {
        Some("head") => (format!("{name}-{version}.head"), " Every line of the file is a JSON object of its own. This schema is for the first one."),
        Some(_) => (format!("{name}-{version}.line"), " Every line of the file is a JSON object of its own. This schema is for all but the first one."),
        None => (format!("{name}-{version}"), ""),
    };
    out.insert("$id".into(), json!(format!("https://umodo.org/formats/{file}.schema.json")));
    out.insert("title".into(), json!(title));
    out.insert("description".into(), json!(format!("{about}{one}")));
    if let Value::Object(m) = root {
        for (k, v) in m {
            if !matches!(k.as_str(), "$schema" | "title" | "description") {
                out.insert(k, v);
            }
        }
    }
    let mut v = Value::Object(out);
    tidy(&mut v);
    if part != Some("line")
        && let Some(u) = v.pointer_mut("/properties/umodo")
    {
        *u = json!({"const": format!("{name}/{version}"), "description": "The type of the file and the version of its meaning. Always the first key."});
    }
    v
}

/// Takes out what only Rust needs: number formats, defaults that say nothing, null beside a type.
fn tidy(v: &mut Value) {
    match v {
        Value::Object(m) => {
            if let Some(f) = m.get("format").and_then(Value::as_str)
                && matches!(f, "double" | "float" | "uint" | "uint8" | "uint16" | "uint32" | "uint64" | "int" | "int32" | "int64")
            {
                m.remove("format");
            }
            if m.get("default").is_some_and(|d| d.is_null() || *d == json!([]) || *d == json!({}) || *d == json!("") || *d == json!(false)) {
                m.remove("default");
            }
            // A key that may be left out isn't written as null.
            if let Some(Value::Array(t)) = m.get_mut("type") {
                t.retain(|x| x != "null");
                if t.len() == 1 {
                    let one = t.pop().unwrap();
                    m.insert("type".into(), one);
                }
            }
            if let Some(Value::Array(a)) = m.get_mut("anyOf") {
                a.retain(|x| x != &json!({"type": "null"}));
                if a.len() == 1 {
                    let one = a.pop().unwrap();
                    m.shift_remove("anyOf");
                    if let Value::Object(o) = one {
                        for (k, x) in o {
                            m.entry(k).or_insert(x);
                        }
                    }
                }
            }
            m.values_mut().for_each(tidy);
        }
        Value::Array(a) => a.iter_mut().for_each(tidy),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_that_help() {
        let s = json!({
            "type": "object", "required": ["umodo", "keys"],
            "properties": {
                "umodo": {"type": "string"}, "title": {"type": "string"},
                "keys": {"type": "array", "items": {"$ref": "#/$defs/key"}}
            },
            "$defs": {"key": {"anyOf": [
                {"type": "string"},
                {"type": "object", "required": ["hotkey"], "properties": {"hotkey": {"type": "string"}, "type": {"enum": ["press", "drag"]}, "times": {"type": "integer", "minimum": 1}}},
                {"type": "object", "required": ["hotstring"], "properties": {"hotstring": {"type": "string"}}}
            ]}}
        });
        let v = json!({"umodo": "keys/1", "titel": "x", "p:x": 1, "keys": ["a", {"hotkey": "G", "type": "pres"}, {"hotkey": 5, "times": 0}, {"hotkye": "G"}, 7, {"nothing": 1}]});
        let p: Vec<String> = check(&s, &v).iter().map(|p| p.to_string()).collect();
        assert_eq!(
            p,
            [
                "unknown at /titel: Umodo doesn't know the key \"titel\" here, and keeps it as it is; did you mean \"title\"?",
                "wrong at /keys/1/type: \"pres\" isn't one of: press, drag; did you mean press?",
                "wrong at /keys/2/hotkey: should be a text, but it is a number: 5",
                "wrong at /keys/2/times: 0 is too small; it can be 1 at the least",
                "wrong at /keys/3: {\"hotkye\":\"G\"} is none of the forms that can stand here: a text, {\"hotkey\": …}, {\"hotstring\": …}",
                "wrong at /keys/4: 7 is none of the forms that can stand here: a text, {\"hotkey\": …}, {\"hotstring\": …}",
                "wrong at /keys/5: {\"nothing\":1} is none of the forms that can stand here: a text, {\"hotkey\": …}, {\"hotstring\": …}",
            ]
        );
        assert_eq!(check(&s, &json!({"umodo": "keys/1"}))[0].say, "\"keys\" is missing");
    }

    #[test]
    fn where_a_value_stands() {
        let text = "{\n  \"a\": [1, {\"x\": \"}\\\"\"},\n    {\"b\": 2}],\n  \"c/d\": {\n    \"e\": [\n      5,\n      6\n    ]\n  }\n}\n";
        let v: Value = serde_json::from_str(text).unwrap();
        for (at, line) in [("", 1), ("/a", 2), ("/a/1/x", 2), ("/a/2/b", 3), ("/c~1d/e/1", 7)] {
            assert!(v.pointer(at).is_some());
            assert_eq!(line_of(text, at), Some(line), "{at}");
        }
        assert_eq!(line_of(text, "/a/9"), None);
        assert_eq!(line_of(text, "/zz"), None);
    }
}
