//! Key bindings, read from `config/keys.yaml`: a key and the name of an action.

use egui::{Key, KeyboardShortcut, Modifiers};
use serde::Deserialize;

#[derive(Deserialize)]
struct KeyFile {
    keys: Vec<KeyLine>,
}

#[derive(Deserialize)]
struct KeyLine {
    keys: String,
    action: String,
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub shortcut: KeyboardShortcut,
    pub action: String,
    pub text: String,
}

pub fn parse(text: &str) -> Result<Vec<Binding>, String> {
    let file: KeyFile = serde_norway::from_str(text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for line in file.keys {
        let shortcut = parse_shortcut(&line.keys).ok_or_else(|| format!("\"{}\" is not a key such as Ctrl+Shift+N", line.keys))?;
        out.push(Binding { shortcut, action: line.action, text: line.keys });
    }
    // egui treats Ctrl+N as matched by Ctrl+Shift+N too, so the bindings
    // with more modifiers have to be tried first.
    out.sort_by_key(|b| std::cmp::Reverse(modifier_count(b.shortcut.modifiers)));
    Ok(out)
}

pub fn builtin() -> Vec<Binding> {
    parse(include_str!("../../../config/keys.yaml")).expect("the built-in keys are valid")
}

fn modifier_count(m: Modifiers) -> u8 {
    m.ctrl as u8 + m.shift as u8 + m.alt as u8
}

fn parse_shortcut(s: &str) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    let mut key = None;
    for part in s.split('+') {
        let part = part.trim();
        match part.to_ascii_lowercase().as_str() {
            "ctrl" => modifiers = modifiers | Modifiers::COMMAND,
            "shift" => modifiers = modifiers | Modifiers::SHIFT,
            "alt" => modifiers = modifiers | Modifiers::ALT,
            _ => key = Some(Key::from_name(part)?),
        }
    }
    Some(KeyboardShortcut::new(modifiers, key?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_keys_parse_and_are_ordered() {
        let keys = builtin();
        assert!(keys.len() > 20);
        let pos = |text: &str| keys.iter().position(|b| b.text == text).unwrap();
        assert!(pos("Ctrl+Shift+N") < pos("Ctrl+N"));
        assert!(pos("Ctrl+Alt+Shift+Z") < pos("Ctrl+Alt+Z"));
    }
}
