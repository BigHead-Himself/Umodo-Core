//! Linux, on Wayland. What one hook and one window do on Windows takes four parts here:
//! - `keyboard`: the helper `umodo-keys`, which the administrator lets have the keys, and typing with it;
//! - `kwin` or `gnome`: the desktop's own word on windows, the pointer and the layout of the keyboard;
//! - `menus`: pictures above all windows that never take the focus. GNOME has no such windows; there its extension shows them;
//! - `clip`: the clipboard, and since when nobody has touched anything.

mod clip;
mod gnome;
mod icons;
mod keyboard;
mod kwin;
mod menus;
pub mod setup;
mod tray;

use super::hot;
use crate::core::Core;
use crate::sys::{Clip, Screen, Sys, Window};
use bindcore::Code;
use egui::ColorImage;
use serde::Deserialize;
use std::collections::HashMap;
use std::os::fd::RawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

/// A window as a desktop describes it.
#[derive(Clone, Debug, Default, Deserialize)]
struct Told {
    id: String,
    title: String,
    class: String,
    #[serde(default)]
    pid: i64,
    rect: [i32; 4],
    #[serde(default)]
    minimized: bool,
}

/// What a desktop answers when it is asked how things are.
#[derive(Clone, Debug, Default, Deserialize)]
struct Look {
    pointer: [i32; 2],
    /// The screen's area without its panels: left, top, right, bottom.
    area: [i32; 4],
    /// Which of the keyboard's layouts is on.
    #[serde(default)]
    layout: u32,
    window: Option<Told>,
}

/// What a desktop does for its programs. Each has a way of its own.
trait Desk: Send + Sync {
    fn look(&self) -> Result<Look, String>;
    /// The one in front first.
    fn windows(&self) -> Result<Vec<Told>, String>;
    /// "focus", "close", "minimize", "maximize", "restore", "top", or a place: left, top, right, bottom.
    fn act(&self, id: &str, what: &str, place: [i32; 4]) -> Result<(), String>;
}

/// A desktop that Umodo doesn't know: everything that needs no word of it still works.
struct Unknown;

impl Desk for Unknown {
    fn look(&self) -> Result<Look, String> {
        Err("this desktop doesn't tell programs where the mouse is".into())
    }
    fn windows(&self) -> Result<Vec<Told>, String> {
        Ok(vec![])
    }
    fn act(&self, _: &str, _: &str, _: [i32; 4]) -> Result<(), String> {
        Err("Windows can't be moved on this desktop yet".into())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Kde,
    Gnome,
    Other,
}

/// A connection to everything, made when it is needed for the first time.
struct Here {
    desk: Box<dyn Desk>,
    keyboard: Mutex<keyboard::Keyboard>,
    look: Mutex<Option<(Instant, Look)>>,
    /// Screens with their scale, in points.
    screens: RwLock<Vec<([i32; 4], i32)>>,
    /// The desktops' names of windows are words; everywhere else they are numbers.
    names: Mutex<HashMap<i64, String>>,
}

static HERE: OnceLock<Result<Here, String>> = OnceLock::new();
/// Whoever is told when a window comes to the front.
static CORE: OnceLock<Arc<Core>> = OnceLock::new();

fn kind() -> Kind {
    let d = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
    if d.contains("GNOME") { Kind::Gnome } else if d.contains("KDE") { Kind::Kde } else { Kind::Other }
}

fn here() -> Option<&'static Here> {
    let h = HERE.get_or_init(|| {
        if std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return Err("Umodo needs a Wayland session for menus and hotkeys".into());
        }
        let kind = kind();
        let desk: Box<dyn Desk> = match kind {
            Kind::Kde => Box::new(kwin::Kwin::connect()?),
            Kind::Gnome => Box::new(gnome::Gnome::connect()?),
            Kind::Other => Box::new(Unknown),
        };
        let (map, screens) = menus::keymap_and_screens()?;
        Ok(Here { desk, keyboard: Mutex::new(keyboard::Keyboard::new(&map)?), look: Mutex::new(None), screens: RwLock::new(screens), names: Mutex::default() })
    });
    match h {
        Ok(h) => Some(h),
        Err(e) => {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| eprintln!("{e}"));
            None
        }
    }
}

