//! Keys on Linux: which key is which on the layout that is on, the helper that has the keyboard, and typing through it.

use super::hot::{Heard, Hooked};
use super::{CORE, here, poll};
use crate::core::Core;
use crate::menus::Ask;
use bindcore::Code;
use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use umodo_keys::{AXIS, From, To, WHEEL, WHEEL_ASIDE};
use xkbcommon::xkb;

/// The keys whose place says what they are, by the kernel's number.
const NAMED: &[(u16, u16)] = &[
    (1, 0x1B), (14, 0x08), (15, 0x09), (28, 0x0D), (29, 0xA2), (42, 0xA0), (54, 0xA1), (55, 0x6A), (56, 0xA4), (57, 0x20), (58, 0x14), (59, 0x70), (60, 0x71), (61, 0x72), (62, 0x73), (63, 0x74), (64, 0x75), (65, 0x76), (66, 0x77), (67, 0x78), (68, 0x79), (69, 0x90), (70, 0x91), (71, 0x67), (72, 0x68), (73, 0x69), (74, 0x6D), (75, 0x64), (76, 0x65), (77, 0x66), (78, 0x6B), (79, 0x61), (80, 0x62), (81, 0x63), (82, 0x60), (83, 0x6E), (86, 0xE2), (87, 0x7A), (88, 0x7B), (96, 0x0F02), (97, 0xA3), (98, 0x6F), (99, 0x2C), (100, 0xA5), (102, 0x24), (103, 0x26), (104, 0x21), (105, 0x25), (106, 0x27), (107, 0x23), (108, 0x28), (109, 0x22), (110, 0x2D), (111, 0x2E), (113, 0xAD), (114, 0xAE), (115, 0xAF), (119, 0x13), (125, 0x5B), (126, 0x5C), (127, 0x5D), (158, 0xA6), (159, 0xA7), (163, 0xB0), (164, 0xB3), (165, 0xB1), (166, 0xB2), (183, 0x7C), (184, 0x7D), (185, 0x7E), (186, 0x7F), (187, 0x80), (188, 0x81), (189, 0x82), (190, 0x83), (191, 0x84), (192, 0x85), (193, 0x86), (194, 0x87), (224, 0x0F04), (225, 0x0F03),
    (0x110, 1), (0x111, 2), (0x112, 4), (0x113, 5), (0x114, 6), (0x115, 6), (0x116, 5),
];

/// What the keys for signs are called, as on a usual keyboard. On others they are at the same places, unless the layout says
/// that they type a letter, a digit or one of these signs.
const PLACES: &[(u16, char)] = &[
    (2, '1'), (3, '2'), (4, '3'), (5, '4'), (6, '5'), (7, '6'), (8, '7'), (9, '8'), (10, '9'), (11, '0'), (12, '-'), (13, '='), (16, 'q'), (17, 'w'), (18, 'e'), (19, 'r'), (20, 't'), (21, 'y'), (22, 'u'), (23, 'i'), (24, 'o'), (25, 'p'), (26, '['), (27, ']'), (30, 'a'), (31, 's'), (32, 'd'), (33, 'f'), (34, 'g'), (35, 'h'), (36, 'j'), (37, 'k'), (38, 'l'), (39, ';'), (40, '\''), (41, '`'), (43, '\\'), (44, 'z'), (45, 'x'), (46, 'c'), (47, 'v'), (48, 'b'), (49, 'n'), (50, 'm'), (51, ','), (52, '.'), (53, '/'),
];

const SIGNS: &[(char, u16)] = &[(';', 0xBA), ('=', 0xBB), (',', 0xBC), ('-', 0xBD), ('.', 0xBE), ('/', 0xBF), ('`', 0xC0), ('[', 0xDB), ('\\', 0xDC), (']', 0xDD), ('\'', 0xDE)];

const SHIFT: u16 = 42;
const ALTGR: u16 = 100;
/// What to hold for the four signs that a key can have.
const HOLD: [&[u16]; 4] = [&[], &[SHIFT], &[ALTGR], &[SHIFT, ALTGR]];
/// Shift, Ctrl, Alt and Win, both of each.
const HELD: [u16; 8] = [42, 54, 29, 97, 56, 100, 125, 126];

