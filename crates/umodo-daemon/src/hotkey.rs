//! Hotkeys: what a key combination is, and what the keyboard hook decides for
//! each key event. Free of operating-system code, so it is tested alone.
//!
//! Two kinds, as in AutoHotkey v2:
//! - a chord: modifiers held and a key pressed, as "Ctrl+Alt+Space";
//! - a combination: a prefix key held while another is pressed, as
//!   "CapsLock & Space". The prefix keeps its own job: pressed and let go
//!   alone, it is sent again when it is let go.
//!
//! Keys are Windows virtual-key codes. Other systems map their codes to them.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Key(pub u16);

impl Key {
    pub const BACKSPACE: Key = Key(0x08);
    pub const TAB: Key = Key(0x09);
    pub const ENTER: Key = Key(0x0D);
    pub const SHIFT: Key = Key(0x10);
    pub const CTRL: Key = Key(0x11);
    pub const ALT: Key = Key(0x12);
    pub const CAPSLOCK: Key = Key(0x14);
    pub const ESC: Key = Key(0x1B);
    pub const SPACE: Key = Key(0x20);
    pub const LEFT: Key = Key(0x25);
    pub const UP: Key = Key(0x26);
    pub const RIGHT: Key = Key(0x27);
    pub const DOWN: Key = Key(0x28);
    /// A key that no keyboard has. Sent between a modifier and its release
    /// so that Alt or Win let go alone does not open a menu bar or Start.
    pub const MASK: Key = Key(0xE8);

    /// The key of a letter or digit, as menus show them.
    pub fn of_char(c: char) -> Option<Key> {
        let c = c.to_ascii_uppercase();
        (c.is_ascii_uppercase() || c.is_ascii_digit()).then_some(Key(c as u16))
    }

    /// The letter or digit this key types, if it is one.
    pub fn char(self) -> Option<char> {
        let c = char::from_u32(self.0 as u32)?;
        (c.is_ascii_uppercase() || c.is_ascii_digit()).then_some(c)
    }

    pub fn is_modifier(self) -> bool {
        matches!(self.0, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C)
    }

    /// A key by name: letters, digits, F1 to F24, the named keys of the
    /// table below, or a code in hex as "vk97".
    pub fn parse(name: &str) -> Result<Key, String> {
        let n = name.trim();
        if n.len() == 1 {
            if let Some(k) = n.chars().next().and_then(Key::of_char) {
                return Ok(k);
            }
        }
        let lower = n.to_ascii_lowercase();
        if let Some(hex) = lower.strip_prefix("vk") {
            return u16::from_str_radix(hex, 16).map(Key).map_err(|_| format!("\"{n}\" is not a key code"));
        }
        if let Some(num) = lower.strip_prefix('f').and_then(|d| d.parse::<u16>().ok()) {
            if (1..=24).contains(&num) {
                return Ok(Key(0x6F + num));
            }
        }
        let code = match lower.as_str() {
            "space" => 0x20,
            "enter" | "return" => 0x0D,
            "esc" | "escape" => 0x1B,
            "tab" => 0x09,
            "backspace" => 0x08,
            "capslock" => 0x14,
            "up" => 0x26,
            "down" => 0x28,
            "left" => 0x25,
            "right" => 0x27,
            "home" => 0x24,
            "end" => 0x23,
            "pgup" | "pageup" => 0x21,
            "pgdn" | "pagedown" => 0x22,
            "insert" | "ins" => 0x2D,
            "delete" | "del" => 0x2E,
            "appskey" | "menu" => 0x5D,
            "scrolllock" => 0x91,
            "pause" => 0x13,
            "printscreen" => 0x2C,
            _ => return Err(format!("\"{n}\" is not a key name")),
        };
        Ok(Key(code))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Trigger {
    /// Exactly these modifiers held and the key pressed.
    Chord { mods: Mods, key: Key },
    /// The prefix held and the key pressed.
    Combo { prefix: Key, key: Key },
}

impl Trigger {
    /// "Ctrl+Alt+Space", "Win+F2", "F24", "CapsLock & Space".
    pub fn parse(text: &str) -> Result<Trigger, String> {
        if let Some((prefix, key)) = text.split_once('&') {
            let (prefix, key) = (Key::parse(prefix)?, Key::parse(key)?);
            if prefix.is_modifier() {
                return Err(format!("\"{text}\": write a modifier as Ctrl+, Alt+, Shift+ or Win+"));
            }
            return Ok(Trigger::Combo { prefix, key });
        }
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (key, mods_part) = parts.split_last().ok_or_else(|| "an empty hotkey".to_string())?;
        let mut mods = Mods::default();
        for m in mods_part {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => mods.ctrl = true,
                "alt" => mods.alt = true,
                "shift" => mods.shift = true,
                "win" => mods.win = true,
                other => return Err(format!("\"{other}\" is not a modifier")),
            }
        }
        Ok(Trigger::Chord { mods, key: Key::parse(key)? })
    }
}

/// One key going down or up, as the hook sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyEvent {
    pub key: Key,
    pub down: bool,
    /// Sent by a program rather than typed.
    pub injected: bool,
}

