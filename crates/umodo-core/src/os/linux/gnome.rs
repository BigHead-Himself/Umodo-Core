//! GNOME: the extension `umodo@umodo.app` (in `extras/gnome`) tells about windows and the pointer, shows the menus' pictures
//! above the windows, and has the clipboard, because GNOME gives none of that to programs. It has to be installed once, and
//! loads at the next login.

use super::{BELL, Desk, Look, Told};
use crate::menus::front::Happened;
use egui::PointerButton;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use zbus::blocking::{Connection, Proxy};

pub struct Gnome {
    desk: Proxy<'static>,
}

/// What happened over the menus' pictures, for the thread with the menus.
pub static HAPPENED: Mutex<Vec<(isize, Happened)>> = Mutex::new(vec![]);
/// How often something was copied.
pub static COPIED: AtomicU64 = AtomicU64::new(0);

pub fn desk() -> Result<Proxy<'static>, String> {
    let bus = Connection::session().map_err(|e| format!("the session's D-Bus: {e}"))?;
    Proxy::new(&bus, "app.umodo.Desk", "/app/umodo/Desk", "app.umodo.Desk2").map_err(|e| e.to_string())
}

fn listen(name: &'static str, f: impl Fn(&zbus::Message) + Send + 'static) -> Result<(), String> {
    let d = desk()?;
    std::thread::spawn(move || {
        let Ok(l) = d.receive_signal(name) else { return };
        l.for_each(|m| f(&m));
    });
    Ok(())
}

impl Gnome {
    pub fn connect() -> Result<Gnome, String> {
        let g = Gnome { desk: desk()? };
        g.look().map_err(|e| format!("GNOME's extension umodo@umodo.app doesn't answer. `umodo setup` installs it, and it loads at the next login ({e})"))?;
        listen("Pointer", |m| {
            let Ok((id, what, x, y, n)) = m.body().deserialize::<(i32, String, f64, f64, i32)>() else { return };
            let button = match n { 2 => PointerButton::Middle, 3 => PointerButton::Secondary, _ => PointerButton::Primary };
            let e = match what.as_str() {
                "move" => Happened::Move(x as f32, y as f32),
                "down" => Happened::Button(button, true),
                "up" => Happened::Button(button, false),
                "wheel" => Happened::Wheel(n as f32),
                _ => Happened::Leave,
            };
            super::menus::INSIDE.store(what != "leave", Ordering::Relaxed);
            HAPPENED.lock().unwrap().push((id as isize, e));
            BELL.ring();
        })?;
        listen("Front", |m| {
            if let Ok(s) = m.body().deserialize::<String>() {
                super::in_front(serde_json::from_str(&s).ok());
            }
        })?;
        listen("Copied", |_| {
            COPIED.fetch_add(1, Ordering::Relaxed);
        })?;
        Ok(g)
    }
}

impl Desk for Gnome {
    fn look(&self) -> Result<Look, String> {
        let json: String = self.desk.call("Look", &()).map_err(|e| e.to_string())?;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }
    fn windows(&self) -> Result<Vec<Told>, String> {
        let json: String = self.desk.call("Windows", &()).map_err(|e| e.to_string())?;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }
    fn act(&self, id: &str, what: &str, p: [i32; 4]) -> Result<(), String> {
        let there: bool = self.desk.call("Act", &(id, what, p[0], p[1], p[2], p[3])).map_err(|e| e.to_string())?;
        if there { Ok(()) } else { Err("The window isn't there any more".into()) }
    }
}
