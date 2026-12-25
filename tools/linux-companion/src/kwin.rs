//! KDE Plasma 6: what a KWin script can tell Umodo and do for it, with no
//! review and no root. Two ways:
//! - `kwin`: a script written on the fly, loaded and run over D-Bus, which
//!   calls back with what it found (the way kdotool works);
//! - `kwin-invoke` / `listen`: the installed script in kwin/umodo-probe,
//!   which pushes window activations and answers a shortcut that Umodo can
//!   invoke over D-Bus (kglobalaccel) without any key being pressed.

use crate::{Args, stats};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;

/// What the scripts call back: `Report("<kind> <json>")`.
struct Receiver {
    tx: mpsc::Sender<(Instant, String)>,
}

#[zbus::interface(name = "app.umodo.Probe")]
impl Receiver {
    fn report(&self, text: String) {
        let _ = self.tx.send((Instant::now(), text));
    }
}

const ON_THE_FLY: &str = r#"
const BUS = "%BUS%";
const MODE = "%MODE%";
function send(text) { callDBus(BUS, "/probe", "app.umodo.Probe", "Report", text); }
function info(w) {
    if (!w) return null;
    const g = w.frameGeometry;
    return { caption: w.caption, resourceClass: w.resourceClass, pid: w.pid, x: g.x, y: g.y, width: g.width, height: g.height };
}
const p = workspace.cursorPos;
send("cursor " + JSON.stringify({ x: p.x, y: p.y }));
const a = workspace.activeWindow;
send("active " + JSON.stringify(info(a)));
const list = workspace.windowList().filter(function (w) { return w.normalWindow; }).map(info);
send("windows " + list.length + " " + JSON.stringify(list.slice(0, 6)));
if (MODE === "center" && a) {
    const area = workspace.clientArea(KWin.MaximizeArea, a);
    const q = a.frameGeometry;
    q.x = area.x + Math.round((area.width - q.width) / 2);
    q.y = area.y + Math.round((area.height - q.height) / 2);
    a.frameGeometry = q;
    send("centered " + JSON.stringify(info(a)));
}
if (MODE === "watch") {
    workspace.windowActivated.connect(function (w) { send("activated " + JSON.stringify(info(w))); });
} else {
    send("done {}");
}
"#;

fn session(name: Option<&str>) -> Result<(Connection, mpsc::Receiver<(Instant, String)>), String> {
    let (tx, rx) = mpsc::channel();
    let mut b = Builder::session().map_err(|e| e.to_string())?.serve_at("/probe", Receiver { tx }).map_err(|e| e.to_string())?;
    if let Some(n) = name {
        b = b.name(n).map_err(|e| e.to_string())?;
    }
    let conn = b.build().map_err(|e| format!("session bus: {e}"))?;
    Ok((conn, rx))
}

fn kwin_call<B: serde::Serialize + zbus::zvariant::DynamicType>(conn: &Connection, path: &str, iface: &str, method: &str, body: &B) -> Result<zbus::Message, String> {
    conn.call_method(Some("org.kde.KWin"), path, Some(iface), method, body).map_err(|e| format!("{iface}.{method}: {e}"))
}