/// The folder for what is only there until somebody logs out.
fn runtime() -> PathBuf {
    let d = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from).join("umodo");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Here {
    fn look(&self) -> Option<Look> {
        let l = self.desk.look().map_err(|e| eprintln!("the desktop doesn't answer: {e}")).ok()?;
        self.keyboard.lock().unwrap().layout = l.layout;
        *self.look.lock().unwrap() = Some((Instant::now(), l.clone()));
        Some(l)
    }

    /// What was asked a moment ago still holds: the pointer and the window come in one answer.
    fn lately(&self) -> Option<Look> {
        let l = self.look.lock().unwrap().clone();
        l.filter(|l| l.0.elapsed() < Duration::from_millis(100)).map(|l| l.1).or_else(|| self.look())
    }

    /// Pixels for each point on the screen at a point.
    fn scale_at(&self, x: i32, y: i32) -> i32 {
        let l = self.screens.read().unwrap();
        l.iter().find(|(r, _)| x >= r[0] && y >= r[1] && x < r[2] && y < r[3]).or(l.first()).map_or(1, |s| s.1.max(1))
    }

    /// Umodo reckons in pixels, Wayland in points.
    fn px(&self, r: [i32; 4]) -> [i32; 4] {
        let s = self.scale_at((r[0] + r[2]) / 2, (r[1] + r[3]) / 2);
        r.map(|v| v * s)
    }

    fn window(&self, w: Told) -> Window {
        // The same word gives the same number.
        let id = w.id.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3)) as i64 & i64::MAX;
        self.names.lock().unwrap().insert(id, w.id);
        let path = std::fs::read_link(format!("/proc/{}/exe", w.pid)).ok();
        let app = path.as_ref().and_then(|p| p.file_name()).map_or_else(|| w.class.clone(), |n| n.to_string_lossy().into_owned());
        Window { id, title: w.title, app, path: path.map_or(String::new(), |p| p.to_string_lossy().into_owned()), class: w.class, rect: self.px(w.rect), minimized: w.minimized, pid: w.pid.max(0) as u32 }
    }

    fn name(&self, id: i64) -> Result<String, String> {
        self.names.lock().unwrap().get(&id).cloned().ok_or("The window isn't there any more".into())
    }
}

/// The desktop says that another window is in front, or that it has another title.
fn in_front(w: Option<Told>) {
    if let (Some(core), Some(h), Some(w)) = (CORE.get(), here(), w) {
        hot::front(core, h.window(w));
    }
}

/// Rings for the thread with the menus.
struct Bell(OnceLock<RawFd>);
static BELL: Bell = Bell(OnceLock::new());

impl Bell {
    fn fd(&self) -> RawFd {
        *self.0.get_or_init(|| unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) })
    }
    fn ring(&self) {
        unsafe { libc::write(self.fd(), (&1u64 as *const u64).cast(), 8) };
    }
    fn hush(&self) {
        let mut n = 0u64;
        unsafe { libc::read(self.fd(), (&mut n as *mut u64).cast(), 8) };
    }
}

/// Waits until one of the files has something to read.
fn poll(fds: &[RawFd], limit: Option<Duration>) -> Vec<bool> {
    let mut p: Vec<libc::pollfd> = fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    let ms = limit.map_or(-1, |d| d.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32);
    unsafe { libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, ms) };
    p.iter().map(|p| p.revents != 0).collect()
}

/// Runs a program without waiting for it, and without leaving a dead one behind.
fn quietly(mut c: Command) -> Result<(), String> {
    let mut c = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || c.wait());
    Ok(())
}

pub struct Linux {
    clip: OnceLock<Option<clip::Clipboard>>,
    icons: icons::Icons,
    /// The sound that plays.
    plays: Mutex<Option<std::process::Child>>,
}

pub fn sys() -> Arc<dyn Sys> {
    Arc::new(Linux { clip: OnceLock::new(), icons: icons::Icons::default(), plays: Mutex::new(None) })
}

fn session() -> Result<zbus::blocking::Connection, String> {
    static BUS: OnceLock<Result<zbus::blocking::Connection, String>> = OnceLock::new();
    BUS.get_or_init(|| zbus::blocking::Connection::session().map_err(|e| format!("the session's D-Bus: {e}"))).clone()
}

