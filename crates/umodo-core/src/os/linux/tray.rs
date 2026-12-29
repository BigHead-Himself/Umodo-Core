//! The icon beside the clock, as the desktops agreed on it (StatusNotifierItem): KDE has a place for it, and so has Ubuntu's
//! GNOME. A click brings the window, a right click shows the menu "Tray".

use crate::core::Core;
use std::sync::Arc;
use zbus::blocking::{Connection, Proxy, connection::Builder};

/// Wide, high, and its pixels as A, R, G, B.
type Pictures = Vec<(i32, i32, Vec<u8>)>;

struct Item {
    core: Arc<Core>,
    icon: Pictures,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        "umodo"
    }
    #[zbus(property)]
    fn title(&self) -> &str {
        "Umodo"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Pictures {
        self.icon.clone()
    }
    #[zbus(property)]
    fn tool_tip(&self) -> (String, Pictures, String, String) {
        (String::new(), vec![], "Umodo".into(), String::new())
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    fn activate(&self, _x: i32, _y: i32) {
        let _ = crate::services::call(&self.core, "", "front", serde_json::Value::Null);
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {}
    fn scroll(&self, _by: i32, _way: &str) {}
    fn context_menu(&self, _x: i32, _y: i32) {
        crate::menus::show(&self.core, "Tray", serde_json::Map::new());
    }
}

fn picture(size: u32) -> (i32, i32, Vec<u8>) {
    let p = metalcore::logo(size);
    let pixels = p.pixels.iter().flat_map(|c| {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        [a, r, g, b]
    });
    (p.size[0] as i32, p.size[1] as i32, pixels.collect())
}

/// Shows it as long as Umodo runs, also after the desktop's panel has started anew.
pub fn show(core: Arc<Core>) -> Result<(), String> {
    fn told(watcher: &Proxy, name: &str) -> zbus::Result<()> {
        watcher.call("RegisterStatusNotifierItem", &name)
    }
    let name = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
    let make = || -> zbus::Result<Connection> {
        let item = Item { core, icon: [22, 32, 48, 64].map(picture).into() };
        Builder::session()?.name(name.as_str())?.serve_at("/StatusNotifierItem", item)?.build()
    };
    let bus = make().map_err(|e| e.to_string())?;
    let watcher = Proxy::new(&bus, "org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher").map_err(|e| e.to_string())?;
    let owners = watcher.receive_owner_changed().map_err(|e| e.to_string())?;
    let first = told(&watcher, &name);
    for owner in owners {
        if owner.is_some() {
            let _ = told(&watcher, &name);
        }
    }
    first.map_err(|e| format!("this desktop has no place for icons beside the clock ({e})"))
}
