//! Takes every keyboard from the kernel (evdev), and passes the keys on through one of its own (uinput). The desktop only ever
//! sees that one, so this works the same on all desktops. Mice are left alone, unless one of their buttons could be a hotkey.
//!
//! It ends with Umodo, and the keyboards are free again at once. Should its loop hang, a watchdog ends it.

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventSummary, EventType, InputEvent, KeyCode, RelativeAxisCode};
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::{DirEntryExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use umodo_keys::{AXIS, From, PLACE, To, WHEEL, WHEEL_ASIDE};

const KEYBOARD: &str = "Umodo keyboard";
const MOUSE: &str = "Umodo mouse";

/// If Umodo says nothing for this long, the key goes on.
const PATIENCE: Duration = Duration::from_millis(250);

/// `ioctl` that takes a device for ourselves, or gives it back.
const GRAB: libc::c_ulong = 0x4004_4590;

const POLICY: &str = "/usr/share/polkit-1/actions/app.umodo.keys.policy";

#[derive(Clone, Debug)]
enum Item {
    Key(u16, i32),
    Move(Vec<(u16, i32)>),
    /// An axis, its steps, and its fine steps.
    Wheel(u16, i32, i32),
}

enum Happened {
    Plugged,
    Taken(Vec<Item>),
    Seen(Vec<Item>),
    Umodo(To),
    Gone,
}

fn is_ours(d: &Device) -> bool {
    matches!(d.name(), Some(KEYBOARD | MOUSE))
}

fn is_keyboard(d: &Device) -> bool {
    !is_ours(d) && d.supported_keys().is_some_and(|k| k.contains(KeyCode::KEY_A) && k.contains(KeyCode::KEY_SPACE) && k.contains(KeyCode::KEY_ENTER))
}

fn has_buttons(d: &Device) -> bool {
    !is_ours(d) && d.supported_keys().is_some_and(|k| k.contains(KeyCode::BTN_LEFT))
}

/// Touchpads and tablets can't be passed on.
fn is_mouse(d: &Device) -> bool {
    has_buttons(d) && d.supported_relative_axes().is_some_and(|a| a.contains(RelativeAxisCode::REL_X)) && d.supported_absolute_axes().is_none_or(|a| a.iter().next().is_none())
}

/// What happened in one moment, in parts that can be passed on one by one.
fn items(events: &[InputEvent]) -> Vec<Item> {
    let mut out = vec![];
    let mut moved = vec![];
    let mut wheels = [(8u16, 0, 0), (6, 0, 0)];
    for e in events {
        match e.destructure() {
            EventSummary::Key(_, k, v) => out.push(Item::Key(k.code(), v)),
            EventSummary::RelativeAxis(_, a, v) => match a.0 {
                8 => wheels[0].1 += v,
                6 => wheels[1].1 += v,
                0x0B => wheels[0].2 += v,
                0x0C => wheels[1].2 += v,
                a => moved.push((a, v)),
            },
            _ => {}
        }
    }
    if !moved.is_empty() {
        out.insert(0, Item::Move(moved));
    }
    out.extend(wheels.into_iter().filter(|w| (w.1, w.2) != (0, 0)).map(|w| Item::Wheel(w.0, w.1, w.2)));
    out
}

/// The mice that can be taken, and whether they are.
#[derive(Default)]
struct Mice {
    all: Mutex<Vec<RawFd>>,
    taken: std::sync::atomic::AtomicBool,
}

impl Mice {
    fn take(&self, on: bool) {
        self.taken.store(on, Ordering::SeqCst);
        for fd in self.all.lock().unwrap().iter() {
            unsafe { libc::ioctl(*fd, GRAB as _, on as libc::c_int) };
        }
    }
}

/// Reads one device until it goes away. A keyboard is taken once no key is down: the desktop would never hear of its going up.
fn read(mut d: Device, tx: mpsc::Sender<Happened>, count: Arc<AtomicU64>, mice: Arc<Mice>) {
    let (keyboard, mouse) = (is_keyboard(&d), is_mouse(&d));
    if keyboard {
        let t = Instant::now();
        while d.get_key_state().is_ok_and(|k| k.iter().next().is_some()) && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Err(e) = d.grab() {
            eprintln!("{} can't be taken: {e}", d.name().unwrap_or("?"));
            return;
        }
        count.fetch_add(1, Ordering::SeqCst);
    }
    let fd = d.as_raw_fd();
    if mouse && !keyboard {
        let mut l = mice.all.lock().unwrap();
        l.push(fd);
        if mice.taken.load(Ordering::SeqCst) {
            unsafe { libc::ioctl(fd, GRAB as _, 1 as libc::c_int) };
        }
    }
    let mut part: Vec<InputEvent> = vec![];
    while let Ok(events) = d.fetch_events() {
        let mut out = vec![];
        for e in events {
            if e.event_type() == EventType::SYNCHRONIZATION {
                out.extend(items(&std::mem::take(&mut part)));
            } else {
                part.push(e);
            }
        }
        out.extend(items(&std::mem::take(&mut part)));
        let taken = keyboard || mouse && mice.taken.load(Ordering::SeqCst);
        if !taken {
            out.retain(|i| !matches!(i, Item::Move(_)));
        }
        if !out.is_empty() && tx.send(if taken { Happened::Taken(out) } else { Happened::Seen(out) }).is_err() {
            return;
        }
    }
    if keyboard {
        count.fetch_sub(1, Ordering::SeqCst);
    }
    mice.all.lock().unwrap().retain(|f| *f != fd);
}

/// Looks for keyboards and mice that aren't known yet. A new one often gets the name of the one that was unplugged, but not
/// its number.
fn find(known: &mut HashSet<(PathBuf, u64)>, tx: &mpsc::Sender<Happened>, count: &Arc<AtomicU64>, mice: &Arc<Mice>) {
    let files = std::fs::read_dir("/dev/input").into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("event"));
    let now: HashSet<(PathBuf, u64)> = files.map(|e| (e.path(), e.ino())).collect();
    known.retain(|p| now.contains(p));
    for p in &now {
        if known.contains(p) {
            continue;
        }
        let Ok(d) = Device::open(&p.0) else { continue };
        known.insert(p.clone());
        if is_keyboard(&d) || has_buttons(&d) {
            let (tx, count, mice) = (tx.clone(), count.clone(), mice.clone());
            std::thread::spawn(move || read(d, tx, count, mice));
        }
    }
}