/// KDE's taskbar remembers which icons there aren't, until it is told that there are others.
pub fn icons_changed() {
    if let Ok(c) = session() {
        let _ = c.emit_signal(None::<&str>, "/KIconLoader", "org.kde.KIconLoader", "iconChanged", &(0i32,));
    }
}

impl Linux {
    fn clipboard(&self) -> Option<&clip::Clipboard> {
        self.clip.get_or_init(|| clip::Clipboard::connect().map_err(|e| eprintln!("the clipboard: {e}")).ok()).as_ref()
    }
}

impl Sys for Linux {
    fn windows(&self) -> Vec<Window> {
        let Some(h) = here() else { return vec![] };
        h.desk.windows().map_err(|e| eprintln!("windows: {e}")).unwrap_or_default().into_iter().map(|w| h.window(w)).collect()
    }

    fn front(&self) -> Option<Window> {
        let h = here()?;
        Some(h.window(h.look()?.window?))
    }

    fn focus(&self, id: i64) -> Result<(), String> {
        self.arrange(id, "focus")
    }

    fn close(&self, id: i64) -> Result<(), String> {
        self.arrange(id, "close")
    }

    fn arrange(&self, id: i64, how: &str) -> Result<(), String> {
        let h = here().ok_or("There is no desktop here")?;
        let name = h.name(id)?;
        if matches!(how, "focus" | "close" | "minimize" | "maximize" | "restore" | "top") {
            return h.desk.act(&name, how, [0; 4]);
        }
        // A half or a quarter of the screen: "left", "up-right".
        let a = h.lately().ok_or("The desktop doesn't answer")?.area;
        let (w, t) = (a[2] - a[0], a[3] - a[1]);
        let [x, y, sw, sh] = crate::sys::share(how)?;
        let at = |from: i32, all: i32, v: f32| from + (all as f32 * v).round() as i32;
        h.desk.act(&name, "place", [at(a[0], w, x), at(a[1], t, y), at(a[0], w, x + sw), at(a[1], t, y + sh)])
    }

    fn icon(&self, path: &Path, size: u32) -> Option<ColorImage> {
        self.icons.of(path, size)
    }

    fn open(&self, path: &str) -> Result<(), String> {
        let mut c;
        if path.ends_with(".desktop") {
            c = Command::new("gio");
            c.arg("launch");
        } else {
            c = Command::new("xdg-open");
        }
        c.arg(path);
        quietly(c)
    }

    fn start(&self, program: &str, args: &str, admin: bool) -> Result<(), String> {
        let mut c = Command::new(if admin { "pkexec" } else { program });
        if admin {
            c.arg(program);
        }
        c.args(crate::sys::words(args));
        quietly(c)
    }