/// What the hook does with a key event.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Verdict {
    /// The event goes no further: the focused app never sees it.
    pub swallow: bool,
    /// The trigger that fired, by its place in the list.
    pub fired: Option<usize>,
    /// Keys to send now, going down (true) or up.
    pub send: Vec<(Key, bool)>,
}

impl Verdict {
    fn swallow() -> Verdict {
        Verdict { swallow: true, ..Verdict::default() }
    }
}

/// The decisions of the keyboard hook. Feed it every key event in order.
#[derive(Debug, Default)]
pub struct Matcher {
    triggers: Vec<Trigger>,
    /// Keys held down, as typed.
    held: HashSet<u16>,
    /// A prefix key held down, and whether another key was pressed meanwhile.
    prefix: Option<(Key, bool)>,
    /// Keys whose going down was swallowed: their going up is swallowed too.
    swallow_up: HashSet<u16>,
    /// Whether keys sent by programs count. Off in use, so that what Umodo
    /// sends never fires a hotkey; on in tests, which send their keys.
    pub accept_injected: bool,
}

impl Matcher {
    pub fn new(triggers: Vec<Trigger>) -> Matcher {
        Matcher { triggers, ..Matcher::default() }
    }

    pub fn triggers(&self) -> &[Trigger] {
        &self.triggers
    }

    fn mods(&self) -> Mods {
        let any = |codes: &[u16]| codes.iter().any(|c| self.held.contains(c));
        Mods { ctrl: any(&[0x11, 0xA2, 0xA3]), alt: any(&[0x12, 0xA4, 0xA5]), shift: any(&[0x10, 0xA0, 0xA1]), win: any(&[0x5B, 0x5C]) }
    }

    fn is_prefix(&self, key: Key) -> bool {
        self.triggers.iter().any(|t| matches!(t, Trigger::Combo { prefix, .. } if *prefix == key))
    }

    /// Forgets the keys held, for when the hook may have missed events
    /// (the computer was locked, or the hook was removed for a while).
    pub fn reset(&mut self) {
        self.held.clear();
        self.prefix = None;
        self.swallow_up.clear();
    }

    pub fn feed(&mut self, e: KeyEvent) -> Verdict {
        if e.injected && !self.accept_injected {
            return Verdict::default();
        }
        let code = e.key.0;
        if !e.down {
            self.held.remove(&code);
            if let Some((prefix, used)) = self.prefix.filter(|(p, _)| *p == e.key) {
                // The prefix let go: alone, it does its own job after all.
                self.prefix = None;
                let send = if used { Vec::new() } else { vec![(prefix, true), (prefix, false)] };
                return Verdict { swallow: true, fired: None, send };
            }
            if self.swallow_up.remove(&code) {
                return Verdict::swallow();
            }
            return Verdict::default();
        }
        let repeat = !self.held.insert(code);
        if let Some((prefix, used)) = self.prefix.as_mut() {
            let prefix = *prefix;
            if prefix == e.key {
                // Held down, the prefix repeats; the repeats go nowhere.
                return Verdict::swallow();
            }
            if !e.key.is_modifier() {
                *used = true;
            }
            let found = self.triggers.iter().position(|t| matches!(t, Trigger::Combo { prefix: p, key } if *p == prefix && *key == e.key));
            if let Some(i) = found {
                self.swallow_up.insert(code);
                return Verdict { swallow: true, fired: (!repeat).then_some(i), send: Vec::new() };
            }
            return Verdict::default();
        }
        if !repeat && self.is_prefix(e.key) {
            // Held back until it is clear whether a combination follows.
            self.prefix = Some((e.key, false));
            return Verdict::swallow();
        }
        let mods = self.mods();
        let found = self.triggers.iter().position(|t| matches!(t, Trigger::Chord { mods: m, key } if *m == mods && *key == e.key));
        if let Some(i) = found {
            self.swallow_up.insert(code);
            let send = if (mods.alt || mods.win) && !repeat { vec![(Key::MASK, true), (Key::MASK, false)] } else { Vec::new() };
            return Verdict { swallow: true, fired: (!repeat).then_some(i), send };
        }
        Verdict::default()
    }
}

