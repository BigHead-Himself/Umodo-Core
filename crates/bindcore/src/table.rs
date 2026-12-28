//! All hotkeys there are: those that programs bring, what the user changed about them, and the user's own.

use crate::code::{Code, Layout};
use crate::context;
use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use umodo_formats::keys::Keys;
use umodo_formats::types::doo::Keys as KeySet;
use umodo_formats::types::run::{Context, Does, Hotkey, HotkeyType};

/// A file with hotkeys.
#[derive(Clone, Debug, Default)]
pub struct Set {
    /// Its name: "boxcore" for the set that a program brings, or the path within the user's folder.
    pub name: String,
    pub path: PathBuf,
    /// The user's own, and not a program's.
    pub user: bool,
    pub keys: KeySet,
}

/// A hotkey that is ready to be compared with keys.
#[derive(Clone, Debug)]
pub struct Bound {
    /// "boxcore/new-box": its set and its id, or its number in the set.
    pub id: String,
    pub set: usize,
    pub n: usize,
    pub user: bool,
    pub held: Vec<Code>,
    /// None: it is typed, as `text`.
    pub key: Option<Code>,
    pub text: String,
    pub kind: HotkeyType,
    pub when: Vec<Context>,
    pub weight: usize,
    pub off: bool,
    pub hotkey: Hotkey,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub sets: Vec<Set>,
    pub all: Vec<Bound>,
    /// What is wrong with hotkeys that can't be used, by their ids.
    pub wrong: Vec<(String, String)>,
}

/// Lays what is changed over what was there.
fn change(was: &Hotkey, to: &Hotkey) -> Hotkey {
    let mut a = serde_json::to_value(was).unwrap_or_default();
    if let (Json::Object(a), Ok(Json::Object(b))) = (&mut a, serde_json::to_value(to)) {
        // Keys and letters rule each other out.
        if b.contains_key("hotkey") {
            a.remove("hotstring");
        }
        if b.contains_key("hotstring") {
            a.remove("hotkey");
        }
        a.extend(b.into_iter().filter(|(k, _)| k != "id"));
    }
    serde_json::from_value(a).unwrap_or_else(|_| was.clone())
}

impl Table {
    /// Puts the sets together. Those of programs come first in `sets`, the user's own after them.
    pub fn new(sets: Vec<Set>, layout: Layout) -> Table {
        let mut t = Table { sets, ..Default::default() };
        let changes: Vec<(String, Hotkey)> = t.sets.iter().filter(|s| s.user && !s.keys.off).flat_map(|s| s.keys.changes.good().map(|c| (c.of.clone(), c.to.clone()))).collect();
        for (i, s) in t.sets.iter().enumerate() {
            for (n, h) in s.keys.keys.each() {
                let id = format!("{}/{}", s.name, h.id.clone().unwrap_or_else(|| (n + 1).to_string()));
                let mut h = h.clone();
                for (_, c) in changes.iter().filter(|c| c.0 == id) {
                    h = change(&h, c);
                }
                let when: Vec<Context> = s.keys.when.iter().chain(&h.when).cloned().collect();
                let mut b = Bound { id, set: i, n, user: s.user, held: vec![], key: None, text: String::new(), kind: h.r#type.clone().unwrap_or(HotkeyType::Press), weight: context::weight(&when), when, off: h.off || s.keys.off, hotkey: h };
                if let Some(k) = b.hotkey.hotkey.clone() {
                    let codes = Keys::read(&k).and_then(|k| {
                        let code = |k| Code::of(k, layout).ok_or_else(|| format!("no key here types {k}"));
                        Ok((k.held.iter().map(code).collect::<Result<Vec<_>, _>>()?, code(&k.key)?))
                    });
                    match codes {
                        Ok((held, key)) => (b.held, b.key) = (held, Some(key)),
                        Err(e) => {
                            t.wrong.push((b.id.clone(), e));
                            b.off = true;
                        }
                    }
                } else if let Some(s) = b.hotkey.hotstring.clone().filter(|s| !s.is_empty()) {
                    b.text = s;
                } else {
                    t.wrong.push((b.id.clone(), "it has no keys".into()));
                    b.off = true;
                }
                t.all.push(b);
            }
        }
        t
    }

    pub fn get(&self, id: &str) -> Option<&Bound> {
        self.all.iter().find(|b| b.id == id)
    }

    /// Hotkeys on the same keys, of the same type, that can hold at the same time: only the first one ever runs.
    pub fn clashes(&self) -> Vec<(usize, usize)> {
        let mut out = vec![];
        let on: Vec<usize> = (0..self.all.len()).filter(|i| !self.all[*i].off).collect();
        for (i, a) in on.iter().enumerate() {
            for b in &on[i + 1..] {
                let (x, y) = (&self.all[*a], &self.all[*b]);
                let mut held = [x.held.clone(), y.held.clone()];
                held.iter_mut().for_each(|h| h.sort());
                let same = x.key == y.key && x.text == y.text && held[0] == held[1] && !go_together(&x.kind, &y.kind);
                if same && x.when == y.when {
                    out.push((*a, *b));
                }
            }
        }
        out
    }
}

/// Whether two types can be on the same keys at once: one that is about the key going down, and one about it going up.
pub fn go_together(a: &HotkeyType, b: &HotkeyType) -> bool {
    use HotkeyType::*;
    let up = |t: &HotkeyType| matches!(t, Release);
    up(a) != up(b) && !matches!((a, b), (Quick, _) | (_, Quick))
}

impl Bound {
    /// Its name for people: "Ctrl+G (Press)".
    pub fn title(&self) -> String {
        if let Some(t) = &self.hotkey.title {
            return t.clone();
        }
        match &self.hotkey.hotkey {
            Some(k) => format!("{k} ({})", kind_name(&self.kind)),
            None => format!("{} (Hotstring)", self.text),
        }
    }

    /// What it runs.
    pub fn does(&self) -> Option<&Does> {
        self.hotkey.does.as_ref()
    }

    /// It gets in the way of writing: a key that types something, by itself or with such a key held.
    pub fn is_risky(&self) -> bool {
        let guards = |c: &Context| matches!(c, Context::Is(h) if h.text_field == Some(false)) || matches!(c, Context::Name(n) if n == "!core:text-field");
        self.key.is_some_and(|k| k.types()) && self.held.iter().all(|h| h.types() || *h == Code::SHIFT || matches!(h.0, 0xA0 | 0xA1)) && !self.when.iter().any(guards)
    }

    pub fn file<'a>(&self, t: &'a Table) -> &'a Path {
        &t.sets[self.set].path
    }
}

pub fn kind_name(k: &HotkeyType) -> &'static str {
    match k {
        HotkeyType::Press => "Press",
        HotkeyType::Drag => "Drag",
        HotkeyType::Twice => "Twice",
        HotkeyType::Loop => "Loop",
        HotkeyType::Release => "Release",
        HotkeyType::Quick => "Quick",
    }
}