fn usual(c: char) -> Option<Code> {
    if c.is_ascii_alphanumeric() { Some(Code(c.to_ascii_uppercase() as u16)) } else { SIGNS.iter().find(|s| s.0 == c).map(|s| Code(s.1)) }
}

/// What the keyboard has on its keys, and which of them are down for the programs.
pub struct Keyboard {
    keymap: xkb::Keymap,
    to: HashMap<u16, Code>,
    from: HashMap<Code, u16>,
    /// What the keys that went on have done to Shift, Caps Lock and the like.
    state: xkb::State,
    caps_at_start: bool,
    down: BTreeSet<u16>,
    pub layout: u32,
}

// Nothing of it is ever cloned out of the lock that it is behind.
unsafe impl Send for Keyboard {}

impl Keyboard {
    pub fn new(keymap: &str) -> Result<Keyboard, String> {
        let k = xkb::Keymap::new_from_string(&xkb::Context::new(xkb::CONTEXT_NO_FLAGS), keymap.to_string(), xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS).ok_or("the keymap can't be read")?;
        Ok(Keyboard::of(k))
    }

    fn of(keymap: xkb::Keymap) -> Keyboard {
        let mut to: HashMap<u16, Code> = NAMED.iter().map(|&(k, c)| (k, Code(c))).collect();
        // On a French keyboard the key of the A is another one than on an English one.
        let mut types: Vec<(u16, char)> = vec![];
        keymap.key_for_each(|km, kc| {
            let Some(code) = (kc.raw() as u16).checked_sub(8).filter(|c| *c < 0x100) else { return };
            if let Some(c) = km.key_get_syms_by_level(kc, 0, 0).first().and_then(|s| char::from_u32(xkb::keysym_to_utf32(*s))) {
                types.push((code, c));
            }
        });
        types.sort();
        let mut taken: BTreeSet<Code> = to.values().copied().collect();
        for (k, c) in types.into_iter().filter(|t| PLACES.iter().any(|p| p.0 == t.0)).filter_map(|(k, c)| Some((k, usual(c)?))) {
            if taken.insert(c) {
                to.entry(k).or_insert(c);
            }
        }
        for (k, c) in PLACES {
            if !to.contains_key(k) && let Some(c) = usual(*c).filter(|c| taken.insert(*c)) {
                to.insert(*k, c);
            }
        }
        let mut from = HashMap::new();
        for (&k, &c) in &to {
            let e = from.entry(c).or_insert(k);
            *e = (*e).min(k);
        }
        Keyboard { state: xkb::State::new(&keymap), keymap, to, from, caps_at_start: caps_light(), down: BTreeSet::new(), layout: 0 }
    }

    /// Another layout was set.
    pub fn change(&mut self, keymap: &str) {
        if let Ok(k) = Keyboard::new(keymap) {
            *self = Keyboard { layout: self.layout, down: self.down.clone(), ..k };
        }
    }

    /// Keys that no hotkey can name still count as "another key was pressed".
    pub fn code(&self, k: u16) -> Code {
        self.to.get(&k).copied().unwrap_or(Code(0x2000 + k))
    }

    pub fn key(&self, c: Code) -> Option<u16> {
        match c.0 {
            0x0F10 | 0x0F11 => Some(WHEEL),
            0x0F12 | 0x0F13 => Some(WHEEL_ASIDE),
            0x10 => Some(SHIFT),
            0x11 => Some(29),
            0x12 => Some(56),
            0x0F00 => Some(125),
            p if (0x1000..0x1080).contains(&p) => Some(p - 0x1000),
            k if k >= 0x2000 => Some(k - 0x2000),
            _ => self.from.get(&c).copied(),
        }
    }

