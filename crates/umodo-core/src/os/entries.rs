//! What Umodo writes outside of its main folder, so that the system knows about it: an entry in the menu of programs, and one
//! that starts it at login. Both only for the person who is logged in, and both noted in `local/os-entries.jsonl`, so that
//! they can be taken away again.

use crate::core::Core;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use umodo_formats::types::common::Head;
use umodo_formats::types::own::{Entry, EntryHead};
use umodo_formats::types::track::Moment;

/// Not in tries and tests, which leave the system as it is.
static ON: AtomicBool = AtomicBool::new(false);

pub fn start(core: Arc<Core>) {
    ON.store(true, Ordering::Relaxed);
    std::thread::spawn(move || keep(&core));
}

/// A setting of Umodo has changed.
pub fn follow(core: &Core, setting: &str) {
    if ON.load(Ordering::Relaxed) && matches!(setting, "in-programs" | "start-with-system") {
        keep(core);
    }
}

/// The program at the top of the main folder, which stays where it is when versions change; without one, this program and
/// what it has to be told.
pub fn starter(root: &Path) -> Option<(PathBuf, Vec<String>)> {
    let s = root.join(if cfg!(windows) { "Umodo.exe" } else { "umodo" });
    if s.is_file() {
        return Some((s, vec![]));
    }
    Some((std::env::current_exe().ok()?, vec!["--home".into(), root.to_string_lossy().into_owned()]))
}

/// Brings the system's entries in line with the settings.
fn keep(core: &Core) {
    let list = core.home.local("os-entries.jsonl");
    let old = std::fs::read_to_string(&list).unwrap_or_default();
    let was: Vec<Entry> = old.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    // What others wrote there stays as it is.
    let mut now: Vec<Entry> = was.iter().filter(|e| ![PROGRAMS, LOGIN].contains(&e.about.as_deref().unwrap_or_default())).cloned().collect();
    for (what, setting) in [(PROGRAMS, "in-programs"), (LOGIN, "start-with-system")] {
        let before = was.iter().rev().find(|e| e.about.as_deref() == Some(what) && !e.gone);
        let there = || starter(&core.home.root).ok_or("this program doesn't know where it is".to_string());
        let r = match (core.settings.is_on("umodo", setting), before) {
            (true, _) => there().and_then(|(p, a)| system::write(what, &p, &a, before)).map(Some),
            (false, Some(e)) => system::remove(e).map(|_| None),
            (false, None) => Ok(None),
        };
        match r {
            Ok(Some(new)) => now.push(match before {
                Some(e) if is_same(before, &new) => e.clone(),
                _ => Entry { entry: system::kind(what).into(), at: new.0, holds: Some(json!(new.1)), about: Some(what.into()), time: Some(Moment::Micros(umodo_formats::time::now())), was: None, package: None, gone: false, systems: None },
            }),
            Ok(None) => {}
            Err(e) => {
                eprintln!("the system doesn't take the entry \"{what}\": {e}");
                now.extend(before.cloned());
            }
        }
    }
    let head = EntryHead { head: Head::new("entries", 1) };
    let new: String = if now.is_empty() { String::new() } else { std::iter::once(serde_json::to_string(&head)).chain(now.iter().map(serde_json::to_string)).filter_map(|l| Some(l.ok()? + "\n")).collect() };
    if new != old {
        let _ = std::fs::write(&list, new);
    }
}

const PROGRAMS: &str = "Umodo in the menu of programs";
const LOGIN: &str = "Starts Umodo at login";

/// Where an entry is, and what is in it.
type Written = (String, String);

