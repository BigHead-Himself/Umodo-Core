//! The keyboard helper: the one part that needs the administrator. It takes
//! every keyboard from the kernel (evdev), passes the keys on through a
//! keyboard of its own (uinput), and tells the daemon what the hotkeys and
//! the open menu are concerned with. It also types text. The desktop only
//! ever sees the helper's keyboard, so this works the same on all of them.
//!
//! The helper ends with the daemon, and the keyboards are free again at once.
//! Should its loop hang, a watchdog ends it.

use crate::hotkey::{Heard, Key, KeyEvent, Keyboard, Trigger};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventSummary, EventType, InputEvent, KeyCode};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::DirEntryExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use xkbcommon::xkb;

const NAME: &str = "Umodo keyboard";

/// Keys pressed right after a hotkey wait this long at most for the daemon to
/// open its menu; otherwise a quick second key would go to the app below.
const PATIENCE: Duration = Duration::from_millis(250);

/// One line of JSON each.
#[derive(Serialize, Deserialize, Debug)]
pub enum ToHelper {
    /// The hotkeys, and the keymap that the desktop uses.
    Setup { triggers: Vec<Trigger>, keymap: String },
    MenuOpened { keys: Vec<u16> },
    MenuClosed,
    /// The daemon has done what a hotkey asked for.
    Answered,
    /// Type this text; `layout`: which of the keymap's layouts is on.
    Type { text: String, layout: u32 },
    Send { keys: Vec<(u16, bool)> },
}

#[derive(Serialize, Deserialize, Debug)]
pub enum FromHelper {
    Ready { keyboards: usize },
    /// `at`: when the key reached the kernel, in microseconds since 1970.
    Hotkey { index: usize, at: u64 },
    MenuKey { key: u16, shift: bool, repeat: bool },
    MenuClose,
    /// A mouse button went down somewhere.
    Click,
    /// Characters that this keyboard layout can't type.
    Missing { text: String },
}

enum Happened {
    Plugged,
    Key(InputEvent),
    Click,
    Daemon(ToHelper),
    Gone,
}

/// Windows' key codes, which the hotkeys are written in, for the keys whose
/// place says what they are. Letters and digits come from the keymap.
const NAMED: [(u16, u16); 53] = [
    (1, 0x1B), (14, 0x08), (15, 0x09), (28, 0x0D), (29, 0xA2), (42, 0xA0), (54, 0xA1), (56, 0xA4), (57, 0x20), (58, 0x14), (59, 0x70), (60, 0x71), (61, 0x72), (62, 0x73), (63, 0x74), (64, 0x75), (65, 0x76), (66, 0x77), (67, 0x78), (68, 0x79), (70, 0x91), (87, 0x7A), (88, 0x7B), (96, 0x0D), (97, 0xA3), (99, 0x2C), (100, 0xA5), (102, 0x24), (103, 0x26), (104, 0x21), (105, 0x25), (106, 0x27), (107, 0x23), (108, 0x28), (109, 0x22), (110, 0x2D), (111, 0x2E), (119, 0x13), (125, 0x5B), (126, 0x5C), (127, 0x5D), (183, 0x7C), (184, 0x7D), (185, 0x7E), (186, 0x7F), (187, 0x80), (188, 0x81), (189, 0x82), (190, 0x83), (191, 0x84), (192, 0x85), (193, 0x86), (194, 0x87),
];

/// What to hold for the four signs that a key can have.
const HOLD: [&[KeyCode]; 4] = [&[], &[KeyCode::KEY_LEFTSHIFT], &[KeyCode::KEY_RIGHTALT], &[KeyCode::KEY_LEFTSHIFT, KeyCode::KEY_RIGHTALT]];

/// Every key of the keyboard as a hotkey knows it, and back.
struct Codes {
    to: HashMap<u16, Key>,
    from: HashMap<u16, u16>,
}