    /// The key that types a character without anything held.
    pub fn code_of(&self, c: char) -> Option<Code> {
        let low = c.to_lowercase().next().unwrap_or(c);
        let mut found = None;
        self.keymap.key_for_each(|km, kc| {
            let has = km.key_get_syms_by_level(kc, 0, 0).first().and_then(|s| char::from_u32(xkb::keysym_to_utf32(*s))) == Some(low);
            if has && found.is_none() {
                found = (kc.raw() as u16).checked_sub(8);
            }
        });
        found.and_then(|k| self.to.get(&k).copied())
    }

    /// The programs hear of a key.
    pub fn went(&mut self, k: u16, value: i32) {
        if k >= 0x100 || value == 2 {
            return;
        }
        let changed = if value == 0 { self.down.remove(&k) } else { self.down.insert(k) };
        if changed {
            self.state.update_key(xkb::Keycode::new(k as u32 + 8), if value == 0 { xkb::KeyDirection::Up } else { xkb::KeyDirection::Down });
        }
    }

    fn caps(&self) -> bool {
        self.caps_at_start != self.state.mod_name_is_active("Lock", xkb::STATE_MODS_LOCKED)
    }

    /// The letter that a key types now, for hotstrings.
    fn types(&self, k: u16) -> Option<char> {
        let on = |l: &[u16]| l.iter().any(|k| self.down.contains(k));
        if on(&[29, 97, 56, 125, 126]) || k >= 0x100 {
            return None;
        }
        if k == 28 {
            return Some('\n');
        }
        let bit = |name: &str| 1u32.checked_shl(self.keymap.mod_get_index(name)).unwrap_or(0);
        let mut s = xkb::State::new(&self.keymap);
        s.update_mask(if on(&[42, 54]) { bit("Shift") } else { 0 } | if on(&[ALTGR]) { bit("Mod5") } else { 0 }, 0, if self.caps() { bit("Lock") } else { 0 }, 0, 0, self.layout);
        char::from_u32(s.key_get_utf32(xkb::Keycode::new(k as u32 + 8))).filter(|c| *c == '\t' || !c.is_control())
    }

    /// Which key types each character, and what is held with it, on the layout that is on.
    fn characters(&self, caps: bool) -> HashMap<char, (u16, usize)> {
        // The number pad's keys type something else when Num Lock changes.
        const PAD: [std::ops::RangeInclusive<u16>; 5] = [55..=55, 71..=83, 96..=96, 98..=98, 117..=121];
        let bit = |name: &str| 1u32.checked_shl(self.keymap.mod_get_index(name)).unwrap_or(0);
        let (shift, altgr, lock) = (bit("Shift"), bit("Mod5"), bit("Lock"));
        let mut table = HashMap::new();
        for (hold, mods) in [0, shift, altgr, shift | altgr].into_iter().enumerate() {
            let mut state = xkb::State::new(&self.keymap);
            state.update_mask(mods, 0, if caps { lock } else { 0 }, 0, 0, self.layout);
            for k in (1..=247).filter(|c| !PAD.iter().any(|p| p.contains(c))) {
                if let Some(c) = char::from_u32(state.key_get_utf32(xkb::Keycode::new(k as u32 + 8))).filter(|c| !c.is_control()) {
                    table.entry(c).or_insert((k, hold));
                }
            }
        }
        table
    }

    /// The keys that type a text, with `line` for each new line, or the characters that this layout has no keys for. Keys such as Ctrl
    /// that are held are let go meanwhile.
    fn strokes(&self, text: &str, line: &[(Code, bool)]) -> Result<Vec<(u16, i32)>, String> {
        let table = self.characters(self.caps());
        let held: Vec<u16> = HELD.into_iter().filter(|k| self.down.contains(k)).collect();
        let mut out: Vec<(u16, i32)> = held.iter().map(|k| (*k, 0)).collect();
        let mut missing = String::new();
        let line = raw(self, line);
        for c in text.chars().filter(|c| *c != '\r') {
            if c == '\n' {
                out.extend(&line);
                continue;
            }
            let found = if c == '\t' { Some((15, 0)) } else { table.get(&c).copied() };
            let Some((k, hold)) = found else {
                missing.push(c);
                continue;
            };
            out.extend(HOLD[hold].iter().map(|k| (*k, 1)));
            out.extend([(k, 1), (k, 0)]);
            out.extend(HOLD[hold].iter().rev().map(|k| (*k, 0)));
        }
        out.extend(held.iter().map(|k| (*k, 1)));
        if missing.is_empty() { Ok(out) } else { Err(missing) }
    }
}

