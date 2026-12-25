//! A pretend user for unattended tests: a virtual keyboard, a mouse and an
//! absolute pointer ("tablet") made with uinput, driven by a small script.
//! The compositor and the helper see them as ordinary devices, so the same
//! script tests KDE and GNOME alike.
//!
//! Steps, separated by spaces:
//!   KEY_TAB            tap a key            +KEY_TAB / -KEY_TAB   press / release
//!   w1 / w-1           wheel notch up/down  m10,-5                mouse motion
//!   a0.5,0.25          absolute move, as a fraction of the screen (T17)
//!   click / rclick     mouse buttons        +left / -left         press / release
//!   s200               wait 200 ms          t:hello_there         type (_ = space)
//!
//! `--wait-file <path>`: make the devices, then wait for that file before
//! playing, so that a helper started in between finds the devices.
//! `--stdin`: play each line that comes, and answer "played" to each, so that
//! one pretend user serves a whole test.

use crate::Args;
use crate::input::{char_table, keymap};
use evdev::uinput::VirtualDevice;
use evdev::{AbsInfo, AbsoluteAxisCode, AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode, UinputAbsSetup};
use std::str::FromStr;
use std::time::{Duration, Instant};

pub const TEST_NAMES: [&str; 3] = ["umodo-test keyboard", "umodo-test mouse", "umodo-test tablet"];

struct User {
    kbd: VirtualDevice,
    mouse: VirtualDevice,
    tablet: VirtualDevice,
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

impl User {
    fn new() -> Result<User, String> {
        let err = |e: std::io::Error| format!("can't create a virtual device (/dev/uinput): {e}");
        let mut keys = AttributeSet::<KeyCode>::new();
        for code in 1..=248u16 {
            keys.insert(KeyCode::new(code));
        }
        let mut buttons = AttributeSet::<KeyCode>::new();
        for b in [KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT, KeyCode::BTN_MIDDLE] {
            buttons.insert(b);
        }
        let mut rel = AttributeSet::<RelativeAxisCode>::new();
        for a in [RelativeAxisCode::REL_X, RelativeAxisCode::REL_Y, RelativeAxisCode::REL_WHEEL, RelativeAxisCode::REL_WHEEL_HI_RES] {
            rel.insert(a);
        }
        let axis = |code| UinputAbsSetup::new(code, AbsInfo::new(0, 0, 32767, 0, 0, 0));
        Ok(User {
            kbd: VirtualDevice::builder().map_err(err)?.name(TEST_NAMES[0]).with_keys(&keys).map_err(err)?.build().map_err(err)?,
            mouse: VirtualDevice::builder().map_err(err)?.name(TEST_NAMES[1]).with_keys(&buttons).map_err(err)?.with_relative_axes(&rel).map_err(err)?.build().map_err(err)?,
            tablet: VirtualDevice::builder()
                .map_err(err)?
                .name(TEST_NAMES[2])
                .with_keys(&buttons)
                .map_err(err)?
                .with_absolute_axis(&axis(AbsoluteAxisCode::ABS_X))
                .map_err(err)?
                .with_absolute_axis(&axis(AbsoluteAxisCode::ABS_Y))
                .map_err(err)?
                .build()
                .map_err(err)?,
        })
    }

    fn key(&mut self, code: KeyCode, value: i32) {
        let _ = self.kbd.emit(&[InputEvent::new(EventType::KEY.0, code.code(), value)]);
    }

