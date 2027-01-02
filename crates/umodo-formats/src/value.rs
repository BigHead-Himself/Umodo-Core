//! The values of infos: what stands behind a key.
//!
//! In a file a value is plain JSON wherever that says enough: a text, a number, true or false, a list. Where it
//! doesn't, it is an object whose first key says what it is:
//!
//! ```json
//! {"file": "../Album/pic23.png"}                     a file (all that a ulink can say may follow)
//! {"item": "0193f2a0…", "title": "Dune"}              another item of Umodex
//! {"amount": 1250, "unit": "EUR"}                     a number with a unit
//! {"from": "2026-07-15", "to": "2026-07-20"}          a stretch of time
//! {"json": {"any": "thing"}}                          data that only its app understands
//! ```
//!
//! What kind of value a key holds can be declared once for the key (`{"key": "stay", "type": "duration"}`). Without
//! that, a value is taken for what it looks like, and the search tries to read it as what it is compared with.

use crate::time::{Micros, Now, Span, Time, read_duration};
use jiff::tz::TimeZone;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json, json};

/// What kind of values a key has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Text,
    Number,
    YesNo,
    /// A point or a stretch of time, as exact as it is known: 2026, 2026-07-15, 2026-07-15T10:30Z.
    Time,
    /// How long: 1h30m, 4d.
    Duration,
    /// Bytes, shown as KB, MB, GB.
    Size,
    /// #rrggbb or #rrggbbaa.
    Color,
    /// One of the words in `choices`.
    Choice,
    File,
    Item,
    Json,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Amount(f64, String),
    Flag(bool),
    Time(Time, String),
    Between(Option<Time>, Option<Time>, Json),
    Duration(i64),
    Color([u8; 4]),
    /// The address, and all that the object said about it.
    File(String, Json),
    Item(String, Json),
    Json(Json),
}

impl Value {
    /// The value in a file. `kind` is what the key was declared as.
    pub fn read(j: &Json, kind: Option<Kind>) -> Value {
        match j {
            Json::Bool(b) => Value::Flag(*b),
            Json::Number(n) => {
                let n = n.as_f64().unwrap_or(0.0);
                match kind {
                    // A year on its own is a time, if the key holds times.
                    Some(Kind::Time) if n.fract() == 0.0 => Time::read(&format!("{n}")).map_or(Value::Number(n), |t| Value::Time(t, format!("{n}"))),
                    // So many seconds.
                    Some(Kind::Duration) => Value::Duration((n * 1e6) as Micros),
                    _ => Value::Number(n),
                }
            }
            Json::String(s) => Value::read_text(s, kind),
            Json::Object(m) => Value::read_object(m, j),
            _ => Value::Json(j.clone()),
        }
    }

    fn read_text(s: &str, kind: Option<Kind>) -> Value {
        let text = || Value::Text(s.to_string());
        match kind {
            None => {
                // Only what can't be anything else: a full date, a color with its sign.
                if s.len() >= 10
                    && s.as_bytes()[4] == b'-'
                    && let Some(t) = Time::read(s)
                {
                    return Value::Time(t, s.to_string());
                }
                if s.len() >= 7
                    && s.starts_with('#')
                    && let Some(c) = read_color(s)
                {
                    return Value::Color(c);
                }
                text()
            }
            Some(Kind::Time) => Time::read(s).map_or_else(text, |t| Value::Time(t, s.to_string())),
            Some(Kind::Duration) => read_duration(s).map_or_else(text, |d| Value::Duration(d.0)),
            Some(Kind::Size) => read_size(s).map_or_else(text, |(n, _)| Value::Number(n)),
            Some(Kind::Number) => read_amount(s).map_or_else(text, |(n, u)| if u.is_empty() { Value::Number(n) } else { Value::Amount(n, u) }),
            Some(Kind::Color) => read_color(s).map_or_else(text, Value::Color),
            Some(Kind::YesNo) => read_flag(s).map_or_else(text, Value::Flag),
            Some(Kind::File) => Value::File(s.to_string(), json!(s)),
            Some(Kind::Item) => Value::Item(s.strip_prefix("item:").unwrap_or(s).to_string(), json!(s)),
            Some(Kind::Text | Kind::Choice | Kind::Json) => text(),
        }
    }

