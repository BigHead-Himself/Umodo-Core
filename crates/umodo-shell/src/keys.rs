//! Hotkeys in Umodo's own windows: which one a key is, and which of them holds.

use egui::{Key, Modifiers};
use umodo_formats::keys::{Key as Named, Keys};
use umodo_host::{Args, Manifest};

/// A hotkey, and the command that it runs.
#[derive(Clone, Debug)]
pub struct Hot {
    pub keys: Keys,
    /// The contexts that all have to hold.
    pub when: Vec<String>,
    /// The app whose command it is; empty: the shell.
    pub app: String,
    /// Only in this kind of area.
    pub area: String,
    /// It works in every app.
    pub anywhere: bool,
    pub command: String,
    pub args: Args,
    /// It runs when the key is pressed twice, one right after the other.
    pub twice: bool,
}

/// The hotkeys that the commands of an app come with.
pub fn of(m: &Manifest) -> Vec<Hot> {
    let mut out = vec![];
    for c in &m.commands {
        for k in &c.keys {
            match Keys::read(&plain(k)) {
                Ok(keys) => out.push(Hot { keys, when: c.when.clone(), app: m.name.clone(), area: c.area.clone(), anywhere: c.everywhere, command: c.name.clone(), args: Args::default(), twice: false }),
                Err(e) => eprintln!("{}: {}: {e}", m.name, c.name),
            }
        }
    }
    out
}

/// The short names that are used here: vkc0 is the key left of 1, Rm the right mouse button.
pub fn plain(k: &str) -> String {
    k.split('+').map(|p| match p { "vkc0" => "[Backquote]", "Rm" => "RMouse", "Lm" => "LMouse", "Mm" => "MMouse", "Comma" => ",", p => p }).collect::<Vec<_>>().join("+")
}

/// How the keys of a hotkey are shown.
pub fn shown(k: &Keys) -> String {
    let one = |k: &Named| match k {
        Named::Place(p) if p == "Backquote" => "`".to_string(),
        Named::Place(p) => p.trim_start_matches("Key").trim_start_matches("Digit").to_string(),
        Named::Named("RMouse") => "Right-click".into(),
        Named::Named("LMouse") => "Click".into(),
        k => k.to_string(),
    };
    k.held.iter().chain([&k.key]).map(one).collect::<Vec<_>>().join("+")
}

/// Keys and buttons that are held besides Ctrl and the like, in the order of [`LEADS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leads {
    pub esc: bool,
    pub vkc0: bool,
    pub right: bool,
}

impl Leads {
    pub fn any(self) -> bool {
        self != Leads::default()
    }
}

fn letter(k: Key) -> Option<char> {
    use Key::*;
    let n = k.name();
    if n.len() == 1 && n.as_bytes()[0].is_ascii_alphanumeric() {
        return n.chars().next();
    }
    Some(match k {
        Comma => ',',
        Period => '.',
        Slash => '/',
        Backslash => '\\',
        Semicolon => ';',
        Quote => '\'',
        Backtick => '`',
        Minus => '-',
        Equals => '=',
        OpenBracket => '[',
        CloseBracket => ']',
        Colon => ':',
        Pipe => '|',
        Questionmark => '?',
        Exclamationmark => '!',
        _ => return None,
    })
}

fn named(k: Key) -> Option<&'static str> {
    use Key::*;
    Some(match k {
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        Escape => "Esc",
        Tab => "Tab",
        Backspace => "Backspace",
        Enter => "Enter",
        Space => "Space",
        Insert => "Insert",
        Delete => "Delete",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        Plus => "Plus",
        k => {
            let n = k.name();
            let number: u32 = n.strip_prefix('F')?.parse().ok()?;
            umodo_formats::keys::NAMES.iter().map(|n| n.0).find(|x| x.strip_prefix('F').and_then(|x| x.parse::<u32>().ok()) == Some(number))?
        }
    })
}

fn place(k: Key) -> Option<String> {
    use Key::*;
    let n = k.name();
    if n.len() == 1 {
        let c = n.chars().next()?;
        return Some(if c.is_ascii_digit() { format!("Digit{c}") } else { format!("Key{c}") });
    }
    let s = match k {
        Backtick => "Backquote",
        Minus => "Minus",
        Equals => "Equal",
        OpenBracket => "BracketLeft",
        CloseBracket => "BracketRight",
        Backslash => "Backslash",
        Semicolon => "Semicolon",
        Quote => "Quote",
        Comma => "Comma",
        Period => "Period",
        Slash => "Slash",
        _ => return None,
    };
    Some(s.into())
}

/// Whether a key is the one that is named.
pub fn is(k: &Named, key: Key, physical: Option<Key>) -> bool {
    match k {
        Named::Char(c) => letter(key).is_some_and(|x| x.eq_ignore_ascii_case(c)),
        Named::Named(n) => named(key) == Some(*n) || (*n == "Plus" && key == Key::Equals),
        Named::Place(p) => place(physical.unwrap_or(key)).as_deref() == Some(p),
    }
}

/// Keys that were pressed, with what was held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pressed {
    pub key: Key,
    pub physical: Option<Key>,
    pub with: Modifiers,
    pub leads: Leads,
}

