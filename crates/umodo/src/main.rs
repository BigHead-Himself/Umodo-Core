//! Umodo: the core with its apps, and the windows they are in.
//!
//! `umodo` opens it, or brings the one that is running to the front. What else it can do: `umodo help`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod far;

use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use umodo_core::{Core, Home, bridges, desk, os, services};
use umodo_formats::doc::File;
use umodo_formats::types::work::Work;
use umodo_host::Hello;
use umodo_shell::Shell;

const HELP: &str = "\
umodo                          opens Umodo, or brings its window to the front
umodo <file or folder>         opens it in the app that is for it
umodo open <app>[/<area>]      opens an app, or the window that has it
umodo run <doo> [name=value…]  runs a doo and says what it gives
umodo menu <name>              shows a menu at the mouse
umodo ask <service> [<json>]   asks the core for something, and says the answer
umodo reload                   reads its folder again, after something else has changed files in it
umodo setup [remove]           on Linux, once: the keyboard helper, and GNOME's extension
umodo quit                     ends it

--home <folder>   another main folder than the usual one
--hidden          starts without a window
--shy             windows are beside the screens, and only F13 to F24 are taken from other programs (for tries)
--for <seconds>   ends by itself after a while (for tries)
";

#[derive(Default)]
struct Asked {
    home: Option<PathBuf>,
    hidden: bool,
    shy: bool,
    end: Option<f32>,
    words: Vec<String>,
}

fn asked() -> Asked {
    let mut a = Asked::default();
    let mut l = std::env::args().skip(1);
    while let Some(w) = l.next() {
        match w.as_str() {
            "--home" => a.home = l.next().map(PathBuf::from),
            "--hidden" => a.hidden = true,
            "--shy" => a.shy = true,
            "--for" => a.end = l.next().and_then(|s| s.parse().ok()),
            _ => a.words.push(w),
        }
    }
    a
}

/// What is asked for, as a service of the core and what it needs.
fn wish(words: &[String]) -> Option<(String, Value)> {
    let w = |n: usize| words.get(n).cloned().unwrap_or_default();
    Some(match w(0).as_str() {
        "" => ("front".into(), Value::Null),
        "quit" => ("quit".into(), Value::Null),
        "reload" => ("reload".into(), Value::Null),
        "open" => {
            let (app, area) = w(1).split_once('/').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((w(1), String::new()));
            ("open-app".into(), json!({"app": app, "area": area, "state": serde_json::from_str::<Value>(&w(2)).unwrap_or_default()}))
        }
        "run" => {
            let with: Map<String, Value> = words.iter().skip(2).filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), serde_json::from_str(v).unwrap_or(json!(v)))).collect();
            ("run".into(), json!({"does": w(1), "with": with, "wait": true}))
        }
        "menu" => ("run".into(), json!({"does": {"menu": w(1)}})),
        "ask" => (w(1), serde_json::from_str(&w(2)).unwrap_or_default()),
        _ => {
            let p = std::path::absolute(w(0)).unwrap_or(w(0).into());
            ("open".into(), json!({"path": p.to_string_lossy()}))
        }
    })
}