/// Whether Caps Lock is on, by its light. Only for the start: plugging in another keyboard can put the light out although Caps
/// Lock stays on.
fn caps_light() -> bool {
    let lights = std::fs::read_dir("/sys/class/leds").into_iter().flatten().flatten();
    lights.filter(|l| l.file_name().to_string_lossy().ends_with("capslock")).any(|l| std::fs::read_to_string(l.path().join("brightness")).is_ok_and(|b| b.trim() != "0"))
}

// ----- the helper -----------------------------------------------------------------------------------------------------

/// The way to the helper.
static HELPER: Mutex<Option<UnixStream>> = Mutex::new(None);

fn say(m: &To) -> bool {
    let mut line = serde_json::to_vec(m).expect("a line");
    line.push(b'\n');
    let mut h = HELPER.lock().unwrap();
    let ok = h.as_mut().is_some_and(|s| s.write_all(&line).is_ok());
    if !ok {
        *h = None;
    }
    ok
}

/// A turn of the wheel has no up.
fn raw(k: &Keyboard, keys: &[(Code, bool)]) -> Vec<(u16, i32)> {
    keys.iter().filter(|(c, down)| *down || !c.is_wheel()).filter_map(|(c, down)| {
        let n = k.key(*c)?;
        Some((n, match c.0 { 0x0F11 | 0x0F12 => -1, _ => *down as i32 }))
    }).collect()
}

pub fn send(keys: &[(Code, bool)]) {
    let Some(h) = here() else { return };
    let l = {
        let mut k = h.keyboard.lock().unwrap();
        let l = raw(&k, keys);
        l.iter().for_each(|(n, v)| k.went(*n, *v));
        l
    };
    say(&To::Send(l));
}

/// Types a text. What comes back couldn't be typed: then nothing was.
pub fn types(text: &str, line: &[(Code, bool)]) -> String {
    let Some(h) = here() else { return String::new() };
    // The layout may be another one by now.
    h.lately();
    // Long ones are there sooner by way of the clipboard.
    if text.chars().count() > 400 {
        return text.into();
    }
    let l = h.keyboard.lock().unwrap().strokes(text, line);
    match l {
        Ok(l) => {
            say(&To::Send(l));
            String::new()
        }
        Err(e) => e,
    }
}

/// Starts the helper as the administrator, and waits until it is there. `UMODO_KEYS_START` names another way than `pkexec`,
/// as "sudo -n" on machines for tests.
fn begin() -> Result<(std::process::Child, UnixStream), String> {
    let err = |e: std::io::Error| format!("the keyboard helper: {e}");
    let program = umodo_keys::program().ok_or("the program umodo-keys isn't there")?;
    let socket = super::runtime().join("keys.sock");
    let _ = std::fs::remove_file(&socket);
    let door = UnixListener::bind(&socket).map_err(err)?;
    door.set_nonblocking(true).map_err(err)?;
    let start = std::env::var("UMODO_KEYS_START").unwrap_or_else(|_| "pkexec".into());
    let mut words = start.split_whitespace();
    let mut c = Command::new(words.next().ok_or("UMODO_KEYS_START is empty")?);
    let mut helper = c.args(words).arg(&program).arg(&socket).spawn().map_err(err)?;
    // The question for the password may take a while.
    let until = Instant::now() + Duration::from_secs(120);
    let stream = loop {
        match door.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(err(e)),
        }
        if let Some(s) = helper.try_wait().map_err(err)? {
            return Err(if s.code() == Some(126) { "the password wasn't given".into() } else { format!("the keyboard helper didn't start ({s})") });
        }
        if Instant::now() > until {
            let _ = helper.kill();
            return Err("the keyboard helper never came".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let _ = std::fs::remove_file(&socket);
    // Only the administrator's helper may tell this program what was typed.
    let mut who = libc::ucred { pid: 0, uid: u32::MAX, gid: 0 };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut who as *mut libc::ucred).cast(), &mut size) };
    if who.uid != 0 {
        return Err(format!("somebody else (user {}) answered as the keyboard helper", who.uid));
    }
    stream.set_nonblocking(false).map_err(err)?;
    Ok((helper, stream))
}