    fn read_object(m: &Map<String, Json>, j: &Json) -> Value {
        let Some((first, v)) = m.iter().next() else { return Value::Json(j.clone()) };
        match (first.as_str(), v) {
            ("text", Json::String(s)) => Value::Text(s.clone()),
            ("number", Json::Number(n)) => Value::Number(n.as_f64().unwrap_or(0.0)),
            ("amount", Json::Number(n)) => Value::Amount(n.as_f64().unwrap_or(0.0), m.get("unit").and_then(Json::as_str).unwrap_or("").to_string()),
            ("time", Json::String(s)) => Time::read(s).map_or_else(|| Value::Json(j.clone()), |t| Value::Time(t, s.clone())),
            ("duration", Json::String(s)) => read_duration(s).map_or_else(|| Value::Json(j.clone()), |d| Value::Duration(d.0)),
            ("color", Json::String(s)) => read_color(s).map_or_else(|| Value::Json(j.clone()), Value::Color),
            ("from" | "to", _) => {
                let t = |k: &str| m.get(k).and_then(Json::as_str).and_then(Time::read);
                Value::Between(t("from"), t("to"), j.clone())
            }
            ("file", Json::String(s)) => Value::File(s.clone(), j.clone()),
            ("item", Json::String(s)) => Value::Item(s.clone(), j.clone()),
            ("json", x) => Value::Json(x.clone()),
            _ => Value::Json(j.clone()),
        }
    }

    /// As it stands in a file: [`Value::read`] gives the same value back, even without knowing the key.
    pub fn write(&self) -> Json {
        match self {
            // A text that would be taken for something else says that it is one.
            Value::Text(s) => {
                if matches!(Value::read_text(s, None), Value::Text(_)) {
                    json!(s)
                } else {
                    json!({ "text": s })
                }
            }
            Value::Number(n) => number(*n),
            Value::Amount(n, u) => json!({"amount": number(*n), "unit": u}),
            Value::Flag(b) => json!(b),
            Value::Time(_, s) => {
                if matches!(Value::read_text(s, None), Value::Time(..)) {
                    json!(s)
                } else {
                    json!({ "time": s })
                }
            }
            Value::Between(_, _, j) | Value::Item(_, j @ Json::Object(_)) | Value::File(_, j @ Json::Object(_)) => j.clone(),
            Value::Duration(d) => json!({"duration": crate::time::duration_text(*d)}),
            Value::Color(c) => json!(color_text(*c)),
            Value::File(a, _) => json!({ "file": a }),
            Value::Item(id, _) => json!({ "item": id }),
            Value::Json(j) => {
                let plain = !matches!(Value::read(j, None), Value::Json(ref x) if x == j);
                if plain { json!({ "json": j }) } else { j.clone() }
            }
        }
    }

    /// For showing and for searching as text.
    pub fn say(&self) -> String {
        match self {
            Value::Text(s) | Value::Time(_, s) => s.clone(),
            Value::Number(n) => number(*n).to_string(),
            Value::Amount(n, u) => format!("{} {u}", number(*n)).trim_end().to_string(),
            Value::Flag(b) => if *b { "true" } else { "false" }.to_string(),
            Value::Between(_, _, j) => {
                let t = |k: &str| j.get(k).and_then(Json::as_str).unwrap_or("").to_string();
                format!("{}..{}", t("from"), t("to"))
            }
            Value::Duration(d) => crate::time::duration_text(*d),
            Value::Color(c) => color_text(*c),
            Value::File(a, j) => j.get("title").and_then(Json::as_str).map_or_else(|| crate::address::Address::read(a).name().to_string(), String::from),
            Value::Item(id, j) => j.get("title").and_then(Json::as_str).unwrap_or(id).to_string(),
            Value::Json(Json::Array(a)) => a.iter().map(|x| Value::read(x, None).say()).collect::<Vec<_>>().join(", "),
            Value::Json(j) => crate::json::line(j),
        }
    }