impl Codes {
    fn new(keymap: &xkb::Keymap) -> Codes {
        let mut to: HashMap<u16, Key> = NAMED.iter().map(|&(code, vk)| (code, Key(vk))).collect();
        keymap.key_for_each(|km, kc| {
            let Some(code) = (kc.raw() as u16).checked_sub(8).filter(|c| !to.contains_key(c)) else { return };
            // On a French keyboard the key of the A is another one than on an English one.
            let c = km.key_get_syms_by_level(kc, 0, 0).first().and_then(|s| char::from_u32(xkb::keysym_to_utf32(*s)));
            if let Some(k) = c.and_then(Key::of_char) {
                to.insert(code, k);
            }
        });
        let mut from = HashMap::new();
        for (&code, k) in &to {
            // The main keyboard's key rather than the number pad's.
            let e = from.entry(k.0).or_insert(code);
            *e = (*e).min(code);
        }
        Codes { to, from }
    }

    /// Keys that no hotkey can name still count as "another key was pressed".
    fn key(&self, code: u16) -> Key {
        self.to.get(&code).copied().unwrap_or(Key(0x1000 + code))
    }

    fn code(&self, k: Key) -> Option<u16> {
        // Between Alt or the system key and its release, so that letting it go
        // opens no menu: Ctrl, as AutoHotkey does.
        if k == Key::MASK { Some(KeyCode::KEY_LEFTCTRL.code()) } else { self.from.get(&k.0).copied() }
    }
}

/// Which key types each character, and what is held with it (`HOLD`), in one
/// of the keymap's layouts, with Caps Lock on or off.
fn characters(km: &xkb::Keymap, layout: u32, caps: bool) -> HashMap<char, (u16, usize)> {
    // The number pad's keys type something else when Num Lock changes.
    const PAD: [std::ops::RangeInclusive<u16>; 5] = [55..=55, 71..=83, 96..=96, 98..=98, 117..=121];
    let bit = |name: &str| 1u32.checked_shl(km.mod_get_index(name)).unwrap_or(0);
    let (shift, altgr, lock) = (bit("Shift"), bit("Mod5"), bit("Lock"));
    let mut table = HashMap::new();
    for (hold, mods) in [0, shift, altgr, shift | altgr].into_iter().enumerate() {
        let mut state = xkb::State::new(km);
        state.update_mask(mods, 0, if caps { lock } else { 0 }, 0, 0, layout);
        // Programs only get key codes up to 255; layouts also name keys that no keyboard has.
        for code in (1..=247).filter(|c| !PAD.iter().any(|p| p.contains(c))) {
            if let Some(c) = char::from_u32(state.key_get_utf32(xkb::Keycode::new(code as u32 + 8))).filter(|c| !c.is_control()) {
                table.entry(c).or_insert((code, hold));
            }
        }
    }
    table
}

fn virtual_keyboard() -> Result<VirtualDevice, String> {
    let keys: AttributeSet<KeyCode> = (1..=248u16).map(KeyCode::new).collect();
    let made = VirtualDevice::builder().and_then(|b| b.name(NAME).with_keys(&keys)).and_then(|b| b.build()).map_err(|e| format!("no keyboard of its own (/dev/uinput): {e}"))?;
    // The desktop needs a moment to notice it; until then keys would be lost.
    std::thread::sleep(Duration::from_millis(400));
    Ok(made)
}

fn is_keyboard(d: &Device) -> bool {
    d.name() != Some(NAME) && d.supported_keys().is_some_and(|k| k.contains(KeyCode::KEY_A) && k.contains(KeyCode::KEY_SPACE) && k.contains(KeyCode::KEY_ENTER))
}

fn is_mouse(d: &Device) -> bool {
    d.supported_keys().is_some_and(|k| k.contains(KeyCode::BTN_LEFT))
}

