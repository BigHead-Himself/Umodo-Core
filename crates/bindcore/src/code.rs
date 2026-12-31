//! The keys as numbers. Those that have a virtual key in Windows have its number; other systems translate theirs.

use umodo_formats::keys::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Code(pub u16);

/// A place on the keyboard, whatever is printed there: [`PLACE`] and its scan code on a usual keyboard.
pub const PLACE: u16 = 0x1000;

macro_rules! names {
    ($($name:literal $n:literal),* $(,)?) => {
        const NAMED: &[(&str, u16)] = &[$(($name, $n)),*];
    };
}

names! {
    "LMouse" 0x01, "RMouse" 0x02, "MMouse" 0x04, "Mouse4" 0x05, "Mouse5" 0x06,
    "Backspace" 0x08, "Tab" 0x09, "Enter" 0x0D, "Shift" 0x10, "Ctrl" 0x11, "Alt" 0x12, "Pause" 0x13, "CapsLock" 0x14,
    "Esc" 0x1B, "Space" 0x20, "PageUp" 0x21, "PageDown" 0x22, "End" 0x23, "Home" 0x24, "Left" 0x25, "Up" 0x26,
    "Right" 0x27, "Down" 0x28, "PrintScreen" 0x2C, "Insert" 0x2D, "Delete" 0x2E, "LWin" 0x5B, "RWin" 0x5C, "Menu" 0x5D,
    "Num0" 0x60, "Num1" 0x61, "Num2" 0x62, "Num3" 0x63, "Num4" 0x64, "Num5" 0x65, "Num6" 0x66, "Num7" 0x67, "Num8" 0x68,
    "Num9" 0x69, "NumMultiply" 0x6A, "NumAdd" 0x6B, "NumSubtract" 0x6D, "NumDot" 0x6E, "NumDivide" 0x6F,
    "F1" 0x70, "F2" 0x71, "F3" 0x72, "F4" 0x73, "F5" 0x74, "F6" 0x75, "F7" 0x76, "F8" 0x77, "F9" 0x78, "F10" 0x79,
    "F11" 0x7A, "F12" 0x7B, "F13" 0x7C, "F14" 0x7D, "F15" 0x7E, "F16" 0x7F, "F17" 0x80, "F18" 0x81, "F19" 0x82, "F20" 0x83,
    "F21" 0x84, "F22" 0x85, "F23" 0x86, "F24" 0x87, "NumLock" 0x90, "ScrollLock" 0x91,
    "LShift" 0xA0, "RShift" 0xA1, "LCtrl" 0xA2, "RCtrl" 0xA3, "LAlt" 0xA4, "RAlt" 0xA5,
    "BrowserBack" 0xA6, "BrowserForward" 0xA7, "Mute" 0xAD, "VolumeDown" 0xAE, "VolumeUp" 0xAF, "NextTrack" 0xB0,
    "PreviousTrack" 0xB1, "StopTrack" 0xB2, "PlayPause" 0xB3,
    // These have no number in Windows.
    "Win" 0x0F00, "Fn" 0x0F01, "NumEnter" 0x0F02, "BrightnessUp" 0x0F03, "BrightnessDown" 0x0F04, "WheelUp" 0x0F10,
    "WheelDown" 0x0F11, "WheelLeft" 0x0F12, "WheelRight" 0x0F13,
}

/// Where the signs are on a usual keyboard, as virtual keys. A system with another layout says so with [`Layout`].
const SIGNS: &[(char, u16)] = &[(';', 0xBA), ('=', 0xBB), (',', 0xBC), ('-', 0xBD), ('.', 0xBE), ('/', 0xBF), ('`', 0xC0), ('[', 0xDB), ('\\', 0xDC), (']', 0xDD), ('\'', 0xDE)];

