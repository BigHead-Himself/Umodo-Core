//! GNOME: what an unlisted Shell extension (gnome/umodo-probe@umodo.app,
//! installed by hand, no review) can do for Umodo over D-Bus: the pointer,
//! the focused window, the window list, moving a window, a picture drawn by
//! the shell at the pointer with the keyboard while it is shown (a menu that
//! doesn't take the focus from the app), typing any character, and focus
//! changes as they happen.

use crate::{Args, stats};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, Proxy};

const DEST: &str = "app.umodo.Probe";
const PATH: &str = "/app/umodo/Probe";
const IFACE: &str = "app.umodo.Probe1";

fn proxy(conn: &Connection) -> Result<Proxy<'_>, String> {
    Proxy::new(conn, DEST, PATH, IFACE).map_err(|e| format!("{e} (is the umodo-probe extension enabled? it loads after logging in again)"))
}

fn session() -> Result<Connection, String> {
    Connection::session().map_err(|e| format!("session bus: {e}"))
}

pub fn query(args: &Args) -> Result<(), String> {
    let conn = session()?;
    let p = proxy(&conn)?;
    let repeat = args.num("repeat", 100usize).max(1);
    let mut times = Vec::new();
    let mut last = (0, 0);
    for _ in 0..repeat {
        let t = Instant::now();
        last = p.call::<_, _, (i32, i32)>("GetPointer", &()).map_err(|e| e.to_string())?;
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("pointer {last:?}; GetPointer round trip: {}", stats(&mut times));
    let focus: String = p.call("GetFocus", &()).map_err(|e| e.to_string())?;
    println!("focused window: {focus}");
    let windows: String = p.call("ListWindows", &()).map_err(|e| e.to_string())?;
    println!("windows: {windows}");
    if args.flag("center") {
        let t = Instant::now();
        let moved: String = p.call("CenterFocused", &()).map_err(|e| e.to_string())?;
        println!("centred in {:.2} ms: {moved}", t.elapsed().as_secs_f64() * 1e3);
    }
    Ok(())
}

/// A stand-in for a menu picture: rows of grey with an orange frame.
fn write_menu_png(path: &str, w: u32, h: u32) -> Result<(), String> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let frame = x < 3 || y < 3 || x >= w - 3 || y >= h - 3;
            let row_line = y % 32 == 0;
            let c = if frame { [255, 140, 0, 255] } else if row_line { [70, 70, 70, 235] } else { [32, 32, 32, 235] };
            px.extend_from_slice(&c);
        }
    }
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&px).map_err(|e| e.to_string())
}

/// Signals of the extension, each on its own thread, into one channel.
fn signals(names: &[&'static str]) -> Result<mpsc::Receiver<(Instant, &'static str, String)>, String> {
    let (tx, rx) = mpsc::channel();
    for &name in names {
        let tx = tx.clone();
        let conn = session()?;
        std::thread::spawn(move || {
            let Ok(p) = proxy(&conn) else { return };
            let Ok(stream) = p.receive_signal(name) else { return };
            for msg in stream {
                let text = msg.body().deserialize::<String>().unwrap_or_else(|_| format!("{:?}", msg.body().signature()));
                if tx.send((Instant::now(), name, text)).is_err() {
                    return;
                }
            }
        });
    }
    Ok(rx)
}

pub fn menu(args: &Args) -> Result<(), String> {
    let seconds = args.num("seconds", 15u64);
    let (w, h) = (240u32, 160u32);
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let path = format!("{dir}/umodo-probe-menu.png");
    write_menu_png(&path, w, h)?;
    let rx = signals(&["PictureKey", "PictureClick"])?;
    std::thread::sleep(Duration::from_millis(300));
    let conn = session()?;
    let p = proxy(&conn)?;
    eprintln!("In 2 s a picture appears at the pointer, drawn by GNOME Shell, for {seconds} s. Type keys (they go to the picture, not to the app), click it, Esc hides it.");
    std::thread::sleep(Duration::from_secs(2));
    let t = Instant::now();
    p.call::<_, _, ()>("ShowPicture", &(path.as_str(), w as i32, h as i32, true)).map_err(|e| e.to_string())?;
    println!("ShowPicture returned after {:.2} ms", t.elapsed().as_secs_f64() * 1e3);
    let t0 = Instant::now();
    while let Ok((at, name, text)) = rx.recv_timeout(Duration::from_secs(seconds).saturating_sub(t0.elapsed())) {
        println!("{:>8.1} ms  {name} {text}", (at - t0).as_secs_f64() * 1e3);
        if name == "PictureKey" && text == "Escape" {
            break;
        }
    }
    let _ = p.call::<_, _, ()>("HidePicture", &());
    Ok(())
}

pub fn type_text(args: &Args) -> Result<(), String> {
    let text = args.words.join(" ");
    if text.is_empty() {
        return Err("give the text to type".into());
    }
    let conn = session()?;
    let p = proxy(&conn)?;
    let delay = args.num("delay-ms", 3000u64);
    eprintln!("Typing in {delay} ms: put the cursor in a text field.");
    std::thread::sleep(Duration::from_millis(delay));
    let t = Instant::now();
    let missing: String = p.call("TypeText", &text.as_str()).map_err(|e| e.to_string())?;
    println!("TypeText returned after {:.1} ms; characters GNOME could not type: {missing:?}", t.elapsed().as_secs_f64() * 1e3);
    Ok(())
}

pub fn watch(args: &Args) -> Result<(), String> {
    let seconds = args.num("seconds", 30u64);
    let rx = signals(&["FocusChanged", "ClipboardChanged"])?;
    eprintln!("Watching focus and clipboard for {seconds} s: switch between windows, copy text.");
    let t0 = Instant::now();
    while let Ok((at, name, text)) = rx.recv_timeout(Duration::from_secs(seconds).saturating_sub(t0.elapsed())) {
        println!("{:>9.1} s  {name} {text}", (at - t0).as_secs_f64());
    }
    Ok(())
}

/// The whole screen as a file, taken by the shell itself: no dialog.
pub fn shot(args: &Args) -> Result<(), String> {
    let conn = session()?;
    let p = proxy(&conn)?;
    let out = args.get("out").unwrap_or("/tmp/ulp-shot.png");
    let mut times = Vec::new();
    let mut area = String::new();
    for _ in 0..args.num("repeat", 1usize) {
        let t = Instant::now();
        area = p.call("Capture", &out).map_err(|e| e.to_string())?;
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!("GNOME wrote {area} to {out}: {}", stats(&mut times));
    Ok(())
}

pub fn paste(args: &Args) -> Result<(), String> {
    let conn = session()?;
    proxy(&conn)?.call::<_, _, ()>("Paste", &args.words.join(" ").as_str()).map_err(|e| e.to_string())
}