/// Reads one device until it goes away. A keyboard is taken for ourselves
/// once no key is down: the desktop would never hear of its going up.
fn read(mut d: Device, keyboard: bool, tx: mpsc::Sender<Happened>, count: Arc<AtomicU64>) {
    if keyboard {
        let t = Instant::now();
        while d.get_key_state().is_ok_and(|k| k.iter().next().is_some()) && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Err(e) = d.grab() {
            eprintln!("{} can't be taken: {e}", d.name().unwrap_or("?"));
            return;
        }
    }
    count.fetch_add(keyboard as u64, Ordering::SeqCst);
    while let Ok(events) = d.fetch_events() {
        for e in events {
            let m = match e.destructure() {
                EventSummary::Key(_, code, value) if code.code() >= 0x110 && code.code() <= 0x117 => (value == 1).then_some(Happened::Click),
                EventSummary::Key(..) if keyboard => Some(Happened::Key(e)),
                _ => None,
            };
            if m.is_some_and(|m| tx.send(m).is_err()) {
                return;
            }
        }
    }
    count.fetch_sub(keyboard as u64, Ordering::SeqCst);
}

/// Looks for keyboards and mice that are not known yet. A new
/// one often gets the name of the one that was unplugged, but not its number.
fn find(known: &mut HashSet<(PathBuf, u64)>, tx: &mpsc::Sender<Happened>, count: &Arc<AtomicU64>) {
    let files = std::fs::read_dir("/dev/input").into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("event"));
    let now: HashSet<(PathBuf, u64)> = files.map(|e| (e.path(), e.ino())).collect();
    known.retain(|p| now.contains(p));
    for p in &now {
        if known.contains(p) {
            continue;
        }
        let Ok(d) = Device::open(&p.0) else { continue };
        known.insert(p.clone());
        let keyboard = is_keyboard(&d);
        if keyboard || is_mouse(&d) {
            let (tx, count) = (tx.clone(), count.clone());
            std::thread::spawn(move || read(d, keyboard, tx, count));
        }
    }
}

/// The keyboard of our own, which remembers what it holds down.
struct Out {
    device: VirtualDevice,
    down: BTreeSet<u16>,
    keymap: xkb::Keymap,
    /// What the keys sent so far have done to Caps Lock.
    state: xkb::State,
    caps_at_start: bool,
    /// Goes up as long as the loop gets on with its work.
    alive: Arc<AtomicU64>,
}

impl Out {
    fn new(keymap: xkb::Keymap) -> Result<Out, String> {
        Ok(Out { device: virtual_keyboard()?, down: BTreeSet::new(), state: xkb::State::new(&keymap), keymap, caps_at_start: caps_light(), alive: Arc::default() })
    }

    fn key(&mut self, code: u16, value: i32) {
        let (changed, direction) = if value == 0 { (self.down.remove(&code), xkb::KeyDirection::Up) } else { (self.down.insert(code), xkb::KeyDirection::Down) };
        if changed {
            self.state.update_key(xkb::Keycode::new(code as u32 + 8), direction);
        }
        let _ = self.device.emit(&[InputEvent::new(EventType::KEY.0, code, value)]);
    }

    /// Types the text and returns what this layout has no keys for. Keys such
    /// as Ctrl that are still held are let go meanwhile.
    fn text(&mut self, text: &str, layout: u32) -> String {
        const MODIFIERS: [KeyCode; 8] = [KeyCode::KEY_LEFTSHIFT, KeyCode::KEY_RIGHTSHIFT, KeyCode::KEY_LEFTCTRL, KeyCode::KEY_RIGHTCTRL, KeyCode::KEY_LEFTALT, KeyCode::KEY_RIGHTALT, KeyCode::KEY_LEFTMETA, KeyCode::KEY_RIGHTMETA];
        let caps = self.caps_at_start != self.state.mod_name_is_active("Lock", xkb::STATE_MODS_LOCKED);
        let table = characters(&self.keymap, layout, caps);
        let held: Vec<u16> = MODIFIERS.iter().map(|k| k.code()).filter(|c| self.down.contains(c)).collect();
        held.iter().for_each(|&c| self.key(c, 0));
        let mut missing = String::new();
        for c in text.chars() {
            self.alive.fetch_add(1, Ordering::Relaxed);
            let (code, hold) = match c {
                '\n' => (KeyCode::KEY_ENTER.code(), 0),
                '\t' => (KeyCode::KEY_TAB.code(), 0),
                _ => match table.get(&c) {
                    Some(&k) => k,
                    None => {
                        missing.push(c);
                        continue;
                    }
                },
            };
            HOLD[hold].iter().for_each(|k| self.key(k.code(), 1));
            self.key(code, 1);
            self.key(code, 0);
            HOLD[hold].iter().rev().for_each(|k| self.key(k.code(), 0));
            std::thread::sleep(Duration::from_millis(1));
        }
        held.iter().for_each(|&c| self.key(c, 1));
        missing
    }
}