/// What the loop hears about a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// A hotkey fired, by its place in the list.
    Hotkey(usize),
    /// A key meant for the open menu. `repeat`: the key is held down.
    MenuKey { key: Key, shift: bool, repeat: bool },
    /// A key that the open menu does not use closes it.
    MenuClose,
}

/// What becomes of a key event.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Handled {
    /// The event goes no further: the focused app never sees it.
    pub swallow: bool,
    pub heard: Vec<Heard>,
    /// Keys to send now, going down (true) or up.
    pub send: Vec<(Key, bool)>,
}

/// The matcher together with the open menu. Feed it every key event in order.
#[derive(Debug, Default)]
pub struct Keyboard {
    pub matcher: Matcher,
    /// The keys that the open menu takes.
    menu: Option<HashSet<u16>>,
    /// Keys held down, as typed.
    down: HashSet<u16>,
    /// Keys whose going down the menu took: their repeats and going up go to it too.
    taken: HashSet<u16>,
}

impl Keyboard {
    pub fn new(triggers: Vec<Trigger>) -> Keyboard {
        Keyboard { matcher: Matcher::new(triggers), ..Keyboard::default() }
    }

    pub fn menu_opened(&mut self, keys: impl IntoIterator<Item = Key>) {
        self.menu = Some(keys.into_iter().map(|k| k.0).collect());
    }

    pub fn menu_closed(&mut self) {
        self.menu = None;
    }

    pub fn menu_is_open(&self) -> bool {
        self.menu.is_some()
    }

    pub fn key(&mut self, e: KeyEvent) -> Handled {
        if e.injected && !self.matcher.accept_injected {
            return Handled::default();
        }
        let code = e.key.0;
        if !e.down {
            self.down.remove(&code);
            if self.taken.remove(&code) {
                return Handled { swallow: true, ..Handled::default() };
            }
            return self.matched(e, Vec::new());
        }
        let repeat = !self.down.insert(code);
        let shift = [0x10, 0xA0, 0xA1].iter().any(|c| self.down.contains(c));
        if self.taken.contains(&code) {
            let heard = if self.menu.is_some() { vec![Heard::MenuKey { key: e.key, shift, repeat: true }] } else { Vec::new() };
            return Handled { swallow: true, heard, send: Vec::new() };
        }
        let mut heard = Vec::new();
        if let Some(menu) = &self.menu {
            if !repeat && !e.key.is_modifier() {
                if menu.contains(&code) {
                    self.taken.insert(code);
                    return Handled { swallow: true, heard: vec![Heard::MenuKey { key: e.key, shift, repeat: false }], send: Vec::new() };
                }
                // A key the menu does not use closes it and does its own job.
                self.menu = None;
                heard.push(Heard::MenuClose);
            }
        }
        self.matched(e, heard)
    }

