//! KDE Plasma: KWin runs a small script that Umodo hands it over D-Bus, and
//! the script calls back with what it sees. No permission is needed.

use super::Look;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;

struct Answers(mpsc::Sender<String>);

#[zbus::interface(name = "app.umodo.Daemon")]
impl Answers {
    fn look(&self, json: String) {
        let _ = self.0.send(json);
    }
}

const SCRIPT: &str = r#"
const p = workspace.cursorPos, w = workspace.activeWindow, g = w ? w.frameGeometry : null;
const a = workspace.clientArea(KWin.MaximizeArea, workspace.screenAt(p), workspace.currentDesktop);
const edges = function (r) { return [r.x, r.y, r.x + r.width, r.y + r.height].map(Math.round); };
callDBus("%BUS%", "/app/umodo/Daemon", "app.umodo.Daemon", "Look", JSON.stringify({
    pointer: [Math.round(p.x), Math.round(p.y)], area: edges(a),
    window: w ? { title: "" + w.caption, class: "" + w.resourceClass, pid: w.pid, rect: edges(g) } : null
}));
"#;

pub struct Kwin {
    bus: Connection,
    answers: mpsc::Receiver<String>,
    script: PathBuf,
}

impl Kwin {
    pub fn connect() -> Result<Kwin, String> {
        let (tx, answers) = mpsc::channel();
        let bus = Builder::session().and_then(|b| b.serve_at("/app/umodo/Daemon", Answers(tx))).and_then(|b| b.build()).map_err(|e| format!("the session's D-Bus: {e}"))?;
        let me = bus.unique_name().ok_or("no name on the session's D-Bus")?.to_string();
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let script = dir.join("umodo-look.js");
        std::fs::write(&script, SCRIPT.replace("%BUS%", &me)).map_err(|e| format!("{}: {e}", script.display()))?;
        Ok(Kwin { bus, answers, script })
    }

    fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(&self, to: &str, path: &str, iface: &str, method: &str, body: &B) -> Result<zbus::Message, String> {
        self.bus.call_method(Some(to), path, Some(iface), method, body).map_err(|e| format!("{method}: {e}"))
    }

    pub fn look(&mut self) -> Result<Look, String> {
        const NAME: &str = "umodo-look";
        while self.answers.try_recv().is_ok() {}
        let (kwin, scripting) = ("org.kde.KWin", "org.kde.kwin.Scripting");
        let id: i32 = self.call(kwin, "/Scripting", scripting, "loadScript", &(self.script.to_string_lossy().as_ref(), NAME))?.body().deserialize().map_err(|e| e.to_string())?;
        if id < 0 {
            return Err("KWin refused the script".into());
        }
        self.call(kwin, &format!("/Scripting/Script{id}"), "org.kde.kwin.Script", "run", &())?;
        let said = self.answers.recv_timeout(Duration::from_secs(1)).map_err(|_| "KWin's script never called back".to_string());
        let _ = self.call(kwin, "/Scripting", scripting, "unloadScript", &NAME);
        let mut look: Look = serde_json::from_str(&said?).map_err(|e| e.to_string())?;
        if let Ok(m) = self.call("org.kde.keyboard", "/Layouts", "org.kde.KeyboardLayouts", "getLayout", &()) {
            look.layout = m.body().deserialize().unwrap_or(0);
        }
        Ok(look)
    }
}
