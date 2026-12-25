//! The Linux side of the daemon, on Wayland. Three parts give what one hook
//! and one window give on Windows:
//! - `keys`: the keyboard helper, run by the administrator: hotkeys, and
//!   typing text;
//! - `kwin` or `gnome`: the desktop's own word on where the pointer is and
//!   which window is active;
//! - `layer`: a window above all others that never takes the focus. GNOME
//!   has no such windows; there `gnome` shows the pictures.
//!
//! Everything comes together on one thread, in `run`.

mod gnome;
pub mod keys;
mod kwin;
mod layer;

use crate::draw::Picture;
use crate::hotkey::{Key, Trigger};
use crate::parts::place_in;
pub use crate::parts::{Event, HookMsg, PopupEvent, WindowInfo};
use keys::{FromHelper, ToHelper};
use serde::Deserialize;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// What the desktop answers when it is asked.
#[derive(Clone, Debug, Deserialize)]
struct Look {
    pointer: [i32; 2],
    /// The screen's area without its panels: left, top, right, bottom.
    area: [i32; 4],
    /// Which of the keyboard's layouts is on.
    #[serde(default)]
    layout: u32,
    window: Option<Window>,
}

#[derive(Clone, Debug, Deserialize)]
struct Window {
    title: String,
    class: String,
    pid: i64,
    rect: [i32; 4],
}

enum Desktop {
    Kwin(kwin::Kwin),
    Gnome(gnome::Gnome),
}

impl Desktop {
    fn look(&mut self) -> Option<Look> {
        match self {
            Desktop::Kwin(k) => k.look(),
            Desktop::Gnome(g) => g.look(),
        }
        .map_err(|e| eprintln!("the desktop doesn't answer: {e}"))
        .ok()
    }
}

/// The pointer over the menu, in points from its corner.
#[derive(Clone, Copy, Debug)]
enum Pointer {
    Move(f32, f32),
    Click(f32, f32),
    Out,
}

/// From other threads to the loop.
enum In {
    Helper(FromHelper),
    HelperGone,
    Pointer(Pointer),
    Wake,
}

/// Everything that the loop's thread holds.
struct Here {
    desktop: Desktop,
    wayland: layer::Wayland,
    rx: mpsc::Receiver<In>,
    helper: Option<UnixStream>,
    look: Option<(Instant, Look)>,
    fired: Option<Instant>,
    /// The open menu: its items in pixels of the picture, and pixels per point.
    items: Vec<[f32; 4]>,
    scale: i32,
    hover: Option<usize>,
    inside: bool,
}

thread_local! {
    static HERE: RefCell<Option<Here>> = const { RefCell::new(None) };
}

/// Other threads put what they have into the channel and ring the bell, on
/// which the loop waits together with the Wayland connection.
static DOOR: OnceLock<(Mutex<mpsc::Sender<In>>, RawFd)> = OnceLock::new();

