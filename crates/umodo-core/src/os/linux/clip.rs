//! The clipboard, which Wayland only gives to the program in front, unless it asks as a clipboard manager does (the protocol
//! ext-data-control). GNOME hasn't got that; there the extension passes it on. Also since when nobody has touched anything.

use super::{Kind, gnome, poll};
use crate::sys::Clip;
use egui::ColorImage;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wayland_client::backend::ObjectId;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols::ext::data_control::v1::client::{ext_data_control_device_v1 as device, ext_data_control_manager_v1 as manager, ext_data_control_offer_v1 as offer, ext_data_control_source_v1 as source};
use wayland_protocols::ext::idle_notify::v1::client::{ext_idle_notification_v1 as idle, ext_idle_notifier_v1 as notifier};

const TEXT: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT", "STRING"];
const FILES: &str = "text/uri-list";
/// What the file managers of GNOME and its relatives write.
const COPIED: &str = "x-special/gnome-copied-files";
const PICTURES: [&str; 5] = ["image/png", "image/bmp", "image/jpeg", "image/webp", "image/gif"];
/// What password managers put beside a password.
const HINT: &str = "x-kde-passwordManagerHint";
/// After this long without a key and the mouse, the desktop says that nobody is there.
const STILL: Duration = Duration::from_secs(2);

/// "file:///home/me/A%20page.md"
pub fn uri(p: &Path) -> String {
    format!("file://{}", escaped(p))
}

