//! How keys are written: `Ctrl+Shift+G`, `CapsLock+D`, `LAlt+LMouse`, `[KeyG]`.
//!
//! The keys that are held come first, the one that is pressed last. Any key can be held, not only Ctrl and the like. A
//! letter or a sign is the key that types it. A name in brackets is a place on the keyboard, whatever is printed there:
//! `[Backquote]` is the key left of 1. The names of places are those of the web's standard for keyboards (UI Events).

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// One of [`NAMES`], in its usual spelling.
    Named(&'static str),
    /// The key that types this letter or sign.
    Char(char),
    /// A place on the keyboard.
    Place(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Keys {
    pub held: Vec<Key>,
    pub key: Key,
}

/// The names of keys, with other names that are read too.
pub const NAMES: &[(&str, &str)] = &[
    ("Ctrl", "control"),
    ("Shift", ""),
    ("Alt", "option opt"),
    ("Win", "cmd command super meta"),
    ("LCtrl", "leftctrl lcontrol"),
    ("RCtrl", "rightctrl rcontrol"),
    ("LShift", "leftshift"),
    ("RShift", "rightshift"),
    ("LAlt", "leftalt"),
    ("RAlt", "rightalt altgr"),
    ("LWin", "leftwin lcmd"),
    ("RWin", "rightwin rcmd"),
    ("Fn", ""),
    ("Space", "spacebar"),
    ("Enter", "return"),
    ("Esc", "escape"),
    ("Tab", ""),
    ("Backspace", "bs"),
    ("Delete", "del"),
    ("Insert", "ins"),
    ("Home", ""),
    ("End", ""),
    ("PageUp", "pgup"),
    ("PageDown", "pgdn pgdown"),
    ("Up", "uparrow"),
    ("Down", "downarrow"),
    ("Left", "leftarrow"),
    ("Right", "rightarrow"),
    ("CapsLock", "caps"),
    ("NumLock", ""),
    ("ScrollLock", ""),
    ("PrintScreen", "prtsc printscrn"),
    ("Pause", "break"),
    ("Menu", "appskey contextmenu"),
    ("Plus", ""),
    ("Num0", "numpad0"),
    ("Num1", "numpad1"),
    ("Num2", "numpad2"),
    ("Num3", "numpad3"),
    ("Num4", "numpad4"),
    ("Num5", "numpad5"),
    ("Num6", "numpad6"),
    ("Num7", "numpad7"),
    ("Num8", "numpad8"),
    ("Num9", "numpad9"),
    ("NumAdd", "numpadadd"),
    ("NumSubtract", "numpadsub numpadsubtract"),
    ("NumMultiply", "numpadmult numpadmultiply"),
    ("NumDivide", "numpaddiv numpaddivide"),
    ("NumDot", "numpaddot numpaddecimal"),
    ("NumEnter", "numpadenter"),
    ("LMouse", "lbutton leftmouse mouse1"),
    ("RMouse", "rbutton rightmouse mouse2"),
    ("MMouse", "mbutton middlemouse mouse3"),
    ("Mouse4", "xbutton1 mouseback"),
    ("Mouse5", "xbutton2 mouseforward"),
    ("WheelUp", ""),
    ("WheelDown", ""),
    ("WheelLeft", ""),
    ("WheelRight", ""),
    ("VolumeUp", ""),
    ("VolumeDown", ""),
    ("Mute", "volumemute"),
    ("PlayPause", "mediaplaypause"),
    ("NextTrack", "medianext"),
    ("PreviousTrack", "mediaprev prevtrack"),
    ("StopTrack", "mediastop"),
    ("BrowserBack", ""),
    ("BrowserForward", ""),
    ("BrightnessUp", ""),
    ("BrightnessDown", ""),
    ("F1", ""),
    ("F2", ""),
    ("F3", ""),
    ("F4", ""),
    ("F5", ""),
    ("F6", ""),
    ("F7", ""),
    ("F8", ""),
    ("F9", ""),
    ("F10", ""),
    ("F11", ""),
    ("F12", ""),
    ("F13", ""),
    ("F14", ""),
    ("F15", ""),
    ("F16", ""),
    ("F17", ""),
    ("F18", ""),
    ("F19", ""),
    ("F20", ""),
    ("F21", ""),
    ("F22", ""),
    ("F23", ""),
    ("F24", ""),
];

/// Places on the keyboard that have names of their own; letters are `KeyA` to `KeyZ`, digits `Digit0` to `Digit9`.
const PLACES: &[&str] = &[
    "Backquote",
    "Minus",
    "Equal",
    "BracketLeft",
    "BracketRight",
    "Backslash",
    "Semicolon",
    "Quote",
    "Comma",
    "Period",
    "Slash",
    "IntlBackslash",
    "IntlRo",
    "IntlYen",
    "KanaMode",
    "Convert",
    "NonConvert",
];

/// The usual order of the keys that are held; others stay where they were written.
const ORDER: &[&str] = &["Ctrl", "LCtrl", "RCtrl", "Shift", "LShift", "RShift", "Alt", "LAlt", "RAlt", "Win", "LWin", "RWin"];

impl Key {
    pub fn read(s: &str) -> Result<Key, String> {
        let s = s.trim();
        if let Some(p) = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')).filter(|p| !p.is_empty()) {
            let letter = |p: &str, word: &str, ok: fn(&u8) -> bool| {
                p.len() == word.len() + 1 && p[..word.len()].eq_ignore_ascii_case(word) && p.as_bytes().last().is_some_and(ok)
            };
            if !p.is_ascii() {
                return Err(format!("[{p}] isn't a place on the keyboard"));
            }
            if letter(p, "Key", u8::is_ascii_alphabetic) {
                return Ok(Key::Place(format!("Key{}", p[3..].to_ascii_uppercase())));
            }
            if letter(p, "Digit", u8::is_ascii_digit) {
                return Ok(Key::Place(format!("Digit{}", &p[5..])));
            }
            return match PLACES.iter().find(|x| x.eq_ignore_ascii_case(p)) {
                Some(x) => Ok(Key::Place(x.to_string())),
                None => Err(format!("[{p}] isn't a place on the keyboard, like [KeyG], [Digit1] or [Backquote]")),
            };
        }
        let mut c = s.chars();
        if let (Some(one), None) = (c.next(), c.next()) {
            return Ok(Key::Char(one.to_uppercase().next().filter(|_| one.to_uppercase().count() == 1).unwrap_or(one)));
        }
        let low = s.to_ascii_lowercase();
        if let Some((n, _)) = NAMES.iter().find(|(n, also)| n.eq_ignore_ascii_case(s) || also.split(' ').any(|a| a == low)) {
            return Ok(Key::Named(n));
        }
        let near = crate::query::words::closest(&low, NAMES.iter().map(|n| n.0)).map_or(String::new(), |n| format!("; did you mean {n}?"));
        Err(format!("there is no key called \"{s}\"{near}"))
    }

    fn rank(&self) -> usize {
        match self {
            Key::Named(n) => ORDER.iter().position(|o| o == n).unwrap_or(ORDER.len()),
            _ => ORDER.len(),
        }
    }
}

impl Keys {
    pub fn read(s: &str) -> Result<Keys, String> {
        let mut parts = vec![];
        let mut rest = s.trim();
        if rest.is_empty() {
            return Err("no key is named".into());
        }
        // A sign can itself be a plus: "Ctrl++" is Ctrl and +.
        while !rest.is_empty() {
            let mut end = if rest.starts_with('[') { rest.find(']').map_or(rest.len(), |i| i + 1) } else { rest.find('+').unwrap_or(rest.len()) };
            if end == 0 {
                end = 1;
            }
            let one = rest[..end].trim();
            if one.is_empty() {
                return Err(format!("a key is missing in \"{s}\""));
            }
            parts.push(Key::read(if one == "+" { "Plus" } else { one })?);
            rest = &rest[end..];
            if let Some(r) = rest.strip_prefix('+') {
                rest = r;
                if rest.trim().is_empty() {
                    return Err(format!("a key is missing at the end of \"{s}\""));
                }
            } else if !rest.trim().is_empty() {
                return Err(format!("there should be a + before \"{}\"", rest.trim()));
            }
        }
        let key = parts.pop().unwrap();
        parts.sort_by_key(Key::rank);
        parts.dedup();
        if parts.contains(&key) {
            return Err(format!("{key} is held and pressed at once in \"{s}\""));
        }
        Ok(Keys { held: parts, key })
    }

    /// Several after each other, with spaces between them: `Ctrl+A Ctrl+C`.
    pub fn read_many(s: &str) -> Result<Vec<Keys>, String> {
        s.split_whitespace().map(Keys::read).collect()
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::Named(n) => f.write_str(n),
            Key::Char(c) => write!(f, "{c}"),
            Key::Place(p) => write!(f, "[{p}]"),
        }
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for k in &self.held {
            write!(f, "{k}+")?;
        }
        write!(f, "{}", self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_and_written_one_way() {
        for (from, to) in [
            ("ctrl+shift+g", "Ctrl+Shift+G"),
            ("Shift + Control + g", "Ctrl+Shift+G"),
            ("CapsLock+D", "CapsLock+D"),
            ("LAlt+LButton", "LAlt+LMouse"),
            ("[keyg]", "[KeyG]"),
            ("Win+[backquote]", "Win+[Backquote]"),
            ("Ctrl++", "Ctrl+Plus"),
            ("cmd+plus", "Win+Plus"),
            ("F13", "F13"),
            ("ç", "Ç"),
            ("ß", "ß"),
            ("Ctrl+-", "Ctrl+-"),
            ("Space+WheelUp", "Space+WheelUp"),
            ("d+f", "D+F"),
            ("AltGr+E", "RAlt+E"),
            ("Ctrl+]", "Ctrl+]"),
        ] {
            let k = Keys::read(from).unwrap_or_else(|e| panic!("{from}: {e}"));
            assert_eq!(k.to_string(), to);
            assert_eq!(Keys::read(to).unwrap(), k);
        }
        assert_eq!(Keys::read_many("Ctrl+A Ctrl+C").unwrap().len(), 2);
        for (bad, say) in [
            ("Ctlr+G", "there is no key called \"Ctlr\"; did you mean Ctrl?"),
            ("Ctrl+", "a key is missing at the end of \"Ctrl+\""),
            ("", "no key is named"),
            ("G+G", "G is held and pressed at once in \"G+G\""),
            ("[Key]", "[Key] isn't a place on the keyboard, like [KeyG], [Digit1] or [Backquote]"),
            ("[é]", "[é] isn't a place on the keyboard"),
        ] {
            assert_eq!(Keys::read(bad).unwrap_err(), say, "{bad}");
        }
    }
}