/// With UMODO_TIMES set, says how long the parts take.
fn note(what: &str, t: Instant) {
    if std::env::var_os("UMODO_TIMES").is_some() {
        eprintln!("  {what}: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    }
}

fn tell(m: In) {
    if let Some((tx, bell)) = DOOR.get() {
        let _ = tx.lock().unwrap().send(m);
        unsafe { libc::write(*bell, (&1u64 as *const u64).cast(), 8) };
    }
}

fn with<R>(f: impl FnOnce(&mut Here) -> R) -> Option<R> {
    HERE.with(|h| h.borrow_mut().as_mut().map(f))
}

fn connect() -> Result<(), String> {
    if HERE.with(|h| h.borrow().is_some()) {
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    let bell = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
    DOOR.set((Mutex::new(tx), bell)).map_err(|_| "the daemon's loop runs on one thread only")?;
    let wayland = layer::Wayland::connect()?;
    let desktop = if std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().contains("GNOME") { Desktop::Gnome(gnome::Gnome::connect()?) } else { Desktop::Kwin(kwin::Kwin::connect()?) };
    if matches!(desktop, Desktop::Kwin(_)) && !wayland.has_layers() {
        return Err("this desktop has no layer shell, so a menu can't stay above its windows".into());
    }
    HERE.with(|h| *h.borrow_mut() = Some(Here { desktop, wayland, rx, helper: None, look: None, fired: None, items: Vec::new(), scale: 1, hover: None, inside: false }));
    Ok(())
}

/// Wayland tells a program its scale by itself.
pub fn dpi_aware() {}

/// There is one loop, so its thread needs no number.
pub fn thread_id() -> u32 {
    0
}

/// Wakes the loop.
pub fn wake(_thread: u32) {
    tell(In::Wake);
}

// ----- the active window and the pointer -----------------------------------------------

fn look(h: &mut Here) -> Option<Look> {
    let t = Instant::now();
    let l = h.desktop.look()?;
    note("the desktop's answer", t);
    h.look = Some((Instant::now(), l.clone()));
    Some(l)
}

/// What was asked a moment ago still holds: the pointer and the window come in one answer.
fn lately(h: &mut Here) -> Option<Look> {
    match &h.look {
        Some((at, l)) if at.elapsed() < Duration::from_millis(200) => Some(l.clone()),
        _ => look(h),
    }
}

/// The window the user is working in.
pub fn active_window() -> Option<WindowInfo> {
    let w = with(look)??.window?;
    let path = std::fs::read_link(format!("/proc/{}/exe", w.pid)).ok();
    let exe = path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
    Some(WindowInfo { hwnd: 0, title: w.title, class: w.class, pid: w.pid.max(0) as u32, exe, path: path.map(|p| p.to_string_lossy().into_owned()), rect: w.rect })
}

pub fn cursor() -> (i32, i32) {
    with(lately).flatten().map_or((0, 0), |l| (l.pointer[0], l.pointer[1]))
}

/// Pixels per point on the screen at this point.
pub fn scale_at(p: (i32, i32)) -> f32 {
    with(|h| {
        h.scale = h.wayland.scale_at(p);
        h.scale as f32
    })
    .unwrap_or(1.0)
}

/// Where to put a menu picture so that the menu's corner sits at the point,
/// kept inside the work area of that screen.
pub fn place(pic: &Picture, p: (i32, i32)) -> (i32, i32) {
    let (area, scale) = with(|h| (lately(h).map(|l| l.area), h.scale as f32)).unwrap_or((None, 1.0));
    place_in(area.unwrap_or([0, 0, i32::MAX / 2, i32::MAX / 2]), pic.panel.map(|v| (v / scale) as i32), p)
}

// ----- the keyboard helper -------------------------------------------------------------

fn say(h: &mut Here, m: &ToHelper) {
    let mut line = serde_json::to_vec(m).expect("a line");
    line.push(b'\n');
    if h.helper.as_mut().is_some_and(|s| s.write_all(&line).is_err()) {
        h.helper = None;
    }
}

/// The hotkeys. The helper that listens for them ends when this is dropped.
pub struct Hooks {
    helper: Child,
    socket: PathBuf,
}

impl Hooks {
    /// Starts the helper as the administrator. The desktop asks for the
    /// password (`pkexec`); an installed Umodo has it running as a system
    /// service instead. `UMODO_KEYS_START` names another way, as "sudo -n".
    pub fn install(triggers: Vec<Trigger>, _accept_injected: bool) -> Result<Hooks, String> {
        connect()?;
        let err = |e: std::io::Error| format!("the keyboard helper: {e}");
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).ok_or("XDG_RUNTIME_DIR isn't set")?;
        let socket = dir.join("umodo-keys.sock");
        let _ = std::fs::remove_file(&socket);
        let door = UnixListener::bind(&socket).map_err(err)?;
        door.set_nonblocking(true).map_err(err)?;
        let start = std::env::var("UMODO_KEYS_START").unwrap_or_else(|_| "pkexec".into());
        let mut words = start.split_whitespace();
        let mut command = Command::new(words.next().ok_or("UMODO_KEYS_START is empty")?);
        let mut helper = command.args(words).arg(std::env::current_exe().map_err(err)?).arg("--keys").arg(&socket).spawn().map_err(err)?;
        // The password dialog may take a while.
        let until = Instant::now() + Duration::from_secs(90);
        let stream = loop {
            match door.accept() {
                Ok((s, _)) => break s,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(err(e)),
            }
            if let Some(status) = helper.try_wait().map_err(err)? {
                return Err(format!("the keyboard helper didn't start ({status})"));
            }
            if Instant::now() > until {
                let _ = helper.kill();
                return Err("the keyboard helper never came".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        // Only the administrator's helper may tell this program what was typed.
        let mut who = libc::ucred { pid: 0, uid: u32::MAX, gid: 0 };
        let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut who as *mut libc::ucred).cast(), &mut size) };
        if who.uid != 0 {
            return Err(format!("somebody else (user {}) answered as the keyboard helper", who.uid));
        }
        stream.set_nonblocking(false).map_err(err)?;
        let mut lines = BufReader::new(stream.try_clone().map_err(err)?).lines();
        with(|h| {
            h.helper = Some(stream);
            let keymap = h.wayland.keymap().unwrap_or_default();
            say(h, &ToHelper::Setup { triggers, keymap });
        });
        match lines.next().and_then(Result::ok).and_then(|l| serde_json::from_str(&l).ok()) {
            Some(FromHelper::Ready { keyboards: 0 }) => eprintln!("the keyboard helper found no keyboard yet"),
            Some(FromHelper::Ready { .. }) => {}
            other => return Err(format!("the keyboard helper isn't ready: {other:?}")),
        }
        std::thread::spawn(move || {
            for m in lines.map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()) {
                tell(In::Helper(m));
            }
            tell(In::HelperGone);
        });
        Ok(Hooks { helper, socket })
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // Without the daemon the helper ends by itself.
        with(|h| {
            if let Some(s) = h.helper.take() {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
        });
        let _ = self.helper.wait();
        let _ = std::fs::remove_file(&self.socket);
        // Closed here: a D-Bus connection can't be closed while the thread itself ends.
        drop(HERE.with(|h| h.borrow_mut().take()));
    }
}

/// Tells the helper that a menu is open, and which keys it takes.
pub fn menu_opened(keys: impl IntoIterator<Item = Key>, _rect: [i32; 4]) {
    let keys = keys.into_iter().map(|k| k.0).collect();
    with(|h| say(h, &ToHelper::MenuOpened { keys }));
}

pub fn menu_closed() {
    with(|h| say(h, &ToHelper::MenuClosed));
}

/// The helper sends a prefix key's own job by itself.
pub fn take_sends() -> Vec<(Key, bool)> {
    Vec::new()
}

/// Sends keys going down (true) or up, as if typed.
pub fn send_keys(keys: &[(Key, bool)], _ours: bool) -> u32 {
    let list = keys.iter().map(|(k, d)| (k.0, *d)).collect();
    with(|h| say(h, &ToHelper::Send { keys: list }));
    keys.len() as u32
}

/// Types text into the window that has the keyboard, in the layout that is on.
pub fn send_text(text: &str) -> u32 {
    with(|h| {
        let layout = lately(h).map_or(0, |l| l.layout);
        say(h, &ToHelper::Type { text: text.to_string(), layout });
    });
    text.chars().count() as u32
}

/// When the last hotkey's key reached the kernel.
pub fn fired_at() -> Option<Instant> {
    with(|h| h.fired).flatten()
}

// ----- the menu window -----------------------------------------------------------------

/// A window for menus: always on top, never the active window.
pub struct Popup {
    at: (i32, i32),
    size: (i32, i32),
}

impl Popup {
    pub fn new() -> Result<Popup, String> {
        connect()?;
        Ok(Popup { at: (0, 0), size: (0, 0) })
    }

    /// Shows the picture with its top left corner at `at`, or draws it again
    /// where it is. Comes back when it is on the screen.
    pub fn show(&mut self, pic: &Picture, at: (i32, i32)) {
        with(|h| {
            let t = Instant::now();
            h.items = pic.items.clone();
            let shown = match &mut h.desktop {
                Desktop::Gnome(g) => g.show(pic, at, h.scale),
                Desktop::Kwin(_) => h.wayland.show(&pic.pixels, (pic.width, pic.height), at, h.scale),
            };
            if let Err(e) = shown {
                eprintln!("the menu can't be shown: {e}");
            }
            note("showing the picture", t);
            self.at = at;
            self.size = (pic.width / h.scale, pic.height / h.scale);
        });
    }

    pub fn hide(&mut self) {
        with(|h| {
            match &mut h.desktop {
                Desktop::Gnome(g) => g.hide(),
                Desktop::Kwin(_) => h.wayland.hide(),
            }
            h.items.clear();
            (h.hover, h.inside) = (None, false);
        });
        self.size = (0, 0);
    }

    pub fn visible(&self) -> bool {
        self.size != (0, 0)
    }

    /// Left, top, right, bottom on the screen.
    pub fn rect(&self) -> [i32; 4] {
        [self.at.0, self.at.1, self.at.0 + self.size.0, self.at.1 + self.size.1]
    }
}

// ----- the loop ------------------------------------------------------------------------

/// What one message means for the loop.
fn event(h: &mut Here, m: In) -> Option<Event> {
    let item = |h: &Here, x: f32, y: f32| {
        let (x, y) = (x * h.scale as f32, y * h.scale as f32);
        h.items.iter().position(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
    };
    Some(match m {
        In::Wake => Event::Hook(HookMsg::Wake),
        In::HelperGone => {
            eprintln!("the keyboard helper has ended: no hotkeys until the daemon starts again");
            return None;
        }
        In::Helper(FromHelper::Hotkey { index, at }) => {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64);
            h.fired = Instant::now().checked_sub(Duration::from_micros(now.saturating_sub(at)));
            h.fired.inspect(|t| note("the key's way to the daemon", *t));
            Event::Hook(HookMsg::Hotkey(index))
        }
        In::Helper(FromHelper::MenuKey { key, shift, repeat }) => Event::Hook(HookMsg::MenuKey { key: Key(key), shift, repeat }),
        In::Helper(FromHelper::MenuClose) => Event::Hook(HookMsg::MenuClose),
        In::Helper(FromHelper::Click) if !h.inside => Event::Hook(HookMsg::MenuClose),
        In::Helper(FromHelper::Missing { text }) => {
            eprintln!("this keyboard layout can't type {text:?}");
            return None;
        }
        In::Helper(_) => return None,
        In::Pointer(Pointer::Click(x, y)) => Event::Popup(PopupEvent::Choose(item(h, x, y)?)),
        In::Pointer(p) => {
            let now = if let Pointer::Move(x, y) = p { item(h, x, y) } else { None };
            h.inside = matches!(p, Pointer::Move(..));
            if now == h.hover {
                return None;
            }
            h.hover = now;
            Event::Popup(PopupEvent::Hover(now))
        }
    })
}

/// The next thing for the loop, if there is one already.
fn next(h: &mut Here) -> Option<Event> {
    loop {
        h.wayland.dispatch();
        let m = h.wayland.take_pointer().map(In::Pointer).or_else(|| h.rx.try_recv().ok())?;
        if let Some(e) = event(h, m) {
            return Some(e);
        }
    }
}

/// The loop: runs until `f` returns false.
pub fn run(mut f: impl FnMut(Event) -> bool) {
    let bell = DOOR.get().expect("connected").1;
    loop {
        while let Some(e) = with(next).flatten() {
            let on = f(e);
            if matches!(e, Event::Hook(HookMsg::Hotkey(_))) {
                with(|h| say(h, &ToHelper::Answered));
            }
            if !on {
                return;
            }
        }
        with(|h| h.wayland.wait(bell));
        let mut n = 0u64;
        unsafe { libc::read(bell, (&mut n as *mut u64).cast(), 8) };
    }
}
