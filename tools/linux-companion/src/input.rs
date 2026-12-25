//! The keyboard helper's job, below the desktop: read keyboards from the
//! kernel (evdev), optionally grab them so that nothing reaches the desktop
//! except what is passed on through a virtual keyboard (uinput), recognise a
//! prefix hotkey (CapsLock & Space) and hotstrings, and type text.
//!
//! Works the same under GNOME, KDE, Hyprland, X11 or a text console, because
//! the compositor only ever sees the virtual keyboard. Needs root, or read
//! access to /dev/input/event* and write access to /dev/uinput.

use crate::hold::{Button, Holding, In, Out};
use crate::{Args, stats};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventSummary, EventType, InputEvent, KeyCode, RelativeAxisCode};
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};
use xkbcommon::xkb;

const OUR_NAME: &str = "umodo-probe virtual keyboard";

const MODIFIERS: [KeyCode; 8] = [
    KeyCode::KEY_LEFTCTRL,
    KeyCode::KEY_RIGHTCTRL,
    KeyCode::KEY_LEFTALT,
    KeyCode::KEY_RIGHTALT,
    KeyCode::KEY_LEFTSHIFT,
    KeyCode::KEY_RIGHTSHIFT,
    KeyCode::KEY_LEFTMETA,
    KeyCode::KEY_RIGHTMETA,
];

fn is_keyboard(d: &Device) -> bool {
    d.supported_keys().is_some_and(|k| k.contains(KeyCode::KEY_A) && k.contains(KeyCode::KEY_SPACE) && k.contains(KeyCode::KEY_ENTER))
}

fn is_pointer(d: &Device) -> bool {
    d.supported_keys().is_some_and(|k| k.contains(KeyCode::BTN_LEFT))
}

pub fn devices() -> Result<(), String> {
    let mut n = 0;
    for (path, d) in evdev::enumerate() {
        n += 1;
        let kind = match (is_keyboard(&d), is_pointer(&d)) {
            (true, true) => "keyboard+pointer",
            (true, false) => "keyboard",
            (false, true) => "pointer",
            _ => "other",
        };
        println!("{}  {:<16} {}", path.display(), kind, d.name().unwrap_or("?"));
    }
    if n == 0 {
        return Err("no device could be opened: run with sudo, or give this user access to /dev/input".into());
    }
    Ok(())
}

/// A virtual keyboard that can press every ordinary key.
fn virtual_keyboard() -> Result<VirtualDevice, String> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for code in 1..=248u16 {
        keys.insert(KeyCode::new(code));
    }
    let dev = VirtualDevice::builder()
        .and_then(|b| b.name(OUR_NAME).with_keys(&keys))
        .and_then(|b| b.build())
        .map_err(|e| format!("can't create the virtual keyboard (/dev/uinput): {e}"))?;
    // The compositor needs a moment to notice the new device.
    std::thread::sleep(Duration::from_millis(400));
    Ok(dev)
}

fn key(dev: &mut VirtualDevice, code: KeyCode, value: i32) {
    let _ = dev.emit(&[InputEvent::new(EventType::KEY.0, code.code(), value)]);
}

/// Opens every physical keyboard (not our own virtual one) and sends its
/// key events to one channel, so one thread sees them in order.
fn read_keyboards(grab: bool) -> Result<mpsc::Receiver<InputEvent>, String> {
    let kbds: Vec<_> = evdev::enumerate().filter(|(_, d)| is_keyboard(d) && d.name() != Some(OUR_NAME)).collect();
    if kbds.is_empty() {
        return Err("no keyboard could be opened: run with sudo, or give this user access to /dev/input".into());
    }
    let (tx, rx) = mpsc::channel();
    for (path, mut d) in kbds {
        if grab {
            d.grab().map_err(|e| format!("can't grab {}: {e}", path.display()))?;
        }
        eprintln!("reading {} ({}){}", path.display(), d.name().unwrap_or("?"), if grab { ", grabbed" } else { "" });
        let tx = tx.clone();
        std::thread::spawn(move || {
            while let Ok(events) = d.fetch_events() {
                for ev in events {
                    if tx.send(ev).is_err() {
                        return;
                    }
                }
            }
        });
    }
    Ok(rx)
}

