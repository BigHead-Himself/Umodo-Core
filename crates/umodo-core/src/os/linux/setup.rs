//! What Umodo needs once on Linux, by `umodo setup`: the keyboard helper where the desktop starts it from without asking for
//! the password, and on GNOME its extension.

use super::{Kind, kind};
use crate::Home;
use std::path::{Path, PathBuf};
use std::process::Command;

const NAME: &str = "umodo@umodo.app";
const FILES: [(&str, &str); 2] = [
    ("metadata.json", include_str!("../../../../../extras/gnome/umodo@umodo.app/metadata.json")),
    ("extension.js", include_str!("../../../../../extras/gnome/umodo@umodo.app/extension.js")),
];

fn say(p: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", p.display())
}

pub fn set_up(home: &Home, away: bool) -> Result<String, String> {
    helper(home, away)?;
    let mut said = vec![if away { "The keyboard helper is gone." } else { "The keyboard helper is installed. From now on, Umodo starts it without asking for the password." }];
    if matches!(kind(), Kind::Gnome) {
        extension(home, away)?;
        said.push(if away { "GNOME's extension is gone after the next login." } else { "GNOME's extension is installed. GNOME loads it at the next login." });
    }
    Ok(said.join("\n"))
}

/// Has the administrator's part done by the helper itself, which is beside the program.
fn helper(home: &Home, away: bool) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let p = [Some(me), Home::chosen(&home.root)].into_iter().flatten().map(|p| p.with_file_name("umodo-keys")).find(|p| p.is_file()).ok_or("The program umodo-keys isn't beside umodo")?;
    let start = std::env::var("UMODO_KEYS_START").unwrap_or_else(|_| "pkexec".into());
    let mut words = start.split_whitespace();
    let o = Command::new(words.next().unwrap_or("pkexec")).args(words).arg(&p).arg(if away { "--remove" } else { "--install" }).output().map_err(|e| format!("{start}: {e}"))?;
    if o.status.success() { Ok(()) } else { Err(format!("The keyboard helper: {}", String::from_utf8_lossy(&o.stderr).trim())) }
}

fn extension(home: &Home, away: bool) -> Result<(), String> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"))).ok_or("HOME isn't set")?;
    let link = data.join("gnome-shell/extensions").join(NAME);
    let is_link = link.symlink_metadata().is_ok_and(|m| m.is_symlink());
    if is_link {
        std::fs::remove_file(&link).map_err(say(&link))?;
    }
    if !away {
        // A folder of that name that somebody has put there gets the files, else it is a link to the main folder.
        let own = if link.is_dir() { link.clone() } else { home.packages().join("companions/gnome").join(NAME) };
        std::fs::create_dir_all(&own).map_err(say(&own))?;
        for (name, text) in FILES {
            std::fs::write(own.join(name), text).map_err(say(&own))?;
        }
        if own != link {
            std::fs::create_dir_all(link.parent().expect("a folder")).map_err(say(&link))?;
            let own = own.canonicalize().map_err(say(&own))?;
            std::os::unix::fs::symlink(&own, &link).map_err(say(&link))?;
        }
    }
    // The list of those that are on. The program that turns them on knows only what is loaded already.
    let ask = |words: &[&str]| Command::new("gsettings").args(words).output().map_err(|e| format!("gsettings: {e}"));
    let l = ask(&["get", "org.gnome.shell", "enabled-extensions"])?;
    let was: Vec<String> = String::from_utf8_lossy(&l.stdout).split('\'').skip(1).step_by(2).map(str::to_string).collect();
    let mut now: Vec<String> = was.iter().filter(|x| *x != NAME).cloned().collect();
    if !away {
        now.push(NAME.into());
    }
    if now != was {
        ask(&["set", "org.gnome.shell", "enabled-extensions", &format!("[{}]", now.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(", "))])?;
    }
    Ok(())
}
