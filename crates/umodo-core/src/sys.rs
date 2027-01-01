//! What the operating system does for Umodo. Each one has its own [`Sys`]; [`Nothing`] is for tests and for phones.

use bindcore::Code;
use egui::ColorImage;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A window of any program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    pub id: i64,
    pub title: String,
    /// "blender.exe", or the name of the program on Linux.
    pub app: String,
    pub path: String,
    pub class: String,
    pub rect: [i32; 4],
    pub minimized: bool,
    pub pid: u32,
}

/// What can be on the clipboard.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    pub text: Option<String>,
    pub files: Vec<PathBuf>,
    pub picture: Option<Arc<ColorImage>>,
    /// The text with its looks, as HTML.
    pub html: Option<String>,
    /// A password: it isn't kept anywhere.
    pub secret: bool,
    /// Every form in which the system had it, so that it can be put back as it was. Then the others aren't looked at.
    pub raw: Vec<(u32, Vec<u8>)>,
}

/// The key that begins a new line, going down and up.
pub const ENTER: [(Code, bool); 2] = [(Code(0x0D), true), (Code(0x0D), false)];

impl Clip {
    pub fn text(s: impl Into<String>) -> Clip {
        Clip { text: Some(s.into()), ..Default::default() }
    }
    pub fn is_empty(&self) -> bool {
        self.text.as_deref().unwrap_or("").is_empty() && self.files.is_empty() && self.picture.is_none() && self.raw.is_empty()
    }
}

/// A menu that stands in front of all programs: a picture, and where it is on the screen.
#[derive(Clone, Debug)]
pub struct Screen {
    /// What is free for windows, in pixels: left, top, right, bottom.
    pub work: [i32; 4],
    pub whole: [i32; 4],
    pub scale: f32,
}

pub trait Sys: Send + Sync {
    /// Windows that people see, the one in front first.
    fn windows(&self) -> Vec<Window> {
        vec![]
    }
    fn front(&self) -> Option<Window> {
        self.windows().into_iter().next()
    }
    fn focus(&self, _id: i64) -> Result<(), String> {
        Err("Windows can't be brought to the front here".into())
    }
    fn close(&self, _id: i64) -> Result<(), String> {
        Err("Windows can't be closed here".into())
    }
    /// "minimize", "maximize", "restore", "top", or a share of the screen as [`share`] reads it.
    fn arrange(&self, _id: i64, _how: &str) -> Result<(), String> {
        Err("Windows can't be arranged here".into())
    }
    /// The icon that the system shows for a file, a folder or a program.
    fn icon(&self, _path: &Path, _size: u32) -> Option<ColorImage> {
        None
    }
    /// Opens it with the program that usually does.
    fn open(&self, path: &str) -> Result<(), String> {
        let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") { ("open", &[]) } else { ("xdg-open", &[]) };
        std::process::Command::new(program).args(args).arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    /// Starts a program with arguments. `admin`: it may change the whole computer, if the person agrees.
    fn start(&self, program: &str, args: &str, admin: bool) -> Result<(), String> {
        if admin {
            return Err("Programs can't be started as the administrator here".into());
        }
        std::process::Command::new(program).args(words(args)).spawn().map(|_| ()).map_err(|e| format!("{program}: {e}"))
    }
    /// The windows of the system's file manager, and the folder that each one shows.
    fn folders(&self) -> Vec<(i64, PathBuf)> {
        vec![]
    }
    /// Fills a folder with shortcuts to the programs that every system has.
    fn shortcuts(&self, _folder: &Path) {}
    /// Shows a file in the system's own file manager.
    fn show(&self, path: &Path) -> Result<(), String> {
        self.open(&path.parent().unwrap_or(path).to_string_lossy())
    }
    fn trash(&self, _path: &Path) -> Result<(), String> {
        Err("There is no trash here".into())
    }
    fn keys(&self, _keys: &[(Code, bool)]) {}
    /// Sends keys that were held back, together with whatever is held by hand.
    fn replay(&self, keys: &[(Code, bool)]) {
        self.keys(keys);
    }
    /// Types a text, all of it at once: nothing that is typed by hand comes in between. `line`: the keys for each new line.
    fn types(&self, _text: &str, _line: &[(Code, bool)]) {}
    fn clip(&self) -> Option<Clip> {
        None
    }
    /// The same to put it back later, with every form in which it is there.
    fn whole_clip(&self) -> Option<Clip> {
        self.clip()
    }
    fn copy(&self, _c: &Clip) -> Result<(), String> {
        Err("There is no clipboard here".into())
    }
    /// Counts up whenever something was copied.
    fn copied(&self) -> u64 {
        0
    }
    fn mouse(&self) -> (i32, i32) {
        (0, 0)
    }
    fn move_mouse(&self, _x: i32, _y: i32) {}
    fn screen(&self, _at: (i32, i32)) -> Screen {
        Screen { work: [0, 0, 1920, 1080], whole: [0, 0, 1920, 1080], scale: 1.0 }
    }
    /// The key that types a character.
    fn layout(&self, c: char) -> Option<Code> {
        c.is_ascii_alphanumeric().then(|| Code(c.to_ascii_uppercase() as u16))
    }
    /// Shows a message of the system. False: it has none.
    fn notify(&self, _title: &str, _text: &str) -> bool {
        false
    }
    /// Plays a sound, a WAV file, and goes on at once. Another one that still plays ends.
    fn sound(&self, _wav: Arc<[u8]>) {}
    /// For how long neither the mouse nor a key was used. None: it doesn't say.
    fn idle(&self) -> Option<std::time::Duration> {
        None
    }
    /// Whether the system wants its programs light. None: it doesn't say.
    fn light(&self) -> Option<bool> {
        None
    }
    /// Whether the system wants nothing to move by itself. None: it doesn't say.
    fn still(&self) -> Option<bool> {
        None
    }
}

/// The same, but the last ones stay down: what is pressed now, and what goes up in the end.
pub fn strokes_held(sys: &dyn Sys, text: &str) -> Result<[Vec<(Code, bool)>; 2], String> {
    let mut now = strokes(sys, text)?;
    let up = now.split_off(now.iter().rposition(|s| s.1).map_or(0, |n| n + 1));
    Ok([now, up])
}

/// Arguments as they are written behind a program: `--new "My notes"`.
pub fn words(s: &str) -> Vec<String> {
    let (mut l, mut now, mut inside, mut any) = (vec![], String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => (inside, any) = (!inside, true),
            c if c.is_whitespace() && !inside => {
                if any {
                    l.push(std::mem::take(&mut now));
                }
                any = false;
            }
            c => {
                now.push(c);
                any = true;
            }
        }
    }
    if any {
        l.push(now);
    }
    l
}