    fn button(&mut self, code: KeyCode, value: i32) {
        let _ = self.mouse.emit(&[InputEvent::new(EventType::KEY.0, code.code(), value)]);
    }
}

fn button_of(name: &str) -> Option<KeyCode> {
    match name {
        "left" => Some(KeyCode::BTN_LEFT),
        "right" => Some(KeyCode::BTN_RIGHT),
        "middle" => Some(KeyCode::BTN_MIDDLE),
        _ => None,
    }
}

pub fn run(args: &Args) -> Result<(), String> {
    let tap = args.num("tap-ms", 15u64);
    let table = char_table(&keymap(args)?);
    let mut user = User::new()?;
    match args.get("wait-file") {
        Some(f) => {
            let t = Instant::now();
            while !std::path::Path::new(f).exists() {
                if t.elapsed() > Duration::from_secs(20) {
                    return Err(format!("{f} never came"));
                }
                pause(20);
            }
        }
        // The compositor needs a moment to notice the new devices.
        None => pause(args.num("delay-ms", 700u64)),
    }
    let verbose = args.flag("verbose");
    let words = args.words.join(" ");
    play(&mut user, &words, &table, tap, verbose)?;
    if args.flag("stdin") {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            play(&mut user, &line, &table, tap, verbose)?;
            println!("played");
        }
    }
    // Let the last events arrive before the devices go away.
    pause(200);
    Ok(())
}

fn play(user: &mut User, steps: &str, table: &std::collections::HashMap<char, (u16, u32)>, tap: u64, verbose: bool) -> Result<(), String> {
    for step in steps.split_whitespace() {
        if verbose {
            println!("{} play {step}", crate::epoch_ms());
        }
        let xy = |s: &str| -> Result<(f64, f64), String> {
            let (a, b) = s.split_once(',').ok_or_else(|| format!("{step}: two numbers with a comma"))?;
            Ok((a.parse().map_err(|_| step.to_string())?, b.parse().map_err(|_| step.to_string())?))
        };
        if let Some(text) = step.strip_prefix("t:") {
            for c in text.chars().map(|c| if c == '_' { ' ' } else { c }) {
                let Some(&(code, level)) = table.get(&c) else { return Err(format!("can't type {c:?}")) };
                if level == 1 {
                    user.key(KeyCode::KEY_LEFTSHIFT, 1);
                }
                user.key(KeyCode::new(code), 1);
                pause(tap);
                user.key(KeyCode::new(code), 0);
                if level == 1 {
                    user.key(KeyCode::KEY_LEFTSHIFT, 0);
                }
                pause(tap);
            }
        } else if let Some(n) = step.strip_prefix('w').and_then(|n| n.parse::<i32>().ok()) {
            let _ = user.mouse.emit(&[
                InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_WHEEL.0, n),
                InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_WHEEL_HI_RES.0, n * 120),
            ]);
            pause(tap);
        } else if let Some(n) = step.strip_prefix('s').and_then(|n| n.parse::<u64>().ok()) {
            pause(n);
        } else if let Some(s) = step.strip_prefix('m') {
            let (x, y) = xy(s)?;
            let _ = user.mouse.emit(&[
                InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_X.0, x as i32),
                InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_Y.0, y as i32),
            ]);
            pause(tap);
        } else if let Some(s) = step.strip_prefix('a') {
            let (x, y) = xy(s)?;
            let _ = user.tablet.emit(&[
                InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_X.0, (x * 32767.0).round() as i32),
                InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_Y.0, (y * 32767.0).round() as i32),
            ]);
            pause(tap);
        } else if step == "click" || step == "rclick" {
            let b = if step == "click" { KeyCode::BTN_LEFT } else { KeyCode::BTN_RIGHT };
            user.button(b, 1);
            pause(tap);
            user.button(b, 0);
            pause(tap);
        } else {
            let (name, down, up) = match (step.strip_prefix('+'), step.strip_prefix('-')) {
                (Some(n), _) => (n, true, false),
                (_, Some(n)) => (n, false, true),
                _ => (step, true, true),
            };
            if let Some(b) = button_of(name) {
                user.button(b, down as i32);
            } else {
                let code = KeyCode::from_str(name).map_err(|_| format!("unknown step {step:?}"))?;
                if down {
                    user.key(code, 1);
                }
                if down && up {
                    pause(tap);
                }
                if up {
                    user.key(code, 0);
                }
            }
            pause(tap);
        }
    }
    Ok(())
}