    /// The number to compare and sort by, if it is one.
    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Number(n) | Value::Amount(n, _) => Some(*n),
            Value::Flag(b) => Some(f64::from(u8::from(*b))),
            Value::Text(s) => read_amount(s).map(|x| x.0),
            _ => None,
        }
    }

    /// The number that is added up with those of others: that of [`Value::number`], or how many seconds something takes.
    pub fn summand(&self) -> Option<f64> {
        match self {
            Value::Duration(d) => Some(*d as f64 / 1e6),
            v => v.number(),
        }
    }

    pub fn span(&self, zone: &TimeZone) -> Option<Span> {
        match self {
            Value::Time(t, _) => Some(t.span(zone)),
            Value::Between(a, b, _) => Some(Span { from: a.map_or(i64::MIN, |t| t.span(zone).from), to: b.map_or(i64::MAX, |t| t.span(zone).to) }),
            Value::Text(s) => Time::read(s).map(|t| t.span(zone)),
            Value::Number(n) if n.fract() == 0.0 && (1000.0..3000.0).contains(n) => Time::read(&n.to_string()).map(|t| t.span(zone)),
            _ => None,
        }
    }

    pub fn duration(&self) -> Option<i64> {
        match self {
            Value::Duration(d) => Some(*d),
            Value::Text(s) => read_duration(s).map(|d| d.0),
            _ => None,
        }
    }
}