/// Tells whenever something is plugged in.
fn listen_for_new(tx: mpsc::Sender<Happened>) {
    std::thread::spawn(move || {
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
        let ok = unsafe { libc::inotify_add_watch(fd, c"/dev/input".as_ptr(), libc::IN_CREATE | libc::IN_ATTRIB) } >= 0;
        let mut room = [0u8; 4096];
        while ok && unsafe { libc::read(fd, room.as_mut_ptr().cast(), room.len()) } > 0 && tx.send(Happened::Plugged).is_ok() {}
    });
}

/// The devices of its own, which the desktop sees.
struct Out {
    keyboard: VirtualDevice,
    mouse: VirtualDevice,
    down: BTreeSet<u16>,
}

impl Out {
    fn new() -> Result<Out, String> {
        let no = |e: std::io::Error| format!("no keyboard of its own (/dev/uinput): {e}");
        // All keys, but no buttons: the desktop would take it for a joystick.
        let keys: AttributeSet<KeyCode> = (1..=0xFF).chain(0x160..=0x21F).chain(0x224..=0x2BF).map(KeyCode::new).collect();
        let buttons: AttributeSet<KeyCode> = (0x110..=0x117).map(KeyCode::new).collect();
        let axes: AttributeSet<RelativeAxisCode> = [0, 1, 6, 8, 0x0B, 0x0C].into_iter().map(RelativeAxisCode).collect();
        let keyboard = VirtualDevice::builder().and_then(|b| b.name(KEYBOARD).with_keys(&keys)).and_then(|b| b.build()).map_err(no)?;
        let mouse = VirtualDevice::builder().and_then(|b| b.name(MOUSE).with_keys(&buttons)).and_then(|b| b.with_relative_axes(&axes)).and_then(|b| b.build()).map_err(no)?;
        // The desktop needs a moment to notice them; until then keys would be lost.
        std::thread::sleep(Duration::from_millis(400));
        Ok(Out { keyboard, mouse, down: BTreeSet::new() })
    }

