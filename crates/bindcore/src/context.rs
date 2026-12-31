//! Contexts: whether what a hotkey, a trigger or a menu asks for holds right now.

use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use umodo_formats::query::{self, Matcher, Pattern, Query, TextMatcher};
use umodo_formats::time::Now;
use umodo_formats::types::run::{Context, Day, Holds};
use umodo_formats::value::Value;

/// What is known about the moment.
#[derive(Clone, Debug, Default)]
pub struct World {
    /// The program in front: "blender.exe".
    pub app: String,
    /// The title of the window in front.
    pub window: String,
    /// The area of Umodo under the mouse: "explorer/contents".
    pub area: String,
    /// The caret is in a field for text.
    pub text_field: bool,
    /// The contexts that programs say they are in: "explorer:over-item".
    pub said: BTreeSet<String>,
    pub variables: BTreeMap<String, Json>,
    /// The latest value of tracks: "app.idle".
    pub tracks: BTreeMap<String, Json>,
    /// Infos of what is selected.
    pub selected: BTreeMap<String, Json>,
    /// The name of this device.
    pub device: String,
}

pub const SYSTEM: &str = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else if cfg!(target_os = "android") { "android" } else if cfg!(target_os = "ios") { "ios" } else { "linux" };

/// Whether a value is like what is written: "draw", ">5", "3..5".
pub fn is_like(v: Option<&Json>, is: Option<&Json>, now: &Now) -> bool {
    let Some(is) = is else {
        return match v {
            None | Some(Json::Null) => false,
            Some(Json::Bool(b)) => *b,
            Some(Json::Number(n)) => n.as_f64() != Some(0.0),
            Some(Json::String(s)) => !s.is_empty(),
            Some(_) => true,
        };
    };
    let Some(v) = v else { return is.is_null() };
    let Some(text) = is.as_str() else { return is == v || (is.as_f64().is_some() && is.as_f64() == v.as_f64()) };
    let quoted = if text.contains(' ') && !text.starts_with('"') { format!("\"{text}\"") } else { text.to_string() };
    match query::parse(&format!("value:{quoted}")).query {
        Query::Key { tests, .. } => tests.iter().any(|t| Matcher::new(t, now).matches(&Value::read(v, None))),
        _ => v.as_str() == Some(text),
    }
}

fn like(pattern: &str, text: &str) -> bool {
    match query::parse(&format!("\"{}\"", pattern.replace('"', ""))).query {
        Query::Text(p) => TextMatcher::new(&p).matches(text),
        _ => TextMatcher::new(&Pattern::text(pattern)).matches(text),
    }
}

/// Minutes since midnight.
fn minutes(s: &str) -> Option<i32> {
    let (h, m) = s.split_once(':')?;
    Some(h.trim().parse::<i32>().ok()? * 60 + m.trim().parse::<i32>().ok()?)
}

impl World {
    pub fn holds(&self, c: &Context, now: &Now) -> bool {
        match c {
            Context::Name(n) => match n.strip_prefix('!') {
                Some(n) => !self.named(n),
                None => self.named(n),
            },
            Context::Is(h) => self.all(h, now),
        }
    }

    fn named(&self, n: &str) -> bool {
        match n {
            "core:text-field" | "text-field" => self.text_field,
            // "blender:over" also holds while "blender:over/dopesheet" does.
            _ => self.said.contains(n) || self.said.range(format!("{n}/")..).next().is_some_and(|s| s.strip_prefix(n).is_some_and(|r| r.starts_with('/'))) || n.strip_prefix("app:").is_some_and(|a| a.eq_ignore_ascii_case(&self.app)),
        }
    }

    fn all(&self, h: &Holds, now: &Now) -> bool {
        let app = |a: &String| {
            let bare = |s: &str| s.to_lowercase().trim_end_matches(".exe").to_string();
            bare(a) == bare(&self.app)
        };
        let clock = now.local();
        h.app.as_ref().is_none_or(|a| a.all().iter().any(app))
            && h.window.as_ref().is_none_or(|w| like(w, &self.window))
            && h.area.as_ref().is_none_or(|a| a.eq_ignore_ascii_case(if a.contains('/') { &self.area } else { self.area.split('/').next().unwrap_or("") }))
            && h.text_field.is_none_or(|t| t == self.text_field)
            && h.track.as_ref().is_none_or(|t| is_like(self.tracks.get(t), h.is.as_ref(), now))
            && h.variable.as_ref().is_none_or(|t| is_like(self.variables.get(t), h.is.as_ref(), now))
            && h.hours.as_ref().is_none_or(|[a, b]| {
                let at = clock.hour() as i32 * 60 + clock.minute() as i32;
                match (minutes(a), minutes(b)) {
                    (Some(a), Some(b)) if a <= b => (a..b).contains(&at),
                    // Over midnight.
                    (Some(a), Some(b)) => at >= a || at < b,
                    _ => false,
                }
            })
            && (h.days.is_empty() || h.days.iter().any(|d| day(d) == clock.weekday().to_monday_zero_offset()))
            && h.system.as_ref().is_none_or(|s| s.all().iter().any(|s| s.eq_ignore_ascii_case(SYSTEM)))
            && h.device.as_ref().is_none_or(|d| d.all().iter().any(|d| d.eq_ignore_ascii_case(&self.device)))
            && h.r#if.as_ref().is_none_or(|f| self.formula(f, now))
            && h.not.as_ref().is_none_or(|c| !self.holds(c, now))
    }

    fn formula(&self, f: &str, now: &Now) -> bool {
        struct Of<'a>(&'a World);
        impl umodo_formats::formula::Infos for Of<'_> {
            fn get(&self, p: &umodo_formats::infos::InfoPath) -> Vec<Value> {
                self.0.selected.get(&p.to_string()).map(|j| Value::read(j, None)).into_iter().collect()
            }
        }
        umodo_formats::formula::parse(f.trim_start_matches('=')).is_ok_and(|f| f.run(&Of(self), now).is_true())
    }
}

fn day(d: &Day) -> i8 {
    match d {
        Day::Mon => 0,
        Day::Tue => 1,
        Day::Wed => 2,
        Day::Thu => 3,
        Day::Fri => 4,
        Day::Sat => 5,
        Day::Sun => 6,
    }
}

/// How much a context asks for: of two hotkeys on the same keys, the more specific one goes first.
pub fn weight(all: &[Context]) -> usize {
    all.iter()
        .map(|c| match c {
            Context::Name(n) if n.is_empty() => 0,
            Context::Name(_) => 2,
            Context::Is(h) => {
                let n = |b: bool| usize::from(b);
                2 * (n(h.app.is_some()) + n(h.window.is_some()) + n(h.area.is_some()) + n(h.track.is_some()) + n(h.variable.is_some()) + n(h.r#if.is_some())) + n(h.text_field.is_some()) + n(h.hours.is_some()) + n(!h.days.is_empty()) + n(h.not.is_some())
            }
        })
        .sum()
}