pub fn escaped(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().iter().map(|b| if b.is_ascii_alphanumeric() || b"/-._~".contains(b) { (*b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn path(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let s = uri.trim().strip_prefix("file://")?;
    let s = &s[s.find('/')?..];
    let (b, mut out, mut n) = (s.as_bytes(), vec![], 0);
    while n < b.len() {
        let two = (b[n] == b'%').then(|| s.get(n + 1..n + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(two.unwrap_or(b[n]));
        n += if two.is_some() { 3 } else { 1 };
    }
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

/// What there is, from what each kind says. `read` gets the content of one.
fn gather(kinds: &[String], read: impl Fn(&str) -> Option<Vec<u8>>) -> Clip {
    let has = |k: &str| kinds.iter().any(|x| x == k);
    let words = |k: &str| read(k).map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').replace("\r\n", "\n"));
    let mut c = Clip { secret: has(HINT), ..Default::default() };
    if has(FILES) {
        c.files = words(FILES).unwrap_or_default().lines().filter(|l| !l.starts_with('#')).filter_map(path).collect();
    }
    if c.files.is_empty() {
        c.text = TEXT.iter().find(|k| has(k)).and_then(|k| words(k)).filter(|t| !t.is_empty());
    }
    if has("text/html") {
        c.html = words("text/html");
    }
    // A picture that comes with a text is only how that text looks.
    if c.text.is_none() && c.files.is_empty() {
        c.picture = PICTURES.iter().find(|k| has(k)).and_then(|k| read(k)).and_then(|b| image::load_from_memory(&b).ok()).map(|i| {
            let i = i.to_rgba8();
            Arc::new(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i))
        });
    }
    c
}

/// How a clip is offered to others, the best kind first.
fn kinds(c: &Clip) -> Vec<(String, Arc<[u8]>)> {
    let mut out: Vec<(String, Arc<[u8]>)> = vec![];
    let mut put = |k: &str, b: Vec<u8>| out.push((k.into(), b.into()));
    if !c.files.is_empty() {
        let l: Vec<String> = c.files.iter().map(|p| uri(p)).collect();
        put(FILES, l.iter().flat_map(|u| format!("{u}\r\n").into_bytes()).collect());
        put(COPIED, format!("copy\n{}", l.join("\n")).into_bytes());
    }
    if let Some(p) = &c.picture {
        let mut b = std::io::Cursor::new(vec![]);
        let bytes: Vec<u8> = p.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
        if image::write_buffer_with_format(&mut b, &bytes, p.size[0] as u32, p.size[1] as u32, image::ExtendedColorType::Rgba8, image::ImageFormat::Png).is_ok() {
            put("image/png", b.into_inner());
        }
    }
    if let Some(t) = &c.text {
        TEXT.iter().for_each(|k| put(k, t.clone().into_bytes()));
    }
    if let Some(h) = &c.html {
        put("text/html", h.clone().into_bytes());
    }
    if c.secret {
        put(HINT, b"secret".to_vec());
    }
    out
}

/// What the connection's thread and everybody else know together.
#[derive(Default)]
pub struct Shared {
    now: Mutex<Option<(offer::ExtDataControlOfferV1, Vec<String>)>>,
    /// What this program offers itself.
    own: Mutex<HashMap<ObjectId, HashMap<String, Arc<[u8]>>>>,
    count: AtomicU64,
    idle: Mutex<Option<Instant>>,
    sees_idle: std::sync::atomic::AtomicBool,
}

pub struct State {
    shared: Arc<Shared>,
    offers: HashMap<ObjectId, Vec<String>>,
}

pub enum Clipboard {
    Wayland { conn: Connection, qh: QueueHandle<State>, manager: manager::ExtDataControlManagerV1, device: device::ExtDataControlDeviceV1, shared: Arc<Shared> },
    Gnome(zbus::blocking::Proxy<'static>),
}

impl Clipboard {
    pub fn connect() -> Result<Clipboard, String> {
        if super::kind() == Kind::Gnome {
            // It counts what is copied from now on.
            super::here().ok_or("the extension doesn't answer")?;
            return Ok(Clipboard::Gnome(gnome::desk()?));
        }
        let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
        let manager: manager::ExtDataControlManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(|_| "this desktop doesn't let programs have the clipboard")?;
        let device = manager.get_data_device(&seat, &qh, ());
        let shared = Arc::new(Shared::default());
        if let Ok(n) = globals.bind::<notifier::ExtIdleNotifierV1, _, _>(&qh, 1..=1, ()) {
            n.get_idle_notification(STILL.as_millis() as u32, &seat, &qh, ());
            shared.sees_idle.store(true, Ordering::Relaxed);
        }
        let mut state = State { shared: shared.clone(), offers: HashMap::new() };
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        std::thread::Builder::new().name("clipboard".into()).spawn(move || while queue.blocking_dispatch(&mut state).is_ok() {}).map_err(|e| e.to_string())?;
        Ok(Clipboard::Wayland { conn, qh, manager, device, shared })
    }

    pub fn count(&self) -> u64 {
        match self {
            Clipboard::Wayland { shared, .. } => shared.count.load(Ordering::Relaxed),
            Clipboard::Gnome(_) => gnome::COPIED.load(Ordering::Relaxed),
        }
    }

    pub fn idle(&self) -> Option<Duration> {
        match self {
            Clipboard::Wayland { shared, .. } => shared.sees_idle.load(Ordering::Relaxed).then(|| shared.idle.lock().unwrap().map_or(Duration::ZERO, |t| t.elapsed() + STILL)),
            Clipboard::Gnome(_) => {
                let m = super::session().ok()?.call_method(Some("org.gnome.Mutter.IdleMonitor"), "/org/gnome/Mutter/IdleMonitor/Core", Some("org.gnome.Mutter.IdleMonitor"), "GetIdletime", &()).ok()?;
                m.body().deserialize::<u64>().ok().map(Duration::from_millis)
            }
        }
    }

    pub fn get(&self) -> Option<Clip> {
        match self {
            Clipboard::Wayland { conn, shared, .. } => {
                let (o, kinds) = shared.now.lock().unwrap().clone()?;
                Some(gather(&kinds, |k| receive(conn, &o, k)))
            }
            Clipboard::Gnome(d) => {
                let kinds: Vec<String> = d.call("Kinds", &()).ok()?;
                let f = super::runtime().join("clip");
                let c = gather(&kinds, |k| {
                    d.call::<_, _, ()>("Read", &(k, f.to_string_lossy().as_ref())).ok()?;
                    std::fs::read(&f).ok()
                });
                let _ = std::fs::remove_file(&f);
                Some(c)
            }
        }
    }

    pub fn set(&self, c: &Clip) -> Result<(), String> {
        let l = kinds(c);
        match self {
            Clipboard::Wayland { conn, qh, manager, device, shared } => {
                let s = manager.create_data_source(qh, ());
                l.iter().for_each(|(k, _)| s.offer(k.clone()));
                shared.own.lock().unwrap().insert(s.id(), l.into_iter().collect());
                device.set_selection(Some(&s));
                conn.flush().map_err(|e| e.to_string())
            }
            Clipboard::Gnome(d) => {
                // The extension can only offer one kind.
                let Some((k, b)) = l.first() else { return d.call::<_, _, ()>("Copy", &("", "")).map_err(|e| e.to_string()) };
                let f = super::runtime().join("copy");
                std::fs::write(&f, b).map_err(|e| e.to_string())?;
                let done = d.call::<_, _, ()>("Copy", &(k.as_str(), f.to_string_lossy().as_ref())).map_err(|e| e.to_string());
                let _ = std::fs::remove_file(&f);
                done
            }
        }
    }
}

/// Another program writes what it has into a pipe. One that doesn't is left after a second.
fn receive(conn: &Connection, o: &offer::ExtDataControlOfferV1, kind: &str) -> Option<Vec<u8>> {
    let mut ends = [0; 2];
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return None;
    }
    let (r, w) = unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) };
    o.receive(kind.into(), w.as_fd());
    conn.flush().ok()?;
    drop(w);
    let (mut f, mut out, mut part) = (std::fs::File::from(r), vec![], [0u8; 65536]);
    loop {
        if !poll(&[f.as_raw_fd()], Some(Duration::from_secs(1)))[0] {
            return None;
        }
        match f.read(&mut part) {
            Ok(0) => return Some(out),
            Ok(n) => out.extend_from_slice(&part[..n]),
            Err(_) => return None,
        }
    }
}

impl Dispatch<device::ExtDataControlDeviceV1, ()> for State {
    fn event(s: &mut Self, _: &device::ExtDataControlDeviceV1, e: device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            device::Event::DataOffer { id } => drop(s.offers.insert(id.id(), vec![])),
            device::Event::Selection { id } => {
                let new = id.map(|o| {
                    let k = s.offers.remove(&o.id()).unwrap_or_default();
                    (o, k)
                });
                let old = std::mem::replace(&mut *s.shared.now.lock().unwrap(), new);
                if let Some((o, _)) = old {
                    o.destroy();
                }
                s.shared.count.fetch_add(1, Ordering::Relaxed);
            }
            // What is only marked goes to the middle button; Umodo leaves it alone.
            device::Event::PrimarySelection { id: Some(o) } => {
                s.offers.remove(&o.id());
                o.destroy();
            }
            _ => {}
        }
    }
    event_created_child!(State, device::ExtDataControlDeviceV1, [device::EVT_DATA_OFFER_OPCODE => (offer::ExtDataControlOfferV1, ())]);
}

impl Dispatch<offer::ExtDataControlOfferV1, ()> for State {
    fn event(s: &mut Self, o: &offer::ExtDataControlOfferV1, e: offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let offer::Event::Offer { mime_type } = e {
            s.offers.entry(o.id()).or_default().push(mime_type);
        }
    }
}

impl Dispatch<source::ExtDataControlSourceV1, ()> for State {
    fn event(s: &mut Self, o: &source::ExtDataControlSourceV1, e: source::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            source::Event::Send { mime_type, fd } => {
                if let Some(b) = s.shared.own.lock().unwrap().get(&o.id()).and_then(|m| m.get(&mime_type)).cloned() {
                    std::thread::spawn(move || std::fs::File::from(fd).write_all(&b));
                }
            }
            source::Event::Cancelled => {
                s.shared.own.lock().unwrap().remove(&o.id());
                o.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<idle::ExtIdleNotificationV1, ()> for State {
    fn event(s: &mut Self, _: &idle::ExtIdleNotificationV1, e: idle::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        *s.shared.idle.lock().unwrap() = matches!(e, idle::Event::Idled).then(Instant::now);
    }
}

macro_rules! silent {
    ($($t:ty: $e:ty, $d:ty);* $(;)?) => {$(
        impl Dispatch<$t, $d> for State {
            fn event(_: &mut Self, _: &$t, _: $e, _: &$d, _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
silent! {
    wl_registry::WlRegistry: wl_registry::Event, GlobalListContents;
    wl_seat::WlSeat: wl_seat::Event, ();
    manager::ExtDataControlManagerV1: manager::Event, ();
    notifier::ExtIdleNotifierV1: notifier::Event, ();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_comes_back_as_it_went() {
        let all = |c: &Clip| {
            let l = kinds(c);
            let names: Vec<String> = l.iter().map(|k| k.0.clone()).collect();
            gather(&names, |k| l.iter().find(|x| x.0 == k).map(|x| x.1.to_vec()))
        };
        let t = Clip { html: Some("<b>é</b>".into()), ..Clip::text("é\n2") };
        assert_eq!(all(&t), t);
        let f = Clip { files: vec!["/home/me/A page, 100 %.md".into(), "/tmp/é".into()], ..Default::default() };
        assert_eq!(all(&f), f);
        let p = Clip { picture: Some(Arc::new(ColorImage::filled([3, 2], egui::Color32::from_rgb(200, 10, 30)))), ..Default::default() };
        assert_eq!(all(&p), p);
        assert!(all(&Clip { secret: true, ..Clip::text("x") }).secret);
        assert_eq!(uri(Path::new("/a b/é")), "file:///a%20b/%C3%A9");
        assert_eq!(path("file://host/a%20b"), Some("/a b".into()));
    }
}