    fn key(&mut self, code: u16, value: i32) {
        if code >= AXIS {
            let a = code - AXIS;
            return self.pass(&Item::Wheel(a, value, value * 120));
        }
        if value == 0 { self.down.remove(&code); } else { self.down.insert(code); }
        let to = if (0x110..=0x117).contains(&code) { &mut self.mouse } else { &mut self.keyboard };
        let _ = to.emit(&[InputEvent::new(EventType::KEY.0, code, value)]);
    }

    fn pass(&mut self, i: &Item) {
        let rel = |a: u16, v: i32| InputEvent::new(EventType::RELATIVE.0, a, v);
        let _ = match i {
            Item::Key(c, v) => return self.key(*c, *v),
            Item::Move(l) => self.mouse.emit(&l.iter().map(|(a, v)| rel(*a, *v)).collect::<Vec<_>>()),
            Item::Wheel(a, steps, fine) => {
                let l = [rel(if *a == 8 { 0x0B } else { 0x0C }, *fine), rel(*a, *steps)];
                self.mouse.emit(&l[..if *steps == 0 { 1 } else { 2 }])
            }
        };
    }

    fn all(&mut self, l: &[(u16, i32)], alive: &AtomicU64) {
        for (n, (code, value)) in l.iter().enumerate() {
            self.key(*code, *value);
            // Programs lose keys that come too fast.
            if *value == 0 && l.len() > 8 && n + 1 < l.len() {
                alive.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_micros(700));
            }
        }
    }
}

/// Who asked for this program, if somebody else than the administrator did.
fn asker() -> Option<u32> {
    ["PKEXEC_UID", "SUDO_UID"].iter().find_map(|v| std::env::var(v).ok()?.parse().ok())
}

pub fn run(socket: &str) -> Result<(), String> {
    let stream = UnixStream::connect(socket).map_err(|e| format!("{socket}: {e}"))?;
    let mut who = libc::ucred { pid: 0, uid: u32::MAX, gid: 0 };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut who as *mut libc::ucred).cast(), &mut size) };
    // Nobody gets to read the keys of somebody else.
    if asker().is_some_and(|u| u != who.uid) {
        return Err(format!("{socket} belongs to somebody else (user {})", who.uid));
    }
    let lines = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?).lines();
    let mut stream = stream;
    let mut say = move |m: From| {
        let mut line = serde_json::to_vec(&m).expect("a line");
        line.push(b'\n');
        let _ = stream.write_all(&line);
    };
    let mut out = Out::new()?;
    let alive = Arc::new(AtomicU64::new(0));
    let (tx, rx) = mpsc::channel();
    let (count, mice) = (Arc::new(AtomicU64::new(0)), Arc::new(Mice::default()));
    let mut known = HashSet::new();
    listen_for_new(tx.clone());
    find(&mut known, &tx, &count, &mice);
    let umodo = tx.clone();
    std::thread::spawn(move || {
        for m in lines.map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()) {
            if umodo.send(Happened::Umodo(m)).is_err() {
                return;
            }
        }
        let _ = umodo.send(Happened::Gone);
    });
    // The loop shows that it is alive; if it stops, the keyboards must be freed.
    let seen = alive.clone();
    std::thread::spawn(move || {
        let mut last = u64::MAX;
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let now = seen.load(Ordering::Relaxed);
            if now == last {
                eprintln!("umodo-keys: its loop hangs, so it ends");
                std::process::exit(2);
            }
            last = now;
        }
    });
    let t = Instant::now();
    while count.load(Ordering::SeqCst) == 0 && t.elapsed() < Duration::from_secs(6) {
        std::thread::sleep(Duration::from_millis(5));
        alive.fetch_add(1, Ordering::Relaxed);
    }
    say(From::Ready { keyboards: count.load(Ordering::SeqCst) as usize });

    let mut queue: VecDeque<Item> = VecDeque::new();
    // The one that Umodo was asked about.
    let mut asked: Option<(Instant, Item)> = None;
    let mut number = 0u32;
    let mut want = false;
    let mut late = 0;
    loop {
        alive.fetch_add(1, Ordering::Relaxed);
        let limit = asked.as_ref().map_or(Duration::from_millis(500), |a| PATIENCE.saturating_sub(a.0.elapsed()));
        match rx.recv_timeout(limit) {
            Ok(Happened::Taken(l)) => queue.extend(l),
            Ok(Happened::Seen(l)) => {
                for i in l {
                    match i {
                        Item::Key(code, value) => say(From::Seen { code, value }),
                        Item::Wheel(a, value, _) if value != 0 => say(From::Seen { code: AXIS + a, value }),
                        _ => {}
                    }
                }
            }
            Ok(Happened::Plugged) => {
                // Its rights are set a moment after its file is there.
                std::thread::sleep(Duration::from_millis(30));
                find(&mut known, &tx, &count, &mice);
            }
            Ok(Happened::Umodo(m)) => match m {
                // One that comes too late is about a key that went on already.
                To::Answer { n, pass, first } => {
                    if let Some((_, i)) = asked.take_if(|_| n == number) {
                        late = 0;
                        out.all(&first, &alive);
                        if pass {
                            out.pass(&i);
                        }
                    }
                }
                To::Send(l) => out.all(&l, &alive),
                To::Mice(on) => want = on,
            },
            Ok(Happened::Gone) => return Ok(()),
            Err(_) => {}
        }
        if asked.as_ref().is_some_and(|a| a.0.elapsed() >= PATIENCE) {
            let (_, i) = asked.take().unwrap();
            out.pass(&i);
            eprintln!("umodo-keys: Umodo took too long to say what a key does, so it went on");
            late += 1;
            if late > 20 {
                return Err("Umodo doesn't answer any more".into());
            }
        }
        // Not while a button is held: the desktop would never hear of its going up.
        if want != mice.taken.load(Ordering::Relaxed) && !out.down.iter().any(|c| (0x110..=0x117).contains(c)) && !held(&mice) {
            mice.take(want);
        }
        while asked.is_none() {
            let Some(i) = queue.pop_front() else { break };
            number = number.wrapping_add(1);
            match i {
                Item::Key(code, value) => say(From::Key { n: number, code, value }),
                Item::Wheel(a, value, _) if value != 0 => say(From::Key { n: number, code: AXIS + a, value }),
                _ => {
                    out.pass(&i);
                    continue;
                }
            }
            asked = Some((Instant::now(), i));
        }
    }
}