/// Has the keyboard, until the helper ends.
pub fn catch(core: &Arc<Core>, out: Sender<Heard>) -> Result<(), String> {
    let h = here().ok_or("there is no desktop")?;
    let (mut helper, mut stream) = begin()?;
    {
        let mut first = String::new();
        // One byte after the other, so that nothing of what comes next is lost.
        let mut r = BufReader::with_capacity(1, stream.try_clone().map_err(|e| e.to_string())?);
        r.read_line(&mut first).map_err(|e| e.to_string())?;
        match serde_json::from_str(&first) {
            Ok(From::Ready { keyboards }) => {
                if keyboards == 0 {
                    eprintln!("the keyboard helper found no keyboard yet");
                }
            }
            _ => return Err(format!("the keyboard helper isn't ready: {first}")),
        }
    }
    *HELPER.lock().unwrap() = Some(stream.try_clone().map_err(|e| e.to_string())?);
    core.hooked.store(true, Ordering::Relaxed);
    let mut hooked = Hooked::new(core, out, || false);
    let mut mice = false;
    let mut room = vec![0u8; 16384];
    let mut had = vec![];
    loop {
        // At least now and then, because another window makes other buttons of the mouse hotkeys.
        let ready = poll(&[stream.as_raw_fd()], Some(hooked.next().map_or(Duration::from_millis(300), |n| Duration::from_secs_f64(n / 1000.0))))[0];
        hooked.again();
        hooked.tick();
        let want = hooked.wants_mouse();
        if want != mice {
            mice = want;
            say(&To::Mice(want));
        }
        if !ready {
            continue;
        }
        let n = stream.read(&mut room).unwrap_or(0);
        if n == 0 {
            break;
        }
        had.extend_from_slice(&room[..n]);
        while let Some(end) = had.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = had.drain(..=end).collect();
            match serde_json::from_slice(&line) {
                Ok(From::Key { n, code, value }) => {
                    let v = key(core, h, &mut hooked, code, value);
                    say(&To::Answer { n, pass: v.0, first: v.1 });
                }
                Ok(From::Seen { code, value }) => {
                    seen(core, code, value);
                    // A hotkey that waits for a click elsewhere hears of it.
                    let c = mouse(code, value);
                    // Menus hear of clicks in them from the desktop.
                    if !super::menus::INSIDE.load(Ordering::Relaxed) {
                        let v = hooked.verdict(c, None, value != 0, (0, 0), None, false);
                        hooked.give(&v);
                    }
                }
                _ => {}
            }
        }
    }
    *HELPER.lock().unwrap() = None;
    let _ = helper.wait();
    Err("the keyboard helper has ended".into())
}

fn mouse(code: u16, value: i32) -> Code {
    Code(match (code, value > 0) {
        (WHEEL, true) => 0x0F10,
        (WHEEL, false) => 0x0F11,
        (WHEEL_ASIDE, true) => 0x0F13,
        (WHEEL_ASIDE, false) => 0x0F12,
        _ => NAMED.iter().find(|n| n.0 == code).map_or(0x2000 + code, |n| n.1),
    })
}

/// Counts a click or a turn of the wheel, and closes menus when it was beside them.
fn seen(core: &Arc<Core>, code: u16, value: i32) {
    if value == 0 {
        return;
    }
    let r = &core.recorder_of_tracks;
    if code >= AXIS { &r.turns } else { &r.clicks }.fetch_add(1, Ordering::Relaxed);
    if code < AXIS && !super::menus::INSIDE.load(Ordering::Relaxed) && !core.menus.open.read().unwrap().is_empty() {
        core.menus.ask(Ask::Outside);
    }
}