/// Whether Caps Lock is on, by its light. Only for the start: plugging in
/// another keyboard can put the light out although Caps Lock stays on.
fn caps_light() -> bool {
    let lights = std::fs::read_dir("/sys/class/leds").into_iter().flatten().flatten();
    lights.filter(|l| l.file_name().to_string_lossy().ends_with("capslock")).any(|l| std::fs::read_to_string(l.path().join("brightness")).is_ok_and(|b| b.trim() != "0"))
}

/// Tells whenever something is plugged in.
fn listen_for_new(tx: mpsc::Sender<Happened>) {
    std::thread::spawn(move || {
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
        let ok = unsafe { libc::inotify_add_watch(fd, c"/dev/input".as_ptr(), libc::IN_CREATE) } >= 0;
        let mut room = [0u8; 4096];
        while ok && unsafe { libc::read(fd, room.as_mut_ptr().cast(), room.len()) } > 0 && tx.send(Happened::Plugged).is_ok() {}
    });
}

fn micros(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64)
}

pub fn run(socket: &str) -> Result<(), String> {
    let stream = UnixStream::connect(Path::new(socket)).map_err(|e| format!("{socket}: {e}"))?;
    let mut lines = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?).lines();
    let first = lines.next().and_then(Result::ok).ok_or("the daemon said nothing")?;
    let Ok(ToHelper::Setup { triggers, keymap }) = serde_json::from_str(&first) else { return Err("the daemon's first words are not a setup".into()) };
    let keymap = xkb::Keymap::new_from_string(&xkb::Context::new(xkb::CONTEXT_NO_FLAGS), keymap, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS).ok_or("the keymap can't be read")?;
    let codes = Codes::new(&keymap);
    let mut rules = Keyboard::new(triggers);
    let mut out = Out::new(keymap)?;
    let stream = Arc::new(Mutex::new(stream));
    let say = |m: FromHelper| {
        let mut line = serde_json::to_vec(&m).expect("a line");
        line.push(b'\n');
        let _ = stream.lock().unwrap().write_all(&line);
    };

    let (tx, rx) = mpsc::channel();
    let count = Arc::new(AtomicU64::new(0));
    let mut known = HashSet::new();
    listen_for_new(tx.clone());
    find(&mut known, &tx, &count);
    let daemon = tx.clone();
    std::thread::spawn(move || {
        for m in lines.map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()) {
            if daemon.send(Happened::Daemon(m)).is_err() {
                return;
            }
        }
        let _ = daemon.send(Happened::Gone);
    });
    // The loop shows that it is alive; if it stops, the keyboards must be freed.
    let seen = out.alive.clone();
    std::thread::spawn(move || {
        let mut last = u64::MAX;
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let now = seen.load(Ordering::Relaxed);
            if now == last {
                eprintln!("keyboard helper: its loop hangs, so it ends");
                std::process::exit(2);
            }
            last = now;
        }
    });
    let t = Instant::now();
    while count.load(Ordering::SeqCst) == 0 && t.elapsed() < Duration::from_secs(6) {
        std::thread::sleep(Duration::from_millis(5));
    }
    say(FromHelper::Ready { keyboards: count.load(Ordering::SeqCst) as usize });

    // Keys that wait until the daemon has answered to a hotkey.
    let mut queue: VecDeque<InputEvent> = VecDeque::new();
    let mut waits: Option<Instant> = None;
    loop {
        out.alive.fetch_add(1, Ordering::Relaxed);
        let limit = waits.map_or(Duration::from_millis(500), |t| PATIENCE.saturating_sub(t.elapsed()));
        match rx.recv_timeout(limit) {
            Ok(Happened::Key(e)) => queue.push_back(e),
            Ok(Happened::Plugged) => find(&mut known, &tx, &count),
            Ok(Happened::Click) if rules.menu_is_open() => say(FromHelper::Click),
            Ok(Happened::Click) => {}
            Ok(Happened::Daemon(m)) => match m {
                ToHelper::MenuOpened { keys } => rules.menu_opened(keys.into_iter().map(Key)),
                ToHelper::MenuClosed => rules.menu_closed(),
                ToHelper::Answered => waits = None,
                ToHelper::Send { keys } => {
                    for (code, down) in keys.into_iter().filter_map(|(k, down)| Some((codes.code(Key(k))?, down))) {
                        out.key(code, down as i32);
                    }
                }
                ToHelper::Type { text, layout } => {
                    let missing = out.text(&text, layout);
                    if !missing.is_empty() {
                        say(FromHelper::Missing { text: missing });
                    }
                }
                ToHelper::Setup { .. } => {}
            },
            Ok(Happened::Gone) => return Ok(()),
            Err(_) => {}
        }
        if waits.is_some_and(|t| t.elapsed() >= PATIENCE) {
            waits = None;
        }
        while waits.is_none() {
            let Some(e) = queue.pop_front() else { break };
            let (code, value) = (e.code(), e.value());
            let done = rules.key(KeyEvent { key: codes.key(code), down: value != 0, injected: false });
            if !done.swallow {
                out.key(code, value);
            }
            for (c, down) in done.send.into_iter().filter_map(|(k, down)| Some((codes.code(k)?, down))) {
                out.key(c, down as i32);
            }
            for h in done.heard {
                say(match h {
                    Heard::Hotkey(index) => {
                        waits = Some(Instant::now());
                        FromHelper::Hotkey { index, at: micros(e.timestamp()) }
                    }
                    Heard::MenuKey { key, shift, repeat } => FromHelper::MenuKey { key: key.0, shift, repeat },
                    Heard::MenuClose => FromHelper::MenuClose,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keymap(layout: &str) -> xkb::Keymap {
        xkb::Keymap::new_from_names(&xkb::Context::new(xkb::CONTEXT_NO_FLAGS), "evdev", "pc105", layout, "", None, xkb::KEYMAP_COMPILE_NO_FLAGS).expect("the layout is installed")
    }

    #[test]
    fn letters_are_found_where_the_layout_has_them() {
        let (us, fr) = (Codes::new(&keymap("us")), Codes::new(&keymap("fr")));
        assert_eq!(us.key(KeyCode::KEY_A.code()), Key(b'A' as u16));
        assert_eq!(fr.key(KeyCode::KEY_Q.code()), Key(b'A' as u16), "a French keyboard has the A where an English one has the Q");
        assert_eq!(us.key(KeyCode::KEY_CAPSLOCK.code()), Key::CAPSLOCK);
        assert_eq!(us.code(Key::CAPSLOCK), Some(58));
        assert_eq!(us.code(Key::ENTER), Some(28), "not the number pad's");
        assert_eq!(us.key(240).0, 0x1000 + 240, "a key without a name is still a key");
    }

    #[test]
    fn characters_are_typed_as_the_layout_types_them() {
        let (us, es) = (characters(&keymap("us"), 0, false), characters(&keymap("es"), 0, false));
        assert_eq!((us[&'-'], us[&'A'], es[&'/'], es[&'{'].1), ((12, 0), (30, 1), (8, 1), 2));
        assert_ne!(es[&'-'], us[&'-']);
        assert!(!us.contains_key(&'✓'));
        // Caps Lock turns letters around, not digits and signs.
        let caps = characters(&keymap("us"), 0, true);
        assert_eq!((caps[&'A'], caps[&'a'], caps[&'1'], caps[&'!']), ((30, 0), (30, 1), us[&'1'], us[&'!']));
        // The layout that is on, of a keymap with two.
        assert_eq!(characters(&keymap("us,es"), 1, false)[&'ñ'], es[&'ñ']);
    }
}