/// A share of the screen: left, top, width and height, where 1 is all of it. "left", "up-right", "left-two-thirds",
/// "middle", or numbers in percent: "33,0,34,100".
pub fn share(how: &str) -> Result<[f32; 4], String> {
    let third = 1.0 / 3.0;
    Ok(match how {
        "left-third" => [0.0, 0.0, third, 1.0],
        "middle-third" => [third, 0.0, third, 1.0],
        "right-third" => [2.0 * third, 0.0, third, 1.0],
        "left-two-thirds" => [0.0, 0.0, 2.0 * third, 1.0],
        "right-two-thirds" => [third, 0.0, 2.0 * third, 1.0],
        "middle" => [0.15, 0.2, 0.7, 0.6],
        _ => {
            let n: Vec<f32> = how.split([',', ' ']).filter(|p| !p.is_empty()).map_while(|p| p.trim_end_matches('%').parse().ok()).collect();
            if let [x, y, w, h] = n[..] {
                if w <= 0.0 || h <= 0.0 {
                    return Err(format!("\"{how}\" leaves no room for a window"));
                }
                return Ok([x, y, w, h].map(|v| v / 100.0));
            }
            let mut r = [0.0, 0.0, 1.0, 1.0];
            for p in how.split('-') {
                match p {
                    "left" => r[2] = 0.5,
                    "right" => (r[0], r[2]) = (0.5, 0.5),
                    "up" => r[3] = 0.5,
                    "down" => (r[1], r[3]) = (0.5, 0.5),
                    _ => return Err(format!("A window can't be \"{how}\"")),
                }
            }
            r
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares() {
        assert_eq!(share("left").unwrap(), [0.0, 0.0, 0.5, 1.0]);
        assert_eq!(share("down-right").unwrap(), [0.5, 0.5, 0.5, 0.5]);
        assert_eq!(share("33, 0, 67%, 100").unwrap(), [0.33, 0.0, 0.67, 1.0]);
        assert!(share("sideways").is_err() && share("").is_err() && share("1,2,0,4").is_err());
    }

    #[test]
    fn arguments() {
        assert_eq!(words(r#"--new "My notes" -x="a b""#), ["--new", "My notes", "-x=a b"]);
        assert_eq!(words(r#" "" a "#), ["", "a"]);
    }
}

pub struct Nothing;
impl Sys for Nothing {}

/// Presses and lets go: "Ctrl+Shift+T" as a row of keys going down and up.
pub fn strokes(sys: &dyn Sys, text: &str) -> Result<Vec<(Code, bool)>, String> {
    let mut out = vec![];
    for k in umodo_formats::keys::Keys::read_many(text)? {
        let code = |k| Code::of(k, &|c| sys.layout(c)).ok_or_else(|| format!("no key here types {k}"));
        let held = k.held.iter().map(code).collect::<Result<Vec<_>, _>>()?;
        out.extend(held.iter().map(|c| (*c, true)));
        let key = code(&k.key)?;
        out.extend([(key, true), (key, false)]);
        out.extend(held.iter().rev().map(|c| (*c, false)));
    }
    Ok(out)
}