    fn shortcuts(&self, folder: &Path) {
        let data = std::env::var("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into());
        let home = std::env::var("HOME").unwrap_or_default();
        let find = |name: &str| data.split(':').map(str::to_string).chain([format!("{home}/.local/share"), "/var/lib/flatpak/exports/share".into(), "/var/lib/snapd/desktop".into()]).map(|d| Path::new(&d).join("applications").join(name)).find(|p| p.is_file());
        // What opens folders, pages, texts and pictures, and the desktops' own programs.
        let usual = ["inode/directory", "x-scheme-handler/https", "text/plain", "image/png", "x-scheme-handler/mailto"].iter().filter_map(|k| {
            let o = Command::new("xdg-mime").args(["query", "default", k]).output().ok()?;
            Some(String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty())
        });
        let own = ["org.kde.konsole.desktop", "org.gnome.Terminal.desktop", "org.gnome.Ptyxis.desktop", "org.gnome.Console.desktop", "org.kde.kcalc.desktop", "org.gnome.Calculator.desktop", "org.gnome.clocks.desktop", "systemsettings.desktop", "org.gnome.Settings.desktop", "org.kde.plasma-systemmonitor.desktop", "org.gnome.SystemMonitor.desktop"];
        for n in usual.chain(own.map(str::to_string)) {
            if let Some(p) = find(&n) {
                let _ = std::os::unix::fs::symlink(&p, folder.join(&n));
            }
        }
    }

    fn show(&self, path: &Path) -> Result<(), String> {
        let uri = clip::uri(path);
        let asked = session().and_then(|b| b.call_method(Some("org.freedesktop.FileManager1"), "/org/freedesktop/FileManager1", Some("org.freedesktop.FileManager1"), "ShowItems", &(vec![uri.as_str()], "")).map_err(|e| e.to_string()));
        asked.map(drop).or_else(|_| self.open(&path.parent().unwrap_or(path).to_string_lossy()))
    }

    fn trash(&self, path: &Path) -> Result<(), String> {
        // The desktops' own program knows about other disks too.
        let done = Command::new("gio").arg("trash").arg(path).output().is_ok_and(|o| o.status.success());
        if done { Ok(()) } else { trash(path) }
    }

    fn keys(&self, keys: &[(Code, bool)]) {
        keyboard::send(keys);
    }

    fn types(&self, text: &str, line: &[(Code, bool)]) {
        let missing = keyboard::types(text, line);
        if missing.is_empty() {
            return;
        }
        // This keyboard has no keys for some of it, so all of it goes by way of the clipboard.
        let before = self.clip();
        if self.copy(&Clip { secret: true, ..Clip::text(text) }).is_ok() {
            if let Ok(k) = crate::sys::strokes(self, "Ctrl+V") {
                self.keys(&k);
            }
            std::thread::sleep(Duration::from_millis(250));
            let _ = self.copy(&before.unwrap_or_default());
        }
    }

    fn clip(&self) -> Option<Clip> {
        self.clipboard()?.get()
    }

    fn copy(&self, c: &Clip) -> Result<(), String> {
        self.clipboard().ok_or("This desktop doesn't let programs have the clipboard")?.set(c)
    }

    fn copied(&self) -> u64 {
        self.clipboard().map_or(0, |c| c.count())
    }

    fn mouse(&self) -> (i32, i32) {
        here().and_then(|h| h.look().map(|l| (h, l.pointer))).map_or((0, 0), |(h, p)| {
            let s = h.scale_at(p[0], p[1]);
            (p[0] * s, p[1] * s)
        })
    }

    fn screen(&self, at: (i32, i32)) -> Screen {
        let Some(h) = here() else { return Screen { work: [0, 0, 1920, 1080], whole: [0, 0, 1920, 1080], scale: 1.0 } };
        let (r, s) = {
            let l = h.screens.read().unwrap();
            let px = |(r, s): &([i32; 4], i32)| (r.map(|v| v * s), *s);
            l.iter().map(px).find(|(r, _)| at.0 >= r[0] && at.1 >= r[1] && at.0 < r[2] && at.1 < r[3]).or(l.first().map(px)).unwrap_or(([0, 0, 1920, 1080], 1))
        };
        // The desktop only says what is free on the screen with the mouse.
        let free = h.lately().map(|l| l.area.map(|v| v * s)).filter(|a| a[0] >= r[0] && a[1] >= r[1] && a[2] <= r[2] && a[3] <= r[3] && a[2] > a[0]);
        Screen { work: free.unwrap_or(r), whole: r, scale: s as f32 }
    }

    fn layout(&self, c: char) -> Option<Code> {
        here()?.keyboard.lock().unwrap().code_of(c)
    }

    fn notify(&self, title: &str, text: &str) -> bool {
        let none: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
        session().is_ok_and(|b| b.call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "Notify", &("Umodo", 0u32, "umodo", title, text, Vec::<&str>::new(), none, -1i32)).is_ok())
    }

    fn sound(&self, wav: Arc<[u8]>) {
        let mut plays = self.plays.lock().unwrap();
        if let Some(mut p) = plays.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
        let f = runtime().join("sound.wav");
        if std::fs::write(&f, &wav[..]).is_err() {
            return;
        }
        // PipeWire's, PulseAudio's, or the kernel's own.
        *plays = ["pw-play", "paplay", "aplay"].iter().find_map(|p| Command::new(p).arg(&f).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok());
    }

    fn idle(&self) -> Option<Duration> {
        self.clipboard()?.idle()
    }

    fn light(&self) -> Option<bool> {
        match portal("org.freedesktop.appearance", "color-scheme")? {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        }
    }