    fn matched(&mut self, e: KeyEvent, mut heard: Vec<Heard>) -> Handled {
        let v = self.matcher.feed(e);
        heard.extend(v.fired.map(Heard::Hotkey));
        Handled { swallow: v.swallow, heard, send: v.send }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LCTRL: Key = Key(0xA2);
    const LALT: Key = Key(0xA4);

    fn down(key: Key) -> KeyEvent {
        KeyEvent { key, down: true, injected: false }
    }

    fn up(key: Key) -> KeyEvent {
        KeyEvent { key, down: false, injected: false }
    }

    fn matcher(triggers: &[&str]) -> Matcher {
        Matcher::new(triggers.iter().map(|t| Trigger::parse(t).unwrap()).collect())
    }

    #[test]
    fn hotkeys_are_read_from_text() {
        assert_eq!(Trigger::parse("Ctrl+Alt+Space").unwrap(), Trigger::Chord { mods: Mods { ctrl: true, alt: true, ..Mods::default() }, key: Key::SPACE });
        assert_eq!(Trigger::parse("CapsLock & Space").unwrap(), Trigger::Combo { prefix: Key::CAPSLOCK, key: Key::SPACE });
        assert_eq!(Trigger::parse("F24").unwrap(), Trigger::Chord { mods: Mods::default(), key: Key(0x87) });
        assert_eq!(Trigger::parse("vk97").unwrap(), Trigger::Chord { mods: Mods::default(), key: Key(0x97) });
        assert_eq!(Trigger::parse("Win+c").unwrap(), Trigger::Chord { mods: Mods { win: true, ..Mods::default() }, key: Key(b'C' as u16) });
        assert!(Trigger::parse("Hyper+C").is_err());
        assert!(Trigger::parse("Ctrl & C").is_err(), "a modifier is not a prefix");
    }

    #[test]
    fn a_chord_fires_with_exactly_its_modifiers_and_hides_its_key() {
        let mut m = matcher(&["Ctrl+Alt+Space"]);
        assert_eq!(m.feed(down(LCTRL)), Verdict::default(), "modifiers pass");
        m.feed(down(LALT));
        let v = m.feed(down(Key::SPACE));
        assert_eq!((v.swallow, v.fired), (true, Some(0)));
        assert_eq!(v.send, [(Key::MASK, true), (Key::MASK, false)], "Alt let go alone must not open the menu bar");
        // Held down, the key repeats without firing again.
        assert_eq!(m.feed(down(Key::SPACE)).fired, None);
        assert!(m.feed(up(Key::SPACE)).swallow, "its going up is hidden as well");
        m.feed(up(LALT));
        // With Ctrl alone the chord does not fire, and Space reaches the app.
        assert_eq!(m.feed(down(Key::SPACE)), Verdict::default());
        assert_eq!(m.feed(up(Key::SPACE)), Verdict::default());
        // With one modifier too many, neither.
        m.feed(down(Key(0xA0)));
        m.feed(down(LALT));
        assert_eq!(m.feed(down(Key::SPACE)).fired, None);
    }

    #[test]
    fn a_prefix_fires_its_combination_and_keeps_its_own_job_alone() {
        let mut m = matcher(&["CapsLock & Space"]);
        // Alone: held back, then sent again when let go.
        assert!(m.feed(down(Key::CAPSLOCK)).swallow);
        assert!(m.feed(down(Key::CAPSLOCK)).swallow, "a repeat goes nowhere");
        assert_eq!(m.feed(up(Key::CAPSLOCK)), Verdict { swallow: true, fired: None, send: vec![(Key::CAPSLOCK, true), (Key::CAPSLOCK, false)] });
        // With Space: the combination fires, and CapsLock does nothing of its own.
        m.feed(down(Key::CAPSLOCK));
        let v = m.feed(down(Key::SPACE));
        assert_eq!((v.swallow, v.fired), (true, Some(0)));
        assert!(m.feed(up(Key::SPACE)).swallow);
        assert_eq!(m.feed(up(Key::CAPSLOCK)), Verdict::swallow());
        // With another key: that key passes, and CapsLock still does nothing.
        m.feed(down(Key::CAPSLOCK));
        assert_eq!(m.feed(down(Key(b'X' as u16))), Verdict::default());
        m.feed(up(Key(b'X' as u16)));
        assert_eq!(m.feed(up(Key::CAPSLOCK)), Verdict::swallow());
    }

    #[test]
    fn an_open_menu_takes_its_keys_and_another_key_closes_it() {
        let mut k = Keyboard::new(vec![Trigger::parse("CapsLock & Space").unwrap()]);
        let (a, x) = (Key(b'A' as u16), Key(b'X' as u16));
        assert_eq!(k.key(down(a)), Handled::default(), "without a menu the key passes");
        k.key(up(a));
        k.key(down(Key::CAPSLOCK));
        assert_eq!(k.key(down(Key::SPACE)).heard, [Heard::Hotkey(0)]);
        k.menu_opened([a, Key::SPACE]);
        // The hotkey's own keys, still held, do nothing to the menu.
        assert_eq!(k.key(down(Key::SPACE)), Handled { swallow: true, ..Handled::default() });
        k.key(up(Key::SPACE));
        k.key(up(Key::CAPSLOCK));
        assert_eq!(k.key(down(a)), Handled { swallow: true, heard: vec![Heard::MenuKey { key: a, shift: false, repeat: false }], send: vec![] });
        assert_eq!(k.key(down(a)).heard, [Heard::MenuKey { key: a, shift: false, repeat: true }]);
        assert!(k.key(up(a)).swallow, "its going up is the menu's as well");
        assert_eq!(k.key(down(x)), Handled { swallow: false, heard: vec![Heard::MenuClose], send: vec![] });
        assert!(!k.menu_is_open());
        assert_eq!(k.key(down(a)), Handled::default());
    }

    #[test]
    fn keys_sent_by_programs_are_left_alone() {
        let mut m = matcher(&["F24"]);
        let sent = KeyEvent { key: Key(0x87), down: true, injected: true };
        assert_eq!(m.feed(sent), Verdict::default());
        m.accept_injected = true;
        assert_eq!(m.feed(sent).fired, Some(0));
    }
}
