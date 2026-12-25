//! GNOME: the extension in `gnome/umodo@umodo.app` tells where the pointer is
//! and which window is active, and shows the menu's pictures above the
//! windows. It has to be installed once, and loads at the next login.

use super::{In, Look, Pointer, tell};
use crate::draw::Picture;
use std::path::PathBuf;
use zbus::blocking::{Connection, Proxy};

pub struct Gnome {
    desk: Proxy<'static>,
    /// Pictures go through files in memory, two in turn.
    dir: PathBuf,
    turn: u8,
}

fn desk(bus: &Connection) -> Result<Proxy<'static>, String> {
    Proxy::new(bus, "app.umodo.Desk", "/app/umodo/Desk", "app.umodo.Desk1").map_err(|e| e.to_string())
}

impl Gnome {
    pub fn connect() -> Result<Gnome, String> {
        let bus = Connection::session().map_err(|e| format!("the session's D-Bus: {e}"))?;
        let mut g = Gnome { desk: desk(&bus)?, dir: std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).ok_or("XDG_RUNTIME_DIR isn't set")?, turn: 0 };
        g.look().map_err(|e| format!("GNOME's extension umodo@umodo.app doesn't answer; it loads at the next login ({e})"))?;
        let ears = desk(&bus)?;
        std::thread::spawn(move || {
            let Ok(signals) = ears.receive_signal("Pointer") else { return };
            for s in signals {
                if let Ok((what, x, y)) = s.body().deserialize::<(String, i32, i32)>() {
                    let (x, y) = (x as f32, y as f32);
                    tell(In::Pointer(match what.as_str() {
                        "click" => Pointer::Click(x, y),
                        "move" => Pointer::Move(x, y),
                        _ => Pointer::Out,
                    }));
                }
            }
        });
        Ok(g)
    }

    pub fn look(&mut self) -> Result<Look, String> {
        let json: String = self.desk.call("Look", &()).map_err(|e| e.to_string())?;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }

    pub fn show(&mut self, pic: &Picture, at: (i32, i32), _scale: i32) -> Result<(), String> {
        self.turn ^= 1;
        let file = self.dir.join(format!("umodo-menu-{}", self.turn));
        std::fs::write(&file, &pic.pixels).map_err(|e| e.to_string())?;
        self.desk.call("Show", &(file.to_string_lossy().as_ref(), at.0, at.1, pic.width, pic.height)).map_err(|e| e.to_string())
    }

    pub fn hide(&mut self) {
        let _ = self.desk.call::<_, _, ()>("Hide", &());
    }
}