pub fn script(args: &Args) -> Result<(), String> {
    let mode = if args.flag("center") {
        "center"
    } else if args.flag("watch") {
        "watch"
    } else {
        "query"
    };
    let watch_s = args.num("watch", 20u64);
    let repeat = args.num("repeat", 1usize).max(1);
    let (conn, rx) = session(None)?;
    let me = conn.unique_name().ok_or("no unique name on the session bus")?.to_string();
    let path = std::env::temp_dir().join(format!("umodo-probe-{}.js", std::process::id()));
    std::fs::write(&path, ON_THE_FLY.replace("%BUS%", &me).replace("%MODE%", mode)).map_err(|e| e.to_string())?;
    let file = path.to_string_lossy().to_string();
    let mut round_trips = Vec::new();
    for round in 0..repeat {
        let name = format!("umodo-probe-{}-{round}", std::process::id());
        let t0 = Instant::now();
        let id: i32 = kwin_call(&conn, "/Scripting", "org.kde.kwin.Scripting", "loadScript", &(file.as_str(), name.as_str()))?
            .body()
            .deserialize()
            .map_err(|e| e.to_string())?;
        if id < 0 {
            return Err(format!("KWin refused the script (id {id})"));
        }
        kwin_call(&conn, &format!("/Scripting/Script{id}"), "org.kde.kwin.Script", "run", &())?;
        let limit = if mode == "watch" { Duration::from_secs(watch_s) } else { Duration::from_secs(5) };
        if mode == "watch" {
            eprintln!("Watching window activations for {watch_s} s: switch between windows.");
        }
        loop {
            let left = limit.saturating_sub(t0.elapsed());
            match rx.recv_timeout(left) {
                Ok((t, text)) => {
                    let ms = (t - t0).as_secs_f64() * 1e3;
                    if text.starts_with("cursor ") {
                        round_trips.push(ms);
                    }
                    if repeat == 1 || round == 0 {
                        println!("{ms:>8.2} ms  {text}");
                    }
                    if text.starts_with("done") {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = kwin_call(&conn, "/Scripting", "org.kde.kwin.Scripting", "unloadScript", &name.as_str());
    }
    let _ = std::fs::remove_file(&path);
    println!("load + run until the cursor position came back: {}", stats(&mut round_trips));
    Ok(())
}

/// Invokes the installed script's shortcut over D-Bus, the way Umodo would
/// ask "where is the pointer, which window is active" when its own helper
/// saw a hotkey.
pub fn invoke(args: &Args) -> Result<(), String> {
    let repeat = args.num("repeat", 50usize).max(1);
    let (conn, rx) = session(Some("app.umodo.Probe"))?;
    let mut times = Vec::new();
    for i in 0..repeat {
        let t0 = Instant::now();
        conn.call_method(Some("org.kde.kglobalaccel"), "/component/kwin", Some("org.kde.kglobalaccel.Component"), "invokeShortcut", &"UmodoProbeReport")
            .map_err(|e| format!("invokeShortcut (is kwin/umodo-probe installed and enabled?): {e}"))?;
        loop {
            match rx.recv_timeout(Duration::from_secs(2)) {
                Ok((t, text)) if text.starts_with("report ") => {
                    times.push((t - t0).as_secs_f64() * 1e3);
                    if i == 0 {
                        println!("{text}");
                    }
                    break;
                }
                Ok(_) => continue,
                Err(_) => return Err("no answer within 2 s".into()),
            }
        }
    }
    println!("invokeShortcut until the answer arrived: {}", stats(&mut times));
    Ok(())
}

pub fn listen(args: &Args) -> Result<(), String> {
    let seconds = args.num("seconds", 60u64);
    let (_conn, rx) = session(Some("app.umodo.Probe"))?;
    eprintln!("Listening for {seconds} s as app.umodo.Probe: switch windows, press Meta+Ctrl+U.");
    let t0 = Instant::now();
    while let Ok((t, text)) = rx.recv_timeout(Duration::from_secs(seconds).saturating_sub(t0.elapsed())) {
        println!("{:>9.1} s  {text}", (t - t0).as_secs_f64());
    }
    Ok(())
}

const PLACES: &str = r#"
function watch(w) {
    if (!w || w.caption !== "%CAPTION%") return false;
    const send = function () { callDBus("%BUS%", "/probe", "app.umodo.Probe", "Report", "x " + Math.round(w.frameGeometry.x)); };
    w.frameGeometryChanged.connect(send);
    send();
    return true;
}
if (!workspace.windowList().some(watch)) workspace.windowAdded.connect(function (w) { watch(w); });
"#;

/// The left edge of the window with this caption, each time KWin moves it.
pub fn places(caption: &str) -> Result<mpsc::Receiver<i32>, String> {
    let (conn, rx) = session(None)?;
    let me = conn.unique_name().ok_or("no unique name on the session bus")?.to_string();
    let path = std::env::temp_dir().join("umodo-probe-places.js");
    std::fs::write(&path, PLACES.replace("%BUS%", &me).replace("%CAPTION%", caption)).map_err(|e| e.to_string())?;
    let _ = kwin_call(&conn, "/Scripting", "org.kde.kwin.Scripting", "unloadScript", &"umodo-probe-places");
    let id: i32 = kwin_call(&conn, "/Scripting", "org.kde.kwin.Scripting", "loadScript", &(path.to_string_lossy().as_ref(), "umodo-probe-places"))?.body().deserialize().map_err(|e| e.to_string())?;
    kwin_call(&conn, &format!("/Scripting/Script{id}"), "org.kde.kwin.Script", "run", &())?;
    let (tx, out) = mpsc::channel();
    std::thread::spawn(move || {
        let _conn = conn;
        for (_, text) in rx {
            if let Some(x) = text.strip_prefix("x ").and_then(|x| x.parse().ok()) {
                if tx.send(x).is_err() {
                    return;
                }
            }
        }
    });
    Ok(out)
}