impl Pressed {
    /// Whether they are what a hotkey asks for.
    pub fn is(&self, k: &Keys) -> bool {
        if !is(&k.key, self.key, self.physical) {
            return false;
        }
        // A window doesn't hear that CapsLock or a letter is held: such a hotkey is only for the ones that work everywhere.
        let heard = |h: &Named| match h {
            Named::Named(n) => ["Ctrl", "Shift", "Alt", "Win"].iter().any(|m| n.trim_start_matches(['L', 'R']) == *m) || matches!(*n, "Esc" | "RMouse"),
            Named::Place(p) => p == "Backquote",
            Named::Char(_) => false,
        };
        if !k.held.iter().all(heard) {
            return false;
        }
        let has = |names: &[&str]| k.held.iter().any(|h| matches!(h, Named::Named(n) if names.contains(n)));
        let place = |p: &str| k.held.iter().any(|h| matches!(h, Named::Place(x) if x == p));
        // Signs that need Shift on some keyboards are the same with it.
        let shifted = matches!(k.key, Named::Named("Plus")) || matches!(k.key, Named::Char(c) if !c.is_alphanumeric());
        let shift = has(&["Shift", "LShift", "RShift"]);
        let m = self.with;
        has(&["Ctrl", "LCtrl", "RCtrl"]) == (m.ctrl || m.command)
            && (shift == m.shift || (shifted && !shift))
            && has(&["Alt", "LAlt", "RAlt"]) == m.alt
            && has(&["Win", "LWin", "RWin"]) == (m.mac_cmd && !m.command)
            && (Leads { esc: has(&["Esc"]), vkc0: place("Backquote"), right: has(&["RMouse"]) }) == self.leads
    }

    /// How they are written, as the keys of a hotkey are: "Ctrl+Shift+G".
    pub fn shown(&self) -> Option<String> {
        let key = letter(self.key).map(|c| c.to_uppercase().to_string()).or(named(self.key).map(str::to_string))?;
        let m = self.with;
        let held = [(self.leads.esc, "Esc"), (self.leads.vkc0, "`"), (self.leads.right, "Right-click"), (m.ctrl || m.command, "Ctrl"), (m.mac_cmd && !m.command, "Win"), (m.alt, "Alt"), (m.shift, "Shift")];
        Some(held.into_iter().filter(|h| h.0).map(|h| h.1).chain([key.as_str()]).collect::<Vec<_>>().join("+"))
    }
}

impl Hot {
    /// Whether this is what was pressed, with what was held.
    pub fn is(&self, key: Key, physical: Option<Key>, m: Modifiers, leads: Leads) -> bool {
        Pressed { key, physical, with: m, leads }.is(&self.keys)
    }
}

/// Whether a condition of a command holds: a context of its own app, one of another ("core:tiling"), or with "!" that it doesn't.
pub fn is_so(when: &str, app: &str, held: &std::collections::BTreeSet<String>) -> bool {
    let c = when.trim_start_matches('!');
    let on = if c.contains(':') || app.is_empty() { held.contains(c) } else { held.contains(&format!("{app}:{c}")) };
    on != when.starts_with('!')
}

/// The one that runs: the most specific of those that hold, and of equals the first.
pub fn best<'a>(all: impl Iterator<Item = &'a Hot>, holds: &dyn Fn(&Hot) -> bool) -> Option<&'a Hot> {
    let mut out: Option<&Hot> = None;
    for h in all.filter(|h| holds(h)) {
        let rank = |h: &Hot| (h.when.len() + usize::from(!h.area.is_empty()) + usize::from(!h.app.is_empty()) * 2, h.keys.held.len());
        if out.is_none_or(|o| rank(h) > rank(o)) {
            out = Some(h);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_the_hotkey_that_it_is_written_as() {
        let hot = |s: &str| Hot { keys: Keys::read(&plain(s)).unwrap(), when: vec![], app: String::new(), area: String::new(), anywhere: true, command: String::new(), args: Args::default(), twice: false };
        let none = Leads::default();
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        assert!(hot("Ctrl+N").is(Key::N, None, ctrl, none));
        assert!(!hot("Ctrl+N").is(Key::N, None, ctrl | Modifiers::SHIFT, none));
        assert!(!hot("Ctrl+N").is(Key::N, None, Modifiers::NONE, none));
        assert!(hot("Ctrl+Plus").is(Key::Plus, None, ctrl | Modifiers::SHIFT, none));
        assert!(hot("Ctrl+Comma").is(Key::Comma, None, ctrl, none));
        assert!(hot("vkc0+W").is(Key::W, None, Modifiers::NONE, Leads { vkc0: true, ..none }));
        assert!(!hot("W").is(Key::W, None, Modifiers::NONE, Leads { vkc0: true, ..none }));
        assert!(hot("Rm+N").is(Key::N, None, Modifiers::NONE, Leads { right: true, ..none }));
        assert!(hot("Esc+F1").is(Key::F1, None, Modifiers::NONE, Leads { esc: true, ..none }));
        assert!(hot("[KeyQ]").is(Key::A, Some(Key::Q), Modifiers::NONE, none));
        assert!(hot("F11").is(Key::F11, None, Modifiers::NONE, none));
        assert!(hot("LCtrl+RShift+N").is(Key::N, None, ctrl | Modifiers::SHIFT, none));
        // What else is held isn't heard by a window. Space alone isn't that hotkey.
        assert!(!hot("CapsLock+Space").is(Key::Space, None, Modifiers::NONE, none));
        assert!(!hot("A+Space").is(Key::Space, None, Modifiers::NONE, none));
        assert_eq!(shown(&hot("vkc0+W").keys), "`+W");
        let p = |key, with, leads| Pressed { key, physical: None, with, leads };
        assert_eq!(p(Key::G, ctrl | Modifiers::SHIFT, none).shown().unwrap(), "Ctrl+Shift+G");
        assert_eq!(p(Key::F2, Modifiers::NONE, Leads { vkc0: true, ..none }).shown().unwrap(), "`+F2");
    }
}