fn is_same(e: Option<&Entry>, new: &Written) -> bool {
    e.is_some_and(|e| e.at == new.0 && e.holds == Some(json!(new.1)))
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    pub fn kind(what: &str) -> &'static str {
        if what == LOGIN { "registry" } else { "shortcut" }
    }

    const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

    fn done(mut c: Command) -> Result<(), String> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let o = c.creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
    }

    fn line(program: &Path, args: &[String]) -> String {
        std::iter::once(program.to_string_lossy().into_owned()).chain(args.iter().cloned()).map(|a| if a.starts_with("--") { a } else { format!("\"{a}\"") }).collect::<Vec<_>>().join(" ")
    }

    pub fn write(what: &str, program: &Path, args: &[String], before: Option<&Entry>) -> Result<Written, String> {
        if what == LOGIN {
            let new = (RUN.to_string(), format!("{} --hidden", line(program, args)));
            let mut c = Command::new("reg");
            c.args(["add", RUN, "/v", "Umodo", "/t", "REG_SZ", "/f", "/d", &new.1]);
            return if is_same(before, &new) { Ok(new) } else { done(c).map(|_| new) };
        }
        let menu = PathBuf::from(std::env::var_os("APPDATA").ok_or("there is no Start menu")?).join(r"Microsoft\Windows\Start Menu\Programs\Umodo.lnk");
        let new = (menu.to_string_lossy().into_owned(), line(program, args));
        if is_same(before, &new) && menu.exists() {
            return Ok(new);
        }
        // Shortcuts are made by a part of Windows that scripts can use. What is said goes there beside the script, not in it.
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", "$l = (New-Object -ComObject WScript.Shell).CreateShortcut($env:UMODO_LINK); $l.TargetPath = $env:UMODO_PROGRAM; $l.Arguments = $env:UMODO_ARGS; $l.Description = 'Umodo'; $l.Save()"]);
        c.env("UMODO_LINK", &menu).env("UMODO_PROGRAM", program).env("UMODO_ARGS", args.iter().map(|a| if a.starts_with("--") { a.clone() } else { format!("\"{a}\"") }).collect::<Vec<_>>().join(" "));
        done(c).map(|_| new)
    }

    pub fn remove(e: &Entry) -> Result<(), String> {
        if e.about.as_deref() == Some(LOGIN) {
            let mut c = Command::new("reg");
            c.args(["delete", RUN, "/v", "Umodo", "/f"]);
            return done(c);
        }
        gone(e)
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;

    pub fn kind(_: &str) -> &'static str {
        "shortcut"
    }

    /// A desktop entry's way to write a word with spaces and signs in it.
    fn quoted(s: &str) -> String {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`").replace('%', "%%"))
    }

    fn folder(variable: &str, usual: &str) -> Result<PathBuf, String> {
        std::env::var_os(variable).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(usual))).ok_or("there is no home folder".into())
    }

    pub fn write(what: &str, program: &Path, args: &[String], before: Option<&Entry>) -> Result<Written, String> {
        let login = what == LOGIN;
        let to = if login { folder("XDG_CONFIG_HOME", ".config")?.join("autostart/umodo.desktop") } else { folder("XDG_DATA_HOME", ".local/share")?.join("applications/umodo.desktop") };
        let mut words: Vec<String> = std::iter::once(quoted(&program.to_string_lossy())).chain(args.iter().map(|a| quoted(a))).collect();
        words.push(if login { "--hidden".into() } else { "%f".into() });
        let text = format!("[Desktop Entry]\nType=Application\nName=Umodo\nComment=Menus, hotkeys and apps for everything on this computer\nExec={}\nTryExec={}\nIcon=umodo\nCategories=Utility;\nStartupWMClass=umodo\n", words.join(" "), program.display());
        let new = (to.to_string_lossy().into_owned(), text);
        if is_same(before, &new) && to.exists() {
            return Ok(new);
        }
        let put = |p: &Path, b: &[u8]| std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(p, b)).map_err(|e| format!("{}: {e}", p.display()));
        if !login {
            let p = metalcore::logo(256);
            let bytes: Vec<u8> = p.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            let mut b = std::io::Cursor::new(vec![]);
            image::write_buffer_with_format(&mut b, &bytes, p.size[0] as u32, p.size[1] as u32, image::ExtendedColorType::Rgba8, image::ImageFormat::Png).map_err(|e| e.to_string())?;
            put(&folder("XDG_DATA_HOME", ".local/share")?.join("icons/hicolor/256x256/apps/umodo.png"), &b.into_inner())?;
        }
        put(&to, new.1.as_bytes())?;
        if !login {
            crate::os::linux::icons_changed();
        }
        Ok(new)
    }

    pub fn remove(e: &Entry) -> Result<(), String> {
        if e.about.as_deref() == Some(PROGRAMS)
            && let Ok(f) = folder("XDG_DATA_HOME", ".local/share")
        {
            let _ = std::fs::remove_file(f.join("icons/hicolor/256x256/apps/umodo.png"));
        }
        gone(e)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use super::*;

    pub fn kind(_: &str) -> &'static str {
        "file"
    }
    pub fn write(_: &str, _: &Path, _: &[String], _: Option<&Entry>) -> Result<Written, String> {
        Err("not on this system yet".into())
    }
    pub fn remove(e: &Entry) -> Result<(), String> {
        gone(e)
    }
}

/// A file that was written, and may have been deleted by hand.
fn gone(e: &Entry) -> Result<(), String> {
    match std::fs::remove_file(&e.at) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}
