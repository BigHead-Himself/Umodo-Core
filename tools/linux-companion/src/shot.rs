//! Pictures of the screen, for Drawdoo and for zooming out of a window.
//! Three ways: KWin's own interface (needs a line in Umodo's .desktop file, no
//! dialog), the desktop's portal (works everywhere, asks), and on GNOME the
//! extension. `cast` asks the portal for a stream of the screen that may be
//! opened again later without asking (T32).

use crate::Args;
use std::collections::HashMap;
use std::io::Read;
use std::os::fd::AsFd;
use std::time::Instant;
use zbus::blocking::{Connection, Proxy, proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{Fd, OwnedObjectPath, OwnedValue, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";
type Options<'a> = HashMap<&'a str, Value<'a>>;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// Tells the portal who is asking. A program outside of a sandbox has no name
/// otherwise, and permissions are remembered by name.
fn register(conn: &Connection, app: &str) {
    let none: Options = HashMap::new();
    match conn.call_method(Some(PORTAL), DESKTOP, Some("org.freedesktop.host.portal.Registry"), "Register", &(app, none)) {
        Ok(_) => println!("registered as {app}"),
        Err(e) => println!("not registered as {app}: {e}"),
    }
}

/// Calls a portal method and waits for its answer, which comes as a signal of a request object.
fn ask(conn: &Connection, token: &str, call: impl FnOnce() -> zbus::Result<zbus::Message>) -> Result<(u32, HashMap<String, OwnedValue>), String> {
    let me = conn.unique_name().ok_or("no name on the bus")?.trim_start_matches(':').replace('.', "_");
    let request: Proxy = proxy::Builder::new(conn)
        .destination(PORTAL)
        .and_then(|b| b.path(format!("{DESKTOP}/request/{me}/{token}")))
        .and_then(|b| b.interface("org.freedesktop.portal.Request"))
        .map_err(|e| e.to_string())?
        .cache_properties(CacheProperties::No)
        .build()
        .map_err(|e| e.to_string())?;
    let mut answers = request.receive_signal("Response").map_err(|e| e.to_string())?;
    call().map_err(|e| e.to_string())?;
    let m = answers.next().ok_or("no answer")?;
    m.body().deserialize().map_err(|e| e.to_string())
}

pub fn shot(args: &Args) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| e.to_string())?;
    let out = args.get("out").unwrap_or("/tmp/ulp-shot.png");
    match args.get("way").unwrap_or("kwin") {
        "kwin" => kwin(&conn, out, args.num("repeat", 1)),
        _ => {
            if let Some(app) = args.get("app") {
                register(&conn, app);
            }
            let t = Instant::now();
            let token = format!("umodo{}", std::process::id());
            let (code, results) = ask(&conn, &token, || {
                let o: Options = HashMap::from([("handle_token", Value::from(token.as_str())), ("interactive", Value::from(false))]);
                conn.call_method(Some(PORTAL), DESKTOP, Some("org.freedesktop.portal.Screenshot"), "Screenshot", &("", o))
            })?;
            println!("portal answered {code} (0 = allowed) after {:.0} ms: {:?}", ms(t), results.get("uri"));
            Ok(())
        }
    }
}

fn kwin(conn: &Connection, out: &str, repeat: usize) -> Result<(), String> {
    let mut times = Vec::new();
    for i in 0..repeat {
        let t = Instant::now();
        let (mut r, w) = std::io::pipe().map_err(|e| e.to_string())?;
        let o: Options = HashMap::from([("include-cursor", Value::from(false)), ("native-resolution", Value::from(true))]);
        let reply = conn
            .call_method(Some("org.kde.KWin"), "/org/kde/KWin/ScreenShot2", Some("org.kde.KWin.ScreenShot2"), "CaptureActiveScreen", &(o, Fd::from(w.as_fd())))
            .map_err(|e| format!("KWin: {e}"))?;
        drop(w);
        let info: HashMap<String, OwnedValue> = reply.body().deserialize().map_err(|e| e.to_string())?;
        let n = |k: &str| info.get(k).and_then(|v| u32::try_from(v.clone()).ok()).unwrap_or(0) as usize;
        let (width, height, stride) = (n("width"), n("height"), n("stride"));
        let mut data = Vec::with_capacity(stride * height);
        r.read_to_end(&mut data).map_err(|e| e.to_string())?;
        times.push(ms(t));
        if i == 0 {
            println!("KWin gave {width}x{height}, {} bytes, format {}", data.len(), n("format"));
            let mut rgba = Vec::with_capacity(width * height * 4);
            for y in 0..height {
                for p in data[y * stride..y * stride + width * 4].chunks_exact(4) {
                    // Qt's formats 16 to 18 start with red, 4 to 6 with blue.
                    rgba.extend_from_slice(&if n("format") >= 16 { [p[0], p[1], p[2], 255] } else { [p[2], p[1], p[0], 255] });
                }
            }
            let f = std::fs::File::create(out).map_err(|e| e.to_string())?;
            let mut e = png::Encoder::new(std::io::BufWriter::new(f), width as u32, height as u32);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().and_then(|mut w| w.write_image_data(&rgba)).map_err(|e| e.to_string())?;
        }
    }
    println!("picture in memory: {}", crate::stats(&mut times));
    Ok(())
}