    fn still(&self) -> Option<bool> {
        // KDE has its own file for it, in which 0 is no time at all for a movement.
        let kde = dirs_config().and_then(|d| std::fs::read_to_string(d.join("kdeglobals")).ok()).and_then(|t| {
            let all = t.split("[KDE]").nth(1)?.split("\n[").next()?.to_string();
            all.lines().find_map(|l| l.strip_prefix("AnimationDurationFactor=")?.trim().parse::<f32>().ok())
        });
        if let Some(n) = kde.filter(|_| std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"))) {
            return Some(n <= 0.0);
        }
        // Those that know a wish for less movement, and GNOME's own.
        match portal("org.freedesktop.appearance", "reduced-motion") {
            Some(1) => Some(true),
            _ => portal("org.gnome.desktop.interface", "enable-animations").map(|n| n == 0),
        }
    }
}

/// Where somebody's settings are.
fn dirs_config() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))
}

/// A setting of the desktop, as its portal tells it to all programs. Yes is 1, and no is 0.
fn portal(space: &str, name: &str) -> Option<u32> {
    let m = session().ok()?.call_method(Some("org.freedesktop.portal.Desktop"), "/org/freedesktop/portal/desktop", Some("org.freedesktop.portal.Settings"), "Read", &(space, name)).ok()?;
    let v: zbus::zvariant::OwnedValue = m.body().deserialize().ok()?;
    // It is wrapped twice.
    fn number(v: &zbus::zvariant::Value) -> Option<u32> {
        match v {
            zbus::zvariant::Value::U32(n) => Some(*n),
            zbus::zvariant::Value::Bool(b) => Some(u32::from(*b)),
            zbus::zvariant::Value::Value(v) => number(v),
            _ => None,
        }
    }
    number(&v)
}

/// Puts a file into the trash, as the desktops agreed on (Trash specification 1.0).
fn trash(path: &Path) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"))).ok_or("There is no trash here")?;
    let (files, infos) = (data.join("Trash/files"), data.join("Trash/info"));
    std::fs::create_dir_all(&files).map_err(err)?;
    std::fs::create_dir_all(&infos).map_err(err)?;
    let name = path.file_name().ok_or("It has no name")?.to_string_lossy().into_owned();
    let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name}.{n}") }).find(|n| !files.join(n).exists() && !infos.join(format!("{n}.trashinfo")).exists()).expect("a free name");
    let now = umodo_formats::time::Now::here();
    let when = umodo_formats::time::format(now.at, "yyyy-MM-dd'T'HH:mm:ss", &now.zone);
    let info = infos.join(format!("{free}.trashinfo"));
    std::fs::write(&info, format!("[Trash Info]\nPath={}\nDeletionDate={when}\n", clip::escaped(path))).map_err(err)?;
    std::fs::rename(path, files.join(&free)).map_err(|e| {
        let _ = std::fs::remove_file(&info);
        err(e)
    })
}

/// Catches keys, runs what hotkeys do, and shows menus.
pub fn start(core: &Arc<Core>, tray: bool) -> Result<(), String> {
    here();
    let h = HERE.get().expect("asked just now").as_ref().map_err(Clone::clone)?;
    let _ = CORE.set(core.clone());
    if tray {
        let c = core.clone();
        let _ = std::thread::Builder::new().name("tray".into()).spawn(move || {
            if let Err(e) = tray::show(c) {
                eprintln!("no icon in the tray: {e}");
            }
        });
    }
    in_front(h.look().and_then(|l| l.window));
    let (tx, rx) = channel();
    core.menus.listen(tx, || BELL.ring());
    let c = core.clone();
    std::thread::Builder::new().name("menus".into()).spawn(move || menus::run(c, rx)).map_err(|e| e.to_string())?;
    let (tx, rx) = channel();
    let c = core.clone();
    std::thread::Builder::new().name("runs hotkeys".into()).spawn(move || hot::run(c, rx)).map_err(|e| e.to_string())?;
    // The administrator's password may be asked for, so nobody waits for this.
    let c = core.clone();
    std::thread::Builder::new().name("hotkeys".into()).spawn(move || {
        if let Err(e) = keyboard::catch(&c, tx) {
            eprintln!("no hotkeys: {e}");
            c.toast("keyboard-off", format!("Hotkeys don't work outside of Umodo: {e}"));
        }
        c.hooked.store(false, std::sync::atomic::Ordering::Relaxed);
    }).map_err(|e| e.to_string())?;
    Ok(())
}