/// Whether a button of a mouse is down.
fn held(mice: &Mice) -> bool {
    // EVIOCGKEY for the first 0x120 keys.
    let mut keys = [0u8; 0x24];
    let code = 0x8000_4518u32 | (keys.len() as u32) << 16;
    mice.all.lock().unwrap().iter().any(|fd| unsafe { libc::ioctl(*fd, code as _, keys.as_mut_ptr()) } >= 0 && keys[0x22] != 0)
}

pub fn install() -> Result<(), String> {
    let say = |what: &str, e: std::io::Error| format!("{what}: {e}");
    let me = std::env::current_exe().map_err(|e| say("its own file", e))?;
    let to = PathBuf::from(PLACE);
    let dir = to.parent().expect("a folder");
    std::fs::create_dir_all(dir).map_err(|e| say(PLACE, e))?;
    let half = to.with_extension("new");
    std::fs::copy(&me, &half).map_err(|e| say(PLACE, e))?;
    std::fs::set_permissions(&half, std::fs::Permissions::from_mode(0o755)).map_err(|e| say(PLACE, e))?;
    std::fs::rename(&half, &to).map_err(|e| say(PLACE, e))?;
    let policy = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE policyconfig PUBLIC "-//freedesktop//DTD PolicyKit Policy Configuration 1.0//EN" "http://www.freedesktop.org/standards/PolicyKit/1/policyconfig.dtd">
<policyconfig>
  <vendor>Umodo</vendor>
  <action id="app.umodo.keys">
    <description>Hotkeys of Umodo</description>
    <message>Umodo listens to the keyboard for its hotkeys</message>
    <defaults><allow_any>no</allow_any><allow_inactive>no</allow_inactive><allow_active>yes</allow_active></defaults>
    <annotate key="org.freedesktop.policykit.exec.path">{PLACE}</annotate>
  </action>
</policyconfig>
"#
    );
    std::fs::write(POLICY, policy).map_err(|e| say(POLICY, e))
}

pub fn remove() -> Result<(), String> {
    for f in [PLACE, POLICY] {
        match std::fs::remove_file(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{f}: {e}")),
            _ => {}
        }
    }
    let _ = std::fs::remove_dir("/usr/local/libexec/umodo");
    Ok(())
}

const _: () = assert!(WHEEL == AXIS + 8 && WHEEL_ASIDE == AXIS + 6);
