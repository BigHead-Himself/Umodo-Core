//! KDE Plasma: KWin runs small scripts that Umodo hands it over D-Bus, and they call back with what they see. No permission is
//! needed. One stays, and tells whenever another window comes to the front.

use super::{Desk, Look, Told};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;

struct Ears(Mutex<Sender<(u32, String)>>);

#[zbus::interface(name = "app.umodo.Ears")]
impl Ears {
    /// Numbers of a script come as whatever KWin takes them for, so everything is a text.
    fn answer(&self, n: String, json: String) {
        let _ = self.0.lock().unwrap().send((n.parse().unwrap_or(0), json));
    }
    fn front(&self, json: String) {
        // Not on the connection's own thread: whoever listens may ask the desktop something.
        std::thread::spawn(move || super::in_front(serde_json::from_str(&json).ok()));
    }
}

/// What all scripts have. `%BUS%` is this program's name on the bus.
const ALL: &str = r#"
const edges = r => [r.x, r.y, r.x + r.width, r.y + r.height].map(Math.round);
const of = w => w ? { id: "" + w.internalId, title: "" + w.caption, class: "" + w.resourceClass, pid: w.pid, rect: edges(w.frameGeometry), minimized: !!w.minimized } : null;
const say = (what, ...l) => callDBus("%BUS%", "/app/umodo/Ears", "app.umodo.Ears", what, ...l);
"#;

/// What was told last isn't told again.
const STAYS: &str = r#"
let last = "";
const tell = () => { const s = JSON.stringify(of(workspace.activeWindow)); if (s !== last) { last = s; say("Front", s); } };
const follow = w => w.captionChanged.connect(() => { if (workspace.activeWindow === w) tell(); });
workspace.windowList().forEach(follow);
workspace.windowAdded.connect(follow);
workspace.windowActivated.connect(tell);
"#;

const LOOK: &str = r#"
const p = workspace.cursorPos;
const a = workspace.clientArea(KWin.MaximizeArea, workspace.screenAt(p), workspace.currentDesktop);
answer({ pointer: [Math.round(p.x), Math.round(p.y)], area: edges(a), window: of(workspace.activeWindow) });
"#;

const WINDOWS: &str = r#"
const l = workspace.stackingOrder.filter(w => (w.normalWindow || w.dialog) && !w.skipTaskbar).reverse();
const at = l.indexOf(workspace.activeWindow);
if (at > 0) l.unshift(l.splice(at, 1)[0]);
answer(l.map(of));
"#;

const ACT: &str = r#"
const w = workspace.windowList().find(w => "" + w.internalId === ID);
if (w) switch (WHAT) {
    case "focus": w.minimized = false; workspace.activeWindow = w; break;
    case "close": w.closeWindow(); break;
    case "minimize": w.minimized = true; break;
    case "maximize": w.minimized = false; w.setMaximize(true, true); break;
    case "restore": w.minimized = false; w.setMaximize(false, false); break;
    case "top": w.keepAbove = !w.keepAbove; break;
    case "place": w.minimized = false; w.setMaximize(false, false);
        w.frameGeometry = { x: PLACE[0], y: PLACE[1], width: PLACE[2] - PLACE[0], height: PLACE[3] - PLACE[1] }; break;
}
answer(!!w);
"#;

const KWIN: &str = "org.kde.KWin";
const SCRIPTING: &str = "org.kde.kwin.Scripting";
const STAYING: &str = "umodo-front";

pub struct Kwin {
    bus: Connection,
    asks: Mutex<(u32, Receiver<(u32, String)>)>,
    dir: PathBuf,
}

impl Kwin {
    pub fn connect() -> Result<Kwin, String> {
        let (tx, answers) = channel();
        let bus = Builder::session().and_then(|b| b.serve_at("/app/umodo/Ears", Ears(Mutex::new(tx)))).and_then(|b| b.build()).map_err(|e| format!("the session's D-Bus: {e}"))?;
        let k = Kwin { bus, asks: Mutex::new((0, answers)), dir: super::runtime() };
        // One of an Umodo that was here before calls a name that is gone.
        let _ = k.call("/Scripting", SCRIPTING, "unloadScript", &STAYING);
        k.load(STAYING, STAYS)?;
        Ok(k)
    }

    fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(&self, path: &str, iface: &str, method: &str, body: &B) -> Result<zbus::Message, String> {
        self.bus.call_method(Some(KWIN), path, Some(iface), method, body).map_err(|e| format!("{method}: {e}"))
    }

    fn load(&self, name: &str, code: &str) -> Result<(), String> {
        let me = self.bus.unique_name().ok_or("no name on the session's D-Bus")?.to_string();
        let file = self.dir.join(format!("{name}.js"));
        std::fs::write(&file, ALL.replace("%BUS%", &me) + code).map_err(|e| format!("{}: {e}", file.display()))?;
        let id: i32 = self.call("/Scripting", SCRIPTING, "loadScript", &(file.to_string_lossy().as_ref(), name))?.body().deserialize().map_err(|e| e.to_string())?;
        if id < 0 {
            return Err("KWin refused a script".into());
        }
        self.call(&format!("/Scripting/Script{id}"), "org.kde.kwin.Script", "run", &()).map(drop)
    }

    fn ask<T: serde::de::DeserializeOwned>(&self, code: &str) -> Result<T, String> {
        let mut a = self.asks.lock().unwrap();
        a.0 = a.0.wrapping_add(1);
        let (n, name) = (a.0, format!("umodo-ask-{}-{}", std::process::id(), a.0));
        self.load(&name, &format!("const answer = v => say(\"Answer\", \"{n}\", JSON.stringify(v));\n{code}"))?;
        let said = loop {
            match a.1.recv_timeout(Duration::from_secs(1)) {
                Ok((m, s)) if m == n => break Ok(s),
                Ok(_) => {}
                Err(_) => break Err("KWin's script never called back".to_string()),
            }
        };
        let _ = self.call("/Scripting", SCRIPTING, "unloadScript", &name.as_str());
        let _ = std::fs::remove_file(self.dir.join(format!("{name}.js")));
        serde_json::from_str(&said?).map_err(|e| e.to_string())
    }
}

impl Desk for Kwin {
    fn look(&self) -> Result<Look, String> {
        let mut look: Look = self.ask(LOOK)?;
        if let Ok(m) = self.bus.call_method(Some("org.kde.keyboard"), "/Layouts", Some("org.kde.KeyboardLayouts"), "getLayout", &()) {
            look.layout = m.body().deserialize().unwrap_or(0);
        }
        Ok(look)
    }

    fn windows(&self) -> Result<Vec<Told>, String> {
        self.ask(WINDOWS)
    }

    fn act(&self, id: &str, what: &str, place: [i32; 4]) -> Result<(), String> {
        let there: bool = self.ask(&format!("const ID = {}, WHAT = {}, PLACE = {place:?};\n{ACT}", serde_json::json!(id), serde_json::json!(what)))?;
        if there { Ok(()) } else { Err("The window isn't there any more".into()) }
    }
}

impl Drop for Kwin {
    fn drop(&mut self) {
        let _ = self.call("/Scripting", SCRIPTING, "unloadScript", &STAYING);
    }
}