/// Whether a key goes on to the programs, and what goes before it.
fn key(core: &Arc<Core>, h: &'static super::Here, hooked: &mut Hooked, code: u16, value: i32) -> (bool, Vec<(u16, i32)>) {
    let (c, place, types) = if code >= 0x100 {
        seen(core, code, value);
        (mouse(code, value), None, None)
    } else {
        let k = h.keyboard.lock().unwrap();
        if value == 1 {
            core.recorder_of_tracks.keys.fetch_add(1, Ordering::Relaxed);
        }
        // The keys of the main block have the numbers that their places have.
        ((k.code(code)), (code <= 88).then(|| Code::place(code)), (value != 0).then(|| k.types(code)).flatten())
    };
    if code >= 0x100 && super::menus::INSIDE.load(Ordering::Relaxed) {
        return (true, vec![]);
    }
    let mut v = hooked.verdict(c, place, value != 0, (0, 0), types, false);
    let sends = std::mem::take(&mut v.send);
    hooked.give(&v);
    let mut k = h.keyboard.lock().unwrap();
    let first = raw(&k, &sends);
    first.iter().for_each(|(n, v)| k.went(*n, *v));
    if v.pass {
        k.went(code, value);
    }
    (v.pass, first)
}

/// The desktop has another layout.
pub fn changed(keymap: &str) {
    if let Some(h) = here() {
        h.keyboard.lock().unwrap().change(keymap);
        if let Some(c) = CORE.get() {
            c.reload_keys();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keyboard(layout: &str) -> Keyboard {
        Keyboard::of(xkb::Keymap::new_from_names(&xkb::Context::new(xkb::CONTEXT_NO_FLAGS), "evdev", "pc105", layout, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS).expect("the layout is installed"))
    }

    #[test]
    fn letters_are_where_the_layout_has_them() {
        let (us, fr) = (keyboard("us"), keyboard("fr"));
        assert_eq!((us.code(30), us.code(58), us.key(Code(0x14))), (Code(b'A' as u16), Code(0x14), Some(58)));
        assert_eq!(fr.code(16), Code(b'A' as u16), "a French keyboard has the A where an English one has the Q");
        assert_eq!(fr.code(2), Code(b'1' as u16), "and a digit where it has the digit, although it types &");
        assert_eq!((fr.code_of('a'), fr.key(Code(b'A' as u16))), (Some(Code(b'A' as u16)), Some(16)));
        assert_eq!((us.key(Code(0x0D)), us.code(240)), (Some(28), Code(0x2000 + 240)), "not the number pad's Enter; a key without a name is still a key");
        assert_eq!(us.code_of(';'), Some(Code(0xBA)));
    }

    #[test]
    fn a_text_is_typed_as_the_layout_types_it() {
        let us = keyboard("us");
        let (enter, shift) = (Code(0x0D), Code(0x10));
        let line = [(enter, true), (enter, false)];
        assert_eq!(us.strokes("aB\n", &line).unwrap(), [(30, 1), (30, 0), (42, 1), (48, 1), (48, 0), (42, 0), (28, 1), (28, 0)]);
        // A chat doesn't send what is there so far.
        assert_eq!(us.strokes("\n", &[(shift, true), (enter, true), (enter, false), (shift, false)]).unwrap(), [(42, 1), (28, 1), (28, 0), (42, 0)]);
        assert_eq!(us.strokes("a✓é", &line).unwrap_err(), "✓é");
        let mut es = keyboard("us,es");
        es.layout = 1;
        assert!(es.strokes("ñ {", &line).is_ok());
        // Ctrl is let go meanwhile, and Caps Lock turns letters around.
        let mut held = keyboard("us");
        held.went(29, 1);
        held.caps_at_start = !held.caps_at_start;
        let caps = held.caps();
        let l = held.strokes("a", &line).unwrap();
        assert_eq!((l[0], *l.last().unwrap(), l.len()), ((29, 0), (29, 1), if caps { 6 } else { 4 }));
    }
}