const PLACES: &[(&str, u16)] = &[
    ("Backquote", 0x29), ("Minus", 0x0C), ("Equal", 0x0D), ("BracketLeft", 0x1A), ("BracketRight", 0x1B), ("Backslash", 0x2B), ("Semicolon", 0x27), ("Quote", 0x28), ("Comma", 0x33), ("Period", 0x34), ("Slash", 0x35), ("IntlBackslash", 0x56), ("IntlRo", 0x73), ("IntlYen", 0x7D), ("KanaMode", 0x70), ("Convert", 0x79), ("NonConvert", 0x7B),
    ("KeyQ", 0x10), ("KeyW", 0x11), ("KeyE", 0x12), ("KeyR", 0x13), ("KeyT", 0x14), ("KeyY", 0x15), ("KeyU", 0x16), ("KeyI", 0x17), ("KeyO", 0x18), ("KeyP", 0x19), ("KeyA", 0x1E), ("KeyS", 0x1F), ("KeyD", 0x20), ("KeyF", 0x21), ("KeyG", 0x22), ("KeyH", 0x23), ("KeyJ", 0x24), ("KeyK", 0x25), ("KeyL", 0x26), ("KeyZ", 0x2C), ("KeyX", 0x2D), ("KeyC", 0x2E), ("KeyV", 0x2F), ("KeyB", 0x30), ("KeyN", 0x31), ("KeyM", 0x32),
    ("Digit1", 0x02), ("Digit2", 0x03), ("Digit3", 0x04), ("Digit4", 0x05), ("Digit5", 0x06), ("Digit6", 0x07), ("Digit7", 0x08), ("Digit8", 0x09), ("Digit9", 0x0A), ("Digit0", 0x0B),
];

/// Which key types a letter or a sign, where that differs from a usual keyboard.
pub type Layout<'a> = &'a dyn Fn(char) -> Option<Code>;

impl Code {
    pub const SHIFT: Code = Code(0x10);
    pub const CTRL: Code = Code(0x11);
    pub const ALT: Code = Code(0x12);
    pub const WIN: Code = Code(0x0F00);
    pub const BACKSPACE: Code = Code(0x08);
    pub const ESC: Code = Code(0x1B);
    pub const CAPS_LOCK: Code = Code(0x14);

    pub fn named(n: &str) -> Option<Code> {
        NAMED.iter().find(|x| x.0 == n).map(|x| Code(x.1))
    }

    /// A place by its scan code.
    pub fn place(scan: u16) -> Code {
        Code(PLACE + scan)
    }

    pub fn of(k: &Key, layout: Layout) -> Option<Code> {
        match k {
            Key::Named("Plus") => layout('+').or(Some(Code(0xBB))),
            Key::Named(n) => Code::named(n),
            Key::Char(c) => layout(*c).or_else(|| {
                let up = c.to_ascii_uppercase();
                if up.is_ascii_uppercase() || up.is_ascii_digit() { Some(Code(up as u16)) } else { SIGNS.iter().find(|s| s.0 == *c).map(|s| Code(s.1)) }
            }),
            Key::Place(p) => PLACES.iter().find(|x| x.0 == p).map(|x| Code::place(x.1)),
        }
    }

    /// Its name, as it is written in a hotkey.
    pub fn name(self) -> String {
        if let Some(n) = NAMED.iter().find(|x| x.1 == self.0) {
            return n.0.into();
        }
        if let Some(p) = PLACES.iter().find(|x| PLACE + x.1 == self.0) {
            return format!("[{}]", p.0);
        }
        if let Some(s) = SIGNS.iter().find(|s| s.1 == self.0) {
            return s.0.to_string();
        }
        char::from_u32(self.0 as u32).filter(|c| c.is_ascii_alphanumeric()).map_or_else(|| format!("vk{:02X}", self.0), |c| c.to_string())
    }

    /// Ctrl for the left and the right one, and so on.
    pub fn any_side(self) -> Code {
        match self.0 {
            0xA0 | 0xA1 => Code::SHIFT,
            0xA2 | 0xA3 => Code::CTRL,
            0xA4 | 0xA5 => Code::ALT,
            0x5B | 0x5C => Code::WIN,
            _ => self,
        }
    }

    pub fn is_modifier(self) -> bool {
        matches!(self.any_side(), Code::SHIFT | Code::CTRL | Code::ALT | Code::WIN)
    }

    /// It is held down for more of the same: Enter, Backspace, the arrows.
    pub fn repeats(self) -> bool {
        matches!(self.0, 0x08 | 0x0D | 0x21 | 0x22 | 0x25..=0x28 | 0x2E)
    }

    pub fn is_mouse(self) -> bool {
        matches!(self.0, 1 | 2 | 4 | 5 | 6) || self.is_wheel()
    }

    /// It goes down without ever going up.
    pub fn is_wheel(self) -> bool {
        (0x0F10..=0x0F13).contains(&self.0)
    }

    /// Whether it types something: a hotkey on it alone gets in the way of writing.
    pub fn types(self) -> bool {
        matches!(self.0, 0x20 | 0x30..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2) || self.0 >= PLACE
    }

    /// Whether a key that is pressed is the one that a hotkey names: "Ctrl" is either of both.
    pub fn is(self, named: Code, place: Option<Code>) -> bool {
        self == named || self.any_side() == named || place == Some(named)
    }
}