/// Milliseconds since the kernel stamped the event.
fn age_ms(ev: &InputEvent) -> f64 {
    SystemTime::now().duration_since(ev.timestamp()).map(|d| d.as_secs_f64() * 1e3).unwrap_or(0.0)
}

/// Quits after `seconds` or when Esc is pressed three times within 1.5 s.
struct Escape {
    until: Instant,
    presses: Vec<Instant>,
}

impl Escape {
    fn new(seconds: u64) -> Escape {
        Escape { until: Instant::now() + Duration::from_secs(seconds), presses: Vec::new() }
    }
    fn timed_out(&self) -> bool {
        Instant::now() >= self.until
    }
    fn esc(&mut self) -> bool {
        let now = Instant::now();
        self.presses.retain(|t| now.duration_since(*t) < Duration::from_millis(1500));
        self.presses.push(now);
        self.presses.len() >= 3
    }
}

/// CapsLock & Space as in AutoHotkey: CapsLock held is a prefix; alone it
/// still toggles Caps Lock when released; every other key passes through.
pub fn hotkey(args: &Args) -> Result<(), String> {
    let seconds = args.num("seconds", 60u64);
    let mut out = virtual_keyboard()?;
    let rx = read_keyboards(true)?;
    eprintln!("Grabbed for {seconds} s. Press CapsLock & Space; type normally; Esc three times quits.");
    let mut esc = Escape::new(seconds);
    let (mut caps_down, mut caps_used, mut swallow_space_up) = (false, false, false);
    let (mut passed, mut fired) = (Vec::new(), Vec::new());
    loop {
        if esc.timed_out() {
            break;
        }
        let Ok(ev) = rx.recv_timeout(Duration::from_millis(200)) else { continue };
        let EventSummary::Key(_, code, value) = ev.destructure() else { continue };
        if code == KeyCode::KEY_ESC && value == 1 && esc.esc() {
            break;
        }
        match (code, value) {
            (KeyCode::KEY_CAPSLOCK, 1) => (caps_down, caps_used) = (true, false),
            (KeyCode::KEY_CAPSLOCK, 2) => {}
            (KeyCode::KEY_CAPSLOCK, _) => {
                caps_down = false;
                if !caps_used {
                    key(&mut out, KeyCode::KEY_CAPSLOCK, 1);
                    key(&mut out, KeyCode::KEY_CAPSLOCK, 0);
                }
            }
            (KeyCode::KEY_SPACE, 1) if caps_down => {
                caps_used = true;
                swallow_space_up = true;
                let ms = age_ms(&ev);
                fired.push(ms);
                println!("fired CapsLock & Space ({ms:.2} ms after the key reached the kernel)");
            }
            (KeyCode::KEY_SPACE, 2) if swallow_space_up => {}
            (KeyCode::KEY_SPACE, 0) if swallow_space_up => swallow_space_up = false,
            _ => {
                if caps_down {
                    caps_used = true;
                }
                key(&mut out, code, value);
                passed.push(age_ms(&ev));
            }
        }
    }
    println!("passed-through keys, delay added by the helper: {}", stats(&mut passed));
    println!("hotkeys fired: {}", stats(&mut fired));
    // Ending the process closes the devices, which releases the grabs.
    Ok(())
}