fn main() {
    #[cfg(windows)]
    unsafe {
        // Started from a terminal, it can say something there.
        windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
    }
    let a = asked();
    if matches!(a.words.first().map(String::as_str), Some("help" | "--help" | "-h" | "/?")) {
        println!("{HELP}");
        return;
    }
    if let Err(e) = go(a) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn go(a: Asked) -> Result<(), String> {
    let root = a.home.clone().unwrap_or_else(Home::usual);
    std::fs::create_dir_all(root.join("local/settings")).map_err(|e| format!("{}: {e}", root.display()))?;
    if a.words.first().is_some_and(|w| w == "setup") {
        println!("{}", os::set_up(&Home::open(root)?, a.words.get(1).is_some_and(|w| w == "remove"))?);
        return Ok(());
    }
    let lock = std::fs::File::options().create(true).truncate(false).write(true).open(root.join("local/settings/running.lock")).map_err(|e| e.to_string())?;
    if lock.try_lock().is_err() {
        // It is running: that one does it.
        let (what, with) = wish(&a.words).unwrap_or(("front".into(), Value::Null));
        let v = far::ask(&root, &what, with)?;
        if !v.is_null() {
            println!("{}", v.as_str().map_or_else(|| serde_json::to_string_pretty(&v).unwrap_or_default(), str::to_string));
        }
        return Ok(());
    }
    match a.words.first().map(String::as_str) {
        Some("quit" | "reload") => return Ok(()),
        Some("ask") => return Err("Umodo isn't running".into()),
        _ => {}
    }
    // At the top of the main folder it only starts the version that is chosen, so nothing has to follow when versions change.
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if me.parent() == Some(&root)
        && let Some(p) = Home::chosen(&root)
    {
        drop(lock);
        return std::process::Command::new(&p).args(std::env::args_os().skip(1)).spawn().map(|_| ()).map_err(|e| format!("{}: {e}", p.display()));
    }
    let again = run(&a, root.clone())?;
    drop(lock);
    if let Some(p) = again {
        let mut c = std::process::Command::new(p.or_else(|| Home::chosen(&root)).unwrap_or(me));
        if let Some(h) = &a.home {
            c.arg("--home").arg(h);
        }
        if a.shy {
            c.arg("--shy");
        }
        c.spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Opens everything, and runs until it is ended. Some: it is to be started once more, maybe in the version that was chosen.
fn run(a: &Asked, root: PathBuf) -> Result<Option<Option<PathBuf>>, String> {
    let makers = umodo_apps::all();
    let manifests: Vec<_> = makers.iter().map(|m| m().manifest()).collect();
    let core = Core::open(Home::open(&root)?, os::sys(), manifests.clone()).share();
    if a.shy {
        core.keys.tame.store(true, Ordering::Relaxed);
        core.reload_keys();
    }
    bridges::listen(&core)?;
    core.track();
    let session = root.join("local/settings/session.uwork");
    let to = session.clone();
    let c = core.clone();
    let mut last = String::new();
    let options = umodo_desktop::Options {
        stays: { let c = core.clone(); Some(Box::new(move || c.settings.is_on("umodo", "stay"))) },
        icon: Some((metalcore::logo(64).pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect(), 64)),
        shy: a.shy,
        saved: Some(Box::new(move |s: &Shell| {
            *c.opened.write().unwrap() = s.open_apps();
            // Without windows there is nothing to come back to: what was there last is.
            if s.windows.iter().all(|w| w.popup) {
                return;
            }
            let mut f = File::new(s.as_work());
            let t = f.text();
            if t != last && f.save(&to).is_ok() {
                last = t;
            }
        })),
    };
    let first = if a.words.is_empty() { None } else { wish(&a.words) };
    let c = core.clone();
    umodo_desktop::run(options, |t| {
        let bell = t.clone();
        let hello = Hello { folder: root.to_string_lossy().replace('\\', "/"), own: root.join("local/apps").to_string_lossy().replace('\\', "/"), now: c.stands_at(), look: services::look(&c), ..Default::default() };
        let mut s = Shell::new(hello, Arc::new(move || bell.ring()), Arc::new(desk::Of(c.clone())));
        for (m, make) in manifests.iter().zip(&makers) {
            s.add(Arc::new(services::For(c.clone(), m.name.clone())), *make);
        }
        for (m, start) in c.programs() {
            s.install(m, start);
        }
        s.zoom = c.settings.get("umodo", "zoom").as_f64().unwrap_or(100.0) as f32 / 100.0;
        let with = t.clone();
        c.listen(move |f| with.with(f));
        if let Some(n) = a.end {
            let t = t.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs_f32(n));
                t.with(|s| if let Some(f) = s.first { println!("the first window was there after {f:?}") });
                t.quit();
            });
        }
        if let Err(e) = os::start(&c, !a.shy) {
            c.toast("circle-alert", e);
        }
        c.watch();
        c.guard();
        // Apps that are always there, such as the calendar with its reminders: once the first window can be used.
        let later = t.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            later.with(|s| s.apps.wake());
        });
        if !a.hidden {
            let before = c.settings.is_on("umodo", "restore").then(|| File::<Work>::load(&session).ok()).flatten();
            match before {
                Some(w) if !w.data.windows.is_empty() => s.open_work(&w.data, None),
                _ => {
                    // The first time, or with nothing to come back to.
                    let start = s.desk.load("window", "Start");
                    match start {
                        Some(w) => s.open_work(&w, None),
                        None => { s.open_window("launcher"); }
                    }
                }
            }
        }
        if let Some((what, with)) = first {
            let c = c.clone();
            std::thread::spawn(move || {
                if let Err(e) = services::call(&c, "", &what, with) {
                    c.toast("circle-alert", e);
                }
            });
        }
        s
    })?;
    core.end();
    let next = core.next.read().unwrap().as_ref().and_then(|v| Home::program(&core.home.root, v));
    Ok(core.again.load(Ordering::Relaxed).then_some(next))
}