/// A whole number without its `.0`.
pub fn number(n: f64) -> Json {
    if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 { json!(n as i64) } else { json!(n) }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`.
pub fn read_color(s: &str) -> Option<[u8; 4]> {
    let h = s.strip_prefix('#')?;
    let n = u32::from_str_radix(h, 16).ok().filter(|_| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let b = |shift: u32| (n >> shift) as u8;
    match h.len() {
        3 => Some([(b(8) & 15) * 17, (b(4) & 15) * 17, (b(0) & 15) * 17, 255]),
        6 => Some([b(16), b(8), b(0), 255]),
        8 => Some([b(24), b(16), b(8), b(0)]),
        _ => None,
    }
}

pub fn color_text(c: [u8; 4]) -> String {
    let [r, g, b, a] = c;
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

pub fn read_flag(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

/// A number, or a number with a unit: `4.5`, `1250 EUR`, `€12`, `80%`.
pub fn read_amount(s: &str) -> Option<(f64, String)> {
    let t = s.trim();
    let from = t.find(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))?;
    let (front, rest) = t.split_at(from);
    // A sign may stand before the currency too: -$5.
    if front.chars().count() > 3 || front.chars().any(char::is_whitespace) && front.trim().is_empty() {
        return None;
    }
    let end =
        rest.char_indices().find(|(i, c)| !(c.is_ascii_digit() || matches!(c, '.' | '_') || (*i == 0 && matches!(c, '-' | '+')))).map_or(rest.len(), |x| x.0);
    let n: f64 = rest[..end].replace('_', "").parse().ok()?;
    let unit = rest[end..].trim();
    if (!front.trim().is_empty() && !unit.is_empty())
        || unit.chars().count() > 12
        || unit.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | ':' | '/' | ',' | '.'))
        || unit.contains(' ')
    {
        return None;
    }
    Some((n, if unit.is_empty() { front.trim().to_string() } else { unit.to_string() }))
}

/// `100mb`, `1.5 GB`, `4096`: bytes, and how much one step of the number as it was typed is (for `size:1kb`, which
/// is every size that shows as 1 KB). A KB is 1024 bytes, as in Windows and in Everything.
pub fn read_size(s: &str) -> Option<(f64, f64)> {
    let t = s.trim().to_ascii_lowercase();
    let n = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
    let value: f64 = t[..n].parse().ok()?;
    let unit = match t[n..].trim() {
        "" | "b" | "byte" | "bytes" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1048576.0,
        "g" | "gb" | "gib" => 1073741824.0,
        "t" | "tb" | "tib" => 1099511627776.0,
        "p" | "pb" | "pib" => 1125899906842624.0,
        _ => return None,
    };
    let digits = t[..n].split_once('.').map_or(0, |x| x.1.len() as i32);
    Some((value * unit, unit / 10f64.powi(digits)))
}

/// Bytes for people: `4.5 MB`.
pub fn size_text(bytes: f64) -> String {
    let (mut n, mut u) = (bytes, 0);
    while n >= 1024.0 && u < 5 {
        n /= 1024.0;
        u += 1;
    }
    let unit = ["bytes", "KB", "MB", "GB", "TB", "PB"][u];
    if n.fract().abs() < 0.05 || n >= 100.0 { format!("{} {unit}", n.round()) } else { format!("{n:.1} {unit}") }
}

/// What the search compares a value with: read once, as all the things that it might be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub number: Option<(f64, f64)>,
    pub time: Option<Span>,
    /// A moment that long ago.
    pub age: Option<Micros>,
    pub duration: Option<(i64, i64)>,
    pub size: Option<(f64, f64)>,
    pub flag: Option<bool>,
}

impl Reading {
    pub fn new(text: &str, now: &Now) -> Reading {
        let duration = read_duration(text).map(|(d, u)| (d, d + crate::time::length(u)));
        Reading {
            number: read_amount(text).map(|(n, _)| (n, n)),
            time: crate::time::read_when(text, now),
            age: crate::time::read_age(text, now),
            duration,
            size: size_word(text).or_else(|| read_size(text).map(|(n, step)| (n, n + step))),
            flag: read_flag(text),
        }
    }
}

/// Everything's words for sizes.
fn size_word(text: &str) -> Option<(f64, f64)> {
    const K: f64 = 1024.0;
    const M: f64 = 1048576.0;
    Some(match text.trim().to_ascii_lowercase().as_str() {
        "empty" => (0.0, 1.0),
        "tiny" => (1.0, 10.0 * K),
        "small" => (10.0 * K, 100.0 * K),
        "medium" => (100.0 * K, M),
        "large" => (M, 16.0 * M),
        "huge" => (16.0 * M, 128.0 * M),
        "gigantic" => (128.0 * M, f64::INFINITY),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_come_back_as_they_were() {
        for j in [
            json!("Lisbon"),
            json!(4.5),
            json!(12),
            json!(true),
            json!("2026-07-15"),
            json!("2026-07-15T10:30Z"),
            json!({"file":"../a.png","title":"A"}),
            json!({"item":"0193","title":"Dune"}),
            json!({"amount":1250,"unit":"EUR"}),
            json!({"from":"2026-07-15","to":"2026-07-20"}),
            json!("#ff8800"),
            json!({"json":{"file":"not a link"}}),
            json!(["a", 1]),
            json!({"text":"2026-07-15"}),
            json!({"duration":"1h30m"}),
            json!({"any":{"thing":1}}),
            json!(null),
            json!("1998"),
            json!("#music"),
        ] {
            assert_eq!(Value::read(&j, None).write(), j);
        }
        assert_eq!(Value::Text("2026-07-15".into()).write(), json!({"text":"2026-07-15"}));
    }

    #[test]
    fn a_declared_kind_decides() {
        assert!(matches!(Value::read(&json!("1998"), Some(Kind::Time)), Value::Time(..)));
        assert!(matches!(Value::read(&json!(1998), Some(Kind::Time)), Value::Time(..)));
        assert_eq!(Value::read(&json!("9 days"), Some(Kind::Duration)), Value::Duration(9 * crate::time::DAY));
        assert_eq!(Value::read(&json!("4.5 MB"), Some(Kind::Size)), Value::Number(4.5 * 1048576.0));
        assert_eq!(Value::read(&json!("1250 EUR"), Some(Kind::Number)), Value::Amount(1250.0, "EUR".into()));
        assert_eq!(Value::read(&json!("2026-07-15"), Some(Kind::Text)), Value::Text("2026-07-15".into()));
        assert_eq!(Value::read(&json!("someday"), Some(Kind::Time)), Value::Text("someday".into()));
    }

    #[test]
    fn numbers_with_units() {
        for (t, n, u) in [("4.5", 4.5, ""), ("1250 EUR", 1250.0, "EUR"), ("€12", 12.0, "€"), ("80%", 80.0, "%"), ("-3", -3.0, ""), ("5kg", 5.0, "kg")] {
            assert_eq!(read_amount(t), Some((n, u.to_string())), "{t}");
        }
        for t in ["", "abc", "2026-07-15", "1.2.3", "3 little pigs", "10:30", "v2 final"] {
            assert_eq!(read_amount(t), None, "{t}");
        }
    }

    #[test]
    fn sizes() {
        assert_eq!(read_size("1kb"), Some((1024.0, 1024.0)));
        assert_eq!(read_size("1.5 MB"), Some((1572864.0, 104857.6)));
        assert_eq!(size_text(1572864.0), "1.5 MB");
        assert_eq!(size_text(0.0), "0 bytes");
        assert_eq!(size_text(2048.0), "2 KB");
    }

    #[test]
    fn colors() {
        assert_eq!(read_color("#f80"), Some([255, 136, 0, 255]));
        assert_eq!(color_text(read_color("#11223344").unwrap()), "#11223344");
        assert_eq!(read_color("#+12345"), None);
        assert_eq!(read_color("red"), None);
    }
}