/// A keymap compiled from layout names, as the helper would get it from the
/// user's session (the compositor sends its keymap to every client).
pub fn keymap(args: &Args) -> Result<xkb::Keymap, String> {
    let layout = args.get("layout").unwrap_or("us").to_string();
    let variant = args.get("variant").unwrap_or("").to_string();
    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    xkb::Keymap::new_from_names(&ctx, "evdev", "pc105", &layout, &variant, None, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .ok_or_else(|| format!("no keymap for layout {layout:?} variant {variant:?}"))
}

/// Which key and modifiers type each character, by level: 0 none, 1 Shift,
/// 2 AltGr, 3 Shift+AltGr (the usual meaning of levels on PC layouts).
pub fn char_table(km: &xkb::Keymap) -> HashMap<char, (u16, u32)> {
    let mut table: HashMap<char, (u16, u32)> = HashMap::new();
    km.key_for_each(|km, kc| {
        let raw = kc.raw();
        // Newer layout files also give characters to keys no keyboard has (KEY_EURO is
        // 435). Programs only get key codes up to 255, so those would arrive as nothing.
        if !(8..=255).contains(&raw) {
            return;
        }
        for level in 0..km.num_levels_for_key(kc, 0).min(4) {
            let syms = km.key_get_syms_by_level(kc, 0, level);
            if syms.len() != 1 {
                continue;
            }
            if let Some(c) = char::from_u32(xkb::keysym_to_utf32(syms[0])).filter(|c| *c != '\0') {
                let entry = table.entry(c).or_insert(((raw - 8) as u16, level));
                if level < entry.1 {
                    *entry = ((raw - 8) as u16, level);
                }
            }
        }
    });
    table
}

/// Types `text`; returns the characters this layout can't type.
fn type_with(out: &mut VirtualDevice, table: &HashMap<char, (u16, u32)>, text: &str) -> String {
    let mut missing = String::new();
    for c in text.chars() {
        let (code, level) = match c {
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
        let shift = level == 1 || level == 3;
        let altgr = level >= 2;
        if shift {
            key(out, KeyCode::KEY_LEFTSHIFT, 1);
        }
        if altgr {
            key(out, KeyCode::KEY_RIGHTALT, 1);
        }
        key(out, KeyCode::new(code), 1);
        key(out, KeyCode::new(code), 0);
        if altgr {
            key(out, KeyCode::KEY_RIGHTALT, 0);
        }
        if shift {
            key(out, KeyCode::KEY_LEFTSHIFT, 0);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    missing
}

pub fn type_text(args: &Args) -> Result<(), String> {
    let text = args.words.join(" ");
    if text.is_empty() {
        return Err("give the text to type".into());
    }
    let table = char_table(&keymap(args)?);
    let mut out = virtual_keyboard()?;
    let delay = args.num("delay-ms", 3000u64);
    eprintln!("Typing in {delay} ms: put the cursor in a text field.");
    std::thread::sleep(Duration::from_millis(delay));
    let t = Instant::now();
    let missing = type_with(&mut out, &table, &text);
    println!("typed {} characters in {:.1} ms", text.chars().count(), t.elapsed().as_secs_f64() * 1e3);
    if !missing.is_empty() {
        println!("not on this layout, skipped: {missing:?} (the real helper would paste them or ask the desktop)");
    }
    Ok(())
}

/// Hotstrings read from the keyboards. Without `--grab` the keys also reach
/// the desktop as usual and the replacement is typed afterwards (keys the
/// user still holds, such as Shift, then mix in); with `--grab` everything
/// passes through the virtual keyboard, as the real helper would do.
pub fn hotstring(args: &Args) -> Result<(), String> {
    let seconds = args.num("seconds", 60u64);
    let grab = args.flag("grab");
    let km = keymap(args)?;
    let table = char_table(&km);
    let mut state = xkb::State::new(&km);
    let mut out = virtual_keyboard()?;
    let rx = read_keyboards(grab)?;
    let rules: [(&str, &str); 3] = [("btw", "by the way"), ("umd", "Umodo"), ("ckm", "\u{2713} done")];
    eprintln!("For {seconds} s, in any text field type: btw, umd or ckm followed by a space or punctuation. Esc three times quits.");
    let mut esc = Escape::new(seconds);
    let mut typed = String::new();
    let mut times = Vec::new();
    let mut passed = Vec::new();
    let mut down: Vec<KeyCode> = Vec::new();
    loop {
        if esc.timed_out() {
            break;
        }
        let Ok(ev) = rx.recv_timeout(Duration::from_millis(200)) else { continue };
        let EventSummary::Key(_, code, value) = ev.destructure() else { continue };
        if grab {
            key(&mut out, code, value);
            passed.push(age_ms(&ev));
            down.retain(|k| *k != code);
            if value != 0 {
                down.push(code);
            }
        }
        if code == KeyCode::KEY_ESC && value == 1 && esc.esc() {
            break;
        }
        let kc = xkb::Keycode::new(code.code() as u32 + 8);
        if value == 0 {
            state.update_key(kc, xkb::KeyDirection::Up);
            continue;
        }
        let text = state.key_get_utf8(kc);
        if value == 1 {
            state.update_key(kc, xkb::KeyDirection::Down);
        }
        match code {
            KeyCode::KEY_BACKSPACE => {
                typed.pop();
                continue;
            }
            KeyCode::KEY_ENTER | KeyCode::KEY_TAB | KeyCode::KEY_ESC | KeyCode::KEY_LEFT | KeyCode::KEY_RIGHT | KeyCode::KEY_UP | KeyCode::KEY_DOWN => {
                typed.clear();
                continue;
            }
            _ => {}
        }
        let Some(c) = text.chars().next().filter(|c| !c.is_control()) else { continue };
        let ending = c.is_whitespace() || ".,;:!?".contains(c);
        if ending {
            for (abbr, full) in rules {
                let start_ok = typed.strip_suffix(abbr).is_some_and(|before| before.chars().last().is_none_or(|p| !p.is_alphanumeric()));
                if start_ok {
                    // Lift every key that is down on the virtual keyboard: the kernel
                    // drops a second press of a key that is already down, so the
                    // replacement would lose its first space (2026-12-25), and a held
                    // Shift would mix in.
                    for k in &down {
                        key(&mut out, *k, 0);
                    }
                    for _ in 0..abbr.chars().count() + 1 {
                        key(&mut out, KeyCode::KEY_BACKSPACE, 1);
                        key(&mut out, KeyCode::KEY_BACKSPACE, 0);
                    }
                    let mut replacement = full.to_string();
                    replacement.push(c);
                    let missing = type_with(&mut out, &table, &replacement);
                    // The user still holds Shift, Ctrl...: put them back.
                    for k in down.iter().filter(|k| MODIFIERS.contains(k)) {
                        key(&mut out, *k, 1);
                    }
                    let ms = age_ms(&ev);
                    times.push(ms);
                    println!("{abbr} -> {full:?} typed {ms:.1} ms after the ending key{}", if missing.is_empty() { String::new() } else { format!("; not on the layout: {missing:?}") });
                    typed.clear();
                    break;
                }
            }
            if !typed.is_empty() {
                typed.push(c);
            }
        } else {
            typed.push(c);
        }
        if typed.chars().count() > 64 {
            typed = typed.chars().skip(32).collect();
        }
    }
    println!("hotstrings: {}", stats(&mut times));
    if grab {
        println!("passed-through keys, delay added by the helper: {}", stats(&mut passed));
    }
    Ok(())
}

/// The virtual mouse that moves on in place of grabbed ones.
fn virtual_mouse() -> Result<VirtualDevice, String> {
    let mut buttons = AttributeSet::<KeyCode>::new();
    for code in KeyCode::BTN_LEFT.code()..=KeyCode::BTN_TASK.code() {
        buttons.insert(KeyCode::new(code));
    }
    let mut rel = AttributeSet::<RelativeAxisCode>::new();
    for a in [
        RelativeAxisCode::REL_X,
        RelativeAxisCode::REL_Y,
        RelativeAxisCode::REL_WHEEL,
        RelativeAxisCode::REL_HWHEEL,
        RelativeAxisCode::REL_WHEEL_HI_RES,
        RelativeAxisCode::REL_HWHEEL_HI_RES,
    ] {
        rel.insert(a);
    }
    VirtualDevice::builder()
        .and_then(|b| b.name("umodo-probe virtual mouse").with_keys(&buttons))
        .and_then(|b| b.with_relative_axes(&rel))
        .and_then(|b| b.build())
        .map_err(|e| format!("can't create the virtual mouse: {e}"))
}

/// Tab and the wheel, CapsLock and the wheel, the earlier hotkeys for what `dive` does now.
/// Both keys are held back until it is clear what they are for:
/// - the wheel turns: they are a prefix, and never reach the desktop;
/// - another key goes down first (fast typing): they are typed before it;
/// - they are let go: they are typed then;
/// - Tab is held for `--repeat-ms` (500) without the wheel: it is pressed and repeats.
/// Alt, Shift or the OS key with Tab pass at once (Alt+Tab).
///
/// With `--grab-mouse` the wheel doesn't reach the window below while a prefix
/// is held; all mouse input then goes through a virtual mouse.
pub fn nav(args: &Args) -> Result<(), String> {
    let seconds = args.num("seconds", 60u64);
    let grab_mouse = args.flag("grab-mouse");
    let repeat_ms = args.num("repeat-ms", 500u64);
    let mut kbd = virtual_keyboard()?;
    let mut mouse = if grab_mouse { Some(virtual_mouse()?) } else { None };
    let (tx, rx) = mpsc::channel::<(bool, Vec<InputEvent>)>();
    let mut n = (0, 0);
    for (path, mut d) in evdev::enumerate() {
        let name = d.name().unwrap_or("?").to_string();
        if name.starts_with("umodo-probe virtual") {
            continue;
        }
        let is_kbd = is_keyboard(&d);
        let has_wheel = d.supported_relative_axes().is_some_and(|a| a.contains(RelativeAxisCode::REL_WHEEL));
        if !is_kbd && !has_wheel {
            continue;
        }
        if is_kbd || grab_mouse {
            d.grab().map_err(|e| format!("can't grab {}: {e}", path.display()))?;
        }
        if is_kbd { n.0 += 1 } else { n.1 += 1 }
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut frame = Vec::new();
            while let Ok(events) = d.fetch_events() {
                for ev in events {
                    if ev.event_type() == EventType::SYNCHRONIZATION {
                        if !frame.is_empty() && tx.send((is_kbd, std::mem::take(&mut frame))).is_err() {
                            return;
                        }
                    } else {
                        frame.push(ev);
                    }
                }
            }
        });
    }
    std::thread::sleep(Duration::from_millis(300));
    println!("{} nav ready: {} keyboards, {} mice{}", crate::epoch_ms(), n.0, n.1, if grab_mouse { " (grabbed)" } else { "" });
    if let Some(f) = args.get("ready-file") {
        std::fs::write(f, "").map_err(|e| e.to_string())?;
    }

    struct Held {
        code: KeyCode,
        since: Instant,
        ctrl: bool,
        used: bool,
        typed: bool,
    }
    let mut held: Option<Held> = None;
    let mut mods: Vec<KeyCode> = Vec::new();
    let mut esc = Escape::new(seconds);
    let (mut keys, mut moves, mut fired) = (Vec::new(), Vec::new(), Vec::new());
    let is_ctrl = |k: &KeyCode| *k == KeyCode::KEY_LEFTCTRL || *k == KeyCode::KEY_RIGHTCTRL;
    'main: while !esc.timed_out() {
        let wait = match &held {
            Some(h) if !h.used && !h.typed && h.code == KeyCode::KEY_TAB => Duration::from_millis(repeat_ms).saturating_sub(h.since.elapsed()),
            _ => Duration::from_millis(200),
        };
        let Ok((is_kbd, frame)) = rx.recv_timeout(wait) else {
            if let Some(h) = held.as_mut().filter(|h| !h.used && !h.typed && h.code == KeyCode::KEY_TAB && h.since.elapsed() >= Duration::from_millis(repeat_ms)) {
                key(&mut kbd, h.code, 1);
                h.typed = true;
                println!("{} Tab held: pressed after {} ms", crate::epoch_ms(), h.since.elapsed().as_millis());
            }
            continue;
        };
        if !is_kbd {
            let wheel = frame.iter().find(|e| e.event_type() == EventType::RELATIVE && e.code() == RelativeAxisCode::REL_WHEEL.0).map(|e| e.value());
            let zoom = match (&mut held, wheel) {
                (Some(h), Some(v)) if !h.typed => {
                    h.used = true;
                    let ms = age_ms(&frame[0]);
                    fired.push(ms);
                    println!(
                        "{} zoom {} {}{} ({ms:.2} ms after the wheel reached the kernel)",
                        crate::epoch_ms(),
                        if v > 0 { "in" } else { "out" },
                        if h.code == KeyCode::KEY_TAB { "stak" } else { "canvas" },
                        if h.ctrl { ", a new one" } else { "" }
                    );
                    true
                }
                _ => false,
            };
            if let Some(m) = mouse.as_mut().filter(|_| !zoom) {
                let _ = m.emit(&frame);
                moves.push(age_ms(&frame[0]));
            }
            continue;
        }
        for ev in &frame {
            let EventSummary::Key(_, code, value) = ev.destructure() else { continue };
            if code == KeyCode::KEY_ESC && value == 1 && esc.esc() {
                break 'main;
            }
            if MODIFIERS.contains(&code) {
                mods.retain(|m| *m != code);
                if value != 0 {
                    mods.push(code);
                }
            }
            if code == KeyCode::KEY_TAB || code == KeyCode::KEY_CAPSLOCK {
                match value {
                    1 if mods.iter().all(is_ctrl) => {
                        // One prefix at a time: a second one types the first.
                        if let Some(h) = held.take().filter(|h| !h.used && !h.typed) {
                            key(&mut kbd, h.code, 1);
                            key(&mut kbd, h.code, 0);
                        }
                        held = Some(Held { code, since: Instant::now(), ctrl: !mods.is_empty(), used: false, typed: false });
                        continue;
                    }
                    0 if held.as_ref().is_some_and(|h| h.code == code) => {
                        let h = held.take().unwrap();
                        if h.typed {
                            key(&mut kbd, code, 0);
                        } else if !h.used {
                            key(&mut kbd, code, 1);
                            key(&mut kbd, code, 0);
                            println!("{} {code:?} typed when let go, {} ms after it went down", crate::epoch_ms(), h.since.elapsed().as_millis());
                        }
                        continue;
                    }
                    2 if held.as_ref().is_some_and(|h| h.code == code && !h.typed) => continue,
                    _ => {}
                }
            } else if value == 1
                && !MODIFIERS.contains(&code)
                && let Some(h) = held.as_mut().filter(|h| !h.used && !h.typed)
            {
                // Fast typing: the next key went down before this one came up.
                key(&mut kbd, h.code, 1);
                h.typed = true;
                println!("{} {:?} typed because {code:?} followed", crate::epoch_ms(), h.code);
            }
            key(&mut kbd, code, value);
            keys.push(age_ms(ev));
        }
    }
    println!("keys passed on, delay added: {}", stats(&mut keys));
    println!("mouse passed on, delay added: {}", stats(&mut moves));
    println!("zooms: {}", stats(&mut fired));
    Ok(())
}

/// Grabs a device or lets it go, while another thread goes on reading it: its events then come to us alone.
fn set_grab(fd: i32, on: bool) -> bool {
    const EVIOCGRAB: libc::c_ulong = 0x4004_4590;
    unsafe { libc::ioctl(fd, EVIOCGRAB as _, on as libc::c_int) == 0 }
}

/// A virtual device that looks like this one to the desktop.
fn copy_of(d: &Device) -> Result<VirtualDevice, String> {
    let err = |e: std::io::Error| format!("can't copy {}: {e}", d.name().unwrap_or("?"));
    let mut b = VirtualDevice::builder().map_err(err)?.name(d.name().unwrap_or("mouse")).input_id(d.input_id());
    if let Some(k) = d.supported_keys() {
        b = b.with_keys(k).map_err(err)?;
    }
    if let Some(a) = d.supported_relative_axes() {
        b = b.with_relative_axes(a).map_err(err)?;
    }
    b.with_properties(d.properties()).map_err(err)?.build().map_err(err)
}

/// Time that is never set to another value, unlike the clock: the kernel then stamps the device's events with it.
fn steady_time(fd: i32) {
    const EVIOCSCLOCKID: libc::c_ulong = 0x4004_45a0;
    unsafe { libc::ioctl(fd, EVIOCSCLOCKID as _, &libc::CLOCK_MONOTONIC as *const _) };
}

fn steady_now() -> Duration {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

/// The key left of 1, or Esc, held and the mouse dragged; Esc held and the wheel turned (Planning: Diving, Jumping
/// and Sliding). `hold.rs` decides what is a gesture; this only carries it out.
///
/// Keyboards are grabbed all the time. Mice are grabbed only while one of the two keys is held; with `--always` they
/// are grabbed for good, and each goes on through a copy of itself with the same name and abilities, so that the
/// desktop keeps the settings that it has for it.
pub fn dive(args: &Args) -> Result<(), String> {
    let seconds = args.num("seconds", 60u64);
    let always = args.flag("always");
    let mask = !args.flag("no-mask");
    let verbose = args.flag("verbose");
    // For tests: how long the helper sleeps before it grabs the mice, as if the computer were busy.
    let late = Duration::from_millis(args.num("late-ms", 0u64));
    // For tests: it also ends when its input is closed.
    let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if args.flag("stdin") {
        let closed = closed.clone();
        std::thread::spawn(move || {
            while std::io::stdin().read_line(&mut String::new()).is_ok_and(|n| n > 0) {}
            closed.store(true, std::sync::atomic::Ordering::Relaxed);
        });
    }
    let mut kbd = virtual_keyboard()?;
    let mut copies: Vec<VirtualDevice> = vec![];
    let (tx, rx) = mpsc::channel::<(bool, usize, Vec<InputEvent>)>();
    let (mut keyboards, mut mice) = (0, vec![]);
    for (path, mut d) in evdev::enumerate() {
        if d.name().is_some_and(|n| n.starts_with("umodo-probe virtual")) {
            continue;
        }
        let is_kbd = is_keyboard(&d);
        let is_mouse = is_pointer(&d) && d.supported_relative_axes().is_some_and(|a| a.contains(RelativeAxisCode::REL_X));
        if !is_kbd && !is_mouse {
            continue;
        }
        let mouse = mice.len();
        if is_kbd {
            keyboards += 1;
        } else {
            mice.push(d.as_raw_fd());
            if always {
                copies.push(copy_of(&d)?);
            }
        }
        if (is_kbd || always) && !set_grab(d.as_raw_fd(), true) {
            return Err(format!("can't grab {}", path.display()));
        }
        steady_time(d.as_raw_fd());
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut frame = Vec::new();
            while let Ok(events) = d.fetch_events() {
                for ev in events {
                    if ev.event_type() == EventType::SYNCHRONIZATION {
                        if !frame.is_empty() && tx.send((is_kbd, mouse, std::mem::take(&mut frame))).is_err() {
                            return;
                        }
                    } else {
                        frame.push(ev);
                    }
                }
            }
        });
    }
    if !always {
        copies.push(virtual_mouse()?);
    }
    std::thread::sleep(Duration::from_millis(500));
    println!("{} dive ready: {keyboards} keyboards, {} mice{}", crate::epoch_ms(), mice.len(), if always { " (grabbed)" } else { "" });

    let button = |k: KeyCode| match k {
        KeyCode::BTN_LEFT => Button::Left,
        KeyCode::BTN_RIGHT => Button::Right,
        k => Button::Other(k.code()),
    };
    let mut hold = Holding::default();
    // The times between which the mice were grabbed: an event from outside of them reached the desktop by itself.
    let mut grabs: Vec<(Duration, Option<Duration>)> = if always { vec![(Duration::ZERO, None)] } else { vec![] };
    // Buttons that are down, and those of them whose press the desktop got from the mouse itself.
    let (mut down, mut seen_down): (Vec<Button>, Vec<Button>) = (vec![], vec![]);
    let (mut keys, mut moves, mut found, mut to_grab) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut by, mut steps, mut last) = (0, 0, 0);
    let (mut on, mut off) = (Vec::new(), Vec::new());
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end && !closed.load(std::sync::atomic::Ordering::Relaxed) {
        let Ok((is_kbd, from, frame)) = rx.recv_timeout(Duration::from_millis(200)) else { continue };
        // What was held back while a key goes on goes to the mouse that moved last.
        if !is_kbd {
            last = if always { from } else { 0 };
        }
        let mouse = &mut copies[last];
        let at = frame[0].timestamp().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        let age = || steady_now().saturating_sub(at).as_secs_f64() * 1e3;
        let now = at.as_secs_f64();
        let seen = !is_kbd && !grabs.iter().any(|(on, off)| at >= *on && off.is_none_or(|off| at < off));
        let mut inputs = vec![];
        let (mut dx, mut dy, mut wheel) = (0, 0, vec![]);
        for ev in &frame {
            match ev.destructure() {
                EventSummary::Key(_, k, v) if is_kbd => inputs.push(In::Key(k.code(), v)),
                EventSummary::Key(_, k, v) => {
                    down.retain(|b| *b != button(k));
                    seen_down.retain(|b| *b != button(k));
                    if v == 1 {
                        down.push(button(k));
                        if seen {
                            seen_down.push(button(k));
                        }
                    }
                    inputs.push(In::Button(button(k), v == 1));
                }
                EventSummary::RelativeAxis(_, RelativeAxisCode::REL_X, v) => dx += v,
                EventSummary::RelativeAxis(_, RelativeAxisCode::REL_Y, v) => dy += v,
                EventSummary::RelativeAxis(..) => wheel.push(*ev),
                _ => {}
            }
        }
        if (dx, dy) != (0, 0) {
            inputs.push(In::Move(dx, dy));
        }
        if let Some(w) = wheel.iter().find(|e| e.code() == RelativeAxisCode::REL_WHEEL.0) {
            inputs.push(In::Wheel(w.value()));
        } else if !seen && !wheel.is_empty() {
            let _ = mouse.emit(&wheel);
        }
        for input in inputs {
            if verbose {
                println!("{} {:.4} {input:?}{}", crate::epoch_ms(), now, if seen { " (seen)" } else { "" });
            }
            if let In::Button(b, true) = input
                && seen
                && hold.holds_mouse()
            {
                println!("{} a button came before the mouse was grabbed: no gesture", crate::epoch_ms());
                hold.leaked(b);
                continue;
            }
            for out in hold.step(input, now) {
                match out {
                    Out::Pass(p) if p == input && seen => {}
                    Out::Pass(In::Key(k, v)) => {
                        key(&mut kbd, KeyCode::new(k), v);
                        keys.push(age());
                    }
                    Out::Pass(In::Button(b, v)) => {
                        let k = match b {
                            Button::Left => KeyCode::BTN_LEFT,
                            Button::Right => KeyCode::BTN_RIGHT,
                            Button::Other(k) => KeyCode::new(k),
                        };
                        let _ = mouse.emit(&[InputEvent::new(EventType::KEY.0, k.code(), v as i32)]);
                    }
                    Out::Pass(In::Move(x, y)) => {
                        let _ = mouse.emit(&[InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_X.0, x), InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_Y.0, y)]);
                        moves.push(age());
                    }
                    Out::Pass(In::Wheel(_)) => {
                        let _ = mouse.emit(&wheel);
                    }
                    Out::Drag { key, button, new } => {
                        found.push(age());
                        (by, steps) = (0, 0);
                        println!("{} drag {} {button:?}{}", crate::epoch_ms(), if key == crate::hold::ESC { "app" } else { "area" }, if new { " new" } else { "" });
                    }
                    Out::By(n) => (by, steps) = (n, steps + 1),
                    Out::End => println!("{} let go at {by} after {steps} movements", crate::epoch_ms()),
                    Out::Slide(n) => {
                        found.push(age());
                        println!("{} slide {}", crate::epoch_ms(), if n > 0 { "in" } else { "out" });
                    }
                    Out::Mask if mask => {
                        key(&mut kbd, KeyCode::KEY_UNKNOWN, 1);
                        key(&mut kbd, KeyCode::KEY_UNKNOWN, 0);
                    }
                    Out::Mask => {}
                }
            }
        }
        // Once grabbed, a mouse stays so until its buttons are up: what went down for us must not come up for others,
        // nor the other way round.
        let grabbed = grabs.last().is_some_and(|g| g.1.is_none());
        let want = always || (seen_down.is_empty() && (hold.holds_mouse() || (grabbed && !down.is_empty())));
        if want != grabbed {
            if want && !late.is_zero() {
                std::thread::sleep(late);
            }
            let before = steady_now();
            for fd in &mice {
                set_grab(*fd, want);
            }
            if want { &mut on } else { &mut off }.push((steady_now() - before).as_secs_f64() * 1e3);
            if want {
                grabs.push((steady_now(), None));
                to_grab.push(age());
                if grabs.len() > 8 {
                    grabs.remove(0);
                }
            } else if let Some(g) = grabs.last_mut() {
                g.1 = Some(before);
            }
        }
    }
    println!("keys passed on, delay added: {}", stats(&mut keys));
    println!("mouse passed on, delay added: {}", stats(&mut moves));
    println!("gestures recognised after: {}", stats(&mut found));
    if !always {
        println!("mice grabbed after the key went down: {}", stats(&mut to_grab));
        println!("how long the kernel takes to grab them: {}", stats(&mut on));
        println!("how long it takes to let them go: {}", stats(&mut off));
    }
    Ok(())
}