pub fn cast(args: &Args) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| e.to_string())?;
    register(&conn, args.get("app").unwrap_or("app.umodo.Probe"));
    let keep = args.get("token-file").unwrap_or("/tmp/ulp-cast-token");
    let old = std::fs::read_to_string(keep).ok();
    println!("{}", if old.is_some() { "opening the screen again with the token of last time" } else { "first time: the desktop asks" });
    let iface = Some("org.freedesktop.portal.ScreenCast");
    let id = format!("umodo{}", std::process::id());
    let tokens: Vec<String> = (0..3).map(|i| format!("{id}_{i}")).collect();
    let (code, made) = ask(&conn, &tokens[0], || {
        let o: Options = HashMap::from([("handle_token", Value::from(tokens[0].as_str())), ("session_handle_token", Value::from(id.as_str()))]);
        conn.call_method(Some(PORTAL), DESKTOP, iface, "CreateSession", &(o,))
    })?;
    let session: String = made.get("session_handle").and_then(|v| String::try_from(v.clone()).ok()).ok_or(format!("no session (answer {code})"))?;
    let session = OwnedObjectPath::try_from(session).map_err(|e| e.to_string())?;
    ask(&conn, &tokens[1], || {
        let mut o: Options = HashMap::from([
            ("handle_token", Value::from(tokens[1].as_str())),
            ("types", Value::from(1u32)),        // whole screens
            ("cursor_mode", Value::from(1u32)),  // without the pointer
            ("persist_mode", Value::from(2u32)), // until the user takes it back
        ]);
        if let Some(t) = &old {
            o.insert("restore_token", Value::from(t.as_str()));
        }
        conn.call_method(Some(PORTAL), DESKTOP, iface, "SelectSources", &(&session, o))
    })?;
    let t = Instant::now();
    let (code, got) = ask(&conn, &tokens[2], || {
        let o: Options = HashMap::from([("handle_token", Value::from(tokens[2].as_str()))]);
        conn.call_method(Some(PORTAL), DESKTOP, iface, "Start", &(&session, "", o))
    })?;
    println!("answer {code} (0 = allowed) after {:.0} ms, stream: {}", ms(t), if got.contains_key("streams") { "yes" } else { "no" });
    match got.get("restore_token").and_then(|v| String::try_from(v.clone()).ok()) {
        Some(token) => {
            std::fs::write(keep, token).map_err(|e| e.to_string())?;
            println!("token for next time saved");
        }
        None => println!("no token for next time"),
    }
    std::thread::sleep(std::time::Duration::from_millis(args.num("hold-ms", 500)));
    Ok(())
}

/// Pictures of one row of the screen, as fast as KWin gives them, while a window of `ulp lock` is dragged.
pub fn lock_watch(args: &Args) -> Result<(), String> {
    let conn = Connection::session().map_err(|e| e.to_string())?;
    let (row, width) = (args.num("row", 400i32), args.num("width", 1280u32));
    let started = Instant::now();
    let mut seen: Vec<(f64, i32, i32)> = Vec::new();
    while ms(started) < args.num("seconds", 4.0f64) * 1000.0 {
        let (mut r, w) = std::io::pipe().map_err(|e| e.to_string())?;
        let o: Options = HashMap::from([("native-resolution", Value::from(true))]);
        let reply = conn
            .call_method(Some("org.kde.KWin"), "/org/kde/KWin/ScreenShot2", Some("org.kde.KWin.ScreenShot2"), "CaptureArea", &(0i32, row, width, 2u32, o, Fd::from(w.as_fd())))
            .map_err(|e| format!("KWin: {e}"))?;
        drop(w);
        let _ = reply;
        let mut data = Vec::new();
        r.read_to_end(&mut data).map_err(|e| e.to_string())?;
        let find = |c: [u8; 3]| data[..(width as usize * 4).min(data.len())].chunks_exact(4).position(|p| p[..3] == c).map_or(-1, |x| x as i32);
        seen.push((ms(started), find([255, 0, 255]), find([0, 255, 255])));
    }
    let Some(&(_, _, bar)) = seen.iter().find(|s| s.1 >= 0 && s.2 >= 0) else { return Err("the window was not seen".into()) };
    let moving: Vec<_> = seen.windows(2).filter(|p| p[0].1 != p[1].1 && p[1].2 >= 0).map(|p| p[1]).collect();
    let mut off: Vec<f64> = moving.iter().map(|s| (s.2 - bar).abs() as f64).collect();
    let bad = off.iter().filter(|o| **o > 0.0).count();
    off.sort_by(f64::total_cmp);
    let edges = seen.iter().filter(|s| s.1 >= 0).map(|s| s.1);
    println!("{} pictures, {} of them while the edge moved ({} to {} px); the bar was off in {bad}, by {} px median, {} at most; not on the screen in {}", seen.len(), moving.len(), edges.clone().min().unwrap_or(0), edges.max().unwrap_or(0), off.get(off.len() / 2).unwrap_or(&0.0), off.last().unwrap_or(&0.0), seen.iter().filter(|s| s.2 < 0).count());
    if args.flag("list") {
        for s in &moving {
            println!("{:.0} ms: edge {} bar {}", s.0, s.1, s.2);
        }
    }
    Ok(())
}
