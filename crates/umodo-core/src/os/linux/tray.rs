//! The icon beside the clock, as the desktops agreed on it (StatusNotifierItem): KDE has a place for it, and so has Ubuntu's
//! GNOME. A click brings the window, a right click shows the menu "Tray". GNOME's extension for such icons only shows one that
//! brings a menu of the desktop's own kind, so there it gets a short one.

use crate::core::Core;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use zbus::blocking::{Connection, Proxy, connection::Builder};
use zbus::zvariant::{ObjectPath, OwnedValue, StructureBuilder, Value};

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
    /// KDE knows this name for "none", and then asks for `context_menu`.
    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(if matches!(super::kind(), super::Kind::Gnome) { MENU } else { "/NO_DBUSMENU" })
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

const MENU: &str = "/StatusNotifierItem/Menu";

/// What the desktop's own menu offers, the same as the menu "Tray". The place in the list is its number.
const OFFERS: [(&str, &str); 10] = [
    ("Show Umodo", "umodo:show"),
    ("Launcher", "umodo:launcher"),
    ("Search everything", "umodo:palette"),
    ("Settings", "umodo:settings"),
    ("", ""),
    ("Silence triggers", "umodo:silence"),
    ("Stop all doos", "umodo:stop"),
    ("", ""),
    ("Restart", "umodo:restart"),
    ("Quit", "umodo:quit"),
];

type Looks = HashMap<String, Value<'static>>;

fn looks(id: i32) -> Looks {
    let title = OFFERS.get((id - 1).max(0) as usize).map_or("", |o| o.0);
    if title.is_empty() { HashMap::from([("type".into(), "separator".into())]) } else { HashMap::from([("label".into(), title.into())]) }
}

struct Menu(Arc<Core>);

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }
    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        vec![]
    }
    fn get_layout(&self, parent: i32, _deep: i32, _names: Vec<String>) -> (u32, (i32, Looks, Vec<Value<'static>>)) {
        if parent != 0 {
            return (1, (parent, looks(parent), vec![]));
        }
        let row = |id: i32| Value::from(StructureBuilder::new().add_field(id).add_field(looks(id)).add_field(Vec::<Value>::new()).build().expect("a row"));
        (1, (0, HashMap::from([("children-display".into(), "submenu".into())]), (1..=OFFERS.len() as i32).map(row).collect()))
    }
    fn get_group_properties(&self, ids: Vec<i32>, _names: Vec<String>) -> Vec<(i32, Looks)> {
        (1..=OFFERS.len() as i32).filter(|i| ids.is_empty() || ids.contains(i)).map(|i| (i, looks(i))).collect()
    }
    fn get_property(&self, id: i32, name: &str) -> zbus::fdo::Result<OwnedValue> {
        let v = looks(id).remove(name).ok_or_else(|| zbus::fdo::Error::InvalidArgs(name.into()))?;
        v.try_to_owned().map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }
    fn event(&self, id: i32, what: &str, _data: OwnedValue, _time: u32) {
        if what == "clicked" && let Some((_, doo)) = OFFERS.get((id - 1).max(0) as usize).filter(|o| !o.1.is_empty()) {
            let core = self.0.clone();
            std::thread::spawn(move || drop(crate::services::call(&core, "", "run", json!({"does": doo}))));
        }
    }
    fn event_group(&self, all: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        all.into_iter().for_each(|(id, what, data, time)| self.event(id, &what, data, time));
        vec![]
    }
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (vec![], vec![])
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
        let menu = Menu(core.clone());
        let item = Item { core, icon: [22, 32, 48, 64].map(picture).into() };
        Builder::session()?.name(name.as_str())?.serve_at("/StatusNotifierItem", item)?.serve_at(MENU, menu)?.build()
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
